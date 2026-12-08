"""Unit and integration tests for Module 2: Release Bundle Verification CLI.

Exercises `scripts/release_verify.py` exclusively through its public CLI
interface on isolated temporary bundle fixtures.
"""

from __future__ import annotations

import json
import os
import stat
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
RELEASE_VERIFY_SCRIPT = REPO_ROOT / "scripts" / "release_verify.py"
CHECK_MAP_SCRIPT = REPO_ROOT / "ralph" / "check_map.py"


def _run_cli(
    *args: str,
    cwd: Path = REPO_ROOT,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(RELEASE_VERIFY_SCRIPT), *args],
        cwd=str(cwd),
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


def _create_macos_bundle_fixture(
    bundle_dir: Path,
    *,
    dmg_name: str | None = "Orion_0.5.0_aarch64.dmg",
    dmg_bytes: bytes = b"fake-dmg-payload-bytes",
    app_name: str | None = "Orion.app",
    extra_files: dict[str, bytes] | None = None,
) -> Path:
    bundle_dir.mkdir(parents=True, exist_ok=True)
    if dmg_name is not None:
        dmg_dir = bundle_dir / "dmg"
        dmg_dir.mkdir(parents=True, exist_ok=True)
        (dmg_dir / dmg_name).write_bytes(dmg_bytes)
    if app_name is not None:
        app_binary = bundle_dir / "macos" / app_name / "Contents" / "MacOS" / "Orion"
        app_binary.parent.mkdir(parents=True, exist_ok=True)
        app_binary.write_bytes(b"fake-macho-binary")
    if extra_files:
        for rel_path, data in extra_files.items():
            target = bundle_dir / rel_path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
    return bundle_dir


def _write_mock_codesign_script(
    directory: Path,
    *,
    exit_code: int = 0,
    stderr_msg: str = "",
    log_path: Path | None = None,
) -> Path:
    script = directory / "mock_codesign.py"
    log_code = (
        f"Path({str(log_path)!r}).write_text(json.dumps(sys.argv[1:]), encoding='utf-8')\n"
        if log_path is not None
        else ""
    )
    script.write_text(
        "import json, sys\n"
        "from pathlib import Path\n"
        f"{log_code}"
        f"if {stderr_msg!r}:\n"
        f"    print({stderr_msg!r}, file=sys.stderr)\n"
        f"sys.exit({exit_code})\n",
        encoding="utf-8",
    )
    return script


