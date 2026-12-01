# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Simulates testbenches and compares with analytic results."""

from __future__ import annotations

import math
import subprocess
import tempfile
import unittest
from collections.abc import Mapping
from dataclasses import replace
from pathlib import Path
from typing import cast
from unittest.mock import patch

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
)
from ledare.sim import kernel, readback, session_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.simulator import (
    _LISTED,
    Ac,
    Dc,
    IntegrationMethod,
    Noise,
    Op,
    Probed,
    SimulationError,
    Tran,
    _Simulator,
    pdk_diodes,
    pdk_passives,
    probe_vector,
    probed,
)
from ledare.sim.tolerances import (
    DEFAULT_VNTOL_OPTION,
    STATIC_RELTOL,
    STATIC_RELTOL_OPTION,
    TRANSIENT_RELTOL,
    VNTOL,
    reltol,
)

_R = 1e3
_C = 1e-6


def _capture(
    directory: str,
    seed: int,
    options: tuple[str, ...] = ("option reltol=1e-6",),
    restore: tuple[str, ...] = (),
) -> list[str]:
    """The lines of a seed's capture of its operating point in a deck of a
    testbench without instances, whose `save` lines it leaves alone, at the
    options of the analysis before it, which `restore` puts back."""
    return [
        "destroy all",
        "set ledare_status = $sim_status",
        f"set ledare_point = {directory}/{seed}_op.raw",
        f"set ledare_listed = {directory}/{seed}_devices.show",
        *options,
        "op >& ledare_capture.log",
        *restore,
        "if $sim_status = 0",
        "write $ledare_point all",
        "set show_exact",
        f"show {_LISTED} > $ledare_listed",
        "unset show_exact",
        "else",
        "let no_operating_point = 1",
        "setscale no_operating_point",
        "write $ledare_point no_operating_point",
        "echo no operating point > $ledare_listed",
        "end",
        "set sim_status = $ledare_status",
        "unset ledare_status ledare_point ledare_listed",
    ]


def _rc_bench() -> Block:
    """VIN into R1 into C1, to ground: a first-order low-pass of `_R` and
    `_C`, a testbench of ideal parts, placed in their names' order."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("C1", parts.capacitor(_C), a="out", b=GROUND)
    netlist.add("R1", parts.resistor(_R), a="in", b="out")
    netlist.add(
        "VIN",
        parts.vsource(
            1.0,
            ac=1.0,
            transient=parts.pulse(0, 1, rise_s=1e-9, width_s=1, period_s=2),
        ),
        p="in",
        n=GROUND,
    )
    return netlist.build("testbench", [ground(GROUND)])


def _source_bench(
    *, waveforms: bool = False, drive: float = 1.0, bias: float = 1e-3
) -> Block:
    """Independent voltage/current sources with names that have no prefix."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "drive",
        parts.vsource(
            drive,
            ac=2.0,
            ac_phase_degrees=90,
            transient=parts.pulse(0, 0.25, rise_s=1e-9, width_s=1, period_s=2)
            if waveforms
            else None,
        ),
        p="voltage",
        n=GROUND,
    )
    netlist.add("voltage_load", parts.resistor(1e3), a="voltage", b=GROUND)
    netlist.add(
        "bias",
        parts.isource(
            bias,
            ac=1e-3,
            transient=parts.pulse(0, 0.5e-3, rise_s=1e-9, width_s=1, period_s=2)
            if waveforms
            else None,
        ),
        p=GROUND,
        n="current",
    )
    netlist.add("current_load", parts.resistor(2e3), a="current", b=GROUND)
    return netlist.build("sources", [ground(GROUND)])


class SourceUpdateTest(unittest.TestCase):
    def test_voltage_current_partial_updates_and_separate_runs(self) -> None:
        bench = _source_bench()
        original = bench.package.SerializeToString()
        simulator = _Simulator(None)
        points = simulator.run(
            bench,
            [
                Op(),
                Op(sources={"drive": 3, "bias": 2e-3}),
                Op(sources={"bias": -1e-3}),
                Op(),
                Tran(1e-4, 1e-3),
            ],
        )
        for point, (voltage, current) in zip(
            points[:4], ((1, 2), (3, 4), (3, -2), (3, -2)), strict=True
        ):
            self.assertAlmostEqual(point.scalar_v("voltage"), voltage)
            self.assertAlmostEqual(point.scalar_v("current"), current)
            self.assertAlmostEqual(point.scalar_i("drive"), -voltage / 1e3)
        np.testing.assert_allclose(np.real(points[4].v("voltage")), 3)
        np.testing.assert_allclose(np.real(points[4].v("current")), -2)
        # Keep the original positional probes argument of the convenience API.
        updated = simulator.op(bench, (), sources={"drive": -0.5})
        self.assertAlmostEqual(updated.scalar_v("voltage"), -0.5)
        self.assertAlmostEqual(updated.scalar_v("current"), 2)
        self.assertAlmostEqual(simulator.op(bench).scalar_v("voltage"), 1)
        self.assertEqual(bench.package.SerializeToString(), original)

    def test_dc_updates_retain_real_ac_and_transient_waveforms(self) -> None:
        bench = _source_bench(waveforms=True)
        original = bench.package.SerializeToString()
        op, ac, transient = _Simulator(None).run(
            bench,
            [
                Op(sources={"drive": 3, "bias": 2e-3}),
                Ac(1, 1),
                Tran(1e-4, 1e-3),
            ],
        )
        self.assertAlmostEqual(op.scalar_v("voltage"), 3)
        self.assertAlmostEqual(op.scalar_v("current"), 4)
        np.testing.assert_allclose(ac.v("voltage"), 2j, atol=1e-12)
        np.testing.assert_allclose(ac.v("current"), 2, atol=1e-12)
        self.assertAlmostEqual(
            float(np.interp(5e-4, transient.x, np.real(transient.v("voltage")))),
            0.25,
        )
        self.assertAlmostEqual(
            float(np.interp(5e-4, transient.x, np.real(transient.v("current")))),
            1,
        )
        self.assertEqual(bench.package.SerializeToString(), original)

    def test_monte_carlo_seeds_restart_from_schematic_values(self) -> None:
        bench = _source_bench()
        analyses = [Op(), Op(sources={"drive": 3, "bias": 2e-3}), Op()]
        for seed in (1, 2):
            with self.subTest(seed=seed):
                simulator = _Simulator(None, seed=seed, session_seeds=(1, 2))
                baseline, updated, retained = simulator.run(bench, analyses)
                self.assertAlmostEqual(baseline.scalar_v("voltage"), 1)
                self.assertAlmostEqual(baseline.scalar_v("current"), 2)
                for point in (updated, retained):
                    self.assertAlmostEqual(point.scalar_v("voltage"), 3)
                    self.assertAlmostEqual(point.scalar_v("current"), 4)
                deck = simulator.deck(bench, analyses, Path("/out"))
                self.assertEqual(deck.count("mc_source\n"), 2)
                self.assertEqual(deck.count("alter Vdrive dc = 3.0\n"), 2)
                self.assertEqual(deck.count("alter Ibias dc = 0.002\n"), 2)

    def test_snapshot_order_and_cache_identity(self) -> None:
        values = {"drive": cast(float, np.float64(2.125)), "bias": 0.75e-3}
        analysis = Op(sources=values)
        keyed = {analysis: "snapshot"}
        values["drive"] = 99
        self.assertEqual(list(analysis.sources), ["bias", "drive"])
        self.assertIs(type(analysis.sources["drive"]), float)
        with self.assertRaises(TypeError):
            cast(dict[str, float], analysis.sources)["drive"] = 99
        reordered = Op(sources={"bias": 0.75e-3, "drive": 2.125})
        changed = replace(analysis, sources={"drive": 2.25, "bias": 0.75e-3})
        self.assertEqual(keyed[reordered], "snapshot")
        self.assertEqual(len({analysis, reordered, changed}), 2)
        self.assertEqual(len({Op(), Op(sources={})}), 1)
        bench, simulator = _source_bench(), _Simulator(None)
        deck = simulator.deck(bench, [analysis], Path("/out"))
        self.assertEqual(deck, simulator.deck(bench, [reordered], Path("/out")))
        self.assertNotEqual(deck, simulator.deck(bench, [changed], Path("/out")))
        first = simulator.run(bench, [analysis])[0]
        second = simulator.run(bench, [reordered])[0]
        third = simulator.run(bench, [changed])[0]
        self.assertIs(first.plot, second.plot)
        self.assertIsNot(first.plot, third.plot)
        self.assertAlmostEqual(first.scalar_v("voltage"), 2.125)
        self.assertAlmostEqual(third.scalar_v("voltage"), 2.25)

    def test_empty_updates_preserve_the_original_deck(self) -> None:
        bench = _source_bench()
        deck = _Simulator(None).deck(bench, [Op()], Path("/out"))
        control = deck.split(".control\n", 1)[1].splitlines()
        self.assertEqual(control[0], "set filetype=binary")
        self.assertTrue(control[1].startswith("save "))
        self.assertEqual(
            control[2:],
            [
                "alter Ibias dc = 0.001",
                "alter Vdrive dc = 1.0",
                "destroy all",
                "option reltol=1e-6",
                "op",
                "write /out/0_0.raw all",
                *_capture("/out", 0),
                ".endc",
                ".end",
            ],
        )
        self.assertEqual(
            deck, _Simulator(None).deck(bench, [Op(sources={})], Path("/out"))
        )

    def test_invalid_source_requests_fail_before_simulation(self) -> None:
        for name in (
            "",
            "9drive",
            "drive\nquit",
            "drive\n",
            "drive;quit",
            "DUT.drive",
            "drive[dc]",
            "drive dc",
            1,
            None,
        ):
            with self.subTest(name=name):
                with self.assertRaisesRegex(ValueError, "source name"):
                    Op(sources={cast(str, name): 1})
        for value in (
            float("nan"),
            float("inf"),
            -float("inf"),
            1j,
            "1",
            None,
            True,
            1 << 4096,
        ):
            with self.subTest(value=value):
                with self.assertRaisesRegex(ValueError, "finite real DC value"):
                    Op(sources={"drive": cast(float, value)})
        with self.assertRaisesRegex(ValueError, "sources must be a mapping"):
            Op(sources=cast(Mapping[str, float], [("drive", 1)]))
        with self.assertRaisesRegex(ValueError, "differ only in case"):
            Op(sources={"drive": 1, "Drive": 2})
        bench = _source_bench()
        with patch.object(
            _Simulator, "_simulate", side_effect=AssertionError("simulated")
        ):
            for name in ("missing", "DRIVE", "Vdrive"):
                with self.subTest(name=name):
                    with self.assertRaisesRegex(
                        SimulationError, "exact schematic source name"
                    ):
                        _Simulator(None).op(bench, sources={name: 1})
            with self.assertRaisesRegex(SimulationError, "not an independent"):
                _Simulator(None).op(bench, sources={"voltage_load": 1})
            with self.assertRaisesRegex(SimulationError, "top-level device"):
                _Simulator(None).op(_divider(_halves()), sources={"DUT": 1})
            dependent = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            dependent.add(
                "voltage", parts.vcvs(2), p="out", n=GROUND, cp="in", cn=GROUND
            )
            dependent.add(
                "current", parts.vccs(1e-3), p="out", n=GROUND, cp="in", cn=GROUND
            )
            invalid = dependent.build("dependent", [ground(GROUND)])
            for name in ("voltage", "current"):
                with self.subTest(name=name):
                    with self.assertRaisesRegex(SimulationError, "not an independent"):
                        _Simulator(None).op(invalid, sources={name: 1})


