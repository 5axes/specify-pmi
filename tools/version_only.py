"""Whether a change between two commits only moves Specify's own version (a release bump).

A version-only change skips the Rust, UI and browser suites in CI; what a release needs still
runs. It is Specify's version fields moved, plus any documentation: the changelog (a release's
proper entry) and the docs the CI `changes` job runs no suite for. The test is mechanical and
fails closed: any other file, or any changed line in a version file that is not the old version
turned into the new one, makes it an ordinary change.

    python3 tools/version_only.py BASE HEAD    # exit 0 and print "yes" when version-only, else 1
"""

import json
import re
import subprocess
import sys
import tomllib

# The files a bump edits (tools/release_version.py --check-lockstep keeps them in step).
TEXT_FILES = (
    "Cargo.toml",
    "crates/specify-pmi-py/Cargo.toml",
    "crates/specify-pmi-py/pyproject.toml",
    "crates/specify-pmi-wasm/Cargo.toml",
    "ui/package.json",
)
CARGO_LOCK = "Cargo.lock"
NPM_LOCK = "ui/package-lock.json"
CHANGELOG = "CHANGELOG.md"
# Docs a suite reads (as .github/workflows/ci.yml's `changes` job lists them): not free.
CHECKED_DOCS = (
    "README.md", "docs/open.md", "docs/session.md", "docs/answers.md", "docs/design.md",
    "docs/face-names.md", "docs/ids.md", "docs/mcp.md", "docs/process.md", "docs/rule-sources.md",
)
# Our own crates and npm package, whose versions move together.
OUR_CRATES = ("specify-pmi", "specify-pmi-py", "specify-pmi-wasm")
OUR_NPM = "@draftwright/specify-ui"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def show(ref: str, path: str) -> str | None:
    result = subprocess.run(["git", "show", f"{ref}:{path}"], capture_output=True, text=True)
    return result.stdout if result.returncode == 0 else None


def python_version(semver: str) -> str:
    """0.4.0-rc.6 as pyproject spells it (0.4.0rc6); a final version is spelled the same."""
    match = re.fullmatch(r"([0-9]+\.[0-9]+\.[0-9]+)(?:-(alpha|beta|rc)\.([0-9]+))?", semver)
    if match is None:
        raise ValueError(f"unsupported version {semver}")
    base, stage, number = match.groups()
    return base if stage is None else f"{base}{ {'alpha': 'a', 'beta': 'b', 'rc': 'rc'}[stage] }{number}"


# The lines a bump may change: a manifest's own version, and the crates' pin on specify-pmi.
VERSION_LINES = (
    re.compile(r'\s*version\s*=\s*"(?P<v>[^"]+)"\s*'),
    re.compile(r'\s*"version"\s*:\s*"(?P<v>[^"]+)"\s*,?\s*'),
    re.compile(r'\s*specify-pmi\s*=\s*\{.*\bversion\s*=\s*"=(?P<v>[^"]+)".*\}\s*'),
)


def bumped(line: str, old: str, new: str) -> str | None:
    """`line` with the version moved, if it is a version line holding the old version exactly."""
    for pattern in VERSION_LINES:
        match = pattern.fullmatch(line)
        if match and match["v"] in (old, python_version(old)):
            value = new if match["v"] == old else python_version(new)
            return line[: match.start("v")] + value + line[match.end("v") :]
    return None


def text_only_bumped(before: str, after: str, old: str, new: str) -> bool:
    """Line for line, `after` is `before` with the version moved, and at least one line moved."""
    a, b = before.splitlines(), after.splitlines()
    if len(a) != len(b):
        return False
    changed = False
    for x, y in zip(a, b):
        if x == y:
            continue
        if bumped(x, old, new) != y:
            return False
        changed = True
    return changed


def cargo_lock_only_bumped(before: str, after: str, old: str, new: str) -> bool:
    a, b = tomllib.loads(before), tomllib.loads(after)
    for package in a.get("package", []):
        if package.get("name") in OUR_CRATES and package.get("version") == old:
            package["version"] = new
    return a == b


def npm_lock_only_bumped(before: str, after: str, old: str, new: str) -> bool:
    a, b = json.loads(before), json.loads(after)
    if a.get("name") == OUR_NPM and a.get("version") == old:
        a["version"] = new
    root = a.get("packages", {}).get("")
    if root and root.get("name") == OUR_NPM and root.get("version") == old:
        root["version"] = new
    return a == b


def free_doc(path: str) -> bool:
    """Documentation a release bump may change: the changelog, and docs no suite reads."""
    if path == CHANGELOG:
        return True
    if path in CHECKED_DOCS:
        return False
    return path.startswith(("docs/", "proposals/")) or ("/" not in path and path.endswith(".md"))


def version_only(base: str, head: str) -> tuple[bool, str]:
    files = [f for f in git("diff", "--name-only", "--no-renames", f"{base}..{head}").splitlines() if f]
    if not files:
        return False, "no change"
    old_manifest, new_manifest = show(base, "Cargo.toml"), show(head, "Cargo.toml")
    if old_manifest is None or new_manifest is None:
        return False, "no Cargo.toml"
    old = tomllib.loads(old_manifest)["package"]["version"]
    new = tomllib.loads(new_manifest)["package"]["version"]
    if old == new:
        return False, "the version did not move"
    # Every version file moves: one left behind is a broken bump, not a release (the lockstep
    # check reads only Cargo.toml and pyproject.toml).
    missing = [p for p in (*TEXT_FILES, CARGO_LOCK, NPM_LOCK) if p not in files]
    if missing:
        return False, f"{', '.join(missing)} not bumped"
    for path in files:
        if free_doc(path):
            continue
        before, after = show(base, path), show(head, path)
        if before is None or after is None:
            return False, f"{path} added or removed"
        if path in TEXT_FILES:
            ok = text_only_bumped(before, after, old, new)
        elif path == CARGO_LOCK:
            ok = cargo_lock_only_bumped(before, after, old, new)
        elif path == NPM_LOCK:
            ok = npm_lock_only_bumped(before, after, old, new)
        else:
            return False, f"{path} is not a version file"
        if not ok:
            return False, f"{path} changes more than the version"
    return True, f"{old} -> {new}"


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    ok, why = version_only(sys.argv[1], sys.argv[2])
    print(("yes: " if ok else "no: ") + why)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
