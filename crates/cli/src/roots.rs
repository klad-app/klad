use anyhow::Result;
use clap::builder::ValueParser;
use clap::{ArgMatches, Command};
use std::path::PathBuf;

pub fn args(command: &Command, matches: &ArgMatches) -> Result<()> {
    match klad_core::roots::given() {
        Some(roots) => within(&roots, command, matches),
        None => Ok(()),
    }
}

pub fn within(roots: &[PathBuf], command: &Command, matches: &ArgMatches) -> Result<()> {
    let path = ValueParser::path_buf().type_id();
    command
        .get_arguments()
        .filter(|a| a.get_value_parser().type_id() == path)
        .flat_map(|a| matches.get_many::<PathBuf>(a.get_id().as_str()).into_iter().flatten())
        .try_for_each(|p| klad_core::roots::check_in(roots, p))?;
    match matches
        .subcommand()
        .and_then(|(name, sub)| command.find_subcommand(name).map(|inner| (inner, sub)))
    {
        Some((inner, sub)) => within(roots, inner, sub),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::CommandFactory;

    const NOT_FILES: [&str; 8] = [
        "klad stroke path",
        "klad pixel path",
        "klad ink path",
        "klad reshape path",
        "klad export format",
        "klad export variant",
        "klad export maps",
        "klad fonts get",
    ];

    const CHECKED_WHERE_READ: [&str; 5] = [
        "klad add rest",
        "klad pixel font",
        "klad palette load",
        "klad brushes set",
        "klad brushes picture",
    ];

    fn filey(command: &Command, at: &str, out: &mut Vec<String>) {
        let path = ValueParser::path_buf().type_id();
        command
            .get_arguments()
            .filter(|a| a.get_action().takes_values() && a.get_value_parser().type_id() != path)
            .filter(|a| {
                let named = a
                    .get_value_names()
                    .unwrap_or_default()
                    .iter()
                    .any(|n| ["FILE", "PNG", "FOLDER", "DIR", "PATH", "OUT"].contains(&n.as_str()));
                let help = a.get_help().map(|h| h.to_string()).unwrap_or_default().to_lowercase();
                named
                    || ["file", "folder", ".png", ".jpg", ".json"]
                        .iter()
                        .any(|w| help.contains(w))
            })
            .for_each(|a| out.push(format!("{at} {}", a.get_id())));
        command
            .get_subcommands()
            .for_each(|s| filey(s, &format!("{at} {}", s.get_name()), out));
    }

    #[test]
    fn every_argument_that_names_a_file_is_a_path_or_checked_where_it_is_read() {
        let mut found = Vec::new();
        filey(&Cli::command(), "klad", &mut found);
        let new: Vec<&String> = found
            .iter()
            .filter(|f| !NOT_FILES.contains(&f.as_str()) && !CHECKED_WHERE_READ.contains(&f.as_str()))
            .collect();
        assert!(
            new.is_empty(),
            "these take a file as text: make them PathBuf, or check them with klad_core::roots::check where the file is read and add them to CHECKED_WHERE_READ: {new:?}"
        );
    }

    #[test]
    fn a_path_argument_outside_the_roots_is_refused_and_one_inside_passes() {
        let dir = std::env::temp_dir().join(format!("klad-cli-roots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root/art.klad")).unwrap();
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        let roots = klad_core::roots::parse(dir.join("root").as_os_str());
        let (inside, outside) = (dir.join("root"), dir.join("outside"));
        let art = inside.join("art.klad").display().to_string();
        let at = |p: &std::path::Path, name: &str| p.join(name).display().to_string();
        let checked = |line: Vec<String>| {
            let command = Cli::command();
            let matches = command.clone().try_get_matches_from(&line).unwrap();
            within(&roots, &command, &matches).map_err(|e| e.to_string())
        };
        let line = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert!(checked(line(&["klad", "render", &art, "--out", &at(&inside, "x.png")])).is_ok());
        let refused = [
            line(&["klad", "render", &art, "--out", &at(&outside, "x.png")]),
            line(&["klad", "save-as", &art, &at(&outside, "copy.klad")]),
            line(&["klad", "rename", &art, &at(&outside, "moved.klad")]),
            line(&["klad", "import", &at(&outside, "photo.png"), "--into", &art]),
            line(&["klad", "pixel", &art, "l1", "--grid", &at(&outside, "grid.txt")]),
            line(&["klad", "brushes", "--export-library", &at(&outside, "inks.json")]),
            line(&["klad", "render", &at(&outside, "theirs.klad")]),
        ];
        refused.into_iter().for_each(|l| {
            let said = checked(l.clone()).expect_err(&format!("{l:?} is refused"));
            assert!(said.contains("outside the folders"), "{said}");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
