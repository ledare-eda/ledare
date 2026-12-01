# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests for //docs:agents_md and public documentation coverage."""

import re
import unittest

from docs import agents_md


class AgentsMdTest(unittest.TestCase):
    def test_renders_all_public_docs_with_existing_paths(self) -> None:
        docs = agents_md._resolve_docs()
        self.assertIn("agents.md", docs)
        self.assertIn("concepts.md", docs)
        output = agents_md.render(docs)
        self.assertNotIn("SPDX-License-Identifier", output)
        self.assertNotIn("docs/internal", output)
        self.assertNotIn("docs/proposals", output)
        for name, path in docs.items():
            self.assertTrue(path.is_file(), f"{name} missing at {path}")
            self.assertTrue(path.is_absolute(), f"{name} path not absolute: {path}")
            self.assertIn(path.as_posix(), output)

    def test_every_public_doc_is_linked_in_agents_md(self) -> None:
        docs = agents_md._resolve_docs()
        text = docs["agents.md"].read_text(encoding="utf-8")
        linked = {
            dest.partition("#")[0]
            for dest in re.findall(r"\[[^\]]*\]\(([^)\s]+)\)", text)
        }
        missing = sorted(set(docs) - {"agents.md"} - linked)
        self.assertEqual(
            missing,
            [],
            f"Public docs missing from docs/agents.md reading map: {missing}",
        )


if __name__ == "__main__":
    unittest.main()
