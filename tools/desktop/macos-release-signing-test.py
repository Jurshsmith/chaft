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
    (app / "Contents" / "PlugIns" / "platforms").mkdir(parents=True)
    (app / "Contents" / "MacOS" / "Chaft").write_bytes(MACH_O_ARM64)
    (app / "Contents" / "Frameworks" / "libchaft_ffi.dylib").write_bytes(MACH_O_ARM64)
    (
        app / "Contents" / "Frameworks" / "QtCore.framework" / "Versions" / "A" / "QtCore"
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

    def make_happy_handler(self, *, notary_status: str = "Accepted"):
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
            if call[0] == "ditto":
                shutil.copytree(call[1], call[2], symlinks=True)
                return sign_macos.CommandResult(0)
            if call[:2] == ("hdiutil", "create"):
                out_path = Path(call[-1])
                out_path.write_bytes(b"signed-udzo-dmg-bytes-before-staple")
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
                return sign_macos.CommandResult(
                    0,
                    stdout=(
                        "<plist><dict>"
                        "<key>com.apple.security.cs.allow-jit</key><true/>"
                        "</dict></plist>"
                    ),
                )
            if call[:3] == ("xcrun", "notarytool", "submit"):
                return sign_macos.CommandResult(
                    0,
                    stdout=json.dumps({"id": "sub-1234", "status": notary_status}),
                )
            if call[:3] == ("xcrun", "stapler", "staple"):
                dmg_path = Path(call[-1])
                dmg_path.write_bytes(dmg_path.read_bytes() + b"+stapled-ticket")
                return sign_macos.CommandResult(0)
            return sign_macos.CommandResult(0)

        return handle

    def test_signs_inside_out_notarizes_staples_and_refreshes_metadata(self) -> None:
        pkg_dir, dmg_path = write_sample_package_dir(self.root, "macos-arm64")
        runner = FakeRunner(self.make_happy_handler())
        with mock.patch.dict(os.environ, self.env, clear=False):
            result = sign_macos.sign_and_notarize(
                package_dir=pkg_dir,
                target_name="macos-arm64",
                entitlements_path=self.entitlements,
                expected_team_id=TEAM_ID,
                runner=runner,
                temp_parent=str(self.root),
            )
        self.assertEqual(result, dmg_path.resolve())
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

        # Verify inside-out codesign ordering: nested dylibs/frameworks BEFORE Chaft.app,
        # and Chaft.app BEFORE DMG, and staple BEFORE validate.
        sign_calls = [call for call in runner.calls if call[0] == "codesign" and "--sign" in call]
        signed_targets = [Path(call[-1]).name for call in sign_calls]
        self.assertIn("libchaft_ffi.dylib", signed_targets)
        self.assertIn("libqcocoa.dylib", signed_targets)
        self.assertIn("QtCore.framework", signed_targets)
        self.assertLess(signed_targets.index("libchaft_ffi.dylib"), signed_targets.index("Chaft.app"))
        self.assertLess(signed_targets.index("QtCore.framework"), signed_targets.index("Chaft.app"))
        self.assertLess(signed_targets.index("Chaft.app"), signed_targets.index(dmg_path.name))

        # Keychain cleanup always runs.
        self.assertTrue(any(call[:2] == ("security", "delete-keychain") for call in runner.calls))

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


if __name__ == "__main__":
    unittest.main(verbosity=2)
