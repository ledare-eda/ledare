"""The double tail's construction as a procedural layout
(procedural/double_tail_procedural_layout.star, which holds the excerpts of
docs/proposals/procedural_layouts.md, "The format", as they stand there,
and the rest of the construction between them) run through the host,
`script_layout`, at the block's parameters on each PDK, with its dummy
switches and without them, and at the size variants that take the other
side of each of its choices by the sizes (`SIZES`, the variants check's),
against the graph that its authored construction's Python writes
(blocks/double_tail/double_tail_authored_layout.py, `_routing`): byte for
byte, as step 6a wrote the Python's orders from the top down and its
outputs' gates one bundle of each net's gate, as the script states them.

The Python's graph is its `Design`'s, on the rows that `place_double_tail`
places, without its lowering. The host is given the parameters and the
circuit that the Python's construction draws by, written here, as the
block declares no variant without its dummy switches.

    double_tail_procedural_test --script_layout=<rlocation> --script=<rlocation>
        --descriptors=<rlocation> --pdk=<pdk>:<pdk descriptor> ...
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

from blocks.double_tail import double_tail_parameters
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_authored_layout import _routing
from blocks.double_tail.double_tail_layout import place_double_tail
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare.layout.block_golden import CHANGES
from ledare.layout.layout import Layout
from ledare.layout.routing.graph_messages import message_of
from ledare.layout.routing.graph_pb2 import Graph
from ledare.layout.stick.expansion.expansion_pb2 import Expanded
from ledare.pdk import pdk as pdks

_ARGUMENTS: argparse.Namespace

# The parameters' message, which the head of their text names, as the build
# writes a block's.
_MESSAGE = "blocks.double_tail.DoubleTailParameters"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# The cases: the parameter files' sizes, with the dummy switches and without
# them, and by PDK the size variants of double_tail_authored_variants_check_test
# (a size field and a change of block_golden's, with the dummy switches or
# without them), which take the other side of each choice by the sizes that
# the parameter files' sizes take one side of.
SIZES: dict[str, list[tuple[str, str, bool]]] = {
    "gf180mcuD": [
        ("latch_p", "fingers*2", False),
        ("latch_p", "fingers*2", True),
        ("tail2", "fingers*2", False),
        ("tail1", "multiplier*2", False),
    ],
    "sky130A": [("tail2", "width*3/2", False)],
}


def _parameters(
    pdk: str, dummy_switches: bool, size: tuple[str, str] | None = None
) -> DoubleTailParameters:
    """The parameter file's, which state the dummy switches, or without
    them; with `size`, a size field changed as block_golden changes it."""
    p = double_tail_parameters.parameters(pdk)
    if size is not None:
        field, change = size
        CHANGES[change](getattr(p, field), pdks.load(pdk).grid_nm)
    if not dummy_switches:
        p.ClearField("dummy_switches")
    return p


def _branches(graph: Graph) -> set[str]:
    """The sides of the choices by the sizes that `graph` takes, as the
    variants check names them: a supply's m1 extension, the feedback's
    high branch fed from its lift on the axis side, and a ground joint off
    the axis."""
    found = set()
    for segment in graph.segments:
        if segment.name.endswith("rail_extension"):
            found.add("extension")
        if segment.name.endswith("feedback_high_feed") and segment.start.endswith(
            "feedback_high_lift"
        ):
            found.add("axis side")
        if "latch_n.supply" in segment.name and "input.rail" in segment.end:
            found.add("joints")
    return found


def _python(
    p: DoubleTailParameters, pdk: str, dummy_switches: bool
) -> tuple[Graph, bytes]:
    """The graph that the Python's construction writes on `pdk`, and the
    circuit of the schematic that it draws by, in binary."""
    process = pdks.load(pdk)
    layout = Layout(double_tail(p, process), process)
    native = place_double_tail(layout, dummy_switches)
    graph = message_of(_routing(layout, native, dummy_switches).graph())
    return graph, layout.schematic.package.SerializeToString()


def _script(
    p: DoubleTailParameters, circuit: bytes, descriptor: Path, out: Path
) -> Graph:
    """The graph that the script writes through the host, of the parameters
    `p`, written as the build writes a block's, the circuit `circuit` and
    the PDK's descriptor `descriptor`."""
    text = out / "parameters.txtpb"
    text.write_text(f"# proto-message: {_MESSAGE}\n" + text_format.MessageToString(p))
    binary = out / "parameters.binpb"
    binary.write_bytes(p.SerializeToString())
    schematic = out / "circuit.binpb"
    schematic.write_bytes(circuit)
    outputs = {
        name: out / f"{name}.binpb"
        for name in ("declarations", "rows-statements", "rows", "expanded")
    }
    command = [
        str(_runfile(_ARGUMENTS.script_layout)),
        f"--script={_runfile(_ARGUMENTS.script)}",
        "--name=double_tail_procedural_layout.star",
        f"--descriptors={_runfile(_ARGUMENTS.descriptors)}",
        f"--parameters-text={text}",
        f"--parameters={binary}",
        f"--circuit={schematic}",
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


class DoubleTailProceduralTest(unittest.TestCase):
    def test_the_script_writes_the_pythons_graph(self) -> None:
        self.assertTrue(_ARGUMENTS.pdk, "no --pdk")
        taken: set[str] = set()
        for given in _ARGUMENTS.pdk:
            pdk, descriptor = given.split(":")
            cases: list[tuple[tuple[str, str] | None, bool]] = [
                (None, True),
                (None, False),
                *(((field, change), dummies) for field, change, dummies in SIZES[pdk]),
            ]
            for size, dummy_switches in cases:
                with (
                    self.subTest(pdk=pdk, size=size, dummy_switches=dummy_switches),
                    tempfile.TemporaryDirectory() as out,
                ):
                    p = _parameters(pdk, dummy_switches, size)
                    python, circuit = _python(p, pdk, dummy_switches)
                    script = _script(p, circuit, _runfile(descriptor), Path(out))
                    self.assertTrue(script.nodes and script.correspondences)
                    self.assertEqual(
                        text_format.MessageToString(script),
                        text_format.MessageToString(python),
                    )
                    self.assertEqual(
                        script.SerializeToString(deterministic=True),
                        python.SerializeToString(deterministic=True),
                    )
                    taken |= _branches(script)
        # The script takes each side of each choice somewhere.
        self.assertEqual(taken, {"extension", "axis side", "joints"})


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script_layout", required=True)
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--pdk", action="append", default=[])
    _ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
