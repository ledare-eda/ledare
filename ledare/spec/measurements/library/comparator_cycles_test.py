# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""ComparatorCycles (comparator_cycles.py), run as its program on a fixture
of Ledare's own whose figures its circuit gives, and its refusals.

The fixture is a comparator of ideal parts. Its outputs are sources that
reset to `_V` and `_V - _DELTA`, and in each evaluation the side that
loses falls to ground over `_TAU`, or neither moves, as `_DECIDED` says,
so that each cycle's decision, its time and its reset levels follow from
the waveforms. Its inputs are the top plates of capacitors whose bottom
plates the sources drive, as a DAC's, so that a step reaches an input by
the capacitors' share, which the input at the edge reads, and `outn`
couples into `inn` through `_CK`, which the kickback reads. Its supply
draws through a resistor, and its clock and its complement each drive one,
so that a cycle's energy is the charge that each drives over the cycle at
the supply's voltage. A divider of the PDK's resistors is the block under
test, whose middle, at half its top's voltage within a percent, the
precharge level reads.
"""

from __future__ import annotations

import math
import unittest
from collections.abc import Sequence

import numpy as np
from google.protobuf.descriptor import Descriptor
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp
from ledare.spec.measurements import analysis
from ledare.spec.measurements import figure as figure_lib
from ledare.spec.measurements.figure_pb2 import CurveKind, Figure, Side
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.measured import divider, planned, shown
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.library import comparator
from ledare.spec.measurements.library.comparator_cycles import ComparatorCycles
from ledare.spec.measurements.library.comparator_cycles_pb2 import (
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Result, Results
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source
from ledare.spec.measurements.testing import testing

_PDK = pdk_testing.load("gf180mcuD")

_V = 2.0
_T = 10e-9
_EDGE = 0.02 * _T
_COMMON = 1.0
# The outputs' reset levels, `_V` and `_V - _DELTA`, and how long the side
# that loses takes to fall to ground.
_DELTA = 0.05
_TAU = _T / 4
# Each cycle's sources' difference, the second and the third alike, and
# how its outputs decide.
_DIFFERENCES = (1e-3, -1e-3, -1e-3, 0.5e-3)
_DECIDED = (1, -1, 0, 1)
# The DAC's capacitors, from each source to its input and from the input to
# ground, and from outn to inn; the resistors beside the first, which set
# the inputs at DC.
_CA = 1e-12
_CB = 1e-12
_CK = 0.1e-12
_RD = 1e12
# The supply's load, and each clock's.
_RS = 10e3
_RC = 20e3
_RB = 40e3

# Where each cycle's evaluation starts, the clock's rising edge.
_STARTS = [_T / 2 + k * _T for k in range(len(_DIFFERENCES))]


def _outputs() -> tuple[list[tuple[float, float]], list[tuple[float, float]]]:
    """outp's and outn's waveforms: at their reset levels, `_V` and `_V -
    _DELTA`, but in each evaluation that decides, where the side that
    loses falls to ground over `_TAU` from the clock's rising edge, stays
    there until the clock starts to fall, and rises back over its edge."""
    reset = {"p": _V, "n": _V - _DELTA}
    points: dict[str, list[tuple[float, float]]] = {
        "p": [(0.0, _V)],
        "n": [(0.0, _V - _DELTA)],
    }
    for start, decided in zip(_STARTS, _DECIDED, strict=True):
        if decided == 0:
            continue
        loser = "n" if decided > 0 else "p"
        level = reset[loser]
        fall = start + _T / 2
        points[loser] += [
            (start, level),
            (start + _TAU, 0.0),
            (fall, 0.0),
            (fall + _EDGE, level),
        ]
    return points["p"], points["n"]


def _clock(
    initial: float,
    pulsed: float,
    *,
    edge: float = _EDGE,
    width: float = _T / 2 - _EDGE,
) -> parts.IdealPart:
    """A clock of `_T`, rising half a period in over `edge`, high for
    `width`: by default falling at the period's end."""
    return parts.vsource(
        initial,
        transient=parts.pulse(
            initial,
            pulsed,
            delay_s=_T / 2,
            rise_s=edge,
            fall_s=edge,
            width_s=width,
            period_s=_T,
        ),
    )


