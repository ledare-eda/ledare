"""What drives a logic block's input in its activity (`@activity`), in its
use's place: no use states what drives its input, which a gate does, so the
bench drives it from copies of the gate that the input drives, in a chain
(`logic_driver`), the first taking the bench's ideal edge and the last
driving the input (`drive`), so that the block sees the edge of a gate that
gates drive (decisions/specs.md, "A logic block's activity drives its input
from gates, ..."; docs/proposals/done/signoff.md, step 7).

An ideal source holds its node at the rails, where a gate's output is kicked
past them through the overlap of its own transistors' gates, and the gate
that its output drives kicks it back; and its edge is the bench's, chosen
by hand. A copy of the gate that the input drives, a fanout of one, gives
the sharpest edge that a gate like it gives.

`COPIES` copies, the fewest after which one more moves what the block sees
by less than the tolerance to which its transient converges, and an even
number, so that the input rises when the bench's source does: the
inverter's README measures one to six ("Electromigration").

The chain is a module of its own, which a bench places once, so that a
testbench of a block driven by copies of itself places the block's module
once, as the electromigration and voltage checks require
(ledare/signoff/symmetry/operating_point.py)."""

from __future__ import annotations

from ledare.schematic.parts import IdealPart
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    ground,
    inp,
    out,
    supply,
)

# How many copies of the gate that the input drives drive it.
COPIES = 4


def logic_driver(gate: Block) -> Block:
    """`COPIES` copies of `gate`, a logic gate whose input is `a`, its
    output `y` and its supplies `vdd` and `vss`, each copy's output
    driving the next one's input: a module with the gate's ports, its `a`
    the first's and its `y` the last's."""
    netlist = Netlist()
    nets = ["a", *(f"n{k}" for k in range(1, COPIES)), "y"]
    for k in range(COPIES):
        netlist.add(f"X{k + 1}", gate, a=nets[k], y=nets[k + 1], vdd="vdd", vss="vss")
    return netlist.build(
        "logic_driver", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )


def drive(
    netlist: Netlist, name: str, source: IdealPart, net: str, gate: Block, vdd: str
) -> None:
    """Places `source`, the bench's ideal source `name`, on a net of its
    own, `<net>source`, against ground, and `logic_driver(gate)` from it to
    `net`, the block's input, on the supply `vdd`: a name of letters, as a
    drawing labels a net, so that a spec of data's fixture draws the same
    testbench (ledare/spec/runner builds the same chain, `driver(dut())`)."""
    driven = netlist.net(f"{net}source")
    netlist.add(name, source, p=driven, n=GROUND)
    netlist.add("XDRIVER", logic_driver(gate), a=driven, y=net, vdd=vdd, vss=GROUND)
