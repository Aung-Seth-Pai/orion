"""Contract tests for Orion's operational release runbook (`docs/RELEASE_RUNBOOK.md`).

Ensures the release runbook exists, covers all five operational release areas,
and stays synchronized with the real CLI scripts, subcommands, workflow files,
dispatch inputs, required status check names, updater endpoint, and checksum
filenames so documentation cannot silently drift from the tooling.
"""

from __future__ import annotations

import importlib.util
import json
import re
import sys
import unittest
from pathlib import Path

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

TESTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TESTS_DIR.parent
if str(TESTS_DIR) not in sys.path:
    sys.path.insert(0, str(TESTS_DIR))

from workflow_yaml import load_yaml_file  # noqa: E402

RUNBOOK_PATH = REPO_ROOT / "docs" / "RELEASE_RUNBOOK.md"
CI_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "ci.yml"
TEST_BUILD_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "test-build.yml"
RELEASE_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "release.yml"
TAURI_CONF_PATH = REPO_ROOT / "src-tauri" / "tauri.conf.json"
NO_UPDATER_OVERLAY_PATH = REPO_ROOT / "src-tauri" / "tauri.conf.no-updater.json"
VERSION_SCRIPT_PATH = REPO_ROOT / "scripts" / "release_version.py"
VERIFY_SCRIPT_PATH = REPO_ROOT / "scripts" / "release_verify.py"

# Backticked repo-relative paths inside docs/RELEASE_RUNBOOK.md that must exist on disk
# (excludes build outputs under src-tauri/target/ and wildcard patterns).
REPO_PATH_REF_RE = re.compile(
    r"`((?:scripts|docs|ralph|src-tauri|\.github/workflows)/[A-Za-z0-9._/-]+)`"
)