class SharedLinesTest(unittest.TestCase):
    """The decks of testbenches that differ only in their own sources' DC
    values share every line up to what they save, after which each sets
    them, so that a solver session may simulate several
    (ledare/spec/merge/lib.rs)."""

    def test_an_operating_points_deck_sets_its_sources_after_its_shared_lines(
        self,
    ) -> None:
        simulator = _Simulator(None)
        analyses = [Op(), Ac(1, 10), Op(sources={"drive": 3})]
        decks = []
        for drive, bias in ((1.0, 1e-3), (1.25, -2e-3)):
            request, shared = simulator.shared_request(
                _source_bench(drive=drive, bias=bias), analyses
            )
            self.assertGreater(shared, 0)
            decks.append((request.deck[:shared], request.deck[shared:]))
        (first, own), (second, other) = decks
        self.assertEqual(first, second)
        self.assertTrue(
            first.endswith("\n") and first.splitlines()[-1].startswith("save ")
        )
        # The sources are at 0 in the netlist, and the testbench is named
        # by what its deck shares.
        self.assertIn("Vdrive voltage 0 DC 0.0 AC 2.0 90.0\n", first)
        self.assertIn("Ibias 0 current DC 0.0 AC 0.001 0.0\n", first)
        self.assertNotIn(_source_bench().name, first)
        self.assertEqual(
            own.splitlines()[:3],
            ["alter Ibias dc = 0.001", "alter Vdrive dc = 1.0", "destroy all"],
        )
        self.assertEqual(
            other.splitlines()[:2],
            ["alter Ibias dc = -0.002", "alter Vdrive dc = 1.25"],
        )
        bench = _source_bench()
        self.assertEqual(
            simulator.deck(bench, analyses, Path(kernel.OUTPUT)),
            first + own,
        )
        # Set so, the values are those of the schematic's sources.
        point, ac, updated = simulator.run(_source_bench(drive=1.25), analyses)
        self.assertAlmostEqual(point.scalar_v("voltage"), 1.25)
        self.assertAlmostEqual(point.scalar_v("current"), 2)
        np.testing.assert_allclose(ac.v("voltage"), 2j, atol=1e-12)
        self.assertAlmostEqual(updated.scalar_v("voltage"), 3)

    def test_a_monte_carlo_samples_deck_shares_its_lines_between_its_seeds_own(
        self,
    ) -> None:
        """Each seed's own lines set the sources after the circuit is read
        again and run its analyses, between the lines that it shares: the
        start, and each next seed's start (on gf180mcuD, after the seed's
        read-back, which reads the circuit again negated)."""
        simulator = _Simulator(None, seed=2, session_seeds=(1, 2))
        decks = []
        for drive in (1.0, 1.25):
            lowered = simulator.lowered(_source_bench(drive=drive), [Op(), Ac(1, 10)])
            self.assertEqual(len(lowered.seams), 3)
            deck = lowered.request.deck
            cuts = [0, lowered.shared, *lowered.seams, len(deck)]
            decks.append([deck[a:b] for a, b in zip(cuts, cuts[1:])])
        (first, own_1, between, own_2, end), other = decks
        self.assertEqual([first, between, end], [other[0], other[2], other[4]])
        self.assertNotEqual([own_1, own_2], [other[1], other[3]])
        self.assertEqual(first.splitlines()[-3:-1], ["setseed 1", "mc_source"])
        self.assertTrue(first.splitlines()[-1].startswith("save "))
        self.assertIn("Vdrive voltage 0 DC 0.0 AC 2.0 90.0\n", first)
        for seed, own in ((1, own_1), (2, own_2)):
            self.assertEqual(
                own.splitlines()[:2],
                ["alter Ibias dc = 0.001", "alter Vdrive dc = 1.0"],
            )
            # Its capture of its operating point is its own too.
            self.assertTrue(
                own.endswith(
                    "".join(
                        f"{line}\n"
                        for line in [
                            f"write @LEDARE_OUTPUT@/{seed}_1.raw all",
                            # At the AC analysis's tolerance.
                            *_capture("@LEDARE_OUTPUT@", seed, ("option reltol=1e-3",)),
                        ]
                    )
                )
            )
        self.assertTrue(between.startswith("setseed 2\nmc_source\nsave "))
        self.assertEqual(end, ".endc\n.end\n")
        # Set so, the values are those of the schematic's sources.
        point, _ = simulator.run(_source_bench(drive=1.25), [Op(), Ac(1, 10)])
        self.assertAlmostEqual(point.scalar_v("voltage"), 1.25)

    def test_transients_and_dc_sweeps_share_nothing(self) -> None:
        bench = _source_bench(drive=1.25)
        for simulator, analyses in (
            (_Simulator(None), [Op(), Tran(1e-4, 1e-3)]),
            (_Simulator(None), [Dc("drive", 0, 1, 0.5)]),
            (_Simulator(None), [Noise("voltage", "drive", 1.0, 1e6)]),
            (_Simulator(None, seed=1, session_seeds=(1, 2)), [Op(), Tran(1e-4, 1e-3)]),
            (
                _Simulator(None, seed=1, session_seeds=(1, 2)),
                [Noise("voltage", "drive", 1.0, 1e6)],
            ),
        ):
            with self.subTest(analyses=analyses, seed=simulator.seed):
                request, shared = simulator.shared_request(bench, analyses)
                self.assertEqual(shared, 0)
                self.assertFalse(simulator.shares(analyses))
                self.assertIn(f"* ledare testbench {bench.name}\n", request.deck)
                self.assertIn("Vdrive voltage 0 DC 1.25 AC 2.0 90.0\n", request.deck)
                self.assertNotIn("alter Vdrive dc = 1.25", request.deck)


class SolverTest(unittest.TestCase):
    def test_every_deck_selects_klu(self) -> None:
        bench = _source_bench()
        lines = _Simulator(None).deck(bench, [Op()], Path("/out")).splitlines()
        self.assertEqual(lines[1], ".options klu")

    def test_each_analysis_selects_its_tolerance(self) -> None:
        # ngspice keeps an option across analyses: 1e-6 for operating
        # points and DC sweeps, its default for AC and transients.
        for analysis, tolerance in (
            (Op(), "1e-6"),
            (Dc("VIN", 0, 1, 0.1), "1e-6"),
            (Ac(1e3, 1e6), "1e-3"),
            (Tran(0.1, 1.0), "1e-3"),
            (Noise("out", "VIN", 1.0, 1e6), "1e-3"),
        ):
            with self.subTest(analysis=type(analysis).__name__):
                first = analysis.command().splitlines()[0]
                self.assertEqual(first, f"option reltol={tolerance}")

    def test_the_static_and_transient_tolerances_as_numbers(self) -> None:
        """What a check reads of an `Op`'s tolerance, and of a transient's,
        is what its command says, read strictly, so that another option in
        the string fails rather than giving its value."""
        self.assertEqual(Op().command().splitlines()[0], "option reltol=1e-6")
        self.assertEqual(STATIC_RELTOL, 1e-6)
        # A transient's, as its command says it.
        self.assertEqual(Tran(0.1, 1.0).command().splitlines()[0], "option reltol=1e-3")
        self.assertEqual(TRANSIENT_RELTOL, 1e-3)
        for option in ("option reltol=1e-6 abstol=1e-12", "option abstol=1e-12"):
            with self.subTest(option=option):
                with self.assertRaisesRegex(ValueError, "sets reltol alone"):
                    reltol(option)

    def test_no_deck_without_a_gradient_sets_vntol(self) -> None:
        """`VNTOL` is ngspice's default, 1 uV, which holds only while no
        deck that Ledare writes without a gradient and no PDK's `spiceinit`
        sets vntol; a deck under a gradient restores it as that default
        (`DEFAULT_VNTOL_OPTION`)."""
        self.assertEqual(VNTOL, 1e-6)
        self.assertEqual(
            float(DEFAULT_VNTOL_OPTION.removeprefix("option vntol=")), VNTOL
        )
        deck = _Simulator(None).deck(_source_bench(), [Op()], Path("/out"))
        self.assertNotIn("vntol", deck.lower())
        for analysis in (
            Op(),
            Dc("VIN", 0, 1, 0.1),
            Ac(1e3, 1e6),
            Tran(0.1, 1.0),
            Noise("out", "VIN", 1.0, 1e6),
        ):
            with self.subTest(analysis=type(analysis).__name__):
                self.assertNotIn("vntol", analysis.command().lower())
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                spiceinit = pdk_lib.load(name).descriptor.simulation.spiceinit
                self.assertNotIn("vntol", " ".join(spiceinit).lower())

    def test_ngspice_solves_with_klu(self) -> None:
        # ngspice ignores an option that it doesn't know, and knows `klu`
        # only where it is built with KLU: what it prints says which solver
        # it used.
        ngspice, environment = kernel.ngspice()
        with tempfile.TemporaryDirectory() as directory:
            deck = Path(directory) / "deck.cir"
            deck.write_text(
                _Simulator(None).deck(_source_bench(), [Op()], Path(directory))
            )
            run = subprocess.run(
                [ngspice, "-b", "-n", str(deck)],
                capture_output=True,
                text=True,
                env=environment,
                cwd=directory,
                timeout=60,
                check=True,
            )
        self.assertIn("Using KLU as Direct Linear Solver", run.stdout + run.stderr)


