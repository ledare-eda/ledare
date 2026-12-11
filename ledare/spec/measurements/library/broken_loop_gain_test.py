# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""BrokenLoopGain (broken_loop_gain.py), run as its program on a loop of
Ledare's own across a MOSFET's gate, simulated with gf180mcuD's models,
whose figures move with nothing but the models and the simulator.

The loop: VIN holds inp at `_LEVEL` and drives 1 V of AC. EA, of gain `_A`,
amplifies inp - out onto a, which RP and CP low-pass onto b, a pole at
1 / (2 pi RP CP), about 159 kHz. EB, of gain 1, drives b's voltage onto g,
the gate of the block under test's M1, an NMOS of gf180mcuD's whose source
is out, which RL and CL load, its second pole. So the loop gain is
T = A k / (1 + s RP CP), of k the follower's gain from its gate to out.

EB drives g ideally, so that the net's side of a break at M1's gate is an
ideal source. T at the break, (y12 + y21) / (y11 + y22), is then that A k /
(1 + s RP CP), whatever the gate draws. So is the follower's T_cl / (1 -
T_cl) of its closed loop's response T_cl from VIN to out, which LoopGain
reads of the same fixture. The two must agree to the two simulations'
operating points, and their figures with them.

With EA's inputs swapped, the loop's feedback is positive, and T is
negative at DC, as it is at a drain that the supply's wiring couples to after
layout (proposals/done/loops_inside_blocks.md, "What it reads of fd_ota").

And T of loops of known form, given to the type's program as the framework
gives T (`_answered`): a loop whose peaking takes |T| back above 1, so that
it falls through 1 twice, at +87 and -63 degrees of margin; a loop of three
poles whose phase passes -180 degrees before it crosses, which only an
unwrapped phase reads; and a loop of one pole swept from a tenth of it.
"""

from __future__ import annotations

import math
import unittest

import numpy as np
import numpy.typing as npt

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.spec.measurements import harness, protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure, Side
from ledare.spec.measurements.framework.measured import library_program
from ledare.spec.measurements.library.broken_loop_gain import (
    REFERENCE_TOLERANCE_DEGREES,
    unreferenced,
)
from ledare.spec.measurements.library.broken_loop_gain_pb2 import (
    BrokenLoopGainParameters,
)
from ledare.spec.measurements.library.gain_pb2 import GainFigures
from ledare.spec.measurements.library.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.protocol import pack, unpack
from ledare.spec.measurements.roles_pb2 import Net, Source, Terminal
from ledare.spec.measurements.testing import testing

_PDK = pdk_testing.load("gf180mcuD")

_SUPPLY = 3.3
_LEVEL = 1.0
_A = 1000.0
_RP = 1e6
_CP = 1e-12
_POLE_HZ = 1 / (2 * math.pi * _RP * _CP)
_RL = 10e3
_CL = 1e-12

_BREAK = "DUT/M1.g"


def _follower() -> Block:
    """M1, an NMOS of gf180mcuD's from vdd to out, its gate g."""
    core = _PDK.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=units.um(20), l=units.um(1)),
        d="vdd",
        g="g",
        s="out",
        b="vss",
    )
    return netlist.build(
        "follower", [inp("g"), out("out"), supply("vdd"), ground("vss")]
    )


