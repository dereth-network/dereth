"""Whether a push of `main` needs CI's jobs, or only releases what CI has already passed.

release-only.py
    Run as the first job of ci.yml. Writes `skip=true` to GITHUB_OUTPUT (else prints it) when the
    push is to `main`, the `preflight` branch's head commit passed the CI workflow, and the pushed
    tree differs from that commit's only in what a release changes:
      - a `version = "..."` line in a Cargo.toml's [package] table;
      - a `version = "..."` line of one of the workspace's own packages (one with no `source`) in a
        Cargo.lock;
      - any CHANGES.md;
      - files added, and only added, under Empyrean's database upgrade fixtures,
        `empyrean/crates/store/tests/fixtures/upgrade/<v>/`, where `<v>` is the version the same
        change gives Empyrean's crates (the [package] version of the Cargo.toml files under
        `empyrean/`, all one version, without a pre-release suffix: `0.5.0-rc.1` keeps its
        fixture in `0.5.0`). With no such version, a fixture is any other change.
    Otherwise `skip=false`, and the jobs run as on any push: another branch, a pull request, a run
    by hand, no `preflight` branch, a preflight whose CI failed, still runs or can't be read, a
    commit that can't be fetched, or any other change. Anything it can't read or decide is a reason
    to run, so it never fails the job.

    Reads GITHUB_EVENT_NAME, GITHUB_REF, GITHUB_SHA, GITHUB_REPOSITORY, GITHUB_API_URL and
    GITHUB_TOKEN (read only: the branch, the CI workflow's runs), and fetches the preflight commit
    into this checkout. Writes nothing else.

Tests: `python3 -I -B -m unittest discover -s .github/workflows -p "test_release_only.py"`.
"""
import json, os, re, subprocess, sys, urllib.error, urllib.request

PREFLIGHT = "preflight"
WORKFLOW = "ci.yml"
SECTION = re.compile(r"^\s*\[\[?\s*([^\]]+?)\s*\]\]?\s*(#.*)?$")
VERSION_LINE = re.compile(r'^\s*version\s*=\s*"[^"\n]*"\s*(#.*)?$')
VERSION_VALUE = re.compile(r'^\s*version\s*=\s*"([^"\n]*)"')
EMPYREAN = "empyrean/"
FIXTURES = "empyrean/crates/store/tests/fixtures/upgrade/"


def sections(text):
    """Each line's table: the `[...]` or `[[...]]` header above it ("" before any), and for a
    `[[package]]` entry of a Cargo.lock, whether that entry has a `source` line."""
    lines = text.split("\n")
    out, table, start = [], "", 0
    sourced = {}
    for i, line in enumerate(lines):
        found = SECTION.match(line)
        if found:
            table, start = found.group(1), i
        elif line.startswith("source ="):
            sourced[start] = True
        out.append((table, start))
    return [(table, sourced.get(start, False)) for table, start in out]


def only_versions(old, new, lock):
    """Whether `new` is `old` with only version lines changed: in a Cargo.toml, the [package]
    table's own; in a Cargo.lock (`lock`), those of packages with no `source`, the workspace's."""
    a, b = old.split("\n"), new.split("\n")
    if len(a) != len(b):
        return False
    where = sections(old)
    for (x, y, (table, sourced)) in zip(a, b, where):
        if x == y:
            continue
        if not (VERSION_LINE.match(x) and VERSION_LINE.match(y)):
            return False
        if lock and (table != "package" or sourced):
            return False
        if not lock and table != "package":
            return False
    return sections(new) == where


def release_change(path, old, new):
    """Whether the change of `path` from `old` to `new` (None: not there) is one a release makes."""
    name = path.rsplit("/", 1)[-1]
    if name == "CHANGES.md":
        return True
    if old is None or new is None:
        return False
    if name == "Cargo.toml":
        return only_versions(old, new, lock=False)
    if name == "Cargo.lock":
        return only_versions(old, new, lock=True)
    return False


def package_version(text):
    """The version a Cargo.toml's [package] table gives, or None."""
    for line, (table, _) in zip(text.split("\n"), sections(text)):
        found = VERSION_VALUE.match(line)
        if table == "package" and found:
            return found.group(1)
    return None


def empyrean_version(changed):
    """The version `changed` gives Empyrean's crates, as its upgrade fixture's folder names it: the
    one new [package] version of the Cargo.toml files under `empyrean/` whose version it moves, its
    pre-release suffix dropped; None when it moves none, or not all to one version."""
    moved = set()
    for path, old, new in changed:
        if not (path.startswith(EMPYREAN) and path.endswith("/Cargo.toml")) or old is None or new is None:
            continue
        before, after = package_version(old), package_version(new)
        if before != after:
            moved.add(after)
    if len(moved) != 1 or None in moved:
        return None
    return moved.pop().split("-")[0]


