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

    def test_repo_passes_guardrails(self) -> None:
        findings, _ = guardrails.run_checks()
        self.assertEqual(findings, [])


if __name__ == "__main__":
    unittest.main()
