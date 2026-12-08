"""Static workflow contract tests for Orion's GitHub Actions workflows.

Parses `.github/workflows/ci.yml` using the zero-dependency stdlib YAML parser
and verifies trigger scoping, concurrency, least-privilege permissions, zero
secrets, branch-protection check names, full-history checkout, early integrity
checks, production frontend build, test suites, and strict Rust clippy.
"""

from __future__ import annotations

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

from workflow_yaml import load_yaml_file, load_yaml_text  # noqa: E402

CI_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "ci.yml"
TEST_BUILD_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "test-build.yml"
TAURI_CONF_PATH = REPO_ROOT / "src-tauri" / "tauri.conf.json"
NO_UPDATER_OVERLAY_PATH = REPO_ROOT / "src-tauri" / "tauri.conf.no-updater.json"

EXPECTED_UPDATER_ENDPOINT = (
    "https://github.com/Aung-Seth-Pai/orion/releases/latest/download/latest.json"
)
EXPECTED_UPDATER_PUBKEY = (
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDEyNTRDN0YyNzgzQTY5NTE"
    "KUldSUmFUcDQ4c2RVRXFtZzBMS0huc0ZPOEhseWZYVXo2YjQ0NWZNWXVjVHNWRHF4QXg5L0hNNkIK"
)


def _step_commands(steps: list[dict]) -> list[str]:
    return [str(step["run"]) for step in steps if isinstance(step, dict) and "run" in step]


class TestCiWorkflowContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.raw_text = CI_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.workflow = load_yaml_file(CI_WORKFLOW_PATH)
        cls.jobs = cls.workflow.get("jobs", {})
        cls.test_job = cls.jobs.get("test", {})
        cls.steps = cls.test_job.get("steps", [])

    def test_triggers_only_on_pr_to_main_push_to_main_and_manual_dispatch(self) -> None:
        triggers = self.workflow.get("on")
        self.assertIsInstance(triggers, dict, "ci.yml must define an 'on' mapping")
        self.assertEqual(
            set(triggers.keys()),
            {"pull_request", "push", "workflow_dispatch"},
            "ci.yml must trigger only on pull_request, push, and workflow_dispatch",
        )
        self.assertNotIn("pull_request_target", triggers)
        self.assertEqual(
            triggers["pull_request"],
            {"branches": ["main"]},
            "pull_request trigger must target main branch",
        )
        self.assertEqual(
            triggers["push"],
            {"branches": ["main"]},
            "push trigger must target main only (no duplicate '**' branch pushes)",
        )

    def test_concurrency_cancels_only_pull_requests_and_never_main(self) -> None:
        concurrency = self.workflow.get("concurrency")
        self.assertIsInstance(concurrency, dict, "ci.yml must declare concurrency")
        group = str(concurrency.get("group", ""))
        self.assertIn("github.workflow", group, "concurrency group must scope by workflow")
        self.assertIn("github.ref", group, "concurrency group must scope by ref")

        cancel_expr = concurrency.get("cancel-in-progress")
        self.assertIsInstance(
            cancel_expr,
            str,
            "cancel-in-progress must be a conditional expression, not unconditional true",
        )
        self.assertIn(
            "github.event_name == 'pull_request'",
            cancel_expr,
            "concurrency must cancel in-progress runs only for pull requests",
        )

    def test_declares_read_only_permissions_zero_secrets_and_no_privileged_pr_triggers(
        self,
    ) -> None:
        self.assertEqual(
            self.workflow.get("permissions"),
            {"contents": "read"},
            "ci.yml must declare explicit top-level permissions: { contents: read }",
        )
        for job_name, job in self.jobs.items():
            if isinstance(job, dict) and "permissions" in job:
                self.assertEqual(
                    job["permissions"],
                    {"contents": "read"},
                    f"job '{job_name}' must not elevate permissions beyond contents: read",
                )
        self.assertIsNone(
            re.search(r"\bsecrets\.", self.raw_text),
            "ci.yml must not reference any GitHub secrets",
        )
        self.assertNotIn(
            "pull_request_target",
            self.raw_text,
            "ci.yml must never use pull_request_target",
        )

    def test_preserves_exact_required_branch_protection_job_names(self) -> None:
        self.assertEqual(
            self.test_job.get("name"),
            "${{ matrix.target }}",
            "CI matrix job name must remain '${{ matrix.target }}' for branch protection",
        )
        include = self.test_job.get("strategy", {}).get("matrix", {}).get("include", [])
        targets_by_platform = {entry["platform"]: entry["target"] for entry in include}
        self.assertEqual(
            targets_by_platform,
            {
                "windows-latest": "x86_64-pc-windows-msvc",
                "macos-15": "aarch64-apple-darwin",
            },
            "CI matrix must preserve exact Windows and Apple Silicon macOS target names",
        )

    def test_checks_out_full_git_history_and_runs_repo_integrity_checks_early(
        self,
    ) -> None:
        self.assertGreaterEqual(len(self.steps), 3)
        checkout_step = self.steps[0]
        self.assertTrue(
            str(checkout_step.get("uses", "")).startswith("actions/checkout@"),
            "first CI step must be actions/checkout",
        )
        self.assertEqual(
            checkout_step.get("with", {}).get("fetch-depth"),
            0,
            "actions/checkout must use fetch-depth: 0 for system-map ancestry checks",
        )

        # Find indices of integrity check steps vs node/rust/build steps.
        expectations_idx = None
        check_map_idx = None
        npm_ci_idx = None
        for idx, step in enumerate(self.steps):
            run_cmd = str(step.get("run", ""))
            if "ralph/expectations.py" in run_cmd and "check" in run_cmd:
                expectations_idx = idx
            if "ralph/check_map.py" in run_cmd:
                check_map_idx = idx
            if re.search(r"\bnpm ci\b", run_cmd):
                npm_ci_idx = idx

        self.assertIsNotNone(
            expectations_idx, "ci.yml must run ralph/expectations.py check"
        )
        self.assertIsNotNone(check_map_idx, "ci.yml must run vendored ralph/check_map.py")
        self.assertIsNotNone(npm_ci_idx, "ci.yml must run npm ci")
        self.assertEqual(
            expectations_idx,
            1,
            "expectations.py check must run immediately after checkout for fast failure",
        )
        self.assertLess(
            check_map_idx,
            npm_ci_idx,
            "check_map.py must run early before dependency installation and builds",
        )
        self.assertLessEqual(
            check_map_idx,
            2,
            "check_map.py must run immediately after checkout before toolchain setup",
        )

    def test_runs_clean_install_full_frontend_build_all_test_suites_and_strict_clippy(
        self,
    ) -> None:
        all_runs = "\n".join(_step_commands(self.steps))
        self.assertRegex(all_runs, r"\bnpm ci\b")
        self.assertNotRegex(all_runs, r"\bnpm install\b")
        self.assertRegex(
            all_runs,
            r"\bnpm run build\b",
            "ci.yml must run full production frontend build (npm run build)",
        )
        self.assertRegex(all_runs, r"\bnpm test\b")
        self.assertRegex(
            all_runs,
            r"-m\s+unittest\s+discover\b",
            "ci.yml must run the Python unittest suite",
        )
        self.assertRegex(
            all_runs,
            r"cargo test\s+--lib\s+--tests\s+--target\s+\$\{\{\s*matrix\.target\s*\}\}",
            "ci.yml must run cargo test for the matrix target",
        )
        self.assertRegex(
            all_runs,
            r"cargo clippy\b.*--all-targets\b.*--\s+-D\s+warnings",
            "ci.yml must run strict cargo clippy --all-targets -- -D warnings",
        )


class TestTestBuildWorkflowContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.raw_text = TEST_BUILD_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.workflow = load_yaml_file(TEST_BUILD_WORKFLOW_PATH)
        cls.jobs = cls.workflow.get("jobs", {})
        cls.build_job = cls.jobs.get("build", {})
        cls.steps = cls.build_job.get("steps", [])

    def test_declares_read_only_permissions_zero_secrets_and_no_release_environment(
        self,
    ) -> None:
        self.assertEqual(
            self.workflow.get("permissions"),
            {"contents": "read"},
            "test-build.yml must declare explicit top-level permissions: { contents: read }",
        )
        for job_name, job in self.jobs.items():
            if not isinstance(job, dict):
                continue
            if "permissions" in job:
                self.assertEqual(
                    job["permissions"],
                    {"contents": "read"},
                    f"job '{job_name}' must not elevate permissions beyond contents: read",
                )
            self.assertNotIn(
                "environment",
                job,
                f"job '{job_name}' must not require a protected environment",
            )
        self.assertIsNone(
            re.search(r"\bsecrets\.", self.raw_text),
            "test-build.yml must reference zero GitHub secrets",
        )
        self.assertNotIn(
            "TAURI_SIGNING_PRIVATE_KEY",
            self.raw_text,
            "test-build.yml must not reference TAURI_SIGNING_PRIVATE_KEY",
        )

    def test_dispatches_manually_and_applies_no_updater_overlay_with_macos_adhoc_signing(
        self,
    ) -> None:
        triggers = self.workflow.get("on")
        self.assertIsInstance(triggers, dict)
        self.assertEqual(set(triggers.keys()), {"workflow_dispatch"})
        platform_input = triggers["workflow_dispatch"]["inputs"]["platform"]
        self.assertEqual(platform_input.get("options"), ["macos", "windows", "both"])

        tauri_steps = [
            s
            for s in self.steps
            if isinstance(s, dict)
            and str(s.get("uses", "")).startswith("tauri-apps/tauri-action@")
        ]
        self.assertEqual(len(tauri_steps), 1, "test-build.yml must have one tauri-action build step")
        tauri_step = tauri_steps[0]

        args = str(tauri_step.get("with", {}).get("args", ""))
        self.assertRegex(
            args,
            r"(?:--config|-c)\s+src-tauri/tauri\.conf\.no-updater\.json\b",
            "tauri-action build step must pass src-tauri/tauri.conf.no-updater.json on all platforms",
        )
        self.assertIn(
            "--target ${{ matrix.target }}",
            args,
            "tauri-action build step must target matrix.target",
        )

        env = tauri_step.get("env", {})
        self.assertIsInstance(env, dict)
        signing_expr = str(env.get("APPLE_SIGNING_IDENTITY", ""))
        self.assertIn("macos-15", signing_expr)
        self.assertIn("'-'", signing_expr)
        self.assertNotIn("TAURI_SIGNING_PRIVATE_KEY", env)

        all_runs = "\n".join(_step_commands(self.steps))
        self.assertRegex(all_runs, r"\bnpm ci\b")
        self.assertNotRegex(all_runs, r"\bnpm install\b")
        self.assertNotRegex(
            all_runs,
            r"\bcargo\s+(?:test|clippy)\b",
            "test-build.yml must stay build-only without re-running cargo test or clippy",
        )

    def test_runs_macos_bundle_verification_before_artifact_upload_with_14_day_retention(
        self,
    ) -> None:
        tauri_idx = None
        verify_idx = None
        upload_idx = None
        for idx, step in enumerate(self.steps):
            if not isinstance(step, dict):
                continue
            uses = str(step.get("uses", ""))
            run_cmd = str(step.get("run", ""))
            if uses.startswith("tauri-apps/tauri-action@"):
                tauri_idx = idx
            if "scripts/release_verify.py" in run_cmd and "verify-macos" in run_cmd:
                verify_idx = idx
            if uses.startswith("actions/upload-artifact@"):
                upload_idx = idx

        self.assertIsNotNone(tauri_idx, "expected tauri-action build step")
        self.assertIsNotNone(
            verify_idx,
            "test-build.yml must run scripts/release_verify.py verify-macos",
        )
        self.assertIsNotNone(upload_idx, "expected actions/upload-artifact step")
        self.assertLess(tauri_idx, verify_idx, "macOS verification must run after tauri build")
        self.assertLess(
            verify_idx,
            upload_idx,
            "macOS verification must run before artifact upload",
        )

        verify_step = self.steps[verify_idx]
        self.assertIn(
            "macos-15",
            str(verify_step.get("if", "")),
            "macOS verification step must be gated to macos-15",
        )

        upload_with = self.steps[upload_idx].get("with", {})
        self.assertEqual(upload_with.get("retention-days"), 14)
        self.assertEqual(upload_with.get("if-no-files-found"), "error")
        upload_paths = str(upload_with.get("path", ""))
        self.assertIn(".dmg", upload_paths)
        self.assertIn(".msi", upload_paths)
        self.assertIn(".exe", upload_paths)


