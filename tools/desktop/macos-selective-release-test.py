#!/usr/bin/env python3
"""End-to-end tests for selective macOS-only notarized canary releases."""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
sys.path.insert(0, str(TOOLS_DIR))
sys.path.insert(0, str(REPO_ROOT / "tools" / "qt"))

import build_qt as qt_sdk  # noqa: E402
import macos_signing_policy as macos_signing  # noqa: E402
import release_targets  # noqa: E402
import source_bundle as qt_source  # noqa: E402


def _load(name: str, filename: str):
    path = TOOLS_DIR / filename
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


canary_assets = _load("test_sel_canary_assets", "canary-release-assets.py")
stager = _load("test_sel_stager", "stage-website-release-assets.py")
exporter = _load("test_sel_exporter", "export-website-release-manifest.py")
unsigned_gen = _load("test_sel_unsigned_gen", "generate-unsigned-canary-receipt.py")

VERSION = "0.1.0-canary.9"
TAG = f"v{VERSION}"
COMMIT = "a" * 40
REPO = "Jurshsmith/chaft"
TEAM_ID = "AB12CD34EF"
RELEASE_ID = 9001


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _source_materials() -> list[dict[str, object]]:
    rows = []
    for relative in (
        "Cargo.lock",
        "Cargo.toml",
        "apps/desktop-qt/CMakeLists.txt",
        "tools/desktop/macos-adhoc-verify.cmake",
    ):
        path = REPO_ROOT / relative
        rows.append(
            {
                "name": relative,
                "sha256": _sha256(path),
                "sizeBytes": path.stat().st_size,
            }
        )
    return rows


def _qt_record(target_name: str, bundle_sha256: str) -> dict[str, object]:
    manifest_path = REPO_ROOT / "tools" / "qt" / "qt-6.8.4.json"
    manifest = qt_sdk.load_manifest(manifest_path, recipe_root=REPO_ROOT)
    spec = manifest["targets"][target_name]
    toolchain_contract = {
        "schemaVersion": qt_sdk.TOOLCHAIN_CONTRACT_SCHEMA,
        "target": target_name,
        "platform": spec["platform"],
        "runner": {
            "os": "macOS",
            "architecture": spec["architecture"],
            "imageOS": "macos15",
            "imageVersion": "20261130.1",
        },
        "tools": {
            "cmake": "cmake version 3.31.0",
            "ninja": "1.12.1",
            "compiler": "Apple clang version 16.0.0",
            "python": "3.13.3",
        },
    }
    fp = qt_sdk.toolchain_fingerprint(toolchain_contract, manifest, target_name)
    sdk_prov = {
        "schemaVersion": 2,
        "identity": qt_sdk.sdk_identity(manifest, target_name, fp, recipe_root=REPO_ROOT),
        "manifestSha256": qt_sdk.manifest_digest(manifest, recipe_root=REPO_ROOT),
        "contractSha256": qt_sdk.contract_digest(manifest, recipe_root=REPO_ROOT),
        "qtVersion": manifest["qtVersion"],
        "sdkRevision": manifest["sdkRevision"],
        "target": target_name,
        "platform": spec["platform"],
        "architecture": spec["architecture"],
        "targetSpecification": spec,
        "buildConfiguration": manifest["build"],
        "generatedAt": "2026-11-30T10:00:00Z",
        "host": {"system": "Darwin", "release": "24.0.0", "machine": spec["architecture"]},
        "toolchainFingerprint": fp,
        "toolchainContract": toolchain_contract,
        "sourceMaterials": qt_sdk.expected_source_materials(manifest, target_name),
        "recipeMaterials": qt_sdk.recipe_materials(REPO_ROOT),
        "commands": [["cmake", "--build", "."]],
        "verification": {"completed": True, "completedAt": "2026-11-30T10:05:00Z"},
    }
    source_contract = qt_source.release_contract(
        manifest_path,
        REPO_ROOT / "packaging" / "qt",
        REPO_ROOT / "tools" / "qt" / "source_bundle.py",
        recipe_root=REPO_ROOT,
    )
    return {
        "schemaVersion": 1,
        "sdk": {
            "identity": sdk_prov["identity"],
            "provenanceSha256": qt_sdk.sha256_bytes(qt_sdk.canonical_json(sdk_prov)),
            "provenance": sdk_prov,
        },
        "correspondingSource": {
            **source_contract,
            "bundleSha256": bundle_sha256,
        },
    }