class NoiseTest(unittest.TestCase):
    def test_deck_saves_noise_vectors_and_restores_klu(self) -> None:
        bench = _rc_bench()
        without = _Simulator(None).deck(bench, [Ac(1.0, 1e6)], Path("/out"))
        for vector in (
            "onoise_spectrum",
            "inoise_spectrum",
            "onoise_total",
            "inoise_total",
        ):
            self.assertNotIn(vector, without)
        deck = _Simulator(None).deck(
            bench, [Noise("out", "VIN", 1.0, 1e6, 10)], Path("/out")
        )
        control = deck.split(".control\n", 1)[1].splitlines()
        self.assertEqual(control[0], "set filetype=binary")
        self.assertEqual(
            control[1],
            "save v(in) v(out) i(VVIN) "
            "onoise_spectrum inoise_spectrum onoise_total inoise_total",
        )
        # And each device's contribution to the totals, of R1 alone.
        self.assertEqual(control[2], "save onoise_total_rr1")
        self.assertEqual(
            control[3:],
            [
                "destroy all",
                "option reltol=1e-3",
                "unset sqrnoise",
                "option sparse",
                "noise v(out) VVIN dec 10 1.0 1000000.0 1",
                "option klu",
                "setplot previous",
                "write /out/0_0.raw all",
                "setplot next",
                "write /out/0_0_noise.raw all",
                # As the noise analysis's own operating point: on SPARSE,
                # at its tolerance.
                *_capture(
                    "/out",
                    0,
                    ("option sparse", "option reltol=1e-3"),
                    ("option klu",),
                ),
                ".endc",
                ".end",
            ],
        )

    def test_invalid_noise_requests_fail_before_simulation(self) -> None:
        for output in ("", "9out", "out)\nquit", "out;quit", "out in", 1, None):
            with self.subTest(output=output):
                with self.assertRaisesRegex(ValueError, "output net name"):
                    Noise(cast(str, output), "VIN", 1.0, 1e6)
        for source in ("", "9VIN", "VIN\nquit", "VIN;quit", "DUT.VIN", "VIN dc", 1):
            with self.subTest(source=source):
                with self.assertRaisesRegex(ValueError, "source name"):
                    Noise("out", cast(str, source), 1.0, 1e6)
        for start, stop in (
            (0.0, 1e6),
            (-1.0, 1e6),
            (1e-200, 1e6),
            (1e307, 1e308),
            (float("nan"), 1e6),
            (float("inf"), 1e6),
            (1.0, float("inf")),
            (True, 1e6),
            ("1", 1e6),
            (1.0, None),
            (1 << 4096, 1e6),
        ):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(ValueError, "positive finite real"):
                    Noise("out", "VIN", cast(float, start), cast(float, stop))
        one_ulp = math.nextafter(1.0, math.inf)
        for start, stop in (
            (1e6, 1.0),
            (1.0, 1.0),
            (1.0, one_ulp),
            # 4 ULPs in Python, which ngspice's decimal parser rounds to 3 ULPs.
            (3.0, 3.0000000000000018),
        ):
            with self.subTest(equal_or_reversed=(start, stop)):
                with self.assertRaisesRegex(ValueError, "must exceed start_hz"):
                    Noise("out", "VIN", start, stop)
        # The smallest accepted relative span (1e-12) always produces both
        # plots in ngspice, so `setplot previous` selects the spectra plot.
        narrow = _Simulator(None).noise(
            _rc_bench(), "out", "VIN", 3.0, 3.0 * (1.0 + 1e-12), 1
        )
        self.assertGreaterEqual(len(narrow.x), 1)
        self.assertTrue(np.all(narrow.onoise > 0))
        for points in (0, -5, True, 1.5, "10", 1 << 31):
            with self.subTest(points=points):
                with self.assertRaisesRegex(
                    ValueError, "positive integer|between 1 and"
                ):
                    Noise("out", "VIN", 1.0, 1e6, cast(int, points))
        bench = _source_bench()
        with patch.object(
            _Simulator, "_simulate", side_effect=AssertionError("simulated")
        ):
            with self.assertRaisesRegex(SimulationError, "not a net"):
                _Simulator(None).noise(bench, "missing", "drive", 1.0, 1e6)
            with self.assertRaisesRegex(SimulationError, "is ground"):
                _Simulator(None).noise(bench, GROUND, "drive", 1.0, 1e6)
            for name in ("missing", "DRIVE", "Vdrive"):
                with self.subTest(source=name):
                    with self.assertRaisesRegex(
                        SimulationError, "exact schematic source name"
                    ):
                        _Simulator(None).noise(bench, "voltage", name, 1.0, 1e6)
            for name in ("voltage_load", "bias"):
                with self.subTest(source=name):
                    with self.assertRaisesRegex(
                        SimulationError, "not a voltage source"
                    ):
                        _Simulator(None).noise(bench, "voltage", name, 1.0, 1e6)
            for ac_mag in (0.0, float("nan"), float("inf"), -float("inf")):
                with self.subTest(ac_magnitude=ac_mag):
                    bad_ac = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                    bad_ac.add("VIN", parts.vsource(1.0, ac=ac_mag), p="in", n=GROUND)
                    bad_ac.add("R1", parts.resistor(1e3), a="in", b="out")
                    with self.assertRaisesRegex(
                        SimulationError, "nonzero finite AC magnitude"
                    ):
                        _Simulator(None).noise(
                            bad_ac.build("bad_ac", [ground(GROUND)]),
                            "out",
                            "VIN",
                            1.0,
                            1e6,
                        )

    def test_ngspice_uses_sparse_for_noise_and_klu_after(self) -> None:
        ngspice, environment = kernel.ngspice()
        with tempfile.TemporaryDirectory() as directory:
            deck = Path(directory) / "deck.cir"
            deck.write_text(
                _Simulator(None).deck(
                    _rc_bench(),
                    [Noise("out", "VIN", 1.0, 1e5, 5), Ac(1.0, 1e5, 5)],
                    Path(directory),
                )
            )
            run = subprocess.run(
                [ngspice, "-b", "-n", str(deck)],
                capture_output=True,
                text=True,
                env=environment,
                cwd=directory,
                timeout=60,
                check=True,
            )
        output = run.stdout + run.stderr
        sparse_at = output.find("Using SPARSE 1.3 as Direct Linear Solver")
        klu_at = output.find("Using KLU as Direct Linear Solver", sparse_at)
        self.assertGreaterEqual(sparse_at, 0, output)
        self.assertGreater(klu_at, sparse_at, output)

    def test_ac_after_noise_gives_the_bytes_of_ac_alone(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        vdd = pdk.device_class("core").nominal_supply
        dut = inverter(NoParameters(), pdk)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
        netlist.add("VIN", parts.vsource(vdd / 2, ac=1.0), p="in", n=GROUND)
        bench = netlist.build("noise_then_ac", [ground(GROUND)])
        simulator = _Simulator(pdk)
        ngspice, environment = kernel.ngspice()
        ac = Ac(1.0, 1e8, 10)
        # Keep both decks on the same netlist (without shared-session `alter`,
        # which changes the title and parses DC floats in the last bit) so the
        # only difference between the two runs is `Noise` running before `Ac`.
        with patch.object(_Simulator, "shares", lambda *_: False):
            alone_request = simulator.request(bench, [ac])
        alone = kernel.execute(
            alone_request,
            pdk_lib.models_root(pdk),
            ngspice,
            environment,
            timeout=300,
        )
        after = kernel.execute(
            simulator.request(bench, [Noise("out", "VIN", 1.0, 1e8, 10), ac]),
            pdk_lib.models_root(pdk),
            ngspice,
            environment,
            timeout=300,
        )
        alone_waves = {w.name: w.raw for w in alone.waveforms}
        after_waves = {w.name: w.raw for w in after.waveforms}
        self.assertEqual(after_waves["0_1.raw"], alone_waves["0_0.raw"])

    def test_ideal_resistor_density_matches_thermal_noise(self) -> None:
        # At 27 degC (300.15 K), an ideal resistor of _R = 1 kohm has thermal
        # noise voltage density sqrt(4 * k * T * R). Across _rc_bench()'s RC
        # low-pass, the input-referred density is sqrt(4kTR) at every
        # frequency and the output density is sqrt(4kTR) / |1 + j*2*pi*f*R*C|.
        result = _Simulator(None, temperature_c=27.0).noise(
            _rc_bench(), "out", "VIN", 1.0, 1e5, points_per_decade=10
        )
        expected_freq = np.logspace(0, 5, 51)
        np.testing.assert_allclose(result.x, expected_freq, rtol=1e-12)
        k_boltzmann = 1.380649e-23
        expected_input = math.sqrt(4.0 * k_boltzmann * 300.15 * _R)
        expected_output = expected_input / np.sqrt(
            1.0 + (2.0 * math.pi * expected_freq * _R * _C) ** 2
        )
        np.testing.assert_allclose(result.inoise, expected_input, rtol=1e-4)
        np.testing.assert_allclose(result.onoise, expected_output, rtol=1e-4)
        self.assertFalse(result.onoise.flags.writeable)
        self.assertFalse(result.inoise.flags.writeable)
        # Even if a PDK's spiceinit sets `sqrnoise`, `unset sqrnoise` keeps
        # amplitude spectral density in V/sqrt(Hz).
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        changed = type(descriptor)()
        changed.CopyFrom(descriptor)
        changed.simulation.spiceinit.append("set sqrnoise")
        with_sqrnoise = _Simulator(Pdk(changed), temperature_c=27.0).noise(
            _rc_bench(), "out", "VIN", 1.0, 1e5, points_per_decade=10
        )
        np.testing.assert_allclose(with_sqrnoise.onoise, expected_output, rtol=1e-4)
        op = _Simulator(None).op(_rc_bench())
        with self.assertRaisesRegex(KeyError, "onoise_spectrum"):
            _ = op.onoise
        with self.assertRaisesRegex(KeyError, "inoise_spectrum"):
            _ = op.inoise

    def test_monte_carlo_seeds_run_noise_after_mc_source(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        vdd = pdk.device_class("core").nominal_supply
        dut = inverter(NoParameters(), pdk)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
        netlist.add("VIN", parts.vsource(vdd / 2, ac=1.0), p="in", n=GROUND)
        bench = netlist.build("mc_noise", [ground(GROUND)])
        mismatch = tuple(
            (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
        )
        spectra: list[np.ndarray] = []
        for seed in (1, 2):
            simulator = _Simulator(
                pdk, params=mismatch, seed=seed, session_seeds=(1, 2), mismatch=True
            )
            result = simulator.noise(bench, "out", "VIN", 1.0, 1e8, 5)
            self.assertTrue(np.all(result.onoise > 0))
            self.assertTrue(np.all(result.inoise > 0))
            spectra.append(result.onoise)
            deck = simulator.deck(
                bench, [Noise("out", "VIN", 1.0, 1e8, 5)], Path("/out")
            )
            self.assertEqual(deck.count("onoise_spectrum"), 2)
            # Each seed's noise analysis and its capture after it.
            self.assertEqual(deck.count("option sparse\n"), 4)
            self.assertEqual(deck.count("option klu\n"), 4)
        self.assertFalse(np.array_equal(spectra[0], spectra[1]))

    def test_pdk_resistor_without_thermal_noise_is_refused(self) -> None:
        """Planning a Noise analysis refuses a circuit holding a PDK resistor
        whose descriptor says its models don't give thermal noise, in a
        schematic child module or in ExternalSpice, while allowing plain `R`
        wiring resistors in ExternalSpice."""
        pdk = pdk_lib.load("gf180mcuD")
        resistor_class = pdk.resistor_class("poly_high")
        self.assertFalse(resistor_class.descriptor.noise.thermal)
        child = Netlist()
        child.add(
            "RPDK",
            resistor_class.resistor(l=10_000),
            a="a",
            b="y",
            body="vss",
        )
        block = child.build("res_stage", [inp("a"), out("y"), ground("vss")])
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
        netlist.add("DUT", block, a="in", y="out", vss=GROUND)
        netlist.add("C1", parts.capacitor(1e-12), a="out", b=GROUND)
        schematic_bench = netlist.build("pdk_res_schematic", [ground(GROUND)])
        with self.assertRaisesRegex(
            SimulationError,
            r"res_stage.*RPDK.*poly_high.*ppolyf_u_1k.*thermal noise",
        ):
            _Simulator(pdk).lowered(schematic_bench, [Noise("out", "VIN", 1.0, 1e6)])

        # Extracted SPICE with a PDK resistor subcircuit instance is refused.
        extracted_res = Block(
            circuit_pb2.Package(
                top="ext_res",
                modules=[
                    circuit_pb2.Module(
                        name="ext_res",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name=p) for p in ("a", "y", "vss")],
                        external_spice=circuit_pb2.ExternalSpice(
                            subckt="ext_res",
                            spice=".subckt ext_res a y vss\n"
                            "XR0 a y vss ppolyf_u_1k r_width=1u r_length=10u\n"
                            ".ends\n",
                        ),
                    )
                ],
            )
        )
        ext_netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        ext_netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
        ext_netlist.add("DUT", extracted_res, a="in", y="out", vss=GROUND)
        ext_netlist.add("C1", parts.capacitor(1e-12), a="out", b=GROUND)
        ext_bench = ext_netlist.build("pdk_res_extracted", [ground(GROUND)])
        with self.assertRaisesRegex(
            SimulationError,
            r"ext_res\.XR0.*poly_high.*ppolyf_u_1k.*thermal noise",
        ):
            _Simulator(pdk).lowered(ext_bench, [Noise("out", "VIN", 1.0, 1e6)])

        # Extracted SPICE with plain wiring R cards (and no PDK resistor) is allowed.
        wiring = Block(
            circuit_pb2.Package(
                top="wiring_only",
                modules=[
                    circuit_pb2.Module(
                        name="wiring_only",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name=p) for p in ("a", "y")],
                        external_spice=circuit_pb2.ExternalSpice(
                            subckt="wiring_only",
                            spice=".subckt wiring_only a y\nR0 a y 1000\n.ends\n",
                        ),
                    )
                ],
            )
        )
        wiring_netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        wiring_netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
        wiring_netlist.add("DUT", wiring, a="in", y="out")
        wiring_netlist.add("C1", parts.capacitor(1e-12), a="out", b=GROUND)
        wiring_bench = wiring_netlist.build("wiring_noise", [ground(GROUND)])
        result = _Simulator(pdk).noise(wiring_bench, "out", "VIN", 1.0, 1e5, 5)
        self.assertTrue(np.all(result.onoise > 0))

        # An uninstantiated module containing an unmodeled PDK resistor does
        # not block a Noise analysis of a circuit that never places it.
        unused_package = circuit_pb2.Package()
        unused_package.CopyFrom(wiring_bench.package)
        unused_package.modules.append(block.module)
        unused_bench = Block(unused_package)
        unused_result = _Simulator(pdk).noise(unused_bench, "out", "VIN", 1.0, 1e5, 5)
        self.assertTrue(np.all(unused_result.onoise > 0))


