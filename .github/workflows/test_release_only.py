"""Tests of release-only.py: which pushes of `main` skip CI's jobs, and that anything else runs them.

    python3 -I -B -m unittest discover -s .github/workflows -p "test_release_only.py"
"""
import importlib.util, json, os, shutil, subprocess, sys, tempfile, unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("release_only", HERE / "release-only.py")
ro = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ro)

# A crate's manifest and a lock with the workspace's own package and a registry one, as a release
# finds them, and as it leaves them.
MANIFEST = """[package]
name = "dereth-client"
version = "0.5.1"
edition = "2021"
rust-version = "1.90"

[dependencies]
serde = { version = "1.0.200", features = ["derive"] }
dereth-core = { path = "../core" }
"""
LOCK = """version = 4

[[package]]
name = "dereth-client"
version = "0.5.1"
dependencies = [
 "serde",
]

[[package]]
name = "serde"
version = "1.0.200"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "00"
"""
CHANGES = "# Changes\n\n## Unreleased\n\n- Fixed a thing.\n"
RELEASED_CHANGES = "# Changes\n\n## Unreleased\n\n## 0.5.2 (2026-12-03)\n\n- Fixed a thing.\n"


def bumped(text, old="0.5.1", new="0.5.2"):
    return text.replace(f'version = "{old}"', f'version = "{new}"', 1)


A, B = "a" * 40, "b" * 40


class Changes(unittest.TestCase):
    def test_a_release_s_own_changes_are_its_version_lines_and_change_logs(self):
        self.assertTrue(ro.release_change("dereth/client/Cargo.toml", MANIFEST, bumped(MANIFEST)))
        self.assertTrue(ro.release_change("Cargo.lock", LOCK, bumped(LOCK)))
        self.assertTrue(ro.release_change("dereth/CHANGES.md", CHANGES, RELEASED_CHANGES))
        self.assertTrue(ro.release_change("yalain/CHANGES.md", None, CHANGES))

    def test_any_other_line_or_file_is_not(self):
        cases = [
            ("dereth/client/Cargo.toml", MANIFEST, MANIFEST.replace('"1.0.200"', '"1.0.201"')),
            ("dereth/client/Cargo.toml", MANIFEST, MANIFEST.replace('"1.90"', '"1.91"')),
            ("dereth/client/Cargo.toml", MANIFEST, MANIFEST + "\n[features]\n"),
            ("dereth/client/Cargo.toml", MANIFEST, MANIFEST.replace('version = "0.5.1"', "version.workspace = true")),
            ("Cargo.lock", LOCK, LOCK.replace('version = "1.0.200"', 'version = "1.0.201"')),
            ("Cargo.lock", LOCK, LOCK.replace('checksum = "00"', 'checksum = "01"')),
            ("Cargo.lock", LOCK, LOCK.replace(' "serde",\n', ' "serde",\n "toml",\n')),
            ("dereth/client/Cargo.toml", None, MANIFEST),
            ("dereth/client/Cargo.toml", MANIFEST, None),
            ("dereth/client/src/main.rs", "fn main() {}\n", "fn main() { }\n"),
            ("empyrean/crates/store/tests/fixtures/upgrade/0.5.2/world.sql", None, "--\n"),
            ("dereth/CHANGES.md.orig", "", "x"),
        ]
        for path, old, new in cases:
            self.assertFalse(ro.release_change(path, old, new), f"{path}: {new!r}")

    def test_a_version_line_outside_the_package_table_is_not(self):
        workspace = '[workspace.package]\nversion = "0.5.1"\n'
        self.assertFalse(ro.release_change("Cargo.toml", workspace, bumped(workspace)))


class Preflight(unittest.TestCase):
    def run_(self, number, status, conclusion, sha=A, branch="preflight"):
        return {"run_number": number, "head_sha": sha, "head_branch": branch, "status": status,
                "conclusion": conclusion}

    def test_the_newest_ci_run_on_the_preflight_commit_decides(self):
        ok = self.run_(10, "completed", "success")
        self.assertTrue(ro.ci_passed({"workflow_runs": [ok]}, A))
        self.assertTrue(ro.ci_passed({"workflow_runs": [self.run_(9, "completed", "cancelled"), ok]}, A))
        self.assertFalse(ro.ci_passed({"workflow_runs": [ok, self.run_(11, "completed", "failure")]}, A))
        self.assertFalse(ro.ci_passed({"workflow_runs": [ok, self.run_(11, "in_progress", None)]}, A))

    def test_no_run_another_commit_s_or_branch_s_and_no_answer_have_not_passed(self):
        for answer in [None, {}, {"workflow_runs": []}, {"workflow_runs": None},
                       {"workflow_runs": [self.run_(10, "completed", "success", sha=B)]},
                       {"workflow_runs": [self.run_(10, "completed", "success", branch="main")]},
                       {"message": "Not Found"}]:
            self.assertFalse(ro.ci_passed(answer, A), answer)


