#!/usr/bin/env python3
"""Unit tests for tools/ci/guardrails.py."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import guardrails


class GuardrailsTest(unittest.TestCase):
    def test_file_size_ratchet_blocks_growth_and_new_monoliths(self) -> None:
        baseline = {"runtime/src/lib.rs": 15000}
        self.assertEqual(
            guardrails.compare_oversized_against_baseline({"runtime/src/lib.rs": 14900}, baseline),
            [],
        )
        grew = guardrails.compare_oversized_against_baseline({"runtime/src/lib.rs": 15001}, baseline)
        self.assertEqual(len(grew), 1)
        self.assertIn("grew from 15000 to 15001", grew[0])

        new_monolith = guardrails.compare_oversized_against_baseline(
            {"runtime/src/lib.rs": 15000, "runtime/src/new_god.rs": 1600},
            baseline,
        )
        self.assertEqual(len(new_monolith), 1)
        self.assertIn("new file exceeds", new_monolith[0])

    def test_workflow_release_outputs_catches_missing_keys(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "tools/desktop").mkdir(parents=True)
            (root / ".github/workflows").mkdir(parents=True)
            (root / "tools/desktop/release-version.py").write_text(
                '("distribution_version", "distributionVersion"), ("tag", "tag")\n',
                encoding="utf-8",
            )
            (root / ".github/workflows/test.yml").write_text(
                "run: python3 tools/desktop/release-version.py\n"
                "version: ${{ steps.release.outputs.version }}\n",
                encoding="utf-8",
            )
            findings = guardrails.check_workflow_release_outputs(
                [".github/workflows/test.yml"],
                root,
            )
            self.assertEqual(len(findings), 1)
            self.assertIn("steps.release.outputs.version", findings[0])

    def test_rust_production_hygiene_catches_code_after_mid_file_cfg_test_item(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "runtime/src/sample.rs"
            src.parent.mkdir(parents=True)
            src.write_text(
                "#[cfg(test)]\n"
                "fn helper() {\n"
                '    let _brace = "{";\n'
                "    todo!();\n"
                "}\n"
                "\n"
                "pub fn prod_after_helper() {\n"
                "    todo!();\n"
                "}\n"
                "\n"
                "#[cfg(test)]\n"
                "mod tests;\n"
                "\n"
                "pub fn prod_after_mod_decl() {\n"
                "    unsafe {\n"
                "        let _x = 1;\n"
                "    }\n"
                "}\n",
                encoding="utf-8",
            )
            findings = guardrails.check_rust_production_hygiene(
                ["runtime/src/sample.rs"],
                root,
            )
            self.assertEqual(len(findings), 2, findings)
            self.assertIn("runtime/src/sample.rs:8", findings[0])
            self.assertIn("rust-panic-hygiene", findings[0])
            self.assertIn("runtime/src/sample.rs:15", findings[1])
            self.assertIn("rust-unsafe-boundary", findings[1])

    def test_rust_production_hygiene_handles_nested_block_comments_and_multiline_strings(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "runtime/src/lexer_edge_cases.rs"
            src.parent.mkdir(parents=True)
            src.write_text(
                "/* outer comment\n"
                "   /* inner comment\n"
                "      todo!();\n"
                "   */\n"
                "   still inside outer comment: todo!();\n"
                "*/\n"
                "pub fn raw_and_normal_strings() -> &'static str {\n"
                '    let _raw = r#"/* not a comment\n'
                '        todo!() and "embedded quotes"\n'
                '    "#;\n'
                '    let _raw_double = r##"/* still not a comment "#\n'
                "        unimplemented!()\n"
                '    "##;\n'
                '    let _normal = "/* multi-line normal string\n'
                '        \\"dbg!(x)\\"\n'
                '    ";\n'
                "    /* /* nested inline */ */ todo!();\n"
                "}\n",
                encoding="utf-8",
            )
            findings = guardrails.check_rust_production_hygiene(
                ["runtime/src/lexer_edge_cases.rs"],
                root,
            )
            self.assertEqual(len(findings), 1, findings)
            self.assertIn("runtime/src/lexer_edge_cases.rs:17", findings[0])
            self.assertIn("rust-panic-hygiene", findings[0])

    def test_run_checks_reads_ffi_exports_from_custom_root(self) -> None:
        import json
        import shutil
        import subprocess

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            (root / "tools/ci").mkdir(parents=True)
            shutil.copy2(
                guardrails.ROOT / "tools/ci/check-ffi-header.py",
                root / "tools/ci/check-ffi-header.py",
            )
            ffi_src = root / "bindings/ffi/src"
            ffi_src.mkdir(parents=True)
            (root / "bindings/ffi/include").mkdir(parents=True)
            for name in (
                "lib.rs",
                "exports_snapshot.rs",
                "exports_workspace.rs",
                "exports_messaging.rs",
                "exports_access.rs",
                "exports_security.rs",
                "exports_sync.rs",
            ):
                content = ""
                if name == "lib.rs":
                    content = (
                        "#[unsafe(no_mangle)]\n"
                        'pub extern "C" fn chaft_custom_root_only() -> u32 {\n'
                        "    1\n"
                        "}\n"
                    )
                (ffi_src / name).write_text(content, encoding="utf-8")
            (root / "bindings/ffi/ffi-exports.txt").write_text(
                "# stale\n", encoding="utf-8"
            )
            (root / "bindings/ffi/include/chaft_ffi.h").write_text(
                "/* stale */\n", encoding="utf-8"
            )
            baseline = root / "tools/ci/guardrails-baseline.json"
            baseline.write_text(
                json.dumps(
                    {
                        "schemaVersion": 1,
                        "defaultMaxSourceLoc": 1500,
                        "oversizedSourceFiles": {},
                    }
                ),
                encoding="utf-8",
            )
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            findings, _ = guardrails.run_checks(root, baseline)
            joined = "\n".join(findings)
            self.assertIn("chaft_custom_root_only", joined)

    def test_repo_passes_guardrails(self) -> None:
        findings, _ = guardrails.run_checks()
        self.assertEqual(findings, [])


if __name__ == "__main__":
    unittest.main()