class TransientMethodTest(unittest.TestCase):
    def test_each_command_selects_its_own_method(self) -> None:
        self.assertEqual(
            Tran(0.1, 1.0).command(),
            "option reltol=1e-3\noption method=trap\ntran 0.1 1.0",
        )
        self.assertEqual(
            Tran(0.1, 1.0, 0.2, method="gear").command(),
            "option reltol=1e-3\noption method=gear\ntran 0.1 1.0 0 0.2",
        )
        self.assertEqual(
            Tran(0.1, 1.0, 0.2).command(),
            Tran(0.1, 1.0, 0.2, method="trapezoidal").command(),
        )

    def test_invalid_methods_fail_before_simulation(self) -> None:
        for method in ("trap", "euler", "gear\nquit", "", None, 1):
            with self.subTest(method=method):
                with self.assertRaisesRegex(ValueError, "integration method"):
                    Tran(0.1, 1.0, method=cast(IntegrationMethod, method))
                with self.assertRaisesRegex(ValueError, "integration method"):
                    _Simulator(None).tran(
                        _rc_bench(), 0.1, 1.0, method=cast(IntegrationMethod, method)
                    )

    def test_real_methods_are_isolated_between_analyses_and_seeds(self) -> None:
        tau = _R * _C
        bench = _rc_bench()
        simulator = _Simulator(None)
        default = Tran(tau / 20, 5 * tau, tau / 10)
        gear = replace(default, method="gear")
        times = tau * np.array([0.25, 0.5, 1.0, 2.0, 4.0])
        # Both wrappers retain the existing positional max step and probes.
        default_result = simulator.tran(bench, tau / 20, 5 * tau, tau / 10, ())
        gear_result = simulator.tran(
            bench, tau / 20, 5 * tau, tau / 10, (), method="gear"
        )
        self.assertEqual(default_result.analysis, default)
        self.assertEqual(gear_result.analysis, gear)
        default_values = np.interp(
            times, default_result.x, np.real(default_result.v("out"))
        )
        gear_values = np.interp(times, gear_result.x, np.real(gear_result.v("out")))
        for values in (default_values, gear_values):
            np.testing.assert_allclose(values, 1 - np.exp(-times / tau), atol=0.002)
        # The real solver must select distinct methods; metadata or deck
        # changes alone cannot satisfy the isolation comparisons below.
        self.assertGreater(float(np.max(np.abs(default_values - gear_values))), 1e-6)

        # Ending with Gear also tests that the next seed starts with trap.
        analyses = [default, gear, Op(), default, gear]
        for simulator in (
            simulator,
            _Simulator(None, seed=1, session_seeds=(1, 2)),
            _Simulator(None, seed=2, session_seeds=(1, 2)),
        ):
            with self.subTest(seed=simulator.seed):
                results = simulator.run(bench, analyses)
                self.assertAlmostEqual(results[2].scalar_v("out"), 1.0)
                for index, expected in (
                    (0, default_values),
                    (1, gear_values),
                    (3, default_values),
                    (4, gear_values),
                ):
                    result = results[index]
                    np.testing.assert_allclose(
                        np.interp(times, result.x, np.real(result.v("out"))),
                        expected,
                        rtol=0,
                        atol=1e-8,
                    )