def others(changed):
    """The paths in `changed`, as (path, old, new), whose change is not one a release makes."""
    fixture = empyrean_version(changed)
    out = []
    for path, old, new in changed:
        if path.startswith(FIXTURES):
            rest = path[len(FIXTURES):].split("/")
            if fixture is not None and old is None and new is not None and len(rest) > 1 \
                    and rest[0] == fixture and all(rest):
                continue
            out.append(path)
        elif not release_change(path, old, new):
            out.append(path)
    return out


def ci_passed(answer, sha):
    """Whether the newest run of the CI workflow on the `preflight` branch at `sha`, in `answer`
    (the API's list of the workflow's runs), finished and succeeded."""
    runs = [r for r in (answer or {}).get("workflow_runs") or []
            if isinstance(r, dict) and r.get("head_sha") == sha and r.get("head_branch") == PREFLIGHT]
    if not runs:
        return False
    newest = max(runs, key=lambda r: (r.get("run_number") or 0, r.get("run_attempt") or 0))
    return newest.get("status") == "completed" and newest.get("conclusion") == "success"


def decide(event, ref, sha, preflight, passed, changes):
    """(skip, why) for a push of `sha` to `ref` by `event`, the preflight branch at `preflight`
    (None: not read), `passed` whether CI passed on it, and `changes` a function that gives the
    changed files between the two as (path, old, new), or None when they can't be read."""
    if event != "push" or ref != "refs/heads/main":
        return False, "not a push of main"
    if not preflight:
        return False, "no preflight commit to compare with"
    if not passed():
        return False, f"CI has not passed on the preflight commit {preflight[:12]}"
    changed = changes()
    if changed is None:
        return False, f"the change since the preflight commit {preflight[:12]} can't be read"
    other = others(changed)
    if other:
        shown = ", ".join(other[:5]) + (f" and {len(other) - 5} more" if len(other) > 5 else "")
        return False, f"{sha[:12]} changes more than a release does since {preflight[:12]}: {shown}"
    return True, (f"{sha[:12]} changes only what a release does (versions, change logs, Empyrean's new "
                  f"upgrade fixture) since the preflight commit {preflight[:12]}, on which CI passed")


# --- Reading GitHub and git -------------------------------------------------------------------------------------------


def api(url, token):
    """GitHub's JSON answer to `url`, or None for any failure."""
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28",
        **({"Authorization": f"Bearer {token}"} if token else {})})
    try:
        with urllib.request.urlopen(request, timeout=30) as r:
            return json.loads(r.read().decode("utf-8"))
    except (urllib.error.URLError, OSError, ValueError):
        return None


def git(*args):
    r = subprocess.run(["git", *args], capture_output=True)
    return r.stdout if r.returncode == 0 else None


def blob(commit, path):
    found = git("show", f"{commit}:{path}")
    return None if found is None else found.decode("utf-8", errors="replace")


def changes_between(old, new):
    """The files that differ between commits `old` and `new`, as (path, old text, new text), with
    `old` fetched first; None when either can't be read."""
    if git("cat-file", "-e", f"{old}^{{commit}}") is None:
        git("fetch", "--no-tags", "--depth=1", "origin", old)
    names = git("diff", "--name-only", "--no-renames", "-z", old, new, "--")
    if names is None:
        return None
    paths = [p for p in names.decode("utf-8", errors="replace").split("\0") if p]
    return [(p, blob(old, p), blob(new, p)) for p in paths]


def preflight_head(base, repo, token):
    """The commit the `preflight` branch is at, or None."""
    branch = api(f"{base}/repos/{repo}/branches/{PREFLIGHT}", token)
    commit = branch.get("commit") if isinstance(branch, dict) else None
    sha = commit.get("sha") if isinstance(commit, dict) else None
    return sha if isinstance(sha, str) and re.fullmatch(r"[0-9a-f]{40}", sha) else None


def main():
    env = os.environ
    repo, token = env.get("GITHUB_REPOSITORY", ""), env.get("GITHUB_TOKEN", "")
    base = env.get("GITHUB_API_URL", "https://api.github.com").rstrip("/")
    event, ref, sha = env.get("GITHUB_EVENT_NAME"), env.get("GITHUB_REF"), env.get("GITHUB_SHA", "")
    try:
        main_push = event == "push" and ref == "refs/heads/main" and repo
        preflight = preflight_head(base, repo, token) if main_push else None

        def passed():
            runs = api(f"{base}/repos/{repo}/actions/workflows/{WORKFLOW}/runs?branch={PREFLIGHT}"
                       f"&head_sha={preflight}&event=push&per_page=100", token)
            return ci_passed(runs if isinstance(runs, dict) else None, preflight)

        skip, why = decide(event, ref, sha, preflight, passed, lambda: changes_between(preflight, sha))
    except Exception as e:  # anything unforeseen runs the jobs
        skip, why = False, f"could not decide ({type(e).__name__}: {e})"
    print(("::notice::CI's jobs are skipped: " if skip else "CI's jobs run: ") + why)
    text = f"skip={'true' if skip else 'false'}\n"
    if env.get("GITHUB_OUTPUT"):
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write(text)
    else:
        print(text, end="")


if __name__ == "__main__":
    sys.exit(main())