class Decide(unittest.TestCase):
    RELEASE = [("dereth/client/Cargo.toml", MANIFEST, bumped(MANIFEST)), ("Cargo.lock", LOCK, bumped(LOCK)),
               ("dereth/CHANGES.md", CHANGES, RELEASED_CHANGES)]
    ORDINARY = RELEASE + [("dereth/client/src/main.rs", "fn main() {}\n", "fn main() { run() }\n")]

    def decide(self, event="push", ref="refs/heads/main", preflight=A, passed=True, changes=RELEASE):
        return ro.decide(event, ref, B, preflight, lambda: passed, lambda: changes)

    def test_a_release_push_of_main_after_a_passed_preflight_skips(self):
        skip, why = self.decide()
        self.assertTrue(skip, why)
        self.assertTrue(self.decide(changes=[])[0], "a ship with no release pushes the preflight commit itself")

    def test_everything_else_runs(self):
        for kwargs in [dict(event="pull_request"), dict(event="workflow_dispatch"), dict(ref="refs/heads/landed"),
                       dict(ref="refs/heads/preflight"), dict(preflight=None), dict(passed=False),
                       dict(changes=None), dict(changes=self.ORDINARY)]:
            skip, why = self.decide(**kwargs)
            self.assertFalse(skip, f"{kwargs}: {why}")

    def test_an_ordinary_push_names_what_else_it_changed(self):
        self.assertIn("dereth/client/src/main.rs", self.decide(changes=self.ORDINARY)[1])


STORE = MANIFEST.replace("dereth-client", "empyrean-store").replace("0.5.1", "0.4.1")
SERVER = MANIFEST.replace("dereth-client", "empyrean-server").replace("0.5.1", "0.4.1")
FIXTURE = "empyrean/crates/store/tests/fixtures/upgrade/"


class Fixture(unittest.TestCase):
    """An Empyrean release, which adds its database upgrade fixture beside the version."""

    def release(self, new="0.4.2", files=("auth.sqlite", "expected.json", "shard.sqlite"), at=None):
        at = at or new.split("-")[0]
        return ([("empyrean/crates/store/Cargo.toml", STORE, bumped(STORE, "0.4.1", new)),
                 ("empyrean/server/Cargo.toml", SERVER, bumped(SERVER, "0.4.1", new)),
                 ("Cargo.lock", LOCK, bumped(LOCK)), ("empyrean/CHANGES.md", CHANGES, RELEASED_CHANGES)]
                + [(f"{FIXTURE}{at}/{f}", None, "data") for f in files])

    def test_the_fixture_of_the_version_the_release_gives_empyrean_is_its_own(self):
        self.assertEqual(ro.others(self.release()), [])
        self.assertEqual(ro.empyrean_version(self.release()), "0.4.2")
        self.assertEqual(ro.others(self.release("0.5.0-rc.1")), [], "a pre-release's is its release's")

    def test_any_other_fixture_change_is_not(self):
        bumps = self.release(files=())
        cases = {
            "another version's": self.release(at="0.4.1"),
            "one modified": bumps + [(f"{FIXTURE}0.4.2/expected.json", "{}", "{ }")],
            "one deleted": bumps + [(f"{FIXTURE}0.4.2/expected.json", "{}", None)],
            "an older release's modified": self.release() + [(f"{FIXTURE}0.4.1/expected.json", "{}", "{ }")],
            "a file beside the folders": bumps + [(f"{FIXTURE}README.md", None, "x")],
            "a file in another folder": self.release() + [("empyrean/crates/store/tests/fixtures/0.4.2/x", None, "x")],
            "no version moved": [(f"{FIXTURE}0.4.2/auth.sqlite", None, "data")],
            "two versions": [("empyrean/crates/store/Cargo.toml", STORE, bumped(STORE, "0.4.1", "0.4.2")),
                             ("empyrean/server/Cargo.toml", SERVER, bumped(SERVER, "0.4.1", "0.4.3")),
                             (f"{FIXTURE}0.4.2/auth.sqlite", None, "data")],
            "another product's version": [("dereth/client/Cargo.toml", MANIFEST, bumped(MANIFEST, "0.5.1", "0.4.2")),
                                          (f"{FIXTURE}0.4.2/auth.sqlite", None, "data")],
        }
        for what, changed in cases.items():
            self.assertNotEqual(ro.others(changed), [], what)
            self.assertFalse(ro.decide("push", "refs/heads/main", B, A, lambda: True, lambda: changed)[0], what)