def _comparator(clock: parts.IdealPart | None = None, *, direct: bool = False) -> Block:
    """The ideal comparator (the module's docstring), its clock `clock`
    where it is given, and its inputs driven directly by `VINP`/`VINN` where
    `direct` is True (leaving kickback identically zero)."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add("RS", parts.resistor(_RS), a="vdd", b="gnd")
    netlist.add("VCLK", clock or _clock(0.0, _V), p="clk", n="gnd")
    netlist.add("RC", parts.resistor(_RC), a="clk", b="gnd")
    netlist.add("VCLKB", _clock(_V, 0.0), p="clkb", n="gnd")
    netlist.add("RB", parts.resistor(_RB), a="clkb", b="gnd")
    for side in ("p", "n"):
        driven = f"in{side}" if direct else f"dac{side}"
        netlist.add(f"VIN{side.upper()}", parts.vsource(_COMMON), p=driven, n="gnd")
        if not direct:
            netlist.add(f"CA{side}", parts.capacitor(_CA), a=driven, b=f"in{side}")
            netlist.add(f"RD{side}", parts.resistor(_RD), a=driven, b=f"in{side}")
            netlist.add(f"CB{side}", parts.capacitor(_CB), a=f"in{side}", b="gnd")
    if not direct:
        netlist.add("CK", parts.capacitor(_CK), a="outn", b="inn")
    outp, outn = _outputs()
    netlist.add("VOUTP", parts.vsource(_V, transient=outp), p="outp", n="gnd")
    netlist.add("VOUTN", parts.vsource(_V - _DELTA, transient=outn), p="outn", n="gnd")
    netlist.add("VTOP", parts.vsource(_V), p="top", n="gnd")
    netlist.add("DUT", divider(_PDK), top="top", bottom="gnd")
    return netlist.build("ideal_comparator", [ground("gnd")])


def _parameters(
    differences: Sequence[float] = _DIFFERENCES, **changed: object
) -> ComparatorCyclesParameters:
    parameters = ComparatorCyclesParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_input=Net(name="inp"),
        negative_input=Net(name="inn"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        supply=Source(name="VDD"),
        clock=Source(name="VCLK"),
        other_clocks=[Source(name="VCLKB")],
        precharged=[Probe(name="DUT/mid")],
        differences=[Quantity(value=d, unit="V") for d in differences],
        commit_fraction=Quantity(value=0.1, unit="1"),
    )
    for name, value in changed.items():
        assert isinstance(value, Message)
        getattr(parameters, name).CopyFrom(value)
    return parameters


def _quantity_paths(descriptor: Descriptor) -> set[str]:
    """Every singular or single-collection `ledare.Quantity` field path of
    `descriptor`."""
    found: set[str] = set()
    for field in descriptor.fields:
        if field.message_type is None:
            continue
        if field.message_type.GetOptions().map_entry:
            value = field.message_type.fields_by_name["value"]
            if value.message_type is None:
                continue
            if value.message_type.full_name == "ledare.Quantity":
                found.add(field.name)
            else:
                for sub in value.message_type.fields:
                    if (
                        sub.message_type is not None
                        and sub.message_type.full_name == "ledare.Quantity"
                    ):
                        found.add(f"{field.name}.{sub.name}")
        elif field.message_type.full_name == "ledare.Quantity":
            found.add(field.name)
        elif field.is_repeated:
            for sub in field.message_type.fields:
                if (
                    sub.message_type is not None
                    and sub.message_type.full_name == "ledare.Quantity"
                ):
                    found.add(f"{field.name}.{sub.name}")
    return found


def _charge(
    initial: float,
    pulsed: float,
    ohms: float,
    from_s: float,
    to_s: float,
) -> float:
    """The charge that a clock of `initial` and `pulsed` drives into a
    resistor of `ohms` from `from_s` to `to_s`, of its corners' waveform,
    which the trapezoidal rule integrates exactly."""
    times = [0.0]
    levels = [initial]
    for k in range(len(_STARTS) + 1):
        rise = _T / 2 + k * _T
        times += [rise, rise + _EDGE, rise + _T / 2, rise + _T / 2 + _EDGE]
        levels += [initial, pulsed, pulsed, initial]
    volts = np.asarray(levels)
    return analysis.integral(times, volts / ohms, from_s, to_s)


def _synthetic_fixture() -> Fixture:
    """An ideal comparator fixture with three internal subblock nodes for
    in-memory `extract` and `show` edge-case tests."""
    sub = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    sub.add("R1", parts.resistor(1e3), a="top", b="n1")
    sub.add("R2", parts.resistor(1e3), a="n1", b="n2")
    sub.add("R3", parts.resistor(1e3), a="n2", b="n3")
    sub.add("R4", parts.resistor(1e3), a="n3", b="bottom")
    dut = sub.build("sub", [inp("top"), ground("bottom")])

    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add("VCLK", _clock(0.0, _V), p="clk", n="gnd")
    netlist.add("VINP", parts.vsource(_COMMON), p="inp", n="gnd")
    netlist.add("VINN", parts.vsource(_COMMON), p="inn", n="gnd")
    netlist.add("RO1", parts.resistor(1e3), a="outp", b="gnd")
    netlist.add("RO2", parts.resistor(1e3), a="outn", b="gnd")
    netlist.add("DUT", dut, top="vdd", bottom="gnd")
    built = netlist.build("synthetic_comparator", [ground("gnd")])
    return Fixture(
        fixture_view(
            fixture_proto(built),
            _PDK,
            ("DUT/n1", "DUT/n2", "DUT/n3"),
        )
    )


def _synthetic_result(t: np.ndarray, vectors: dict[str, np.ndarray]) -> Result:
    """Wraps synthetic transient arrays as an API `Result`."""
    voltages: dict[str, np.ndarray] = {}
    currents: dict[str, np.ndarray] = {}
    probes: dict[tuple[str, str], np.ndarray] = {}
    for key, values in vectors.items():
        if key.startswith("v(xdut.") and key.endswith(")"):
            probes[("DUT", key[7:-1])] = values
        elif key.startswith("v(") and key.endswith(")"):
            voltages[key[2:-1]] = values
        elif key.startswith("i(v") and key.endswith(")"):
            currents[key[3:-1].upper()] = values
        else:
            raise ValueError(f"unexpected synthetic vector {key!r}")
    return Result(
        testing.analysis_result(
            ground="gnd",
            sweep=t,
            voltages=voltages,
            currents=currents,
            probes=probes,
        ),
        plots=testing.plot_reader(),
    )


def _synthetic_results(t: np.ndarray, vectors: dict[str, np.ndarray]) -> Results:
    """Wraps synthetic transient arrays as one-session `Results`."""
    return Results(sessions=((_synthetic_result(t, vectors),),))


def _synthetic_parameters(
    differences: Sequence[float], precharged: Sequence[str] = ()
) -> ComparatorCyclesParameters:
    return ComparatorCyclesParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_input=Net(name="inp"),
        negative_input=Net(name="inn"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        supply=Source(name="VDD"),
        clock=Source(name="VCLK"),
        precharged=[Probe(name=p) for p in precharged],
        differences=[Quantity(value=d, unit="V") for d in differences],
        commit_fraction=Quantity(value=0.1, unit="1"),
    )


class ComparatorCyclesTest(unittest.TestCase):
    def test_the_cycles_of_the_ideal_comparator(self) -> None:
        packed, figure = shown("comparator_cycles", _parameters(), _comparator(), _PDK)
        result = unpack(packed, ComparatorCyclesResult)
        found = result.cycles
        self.assertEqual(len(found), len(_DIFFERENCES))
        # The share of a step that reaches each input, and of outn's fall
        # that reaches inn.
        positive_share = _CA / (_CA + _CB)
        negative_share = _CA / (_CA + _CB + _CK)
        kicked = _CK / (_CA + _CB + _CK)
        first = _DIFFERENCES[0]
        for k, (cycle, difference, decided, start) in enumerate(
            zip(found, _DIFFERENCES, _DECIDED, _STARTS, strict=True)
        ):
            with self.subTest(cycle=k):
                self.assertEqual(value_in(cycle.input_difference, "V"), difference)
                self.assertEqual(cycle.decision, decided)
                # Whether it decided its input's sign: the undecided third
                # cycle didn't, each other did.
                self.assertEqual(
                    cycle.decided, decided == (1 if difference > 0 else -1)
                )
                self.assertEqual(cycle.decided, k != 2)
                self.assertEqual(value_in(cycle.reset_high, "V"), _V)
                self.assertAlmostEqual(
                    value_in(cycle.reset_low, "V"), _V - _DELTA, delta=1e-12
                )
                self.assertAlmostEqual(
                    value_in(cycle.precharge_level, "V") / (_V / 2), 1, delta=0.01
                )
                # Each input steps from its DC value by its share of its
                # source's step from the first cycle's.
                at_edge = (
                    positive_share * (difference - first) / 2
                    + negative_share * (difference - first) / 2
                    + first
                )
                self.assertAlmostEqual(
                    value_in(cycle.input_at_edge, "V"), at_edge, delta=1e-9
                )
                if decided > 0:
                    # outn falls from its reset level: the outputs are half
                    # the supply apart, and a tenth of it, the commit, when
                    # it has fallen so far, which inn follows by its share.
                    fallen = _TAU * (_V / 2 - _DELTA) / (_V - _DELTA)
                    kickback = (0.1 * _V - _DELTA) * kicked
                elif decided < 0:
                    # outp falls from the supply: their difference passes
                    # 0 on its way to half the supply below it.
                    fallen = _TAU * (_DELTA + _V / 2) / _V
                    kickback = 0.0
                else:
                    fallen = float("inf")
                    kickback = 0.0
                self.assertAlmostEqual(
                    value_in(cycle.decision_time, "s"),
                    fallen - _EDGE / 2,
                    delta=1e-18,
                )
                self.assertAlmostEqual(
                    value_in(cycle.kickback, "V"), kickback, delta=1e-9
                )
                energy = _V * (
                    _V / _RS * _T
                    + _charge(0.0, _V, _RC, start - _T / 2, start + _T / 2)
                    + _charge(_V, 0.0, _RB, start - _T / 2, start + _T / 2)
                )
                self.assertEqual(cycle.energy.unit, "J")
                self.assertAlmostEqual(
                    value_in(cycle.energy, "J") / energy, 1, delta=1e-9
                )
                # The second cycle's input repeats in the third: its
                # residual, what the third finds left of it, is nothing.
                self.assertEqual(cycle.HasField("residual"), k == 1)
                if k == 1:
                    self.assertAlmostEqual(value_in(cycle.residual, "V"), 0, delta=1e-9)
                    self.assertEqual(
                        value_in(cycle.residual_magnitude, "V"),
                        abs(value_in(cycle.residual, "V")),
                    )
        # The residuals by cycle: the second's, whose input the third
        # repeats, by its position, and none of the others', whose next
        # inputs differ, or which have none after them.
        self.assertEqual(list(result.residuals), ["1"])
        self.assertEqual(result.residuals["1"], found[1].residual)
        self._assert_cycles_figure(result, figure)

    def test_a_cycle_without_precharged_nets_has_no_precharge_level(self) -> None:
        """Without precharged probes there is no precharge_level and no
        precharged panel or place; without repeating inputs there are no
        residuals and the figure stays valid."""
        parameters = _parameters(differences=(1e-3, -1e-3))
        del parameters.precharged[:]
        packed, figure = shown("comparator_cycles", parameters, _comparator(), _PDK)
        result = unpack(packed, ComparatorCyclesResult)
        self.assertEqual(len(result.cycles), 2)
        self.assertEqual(dict(result.residuals), {})
        for cycle in result.cycles:
            self.assertFalse(cycle.HasField("precharge_level"))
        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 4)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [
                ("cycles.decision_time", 0, Side.X),
                ("cycles.reset_high", 1, Side.Y),
                ("cycles.reset_low", 1, Side.Y),
                ("cycles.kickback", 2, Side.Y),
                ("cycles.energy", 3, Side.Y),
            ],
        )
        self.assertNotIn("precharge_level", figure.caption)

    def test_show_omits_kickback_panel_when_all_cycles_have_zero_kickback(
        self,
    ) -> None:
        """When ideal voltage sources drive the inputs directly, every cycle's
        kickback is zero, so the kickback panel, place and caption clause are
        omitted and the remaining panels keep their full waveforms."""
        packed, figure = shown(
            "comparator_cycles",
            _parameters(differences=(1e-3, -1e-3)),
            _comparator(direct=True),
            _PDK,
        )
        result = unpack(packed, ComparatorCyclesResult)
        self.assertTrue(all(value_in(c.kickback, "V") == 0.0 for c in result.cycles))
        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 4)
        self.assertEqual(
            [(p.y.label, p.y.unit) for p in figure.panels],
            [
                ("output separation", "V"),
                ("outputs", "V"),
                ("lowest precharged net", "V"),
                ("energy taken", "J"),
            ],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [
                ("cycles.decision_time", 0, Side.X),
                ("cycles.reset_high", 1, Side.Y),
                ("cycles.reset_low", 1, Side.Y),
                ("cycles.precharge_level", 2, Side.Y),
                ("cycles.energy", 3, Side.Y),
            ],
        )
        self.assertNotIn("kickback", figure.caption)
        self.assertIn("first rising crossing of half the supply", figure.caption)
        self.assertNotIn("initial operating point", figure.caption)
        self.assertNotIn("previous decision", figure.caption)
        # Completeness: cycles.kickback is placed only where some cycle's is nonzero.
        unplaced = {
            **_ALWAYS_UNPLACED,
            "cycles.kickback": (
                "placed only where some cycle's kickback is nonzero; omitted "
                "when every cycle's is zero (ideally driven inputs)"
            ),
        }
        descriptor = result.DESCRIPTOR
        assert descriptor is not None
        self.assertEqual(
            _quantity_paths(descriptor) - {f.field for f in figure.fields},
            set(unplaced),
        )

    def test_its_transient_s_step_and_integration(self) -> None:
        """A 400th of the clock's period by the trapezoidal rule where its
        parameters state neither, as a spec measures; a finer step of its
        own and Gear's integration, as a script refines them; and a step of
        0 s refused."""
        differences = (1e-3, -1e-3)
        refined = _parameters(differences, max_step=Quantity(value=_T / 1600, unit="s"))
        refined.gear = True
        # A transient's commands as a deck writes them: the default
        # tolerance, the truncation-error factor, the method and the
        # analysis, each number as Python spells the float.
        cases = [
            (
                _parameters(differences),
                "option reltol=1e-3\noption trtol=1\noption method=trap\n"
                f"tran {_T / 400!r} {2 * _T!r} 0 {_T / 400!r}",
            ),
            (
                refined,
                "option reltol=1e-3\noption trtol=1\noption method=gear\n"
                f"tran {_T / 1600!r} {2 * _T!r} 0 {_T / 1600!r}",
            ),
        ]
        for parameters, transient in cases:
            with self.subTest(gear=parameters.gear):
                response = planned("comparator_cycles", parameters, _comparator(), _PDK)
                (simulation,) = response.planned.simulations
                deck = measured.alone(simulation, _PDK).request.deck
                self.assertIn(f"\n{transient}\n", deck)
        stalled = _parameters(differences, max_step=Quantity(value=0.0, unit="s"))
        response = planned("comparator_cycles", stalled, _comparator(), _PDK)
        self.assertIn("a transient's step of 0 s", response.error)

    def test_what_it_refuses(self) -> None:
        """No cycles, a commit past a decision's half of the supply, and a
        clock that isn't a pulse rising half a period in."""
        cases = [
            (_parameters(differences=()), "no cycles"),
            (
                _parameters(commit_fraction=Quantity(value=0.5, unit="1")),
                "a commit at 0.5 of the supply",
            ),
            (_parameters(clock=Source(name="VDD")), "is no pulse"),
            (_parameters(clock=Source(name="VCLKB")), "pulses from 2 V to 0 V"),
        ]
        for parameters, message in cases:
            with self.subTest(message=message):
                response = planned("comparator_cycles", parameters, _comparator(), _PDK)
                self.assertIn(message, response.error)

    def test_a_clock_whose_readings_stand_outside_its_periods_is_refused(
        self,
    ) -> None:
        """A clock of 10 ns that rises at 5 ns over 0.2 ns and stays high
        for 8 ns, which a cycle's transient of 10 ns would end before its
        outputs are read, at 13 ns, and one whose edges, 3 ns, are longer
        than a quarter of its period, in which the inputs wouldn't settle
        while it is low."""
        cases = [
            (
                _clock(0.0, _V, width=8e-9),
                "the fixture's clock VCLK falls 1.32e-08 s into its period of 1e-08 s",
            ),
            (
                _clock(0.0, _V, edge=3e-9, width=_T / 2 - 3e-9),
                "the fixture's clock VCLK's edges of 3e-09 s are longer than a quarter",
            ),
        ]
        for clock, message in cases:
            with self.subTest(message=message):
                response = planned(
                    "comparator_cycles",
                    _parameters(differences=(1e-3,)),
                    _comparator(clock),
                    _PDK,
                )
                self.assertIn(message, response.error)

    def test_a_reading_past_the_transient_s_end_is_refused(self) -> None:
        """A transient of two cycles' fixture that ends before the second
        cycle's outputs are read, rather than its last sample's value read
        in their place."""
        fixture = Fixture(fixture_view(fixture_proto(_comparator()), _PDK))
        timing = comparator.clock(fixture, Source(name="VCLK"))
        t = np.linspace(0.0, 1.5 * _T, 301)
        result = _synthetic_result(
            t,
            {
                "v(outp)": _V + 0 * t,
                "v(outn)": 0 * t,
            },
        )
        reading = comparator.Reading(
            positive_output=Net(name="outp"),
            negative_output=Net(name="outn"),
            timing=timing,
            supply=_V,
        )
        with self.assertRaisesRegex(ValueError, "the transient ends at 1.5e-08 s"):
            comparator.decisions(result, fixture, reading, 2)

    def _assert_cycles_figure(
        self, result: ComparatorCyclesResult, figure: Figure
    ) -> None:
        """The figure overlays every cycle on time from the middle of the
        clock's rising edge, places each plotted collection quantity on its
        axis, omits the decision_time marker for the undecided cycle, and
        puts every marker on its cycle's curve."""
        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 5)
        self.assertEqual(
            [(p.x.label, p.x.unit, p.y.label, p.y.unit) for p in figure.panels],
            [
                ("time from clock rise", "s", "output separation", "V"),
                ("time from clock rise", "s", "outputs", "V"),
                ("time from clock rise", "s", "lowest precharged net", "V"),
                ("time from clock rise", "s", "input kickback", "V"),
                ("time from clock rise", "s", "energy taken", "J"),
            ],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [
                ("cycles.decision_time", 0, Side.X),
                ("cycles.reset_high", 1, Side.Y),
                ("cycles.reset_low", 1, Side.Y),
                ("cycles.precharge_level", 2, Side.Y),
                ("cycles.kickback", 3, Side.Y),
                ("cycles.energy", 4, Side.Y),
            ],
        )
        p_sep, p_out, p_pre, p_kb, p_en = figure.panels
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_sep.references],
            [(Side.Y, _V / 2, "half supply"), (Side.X, 0.0, "clock edge")],
        )
        cycle_start_rel = -(_T / 2 + _EDGE / 2)
        cycle_end_rel = _T / 2 - _EDGE / 2
        reset_end_rel = -1.5 * _EDGE

        # Every curve on every panel is keyed to cycles and is a continuous line.
        for panel in figure.panels:
            for curve in panel.curves:
                self.assertEqual(curve.kind, CurveKind.CURVE_KIND_UNSPECIFIED)
                self.assertEqual(curve.collection, "cycles")
                self.assertTrue(curve.HasField("key"))

        # Panel 0: output separation; cycle 2 never decides so it has no marker.
        sep_by_key = {c.key: c for c in p_sep.curves}
        sep_markers = {m.key: m for m in p_sep.markers}
        self.assertEqual(sorted(sep_markers), ["0", "1", "3"])
        self.assertTrue(
            all(
                y < _V / 2
                for x, y in zip(sep_by_key["2"].x, sep_by_key["2"].y, strict=True)
                if x >= -_EDGE / 2
            )
        )
        for k, cycle in enumerate(result.cycles):
            key = str(k)
            curve = sep_by_key[key]
            self.assertAlmostEqual(curve.x[0], cycle_start_rel, delta=1e-18)
            self.assertAlmostEqual(curve.x[-1], cycle_end_rel, delta=1e-18)
            dt = value_in(cycle.decision_time, "s")
            if math.isfinite(dt):
                mk = sep_markers[key]
                self.assertEqual(mk.field, "cycles.decision_time")
                self.assertAlmostEqual(mk.x, dt, delta=1e-18)
                self.assertAlmostEqual(mk.y, _V / 2, delta=1e-12)
                self.assertAlmostEqual(
                    float(np.interp(mk.x, curve.x, curve.y)), mk.y, delta=1e-9
                )

        # Panel 1: both outputs per cycle, outp emitted first for hover readout.
        out_by_key: dict[str, list[tuple[str, Sequence[float], Sequence[float]]]] = {}
        for curve in p_out.curves:
            out_by_key.setdefault(curve.key, []).append((curve.name, curve.x, curve.y))
        out_markers = {(m.field, m.key): m for m in p_out.markers}
        for k, cycle in enumerate(result.cycles):
            key = str(k)
            names = [name for name, _, _ in out_by_key[key]]
            self.assertEqual(names, ["outp", "outn"])
            vals_at_reset = [
                float(np.interp(reset_end_rel, xs, ys)) for _, xs, ys in out_by_key[key]
            ]
            hi_mk = out_markers[("cycles.reset_high", key)]
            lo_mk = out_markers[("cycles.reset_low", key)]
            self.assertAlmostEqual(hi_mk.x, reset_end_rel, delta=1e-18)
            self.assertAlmostEqual(lo_mk.x, reset_end_rel, delta=1e-18)
            self.assertAlmostEqual(
                hi_mk.y, value_in(cycle.reset_high, "V"), delta=1e-12
            )
            self.assertAlmostEqual(lo_mk.y, value_in(cycle.reset_low, "V"), delta=1e-12)
            self.assertAlmostEqual(hi_mk.y, max(vals_at_reset), delta=1e-9)
            self.assertAlmostEqual(lo_mk.y, min(vals_at_reset), delta=1e-9)

        # Panel 2: precharged net per cycle.
        pre_by_key = {c.key: c for c in p_pre.curves}
        pre_markers = {m.key: m for m in p_pre.markers}
        for k, cycle in enumerate(result.cycles):
            key = str(k)
            curve = pre_by_key[key]
            mk = pre_markers[key]
            self.assertEqual(mk.field, "cycles.precharge_level")
            self.assertAlmostEqual(mk.x, reset_end_rel, delta=1e-18)
            self.assertAlmostEqual(
                mk.y, value_in(cycle.precharge_level, "V"), delta=1e-12
            )
            self.assertAlmostEqual(
                float(np.interp(mk.x, curve.x, curve.y)), mk.y, delta=1e-9
            )

        # Panel 3: pre-commit kickback magnitude, starting at 0 at the rising edge.
        kb_by_key = {c.key: c for c in p_kb.curves}
        kb_markers = {m.key: m for m in p_kb.markers}
        for k, cycle in enumerate(result.cycles):
            key = str(k)
            curve = kb_by_key[key]
            mk = kb_markers[key]
            self.assertEqual(mk.field, "cycles.kickback")
            self.assertAlmostEqual(curve.x[0], -_EDGE / 2, delta=1e-18)
            self.assertAlmostEqual(curve.y[0], 0.0, delta=1e-15)
            self.assertAlmostEqual(mk.y, value_in(cycle.kickback, "V"), delta=1e-12)
            self.assertAlmostEqual(max(curve.y), mk.y, delta=1e-12)
            self.assertAlmostEqual(
                float(np.interp(mk.x, curve.x, curve.y)), mk.y, delta=1e-12
            )

        # Panel 4: running energy over each cycle ending at extract's energy,
        # matching the fixture's analytical supply + clocks integral at every
        # interior sample as well as the ends.
        en_by_key = {c.key: c for c in p_en.curves}
        en_markers = {m.key: m for m in p_en.markers}
        for k, (cycle, start) in enumerate(zip(result.cycles, _STARTS, strict=True)):
            key = str(k)
            curve = en_by_key[key]
            mk = en_markers[key]
            energy = value_in(cycle.energy, "J")
            self.assertEqual(mk.field, "cycles.energy")
            self.assertGreater(len(curve.x), 10)
            self.assertEqual(curve.y[0], 0.0)
            self.assertAlmostEqual(mk.x, cycle_end_rel, delta=1e-18)
            self.assertEqual(curve.y[-1], mk.y)
            self.assertAlmostEqual(mk.y, energy, delta=1e-24)
            cycle_start = start - _T / 2
            edge_middle = start + _EDGE / 2
            for x_rel, y_en in zip(curve.x[1:-1], curve.y[1:-1], strict=True):
                t_abs = x_rel + edge_middle
                expected_en = _V * (
                    _V / _RS * (t_abs - cycle_start)
                    + _charge(0.0, _V, _RC, cycle_start, t_abs)
                    + _charge(_V, 0.0, _RB, cycle_start, t_abs)
                )
                self.assertAlmostEqual(y_en, expected_en, delta=1e-4 * energy)

        # Every Quantity path of ComparatorCyclesResult is placed or listed here.
        # (`cycles.kickback` is placed only where some cycle's is nonzero; this
        # fixture has nonzero kickback so it is placed on panel 3.)
        descriptor = result.DESCRIPTOR
        assert descriptor is not None
        self.assertEqual(
            _quantity_paths(descriptor) - {f.field for f in figure.fields},
            set(_ALWAYS_UNPLACED),
        )

    def test_kickback_marker_matches_extract_candidates_and_nan(self) -> None:
        """The kickback marker uses the same two candidates in the same order
        as `extract`: a finite sampled peak beats a NaN interpolated commit
        endpoint, a tie keeps the sampled peak, and a strictly larger commit
        endpoint moves the marker to commit."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        parameters = _synthetic_parameters([1e-3])
        # Commit at 0.1 * _V = 0.2 V happens at t = 6.5 ns (between 6.0 and 7.0 ns).
        t = np.array([0.0, 4.8e-9, 5.0e-9, 5.5e-9, 6.0e-9, 7.0e-9, 9.8e-9, 10.0e-9])
        outp = np.full_like(t, _V)
        outn = np.array([_V, _V, _V, 1.9, 1.9, 1.7, 0.0, 0.0])
        edge_middle = 5.0e-9 + _EDGE / 2
        cases = [
            # NaN at 7.0 ns makes value_at(6.5 ns) NaN; extract keeps 0.05 at 5.5 ns.
            (
                "nan_at_commit",
                np.array([0.0, 0.0, 0.0, 0.05, 0.01, np.nan, 0.0, 0.0]),
                5.5e-9,
                0.05,
            ),
            # Tie: 0.05 at 5.5 ns and 0.05 interpolated at 6.5 ns; first candidate wins.
            (
                "tie_keeps_sample",
                np.array([0.0, 0.0, 0.0, 0.05, 0.02, 0.08, 0.0, 0.0]),
                5.5e-9,
                0.05,
            ),
            # Interpolated commit (0.06 at 6.5 ns) strictly beats sampled peak (0.04).
            (
                "commit_wins",
                np.array([0.0, 0.0, 0.0, 0.04, 0.02, 0.10, 0.0, 0.0]),
                6.5e-9,
                0.06,
            ),
        ]
        for label, inp_v, expected_t, expected_v in cases:
            with self.subTest(case=label):
                results = _synthetic_results(
                    t,
                    {
                        "v(outp)": outp,
                        "v(outn)": outn,
                        "v(inp)": inp_v,
                        "v(inn)": np.zeros_like(t),
                        "i(vvdd)": -0.001 * np.ones_like(t),
                        "i(vvclk)": np.zeros_like(t),
                    },
                )
                result = measurement.extract(parameters, fixture, results)
                figure = measurement.show(parameters, fixture, results, result)
                figure_lib.check(figure, result, "comparator_cycles")
                kb_panel = figure.panels[2]
                (kb_curve,) = kb_panel.curves
                (kb_mk,) = kb_panel.markers
                self.assertAlmostEqual(kb_mk.x, expected_t - edge_middle, delta=1e-18)
                self.assertAlmostEqual(kb_mk.y, expected_v, delta=1e-12)
                self.assertAlmostEqual(
                    float(np.interp(kb_mk.x, kb_curve.x, kb_curve.y)),
                    expected_v,
                    delta=1e-12,
                )

        # No samples in [start, committed]: candidate 1 is 0 at start, so the
        # nonzero interpolated value at committed (= evaluation end) wins.
        t_sparse = np.array([0.0, 4.8e-9, 10.0e-9])
        inp_sparse = np.array([0.0, 0.0, 0.052])
        res_sparse = _synthetic_results(
            t_sparse,
            {
                "v(outp)": np.full_like(t_sparse, _V),
                "v(outn)": np.full_like(t_sparse, _V),
                "v(inp)": inp_sparse,
                "v(inn)": np.zeros_like(t_sparse),
                "i(vvdd)": -0.001 * np.ones_like(t_sparse),
                "i(vvclk)": np.zeros_like(t_sparse),
            },
        )
        r_sparse = measurement.extract(parameters, fixture, res_sparse)
        f_sparse = measurement.show(parameters, fixture, res_sparse, r_sparse)
        figure_lib.check(f_sparse, r_sparse, "comparator_cycles")
        (kb_mk_sparse,) = f_sparse.panels[2].markers
        self.assertAlmostEqual(kb_mk_sparse.x, (9.8e-9 - edge_middle), delta=1e-18)
        self.assertAlmostEqual(
            kb_mk_sparse.y, value_in(r_sparse.cycles[0].kickback, "V"), delta=1e-12
        )

    def test_kickback_curve_inserts_zero_crossing(self) -> None:
        """Where signed input excursion changes sign between adjacent samples,
        `|excursion|` touches zero at the linear zero crossing."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        parameters = _synthetic_parameters([1e-3])
        t = np.array([0.0, 4.8e-9, 5.0e-9, 5.5e-9, 6.0e-9, 7.0e-9, 9.8e-9, 10.0e-9])
        outp = np.full_like(t, _V)
        outn = np.array([_V, _V, _V, 1.9, 1.9, 1.7, 0.0, 0.0])
        # +0.04 V at 5.5 ns to -0.04 V at 6.0 ns crosses 0 at 5.75 ns.
        inp_v = np.array([0.0, 0.0, 0.0, 0.04, -0.04, 0.0, 0.0, 0.0])
        results = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": outn,
                "v(inp)": inp_v,
                "v(inn)": np.zeros_like(t),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        result = measurement.extract(parameters, fixture, results)
        figure = measurement.show(parameters, fixture, results, result)
        figure_lib.check(figure, result, "comparator_cycles")
        (kb_curve,) = figure.panels[2].curves
        zero_rel = 5.75e-9 - (5.0e-9 + _EDGE / 2)
        self.assertAlmostEqual(
            float(np.interp(zero_rel, kb_curve.x, kb_curve.y)), 0.0, delta=1e-15
        )
        self.assertTrue(
            any(
                abs(x - zero_rel) < 1e-18 and y == 0.0
                for x, y in zip(kb_curve.x, kb_curve.y, strict=True)
            )
        )

    def test_energy_of_a_clock_s_current_that_rings(self) -> None:
        """A clock's current that alternates about 10 uA on every step of
        the evaluation, as the trapezoidal rule rings after ideal
        complementary edges, adds 10 uA's charge to the cycle's energy, and
        the clock's current back at its falling edge takes none off; the
        running energy never leaves its straight lines by more than a
        step's."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        parameters = _synthetic_parameters([1e-3])
        t = np.linspace(0.0, _T, 401)
        step = _T / 400
        evaluating = (t > _T / 2) & (t < 0.95 * _T)
        rings = 10e-6 + 95e-6 * (-1.0) ** np.arange(len(t))
        clock = np.where(evaluating, rings, 0.0)
        clock[t >= 0.95 * _T] = -50e-6
        supply = 20e-6
        results = _synthetic_results(
            t,
            {
                "v(outp)": np.full_like(t, _V),
                "v(outn)": np.where(t > 0.6 * _T, 0.0, _V),
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "i(vvdd)": np.full_like(t, -supply),
                "i(vvclk)": -clock,
            },
        )
        result = measurement.extract(parameters, fixture, results)
        figure = measurement.show(parameters, fixture, results, result)
        figure_lib.check(figure, result, "comparator_cycles")
        # The steps at the window's ends hold half a sample's swing.
        ends = _V * 95e-6 * step
        energy = value_in(result.cycles[0].energy, "J")
        self.assertAlmostEqual(
            energy, _V * (supply * _T + 10e-6 * 0.45 * _T), delta=ends
        )
        (curve,) = figure.panels[-1].curves
        self.assertEqual(curve.y[-1], energy)
        time = np.asarray(curve.x) + _T / 2 + _EDGE / 2
        np.testing.assert_allclose(
            curve.y,
            _V * (supply * time + 10e-6 * np.clip(time - _T / 2, 0, 0.45 * _T)),
            atol=ends,
        )

    def test_lowest_precharged_matches_extract_python_min_with_nan(self) -> None:
        """At reset end the lowest-precharged curve matches `extract`'s Python
        `min` in probe order even when a probe is NaN."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        parameters = _synthetic_parameters([1e-3], precharged=["DUT/n1", "DUT/n2"])
        t = np.array([0.0, 4.8e-9, 5.0e-9, 9.8e-9, 10.0e-9])
        outp = np.full_like(t, _V)
        outn = np.array([_V, _V, _V, 0.0, 0.0])
        reset_end_rel = -1.5 * _EDGE

        # Probe 0 finite, probe 1 NaN -> Python min([1.5, nan]) == 1.5.
        res_second_nan = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": outn,
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "v(xdut.n1)": np.full_like(t, 1.5),
                "v(xdut.n2)": np.full_like(t, np.nan),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        r1 = measurement.extract(parameters, fixture, res_second_nan)
        f1 = measurement.show(parameters, fixture, res_second_nan, r1)
        figure_lib.check(f1, r1, "comparator_cycles")
        (c1,) = f1.panels[2].curves
        (mk1,) = f1.panels[2].markers
        self.assertAlmostEqual(mk1.y, 1.5, delta=1e-12)
        self.assertAlmostEqual(
            float(np.interp(reset_end_rel, c1.x, c1.y)), 1.5, delta=1e-12
        )

        # Probe 0 NaN, probe 1 finite -> Python min([nan, 1.5]) == nan.
        res_first_nan = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": outn,
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "v(xdut.n1)": np.full_like(t, np.nan),
                "v(xdut.n2)": np.full_like(t, 1.5),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        r2 = measurement.extract(parameters, fixture, res_first_nan)
        f2 = measurement.show(parameters, fixture, res_first_nan, r2)
        figure_lib.check(f2, r2, "comparator_cycles")
        (c2,) = f2.panels[2].curves
        self.assertEqual(list(f2.panels[2].markers), [])
        self.assertTrue(math.isnan(float(np.interp(reset_end_rel, c2.x, c2.y))))

    def test_lowest_precharged_inserts_crossing_vertices(self) -> None:
        """Between samples, the lowest-precharged curve follows the exact lower
        envelope of the linearly interpolated probes, inserting crossing
        vertices where the lowest probe changes."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        t = np.array([0.0, 4.8e-9, 5.0e-9, 10.0e-9])
        outp = np.full_like(t, _V)
        outn = np.array([_V, _V, _V, 0.0])
        edge_middle = 5.0e-9 + _EDGE / 2

        # Two probes crossing at 2.4 ns with y = 2.0 V.
        p2 = _synthetic_parameters([1e-3], precharged=["DUT/n1", "DUT/n2"])
        res2 = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": outn,
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "v(xdut.n1)": np.array([1.0, 3.0, 3.0, 3.0]),
                "v(xdut.n2)": np.array([3.0, 1.0, 1.0, 1.0]),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        r2 = measurement.extract(p2, fixture, res2)
        f2 = measurement.show(p2, fixture, res2, r2)
        figure_lib.check(f2, r2, "comparator_cycles")
        (c2,) = f2.panels[2].curves
        self.assertAlmostEqual(
            float(np.interp(2.4e-9 - edge_middle, c2.x, c2.y)), 2.0, delta=1e-12
        )

        # Three probes: n1=[0, 3], n2=[1, 1], n3=[3, 0] on [0, 4.8 ns].
        # Lower envelope has vertices at 1.6 ns (1.0 V) and 3.2 ns (1.0 V), and
        # stays at 1.0 V at 2.4 ns (n1/n3 cross above n2 at 1.5 V, not emitted).
        p3 = _synthetic_parameters([1e-3], precharged=["DUT/n1", "DUT/n2", "DUT/n3"])
        res3 = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": outn,
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "v(xdut.n1)": np.array([0.0, 3.0, 3.0, 3.0]),
                "v(xdut.n2)": np.array([1.0, 1.0, 1.0, 1.0]),
                "v(xdut.n3)": np.array([3.0, 0.0, 0.0, 0.0]),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        r3 = measurement.extract(p3, fixture, res3)
        f3 = measurement.show(p3, fixture, res3, r3)
        figure_lib.check(f3, r3, "comparator_cycles")
        (c3,) = f3.panels[2].curves
        for at_s, expected_v in (
            (0.8e-9, 0.5),
            (1.6e-9, 1.0),
            (2.4e-9, 1.0),
            (3.2e-9, 1.0),
            (4.0e-9, 0.5),
        ):
            self.assertAlmostEqual(
                float(np.interp(at_s - edge_middle, c3.x, c3.y)),
                expected_v,
                delta=1e-12,
            )

    def test_caption_holds_for_late_start_and_falling_crossing(self) -> None:
        """A transient that starts after cycle 0's start, falls through half
        supply without rising, and leaves cycle 0 undecided still matches every
        claim in the caption."""
        fixture = _synthetic_fixture()
        measurement = ComparatorCycles()
        parameters = _synthetic_parameters([1e-3, -1e-3])
        t = np.array(
            [
                2.0e-9,
                4.8e-9,
                5.0e-9,
                6.0e-9,
                9.8e-9,
                10.0e-9,
                14.8e-9,
                15.0e-9,
                16.0e-9,
                19.8e-9,
                20.0e-9,
            ]
        )
        outp = np.array([1.8, 1.8, 1.8, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2])
        results = _synthetic_results(
            t,
            {
                "v(outp)": outp,
                "v(outn)": np.zeros_like(t),
                "v(inp)": np.zeros_like(t),
                "v(inn)": np.zeros_like(t),
                "i(vvdd)": -0.001 * np.ones_like(t),
                "i(vvclk)": np.zeros_like(t),
            },
        )
        result = measurement.extract(parameters, fixture, results)
        figure = measurement.show(parameters, fixture, results, result)
        figure_lib.check(figure, result, "comparator_cycles")
        # Falling through half supply does not decide; no decision_time markers.
        self.assertEqual(list(figure.panels[0].markers), [])
        # Cycle 0 holds the first sample (1.8 V) back to cycle start.
        c0 = figure.panels[0].curves[0]
        self.assertAlmostEqual(c0.x[0], -(_T / 2 + _EDGE / 2), delta=1e-18)
        self.assertAlmostEqual(c0.y[0], 1.8, delta=1e-12)
        self.assertNotIn("initial operating point", figure.caption)
        self.assertNotIn("previous decision", figure.caption)
        self.assertIn("first rising crossing of half the supply", figure.caption)


# Quantity paths of ComparatorCyclesResult that `show` never places, with why.
# (`cycles.precharge_level` is placed only when `precharged` probes are given;
# `cycles.kickback` is placed only when some cycle's kickback is nonzero.)
_ALWAYS_UNPLACED: dict[str, str] = {
    "cycles.input_difference": (
        "stimulus parameter passed to plan, not a waveform position"
    ),
    "cycles.input_at_edge": (
        "per-cycle baseline subtracted on the kickback panel so microvolt "
        "kickback is not buried under millivolt input steps"
    ),
    "cycles.residual": (
        "optional per-cycle difference between repeating cycles' inputs at "
        "the edge; unset on non-repeating cycles and the last cycle"
    ),
    "cycles.residual_magnitude": (
        "magnitude of optional cycles.residual; unset on non-repeating cycles "
        "and the last cycle"
    ),
    "residuals": (
        "differences between consecutive repeating cycles' inputs at the edge, "
        "empty when no input repeats; a cycle-index panel would break "
        "shared_x across the waveform panels"
    ),
}


if __name__ == "__main__":
    unittest.main()
