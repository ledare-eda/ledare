# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Exercise the formatter CLI and its source discovery in a disposable repo."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from google.protobuf import message_factory, struct_pb2, text_format
from python.runfiles import runfiles


class TextprotoFormatTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env["BUILD_WORKSPACE_DIRECTORY"] = str(self.root)
        self.env["BUILD_WORKING_DIRECTORY"] = str(self.root)
        files = runfiles.Create()
        assert files is not None
        formatter = files.Rlocation(os.environ["TEXTPROTO_FORMAT_RUNFILE"])
        assert formatter is not None
        self.formatter = formatter
        self._git("init", "--quiet")

    def _git(self, *args: str) -> None:
        subprocess.run(
            ["git", *args], cwd=self.root, env=self.env, check=True, capture_output=True
        )

    def _run(self, mode: str, *paths: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.formatter, mode, *paths],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
        )

    def test_check_fix_and_values(self) -> None:
        source = (
            "# proto-message: google.protobuf.Struct\n"
            'fields{key:"reason" value{\n'
            "    # A long comment whose words should be wrapped to fit within "
            "eighty columns even when nested inside a message.\n"
            'string_value:"first \\"quoted\\" " "second\\nline"}}\n'
            'fields {key:"values" value {list_value {values{number_value:1e-6} '
            "values{number_value:-2.5} values{bool_value:true}}}}\n"
        )
        file = self.root / "with spaces.txtpb"
        file.write_text(source)
        struct = message_factory.GetMessageClass(
            struct_pb2.DESCRIPTOR.message_types_by_name["Struct"]
        )
        before = text_format.Parse(source, struct())
        result = self._run("check", str(file))
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("with spaces.txtpb (formatted)", result.stdout)
        self.assertEqual(file.read_text(), source)

        result = self._run("fix", str(file))
        self.assertEqual(result.returncode, 0, result.stderr)
        formatted = file.read_text()
        self.assertNotEqual(formatted, source)
        self.assertIn("# proto-message: google.protobuf.Struct", formatted)
        comments = " ".join(
            line.strip().removeprefix("# ")
            for line in formatted.splitlines()
            if line.lstrip().startswith("# ")
        )
        self.assertIn(
            "A long comment whose words should be wrapped to fit within eighty "
            "columns even when nested inside a message.",
            comments,
        )
        self.assertTrue(all(len(line) <= 80 for line in formatted.splitlines()))
        self.assertEqual(text_format.Parse(formatted, struct()), before)
        self.assertEqual(self._run("check", str(file)).returncode, 0)
        self.assertEqual(self._run("fix", str(file)).returncode, 0)
        self.assertEqual(file.read_text(), formatted)

    def test_repository_discovery(self) -> None:
        source = "value{number_value:1}\n"
        for name in [
            "tracked.txtpb",
            "untracked.txtpb",
            "ignored.txtpb",
            "deleted.txtpb",
        ]:
            (self.root / name).write_text(source)
        (self.root / ".gitignore").write_text("ignored.txtpb\n")
        (self.root / "untouched.proto").write_text(source)
        self._git("add", "tracked.txtpb", "deleted.txtpb")
        (self.root / "deleted.txtpb").unlink()
        result = self._run("fix")
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in ["tracked.txtpb", "untracked.txtpb"]:
            self.assertNotEqual((self.root / name).read_text(), source)
        self.assertEqual((self.root / "ignored.txtpb").read_text(), source)
        self.assertEqual((self.root / "untouched.proto").read_text(), source)
        self.assertFalse((self.root / "deleted.txtpb").exists())
        self.assertEqual(self._run("check").returncode, 0)

    def test_directory_and_working_directory(self) -> None:
        source = "value{number_value:1}\n"
        child = self.root / "child"
        child.mkdir()
        (child / "example.txtpb").write_text(source)
        (self.root / "other.txtpb").write_text(source)
        self.env["BUILD_WORKING_DIRECTORY"] = str(child)
        result = self._run("fix", ".")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual((child / "example.txtpb").read_text(), source)
        self.assertEqual((self.root / "other.txtpb").read_text(), source)
        # The default discovery also stays within the invoking subtree.
        self.assertEqual(self._run("check").returncode, 0)

    def test_git_attribute_exclusions(self) -> None:
        source = "value{number_value:1}\n"
        (self.root / ".gitattributes").write_text(
            "ignored.txtpb rules-lint-ignored\n"
            "generated.txtpb linguist-generated=true\n"
            "gitlab.txtpb gitlab-generated\n"
            "included.txtpb -rules-lint-ignored\n"
        )
        names = ["ignored.txtpb", "generated.txtpb", "gitlab.txtpb", "included.txtpb"]
        for name in names:
            (self.root / name).write_text(source)
        result = self._run("fix", *names)
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in names[:-1]:
            self.assertEqual((self.root / name).read_text(), source)
        self.assertNotEqual((self.root / "included.txtpb").read_text(), source)
        self.assertEqual(self._run("check").returncode, 0)


if __name__ == "__main__":
    unittest.main()
