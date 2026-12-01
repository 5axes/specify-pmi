"""tools/version_only.py: a version-only bump qualifies; any other changed line does not."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import version_only

OLD, NEW = "0.4.0-rc.5", "0.4.0-rc.6"


def files(version: str) -> dict[str, str]:
    py = version_only.python_version(version)
    return {
        "Cargo.toml": f'[package]\nname = "specify-pmi"\nversion = "{version}"\n\n[dependencies]\nserde = "1"\n',
        "crates/specify-pmi-py/Cargo.toml": f'[package]\nname = "specify-pmi-py"\nversion = "{version}"\n\n[dependencies]\nspecify-pmi = {{ path = "../..", version = "={version}" }}\n',
        "crates/specify-pmi-py/pyproject.toml": f'[project]\nname = "specify-pmi"\nversion = "{py}"\n',
        "crates/specify-pmi-wasm/Cargo.toml": f'[package]\nname = "specify-pmi-wasm"\nversion = "{version}"\n',
        "ui/package.json": json.dumps({"name": "@draftwright/specify-ui", "version": version}, indent=2) + "\n",
        "ui/package-lock.json": json.dumps({
            "name": "@draftwright/specify-ui", "version": version, "lockfileVersion": 3,
            "packages": {"": {"name": "@draftwright/specify-ui", "version": version},
                         "node_modules/three": {"version": "0.180.0"}},
        }, indent=2) + "\n",
        "Cargo.lock": (
            f'version = 4\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n\n'
            f'[[package]]\nname = "specify-pmi"\nversion = "{version}"\n\n'
            f'[[package]]\nname = "specify-pmi-py"\nversion = "{version}"\n'
        ),
        "CHANGELOG.md": "# Changelog\n\n## Unreleased\n\n- A change.\n\n## 0.3.0\n\n- Before.\n",
        "src/lib.rs": "pub fn f() {}\n",
    }


class VersionOnly(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.cwd = os.getcwd()
        os.chdir(self.dir.name)
        self.git("init", "-q")
        self.git("config", "user.email", "t@example.com")
        self.git("config", "user.name", "t")
        self.commit(files(OLD))
        self.base = self.git("rev-parse", "HEAD").strip()

    def tearDown(self):
        os.chdir(self.cwd)
        self.dir.cleanup()

    def git(self, *args):
        return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout

    def commit(self, contents):
        for path, text in contents.items():
            Path(path).parent.mkdir(parents=True, exist_ok=True)
            Path(path).write_text(text)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "c", "--allow-empty")
        return self.git("rev-parse", "HEAD").strip()

    def check(self, contents):
        return version_only.version_only(self.base, self.commit(contents))

    def test_a_version_bump_qualifies(self):
        ok, why = self.check(files(NEW))
        self.assertTrue(ok, why)

    def test_a_release_changelog_entry_and_free_docs_qualify(self):
        bump = files(NEW)
        bump["CHANGELOG.md"] = bump["CHANGELOG.md"].replace(
            "## Unreleased\n\n- A change.", f"## {NEW}\n\nWhat is new, consolidated.\n\n- A change.\n- Known: one.")
        bump["docs/release.md"] = "Notes.\n"
        ok, why = self.check(bump)
        self.assertTrue(ok, why)

    def test_docs_a_suite_reads_do_not(self):
        for path in ("README.md", "docs/session.md"):
            with self.subTest(path=path):
                self.git("reset", "-q", "--hard", self.base)
                bump = files(NEW)
                bump[path] = "Changed.\n"
                ok, why = self.check(bump)
                self.assertFalse(ok)
                self.assertIn(path, why)

    def test_one_extra_line_in_a_version_file_does_not(self):
        bump = files(NEW)
        bump["Cargo.toml"] = bump["Cargo.toml"].replace('serde = "1"', 'serde = "1.0.200"')
        ok, why = self.check(bump)
        self.assertFalse(ok)
        self.assertIn("Cargo.toml", why)

    def test_another_file_does_not(self):
        bump = files(NEW)
        bump["src/lib.rs"] = "pub fn f() { }\n"
        ok, why = self.check(bump)
        self.assertFalse(ok)
        self.assertIn("src/lib.rs", why)

    def test_a_dependency_moved_in_a_lockfile_does_not(self):
        bump = files(NEW)
        bump["Cargo.lock"] = bump["Cargo.lock"].replace('version = "1.0.0"', 'version = "1.0.1"')
        self.assertFalse(self.check(bump)[0])
        bump = files(NEW)
        bump["ui/package-lock.json"] = bump["ui/package-lock.json"].replace("0.180.0", "0.181.0")
        self.assertFalse(self.check(bump)[0])

    def test_no_version_move_does_not(self):
        same = files(OLD)
        same["Cargo.toml"] = same["Cargo.toml"].replace('serde = "1"', 'serde = "1.0.200"')
        self.assertFalse(self.check(same)[0])

    def test_a_version_file_left_behind_does_not(self):
        # The lockstep check reads only Cargo.toml and pyproject.toml: the UI's version would slip.
        bump = files(NEW)
        bump["ui/package.json"] = files(OLD)["ui/package.json"]
        bump["ui/package-lock.json"] = files(OLD)["ui/package-lock.json"]
        ok, why = self.check(bump)
        self.assertFalse(ok)
        self.assertIn("ui/package.json", why)

    def test_a_dependency_at_our_version_does_not_move_with_it(self):
        base = files(OLD)
        base["Cargo.toml"] = base["Cargo.toml"].replace('serde = "1"', f'serde = "{OLD}"')
        self.git("reset", "-q", "--hard", self.base)
        self.base = self.commit(base)
        bump = files(NEW)
        bump["Cargo.toml"] = bump["Cargo.toml"].replace('serde = "1"', f'serde = "{NEW}"')
        ok, why = self.check(bump)
        self.assertFalse(ok)
        self.assertIn("Cargo.toml", why)

    def test_the_docs_a_suite_reads_are_the_ci_jobs(self):
        # .github/workflows/ci.yml's `changes` job names the docs a suite reads; a doc named there
        # must not be free here, or a change to it would skip the suite that reads it.
        import re
        workflow = (Path(self.cwd).parent / ".github/workflows/ci.yml")
        if not workflow.is_file():
            workflow = Path(self.cwd) / ".github/workflows/ci.yml"
        named = set(re.findall(r"(?<![\w/.-])((?:docs/)?[\w.-]+\.md)(?=[|)])", workflow.read_text()))
        named.discard("CHANGELOG.md")
        self.assertTrue(named, "found the changes job's doc list")
        self.assertEqual(sorted(named - set(version_only.CHECKED_DOCS)), [])

if __name__ == "__main__":
    unittest.main()