def _native_macos_receipt(target: release_targets.ReleaseTarget, dmg: Path) -> dict[str, object]:
    digest = _sha256(dmg)
    return {
        "schemaVersion": "chaft.desktop.platform-verification.v2",
        "target": target.name,
        "platform": "macos",
        "verificationType": "apple-notarization",
        "status": "verified",
        "version": VERSION,
        "tag": TAG,
        "commit": COMMIT,
        "architecture": target.architecture,
        "verifiedAt": "2026-11-30T12:00:00Z",
        "verifier": {
            "name": "Apple codesign, Gatekeeper, and stapler",
            "version": "xcrun version 72.; macOS 15.5",
        },
        "verificationPolicy": {
            "publisherIdentity": {
                "type": "apple-developer-team-id",
                "value": TEAM_ID,
            }
        },
        "artifacts": [{"filename": dmg.name, "sha256": digest}],
        "signatures": [],
        "verificationDetails": [
            {
                "filename": dmg.name,
                "architecture": target.architecture,
                "teamIdentifier": TEAM_ID,
                "verifiedApplications": [
                    {
                        "application": "Chaft.app",
                        "executable": "Chaft",
                        "architecture": target.architecture,
                        "teamIdentifier": TEAM_ID,
                        "bundleIdentifier": "app.chaft.desktop",
                        "bundleShortVersion": "0.1.0",
                        "bundleVersion": "0.1.0",
                        "icon": {
                            "filename": "Chaft.icns",
                            "sizeBytes": 16,
                            "sha256": "1" * 64,
                        },
                        "machOPayloads": [
                            {"path": "Contents/MacOS/Chaft", "architecture": target.architecture}
                        ],
                    }
                ],
            }
        ],
        "receiptGenerator": {
            "name": "Chaft platform verification receipt generator",
            "version": "1.5.0",
        },
    }


class SelectiveMacosReleaseTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="chaft-macos-selective-")
        self.root = Path(self.tmp.name)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def _populate_release_dir(self, preset: str) -> tuple[Path, dict[str, Path]]:
        selected = release_targets.resolve_target_selection(preset)
        assets_dir = self.root / f"assets-{preset}"
        assets_dir.mkdir()
        qt_bundle = assets_dir / qt_source.BUNDLE_NAME
        qt_bundle.write_bytes(b"synthetic qt corresponding source zip")
        qt_digest = _sha256(qt_bundle)
        (assets_dir / qt_source.CHECKSUM_NAME).write_text(
            f"{qt_digest}  {qt_bundle.name}\n", encoding="ascii"
        )
        trusted_receipts: dict[str, Path] = {}
        trusted_dir = self.root / f"trusted-{preset}"
        trusted_dir.mkdir()

        for index, target in enumerate(selected, 1):
            dmg = assets_dir / target.package_name(VERSION)
            dmg.write_bytes(f"notarized-dmg-payload-{target.name}".encode("utf-8"))
            digest = _sha256(dmg)
            size = dmg.stat().st_size
            names = target.metadata_names
            (assets_dir / names["checksums"]).write_text(
                f"{digest}  {dmg.name}\n", encoding="utf-8"
            )
            (assets_dir / names["provenance"]).write_text(
                json.dumps(
                    {
                        "schemaVersion": "chaft.desktop.provenance.v2",
                        "createdAt": "2026-11-30T11:00:00Z",
                        "name": "Chaft Desktop release package",
                        "version": VERSION,
                        "sourceVersion": "0.1.0",
                        "distributionVersion": VERSION,
                        "profile": "release",
                        "packageTarget": target.name,
                        "packagePlatform": target.platform,
                        "packageArchitecture": target.architecture,
                        "source": {
                            "repository": f"https://github.com/{REPO}.git",
                            "commit": COMMIT,
                            "ref": "main",
                            "dirty": False,
                        },
                        "github": {
                            "GITHUB_REPOSITORY": REPO,
                            "GITHUB_RUN_ID": "5000",
                            "GITHUB_SHA": COMMIT,
                            "CHAFT_RELEASE_COMMIT": COMMIT,
                        },
                        "platform": {
                            "system": "Darwin",
                            "release": "24.0.0",
                            "machine": target.architecture,
                            "platform": "macOS-15",
                            "python": "3.13.3",
                        },
                        "tools": {},
                        "qt": _qt_record(target.name, qt_digest),
                        "materials": _source_materials(),
                        "artifacts": [
                            {
                                "name": dmg.name,
                                "packageFormat": "macos-dmg",
                                "sizeBytes": size,
                                "sha256": digest,
                            }
                        ],
                    },
                    indent=2,
                )
                + "\n",
                encoding="utf-8",
            )
            (assets_dir / names["sbom"]).write_text(
                json.dumps(
                    {
                        "bomFormat": "CycloneDX",
                        "specVersion": "1.5",
                        "version": 1,
                        "metadata": {
                            "timestamp": "2026-11-30T11:00:00Z",
                            "component": {
                                "type": "application",
                                "name": "Chaft Desktop",
                                "version": VERSION,
                                "bom-ref": f"pkg:generic/chaft-desktop@{VERSION}",
                            },
                            "properties": [
                                {"name": "chaft:sourceCommit", "value": COMMIT},
                                {"name": "chaft:sourceVersion", "value": "0.1.0"},
                                {"name": "chaft:distributionVersion", "value": VERSION},
                                {"name": "chaft:packageTarget", "value": target.name},
                                {"name": "chaft:packagePlatform", "value": target.platform},
                                {"name": "chaft:packageArchitecture", "value": target.architecture},
                            ],
                        },
                        "components": [{"type": "library", "name": "chaft-core", "version": "0.1.0"}],
                        "properties": [
                            {"name": f"chaft:artifact:{dmg.name}:sha256", "value": digest},
                            {"name": f"chaft:artifact:{dmg.name}:packageFormat", "value": "macos-dmg"},
                        ],
                    },
                    indent=2,
                )
                + "\n",
                encoding="utf-8",
            )

            # Native receipt stored outside assets_dir for independent trusted rerun
            native_path = trusted_dir / target.verification_receipt_name
            native_path.write_text(
                json.dumps(_native_macos_receipt(target, dmg), indent=2) + "\n",
                encoding="utf-8",
            )
            trusted_receipts[target.name] = native_path

        return assets_dir, trusted_receipts

    def _run_end_to_end(self, preset: str) -> dict[str, object]:
        selected = release_targets.resolve_target_selection(preset)
        assets_dir, trusted_receipts = self._populate_release_dir(preset)
        noop_qt = lambda bundle, checksum: canary_assets.verify_qt_sidecar(bundle, checksum)

        # 1. Verify base assets (6 for macos-arm64, 10 for macos-all)
        canary_assets.verify_base_assets(
            assets_dir,
            version=VERSION,
            tag=TAG,
            commit=COMMIT,
            targets=preset,
            qt_verifier=noop_qt,
        )

        # 2. Bind notarized macOS verification + draft-download smoke receipts
        for index, target in enumerate(selected, 100):
            dmg = assets_dir / target.package_name(VERSION)
            unsigned_gen.generate_receipt(
                target=target.name,
                package=dmg,
                output=assets_dir / target.verification_receipt_name,
                version=VERSION,
                tag=TAG,
                commit=COMMIT,
                repository=REPO,
                release_id=RELEASE_ID,
                asset_id=index,
                workflow_run_id=5000,
                workflow_run_attempt=1,
                runner_os="macOS",
                runner_arch=target.architecture,
                smoke_command="tools/desktop/macos-dmg-smoke.sh + generate-platform-verification-receipt.py",
                verified_at="2026-11-30T12:00:00Z",
                macos_signing_receipt=trusted_receipts[target.name],
            )

        # 3. Finalize and verify complete namespace (9 for macos-arm64, 14 for macos-all)
        canary_assets.finalize_assets(
            assets_dir,
            version=VERSION,
            tag=TAG,
            commit=COMMIT,
            repository=REPO,
            release_id=RELEASE_ID,
            targets=preset,
            qt_verifier=noop_qt,
        )
        counts = release_targets.canary_asset_counts(selected)
        self.assertEqual(len(list(assets_dir.iterdir())), counts["complete"])

        # 4. Stage release assets for website promotion
        staged_dir = self.root / f"staged-{preset}"
        plan = stager.stage_assets(
            assets_dir,
            staged_dir,
            channel="canary",
            targets=preset,
        )
        self.assertEqual(tuple(plan.targets), tuple(t.name for t in selected))

        # 5. Export website manifest with notarized macOS targets
        manifest = exporter.build_manifest(
            repository=REPO,
            tag=TAG,
            source_root=REPO_ROOT,
            published_at="2026-11-30T12:30:00Z",
            channel="canary",
            targets=preset,
            package_directories={
                target.name: staged_dir / f"{target.name}-package"
                for target in selected
            },
            architectures={target.name: target.architecture for target in selected},
            signing_states={target.name: "notarized" for target in selected},
            verification_receipts={
                target.name: staged_dir / "verification-receipts" / target.verification_receipt_name
                for target in selected
            },
            trusted_verification_receipts=trusted_receipts,
            publisher_identities={"windows": None, "macos": TEAM_ID, "linux": None},
            release_evidence_directory=staged_dir / "release-evidence",
            verifier=lambda *_args: None,
            tag_resolver=lambda *_args: COMMIT,
        )
        return manifest

    def test_macos_arm64_single_target_notarized_canary_pipeline(self) -> None:
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            manifest = self._run_end_to_end("macos-arm64")
        self.assertEqual(manifest["channel"], "canary")
        self.assertEqual(len(manifest["assets"]), 1)
        asset = manifest["assets"][0]
        self.assertEqual(asset["id"], "macos-arm64-dmg")
        self.assertEqual(asset["signingStatus"], "notarized")

    def test_macos_all_dual_arch_notarized_canary_pipeline(self) -> None:
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            manifest = self._run_end_to_end("macos-all")
        self.assertEqual([asset["id"] for asset in manifest["assets"]], [
            "macos-x86_64-dmg",
            "macos-arm64-dmg",
        ])
        self.assertTrue(
            all(asset["signingStatus"] == "notarized" for asset in manifest["assets"])
        )

    def test_macos_all_rejects_missing_intel_target(self) -> None:
        assets_dir, _ = self._populate_release_dir("macos-arm64")
        noop_qt = lambda bundle, checksum: canary_assets.verify_qt_sidecar(bundle, checksum)
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):
            with self.assertRaisesRegex(canary_assets.CanaryReleaseAssetError, "exactly 10 assets"):
                canary_assets.verify_base_assets(
                    assets_dir,
                    version=VERSION,
                    tag=TAG,
                    commit=COMMIT,
                    targets="macos-all",
                    qt_verifier=noop_qt,
                )

    def test_canary_workflow_downstream_jobs_handle_skipped_optional_signing_ancestors(
        self,
    ) -> None:
        """Guard against GitHub Actions transitive-skipped propagation in release DAGs."""

        def extract_job_block(workflow_text: str, job_name: str) -> str:
            lines = workflow_text.splitlines()
            start = None
            for idx, line in enumerate(lines):
                if line == f"  {job_name}:":
                    start = idx
                    break
            self.assertIsNotNone(start, f"missing job {job_name}")
            assert start is not None
            end = len(lines)
            for idx in range(start + 1, len(lines)):
                if (
                    lines[idx].startswith("  ")
                    and not lines[idx].startswith("    ")
                    and lines[idx].rstrip().endswith(":")
                ):
                    end = idx
                    break
            return "\n".join(lines[start:end])

        publish_wf = (
            REPO_ROOT / ".github" / "workflows" / "publish-desktop-canary.yml"
        ).read_text(encoding="utf-8")
        expected_publish_gates = {
            "audit_base": ("preflight", "qt_source", "actions_smoke"),
            "create_draft": ("preflight", "audit_base"),
            "release_smoke": ("preflight", "create_draft"),
            "finalize_draft": ("preflight", "create_draft", "release_smoke"),
            "verify_draft": ("preflight", "create_draft", "finalize_draft"),
            "publish": ("preflight", "create_draft", "verify_draft"),
            "verify_published": ("preflight", "create_draft", "publish"),
            "promote_website": ("preflight", "verify_published"),
        }
        for job, deps in expected_publish_gates.items():
            block = extract_job_block(publish_wf, job)
            self.assertIn("always() &&", block, f"{job} must guard against transitive skips")
            self.assertIn("!cancelled() &&", block, f"{job} must respect cancellation")
            for dep in deps:
                self.assertIn(
                    f"needs.{dep}.result == 'success'",
                    block,
                    f"{job} must explicitly require {dep} success",
                )

        promote_wf = (
            REPO_ROOT / ".github" / "workflows" / "promote-desktop-canary.yml"
        ).read_text(encoding="utf-8")
        promote_publish = extract_job_block(promote_wf, "publish")
        self.assertIn("always() &&", promote_publish)
        self.assertIn("!cancelled() &&", promote_publish)
        self.assertIn("needs.prepare.result == 'success'", promote_publish)


if __name__ == "__main__":
    unittest.main(verbosity=2)
