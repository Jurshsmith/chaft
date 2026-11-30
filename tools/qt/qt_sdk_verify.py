"""Provenance generation, verification, and activation helpers for Chaft's Qt SDK."""

from __future__ import annotations

from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform as host_platform
import subprocess
import tempfile
from typing import Any


def command_version(command: list[str]) -> str:
    result = subprocess.run(
        command,
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    return result.stdout.strip().splitlines()[0] if result.stdout.strip() else ""


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def validate_toolchain_contract(
    sdk: Any,
    contract: dict[str, Any],
    manifest: dict[str, Any],
    target_name: str,
) -> None:
    specification = sdk.target_specification(manifest, target_name)
    platform_name = specification["platform"]
    if not isinstance(contract, dict):
        sdk.fail("Qt SDK toolchain contract root must be an object")
    sdk.require_exact_keys(
        contract,
        {"schemaVersion", "target", "platform", "runner", "tools"},
        "Qt SDK toolchain contract",
    )
    if (
        type(contract["schemaVersion"]) is not int
        or contract["schemaVersion"] != sdk.TOOLCHAIN_CONTRACT_SCHEMA
    ):
        sdk.fail(
            "Qt SDK toolchain contract schemaVersion must be "
            f"{sdk.TOOLCHAIN_CONTRACT_SCHEMA}"
        )
    if contract["platform"] != platform_name:
        sdk.fail(
            "Qt SDK toolchain contract platform mismatch: "
            f"expected {platform_name!r}, got {contract['platform']!r}"
        )
    if contract["target"] != target_name:
        sdk.fail(
            "Qt SDK toolchain contract target mismatch: "
            f"expected {target_name!r}, got {contract['target']!r}"
        )
    runner = contract["runner"]
    if not isinstance(runner, dict):
        sdk.fail("Qt SDK toolchain contract runner must be an object")
    sdk.require_exact_keys(
        runner,
        {"os", "architecture", "imageOS", "imageVersion"},
        "Qt SDK toolchain runner contract",
    )
    expected_runner_os = {
        "linux": "Linux",
        "macos": "macOS",
        "windows": "Windows",
    }[platform_name]
    if runner["os"] != expected_runner_os:
        sdk.fail(
            "Qt SDK toolchain contract runner OS mismatch: "
            f"expected {expected_runner_os!r}, got {runner['os']!r}"
        )
    for field in ("architecture", "imageOS", "imageVersion"):
        if not isinstance(runner[field], str) or not runner[field].strip():
            sdk.fail(f"Qt SDK toolchain runner {field} must be non-empty")
    runner_architecture = sdk.normalize_architecture(runner["architecture"])
    if runner_architecture != specification["architecture"]:
        sdk.fail(
            "Qt SDK toolchain contract runner architecture mismatch: "
            f"expected {specification['architecture']!r}, "
            f"got {runner_architecture!r}"
        )

    tools = contract["tools"]
    if not isinstance(tools, dict):
        sdk.fail("Qt SDK toolchain contract tools must be an object")
    sdk.require_exact_keys(
        tools,
        {"cmake", "ninja", "compiler", "python"},
        "Qt SDK toolchain tools contract",
    )
    for field, value in tools.items():
        if (
            not isinstance(value, str)
            or not value.strip()
            or "\n" in value
            or "\r" in value
        ):
            sdk.fail(f"Qt SDK toolchain {field} version must be one non-empty line")


def toolchain_fingerprint(
    sdk: Any,
    contract: dict[str, Any],
    manifest: dict[str, Any],
    target_name: str,
) -> str:
    sdk.validate_toolchain_contract(contract, manifest, target_name)
    return sdk.sha256_bytes(sdk.canonical_json(contract))


def load_toolchain_contract(
    sdk: Any,
    path: Path,
    manifest: dict[str, Any],
    target_name: str,
) -> dict[str, Any]:
    try:
        contract = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        sdk.fail(f"Qt SDK toolchain contract not found: {path}")
    except json.JSONDecodeError as error:
        sdk.fail(f"Qt SDK toolchain contract is invalid JSON: {error}")
    sdk.validate_toolchain_contract(contract, manifest, target_name)
    return contract


def capture_toolchain_contract(
    sdk: Any,
    manifest: dict[str, Any],
    target_name: str,
) -> dict[str, Any]:
    specification = sdk.target_specification(manifest, target_name)
    platform_name = specification["platform"]
    sdk.validate_build_host(manifest, target_name)
    compiler_command = {
        "linux": ["gcc", "--version"],
        "macos": ["clang", "--version"],
        "windows": ["cl.exe"],
    }[platform_name]
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"
    image_os = os.environ.get("ImageOS")
    image_version = os.environ.get("ImageVersion")
    if github_actions and (not image_os or not image_version):
        sdk.fail(
            "GitHub-hosted Qt builds require ImageOS and ImageVersion in the "
            "runner contract"
        )
    runner_os = {
        "linux": "Linux",
        "macos": "macOS",
        "windows": "Windows",
    }[platform_name]
    contract = {
        "schemaVersion": sdk.TOOLCHAIN_CONTRACT_SCHEMA,
        "target": target_name,
        "platform": platform_name,
        "runner": {
            "os": os.environ.get("RUNNER_OS") or runner_os,
            "architecture": sdk.normalize_architecture(
                os.environ.get("RUNNER_ARCH") or sdk.normalized_machine()
            ),
            "imageOS": image_os or host_platform.system(),
            "imageVersion": image_version or host_platform.release(),
        },
        "tools": {
            "cmake": sdk.command_version(["cmake", "--version"]),
            "ninja": sdk.command_version(["ninja", "--version"]),
            "compiler": sdk.command_version(compiler_command),
            "python": host_platform.python_version(),
        },
    }
    sdk.validate_toolchain_contract(contract, manifest, target_name)
    return contract


def write_toolchain_contract(
    contract: dict[str, Any], path: Path | None
) -> None:
    rendered = json.dumps(contract, indent=2, sort_keys=True) + "\n"
    if path is None:
        print(rendered, end="")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(rendered, encoding="utf-8")


def write_provenance(
    sdk: Any,
    manifest: dict[str, Any],
    target_name: str,
    prefix: Path,
    materials: list[dict[str, str]],
    commands: list[list[str]],
    toolchain_contract: dict[str, Any],
) -> Path:
    specification = sdk.target_specification(manifest, target_name)
    platform_name = specification["platform"]
    fingerprint = sdk.toolchain_fingerprint(
        toolchain_contract, manifest, target_name
    )
    provenance = {
        "schemaVersion": 2,
        "identity": sdk.sdk_identity(manifest, target_name, fingerprint),
        "manifestSha256": sdk.manifest_digest(manifest),
        "contractSha256": sdk.contract_digest(manifest),
        "qtVersion": manifest["qtVersion"],
        "sdkRevision": manifest["sdkRevision"],
        "target": target_name,
        "platform": platform_name,
        "architecture": specification["architecture"],
        "targetSpecification": specification,
        "buildConfiguration": manifest["build"],
        "generatedAt": sdk.utc_now(),
        "host": {
            "system": host_platform.system(),
            "release": host_platform.release(),
            "machine": host_platform.machine(),
        },
        "toolchainFingerprint": fingerprint,
        "toolchainContract": toolchain_contract,
        "sourceMaterials": materials,
        "recipeMaterials": sdk.recipe_materials(),
        "commands": commands,
        "verification": {"completed": False, "completedAt": None},
    }
    path = prefix / sdk.PROVENANCE_NAME
    path.write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return path


def validate_provenance_object(
    sdk: Any,
    provenance: dict[str, Any],
    manifest: dict[str, Any],
    target_name: str,
    *,
    recipe_root: Path | None = None,
    expected_toolchain_fingerprint: str | None = None,
    allow_incomplete: bool = False,
) -> dict[str, Any]:
    specification = sdk.target_specification(manifest, target_name)
    platform_name = specification["platform"]
    if not isinstance(provenance, dict):
        sdk.fail("Qt SDK provenance root must be an object")
    sdk.require_exact_keys(
        provenance,
        {
            "schemaVersion",
            "identity",
            "manifestSha256",
            "contractSha256",
            "qtVersion",
            "sdkRevision",
            "target",
            "platform",
            "architecture",
            "targetSpecification",
            "buildConfiguration",
            "generatedAt",
            "host",
            "toolchainFingerprint",
            "toolchainContract",
            "sourceMaterials",
            "recipeMaterials",
            "commands",
            "verification",
        },
        "Qt SDK provenance",
    )
    if type(provenance["schemaVersion"]) is not int or provenance["schemaVersion"] != 2:
        sdk.fail("Qt SDK provenance schemaVersion must be 2")
    if not sdk.json_exact_equal(
        provenance["targetSpecification"],
        specification,
    ):
        sdk.fail("Qt SDK provenance targetSpecification mismatch")
    if not sdk.json_exact_equal(
        provenance["buildConfiguration"], manifest["build"]
    ):
        sdk.fail("Qt SDK provenance buildConfiguration mismatch")
    if (
        not isinstance(provenance["generatedAt"], str)
        or not provenance["generatedAt"]
    ):
        sdk.fail("Qt SDK provenance generatedAt is missing")
    host = provenance["host"]
    if (
        not isinstance(host, dict)
        or set(host) != {"system", "release", "machine"}
        or not all(isinstance(value, str) and value for value in host.values())
    ):
        sdk.fail("Qt SDK provenance host is missing or malformed")
    commands = provenance["commands"]
    if not isinstance(commands, list) or not all(
        isinstance(command, list)
        and command
        and all(isinstance(argument, str) and argument for argument in command)
        for command in commands
    ):
        sdk.fail("Qt SDK provenance commands are malformed")
    toolchain_contract = provenance.get("toolchainContract")
    if not isinstance(toolchain_contract, dict):
        sdk.fail("Qt SDK provenance toolchainContract is missing or malformed")
    fingerprint = sdk.toolchain_fingerprint(
        toolchain_contract, manifest, target_name
    )
    if provenance.get("toolchainFingerprint") != fingerprint:
        sdk.fail(
            "Qt SDK provenance toolchainFingerprint does not match the "
            "canonical toolchain contract"
        )
    if expected_toolchain_fingerprint is not None:
        expected_fingerprint = sdk.validate_toolchain_fingerprint(
            expected_toolchain_fingerprint
        )
        if fingerprint != expected_fingerprint:
            sdk.fail(
                "Qt SDK provenance toolchainFingerprint mismatch: "
                f"expected {expected_fingerprint!r}, got {fingerprint!r}"
            )
    expected = {
        "identity": sdk.sdk_identity(
            manifest,
            target_name,
            fingerprint,
            recipe_root=recipe_root,
        ),
        "manifestSha256": sdk.manifest_digest(
            manifest, recipe_root=recipe_root
        ),
        "contractSha256": sdk.contract_digest(
            manifest, recipe_root=recipe_root
        ),
        "qtVersion": manifest["qtVersion"],
        "sdkRevision": manifest["sdkRevision"],
        "target": target_name,
        "platform": platform_name,
        "architecture": specification["architecture"],
    }
    for field, value in expected.items():
        if not sdk.json_exact_equal(provenance.get(field), value):
            sdk.fail(
                f"Qt SDK provenance {field} mismatch: "
                f"expected {value!r}, got {provenance.get(field)!r}"
            )
    expected_materials = sdk.expected_source_materials(manifest, target_name)
    if not sdk.json_exact_equal(
        provenance.get("sourceMaterials"), expected_materials
    ):
        sdk.fail(
            "Qt SDK provenance sourceMaterials mismatch: expected the exact "
            "platform-selected archives and ordered security patches"
        )
    if not sdk.json_exact_equal(
        provenance.get("recipeMaterials"), sdk.recipe_materials(recipe_root)
    ):
        sdk.fail(
            "Qt SDK provenance recipeMaterials mismatch: expected the exact "
            "build driver and verification probes"
        )
    verification = provenance.get("verification")
    if not isinstance(verification, dict) or set(verification) != {
        "completed",
        "completedAt",
    }:
        sdk.fail("Qt SDK provenance verification marker is missing or malformed")
    if allow_incomplete:
        is_provisional = (
            verification["completed"] is False
            and verification["completedAt"] is None
        )
        is_completed = (
            verification["completed"] is True
            and isinstance(verification["completedAt"], str)
            and bool(verification["completedAt"])
        )
        if not (is_provisional or is_completed):
            sdk.fail("Qt SDK provisional verification marker is malformed")
    elif (
        verification.get("completed") is not True
        or not isinstance(verification.get("completedAt"), str)
        or not verification["completedAt"]
    ):
        sdk.fail("Qt SDK provenance does not record completed verification")
    return provenance


def load_and_validate_provenance(
    sdk: Any,
    path: Path,
    manifest: dict[str, Any],
    target_name: str,
    *,
    recipe_root: Path | None = None,
    expected_toolchain_fingerprint: str | None = None,
    allow_incomplete: bool = False,
) -> dict[str, Any]:
    try:
        provenance = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        sdk.fail(f"Qt SDK provenance not found: {path}")
    except json.JSONDecodeError as error:
        sdk.fail(f"Qt SDK provenance is invalid JSON: {error}")
    return sdk.validate_provenance_object(
        provenance,
        manifest,
        target_name,
        recipe_root=recipe_root,
        expected_toolchain_fingerprint=expected_toolchain_fingerprint,
        allow_incomplete=allow_incomplete,
    )


def prefix_tool(sdk: Any, prefix: Path, *names: str) -> Path:
    for name in names:
        candidate = prefix / "bin" / name
        if candidate.is_file():
            return candidate
    sdk.fail(f"Qt SDK tool not found under {prefix / 'bin'}: {', '.join(names)}")
    raise AssertionError("fail always raises")


def verify_sdk(
    sdk: Any,
    manifest: dict[str, Any],
    target_name: str,
    prefix: Path,
    provenance_path: Path | None = None,
    *,
    expected_toolchain_fingerprint: str | None = None,
    allow_incomplete_provenance: bool = False,
) -> None:
    specification = sdk.target_specification(manifest, target_name)
    platform_name = specification["platform"]
    sdk.validate_build_host(manifest, target_name)
    if not prefix.is_dir():
        sdk.fail(f"Qt SDK prefix not found: {prefix}")
    provenance_path = provenance_path or prefix / sdk.PROVENANCE_NAME
    sdk.load_and_validate_provenance(
        provenance_path,
        manifest,
        target_name,
        expected_toolchain_fingerprint=expected_toolchain_fingerprint,
        allow_incomplete=allow_incomplete_provenance,
    )

    executable_suffix = ".exe" if platform_name == "windows" else ""
    qtpaths = sdk.prefix_tool(
        prefix, f"qtpaths6{executable_suffix}", f"qtpaths{executable_suffix}"
    )
    version = subprocess.run(
        [str(qtpaths), "--qt-version"],
        check=True,
        text=True,
        stdout=subprocess.PIPE,
    ).stdout.strip()
    if version != manifest["qtVersion"]:
        sdk.fail(
            f"Qt SDK version mismatch: expected {manifest['qtVersion']}, got {version}"
        )
    platform_plugin_dir = prefix / "plugins" / "platforms"
    missing_plugins = [
        name
        for name in specification["requiredPlatformPlugins"]
        if not (platform_plugin_dir / name).is_file()
    ]
    if missing_plugins:
        sdk.fail(
            "Qt SDK is missing required platform plugin(s): "
            + ", ".join(missing_plugins)
        )

    environment = os.environ.copy()
    environment["QTDIR"] = str(prefix)
    environment["CMAKE_PREFIX_PATH"] = str(prefix)
    environment["QT_PLUGIN_PATH"] = str(prefix / "plugins")
    environment["QML2_IMPORT_PATH"] = str(prefix / "qml")
    environment["QT_QPA_PLATFORM"] = "offscreen"
    with tempfile.TemporaryDirectory(prefix="chaft-qt-sdk-probe-") as temporary:
        build_dir = Path(temporary) / "build"
        configure = [
            "cmake",
            "-S",
            str(sdk.PROBE_DIR),
            "-B",
            str(build_dir),
            "-G",
            manifest["build"]["generator"],
            f"-DCMAKE_BUILD_TYPE={manifest['build']['buildType']}",
            f"-DCMAKE_PREFIX_PATH={prefix}",
        ]
        configure.extend(specification["cmakeArguments"])
        sdk.run(configure, env=environment)
        sdk.run(
            [
                "cmake",
                "--build",
                str(build_dir),
                "--parallel",
                str(manifest["build"]["parallel"]),
            ],
            env=environment,
        )

        qmltestrunner = sdk.prefix_tool(
            prefix, f"qmltestrunner{executable_suffix}"
        )
        sdk.run(
            [
                str(qmltestrunner),
                "-input",
                str(sdk.PROBE_DIR / "tst_QtSdk.qml"),
                "-import",
                str(prefix / "qml"),
            ],
            cwd=sdk.PROBE_DIR,
            env=environment,
        )


def complete_provenance(sdk: Any, path: Path) -> None:
    provenance = json.loads(path.read_text(encoding="utf-8"))
    provenance["verification"] = {
        "completed": True,
        "completedAt": sdk.utc_now(),
    }
    path.write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def activation_values(
    sdk: Any,
    manifest: dict[str, Any],
    prefix: Path,
) -> dict[str, str]:
    prefix = prefix.resolve()
    if not prefix.is_dir():
        sdk.fail(f"Qt SDK prefix not found: {prefix}")
    provenance_path = prefix / sdk.PROVENANCE_NAME
    try:
        untrusted = json.loads(provenance_path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        sdk.fail(f"Qt SDK provenance not found: {provenance_path}")
    except json.JSONDecodeError as error:
        sdk.fail(f"Qt SDK provenance is invalid JSON: {error}")
    if not isinstance(untrusted, dict):
        sdk.fail("Qt SDK provenance root must be an object")
    target_name = untrusted.get("target")
    if not isinstance(target_name, str) or target_name not in manifest["targets"]:
        sdk.fail("Qt SDK provenance target is missing or unsupported")
    provenance = sdk.validate_provenance_object(
        untrusted, manifest, target_name
    )
    specification = sdk.target_specification(manifest, target_name)
    existing = os.environ.get("CMAKE_PREFIX_PATH")
    cmake_prefix = (
        os.pathsep.join((str(prefix), existing)) if existing else str(prefix)
    )
    return {
        "QTDIR": str(prefix),
        "QT_ROOT_DIR": str(prefix),
        "CMAKE_PREFIX_PATH": cmake_prefix,
        "CHAFT_QT_SDK_BUILD_TYPE": "Release",
        "CHAFT_QT_SDK_TARGET": target_name,
        "CHAFT_QT_SDK_PLATFORM": specification["platform"],
        "CHAFT_QT_SDK_ARCHITECTURE": specification["architecture"],
        "CHAFT_QT_SDK_VERSION": manifest["qtVersion"],
        "CHAFT_QT_SDK_IDENTITY": provenance["identity"],
        "CHAFT_QT_SDK_TOOLCHAIN_FINGERPRINT": provenance[
            "toolchainFingerprint"
        ],
        "CHAFT_QT_SDK_PROVENANCE": str(provenance_path),
    }


def append_github_file(sdk: Any, path: Path, lines: list[str]) -> None:
    for line in lines:
        if "\n" in line or "\r" in line:
            sdk.fail("GitHub environment values must not contain newlines")
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8", newline="\n") as handle:
        for line in lines:
            handle.write(line + "\n")


def activate_sdk(
    sdk: Any,
    manifest: dict[str, Any],
    prefix: Path,
    github_env: Path | None,
    github_path: Path | None,
) -> None:
    values = sdk.activation_values(manifest, prefix)
    environment_lines = [f"{key}={value}" for key, value in values.items()]
    path_line = str(prefix.resolve() / "bin")
    if github_env is not None:
        sdk.append_github_file(github_env, environment_lines)
    if github_path is not None:
        sdk.append_github_file(github_path, [path_line])
    if github_env is None and github_path is None:
        print("\n".join(environment_lines + [f"PATH+={path_line}"]))
