#!/usr/bin/env python3
"""Static contracts for path-scoped CI and immutable workflow actions."""

from __future__ import annotations

import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

from workflow_contract_helpers import *  # noqa: E402, F401, F403
from release_workflow_contracts import ReleaseWorkflowContractTests  # noqa: E402, F401


class WorkflowYamlTests(unittest.TestCase):
    def test_checkout_text_is_canonical_across_runner_platforms(self) -> None:
        self.assertEqual(
            GIT_ATTRIBUTES_PATH.read_text(encoding="utf-8"),
            "* text=auto eol=lf\n",
        )

    def test_every_workflow_parses_without_duplicate_keys(self) -> None:
        paths = sorted(WORKFLOWS.glob("*.yml"))
        completed = subprocess.run(
            ["ruby", str(DUPLICATE_CHECK), *(str(path) for path in paths)],
            cwd=ROOT,
            check=False,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertIn(
            f"strict YAML parse passed: {len(paths)} file(s)", completed.stdout
        )

    def test_duplicate_key_detector_rejects_duplicate_mapping_key(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "duplicate.yml"
            path.write_text("job:\n  runs-on: one\n  runs-on: two\n", encoding="utf-8")
            completed = subprocess.run(
                ["ruby", str(DUPLICATE_CHECK), str(path)],
                check=False,
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
        self.assertEqual(completed.returncode, 1)
        self.assertIn("duplicate YAML key \"runs-on\"", completed.stderr)

    def test_every_external_action_uses_an_immutable_sha(self) -> None:
        violations = []
        uses_pattern = re.compile(r"^\s*uses:\s*([^\s#]+)", re.MULTILINE)
        immutable = re.compile(r"^[^@]+@[0-9a-f]{40}$")
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for action in uses_pattern.findall(path.read_text(encoding="utf-8")):
                if action.startswith("./"):
                    continue
                if immutable.fullmatch(action) is None:
                    violations.append(f"{path.name}: {action}")
        self.assertEqual(violations, [])

    def test_exact_rust_toolchain_is_consistent(self) -> None:
        workflows = "\n".join(
            path.read_text(encoding="utf-8")
            for path in sorted(WORKFLOWS.glob("*.yml"))
        )
        installs = re.findall(r"rustup toolchain install ([0-9.]+)", workflows)
        defaults = re.findall(r"rustup default ([0-9.]+)", workflows)
        self.assertGreater(len(installs), 0)
        self.assertEqual(set(installs), {RUST_VERSION})
        self.assertEqual(defaults, installs)
        self.assertIn(
            f'rust-version = "{RUST_VERSION}"',
            (ROOT / "Cargo.toml").read_text(encoding="utf-8"),
        )
        self.assertIn(
            f'channel = "{RUST_VERSION}"',
            (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"),
        )

    def test_linux_qt_dependency_profiles_cover_each_runner_role(self) -> None:
        def packages(
            profile: str,
            installer: Path = LINUX_DEPENDENCIES_PATH,
        ) -> list[str]:
            completed = subprocess.run(
                [str(installer), "list", profile],
                cwd=ROOT,
                check=False,
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            self.assertEqual(completed.returncode, 0, completed.stderr)
            result = completed.stdout.splitlines()
            self.assertEqual(
                len(result),
                len(set(result)),
                f"{profile} contains duplicate packages",
            )
            return result

        consumer = set(packages("sdk-consumer"))
        sdk_build = set(packages("sdk-build"))
        base_desktop_package = set(packages("desktop-package"))
        base_release_package = set(packages("release-package"))
        desktop_package = set(
            packages(
                "desktop-package",
                LINUX_PACKAGE_DEPENDENCIES_PATH,
            )
        )
        release_package = set(
            packages(
                "release-package",
                LINUX_PACKAGE_DEPENDENCIES_PATH,
            )
        )
        runtime = set(packages("appimage-runtime"))

        self.assertEqual(
            consumer,
            {"build-essential", "cmake", "libglvnd-dev", "ninja-build"},
        )
        self.assertTrue(
            {
                "libegl1-mesa-dev",
                "libgl1-mesa-dev",
                "libwayland-dev",
                "libx11-dev",
                "libxcb1-dev",
            }.issubset(sdk_build)
        )
        packaging = {"appstream", "desktop-file-utils", "patchelf"}
        self.assertEqual(base_desktop_package, consumer | packaging)
        self.assertEqual(base_release_package, sdk_build | packaging)
        self.assertEqual(
            desktop_package,
            base_desktop_package | QT_XCB_RUNTIME_PACKAGES,
        )
        self.assertEqual(
            release_package,
            base_release_package | QT_XCB_RUNTIME_PACKAGES,
        )
        self.assertEqual(runtime, {"libegl1", "libglx0", "libopengl0"})
        self.assertTrue(QT_XCB_RUNTIME_PACKAGES.isdisjoint(runtime))
        qt_builder = (ROOT / "tools" / "qt" / "build_qt.py").read_text(
            encoding="utf-8"
        )
        self.assertNotIn(LINUX_PACKAGE_DEPENDENCIES, qt_builder)


class CiWorkflowContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.ci = CI_PATH.read_text(encoding="utf-8")
        cls.platform = (WORKFLOWS / "ci-desktop-platform.yml").read_text(encoding="utf-8")
        cls.website = WEBSITE_PATH.read_text(encoding="utf-8")
        cls.website_preview = WEBSITE_PREVIEW_PATH.read_text(encoding="utf-8")
        cls.deploy_website_preview = DEPLOY_WEBSITE_PREVIEW_PATH.read_text(
            encoding="utf-8"
        )
        cls.reset_website_preview = RESET_WEBSITE_PREVIEW_PATH.read_text(
            encoding="utf-8"
        )
        cls.release_inputs = RELEASE_INPUTS_PATH.read_text(encoding="utf-8")
        cls.promotion = PROMOTION_PATH.read_text(encoding="utf-8")
        cls.canary_publish = CANARY_PUBLISH_PATH.read_text(encoding="utf-8")
        cls.canary_promotion = CANARY_PROMOTION_PATH.read_text(encoding="utf-8")
        cls.cache_cleanup = CACHE_CLEANUP_PATH.read_text(encoding="utf-8")

    def test_job_ids_exactly_match_aggregate_contract(self) -> None:
        expected = {
            required.CLASSIFIER_JOB,
            *required.JOB_SCOPES,
            "required",
        }
        self.assertEqual(workflow_job_ids(self.ci), expected)

        required_job = job_block(self.ci, "required")
        needs = set(re.findall(r"^      - ([a-zA-Z0-9_]+)$", required_job, re.MULTILINE))
        self.assertEqual(needs, expected - {"required"})
        self.assertIn("if: always()", required_job)
        self.assertIn("NEEDS_JSON: ${{ toJSON(needs) }}", required_job)

    def test_ci_triggers_and_concurrency_are_preserved(self) -> None:
        trigger_block = self.ci.split("\npermissions:\n", 1)[0]
        concurrency_block = self.ci.split("\nconcurrency:\n", 1)[1].split(
            "\nenv:\n", 1
        )[0]
        self.assertIn("  pull_request:\n", trigger_block)
        self.assertIn("  push:\n", trigger_block)
        self.assertIn("  schedule:\n", trigger_block)
        self.assertIn('    - cron: "17 3 * * *"\n', trigger_block)
        self.assertIn("  workflow_dispatch:\n", trigger_block)
        self.assertEqual(
            concurrency_block,
            "  group: ci-${{ github.workflow }}-${{ github.event_name }}-"
            "${{ github.ref }}-${{ inputs.scope || 'full' }}\n"
            "  cancel-in-progress: true\n",
        )
        self.assertIn("  contents: read\n", self.ci)
        self.assertIn("  pull-requests: read\n", self.ci)

    def test_manual_ci_scopes_match_the_classifier(self) -> None:
        spec = importlib.util.spec_from_file_location(
            "workflow_classifier", ROOT / "tools/ci/classify-changes.py"
        )
        self.assertIsNotNone(spec)
        self.assertIsNotNone(spec.loader)
        classifier = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = classifier
        spec.loader.exec_module(classifier)
        trigger = self.ci.split("\npermissions:\n", 1)[0]
        options = re.findall(r"^          - ([a-z-]+)$", trigger, re.MULTILINE)
        self.assertEqual(options, list(classifier.MANUAL_SCOPES))
        self.assertIn("        default: full\n", trigger)
        self.assertNotIn("--scope ${{", job_block(self.ci, "classify"))

    def test_website_pr_validation_is_owned_by_ci(self) -> None:
        website_trigger = self.website.split("\npermissions:\n", 1)[0]
        self.assertNotIn("pull_request:", website_trigger)
        website_job = job_block(self.ci, "website")
        self.assertIn("pnpm install --frozen-lockfile", website_job)
        self.assertIn("pnpm validate", website_job)

    def test_preview_candidate_is_exact_credential_free_and_immutable(
        self,
    ) -> None:
        source = self.website_preview
        trigger = source.split("\npermissions:\n", 1)[0]
        expected_branches = {
            "preview/landing-hero-1",
            "preview/landing-hero-2",
            "preview/landing-hero-3",
            "preview/landing-hero-4",
        }
        triggered = set(
            re.findall(
                r"^      - (preview/landing-hero-[1-4])$",
                trigger,
                re.MULTILINE,
            )
        )
        self.assertEqual(triggered, expected_branches)
        self.assertNotIn("pull_request_target", source)
        self.assertNotIn("workflow_dispatch:", trigger)
        self.assertNotIn("secrets.", source)
        self.assertNotIn("CLOUDFLARE_API_TOKEN", source)
        self.assertNotIn("CHAFT_PREVIEWS_INFRA_DEPLOY_KEY", source)
        self.assertIn("persist-credentials: false", source)
        self.assertIn("CHAFT_DEPLOYMENT_MODE: preview", source)
        self.assertIn("CHAFT_PREVIEW_BRANCH:", source)
        self.assertIn("pnpm qa", source)
        self.assertEqual(source.count("\n        run: pnpm build\n"), 0)
        self.assertIn(
            "name: chaft-preview-qa-${{ steps.preview.outputs.slot }}-"
            "${{ github.sha }}",
            source,
        )
        self.assertIn(
            "if: ${{ always() && steps.preview.outcome == 'success' }}",
            source,
        )
        self.assertIn("deployment-artifact-cli.mjs create", source)
        self.assertIn("deployment-artifact-cli.mjs verify", source)
        self.assertIn("include-hidden-files: true", source)
        self.assertIn("archive: true", source)
        self.assertIn("retention-days: 14", source)

    def test_preview_deploy_is_default_branch_owned_and_slot_isolated(
        self,
    ) -> None:
        source = self.deploy_website_preview
        self.assertIn("workflow_run:", source)
        self.assertNotIn(
            "workflow_dispatch:",
            source.split("\npermissions:\n", 1)[0],
        )
        self.assertNotIn("pull_request_target", source)
        self.assertIn(
            "github.event.workflow_run.head_repository.full_name == "
            "github.repository",
            source,
        )
        self.assertIn("github.event.workflow_run.event == 'push'", source)
        self.assertIn(
            "github.event.workflow_run.conclusion == 'success'",
            source,
        )
        self.assertIn(
            "group: chaft-preview-deploy-"
            "${{ github.event.workflow_run.head_branch }}",
            source,
        )
        self.assertIn("cancel-in-progress: false", source)

        preflight = job_block(source, "preflight")
        deploy = job_block(source, "deploy")
        self.assertIn("ref: ${{ steps.trusted.outputs.commit }}", preflight)
        self.assertNotIn(
            "ref: ${{ github.event.workflow_run.head_sha }}",
            source,
        )
        self.assertIn("current_branch", preflight)
        self.assertIn("artifact.workflow_run?.head_sha", preflight)
        self.assertIn("artifact.workflow_run?.head_branch", preflight)
        self.assertIn("digest-mismatch: error", preflight)
        self.assertIn("timeout-minutes: 45", preflight)
        self.assertIn("pnpm qa:browser", preflight)
        self.assertIn("pnpm qa:lighthouse", preflight)
        self.assertIn("preview-static-artifact-validator.mjs", preflight)
        self.assertIn("chaft-preview-trusted-qa-", preflight)
        self.assertNotIn("secrets.", preflight)
        self.assertIn(
            "ref: ${{ needs.preflight.outputs.trusted_commit }}",
            deploy,
        )
        self.assertIn("preview-slot-contract.mjs verify", deploy)
        self.assertIn("preview-governance-validation.mjs", deploy)
        self.assertIn("/compare/${FOUNDATION_COMMIT}...${head}", deploy)
        self.assertIn("preview-scope-comparison.json", deploy)
        self.assertIn("preview-base-comparison.json", deploy)
        self.assertIn("scope.total_commits > 50", deploy)
        self.assertIn("scope.files.length > 100", deploy)
        self.assertIn(
            "apps/website/src/components/previews/${slot}/",
            deploy,
        )
        self.assertNotIn(
            "/^apps\\/website\\/src\\/pages\\/index\\.astro$/",
            deploy,
        )
        self.assertIn("preview-cycle-content.json", deploy)
        self.assertIn('manifest.status !== "active"', deploy)
        self.assertIn('slot.status !== "ready"', deploy)
        self.assertIn("referenceSnapshotSha256", deploy)
        self.assertNotIn("manifest.sourceDesign?.versionId", deploy)
        self.assertIn("pulls.length !== 1", deploy)
        self.assertIn('pulls[0].base?.ref !== "main"', deploy)
        self.assertIn(
            "pulls[0].head?.sha !== process.env.CANDIDATE_SHA",
            deploy,
        )
        self.assertIn("CLOUDFLARE_PREVIEW_API_TOKEN", deploy)
        self.assertIn("CLOUDFLARE_PREVIEW_READ_API_TOKEN", deploy)
        self.assertIn("CHAFT_PREVIEWS_INFRA_DEPLOY_KEY", deploy)
        self.assertIn("  pull-requests: read\n", source)
        self.assertNotIn("secrets.CLOUDFLARE_API_TOKEN }}", deploy)
        self.assertNotIn("secrets.CLOUDFLARE_READ_API_TOKEN }}", deploy)
        self.assertNotIn("--config wrangler.jsonc", deploy)
        self.assertIn("--config wrangler.preview.jsonc", deploy)
        self.assertIn("production-${hostname}-before.json", deploy)
        self.assertIn("production-${hostname}-after.json", deploy)
        self.assertIn(
            "/workers/scripts/chaft-website/deployments",
            deploy,
        )
        self.assertIn("production-cloudflare-before.json", deploy)
        self.assertIn("production-cloudflare-after.json", deploy)
        self.assertIn("preview-public-deployment-verifier.mjs", deploy)
        self.assertIn('"chaft-preview-deployment-record"', deploy)
        self.assertIn(
            "steps.deploy.outcome != 'skipped'",
            deploy,
        )
        self.assertIn("Compensate failed ${PREVIEW_SLOT} deployment", deploy)
        self.assertIn("retention-days: 90", deploy)

    def test_preview_reset_requires_trusted_main_or_retained_evidence(
        self,
    ) -> None:
        source = self.reset_website_preview
        trigger = source.split("\npermissions:\n", 1)[0]
        self.assertIn("workflow_dispatch:", trigger)
        self.assertIn("- trusted-main", trigger)
        self.assertIn("- retained-version", trigger)
        self.assertIn("target_version_id:", trigger)
        self.assertIn("expected_source_commit:", trigger)
        self.assertIn(
            "inputs.confirmation == format('reset {0}', inputs.preview_slot)",
            source,
        )
        self.assertIn("github.ref == 'refs/heads/main'", source)
        self.assertIn(
            "group: chaft-preview-deploy-"
            "${{ format('preview/landing-{0}', inputs.preview_slot) }}",
            source,
        )
        self.assertIn("current_main", source)
        self.assertIn(
            "chaft-preview-deployment-${{ inputs.preview_slot }}-",
            source,
        )
        self.assertIn("artifacts.length !== 1", source)
        self.assertIn("artifact.digest", source)
        self.assertIn("artifact.id", source)
        self.assertIn(
            'trustedRun.path !== ".github/workflows/deploy-website-preview.yml"',
            source,
        )
        self.assertIn(
            'run.path !== ".github/workflows/website-preview.yml"',
            source,
        )
        self.assertIn("digest-mismatch: error", source)
        self.assertIn(
            "retained Preview record does not authorize this reset target",
            source,
        )
        trusted_main_build = source.split(
            "      - name: Build and seal current trusted main for the Preview slot\n",
            1,
        )[1].split("\n      - name:", 1)[0]
        artifact_create = trusted_main_build.index(
            "deployment-artifact-cli.mjs create"
        )
        artifact_verify = trusted_main_build.index(
            "deployment-artifact-cli.mjs verify"
        )
        fresh_destination = trusted_main_build.index(
            "rm -rf -- dist"
        )
        artifact_install = trusted_main_build.index(
            "deployment-artifact-cli.mjs install"
        )
        artifact_compare = trusted_main_build.index(
            "deployment-artifact-cli.mjs compare"
        )
        static_validation = trusted_main_build.index(
            "preview-static-artifact-validator.mjs"
        )
        self.assertLess(artifact_create, artifact_verify)
        self.assertLess(artifact_verify, fresh_destination)
        self.assertLess(fresh_destination, artifact_install)
        self.assertLess(artifact_install, artifact_compare)
        self.assertLess(artifact_compare, static_validation)
        self.assertIn("pnpm exec wrangler rollback", source)
        self.assertIn("pnpm exec wrangler deploy", source)
        self.assertIn("--config wrangler.preview.jsonc", source)
        self.assertNotIn("--config wrangler.jsonc", source)
        self.assertNotIn("secrets.CLOUDFLARE_API_TOKEN }}", source)
        self.assertNotIn("secrets.CLOUDFLARE_READ_API_TOKEN }}", source)
        self.assertNotIn("wrangler delete", source)
        self.assertNotIn("gh api --method DELETE", source)
        self.assertIn("--connect-timeout 5", source)
        self.assertIn("--max-time 20", source)
        self.assertIn(
            "/workers/scripts/chaft-website/deployments",
            source,
        )
        self.assertIn("production-reset-cloudflare-before.json", source)
        self.assertIn("production-reset-compensation-deployments.json", source)
        self.assertIn("production-reset-compensation-domains.json", source)
        self.assertIn("Compensate failed ${SLOT} reset", source)
        self.assertIn('"chaft-preview-reset-record"', source)
        self.assertIn("retention-days: 90", source)

    def test_preview_workflows_use_only_preview_terminology(self) -> None:
        combined = "\n".join(
            (
                self.website_preview,
                self.deploy_website_preview,
                self.reset_website_preview,
            )
        ).lower()
        self.assertNotIn("experiment", combined)

    def test_rust_work_is_split_without_redundant_all_target_test_compile(
        self,
    ) -> None:
        self.assertNotIn("dorny/paths-filter", self.ci)
        self.assertNotIn("outputs.core", self.ci)
        self.assertNotIn("cargo check --workspace", self.ci)
        quality = job_block(self.ci, "rust_quality")
        ffi_tests = job_block(self.ci, "rust_tests_ffi")
        runtime_tests = job_block(self.ci, "rust_tests_runtime")
        workspace_tests = job_block(self.ci, "rust_tests_workspace")
        benchmark = job_block(self.ci, "benchmark_compile")
        self.assertIn("--all-targets", quality)
        self.assertIn("--exclude chaft-benchmarks", quality)
        self.assertIn("cargo test -p chaft-ffi --locked", ffi_tests)
        self.assertIn("cargo test -p chaft-runtime --locked", runtime_tests)
        self.assertIn("--exclude chaft-benchmarks", workspace_tests)
        self.assertIn("--exclude chaft-ffi", workspace_tests)
        self.assertIn("--exclude chaft-runtime", workspace_tests)
        for tests in (ffi_tests, runtime_tests, workspace_tests):
            self.assertNotIn("--all-targets", tests)
        self.assertIn("--component clippy", benchmark)
        self.assertIn("cargo clippy -p chaft-benchmarks", benchmark)
        self.assertIn("cargo bench -p chaft-benchmarks", benchmark)

    def test_formal_verification_job_is_pinned_and_runs_formal_ci(self) -> None:
        formal = job_block(self.ci, "formal_verification")
        self.assertIn("needs: classify", formal)
        self.assertIn("if: needs.classify.outputs.formal == 'true'", formal)
        self.assertIn("leanprover/elan/releases/download/", formal)
        self.assertEqual(formal.count("sha256sum -c -"), 2)
        self.assertIn("tools/formal/run-formal-ci.sh", formal)

    def test_rust_caches_share_stable_families_with_single_main_writers(
        self,
    ) -> None:
        expected_ci = {
            "rust_quality": {
                "shared-key": "rust",
                "save-if": MAIN_CACHE_WRITER,
            },
            "rust_tests_ffi": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
            "rust_tests_runtime": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
            "rust_tests_workspace": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
            "rust_smokes": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
            "formal_verification": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
            "benchmark_compile": {
                "shared-key": "rust",
                "save-if": '"false"',
            },
        }
        for job, expected in expected_ci.items():
            with self.subTest(workflow="ci", job=job):
                self.assertEqual(
                    action_inputs(job_block(self.ci, job), RUST_CACHE_ACTION),
                    expected,
                )

        self.assertEqual(
            action_inputs(
                job_block(self.release_inputs, "build"),
                RUST_CACHE_ACTION,
            ),
            {
                "shared-key": "desktop",
                "save-if": '"false"',
            },
        )

        all_workflows = "\n".join(
            path.read_text(encoding="utf-8")
            for path in sorted(WORKFLOWS.glob("*.yml"))
        )
        self.assertEqual(all_workflows.count(f"uses: {RUST_CACHE_ACTION}"), 11)
        self.assertEqual(self.ci.count(f"save-if: {MAIN_CACHE_WRITER}"), 1)
        self.assertEqual(self.platform.count(f"save-if: {MAIN_CACHE_WRITER}"), 1)
        for job, save in (("debug", '\"false\"'), ("package", MAIN_CACHE_WRITER)):
            self.assertEqual(action_inputs(job_block(self.platform, job), RUST_CACHE_ACTION), {
                "shared-key": "desktop", "save-if": save,
            })
        self.assertNotIn(f"save-if: {MAIN_CACHE_WRITER}", self.release_inputs)

        for job in (
            "rust_quality",
            "rust_tests_ffi",
            "rust_tests_runtime",
            "rust_tests_workspace",
            "rust_smokes",
            "formal_verification",
            "benchmark_compile",
            "desktop_package",
            "build",
        ):
            self.assertNotIn(f"shared-key: {job}", all_workflows)

    def test_cache_writers_reject_pull_request_tag_and_non_main_refs(
        self,
    ) -> None:
        def writer_enabled(event_name: str, ref: str) -> bool:
            return event_name != "pull_request" and ref == "refs/heads/main"

        for event_name in ("push", "schedule", "workflow_dispatch"):
            with self.subTest(event_name=event_name, ref="main"):
                self.assertTrue(
                    writer_enabled(event_name, "refs/heads/main")
                )

        rejected = (
            ("pull_request", "refs/pull/7/merge"),
            ("push", "refs/tags/v0.1.0"),
            ("workflow_dispatch", "refs/tags/v0.1.0"),
            ("workflow_dispatch", "refs/heads/cache-scratch"),
        )
        for event_name, ref in rejected:
            with self.subTest(event_name=event_name, ref=ref):
                self.assertFalse(writer_enabled(event_name, ref))

    def test_closed_pr_cache_cleanup_has_one_least_privilege_trigger(
        self,
    ) -> None:
        trigger = self.cache_cleanup.split("\npermissions:\n", 1)[0]
        self.assertIn(
            "on:\n"
            "  pull_request:\n"
            "    types:\n"
            "      - closed\n",
            trigger,
        )
        self.assertNotIn("pull_request_target", trigger)
        self.assertNotIn("push:", trigger)
        self.assertNotIn("workflow_dispatch:", trigger)

        permissions = self.cache_cleanup.split(
            "\npermissions:\n", 1
        )[1].split("\nconcurrency:\n", 1)[0]
        self.assertEqual(permissions, "  actions: write\n")
        self.assertIn(
            "group: cleanup-pull-request-caches-"
            "${{ github.event.pull_request.number }}",
            self.cache_cleanup,
        )
        self.assertIn("cancel-in-progress: false", self.cache_cleanup)

    def test_closed_pr_cache_cleanup_deletes_only_validated_merge_ref(
        self,
    ) -> None:
        cleanup = job_block(self.cache_cleanup, "cleanup")
        self.assertIn(
            '[[ ! "${PR_NUMBER}" =~ ^[1-9][0-9]*$ ]]',
            cleanup,
        )
        self.assertIn(
            'cache_ref="refs/pull/${PR_NUMBER}/merge"',
            cleanup,
        )
        self.assertEqual(cleanup.count("gh cache delete"), 1)
        self.assertIn("gh cache delete --all \\", cleanup)
        self.assertIn('--ref "${cache_ref}" \\', cleanup)
        self.assertIn('--repo "${GH_REPO}" \\', cleanup)
        self.assertIn("--succeed-on-no-caches", cleanup)
        self.assertNotIn("gh api", cleanup)
        self.assertNotIn("curl ", cleanup)

    def test_closed_pr_cache_cleanup_uses_no_source_or_repository_secrets(
        self,
    ) -> None:
        cleanup = job_block(self.cache_cleanup, "cleanup")
        self.assertNotIn("uses:", cleanup)
        self.assertNotIn("checkout", cleanup.lower())
        self.assertNotIn("secrets.", self.cache_cleanup)
        self.assertIn("GH_TOKEN: ${{ github.token }}", cleanup)
        self.assertIn("GH_REPO: ${{ github.repository }}", cleanup)
        self.assertIn(
            "PR_NUMBER: ${{ github.event.pull_request.number }}",
            cleanup,
        )

    def test_desktop_stages_and_platform_invariants_are_explicit(self) -> None:
        contracts = job_block(self.platform, "contracts")
        desktop = job_block(self.platform, "debug")
        package = job_block(self.platform, "package")
        clean = job_block(self.platform, "smoke")
        self.assertIn('--stage contracts "${CHAFT_PACKAGE_PLATFORM}"', contracts)
        self.assertNotIn("rustup", contracts)
        self.assertIn("--stage debug", desktop)
        self.assertIn("--stage package", package)
        self.assertIn("compression-level: 0", package)
        self.assertIn("archive: true", package)
        self.assertIn("digest-mismatch: error", clean)
        self.assertIn("timeout-minutes: 15", clean)
        self.assertIn('tools/desktop/macos-dmg-smoke.sh "${CHAFT_CLEAN_PACKAGE_DIR}"', clean)
        self.assertIn('-PackageDirectory "$env:CHAFT_CLEAN_PACKAGE_DIR"', clean)
        self.assertIn("tools/desktop/macos-unsigned-canary-smoke.sh", clean)
        self.assertLess(clean.index("digest-mismatch: error"), clean.index("tools/desktop/macos-dmg-smoke.sh"))
        self.assertIn("python3 tools/desktop/macos-dmg-smoke-test.py", job_block(self.ci, "release_contracts"))
        for block, installer, profile, later in (
            (contracts, LINUX_DEPENDENCIES, "sdk-consumer", "Match consumer toolchain"),
            (desktop, LINUX_DEPENDENCIES, "sdk-consumer", "Match consumer toolchain"),
            (package, LINUX_PACKAGE_DEPENDENCIES, "desktop-package", "Match consumer toolchain"),
            (clean, LINUX_DEPENDENCIES, "appimage-runtime", "tools/desktop/appimage-smoke.sh"),
        ):
            self.assertLess(block.index(f"{installer} install {profile}"), block.index(later))
        self.assertNotIn("sudo apt-get", self.platform)
        aggregate = job_block(self.platform, "required")
        self.assertIn("if: always()", aggregate)
        self.assertEqual(set(re.findall(r"^      - ([a-z_]+)$", aggregate, re.M)), {"sdk", "contracts", "debug", "package", "smoke"})
        self.assertIn("PLATFORM_INPUTS_JSON: ${{ toJSON(inputs) }}", aggregate)
        self.assertIn("required-platform-check.py", aggregate)
        self.assertIn("required-platform-check-test.py", job_block(self.ci, "classify"))


    def test_native_macos_homebrew_source_workflow_is_complete_and_isolated(
        self,
    ) -> None:
        source = job_block(self.ci, "macos_local_source")
        for expected in (
            "os: macos-15-intel",
            "target: macos-x86_64",
            "architecture: x86_64",
            "os: macos-15",
            "target: macos-arm64",
            "architecture: arm64",
            "brew install cmake ninja qtbase qtdeclarative qtsvg qtshadertools",
            "tools/macos/build-local.sh",
            "--yes",
            "--no-install-deps",
            '--install-dir "${RUNNER_TEMP}/${{ matrix.target }}/Applications"',
            '--expected-commit "${GITHUB_SHA}"',
            "--skip-open",
            "tools/macos/verify-local-app.sh",
            '--expected-arch "${{ matrix.architecture }}"',
            "Reject Homebrew Qt from official packaging",
            "CHAFT_QT_POLICY=developer",
            "tools/desktop/package.sh release",
            "official builds require exactly Qt 6.8.4",
            "build/desktop-release/CMakeCache.txt",
        ):
            with self.subTest(expected=expected):
                self.assertIn(expected, source)
        self.assertIn("needs.classify.outputs.local_install", source)
        self.assertNotIn("needs.classify.outputs.desktop", source)
        self.assertNotIn("needs.classify.outputs.package", source)
        self.assertIn("fail-fast: false", source)
        self.assertNotIn("--skip-launch", source)
        self.assertLess(
            source.index("Install current Homebrew developer dependencies"),
            source.index("tools/macos/build-local.sh"),
        )
        self.assertLess(
            source.index("tools/macos/build-local.sh"),
            source.index("tools/desktop/package.sh release"),
        )
        classify = job_block(self.ci, "classify")
        self.assertIn("python3 tools/macos/build-local-test.py", classify)
        self.assertIn(
            "python3 packaging/homebrew/formula-contract-test.py",
            classify,
        )

    def test_windows_desktop_jobs_are_pinned_to_server_2022(self) -> None:
        desktop_workflows = "\n".join((self.ci, self.platform, self.release_inputs, self.promotion))
        self.assertNotIn("windows-latest", desktop_workflows)
        ci_jobs = workflow_job_ids(self.ci)
        self.assertNotIn("desktop_windows", ci_jobs)
        self.assertNotIn("desktop_linux", ci_jobs)
        self.assertEqual(release_targets.TARGET_BY_NAME["windows-x86_64"].runner, "windows-2022")
        self.assertIn("release_targets.resolve_target_selection", self.release_inputs)
        self.assertIn("runs-on: windows-2022", self.promotion)
        self.assertIn("runs-on: ${{ inputs.runner }}", self.platform)

    def test_qt_sdk_is_built_once_per_needed_target_then_restored_only(self) -> None:
        classify = job_block(self.ci, "classify")
        for tool in ("tools/qt/build_qt_test.py", "tools/qt/source_bundle_test.py", QT_COMPATIBILITY_TEST):
            self.assertIn(f"python3 {tool}", classify)
        expected = {
            "desktop_macos_x86_64": ("macos-x86_64", "macos-15-intel"),
            "desktop_macos_arm64": ("macos-arm64", "macos-15"),
        }
        for job, (target, runner) in expected.items():
            with self.subTest(job=job):
                block = job_block(self.ci, job)
                self.assertIn("needs: classify", block)
                self.assertIn("uses: ./.github/workflows/ci-desktop-platform.yml", block)
                self.assertIn(f"target: {target}", block)
                self.assertIn(f"runner: {runner}", block)
                self.assertIn("needs.classify.outputs.desktop", block)
                self.assertIn("needs.classify.outputs.package", block)
                for other in expected:
                    self.assertNotIn(f"needs.{other}", block)
                if target == "macos-arm64":
                    self.assertIn("needs.classify.outputs.desktop_contract", block)
                else:
                    self.assertIn("run-contracts: false", block)
        sdk = job_block(self.platform, "sdk")
        self.assertIn("timeout-minutes: 120", sdk)
        self.assertIn("if: steps.reuse.outputs.found != 'true' && steps.qt-cache.outputs.cache-hit != 'true'", sdk)
        self.assertIn("tools/qt/build_qt.py toolchain-fingerprint", sdk)
        self.assertIn("compatibility_fingerprint:", sdk)
        self.assertIn("tools/qt/build_qt.py build", sdk)
        self.assertEqual(action_inputs(sdk, QT_CACHE_ACTION), {"path": "${{ runner.temp }}/chaft-qt-sdk", "key": QT_CACHE_KEY})
        self.assertLess(sdk.index(f"{LINUX_DEPENDENCIES} install sdk-build"), sdk.index("tools/qt/build_qt.py toolchain-contract"))
        for job in ("contracts", "debug", "package"):
            with self.subTest(job=job):
                block = job_block(self.platform, job)
                self.assertIn("needs: sdk", block)
                self.assertIn("needs.sdk.result == 'success'", block)
                for output in ("identity", "toolchain_fingerprint", "compatibility_fingerprint"):
                    self.assertIn(f"needs.sdk.outputs.{output}", block)
                downloader = "actions/download-artifact@3e5f45b2cfb9172054b4087a40e8e0b5a5461e7c"
                self.assertEqual(action_inputs(block, downloader), {
                    "artifact-ids": "${{ needs.sdk.outputs.artifact_id }}",
                    "run-id": "${{ needs.sdk.outputs.artifact_run_id }}",
                    "github-token": "${{ github.token }}",
                    "path": "${{ runner.temp }}/chaft-qt-sdk-transfer",
                    "digest-mismatch": "error",
                })
                self.assertNotIn(f"uses: {QT_CACHE_ACTION}", block)
                self.assertIn("not bound to its full toolchain fingerprint", block)
                self.assertIn("consumer_compatibility", block)
                self.assertLess(block.index(QT_COMPATIBILITY_TOOL), block.index(f"uses: {downloader}"))
                self.assertLess(block.index("refusing the cache"), block.index(f"uses: {downloader}"))
                self.assertIn("qt-sdk-artifact.py restore", block)
                self.assertIn('--expected-identity "${EXPECTED_IDENTITY}"', block)
                self.assertIn('--expected-fingerprint "${EXPECTED_TOOLCHAIN}"', block)
                self.assertIn('--expected-compatibility "${EXPECTED_COMPATIBILITY}"', block)
                verify = block.split("tools/qt/build_qt.py verify", 1)[1]
                self.assertIn("--toolchain-fingerprint", verify)
                self.assertNotIn("--toolchain-contract", verify)
        self.assertEqual(self.platform.count(f"uses: {QT_CACHE_ACTION}"), 1)
        self.assertEqual(self.platform.count(f"uses: {QT_CACHE_RESTORE_ACTION}"), 0)
        self.assertNotIn("jurplel/install-qt-action", self.platform)
        self.assertNotIn("aqtinstall", self.platform)
        smoke = job_block(self.platform, "smoke")
        self.assertIn("needs: package", smoke)
        self.assertIn("needs.package.result == 'success'", smoke)

    def test_sdk_artifact_reuse_is_read_only_verified_and_bound_to_producer(self) -> None:
        sdk = job_block(self.platform, "sdk")
        self.assertIn("  actions: read\n", self.ci)
        self.assertIn("  actions: read\n", self.platform)
        self.assertNotIn("actions: write", self.platform)
        self.assertNotIn("contents: write", self.platform)
        self.assertIn("qt-sdk-artifact-test.py", job_block(self.ci, "classify"))
        self.assertIn("qt-sdk-artifact.py lookup", sdk)
        self.assertIn("artifact-ids: ${{ steps.reuse.outputs.artifact_id }}", sdk)
        self.assertIn("run-id: ${{ steps.reuse.outputs.run_id }}", sdk)
        self.assertIn("digest-mismatch: error", sdk)
        self.assertIn('--expected-fingerprint "${EXPECTED_TOOLCHAIN}"', sdk)
        self.assertIn("steps.restored-sdk.outputs.toolchain_fingerprint || steps.qt-sdk.outputs.toolchain_fingerprint", sdk)
        self.assertIn("identity: ${{ steps.sdk-result.outputs.identity }}", sdk)
        self.assertIn("artifact_id: ${{ steps.upload-sdk.outputs.artifact-id || steps.reuse.outputs.artifact_id }}", sdk)
        self.assertLess(sdk.index("Verify Qt SDK"), sdk.index("qt-sdk-artifact.py create"))
        self.assertLess(sdk.index("qt-sdk-artifact.py create"), sdk.index("id: upload-sdk"))
        self.assertIn("retention-days: ${{ (github.event_name == 'push' || github.event_name == 'schedule') && github.ref == 'refs/heads/main' && 14 || 1 }}", sdk)
        self.assertIn("steps.reuse.outputs.refresh == 'true'", sdk)
        self.assertIn("name: ${{ steps.reuse.outputs.upload_name }}", sdk)
        self.assertNotIn("overwrite: true", sdk)

    def test_trusted_sdk_lookup_matches_reusable_job_names(self) -> None:
        spec = importlib.util.spec_from_file_location(
            "workflow_sdk_artifact", ROOT / "tools/ci/qt-sdk-artifact.py"
        )
        artifact = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(artifact)
        sdk_name = re.search(
            r"^    name: (.+)$", job_block(self.platform, "sdk"), re.MULTILINE
        ).group(1)
        observed = {}
        for job in (
            "desktop_macos_x86_64",
            "desktop_macos_arm64",
        ):
            block = job_block(self.ci, job)
            caller_name = re.search(r"^    name: (.+)$", block, re.MULTILINE).group(1)
            target = re.search(r"^      target: (.+)$", block, re.MULTILINE).group(1)
            observed[target] = f"{caller_name} / {sdk_name}"
        self.assertTrue(observed)
        self.assertLessEqual(observed.items(), artifact.SDK_JOB_NAMES.items())

    def test_expensive_platform_jobs_allow_superseded_runs_to_cancel(self) -> None:
        for job in ("contracts", "debug", "package", "smoke"):
            with self.subTest(job=job):
                block = job_block(self.platform, job)
                condition = re.search(r"^    if: (.+)$", block, re.MULTILINE).group(1)
                self.assertIn("!cancelled()", condition)
                self.assertNotIn("always()", condition)


    def test_artifact_action_contract_is_full_only_and_digest_strict(self) -> None:
        producer = job_block(self.ci, "artifact_v7_producer")
        consumer = job_block(self.ci, "artifact_v8_consumer")
        self.assertIn("needs.classify.outputs.full == 'true'", producer)
        self.assertIn("needs.classify.outputs.full == 'true'", consumer)
        self.assertIn("artifact-digest", producer)
        self.assertIn("archive: true", producer)
        self.assertIn("digest-mismatch: error", consumer)
        self.assertIn("sha256sum --check SHA256SUMS", consumer)

    def test_formal_verification_pins_and_verifies_remote_toolchains(self) -> None:
        formal = job_block(self.ci, "formal_verification")
        self.assertNotIn("elan-init.sh", formal)
        self.assertNotIn("raw.githubusercontent.com/leanprover/elan/master", formal)
        self.assertNotIn("/tmp/", formal)
        self.assertRegex(formal, r'https://api\.github\.com/repos/tlaplus/tlaplus/releases/assets/\d+"')
        self.assertIn("Accept: application/octet-stream", formal)
        self.assertNotIn("github.com/tlaplus/tlaplus/releases/download/", formal)
        self.assertRegex(
            formal,
            r'echo "[0-9a-f]{64}  \$HOME/\.local/share/tla/tla2tools\.jar" \| sha256sum -c -',
        )
        self.assertIn("elan-x86_64-unknown-linux-gnu.tar.gz", formal)
        self.assertGreaterEqual(formal.count("sha256sum -c -"), 2)
        self.assertIn("tools/formal/run-formal-ci.sh", formal)


class DesktopGateScriptContractTests(unittest.TestCase):
    def test_stage_selection_and_build_reuse_are_explicit(self) -> None:
        gates = (ROOT / "tools/desktop/ci-gates.sh").read_text(encoding="utf-8")
        self.assertIn("stage=all", gates)
        self.assertIn("all|contracts|debug|package", gates)
        self.assertIn('run_contracts\n    run_debug\n    run_package', gates)
        self.assertIn("CHAFT_DESKTOP_SKIP_BUILD=1", gates)
        for name in (
            "empty-workspace-smoke.sh",
            "live-sync-smoke.sh",
            "smoke.sh",
        ):
            script = (ROOT / "tools/desktop" / name).read_text(encoding="utf-8")
            self.assertIn('CHAFT_DESKTOP_SKIP_BUILD:-0}" != "1"', script)

    def test_invalid_or_explicitly_skipped_stage_fails(self) -> None:
        gates = ROOT / "tools/desktop/ci-gates.sh"
        invalid = subprocess.run(
            [str(gates), "--stage", "invalid", "Linux"],
            cwd=ROOT,
            check=False,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        self.assertEqual(invalid.returncode, 2)
        self.assertIn("unsupported desktop CI stage", invalid.stderr)

        skipped = subprocess.run(
            [str(gates), "--stage", "package", "Linux"],
            cwd=ROOT,
            check=False,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env={
                "PATH": os.environ.get("PATH", ""),
                "CHAFT_DESKTOP_SKIP_PACKAGE": "1",
            },
        )
        self.assertEqual(skipped.returncode, 2)
        self.assertIn("cannot be skipped", skipped.stderr)


if __name__ == "__main__":
    unittest.main()