def _loop(*, positive: bool = False) -> Block:
    """The loop (above), its feedback negative, or positive where
    `positive` is, EA's inputs swapped."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY), p="vdd", n="gnd")
    netlist.add("VIN", parts.vsource(_LEVEL, ac=1.0), p="inp", n="gnd")
    plus, minus = ("out", "inp") if positive else ("inp", "out")
    netlist.add("EA", parts.vcvs(_A), p="a", n="gnd", cp=plus, cn=minus)
    netlist.add("RP", parts.resistor(_RP), a="a", b="b")
    netlist.add("CP", parts.capacitor(_CP), a="b", b="gnd")
    netlist.add("EB", parts.vcvs(1.0), p="g", n="gnd", cp="b", cn="gnd")
    netlist.add("DUT", _follower(), g="g", out="out", vdd="vdd", vss="gnd")
    netlist.add("RL", parts.resistor(_RL), a="out", b="gnd")
    netlist.add("CL", parts.capacitor(_CL), a="out", b="gnd")
    return netlist.build("loop", [ground("gnd")])


def _broken(*, start_hz: float = 1.0, at: str = _BREAK) -> BrokenLoopGainParameters:
    return BrokenLoopGainParameters(
        broken_at=Terminal(name=at),
        start=Quantity(value=start_hz, unit="Hz"),
        stop=Quantity(value=10e9, unit="Hz"),
        per_decade=20,
    )


def _executed(
    parameters: BrokenLoopGainParameters, testbench: Block
) -> tuple[
    GainFigures,
    Figure,
    npt.NDArray[np.float64],
    npt.NDArray[np.complex128],
]:
    """The instance's figures and the figure that its program shows, and
    of the same simulation, the analysis's frequencies and the framework's
    T at each, as a type reads them."""
    ran = testing.executed(
        library_program("broken_loop_gain"), parameters, testbench, show=True
    )
    assert ran.figure is not None
    ((ac,),) = testing.results_of(ran.simulations).sessions
    return unpack(ran.result, GainFigures), ran.figure, ac.x, ac.broken


def _crossed(
    frequency: npt.NDArray[np.float64], loop: npt.NDArray[np.complex128]
) -> tuple[float, float]:
    """Where |T| first falls through 1, and 180 degrees plus T's phase
    there, found apart from gain.py: |T|'s logarithm and the phase that T's
    steps from its first point accumulate, each interpolated linearly in
    the frequency's logarithm between the points either side."""
    magnitude = np.log10(np.abs(loop))
    (above,) = np.nonzero((magnitude[:-1] >= 0) & (magnitude[1:] < 0))
    i = int(above[0])
    fraction = magnitude[i] / (magnitude[i] - magnitude[i + 1])
    logs = np.log10(frequency)
    crossing = 10 ** (logs[i] + fraction * (logs[i + 1] - logs[i]))
    steps = np.angle(loop[1:] / loop[:-1])
    phase = np.degrees(np.angle(loop[0]) + np.concatenate(([0.0], np.cumsum(steps))))
    return float(crossing), float(180 + phase[i] + fraction * (phase[i + 1] - phase[i]))