class IdealCircuitTest(unittest.TestCase):
    def test_operating_point(self) -> None:
        result = _Simulator(None).op(_rc_bench())
        self.assertAlmostEqual(result.scalar_v("out"), 1.0, places=6)
        self.assertAlmostEqual(result.scalar_i("VIN"), 0.0, places=9)

    def test_ac_cutoff(self) -> None:
        result = _Simulator(None).ac(_rc_bench(), 1.0, 1e5, points_per_decade=200)
        magnitude = np.abs(result.v("out"))
        cutoff = 1 / (2 * math.pi * _R * _C)
        measured = float(np.interp(1 / math.sqrt(2), magnitude[::-1], result.x[::-1]))
        self.assertAlmostEqual(measured / cutoff, 1.0, delta=0.01)

    def test_transient_time_constant(self) -> None:
        tau = _R * _C
        result = _Simulator(None).tran(
            _rc_bench(), tau / 100, 5 * tau, max_step_s=tau / 100
        )
        value = float(np.interp(tau, result.x, np.real(result.v("out"))))
        self.assertAlmostEqual(value, 1 - math.exp(-1), delta=0.01)

    def test_a_transient_of_nodes_named_error_is_no_error(self) -> None:
        """ngspice prints the initial transient solution by its nodes'
        names, each at the beginning of a line, which the kernel doesn't
        take for its messages of an error (ledare/sim/solver/lib.rs,
        `reported_error`)."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("V1", parts.vsource(1.0), p="error", n=GROUND)
        netlist.add("R1", parts.resistor(_R), a="error", b="error_amp")
        netlist.add("C1", parts.capacitor(_C), a="error_amp", b=GROUND)
        tau = _R * _C
        result = _Simulator(None).tran(
            netlist.build("errors", [ground(GROUND)]),
            tau / 100,
            5 * tau,
            max_step_s=tau / 100,
        )
        np.testing.assert_allclose(np.real(result.v("error")), 1.0)
        self.assertAlmostEqual(
            float(np.real(result.v("error_amp"))[-1]), 1.0, delta=0.01
        )

    def test_several_analyses_in_one_session(self) -> None:
        op, dc = _Simulator(None).run(_rc_bench(), [Op(), Dc("VIN", 0, 2, 0.5)])
        self.assertAlmostEqual(op.scalar_v("out"), 1.0)
        np.testing.assert_allclose(np.real(dc.v("out")), [0, 0.5, 1, 1.5, 2], atol=1e-9)

    def test_numpy_numbers(self) -> None:
        # np.float64 is a float, but numpy 1's type stubs don't say so.
        start, stop = cast(float, np.float64(0)), cast(float, np.float64(1))
        result = _Simulator(None).dc(_rc_bench(), "VIN", start, stop, 0.5)
        np.testing.assert_allclose(np.real(result.v("out")), [0, 0.5, 1], atol=1e-9)

    def test_failed_analysis_is_an_error(self) -> None:
        with self.assertRaises(SimulationError):
            _Simulator(None).dc(_rc_bench(), "NOPE", 0, 1, 0.1)

    def test_failed_middle_analysis_cannot_write_an_earlier_plot(self) -> None:
        with self.assertRaises(SimulationError):
            _Simulator(None).run(
                _rc_bench(),
                [Dc("VIN", 0, 1, 0.5), Dc("NOPE", 0, 1, 0.5), Dc("VIN", 0, 2, 0.5)],
            )

    def test_unknown_vector_lists_known_ones(self) -> None:
        result = _Simulator(None).op(_rc_bench())
        with self.assertRaisesRegex(KeyError, "v\\(out\\)"):
            result.v("missing")


@schematic_script
def inverter(p: NoParameters, pdk: Pdk) -> str:
    del p
    core = pdk.device_class("core")
    pw = 4 * core.min_width_nm
    nw = 2 * core.min_width_nm
    length = core.min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {pw}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {nw}, l = {length})
    """


