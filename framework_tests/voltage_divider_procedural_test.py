"""The proposal's procedural layout of the voltage divider
(procedural/voltage_divider_procedural_layout.star, the script of
docs/proposals/procedural_layouts.md, "The format", as it gives it) run
through the host, `script_layout`, at the divider's two authored variants
on each PDK, against the graph that its authored construction's Python
writes (blocks/voltage_divider/voltage_divider_authored_layout.py).

The script states the Python's calls in their order, so their graphs are
the same, byte for byte, but for the pins' sources: the script's terminals
stand at the rows' pins of the row of resistors that it places, `chain`,
`chain.R0.a` and its tap's rail `chain.rail`, where the Python's, today,
stand at `Layout.resistors`' terminals, `R0.a` and `body`. Step 5a puts
the Python on a row of resistors (proposals/procedural_layouts.md, "The
voltage divider"), and then names them as the script does; until then the
test renames the Python's sources to the rows' before it compares, and
step 5a drops the renaming. The construction is the Python's `Design` of
`_chain_on_m1` or `_chain_on_m2`, without its lowering, which reads
neither the rows nor the layout.

    voltage_divider_procedural_test --script_layout=<rlocation>
        --script=<rlocation> --descriptors=<rlocation>
        --variant=<variant>:<pdk>:<parameters.txtpb>:<parameters.binpb>:<circuit>:<pdk descriptor> ...
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.voltage_divider import voltage_divider_authored_layout as authored
from blocks.voltage_divider.voltage_divider_layout import units
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare.layout.routing.authoring import Design
from ledare.layout.routing.graph_messages import message_of
from ledare.layout.routing.graph_pb2 import Graph
from ledare.layout.stick.expansion.expansion_pb2 import Expanded

_ARGUMENTS: argparse.Namespace


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _parameters(text: Path) -> VoltageDividerParameters:
    """The variant's parameters, as the build wrote them in text."""
    return text_format.Parse(text.read_text(), VoltageDividerParameters())


def _python(p: VoltageDividerParameters, pdk: str) -> Graph:
    """The graph that the Python's construction writes on `pdk`, its pins'
    sources the rows' names of the row of resistors' terminals, as step 5a
    is to name them."""
    names = units(p)
    pins = [f"{n}.{t}" for n in names for t in ("a", "b")] + ["body"]
    d = Design("divider")
    if pdk == "gf180mcuD":
        authored._chain_on_m2(d, p, names)
    else:
        authored._chain_on_m1(d, p, names, pins)
    graph = message_of(d.finish().graph())
    # The rows' names of the sources that `Layout.resistors` names today.
    rows = {pin: f"chain.{pin}" for pin in pins[:-1]} | {"body": "chain.rail"}
    for node in graph.nodes:
        if node.HasField("pin"):
            node.pin.source = rows[node.pin.source]
    return graph


def _script(files: list[Path], out: Path) -> Graph:
    """The graph that the script writes through the host, of the variant's
    parameters in text and in binary, its circuit and its PDK's
    descriptor, `files`."""
    text, binary, circuit, descriptor = files
    outputs = {
        name: out / f"{name}.binpb"
        for name in ("declarations", "rows-statements", "rows", "expanded")
    }
    command = [
        str(_runfile(_ARGUMENTS.script_layout)),
        f"--script={_runfile(_ARGUMENTS.script)}",
        "--name=voltage_divider_procedural_layout.star",
        f"--descriptors={_runfile(_ARGUMENTS.descriptors)}",
        f"--parameters-text={text}",
        f"--parameters={binary}",
        f"--circuit={circuit}",
        f"--pdk-descriptor={descriptor}",
        *(f"--{name}={path}" for name, path in outputs.items()),
        f"--text={out / 'expanded.txt'}",
    ]
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        raise AssertionError(
            f"script_layout exited {ran.returncode}:\n{ran.stdout}{ran.stderr}"
        )
    return Expanded.FromString(outputs["expanded"].read_bytes()).graph


class VoltageDividerProceduralTest(unittest.TestCase):
    def test_the_script_writes_the_pythons_graph(self) -> None:
        self.assertTrue(_ARGUMENTS.variant, "no --variant")
        for given in _ARGUMENTS.variant:
            variant, pdk, *paths = given.split(":")
            files = [_runfile(path) for path in paths]
            with (
                self.subTest(variant=variant, pdk=pdk),
                tempfile.TemporaryDirectory() as out,
            ):
                script = _script(files, Path(out))
                python = _python(_parameters(files[0]), pdk)
                self.assertTrue(script.nodes and script.segments and script.exports)
                self.assertEqual(
                    text_format.MessageToString(script),
                    text_format.MessageToString(python),
                )
                self.assertEqual(
                    script.SerializeToString(deterministic=True),
                    python.SerializeToString(deterministic=True),
                )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script_layout", required=True)
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--variant", action="append", default=[])
    _ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
