# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A switch's control in a transient on the pinned ngspice, as the deck
compiler writes it (ledare/toolbox/ngspice/docs/decisions.md, "A switch is a
behavioural current source of its law, ..."): its control's resistor and
source first in their module, plus the older VCVS and conductance forms
that previously triggered KLU pivot growth on stock ngspice 47.

The double tail comparator's extraction on gf180mcuD, with switches of 1 kOhm
and 1 TOhm in place of its inputs' resistors, which a source `track` opens a
quarter period into the first cycle (testdata/double_tail_extracted_gf180mcuD.spice),
an offset scan's 60 cycles:

- around 1.65 V, the switches' control's low pin grounded and on a net that a
  source holds at 1 V: on stock unpatched ngspice 47, the step-2 VCVS card
  aborted with "Timestep too small" (at 49 ns on Linux x86-64 and at 4.1 ns
  on an arm64 Mac) because KLU kept its initial pivots across refactorizations
  without checking pivot growth. With `klu_refactor_rgrowth.patch`, the
  compiled deck (`R`+`G` first) matches the `direct` reading's time points
  exactly, and the rewritten `vcvs` form completes without aborting within
  5 % of that count;
- around 1.98 V at Monte Carlo seed 12, each MOSFET a unit of its own: on
  stock unpatched ngspice 47, the `vcvs` form took 8 % more time points on
  Linux (aborting at 4.9 ns on arm64 Mac) and the `conductance` form took
  17 % more on Linux (12.8 % more on Mac). With `klu_refactor_rgrowth.patch`,
  the compiled deck matches the `direct` reading's time points exactly, and
  both `vcvs` and `conductance` complete without aborting within 5 % of that
  count (25,082 vs 25,082 on Linux x86-64; the 5 % tolerance allows platform
  rounding / FMA differences in when re-pivoting triggers on arm64 macOS while
  still catching stock KLU's 8–17 % slowdown or abort).
"""

from __future__ import annotations

import re
import unittest
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import raw_testing, session_testing
from ledare.sim.mismatch import Unit, Units
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.framework.switch_law import Values
from ledare.spec.measurements.measurement_type import Simulation, Tran
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice import request_pb2

_GF = pdk_testing.load("gf180mcuD")
_TESTDATA = "ledare/spec/measurements/framework/testdata"
_EXTRACTION = "double_tail_extracted_gf180mcuD.spice"
_PORTS = ("inp", "inn", "clk", "clkb", "outp", "outn", "vdd", "vss")


@dataclass(frozen=True)
class _Scan:
    """The double tail comparator's offset scan as its post-layout
    simulations write it: its inputs' sources stepped through 60 cycles'
    differences from `-span` to `span`, around `common` (comparator.py,
    `stepped`), its clock a pulse of 5 ns at 3.3 V, whose edges take 100
    ps."""

    common: float
    span: float
    supply: float = 3.3
    period: float = 5e-9
    edge: float = 1e-10
    # The clock's high time, its half period less an edge, as the bench
    # writes it.
    width: float = 2.4e-9
    # Where `track` falls, from the supply to 0: a quarter period in, over
    # an edge.
    falls: tuple[float, float] = (1.25e-9, 1.35e-9)
    cycles: int = 60

    def differences(self) -> list[float]:
        """Each cycle's difference of the positive input less the
        negative (comparator_offset.py, `_scan`)."""
        return [float(d) for d in np.linspace(-self.span, self.span, self.cycles)]


# ComparatorOffset's scan of the typical corner, and of its Monte Carlo
# samples.
_TYPICAL = _Scan(common=1.65, span=0.006)
_SAMPLED = _Scan(common=1.98, span=0.06)


def _dut() -> Block:
    """The extraction, a block of its cards, with Ledare's estimate
    of its fingers' stress as its post-layout simulations take it, and each
    of its MOSFETs a unit of a device of its own, of which a Monte Carlo
    sample deals its random values (the block's layout would give each its
    schematic device and finger, ledare/layout/places.py)."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(own_path(f"{_TESTDATA}/{_EXTRACTION}"))
    assert path is not None, _EXTRACTION
    spice = Path(path).read_text()
    (subckt,) = re.findall(r"^\.subckt (\S+)", spice, re.MULTILINE)
    module = circuit_pb2.Module(
        name=subckt,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name=p) for p in _PORTS],
        cards=cards_testing.cards(spice),
    )
    units = tuple(
        Unit(instance, f"M{instance[1:]}", 0, cell)
        for instance, cell in re.findall(
            r"^(X\d+) \S+ \S+ \S+ \S+ (\S+)", spice, re.MULTILINE
        )
    )
    return Block(
        circuit_pb2.Package(top=subckt, modules=[module]),
        units=Units(lambda: units),
        stress_scale=1.0,
    )


