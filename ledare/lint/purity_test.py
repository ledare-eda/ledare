# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for the block code purity check."""

from __future__ import annotations

import unittest

from ledare.lint.purity import check_source, main


class PurityTest(unittest.TestCase):
    def test_clean_code(self) -> None:
        source = (
            "import math\n"
            "import numpy as np\n"
            "from ledare.schematic.schematic import GROUND, Netlist\n"
            "from ledare.schematic.intents import Symmetric, precise_match\n"
            "from blocks.inverter.inverter_pb2 import InverterParameters\n"
            "from ledare.spec.measurements import analysis\n"
            "from ledare.schematic import parts\n"
            "x = math.pi\n"
        )
        self.assertEqual(check_source(source, "block.py"), [])

    def test_the_layout_modules_are_refused(self) -> None:
        # Their Python is no block's: a block's layout is its stick diagram,
        # data, or its procedural layout, a script, never Python.
        for source in (
            "from ledare.layout.layout import Layout\n",
            "from ledare.layout.routing import lower\n",
            "import ledare.layout.routing\n",
            "from ledare.layout.routing.lowering import os\n",
        ):
            with self.subTest(source=source):
                self.assertTrue(check_source(source, "layout.py"))
        self.assertTrue(check_source("from pathlib import Path\n", "layout.py"))

    def test_the_description_loader(self) -> None:
        # The loader of a block's description reads files, and would let a
        # parent take a block's parameters around its `children`.
        why = (
            "(the loader of a block's description, which reads files; a parent "
            "names its children's targets (`children`), which fill in their "
            "fields)"
        )
        problems = check_source(
            "from ledare import block\n"
            "import ledare.block\n"
            "from ledare.block import load\n",
            "b.py",
        )
        self.assertEqual(
            problems,
            [
                f"b.py:1: block code may not import ledare.block {why}",
                f"b.py:2: block code may not import ledare.block {why}",
                f"b.py:3: block code may not import ledare.block.load {why}",
            ],
        )
        # The block's messages, and Ledare's, are fine.
        self.assertEqual(
            check_source(
                "from blocks.inverter.inverter_pb2 import InverterParameters\n"
                "from ledare.parameters_pb2 import MosfetSize\n",
                "b.py",
            ),
            [],
        )

    def test_forbidden_imports(self) -> None:
        problems = check_source("import os\nfrom subprocess import run\n", "b.py")
        self.assertEqual(
            problems,
            [
                "b.py:1: block code may not import os",
                "b.py:2: block code may not import subprocess.run",
            ],
        )

    def test_framework_internals(self) -> None:
        for name in ("root", "models_root", "mismatch_root"):
            with self.subTest(name=name):
                problems = check_source(f"from ledare.pdk.pdk import {name}\n", "b.py")
                self.assertIn("reading PDK files", problems[0])
                problems = check_source(
                    f"from ledare.pdk import pdk\nr = pdk.{name}(p)\n", "b.py"
                )
                self.assertIn("reading PDK files", problems[0])
        problems = check_source("import ledare.sim.kernel\n", "b.py")
        self.assertIn("may not import ledare.sim.kernel", problems[0])

    def test_simulation_execution_is_framework_owned(self) -> None:
        for source in (
            "from ledare.sim import kernel\n",
            "result = condition.simulator.run(bench, analyses)\n",
            "result = condition._simulator.run(bench, analyses)\n",
            "from ledare.spec.conditions import _monte_carlo_conditions\n",
            "from ledare.spec.stages import run\n",
        ):
            with self.subTest(source=source):
                self.assertTrue(check_source(source, "b.py"))
        self.assertEqual(
            check_source("from ledare.spec.conditions import monte_carlo\n", "b.py"),
            [],
        )

    def test_the_spec_library_is_no_block_codes(self) -> None:
        """A block's bench and spec are data, so its code imports neither
        the Python spec nor the loop of a pool's stages."""
        for module in ("ledare.spec.stages", "ledare.spec.spec"):
            with self.subTest(module=module):
                self.assertEqual(
                    check_source(f"import {module}\n", "b.py"),
                    [f"b.py:1: block code may not import {module}"],
                )

    def test_forbidden_names(self) -> None:
        problems = check_source("data = open('f').read()\n", "b.py")
        self.assertEqual(problems, ["b.py:1: block code may not use open (file I/O)"])

    def test_forbidden_names_as_class_fields_are_allowed(self) -> None:
        """Declaring and accessing a dataclass or class attribute named like a
        forbidden builtin (e.g. `input`, `open`) binds an attribute rather than
        reading the builtin, while reading the bare name is still refused."""
        source = (
            "from dataclasses import dataclass\n"
            "\n"
            "@dataclass\n"
            "class Read:\n"
            "    name: str\n"
            "    input: float\n"
            "    open: bool = False\n"
            "\n"
            "def f(level: float) -> float:\n"
            "    found = Read(name='a', input=level, open=True)\n"
            "    return found.input if found.open else 0.0\n"
        )
        self.assertEqual(check_source(source, "b.py", measurement=True), [])
        self.assertEqual(check_source(source, "b.py", measurement=False), [])
        self.assertEqual(
            check_source("x = input()\n", "b.py"),
            ["b.py:1: block code may not use input (reading input)"],
        )
        self.assertEqual(
            check_source("reader = input\n", "b.py"),
            ["b.py:1: block code may not use input (reading input)"],
        )
        self.assertEqual(
            check_source("class C:\n    open += trap\n", "b.py"),
            ["b.py:2: block code may not use open (file I/O)"],
        )
        self.assertEqual(
            check_source("class C:\n    open += trap\n", "b.py", measurement=True),
            ["b.py:2: block code may not use open (file I/O)"],
        )

    def test_from_parent_package(self) -> None:
        problems = check_source("from ledare.sim import kernel\n", "b.py")
        self.assertEqual(
            problems, ["b.py:1: block code may not import ledare.sim.kernel"]
        )

    def test_reexported_modules(self) -> None:
        problems = check_source("from ledare.spec.conditions import os\n", "b.py")
        self.assertIn("the operating system", problems[0])

    def test_outside_world_through_attributes(self) -> None:
        source = (
            "import numpy as np\n"
            "from ledare.pdk import pdk as pdk_lib\n"
            "a = np.loadtxt('x')\n"
            "b = pdk_lib.root(pdk_lib.load('sky130A'))\n"
        )
        problems = check_source(source, "b.py")
        self.assertEqual(len(problems), 3, problems)

    def test_layouts_are_written_by_the_framework(self) -> None:
        source = "from ledare.layout import gds\nlibrary.write_gds('x.gds')\n"
        self.assertEqual(
            check_source(source, "b.py"),
            [
                "b.py:1: block code may not import ledare.layout.gds",
                "b.py:2: block code may not use .write_gds (file I/O)",
            ],
        )

    def test_attributes_of_other_objects_are_fine(self) -> None:
        source = "x = self.load + bench.root + np.mean(y)\nimport numpy as np\n"
        self.assertEqual(check_source(source, "b.py"), [])

    def test_global_state(self) -> None:
        problems = check_source("def f() -> None:\n    global x\n", "b.py")
        self.assertIn("global state", problems[0])

    def test_a_measurement_type_calls_its_entry_point_last(self) -> None:
        """A type's module imports its interface, the figure that it shows,
        and its schemas, and calls `program.serve` in its
        `if __name__ == "__main__":` alone."""
        source = (
            "from ledare.spec.measurements import program\n"
            "from ledare.spec.measurements import figure\n"
            "from ledare.spec.measurements.figure import Figure\n"
            "from ledare.spec.measurements.measurement_type import Fixture\n"
            "from ledare.spec.measurements.roles_pb2 import Net\n"
            "from ledare.spec.measurements.library.amplifier_offset_pb2 import X\n"
            "class T:\n"
            "    pass\n"
            "if __name__ == '__main__':\n"
            "    program.serve(T())\n"
        )
        self.assertEqual(check_source(source, "t.py"), [])
        by_name = (
            "from ledare.spec.measurements.program import serve\n"
            "if __name__ == '__main__':\n"
            "    serve(T())\n"
        )
        self.assertEqual(check_source(by_name, "t.py"), [])

    def test_the_entry_point_is_called_nowhere_else(self) -> None:
        for source, words in (
            (
                "from ledare.spec.measurements import program\nprogram.serve(T())\n",
                "may call serve only in its",
            ),
            (
                "from ledare.spec.measurements import program\n"
                "if __name__ == '__main__':\n"
                "    program.respond(T(), r)\n",
                "may use ledare.spec.measurements.program only to call serve",
            ),
            (
                "from ledare.spec.measurements import program\n"
                "if __name__ == '__main__':\n"
                "    f = program.serve\n",
                "may call serve only in its",
            ),
            (
                "import ledare.spec.measurements.program\n",
                "import ledare.spec.measurements.program's serve by name",
            ),
            (
                "from ledare.spec.measurements import harness\n",
                "may not import ledare.spec.measurements.harness",
            ),
            (
                "from ledare.spec.measurements.protocol import fixture_of\n",
                "may not import ledare.spec.measurements.protocol.fixture_of",
            ),
        ):
            with self.subTest(source=source):
                problems = check_source(source, "t.py")
                self.assertTrue(any(words in p for p in problems), problems)

    def test_measurement_mode_allows_only_the_measurement_api(self) -> None:
        """In `--measurement` mode, a measurement type may import the public
        measurement API, `//ledare/quantity`, `circuit_pb2`, the library's
        shared helpers, `blocks`, and its own outside-
        `ledare` package; everything else of Ledare is refused."""
        allowed = (
            "import math\n"
            "import numpy as np\n"
            "from ledare.circuit import circuit_pb2\n"
            "from ledare.quantity.quantity import Quantity, value_in\n"
            "from ledare.spec.measurements import analysis, figure, program, roles_pb2\n"
            "from ledare.spec.measurements.measurement_type import Fixture, Op, Simulation\n"
            "from ledare.spec.measurements.library import comparator, gain\n"
            "from ledare.spec.measurements.library.amplifier_offset_pb2 import (\n"
            "    AmplifierOffsetParameters,\n"
            ")\n"
            "from framework_tests.public_api import helper\n"
            "from framework_tests.public_api.dc_offset_pb2 import DcOffsetParameters\n"
            "if __name__ == '__main__':\n"
            "    program.serve(T())\n"
        )
        self.assertEqual(
            check_source(
                allowed,
                "framework_tests/public_api/dc_offset.py",
                measurement=True,
                allowed_packages=("framework_tests.public_api",),
            ),
            [],
        )

    def test_measurement_mode_refuses_framework_and_block_only_imports(self) -> None:
        refused = (
            "from ledare.sim.kernel import execute\n",
            "from ledare.spec.conditions import Condition\n",
            "from ledare.pdk import pdk\n",
            "from ledare.schematic import parts\n",
            "from ledare.schematic.schematic import Block\n",
            "from ledare.schematic.intents import Symmetric\n",
            "from ledare import units\n",
            "from ledare.parameters_pb2 import MosfetSize\n",
            "from ledare.spec.measurements.framework import protocol\n",
            "from ledare.spec.measurements import harness\n",
            "from ledare.spec.measurements.protocol import pack\n",
            "from ledare.layout import layout\n",
            "from ledare import block\n",
        )
        for source in refused:
            with self.subTest(source=source):
                problems = check_source(source, "t.py", measurement=True)
                self.assertTrue(problems, f"expected refusal for {source!r}")

    def test_the_plots_reader_is_refused_imported_or_as_an_attribute(self) -> None:
        """The measurement API's reader of plots, `_plots`, which maps files,
        is refused imported from the package, from a module that imports
        it, as measurement_type does, and as an attribute of a module or of
        a value that holds it, as a Result does."""
        refused = (
            "from ledare.spec.measurements import _plots\n",
            "from ledare.spec.measurements.measurement_type import _plots\n",
            "from ledare.spec.measurements.measurement_type import _plots as p\n",
            "from ledare.spec.measurements import measurement_type\n"
            "measurement_type._plots.Plots([], [], in_place=True)\n",
            "import ledare.spec.measurements.measurement_type as m\n"
            "m._plots.Plots([], [], in_place=True)\n",
            "def f(results):\n    return results.sessions[0][0]._plots\n",
        )
        for source in refused:
            for measurement in (True, False):
                with self.subTest(source=source, measurement=measurement):
                    problems = check_source(source, "t.py", measurement=measurement)
                    self.assertTrue(
                        any("_plots" in problem for problem in problems), problems
                    )

    def test_measurement_mode_package_flag_cannot_open_ledare(self) -> None:
        """`--package` under `ledare/` allows only that package's direct
        generated `*_pb2` schema modules, never Ledare framework Python or
        subpackages."""
        import tempfile
        from contextlib import redirect_stdout
        from io import StringIO
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp:
            ok = Path(tmp) / "ok.py"
            ok.write_text(
                "from ledare.tests.public_measurement.case_pb2 import Case\n"
                "from ledare.tests.public_measurement import case_pb2\n"
            )
            printed = StringIO()
            with redirect_stdout(printed):
                rc = main(
                    [
                        "--measurement",
                        "--package=ledare/tests/public_measurement",
                        str(ok),
                    ]
                )
            self.assertEqual(rc, 0, printed.getvalue())

            bad = Path(tmp) / "bad.py"
            bad.write_text(
                "from ledare.spec.conditions import Condition\n"
                "from ledare.sim.kernel import execute\n"
                "from ledare.spec.measurements.framework import protocol\n"
                "from ledare.tests.public_measurement import unpassed_helper\n"
                "from ledare.tests.public_measurement.subpackage.schema_pb2 import Schema\n"
                "from ledare.tests.public_measurement.subpackage import other_pb2\n"
                "import ledare.tests.public_measurement.subpackage.third_pb2\n"
            )
            printed = StringIO()
            with redirect_stdout(printed):
                rc = main(
                    [
                        "--measurement",
                        "--package=ledare/spec",
                        "--package=ledare/tests/public_measurement",
                        str(bad),
                    ]
                )
            self.assertEqual(rc, 1)
            output = printed.getvalue()
            problem_lines = [
                line
                for line in output.splitlines()
                if "block code may not import" in line
            ]
            self.assertEqual(len(problem_lines), 7, output)
            for expected in (
                "ledare.spec.conditions",
                "ledare.sim.kernel",
                "ledare.spec.measurements.framework",
                "ledare.tests.public_measurement.unpassed_helper",
                "ledare.tests.public_measurement.subpackage.schema_pb2.Schema",
                "ledare.tests.public_measurement.subpackage.other_pb2",
                "ledare.tests.public_measurement.subpackage.third_pb2",
            ):
                self.assertIn(expected, output)

    def test_block_mode_still_refuses_quantity_pb2(self) -> None:
        """`ledare.quantity.quantity_pb2` is allowed in measurement mode only,
        keeping block-mode purity unchanged."""
        source = "from ledare.quantity import quantity_pb2\n"
        self.assertTrue(check_source(source, "block.py"))
        self.assertEqual(check_source(source, "m.py", measurement=True), [])


if __name__ == "__main__":
    unittest.main()
