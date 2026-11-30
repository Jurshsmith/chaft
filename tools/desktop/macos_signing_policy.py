"""Shared policy for optional Apple Developer ID-signed and notarized macOS canaries."""

from __future__ import annotations

from typing import Mapping

import unsigned_canary_policy as canary

MACOS_TARGETS = ("macos-x86_64", "macos-arm64")
WARNING = (
    "Canary. Do not use Chaft canary builds for sensitive or production communication."
)
SMOKE_FIELDS = ("repository", "release", "asset", "runner", "smoke")


def is_notarized_macos(receipt: Mapping[str, object]) -> bool:
    return (
        receipt.get("target") in MACOS_TARGETS
        and receipt.get("platform") == "macos"
        and receipt.get("schemaVersion") == "chaft.desktop.platform-verification.v2"
        and receipt.get("verificationType") == "apple-notarization"
    )


def validate_canary_receipt(receipt: Mapping[str, object], **expected) -> None:
    """Validate release/download smoke binding; native Apple verification is separate."""

    if not is_notarized_macos(receipt):
        canary.validate_receipt_document(receipt, **expected)
        return
    if (
        receipt.get("status") != "verified"
        or receipt.get("signingStatus") != "notarized"
        or receipt.get("productionEligible") is not False
        or receipt.get("warning") != WARNING
    ):
        canary.fail(
            "notarized macOS canary must retain verified signing and canary eligibility"
        )
    # Reuse the established smoke/download identity validator without publishing
    # unsigned-signature claims in the notarized native receipt.
    smoke = {
        "schemaVersion": canary.SCHEMA_VERSION,
        "verificationType": canary.VERIFICATION_TYPE,
        "status": canary.STATUS,
        "signingStatus": canary.SIGNING_STATUS,
        "signatureVerification": canary.SIGNATURE_VERIFICATION["macos"],
        "signatureAndNotarization": canary.SIGNATURE_AND_NOTARIZATION["macos"],
        "productionEligible": False,
        "warning": canary.WARNING,
        "receiptGenerator": {
            "name": "Chaft unsigned-canary receipt generator",
            "version": "1",
        },
        **{
            key: receipt.get(key)
            for key in (
                "target",
                "platform",
                "version",
                "tag",
                "commit",
                "architecture",
                "verifiedAt",
                *SMOKE_FIELDS,
            )
        },
    }
    canary.validate_receipt_document(smoke, **expected)


def bind_smoke(native: dict, smoke: dict) -> dict:
    target = smoke.get("target")
    if target not in MACOS_TARGETS:
        canary.fail("macOS notarization requires a macOS canary target")
    canary.validate_receipt_document(smoke, expected_target=target)
    if not is_notarized_macos(native):
        canary.fail(
            "macOS signing requires a native macOS apple-notarization receipt"
        )
    for key in ("target", "platform", "version", "tag", "commit", "architecture"):
        if native.get(key) != smoke.get(key):
            canary.fail(
                f"notarized macOS receipt {key} differs from smoke evidence"
            )
    artifacts = native.get("artifacts", [])
    asset = smoke["asset"]
    if (
        not isinstance(artifacts, list)
        or len(artifacts) != 1
        or any(
            artifacts[0].get(key) != asset.get(asset_key)
            for key, asset_key in (("filename", "filename"), ("sha256", "sha256"))
        )
    ):
        canary.fail(
            "notarized macOS receipt does not bind the smoked package bytes"
        )
    bound = {
        **native,
        **{key: smoke[key] for key in SMOKE_FIELDS},
        "signingStatus": "notarized",
        "productionEligible": False,
        "warning": WARNING,
    }
    validate_canary_receipt(bound)
    return bound