def _stepped(scan: _Scan, sign: float) -> tuple[float, list[tuple[float, float]]]:
    """An input's source's DC value and its steps, the positive input's of
    `sign` 1 and the negative one's of -1 (comparator.py, `stepped`)."""
    period, d = scan.period, scan.differences()
    times = [0.0]
    levels = [scan.common + sign * d[0] / 2]
    for k in range(1, len(d)):
        change = k * period + period / 4
        times += [change, change + scan.edge]
        levels += [levels[-1], scan.common + sign * d[k] / 2]
    return levels[0], list(zip(times, levels))


def _bench(scan: _Scan, level: float | None = None) -> Block:
    """The comparator between its inputs' holding capacitors and its
    outputs' loads, each input's switch from its source to it, closed until
    `track` falls; their control's low pin grounded, or a net `ref` that a
    source holds at `level`, which `track` stands on."""
    vdd = scan.supply
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "DUT",
        _dut(),
        **{p: p for p in _PORTS if p != "vss"},
        vss=GROUND,
    )
    netlist.add("CDN", parts.capacitor(1.74e-12), a="dacn", b="inn")
    netlist.add("CDP", parts.capacitor(1.74e-12), a="dacp", b="inp")
    netlist.add("CLN", parts.capacitor(5e-15), a="outn", b=GROUND)
    netlist.add("CLP", parts.capacitor(5e-15), a="outp", b=GROUND)
    low = GROUND if level is None else "ref"
    switch = Values(1e3, 1e12, vdd / 2, 0.1).part()
    netlist.add("SDN", switch, a="dacn", b="inn", cp="track", cn=low)
    netlist.add("SDP", switch, a="dacp", b="inp", cp="track", cn=low)
    clock = {
        "delay_s": scan.period / 2,
        "rise_s": scan.edge,
        "fall_s": scan.edge,
        "width_s": scan.width,
        "period_s": scan.period,
    }
    netlist.add(
        "VCLK",
        parts.vsource(0.0, transient=parts.pulse(0.0, vdd, **clock)),
        p="clk",
        n=GROUND,
    )
    netlist.add(
        "VCLKB",
        parts.vsource(vdd, transient=parts.pulse(vdd, 0.0, **clock)),
        p="clkb",
        n=GROUND,
    )
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    for name, net, sign in (("VINN", "dacn", -1.0), ("VINP", "dacp", 1.0)):
        dc, steps = _stepped(scan, sign)
        netlist.add(name, parts.vsource(dc, transient=steps), p=net, n=GROUND)
    if level is not None:
        netlist.add("VREF", parts.vsource(level), p="ref", n=GROUND)
    start, end = scan.falls
    netlist.add(
        "VTRACK",
        parts.vsource(vdd, transient=[(0.0, vdd), (start, vdd), (end, 0.0)]),
        p="track",
        n=low,
    )
    return netlist.build("double_tail_switches", [ground(GROUND)])


def _transient(scan: _Scan) -> Tran:
    """The scan's cycles at a 400th of a period, as comparator.py's."""
    step = scan.period / 400
    return Tran(step, scan.period * scan.cycles, max_step_s=step)


