"""Unit and integration tests for Module 2: Release Bundle Verification CLI.

Exercises `scripts/release_verify.py` exclusively through its public CLI
interface on isolated temporary bundle fixtures.
"""

from __future__ import annotations

import hashlib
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


def _create_windows_bundle_fixture(
    bundle_dir: Path,
    *,
    nsis_name: str | None = "Orion_0.6.0_x64-setup.exe",
    nsis_bytes: bytes = b"fake-nsis-installer-bytes",
    msi_name: str | None = "Orion_0.6.0_x64_en-US.msi",
    msi_bytes: bytes = b"fake-msi-installer-bytes",
    sig_name: str | None = "Orion_0.6.0_x64-setup.exe.sig",
    sig_bytes: bytes = b"dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZQo=",
    extra_files: dict[str, bytes] | None = None,
) -> Path:
    bundle_dir.mkdir(parents=True, exist_ok=True)
    if nsis_name is not None:
        nsis_dir = bundle_dir / "nsis"
        nsis_dir.mkdir(parents=True, exist_ok=True)
        (nsis_dir / nsis_name).write_bytes(nsis_bytes)
    if msi_name is not None:
        msi_dir = bundle_dir / "msi"
        msi_dir.mkdir(parents=True, exist_ok=True)
        (msi_dir / msi_name).write_bytes(msi_bytes)
    if sig_name is not None:
        sig_dir = bundle_dir / "nsis"
        sig_dir.mkdir(parents=True, exist_ok=True)
        (sig_dir / sig_name).write_bytes(sig_bytes)
    if extra_files:
        for rel_path, data in extra_files.items():
            target = bundle_dir / rel_path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
    return bundle_dir


def _write_updater_json(path: Path, payload: object) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    return path


