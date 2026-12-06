#!/usr/bin/env python3
"""Unit tests for Developer ID macOS signing, notarization, and metadata refresh."""

from __future__ import annotations

import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import plistlib
import shutil
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
sys.path.insert(0, str(TOOLS_DIR))
INSTALLER_COMMAND = (
    sys.executable,
    "-I",
    str(REPO_ROOT / "packaging/macos/build-installer.py"),
)


def _load_sign_module():
    path = TOOLS_DIR / "sign-macos-release.py"
    spec = importlib.util.spec_from_file_location("chaft_sign_macos_release", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


sign_macos = _load_sign_module()
TEAM_ID = "AB12CD34EF"
IDENTITY_SHA1 = "A1B2C3D4E5F60718293A4B5C6D7E8F9012345678"
MACH_O_ARM64 = b"\xcf\xfa\xed\xfe" + b"\x00" * 28


class FakeRunner:
    def __init__(self, handler):
        self.handler = handler
        self.calls: list[tuple[str, ...]] = []

    def run(self, args, *, env=None):
        call = tuple(str(item) for item in args)
        self.calls.append(call)
        # Ensure signing secrets are never leaked into child process env.
        if env is not None:
            for secret in sign_macos.SECRET_NAMES:
                assert secret not in env, f"secret {secret} leaked into child env"
        return self.handler(call)


def write_sample_package_dir(root: Path, target: str = "macos-arm64") -> tuple[Path, Path]:
    pkg_dir = root / "package"
    pkg_dir.mkdir()
    dmg_name = (
        "Chaft-0.1.0-canary.4-macOS-arm64.dmg"
        if target == "macos-arm64"
        else "Chaft-0.1.0-canary.4-macOS-x86_64.dmg"
    )
    dmg_path = pkg_dir / dmg_name
    dmg_path.write_bytes(b"unsigned-dmg-bytes")
    digest = hashlib.sha256(dmg_path.read_bytes()).hexdigest()
    prefix = f"chaft-desktop-{target}"
    (pkg_dir / f"{prefix}-SHA256SUMS").write_text(
        f"{digest}  {dmg_name}\n", encoding="utf-8"
    )
    (pkg_dir / f"{prefix}-provenance.json").write_text(
        json.dumps(
            {
                "schemaVersion": "chaft.desktop.provenance.v2",
                "artifacts": [
                    {
                        "name": dmg_name,
                        "packageFormat": "macos-dmg",
                        "sizeBytes": dmg_path.stat().st_size,
                        "sha256": digest,
                    }
                ],
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    (pkg_dir / f"{prefix}-sbom.cdx.json").write_text(
        json.dumps(
            {
                "bomFormat": "CycloneDX",
                "properties": [
                    {"name": f"chaft:artifact:{dmg_name}:sha256", "value": digest},
                    {"name": f"chaft:artifact:{dmg_name}:packageFormat", "value": "macos-dmg"},
                ],
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    return pkg_dir, dmg_path


def populate_mounted_app(mountpoint: Path) -> None:
    app = mountpoint / "Chaft.app"
    (app / "Contents" / "MacOS").mkdir(parents=True)
    (app / "Contents" / "Frameworks" / "QtCore.framework" / "Versions" / "A").mkdir(
        parents=True
    )
    (app / "Contents" / "XPCServices" / "Helper.xpc" / "Contents" / "MacOS").mkdir(
        parents=True
    )
    (app / "Contents" / "PlugIns" / "platforms").mkdir(parents=True)
    (app / "Contents" / "MacOS" / "Chaft").write_bytes(MACH_O_ARM64)
    (app / "Contents" / "Frameworks" / "libchaft_ffi.dylib").write_bytes(MACH_O_ARM64)
    (
        app / "Contents" / "Frameworks" / "QtCore.framework" / "Versions" / "A" / "QtCore"
    ).write_bytes(MACH_O_ARM64)
    (
        app / "Contents" / "XPCServices" / "Helper.xpc" / "Contents" / "MacOS" / "Helper"
    ).write_bytes(MACH_O_ARM64)
    (app / "Contents" / "PlugIns" / "platforms" / "libqcocoa.dylib").write_bytes(
        MACH_O_ARM64
    )


class MacosReleaseSigningTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory(prefix="chaft-macos-signing-test-")
        self.root = Path(self.temp.name)
        self.entitlements = (
            REPO_ROOT / "apps" / "desktop-qt" / "resources" / "macos" / "Chaft.entitlements"
        )
        self.env = {
            "CHAFT_MACOS_SIGNING_P12_BASE64": base64.b64encode(b"fake-p12").decode("ascii"),
            "CHAFT_MACOS_SIGNING_P12_PASSWORD": "p12-secret-password",
            "CHAFT_APPLE_ID": "release@chaft.ai",
            "CHAFT_APPLE_TEAM_ID": TEAM_ID,
            "CHAFT_APPLE_NOTARY_PASSWORD": "app-specific-notary-secret",
        }

    def tearDown(self) -> None:
        self.temp.cleanup()

    def make_happy_handler(
        self,
        *,
        notary_status: str = "Accepted",
        entitlements_dict: dict[str, object] | None = None,
    ):
        entitlements_payload = (
            {"com.apple.security.cs.allow-jit": True}
            if entitlements_dict is None
            else entitlements_dict
        )
        entitlements_xml = plistlib.dumps(entitlements_payload).decode("utf-8")

        def handle(call: tuple[str, ...]):
            if call[:2] == ("security", "list-keychains") and "-s" not in call:
                return sign_macos.CommandResult(0, '    "/Users/runner/Library/Keychains/login.keychain-db"\n')
            if call[:2] == ("security", "find-identity"):
                return sign_macos.CommandResult(
                    0,
                    f'  1) {IDENTITY_SHA1} "Developer ID Application: Chaft ({TEAM_ID})"\n'
                    "     1 valid identities found\n",
                )
            if call[:2] == ("hdiutil", "attach"):
                mountpoint = Path(call[call.index("-mountpoint") + 1])
                populate_mounted_app(mountpoint)
                return sign_macos.CommandResult(0)
            if call[0] == "ditto" and "-c" in call:
                Path(call[-1]).write_bytes(b"PK\x05\x06" + b"\x00" * 18)
                return sign_macos.CommandResult(0)
            if call[0] == "ditto":
                shutil.copytree(call[-2], call[-1], symlinks=True)
                return sign_macos.CommandResult(0)
            if call[:3] == INSTALLER_COMMAND:
                out_path = Path(call[-1])
                out_path.write_bytes(b"branded-dmg-bytes-before-staple")
                return sign_macos.CommandResult(0)
            if call[:2] == ("codesign", "--display") and "--entitlements" not in call:
                return sign_macos.CommandResult(
                    0,
                    stderr=(
                        "Executable=/tmp/Chaft.app/Contents/MacOS/Chaft\n"
                        "CodeDirectory v=20500 size=100 flags=0x10000(runtime) hashes=1\n"
                        f"Authority=Developer ID Application: Chaft ({TEAM_ID})\n"
                        f"TeamIdentifier={TEAM_ID}\n"
                        "Timestamp=Nov 30, 2026 at 12:00:00\n"
                    ),
                )
            if call[:2] == ("codesign", "--display") and "--entitlements" in call:
                return sign_macos.CommandResult(0, stdout=entitlements_xml)
            if call[:3] == ("xcrun", "notarytool", "submit"):
                return sign_macos.CommandResult(
                    0,
                    stdout=json.dumps({"id": "sub-1234", "status": notary_status}),
                )
            if call[:3] == ("xcrun", "stapler", "staple"):
                target_path = Path(call[-1])
                if target_path.is_dir():
                    (target_path / "Contents" / "CodeResources").write_bytes(b"stapled-app")
                else:
                    target_path.write_bytes(target_path.read_bytes() + b"+stapled-ticket")
                return sign_macos.CommandResult(0)
            return sign_macos.CommandResult(0)

        return handle

    def test_signs_inside_out_notarizes_staples_and_refreshes_metadata(self) -> None:
        pkg_dir, dmg_path = write_sample_package_dir(self.root, "macos-arm64")
        staging_root = self.root / "nested-staging-root"
        runner = FakeRunner(self.make_happy_handler())
        with mock.patch.dict(os.environ, self.env, clear=False):
            result = sign_macos.sign_and_notarize(
                package_dir=pkg_dir,
                target_name="macos-arm64",
                entitlements_path=self.entitlements,
                expected_team_id=TEAM_ID,
                runner=runner,
                temp_parent=str(staging_root),
            )
        self.assertEqual(result, dmg_path.resolve())
        self.assertTrue(staging_root.is_dir())
        final_bytes = dmg_path.read_bytes()
        self.assertTrue(final_bytes.endswith(b"+stapled-ticket"))
        final_digest = hashlib.sha256(final_bytes).hexdigest()

        # Metadata must reflect POST-STAPLE digest and byte size.
        checksums = (pkg_dir / "chaft-desktop-macos-arm64-SHA256SUMS").read_text(encoding="utf-8")
        self.assertEqual(checksums, f"{final_digest}  {dmg_path.name}\n")
        provenance = json.loads(
            (pkg_dir / "chaft-desktop-macos-arm64-provenance.json").read_text(encoding="utf-8")
        )
        self.assertEqual(provenance["artifacts"][0]["sha256"], final_digest)
        self.assertEqual(provenance["artifacts"][0]["sizeBytes"], len(final_bytes))
        sbom = json.loads(
            (pkg_dir / "chaft-desktop-macos-arm64-sbom.cdx.json").read_text(encoding="utf-8")
        )
        props = {item["name"]: item["value"] for item in sbom["properties"]}
        self.assertEqual(props[f"chaft:artifact:{dmg_path.name}:sha256"], final_digest)

        # security import must NOT grant blanket -A access.
        import_calls = [call for call in runner.calls if call[:2] == ("security", "import")]
        self.assertEqual(len(import_calls), 1)
        self.assertNotIn("-A", import_calls[0])
        self.assertIn("/usr/bin/codesign", import_calls[0])
        self.assertIn("/usr/bin/security", import_calls[0])

        # ditto strips resource forks/xattrs, followed by xattr -cr, and later zips Chaft.app for notarization.
        extract_ditto_calls = [call for call in runner.calls if call[0] == "ditto" and "--norsrc" in call]
        zip_ditto_calls = [call for call in runner.calls if call[:4] == ("ditto", "-c", "-k", "--keepParent")]
        self.assertEqual(len(extract_ditto_calls), 1)
        self.assertEqual(len(zip_ditto_calls), 1)
        self.assertIn("--noextattr", extract_ditto_calls[0])
        self.assertTrue(any(call[:2] == ("xattr", "-cr") for call in runner.calls))

        # Entitlements check uses XML plist stdout (`--entitlements - --xml`).
        ent_calls = [call for call in runner.calls if "--entitlements" in call and "--display" in call]
        self.assertEqual(len(ent_calls), 1)
        self.assertEqual(ent_calls[0][:5], ("codesign", "--display", "--entitlements", "-", "--xml"))

        # notarytool uses keychain profile instead of passing --password during submit wait,
        # and notarizes + staples both Chaft.app (before DMG creation) and the DMG.
        store_idx = next(
            i for i, call in enumerate(runner.calls) if call[:3] == ("xcrun", "notarytool", "store-credentials")
        )
        submit_indices = [
            i for i, call in enumerate(runner.calls) if call[:3] == ("xcrun", "notarytool", "submit")
        ]
        staple_indices = [
            i for i, call in enumerate(runner.calls) if call[:3] == ("xcrun", "stapler", "staple")
        ]
        self.assertEqual(len(submit_indices), 2)
        self.assertEqual(len(staple_indices), 2)
        app_submit_idx, dmg_submit_idx = submit_indices
        app_staple_idx, dmg_staple_idx = staple_indices
        self.assertLess(store_idx, app_submit_idx)
        self.assertLess(app_submit_idx, app_staple_idx)
        for submit_idx in submit_indices:
            submit_call = runner.calls[submit_idx]
            self.assertIn("--keychain-profile", submit_call)
            self.assertIn("chaft-notary", submit_call)
            self.assertIn("--keychain", submit_call)
            self.assertNotIn("--password", submit_call)
            self.assertNotIn(self.env["CHAFT_APPLE_NOTARY_PASSWORD"], submit_call)
        self.assertTrue(runner.calls[app_submit_idx][3].endswith("Chaft-app-notary.zip"))
        self.assertTrue(runner.calls[app_staple_idx][-1].endswith("Chaft.app"))
        self.assertTrue(runner.calls[dmg_staple_idx][-1].endswith(".dmg"))

        # The installer must receive the staged, signed, and stapled app.
        sign_calls = [call for call in runner.calls if call[0] == "codesign" and "--sign" in call]
        signed_targets = [Path(call[-1]).name for call in sign_calls]
        self.assertIn("libchaft_ffi.dylib", signed_targets)
        self.assertIn("libqcocoa.dylib", signed_targets)
        self.assertIn("QtCore.framework", signed_targets)
        self.assertIn("Helper.xpc", signed_targets)
        self.assertLess(signed_targets.index("libchaft_ffi.dylib"), signed_targets.index("Chaft.app"))
        self.assertLess(signed_targets.index("QtCore.framework"), signed_targets.index("Chaft.app"))
        self.assertLess(signed_targets.index("Helper.xpc"), signed_targets.index("Chaft.app"))
        builder_calls = [call for call in runner.calls if call[:3] == INSTALLER_COMMAND]
        self.assertEqual(len(builder_calls), 1)
        builder_call = builder_calls[0]
        builder_index = runner.calls.index(builder_call)
        app_sign_call = sign_calls[signed_targets.index("Chaft.app")]
        dmg_sign_call = sign_calls[signed_targets.index(dmg_path.name)]
        self.assertEqual(
            builder_call,
            (*INSTALLER_COMMAND, extract_ditto_calls[0][-1], dmg_path.stem, dmg_sign_call[-1]),
        )
        self.assertEqual(app_sign_call[-1], extract_ditto_calls[0][-1])
        self.assertLess(runner.calls.index(app_sign_call), runner.calls.index(ent_calls[0]))
        self.assertLess(runner.calls.index(ent_calls[0]), store_idx)
        self.assertLess(app_staple_idx, builder_index)
        self.assertLess(builder_index, runner.calls.index(dmg_sign_call))
        self.assertLess(runner.calls.index(dmg_sign_call), dmg_submit_idx)
        self.assertLess(dmg_submit_idx, dmg_staple_idx)

        # Keychain cleanup always runs.
        self.assertTrue(any(call[:2] == ("security", "delete-keychain") for call in runner.calls))

    def test_verify_signed_app_metadata_parses_xml_entitlements_strictly(self) -> None:
        pkg_dir, _ = write_sample_package_dir(self.root, "macos-arm64")
        # False forbidden entitlement is allowed when allow-jit is True.
        runner_ok = FakeRunner(
            self.make_happy_handler(
                entitlements_dict={
                    "com.apple.security.cs.allow-jit": True,
                    "com.apple.security.get-task-allow": False,
                }
            )
        )
        with mock.patch.dict(os.environ, self.env, clear=False):
            sign_macos.sign_and_notarize(
                package_dir=pkg_dir,
                target_name="macos-arm64",
                entitlements_path=self.entitlements,
                runner=runner_ok,
                temp_parent=str(self.root),
            )

        # Missing allow-jit is rejected.
        (self.root / "pkg2-wrap").mkdir()
        pkg_dir2, _ = write_sample_package_dir(self.root / "pkg2-wrap", "macos-arm64")
        runner_no_jit = FakeRunner(self.make_happy_handler(entitlements_dict={}))
        with mock.patch.dict(os.environ, self.env, clear=False):
            with self.assertRaisesRegex(sign_macos.MacSigningError, "allow-jit"):
                sign_macos.sign_and_notarize(
                    package_dir=pkg_dir2,
                    target_name="macos-arm64",
                    entitlements_path=self.entitlements,
                    runner=runner_no_jit,
                    temp_parent=str(self.root),
                )

        # Truthy forbidden entitlement is rejected.
        (self.root / "pkg3-wrap").mkdir()
        pkg_dir3, _ = write_sample_package_dir(self.root / "pkg3-wrap", "macos-arm64")
        runner_bad = FakeRunner(
            self.make_happy_handler(
                entitlements_dict={
                    "com.apple.security.cs.allow-jit": True,
                    "com.apple.security.cs.disable-library-validation": True,
                }
            )
        )
        with mock.patch.dict(os.environ, self.env, clear=False):
            with self.assertRaisesRegex(sign_macos.MacSigningError, "disable-library-validation"):
                sign_macos.sign_and_notarize(
                    package_dir=pkg_dir3,
                    target_name="macos-arm64",
                    entitlements_path=self.entitlements,
                    runner=runner_bad,
                    temp_parent=str(self.root),
                )

    def test_cleans_up_staged_target_if_replace_fails(self) -> None:
        pkg_dir, dmg_path = write_sample_package_dir(self.root, "macos-arm64")
        runner = FakeRunner(self.make_happy_handler())
        with mock.patch.dict(os.environ, self.env, clear=False):
            with mock.patch.object(os, "replace", side_effect=OSError("disk full")):
                with self.assertRaises(OSError):
                    sign_macos.sign_and_notarize(
                        package_dir=pkg_dir,
                        target_name="macos-arm64",
                        entitlements_path=self.entitlements,
                        runner=runner,
                        temp_parent=str(self.root),
                    )
        self.assertFalse((pkg_dir / f".{dmg_path.name}.signed.tmp").exists())

    def test_rejects_notarization_rejection_and_preserves_original_dmg(self) -> None:
        pkg_dir, dmg_path = write_sample_package_dir(self.root, "macos-arm64")
        original = dmg_path.read_bytes()
        runner = FakeRunner(self.make_happy_handler(notary_status="Invalid"))
        with mock.patch.dict(os.environ, self.env, clear=False):
            with self.assertRaisesRegex(sign_macos.MacSigningError, "did not accept"):
                sign_macos.sign_and_notarize(
                    package_dir=pkg_dir,
                    target_name="macos-arm64",
                    entitlements_path=self.entitlements,
                    runner=runner,
                    temp_parent=str(self.root),
                )
        self.assertEqual(dmg_path.read_bytes(), original)
        self.assertTrue(any(call[:2] == ("security", "delete-keychain") for call in runner.calls))

    def test_installer_failure_stops_before_dmg_notarization_and_preserves_inputs(self) -> None:
        pkg_dir, dmg_path = write_sample_package_dir(self.root)
        original_files = {file.name: file.read_bytes() for file in pkg_dir.iterdir()}
        happy = self.make_happy_handler()

        def fail_installer(call: tuple[str, ...]):
            if call[:3] == INSTALLER_COMMAND:
                Path(call[-1]).write_bytes(b"partial installer")
                return sign_macos.CommandResult(1, stderr="cannot open installer artwork")
            return happy(call)

        runner = FakeRunner(fail_installer)
        with mock.patch.dict(os.environ, self.env, clear=False):
            with self.assertRaisesRegex(sign_macos.MacSigningError, "cannot open installer artwork"):
                sign_macos.sign_and_notarize(
                    package_dir=pkg_dir,
                    target_name="macos-arm64",
                    entitlements_path=self.entitlements,
                    runner=runner,
                    temp_parent=str(self.root),
                )

        self.assertEqual({file.name: file.read_bytes() for file in pkg_dir.iterdir()}, original_files)
        self.assertFalse(any(call[:2] == ("hdiutil", "create") for call in runner.calls))
        notary_submits = [call for call in runner.calls if call[:3] == ("xcrun", "notarytool", "submit")]
        self.assertEqual(len(notary_submits), 1)
        self.assertTrue(notary_submits[0][3].endswith(".zip"))
        stapler_calls = [call for call in runner.calls if call[:2] == ("xcrun", "stapler")]
        self.assertTrue(all(Path(call[-1]).name == "Chaft.app" for call in stapler_calls))
        self.assertFalse(any(
            call[0] == "codesign" and "--sign" in call and Path(call[-1]).name == dmg_path.name
            for call in runner.calls
        ))
        self.assertTrue(any(call[:2] == ("security", "delete-keychain") for call in runner.calls))

    def test_rejects_forbidden_entitlements(self) -> None:
        bad = self.root / "bad.entitlements"
        bad.write_bytes(
            plistlib.dumps(
                {
                    "com.apple.security.cs.allow-jit": True,
                    "com.apple.security.get-task-allow": True,
                }
            )
        )
        with self.assertRaisesRegex(sign_macos.MacSigningError, "get-task-allow"):
            sign_macos.validate_entitlements(bad)

    def test_redacts_secret_failures(self) -> None:
        pkg_dir, _ = write_sample_package_dir(self.root, "macos-arm64")

        def fail_import(call):
            if call[:2] == ("security", "import"):
                return sign_macos.CommandResult(1, stderr="p12-secret-password leaked")
            return self.make_happy_handler()(call)

        runner = FakeRunner(fail_import)
        with mock.patch.dict(os.environ, self.env, clear=False):
            with self.assertRaises(sign_macos.MacSigningError) as ctx:
                sign_macos.sign_and_notarize(
                    package_dir=pkg_dir,
                    target_name="macos-arm64",
                    entitlements_path=self.entitlements,
                    runner=runner,
                    temp_parent=str(self.root),
                )
        self.assertNotIn("p12-secret-password", str(ctx.exception))

    def test_nested_bundles_under_contents_macos_signed_inside_out(self) -> None:
        app = self.root / "Chaft.app"
        (app / "Contents" / "MacOS").mkdir(parents=True)
        (app / "Contents" / "MacOS" / "Chaft").write_bytes(MACH_O_ARM64)
        direct_helper = app / "Contents" / "MacOS" / "chaft-helper"
        direct_helper.write_bytes(MACH_O_ARM64)

        nested_app = app / "Contents" / "MacOS" / "Helper.app"
        nested_app_bin = nested_app / "Contents" / "MacOS" / "HelperApp"
        nested_app_bin.parent.mkdir(parents=True)
        nested_app_bin.write_bytes(MACH_O_ARM64)

        nested_xpc = app / "Contents" / "MacOS" / "Worker.xpc"
        nested_xpc_bin = nested_xpc / "Contents" / "MacOS" / "Worker"
        nested_xpc_bin.parent.mkdir(parents=True)
        nested_xpc_bin.write_bytes(MACH_O_ARM64)

        nested_machos, nested_bundles, helper_executables = (
            sign_macos.collect_inside_out_sign_targets(app)
        )
        self.assertIn(nested_app_bin, nested_machos)
        self.assertIn(nested_xpc_bin, nested_machos)
        self.assertNotIn(nested_app_bin, helper_executables)
        self.assertNotIn(nested_xpc_bin, helper_executables)
        self.assertEqual(helper_executables, [direct_helper])
        self.assertIn(nested_app, nested_bundles)
        self.assertIn(nested_xpc, nested_bundles)

        # Verify end-to-end codesign ordering signs inner executables before their
        # enclosing nested bundles, and all nested bundles before Chaft.app.
        pkg_dir, dmg_path = write_sample_package_dir(self.root, "macos-arm64")
        base_handler = self.make_happy_handler()

        def handler_with_nested_macos_bundles(call: tuple[str, ...]):
            result = base_handler(call)
            if call[:2] == ("hdiutil", "attach"):
                mountpoint = Path(call[call.index("-mountpoint") + 1])
                mounted_app = mountpoint / "Chaft.app"
                (mounted_app / "Contents" / "MacOS" / "chaft-helper").write_bytes(MACH_O_ARM64)
                inner_app_bin = (
                    mounted_app
                    / "Contents"
                    / "MacOS"
                    / "Helper.app"
                    / "Contents"
                    / "MacOS"
                    / "HelperApp"
                )
                inner_app_bin.parent.mkdir(parents=True)
                inner_app_bin.write_bytes(MACH_O_ARM64)
                inner_xpc_bin = (
                    mounted_app
                    / "Contents"
                    / "MacOS"
                    / "Worker.xpc"
                    / "Contents"
                    / "MacOS"
                    / "Worker"
                )
                inner_xpc_bin.parent.mkdir(parents=True)
                inner_xpc_bin.write_bytes(MACH_O_ARM64)
            return result

        runner = FakeRunner(handler_with_nested_macos_bundles)
        with mock.patch.dict(os.environ, self.env, clear=False):
            sign_macos.sign_and_notarize(
                package_dir=pkg_dir,
                target_name="macos-arm64",
                entitlements_path=self.entitlements,
                expected_team_id=TEAM_ID,
                runner=runner,
                temp_parent=str(self.root),
            )

        sign_calls = [call for call in runner.calls if call[0] == "codesign" and "--sign" in call]
        signed_names = [Path(call[-1]).name for call in sign_calls]
        self.assertEqual(signed_names.count("HelperApp"), 1)
        self.assertEqual(signed_names.count("Worker"), 1)
        self.assertLess(signed_names.index("HelperApp"), signed_names.index("Helper.app"))
        self.assertLess(signed_names.index("Worker"), signed_names.index("Worker.xpc"))
        self.assertLess(signed_names.index("Helper.app"), signed_names.index("chaft-helper"))
        self.assertLess(signed_names.index("Worker.xpc"), signed_names.index("chaft-helper"))
        self.assertLess(signed_names.index("chaft-helper"), signed_names.index("Chaft.app"))
        self.assertLess(signed_names.index("Chaft.app"), signed_names.index(dmg_path.name))

    def test_installer_builder_retries_resource_busy_and_cleans_partial_output(
        self,
    ) -> None:
        app_path = self.root / "Chaft.app"
        app_path.mkdir()
        out_dmg = self.root / "Chaft-0.1.0-canary.5-macOS-x86_64.dmg"
        attempts = 0
        sleeps: list[float] = []

        def handler(_call: tuple[str, ...]):
            nonlocal attempts
            attempts += 1
            self.assertFalse(out_dmg.exists())
            if attempts < 3:
                out_dmg.write_bytes(b"partial")
                return sign_macos.CommandResult(
                    1, stderr="hdiutil: create failed - Resource busy\n"
                )
            out_dmg.write_bytes(b"final branded installer")
            return sign_macos.CommandResult(0)

        runner = FakeRunner(handler)
        sign_macos.build_installer_dmg(
            runner,
            app_path=app_path,
            volname=out_dmg.stem,
            output_dmg=out_dmg,
            sleep_fn=sleeps.append,
        )
        expected = (*INSTALLER_COMMAND, str(app_path), out_dmg.stem, str(out_dmg))
        self.assertEqual(runner.calls, [expected] * 3)
        self.assertEqual(sleeps, [3.0, 6.0])
        self.assertEqual(out_dmg.read_bytes(), b"final branded installer")

    def test_installer_builder_fails_immediately_on_non_transient_error(self) -> None:
        app_path = self.root / "Chaft.app"
        app_path.mkdir()
        out_dmg = self.root / "Chaft-0.1.0-canary.5-macOS-x86_64.dmg"
        sleeps: list[float] = []
        runner = FakeRunner(
            lambda _call: sign_macos.CommandResult(
                1, stderr="hdiutil: create failed - No space left on device\n"
            )
        )
        with self.assertRaisesRegex(sign_macos.MacSigningError, "No space left on device"):
            sign_macos.build_installer_dmg(
                runner,
                app_path=app_path,
                volname=out_dmg.stem,
                output_dmg=out_dmg,
                sleep_fn=sleeps.append,
            )
        self.assertEqual(len(runner.calls), 1)
        self.assertEqual(sleeps, [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
