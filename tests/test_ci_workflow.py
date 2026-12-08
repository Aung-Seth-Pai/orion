"""Static workflow contract tests for Orion's GitHub Actions workflows.

Parses `.github/workflows/ci.yml`, `.github/workflows/test-build.yml`, and
`.github/workflows/release.yml` using the zero-dependency stdlib YAML parser
and verifies trigger scoping, concurrency, least-privilege permissions, secret
isolation, branch-protection check names, checkout refs/history, integrity
checks, 4-stage release gating, idempotent Draft preparation, caching, and
no-updater overlay configuration.
"""

from __future__ import annotations

import json
import os
import re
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

TESTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TESTS_DIR.parent
if str(TESTS_DIR) not in sys.path:
    sys.path.insert(0, str(TESTS_DIR))

from workflow_yaml import load_yaml_file, load_yaml_text  # noqa: E402

CI_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "ci.yml"
TEST_BUILD_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "test-build.yml"
RELEASE_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "release.yml"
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


def _normalize_needs(needs_value: object) -> set[str]:
    if isinstance(needs_value, str):
        return {needs_value}
    if isinstance(needs_value, list):
        return {str(item) for item in needs_value}
    return set()


def _extract_python_heredoc(run_script: str) -> str | None:
    match = re.search(
        r"python3\s+-\s*<<\s*'([A-Za-z0-9_]+)'\n(.*?)\n\1(?:\n|$)",
        run_script,
        re.DOTALL,
    )
    if not match:
        return None
    return match.group(2)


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


class TestReleaseWorkflowContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.raw_text = RELEASE_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.workflow = load_yaml_file(RELEASE_WORKFLOW_PATH)
        cls.jobs = cls.workflow.get("jobs", {})

    def test_triggers_on_v_tags_and_manual_dispatch_requiring_existing_tag_without_tag_creation(
        self,
    ) -> None:
        triggers = self.workflow.get("on")
        self.assertIsInstance(triggers, dict, "release.yml must define an 'on' mapping")
        self.assertEqual(
            set(triggers.keys()),
            {"push", "workflow_dispatch"},
            "release.yml must trigger only on tag push and workflow_dispatch",
        )
        self.assertEqual(
            triggers["push"],
            {"tags": ["v*"]},
            "push trigger must match v* tags only",
        )

        dispatch_inputs = triggers["workflow_dispatch"]["inputs"]
        tag_input = dispatch_inputs["tag"]
        self.assertIs(tag_input.get("required"), True)
        self.assertEqual(tag_input.get("type"), "string")
        tag_desc = str(tag_input.get("description", "")).lower()
        self.assertNotIn(
            "created if it does not exist",
            tag_desc,
            "tag input must not claim missing tags are created",
        )
        self.assertIn(
            "existing",
            tag_desc,
            "tag input description must state that an existing v* tag is required",
        )
        self.assertNotIn(
            "created if it does not exist",
            self.raw_text.lower(),
            "release.yml must not claim tag creation anywhere",
        )

        platforms_input = dispatch_inputs["platforms"]
        self.assertEqual(platforms_input.get("type"), "choice")
        self.assertEqual(platforms_input.get("default"), "both")
        self.assertEqual(platforms_input.get("options"), ["both", "windows", "macos"])

    def test_enforces_four_stage_dependency_graph_scoped_permissions_and_release_environment(
        self,
    ) -> None:
        self.assertEqual(
            self.workflow.get("permissions"),
            {"contents": "read"},
            "release.yml must declare explicit top-level permissions: { contents: read }",
        )
        self.assertEqual(
            set(self.jobs.keys()),
            {"preflight", "verify", "prepare-release", "release-windows", "release-macos"},
            "release.yml must implement the 4-stage pipeline with isolated Windows and macOS Stage 4 jobs",
        )

        preflight = self.jobs["preflight"]
        verify = self.jobs["verify"]
        prepare = self.jobs["prepare-release"]
        rel_win = self.jobs["release-windows"]
        rel_mac = self.jobs["release-macos"]

        # Dependency DAG: preflight -> verify -> prepare-release -> (release-windows, release-macos)
        self.assertEqual(_normalize_needs(preflight.get("needs")), set())
        self.assertEqual(_normalize_needs(verify.get("needs")), {"preflight"})
        self.assertEqual(_normalize_needs(prepare.get("needs")), {"preflight", "verify"})
        self.assertEqual(_normalize_needs(rel_win.get("needs")), {"preflight", "prepare-release"})
        self.assertEqual(_normalize_needs(rel_mac.get("needs")), {"preflight", "prepare-release"})

        # Stages 1 and 2: read-only, no release environment
        for name, job in (("preflight", preflight), ("verify", verify)):
            if "permissions" in job:
                self.assertEqual(
                    job["permissions"],
                    {"contents": "read"},
                    f"{name} must not elevate permissions beyond contents: read",
                )
            self.assertNotIn(
                "environment",
                job,
                f"{name} must not enter the protected release environment",
            )

        # Stages 3 and 4: release environment + contents: write
        for name, job in (
            ("prepare-release", prepare),
            ("release-windows", rel_win),
            ("release-macos", rel_mac),
        ):
            self.assertEqual(
                job.get("environment"),
                "release",
                f"{name} must run inside the protected 'release' environment",
            )
            self.assertEqual(
                job.get("permissions"),
                {"contents": "write"},
                f"{name} must scope elevated permissions strictly to contents: write",
            )

    def test_isolates_signing_secret_exclusively_to_windows_stage_4_and_keeps_other_jobs_secret_free(
        self,
    ) -> None:
        for job_name in ("preflight", "verify", "prepare-release", "release-macos"):
            serialized = json.dumps(self.jobs[job_name], sort_keys=True)
            self.assertIsNone(
                re.search(r"\bsecrets\.", serialized),
                f"job '{job_name}' must reference zero secrets",
            )
            self.assertNotIn(
                "TAURI_SIGNING_PRIVATE_KEY",
                serialized,
                f"job '{job_name}' must never reference TAURI_SIGNING_PRIVATE_KEY",
            )

        win_steps = self.jobs["release-windows"].get("steps", [])
        tauri_steps = [
            s
            for s in win_steps
            if isinstance(s, dict)
            and str(s.get("uses", "")).startswith("tauri-apps/tauri-action@")
        ]
        self.assertEqual(len(tauri_steps), 1)
        win_env = tauri_steps[0].get("env", {})
        self.assertEqual(
            win_env.get("TAURI_SIGNING_PRIVATE_KEY"),
            "${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}",
            "release-windows must pass TAURI_SIGNING_PRIVATE_KEY to tauri-action",
        )
        self.assertNotIn("APPLE_SIGNING_IDENTITY", win_env)

    def test_stage_1_preflight_validates_remote_tag_main_ancestry_module_1_and_repo_integrity(
        self,
    ) -> None:
        preflight = self.jobs["preflight"]
        self.assertEqual(preflight.get("runs-on"), "ubuntu-latest")

        outputs = preflight.get("outputs", {})
        for required_output in (
            "tag",
            "version",
            "prerelease",
            "matrix",
            "run_windows",
            "run_macos",
        ):
            self.assertIn(
                required_output,
                outputs,
                f"preflight must expose output '{required_output}'",
            )

        steps = preflight.get("steps", [])
        self.assertGreaterEqual(len(steps), 2)
        checkout = steps[0]
        self.assertTrue(str(checkout.get("uses", "")).startswith("actions/checkout@"))
        self.assertEqual(
            checkout.get("with", {}).get("fetch-depth"),
            0,
            "preflight checkout must use fetch-depth: 0 for origin/main ancestry and check_map.py",
        )

        all_runs = "\n".join(_step_commands(steps))
        self.assertIn("git ls-remote", all_runs, "preflight must verify remote tag existence")
        self.assertIn("refs/tags/", all_runs, "preflight must check exact refs/tags/<tag>")
        self.assertIn(
            "git merge-base --is-ancestor",
            all_runs,
            "preflight must verify tagged commit is an ancestor of origin/main",
        )
        self.assertIn("origin/main", all_runs)
        self.assertRegex(
            all_runs,
            r"scripts/release_version\.py\s+preflight\b",
            "preflight must invoke Module 1 release_version.py preflight",
        )
        self.assertIn("--github-output", all_runs)
        self.assertIn("ralph/expectations.py check", all_runs)
        self.assertIn("ralph/check_map.py", all_runs)

    def test_stage_2_verify_checks_out_exact_tag_and_runs_full_checks_with_caches(
        self,
    ) -> None:
        verify = self.jobs["verify"]
        strategy = verify.get("strategy", {})
        self.assertIs(strategy.get("fail-fast"), False)
        self.assertEqual(
            strategy.get("matrix"),
            "${{ fromJSON(needs.preflight.outputs.matrix) }}",
        )
        self.assertEqual(verify.get("runs-on"), "${{ matrix.platform }}")

        steps = verify.get("steps", [])
        checkout = steps[0]
        self.assertTrue(str(checkout.get("uses", "")).startswith("actions/checkout@"))
        self.assertEqual(
            checkout.get("with", {}).get("ref"),
            "refs/tags/${{ needs.preflight.outputs.tag }}",
            "verify must check out the exact resolved tag ref",
        )
        self.assertEqual(
            checkout.get("with", {}).get("fetch-depth"),
            0,
            "verify must use fetch-depth: 0 so live check_map tests succeed",
        )

        node_steps = [
            s for s in steps if str(s.get("uses", "")).startswith("actions/setup-node@")
        ]
        self.assertEqual(len(node_steps), 1)
        self.assertEqual(node_steps[0].get("with", {}).get("cache"), "npm")

        rust_cache_steps = [
            s for s in steps if str(s.get("uses", "")).startswith("Swatinem/rust-cache@")
        ]
        self.assertEqual(len(rust_cache_steps), 1)
        self.assertEqual(rust_cache_steps[0].get("with", {}).get("workspaces"), "src-tauri")

        all_runs = "\n".join(_step_commands(steps))
        self.assertRegex(all_runs, r"\bnpm ci\b")
        self.assertNotRegex(all_runs, r"\bnpm install\b")
        self.assertRegex(all_runs, r"\bnpm run build\b")
        self.assertRegex(all_runs, r"\bnpm test\b")
        self.assertRegex(all_runs, r"-m\s+unittest\s+discover\b")
        self.assertRegex(
            all_runs,
            r"cargo test\s+--lib\s+--tests\s+--target\s+\$\{\{\s*matrix\.target\s*\}\}",
        )
        self.assertRegex(
            all_runs,
            r"cargo clippy\b.*--all-targets\b.*--\s+-D\s+warnings",
        )

    def test_stage_3_prepare_release_idempotently_manages_single_draft_and_published_releases(
        self,
    ) -> None:
        prepare = self.jobs["prepare-release"]
        self.assertEqual(prepare.get("runs-on"), "ubuntu-latest")
        self.assertIn("release_id", prepare.get("outputs", {}))

        steps = prepare.get("steps", [])
        checkout = steps[0]
        self.assertTrue(str(checkout.get("uses", "")).startswith("actions/checkout@"))
        self.assertEqual(
            checkout.get("with", {}).get("ref"),
            "refs/tags/${{ needs.preflight.outputs.tag }}",
            "prepare-release must check out the exact tag ref to read RELEASE_NOTES.md",
        )

        prepare_steps = [s for s in steps if s.get("id") == "prepare"]
        self.assertEqual(len(prepare_steps), 1)
        prepare_step = prepare_steps[0]
        step_env = prepare_step.get("env", {})
        self.assertEqual(step_env.get("RELEASE_TAG"), "${{ needs.preflight.outputs.tag }}")
        self.assertEqual(
            step_env.get("IS_PRERELEASE"), "${{ needs.preflight.outputs.prerelease }}"
        )
        self.assertEqual(step_env.get("GH_TOKEN"), "${{ github.token }}")

        script = _extract_python_heredoc(str(prepare_step.get("run", "")))
        self.assertIsNotNone(
            script,
            "prepare-release must embed a verifiable python3 heredoc managing GitHub Releases",
        )
        assert script is not None

        # Exercise the exact Stage 3 Python script in an isolated subprocess with
        # a socket-free urllib.request.urlopen harness (works inside sandboxes).
        harness = (
            "import json, os, sys, urllib.request\n"
            "from pathlib import Path\n"
            "cfg = json.loads(Path(os.environ['MOCK_CONFIG_PATH']).read_text(encoding='utf-8'))\n"
            "log_path = Path(os.environ['MOCK_LOG_PATH'])\n"
            "requests_log = []\n"
            "next_id = [9001]\n"
            "class FakeResp:\n"
            "    def __init__(self, payload):\n"
            "        self._raw = json.dumps(payload).encode('utf-8')\n"
            "    def read(self):\n"
            "        return self._raw\n"
            "    def __enter__(self):\n"
            "        return self\n"
            "    def __exit__(self, *args):\n"
            "        return None\n"
            "def fake_urlopen(req, timeout=None):\n"
            "    method = req.get_method()\n"
            "    body = json.loads(req.data.decode('utf-8')) if req.data else None\n"
            "    requests_log.append({'method': method, 'url': req.full_url, 'auth': req.get_header('Authorization'), 'body': body})\n"
            "    log_path.write_text(json.dumps(requests_log), encoding='utf-8')\n"
            "    if method == 'GET':\n"
            "        import urllib.parse as _up\n"
            "        qs = _up.parse_qs(_up.urlparse(req.full_url).query)\n"
            "        page = qs.get('page', ['1'])[0]\n"
            "        return FakeResp(cfg['pages'].get(page, []))\n"
            "    if method == 'POST':\n"
            "        rid = next_id[0]\n"
            "        next_id[0] += 1\n"
            "        return FakeResp({'id': rid, 'html_url': f'https://github.com/example/orion/releases/{rid}', **body})\n"
            "    if method == 'PATCH':\n"
            "        rid = int(req.full_url.rsplit('/', 1)[-1])\n"
            "        return FakeResp({'id': rid, 'html_url': f'https://github.com/example/orion/releases/{rid}', **body})\n"
            "    raise AssertionError(f'unexpected method {method}')\n"
            "urllib.request.urlopen = fake_urlopen\n"
            "code = Path(os.environ['STAGE3_SCRIPT_PATH']).read_text(encoding='utf-8')\n"
            "exec(compile(code, 'prepare-release', 'exec'), {'__name__': '__main__'})\n"
        )

        def run_prepare(
            *,
            tag: str,
            prerelease: str,
            notes: str,
            pages: dict[int, list[dict]],
        ) -> tuple[subprocess.CompletedProcess[str], dict[str, str], list[dict]]:
            with tempfile.TemporaryDirectory(prefix="orion_prepare_") as tmp:
                tmp_path = Path(tmp)
                (tmp_path / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")
                script_path = tmp_path / "stage3.py"
                script_path.write_text(script, encoding="utf-8")
                cfg_path = tmp_path / "mock_cfg.json"
                cfg_path.write_text(
                    json.dumps({"pages": {str(k): v for k, v in pages.items()}}),
                    encoding="utf-8",
                )
                log_path = tmp_path / "mock_log.json"
                gh_out = tmp_path / "github_output.txt"
                env = os.environ.copy()
                env.update(
                    {
                        "GITHUB_API_URL": "https://api.github.test",
                        "GITHUB_REPOSITORY": "example/orion",
                        "GITHUB_OUTPUT": str(gh_out),
                        "GH_TOKEN": "test-token-123",
                        "RELEASE_TAG": tag,
                        "IS_PRERELEASE": prerelease,
                        "MOCK_CONFIG_PATH": str(cfg_path),
                        "MOCK_LOG_PATH": str(log_path),
                        "STAGE3_SCRIPT_PATH": str(script_path),
                    }
                )
                proc = subprocess.run(
                    [sys.executable, "-c", harness],
                    cwd=str(tmp_path),
                    env=env,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    check=False,
                )
                outputs: dict[str, str] = {}
                if gh_out.is_file():
                    for line in gh_out.read_text(encoding="utf-8").splitlines():
                        if "=" in line:
                            k, v = line.split("=", 1)
                            outputs[k] = v
                reqs = (
                    json.loads(log_path.read_text(encoding="utf-8"))
                    if log_path.is_file()
                    else []
                )
                return proc, outputs, reqs

        # Case 1: No existing release -> creates Draft with prerelease flag propagated.
        proc, outputs, reqs = run_prepare(
            tag="v0.6.0-rc.1",
            prerelease="true",
            notes="Orion v0.6.0-rc.1 — Release candidate.\n",
            pages={1: []},
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(outputs.get("release_id"), "9001")
        self.assertTrue(
            all("/releases/tags/" not in r["url"] for r in reqs),
            "prepare-release must list /releases instead of /releases/tags/{tag} so Drafts are found",
        )
        post_reqs = [r for r in reqs if r["method"] == "POST"]
        self.assertEqual(len(post_reqs), 1)
        self.assertEqual(
            post_reqs[0]["body"],
            {
                "tag_name": "v0.6.0-rc.1",
                "name": "Orion v0.6.0-rc.1",
                "body": "Orion v0.6.0-rc.1 — Release candidate.\n",
                "draft": True,
                "prerelease": True,
            },
        )

        # Case 2: Existing Draft on page 2 -> reuses ID and refreshes body via PATCH.
        filler = [{"id": i, "tag_name": f"v0.0.{i}", "draft": False} for i in range(100)]
        proc, outputs, reqs = run_prepare(
            tag="v0.6.0",
            prerelease="false",
            notes="Orion v0.6.0 — Updated notes.\n",
            pages={
                1: filler,
                2: [
                    {
                        "id": 777,
                        "tag_name": "v0.6.0",
                        "draft": True,
                        "prerelease": True,
                        "body": "Old draft body",
                        "html_url": "https://github.com/example/orion/releases/777",
                    }
                ],
            },
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(outputs.get("release_id"), "777")
        self.assertEqual([r for r in reqs if r["method"] == "POST"], [])
        patch_reqs = [r for r in reqs if r["method"] == "PATCH"]
        self.assertEqual(len(patch_reqs), 1)
        self.assertTrue(patch_reqs[0]["url"].endswith("/releases/777"))
        self.assertEqual(patch_reqs[0]["body"]["draft"], True)
        self.assertEqual(patch_reqs[0]["body"]["prerelease"], False)
        self.assertEqual(patch_reqs[0]["body"]["body"], "Orion v0.6.0 — Updated notes.\n")

        # Case 3: Already-published release -> reuses ID with zero POST/PATCH mutations.
        proc, outputs, reqs = run_prepare(
            tag="v0.6.0",
            prerelease="false",
            notes="Orion v0.6.0 — Notes in git.\n",
            pages={
                1: [
                    {
                        "id": 888,
                        "tag_name": "v0.6.0",
                        "draft": False,
                        "prerelease": False,
                        "body": "Manually edited live release notes",
                        "html_url": "https://github.com/example/orion/releases/tag/v0.6.0",
                    }
                ]
            },
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(outputs.get("release_id"), "888")
        self.assertEqual([r for r in reqs if r["method"] in ("POST", "PATCH")], [])

    def test_stage_4_release_jobs_checkout_exact_tag_cache_builds_upload_to_prepared_draft_and_isolate_updater_config(
        self,
    ) -> None:
        self.assertNotRegex(
            self.raw_text,
            r"\bnpm install\b",
            "release.yml must use npm ci everywhere and never unpinned npm install",
        )
        self.assertNotRegex(
            self.raw_text,
            r"releaseDraft:\s*false",
            "release.yml must never auto-publish releases with releaseDraft: false",
        )

        win_job = self.jobs["release-windows"]
        mac_job = self.jobs["release-macos"]

        self.assertEqual(win_job.get("runs-on"), "windows-latest")
        self.assertIn("needs.preflight.outputs.run_windows == 'true'", str(win_job.get("if", "")))
        self.assertEqual(mac_job.get("runs-on"), "macos-15")
        self.assertIn("needs.preflight.outputs.run_macos == 'true'", str(mac_job.get("if", "")))

        for job_name, job, expected_target in (
            ("release-windows", win_job, "x86_64-pc-windows-msvc"),
            ("release-macos", mac_job, "aarch64-apple-darwin"),
        ):
            steps = job.get("steps", [])
            checkout = steps[0]
            self.assertTrue(str(checkout.get("uses", "")).startswith("actions/checkout@"))
            self.assertEqual(
                checkout.get("with", {}).get("ref"),
                "refs/tags/${{ needs.preflight.outputs.tag }}",
                f"{job_name} must check out the exact tag ref",
            )

            node_steps = [
                s for s in steps if str(s.get("uses", "")).startswith("actions/setup-node@")
            ]
            self.assertEqual(len(node_steps), 1)
            self.assertEqual(node_steps[0].get("with", {}).get("cache"), "npm")

            rust_cache_steps = [
                s for s in steps if str(s.get("uses", "")).startswith("Swatinem/rust-cache@")
            ]
            self.assertEqual(len(rust_cache_steps), 1)
            self.assertEqual(rust_cache_steps[0].get("with", {}).get("workspaces"), "src-tauri")

            all_runs = "\n".join(_step_commands(steps))
            self.assertRegex(all_runs, r"\bnpm ci\b", f"{job_name} must run npm ci")

            tauri_steps = [
                s
                for s in steps
                if str(s.get("uses", "")).startswith("tauri-apps/tauri-action@")
            ]
            self.assertEqual(len(tauri_steps), 1, f"{job_name} must have one tauri-action step")
            tauri_with = tauri_steps[0].get("with", {})
            self.assertEqual(
                tauri_with.get("releaseId"),
                "${{ needs.prepare-release.outputs.release_id }}",
                f"{job_name} must upload to the pre-created release_id from Stage 3",
            )
            args = str(tauri_with.get("args", ""))
            self.assertIn(f"--target {expected_target}", args)

            if job_name == "release-windows":
                self.assertIs(
                    tauri_with.get("includeUpdaterJson"),
                    True,
                    "release-windows must enable includeUpdaterJson: true",
                )
                self.assertNotIn(
                    "tauri.conf.no-updater.json",
                    args,
                    "release-windows must not disable updater artifacts",
                )
            else:
                self.assertIs(
                    tauri_with.get("includeUpdaterJson"),
                    False,
                    "release-macos must disable includeUpdaterJson",
                )
                self.assertRegex(
                    args,
                    r"(?:--config|-c)\s+src-tauri/tauri\.conf\.no-updater\.json\b",
                    "release-macos must apply the no-updater config overlay",
                )
                self.assertEqual(
                    tauri_steps[0].get("env", {}).get("APPLE_SIGNING_IDENTITY"),
                    "-",
                    "release-macos must apply ad-hoc signing identity '-'",
                )

    def test_stage_4_runs_post_build_verification_and_uploads_per_platform_checksums_to_prepared_release(
        self,
    ) -> None:
        win_steps = self.jobs["release-windows"].get("steps", [])
        mac_steps = self.jobs["release-macos"].get("steps", [])

        def find_step_index(steps: list[dict], predicate) -> int | None:
            for idx, step in enumerate(steps):
                if isinstance(step, dict) and predicate(step):
                    return idx
            return None

        # --- Windows Stage 4 verification & SHA256SUMS-windows.txt ---
        win_tauri_idx = find_step_index(
            win_steps, lambda s: str(s.get("uses", "")).startswith("tauri-apps/tauri-action@")
        )
        win_verify_idx = find_step_index(
            win_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "verify-windows" in str(s.get("run", "")),
        )
        win_sums_idx = find_step_index(
            win_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "checksums" in str(s.get("run", ""))
            and "SHA256SUMS-windows.txt" in str(s.get("run", "")),
        )
        win_upload_idx = find_step_index(
            win_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "upload-release-asset" in str(s.get("run", ""))
            and "SHA256SUMS-windows.txt" in str(s.get("run", "")),
        )
        self.assertIsNotNone(win_tauri_idx)
        self.assertIsNotNone(
            win_verify_idx,
            "release-windows must run scripts/release_verify.py verify-windows after build",
        )
        self.assertIsNotNone(
            win_sums_idx,
            "release-windows must generate SHA256SUMS-windows.txt via scripts/release_verify.py checksums",
        )
        self.assertIsNotNone(
            win_upload_idx,
            "release-windows must upload SHA256SUMS-windows.txt to the prepared release ID",
        )
        self.assertLess(win_tauri_idx, win_verify_idx)
        self.assertLessEqual(win_verify_idx, win_sums_idx)
        self.assertLessEqual(win_sums_idx, win_upload_idx)

        win_post_text = "\n".join(_step_commands(win_steps[win_tauri_idx + 1 :]))
        self.assertIn("download-release-asset", win_post_text)
        self.assertIn("latest.json", win_post_text)
        self.assertIn("--expected-version", win_post_text)
        self.assertIn("--updater-json", win_post_text)
        self.assertIn(".msi", win_post_text)
        self.assertIn(".exe", win_post_text)
        self.assertNotIn("SHA256SUMS-macos.txt", win_post_text)

        win_post_serialized = json.dumps(win_steps[win_tauri_idx + 1 :], sort_keys=True)
        self.assertIn("needs.prepare-release.outputs.release_id", win_post_serialized)
        self.assertIn("needs.preflight.outputs.version", win_post_serialized)
        self.assertIn("${{ github.token }}", win_post_serialized)
        self.assertIsNone(
            re.search(r"\bsecrets\.", win_post_serialized),
            "post-build Windows verification/checksum steps must not reference signing secrets",
        )

        # --- macOS Stage 4 verification & SHA256SUMS-macos.txt ---
        mac_tauri_idx = find_step_index(
            mac_steps, lambda s: str(s.get("uses", "")).startswith("tauri-apps/tauri-action@")
        )
        mac_verify_idx = find_step_index(
            mac_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "verify-macos" in str(s.get("run", "")),
        )
        mac_sums_idx = find_step_index(
            mac_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "checksums" in str(s.get("run", ""))
            and "SHA256SUMS-macos.txt" in str(s.get("run", "")),
        )
        mac_upload_idx = find_step_index(
            mac_steps,
            lambda s: "scripts/release_verify.py" in str(s.get("run", ""))
            and "upload-release-asset" in str(s.get("run", ""))
            and "SHA256SUMS-macos.txt" in str(s.get("run", "")),
        )
        self.assertIsNotNone(mac_tauri_idx)
        self.assertIsNotNone(
            mac_verify_idx,
            "release-macos must run scripts/release_verify.py verify-macos after build",
        )
        self.assertIsNotNone(
            mac_sums_idx,
            "release-macos must generate SHA256SUMS-macos.txt via scripts/release_verify.py checksums",
        )
        self.assertIsNotNone(
            mac_upload_idx,
            "release-macos must upload SHA256SUMS-macos.txt to the prepared release ID",
        )
        self.assertLess(mac_tauri_idx, mac_verify_idx)
        self.assertLessEqual(mac_verify_idx, mac_sums_idx)
        self.assertLessEqual(mac_sums_idx, mac_upload_idx)

        mac_post_text = "\n".join(_step_commands(mac_steps[mac_tauri_idx + 1 :]))
        self.assertIn("aarch64-apple-darwin/release/bundle", mac_post_text)
        self.assertIn(".dmg", mac_post_text)
        self.assertNotIn("SHA256SUMS-windows.txt", mac_post_text)

        mac_post_serialized = json.dumps(mac_steps[mac_tauri_idx + 1 :], sort_keys=True)
        self.assertIn("needs.prepare-release.outputs.release_id", mac_post_serialized)
        self.assertIn("${{ github.token }}", mac_post_serialized)

        # Resolved COMPROMISE(019) deferral notes must be removed.
        self.assertNotIn("deferred to 020", self.raw_text)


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
