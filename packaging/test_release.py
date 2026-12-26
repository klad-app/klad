import fcntl
import json
import os
import pathlib
import pty
import shutil
import subprocess
import tempfile
import termios
import threading
import unittest
from http.server import ThreadingHTTPServer

from test_publish import Bucket

HERE = pathlib.Path(__file__).resolve().parent
QUIET = ["osascript", "xcrun", "codesign", "caffeinate", "cargo"]
FAKES = {
    "uname": "echo Darwin",
    "security": """case "$1" in find-identity) echo '  1) AB "Developer ID Application: Test (T)"' ;; *) exit 1 ;; esac""",
    "gh": """case "$1 $2" in
  "repo view") echo ADMIN ;;
  "variable get") echo yes ;;
  "release view") [ -f "$RIG/released" ] ;;
  "run list")
    printf 'check\\tcompleted\\tsuccess\\t1\\nbuild\\tcompleted\\tsuccess\\t2\\n'
    if [ -n "$(git ls-remote origin refs/tags/v9.9.9)" ]; then
      if [ ! -f "$RIG/released" ]; then
        for name in klad-trial klad; do
          [ "$FAIL" != "windows-$name" ] || continue
          echo "$name" >"$RIG/$name-9.9.9-windows-x86_64-setup.exe"
          bash packaging/publish.sh 9.9.9 windows "$RIG/$name-9.9.9-windows-x86_64-setup.exe" >/dev/null
        done
        touch "$RIG/released"
      fi
      printf 'release\\tcompleted\\tsuccess\\t3\\n'
    fi ;;
esac""",
    "just": """echo "$*" >>"$RIG/calls"
[ "$FAIL" != "$*" ] || exit 1
case "$1" in
  app) mkdir -p dist; echo "$2" >"dist/$(bash packaging/edition.sh "$2")-9.9.9-macos.dmg" ;;
  publish) bash packaging/publish.sh "$2" macos "dist/$(bash packaging/edition.sh "$3")-9.9.9-macos.dmg" ;;
esac""",
}


class Release(unittest.TestCase):
    def setUp(self):
        Bucket.kept, Bucket.race = {}, 0
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Bucket)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.folder = tempfile.TemporaryDirectory()
        self.rig = pathlib.Path(self.folder.name)
        self.repo = self.rig / "klad"
        shutil.copytree(HERE, self.repo / "packaging", ignore=shutil.ignore_patterns("icon", "__pycache__"))
        (self.repo / "Cargo.toml").write_text('version = "9.9.9"\n')
        (self.repo / "CHANGELOG.md").write_text("# Changelog\n\n## 9.9.9\n\nBetter.\n")
        (self.repo / ".gitignore").write_text("dist/\n")
        bin_dir = self.rig / "bin"
        bin_dir.mkdir()
        sign = '#!/bin/sh\necho "sparkle:edSignature=\\"s\\""\n'
        self.script(bin_dir / "sign_update", sign)
        (self.repo / "packaging/macos/sparkle.sh").write_text(f"echo {self.rig}\n")
        for name, body in {**{q: "exit 0" for q in QUIET}, **FAKES}.items():
            self.script(bin_dir / name, f"#!/usr/bin/env bash\n{body}\n")
        who = {f"GIT_{r}_{k}": v for r in ["AUTHOR", "COMMITTER"] for k, v in [("NAME", "test"), ("EMAIL", "test@example.com")]}
        kept = {k: v for k, v in os.environ.items() if not k.startswith(("KLAD_", "APPLE_", "R2_", "GIT_"))}
        self.env = {
            **kept,
            **who,
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_TEMPLATE_DIR": "",
            "PATH": f"{bin_dir}:{os.environ['PATH']}",
            "RIG": str(self.rig),
            "FAIL": "",
            "KLAD_POSTHOG_TOKEN": "off",
            "KLAD_RELEASE_POLL": "0",
            "KLAD_RELEASE_WAIT": "20",
            "R2_ACCOUNT_ID": "a",
            "R2_BUCKET": "b",
            "R2_ACCESS_KEY_ID": "c",
            "R2_SECRET_ACCESS_KEY": "d",
            "R2_ENDPOINT": f"http://127.0.0.1:{self.server.server_port}",
        }
        self.git("init", "--quiet", "--bare", str(self.rig / "acme/klad.git"), at=self.rig)
        self.git("init", "--quiet", "--initial-branch=main")
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "start")
        self.git("remote", "add", "origin", str(self.rig / "acme/klad.git"))
        self.git("push", "--quiet", "origin", "main")

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.folder.cleanup()

    def script(self, path, text):
        path.write_text(text)
        path.chmod(0o755)

    def git(self, *args, at=None):
        done = subprocess.run(["git", *args], cwd=at or self.repo, env=self.env, capture_output=True, text=True, check=True)
        return done.stdout.strip()

    def release(self, mode="run", fail=""):
        hand, tty = pty.openpty()

        def own_terminal():
            os.setsid()
            fcntl.ioctl(tty, termios.TIOCSCTTY, 0)

        os.write(hand, b"9.9.9\n")
        done = subprocess.run(
            ["bash", "packaging/release.sh", mode],
            cwd=self.repo,
            env={**self.env, "FAIL": fail},
            stdin=tty,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            preexec_fn=own_terminal,
            pass_fds=[tty],
            timeout=60,
        )
        os.close(hand)
        os.close(tty)
        calls = self.rig / "calls"
        made = calls.read_text().splitlines() if calls.exists() else []
        calls.unlink(missing_ok=True)
        return done.returncode, done.stdout, [c for c in made if c.startswith(("app", "publish"))]

    def tags(self):
        return self.git("ls-remote", "origin", "refs/tags/*")

    def platforms(self, name):
        shelf = json.loads(Bucket.kept.get(f"/b/{name}", b'{"releases": []}'))
        return [f["platform"] for r in shelf["releases"] for f in r["files"]]

    def test_one_command_releases_both_editions(self):
        code, said, calls = self.release()
        self.assertEqual(code, 0, said)
        self.assertEqual(calls, ["app full", "app trial", "publish 9.9.9 trial", "publish 9.9.9 full"])
        self.assertIn("refs/tags/v9.9.9", self.tags())
        for name in ["releases.json", "releases-trial.json"]:
            self.assertEqual(self.platforms(name), ["macos", "windows"])

    def test_check_changes_nothing(self):
        code, said, calls = self.release("check")
        self.assertEqual((code, calls, self.tags(), Bucket.kept), (0, [], "", {}), said)

    def test_a_trial_that_does_not_build_stops_before_anything_is_out(self):
        code, said, _ = self.release(fail="app trial")
        self.assertNotEqual(code, 0)
        self.assertIn("Stopped at: Building the Mac trial", said)
        self.assertEqual((self.tags(), Bucket.kept), ("", {}))
        code, said, calls = self.release()
        self.assertEqual((code, calls[0]), (0, "app trial"), said)

    def test_a_trial_that_does_not_publish_stops_before_the_app_and_the_tag(self):
        code, said, _ = self.release(fail="publish 9.9.9 trial")
        self.assertNotEqual(code, 0)
        self.assertEqual((self.tags(), Bucket.kept), ("", {}))
        code, said, calls = self.release()
        self.assertEqual((code, calls), (0, ["publish 9.9.9 trial", "publish 9.9.9 full"]), said)

    def test_a_windows_trial_that_is_missing_is_told(self):
        code, said, _ = self.release(fail="windows-klad-trial")
        self.assertNotEqual(code, 0)
        self.assertIn("no windows file of 9.9.9 for the trial edition", said)


if __name__ == "__main__":
    unittest.main()