class TestWindowsBundleVerifyCli(unittest.TestCase):
    def test_verify_windows_passes_with_non_empty_installers_sig_and_valid_updater_json(
        self,
    ) -> None:
        cases = [
            (
                "stable_generic_key",
                "0.6.0",
                {
                    "version": "0.6.0",
                    "notes": "Orion v0.6.0",
                    "pub_date": "2026-12-08T12:00:00Z",
                    "platforms": {
                        "windows-x86_64": {
                            "url": "https://github.com/Aung-Seth-Pai/orion/releases/download/v0.6.0/Orion_0.6.0_x64-setup.exe",
                            "signature": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHNpZ25hdHVyZQo=",
                        }
                    },
                },
            ),
            (
                "prerelease_bundler_specific_keys",
                "0.6.0-rc.1",
                {
                    "version": "0.6.0-rc.1",
                    "platforms": {
                        "windows-x86_64-nsis": {
                            "url": "https://github.com/Aung-Seth-Pai/orion/releases/download/v0.6.0-rc.1/Orion_0.6.0-rc.1_x64-setup.exe",
                            "signature": "sig-nsis",
                        },
                        "windows-x86_64-msi": {
                            "url": "https://github.com/Aung-Seth-Pai/orion/releases/download/v0.6.0-rc.1/Orion_0.6.0-rc.1_x64_en-US.msi",
                            "signature": "sig-msi",
                        },
                    },
                },
            ),
        ]
        for label, version, updater_payload in cases:
            with self.subTest(case=label):
                with tempfile.TemporaryDirectory(prefix=f"orion_win_ok_{label}_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_windows_bundle_fixture(root / "bundle")
                    updater_path = _write_updater_json(root / "latest.json", updater_payload)

                    res = _run_cli(
                        "verify-windows",
                        str(bundle_dir),
                        "--expected-version",
                        version,
                        "--updater-json",
                        str(updater_path),
                        "--json",
                    )
                    self.assertEqual(
                        res.returncode,
                        0,
                        f"verify-windows failed unexpectedly:\nstdout={res.stdout}\nstderr={res.stderr}",
                    )
                    payload = json.loads(res.stdout)
                    self.assertEqual(payload["expected_version"], version)
                    self.assertEqual(len(payload["nsis_files"]), 1)
                    self.assertEqual(len(payload["msi_files"]), 1)
                    self.assertEqual(len(payload["sig_files"]), 1)
                    self.assertEqual(
                        sorted(payload["windows_targets"]),
                        sorted(updater_payload["platforms"].keys()),
                    )

    def test_verify_windows_fails_when_nsis_msi_or_sig_is_missing_or_empty(self) -> None:
        cases = [
            ("missing_nsis", {"nsis_name": None}, ".exe"),
            ("empty_nsis", {"nsis_bytes": b""}, ".exe"),
            ("missing_msi", {"msi_name": None}, ".msi"),
            ("empty_msi", {"msi_bytes": b""}, ".msi"),
            ("missing_sig", {"sig_name": None}, ".sig"),
            ("empty_sig", {"sig_bytes": b""}, ".sig"),
        ]
        for label, overrides, expected_token in cases:
            with self.subTest(case=label):
                with tempfile.TemporaryDirectory(prefix=f"orion_win_{label}_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_windows_bundle_fixture(root / "bundle", **overrides)
                    updater_path = _write_updater_json(
                        root / "latest.json",
                        {
                            "version": "0.6.0",
                            "platforms": {
                                "windows-x86_64": {
                                    "url": "https://example.test/Orion_0.6.0_x64-setup.exe",
                                    "signature": "sig-bytes",
                                }
                            },
                        },
                    )
                    res = _run_cli(
                        "verify-windows",
                        str(bundle_dir),
                        "--expected-version",
                        "0.6.0",
                        "--updater-json",
                        str(updater_path),
                    )
                    self.assertNotEqual(res.returncode, 0, f"expected failure for {label}")
                    self.assertIn(expected_token, res.stderr.lower())

    def test_verify_windows_fails_on_updater_json_missing_invalid_or_version_mismatch(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_win_ver_") as tmp:
            root = Path(tmp)
            bundle_dir = _create_windows_bundle_fixture(root / "bundle")

            # Missing latest.json
            res_missing = _run_cli(
                "verify-windows",
                str(bundle_dir),
                "--expected-version",
                "0.6.0",
                "--updater-json",
                str(root / "missing.json"),
            )
            self.assertNotEqual(res_missing.returncode, 0)
            self.assertIn("missing.json", res_missing.stderr)

            # Malformed JSON
            bad_json = root / "bad.json"
            bad_json.write_text("{not valid json", encoding="utf-8")
            res_bad = _run_cli(
                "verify-windows",
                str(bundle_dir),
                "--expected-version",
                "0.6.0",
                "--updater-json",
                str(bad_json),
            )
            self.assertNotEqual(res_bad.returncode, 0)
            self.assertIn("json", res_bad.stderr.lower())

            # Version mismatch & v-prefix mismatch & missing version
            for label, actual_ver in (
                ("stale_version", "0.5.0"),
                ("v_prefixed_version", "v0.6.0"),
                ("missing_version", None),
            ):
                with self.subTest(case=label):
                    payload: dict[str, object] = {
                        "platforms": {
                            "windows-x86_64": {
                                "url": "https://example.test/Orion_0.6.0_x64-setup.exe",
                                "signature": "sig-bytes",
                            }
                        }
                    }
                    if actual_ver is not None:
                        payload["version"] = actual_ver
                    updater_path = _write_updater_json(root / f"{label}.json", payload)
                    res = _run_cli(
                        "verify-windows",
                        str(bundle_dir),
                        "--expected-version",
                        "0.6.0",
                        "--updater-json",
                        str(updater_path),
                    )
                    self.assertNotEqual(res.returncode, 0, f"expected failure for {label}")
                    self.assertIn("version", res.stderr.lower())

    def test_verify_windows_fails_on_missing_windows_target_empty_url_or_empty_signature(
        self,
    ) -> None:
        cases = [
            ("empty_platforms", {}, "windows-x86_64"),
            (
                "wrong_platform_only",
                {"linux-x86_64": {"url": "https://example.test/a", "signature": "sig"}},
                "windows-x86_64",
            ),
            (
                "empty_url",
                {"windows-x86_64": {"url": "", "signature": "sig"}},
                "url",
            ),
            (
                "whitespace_url",
                {"windows-x86_64": {"url": "   ", "signature": "sig"}},
                "url",
            ),
            (
                "missing_url",
                {"windows-x86_64": {"signature": "sig"}},
                "url",
            ),
            (
                "empty_signature",
                {"windows-x86_64": {"url": "https://example.test/a.exe", "signature": ""}},
                "signature",
            ),
            (
                "whitespace_signature",
                {"windows-x86_64": {"url": "https://example.test/a.exe", "signature": " \n "}},
                "signature",
            ),
            (
                "missing_signature",
                {"windows-x86_64": {"url": "https://example.test/a.exe"}},
                "signature",
            ),
        ]
        for label, platforms, expected_token in cases:
            with self.subTest(case=label):
                with tempfile.TemporaryDirectory(prefix=f"orion_win_{label}_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_windows_bundle_fixture(root / "bundle")
                    updater_path = _write_updater_json(
                        root / "latest.json",
                        {"version": "0.6.0", "platforms": platforms},
                    )
                    res = _run_cli(
                        "verify-windows",
                        str(bundle_dir),
                        "--expected-version",
                        "0.6.0",
                        "--updater-json",
                        str(updater_path),
                    )
                    self.assertNotEqual(res.returncode, 0, f"expected failure for {label}")
                    self.assertIn(expected_token, res.stderr.lower())

    def test_verify_windows_fails_when_any_macos_darwin_platform_entry_exists(self) -> None:
        for darwin_key in (
            "darwin-aarch64",
            "darwin-x86_64",
            "darwin-universal",
            "darwin-aarch64-app",
        ):
            with self.subTest(darwin_key=darwin_key):
                with tempfile.TemporaryDirectory(prefix="orion_win_darwin_") as tmp:
                    root = Path(tmp)
                    bundle_dir = _create_windows_bundle_fixture(root / "bundle")
                    updater_path = _write_updater_json(
                        root / "latest.json",
                        {
                            "version": "0.6.0",
                            "platforms": {
                                "windows-x86_64": {
                                    "url": "https://example.test/Orion_0.6.0_x64-setup.exe",
                                    "signature": "valid-win-sig",
                                },
                                darwin_key: {
                                    "url": "https://example.test/Orion.app.tar.gz",
                                    "signature": "unexpected-mac-sig",
                                },
                            },
                        },
                    )
                    res = _run_cli(
                        "verify-windows",
                        str(bundle_dir),
                        "--expected-version",
                        "0.6.0",
                        "--updater-json",
                        str(updater_path),
                    )
                    self.assertNotEqual(
                        res.returncode,
                        0,
                        f"expected verify-windows to reject unexpected {darwin_key} target",
                    )
                    self.assertIn(darwin_key, res.stderr)


class TestChecksumsCli(unittest.TestCase):
    def test_checksums_writes_deterministic_lowercase_two_space_sorted_lf_output(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_sums_") as tmp:
            root = Path(tmp)
            f_z = root / "nsis" / "Orion_0.6.0_x64-setup.exe"
            f_a = root / "msi" / "Orion_0.6.0_x64_en-US.msi"
            f_m = root / "dmg" / "Orion_0.6.0_aarch64.dmg"
            for path, data in (
                (f_z, b"nsis-installer-payload\x00\xff"),
                (f_a, b"msi-installer-payload\nline2"),
                (f_m, b"dmg-installer-payload"),
            ):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)

            out1 = root / "out" / "SHA256SUMS-1.txt"
            res1 = _run_cli(
                "checksums",
                "--output",
                str(out1),
                str(f_z),
                str(f_m),
                str(f_a),
                "--json",
            )
            self.assertEqual(res1.returncode, 0, res1.stdout + res1.stderr)

            raw1 = out1.read_bytes()
            self.assertNotIn(b"\r", raw1, "checksum file must use LF line endings only")
            self.assertTrue(raw1.endswith(b"\n"), "checksum file must end with a trailing LF")

            expected_lines = [
                f"{hashlib.sha256(f_m.read_bytes()).hexdigest()}  {f_m.name}",
                f"{hashlib.sha256(f_a.read_bytes()).hexdigest()}  {f_a.name}",
                f"{hashlib.sha256(f_z.read_bytes()).hexdigest()}  {f_z.name}",
            ]
            expected_lines.sort(key=lambda line: line.split("  ", 1)[1])
            expected_bytes = ("\n".join(expected_lines) + "\n").encode("utf-8")
            self.assertEqual(raw1, expected_bytes)

            # Verify lowercase 64-char hex and exact two-space separator.
            for line in raw1.decode("utf-8").splitlines():
                digest, basename = line.split("  ", 1)
                self.assertEqual(len(digest), 64)
                self.assertEqual(digest, digest.lower())
                self.assertFalse(basename.startswith(" "))

            # Different input order must yield byte-for-byte identical file.
            out2 = root / "out" / "SHA256SUMS-2.txt"
            res2 = _run_cli(
                "checksums",
                "--output",
                str(out2),
                str(f_a),
                str(f_z),
                str(f_m),
            )
            self.assertEqual(res2.returncode, 0, res2.stdout + res2.stderr)
            self.assertEqual(out2.read_bytes(), raw1)

            payload = json.loads(res1.stdout)
            self.assertEqual(payload["output"], str(out1.resolve()))
            self.assertEqual(
                [entry["name"] for entry in payload["entries"]],
                sorted([f_z.name, f_m.name, f_a.name]),
            )

    def test_checksums_fails_on_missing_file_directory_or_duplicate_basenames(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_sums_err_") as tmp:
            root = Path(tmp)
            a_dir = root / "dir_a"
            b_dir = root / "dir_b"
            a_dir.mkdir()
            b_dir.mkdir()
            (a_dir / "Orion.exe").write_bytes(b"one")
            (b_dir / "Orion.exe").write_bytes(b"two")

            cases = [
                ("missing_file", [str(root / "does-not-exist.exe")], "not found"),
                ("directory_input", [str(a_dir)], "regular file"),
                (
                    "duplicate_basenames",
                    [str(a_dir / "Orion.exe"), str(b_dir / "Orion.exe")],
                    "duplicate",
                ),
            ]
            for label, inputs, expected_token in cases:
                with self.subTest(case=label):
                    out = root / f"{label}.txt"
                    res = _run_cli("checksums", "--output", str(out), *inputs)
                    self.assertNotEqual(res.returncode, 0, f"expected failure for {label}")
                    self.assertIn(expected_token, res.stderr.lower())
                    self.assertFalse(
                        out.exists(),
                        f"checksums must not create output file on {label} error",
                    )


class TestReleaseAssetTransferCli(unittest.TestCase):
    def _run_with_mock_http(
        self,
        cli_args: list[str],
        mock_cfg: dict[str, object],
        *,
        extra_env: dict[str, str] | None = None,
    ) -> tuple[subprocess.CompletedProcess[str], list[dict[str, object]]]:
        harness = (
            "import base64, json, os, sys, urllib.error, urllib.parse, urllib.request\n"
            "from pathlib import Path\n"
            "cfg = json.loads(Path(os.environ['MOCK_CFG']).read_text(encoding='utf-8'))\n"
            "log_path = Path(os.environ['MOCK_LOG'])\n"
            "reqs = []\n"
            "class FakeResp:\n"
            "    def __init__(self, raw, status=200):\n"
            "        self._raw = raw\n"
            "        self.status = status\n"
            "    def read(self):\n"
            "        return self._raw\n"
            "    def __enter__(self):\n"
            "        return self\n"
            "    def __exit__(self, *args):\n"
            "        return None\n"
            "def _header_map(req):\n"
            "    merged = {}\n"
            "    for k, v in req.header_items():\n"
            "        merged[k.lower()] = v\n"
            "    return merged\n"
            "class FakeOpener:\n"
            "    def open(self, req, timeout=None):\n"
            "        method = req.get_method()\n"
            "        hdrs = _header_map(req)\n"
            "        body_b64 = base64.b64encode(req.data).decode('ascii') if req.data else None\n"
            "        reqs.append({'method': method, 'url': req.full_url, 'headers': hdrs, 'body_b64': body_b64})\n"
            "        log_path.write_text(json.dumps(reqs), encoding='utf-8')\n"
            "        url = req.full_url\n"
            "        if method == 'GET' and '/releases/' in url and url.split('?', 1)[0].endswith('/assets'):\n"
            "            page = urllib.parse.parse_qs(urllib.parse.urlparse(url).query).get('page', ['1'])[0]\n"
            "            return FakeResp(json.dumps(cfg.get('asset_pages', {}).get(page, [])).encode('utf-8'))\n"
            "        if method == 'GET' and '/releases/assets/' in url:\n"
            "            if cfg.get('redirect_url'):\n"
            "                redir_handler = urllib.request._captured_redirect_handler\n"
            "                next_req = redir_handler.redirect_request(req, None, 302, 'Found', {}, cfg['redirect_url'])\n"
            "                return self.open(next_req, timeout=timeout)\n"
            "            return FakeResp(base64.b64decode(cfg['download_b64']))\n"
            "        if method == 'GET' and url == cfg.get('redirect_url'):\n"
            "            if 'authorization' in hdrs:\n"
            "                raise AssertionError('Authorization header must be stripped on cross-host redirect')\n"
            "            return FakeResp(base64.b64decode(cfg['download_b64']))\n"
            "        if method == 'GET' and '/releases/' in url:\n"
            "            return FakeResp(json.dumps(cfg['release']).encode('utf-8'))\n"
            "        if method == 'DELETE' and '/releases/assets/' in url:\n"
            "            return FakeResp(b'', status=204)\n"
            "        if method == 'POST' and url.startswith('https://uploads.github.test/'):\n"
            "            name = urllib.parse.parse_qs(urllib.parse.urlparse(url).query).get('name', [''])[0]\n"
            "            return FakeResp(json.dumps({'id': 5555, 'name': name}).encode('utf-8'), status=201)\n"
            "        raise AssertionError(f'Unexpected request: {method} {url}')\n"
            "orig_build = urllib.request.build_opener\n"
            "def fake_build_opener(*handlers):\n"
            "    for h in handlers:\n"
            "        if isinstance(h, urllib.request.HTTPRedirectHandler):\n"
            "            urllib.request._captured_redirect_handler = h\n"
            "    return FakeOpener()\n"
            "urllib.request.build_opener = fake_build_opener\n"
            "sys.path.insert(0, os.environ['SCRIPTS_DIR'])\n"
            "import release_verify\n"
            "sys.exit(release_verify.main(json.loads(os.environ['CLI_ARGS'])))\n"
        )
        with tempfile.TemporaryDirectory(prefix="orion_asset_http_") as tmp:
            root = Path(tmp)
            cfg_path = root / "cfg.json"
            log_path = root / "log.json"
            cfg_path.write_text(json.dumps(mock_cfg), encoding="utf-8")
            env = os.environ.copy()
            env.update(
                {
                    "GITHUB_API_URL": "https://api.github.test",
                    "GITHUB_REPOSITORY": "example/orion",
                    "GH_TOKEN": "test-gh-token",
                    "MOCK_CFG": str(cfg_path),
                    "MOCK_LOG": str(log_path),
                    "SCRIPTS_DIR": str(RELEASE_VERIFY_SCRIPT.parent),
                    "CLI_ARGS": json.dumps(cli_args),
                }
            )
            if extra_env:
                env.update(extra_env)
            proc = subprocess.run(
                [sys.executable, "-c", harness],
                cwd=str(REPO_ROOT),
                env=env,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                check=False,
            )
            reqs = (
                json.loads(log_path.read_text(encoding="utf-8"))
                if log_path.is_file()
                else []
            )
            return proc, reqs

    def test_download_release_asset_paginates_strips_auth_on_cross_host_redirect_and_writes_file(
        self,
    ) -> None:
        import base64

        expected_bytes = b'{"version":"0.6.0","platforms":{}}\n'
        filler = [{"id": i, "name": f"other-{i}.bin", "url": f"https://api.github.test/repos/example/orion/releases/assets/{i}"} for i in range(100)]
        with tempfile.TemporaryDirectory(prefix="orion_dl_out_") as tmp:
            out_path = Path(tmp) / "sub" / "latest.json"
            proc, reqs = self._run_with_mock_http(
                [
                    "download-release-asset",
                    "--release-id",
                    "777",
                    "--name",
                    "latest.json",
                    "--output",
                    str(out_path),
                ],
                {
                    "asset_pages": {
                        "1": filler,
                        "2": [
                            {
                                "id": 909,
                                "name": "latest.json",
                                "url": "https://api.github.test/repos/example/orion/releases/assets/909",
                            }
                        ],
                    },
                    "redirect_url": "https://objects.githubusercontent.test/presigned/latest.json?sig=abc",
                    "download_b64": base64.b64encode(expected_bytes).decode("ascii"),
                },
            )
            self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
            self.assertEqual(out_path.read_bytes(), expected_bytes)
            urls = [r["url"] for r in reqs]
            self.assertIn("https://api.github.test/repos/example/orion/releases/assets/909", urls)
            self.assertIn("https://objects.githubusercontent.test/presigned/latest.json?sig=abc", urls)

    def test_download_release_asset_fails_when_asset_not_found(self) -> None:
        with tempfile.TemporaryDirectory(prefix="orion_dl_miss_") as tmp:
            out_path = Path(tmp) / "latest.json"
            proc, _ = self._run_with_mock_http(
                [
                    "download-release-asset",
                    "--release-id",
                    "777",
                    "--name",
                    "latest.json",
                    "--output",
                    str(out_path),
                ],
                {"asset_pages": {"1": []}},
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("latest.json", proc.stderr)
            self.assertFalse(out_path.exists())

    def test_upload_release_asset_clobbers_existing_asset_and_uploads_file_bytes(self) -> None:
        import base64

        with tempfile.TemporaryDirectory(prefix="orion_ul_in_") as tmp:
            sums_file = Path(tmp) / "SHA256SUMS-windows.txt"
            payload = b"abcd  Orion_0.6.0_x64-setup.exe\n"
            sums_file.write_bytes(payload)

            proc, reqs = self._run_with_mock_http(
                [
                    "upload-release-asset",
                    "--release-id",
                    "777",
                    "--file",
                    str(sums_file),
                ],
                {
                    "release": {
                        "id": 777,
                        "upload_url": "https://uploads.github.test/repos/example/orion/releases/777/assets{?name,label}",
                    },
                    "asset_pages": {
                        "1": [
                            {
                                "id": 444,
                                "name": "SHA256SUMS-windows.txt",
                                "url": "https://api.github.test/repos/example/orion/releases/assets/444",
                            },
                            {
                                "id": 445,
                                "name": "SHA256SUMS-macos.txt",
                                "url": "https://api.github.test/repos/example/orion/releases/assets/445",
                            },
                        ]
                    },
                },
            )
            self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
            deletes = [r for r in reqs if r["method"] == "DELETE"]
            self.assertEqual(
                [r["url"] for r in deletes],
                ["https://api.github.test/repos/example/orion/releases/assets/444"],
                "upload must delete only the colliding platform checksum asset, never the other platform's",
            )
            posts = [r for r in reqs if r["method"] == "POST"]
            self.assertEqual(len(posts), 1)
            self.assertEqual(
                posts[0]["url"],
                "https://uploads.github.test/repos/example/orion/releases/777/assets?name=SHA256SUMS-windows.txt",
            )
            self.assertEqual(base64.b64decode(posts[0]["body_b64"]), payload)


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
