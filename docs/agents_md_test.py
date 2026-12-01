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

from tools.lint import markdown_links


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
        if not manifest_file:
            # Build a synthetic runfiles manifest from RUNFILES_DIR.
            runfiles_dir = Path(os.environ["RUNFILES_DIR"])
            with tempfile.TemporaryDirectory() as tmp:
                synth = Path(tmp) / "runfiles_manifest"
                entries: list[str] = []
                for path in runfiles_dir.rglob("*"):
                    if path.is_file() or path.is_symlink():
                        rel = path.relative_to(runfiles_dir).as_posix()
                        entries.append(f"{rel} {os.path.realpath(path)}")
                synth.write_text("\n".join(entries) + "\n", encoding="utf-8")
                output = self._run_agents_md(
                    env_overrides={
                        "RUNFILES_DIR": None,
                        "TEST_SRCDIR": None,
                        "RUNFILES_MANIFEST_FILE": str(synth),
                    }
                )
        else:
            output = self._run_agents_md(
                env_overrides={
                    "RUNFILES_DIR": None,
                    "TEST_SRCDIR": None,
                    "RUNFILES_MANIFEST_FILE": manifest_file,
                }
            )
        self.assertIn("## Public documentation files", output)

    def test_spaces_parentheses_and_nested_docs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "dir with spaces (and parens)"
            (root / "guides").mkdir(parents=True)
            (root / "other").mkdir(parents=True)
            agents_file = root / "agents.md"
            agents_file.write_text(
                "<!-- SPDX-FileCopyrightText: Test -->\n\n"
                "# Guide\n\n"
                "See [first](guides/foo.md#sec) and [second](other/foo.md).\n",
                encoding="utf-8",
            )
            first = root / "guides" / "foo.md"
            first.write_text("# First\n", encoding="utf-8")
            second = root / "other" / "foo.md"
            second.write_text("# Second\n", encoding="utf-8")
            manifest = Path(tmp) / "custom.manifest"
            manifest.write_text(
                "\n".join(
                    [
                        f"agents.md\t{agents_file.as_posix()}",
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
            self.assertEqual(len(parsed.links), 2)
            dest0 = urlsplit(parsed.links[0].destination)
            dest1 = urlsplit(parsed.links[1].destination)
            self.assertEqual(Path(unquote(dest0.path)), Path(os.path.realpath(first)))
            self.assertEqual(dest0.fragment, "sec")
            self.assertEqual(Path(unquote(dest1.path)), Path(os.path.realpath(second)))
            self.assertIn(f"- `guides/foo.md`: `{os.path.realpath(first)}`", file_list)
            self.assertIn(f"- `other/foo.md`: `{os.path.realpath(second)}`", file_list)


if __name__ == "__main__":
    unittest.main()
