"""Tests for vendored repository integrity checkers (`ralph/check_map.py`,
`ralph/qa_context.py`, and `ralph/expectations.py`).

Verifies both live-repository consistency and exact exit-code semantics on
isolated temporary git repositories.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

REPO_ROOT = Path(__file__).resolve().parent.parent
CHECK_MAP_SCRIPT = REPO_ROOT / "ralph" / "check_map.py"
QA_CONTEXT_SCRIPT = REPO_ROOT / "ralph" / "qa_context.py"
EXPECTATIONS_SCRIPT = REPO_ROOT / "ralph" / "expectations.py"


def _run(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


def _git(cwd: Path, *args: str) -> str:
    proc = _run(["git", "-c", "core.quotepath=false", *args], cwd=cwd)
    if proc.returncode != 0:
        raise AssertionError(f"git {' '.join(args)} failed: {proc.stderr}")
    return proc.stdout.strip()


class _TempGitRepo:
    """Minimal isolated git repository for testing check_map.py exit semantics."""

    def __init__(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="orion_check_map_test_")
        self.root = Path(self._tmp.name)
        _git(self.root, "init", "-b", "main")
        _git(self.root, "config", "user.name", "Orion Test")
        _git(self.root, "config", "user.email", "test@orion.local")
        self.write_file("src/app.py", "def run():\n    return 1\n")
        self.write_file(
            "tests/test_app.py",
            "def test_run_returns_one():\n    assert True\n",
        )
        self.initial_sha = self.commit("initial commit")
        self.write_map(commit_sha=self.initial_sha)
        self.commit("add system map")

    def write_file(self, rel_path: str, content: str) -> None:
        target = self.root / rel_path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8", newline="\n")

    def commit(self, message: str) -> str:
        _git(self.root, "add", ".")
        _git(self.root, "commit", "-m", message)
        return _git(self.root, "rev-parse", "HEAD")

    def write_map(
        self,
        *,
        commit_sha: str,
        files_line: str = "**Files:** `src/app.py`",
        contract_bullet: str = "- returns 1 (`tests/test_app.py::test_run_returns_one`)",
    ) -> None:
        self.write_file(
            "docs/system-map.md",
            f"# System map: Sample\n\n"
            f"Map of commit: `{commit_sha[:12]}` · 2026-12-08\n\n"
            f"## Modules\n\n"
            f"### app: core sample\n\n"
            f"{files_line}\n\n"
            f"**Contract**\n"
            f"{contract_bullet}\n\n"
            f"**Side effects:** none\n",
        )

    def run_check_map(self) -> subprocess.CompletedProcess[str]:
        return _run([sys.executable, str(CHECK_MAP_SCRIPT)], cwd=self.root)

    def cleanup(self) -> None:
        self._tmp.cleanup()


class TestVendoredIntegrityCheckers(unittest.TestCase):
    def test_check_map_and_qa_context_are_vendored_with_no_external_skill_dependency(
        self,
    ) -> None:
        self.assertTrue(
            CHECK_MAP_SCRIPT.is_file(),
            "ralph/check_map.py must be vendored inside ralph/",
        )
        self.assertTrue(
            QA_CONTEXT_SCRIPT.is_file(),
            "ralph/qa_context.py must be vendored inside ralph/",
        )
        check_src = CHECK_MAP_SCRIPT.read_text(encoding="utf-8")
        qa_src = QA_CONTEXT_SCRIPT.read_text(encoding="utf-8")
        for forbidden in ("skills/qa-plan", "skills\\qa-plan", "config/skills", "config\\skills"):
            self.assertNotIn(forbidden, check_src)
            self.assertNotIn(forbidden, qa_src)

        # Running with HOME/USERPROFILE isolated to an empty temp dir proves
        # check_map.py imports sibling qa_context.py with no external skill path.
        with tempfile.TemporaryDirectory(prefix="orion_isolated_home_") as empty_home:
            env = os.environ.copy()
            env["HOME"] = empty_home
            env["USERPROFILE"] = empty_home
            res = subprocess.run(
                [sys.executable, str(CHECK_MAP_SCRIPT)],
                cwd=str(REPO_ROOT),
                env=env,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)

    def test_vendored_check_map_and_expectations_pass_against_live_repo(self) -> None:
        exp_res = _run([sys.executable, str(EXPECTATIONS_SCRIPT), "check"], cwd=REPO_ROOT)
        self.assertEqual(
            exp_res.returncode,
            0,
            f"expectations.py check failed:\n{exp_res.stdout}\n{exp_res.stderr}",
        )

        map_res = _run([sys.executable, str(CHECK_MAP_SCRIPT)], cwd=REPO_ROOT)
        self.assertEqual(
            map_res.returncode,
            0,
            f"ralph/check_map.py failed:\n{map_res.stdout}\n{map_res.stderr}",
        )
        self.assertNotIn("ERROR ", map_res.stdout)

    def test_check_map_fails_on_missing_map_commit_ancestry(self) -> None:
        repo = _TempGitRepo()
        try:
            repo.write_map(commit_sha="deadbeef1234")
            res = repo.run_check_map()
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("not in this branch's history", res.stdout)
        finally:
            repo.cleanup()

    def test_check_map_fails_on_missing_tracked_file_in_module_card(self) -> None:
        repo = _TempGitRepo()
        try:
            repo.write_map(
                commit_sha=repo.initial_sha,
                files_line="**Files:** `src/app.py`, `src/does_not_exist.py`",
            )
            res = repo.run_check_map()
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("doesn't exist", res.stdout)
        finally:
            repo.cleanup()

    def test_check_map_fails_on_missing_cited_test_symbol_and_uncited_claim(
        self,
    ) -> None:
        repo = _TempGitRepo()
        try:
            repo.write_map(
                commit_sha=repo.initial_sha,
                contract_bullet="- returns 1 (`tests/test_app.py::test_nonexistent`)",
            )
            res_missing = repo.run_check_map()
            self.assertNotEqual(res_missing.returncode, 0)
            self.assertIn("cited test not found", res_missing.stdout)

            repo.write_map(
                commit_sha=repo.initial_sha,
                contract_bullet="- returns 1 (`tests/missing_file.py::test_missing`)",
            )
            res_missing_file = repo.run_check_map()
            self.assertNotEqual(res_missing_file.returncode, 0)
            self.assertIn("cited test file doesn't exist", res_missing_file.stdout)

            repo.write_map(
                commit_sha=repo.initial_sha,
                contract_bullet="- returns 1 with no test reference",
            )
            res_uncited = repo.run_check_map()
            self.assertNotEqual(res_uncited.returncode, 0)
            self.assertIn("cites no test", res_uncited.stdout)
        finally:
            repo.cleanup()

    def test_check_map_exits_zero_with_warnings_on_stale_card_and_unmapped_source(
        self,
    ) -> None:
        repo = _TempGitRepo()
        try:
            repo.write_file("src/app.py", "def run():\n    return 2\n")
            repo.write_file("src/unmapped_extra.py", "VALUE = 42\n")
            repo.commit("touch mapped source and add unmapped source")

            res = repo.run_check_map()
            self.assertEqual(
                res.returncode,
                0,
                f"stale cards and unmapped source files must warn (exit 0), not fail:\n{res.stdout}",
            )
            self.assertIn("warn  card 'app' is stale", res.stdout)
            self.assertIn("warn  source files no card covers: src/unmapped_extra.py", res.stdout)
        finally:
            repo.cleanup()

    def test_expectations_check_fails_on_invalid_expectation_pin(self) -> None:
        repo = _TempGitRepo()
        try:
            repo.write_file(
                "docs/expectations.md",
                "# Expectations: Sample\n\n"
                "| ID | Expectation | Decision | Pinned by |\n"
                "|---|---|---|---|\n"
                "| E1 | Sample invariant | preserve | `tests/missing_pin.py` |\n",
            )
            res = _run([sys.executable, str(EXPECTATIONS_SCRIPT), "check"], cwd=repo.root)
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("doesn't exist", res.stdout)
        finally:
            repo.cleanup()


if __name__ == "__main__":
    unittest.main()