class TestTauriUpdaterConfigContracts(unittest.TestCase):
    def test_no_updater_overlay_disables_only_updater_artifacts(self) -> None:
        self.assertTrue(
            NO_UPDATER_OVERLAY_PATH.is_file(),
            "src-tauri/tauri.conf.no-updater.json must exist",
        )
        overlay = json.loads(NO_UPDATER_OVERLAY_PATH.read_text(encoding="utf-8"))
        self.assertEqual(
            overlay,
            {"bundle": {"createUpdaterArtifacts": False}},
            "no-updater overlay must minimally set bundle.createUpdaterArtifacts to false",
        )

    def test_primary_tauri_conf_preserves_windows_updater_key_endpoint_and_artifacts_enabled(
        self,
    ) -> None:
        conf = json.loads(TAURI_CONF_PATH.read_text(encoding="utf-8"))
        self.assertIs(
            conf.get("bundle", {}).get("createUpdaterArtifacts"),
            True,
            "src-tauri/tauri.conf.json must keep bundle.createUpdaterArtifacts: true",
        )
        updater = conf.get("plugins", {}).get("updater", {})
        self.assertEqual(
            updater.get("endpoints"),
            [EXPECTED_UPDATER_ENDPOINT],
            "src-tauri/tauri.conf.json must preserve the exact Windows updater endpoint URL",
        )
        self.assertEqual(
            updater.get("pubkey"),
            EXPECTED_UPDATER_PUBKEY,
            "src-tauri/tauri.conf.json must preserve the exact Windows updater public key",
        )


class TestWorkflowYamlParser(unittest.TestCase):
    def test_parses_flow_mappings_sequences_and_block_scalars(self) -> None:
        doc = load_yaml_text(
            """
            name: Sample
            on:
              push:
                branches: [main]
              workflow_dispatch:
            permissions: { contents: read }
            jobs:
              check:
                steps:
                  - uses: actions/checkout@v4 # trailing comment
                    with:
                      fetch-depth: 0
                  - name: Run checks
                    run: |
                      echo "hello # not a comment"
                      python -m unittest discover -s tests -p "test_*.py"
            """
        )
        self.assertEqual(doc["on"]["push"]["branches"], ["main"])
        self.assertIsNone(doc["on"]["workflow_dispatch"])
        self.assertEqual(doc["permissions"], {"contents": "read"})
        steps = doc["jobs"]["check"]["steps"]
        self.assertEqual(steps[0]["uses"], "actions/checkout@v4")
        self.assertEqual(steps[0]["with"]["fetch-depth"], 0)
        self.assertIn('echo "hello # not a comment"', steps[1]["run"])


if __name__ == "__main__":
    unittest.main()
