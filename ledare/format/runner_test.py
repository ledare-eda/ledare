# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Exercise every block file type and lint against renamed sandbox inputs."""

import os
import subprocess
import tempfile
import unittest
from collections.abc import Iterable
from pathlib import Path

from python.runfiles import runfiles

_FILES = {
    "BUILD.bazel": 'filegroup(name="example",srcs=[])\n',
    "MODULE.bazel": 'module(name="example")\n',
    "values.bzl": '"""Values."""\nSIZES={"a":1}\n',
    "example.stk.star": '"""A script."""\nSIZES={"a":1}\n',
    "example.py": '"""Example."""\ndef square(x:int)->int:return x*x\n',
    "notes.md": "# Notes\n\n| Foo | Bar |\n| --- | --- |\n| 1 | 2 |\n",
    "example.schi": "schematic(ports=[inp('a'), ground('vss')], parts={'C1': capacitor('mim', l=1000, w=1000, at=(10, 10))}, labels=[label(net('a'), at=term('C1.a')), label(net('vss'), at=term('C1.b'))])\n",
    "example.stk": "layout(frames=[frame(columns=[left_end(top), vss:=column(net('vss')), right_end(top)],rows=[top:=rail(net('vss'), vss)])])\n",
    "example.bench": "x=fixture(ground=net('vss'),labels=[label(net('vss'),at=port('DUT.vss'))],elements={'DUT':dut(at=(10,10))})\nbench(measurements={'m':operating_point(x,currents=[source('VDD')])})\n",
    "example.spec": "spec(no_activity='x',tests={'t':test(expect=[at_most((1),q('1 V')+q('2 V'),label='l')])})\n",
    "example.look": "look(queries={'t':query(test='t',columns=[v( net('out') )])})\n",
}


class RunnerTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env.update(
            BUILD_WORKSPACE_DIRECTORY=str(self.root),
            BUILD_WORKING_DIRECTORY=str(self.root),
        )
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation(os.environ["RUNNER_RUNFILE"])
        assert program is not None
        self.program = program
        subprocess.run(
            ["git", "init", "--quiet"],
            cwd=self.root,
            env=self.env,
            check=True,
            capture_output=True,
        )
        for name, text in _FILES.items():
            (self.root / name).write_text(text)
        (self.root / "pyproject.toml").write_text(
            '[tool.ruff.lint]\nselect = ["ANN", "E4", "E7", "E9", "F", "I"]\n'
        )

    def _run(
        self, mode: str, *args: str, cwd: Path | None = None
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.program, mode, *args],
            cwd=cwd or self.root,
            env=self.env,
            capture_output=True,
            text=True,
            check=False,
        )

    def _fix(self) -> None:
        fixed = self._run("fix")
        self.assertEqual(fixed.returncode, 0, fixed.stdout + fixed.stderr)

    def _lint(
        self, *selection: str, names: Iterable[str] = _FILES
    ) -> subprocess.CompletedProcess[str]:
        # The source repository renames files so BUILD files do not create
        # package boundaries. Check the original names, not `.source` names.
        with tempfile.TemporaryDirectory() as directory:
            view = Path(directory)
            args = [
                "--python-config=" + str(self.root / "pyproject.toml"),
                "--report=" + str(view / "report"),
            ]
            for name in sorted(names):
                file = view / (name + ".source")
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes((self.root / name).read_bytes())
                args.extend(
                    ["--source=" + str(file), "--name=" + name, "--path=" + name]
                )
            return self._run("lint", *args, *selection, cwd=view)

    def test_all_formats_are_checked_fixed_and_idempotent(self) -> None:
        before = {name: (self.root / name).read_bytes() for name in _FILES}
        checked = self._run("check")
        self.assertNotEqual(checked.returncode, 0)
        self.assertEqual(
            before, {name: (self.root / name).read_bytes() for name in _FILES}
        )
        self._fix()
        after = {name: (self.root / name).read_bytes() for name in _FILES}
        for name in _FILES:
            self.assertNotEqual(before[name], after[name], name)
            self.assertNotIn(b"SPDX", after[name], name)
        self._fix()
        self.assertEqual(
            after, {name: (self.root / name).read_bytes() for name in _FILES}
        )
        checked = self._run("check")
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        linted = self._lint()
        self.assertEqual(linted.returncode, 0, linted.stdout + linted.stderr)
        self.assertIn("| -- | -- |", (self.root / "notes.md").read_text())

    def test_lint_reports_unused_imports_and_broken_markdown_links(self) -> None:
        self._fix()
        (self.root / "example.py").write_text('"""Example."""\n\nimport os\n')
        (self.root / "notes.md").write_text("# Notes\n\n[missing](missing.py)\n")
        linted = self._lint()
        self.assertNotEqual(linted.returncode, 0)
        self.assertIn("F401", linted.stdout + linted.stderr)
        self.assertIn("does not exist", linted.stdout + linted.stderr)

    def test_lint_refuses_run_only_that_format_and_check_accept(self) -> None:
        spec = self.root / "example.spec"
        spec.write_text(
            "spec(no_activity='x',tests={'t':test(run_only=True,"
            "expect=[at_most((1),q('1 V')+q('2 V'),label='l')])})\n"
        )
        self._fix()
        self.assertIn("run_only = True", spec.read_text())
        checked = self._run("check", spec.name)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        linted = self._lint()
        self.assertNotEqual(linted.returncode, 0)
        self.assertIn("test t is marked run_only", linted.stdout + linted.stderr)
        spec_off = self._lint(
            "--checkers=schi,stk,bench,look,star,bazel,bzl,md,ruff,markdown_links"
        )
        self.assertEqual(spec_off.returncode, 0, spec_off.stdout + spec_off.stderr)

    def test_import_sorting_matches_lint_in_renamed_source_view(self) -> None:
        package = self.root / "blocks" / "example" / "measurements"
        package.mkdir(parents=True)
        module = package / "weights.py"
        module.write_text("LIMIT = 1\n")
        test = package / "weights_test.py"
        test.write_text(
            "from blocks.example.measurements.weights import LIMIT\n"
            "from blocks.example.measurements.weights_pb2 import Weights\n"
            "from ledare.quantity.quantity import Quantity\n"
            "import numpy as np\n\n"
            "EXAMPLE = (LIMIT, Weights, Quantity, np)\n"
        )
        self._fix()
        self.assertIn(
            "\n\nfrom blocks.example.measurements.weights import LIMIT\n",
            test.read_text(),
        )
        checked = self._run("check")
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        linted = self._lint(
            "--checkers=ruff",
            names=[str(file.relative_to(self.root)) for file in (module, test)],
        )
        self.assertEqual(linted.returncode, 0, linted.stdout + linted.stderr)

    def test_formats_can_be_disabled_individually(self) -> None:
        formats = {
            "schi",
            "stk",
            "spec",
            "bench",
            "look",
            "star",
            "py",
            "bazel",
            "bzl",
            "md",
        }
        for name in _FILES:
            kind = "bazel" if name.endswith(".bazel") else Path(name).suffix[1:]
            selection = ",".join(sorted(formats - {kind}))
            original = (self.root / name).read_bytes()
            for mode in ["check", "fix"]:
                with self.subTest(name=name, mode=mode):
                    result = self._run(mode, "--formatters=" + selection, name)
                    self.assertEqual(
                        result.returncode, 0, result.stdout + result.stderr
                    )
                    self.assertEqual((self.root / name).read_bytes(), original)
        checked = self._run("check", "--formatters=")
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)

    def test_lint_checkers_can_be_disabled_individually(self) -> None:
        self._fix()
        checks = {
            "schi",
            "stk",
            "spec",
            "bench",
            "look",
            "star",
            "bazel",
            "bzl",
            "md",
            "ruff",
            "markdown_links",
        }
        for name, original in _FILES.items():
            kind = "bazel" if name.endswith(".bazel") else Path(name).suffix[1:]
            if kind == "py":
                continue
            file = self.root / name
            canonical = file.read_bytes()
            file.write_text(original)
            with self.subTest(checker=kind):
                rejected = self._lint()
                self.assertNotEqual(rejected.returncode, 0, name)
                disabled = self._lint("--checkers=" + ",".join(sorted(checks - {kind})))
                self.assertEqual(
                    disabled.returncode, 0, disabled.stdout + disabled.stderr
                )
            file.write_bytes(canonical)
        for checker, name, invalid in [
            ("ruff", "example.py", '"""Example."""\n\nimport os\n'),
            ("markdown_links", "notes.md", "# Notes\n\n[missing](missing.py)\n"),
        ]:
            file = self.root / name
            canonical = file.read_bytes()
            file.write_text(invalid)
            rejected = self._lint()
            self.assertNotEqual(rejected.returncode, 0)
            disabled = self._lint("--checkers=" + ",".join(sorted(checks - {checker})))
            self.assertEqual(disabled.returncode, 0, disabled.stdout + disabled.stderr)
            file.write_bytes(canonical)
        for name in _FILES:
            (self.root / name).write_text("invalid { syntax")
        disabled = self._lint("--checkers=")
        self.assertEqual(disabled.returncode, 0, disabled.stdout + disabled.stderr)

    def test_invalid_data_is_not_overwritten(self) -> None:
        file = self.root / "bad.schi"
        original = b"schematic(parts={\n"
        file.write_bytes(original)
        for mode in ["check", "fix"]:
            result = self._run(mode, "bad.schi")
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(file.read_bytes(), original)

    def test_check_and_lint_do_not_enable_fixes_from_ruff_config(self) -> None:
        self._fix()
        (self.root / "pyproject.toml").write_text(
            '[tool.ruff]\nfix = true\n[tool.ruff.lint]\nselect = ["F", "I"]\n'
        )
        file = self.root / "example.py"
        original = '"""Example."""\n\nimport sys\nimport os\n'
        file.write_text(original)
        checked = self._run("check", file.name)
        self.assertNotEqual(checked.returncode, 0)
        self.assertEqual(file.read_text(), original)
        linted = self._lint()
        self.assertNotEqual(linted.returncode, 0)
        self.assertIn("F401", linted.stdout + linted.stderr)

    def test_git_exclusions_and_script_division(self) -> None:
        self._fix()
        (self.root / ".gitignore").write_text("hidden.schi\n")
        (self.root / ".gitattributes").write_text("generated.schi rules-lint-ignored\n")
        for name in ["hidden.schi", "generated.schi"]:
            (self.root / name).write_text("not a schematic\n")
        checked = self._run("check")
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        script = self.root / "division.stk.star"
        script.write_text(
            '"""A layout."""\n\ndef half(a):\n    """Half of `a`."""\n    return (a + 1) / 2\n'
        )
        fixed = self._run("fix", script.name)
        self.assertEqual(fixed.returncode, 0, fixed.stdout + fixed.stderr)
        self.assertIn(" / 2", script.read_text())
        checked = self._run("check", script.name)
        self.assertNotEqual(checked.returncode, 0)
        self.assertIn("integer-division", checked.stdout + checked.stderr)


if __name__ == "__main__":
    unittest.main()
