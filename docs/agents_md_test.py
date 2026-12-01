# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests for //docs:agents_md and public documentation coverage."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from urllib.parse import unquote, urlsplit

from python.runfiles import runfiles

from ledare.format import markdown_links


def _locate_runfile(env_var: str) -> Path:
    locator = runfiles.Create()
    if locator is None:
        raise RuntimeError("Bazel runfiles are not available")
    rloc = os.environ[env_var]
    located = locator.Rlocation(rloc)
    if located is None:
        raise FileNotFoundError(f"Could not locate {rloc!r}")
    return Path(located)


def _load_manifest() -> dict[str, Path]:
    locator = runfiles.Create()
    if locator is None:
        raise RuntimeError("Bazel runfiles are not available")
    manifest_path = _locate_runfile("PUBLIC_DOCS_MANIFEST_RLOCATION")
    docs: dict[str, Path] = {}
    for line in manifest_path.read_text(encoding="utf-8").splitlines():
        if not line:
            continue
        rel, rloc = line.split("\t", 1)
        located = locator.Rlocation(rloc)
        if located is None:
            raise FileNotFoundError(f"Could not locate {rloc!r}")
        docs[rel] = Path(os.path.realpath(located))
    return docs


class AgentsMdTest(unittest.TestCase):
    def _run_agents_md(
        self,
        args: list[str] | None = None,
        env_overrides: dict[str, str | None] | None = None,
    ) -> str:
        binary = _locate_runfile("AGENTS_MD_RLOCATION")
        env = dict(os.environ)
        if env_overrides:
            for key, value in env_overrides.items():
                if value is None:
                    env.pop(key, None)
                else:
                    env[key] = value
        result = subprocess.run(
            [str(binary), *(args or [])],
            check=True,
            capture_output=True,
            text=True,
            env=env,
        )
        return result.stdout

    def test_renders_reading_map_links_and_file_list(self) -> None:
        docs = _load_manifest()
        self.assertIn("agents.md", docs)
        self.assertIn("concepts.md", docs)

        output = self._run_agents_md()
        self.assertNotIn("SPDX-License-Identifier", output)
        self.assertNotIn("docs/internal", output)
        self.assertNotIn("docs/proposals", output)

        body, sep, file_list = output.partition("\n## Public documentation files\n")
        self.assertTrue(sep, "Expected '## Public documentation files' section")

        # Verify reading-map links separately from the bottom path list.
        parsed_body = markdown_links.parse(body)
        linked_paths: set[Path] = set()
        for link in parsed_body.links:
            parsed_url = urlsplit(link.destination)
            self.assertEqual(parsed_url.scheme, "")
            target_path = Path(unquote(parsed_url.path))
            self.assertTrue(
                target_path.is_absolute(),
                f"Expected absolute resolved link, got {link.destination!r}",
            )
            self.assertTrue(
                target_path.is_file(),
                f"Reading-map link target does not exist: {target_path}",
            )
            linked_paths.add(target_path)

        expected_linked = {path for rel, path in docs.items() if rel != "agents.md"}
        self.assertEqual(
            expected_linked - linked_paths,
            set(),
            "Every exported public doc (except agents.md) must be linked in the reading map",
        )

        # Verify every public doc appears in the bottom file list with its real path.
        for rel, path in docs.items():
            self.assertIn(f"- `{rel}`: `{path.as_posix()}`", file_list)

    def test_unaffected_by_consumer_docs_package_on_pythonpath(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            consumer_docs = Path(tmp) / "docs"
            consumer_docs.mkdir()
            (consumer_docs / "__init__.py").write_text(
                "raise RuntimeError('consumer docs package must not be imported')\n",
                encoding="utf-8",
            )
            existing = os.environ.get("PYTHONPATH", "")
            pythonpath = f"{tmp}:{existing}" if existing else tmp
            output = self._run_agents_md(env_overrides={"PYTHONPATH": pythonpath})
            self.assertIn("## Public documentation files", output)

    def test_works_with_manifest_only_runfiles(self) -> None:
        manifest_file = os.environ.get("RUNFILES_MANIFEST_FILE")
        with tempfile.TemporaryDirectory() as tmp:
            empty_dir = Path(tmp) / "empty.runfiles"
            empty_dir.mkdir()
            if not manifest_file:
                runfiles_dir = Path(os.environ["RUNFILES_DIR"])
                synth = empty_dir / "MANIFEST"
                entries: list[str] = []
                for path in runfiles_dir.rglob("*"):
                    if path.is_file() or path.is_symlink():
                        rel = path.relative_to(runfiles_dir).as_posix()
                        real = os.path.realpath(path)
                        if " " in rel or " " in real or "\\" in rel or "\\" in real:
                            esc_rel = rel.replace("\\", "\\b").replace(" ", "\\s")
                            esc_real = real.replace("\\", "\\b").replace(" ", "\\s")
                            entries.append(f" {esc_rel} {esc_real}")
                        else:
                            entries.append(f"{rel} {real}")
                synth.write_text("\n".join(entries) + "\n", encoding="utf-8")
            else:
                (empty_dir / "MANIFEST").write_text(
                    Path(manifest_file).read_text(encoding="utf-8"),
                    encoding="utf-8",
                )
            # Simulate --enable_runfiles=false where RUNFILES_DIR exists and contains
            # only MANIFEST (and RUNFILES_MANIFEST_FILE may or may not be set).
            output = self._run_agents_md(
                env_overrides={
                    "RUNFILES_DIR": str(empty_dir),
                    "TEST_SRCDIR": None,
                    "RUNFILES_MANIFEST_FILE": None,
                }
            )
            self.assertIn("## Public documentation files", output)

            # Also verify leading-space escaped manifest entries (paths with spaces).
            spaced_dir = Path(tmp) / "dir with spaces"
            spaced_dir.mkdir()
            doc_file = spaced_dir / "agents.md"
            doc_file.write_text("# Spaced\n", encoding="utf-8")
            manifest_rloc = os.environ["PUBLIC_DOCS_MANIFEST_RLOCATION"]
            custom_manifest = spaced_dir / "public.manifest"
            custom_manifest.write_text(
                "agents.md\t_main/docs/spaced agents.md\n",
                encoding="utf-8",
            )
            escaped_manifest = Path(tmp) / "escaped.manifest"
            esc_manifest_val = custom_manifest.as_posix().replace(" ", "\\s")
            esc_doc_val = doc_file.as_posix().replace(" ", "\\s")
            escaped_manifest.write_text(
                f" {manifest_rloc} {esc_manifest_val}\n"
                f" _main/docs/spaced\\sagents.md {esc_doc_val}\n",
                encoding="utf-8",
            )
            escaped_output = self._run_agents_md(
                env_overrides={
                    "RUNFILES_DIR": str(Path(tmp) / "missing"),
                    "TEST_SRCDIR": None,
                    "RUNFILES_MANIFEST_FILE": str(escaped_manifest),
                }
            )
            self.assertIn(
                f"- `agents.md`: `{os.path.realpath(doc_file)}`", escaped_output
            )

    def test_spaces_parentheses_and_nested_docs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "dir with spaces (and parens)"
            (root / "guides").mkdir(parents=True)
            (root / "other").mkdir(parents=True)
            agents_file = root / "agents.md"
            agents_file.write_text(
                "<!-- SPDX-FileCopyrightText: Test -->\n\n"
                "# Guide\n\n"
                "See [first](guides/foo.md#sec), [second](other/foo.md), "
                "[encoded](guides/a%20guide%20%28nested%29.md#part), "
                "[angle](<guides/a guide (nested).md>), "
                '[dotrel](./guides/foo.md "Dot title"), '
                "[normrel](./other/../guides/./foo.md#s2 'Norm title'), "
                '[angle-titled](<guides/a guide (nested).md#p2> "Angle title"), '
                "and [paren-title](other/foo.md (Paren title)).\n",
                encoding="utf-8",
            )
            first = root / "guides" / "foo.md"
            first.write_text("# First\n", encoding="utf-8")
            second = root / "other" / "foo.md"
            second.write_text("# Second\n", encoding="utf-8")
            encoded_name = root / "guides" / "a guide (nested).md"
            encoded_name.write_text("# Encoded\n", encoding="utf-8")
            manifest = Path(tmp) / "custom.manifest"
            manifest.write_text(
                "\n".join(
                    [
                        f"agents.md\t{agents_file.as_posix()}",
                        f"guides/a guide (nested).md\t{encoded_name.as_posix()}",
                        f"guides/foo.md\t{first.as_posix()}",
                        f"other/foo.md\t{second.as_posix()}",
                    ]
                )
                + "\n",
                encoding="utf-8",
            )
            output = self._run_agents_md(args=["--manifest", str(manifest)])
            body, _, file_list = output.partition("\n## Public documentation files\n")
            parsed = markdown_links.parse(body)
            self.assertEqual(len(parsed.links), 8)
            expected = [
                (Path(os.path.realpath(first)), "sec"),
                (Path(os.path.realpath(second)), ""),
                (Path(os.path.realpath(encoded_name)), "part"),
                (Path(os.path.realpath(encoded_name)), ""),
                (Path(os.path.realpath(first)), ""),
                (Path(os.path.realpath(first)), "s2"),
                (Path(os.path.realpath(encoded_name)), "p2"),
                (Path(os.path.realpath(second)), ""),
            ]
            for link, (exp_path, exp_frag) in zip(parsed.links, expected, strict=True):
                dest = urlsplit(link.destination)
                self.assertEqual(Path(unquote(dest.path)), exp_path)
                self.assertEqual(dest.fragment, exp_frag)
            self.assertIn('"Dot title")', body)
            self.assertIn("'Norm title')", body)
            self.assertIn('"Angle title")', body)
            self.assertIn("(Paren title))", body)
            self.assertIn(f"- `guides/foo.md`: `{os.path.realpath(first)}`", file_list)
            self.assertIn(f"- `other/foo.md`: `{os.path.realpath(second)}`", file_list)
            self.assertIn(
                f"- `guides/a guide (nested).md`: `{os.path.realpath(encoded_name)}`",
                file_list,
            )

    def test_preserves_code_and_rewrites_reference_root_and_multiline_links(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "workspace"
            (root / "guides").mkdir(parents=True)
            (root / "other").mkdir(parents=True)
            first = root / "guides" / "foo.md"
            first.write_text("# First\n", encoding="utf-8")
            second = root / "other" / "foo.md"
            second.write_text("# Second\n", encoding="utf-8")
            nested = root / "guides" / "a guide (nested).md"
            nested.write_text("# Nested\n", encoding="utf-8")

            agents_file = root / "agents.md"
            agents_file.write_text(
                "# Guide\n\n"
                "Inline code `[keep](guides/foo.md)` and "
                "`` `inner` [keep2](other/foo.md) `` and "
                "\\[escaped](guides/foo.md).\n\n"
                "```md\n"
                "[fenced-backtick](guides/foo.md)\n"
                "[fenced-ref]: guides/foo.md\n"
                "```\n\n"
                "~~~\n"
                "[fenced-tilde](other/foo.md)\n"
                "~~~\n\n"
                "> ~~~md\n"
                "> [quoted-fence](guides/foo.md)\n"
                "> ~~~\n\n"
                "> > ```\n"
                "> > [nested-quoted-fence](other/foo.md)\n"
                "> > ```\n\n"
                "    [indented-code](guides/foo.md)\n\n"
                ">     [quoted-indented](other/foo.md)\n\n"
                "Links: [root](/docs/guides/foo.md#root), "
                "[multi](guides/foo.md#multi\n"
                '  "Multiline title"), '
                '[multi-inline-start](guides/foo.md#m2 "line one\n'
                'line two"), '
                '[multi-close-next](other/foo.md#m3 "single"\n'
                "), "
                "[full][g1], [g2][], and [g3].\n\n"
                '> [quoted-real](guides/foo.md#qr "q1\n'
                '> q2")\n\n'
                '[g1]: guides/foo.md#r1 "Ref title"\n'
                "[g2]: /docs/other/foo.md\n"
                "[g3]:\n"
                "  <guides/a guide (nested).md#r3>\n",
                encoding="utf-8",
            )
            manifest = Path(tmp) / "custom.manifest"
            manifest.write_text(
                "\n".join(
                    [
                        f"agents.md\t{agents_file.as_posix()}",
                        f"guides/a guide (nested).md\t{nested.as_posix()}",
                        f"guides/foo.md\t{first.as_posix()}",
                        f"other/foo.md\t{second.as_posix()}",
                    ]
                )
                + "\n",
                encoding="utf-8",
            )
            output = self._run_agents_md(args=["--manifest", str(manifest)])
            body, _, _ = output.partition("\n## Public documentation files\n")

            # Code examples and escaped syntax must stay untouched.
            self.assertIn("`[keep](guides/foo.md)`", body)
            self.assertIn("`` `inner` [keep2](other/foo.md) ``", body)
            self.assertIn("\\[escaped](guides/foo.md)", body)
            self.assertIn("[fenced-backtick](guides/foo.md)", body)
            self.assertIn("[fenced-ref]: guides/foo.md", body)
            self.assertIn("[fenced-tilde](other/foo.md)", body)
            self.assertIn("> [quoted-fence](guides/foo.md)", body)
            self.assertIn("> > [nested-quoted-fence](other/foo.md)", body)
            self.assertIn("    [indented-code](guides/foo.md)", body)
            self.assertIn(">     [quoted-indented](other/foo.md)", body)

            # All real Markdown links must resolve to absolute file paths.
            parsed = markdown_links.parse(body)
            self.assertEqual(len(parsed.links), 8)
            expected = [
                (Path(os.path.realpath(first)), "root"),
                (Path(os.path.realpath(first)), "multi"),
                (Path(os.path.realpath(first)), "m2"),
                (Path(os.path.realpath(second)), "m3"),
                (Path(os.path.realpath(first)), "r1"),
                (Path(os.path.realpath(second)), ""),
                (Path(os.path.realpath(nested)), "r3"),
                (Path(os.path.realpath(first)), "qr"),
            ]
            for link, (exp_path, exp_frag) in zip(parsed.links, expected, strict=True):
                dest = urlsplit(link.destination)
                self.assertEqual(Path(unquote(dest.path)), exp_path)
                self.assertEqual(dest.fragment, exp_frag)


if __name__ == "__main__":
    unittest.main()