def _compiled(
    bench: Block, analysis: Tran, condition: Condition, seeds: tuple[int, ...] = ()
) -> request_pb2.SessionRequest:
    """The deck of `bench`'s `analysis` at `condition`, of the Monte Carlo
    samples `seeds` alone where it deals mismatch."""
    (planned,) = measured.compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation((analysis,)))],
        condition,
        session_seeds=seeds,
    )
    return measured.alone(planned, condition.pdk).request


# The control's cards as the deck compiler writes them: its resistor, and
# its source, of the control's node and pins.
_RESISTOR = re.compile(r"^R(\S+)#control (\S+) 0 1\.0 noisy=0$")
_SOURCE = re.compile(r"^G(\S+)#control 0 (\S+) (\S+) (\S+) 1\.0$")


def _rewritten(
    request: request_pb2.SessionRequest, form: str
) -> request_pb2.SessionRequest:
    """`request` with each switch's control in `form`, each card in the
    switch's place: `vcvs`, the step-2 card, a VCVS of gain 1 that holds
    the node; `conductance`, that VCVS with 1 TOhm from the node to
    ground, the first fix; `direct`, the switch reading v(cp, cn), or
    v(cp) of a grounded cn, itself with no node."""
    lines = request.deck.split("\n")
    sources = {m[1]: m for m in map(_SOURCE.match, lines) if m}
    resistors = [line for line in lines if _RESISTOR.match(line)]
    if len(sources) != 2 or len(resistors) != 2:
        raise AssertionError(f"{sources} {resistors}")
    written = []
    for line in lines:
        if line in resistors or _SOURCE.match(line):
            continue
        name = line.split(" ", 1)[0]
        if name.startswith("B") and name[1:] in sources:
            _, node, cp, cn = sources[name[1:]].groups()
            if form == "direct":
                read = f"v({cp})" if cn == "0" else f"v({cp},{cn})"
                line = line.replace(f"v({node})", read)
            else:
                written.append(f"E{name[1:]}#control {node} 0 {cp} {cn} 1.0")
                if form == "conductance":
                    written.append(
                        f"R{name[1:]}#control {node} 0 1000000000000.0 noisy=0"
                    )
        written.append(line)
    changed = request_pb2.SessionRequest()
    changed.CopyFrom(request)
    changed.deck = "\n".join(written)
    return changed


@dataclass(frozen=True)
class _Run:
    """A transient's time points and the last of them, or where ngspice
    aborted it."""

    points: int
    end: float
    aborted: str | None


_ABORTED = re.compile(r"Timestep too small; time = ([0-9.e+-]+)")


def _run(request: request_pb2.SessionRequest, raw: str) -> _Run:
    """`request` on the pinned ngspice, its transient read from `raw`."""
    ran = session_testing.ran(request, pdk_lib.models_root(_GF), timeout=240)
    printed = (ran.stdout + ran.stderr).decode()
    aborted = _ABORTED.search(printed)
    (plot,) = raw_testing.plots(ran.outputs[raw])
    time = np.real(plot.vectors["time"])
    return _Run(len(time), float(time[-1]), aborted[1] if aborted else None)


