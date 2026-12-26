use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Session {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
}

impl Session {
    fn start(home: &Path, root: &Path) -> Self {
        Self::start_with(home, root, &[])
    }

    fn start_with(home: &Path, root: &Path, env: &[(&str, &str)]) -> Self {
        Self::start_from(Path::new(env!("CARGO_BIN_EXE_klad")), home, root, env)
    }

    fn start_from(klad: &Path, home: &Path, root: &Path, env: &[(&str, &str)]) -> Self {
        let mut child = Command::new(klad)
            .args(["mcp", "--client", "codex", "--root"])
            .arg(root)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut session = Self {
            child,
            input,
            output,
            next: 0,
        };
        let hello = session.ask(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
        );
        assert_eq!(hello["serverInfo"]["name"], "klad", "{hello}");
        assert!(
            hello["instructions"].as_str().unwrap_or_default().contains("note_done"),
            "the instructions name the tools: {hello}"
        );
        session.tell("notifications/initialized");
        session
    }

    fn tell(&mut self, method: &str) {
        writeln!(self.input, "{}", json!({"jsonrpc": "2.0", "method": method})).unwrap();
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        loop {
            let mut line = String::new();
            assert!(
                self.output.read_line(&mut line).unwrap() > 0,
                "klad mcp stopped answering"
            );
            let message: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
            if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{method}: {message}");
                return message["result"].clone();
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> (bool, Vec<Value>) {
        let result = self.ask("tools/call", json!({"name": tool, "arguments": arguments}));
        let failed = result["isError"].as_bool().unwrap_or(false);
        (failed, result["content"].as_array().cloned().unwrap_or_default())
    }

    fn text(&mut self, tool: &str, arguments: Value) -> String {
        let (failed, content) = self.call(tool, arguments.clone());
        let text = content
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!failed, "{tool} {arguments}: {text}");
        text
    }

    fn refused(&mut self, tool: &str, arguments: Value) -> String {
        let (failed, content) = self.call(tool, arguments.clone());
        let text = content[0]["text"].as_str().unwrap_or_default().to_string();
        assert!(failed, "{tool} {arguments} should be refused: {text}");
        text
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("klad-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_agent_app_paints_reads_looks_and_marks_a_note_done_through_every_tool() {
    let dir = scratch("tools");
    let (home, root) = (dir.join("home"), dir.join("drawings"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let mut s = Session::start(&home, &root);

    let tools = s.ask("tools/list", json!({}));
    let mut names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["edit", "look", "new", "note_done", "open", "read", "run"]);
    assert!(
        tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["inputSchema"]["properties"].is_object()),
        "every tool says what it takes"
    );

    let made = s.text(
        "new",
        json!({"drawing": "cat", "width": 200, "height": 120, "background": "#ffffff"}),
    );
    let cat = root.canonicalize().unwrap().join("cat.klad");
    assert!(made.contains("cat.klad") && cat.join("doc.json").is_file(), "{made}");
    let again = s.refused("new", json!({"drawing": "cat"}));
    assert!(again.contains("there already"), "{again}");

    let layers: Value = serde_json::from_str(&s.text("read", json!({"drawing": "cat", "what": "layers"}))).unwrap();
    let layer = layers["layers"]
        .as_array()
        .and_then(|l| l.iter().find(|l| l["kind"] == "paint"))
        .and_then(|l| l["id"].as_str())
        .unwrap_or_else(|| panic!("a paint layer: {layers}"))
        .to_string();
    let ids = s.text(
        "edit",
        json!({"drawing": "cat", "ops": [{"op": "stroke", "layer": layer, "path": "M20 20 L180 100", "size": 10, "color": "#cc3322"}]}),
    );
    assert!(!ids.trim().is_empty(), "the edit says what it made: {ids}");
    let strokes = s.text("read", json!({"drawing": "cat", "what": "strokes", "layer": layer}));
    assert!(strokes.contains("\"brush\""), "the stroke is there: {strokes}");
    let lacking = s.refused("read", json!({"drawing": "cat", "what": "strokes"}));
    assert!(lacking.contains("needs a layer"), "{lacking}");

    let (failed, picture) = s.call("look", json!({"drawing": "cat", "overlay": "ids"}));
    assert!(!failed, "{picture:?}");
    assert_eq!(picture[0]["type"], "image");
    assert_eq!(picture[0]["mimeType"], "image/png");
    assert!(
        picture[0]["data"].as_str().unwrap().starts_with("iVBORw0KGgo"),
        "a PNG picture comes back"
    );

    let info = s.text("run", json!({"command": "info", "drawing": "cat"}));
    assert!(info.contains("200x120"), "{info}");
    let opened = s.refused("run", json!({"command": "open", "drawing": "cat"}));
    assert!(opened.contains("tool of its own"), "{opened}");
    let watching = s.refused("run", json!({"command": "watch", "drawing": "cat"}));
    assert!(watching.contains("not run from an agent app"), "{watching}");

    std::fs::create_dir_all(cat.join(".cache")).unwrap();
    std::fs::write(
        cat.join(".cache/notes.json"),
        r#"[{"id":1,"x":40,"y":40,"frame":0,"text":"make the line thicker","author":"human","atMs":0,"done":false}]"#,
    )
    .unwrap();
    let notes = s.text("read", json!({"drawing": "cat", "what": "notes"}));
    assert!(notes.contains("make the line thicker"), "{notes}");
    s.text("note_done", json!({"drawing": "cat", "note": 1}));
    let left = s.text("read", json!({"drawing": "cat", "what": "notes"}));
    assert!(
        !left.contains("make the line thicker"),
        "the done note leaves the open ones: {left}"
    );

    let elsewhere = dir.join("elsewhere.klad");
    let outside = s.refused("look", json!({"drawing": elsewhere.display().to_string()}));
    assert!(outside.contains("outside the folders klad works in"), "{outside}");
    let made_outside = s.refused("new", json!({"drawing": elsewhere.display().to_string()}));
    assert!(made_outside.contains("outside the folders"), "{made_outside}");
    let missing = s.refused("open", json!({"drawing": "dog"}));
    assert!(missing.contains("not a klad drawing"), "{missing}");

    let prompts = s.ask("prompts/list", json!({}));
    assert_eq!(prompts["prompts"][0]["name"], "klad");
    let guide = s.ask("prompts/get", json!({"name": "klad"}));
    let text = guide["messages"][0]["content"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("klad apply"), "the prompt is the klad guide");
    let resource = s.ask("resources/read", json!({"uri": "klad://skill"}));
    assert_eq!(resource["contents"][0]["text"].as_str().unwrap_or_default(), text);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn klad_mcp_installs_itself_in_an_agent_apps_settings_and_takes_itself_out() {
    let dir = scratch("install");
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_klad"))
            .arg("mcp")
            .args(args)
            .env("HOME", &dir)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let (ok, status) = run(&["--status"]);
    assert!(
        ok && status.contains("Codex") && status.contains("not on this computer"),
        "{status}"
    );
    let (ok, said) = run(&["--install", "codex"]);
    assert!(ok && said.contains("Codex's settings"), "{said}");
    let config = std::fs::read_to_string(dir.join(".codex/config.toml")).unwrap();
    assert!(
        config.contains("[mcp_servers.klad]") && config.contains("args = [\"mcp\", \"--client\", \"codex\"]"),
        "{config}"
    );
    let (_, status) = run(&["--status"]);
    assert!(
        status
            .lines()
            .any(|l| l.starts_with("Codex") && l.contains("connected") && l.contains("not started yet")),
        "until Codex starts klad, it waits: {status}"
    );
    let _ = run(&["--client", "codex"]);
    let (_, status) = run(&["--status"]);
    let codex = status.lines().find(|l| l.starts_with("Codex")).unwrap_or_default();
    assert!(
        codex.contains("connected") && !codex.contains("not started yet"),
        "once Codex has started klad mcp --client codex, it has klad: {status}"
    );
    let (ok, said) = run(&["--client", "photoshop"]);
    assert!(!ok && said.contains("claude-desktop, codex"), "{said}");
    let (ok, printed) = run(&["--print", "claude-desktop"]);
    assert!(
        ok && printed.contains("\"mcpServers\"") && printed.contains("goes in"),
        "{printed}"
    );
    let (ok, said) = run(&["--uninstall", "codex"]);
    assert!(ok && said.contains("out of Codex's settings"), "{said}");
    assert!(
        !std::fs::read_to_string(dir.join(".codex/config.toml"))
            .unwrap()
            .contains("klad")
    );
    let (ok, said) = run(&["--install", "photoshop"]);
    assert!(!ok && said.contains("claude-desktop, codex"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_reads_and_writes_files_only_inside_the_folders_klad_works_in() {
    let dir = scratch("run-roots");
    let (home, root, outside) = (dir.join("home"), dir.join("drawings"), dir.join("outside"));
    [&home, &root, &outside]
        .iter()
        .for_each(|d| std::fs::create_dir_all(d).unwrap());
    let mut s = Session::start(&home, &root);
    s.text(
        "new",
        json!({"drawing": "cat", "width": 64, "height": 64, "background": "#ffffff"}),
    );
    let inside = root.canonicalize().unwrap();
    s.text(
        "run",
        json!({"command": "render", "drawing": "cat", "args": ["--out", "cat.png"]}),
    );
    assert!(
        inside.join("cat.png").is_file(),
        "a relative path lands in the first folder"
    );
    s.text(
        "run",
        json!({"command": "export", "drawing": "cat", "args": ["-o", "art/cat.png"]}),
    );
    assert!(inside.join("art/cat.png").is_file(), "and so do folders made for it");

    std::fs::copy(inside.join("cat.png"), outside.join("theirs.png")).unwrap();
    std::fs::write(outside.join("theirs.gpl"), "GIMP Palette\n255 0 0 red\n").unwrap();
    std::fs::write(outside.join("theirs.ttf"), b"font").unwrap();
    let there = |name: &str| outside.join(name).display().to_string();
    let cat = inside.join("cat.klad").display().to_string();
    let attempts = [
        json!({"command": "render", "drawing": "cat", "args": ["--out", there("x.png")]}),
        json!({"command": "export", "drawing": "cat", "args": ["-o", there("x.png")]}),
        json!({"command": "export", "drawing": "cat", "args": ["-o", "../outside/x.png"]}),
        json!({"command": "save-as", "drawing": "cat", "args": [there("copy.klad")]}),
        json!({"command": "rename", "drawing": "cat", "args": [there("moved.klad")]}),
        json!({"command": "new", "args": [there("fresh.klad")]}),
        json!({"command": "import", "args": [there("theirs.png"), "--into", cat]}),
        json!({"command": "add", "drawing": "cat", "args": ["layer", "image", format!("src={}", there("theirs.png"))]}),
        json!({"command": "brushes", "drawing": "cat", "args": ["--picture", "tip", there("theirs.png")]}),
        json!({"command": "palette", "drawing": "cat", "args": ["--load", there("theirs.gpl")]}),
        json!({"command": "font", "drawing": "cat", "args": [there("theirs.ttf")]}),
        json!({"command": "brushes", "args": ["--export-library", there("inks.json")]}),
        json!({"command": "info", "args": [there("theirs.klad")]}),
    ];
    attempts.iter().for_each(|attempt| {
        let said = s.refused("run", attempt.clone());
        assert!(said.contains("outside the folders"), "{attempt}: {said}");
    });
    let mut left: Vec<String> = std::fs::read_dir(&outside)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["theirs.gpl", "theirs.png", "theirs.ttf"],
        "nothing was written outside"
    );
    assert!(
        inside.join("cat.klad/doc.json").is_file(),
        "the drawing stayed where it was"
    );
    let clipboard = s.refused("run", json!({"command": "import", "args": ["--clipboard"]}));
    assert!(clipboard.contains("clipboard is not open"), "{clipboard}");
    let svg = |href: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="8" height="8" fill="red"/><image href="{href}" width="64" height="64"/></svg>"#
        )
    };
    std::fs::write(inside.join("near.svg"), svg("cat.png")).unwrap();
    std::fs::write(inside.join("far.svg"), svg(&there("theirs.png"))).unwrap();
    s.text("run", json!({"command": "import", "args": ["near.svg"]}));
    s.text("run", json!({"command": "import", "args": ["far.svg"]}));
    let pictures = |name: &str| std::fs::read_dir(inside.join(name).join("images")).map_or(0, |d| d.count());
    assert_eq!(pictures("near.klad"), 1, "an SVG's picture beside it comes in");
    assert_eq!(pictures("far.klad"), 0, "an SVG's picture outside the folders does not");
    let ls = s.text("run", json!({"command": "ls", "drawing": "cat"}));
    assert!(!ls.contains("image"), "no picture came in from outside: {ls}");
    let (failed, _) = s.call("look", json!({"drawing": "cat"}));
    assert!(!failed, "the other tools still work");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_is_told_when_a_picture_is_left_out_of_what_it_sees() {
    let dir = scratch("left-out");
    let (home, root) = (dir.join("home"), dir.join("drawings"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let mut s = Session::start(&home, &root);
    s.text(
        "new",
        json!({"drawing": "frame", "width": 64, "height": 64, "background": "#ffffff"}),
    );
    s.text(
        "edit",
        json!({"drawing": "frame", "ops": [{"op": "add", "layer": {"kind": "vector", "name": "pictures"}}]}),
    );
    let layers: Value = serde_json::from_str(&s.text("read", json!({"drawing": "frame", "what": "layers"}))).unwrap();
    let layer = layers["layers"]
        .as_array()
        .and_then(|l| l.iter().find(|l| l["kind"] == "vector"))
        .and_then(|l| l["id"].as_str())
        .unwrap_or_else(|| panic!("a vector layer: {layers}"))
        .to_string();
    s.text(
        "edit",
        json!({"drawing": "frame", "ops": [{"op": "add", "node": {"type": "image", "src": "gone.png", "x": 0, "y": 0, "w": 64, "h": 64}, "in": layer, "frame": 0}]}),
    );
    let (failed, seen) = s.call("look", json!({"drawing": "frame"}));
    let said = seen
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !failed && seen[0]["type"] == "image",
        "the rest of the drawing shows: {said}"
    );
    assert!(
        said.contains("note: the picture gone.png is not in the bundle's images folder"),
        "look says which picture it left out: {said}"
    );
    let exported = s.text(
        "run",
        json!({"command": "export", "drawing": "frame", "args": ["--svg", "-o", "frame.svg"]}),
    );
    assert!(
        exported.contains("note: the picture gone.png"),
        "and so does any other command: {exported}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_app_is_told_the_trial_ended_and_can_still_read_look_and_export() {
    let dir = scratch("trial");
    let (home, root) = (dir.join("home"), dir.join("drawings"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let on = |now: &str| Session::start_with(&home, &root, &[("KLAD_EDITION", "trial"), ("KLAD_TRIAL_NOW", now)]);
    let stroke = json!([{"op": "stroke", "layer": "l1", "path": "M10 10 L90 60"}]);
    on("2027-01-04T10:00[Europe/Brussels]").text("new", json!({"drawing": "cat", "width": 200, "height": 120}));
    ["2027-01-05T10:00[Europe/Brussels]", "2027-01-06T10:00[Europe/Brussels]"]
        .iter()
        .for_each(|now| drop(on(now).text("edit", json!({"drawing": "cat", "ops": stroke}))));
    let queue = ["Library/Application Support", ".config"]
        .iter()
        .map(|c| home.join(c).join("klad/telemetry/trial"))
        .find(|d| d.is_dir());
    assert!(queue.is_none(), "nobody said yes to sharing");
    let doc = root.join("cat.klad/doc.json");
    let before = std::fs::read(&doc).unwrap();
    let mut s = on("2027-01-09T10:00[Europe/Brussels]");
    [
        ("new", json!({"drawing": "dog"})),
        ("edit", json!({"drawing": "cat", "ops": stroke})),
        ("run", json!({"command": "undo", "drawing": "cat"})),
    ]
    .into_iter()
    .for_each(|(tool, arguments)| {
        let said = s.refused(tool, arguments);
        assert!(
            said.contains("The klad trial has ended")
                && said.contains("not an error to fix or retry")
                && said.contains("https://klad.studio/pricing?from=trial"),
            "{tool}: {said}"
        );
    });
    assert_eq!(std::fs::read(&doc).unwrap(), before);
    assert!(!root.join("dog.klad").exists());
    s.text("read", json!({"drawing": "cat", "what": "layers"}));
    let (failed, _) = s.call("look", json!({"drawing": "cat"}));
    assert!(!failed);
    s.text(
        "run",
        json!({"command": "export", "drawing": "cat", "args": ["-o", "cat.png"]}),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn the_full_klad_put_over_the_trial_lets_a_connected_agent_draw_on() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("trial-over");
    let (home, root) = (dir.join("home"), dir.join("drawings"));
    [&home, &root].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
    let built = Path::new(env!("CARGO_BIN_EXE_klad"));
    let app = built.with_file_name(format!("klad-over-{}", std::process::id()));
    std::fs::create_dir_all(&app).unwrap();
    let klad = app.join("klad");
    std::fs::hard_link(built, &klad).unwrap();
    let on = |now: &str| {
        Session::start_from(
            &klad,
            &home,
            &root,
            &[("KLAD_EDITION", "trial"), ("KLAD_TRIAL_NOW", now)],
        )
    };
    let edit = json!({"drawing": "cat", "ops": [{"op": "stroke", "layer": "l1", "path": "M10 10 L90 60"}]});
    on("2027-01-04T10:00[Europe/Brussels]").text("new", json!({"drawing": "cat", "width": 200, "height": 120}));
    ["2027-01-05T10:00[Europe/Brussels]", "2027-01-06T10:00[Europe/Brussels]"]
        .iter()
        .for_each(|now| drop(on(now).text("edit", edit.clone())));
    let mut agent = on("2027-01-09T10:00[Europe/Brussels]");
    assert!(agent.refused("edit", edit.clone()).contains("The klad trial has ended"));
    std::fs::remove_file(&klad).unwrap();
    let full = format!("#!/bin/sh\nKLAD_EDITION=full exec '{}' \"$@\"\n", built.display());
    std::fs::write(&klad, full).unwrap();
    std::fs::set_permissions(&klad, std::fs::Permissions::from_mode(0o755)).unwrap();
    agent.text("edit", edit);
    drop(agent);
    let _ = std::fs::remove_dir_all(&app);
    let _ = std::fs::remove_dir_all(&dir);
}
