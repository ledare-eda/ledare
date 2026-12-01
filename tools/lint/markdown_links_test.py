# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Local link resolution, Markdown parsing and the lint action's CLI."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from ledare.format import markdown_links


class MarkdownLinksTest(unittest.TestCase):
    def test_heading_anchors(self) -> None:
        document = markdown_links.parse(
            "# Hello, *world*! `code_name` & [link](https://example.org)\n\n"
            "Setext heading\n---\n\n"
            "## Déjà vu 中文\n\n"
            "### The picture's layout: a/b\n\n"
            "## Repeat\n\n## Repeat\n\n## Repeat-1\n\n## Repeat\n"
        )
        self.assertEqual(
            document.anchors,
            {
                "hello-world-code_name--link",
                "setext-heading",
                "déjà-vu-中文",
                "the-pictures-layout-ab",
                "repeat",
                "repeat-1",
                "repeat-1-1",
                "repeat-2",
            },
        )

    def test_heading_images_and_line_breaks_use_rendered_text(self) -> None:
        # Expected IDs follow GitHub's Markdown renderer: image alt text isn't
        # heading text, and both kinds of line break disappear when slugged.
        document = markdown_links.parse(
            "# ![Logo](logo.png) Introduction\n\n"
            "First\nsecond\n------\n\n"
            "First\\\nsecond\n------\n\n"
            "[image](#-introduction) [soft](#firstsecond) [hard](#firstsecond-1)\n"
        )
        self.assertEqual(
            document.anchors, {"-introduction", "firstsecond", "firstsecond-1"}
        )
        self.assertEqual(
            markdown_links.problems({"README.md": document}, {"README.md", "logo.png"}),
            [],
        )
        document.links.append(markdown_links.Link(1, "#logo-introduction"))
        self.assertEqual(
            len(
                markdown_links.problems(
                    {"README.md": document}, {"README.md", "logo.png"}
                )
            ),
            1,
        )

    def test_html_and_markdown_headings_share_duplicate_numbering(self) -> None:
        document = markdown_links.parse(
            "<h2>Introduction</h2>\n\n"
            "## Introduction\n\n"
            "<h3><em>Introduction</em></h3>\n\n"
            "## Introduction\n\n"
            "[go](#introduction-1) [last](#introduction-3)\n"
        )
        self.assertEqual(
            document.anchors,
            {"introduction", "introduction-1", "introduction-2", "introduction-3"},
        )
        self.assertEqual(
            markdown_links.problems({"README.md": document}, {"README.md"}),
            [],
        )

    def test_heading_unicode_joiners(self) -> None:
        document = markdown_links.parse(
            "# a\u200cb\n\n# a\u200db\n\n# a\u200cb\n\n"
            "[zwnj](#a%E2%80%8Cb) [zwj](#a%E2%80%8Db) [duplicate](#a%E2%80%8Cb-1)\n"
        )
        self.assertEqual(document.anchors, {"a\u200cb", "a\u200db", "a\u200cb-1"})
        self.assertEqual(
            markdown_links.problems({"README.md": document}, {"README.md"}),
            [],
        )

    def test_lines_after_multiline_titles_and_code(self) -> None:
        document = markdown_links.parse(
            '[ok](https://example.org\n "title")\n'
            "[bad](missing.md)\n"
            "![bad](missing.png)\n"
            '<a href="also-missing.md">broken</a>\n'
            "`multiline\ncode` [ref][missing]\n\n"
            "[missing]: missing-reference.md\n"
        )
        errors = markdown_links.problems({"README.md": document}, {"README.md"})
        self.assertEqual(len(errors), 4)
        for error, line in zip(errors, (3, 4, 5, 7), strict=True):
            self.assertIn(f"README.md:{line}:", error)

    def test_inline_reference_and_image_links(self) -> None:
        document = markdown_links.parse(
            "# Title\n\n"
            "See [inline](guide.md#section),\n"
            "[full][guide], [collapsed][] and [shortcut].\n\n"
            "![drawing](<image with spaces.png>)\n\n"
            "| Name | Link |\n| -- | -- |\n| guide | [table](table.md) |\n\n"
            '[guide]: guide.md#section "A title"\n'
            "[collapsed]: collapsed.md\n"
            "[shortcut]: shortcut.md\n"
        )
        self.assertEqual(
            [(link.line, link.destination) for link in document.links],
            [
                (3, "guide.md#section"),
                (4, "guide.md#section"),
                (4, "collapsed.md"),
                (4, "shortcut.md"),
                (6, "image%20with%20spaces.png"),
                (10, "table.md"),
            ],
        )

    def test_code_comments_and_escaped_links_are_not_links(self) -> None:
        document = markdown_links.parse(
            "```md\n# Fake\n[example](missing.md)\n```\n\n"
            "~~~\n[example](missing.md)\n~~~\n\n"
            "    # Indented\n    [example](missing.md)\n\n"
            "`[example](missing.md)` and \\[escaped](missing.md).\n\n"
            "<!-- [example](missing.md) <a id='hidden' href='missing.md'> -->\n"
            "\n```html\n<h2>Fake heading</h2>\n```\n"
            "\n<!-- <h2>Another fake heading</h2> -->\n"
        )
        self.assertEqual(document.anchors, set())
        self.assertEqual(document.links, [])

    def test_html_links_and_explicit_anchors(self) -> None:
        document = markdown_links.parse(
            '<a id="custom"></a>\n\n'
            '<div id="a&amp;b">\n<a name="legacy" href="other.md#target">go</a>\n'
            '<img src="image.png">\n</div>\n\n'
            'Inline <a href="other.md">link</a>.\n'
        )
        self.assertEqual(document.anchors, {"custom", "a&b", "legacy"})
        self.assertEqual(
            [(link.line, link.destination) for link in document.links],
            [(4, "other.md#target"), (5, "image.png"), (8, "other.md")],
        )

    def test_local_paths_and_fragments(self) -> None:
        sources = {
            "docs/start.md": (
                "# Start\n\n"
                "[same](#start) [file](other.md#déjà-vu)\n"
                "[encoded](other.md#d%C3%A9j%C3%A0-vu) [top](#)\n"
                "[root](/README.md#readme) [parent](../README.md)\n"
                "[normal](../docs/other.md?view=1#déjà-vu)\n"
                "[spaces](<../image with spaces.png>) [dir](../docs/)\n"
                "[source](../code.py#L12-L20) [root dir](../)\n"
                "[empty]() [custom](other.md#Exact)\n"
            ),
            "docs/other.md": '# Déjà vu\n\n<a id="Exact"></a>\n',
            "README.md": "# Readme\n",
        }
        documents = {name: markdown_links.parse(text) for name, text in sources.items()}
        paths = {*sources, ".", "docs", "image with spaces.png", "code.py"}
        self.assertEqual(markdown_links.problems(documents, paths), [])

    def test_external_urls_are_skipped(self) -> None:
        document = markdown_links.parse(
            "[web](https://example.org/missing.md#missing)\n"
            "[relative host](//example.org/missing.md#missing)\n"
            "<https://example.org/missing> <me@example.org>\n"
            "[email](mailto:me@example.org) [ftp](ftp://example.org/file)\n"
        )
        self.assertEqual(
            markdown_links.problems({"README.md": document}, {"README.md"}), []
        )

    def test_all_broken_links_are_reported_with_source_locations(self) -> None:
        document = markdown_links.parse(
            "# Here\n\n[missing](missing.md)\n\n"
            "[broken](#gone) [case](#Here)\n\n"
            "![image](missing.png) [outside](../outside.md)\n"
        )
        errors = markdown_links.problems({"README.md": document}, {"README.md"})
        self.assertEqual(len(errors), 5)
        self.assertIn("README.md:3: 'missing.md': target 'missing.md'", errors[0])
        self.assertIn("README.md:5: '#gone': anchor #gone", errors[1])
        self.assertIn("README.md:5: '#Here': anchor #Here", errors[2])
        self.assertIn("README.md:7: 'missing.png': target 'missing.png'", errors[3])
        self.assertIn("'../outside.md'", errors[4])

    def test_public_docs_cannot_link_to_internal_targets(self) -> None:
        sources = {
            "docs/guide.md": (
                "# Guide\n\n"
                "[ok doc](other.md)\n"
                "[ok block](../blocks/inverter/README.md)\n"
                "[ok src](../ledare/sweep/sweep.proto)\n"
                "[bad internal](internal/decisions.md)\n"
                "[bad internal dir](internal)\n"
                "[bad proposal](proposals/foo.md)\n"
                "[bad agents](../AGENTS.md)\n"
                "[bad tests](../framework_tests/README.md)\n"
                "[bad tools](../tools/lint/BUILD.bazel)\n"
                "[bad root internal](/docs/internal/decisions.md)\n"
                "[bad root agents](/AGENTS.md)\n"
                "[bad norm dir](./internal/.)\n"
                "[bad norm parent](../docs/proposals/)\n"
                "[bad github blob](https://github.com/ledare-eda/ledare/blob/main/docs/internal/decisions.md#required-decisions)\n"
                "[bad github tree](https://github.com/ledare-eda/ledare/tree/main/docs/proposals)\n"
                "[bad github blame](https://github.com/ledare-eda/ledare/blame/main/docs/internal/decisions.md)\n"
                "[bad github commits](https://github.com/ledare-eda/ledare/commits/main/AGENTS.md)\n"
                "[bad raw agents](https://raw.githubusercontent.com/ledare-eda/ledare/main/AGENTS.md)\n"
                "[bad scheme-relative](//github.com/ledare-eda/ledare/blob/main/docs/internal/decisions.md)\n"
                "[bad slashed ref github](https://github.com/ledare-eda/ledare/blob/t3/split-internal-public-docs/docs/internal/decisions.md)\n"
                "[bad slashed ref raw](https://raw.githubusercontent.com/ledare-eda/ledare/t3/split-internal-public-docs/AGENTS.md)\n"
                "[bad tools ref internal](https://github.com/ledare-eda/ledare/blob/feature/tools/docs/internal/decisions.md)\n"
                "[bad sha retired tools](https://github.com/ledare-eda/ledare/blob/0123456789abcdef0123456789abcdef01234567/tools/blocks/retired.md)\n"
                "[bad main retired tools](https://github.com/ledare-eda/ledare/blob/main/tools/blocks/retired.md)\n"
                "[bad slashed ref retired tools](https://github.com/ledare-eda/ledare/blob/t3/split-internal-public-docs/tools/blocks/retired.md)\n"
                "[bad short sha tools readme](https://github.com/ledare-eda/ledare/blob/27a2d9148/tools/magic/README.md)\n"
                "[bad short sha tools existing public suffix](https://github.com/ledare-eda/ledare/blob/27a2d9148/tools/blocks/inverter/README.md)\n"
                "[ok github public](https://github.com/ledare-eda/ledare/blob/main/docs/other.md)\n"
                "[ok sha public nested agents](https://github.com/ledare-eda/ledare/blob/0123456789abcdef0123456789abcdef01234567/blocks/new/AGENTS.md)\n"
                "[ok main public nested agents](https://github.com/ledare-eda/ledare/blob/main/blocks/new/AGENTS.md)\n"
                "[ok branch public nested agents](https://github.com/ledare-eda/ledare/blob/feature/x/blocks/new/AGENTS.md)\n"
                "[ok slashed ref public](https://github.com/ledare-eda/ledare/blob/t3/split-internal-public-docs/docs/other.md)\n"
                "[ok tools ref public existing](https://github.com/ledare-eda/ledare/blob/feature/tools/docs/other.md)\n"
                "[ok raw tools ref public](https://raw.githubusercontent.com/ledare-eda/ledare/refs/heads/feature/tools/docs/other.md)\n"
                "[ok external](https://example.org/docs/internal/decisions.md)\n"
            ),
            "docs/guides/nested.md": (
                "# Nested\n\n"
                "[ok sibling](../other.md)\n"
                "[bad nested internal](../internal/decisions.md)\n"
                "[bad nested root](/framework_tests/README.md)\n"
            ),
            "docs/other.md": "# Other\n",
            "docs/internal/decisions.md": (
                "# Decisions\n\n"
                "[ok public](../guide.md)\n"
                "[ok proposal](../proposals/foo.md)\n"
                "[ok agents](../../AGENTS.md)\n"
                "[ok tests](../../framework_tests/README.md)\n"
                "[ok hosted](https://github.com/ledare-eda/ledare/blob/main/docs/internal/decisions.md)\n"
            ),
            "docs/proposals/foo.md": (
                "# Proposal\n\n[ok internal](../internal/decisions.md)\n"
            ),
            "AGENTS.md": "# Agents\n\n[ok internal](docs/internal/decisions.md)\n",
            "blocks/inverter/README.md": "# Inverter\n",
            "framework_tests/README.md": "# Tests\n",
        }
        documents = {name: markdown_links.parse(text) for name, text in sources.items()}
        paths = {
            *sources,
            "README.md",
            "docs/internal",
            "docs/proposals",
            "ledare/sweep/sweep.proto",
            "tools/lint/BUILD.bazel",
        }
        # Default (for downstream projects): Ledare-specific boundary is off.
        self.assertEqual(markdown_links.problems(documents, paths), [])

        errors = markdown_links.problems(
            documents,
            paths,
            enforce_ledare_public_docs=True,
        )
        self.assertEqual(len(errors), 26)
        for error, expected in zip(
            errors,
            (
                "docs/internal/decisions.md",
                "docs/internal",
                "docs/proposals/foo.md",
                "AGENTS.md",
                "framework_tests/README.md",
                "tools/lint/BUILD.bazel",
                "docs/internal/decisions.md",
                "AGENTS.md",
                "docs/internal",
                "docs/proposals",
                "docs/internal/decisions.md",
                "docs/proposals",
                "docs/internal/decisions.md",
                "AGENTS.md",
                "AGENTS.md",
                "docs/internal/decisions.md",
                "docs/internal/decisions.md",
                "AGENTS.md",
                "docs/internal/decisions.md",
                "tools/blocks/retired.md",
                "tools/blocks/retired.md",
                "tools/blocks/retired.md",
                "tools/magic/README.md",
                "tools/blocks/inverter/README.md",
                "docs/internal/decisions.md",
                "framework_tests/README.md",
            ),
            strict=True,
        ):
            self.assertIn("may not link to internal target", error)
            self.assertIn(expected, error)

    def test_report_and_action_parameter_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            good = root / "good.md"
            good.write_text("# Good\n", encoding="utf-8")
            bad = root / "with spaces.md"
            bad.write_text("[missing](gone.md)\n", encoding="utf-8")
            out = root / "report"
            params = root / "params"
            params.write_text(
                "\n".join(
                    [
                        "--out",
                        str(out),
                        "--source-root",
                        str(root),
                        "--path",
                        good.name,
                        "--path",
                        bad.name,
                        str(good),
                        str(bad),
                    ]
                ),
                encoding="utf-8",
            )
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors):
                result = markdown_links.main([f"@{params}"])
            self.assertEqual(result, 1)
            self.assertEqual(out.read_text(), errors.getvalue())
            self.assertIn("with spaces.md:1:", errors.getvalue())
            bad.write_text("[good](good.md#good)\n", encoding="utf-8")
            self.assertEqual(markdown_links.main([f"@{params}"]), 0)
            self.assertEqual(out.read_text(), "")


if __name__ == "__main__":
    unittest.main()