def _load_module_subcommands(script_path: Path, module_name: str) -> set[str]:
    spec = importlib.util.spec_from_file_location(module_name, script_path)
    if spec is None or spec.loader is None:
        raise AssertionError(f"Could not load Python module from {script_path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = module
    spec.loader.exec_module(module)
    parser = module.build_parser()
    subcommands: set[str] = set()
    for action in parser._actions:
        if getattr(action, "choices", None) and isinstance(action.choices, dict):
            subcommands.update(str(k) for k in action.choices.keys())
    return subcommands


class TestReleaseRunbookContracts(unittest.TestCase):
    def _read_runbook(self) -> str:
        self.assertTrue(
            RUNBOOK_PATH.is_file(),
            f"{RUNBOOK_PATH.relative_to(REPO_ROOT).as_posix()} must exist",
        )
        content = RUNBOOK_PATH.read_text(encoding="utf-8")
        self.assertTrue(content.strip(), "docs/RELEASE_RUNBOOK.md must not be empty")
        return content

    def test_runbook_exists_and_covers_all_five_operational_areas(self) -> None:
        text = self._read_runbook()
        lower = text.lower()

        # 1. One-time optional GitHub UI secret hardening (no key rotation).
        self.assertIn("TAURI_SIGNING_PRIVATE_KEY", text)
        self.assertIn("`release`", text)
        self.assertRegex(
            lower,
            r"repository secrets.*environment secrets|environment secrets.*repository secrets",
            "Runbook must explain migrating TAURI_SIGNING_PRIVATE_KEY from Repository to release Environment secrets",
        )
        self.assertRegex(
            lower,
            r"same private key|without rotating|zero key rotation|no key rotation",
            "Runbook must confirm the migration keeps the exact same private key with no rotation",
        )

        # 2. Standard dual-platform release checklist through atomic Draft Publish.
        self.assertIn("RELEASE_NOTES.md", text)
        self.assertIn("ralph/check.sh", text)
        self.assertRegex(
            lower,
            r"tag ruleset|administrator|admin-created",
            "Runbook must document the admin-only v* tag ruleset requirement",
        )
        self.assertRegex(
            lower,
            r"draft",
            "Runbook must document inspecting the Draft GitHub Release",
        )
        self.assertRegex(
            lower,
            r"publish",
            "Runbook must document clicking Publish atomically after Draft inspection",
        )

        # 3. Prerelease flow and stable auto-updater isolation.
        self.assertRegex(
            text,
            r"v[0-9A-Z.]*-rc\.|v[0-9A-Z.]*-beta\.",
            "Runbook must document prerelease tag examples such as -rc.N or -beta.N",
        )
        self.assertRegex(
            lower,
            r"prerelease",
            "Runbook must explain prerelease auto-detection",
        )

        # 4. Staged single-platform publishing and pre/post-publish failure recovery.
        self.assertIn("workflow_dispatch", text)
        self.assertRegex(
            lower,
            r"already-published|published release",
            "Runbook must explain reusing an already-published release without reverting draft state or overwriting notes",
        )
        self.assertRegex(
            lower,
            r"patch release",
            "Runbook must instruct cutting a patch release instead of mutating published tags",
        )

        # 5. Track A macOS verification (CI + real Apple Silicon hardware).
        self.assertIn("codesign --verify --deep --strict", text)
        self.assertIn("APPLE_SIGNING_IDENTITY", text)
        self.assertRegex(
            lower,
            r"apple silicon",
            "Runbook must document Apple Silicon hardware verification steps",
        )
        self.assertRegex(
            lower,
            r"open anyway",
            "Runbook must document clearing Gatekeeper via Privacy & Security -> Open Anyway",
        )

    def test_runbook_references_existing_repo_scripts_workflows_and_configs(self) -> None:
        text = self._read_runbook()

        required_paths = [
            "scripts/release_version.py",
            "scripts/release_verify.py",
            ".github/workflows/ci.yml",
            ".github/workflows/test-build.yml",
            ".github/workflows/release.yml",
            "src-tauri/tauri.conf.json",
            "src-tauri/tauri.conf.no-updater.json",
            "RELEASE_NOTES.md",
            "ralph/check.sh",
            "ralph/expectations.py",
            "ralph/check_map.py",
        ]
        for rel in required_paths:
            self.assertIn(
                rel,
                text,
                f"Runbook must reference real repository path `{rel}`",
            )
            self.assertTrue(
                (REPO_ROOT / rel).exists(),
                f"Expected repository path `{rel}` does not exist on disk",
            )

        # Every backticked repo-relative path in the runbook (outside generated target outputs)
        # must resolve to a real file or directory in the repository.
        discovered = sorted(set(REPO_PATH_REF_RE.findall(text)))
        self.assertTrue(discovered, "Expected backticked repo paths in docs/RELEASE_RUNBOOK.md")
        for rel in discovered:
            if rel.startswith("src-tauri/target/"):
                continue
            self.assertTrue(
                (REPO_ROOT / rel).exists(),
                f"Runbook references non-existent repository path `{rel}`",
            )

    def test_runbook_cli_subcommands_match_live_module_1_and_module_2_parsers(self) -> None:
        text = self._read_runbook()

        version_subcommands = _load_module_subcommands(VERSION_SCRIPT_PATH, "orion_release_version")
        verify_subcommands = _load_module_subcommands(VERIFY_SCRIPT_PATH, "orion_release_verify")

        self.assertEqual(version_subcommands, {"bump", "preflight"})
        self.assertEqual(
            verify_subcommands,
            {
                "verify-macos",
                "verify-windows",
                "checksums",
                "download-release-asset",
                "upload-release-asset",
            },
        )

        for cmd in sorted(version_subcommands):
            self.assertRegex(
                text,
                rf"scripts/release_version\.py\s+{re.escape(cmd)}\b",
                f"Runbook must document `scripts/release_version.py {cmd}` verbatim",
            )

        for cmd in sorted(verify_subcommands):
            self.assertRegex(
                text,
                rf"scripts/release_verify\.py\s+{re.escape(cmd)}\b",
                f"Runbook must document `scripts/release_verify.py {cmd}` verbatim",
            )

    def test_runbook_workflow_inputs_stages_checks_and_artifacts_match_live_files(self) -> None:
        text = self._read_runbook()

        ci_wf = load_yaml_file(CI_WORKFLOW_PATH)
        test_build_wf = load_yaml_file(TEST_BUILD_WORKFLOW_PATH)
        release_wf = load_yaml_file(RELEASE_WORKFLOW_PATH)
        tauri_conf = json.loads(TAURI_CONF_PATH.read_text(encoding="utf-8"))

        # Workflow display names match verbatim.
        for wf_name in (release_wf["name"], test_build_wf["name"]):
            self.assertIn(wf_name, text, f"Runbook must name workflow `{wf_name}` verbatim")

        # Release workflow dispatch inputs (`tag`, `platforms`) and choices (`both`, `windows`, `macos`).
        release_inputs = release_wf["on"]["workflow_dispatch"]["inputs"]
        self.assertEqual(set(release_inputs.keys()), {"tag", "platforms"})
        for input_name in ("tag", "platforms"):
            self.assertIn(
                f"`{input_name}`",
                text,
                f"Runbook must document release.yml dispatch input `{input_name}`",
            )
        for choice in release_inputs["platforms"]["options"]:
            self.assertIn(
                f"`{choice}`",
                text,
                f"Runbook must document release.yml platforms choice `{choice}`",
            )

        # Release workflow 4-stage job IDs match live release.yml.
        for job_id in ("preflight", "verify", "prepare-release", "release-windows", "release-macos"):
            self.assertIn(job_id, release_wf["jobs"])
            self.assertIn(
                f"`{job_id}`",
                text,
                f"Runbook must reference release.yml job `{job_id}` verbatim",
            )

        # Test-build workflow dispatch input (`platform`) and choices (`macos`, `windows`, `both`).
        tb_inputs = test_build_wf["on"]["workflow_dispatch"]["inputs"]
        self.assertEqual(set(tb_inputs.keys()), {"platform"})
        self.assertIn("`platform`", text, "Runbook must document test-build.yml input `platform`")
        for choice in tb_inputs["platform"]["options"]:
            self.assertIn(f"`{choice}`", text)

        # Required branch-protection CI check names match ci.yml matrix targets.
        ci_targets = {
            entry["target"] for entry in ci_wf["jobs"]["test"]["strategy"]["matrix"]["include"]
        }
        self.assertEqual(ci_targets, {"x86_64-pc-windows-msvc", "aarch64-apple-darwin"})
        for target in sorted(ci_targets):
            self.assertIn(
                target,
                text,
                f"Runbook must reference required CI check `{target}` verbatim",
            )

        # Artifact/checksum filenames and live Windows auto-updater endpoint match verbatim.
        for artifact_name in ("SHA256SUMS-windows.txt", "SHA256SUMS-macos.txt", "latest.json"):
            self.assertIn(
                artifact_name,
                text,
                f"Runbook must document artifact/checksum filename `{artifact_name}` verbatim",
            )

        updater_endpoints = tauri_conf["plugins"]["updater"]["endpoints"]
        self.assertTrue(updater_endpoints)
        self.assertIn(
            updater_endpoints[0],
            text,
            "Runbook must document the exact live Windows updater endpoint URL from tauri.conf.json",
        )


if __name__ == "__main__":
    unittest.main()
