import hashlib
import json
import os
import pathlib
import subprocess
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = pathlib.Path(__file__).resolve().parent


class Bucket(BaseHTTPRequestHandler):
    kept = {}
    race = 0

    def log_message(self, *_):
        pass

    def answer(self, status, body=b"", tag=None):
        self.send_response(status)
        if tag:
            self.send_header("ETag", tag)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def tag(self):
        return '"' + hashlib.md5(self.kept[self.path]).hexdigest() + '"' if self.path in self.kept else None

    def do_GET(self):
        self.answer(200, self.kept[self.path], self.tag()) if self.path in self.kept else self.answer(404)

    def do_PUT(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        wanted, fresh = self.headers.get("If-Match"), self.headers.get("If-None-Match")
        if self.path.endswith(".json") and Bucket.race:
            Bucket.race -= 1
            return self.answer(412)
        if (wanted and wanted != self.tag()) or (fresh and self.tag()):
            return self.answer(412)
        self.kept[self.path] = body
        self.answer(200)


class Publish(unittest.TestCase):
    def setUp(self):
        Bucket.kept, Bucket.race = {}, 0
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Bucket)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.folder = tempfile.TemporaryDirectory()
        self.dir = pathlib.Path(self.folder.name)
        signer = self.dir / "sign_update"
        signer.write_text('#!/bin/sh\necho "sparkle:edSignature=\\"signed-$(basename "$1")\\" length=\\"1\\""\n')
        signer.chmod(0o755)
        self.env = dict(
            os.environ,
            R2_ACCOUNT_ID="a",
            R2_BUCKET="b",
            R2_ACCESS_KEY_ID="c",
            R2_SECRET_ACCESS_KEY="d",
            R2_ENDPOINT=f"http://127.0.0.1:{self.server.server_port}",
            SPARKLE_SIGN_UPDATE=str(signer),
        )

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.folder.cleanup()

    def run_it(self, *args):
        return subprocess.run(["bash", str(HERE / "publish.sh"), *args], env=self.env, capture_output=True, text=True)

    def publish(self, version, platform, name):
        file = self.dir / name
        file.write_text(name)
        return self.run_it(version, platform, str(file))

    def listed(self, name):
        shelf = json.loads(Bucket.kept.get(f"/b/{name}", b'{"releases": []}'))
        return {r["version"]: sorted(f["name"] for f in r["files"]) for r in shelf["releases"]}

    def test_each_edition_has_its_own_list(self):
        for platform, end in [("macos", "macos.dmg"), ("windows", "windows-x86_64-setup.exe")]:
            for name in [f"klad-trial-9.9.9-{end}", f"klad-9.9.9-{end}"]:
                done = self.publish("9.9.9", platform, name)
                self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.listed("releases.json"), {"9.9.9": ["klad-9.9.9-macos.dmg", "klad-9.9.9-windows-x86_64-setup.exe"]})
        self.assertEqual(
            self.listed("releases-trial.json"),
            {"9.9.9": ["klad-trial-9.9.9-macos.dmg", "klad-trial-9.9.9-windows-x86_64-setup.exe"]},
        )
        self.assertNotIn(b"trial", Bucket.kept["/b/releases.json"])
        full, trial = (json.loads(Bucket.kept[f"/b/{n}"])["releases"][0] for n in ["releases.json", "releases-trial.json"])
        self.assertEqual(full.keys(), trial.keys())
        self.assertEqual([f.keys() for f in full["files"]], [f.keys() for f in trial["files"]])
        self.assertEqual(trial["files"][0]["edSignature"], "signed-klad-trial-9.9.9-macos.dmg")
        self.assertEqual(json.loads(self.run_it("9.9.9", "--show").stdout)["releases"][0], full)
        self.assertEqual(json.loads(self.run_it("9.9.9", "--show", "trial").stdout)["releases"][0], trial)

    def test_a_file_with_another_name_goes_nowhere(self):
        for name in ["klad-9.9.9-trial-macos.dmg", "Trial.dmg", "other.dmg"]:
            self.assertEqual(self.publish("9.9.9", "macos", name).returncode, 1)
        self.assertEqual(Bucket.kept, {})

    def test_a_test_version_touches_neither_list(self):
        for name in ["klad-9.9.9-macos.dmg", "klad-trial-9.9.9-macos.dmg"]:
            self.assertEqual(self.publish("9.9.9-test.1", "macos", name).returncode, 0)
        self.assertEqual(sorted(Bucket.kept), [f"/b/9.9.9-test.1/{n}" for n in ["klad-9.9.9-macos.dmg", "klad-trial-9.9.9-macos.dmg"]])

    def test_unpublish_takes_a_version_out_of_both_lists(self):
        self.publish("9.9.8", "macos", "klad-9.9.8-macos.dmg")
        self.assertEqual(self.run_it("9.9.8", "--remove").returncode, 0, "no trial list yet")
        self.assertEqual(self.listed("releases.json"), {})
        for name in ["klad-9.9.8-macos.dmg", "klad-trial-9.9.8-macos.dmg"]:
            self.publish("9.9.8", "macos", name)
        for name in ["klad-9.9.9-macos.dmg", "klad-trial-9.9.9-macos.dmg"]:
            self.publish("9.9.9", "macos", name)
        done = self.run_it("9.9.9", "--remove")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.listed("releases.json"), {"9.9.8": ["klad-9.9.8-macos.dmg"]})
        self.assertEqual(self.listed("releases-trial.json"), {"9.9.8": ["klad-trial-9.9.8-macos.dmg"]})

    def test_a_list_that_changes_meanwhile_is_read_again(self):
        Bucket.race = 2
        done = self.publish("9.9.9", "macos", "klad-trial-9.9.9-macos.dmg")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.count("reading it again"), 2)
        self.assertIn("9.9.9", self.listed("releases-trial.json"))


if __name__ == "__main__":
    unittest.main()