class StepControlTest(unittest.TestCase):
    def assert_rewritten(self, request: request_pb2.SessionRequest, form: str) -> None:
        """`request`'s deck holds `form`'s cards for both switches and no
        other control's: a VCVS of each control's node, and of
        `conductance` 1 TOhm from it to ground too; of `direct`, none."""
        lines = request.deck.split("\n")
        vcvs = [line for line in lines if re.match(r"^E\S+#control ", line)]
        shunts = [
            line
            for line in lines
            if re.match(r"^R\S+#control \S+ 0 1000000000000\.0 noisy=0$", line)
        ]
        self.assertFalse([line for line in lines if _SOURCE.match(line)], form)
        self.assertFalse([line for line in lines if _RESISTOR.match(line)], form)
        self.assertEqual(len(vcvs), 0 if form == "direct" else 2, (form, vcvs))
        self.assertEqual(len(shunts), 2 if form == "conductance" else 0, (form, shunts))

    def assert_completes_near_points(
        self, run: _Run, expected: _Run, stop: float
    ) -> None:
        """`run` completes to `stop` without aborting and stays within 5 % of
        `expected`'s time-point count.

        Relaxed from exact equality for the rewritten `vcvs` and `conductance`
        forms because both rely on `klu_refactor_rgrowth.patch` re-pivoting
        mid-transient, and fused multiply-adds on arm64 macOS can shift when
        `klu_rgrowth` crosses the floor or triggers a timestep cutback. The
        5 % band matches the original test's healthy-vs-degraded boundary and
        still rejects stock KLU's 8–17 % slowdown or abort.
        """
        self.assertIsNone(run.aborted, run)
        self.assertAlmostEqual(run.end, stop, delta=stop * 1e-9)
        self.assertLessEqual(
            abs(run.points - expected.points),
            0.05 * expected.points,
            (run, expected),
        )

    def assert_completes_as_read_directly(
        self, request: request_pb2.SessionRequest, raw: str, stop: float
    ) -> _Run:
        """`request` completes its transient, with the exact time points of
        the same deck whose switches read their control's pins themselves
        (neither form triggers KLU pivot growth, so exact equality holds on
        both Linux x86-64 and arm64 macOS)."""
        found = _run(request, raw)
        self.assertIsNone(found.aborted, found)
        self.assertAlmostEqual(found.end, stop, delta=stop * 1e-9)
        rewritten = _rewritten(request, "direct")
        self.assert_rewritten(rewritten, "direct")
        direct = _run(rewritten, raw)
        self.assertIsNone(direct.aborted, direct)
        self.assertAlmostEqual(direct.end, stop, delta=stop * 1e-9)
        self.assertEqual(found.points, direct.points, (found, direct))
        return found

    def test_a_scan_after_layout_completes_for_compiled_and_vcvs_forms(self) -> None:
        """The typical corner's scan, the control's low pin grounded and on
        a net held at 1 V: the compiled deck matches the direct reading
        exactly, and with `klu_refactor_rgrowth.patch` the step-2 VCVS form
        (which aborted on stock KLU at 49 ns on Linux and 4.1 ns on arm64
        macOS) also completes cleanly within 5 % of its time points."""
        analysis = _transient(_TYPICAL)
        for level in (None, 1.0):
            with self.subTest(level=level):
                request = _compiled(_bench(_TYPICAL, level), analysis, Condition(_GF))
                found = self.assert_completes_as_read_directly(
                    request, "0_0.raw", analysis.stop_s
                )
                rewritten = _rewritten(request, "vcvs")
                self.assert_rewritten(rewritten, "vcvs")
                vcvs = _run(rewritten, "0_0.raw")
                self.assert_completes_near_points(vcvs, found, analysis.stop_s)

    def test_a_monte_carlo_scan_after_layout_takes_the_direct_readings_time_points(
        self,
    ) -> None:
        """The scan of Monte Carlo seed 12, the control's low pin grounded:
        the compiled deck matches the direct reading exactly, and with
        `klu_refactor_rgrowth.patch` both the step-2 VCVS form and the 1 TOhm
        conductance form (which took 8–17 % more time points or aborted on
        stock KLU) also complete cleanly within 5 % of its time points."""
        analysis = _transient(_SAMPLED)
        request = _compiled(
            _bench(_SAMPLED),
            analysis,
            Condition(_GF, sample=12, mismatch=True),
            seeds=(12,),
        )
        self.assertIn("setseed 12", request.deck)
        found = self.assert_completes_as_read_directly(
            request, "12_0.raw", analysis.stop_s
        )
        for form in ("vcvs", "conductance"):
            with self.subTest(form=form):
                rewritten = _rewritten(request, form)
                self.assert_rewritten(rewritten, form)
                old = _run(rewritten, "12_0.raw")
                self.assert_completes_near_points(old, found, analysis.stop_s)


if __name__ == "__main__":
    unittest.main()