buffer = schematic_script(
    "buffer",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stage"), a = "a", y = "mid", vdd = "vdd", vss = "vss")
    instance("X2", child("stage"), a = "mid", y = "y", vdd = "vdd", vss = "vss")
    """,
    children={"stage": inverter},
    module=__name__,
)


def _bench(dut: Block, vdd: float, vin: float) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    netlist.add("VIN", parts.vsource(vin), p="in", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _divider(dut: Block) -> Block:
    """A testbench of `dut`, a two-port divider from a to y, driven with 1 V
    and loaded with 1 kohm."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(1.0), p="in", n="gnd")
    netlist.add("DUT", dut, a="in", y="out")
    netlist.add("RL", parts.resistor(1e3), a="out", b="gnd")
    return netlist.build("bench", [ground("gnd")])


def _halves() -> Block:
    """Two resistors from a to y, with the net between them named "R1.b"."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("R1", parts.resistor(1e3), a="a", b="R1.b")
    netlist.add("R2", parts.resistor(1e3), a="R1.b", b="y")
    return netlist.build("halves", [inp("a"), out("y")])


def _extracted_halves() -> Block:
    """`_halves` in an instance X1, as SPICE text like that of an extracted
    layout, whose nets inside X1 are named `XX1.<net>`."""
    module = circuit_pb2.Module(
        name="halves_extracted",
        kind=circuit_pb2.Module.TESTBENCH,
        ports=[
            circuit_pb2.Port(name="a", direction=circuit_pb2.Port.INPUT),
            circuit_pb2.Port(name="y", direction=circuit_pb2.Port.OUTPUT),
        ],
        external_spice=circuit_pb2.ExternalSpice(
            subckt="halves_extracted",
            spice=(
                ".subckt halves_extracted a y\n"
                "R0 a XX1.mid.n0 999\n"
                "R1 XX1.mid.n0 XX1.mid 1\n"
                "R2 XX1.mid y 1000\n"
                ".ends\n"
            ),
        ),
    )
    return Block(circuit_pb2.Package(top=module.name, modules=[module]))


class GradientTest(unittest.TestCase):
    """The places of the fingers that a simulation under a gradient takes
    from the blocks of its testbench (see ledare/sim/gradient.py)."""

    _GRADIENT = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)

    def _inverters(self, *xs: float) -> Block:
        """A testbench of inverters X1, X2, ..., the fingers of each at x nm
        of `xs`."""
        stage = inverter(NoParameters(), pdk_lib.load("sky130A"))
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
        for index, x in enumerate(xs, 1):
            found = (Place("MN", "nmos", x, 0), Place("MP", "pmos", x, 0))
            placed = replace(stage, places=Places(lambda found=found: found))
            netlist.add(
                f"X{index}", placed, a="vdd", y=f"y{index}", vdd="vdd", vss="gnd"
            )
        return netlist.build("inverters", [ground("gnd")])

    def test_a_testbench_without_places_is_an_error(self) -> None:
        with self.assertRaisesRegex(
            SimulationError, "no block in it has the places of its fingers"
        ):
            _Simulator(None, gradient=self._GRADIENT).op(_rc_bench())

    def test_blocks_of_one_module_have_the_same_places(self) -> None:
        simulator = _Simulator(pdk_lib.load("sky130A"), gradient=self._GRADIENT)
        # The deck, which names its output files in a directory that it
        # doesn't write to.
        deck = simulator.deck(self._inverters(1e5, 1e5), [Op()], Path("/out"))
        # 10 V/m at 100 um.
        self.assertIn("VXMN_f0_gradient a XMN_f0_gradient_gate DC 0.001\n", deck)
        with self.assertRaisesRegex(
            SimulationError, "blocks of module .* at different places"
        ):
            simulator.deck(self._inverters(-1e5, 1e5), [Op()], Path("/out"))

    def test_static_analyses_converge_further_under_a_gradient(self) -> None:
        """Under a gradient, an `Op` and a `Dc` converge at reltol=1e-9 and
        vntol=1e-12, a gradient's figure being a difference far below the
        microvolt to which the default vntol converges, and each then
        restores the default vntol, which ngspice keeps across analyses, as
        does the capture of the operating point after an `Op` or a `Dc`; no
        other analysis changes, nor a deck without a gradient."""
        simulator = _Simulator(pdk_lib.load("sky130A"), gradient=self._GRADIENT)
        bench = self._inverters(1e5)
        op = Op()
        dc = Dc("VDD", 0, 1.8, 0.1)
        ac = Ac(1e3, 1e6)
        tran = Tran(1e-9, 1e-8)
        tight = "option reltol=1e-9\noption vntol=1e-12\n"
        restored = "option vntol=1e-6\n"
        deck = simulator.deck(bench, [op, ac, dc, tran], Path("/out"))
        self.assertIn(f"{tight}op\n{restored}write /out/0_0.raw all\n", deck)
        self.assertIn(f"{tight}dc VVDD 0.0 1.8 0.1\n{restored}write ", deck)
        self.assertIn(f"destroy all\n{ac.command()}\nwrite ", deck)
        self.assertIn(f"destroy all\n{tran.command()}\nwrite ", deck)
        self.assertNotIn(STATIC_RELTOL_OPTION, deck)
        # The `Op`'s and the `Dc`'s: the capture after the transient is at
        # its tolerance.
        self.assertEqual(deck.count("vntol"), 4)
        # After an `Op`, the capture converges as it did.
        after = simulator.deck(bench, [op], Path("/out"))
        self.assertEqual(after.count("vntol"), 4)
        self.assertIn(f"{tight}op >& ledare_capture.log\n{restored}if ", after)
        # Without an `Op` or a `Dc`, a deck sets no vntol.
        for analyses in ([ac], [tran]):
            with self.subTest(analyses=analyses):
                alone = simulator.deck(bench, analyses, Path("/out"))
                self.assertNotIn("vntol", alone)
        # Without a gradient, nothing changes.
        plain = _Simulator(pdk_lib.load("sky130A")).deck(bench, [op, ac], Path("/out"))
        self.assertIn(f"{STATIC_RELTOL_OPTION}\nop\nwrite ", plain)
        self.assertNotIn("vntol", plain)

    def test_a_gradient_s_operating_point_leaves_its_session_s_vntol(self) -> None:
        """A gradient that shifts no finger, a current factor's along x with
        every finger at x=0, leaves the netlist as it is without one, so its
        deck shares its lines with a deck without a gradient, and a solver
        session may simulate both (ledare/spec/merge/lib.rs): what the
        gradient's `Op` tightens doesn't reach the other request, whose
        operating points are the same, to the bit, after it as alone."""
        pdk = pdk_lib.load("sky130A")
        module = circuit_pb2.Module(
            name="inverter_extracted",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vdd", "vss")],
            external_spice=circuit_pb2.ExternalSpice(
                subckt="inverter_extracted",
                spice=".subckt inverter_extracted a y vdd vss\n"
                "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
                "X1 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n"
                ".ends inverter_extracted\n",
            ),
        )
        dut = replace(
            Block(circuit_pb2.Package(top=module.name, modules=[module])),
            places=Places(
                lambda: (
                    Place("MN", "nmos", 0, 1000, instance="X0"),
                    Place("MP", "pmos", 0, -1000, instance="X1"),
                )
            ),
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(1.8), p="vdd", n=GROUND)
        netlist.add("VIN", parts.vsource(0.8), p="in", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        plain = _Simulator(pdk)
        gradient = replace(plain, gradient=Gradient("current_factor", "nmos", 1, 0, 10))
        tight = gradient.lowered(bench, [Op(sources={"VIN": 0.9})])
        scan = plain.lowered(
            bench, [Op(sources={"VIN": 0.1 + i * 0.008}) for i in range(201)]
        )
        prefix = tight.request.deck[: tight.shared]
        self.assertEqual(prefix, scan.request.deck[: scan.shared])
        # The session's deck: the shared lines, the gradient's own, then
        # the scan's, as the merge tool joins them.
        own = tight.request.deck[tight.shared :].removesuffix(".endc\n.end\n")
        together = session_pb2.SessionRequest()
        together.CopyFrom(scan.request)
        together.deck = (
            prefix
            + own.replace("0_0.raw", "tight.raw")
            + scan.request.deck[scan.shared :]
        )
        together.outputs.add(name="tight.raw", plot_prefix=Op.plot_prefix)
        ngspice, environment = kernel.ngspice()
        root = pdk_lib.models_root(pdk)
        after = kernel.execute(together, root, ngspice, environment, timeout=120)
        alone = kernel.execute(scan.request, root, ngspice, environment, timeout=120)
        self.assertEqual(
            [w.raw for w in after.waveforms if w.name != "tight.raw"],
            [w.raw for w in alone.waveforms],
        )

    def test_ngspice_runs_a_gradient_s_tolerances(self) -> None:
        """ngspice simulates a deck under a gradient, its `Op` at the
        gradient's tolerances and its `Ac` after it at the default vntol."""
        gradient = _Simulator(pdk_lib.load("sky130A"), gradient=self._GRADIENT)
        op, ac = gradient.run(self._inverters(0.0), [Op(), Ac(1e3, 1e6)])
        self.assertTrue(math.isfinite(op.scalar_v("y1")))
        self.assertEqual(len(ac.x), 61)


class ProbeTest(unittest.TestCase):
    def test_nets_named_with_dots(self) -> None:
        bench = _divider(_halves())
        self.assertEqual(probe_vector(bench, "DUT.R1.b"), "v(xDUT.R1.b)")
        # A module's net of the name comes before its instance's.
        self.assertEqual(
            probed(bench, "DUT.R1.b"), Probed(("DUT",), "R1.b", "v(xDUT.R1.b)")
        )
        result = _Simulator(None).op(bench, probes=["DUT.R1.b"])
        self.assertAlmostEqual(result.scalar_v("R1.b", inside=["DUT"]), 2 / 3)

    def test_nets_inside_spice_text_are_flat(self) -> None:
        # A probe finds X1's net mid, whether X1 is an instance or, in an
        # extracted layout, part of a flat netlist.
        nested = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        nested.add("X1", _halves(), a="a", y="y")
        schematic = _divider(nested.build("nested", [inp("a"), out("y")]))
        extracted = _divider(_extracted_halves())
        self.assertEqual(probe_vector(schematic, "DUT.X1.R1.b"), "v(xDUT.xX1.R1.b)")
        self.assertEqual(probe_vector(extracted, "DUT.X1.mid"), "v(xDUT.XX1.mid)")
        # Its net is read inside the instances that the schematic places.
        self.assertEqual(
            probed(schematic, "DUT.X1.R1.b"),
            Probed(("DUT", "X1"), "R1.b", "v(xDUT.xX1.R1.b)"),
        )
        self.assertEqual(
            probed(extracted, "DUT.X1.mid"),
            Probed(("DUT", "X1"), "mid", "v(xDUT.XX1.mid)"),
        )
        result = _Simulator(None).op(extracted, probes=["DUT.X1.mid"])
        self.assertAlmostEqual(result.scalar_v("mid", inside=["DUT", "X1"]), 2 / 3)

    def test_probes_must_name_nets(self) -> None:
        bench = _divider(_halves())
        with self.assertRaisesRegex(SimulationError, "no instance 'X9' or net"):
            probe_vector(bench, "DUT.X9.mid")
        with self.assertRaisesRegex(SimulationError, "not inside an instance"):
            probe_vector(bench, "out")
        with self.assertRaisesRegex(SimulationError, "is an instance, not a net"):
            probe_vector(bench, "DUT")
        with self.assertRaisesRegex(SimulationError, "has no net 'X1.nope'"):
            probe_vector(_divider(_extracted_halves()), "DUT.X1.nope")
        # ngspice names a port's node as the parent does.
        with self.assertRaisesRegex(SimulationError, "'y' is a port of halves"):
            probe_vector(bench, "DUT.y")
        # Names of elements in SPICE text are no nets.
        with self.assertRaisesRegex(SimulationError, "has no net 'R0'"):
            probe_vector(_divider(_extracted_halves()), "DUT.R0")


class PdkCircuitTest(unittest.TestCase):
    def test_a_deck_includes_each_library_section_from_its_file(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        bench = _rc_bench()
        deck = _Simulator(pdk, "tt").request(bench, [Op()]).deck
        self.assertNotRegex(deck, r"(?im)^\.lib\b")
        self.assertIn(
            '.include "@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/'
            'sm141064.ngspice.typical.section"\n',
            deck,
        )

    def test_a_request_reads_no_copy_of_the_models(self) -> None:
        """A request names the copy of the models that it simulates with by
        the kernel's placeholder, which the kernel puts in the copy's place,
        whether or not its samples deal mismatch, so that planning, which
        lowers every request, needs only the PDK's descriptor in its
        runfiles, and no copy."""
        pdk = pdk_lib.load("gf180mcuD")
        read = AssertionError("lowering looked for a copy of the models")
        with (
            patch.object(pdk_lib, "models_root", side_effect=read),
            patch.object(pdk_lib, "mismatch_root", side_effect=read),
        ):
            for simulator in (
                _Simulator(pdk, "tt"),
                _Simulator(pdk, "tt", seed=1, mismatch=True),
            ):
                with self.subTest(mismatch_models=simulator.mismatch_models):
                    deck = simulator.request(_rc_bench(), [Op()]).deck
                    self.assertIn('.include "@LEDARE_MODELS@/gf180mcuD/', deck)

    def test_soacheck_is_refused(self) -> None:
        """With soacheck, ngspice adds a parameter after each `.lib` line,
        which a deck that includes the sections' files has none of."""
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        changed = type(descriptor)()
        changed.CopyFrom(descriptor)
        changed.simulation.spiceinit.append("set soacheck")
        with self.assertRaisesRegex(SimulationError, "soacheck"):
            _Simulator(Pdk(changed), "tt").request(_rc_bench(), [Op()])

    def test_a_deck_includes_its_mosfet_corners_sections_then_its_passive_corners(
        self,
    ) -> None:
        """At a MOSFET corner and a passive corner, a deck of a circuit with
        a PDK resistor includes the sections that the descriptor gives
        every corner, the MOSFET corner's and then its passive corner's:
        GF180MCU's MOSFET corner and its resistors' and capacitors' sections
        apart, SKY130's section of the two together, which its mixed
        corners name PMOS first. A circuit without the PDK's resistors and
        capacitors, of ideal elements here, takes the typical passive
        corner's sections at every passive corner."""

        def included(
            name: str, corner: str, passive: str, pdk_resistor: bool
        ) -> list[str]:
            pdk = pdk_lib.load(name)
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VR", parts.vsource(1.0), p="r", n=GROUND)
            resistor = (
                pdk.resistor_class("poly_high").resistor(l=10_000)
                if pdk_resistor
                else parts.resistor(1e3)
            )
            pins = {"body": GROUND} if pdk_resistor else {}
            netlist.add("R", resistor, a="r", b=GROUND, **pins)
            bench = netlist.build("resistor", [ground(GROUND)])
            deck = _Simulator(pdk, corner, passive_corner=passive).deck(
                bench, [Op()], Path("/out")
            )
            return [
                line.split(".")[-2]
                for line in deck.splitlines()
                if line.startswith(".include") and line.endswith('.section"')
            ]

        for name, corner, passive, expected in (
            ("gf180mcuD", "ff", "hl", ["cap_mim", "ff", "res_ss", "mimcap_ff"]),
            (
                "gf180mcuD",
                "tt",
                "tt",
                ["cap_mim", "typical", "res_typical", "mimcap_typical"],
            ),
            ("sky130A", "fs", "hl", ["sf_hl"]),
            ("sky130A", "tt", "lh", ["lh"]),
            ("sky130A", "sf", "tt", ["fs"]),
        ):
            with self.subTest(pdk=name, corner=corner, passive_corner=passive):
                self.assertEqual(included(name, corner, passive, True), expected)
        for name, corner, passive, expected in (
            (
                "gf180mcuD",
                "ff",
                "hl",
                ["cap_mim", "ff", "res_typical", "mimcap_typical"],
            ),
            ("sky130A", "fs", "hl", ["sf"]),
        ):
            with self.subTest(pdk=name, corner=corner, ideal=passive):
                self.assertEqual(included(name, corner, passive, False), expected)
        with self.assertRaisesRegex(
            SimulationError,
            "gf180mcuD has no passive corner 'ht' with its corner ff; it has hh, "
            "hl, lh, ll, tt",
        ):
            _Simulator(pdk_lib.load("gf180mcuD"), "ff", passive_corner="ht").deck(
                _source_bench(), [Op()], Path("/out")
            )

    def test_pdk_passives_are_found_in_every_module(self) -> None:
        """A PDK resistor or capacitor inside a module that the bench places
        counts as one in the bench, and so does a module of SPICE text, as
        an extracted netlist's, whose devices nothing reads; ideal elements
        and MOSFETs don't."""
        pdk = pdk_lib.load("gf180mcuD")
        side = pdk.capacitor_class("mim").descriptor.min_width_nm
        devices = {
            "resistor": (
                pdk.resistor_class("poly_high").resistor(l=10_000),
                {"a": "a", "b": "y", "body": "y"},
            ),
            "capacitor": (
                pdk.capacitor_class("mim").capacitor(w=side, l=side),
                {"a": "a", "b": "y"},
            ),
            "ideal": (parts.resistor(1e3), {"a": "a", "b": "y"}),
        }
        found: dict[str, bool] = {}
        for name, (part, pins) in devices.items():
            # Ideal elements go in a testbench's module alone.
            child = (
                Netlist(kind=circuit_pb2.Module.TESTBENCH)
                if name == "ideal"
                else Netlist()
            )
            child.add("D", part, **pins)
            block = child.build(f"child_{name}", [inout("a"), inout("y")])
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VIN", parts.vsource(1.0), p="in", n=GROUND)
            netlist.add("X1", block, a="in", y=GROUND)
            bench = netlist.build(f"bench_{name}", [ground(GROUND)])
            top = next(m for m in bench.package.modules if m.name == bench.package.top)
            self.assertFalse(
                any(d.WhichOneof("kind").startswith("pdk") for d in top.netlist.devices)
            )
            found[name] = pdk_passives(bench.package)
        self.assertEqual(found, {"resistor": True, "capacitor": True, "ideal": False})
        mosfets = _bench(buffer(NoParameters(), pdk), 3.3, 0).package
        self.assertFalse(pdk_passives(mosfets))
        extracted = circuit_pb2.Package()
        extracted.CopyFrom(mosfets)
        extracted.modules.add(
            name="extracted",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            external_spice=circuit_pb2.ExternalSpice(
                subckt="extracted", spice=".subckt extracted a\n.ends\n"
            ),
        )
        self.assertTrue(pdk_passives(extracted))

    def test_a_deck_includes_the_diodes_sections_where_its_circuit_has_one(
        self,
    ) -> None:
        """GF180MCU's diodes' models load where a circuit has a diode, in
        a module that the bench places or in a module of SPICE text that
        names a diode class's cell, as Magic extracts one, a D card of the
        model, after the sections of every corner; and in no other deck,
        which is as it was without them. The extracted diode simulates as
        the schematic's, its area and perimeter alike."""
        pdk = pdk_lib.load("gf180mcuD")
        diode = pdk.diode_class("ndiode").diode(w=1000, l=1000)

        def included(bench: Block) -> list[str]:
            deck = _Simulator(pdk, "tt").deck(bench, [Op()], Path("/out"))
            return [
                line.split(".")[-2]
                for line in deck.splitlines()
                if line.startswith(".include") and line.endswith('.section"')
            ]

        child = Netlist()
        child.add("D", diode, a="y", c="a")
        block = child.build("child_diode", [inout("a"), inout("y")])
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(1.0), p="in", n=GROUND)
        netlist.add("X1", block, a="in", y=GROUND)
        with_diode = netlist.build("bench_diode", [ground(GROUND)])
        self.assertTrue(pdk_diodes(with_diode.package, pdk.descriptor))
        self.assertEqual(included(with_diode)[:2], ["cap_mim", "diode_typical"])
        mosfets = _bench(buffer(NoParameters(), pdk), 3.3, 0)
        self.assertFalse(pdk_diodes(mosfets.package, pdk.descriptor))
        self.assertNotIn("diode_typical", included(mosfets))
        # As Magic writes a GF180MCU diode of 1 by 1 um, anode first
        # (ledare/layout/eda_test.py).
        extracted = Block(
            circuit_pb2.Package(
                top="extracted_diode",
                modules=[
                    circuit_pb2.Module(
                        name="extracted_diode",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name=p) for p in ("a", "y")],
                        external_spice=circuit_pb2.ExternalSpice(
                            subckt="extracted_diode",
                            spice=".subckt extracted_diode a y\n"
                            "D0 y a diode_nd2ps_03v3 pj=4u area=1p\n.ends\n",
                        ),
                    )
                ],
            )
        )
        currents = []
        for dut in (block, extracted):
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VIN", parts.vsource(-0.6), p="in", n=GROUND)
            netlist.add("X1", dut, a="in", y=GROUND)
            bench = netlist.build(f"forward_{dut.name}", [ground(GROUND)])
            self.assertTrue(pdk_diodes(bench.package, pdk.descriptor))
            self.assertEqual(included(bench)[:2], ["cap_mim", "diode_typical"])
            currents.append(_Simulator(pdk, "tt").op(bench).scalar_i("VIN"))
        self.assertGreater(abs(currents[0]), 1e-9)
        self.assertAlmostEqual(currents[1] / currents[0], 1, delta=1e-9)

    def test_source_updates_retain_one_physical_mismatch_sample(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        device = pdk.device_class("core").nmos(w=1000, l=500)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("control", parts.vsource(1.0), p="gate", n=GROUND)
        netlist.add("fixed", parts.vsource(1.0), p="fixed_gate", n=GROUND)
        for name, gate in (("drain", "gate"), ("reference", "fixed_gate")):
            netlist.add(name, parts.vsource(1.65), p=name, n=GROUND)
            netlist.add("M_" + name, device, d=name, g=gate, s=GROUND, b=GROUND)
        bench = netlist.build("mismatch_sources", [ground(GROUND)])
        original = bench.package.SerializeToString()
        params = tuple(
            (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
        )
        analyses = [
            Op(),
            Op(sources={"control": 0.8}),
            Op(sources={"control": 1.1}),
            Op(sources={"control": 1.0}),
        ]
        references: list[float] = []
        for seed in (1, 2):
            with self.subTest(seed=seed):
                simulator = _Simulator(
                    pdk, params=params, seed=seed, session_seeds=(1, 2), mismatch=True
                )
                points = simulator.run(bench, analyses)
                reference = points[0].scalar_i("reference")
                self.assertLess(reference, -1e-6)
                references.append(reference)
                np.testing.assert_allclose(
                    [point.scalar_i("reference") for point in points],
                    reference,
                    rtol=0,
                    atol=1e-12,
                )
                self.assertAlmostEqual(
                    points[0].scalar_i("drain"),
                    points[-1].scalar_i("drain"),
                    delta=1e-12,
                )
                self.assertGreater(
                    abs(points[1].scalar_i("drain") - points[2].scalar_i("drain")),
                    1e-6,
                )
                # The same seed also has the same realization without the
                # other seed or source updates in its session.
                alone = _Simulator(pdk, params=params, seed=seed, mismatch=True).op(
                    bench
                )
                self.assertAlmostEqual(
                    reference, alone.scalar_i("reference"), delta=1e-12
                )
                self.assertAlmostEqual(
                    points[0].scalar_i("drain"), alone.scalar_i("drain"), delta=1e-12
                )
        self.assertGreater(abs(references[0] - references[1]), 1e-10)
        self.assertEqual(bench.package.SerializeToString(), original)

    def _pair(self, pdk: Pdk) -> Block:
        """A testbench of two of `pdk`'s core NMOS, M_drain and M_reference."""
        device = pdk.device_class("core").nmos(w=1000, l=500)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("control", parts.vsource(1.0), p="gate", n=GROUND)
        for name in ("drain", "reference"):
            netlist.add(name, parts.vsource(1.65), p=name, n=GROUND)
            netlist.add("M_" + name, device, d=name, g="gate", s=GROUND, b=GROUND)
        return netlist.build("pair", [ground(GROUND)])

    def _finger(self, pdk: Pdk) -> Block:
        """A testbench that places a finger of `pdk`'s core NMOS, a module of
        SPICE text with its sa and sb at the estimate's scale, twice, as an
        extracted block is placed."""
        cell = pdk.device_class("core").descriptor.nmos.cell
        module = circuit_pb2.Module(
            name="finger",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[
                circuit_pb2.Port(name=port, direction=circuit_pb2.Port.INOUT)
                for port in "dgsb"
            ],
            external_spice=circuit_pb2.ExternalSpice(
                subckt="finger",
                spice=".subckt finger d g s b\n"
                f"X0 d g s b {cell} w=1e-06 l=5e-07 sa=9.4e-07 sb=3e-06\n"
                ".ends finger\n",
            ),
        )
        block = Block(
            circuit_pb2.Package(top="finger", modules=[module]), stress_scale=1.0
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VD", parts.vsource(1.0), p="d", n=GROUND)
        netlist.add("VG", parts.vsource(0.8), p="g", n=GROUND)
        for name in ("A", "B"):
            netlist.add(name, block, d="d", g="g", s=GROUND, b=GROUND)
        return netlist.build("fingers", [ground(GROUND)])

    def test_a_deck_reads_back_what_ngspice_simulated_of_the_stress(self) -> None:
        """On a PDK whose subcircuits take the scale of Ledare's estimate of
        each finger's stress, a deck reads back ngspice's instances by `show`
        after each seed's analyses, in its own lines, after those that it
        shares; a Monte Carlo sample that deals mismatch, then its circuit
        with every dealt value negated, by `ledare_sign`, which each seed
        sets to 1 and every dealt value is written times. Without a source
        such a deck is an error; on sky130A, whose models take BSIM4's own
        stress, it reads nothing back."""
        pdk = pdk_lib.load("gf180mcuD")
        bench = self._pair(pdk)
        shared = _Simulator(pdk).lowered(bench, [Op()])
        sample = _Simulator(pdk, seed=1, session_seeds=(1, 2), mismatch=True).lowered(
            bench, [Op()]
        )
        other = _Simulator(pdk_lib.load("sky130A")).lowered(
            self._pair(pdk_lib.load("sky130A")), [Op()]
        )
        self.assertEqual(
            (shared.read_back, sample.read_back, other.read_back), ("show", "show", "")
        )
        self.assertEqual((shared.mosfets, shared.fingers), (2, 0))
        own = shared.request.deck[shared.shared :]
        # After the capture of the operating point, which alters nothing.
        self.assertLess(
            own.index("write @LEDARE_OUTPUT@/0_0.raw all\n"),
            own.index("op >& ledare_capture.log\n"),
        )
        self.assertLess(
            own.index("unset ledare_status ledare_point ledare_listed\n"),
            own.index(
                "destroy all\nset show_exact\nshow m : w l sa sb nf delvto mulu0 > "
                "@LEDARE_OUTPUT@/stress_0.show\n"
            ),
        )
        self.assertEqual(
            [(o.name, o.text) for o in shared.request.outputs],
            [
                ("0_0.raw", False),
                ("0_op.raw", False),
                ("0_devices.show", True),
                ("stress_0.show", True),
            ],
        )
        deck = sample.request.deck
        self.assertIn(".param ledare_sign=1\n.param ledare_mm_0=0\n", deck)
        self.assertIn("mm_mis_k={ledare_sign*ledare_mm_0}", deck)
        for seed in (1, 2):
            self.assertIn(
                f"setseed {seed}\nalterparam ledare_sign=1\nalterparam ledare_mm_0=",
                deck,
            )
            self.assertIn(
                f"> @LEDARE_OUTPUT@/stress_{seed}.show\nalterparam ledare_sign=-1\n"
                "mc_source\ndestroy all\nset show_exact\nshow m : ",
                deck,
            )
            self.assertIn(f"> @LEDARE_OUTPUT@/stress_{seed}n.show\n", deck)
        self.assertEqual(
            [o.name for o in sample.request.outputs],
            [
                "1_0.raw",
                "2_0.raw",
                "1_op.raw",
                "1_devices.show",
                "2_op.raw",
                "2_devices.show",
                "stress_1.show",
                "stress_1n.show",
                "stress_2.show",
                "stress_2n.show",
            ],
        )
        self.assertNotIn("stress_", other.request.deck)
        with patch.object(readback, "SOURCE", None):
            with self.assertRaisesRegex(
                SimulationError, "no source reads back what ngspice simulated"
            ):
                _Simulator(pdk).lowered(bench, [Op()])
            self.assertEqual(
                _Simulator(pdk_lib.load("sky130A"))
                .lowered(self._pair(pdk_lib.load("sky130A")), [Op()])
                .read_back,
                "",
            )
        # A module placed twice: its finger twice, with sa and sb.
        placed = _Simulator(pdk).lowered(self._finger(pdk), [Op()])
        self.assertEqual((placed.mosfets, placed.fingers), (2, 2))

    def test_the_netlist_counts_its_mosfets_times_their_placements(self) -> None:
        """A module that places the extracted finger twice and a schematic
        MOSFET, placed twice, beside a MOSFET of the testbench's own: seven
        MOSFET instances, of which the stress applies to the four extracted
        fingers, as a schematic's MOSFETs have no sa or sb."""
        pdk = pdk_lib.load("gf180mcuD")
        finger = next(iter(self._finger(pdk).blocks.values()))
        device = pdk.device_class("core").nmos(w=1000, l=500, fingers=2)
        inner = Netlist()
        for name in ("A", "B"):
            inner.add(name, finger, d="d", g="g", s="s", b="b")
        inner.add("M1", device, d="d", g="g", s="s", b="b")
        pair = inner.build("pair", [inout(n) for n in "dgsb"])
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VD", parts.vsource(1.0), p="d", n=GROUND)
        netlist.add("VG", parts.vsource(0.8), p="g", n=GROUND)
        for name in ("P1", "P2"):
            netlist.add(name, pair, d="d", g="g", s=GROUND, b=GROUND)
        netlist.add("M0", device, d="d", g="g", s=GROUND, b=GROUND)
        bench = netlist.build("pairs", [ground(GROUND)])
        lowered = _Simulator(pdk).lowered(bench, [Op()])
        self.assertEqual((lowered.mosfets, lowered.fingers), (7, 4))
        # And as ngspice built them: the session passes its read-back.
        self.assertLess(_Simulator(pdk).op(bench).scalar_i("VD"), -1e-6)

    def test_a_session_is_held_to_what_ngspice_simulated(self) -> None:
        """In process, a session's read-back is held to Ledare's estimate: a
        schematic's instances, without sa and sb, take none; an extracted
        finger's, placed twice, takes it at its block's scale; and a Monte
        Carlo sample's circuit, whose mismatch is in the same delvto and
        mulu0, is held by its mean with its circuit with every dealt value
        negated. A session fails where ngspice simulated a finger otherwise
        than the estimate gives, held to coefficients twice the copy's."""
        pdk = pdk_lib.load("gf180mcuD")
        bench = self._pair(pdk)
        params = tuple(
            (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
        )
        plain = _Simulator(pdk).op(bench).scalar_i("drain")
        sampled = _Simulator(
            pdk, params=params, seed=1, session_seeds=(1, 2), mismatch=True
        )
        drawn = sampled.op(bench).scalar_i("drain")
        self.assertNotEqual(plain, drawn)
        fingers = _Simulator(pdk).op(self._finger(pdk)).scalar_i("VD")
        self.assertLess(fingers, -1e-6)
        doubled = {
            cell: replace(found, kvth0=2 * found.kvth0)
            for cell, found in stress_estimates.coefficients(pdk).items()
        }
        with patch.object(stress_estimates, "coefficients", lambda _: doubled):
            with self.assertRaisesRegex(
                readback.ReadbackError,
                r"seed 0: m.x[ab].x0.m0 \(nfet_03v3\.\d+\): delvto .* \(and 1 more\)",
            ):
                _Simulator(pdk, temperature_c=26.0).op(self._finger(pdk))

    def test_a_finger_whose_sa_doesnt_reach_ngspice_fails(self) -> None:
        """A deck whose finger loses its sa between the netlister and ngspice,
        as a subcircuit that didn't pass it on would: ngspice then takes no
        stress for the finger, as its own sa says, which its record passes,
        but ngspice's count of the fingers that the stress applies to isn't
        the netlist's, and the session fails."""
        pdk = pdk_lib.load("gf180mcuD")
        lowered = _Simulator(pdk).lowered(self._finger(pdk), [Op()])
        self.assertEqual((lowered.mosfets, lowered.fingers), (2, 2))
        request = session_pb2.SessionRequest()
        request.CopyFrom(lowered.request)
        self.assertEqual(request.deck.count(" sa=9.4e-07 "), 1)
        request.deck = request.deck.replace(" sa=9.4e-07 ", " ")
        ngspice, environment = kernel.ngspice()
        result = kernel.execute(
            request, pdk_lib.models_root(pdk), ngspice, environment, timeout=300
        )
        outputs = {wave.name: wave.raw for wave in result.waveforms}
        found = readback.checked(
            outputs,
            lowered.read_back,
            [0],
            False,
            [1.0],
            stress_estimates.coefficients(pdk),
            mosfets=lowered.mosfets,
            fingers=lowered.fingers,
        )
        self.assertEqual(
            found.problems,
            (
                "seed 0: the stress applies to 0 of ngspice's instances, by their "
                "sa, sb and nf, where the netlist writes 2 such fingers",
            ),
        )
        # Its records alone pass: each finger as ngspice has it.
        alone = readback.checked(
            outputs,
            lowered.read_back,
            [0],
            False,
            [1.0],
            stress_estimates.coefficients(pdk),
        )
        self.assertEqual((alone.problems, alone.instances, alone.fingers), ((), 2, 0))

    def test_inverter_transfer_on_both_pdks(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                vdd = pdk.device_class("core").nominal_supply
                dut = inverter(NoParameters(), pdk)
                result = _Simulator(pdk).dc(
                    _bench(dut, vdd, 0), "VIN", 0, vdd, vdd / 100
                )
                vout = np.real(result.v("out"))
                self.assertGreater(vout[0], 0.95 * vdd)
                self.assertLess(vout[-1], 0.05 * vdd)
                threshold = float(np.interp(vdd / 2, vout[::-1], result.x[::-1]))
                self.assertTrue(0.3 * vdd < threshold < 0.7 * vdd, threshold)

    def test_nets_inside_instances(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        dut = buffer(NoParameters(), pdk)
        result = _Simulator(pdk).op(_bench(dut, 3.3, 0), probes=["DUT.mid"])
        self.assertGreater(result.scalar_v("mid", inside=["DUT"]), 3.2)
        self.assertLess(result.scalar_v("out"), 0.1)

    def test_results_have_the_testbench_nets_and_sources(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        result = _Simulator(pdk).op(_bench(buffer(NoParameters(), pdk), 3.3, 0))
        # Not the nets inside instances, unless probed.
        self.assertEqual(
            sorted(result.plot.vectors),
            ["i(vvdd)", "i(vvin)", "v(in)", "v(out)", "v(vdd)"],
        )
        with self.assertRaisesRegex(KeyError, "probes"):
            result.v("mid", inside=["DUT"])

    def test_monte_carlo_results_have_the_testbench_nets_and_sources(self) -> None:
        # mc_source re-reads the circuit, so each sample's results must still
        # be only the saved vectors.
        pdk = pdk_lib.load("gf180mcuD")
        bench = _bench(buffer(NoParameters(), pdk), 3.3, 0)
        mismatch = tuple(
            (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
        )
        for seed in (1, 2):
            result = _Simulator(
                pdk, params=mismatch, seed=seed, session_seeds=(1, 2), mismatch=True
            ).op(bench)
            self.assertEqual(len(result.plot.vectors), 5, sorted(result.plot.vectors))
        # Its models' own draws, which the read-back can't separate from the
        # stress, are refused.
        with self.assertRaisesRegex(SimulationError, "a sample's mismatch is dealt"):
            _Simulator(pdk, params=mismatch, seed=1, session_seeds=(1, 2)).op(bench)


if __name__ == "__main__":
    unittest.main()
