"""Tests for the block code purity check."""

from __future__ import annotations

import unittest

from ic.ledare.lint.purity import check_source


class PurityTest(unittest.TestCase):
    def test_clean_code(self) -> None:
        source = (
            "import math\n"
            "import numpy as np\n"
            "from ic.ledare.schematic.schematic import schematic\n"
            "from ic.ledare.schematic.intents import Symmetric, precise_match\n"
            "from ic.blocks.inverter.inverter_pb2 import InverterParameters\n"
            "from ic.ledare import analysis\n"
            "from ic.ledare.schematic import parts\n"
            "x = math.pi\n"
        )
        self.assertEqual(check_source(source, "block.py"), [])

    def test_public_routing_constructions_are_allowed(self) -> None:
        self.assertEqual(
            check_source(
                "from ic.ledare.layout.routing import Design, Path, lower\n",
                "layout.py",
            ),
            [],
        )
        self.assertTrue(
            check_source(
                "from ic.ledare.layout.routing.lowering import os\n", "layout.py"
            )
        )
        self.assertTrue(check_source("from pathlib import Path\n", "layout.py"))

    def test_the_pictures_package_is_allowed_but_not_paths_below_it(self) -> None:
        # Like the routing package: a dotted path into a module is refused;
        # the lint does not resolve names imported from the package itself.
        source = "from ic.ledare.layout.routing.pictures import expand, parse\n"
        self.assertEqual(check_source(source, "layout.py"), [])
        self.assertTrue(
            check_source(
                "from ic.ledare.layout.routing.pictures.picture import re\n",
                "layout.py",
            )
        )

    def test_parameters_libraries(self) -> None:
        # A block's parameters library reads files, and would let a parent
        # take a block's parameters around its `children`.
        why = (
            "(a block's parameters library, which reads files; a parent names "
            "its children's targets (`children`), which fill in their fields)"
        )
        problems = check_source(
            "from ic.blocks.inverter import inverter_parameters\n"
            "import ic.blocks.buffer.inverter_x3_parameters\n"
            "from ic.blocks.ota.ota_parameters import parameters\n",
            "b.py",
        )
        self.assertEqual(
            problems,
            [
                f"b.py:1: block code may not import ic.blocks.inverter."
                f"inverter_parameters {why}",
                f"b.py:2: block code may not import ic.blocks.buffer."
                f"inverter_x3_parameters {why}",
                f"b.py:3: block code may not import ic.blocks.ota.ota_parameters."
                f"parameters {why}",
            ],
        )
        # The block's messages, and Ledare's, are fine.
        self.assertEqual(
            check_source(
                "from ic.blocks.inverter.inverter_pb2 import InverterParameters\n"
                "from ic.ledare.parameters_pb2 import MosfetSize\n",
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
                problems = check_source(
                    f"from ic.ledare.pdk.pdk import {name}\n", "b.py"
                )
                self.assertIn("reading PDK files", problems[0])
                problems = check_source(
                    f"from ic.ledare.pdk import pdk\nr = pdk.{name}(p)\n", "b.py"
                )
                self.assertIn("reading PDK files", problems[0])
        problems = check_source("import ic.ledare.sim.netlister\n", "b.py")
        self.assertIn("may not import ic.ledare.sim.netlister", problems[0])

    def test_simulation_execution_is_framework_owned(self) -> None:
        for source in (
            "from ic.ledare.sim.simulator import _Simulator\n",
            "result = condition.simulator.run(bench, analyses)\n",
            "result = condition._simulator.run(bench, analyses)\n",
            "from ic.ledare.spec.conditions import _monte_carlo_conditions\n",
            "from ic.ledare.spec.preparation import prepare\n",
        ):
            with self.subTest(source=source):
                self.assertTrue(check_source(source, "b.py"))
        self.assertEqual(
            check_source(
                "from ic.ledare.spec.conditions import monte_carlo\nfrom ic.ledare.spec.bench import measurement, Simulation\n",
                "b.py",
            ),
            [],
        )

    def test_forbidden_names(self) -> None:
        problems = check_source("data = open('f').read()\n", "b.py")
        self.assertEqual(problems, ["b.py:1: block code may not use open (file I/O)"])

    def test_from_parent_package(self) -> None:
        problems = check_source("from ic.ledare.sim import netlister\n", "b.py")
        self.assertEqual(
            problems, ["b.py:1: block code may not import ic.ledare.sim.netlister"]
        )

    def test_reexported_modules(self) -> None:
        problems = check_source("from ic.ledare.spec.spec import os\n", "b.py")
        self.assertIn("the operating system", problems[0])

    def test_outside_world_through_attributes(self) -> None:
        source = (
            "import numpy as np\n"
            "from ic.ledare.pdk import pdk as pdk_lib\n"
            "a = np.loadtxt('x')\n"
            "b = pdk_lib.root(pdk_lib.load('sky130A'))\n"
        )
        problems = check_source(source, "b.py")
        self.assertEqual(len(problems), 3, problems)

    def test_layouts_are_written_by_the_framework(self) -> None:
        source = "from ic.ledare.layout import gds\nlibrary.write_gds('x.gds')\n"
        self.assertEqual(
            check_source(source, "b.py"),
            [
                "b.py:1: block code may not import ic.ledare.layout.gds",
                "b.py:2: block code may not use .write_gds (file I/O)",
            ],
        )

    def test_attributes_of_other_objects_are_fine(self) -> None:
        source = "x = self.load + bench.root + np.mean(y)\nimport numpy as np\n"
        self.assertEqual(check_source(source, "b.py"), [])

    def test_global_state(self) -> None:
        problems = check_source("def f() -> None:\n    global x\n", "b.py")
        self.assertIn("global state", problems[0])


if __name__ == "__main__":
    unittest.main()
