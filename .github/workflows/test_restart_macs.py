"""Tests of restart-macs.py: that a Mac job GitHub had no machine for is started again, and nothing
else is.

    python3 -I -B -m unittest discover -s .github/workflows -p "test_restart_macs.py"
"""
import contextlib, http.server, importlib.util, io, json, threading, unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("restart_macs", HERE / "restart-macs.py")
rm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rm)

# GitHub's own notes on a job that waited in vain, on one a person cancelled, and on one a newer push
# replaced.
NO_MAC = ["The job was not acquired by Runner of type hosted even after multiple attempts",
          "Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times."]
BY_HAND = ["The run was canceled by @someone."]
REPLACED = ["Canceling since a higher priority waiting request for ci-refs/heads/preflight exists"]


def run(attempt=1, status="completed", conclusion="failure"):
    return {"id": 7, "run_attempt": attempt, "status": status, "conclusion": conclusion}


def job(name, conclusion="success", id=1, label="ubuntu-latest", runner=12, steps=11):
    return {"id": id, "name": name, "status": "completed", "conclusion": conclusion, "labels": [label],
            "runner_id": runner, "steps": [{"number": n} for n in range(steps)]}


def no_mac(id=9):
    return job("package (aarch64-apple-darwin)", "cancelled", id, "macos-latest", 0, 0)


# A release as GitHub leaves it when no Mac came: the other systems built, and what waits for all of
# them skipped.
RELEASE = [job("the version"), job("package (x86_64-pc-windows-msvc)", label="windows-latest"), no_mac(),
           job("gather the release", "skipped", runner=None, steps=0),
           job("draft the GitHub release", "skipped", runner=None, steps=0)]


class Decide(unittest.TestCase):
    def decide(self, jobs=RELEASE, notes=NO_MAC, **of_run):
        return rm.decide(run(**of_run), jobs, lambda job: notes)

    def test_a_mac_job_github_had_no_machine_for_is_started_again(self):
        job, why = self.decide()
        self.assertEqual(job["id"], 9, why)
        self.assertIn("try 2 of 6", why)
        self.assertEqual(self.decide(conclusion="cancelled")[0]["id"], 9, "however the run's own end is named")

    def test_it_is_started_again_five_times_and_no_more(self):
        self.assertEqual([self.decide(attempt=n)[0] is not None for n in range(1, 9)], [True] * 5 + [False] * 3)

    def test_a_run_with_any_real_failure_is_left_alone(self):
        for conclusion in ["failure", "cancelled", "timed_out", "startup_failure"]:
            broken = [*RELEASE, job("package (x86_64-unknown-linux-gnu)", conclusion)]
            self.assertIsNone(self.decide(jobs=broken)[0], conclusion)

    def test_a_mac_job_that_ran_is_left_alone_however_it_ended(self):
        for conclusion in ["failure", "cancelled", "timed_out"]:
            ran = job("package (aarch64-apple-darwin)", conclusion, 9, "macos-latest")
            self.assertIsNone(self.decide(jobs=[ran])[0], conclusion)

    def test_a_job_somebody_or_a_newer_push_cancelled_while_it_waited_is_left_alone(self):
        for notes in [BY_HAND, REPLACED, [], [None]]:
            self.assertIsNone(self.decide(notes=notes)[0], notes)

    def test_another_system_s_job_without_a_machine_is_left_alone(self):
        self.assertIsNone(self.decide(jobs=[job("tests", "cancelled", 9, "windows-latest", 0, 0)])[0])

    def test_a_run_that_passed_or_still_runs_is_left_alone(self):
        self.assertIsNone(self.decide(conclusion="success", jobs=[job("tests")])[0])
        self.assertIsNone(self.decide(status="in_progress", conclusion=None)[0])


class Script(unittest.TestCase):
    """The whole script against a stand-in for GitHub."""

    def restart(self, answers, run_id="7"):
        calls = []

        class Handler(http.server.BaseHTTPRequestHandler):
            def answer(self):
                calls.append((self.command, self.path, self.headers.get("Authorization")))
                status, body = answers.get((self.command, self.path.split("?")[0]), (404, {"message": "Not Found"}))
                data = json.dumps(body).encode()
                self.send_response(status)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            do_GET = do_POST = answer

            def log_message(self, *args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            said = io.StringIO()
            with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
                code = rm.main([run_id], {"GITHUB_API_URL": f"http://127.0.0.1:{server.server_port}",
                                          "GITHUB_REPOSITORY": "o/r", "GITHUB_TOKEN": "t"})
        finally:
            server.shutdown()
            server.server_close()
        return code, said.getvalue(), calls

    ANSWERS = {("GET", "/repos/o/r/actions/runs/7"): (200, run()),
               ("GET", "/repos/o/r/actions/runs/7/jobs"): (200, {"total_count": len(RELEASE), "jobs": RELEASE}),
               ("GET", "/repos/o/r/check-runs/9/annotations"): (200, [{"message": m} for m in NO_MAC]),
               ("POST", "/repos/o/r/actions/jobs/9/rerun"): (201, {})}

    def test_it_starts_that_one_job_again_and_says_so(self):
        code, said, calls = self.restart(self.ANSWERS)
        self.assertEqual(code, 0, said)
        self.assertIn("::notice::GitHub had no Mac for package (aarch64-apple-darwin)", said)
        self.assertEqual([c for c in calls if c[0] == "POST"], [("POST", "/repos/o/r/actions/jobs/9/rerun", "Bearer t")])

    def test_it_starts_nothing_when_the_run_passed(self):
        code, said, calls = self.restart({**self.ANSWERS, ("GET", "/repos/o/r/actions/runs/7"): (200, run(conclusion="success"))})
        self.assertEqual(code, 0, said)
        self.assertFalse([c for c in calls if c[0] == "POST"], said)

    def test_a_refusal_fails_the_job_and_shows_what_github_said(self):
        refused = {**self.ANSWERS, ("POST", "/repos/o/r/actions/jobs/9/rerun"): (403, {"message": "Resource not accessible"})}
        code, said, _ = self.restart(refused)
        self.assertEqual(code, 1)
        self.assertIn("403", said)
        self.assertIn("Resource not accessible", said)

    def test_anything_but_a_run_s_number_is_refused_before_asking(self):
        for bad in ["", "7/jobs", "../7"]:
            code, _, calls = self.restart(self.ANSWERS, bad)
            self.assertEqual((code, calls), (2, []), bad)


if __name__ == "__main__":
    unittest.main()
