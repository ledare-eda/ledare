"""The comparators' library types, ComparatorCycles, ComparatorOffset and
RegenerationOffset, run as their programs on a latch of Ledare's own: a
StrongARM of eleven of gf180mcuD's core transistors, clocked at `_T`, its
outputs loaded, whose figures its circuit gives where it is symmetric, an
offset of 0, and where a source of a known voltage stands in series with
its positive input's gate, an offset of that voltage, negative, as the
gate sees the input that much higher. Its inputs are driven directly by
the sources, or, as a SAR's capacitor DAC drives them, through capacitors
whose bottom plates the sources drive: the offsets are in the inputs'
difference at the clock's edge either way.

Its three tests, six searches of two to four stages of four cycles, two
scans of twelve and a run of four, took 3.6 s alone and 7.0 s in a full
`bazel test //...`, which its size holds four times (its BUILD).
"""

from __future__ import annotations

import unittest

from google.protobuf.message import Message

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import (
    Block,
    Netlist,
    clock,
    ground,
    inp,
    out,
    supply,
)
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.comparator_offset_pb2 import (
    ComparatorOffsetParameters,
    ComparatorOffsetResult,
)
from ledare.spec.measurements.measured import measured
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.regeneration_offset_pb2 import (
    RegenerationOffsetParameters,
    RegenerationOffsetResult,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_lib.load("gf180mcuD")

_V = 3.3
_T = 5e-9
_EDGE = 0.02 * _T
_COMMON = 0.5 * _V
_LOAD = 10e-15
# The DAC's capacitors, and the resistors beside them, which set the inputs
# at DC: their time constant is thousands of periods.
_DAC = 1e-12
_LEAK = 100e6
# The source at the positive input's gate, which puts the offset 5 mV from
# zero, past the millivolt that the regeneration's stages are apart.
_GATE_SOURCE = 5e-3


def _latch() -> Block:
    """A StrongARM: an input pair to a tail that the clock turns on, each
    side's drain the source of a cross-coupled inverter's NMOS, the
    inverters' outputs the latch's, and four PMOS that pull the outputs
    and the pair's drains to the supply while the clock is low."""
    core = _PDK.device_class("core")
    length = units.nm(core.min_length_nm)

    def nmos(width: float) -> parts.Mosfet:
        return core.nmos(w=units.um(width), l=length)

    def pmos(width: float) -> parts.Mosfet:
        return core.pmos(w=units.um(width), l=length)

    netlist = Netlist()
    netlist.add("M0", nmos(4), d="tail", g="clk", s="vss", b="vss")
    netlist.add("M1", nmos(2), d="dip", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos(2), d="din", g="inn", s="tail", b="vss")
    netlist.add("M3", nmos(2), d="outn", g="outp", s="dip", b="vss")
    netlist.add("M4", nmos(2), d="outp", g="outn", s="din", b="vss")
    netlist.add("M5", pmos(2), d="outn", g="outp", s="vdd", b="vdd")
    netlist.add("M6", pmos(2), d="outp", g="outn", s="vdd", b="vdd")
    netlist.add("M7", pmos(1), d="outn", g="clk", s="vdd", b="vdd")
    netlist.add("M8", pmos(1), d="outp", g="clk", s="vdd", b="vdd")
    netlist.add("M9", pmos(1), d="dip", g="clk", s="vdd", b="vdd")
    netlist.add("M10", pmos(1), d="din", g="clk", s="vdd", b="vdd")
    return netlist.build(
        "latch",
        [
            inp("inp"),
            inp("inn"),
            clock("clk"),
            out("outp"),
            out("outn"),
            supply("vdd"),
            ground("vss"),
        ],
    )


def _clocked(*, dac: bool, gate_source: float = 0.0) -> Block:
    """The latch clocked without pause at `_T`, its inputs at `_COMMON`,
    driven directly or through the DAC's capacitors, its positive input's
    gate `gate_source` above its input."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add(
        "VCLK",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0.0,
                _V,
                delay_s=_T / 2,
                rise_s=_EDGE,
                fall_s=_EDGE,
                width_s=_T / 2 - _EDGE,
                period_s=_T,
            ),
        ),
        p="clk",
        n="gnd",
    )
    for side in ("p", "n"):
        driven = f"dac{side}" if dac else f"in{side}"
        netlist.add(f"VIN{side.upper()}", parts.vsource(_COMMON), p=driven, n="gnd")
        if dac:
            netlist.add(f"CD{side}", parts.capacitor(_DAC), a=driven, b=f"in{side}")
            netlist.add(f"RD{side}", parts.resistor(_LEAK), a=driven, b=f"in{side}")
        netlist.add(f"CL{side}", parts.capacitor(_LOAD), a=f"out{side}", b="gnd")
    netlist.add("VGATE", parts.vsource(gate_source), p="gate", n="inp")
    netlist.add(
        "DUT",
        _latch(),
        inp="gate",
        inn="inn",
        clk="clk",
        outp="outp",
        outn="outn",
        vdd="vdd",
        vss="gnd",
    )
    return netlist.build("clocked_latch", [ground("gnd")])


def _bound(parameters: Message) -> Message:
    """`parameters` with the roles that every type binds of the latch's
    fixture."""
    roles: dict[str, Message] = {
        "positive_source": Source(name="VINP"),
        "negative_source": Source(name="VINN"),
        "positive_input": Net(name="inp"),
        "negative_input": Net(name="inn"),
        "positive_output": Net(name="outp"),
        "negative_output": Net(name="outn"),
        "supply": Source(name="VDD"),
        "clock": Source(name="VCLK"),
    }
    for name, role in roles.items():
        getattr(parameters, name).CopyFrom(role)
    return parameters


def _regeneration(warm_up: int) -> RegenerationOffsetParameters:
    parameters = RegenerationOffsetParameters(
        span=Quantity(value=10e-3, unit="V"),
        step=Quantity(value=1e-3, unit="V"),
        centred=Quantity(value=50e-6, unit="V"),
        centrings=3,
        fraction=Quantity(value=0.05, unit="1"),
        warm_up=warm_up,
    )
    _bound(parameters)
    return parameters


class LatchTest(unittest.TestCase):
    def test_the_cycles_decide_their_inputs(self) -> None:
        """A millivolt of either sign, each decided, the outputs and the
        pair's drains reset to the supply between them, and each cycle's
        energy more than its load's C V^2."""
        sequence = [1e-3, -1e-3, -1e-3, 1e-3]
        parameters = ComparatorCyclesParameters(
            precharged=[Probe(name="DUT.dip"), Probe(name="DUT.din")],
            differences=[Quantity(value=d, unit="V") for d in sequence],
            commit_fraction=Quantity(value=0.1, unit="1"),
        )
        _bound(parameters)
        found = unpack(
            measured("comparator_cycles", parameters, _clocked(dac=False), _PDK),
            ComparatorCyclesResult,
        ).cycles
        for k, (cycle, difference) in enumerate(zip(found, sequence, strict=True)):
            with self.subTest(cycle=k):
                self.assertEqual(cycle.decision, 1 if difference > 0 else -1)
                self.assertTrue(cycle.decided)
                self.assertLess(value_in(cycle.decision_time, "s"), _T / 2)
                self.assertGreater(value_in(cycle.reset_low, "V"), 0.95 * _V)
                self.assertGreater(value_in(cycle.precharge_level, "V"), 0.95 * _V)
                # The inputs, driven directly, are the sources' difference.
                self.assertAlmostEqual(
                    value_in(cycle.input_at_edge, "V"), difference, delta=1e-12
                )
                if k > 0:
                    self.assertGreater(value_in(cycle.energy, "J"), _LOAD * _V**2)

    def test_the_offset_from_its_decisions(self) -> None:
        """Of 12 cycles 3 mV either way of 0, which the symmetric latch's
        decisions change between at its two middle inputs, 0 between them,
        and the latch with its gate's source between the two either side
        of the source's voltage, below 0."""
        parameters = ComparatorOffsetParameters(
            span=Quantity(value=3e-3, unit="V"), steps=12
        )
        _bound(parameters)
        step = 6e-3 / 11
        for source in (0.0, 2e-3):
            with self.subTest(gate_source=source):
                found = unpack(
                    measured(
                        "comparator_offset",
                        parameters,
                        _clocked(dac=False, gate_source=source),
                        _PDK,
                    ),
                    ComparatorOffsetResult,
                )
                self.assertLessEqual(
                    abs(value_in(found.offset, "V") + source), step / 2 + 1e-12
                )

    def test_the_offset_from_the_regeneration_s_start(self) -> None:
        """0 within a tenth of a microvolt for the symmetric latch, and the
        gate's source's voltage, negative, within 0.2 uV either way, of the
        inputs driven directly, each stage after a cycle at its highest
        input, and through the DAC, after one at its middle, where the
        DAC's top plates start."""
        for dac, warm_up in ((False, 1), (True, 0)):
            for source in (0.0, _GATE_SOURCE, -_GATE_SOURCE):
                with self.subTest(dac=dac, gate_source=source):
                    found = unpack(
                        measured(
                            "regeneration_offset",
                            _regeneration(warm_up),
                            _clocked(dac=dac, gate_source=source),
                            _PDK,
                        ),
                        RegenerationOffsetResult,
                    )
                    self.assertAlmostEqual(
                        value_in(found.offset, "V"),
                        -source,
                        delta=0.1e-6 if source == 0 else 0.2e-6,
                    )


if __name__ == "__main__":
    unittest.main()
