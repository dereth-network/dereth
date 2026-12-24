#!/usr/bin/env python3
"""Start a run's Mac job again when GitHub had no Mac to give it.

    python3 -I -B restart-macs.py <run id>

GitHub gives up on a job it finds no machine for after about 15 minutes: the job ends `cancelled`
with no runner and no steps, and a note on it says it "was not acquired by Runner". This starts that
job, and the jobs that wait for it, again, when nothing else in the run went wrong. Anything else is
left alone: a job that ran and failed, a run somebody cancelled, one a newer push replaced, and a run
already tried MAX_ATTEMPTS times.

Run by restart-macs.yml each time a workflow that needs a Mac finishes, which a restarted run does
again. It uses only the standard library, and GITHUB_REPOSITORY, GITHUB_API_URL and GITHUB_TOKEN from
its environment.
"""
import json, os, sys, urllib.error, urllib.request

# The first try and five more: a Mac that has not come in two hours will not come by asking.
MAX_ATTEMPTS = 6
# What GitHub's note on the job says, and says of no other end.
NOT_ACQUIRED = "not acquired by Runner"
FINE = ("success", "skipped", "neutral")


def never_started(job):
    """Whether `job` is a Mac's that ended before any machine took it."""
    return (job.get("status") == "completed" and job.get("conclusion") not in FINE
            and not job.get("runner_id") and not job.get("steps")
            and any(str(label).startswith("macos") for label in job.get("labels") or []))


def decide(run, jobs, notes):
    """(the job to start again or None, why), for `run` and its newest attempt's `jobs`; `notes` gives
    the messages GitHub left on a job."""
    if run.get("status") != "completed":
        return None, f"the run is {run.get('status')}"
    if run.get("conclusion") in FINE:
        return None, f"the run ended in {run.get('conclusion')}"
    waiting = [j for j in jobs if never_started(j)]
    other = [j for j in jobs if j.get("conclusion") not in FINE and j not in waiting]
    if other:
        return None, "it is not only a Mac: " + ", ".join(f"{j.get('name')} {j.get('conclusion')}" for j in other)
    if len(waiting) != 1:
        return None, f"{len(waiting)} Mac jobs never started, and one can be started again"
    job = waiting[0]
    if not any(NOT_ACQUIRED in (note or "") for note in notes(job)):
        return None, f"{job.get('name')} was cancelled, not short of a Mac"
    attempt = run.get("run_attempt") or 1
    if attempt >= MAX_ATTEMPTS:
        return None, f"{job.get('name')} has had no Mac in {attempt} tries; start it by hand when GitHub has some"
    return job, f"GitHub had no Mac for {job.get('name')}: starting it again, try {attempt + 1} of {MAX_ATTEMPTS}"


class GitHub:
    def __init__(self, env):
        self.base = f"{env.get('GITHUB_API_URL', 'https://api.github.com').rstrip('/')}/repos/{env['GITHUB_REPOSITORY']}"
        self.token = env.get("GITHUB_TOKEN", "")

    def call(self, path, method="GET"):
        request = urllib.request.Request(f"{self.base}{path}", method=method, headers={
            "Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28",
            **({"Authorization": f"Bearer {self.token}"} if self.token else {})})
        with urllib.request.urlopen(request, timeout=30) as r:
            body = r.read().decode("utf-8")
            return json.loads(body) if body.strip() else None

    def run(self, run):
        return self.call(f"/actions/runs/{run}")

    def jobs(self, run):
        found, page = [], 1
        while True:
            answer = self.call(f"/actions/runs/{run}/jobs?filter=latest&per_page=100&page={page}")
            found += answer["jobs"]
            if not answer["jobs"] or len(found) >= answer["total_count"]:
                return found
            page += 1

    def notes(self, job):
        return [note.get("message") for note in self.call(f"/check-runs/{job['id']}/annotations")]

    def start_again(self, job):
        self.call(f"/actions/jobs/{job['id']}/rerun", method="POST")


def main(argv, env):
    if len(argv) != 1 or not argv[0].isdigit():
        print("usage: restart-macs.py <run id>", file=sys.stderr)
        return 2
    github = GitHub(env)
    try:
        job, why = decide(github.run(argv[0]), github.jobs(argv[0]), github.notes)
        if job is not None:
            github.start_again(job)
    except urllib.error.HTTPError as e:
        print(f"::error::GitHub answered {e.code} for {e.url}: {e.read().decode('utf-8', 'replace')[:300]}")
        return 1
    except (OSError, ValueError, KeyError, TypeError) as e:
        print(f"::error::GitHub's answer for run {argv[0]} could not be read ({type(e).__name__}: {e})")
        return 1
    print(f"::notice::{why}" if job is not None else f"Not started again: {why}.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