class TestMacosBundleVerifyCli(unittest.TestCase):
    def test_verify_macos_passes_with_non_empty_dmg_clean_bundle_and_passing_signature_check(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_macos_ok_") as tmp:
            root = Path(tmp)
            bundle_dir = _create_macos_bundle_fixture(root / "bundle")
            log_path = root / "codesign_args.json"
            mock_script = _write_mock_codesign_script(root, exit_code=0, log_path=log_path)

            res = _run_cli(
                "verify-macos",
                str(bundle_dir),
                "--codesign-cmd",
                sys.executable,
                "--codesign-cmd",
                str(mock_script),
                "--json",
            )
            self.assertEqual(
                res.returncode,
                0,
                f"verify-macos failed unexpectedly:\nstdout={res.stdout}\nstderr={res.stderr}",
            )

            recorded_args = json.loads(log_path.read_text(encoding="utf-8"))
            expected_app = str((bundle_dir / "macos" / "Orion.app").resolve())
            self.assertEqual(recorded_args, [expected_app])

            payload = json.loads(res.stdout)
            self.assertEqual(len(payload["dmg_files"]), 1)
            self.assertTrue(payload["dmg_files"][0].endswith("Orion_0.5.0_aarch64.dmg"))
            self.assertEqual(payload["app_bundles"], [expected_app])

    def test_verify_macos_uses_strict_deep_codesign_command_by_default(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_macos_default_cmd_") as tmp:
            root = Path(tmp)
            bundle_dir = _create_macos_bundle_fixture(root / "bundle")
            bin_dir = root / "bin"
            bin_dir.mkdir()
            log_path = root / "default_codesign_args.json"
            helper = _write_mock_codesign_script(root, exit_code=0, log_path=log_path)

            if os.name == "nt":
                shim = bin_dir / "codesign.cmd"
                shim.write_text(
                    f'@echo off\r\n"{sys.executable}" "{helper}" %*\r\n',
                    encoding="utf-8",
                )
            else:
                shim = bin_dir / "codesign"
                shim.write_text(
                    f'#!/usr/bin/env sh\nexec "{sys.executable}" "{helper}" "$@"\n',
                    encoding="utf-8",
                )
                shim.chmod(shim.stat().st_mode | stat.S_IXUSR)

            env = os.environ.copy()
            env["PATH"] = str(bin_dir) + os.pathsep + env.get("PATH", "")

            res = _run_cli("verify-macos", str(bundle_dir), env=env)
            self.assertEqual(
                res.returncode,
                0,
                f"default codesign invocation failed:\nstdout={res.stdout}\nstderr={res.stderr}",
            )

            recorded_args = json.loads(log_path.read_text(encoding="utf-8"))
            self.assertIn("--verify", recorded_args)
            self.assertIn("--deep", recorded_args)
            self.assertIn("--strict", recorded_args)
            self.assertEqual(
                recorded_args[-1],
                str((bundle_dir / "macos" / "Orion.app").resolve()),
            )

    def test_verify_macos_fails_when_signature_verifier_exits_non_zero(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_macos_bad_sig_") as tmp:
            root = Path(tmp)
            bundle_dir = _create_macos_bundle_fixture(root / "bundle")
            mock_script = _write_mock_codesign_script(
                root,
                exit_code=1,
                stderr_msg="Orion.app: code object is not signed at all",
            )

            res = _run_cli(
                "verify-macos",
                str(bundle_dir),
                "--codesign-cmd",
                sys.executable,
                "--codesign-cmd",
                str(mock_script),
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("code object is not signed at all", res.stderr)

    def test_verify_macos_fails_when_dmg_is_missing_or_empty(self) -> None:
        cases = [
            ("missing_dmg", None, b""),
            ("empty_dmg", "Orion_0.5.0_aarch64.dmg", b""),
        ]
        for label, dmg_name, dmg_bytes in cases:
            with self.subTest(case=label):
                with tempfile.TemporaryDirectory(prefix=f"orion_macos_{label}_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_macos_bundle_fixture(
                        root / "bundle",
                        dmg_name=dmg_name,
                        dmg_bytes=dmg_bytes,
                    )
                    mock_script = _write_mock_codesign_script(root, exit_code=0)

                    res = _run_cli(
                        "verify-macos",
                        str(bundle_dir),
                        "--codesign-cmd",
                        sys.executable,
                        "--codesign-cmd",
                        str(mock_script),
                    )
                    self.assertNotEqual(res.returncode, 0, f"expected failure for {label}")
                    self.assertIn(".dmg", res.stderr.lower())

    def test_verify_macos_fails_when_app_bundle_is_missing(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_macos_no_app_") as tmp:
            root = Path(tmp)
            bundle_dir = _create_macos_bundle_fixture(root / "bundle", app_name=None)
            mock_script = _write_mock_codesign_script(root, exit_code=0)

            res = _run_cli(
                "verify-macos",
                str(bundle_dir),
                "--codesign-cmd",
                sys.executable,
                "--codesign-cmd",
                str(mock_script),
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn(".app", res.stderr.lower())

    def test_verify_macos_fails_when_unexpected_updater_tarball_or_sig_exists(self) -> None:
        unexpected_cases = [
            ("updater_tarball", "macos/Orion.app.tar.gz"),
            ("updater_tarball_sig", "macos/Orion.app.tar.gz.sig"),
            ("standalone_sig", "dmg/Orion_0.5.0_aarch64.dmg.sig"),
            ("tgz_archive", "macos/Orion.tgz"),
        ]
        for label, rel_path in unexpected_cases:
            with self.subTest(case=label):
                with tempfile.TemporaryDirectory(prefix=f"orion_macos_{label}_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_macos_bundle_fixture(
                        root / "bundle",
                        extra_files={rel_path: b"unexpected-updater-artifact"},
                    )
                    mock_script = _write_mock_codesign_script(root, exit_code=0)

                    res = _run_cli(
                        "verify-macos",
                        str(bundle_dir),
                        "--codesign-cmd",
                        sys.executable,
                        "--codesign-cmd",
                        str(mock_script),
                    )
                    self.assertNotEqual(
                        res.returncode,
                        0,
                        f"expected verify-macos to reject unexpected artifact {rel_path}",
                    )
                    self.assertIn(Path(rel_path).name, res.stderr)


class TestReleaseVerifyMapCoverage(unittest.TestCase):
    def test_check_map_reports_no_unmapped_source_warnings_for_release_verify_script(
        self,
    ) -> None:
        self.assertTrue(
            RELEASE_VERIFY_SCRIPT.is_file(),
            "scripts/release_verify.py must exist",
        )
        with tempfile.TemporaryDirectory(prefix="orion_verify_map_") as tmp:
            root = Path(tmp)
            for cmd in (
                ["git", "init", "-b", "main"],
                ["git", "config", "user.name", "Orion Test"],
                ["git", "config", "user.email", "test@orion.local"],
            ):
                subprocess.run(cmd, cwd=str(root), check=True, capture_output=True)
            (root / "src").mkdir()
            (root / "src" / "app.py").write_text("x = 1\n", encoding="utf-8")
            (root / "tests").mkdir()
            (root / "tests" / "test_app.py").write_text(
                "def test_ok():\n    assert True\n", encoding="utf-8"
            )
            (root / "scripts").mkdir()
            (root / "scripts" / "release_verify.py").write_text(
                RELEASE_VERIFY_SCRIPT.read_text(encoding="utf-8"), encoding="utf-8"
            )
            subprocess.run(["git", "add", "."], cwd=str(root), check=True, capture_output=True)
            subprocess.run(
                ["git", "commit", "-m", "init"], cwd=str(root), check=True, capture_output=True
            )
            sha = subprocess.run(
                ["git", "rev-parse", "HEAD"],
                cwd=str(root),
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip()
            (root / "docs").mkdir()
            (root / "docs" / "system-map.md").write_text(
                f"# Map\n\nMap of commit: `{sha[:12]}`\n\n## Modules\n\n"
                "### app: sample\n\n**Files:** `src/app.py`\n\n**Contract**\n"
                "- ok (`tests/test_app.py::test_ok`)\n",
                encoding="utf-8",
            )
            subprocess.run(["git", "add", "."], cwd=str(root), check=True, capture_output=True)
            subprocess.run(
                ["git", "commit", "-m", "map"], cwd=str(root), check=True, capture_output=True
            )

            temp_res = subprocess.run(
                [sys.executable, str(CHECK_MAP_SCRIPT)],
                cwd=str(root),
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                check=False,
            )
            self.assertEqual(temp_res.returncode, 0, temp_res.stdout + temp_res.stderr)
            self.assertNotIn("source files no card covers", temp_res.stdout)

        live_res = subprocess.run(
            [sys.executable, str(CHECK_MAP_SCRIPT)],
            cwd=str(REPO_ROOT),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
        self.assertEqual(live_res.returncode, 0, live_res.stdout + live_res.stderr)
        self.assertNotIn("source files no card covers", live_res.stdout)


if __name__ == "__main__":
    unittest.main()