class BrokenLoopGainTest(unittest.TestCase):
    def test_its_plan_breaks_the_loop_at_its_terminal(self) -> None:
        """One AC analysis, as its parameters state it, which breaks the
        loop at the terminal that `broken_at` names, and saves nothing."""
        response = testing.planned(
            library_program("broken_loop_gain"), _broken(), _loop()
        )
        self.assertEqual(response.WhichOneof("outcome"), "planned", response)
        (planned,) = response.planned.simulations
        (staged,) = planned.simulation.simulations
        simulation = staged.simulation
        self.assertEqual(list(simulation.broken), [_BREAK])
        (analysis,) = simulation.analyses
        self.assertEqual(
            (
                value_in(analysis.ac.start, "Hz"),
                value_in(analysis.ac.stop, "Hz"),
                analysis.ac.points_per_decade,
            ),
            (1.0, 10e9, 20),
        )
        self.assertEqual(list(simulation.probes), [])

    def test_a_terminal_that_isn_t_a_device_s_is_refused(self) -> None:
        for at in ("M1.g", "DUT/M1", "DUT/.g", "DUT/M1.", "/M1.g", "DUT//M1.g"):
            with self.subTest(at=at):
                response = testing.planned(
                    library_program("broken_loop_gain"), _broken(at=at), _loop()
                )
                self.assertEqual(response.WhichOneof("outcome"), "error")
                self.assertIn(
                    "isn't a path of an instance and a device's terminal",
                    response.error,
                )

    def test_its_figures_are_those_of_the_framework_s_t(self) -> None:
        """Of the loop broken at M1's gate, T is real and positive at 1 Hz,
        and its figures are T's there, where |T| falls through 1 and 180
        degrees plus its phase there, as found apart from gain.py of the
        same simulation's T."""
        found, _, frequency, loop = _executed(_broken(), _loop())
        self.assertLess(abs(math.degrees(float(np.angle(loop[0])))), 0.01)
        self.assertAlmostEqual(
            value_in(found.dc_gain, "V/V") / abs(complex(loop[0])), 1.0, places=14
        )
        crossing, margin = _crossed(frequency, loop)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / crossing, 1.0, places=12
        )
        self.assertAlmostEqual(value_in(found.phase_margin, "deg"), margin, places=9)

    def test_its_figures_are_loop_gain_s_where_both_read_one_loop(self) -> None:
        """Of the loop, whose net's side at the break EB drives ideally,
        LoopGain's T_cl / (1 - T_cl) from VIN to out and the framework's T
        at M1's gate are one loop gain, 57.0 dB, 95.4 MHz and 59.1 degrees,
        so their figures agree to the solver's rounding: on 2026-12-10, to
        8e-14 of the DC gain, 2e-15 of the crossing and 7e-14 degrees of the
        phase margin, held here to a millionth of a millionth and a
        billionth of a degree."""
        broken, _, _, _ = _executed(_broken(), _loop())
        closed = unpack(
            testing.measured(
                library_program("loop_gain"),
                LoopGainParameters(
                    output=Net(name="out"),
                    source=Source(name="VIN"),
                    start=Quantity(value=1.0, unit="Hz"),
                    stop=Quantity(value=10e9, unit="Hz"),
                    per_decade=20,
                ),
                _loop(),
            ),
            GainFigures,
        )
        for field in ("dc_gain", "unity_gain_frequency"):
            with self.subTest(field=field):
                self.assertAlmostEqual(
                    getattr(broken, field).value / getattr(closed, field).value,
                    1.0,
                    places=12,
                )
        self.assertAlmostEqual(
            broken.phase_margin.value, closed.phase_margin.value, places=9
        )

    def test_it_shows_its_loop_gain_naming_the_break(self) -> None:
        """LoopGain's figure of T, its markers its figures, each placed on
        its axis, under a caption that names the break."""
        found, shown, _, _ = _executed(_broken(), _loop())
        crossing = value_in(found.unity_gain_frequency, "Hz")
        margin = value_in(found.phase_margin, "deg")
        self.assertEqual(
            [(p.y.label, p.y.unit) for p in shown.panels],
            [("loop gain", "dB"), ("phase above −180°", "deg")],
        )
        dc, top = shown.panels[0].markers
        (bottom,) = shown.panels[1].markers
        self.assertEqual(
            (dc.field, dc.x, dc.y),
            (
                "dc_gain",
                shown.panels[0].curves[0].x[0],
                20 * math.log10(value_in(found.dc_gain, "V/V")),
            ),
        )
        self.assertEqual(
            (top.x, top.y, top.field), (crossing, 0.0, "unity_gain_frequency")
        )
        self.assertEqual(
            (bottom.x, bottom.y, bottom.field), (crossing, margin, "phase_margin")
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("dc_gain", 0, Side.Y),
                ("unity_gain_frequency", 0, Side.X),
                ("phase_margin", 1, Side.Y),
            ],
        )
        self.assertIn(f"The loop is broken at {_BREAK}.", shown.caption)
        self.assertNotIn("unset", shown.caption)

    def test_a_sweep_above_the_dominant_pole_reads_no_phase_margin(self) -> None:
        """Started at 10 MHz, some 60 times the pole at RP and CP, the sweep
        finds T some 89 degrees from real: its DC gain and its crossing are
        read, and its phase margin isn't, which its figure says, giving T's
        phase at the start."""
        start_hz = 10e6
        found, shown, frequency, loop = _executed(_broken(start_hz=start_hz), _loop())
        degrees = math.degrees(float(np.angle(loop[0])))
        self.assertLess(degrees, -80)
        self.assertEqual(float(frequency[0]), start_hz)
        self.assertAlmostEqual(
            value_in(found.dc_gain, "V/V") / abs(complex(loop[0])), 1.0, places=14
        )
        crossing, _ = _crossed(frequency, loop)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / crossing, 1.0, places=12
        )
        self.assertFalse(found.HasField("phase_margin"))
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("dc_gain", 0, Side.Y), ("unity_gain_frequency", 0, Side.X)],
        )
        self.assertEqual(len(shown.panels[1].markers), 0)
        self.assertIn(
            "phase_margin is unset: T at the sweep's lowest frequency, 1e+07 Hz, "
            f"isn't real and positive, its phase there {degrees:.1f}°, more than "
            "5° from 0°; start the sweep lower, well below the loop's dominant "
            "pole.",
            shown.caption,
        )

    def test_positive_feedback_at_dc_reads_no_phase_margin(self) -> None:
        """Of the loop whose feedback is positive, T is negative at 1 Hz:
        its DC gain and its crossing are read, and its phase margin isn't,
        which its figure says, giving T's phase at the start, of which one
        point says nothing of why."""
        found, shown, frequency, loop = _executed(_broken(), _loop(positive=True))
        self.assertLess(float(loop[0].real), -1)
        self.assertGreater(abs(math.degrees(float(np.angle(loop[0])))), 180 - 0.01)
        self.assertAlmostEqual(
            value_in(found.dc_gain, "V/V") / abs(complex(loop[0])), 1.0, places=14
        )
        crossing, _ = _crossed(frequency, loop)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / crossing, 1.0, places=12
        )
        self.assertFalse(found.HasField("phase_margin"))
        degrees = math.degrees(math.atan2(loop[0].imag, loop[0].real))
        self.assertIn(
            "phase_margin is unset: T at the sweep's lowest frequency, 1 Hz, "
            f"isn't real and positive, its phase there {degrees:.1f}°",
            shown.caption,
        )
        self.assertNotIn("positive feedback", shown.caption)

    def test_the_reference_is_t_real_and_positive_within_its_tolerance(
        self,
    ) -> None:
        """T's phase at the lowest frequency is the reference within the
        tolerance either way of 0 degrees; past it, the reason gives the
        phase and asks for a lower start, whether T is negative there or
        not yet real; and T of no phase is none."""
        frequency = np.array([2.0])
        within = math.radians(REFERENCE_TOLERANCE_DEGREES) * (1 - 1e-9)
        past = math.radians(REFERENCE_TOLERANCE_DEGREES) * (1 + 1e-9)
        for phase in (0.0, within, -within):
            with self.subTest(phase=phase):
                self.assertIsNone(
                    unreferenced(frequency, np.array([100 * np.exp(1j * phase)]))
                )
        for phase, shown in (
            (past, "5.0"),
            (-past, "-5.0"),
            (math.pi / 2, "90.0"),
            (math.pi - past, "175.0"),
            (math.pi, "180.0"),
            (-math.pi + within, "-175.0"),
        ):
            with self.subTest(phase=phase):
                why = unreferenced(frequency, np.array([100 * np.exp(1j * phase)]))
                self.assertEqual(
                    why,
                    "T at the sweep's lowest frequency, 2 Hz, isn't real and "
                    f"positive, its phase there {shown}°, more than 5° from 0°; "
                    "start the sweep lower, well below the loop's dominant pole",
                )
        for value in (0j, complex(math.nan, 0.0), complex(math.inf, 0.0)):
            with self.subTest(value=value):
                why = unreferenced(frequency, np.array([value]))
                assert why is not None
                self.assertIn("which has no phase", why)

    def test_its_figure_places_every_figure_of_its_result(self) -> None:
        """Each singular quantity of GainFigures lies on an axis of its
        figure, as library_test.py holds of the library's other types."""
        _, shown, _, _ = _executed(_broken(), _loop())
        placed = {f.field for f in shown.fields}
        descriptor = GainFigures.DESCRIPTOR
        assert descriptor is not None
        self.assertEqual(placed, {field.name for field in descriptor.fields})


