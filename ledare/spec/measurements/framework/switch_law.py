# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""circuit.proto's `Switch` held to its law on the pinned ngspice: the law
computed apart from any deck, in 60 digits; the cases of a switch's values
and of its pins' levels; one testbench of many cases, each its own nets and
sources, compiled by the deck compiler and simulated through the kernel at
an operating point and in an AC analysis; and each case's tolerance, of its
two allowances apart (ledare/toolbox/ngspice/docs/decisions.md, "A switch
is a behavioural current source of its law, ...")."""

from __future__ import annotations

import math
import random
import re
import sys
import tempfile
from collections.abc import Iterator, Sequence
from dataclasses import dataclass, field
from decimal import Context, Decimal, localcontext
from itertools import product
from pathlib import Path

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import raw_testing, session_testing
from ledare.sim.gradient import Gradient
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Ac, Analysis, Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto

# The law's digits, which no case's figure comes near.
DIGITS = 60

# The card's arithmetic: of the law's current, and of its transconductance
# the law's conductance times ln(off / on) / width, so that it is defined
# where the law's slope is 0.
ARITHMETIC = Decimal("1e-8")

# The last places of the reference magnitude, the greatest of |v(cp)|,
# |v(cn)| and |threshold|, by which the control may move.
LAST_PLACES = 4

# The frequency of the AC analysis, at which the transconductance is read.
FREQUENCY_HZ = 1e3

_PDK = pdk_testing.load("gf180mcuD")


def _context() -> Context:
    found = Context(prec=DIGITS)
    return found


@dataclass(frozen=True)
class Values:
    """A switch's four values, as circuit.proto holds them."""

    on: float
    off: float
    threshold: float
    width: float

    def part(self) -> parts.IdealPart:
        """The switch as a part of pins a, b, cp and cn."""
        return parts.IdealPart(
            circuit_pb2.Device(
                switch=circuit_pb2.Switch(
                    on=self.on,
                    off=self.off,
                    threshold=self.threshold,
                    width=self.width,
                )
            ),
            ("a", "b", "cp", "cn"),
        )


@dataclass(frozen=True)
class Case:
    """A switch of `values` with its pins at the levels that their sources
    state; `cn` of 0 grounded, as its own net, without a source."""

    values: Values
    cp: float
    cn: float
    a: float = 1.0
    b: float = 0.0
    label: str = ""

    def control(self) -> Decimal:
        """v(cp, cn) as the sources state it, exactly."""
        with localcontext(_context()):
            return Decimal(self.cp) - Decimal(self.cn)

    def across(self) -> Decimal:
        """v(a, b) as the sources state it, exactly."""
        with localcontext(_context()):
            return Decimal(self.a) - Decimal(self.b)

    def magnitude(self) -> float:
        """The reference magnitude of the control's last places: the
        greatest of |v(cp)|, |v(cn)| and |threshold|."""
        return max(abs(self.cp), abs(self.cn), abs(self.values.threshold))

    def across_magnitude(self) -> float:
        """The reference magnitude of the last places of the voltage
        across: the greater of |v(a)| and |v(b)|."""
        return max(abs(self.a), abs(self.b))


class Law:
    """circuit.proto's law of `values`, in `DIGITS` digits: the conductance
    from a to b of the control v(cp, cn), and its slope."""

    def __init__(self, values: Values) -> None:
        with localcontext(_context()):
            self.ln_on = Decimal(values.on).ln()
            self.ln_off = Decimal(values.off).ln()
            self.span = self.ln_off - self.ln_on
            self.threshold = Decimal(values.threshold)
            self.width = Decimal(values.width)
        self._peak: Decimal | None = None

    def place(self, control: Decimal) -> Decimal:
        """The control's place in the band, unclamped: 1/2 at its centre."""
        with localcontext(_context()):
            return Decimal("0.5") + (control - self.threshold) / self.width

    def _of_place(self, s: Decimal) -> Decimal:
        with localcontext(_context()):
            s = min(max(s, Decimal(0)), Decimal(1))
            return (-self.ln_off + self.span * s * s * (3 - 2 * s)).exp()

    def _slope_of_place(self, s: Decimal) -> Decimal:
        with localcontext(_context()):
            if s <= 0 or s >= 1:
                return Decimal(0)
            return self._of_place(s) * self.span * 6 * s * (1 - s) / self.width

    def conductance(self, control: Decimal) -> Decimal:
        return self._of_place(self.place(control))

    def slope(self, control: Decimal) -> Decimal:
        """d conductance / d v(cp, cn)."""
        return self._slope_of_place(self.place(control))

    def peak(self) -> Decimal:
        """The place where the slope is greatest: the one root in (1/2, 1)
        of 6 ln(off/on) s^2 (1 - s)^2 + 1 - 2 s, where the slope's
        derivative changes sign."""
        if self._peak is None:
            with localcontext(_context()):
                low, high = Decimal("0.5"), Decimal(1)
                for _ in range(220):
                    middle = (low + high) / 2
                    if (
                        6 * self.span * middle**2 * (1 - middle) ** 2 + 1 - 2 * middle
                        > 0
                    ):
                        low = middle
                    else:
                        high = middle
                self._peak = (low + high) / 2
        return self._peak

    def ranges(self, control: Decimal, delta: Decimal) -> tuple[Decimal, ...]:
        """The law's least and greatest conductance and slope over the
        control within `delta` of `control`: the conductance rises with the
        control, so its ends'; the slope rises to its peak and falls to 0,
        so its ends' are its least, and its ends' and the peak's, where the
        interval holds the peak, its greatest."""
        with localcontext(_context()):
            low, high = control - delta, control + delta
            ends = [self.slope(low), self.slope(high)]
            greatest = list(ends)
            if self.place(low) < self.peak() < self.place(high):
                greatest.append(self._slope_of_place(self.peak()))
            return (
                self.conductance(low),
                self.conductance(high),
                min(ends),
                max(greatest),
            )


@dataclass(frozen=True)
class Reading:
    """A case's figures from ngspice, beside the law's: the current through
    the switch at the operating point, from a to b, read as the current of
    the source on b; the card's own current, as `show` lists it; and the
    transconductance, the AC current of the source on b of a unit AC drive
    on cp."""

    case: Case
    current: float
    card: float
    transconductance: complex


@dataclass(frozen=True)
class Held:
    """A reading held to the law: each figure's error and its two
    allowances, the card's arithmetic's and the control's last places'."""

    reading: Reading
    law_current: Decimal
    law_transconductance: Decimal
    current_error: Decimal
    card_error: Decimal
    transconductance_error: Decimal
    current_arithmetic: Decimal
    current_places: Decimal
    transconductance_arithmetic: Decimal
    transconductance_places: Decimal
    notes: list[str] = field(default_factory=list)
    # What the current breaks of what any value of the law keeps, which the
    # allowances alone don't hold (`_invariants`).
    broken: list[str] = field(default_factory=list)

    def ratios(self) -> tuple[float, float, float]:
        """Each figure's error over its tolerance: the current through the
        switch, the card's own current, the transconductance."""

        def ratio(error: Decimal, tolerance: Decimal) -> float:
            if tolerance == 0:
                return math.inf if error else 0.0
            return float(error / tolerance)

        current = self.current_arithmetic + self.current_places
        return (
            ratio(self.current_error, current),
            ratio(self.card_error, current),
            ratio(
                self.transconductance_error,
                self.transconductance_arithmetic + self.transconductance_places,
            ),
        )


def _excursion(
    across: Decimal, delta: Decimal, value: Decimal, least: Decimal, greatest: Decimal
) -> Decimal:
    """The greatest excursion from `across * value` of `w * x`, of w within
    `delta` of `across` and x from `least` to `greatest`: a product, at a
    corner of the box."""
    centre = across * value
    return max(
        abs(w * x - centre)
        for w in (across - delta, across + delta)
        for x in (least, greatest)
    )


def _invariants(
    current: float, case: Case, across: Decimal, delta_across: Decimal
) -> list[str]:
    """What `current` breaks of what the law keeps at any control: its
    sign is v(a, b)'s, and its magnitude is from |v(a, b)| / off to
    |v(a, b)| / on, each within the card's arithmetic and v(a, b)'s last
    places, `delta_across`; a sign of a v(a, b) within those places is
    none."""
    if not math.isfinite(current):
        return ["a current that isn't finite"]
    found = Decimal(current)
    broken = []
    if abs(across) > delta_across and found * across <= 0:
        broken.append("a current of the other sign than v(a, b)'s")
    least = (abs(across) - delta_across) / Decimal(case.values.off) * (1 - ARITHMETIC)
    greatest = (abs(across) + delta_across) / Decimal(case.values.on) * (1 + ARITHMETIC)
    if abs(found) < least:
        broken.append("a current below off's")
    if abs(found) > greatest:
        broken.append("a current above on's")
    return broken


def held(
    reading: Reading,
    last_places: int = LAST_PLACES,
    across_places: int = LAST_PLACES,
) -> Held:
    """`reading` held to the law of its case, of the control within
    `last_places` last places of its reference magnitude and the voltage
    across within `across_places` of its own."""
    case = reading.case
    law = Law(case.values)
    with localcontext(_context()):
        control = case.control()
        across = case.across()
        delta = last_places * Decimal(math.ulp(case.magnitude()))
        delta_across = across_places * Decimal(math.ulp(case.across_magnitude()))
        conductance = law.conductance(control)
        slope = law.slope(control)
        low, high, least_slope, greatest_slope = law.ranges(control, delta)
        law_current = across * conductance
        law_transconductance = across * slope
        notes: list[str] = []
        if not math.isfinite(reading.current) or not math.isfinite(reading.card):
            notes.append("a current that isn't finite")
        if not (
            math.isfinite(reading.transconductance.real)
            and math.isfinite(reading.transconductance.imag)
        ):
            notes.append("a transconductance that isn't finite")

        def error(value: float, law_value: Decimal) -> Decimal:
            if not math.isfinite(value):
                return Decimal("Infinity")
            return abs(Decimal(value) - law_value)

        imaginary = reading.transconductance.imag
        return Held(
            reading=reading,
            law_current=law_current,
            law_transconductance=law_transconductance,
            current_error=error(reading.current, law_current),
            card_error=error(reading.card, law_current),
            transconductance_error=error(
                reading.transconductance.real, law_transconductance
            )
            + (
                abs(Decimal(imaginary))
                if math.isfinite(imaginary)
                else Decimal("Infinity")
            ),
            current_arithmetic=ARITHMETIC * abs(law_current),
            current_places=_excursion(across, delta_across, conductance, low, high),
            transconductance_arithmetic=ARITHMETIC
            * abs(across)
            * conductance
            * law.span
            / law.width,
            transconductance_places=_excursion(
                across, delta_across, slope, least_slope, greatest_slope
            ),
            notes=notes,
            broken=_invariants(reading.current, case, across, delta_across),
        )


def bench(cases: Sequence[Case], inverter: Block | None = None) -> Block:
    """One testbench of `cases`, each a switch S<i> of its own nets a<i>,
    b<i>, cp<i> and cn<i>, each pin held by a source of its own, A<i>,
    B<i>, P<i> and N<i>, but a cn at 0, grounded; P<i> drives cp with a
    unit AC magnitude. Where `inverter`, a gate of ports a, y, vdd and vss,
    it stands beside them as `DUT`, its input and supply at `VDD`'s 1.8 V,
    so that the deck holds MOSFETs, whose places a gradient reads."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    if inverter is not None:
        netlist.add("VDD", parts.vsource(1.8), p="vdd", n=GROUND)
        netlist.add("DUT", inverter, a="vdd", y="output", vdd="vdd", vss=GROUND)
    for i, case in enumerate(cases):
        a, b, cp = f"a{i}", f"b{i}", f"cp{i}"
        netlist.add(f"A{i}", parts.vsource(case.a), p=a, n=GROUND)
        netlist.add(f"B{i}", parts.vsource(case.b), p=b, n=GROUND)
        netlist.add(f"P{i}", parts.vsource(case.cp, ac=1.0), p=cp, n=GROUND)
        cn = GROUND
        if case.cn != 0.0:
            cn = f"cn{i}"
            netlist.add(f"N{i}", parts.vsource(case.cn), p=cn, n=GROUND)
        netlist.add(f"S{i}", case.values.part(), a=a, b=b, cp=cp, cn=cn)
    return netlist.build("switches", [ground(GROUND)])


_LISTED = re.compile(r"^\s*(device|i)\s+(.*)$")


def _card_currents(listing: str) -> dict[str, float]:
    """Each behavioural source's current, `i`, of ngspice's `show`, by its
    name in lower case."""
    found: dict[str, float] = {}
    in_block = False
    names: list[str] = []
    for line in listing.splitlines():
        if line.startswith(" ") and ":" in line and not line.startswith("  "):
            in_block = line.strip().startswith("ASRC:")
            names = []
            continue
        if not in_block:
            continue
        matched = _LISTED.match(line)
        if matched is None:
            continue
        words = matched.group(2).split()
        if matched.group(1) == "device":
            names = words
        else:
            found.update(zip(names, (float(w) for w in words), strict=True))
    return found


# The most cases of one deck: ngspice's time grows with the square of a
# deck's cases, 0.3 s for 500 and 13 s for 4,000, and linearly in decks of
# these.
DECK_CASES = 1000


# A die gradient, under which an operating point is solved to
# `GRADIENT_RELTOL`; of no finger in these benches but an inverter's beside
# them (`bench`).
GRADIENT = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)


def simulated(
    cases: Sequence[Case],
    *,
    gradient: bool = False,
    timeout: int = 300,
    inverter: Block | None = None,
) -> list[Reading]:
    """Each of `cases`, in decks of at most `DECK_CASES` of an operating
    point and an AC analysis at `FREQUENCY_HZ`, compiled by the deck
    compiler and simulated on the pinned ngspice through the kernel; under
    `GRADIENT` where `gradient`; each deck with `inverter` beside its
    switches where given (`bench`)."""
    readings: list[Reading] = []
    for start in range(0, len(cases), DECK_CASES):
        readings.extend(
            _simulated(cases[start : start + DECK_CASES], gradient, timeout, inverter)
        )
    return readings


def compiled(
    block: Block,
    analyses: Sequence[Analysis] = (Op(), Ac(FREQUENCY_HZ, FREQUENCY_HZ, 1)),
    *,
    gradient: bool = False,
) -> protocol_pb2.PlannedSimulation:
    """`block`'s simulation of `analyses` at 27 degC on gf180mcuD, compiled
    by the deck compiler; under `GRADIENT` where `gradient`. Raises
    ProtocolError where the compiler refuses it."""
    fixture = fixture_proto(block)
    if gradient and not any(a.HasField("places") for a in fixture.annotated):
        # A gradient reads the places of the testbench's fingers, of which it
        # has none without an inverter.
        fixture.annotated.add(module=fixture.testbench.top).places.SetInParent()
    (planned,) = measured.compiled(
        fixture,
        [simulation_proto(Simulation(tuple(analyses)))],
        Condition(_PDK, gradient=GRADIENT if gradient else None),
    )
    return planned


def outputs(
    planned: protocol_pb2.PlannedSimulation, timeout: int = 300
) -> dict[str, bytes]:
    """The outputs of `planned`'s request, by their names, as the pinned
    ngspice writes them and the kernel holds them."""
    with tempfile.TemporaryDirectory(prefix="switch-law-") as directory:
        return session_testing.simulated(
            planned.request,
            pdk_lib.models_root(_PDK),
            Path(directory),
            timeout=timeout,
        )


def _simulated(
    cases: Sequence[Case], gradient: bool, timeout: int, inverter: Block | None
) -> list[Reading]:
    outputs_ = outputs(compiled(bench(cases, inverter), gradient=gradient), timeout)
    (op,) = raw_testing.plots(outputs_["0_0.raw"])
    (ac,) = raw_testing.plots(outputs_["0_1.raw"])
    if len(ac.vectors["frequency"]) != 1:
        raise AssertionError(f"{len(ac.vectors['frequency'])} AC points, not 1")
    cards = _card_currents(outputs_["0_devices.show"].decode())
    readings = []
    for i, case in enumerate(cases):
        current = op.vectors[f"i(vb{i})"]
        transconductance = ac.vectors[f"i(vb{i})"]
        readings.append(
            Reading(
                case=case,
                current=float(np.real(current)[0]),
                card=cards[f"bs{i}"],
                transconductance=complex(transconductance[0]),
            )
        )
    return readings


# The tolerances of an operating point's solve: of `Op` and `Dc`, and of
# them under a die gradient (tolerances.rs).
STATIC_RELTOL = 1e-6
GRADIENT_RELTOL = 1e-9


def least_width(values: Values, reltol: float) -> float:
    """The least width of a switch's band that a deck whose operating point
    is solved to `reltol` takes (spice_writer.rs, `switch_least_width`), of
    the same doubles in the same order: four last places of the control's
    node, |threshold| + width/2, move the law's ln G, whose slope across the
    band is at most 1.5 ln(off/on), by at most `reltol`."""
    places = 4.0 * sys.float_info.epsilon * 1.5 * math.log(values.off / values.on)
    return places * abs(values.threshold) / (reltol - places / 2.0)


def supported(values: Values, reltol: float = STATIC_RELTOL) -> bool:
    """Whether `values` are legal and a deck whose operating point is solved
    to `reltol` takes them."""
    return legal(values) and values.width >= least_width(values, reltol)


def legal(values: Values) -> bool:
    """Whether `values` are within the validators' bounds."""
    return (
        1e-6 <= values.on <= 1e15
        and 1e-6 <= values.off <= 1e15
        and values.off >= 2 * values.on
        and abs(values.threshold) <= 1e6
        and 1e-9 <= values.width <= 1e6
        and values.width >= 1e-9 * abs(values.threshold)
    )


def _at(values: Values, s: float, level: float) -> tuple[float, float]:
    """The pins' levels of the control at place `s` of `values`' band, the
    low pin at `level`: v(cp) the double nearest level + threshold +
    (s - 1/2) width."""
    with localcontext(_context()):
        control = Decimal(values.threshold) + (Decimal(s) - Decimal("0.5")) * Decimal(
            values.width
        )
        return float(Decimal(level) + control), level


# The corners: pairs of resistances, the widest, a typical, and three a
# factor of 2 apart, at the bounds' two ends and between.
PAIRS = ((1e-6, 1e15), (1e3, 1e12), (1e-6, 2e-6), (5e14, 1e15), (1e3, 2e3))
WIDTHS = (
    1e-9,
    3.2e-9,
    1e-8,
    1e-7,
    1e-6,
    1e-5,
    1e-4,
    1e-3,
    1.001e-3,
    1e-2,
    0.1,
    1.0,
    10.0,
    1e3,
    1e6,
)
THRESHOLDS = (
    0.0,
    3.3,
    -3.3,
    math.pi,
    1 / 3,
    -13.123567987675,
    1e6,
    -1e6,
    -999999.123456789,
)
# The control's places: two outside the band, its two ends, two a
# five-hundredth inside them, and four more inside.
PLACES = (-0.25, 0.0, 0.002, 0.1, 0.25, 0.5, 0.75, 0.998, 1.0, 1.25)
# The control's low pin: grounded, and at levels.
LEVELS = (0.0, 3.3, -1e6)


def corners(
    pairs: Sequence[tuple[float, float]] = PAIRS,
    widths: Sequence[float] = WIDTHS,
    thresholds: Sequence[float] = THRESHOLDS,
    places: Sequence[float] = PLACES,
    levels: Sequence[float] = LEVELS,
) -> Iterator[Case]:
    """Each combination of the corners' values, places and levels that an
    ngspice deck takes, each threshold's least such width among the
    widths."""
    for on, off in pairs:
        for threshold in thresholds:
            least = max(
                1e-9, least_width(Values(on, off, threshold, 1.0), STATIC_RELTOL)
            )
            for width in sorted({*widths, least}):
                values = Values(on, off, threshold, width)
                if not supported(values):
                    continue
                for level in levels:
                    for s in places:
                        cp, cn = _at(values, s, level)
                        yield Case(values, cp, cn, label=f"corner s={s} level={level}")


def across(
    places: Sequence[float] = (0.0, 0.25, 0.5, 0.75, 1.0),
) -> Iterator[Case]:
    """Switches whose a and b stand at a level, of 1 V, 1 mV and 1 uV
    across them: the widest switch, a typical one and a comparator's band
    of 1 nV, the control's low pin grounded."""
    for values in (
        Values(1e-6, 1e15, 0.5, 0.1),
        Values(1e3, 1e12, 0.5, 0.1),
        Values(1e3, 1e12, 0.0, 1e-9),
    ):
        for level in (0.0, 3.3, 1e3, 1e6, -1e6):
            for voltage in (1.0, 1e-3, 1e-6):
                for s in places:
                    cp, cn = _at(values, s, 0.0)
                    yield Case(
                        values,
                        cp,
                        cn,
                        a=level + voltage,
                        b=level,
                        label=f"across s={s} level={level} across={voltage}",
                    )


def common_mode() -> Iterator[Case]:
    """Narrow bands at a threshold of 0 whose control's pins both stand at
    a level of either sign, -1 MV, -800 kV, 800 kV and 1 MV, the high pin
    on each double from eight below to eight above the low pin's, 1 V
    across: the widest switch, a typical one and one of a factor of 2,
    in bands of 1 nV to 2 nV, of which four last places of the level
    are most."""
    for (on, off), width, level, step in product(
        ((1e-6, 1e15), (1e3, 1e12), (1e3, 2e3)),
        (1e-9, 1.1e-9, 1.3e-9, 1.5e-9, 1.7e-9, 2e-9),
        (-1e6, 1e6, -8e5, 8e5),
        range(-8, 9),
    ):
        cp = level
        for _ in range(abs(step)):
            cp = math.nextafter(cp, -math.inf if step < 0 else math.inf)
        yield Case(
            Values(on, off, 0.0, width),
            cp,
            level,
            label=f"common mode {step} last places from {level}",
        )


def _log_uniform(draw: random.Random, low: float, high: float) -> float:
    return 10 ** draw.uniform(math.log10(low), math.log10(high))


def drawn(count: int, seed: int) -> Iterator[Case]:
    """`count` cases drawn within the bounds from `seed`: resistances and
    their ratio log-uniform, thresholds of many digits at every magnitude,
    widths log-uniform from the least legal or within twice it, the control
    mostly in and near the band, both control pins at a level in two of
    three, and a and b at a level, a voltage across of 1 V or log-uniform
    from 1 uV to 1 kV, in one of three."""
    draw = random.Random(seed)
    made = 0
    while made < count:
        on = _log_uniform(draw, 1e-6, 5e14)
        off = min(on * _log_uniform(draw, 2.0, 1e15 / on), 1e15)
        kind = draw.random()
        if kind < 0.1:
            threshold = 0.0
        elif kind < 0.3:
            threshold = draw.choice(THRESHOLDS)
        else:
            threshold = draw.choice((-1, 1)) * _log_uniform(draw, 1e-12, 1e6)
        least = max(1e-9, 1e-9 * abs(threshold))
        if draw.random() < 0.5:
            width = _log_uniform(draw, least, 1e6)
        else:
            width = least * (1 + draw.random())
        values = Values(on, off, threshold, width)
        if not legal(values):
            continue
        s = draw.uniform(-0.3, 1.3)
        level = 0.0
        if draw.random() < 2 / 3:
            level = draw.choice((-1, 1)) * _log_uniform(draw, 1e-3, 1e6)
        cp, cn = _at(values, s, level)
        a, b = 1.0, 0.0
        if draw.random() < 1 / 3:
            b = draw.choice((-1, 1)) * _log_uniform(draw, 1e-3, 1e6)
            across = 1.0 if draw.random() < 0.5 else _log_uniform(draw, 1e-6, 1e3)
            a = b + draw.choice((-1, 1)) * across
        made += 1
        yield Case(
            values,
            cp,
            cn,
            a=a,
            b=b,
            label=f"drawn s={s:.4f} level={level:.6g}",
        )


# A review's cases of the card that read v(cp, cn) itself, whose solve
# cancelled the control's transconductance times each pin's level: 1.17 MA
# through the first, 1.31 times its allowance and above the switch's on,
# where the law is 445 kA; -1.23 kA through the second, where it is +201 A.
REVIEWED = (
    Case(
        Values(1e-6, 1e15, 0.0, 1.1e-9),
        -999999.9999999995,
        -1e6,
        label="reviewed: above on",
    ),
    Case(
        Values(1e-6, 1e15, 0.0, 1e-9),
        1000000.0000000002,
        1e6,
        label="reviewed: of the other sign",
    ),
)

# The regular regression's corners: every pair, threshold, place and level,
# of the bands at the bounds' ends, between, and each threshold's least; and
# its drawn cases, and the sweep's.
REGULAR_WIDTHS = (1e-9, 3.2e-9, 1e-8, 1e-6, 1e-3, 1.001e-3, 1.0, 1e6)
REGULAR_DRAWN = ((2000, 1),)
SWEEP_DRAWN = ((20000, 1), (40000, 2))


def regression(sweep: bool, reltol: float = STATIC_RELTOL) -> list[Case]:
    """The regression's cases that a deck whose operating point is solved to
    `reltol` takes: the corners, the common mode's matrix, a review's two, a
    and b at a level, and drawn ones; every corner and more drawn in the
    sweep."""
    found = [
        *(corners() if sweep else corners(widths=REGULAR_WIDTHS)),
        *common_mode(),
        *REVIEWED,
        *across(),
    ]
    for count, seed in SWEEP_DRAWN if sweep else REGULAR_DRAWN:
        found.extend(drawn(count, seed))
    return [case for case in found if supported(case.values, reltol)]


def described(held: Held) -> str:
    """`held`'s case, its figures, the law's and each's share of its
    tolerance, for a test's message."""
    reading = held.reading
    return (
        f"{reading.case} ({reading.case.label}): of their tolerances "
        f"{', '.join(f'{r:.3g}' for r in held.ratios())}; law I "
        f"{float(held.law_current):.17g}, read {reading.current:.17g}, card "
        f"{reading.card:.17g}; law gm {float(held.law_transconductance):.17g}, read "
        f"{reading.transconductance}"
    )
