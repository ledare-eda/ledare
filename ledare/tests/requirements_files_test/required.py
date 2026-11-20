"""A block whose spec reads its requirements: a measurement's declaration
takes a level from them, and a test a limit (required.bench,
required.spec)."""

from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, inp, out

# The requirements' message, `Required`, which no parameter of the
# generator's brings: imported with the block's code, so that the program
# that builds the block under test knows it (ledare/spec/dut/dut.py,
# `requirements_class`).
from ledare.tests.requirements_files_test import required_pb2  # noqa: F401


@generator(
    parameters=NoParameters,
    ports=[inp("a", no_connect=True), out("y", no_connect=True)],
)
def required(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """No devices: two ports, which nothing in the module connects."""