def _answered(
    frequency: npt.NDArray[np.float64], loop: npt.NDArray[np.complex128]
) -> tuple[GainFigures, Figure]:
    """The figures and the figure that the type's program gives of `loop`,
    T at each of `frequency`, given as the framework gives it: a result that
    names its sweep's plot and carries T by its values."""
    analysed = testing.analysis_result(ground="gnd", sweep=frequency, kind="ac")
    analysed.broken.real.extend(np.real(loop).tolist())
    analysed.broken.imaginary.extend(np.imag(loop).tolist())
    simulations = [protocol_pb2.SimulationResult(analyses=[analysed])]
    path = harness.program(library_program("broken_loop_gain"))

    def answer(request: protocol_pb2.Request) -> protocol_pb2.Response:
        request.id = "instance"
        request.parameters.CopyFrom(pack(_broken(start_hz=float(frequency[0]))))
        request.fixture = "fixture"
        (response,) = harness.run(
            path,
            protocol_pb2.Requests(
                views={"fixture": protocol_pb2.FixtureView(nets=["gnd"], ground="gnd")},
                requests=[request],
            ),
            results=testing.results_directories().results,
        ).responses
        return response

    extracted = answer(
        protocol_pb2.Request(extract=protocol_pb2.Extract(results=simulations))
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    shown = answer(
        protocol_pb2.Request(
            show=protocol_pb2.Show(results=simulations, result=extracted.result)
        )
    )
    assert shown.WhichOneof("outcome") == "figure", shown
    return unpack(extracted.result, GainFigures), shown.figure


def _poles(
    frequency: npt.NDArray[np.float64], gain: float, *poles: float
) -> npt.NDArray[np.complex128]:
    """`gain` over a pole at each of `poles`, in hertz, at `frequency`."""
    found = np.full(len(frequency), gain, dtype=np.complex128)
    for pole in poles:
        found /= 1 + 1j * frequency / pole
    return found


class KnownLoopsTest(unittest.TestCase):
    def test_several_falls_through_1_read_no_phase_margin(self) -> None:
        """1000 over a pole at 1 kHz, peaking tenfold at 3 MHz, falls
        through 1 at 1.1 MHz, with 87 degrees of margin, rises above it
        towards the peak, and falls again at 3.3 MHz, with -63 degrees: its
        unity-gain frequency is the first fall's, as LoopGain's is, and no
        margin is read, which its figure says, naming both falls."""
        frequency = np.logspace(0, 9, 9 * 50 + 1)
        ratio = frequency / 3e6
        loop = _poles(frequency, 1000.0, 1e3) / (1 - ratio**2 + 1j * 0.1 * ratio)
        found, shown = _answered(frequency, loop)
        crossing, _ = _crossed(frequency, loop)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / crossing, 1.0, places=12
        )
        self.assertFalse(found.HasField("phase_margin"))
        magnitude = 20 * np.log10(np.abs(loop))
        falls = np.nonzero((magnitude[:-1] > 0) & (magnitude[1:] <= 0))[0]
        self.assertEqual(len(falls), 2)
        self.assertIn(
            "phase_margin is unset: |T| falls through 1 2 times within the "
            f"sweep, at {crossing:.4g} Hz, ",
            shown.caption,
        )
        self.assertIn(
            "so which fall's margin judges the loop is ambiguous.", shown.caption
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("dc_gain", 0, Side.Y), ("unity_gain_frequency", 0, Side.X)],
        )

    def test_a_margin_past_minus_180_degrees_is_read_unwrapped(self) -> None:
        """1000 over poles at 1 kHz, 100 kHz and 200 kHz passes -180
        degrees before it falls through 1, near 243 kHz: its margin is
        -27.84 degrees, 180 degrees less the poles' lags there, which a
        phase read of its principal values would put at +332 degrees. 100
        points a decade find it within 0.0023 degrees and the crossing
        within 2e-5."""
        poles = (1e3, 1e5, 2e5)
        frequency = np.logspace(0, 9, 9 * 100 + 1)
        found, _ = _answered(frequency, _poles(frequency, 1000.0, *poles))
        low, high = 5.0, 6.0
        for _ in range(100):
            middle = (low + high) / 2
            above = abs(_poles(np.array([10**middle]), 1000.0, *poles)[0]) > 1
            low, high = (middle, high) if above else (low, middle)
        crossing = 10**low
        margin = 180 - sum(math.degrees(math.atan(crossing / pole)) for pole in poles)
        self.assertLess(margin, -27)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / crossing, 1.0, places=4
        )
        self.assertAlmostEqual(value_in(found.phase_margin, "deg"), margin, delta=0.01)

    def test_a_sweep_from_a_tenth_of_the_pole_says_its_phase(self) -> None:
        """1000 over a pole at 1 kHz, swept from 100 Hz, lags 5.7 degrees
        there, past the tolerance: no margin is read, and its figure gives
        that phase and asks for a lower start."""
        frequency = np.logspace(2, 9, 7 * 20 + 1)
        found, shown = _answered(frequency, _poles(frequency, 1000.0, 1e3))
        self.assertTrue(found.HasField("unity_gain_frequency"))
        self.assertFalse(found.HasField("phase_margin"))
        self.assertIn(
            "phase_margin is unset: T at the sweep's lowest frequency, 100 Hz, "
            "isn't real and positive, its phase there -5.7°, more than 5° from "
            "0°; start the sweep lower, well below the loop's dominant pole.",
            shown.caption,
        )


if __name__ == "__main__":
    unittest.main()