def git_env():
    return {**os.environ, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid"}


class Commits(unittest.TestCase):
    """A preflighted commit and a release made on it, in a repository of their own."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="release-only-"))
        self.was = os.getcwd()
        self.env = git_env()
        self.git("init", "-q", "-b", "main")
        self.write({"Cargo.toml": MANIFEST, "Cargo.lock": LOCK, "CHANGES.md": CHANGES, "src/main.rs": "fn main() {}\n"})
        self.preflight = self.commit("work")
        os.chdir(self.root)

    def tearDown(self):
        os.chdir(self.was)
        shutil.rmtree(self.root, ignore_errors=True)

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.root, env=self.env, check=True, capture_output=True,
                              text=True).stdout.strip()

    def write(self, files):
        for name, text in files.items():
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text(text, encoding="utf-8", newline="\n")

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", message)
        return self.git("rev-parse", "HEAD")

    def decide(self, sha):
        return ro.decide("push", "refs/heads/main", sha, self.preflight, lambda: True,
                         lambda: ro.changes_between(self.preflight, sha))

    def test_a_release_commit_on_the_preflight_commit_skips(self):
        self.write({"Cargo.toml": bumped(MANIFEST), "Cargo.lock": bumped(LOCK), "CHANGES.md": RELEASED_CHANGES})
        skip, why = self.decide(self.commit("Dereth 0.5.2"))
        self.assertTrue(skip, why)

    def test_an_empyrean_release_with_its_upgrade_fixture_skips_and_a_changed_older_fixture_runs(self):
        self.write({"empyrean/crates/store/Cargo.toml": STORE, f"{FIXTURE}0.4.1/expected.json": "{}"})
        self.preflight = self.commit("work")
        self.write({"empyrean/crates/store/Cargo.toml": bumped(STORE, "0.4.1", "0.4.2"),
                    "Cargo.lock": bumped(LOCK), "CHANGES.md": RELEASED_CHANGES,
                    f"{FIXTURE}0.4.2/expected.json": "{}", f"{FIXTURE}0.4.2/auth.sqlite": "SQLite format 3\0"})
        skip, why = self.decide(self.commit("Empyrean 0.4.2"))
        self.assertTrue(skip, why)
        self.write({f"{FIXTURE}0.4.1/expected.json": "{ }"})
        skip, why = self.decide(self.commit("Empyrean 0.4.2: its fixture"))
        self.assertFalse(skip, why)
        self.assertIn(f"{FIXTURE}0.4.1/expected.json", why)

    def test_an_ordinary_commit_runs(self):
        self.write({"Cargo.toml": bumped(MANIFEST), "src/main.rs": "fn main() { run() }\n"})
        skip, why = self.decide(self.commit("fix: run"))
        self.assertFalse(skip, why)
        self.assertIn("src/main.rs", why)

    def test_a_commit_that_can_t_be_read_runs(self):
        skip, why = ro.decide("push", "refs/heads/main", "c" * 40, self.preflight, lambda: True,
                              lambda: ro.changes_between(self.preflight, "c" * 40))
        self.assertFalse(skip, why)


class Script(unittest.TestCase):
    def test_a_pull_request_writes_skip_false_without_asking_anything(self):
        root = Path(tempfile.mkdtemp(prefix="release-only-"))
        try:
            out = root / "output"
            env = {**git_env(), "GITHUB_OUTPUT": str(out), "GITHUB_EVENT_NAME": "pull_request",
                   "GITHUB_REF": "refs/pull/1/merge", "GITHUB_SHA": B, "GITHUB_REPOSITORY": "o/r",
                   "GITHUB_API_URL": "http://127.0.0.1:9"}
            r = subprocess.run([sys.executable, "-I", "-B", str(HERE / "release-only.py")], cwd=root, env=env,
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertEqual(out.read_text(encoding="utf-8"), "skip=false\n")
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def test_a_push_of_main_github_won_t_answer_for_writes_skip_false(self):
        root = Path(tempfile.mkdtemp(prefix="release-only-"))
        try:
            out = root / "output"
            env = {**git_env(), "GITHUB_OUTPUT": str(out), "GITHUB_EVENT_NAME": "push",
                   "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": B, "GITHUB_REPOSITORY": "o/r",
                   "GITHUB_API_URL": "http://127.0.0.1:9"}
            r = subprocess.run([sys.executable, "-I", "-B", str(HERE / "release-only.py")], cwd=root, env=env,
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertEqual(out.read_text(encoding="utf-8"), "skip=false\n")
            self.assertIn("no preflight commit", r.stdout)
        finally:
            shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
