"""Release, canary, and website promotion workflow contract tests."""

from __future__ import annotations

import re
import unittest

from workflow_contract_helpers import *  # noqa: F401, F403


class ReleaseWorkflowContractTests(unittest.TestCase):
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

    def test_release_inputs_use_canonical_four_target_matrix(self) -> None:
        expected = [
            {
                "target": target.name,
                "display-name": target.display_name,
                "runner": target.runner,
                "architecture": target.architecture,
                "package-platform": {
                    "linux": "Linux",
                    "macos": "macOS",
                    "windows": "Windows",
                }[target.platform],
                "artifact-prefix": (
                    "checksummed"
                    if target.platform == "linux"
                    else "unsigned"
                )
                + f"-{target.name}-release-input",
            }
            for target in release_targets.TARGETS
        ]
        build = job_block(self.release_inputs, "build")
        build_rows = release_target_matrix(build)
        self.assertEqual(
            [
                {
                    key: row[key]
                    for key in (
                        "target",
                        "display-name",
                        "runner",
                        "architecture",
                        "package-platform",
                        "artifact-prefix",
                    )
                }
                for row in build_rows
            ],
            expected,
        )
        self.assertEqual(
            len({row["artifact-prefix"] for row in build_rows}),
            len(release_targets.TARGETS),
        )
        self.assertEqual(
            build.count('--target "${{ matrix.target }}"'),
            5,
        )
        self.assertNotIn("--platform", build)
        self.assertIn(
            "runs-on: ${{ matrix.runner }}",
            build,
        )

        clean = job_block(self.release_inputs, "clean-package-smoke")
        clean_rows = release_target_matrix(clean)
        self.assertEqual(
            [
                {
                    key: row[key]
                    for key in (
                        "target",
                        "display-name",
                        "runner",
                        "architecture",
                        "artifact-prefix",
                    )
                }
                for row in clean_rows
            ],
            [
                {
                    key: row[key]
                    for key in (
                        "target",
                        "display-name",
                        "runner",
                        "architecture",
                        "artifact-prefix",
                    )
                }
                for row in expected
            ],
        )
        self.assertIn(
            "CHAFT_EXPECTED_ARCHITECTURE: ${{ matrix.architecture }}",
            clean,
        )
        self.assertEqual(
            [row["target"] for row in clean_rows if row["target"].startswith("macos-")],
            ["macos-x86_64", "macos-arm64"],
        )

    def test_release_inputs_run_contracts_once_inside_linux_package_job(
        self,
    ) -> None:
        build = job_block(self.release_inputs, "build")
        self.assertNotIn(
            "desktop_contracts",
            workflow_job_ids(self.release_inputs),
        )
        self.assertIn("      - validate", build)
        self.assertIn("      - qt_source_bundle", build)
        self.assertEqual(build.count("--stage contracts Linux"), 1)
        self.assertIn("if: runner.os == 'Linux'", build)
        self.assertIn("--stage package", build)
        self.assertNotIn("Smoke Linux AppImage", build)
        self.assertNotIn(
            'ci-gates.sh "${{ matrix.package-platform }}"',
            build,
        )

    def test_release_inputs_restore_main_qt_cache_and_build_without_saving(
        self,
    ) -> None:
        build = job_block(self.release_inputs, "build")
        self.assertIn("timeout-minutes: 180", build)
        self.assertEqual(
            action_inputs(build, QT_CACHE_RESTORE_ACTION),
            {
                "path": "${{ runner.temp }}/chaft-qt-sdk",
                "key": QT_CACHE_KEY,
            },
        )
        self.assertIn(
            "if: steps.reuse.outputs.found != 'true' && steps.qt-cache.outputs.cache-hit != 'true'",
            build,
        )
        self.assertIn("tools/qt/build_qt.py build", build)
        self.assertIn("tools/qt/build_qt.py verify", build)
        self.assertIn(
            f"{LINUX_PACKAGE_DEPENDENCIES} install release-package",
            build,
        )
        self.assertLess(
            build.index(
                f"{LINUX_PACKAGE_DEPENDENCIES} install release-package"
            ),
            build.index("tools/qt/build_qt.py toolchain-contract"),
        )
        self.assertEqual(
            build.count(
                'rm -rf -- "${RUNNER_TEMP:?RUNNER_TEMP must be non-empty}'
                '/chaft-qt-build"'
            ),
            1,
        )
        self.assertLess(
            build.index("tools/qt/build_qt.py verify"),
            build.index("Remove transient Qt build tree"),
        )
        self.assertLess(
            build.index("Remove transient Qt build tree"),
            build.index("Run platform-independent desktop contracts once"),
        )
        self.assertIn("tools/qt/build_qt.py toolchain-contract", build)
        self.assertIn("--toolchain-contract", build)
        self.assertNotIn(f"uses: {QT_CACHE_ACTION}", self.release_inputs)
        self.assertNotIn("actions/cache/save@", self.release_inputs)
        self.assertNotIn("jurplel/install-qt-action", self.release_inputs)
        self.assertNotIn("aqtinstall", self.release_inputs)

        clean = job_block(self.release_inputs, "clean-package-smoke")
        self.assertIn("timeout-minutes: 15", clean)
        self.assertIn("runner: macos-15-intel", clean)
        self.assertIn("runner: macos-15", clean)
        self.assertIn(
            "artifact-prefix: unsigned-macos-x86_64-release-input",
            clean,
        )
        self.assertIn(
            "artifact-prefix: unsigned-macos-arm64-release-input",
            clean,
        )
        self.assertIn(
            "tools/desktop/macos-dmg-smoke.sh build/clean-package",
            clean,
        )
        self.assertLess(
            clean.index("digest-mismatch: error"),
            clean.index("tools/desktop/macos-dmg-smoke.sh build/clean-package"),
        )
        self.assertIn(
            f"{LINUX_DEPENDENCIES} install appimage-runtime",
            clean,
        )
        self.assertLess(
            clean.index(
                f"{LINUX_DEPENDENCIES} install appimage-runtime"
            ),
            clean.index("tools/desktop/appimage-smoke.sh"),
        )

    def test_release_builds_reuse_only_verified_sdk_artifacts_and_keep_old_tag_support(self) -> None:
        for workflow in (self.release_inputs, self.canary_publish):
            build = job_block(workflow, "build")
            self.assertIn("if: hashFiles('tools/ci/qt-sdk-artifact.py') != ''", build)
            self.assertIn("qt-sdk-artifact.py lookup", build)
            self.assertIn("qt-sdk-artifact.py restore", build)
            self.assertIn("artifact-ids: ${{ steps.reuse.outputs.artifact_id }}", build)
            self.assertIn("run-id: ${{ steps.reuse.outputs.run_id }}", build)
            self.assertIn("digest-mismatch: error", build)
            self.assertIn("if: steps.reuse.outputs.found != 'true' && steps.qt-cache.outputs.cache-hit != 'true'", build)
            self.assertIn('verification_args=(--toolchain-contract "${RUNNER_TEMP}/chaft-qt-toolchain.json")', build)
            self.assertIn('verification_args=(--toolchain-fingerprint "${SDK_PRODUCER_TOOLCHAIN}")', build)
            self.assertIn('"${verification_args[@]}"', build)
            self.assertIn('--expected-fingerprint "${EXPECTED_TOOLCHAIN}"', build)
            self.assertNotIn("qt-sdk-artifact.py create", build)
            self.assertNotIn("uses: actions/cache@", build)
            self.assertNotIn("secrets.CHAFT_LINUX_SIGNING_PRIVATE_KEY_BASE64", build)
        preflight = job_block(self.canary_publish, "preflight")
        self.assertIn("gh api --paginate", preflight)
        self.assertIn("check-runs?filter=all&per_page=100", preflight)
        self.assertIn("jq -s '{check_runs: [.[].check_runs[]]}'", preflight)
        self.assertIn('.event == "push"', preflight)

    def test_release_sdk_transfer_commands_use_bash_on_windows(self) -> None:
        for workflow in (self.release_inputs, self.canary_publish):
            build = job_block(workflow, "build")
            if workflow is self.release_inputs:
                self.assertIn("target: windows-x86_64", build)
            else:
                self.assertIn(
                    "matrix: ${{ fromJson(needs.preflight.outputs.build_matrix) }}",
                    build,
                )
            steps = re.findall(
                r"^      - .*?(?=^      - |\Z)",
                build,
                re.MULTILINE | re.DOTALL,
            )
            covered = set()
            for step in steps:
                command = re.search(
                    r"python3 tools/ci/qt-sdk-artifact\.py (lookup|restore|describe)\b",
                    step,
                )
                if command is None:
                    continue
                covered.add(command.group(1))
                self.assertRegex(
                    step,
                    r"(?m)^        shell: bash$",
                    "SDK transfer uses Bash continuations and variables; "
                    "Windows otherwise defaults to PowerShell",
                )
            self.assertEqual(covered, {"lookup", "restore", "describe"})

    def test_release_input_provenance_and_security_invariants_are_preserved(
        self,
    ) -> None:
        trigger = self.release_inputs.split("\npermissions:\n", 1)[0]
        validate = job_block(self.release_inputs, "validate")
        build = job_block(self.release_inputs, "build")
        self.assertIn("  workflow_dispatch:\n", trigger)
        self.assertIn("  contents: read\n", self.release_inputs)
        self.assertIn("  cancel-in-progress: false\n", self.release_inputs)
        self.assertIn(
            "ref: ${{ github.event.repository.default_branch }}",
            validate,
        )
        self.assertNotIn("ref: ${{ inputs.tag }}", validate)
        self.assertIn(
            'git rev-parse --verify "refs/tags/${RELEASE_TAG}^{commit}"',
            validate,
        )
        self.assertIn(
            'git merge-base --is-ancestor "${tag_commit}" '
            '"${policy_commit}"',
            validate,
        )
        self.assertIn(
            'git worktree add --detach "${release_source}" '
            '"${tag_commit}"',
            validate,
        )
        self.assertIn(
            "python3 tools/desktop/release-version.py",
            validate,
        )
        self.assertIn('--root "${release_source}"', validate)
        self.assertNotIn(
            '"${release_source}/tools/desktop/release-version.py"',
            validate,
        )
        self.assertLess(
            validate.index("git merge-base --is-ancestor"),
            validate.index("git worktree add --detach"),
        )
        self.assertLess(
            validate.index("git worktree add --detach"),
            validate.index("python3 tools/desktop/release-version.py"),
        )
        self.assertIn("ref: ${{ needs.validate.outputs.commit }}", build)
        self.assertIn("CHAFT_RELEASE_CHANNEL: stable", build)
        self.assertIn("CHAFT_RELEASE_TARGET: ${{ matrix.target }}", build)
        self.assertIn('CHAFT_RELEASE_HARDENED: "1"', build)
        self.assertIn(
            "CHAFT_RELEASE_COMMIT: ${{ needs.validate.outputs.commit }}",
            build,
        )
        self.assertIn(
            "EXPECTED_COMMIT: ${{ needs.validate.outputs.commit }}",
            build,
        )
        self.assertIn(
            "CHAFT_QT_SOURCE_BUNDLE_SHA256: "
            "${{ needs.qt_source_bundle.outputs.bundle_sha256 }}",
            build,
        )
        self.assertIn("--expected-commit \"$EXPECTED_COMMIT\"", build)
        self.assertIn("--require-clean", build)

    def test_release_inputs_build_qt_source_once_with_exact_layout(
        self,
    ) -> None:
        source = job_block(self.release_inputs, "qt_source_bundle")
        self.assertIn("needs: validate", source)
        self.assertIn("runs-on: ubuntu-22.04", source)
        self.assertNotIn("matrix.", source)
        self.assertIn(
            "ref: ${{ needs.validate.outputs.commit }}",
            source,
        )
        self.assertIn(
            "--tag \"$RELEASE_TAG\"",
            source,
        )
        self.assertIn("--expected-commit HEAD", source)
        self.assertEqual(
            source.count("tools/qt/source_bundle.py create"),
            1,
        )
        self.assertIn("tools/qt/source_bundle.py verify", source)
        self.assertEqual(source.count(QT_SOURCE_CHECKSUM), 4)
        self.assertEqual(
            source.count(QT_SOURCE_BUNDLE)
            - source.count(QT_SOURCE_CHECKSUM),
            3,
        )
        self.assertIn(
            "artifact_digest: ${{ steps.upload.outputs.artifact-digest }}",
            source,
        )
        self.assertIn(
            "bundle_sha256: ${{ steps.source.outputs.bundle_sha256 }}",
            source,
        )
        self.assertIn(
            'echo "bundle_sha256=${bundle_sha256}" >> "${GITHUB_OUTPUT}"',
            source,
        )
        self.assertIn(
            "path: |\n"
            f"            build/qt-corresponding-source/{QT_SOURCE_BUNDLE}\n"
            f"            build/qt-corresponding-source/{QT_SOURCE_CHECKSUM}\n",
            source,
        )
        self.assertIn("retention-days: 7", source)
        self.assertIn("compression-level: 0", source)
        self.assertIn("archive: true", source)
        self.assertNotIn("gh release", source)
        self.assertEqual(
            self.release_inputs.count(
                "tools/qt/source_bundle.py create"
            ),
            1,
        )

    def test_qt_source_artifact_is_clean_verified_and_audited(
        self,
    ) -> None:
        clean = job_block(self.release_inputs, "clean-qt-source-bundle")
        self.assertIn("      - qt_source_bundle", clean)
        self.assertIn(
            "ref: ${{ needs.validate.outputs.commit }}",
            clean,
        )
        self.assertIn("digest-mismatch: error", clean)
        self.assertIn(QT_SOURCE_BUNDLE, clean)
        self.assertIn(QT_SOURCE_CHECKSUM, clean)
        self.assertIn("tools/qt/source_bundle.py verify", clean)
        self.assertNotIn("tools/qt/source_bundle.py create", clean)
        self.assertIn(
            "path: build/clean-qt-source\n"
            "          digest-mismatch: error",
            clean,
        )

        audit = job_block(self.release_inputs, "audit-release-inputs")
        self.assertIn("      - qt_source_bundle", audit)
        self.assertIn("      - clean-qt-source-bundle", audit)
        self.assertIn("digest-mismatch: error", audit)
        self.assertIn(QT_SOURCE_BUNDLE, audit)
        self.assertIn(QT_SOURCE_CHECKSUM, audit)
        self.assertIn("tools/qt/source_bundle.py verify", audit)
        target_loop = (
            "for target in \\\n"
            + "".join(
                f"            {target.name} \\\n"
                for target in release_targets.TARGETS[:-1]
            )
            + f"            {release_targets.TARGETS[-1].name}\n"
        )
        self.assertIn(target_loop, audit)
        self.assertIn('--target "$target"', audit)
        self.assertNotIn("--platform", audit)
        previous = -1
        for target in release_targets.TARGETS:
            artifact_prefix = (
                "checksummed"
                if target.platform == "linux"
                else "unsigned"
            ) + f"-{target.name}-release-input"
            artifact = (
                f"name: {artifact_prefix}-"
                "${{ needs.validate.outputs.version }}-"
                "${{ needs.validate.outputs.commit }}"
            )
            position = audit.index(artifact)
            self.assertGreater(position, previous)
            previous = position
            self.assertIn(
                f"path: build/release-input-audit/{target.name}",
                audit,
            )
        self.assertIn(
            "Missing audited release-input bundle for $target.",
            audit,
        )
        self.assertIn("--qt-source-bundle", audit)
        self.assertIn("--qt-source-checksum", audit)
        self.assertIn(
            "CHAFT_QT_SOURCE_BUNDLE_SHA256: "
            "${{ needs.qt_source_bundle.outputs.bundle_sha256 }}",
            audit,
        )
        self.assertIn(
            "path: build/release-input-audit/qt-source\n"
            "          digest-mismatch: error",
            audit,
        )

    def test_promotion_requires_verifies_and_isolates_qt_source_assets(
        self,
    ) -> None:
        prepare = job_block(self.promotion, "prepare")
        self.assertIn(
            "ref: ${{ github.event.repository.default_branch }}",
            prepare,
        )
        self.assertIn("gh release verify-asset", prepare)
        self.assertEqual(
            prepare.count(
                '[.assets[] | select(.name == $filename)] | length'
            ),
            1,
        )
        self.assertIn('for filename in "${bundle}" "${checksum}"', prepare)
        self.assertIn(f'bundle="{QT_SOURCE_BUNDLE}"', prepare)
        self.assertIn(f'checksum="{QT_SOURCE_CHECKSUM}"', prepare)
        self.assertIn(
            "python3 tools/qt/source_bundle.py verify",
            prepare,
        )
        self.assertIn('--source-root "${release_source}"', prepare)
        self.assertIn(
            'git worktree add --detach "${release_source}"',
            prepare,
        )
        self.assertIn(
            'source_assets="${RUNNER_TEMP}/qt-corresponding-source"',
            prepare,
        )
        self.assertEqual(prepare.count('mv -- "${assets}/'), 2)
        authenticate_position = prepare.index("gh release verify-asset")
        verify_position = prepare.index(
            "python3 tools/qt/source_bundle.py verify"
        )
        isolate_position = prepare.index('mv -- "${assets}/${bundle}"')
        stage_position = prepare.index(
            "tools/desktop/stage-website-release-assets.py"
        )
        self.assertLess(authenticate_position, verify_position)
        self.assertLess(verify_position, isolate_position)
        self.assertLess(isolate_position, stage_position)
        target_loop = (
            "for target in \\\n"
            "            windows-x86_64 \\\n"
            "            macos-x86_64 \\\n"
            "            macos-arm64 \\\n"
            "            linux-x86_64"
        )
        self.assertIn(target_loop, prepare)
        self.assertIn(
            "tools/desktop/verify-release-metadata.py release",
            prepare,
        )
        self.assertIn("--qt-source-bundle", prepare)
        self.assertIn("--qt-source-checksum", prepare)
        self.assertIn(
            '--package-dir "${staged}/${target}-package"',
            prepare,
        )
        self.assertIn('--target "${target}"', prepare)
        for target in release_targets.TARGETS:
            self.assertIn(
                f"name: release-{target.name}-input",
                prepare,
            )
            self.assertIn(
                f"path: ${{{{ runner.temp }}}}/release-staged/"
                f"{target.name}-package",
                prepare,
            )
        cross_check_position = prepare.index(
            "tools/desktop/verify-release-metadata.py release"
        )
        self.assertLess(stage_position, cross_check_position)
        for mutation in (
            "gh release upload",
            "gh release delete",
            "gh release edit",
        ):
            self.assertNotIn(mutation, self.promotion)

    def test_promotion_release_and_signing_invariants_are_preserved(
        self,
    ) -> None:
        trigger = self.promotion.split("\npermissions:\n", 1)[0]
        self.assertIn("  release:\n", trigger)
        self.assertIn("      - published\n", trigger)
        self.assertIn("  workflow_dispatch:\n", trigger)
        self.assertIn("permissions:\n  contents: read\n", self.promotion)
        self.assertIn("cancel-in-progress: false", self.promotion)

        prepare = job_block(self.promotion, "prepare")
        self.assertIn("attestations: read", prepare)
        self.assertEqual(self.promotion.count("attestations: read"), 1)
        self.assertIn("github.event.release.prerelease == false", prepare)
        self.assertIn("Prereleases must use the dedicated canary", prepare)
        self.assertNotIn('channel="preview"', prepare)
        self.assertIn('channel="stable"', prepare)
        self.assertIn(
            '[[ "$(jq -r \'.immutable // false\' "${release_json}")" '
            '!= "true" ]]',
            prepare,
        )
        self.assertIn('gh release verify "${RELEASE_TAG}"', prepare)
        self.assertIn(
            'tag_commit="$(git rev-parse --verify '
            '"refs/tags/${RELEASE_TAG}^{commit}")"',
            prepare,
        )
        self.assertIn('policy_commit="$(git rev-parse HEAD)"', prepare)
        self.assertIn(
            'git merge-base --is-ancestor "${tag_commit}" '
            '"${policy_commit}"',
            prepare,
        )
        self.assertLess(
            prepare.index('tag_commit="$(git rev-parse'),
            prepare.index("git merge-base --is-ancestor"),
        )
        self.assertLess(
            prepare.index("git merge-base --is-ancestor"),
            prepare.index('echo "tag_commit=${tag_commit}"'),
        )

        windows = job_block(self.promotion, "verify_windows")
        macos_x86_64 = job_block(
            self.promotion,
            "verify_macos_x86_64",
        )
        macos_arm64 = job_block(
            self.promotion,
            "verify_macos_arm64",
        )
        linux = job_block(self.promotion, "verify_linux")
        self.assertIn("CHAFT_WINDOWS_SIGNER_THUMBPRINT", windows)
        self.assertIn("--target windows-x86_64", windows)
        self.assertIn("--trusted-windows-signer-thumbprint", windows)
        self.assertIn("runs-on: macos-15-intel", macos_x86_64)
        self.assertIn("--target macos-x86_64", macos_x86_64)
        self.assertIn("CHAFT_APPLE_TEAM_ID", macos_x86_64)
        self.assertIn("--trusted-apple-team-id", macos_x86_64)
        self.assertIn(
            "name: trusted-macos-x86_64-receipt",
            macos_x86_64,
        )
        self.assertIn(
            "chaft-desktop-macos-x86_64-verification.json",
            macos_x86_64,
        )
        self.assertIn("runs-on: macos-15", macos_arm64)
        self.assertIn("--target macos-arm64", macos_arm64)
        self.assertIn("CHAFT_APPLE_TEAM_ID", macos_arm64)
        self.assertIn("--trusted-apple-team-id", macos_arm64)
        self.assertIn(
            "name: trusted-macos-arm64-receipt",
            macos_arm64,
        )
        self.assertIn(
            "chaft-desktop-macos-arm64-verification.json",
            macos_arm64,
        )
        self.assertIn("--target linux-x86_64", linux)
        self.assertIn("CHAFT_LINUX_SIGNING_FINGERPRINT", linux)
        self.assertIn("--trusted-fingerprint", linux)

        export = job_block(self.promotion, "export")
        for dependency in (
            "verify_windows",
            "verify_macos_x86_64",
            "verify_macos_arm64",
            "verify_linux",
        ):
            self.assertIn(f"      - {dependency}\n", export)
        for target in release_targets.TARGETS:
            option = target.name
            self.assertIn(
                f"--{option}-package-dir",
                export,
            )
            self.assertIn(f"--{option}-arch", export)
            self.assertIn(f"--{option}-signing-state", export)
            self.assertIn(
                f"--{option}-verification-receipt",
                export,
            )
            if target.platform != "linux":
                self.assertIn(
                    f"--{option}-trusted-verification-receipt",
                    export,
                )
            self.assertIn(
                f"release-{target.name}-input",
                export,
            )
        for target in (
            "windows-x86_64",
            "macos-x86_64",
            "macos-arm64",
            "linux-x86_64",
        ):
            self.assertIn(f"trusted-{target}-receipt", self.promotion)

    def test_stable_promotion_publishes_an_exact_branch_for_maintainer_review(
        self,
    ) -> None:
        publish = job_block(self.promotion, "publish")
        self.assertIn("permissions:\n      contents: write", publish)
        self.assertNotIn("pull-requests: write", publish)
        self.assertIn("branch: ${{ steps.branch.outputs.branch }}", publish)
        self.assertIn("changed: ${{ steps.branch.outputs.changed }}", publish)
        self.assertIn("head_commit: ${{ steps.branch.outputs.commit }}", publish)
        self.assertIn(
            'branch="release/${RELEASE_TAG}-website-manifest"',
            publish,
        )
        self.assertIn("git ls-remote --heads origin", publish)
        self.assertIn("Promotion branch moved before review handoff.", publish)
        self.assertIn(
            "An authenticated maintainer or approved GitHub",
            publish,
        )
        self.assertIn("GITHUB_STEP_SUMMARY", publish)
        self.assertNotIn("--method POST", publish)
        self.assertNotIn('"repos/${GITHUB_REPOSITORY}/pulls"', publish)

    def test_canary_publisher_uses_canonical_selective_target_lanes(self) -> None:
        trigger = self.canary_publish.split("\npermissions:\n", 1)[0]
        self.assertIn("release_targets:", trigger)
        self.assertIn("default: macos-all", trigger)
        for option in ("- macos-all", "- macos-arm64", "- all"):
            self.assertIn(option, trigger)
        self.assertIn("sign_macos:", trigger)

        preflight = job_block(self.canary_publish, "preflight")
        self.assertIn("release_targets.resolve_target_selection", preflight)
        self.assertIn("release_targets.canary_asset_counts", preflight)
        for output in (
            "selected_targets",
            "build_matrix",
            "macos_matrix",
            "has_linux",
            "has_macos",
            "sign_linux_effective",
            "sign_macos_effective",
            "base_asset_count",
            "prefinal_asset_count",
            "complete_asset_count",
        ):
            self.assertIn(f"{output}:", preflight)

        build = job_block(self.canary_publish, "build")
        self.assertIn(
            "matrix: ${{ fromJson(needs.preflight.outputs.build_matrix) }}",
            build,
        )
        self.assertEqual(
            build.count('--target "${{ matrix.target }}"'),
            5,
        )
        self.assertNotIn("--platform", build)
        self.assertIn("tools/qt/build_qt.py activate", build)
        self.assertIn("tools/qt/build_qt.py verify", build)
        self.assertIn("--toolchain-contract", build)
        self.assertIn("CHAFT_RELEASE_CHANNEL: canary", build)
        self.assertIn("CHAFT_RELEASE_TARGET: ${{ matrix.target }}", build)
        self.assertIn('CHAFT_RELEASE_HARDENED: "1"', build)
        self.assertIn(
            "name: ${{ (matrix.target == 'linux-x86_64' || "
            "(matrix.package-platform == 'macOS' && "
            "needs.preflight.outputs.sign_macos_effective == 'true')) && "
            "'canary-unsigned' || 'canary' }}-${{ matrix.target }}-"
            "${{ needs.preflight.outputs.distribution_version }}-"
            "${{ needs.preflight.outputs.commit }}",
            build,
        )

        actions_smoke = job_block(self.canary_publish, "actions_smoke")
        self.assertIn("!cancelled() &&", actions_smoke)
        self.assertIn(
            "matrix: ${{ fromJson(needs.preflight.outputs.build_matrix) }}",
            actions_smoke,
        )
        self.assertIn(
            "CHAFT_EXPECTED_ARCHITECTURE: ${{ matrix.architecture }}",
            actions_smoke,
        )
        self.assertIn(
            "name: canary-${{ matrix.target }}-"
            "${{ needs.preflight.outputs.distribution_version }}-"
            "${{ needs.preflight.outputs.commit }}",
            actions_smoke,
        )

        release_smoke = job_block(self.canary_publish, "release_smoke")
        self.assertIn(
            "matrix: ${{ fromJson(needs.preflight.outputs.build_matrix) }}",
            release_smoke,
        )
        self.assertIn('--target "${{ matrix.target }}"', release_smoke)
        self.assertNotIn("--platform", release_smoke)
        self.assertIn(
            "chaft-desktop-${{ matrix.target }}-verification.json",
            release_smoke,
        )
        self.assertIn(
            "canary-${{ matrix.target }}-receipt-"
            "${{ needs.preflight.outputs.distribution_version }}",
            release_smoke,
        )

        audit = job_block(self.canary_publish, "audit_base")
        self.assertIn("name: Audit exact canary base", audit)
        previous = -1
        for target in release_targets.TARGETS:
            artifact = (
                f"name: canary-{target.name}-"
                "${{ needs.preflight.outputs.distribution_version }}-"
                "${{ needs.preflight.outputs.commit }}"
            )
            position = audit.index(artifact)
            self.assertGreater(position, previous)
            previous = position
            self.assertIn(
                f"if: contains(needs.preflight.outputs.selected_targets, '{target.name}')",
                audit,
            )
            self.assertIn(
                f"path: build/canary-inputs/{target.name}",
                audit,
            )
        self.assertIn(')" -eq ${{ needs.preflight.outputs.base_asset_count }}', audit)
        self.assertIn("canary-release-assets.py verify-base", audit)
        self.assertIn('--targets "${{ needs.preflight.outputs.selected_targets }}"', audit)

        create_draft = job_block(self.canary_publish, "create_draft")
        finalize = job_block(self.canary_publish, "finalize_draft")
        verify_draft = job_block(self.canary_publish, "verify_draft")
        publish = job_block(self.canary_publish, "publish")
        verify_published = job_block(
            self.canary_publish, "verify_published"
        )
        self.assertIn("-eq ${{ needs.preflight.outputs.base_asset_count }}", create_draft)
        self.assertIn("name: Finalize exact canary draft", finalize)
        self.assertIn("-eq ${{ needs.preflight.outputs.base_asset_count }}", finalize)
        self.assertIn("-eq ${{ needs.preflight.outputs.prefinal_asset_count }}", finalize)
        self.assertIn("-eq ${{ needs.preflight.outputs.complete_asset_count }}", finalize)
        self.assertIn("-eq ${{ needs.preflight.outputs.complete_asset_count }}", verify_draft)
        self.assertIn("-eq ${{ needs.preflight.outputs.complete_asset_count }}", publish)
        self.assertIn("-eq ${{ needs.preflight.outputs.complete_asset_count }}", verify_published)
        self.assertIn("Assets: ${{ needs.preflight.outputs.complete_asset_count }} verified files", verify_published)

    def test_macos_canary_signing_credentials_are_isolated_and_verification_is_independent(self) -> None:
        signing = job_block(self.canary_publish, "sign_macos")
        self.assertIn("if: needs.preflight.outputs.sign_macos_effective == 'true'", signing)
        self.assertIn("environment: macos-release-signing", signing)
        self.assertIn("permissions:\n      contents: read", signing)
        self.assertNotIn("contents: write", signing)
        self.assertNotIn("uses: actions/cache", signing)
        self.assertNotIn("macos-dmg-smoke.sh", signing)
        self.assertIn("ref: ${{ needs.preflight.outputs.commit }}", signing)
        self.assertIn(
            "matrix: ${{ fromJson(needs.preflight.outputs.macos_matrix) }}",
            signing,
        )
        install_step = "      - name: Install pinned macOS installer builder\n"
        self.assertIn(install_step, signing)
        installer_setup = signing.split(install_step, 1)[1].split("\n      - name:", 1)[0]
        installer_venv = '"${RUNNER_TEMP}/chaft-macos-installer"'
        installer_python = '"${RUNNER_TEMP}/chaft-macos-installer/bin/python"'
        self.assertIn(f"python3 -m venv {installer_venv}", installer_setup)
        self.assertIn(f"{installer_python} -m pip --isolated install", installer_setup)
        self.assertIn("--require-hashes", installer_setup)
        self.assertIn("--only-binary=:all:", installer_setup)
        self.assertIn("--no-cache-dir", installer_setup)
        self.assertIn("-r packaging/macos/requirements-installer.txt", installer_setup)
        self.assertNotIn("secrets.", installer_setup)
        self.assertNotIn("continue-on-error:", installer_setup)
        signer_command = f"{installer_python} tools/desktop/sign-macos-release.py"
        self.assertIn(signer_command, signing)
        self.assertLess(signing.index(install_step), signing.index("Verify original build metadata"))
        for secret in (
            "CHAFT_MACOS_SIGNING_P12_BASE64",
            "CHAFT_MACOS_SIGNING_P12_PASSWORD",
            "CHAFT_APPLE_ID",
            "CHAFT_APPLE_NOTARY_PASSWORD",
        ):
            self.assertEqual(self.canary_publish.count(f"secrets.{secret}"), 1)
            self.assertIn(f"secrets.{secret}", signing)
            self.assertNotIn(secret, self.canary_promotion)
        self.assertLess(
            signing.index("Verify original build metadata"),
            signing.index(signer_command),
        )
        self.assertEqual(signing.count("verify-release-metadata.py release"), 2)
        self.assertIn("--entitlements apps/desktop-qt/resources/macos/Chaft.entitlements", signing)
        self.assertIn('--staging-root "${RUNNER_TEMP}/chaft-macos-signing"', signing)
        self.assertIn("if: always()", signing)
        self.assertIn("security delete-keychain", signing)

        team_id_expr = "CHAFT_APPLE_TEAM_ID: ${{ vars.CHAFT_APPLE_TEAM_ID || secrets.CHAFT_APPLE_TEAM_ID }}"
        actions_smoke = job_block(self.canary_publish, "actions_smoke")
        self.assertIn(team_id_expr, actions_smoke)
        self.assertIn("generate-platform-verification-receipt.py", actions_smoke)
        self.assertIn("--trusted-apple-team-id", actions_smoke)

        release_smoke = job_block(self.canary_publish, "release_smoke")
        self.assertIn(team_id_expr, release_smoke)
        self.assertIn("--trusted-apple-team-id", release_smoke)
        self.assertIn("--macos-signing-receipt", release_smoke)

        verify_macos = job_block(self.canary_promotion, "verify_macos")
        self.assertIn("if: needs.inspect.outputs.has_notarized_macos == 'true'", verify_macos)
        self.assertIn(team_id_expr, verify_macos)
        self.assertIn("generate-platform-verification-receipt.py", verify_macos)
        self.assertIn("--trusted-apple-team-id", verify_macos)

        promotion_prepare = job_block(self.canary_promotion, "prepare")
        self.assertIn(team_id_expr, promotion_prepare)
        self.assertIn("--trusted-apple-team-id", promotion_prepare)
        self.assertIn("--${target}-trusted-verification-receipt", promotion_prepare)

    def test_signed_macos_canary_requires_branded_layout_at_both_download_boundaries(self) -> None:
        for job, step, directory in (
            ("actions_smoke", "Smoke downloaded macOS DMG", "build/canary-input"),
            ("release_smoke", "Smoke macOS release download", "build/release-download"),
        ):
            with self.subTest(job=job):
                smoke_job = job_block(self.canary_publish, job)
                step_header = f"      - name: {step}\n"
                self.assertIn(step_header, smoke_job)
                smoke_step = smoke_job.split(step_header, 1)[1].split("\n      - name:", 1)[0]
                self.assertIn("if: runner.os == 'macOS'", smoke_step)
                self.assertIn(
                    "env:\n          CHAFT_REQUIRE_BRANDED_INSTALLER: "
                    "${{ needs.preflight.outputs.sign_macos_effective }}",
                    smoke_step,
                )
                self.assertIn(f"run: tools/desktop/macos-dmg-smoke.sh {directory}", smoke_step)
                self.assertNotIn("continue-on-error:", smoke_job)

    def test_linux_canary_private_key_is_isolated_and_verification_is_independent(self) -> None:
        signing = job_block(self.canary_publish, "sign_linux")
        self.assertIn("if: needs.preflight.outputs.has_linux == 'true'", signing)
        self.assertIn("environment: linux-release-signing", signing)
        self.assertIn("permissions:\n      contents: read", signing)
        self.assertNotIn("contents: write", signing)
        self.assertNotIn("uses: actions/cache", signing)
        self.assertNotIn("appimage-smoke.sh", signing)
        self.assertIn("ref: ${{ needs.preflight.outputs.commit }}", signing)
        for secret in ("CHAFT_LINUX_SIGNING_PRIVATE_KEY_BASE64", "CHAFT_LINUX_SIGNING_PASSPHRASE"):
            self.assertEqual(self.canary_publish.count(f"secrets.{secret}"), 1)
            self.assertIn(f"secrets.{secret}", signing)
            self.assertNotIn(secret, self.canary_promotion)
        self.assertLess(signing.index("Verify original build metadata"), signing.index("sign-linux-release.py"))
        smoke = job_block(self.canary_publish, "release_smoke")
        self.assertIn("generate-platform-verification-receipt.py", smoke)
        self.assertIn("--trusted-fingerprint", smoke)
        self.assertIn("cmp", smoke)
        promotion = job_block(self.canary_promotion, "prepare")
        self.assertIn("generate-platform-verification-receipt.py", promotion)
        self.assertIn("--linux-x86_64-trusted-verification-receipt", promotion)
        self.assertIn("--trusted-linux-signing-fingerprint", promotion)

    def test_canary_publisher_mutates_only_after_native_base_validation(
        self,
    ) -> None:
        expected_jobs = {
            "preflight",
            "qt_source",
            "build",
            "actions_smoke",
            "sign_macos",
            "sign_linux",
            "audit_base",
            "create_draft",
            "release_smoke",
            "finalize_draft",
            "verify_draft",
            "publish",
            "verify_published",
            "promote_website",
        }
        self.assertEqual(workflow_job_ids(self.canary_publish), expected_jobs)
        self.assertIn("cancel-in-progress: false", self.canary_publish)
        self.assertIn("permissions:\n  contents: read\n", self.canary_publish)

        before_write, first_write = self.canary_publish.split(
            "\n  create_draft:\n", 1
        )
        for mutation in (
            "gh release create",
            "gh release upload",
            "gh release edit",
            "--method POST",
            "--method PATCH",
        ):
            self.assertNotIn(mutation, before_write)
        self.assertIn("--method POST", first_write)
        self.assertIn('"repos/${GITHUB_REPOSITORY}/releases"', first_write)
        self.assertIn("gh release upload", first_write)

        draft = job_block(self.canary_publish, "create_draft")
        self.assertIn("      - audit_base\n", draft)
        self.assertIn("permissions:\n      contents: write", draft)
        self.assertIn("-F draft=true", draft)
        self.assertIn("-F prerelease=true", draft)
        self.assertIn("-f make_latest=false", draft)
        self.assertIn("release_id=", draft)
        self.assertNotIn("--clobber", draft)

    def test_canary_publisher_binds_tag_commit_and_immutable_release(
        self,
    ) -> None:
        preflight = job_block(self.canary_publish, "preflight")
        self.assertIn("confirm_unsigned_canary", self.canary_publish)
        self.assertIn("confirm_immutable_releases_enabled", self.canary_publish)
        self.assertIn("-canary\\.([1-9][0-9]*)", preflight)
        self.assertNotIn("immutable-releases", preflight)
        self.assertIn('.name == "Required"', preflight)
        self.assertIn('.app.slug == "github-actions"', preflight)
        self.assertIn('.path == ".github/workflows/ci.yml"', preflight)
        self.assertIn('.event == "push"', preflight)
        self.assertIn(".head_sha == $commit", preflight)
        self.assertIn("--allow-missing-tag", preflight)
        self.assertIn("--expected-commit", preflight)

        draft = job_block(self.canary_publish, "create_draft")
        self.assertIn("target_commit", self.canary_publish)
        self.assertIn('-f target_commitish="${TARGET_COMMIT}"', draft)
        self.assertIn("git/ref/heads/", draft)
        self.assertIn("ref/tags/${RELEASE_TAG}", draft)
        self.assertIn("refusing to reuse it", draft)

        published = job_block(self.canary_publish, "verify_published")
        self.assertIn("attestations: read", published)
        self.assertEqual(self.canary_publish.count("attestations: read"), 1)
        self.assertIn(".immutable // false", published)
        self.assertIn('refs/tags/${RELEASE_TAG}^{commit}', published)
        self.assertIn("gh release verify", published)
        self.assertIn("gh release verify-asset", published)
        self.assertIn("releases/latest", published)

        promotion = job_block(self.canary_publish, "promote_website")
        self.assertIn("actions: write", promotion)
        self.assertIn("      - verify_published\n", promotion)
        self.assertIn("gh workflow run promote-desktop-canary.yml", promotion)
        self.assertIn('-f tag="${RELEASE_TAG}"', promotion)

    def test_canary_publisher_verifies_all_transfer_boundaries(self) -> None:
        actions_smoke = job_block(self.canary_publish, "actions_smoke")
        self.assertIn("digest-mismatch: error", actions_smoke)
        for smoke in (
            "appimage-smoke.sh",
            "macos-dmg-smoke.sh",
            "macos-unsigned-canary-smoke.sh",
            "windows-zip-smoke.ps1",
        ):
            self.assertIn(smoke, actions_smoke)
        self.assertLess(
            actions_smoke.index("macos-dmg-smoke.sh"),
            actions_smoke.index("macos-unsigned-canary-smoke.sh"),
        )

        release_smoke = job_block(self.canary_publish, "release_smoke")
        self.assertIn("releases/assets/${asset_id}", release_smoke)
        self.assertIn(".digest", release_smoke)
        self.assertIn("generate-unsigned-canary-receipt.py", release_smoke)
        for smoke in (
            "appimage-smoke.sh",
            "macos-dmg-smoke.sh",
            "macos-unsigned-canary-smoke.sh",
            "windows-zip-smoke.ps1",
        ):
            self.assertIn(smoke, release_smoke)

        finalize = job_block(self.canary_publish, "finalize_draft")
        self.assertIn("canary-release-assets.py finalize", finalize)
        self.assertIn("canary-release-assets.py verify-complete", finalize)
        verify_draft = job_block(self.canary_publish, "verify_draft")
        self.assertIn("test \"$(jq '.assets | length'", verify_draft)
        self.assertIn("-eq ${{ needs.preflight.outputs.complete_asset_count }}", verify_draft)
        self.assertIn("releases/assets/${asset_id}", verify_draft)

    def test_canary_promotion_is_read_only_until_bounded_branch_publication(
        self,
    ) -> None:
        self.assertEqual(
            workflow_job_ids(self.canary_promotion),
            {"inspect", "verify_macos", "prepare", "publish"},
        )
        self.assertIn("workflow_dispatch:", self.canary_promotion)
        self.assertNotIn("\n  release:\n", self.canary_promotion)
        self.assertIn("permissions:\n  contents: read\n", self.canary_promotion)
        self.assertIn("cancel-in-progress: false", self.canary_promotion)

        inspect = job_block(self.canary_promotion, "inspect")
        self.assertIn("attestations: read", inspect)
        self.assertNotIn("contents: write", inspect)
        self.assertIn('"prerelease": True', inspect)
        self.assertIn('"immutable": True', inspect)
        self.assertIn("release_targets.preset_for_targets", inspect)
        self.assertIn("release_targets.canary_asset_counts", inspect)
        self.assertIn("gh release verify ", inspect)
        self.assertIn("gh release verify-asset", inspect)

        verify_macos = job_block(self.canary_promotion, "verify_macos")
        self.assertIn("attestations: read", verify_macos)
        self.assertNotIn("contents: write", verify_macos)
        self.assertIn("releases/assets/${asset_id}", verify_macos)
        self.assertIn("gh release verify-asset", verify_macos)
        self.assertIn("generate-platform-verification-receipt.py", verify_macos)

        prepare = job_block(self.canary_promotion, "prepare")
        self.assertIn("!cancelled() &&", prepare)
        self.assertIn("attestations: read", prepare)
        self.assertNotIn("contents: write", prepare)
        self.assertIn("len(paths) != len(expected)", prepare)
        self.assertIn("releases/assets/${asset_id}", prepare)
        self.assertIn("gh release verify-asset", prepare)
        self.assertIn("canary-release-assets.py verify-complete", prepare)
        self.assertIn('--source-root "${release_source}"', prepare)
        self.assertLess(
            prepare.index('--source-root "${release_source}"'),
            prepare.index("stage-website-release-assets.py"),
        )
        self.assertIn('--targets "${SELECTED_TARGETS}"', prepare)
        self.assertIn("--channel canary", prepare)
        self.assertIn("--release-evidence-dir", prepare)
        self.assertIn("--${target}-package-dir", prepare)
        self.assertIn("--${target}-arch", prepare)
        self.assertIn("--${target}-signing-state", prepare)
        self.assertIn("--${target}-verification-receipt", prepare)
        self.assertIn("chaft-desktop-${target}-verification.json", prepare)
        self.assertIn('signing_state="notarized"', prepare)
        self.assertIn('signing_state="signed"', prepare)
        for platform in release_targets.PLATFORMS:
            self.assertNotIn(f"--{platform}-package-dir", prepare)
            self.assertNotIn(f"--{platform}-arch", prepare)
            self.assertNotIn(f"--{platform}-signing-state", prepare)
            self.assertNotIn(f"--{platform}-verification-receipt", prepare)
        self.assertIn("promotion payload exceeds four MiB", self.canary_promotion)

        publish = job_block(self.canary_promotion, "publish")
        self.assertIn("contents: write", publish)
        self.assertNotIn("pull-requests: write", publish)
        self.assertIn("branch: ${{ steps.branch.outputs.branch }}", publish)
        self.assertIn("changed: ${{ steps.branch.outputs.changed }}", publish)
        self.assertIn("head_commit: ${{ steps.branch.outputs.commit }}", publish)
        self.assertIn('branch="release/${RELEASE_TAG}-website-manifest"', publish)
        self.assertIn("git ls-remote --heads origin", publish)
        self.assertIn("Promotion branch moved before review handoff.", publish)
        self.assertIn(
            "An authenticated maintainer or approved GitHub",
            publish,
        )
        self.assertIn("GITHUB_STEP_SUMMARY", publish)
        self.assertNotIn("--method POST", publish)
        self.assertNotIn('"repos/${GITHUB_REPOSITORY}/pulls"', publish)


