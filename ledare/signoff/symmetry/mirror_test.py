# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import dataclasses
import math
import os
import tempfile
import unittest
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any, Literal, NamedTuple
from unittest import mock

from google.protobuf import text_format

from ledare import exceptions_pb2, units
from ledare.circuit import (
    canonical,
    circuit_pb2,
    extraction_pb2,
    extraction_testing,
    symmetry,
    validate,
)
from ledare.layout import cell_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.intents import (
    EqualCouplingPerUnit,
    Mirrored,
    ParasiticSymmetry,
    Symmetric,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff import reports_pb2
from ledare.signoff.reading_tests import processes
from ledare.signoff.symmetry import (
    group_comparisons,
    mirror,
    mirror_rules,
    symmetry_program,
    symmetry_report_pb2,
)
from ledare.signoff.symmetry.symmetry_readings import Units
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

Level = Literal["minimal", "moderate", "precise"]


class _Judged(NamedTuple):
    """The symmetry test of a report, as a block's test judges it: its
    status, its summary's lines, the problems that fail it, each a line,
    and the report as it wrote it, marked by what the target lists."""

    status: int
    summary: list[str]
    problems: list[str]
    report: reports_pb2.SymmetryReport


def _judged(
    report: reports_pb2.SymmetryReport,
    drops: Mapping[str, str] | None = None,
    rules: Mapping[tuple[str, str], str] | None = None,
    no_drops: str = "",
    parasitics: Mapping[str, str] | None = None,
) -> _Judged:
    """The symmetry test of `report`, the tests' program run on it as a
    block's test runs it (processes.py), by what the target lists: under
    `drops`, each group by its name with why, and the drops' opt-out,
    `no_drops`, where it is given; under `symmetry`, each group's rule,
    "M1+M2: equal_coupling_per_unit", and any mirrored parasitic, "capacitance
    between o1 and vss", with why."""
    directory = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
    path = directory / "symmetry_report.binpb"
    path.write_bytes(report.SerializeToString())
    listed: list[str] = []
    symmetry_items = {
        f"{group}: {rule}": why for (group, rule), why in (rules or {}).items()
    }
    symmetry_items.update(parasitics or {})
    for check, items, unchecked in (
        ("symmetry", symmetry_items, ""),
        ("drops", dict(drops or {}), no_drops),
    ):
        if not items and not unchecked:
            continue
        message = exceptions_pb2.CheckExceptions(check=check)
        for name, why in items.items():
            message.items.add(name=name, why=why)
        if unchecked:
            message.unchecked_why = unchecked
        listing = directory / f"{check}.binpb"
        listing.write_bytes(message.SerializeToString())
        listed.append(f"--listed={check}|{listing}")
    outputs = directory / "outputs"
    outputs.mkdir()
    status, printed = processes.run(
        processes.READING, ["symmetry", f"--report={path}", *listed], outputs
    )
    # "Report: <path>", the summary, and the problems after their heading.
    _, _, said = printed.partition("\n")
    summary, _, failed = said.partition("\n\nThe symmetry check fails:\n")
    written = text_format.Parse(
        (outputs / "symmetry_report.txtpb").read_text(),
        reports_pb2.SymmetryReport(),
    )
    return _Judged(
        status,
        summary.splitlines(),
        [line.removeprefix("  ") for line in failed.splitlines()],
        written,
    )


def _summary(report: reports_pb2.SymmetryReport) -> list[str]:
    """The lines of the symmetry test's summary of `report`, of a target
    that lists nothing."""
    return _judged(report).summary


def _pair(pdk: pdk_lib.Pdk, intent: ParasiticSymmetry = ParasiticSymmetry()) -> Block:
    """A differential pair: M1 and M2 mirror images, M0 on the axis."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", nmos, d="o2", g="i2", s="t", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), intent)
    return netlist.build(
        "pair",
        [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("bias"), ground("vss")],
    )


def _ota(pdk: pdk_lib.Pdk, load: Level | None = None) -> Block:
    """A five-transistor OTA: input pair M1, M2 and current-mirror load
    M3, M4 (M3 its diode) mirrored pairs, on tail M5. x and out have no
    mirror image: the pair maps one to the other, the load's gates x to
    itself. With `load`, the load is a matched group at that level."""
    netlist = Netlist()
    if load is not None:
        netlist.add_intents(
            *{
                "minimal": minimal_match,
                "moderate": moderate_match,
                "precise": precise_match,
            }[load](
                (
                    "M3",
                    "M4",
                )
            )
        )
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(1), l=units.um(0.5))
    pmos = core.pmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M1", nmos, d="x", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="out", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="x", g="x", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="out", g="x", s="vdd", b="vdd")
    netlist.add("M5", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
    netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
    return netlist.build(
        "ota",
        [inp("inp"), inp("inn"), out("out"), inp("bias"), supply("vdd"), ground("vss")],
    )


def _typed(
    pdk: pdk_lib.Pdk, spice: str, package: circuit_pb2.Package
) -> extraction_pb2.Extraction:
    """`spice`, an extracted netlist on `pdk` of `package`'s top module, as
    the extraction's typed result gives it, its ports in the module's order
    (extraction_testing.py)."""
    (top,) = (m for m in package.modules if m.name == package.top)
    return extraction_testing.extraction(spice, pdk, [p.name for p in top.ports])


def _compared(
    spice: str, package: circuit_pb2.Package
) -> symmetry_report_pb2.SymmetryReport:
    """The pairs' comparison of `spice`, an extracted netlist on gf180mcuD of
    `package`'s top module, as the check's program writes it, run as a
    sweep runs it (symmetry_program.py's `symmetry_report`), of a block
    without a spec."""
    pdk = pdk_testing.load("gf180mcuD")
    return symmetry_program.symmetry_report(
        pdk, _typed(pdk, spice, package), package, spec_class=None
    )


# A resistance's tolerance, absolute in ohms and relative: compare.rs's
# `RESISTANCE_TOLERANCE`, which mirror.py's `compare` held before it went.
_RESISTANCE_TOLERANCE = (1.0, 0.02)

# A capacitance's tolerance, absolute in fF and relative: compare.rs's
# `CAPACITANCE_TOLERANCE`, which mirror.py held before its comparison went.
_CAPACITANCE_TOLERANCE = (0.01, 0.01)


def _netlist(pair: Block, drain_ohms: tuple[float, float]) -> str:
    """An extracted netlist of `_pair` as Magic writes it: M1's and M2's drains
    reach their pins through `drain_ohms`, and their sources meet M0's drain
    through 10 ohms each."""
    cell = pair.module.netlist.devices[0].mosfet.cell
    r1, r2 = drain_ohms
    return f"""\
.subckt {pair.name} i1 i2 o1 o2 bias vss
X0 t.t0 bias vss vss {cell}
X1 o1.t0 i1 t.t1 vss {cell}
X2 o2.t0 i2 t.t2 vss {cell}
R0 o1 o1.t0 {r1}
R1 o2 o2.t0 {r2}
R2 t.t0 t.t1 10
R3 t.t0 t.t2 10
C0 o1 vss 1f
C1 o2 vss 1f
.ends
"""


def _ota_netlist(ota: Block, tail_ohms: float = 10) -> str:
    """An extracted netlist of `_ota`: the load's drains, which have no
    mirror image, have different capacitances and resistances; M2's
    source reaches the tail through `tail_ohms`, M1's through 10."""
    devices = {d.name: d.mosfet.cell for d in ota.module.netlist.devices}
    n, p = devices["M1"], devices["M3"]
    return f"""\
.subckt {ota.name} inp inn out bias vdd vss
X0 x.t0 inp tail.t1 vss {n}
X1 out.t0 inn tail.t2 vss {n}
X2 x.t1 x.t2 vdd.t0 vdd {p}
X3 out.t1 x.t3 vdd.t1 vdd {p}
X4 tail.t0 bias vss vss {n}
R0 tail.t0 tail.t1 10
R1 tail.t0 tail.t2 {tail_ohms}
R2 x.t0 x.t1 30
R3 x.t1 x.t2 5
R4 x.t2 x.t3 80
R5 out out.t0 50
R6 out.t0 out.t1 20
R7 vdd vdd.t0 3
R8 vdd vdd.t1 3
C0 inp vss 0.5f
C1 inn vss 0.5f
C2 x vss 2f
C3 out vss 1f
C4 inp x 0.2f
.ends
"""


def _biased(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair M1, M2, a symmetric pair, on tail M6 of a current
    mirror whose diode is M5, a mirrored pair."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M5", nmos, d="bias", g="bias", s="vss", b="vss")
    netlist.add("M6", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", nmos, d="o2", g="i2", s="t", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
    return netlist.build(
        "biased",
        [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("bias"), ground("vss")],
    )


def _biased_netlist(block: Block, tail_ohms: float = 10) -> str:
    """An extracted netlist of `_biased`: M2's source reaches M6's drain
    through `tail_ohms`, M1's through 10, and the bias couples to both
    drains alike."""
    cell = block.module.netlist.devices[0].mosfet.cell
    return f"""\
.subckt {block.name} i1 i2 o1 o2 bias vss
X0 bias.t0 bias.t1 vss vss {cell}
X1 t.t0 bias.t2 vss vss {cell}
X2 o1 i1 t.t1 vss {cell}
X3 o2 i2 t.t2 vss {cell}
R0 t.t0 t.t1 10
R1 t.t0 t.t2 {tail_ohms}
R2 bias.t0 bias.t1 5
R3 bias.t1 bias.t2 30
C0 o1 vss 1f
C1 o2 vss 1f
C2 bias o1 0.3f
C3 bias o2 0.3f
.ends
"""


class FlatMirrorTest(unittest.TestCase):
    """The crate's flat mirror (compare.rs's `flat_mirror`), which
    mirror.py's held these cases of before its comparison went."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_block_on_the_axis_mirrors_inside(self) -> None:
        netlist = Netlist()
        netlist.add(
            "X1", _pair(self.pdk), i1="a", i2="b", o1="ya", o2="yb", bias="c", vss="vss"
        )
        # Loads, which make the parent symmetric too.
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M3", nmos, d="ya", g="c", s="vss", b="vss")
        netlist.add("M4", nmos, d="yb", g="c", s="vss", b="vss")
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        block = netlist.build(
            "outer", [inp("a"), inp("b"), out("ya"), out("yb"), inp("c"), ground("vss")]
        )
        flat = group_comparisons.flat_mirror(block.package)
        nets, devices = flat.nets, flat.devices
        self.assertEqual((nets["a"], nets["ya"], nets["XX1.t"]), ("b", "yb", "XX1.t"))
        self.assertEqual((devices["XX1.M1"], devices["XX1.M0"]), ("XX1.M2", "XX1.M0"))
        self.assertEqual(flat.unmirrored, frozenset())

    def test_paired_blocks_mirror_each_other(self) -> None:
        netlist = Netlist()
        pair = _pair(self.pdk)
        for k in (1, 2):
            netlist.add(
                f"X{k}",
                pair,
                i1=f"a{k}",
                i2=f"b{k}",
                o1=f"ya{k}",
                o2=f"yb{k}",
                bias="c",
                vss="vss",
            )
        netlist.add_intents(Symmetric(("X1", "X2")), ParasiticSymmetry())
        block = netlist.build(
            "outer",
            [
                *(inp(f"{n}{k}") for n in "ab" for k in (1, 2)),
                *(out(f"y{n}{k}") for n in "ab" for k in (1, 2)),
                inp("c"),
                ground("vss"),
            ],
        )
        flat = group_comparisons.flat_mirror(block.package)
        nets, devices = flat.nets, flat.devices
        # Inside X1, each net and device is the same one of X2.
        self.assertEqual((nets["XX1.t"], nets["a1"]), ("XX2.t", "a2"))
        self.assertEqual(devices["XX1.M1"], "XX2.M1")

    def test_a_block_used_asymmetrically(self) -> None:
        """A parent without pairs needn't use a symmetric block symmetrically,
        and has nothing to compare."""
        netlist = Netlist()
        netlist.add(
            "X1",
            _pair(self.pdk),
            i1="a",
            i2="ref",
            o1="y",
            o2="vss",
            bias="c",
            vss="vss",
        )
        block = netlist.build(
            "outer", [inp("a"), inp("ref"), out("y"), inp("c"), ground("vss")]
        )
        self.assertFalse(mirror.symmetric(block.package))
        self.assertEqual(group_comparisons.flat_mirror(block.package).nets["a"], "a")

    def test_mirrored_pairs(self) -> None:
        """Nets without a mirror image are listed, not mapped."""
        ota = _ota(self.pdk)
        self.assertTrue(mirror.symmetric(ota.package))
        flat = group_comparisons.flat_mirror(ota.package)
        self.assertEqual((flat.nets["inp"], flat.nets["tail"]), ("inn", "tail"))
        self.assertEqual(flat.unmirrored, frozenset({"x", "out"}))
        self.assertEqual((flat.devices["M1"], flat.devices["M3"]), ("M2", "M4"))

    def test_a_block_with_mirrored_pairs_on_the_axis(self) -> None:
        """Inside an instance on the axis, nets and devices map by the
        block's symmetric pairs, of which the OTA has none: its parent maps
        its ports so, and its own test compares its mirrored pairs."""
        netlist = Netlist()
        netlist.add(
            "X1",
            _ota(self.pdk),
            inp="a",
            inn="b",
            out="y",
            bias="c",
            vdd="vdd",
            vss="vss",
        )
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M6", nmos, d="p", g="c", s="vss", b="vss")
        netlist.add("M7", nmos, d="q", g="c", s="vss", b="vss")
        netlist.add_intents(Symmetric(("M6", "M7")), ParasiticSymmetry())
        block = netlist.build(
            "outer",
            [inp("a"), inp("b"), out("y"), inp("c"), out("p"), out("q")]
            + [supply("vdd"), ground("vss")],
        )
        flat = group_comparisons.flat_mirror(block.package)
        self.assertEqual((flat.nets["p"], flat.nets["a"]), ("q", "a"))
        self.assertEqual(
            (flat.nets["XX1.x"], flat.devices["XX1.M1"]), ("XX1.x", "XX1.M1")
        )
        self.assertEqual(flat.unmirrored, frozenset())


class CompareTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pair = _pair(pdk_testing.load("gf180mcuD"))

    def test_mirror_images_match(self) -> None:
        comparison = _compared(_netlist(self.pair, (50, 50)), self.pair.package)
        self.assertEqual(list(comparison.mismatches), [])
        # o1's capacitance with o2's, and resistances: from the drains and
        # the gates to their pins, and from the tail to the sources.
        self.assertEqual(comparison.compared, 4)
        # Each kept with its limit, the tolerances' of the larger value.
        self.assertEqual(len(comparison.comparisons), 4)
        for compared in comparison.comparisons:
            absolute, relative = (
                _CAPACITANCE_TOLERANCE
                if compared.unit == "fF"
                else _RESISTANCE_TOLERANCE
            )
            self.assertAlmostEqual(
                compared.limit,
                absolute + relative * max(compared.value, compared.mirror_value),
            )

    def test_exclusion_keeps_other_couplings_substrate_and_resistance(self) -> None:
        block = _pair(
            pdk_testing.load("gf180mcuD"),
            ParasiticSymmetry(exclude_capacitances=(("o2", "vss"),)),
        )
        spice = _netlist(block, (50, 50)).replace("C1 o2 vss 1f", "C1 o2 vss 2f")
        selected = _compared(spice, block.package)
        self.assertEqual(list(selected.mismatches), [])
        self.assertEqual(selected.compared, 3)
        # Excluding one rail coupling does not exempt the output net, or
        # require an inventory of all other schematic/extracted nets.
        for other in ("bias", "i1", "vsub", "future"):
            with self.subTest(other=other):
                changed = spice.replace(".ends", f"C2 o1 {other} 1f\n.ends")
                result = _compared(changed, block.package)
                self.assertEqual(len(result.mismatches), 1)
                self.assertEqual(result.mismatches[0].unit, "fF")
        resistive = spice.replace("R0 o1 o1.t0 50", "R0 o1 o1.t0 1000")
        result = _compared(resistive, block.package)
        self.assertEqual(len(result.mismatches), 1)
        self.assertEqual(result.mismatches[0].unit, "ohm")

    def test_checker_unions_raw_declarations_without_global_removals(self) -> None:
        block = _pair(
            pdk_testing.load("gf180mcuD"),
            ParasiticSymmetry(exclude_capacitances=(("o1", "vss"),)),
        )
        spice = _netlist(block, (50, 50)).replace("C1 o2 vss 1f", "C1 o2 vss 2f")
        block.module.netlist.intents.extend(
            ParasiticSymmetry(nets=("o2",), resistance=False).expand()
        )
        self.assertEqual(len(_compared(spice, block.package).mismatches), 1)
        block.module.netlist.intents.reverse()
        self.assertEqual(len(_compared(spice, block.package).mismatches), 1)

    def test_exclusion_uses_symmetric_fallback_for_a_partially_mirrored_net(
        self,
    ) -> None:
        block = _biased(pdk_testing.load("gf180mcuD"))
        for intent in block.module.netlist.intents:
            if intent.HasField("mirror_parasitics"):
                intent.mirror_parasitics.exclude_capacitances.add(a="o2", b="t")
        validate.validate(block.package)
        package = canonical.canonicalize(block.package)
        spice = _biased_netlist(block).replace(".ends", "C9 o1 t 1f\n.ends")
        self.assertEqual(list(_compared(spice, package).mismatches), [])
        # With no symmetric fallback, the OTA's unmatched drain cannot name
        # an electrical equality to remove.
        ota = _ota(pdk_testing.load("gf180mcuD"))
        for intent in ota.module.netlist.intents:
            if intent.HasField("mirror_parasitics"):
                intent.mirror_parasitics.exclude_capacitances.add(a="x", b="vss")
        with self.assertRaisesRegex(validate.CircuitError, "no mirror comparison"):
            validate.validate(ota.package)

    def test_electrical_intent_selects_quantities_and_both_sides(self) -> None:
        spice = _netlist(self.pair, (50, 60)).replace("C1 o2 vss 1f", "C1 o2 vss 2f")
        value = next(
            c.mirror_parasitics
            for c in self.pair.module.netlist.intents
            if c.HasField("mirror_parasitics")
        )
        for capacitance, resistance, expected_units in (
            (True, False, {"fF"}),
            (False, True, {"ohm"}),
            (True, True, {"fF", "ohm"}),
        ):
            for net in ("o1", "o2"):
                with self.subTest(
                    capacitance=capacitance, resistance=resistance, net=net
                ):
                    value.capacitance, value.resistance = capacitance, resistance
                    del value.nets[:]
                    value.nets.append(net)
                    result = _compared(spice, self.pair.package)
                    self.assertEqual(
                        {m.unit for m in result.mismatches}, expected_units
                    )
        del value.nets[:]
        value.nets.append("i1")
        self.assertEqual(list(_compared(spice, self.pair.package).mismatches), [])

    def test_a_resistance_that_differs(self) -> None:
        comparison = _compared(_netlist(self.pair, (50, 60)), self.pair.package)
        (mismatch,) = comparison.mismatches
        self.assertEqual(mismatch.quantity, "resistance on o1 between M1.d and the pin")
        self.assertAlmostEqual(mismatch.value, 50)
        self.assertAlmostEqual(mismatch.mirror_value, 60)

    def test_ends_either_way_round(self) -> None:
        """A switch between the sides is its own mirror image, with its
        source and drain swapped, and Magic writes the ends of resistors
        either way round."""
        pdk = pdk_testing.load("gf180mcuD")
        netlist = Netlist()
        nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("M1", nmos, d="o1", g="i1", s="vss", b="vss")
        netlist.add("M2", nmos, d="o2", g="i2", s="vss", b="vss")
        netlist.add("M3", nmos, d="o1", g="eq", s="o2", b="vss")
        netlist.add("R1", resistor, a="vdd", b="o1", body="vss")
        netlist.add("R2", resistor, a="vdd", b="o2", body="vss")
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Symmetric(("R1", "R2")), ParasiticSymmetry())
        block = netlist.build(
            "equalised",
            [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("eq"), ground("vss")]
            + [inp("vdd")],
        )
        mos = block.module.netlist.devices[0].mosfet.cell
        res = block.module.netlist.devices[3].pdk_resistor.cell
        spice = f"""\
.subckt equalised i1 i2 o1 o2 eq vss vdd
X0 o1.t0 i1 vss vss {mos}
X1 o2.t0 i2 vss vss {mos}
X2 o1.t1 eq o2.t1 vss {mos}
X3 vdd.t0 o1.t2 vss {res}
X4 o2.t2 vdd.t1 vss {res}
R0 o1 o1.t0 50
R1 o2 o2.t0 50
R2 o1.t0 o1.t1 5
R3 o2.t0 o2.t1 5
R4 o1.t0 o1.t2 7
R5 o2.t0 o2.t2 7
R6 vdd vdd.t0 3
R7 vdd vdd.t1 3
.ends
"""
        comparison = _compared(spice, block.package)
        self.assertEqual(list(comparison.mismatches), [])
        unbalanced = _compared(
            spice.replace("R5 o2.t0 o2.t2 7", "R5 o2.t0 o2.t2 9"), block.package
        )
        self.assertIn(
            "resistance on o1 between M3.d and R1.b",
            {m.quantity for m in unbalanced.mismatches},
        )

    def test_mirrored_pairs(self) -> None:
        """Only nets with a mirror image are compared: the capacitances of
        the inputs to vss, and the resistances from the input pair's
        sources to the tail's and from the gates to the inputs' pins."""
        ota = _ota(pdk_testing.load("gf180mcuD"))
        comparison = _compared(_ota_netlist(ota), ota.package)
        self.assertEqual(list(comparison.mismatches), [])
        self.assertEqual(comparison.compared, 3)
        self.assertEqual(list(comparison.unmirrored), ["out", "x"])
        unbalanced = _compared(_ota_netlist(ota, tail_ohms=20), ota.package)
        (mismatch,) = unbalanced.mismatches
        self.assertEqual(mismatch.quantity, "resistance on tail between M1.s and M5.d")

    def test_symmetric_and_mirrored_pairs(self) -> None:
        """The mirrored pairs give the tail no mirror image, as the current
        mirror's diode is on one side; but the symmetric pairs are a
        symmetry with the mirror's transistors their own mirror images,
        through which the tail's resistances from the pair's sources are
        compared, and the bias's capacitances to the drains."""
        block = _biased(pdk_testing.load("gf180mcuD"))
        comparison = _compared(_biased_netlist(block), block.package)
        self.assertEqual(list(comparison.mismatches), [])
        self.assertEqual(list(comparison.unmirrored), ["bias", "t"])
        self.assertEqual(comparison.compared, 5)
        # Every row the report keeps, passing ones too, in its order, each
        # of the netlist: the bias's 0.3 fF to each drain (C2, C3), each
        # drain's 1 fF to vss (C0, C1), the gates and drains on their pins,
        # and the tail's 10 ohms from each source to M6's drain (R0, R1);
        # each limit the tolerances' of the larger value (commit 653653136).
        c_abs, c_rel = 0.01, 0.01  # fF, compare.rs's CAPACITANCE_TOLERANCE
        r_abs, r_rel = _RESISTANCE_TOLERANCE
        expected = [
            (
                "capacitance between bias and o1",
                "capacitance between bias and o2",
                0.3,
                0.3,
                "fF",
                c_abs + c_rel * 0.3,
            ),
            (
                "capacitance between o1 and vss",
                "capacitance between o2 and vss",
                1.0,
                1.0,
                "fF",
                c_abs + c_rel * 1.0,
            ),
            (
                "resistance on i1 between M1.g and the pin",
                "resistance on i2 between M2.g and the pin",
                0.0,
                0.0,
                "ohm",
                r_abs,
            ),
            (
                "resistance on o1 between M1.d and the pin",
                "resistance on o2 between M2.d and the pin",
                0.0,
                0.0,
                "ohm",
                r_abs,
            ),
            (
                "resistance on t between M1.s and M6.d",
                "resistance on t between M2.s and M6.d",
                10.0,
                10.0,
                "ohm",
                r_abs + r_rel * 10.0,
            ),
        ]
        rows = [
            (c.quantity, c.mirror, c.value, c.mirror_value, c.unit, c.limit)
            for c in comparison.comparisons
        ]
        self.assertEqual(
            [(q, m, u) for q, m, _, _, u, _ in rows],
            [(q, m, u) for q, m, _, _, u, _ in expected],
        )
        for row, want in zip(rows, expected, strict=True):
            for found, figure in zip(row[2:4] + row[5:], want[2:4] + want[5:]):
                self.assertAlmostEqual(found, figure, places=9, msg=row[0])
        unbalanced = _compared(_biased_netlist(block, tail_ohms=20), block.package)
        (mismatch,) = unbalanced.mismatches
        self.assertEqual(mismatch.quantity, "resistance on t between M1.s and M6.d")

    def test_terminals_must_be_connected(self) -> None:
        spice = _netlist(self.pair, (50, 50)).replace("R3 t.t0 t.t2 10\n", "")
        with self.assertRaisesRegex(
            mirror.MirrorError, "t.t2 and t.t0 aren't connected"
        ):
            _compared(spice, self.pair.package)


class SymmetryReportTest(unittest.TestCase):
    def test_a_passing_pair_keeps_its_margin(self) -> None:
        """The report keeps every comparison with its limit, and the
        summary of a layout whose parasitics all match names the one
        nearest its limit: the capacitances' 0.012 fF of 0.0201, not the
        drains' resistances' larger 0.5 ohm of 2.01."""
        pdk = pdk_testing.load("gf180mcuD")
        pair = _pair(pdk)
        spice = _netlist(pair, (50, 50.5)).replace("C1 o2 vss 1f", "C1 o2 vss 1.012f")
        report = symmetry_program.symmetry_report(
            pdk, _typed(pdk, spice, pair.package), pair.package, spec_class=None
        )
        self.assertEqual(list(report.mismatches), [])
        self.assertEqual(len(report.comparisons), report.compared)
        (capacitance,) = (c for c in report.comparisons if c.unit == "fF")
        self.assertEqual(capacitance.quantity, "capacitance between o1 and vss")
        self.assertAlmostEqual(capacitance.value, 1.0)
        self.assertAlmostEqual(capacitance.mirror_value, 1.012)
        self.assertAlmostEqual(capacitance.limit, 0.01 + 0.01 * 1.012)
        lines = _summary(report)
        self.assertEqual(
            lines[1],
            "  The nearest its limit, capacitance between o1 and vss: 1 fF, and "
            "capacitance between o2 and vss: 1.012 fF, 0.012 fF apart (limit "
            "0.0201 fF)",
        )
        self.assertEqual(
            lines[2],
            "  Coupling placement (diagnostic, 1 compared): worst port 0.5 ohm "
            "(coupling placement of o1 to vss at M1.d: 50 ohm vs coupling "
            "placement of o2 to vss at M2.d: 50.5 ohm, 1.01 fF)",
        )

    def test_nets_without_a_mirror_image(self) -> None:
        """The report and its summary list the nets that the mirrored pairs
        give no mirror image."""
        pdk = pdk_testing.load("gf180mcuD")
        ota = _ota(pdk)
        report = symmetry_program.symmetry_report(
            pdk,
            _typed(pdk, _ota_netlist(ota, tail_ohms=20), ota.package),
            ota.package,
            spec_class=None,
        )
        self.assertEqual(list(report.unmirrored), ["out", "x"])
        self.assertEqual((report.compared, len(report.mismatches)), (3, 1))
        self.assertEqual(
            _summary(report),
            [
                f"Symmetry of {ota.name} on gf180mcuD: 1 of 3 parasitics differ "
                "from their mirror images'",
                "Not compared as mirror images by the mirrored pairs, which give "
                "them none: out, x",
                "  resistance on tail between M1.s and M5.d: 10 ohm, but resistance "
                "on tail between M2.s and M5.d: 20 ohm",
            ],
        )

    def test_omitted_zero_capacitance_keeps_exception_name(self) -> None:
        """An existing symmetry exception stays valid when a 0 F capacitor card
        on the lexicographically first mirrored pair is omitted."""
        pdk = pdk_testing.load("gf180mcuD")
        pair = _pair(pdk)
        base = _netlist(pair, (50, 50))
        with_zero = base.replace("C0 o1 vss 1f", "C0 o1 vss 0")
        without_zero = (
            "\n".join(line for line in base.splitlines() if line != "C0 o1 vss 1f")
            + "\n"
        )
        reports = [
            symmetry_program.symmetry_report(
                pdk, _typed(pdk, spice, pair.package), pair.package, spec_class=None
            )
            for spice in (with_zero, without_zero)
        ]
        self.assertEqual(reports[0], reports[1])
        for report in reports:
            self.assertEqual(
                _judged(
                    report,
                    parasitics={"capacitance between o1 and vss": "accepted"},
                ).problems,
                [],
            )
            rejected = _judged(
                report,
                parasitics={"capacitance between o2 and vss": "wrong side"},
            ).problems
            self.assertTrue(
                any(
                    "the mirror image of capacitance between o1 and vss" in line
                    for line in rejected
                ),
                rejected,
            )


class _Extracted:
    """An extracted netlist of a block, as Magic writes one: a device per
    finger, its terminals on nodes of their nets' resistor networks."""

    def __init__(self, block: Block) -> None:
        self.block = block
        self.lines: list[str] = []
        self.counts = {"X": 0, "R": 0, "C": 0}

    def _add(self, kind: str, text: str) -> None:
        self.lines.append(f"{kind}{self.counts[kind]} {text}")
        self.counts[kind] += 1

    def device(self, name: str, d: str, g: str, s: str, b: str) -> None:
        """A finger of schematic device `name`, on nodes `d`, `g`, `s`, `b`."""
        cell = next(
            x.mosfet.cell for x in self.block.module.netlist.devices if x.name == name
        )
        self._add("X", f"{d} {g} {s} {b} {cell}")

    def resistor(self, a: str, b: str, ohms: float) -> None:
        self._add("R", f"{a} {b} {ohms!r}")

    def capacitor(self, a: str, b: str, femtofarads: float) -> None:
        self._add("C", f"{a} {b} {femtofarads!r}f")

    def passive(self, name: str, *nodes: str) -> None:
        """A unit of schematic resistor or capacitor `name`, on `nodes`, its
        ends' and a resistor's body's."""
        device = next(x for x in self.block.module.netlist.devices if x.name == name)
        cell = getattr(device, device.WhichOneof("kind")).cell
        self._add("X", f"{' '.join(nodes)} {cell}")

    def text(self) -> str:
        return "\n".join(
            [f".subckt {self.block.name} {' '.join(self.block.connections)}"]
            + self.lines
            + [".ends", ""]
        )


def _operating(
    currents: dict[str, float], sigma: float = 5e-3
) -> mirror.OperatingPoint:
    """An operating point at which each MOSFET of `currents` carries its
    current from its drain to its source, in amperes, and two units' gate
    voltages are `sigma` volts apart at one sigma."""
    return mirror.OperatingPoint(
        {name: {"d": i, "g": 0.0, "s": -i, "b": 0.0} for name, i in currents.items()},
        lambda unit, amperes: sigma,
    )


def _mirror(
    pdk: pdk_lib.Pdk,
    multipliers: tuple[int, int] = (1, 2),
    fingers: int = 1,
    level: Level = "moderate",
    sink: bool = False,
) -> Block:
    """A current mirror of units of `fingers` fingers: the diode M1 on iin,
    and M2, which sinks iout, of `multipliers` units; a matched group at
    `level`, without pairs. With `sink`, M5, a unit outside the group,
    sinks ix from the same gate and vss."""
    netlist = Netlist()
    core = pdk.device_class("core")

    def nmos(multiplier: int) -> parts.Mosfet:
        return core.nmos(
            w=units.um(fingers), l=units.um(1), fingers=fingers, multiplier=multiplier
        )

    netlist.add("M1", nmos(multipliers[0]), d="iin", g="iin", s="vss", b="vss")
    netlist.add("M2", nmos(multipliers[1]), d="iout", g="iin", s="vss", b="vss")
    ports = [inout("iin"), inout("iout"), ground("vss")]
    if sink:
        netlist.add("M5", nmos(1), d="ix", g="iin", s="vss", b="vss")
        ports.append(inout("ix"))
    netlist.add_intents(
        *{
            "minimal": minimal_match,
            "moderate": moderate_match,
            "precise": precise_match,
        }[level](
            (
                "M1",
                "M2",
            )
        )
    )
    return netlist.build("mirror", ports)


def _mirror_netlist(
    block: Block, m1_ohms: list[float], m2_ohms: list[float], shared_ohms: float = 1e-3
) -> str:
    """An extracted netlist of `_mirror`, a device per finger: M1's sources
    joined to vss's pin through `m1_ohms`, one each; M2's to a node that is
    `shared_ohms` from the pin, through `m2_ohms`, and so is M5's, through
    1 ohm. M1's drains are on iin's pin through 10 ohms, every gate through
    1 ohm, and the other drains on their pins through 1 ohm."""
    spice = _Extracted(block)
    for k, ohms in enumerate(m1_ohms):
        spice.device("M1", f"iin.d{k}", f"iin.g{k}", f"vss.a{k}", "vss")
        spice.resistor("vss", f"vss.a{k}", ohms)
        spice.resistor("iin", f"iin.d{k}", 10)
        spice.resistor("iin", f"iin.g{k}", 1)
    for k, ohms in enumerate(m2_ohms):
        spice.device("M2", f"iout.d{k}", f"iin.h{k}", f"vss.b{k}", "vss")
        spice.resistor("vss.n0", f"vss.b{k}", ohms)
        spice.resistor("iout", f"iout.d{k}", 1)
        spice.resistor("iin", f"iin.h{k}", 1)
    spice.resistor("vss", "vss.n0", shared_ohms)
    if "ix" in block.connections:
        spice.device("M5", "ix.d0", "iin.x0", "vss.c0", "vss")
        spice.resistor("vss.n0", "vss.c0", 1)
        spice.resistor("ix", "ix.d0", 1)
        spice.resistor("iin", "iin.x0", 1)
    return spice.text()


def _bank(
    pdk: pdk_lib.Pdk,
    multipliers: tuple[int, ...] = (1, 1, 1, 2),
    fingers: int = 1,
    symmetric: bool = True,
) -> Block:
    """A bank of current sinks of units of `fingers` fingers: the diode M0
    on ibias, and M1, M2, ... sinking o1, o2, ..., of `multipliers` units;
    M1 and M2 each other's mirror image if `symmetric`. The bank is a
    precise group, and M1 and M2 are one of their own."""
    netlist = Netlist()
    core = pdk.device_class("core")
    for k, multiplier in enumerate(multipliers):
        netlist.add(
            f"M{k}",
            core.nmos(
                w=units.um(fingers),
                l=units.um(1),
                fingers=fingers,
                multiplier=multiplier,
            ),
            d=f"o{k}" if k else "ibias",
            g="ibias",
            s="vss",
            b="vss",
        )
    if symmetric:
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    netlist.add_intents(*precise_match((f"M{k}" for k in range(len(multipliers)))))
    netlist.add_intents(
        *precise_match(
            (
                "M1",
                "M2",
            )
        )
    )
    outputs = [out(f"o{k}") for k in range(1, len(multipliers))]
    return netlist.build("bank", [bias("ibias"), *outputs, ground("vss")])


def _bank_netlist(
    block: Block,
    source_ohms: list[float],
    gate_ff: list[float],
    vss_ff: list[float] | None = None,
    gate_taps: list[float] | None = None,
) -> str:
    """An extracted netlist of `_bank`, a device per finger: member k's
    sources joined to vss's pin through `source_ohms[k]` each, and its
    gates to ibias's pin through 1 ohm; M0's drains on ibias's pin through
    2 ohms, and the other drains on their pins through 1 ohm. Each
    output's net has `gate_ff[k]` to ibias, and each drain's net
    `vss_ff[k]` to vss, by default 1 fF per finger. With `gate_taps`, M0's
    drains are at the end of a wire from ibias's pin, which carries their
    current, and member k's gates tap it `gate_taps[k]` ohms from the
    pin."""
    spice = _Extracted(block)
    taps = {0.0: "ibias"}
    end = "ibias"
    for i, ohms in enumerate(sorted(set(gate_taps or []) - {0.0})):
        taps[ohms] = f"ibias.w{i}"
        spice.resistor(end, taps[ohms], ohms - max(t for t in taps if t < ohms))
        end = taps[ohms]
    mosfets = {d.name: d.mosfet for d in block.module.netlist.devices}
    for k in range(len(mosfets)):
        member = mosfets[f"M{k}"]
        copies = member.fingers * member.multiplier
        letter = "abcdefgh"[k]
        drain = f"o{k}" if k else "ibias"
        tap = taps[gate_taps[k]] if gate_taps else "ibias"
        for c in range(copies):
            node = f"{drain}.{'d' if k else 'z'}{c}"
            spice.device(f"M{k}", node, f"ibias.{letter}{c}", f"vss.{letter}{c}", "vss")
            spice.resistor(drain if k else end, node, 1 if k else 2)
            spice.resistor(tap, f"ibias.{letter}{c}", 1)
            spice.resistor("vss", f"vss.{letter}{c}", source_ohms[k])
        if k:
            spice.capacitor(drain, "ibias", gate_ff[k])
        spice.capacitor(drain, "vss", vss_ff[k] if vss_ff else float(copies))
    return spice.text()


def _rule(group: group_comparisons.Group, rule: str) -> group_comparisons.Rule:
    return next(r for r in group.rules if r.rule == rule)


# The banks' groups of all their members, of `_bank`'s default multipliers
# and of the mirror bank's.
_BANK = "M0+M1+M2+M3"
_BANK5 = "M0+M1+M2+M3+M4"


def _grouped(
    spice: str,
    package: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None = None,
    units: Units | None = None,
) -> list[group_comparisons.Group]:
    """`package`'s matched groups compared in `spice`, an extracted netlist
    on gf180mcuD of its top module, by the check's program, at `operating`
    and with `units`, of a block of the spec `spec_class`, None for one
    without a spec: every comparison of the crate's, each rule's shortfalls
    the report's (group_comparisons.py)."""
    return group_comparisons.groups(
        pdk_testing.load("gf180mcuD"),
        _typed(pdk_testing.load("gf180mcuD"), spice, package),
        package,
        operating,
        spec_class=spec_class,
        units=units,
    )


def _groups(
    spice: str, block: Block, operating: mirror.OperatingPoint | None = None
) -> dict[str, group_comparisons.Group]:
    """`block`'s matched groups compared in `spice`, by name."""
    return {group.group: group for group in _grouped(spice, block.package, operating)}


class GroupDropsTest(unittest.TestCase):
    """The same drops, on synthetic networks and on the numbers measured on
    the mirrors' extracted netlists (proposals/done/matching.md, "The same drops
    and coupling")."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _drops(
        self, block: Block, spice: str, currents: dict[str, float], sigma: float = 5e-3
    ) -> group_comparisons.Rule:
        (group,) = _grouped(spice, block.package, _operating(currents, sigma))
        return _rule(group, mirror_rules.DROPS)

    def test_sources_farther_from_the_pin(self) -> None:
        """The output's sources are farther from vss's pin than the diode's:
        at 10 uA a finger, 0.9 mV above them, beyond a tenth of the 5 mV by
        which two units' gate voltages differ at one sigma."""
        block = _mirror(self.pdk)
        currents = {"M1": 10e-6, "M2": 20e-6}
        alike = self._drops(block, _mirror_netlist(block, [10], [10, 10]), currents)
        self.assertEqual(alike.shortfalls, [])
        # The gates' net and the sources'.
        self.assertEqual([c.net for c in alike.comparisons], ["iin", "vss"])
        self.assertAlmostEqual(alike.finger_current, 10e-6)
        far = self._drops(block, _mirror_netlist(block, [10], [100, 100]), currents)
        (shortfall,) = far.shortfalls
        self.assertEqual(
            (shortfall.net, shortfall.member, shortfall.other), ("vss", "M1", "M2")
        )
        self.assertAlmostEqual(shortfall.value, 100e-6)
        self.assertAlmostEqual(shortfall.other_value, 1e-3)
        # A tenth of 5 mV, for members of one unit and two.
        self.assertAlmostEqual(shortfall.limit, 0.1 * 5e-3 * math.sqrt(0.75))

    def test_the_mean_over_a_members_fingers(self) -> None:
        """M2's two fingers' sources are 10 and 190 ohms from vss's pin, at
        10 uA each: 100 and 1900 uV. Its value is their mean, 1000 uV, not
        its first finger's or its highest."""
        block = _mirror(self.pdk)
        spice = _mirror_netlist(block, [10], [10, 190])
        drops = self._drops(block, spice, {"M1": 10e-6, "M2": 20e-6})
        (sources,) = [c for c in drops.comparisons if c.net == "vss"]
        self.assertEqual((sources.member, sources.other), ("M1", "M2"))
        self.assertAlmostEqual(sources.value, 100e-6)
        # And the 1 milliohm that both fingers' 20 uA share.
        self.assertAlmostEqual(sources.other_value, 1000e-6 + 20e-9)

    def test_a_unit_at_the_current_per_finger(self) -> None:
        """The spread is that of two units of one finger each, at the
        members' current per finger."""
        block = _mirror(self.pdk, multipliers=(1, 3), fingers=2)
        asked: list[tuple[circuit_pb2.Mosfet, float]] = []

        def sigma(unit: circuit_pb2.Mosfet, amperes: float) -> float:
            asked.append((unit, amperes))
            return 5e-3

        operating = mirror.OperatingPoint(
            {"M1": {"d": 10e-6, "s": -10e-6}, "M2": {"d": 30e-6, "s": -30e-6}},
            sigma,
        )
        spice = _mirror_netlist(block, [10] * 2, [10] * 6)
        _grouped(spice, block.package, operating)
        ((unit, amperes),) = asked
        self.assertEqual((unit.fingers, unit.multiplier), (1, 1))
        self.assertEqual((unit.finger_width_nm, unit.length_nm), (1000, 1000))
        self.assertAlmostEqual(amperes, 5e-6)

    def test_a_non_members_current(self) -> None:
        """M5, outside the group, draws its current through the wire that
        M2's sources share, which raises them above M1's."""
        block = _mirror(self.pdk, multipliers=(1, 1), sink=True)
        # M1's sources 20 ohms from the pin; M2's 10, and 10 more shared.
        spice = _mirror_netlist(block, [20], [10], shared_ohms=10)
        alone = self._drops(block, spice, {"M1": 10e-6, "M2": 10e-6, "M5": 0.0})
        self.assertEqual(alone.shortfalls, [])
        loaded = self._drops(block, spice, {"M1": 10e-6, "M2": 10e-6, "M5": 100e-6})
        (shortfall,) = loaded.shortfalls
        self.assertAlmostEqual(shortfall.other_value - shortfall.value, 1e-3)
        # M5's current isn't the members'.
        self.assertAlmostEqual(loaded.finger_current, 10e-6)

    def _ota_netlist(
        self, ota: Block, m4_gate: str = "x.t2", m4_source_ohms: float = 3
    ) -> str:
        """An extracted netlist of `_ota`: M4's gate taps x at `m4_gate`,
        and its source reaches vdd's pin through `m4_source_ohms`, M3's
        through 3 ohms."""
        spice = _Extracted(ota)
        spice.device("M1", "x.t0", "inp", "tail.t1", "vss")
        spice.device("M2", "out.t0", "inn", "tail.t2", "vss")
        spice.device("M3", "x.t2", "x.t3", "vdd.t0", "vdd")
        spice.device("M4", "out.t1", "x.t4", "vdd.t1", "vdd")
        spice.device("M5", "tail.t0", "bias", "vss", "vss")
        spice.resistor("tail.t0", "tail.t1", 10)
        spice.resistor("tail.t0", "tail.t2", 10)
        spice.resistor("x.t0", "x.t1", 100)
        spice.resistor("x.t1", "x.t2", 100)
        spice.resistor("x.t2", "x.t3", 1)
        spice.resistor(m4_gate, "x.t4", 1)
        spice.resistor("out", "out.t0", 50)
        spice.resistor("out.t0", "out.t1", 20)
        spice.resistor("vdd", "vdd.t0", 3)
        spice.resistor("vdd", "vdd.t1", m4_source_ohms)
        return spice.text()

    # The OTA's currents: a PMOS's flows from its source to its drain.
    _OTA_CURRENTS = {
        "M1": 10e-6,
        "M2": 10e-6,
        "M3": -10e-6,
        "M4": -10e-6,
        "M5": 20e-6,
    }

    def test_a_net_without_a_pin_feeds_a_diode(self) -> None:
        """The OTA's load gate net x has no pin and no mirror image: its
        current flows from the diode M3's drain to M1's, past M4's gate,
        which is then 1 mV below M3's."""
        ota = _ota(self.pdk, load="moderate")
        currents = self._OTA_CURRENTS
        midway = self._drops(ota, self._ota_netlist(ota, m4_gate="x.t1"), currents)
        (shortfall,) = midway.shortfalls
        self.assertEqual(shortfall.net, "x")
        self.assertAlmostEqual(shortfall.value - shortfall.other_value, 1e-3)
        # The gates' net and the sources'.
        self.assertEqual([c.net for c in midway.comparisons], ["x", "vdd"])
        beside = self._drops(ota, self._ota_netlist(ota), currents)
        self.assertEqual(beside.shortfalls, [])

    def test_mirror_images_on_a_net_that_is_its_own(self) -> None:
        """The OTA's load M3 and M4 are each other's mirror image, and vdd
        its own, whose pin the pairs leave out: their resistance between
        the two sources is its own image, so the pairs compare nothing on
        vdd, however far M4's source is from the pin. The drops compare
        the two: with 300 ohms to M4's source and 3 to M3's, at 10 uA, M4's
        is 2.97 mV below M3's."""
        ota = _ota(self.pdk, load="moderate")
        far = self._ota_netlist(ota, m4_source_ohms=300)
        self.assertEqual(list(_compared(far, ota.package).mismatches), [])
        drops = self._drops(ota, far, self._OTA_CURRENTS)
        (shortfall,) = drops.shortfalls
        self.assertEqual(
            (shortfall.net, shortfall.member, shortfall.other), ("vdd", "M3", "M4")
        )
        # The supply's current flows into vdd at its pin, and out at the
        # sources.
        self.assertAlmostEqual(shortfall.value, -30e-6)
        self.assertAlmostEqual(shortfall.other_value, -3e-3)

    def test_the_current_mirrors_numbers(self) -> None:
        """The current mirror's sources as extracted: M1's 61.6 ohms per
        ampere of a finger's current above vss's pin and M2's 60.7 on
        GF180MCU, 124.8 and 135.9 on SKY130. At 5 uA a finger, with two
        units' gate voltages 5.2 and 4.8 mV apart at one sigma, they are
        4.5 uV apart within 318 uV, and 55.5 uV within 294 uV. The pairs'
        1 ohm plus 2 % would have failed the second."""
        block = _mirror(self.pdk, multipliers=(1, 2), fingers=2)
        currents = {"M1": 10e-6, "M2": 20e-6}
        cases = [(61.6, 60.7, 5.2e-3, 4.5e-6, 318e-6)]
        cases += [(124.8, 135.9, 4.8e-3, 55.5e-6, 294e-6)]
        for m1, m2, sigma, apart, limit in cases:
            spice = _mirror_netlist(block, [m1] * 2, [m2] * 4)
            rule = self._drops(block, spice, currents, sigma)
            (sources,) = [c for c in rule.comparisons if c.net == "vss"]
            self.assertAlmostEqual(sources.difference, apart, delta=0.05e-6)
            self.assertAlmostEqual(sources.limit, limit, delta=0.5e-6)
            self.assertEqual(rule.shortfalls, [])
        absolute, relative = _RESISTANCE_TOLERANCE
        self.assertGreater(135.9 - 124.8, absolute + relative * 135.9)

    def test_group_coupling_remains_when_pair_equality_is_removed(self) -> None:
        block = _bank(self.pdk, symmetric=True)
        # Refine the pair intent: only R, while group coupling remains.
        for intent in block.module.netlist.intents:
            if intent.HasField("mirror_parasitics"):
                intent.mirror_parasitics.capacitance = False
        spice = _bank_netlist(block, [10] * 4, [0, 1.0, 2.0, 2.0])
        found = _groups(spice, block)
        coupling = _rule(found["M1+M2"], mirror_rules.COUPLING)
        self.assertEqual(coupling.covered, 0)
        self.assertTrue(coupling.shortfalls)
        self.assertFalse(
            any(m.unit == "fF" for m in _compared(spice, block.package).mismatches)
        )

    def test_excluded_mirror_coupling_is_still_a_group_intent(self) -> None:
        block = _bank(self.pdk, symmetric=True)
        for intent in block.module.netlist.intents:
            if intent.HasField("mirror_parasitics"):
                intent.mirror_parasitics.exclude_capacitances.add(a="o2", b="ibias")
        spice = _bank_netlist(block, [10] * 4, [0, 1.0, 2.0, 2.0])
        coupling = _rule(_groups(spice, block)["M1+M2"], mirror_rules.COUPLING)
        self.assertEqual(coupling.covered, 1)  # vss remains covered by mirror equality.
        self.assertEqual(len(coupling.comparisons), 1)
        self.assertTrue(coupling.shortfalls)
        self.assertFalse(
            any(m.unit == "fF" for m in _compared(spice, block.package).mismatches)
        )
        block.module.netlist.intents.extend(
            ParasiticSymmetry(nets=("ibias",), resistance=False).expand()
        )
        restored = _rule(_groups(spice, block)["M1+M2"], mirror_rules.COUPLING)
        self.assertEqual(restored.covered, 2)
        self.assertEqual(restored.shortfalls, [])
        self.assertTrue(_compared(spice, block.package).mismatches)

    def test_scoped_equality_does_not_cover_unselected_group_coupling(self) -> None:
        block = _bank(self.pdk, symmetric=True)
        for intent in block.module.netlist.intents:
            if intent.HasField("mirror_parasitics"):
                intent.mirror_parasitics.nets.append("vss")
        spice = _bank_netlist(block, [10] * 4, [0, 1.0, 2.0, 2.0])
        coupling = _rule(_groups(spice, block)["M1+M2"], mirror_rules.COUPLING)
        self.assertEqual(coupling.covered, 1)
        self.assertEqual(len(coupling.comparisons), 1)
        self.assertTrue(coupling.shortfalls)

    def test_the_mirror_banks_numbers(self) -> None:
        """The mirror bank's sources as extracted, per ampere of a finger's
        current above vss's pin: 99.2 (M0), 99.0 (M1, M2), 90.8 (M3) and
        90.9 ohms (M4) on GF180MCU, 136.4, 122.6, 119.1 and 126.0 on
        SKY130. At 1.25 uA a finger, with two units 1.723 and 1.763 mV
        apart at one sigma, the reference's are 10.5 and 21.6 uV above
        M3's, within the 74.6 and 76.3 uV for members of 4 and 8 fingers.
        Its gates, on ibias, which carries the reference current from the
        pin to M0's drains: M4's 4.8 and 1.8 ohms per ampere of a finger's
        current above M0's, 6.0 and 2.25 uV, within the 68.1 and 69.7 uV for
        members of 4 and 16 fingers."""
        block = _bank(self.pdk, multipliers=(2, 2, 2, 4, 8), fingers=2)
        fingers = [4, 4, 4, 8, 16]
        currents = {f"M{k}": 1.25e-6 * n for k, n in enumerate(fingers)}
        # The sources' ohms, M4's gates' above M0's, two units' sigma, and
        # M0's sources above M3's, M4's gates above M0's, and their limits.
        cases = [
            ([99.2, 99.0, 99.0, 90.8, 90.9], 4.8, 1.723e-3, 10.5, 6.0, 74.6, 68.1),
            (
                [136.4, 122.6, 122.6, 119.1, 126.0],
                1.8,
                1.763e-3,
                21.6,
                2.25,
                76.3,
                69.7,
            ),
        ]
        for ohms, gates, sigma, sources_apart, gates_apart, limit3, limit4 in cases:
            # M0's four fingers draw 5 uA through the wire that the other
            # gates tap, M4's at the pin.
            taps = [gates / 4] * 4 + [0.0]
            spice = _bank_netlist(block, ohms, [0.0] * 5, gate_taps=taps)
            bank = _groups(spice, block, _operating(currents, sigma))[_BANK5]
            drops = _rule(bank, mirror_rules.DROPS)
            self.assertEqual(drops.shortfalls, [])
            found = {(c.net, c.member, c.other): c for c in drops.comparisons}
            m0_m3, m0_m4 = found["vss", "M0", "M3"], found["ibias", "M0", "M4"]
            self.assertAlmostEqual(
                m0_m3.value - m0_m3.other_value, sources_apart * 1e-6, delta=0.05e-6
            )
            self.assertAlmostEqual(m0_m3.limit, limit3 * 1e-6, delta=0.05e-6)
            self.assertAlmostEqual(m0_m3.limit, 0.1 * sigma * math.sqrt(0.375 / 2))
            self.assertAlmostEqual(
                m0_m4.other_value - m0_m4.value, gates_apart * 1e-6, delta=0.05e-6
            )
            self.assertAlmostEqual(m0_m4.limit, limit4 * 1e-6, delta=0.05e-6)


class GroupCouplingTest(unittest.TestCase):
    """The same coupling, and which members the groups' rules compare."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_drain_couples_more_per_finger(self) -> None:
        """M3, of two units, has 1.5 fF per finger to the gates' net, where
        the unit outputs have 1 fF."""
        block = _bank(self.pdk)
        operating = _operating({"M0": 1e-5, "M1": 1e-5, "M2": 1e-5, "M3": 2e-5})
        alike = _bank_netlist(block, [10] * 4, [0, 1.0, 1.0, 2.0])
        bank = _groups(alike, block, operating)[_BANK]
        self.assertEqual(_rule(bank, mirror_rules.COUPLING).shortfalls, [])
        more = _bank_netlist(block, [10] * 4, [0, 1.0, 1.0, 3.0])
        bank = _groups(more, block, operating)[_BANK]
        shortfalls = _rule(bank, mirror_rules.COUPLING).shortfalls
        self.assertEqual(
            [(c.net, c.member, c.value, c.other, c.other_value) for c in shortfalls],
            [("ibias", "M1", 1.0, "M3", 1.5), ("ibias", "M2", 1.0, "M3", 1.5)],
        )
        self.assertAlmostEqual(shortfalls[0].limit, 0.01 + 0.01 * 1.5)

    def test_a_diode_member_is_left_out(self) -> None:
        """The diode M0's drain is on the gates' net, whose capacitance is
        every member's gate's: it is in no comparison of the coupling,
        though its drops are compared."""
        block = _bank(self.pdk)
        spice = _bank_netlist(block, [10] * 4, [0, 1.0, 1.0, 2.0], [50, 1, 1, 2])
        operating = _operating({f"M{k}": 1e-5 for k in range(4)})
        bank = _groups(spice, block, operating)[_BANK]
        coupling = _rule(bank, mirror_rules.COUPLING)
        self.assertEqual(coupling.shortfalls, [])
        self.assertNotIn("M0", {c.member for c in coupling.comparisons})
        self.assertIn(
            "M0", {c.member for c in _rule(bank, mirror_rules.DROPS).comparisons}
        )

    def test_the_pairs_compare_mirror_images(self) -> None:
        """M1 and M2 are each other's mirror image, so the pairs compare
        their drains' coupling, and the groups don't; without the pair, the
        groups do. The drops compare them either way, on the gates' net and
        the sources', each its own image, whose pins the pairs leave out."""
        operating = _operating({f"M{k}": 1e-5 for k in range(4)})
        for symmetric, unit_outputs in ((True, 0), (False, 2)):
            block = _bank(self.pdk, symmetric=symmetric)
            spice = _bank_netlist(block, [10] * 4, [0, 1.0, 1.0, 2.0])
            found = _groups(spice, block, operating)
            bank, pair = found[_BANK], found["M1+M2"]
            drops = _rule(bank, mirror_rules.DROPS).comparisons
            self.assertEqual(
                sum(1 for c in drops if {c.member, c.other} == {"M1", "M2"}), 2
            )
            self.assertEqual(len(_rule(pair, mirror_rules.DROPS).comparisons), 2)
            coupling = _rule(pair, mirror_rules.COUPLING)
            self.assertEqual(len(coupling.comparisons), unit_outputs)
            self.assertEqual(coupling.covered, 2 - unit_outputs)

    def test_the_mirror_banks_numbers(self) -> None:
        """The mirror bank's outputs' drains per finger to the gates' net
        ibias, as extracted: 0.282, 0.281, 0.317 and 0.391 fF on GF180MCU
        (outd's 6.26 fF over its 16 fingers), 0.596, 0.595, 0.619 and
        0.598 fF on SKY130. The bank falls short on both."""
        block = _bank(self.pdk, multipliers=(2, 2, 2, 4, 8), fingers=2)
        fingers = [4, 4, 4, 8, 16]
        operating = _operating({f"M{k}": 1.25e-6 * n for k, n in enumerate(fingers)})
        cases = [
            ([0, 0.282, 0.281, 0.317, 0.391], [(1, 3), (1, 4), (2, 3), (2, 4), (3, 4)]),
            ([0, 0.596, 0.595, 0.619, 0.598], [(1, 3), (2, 3), (3, 4)]),
        ]
        for per_finger, short in cases:
            gate_ff = [c * n for c, n in zip(per_finger, fingers)]
            spice = _bank_netlist(block, [10] * 5, gate_ff)
            found = _groups(spice, block, operating)
            bank, pair = found[_BANK5], found["M1+M2"]
            shortfalls = _rule(bank, mirror_rules.COUPLING).shortfalls
            self.assertEqual(
                [(c.member, c.other) for c in shortfalls],
                [(f"M{a}", f"M{b}") for a, b in short],
            )
            self.assertEqual({c.net for c in shortfalls}, {"ibias"})
            self.assertEqual(_rule(pair, mirror_rules.COUPLING).comparisons, [])
            # Every row of the bank's coupling, passing ones too, in its
            # order, of the fixture (commit a73041267): M1 to M4, the diode M0
            # left out as its drain is on the gates' net, two by two but M1
            # and M2, which the pairs compare (`covered`, once on each net);
            # on ibias each drain's coupling per finger, on vss each drain's
            # 1 fF per finger; each limit the capacitances' tolerance, 0.01
            # fF and 1 % of the larger.
            coupling = _rule(bank, mirror_rules.COUPLING)
            self.assertEqual(coupling.covered, 2)
            expected = []
            for net in ("ibias", "vss"):
                for a, b in ((1, 3), (1, 4), (2, 3), (2, 4), (3, 4)):
                    va, vb = (
                        (per_finger[a], per_finger[b]) if net == "ibias" else (1, 1)
                    )
                    expected.append(
                        (net, f"M{a}", f"M{b}", va, vb, 0.01 + 0.01 * max(va, vb))
                    )
            rows = [
                (c.net, c.member, c.other, c.value, c.other_value, c.limit)
                for c in coupling.comparisons
            ]
            self.assertEqual([r[:3] for r in rows], [e[:3] for e in expected])
            for row, want in zip(rows, expected, strict=True):
                for found, figure in zip(row[3:], want[3:]):
                    self.assertAlmostEqual(found, figure, places=9, msg=row[:3])
            self.assertEqual({c.unit for c in coupling.comparisons}, {"fF"})


class GroupsTest(unittest.TestCase):
    """Which groups and rules are compared."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_electrical_only_group_and_geometry_without_electrical(self) -> None:
        block = _mirror(self.pdk, level="minimal")
        group = next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        )
        spice = _mirror_netlist(block, [10], [10, 10])
        self.assertFalse(mirror.needs_operating_point(block.package))
        self.assertEqual(_grouped(spice, block.package)[0].rules, [])
        del group.geometry[:]
        group.electrical.append(circuit_pb2.MatchGroup.WIRING_DROP_MATCH)
        self.assertTrue(mirror.needs_operating_point(block.package))
        result = _grouped(spice, block.package)[0]
        self.assertEqual(result.level, "custom")
        self.assertEqual([r.rule for r in result.rules], [mirror_rules.DROPS])
        self.assertEqual(result.rules[0].not_checked, mirror.NO_SPEC)

    def test_without_an_operating_point(self) -> None:
        """The drops aren't computed, and the coupling is."""
        block = _bank(self.pdk)
        spice = _bank_netlist(block, [10] * 4, [0, 1.0, 1.0, 2.0])
        bank = _groups(spice, block)[_BANK]
        drops, coupling = bank.rules
        self.assertEqual(drops.not_checked, mirror.NO_SPEC)
        self.assertEqual(drops.comparisons, [])
        self.assertGreater(len(coupling.comparisons), 0)
        self.assertTrue(mirror.needs_operating_point(block.package))
        # A spec's refusal says why, in its own words.
        refused = {
            group.group: group
            for group in _grouped(spice, block.package, spec_class=_ClockedSpec)
        }
        self.assertEqual(
            refused[_BANK].rules[0].not_checked,
            "the block's spec refuses DC states: it is clocked",
        )

    def test_members_that_are_off(self) -> None:
        block = _mirror(self.pdk)
        (group,) = _grouped(
            _mirror_netlist(block, [10], [10, 10]),
            block.package,
            _operating({"M1": 1e-12, "M2": 2e-12}),
        )
        self.assertIn("they are off", _rule(group, mirror_rules.DROPS).not_checked)

    def test_levels(self) -> None:
        """Minimal asks for no parasitic rule, moderate for the drops, and
        precise for the coupling too."""
        operating = _operating({"M1": 10e-6, "M2": 20e-6})
        found: dict[str, list[str]] = {}
        levels: tuple[Level, ...] = ("minimal", "moderate", "precise")
        for level in levels:
            block = _mirror(self.pdk, level=level)
            spice = _mirror_netlist(block, [10], [10, 10])
            (group,) = _grouped(spice, block.package, operating)
            found[level] = [rule.rule for rule in group.rules]
        self.assertEqual(
            found,
            {
                "minimal": [],
                "moderate": [mirror_rules.DROPS],
                "precise": [mirror_rules.DROPS, mirror_rules.COUPLING],
            },
        )
        minimal = _mirror(self.pdk, level="minimal")
        self.assertFalse(mirror.needs_operating_point(minimal.package))

    def test_groups_without_an_operating_point(self) -> None:
        """A group of resistors and one of transistors in parallel, whose
        drops aren't compared without an operating point, which asks for no
        evidence of whose their cards are."""
        netlist = Netlist()
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("R1", resistor, a="a", b="m", body="vss")
        netlist.add("R2", resistor, a="m", b="vss", body="vss")
        netlist.add_intents(
            *moderate_match(
                (
                    "R1",
                    "R2",
                )
            )
        )
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(1))
        netlist.add("M1", nmos, d="m", g="g", s="vss", b="vss")
        netlist.add("M2", nmos, d="m", g="g", s="vss", b="vss")
        netlist.add_intents(
            *moderate_match(
                (
                    "M1",
                    "M2",
                )
            )
        )
        block = netlist.build("divider", [inp("a"), inp("g"), out("m"), ground("vss")])
        spice = _Extracted(block)
        spice.device("M1", "m", "g", "vss", "vss")
        spice.device("M2", "m", "g", "vss", "vss")
        found = _groups(spice.text(), block)
        transistors, resistors = found["M1+M2"], found["R1+R2"]
        self.assertEqual(resistors.group, "R1+R2")
        self.assertEqual(resistors.not_checked, "")
        self.assertEqual(
            _rule(resistors, mirror_rules.DROPS).not_checked, mirror.NO_SPEC
        )
        self.assertEqual(transistors.group, "M1+M2")
        self.assertEqual(transistors.not_checked, "")
        self.assertEqual(
            _rule(transistors, mirror_rules.DROPS).not_checked, mirror.NO_SPEC
        )


def _divider(pdk: pdk_lib.Pdk, mid_pin: bool = True, gate: bool = False) -> Block:
    """Two units of poly in series, R1 from vin to mid and R2 from mid to
    vss, a moderate group, with mid a pin, or, without `mid_pin`, not; with
    `gate`, mid biases M1's gate, its other terminals on vss."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist.add("R1", unit, a="vin", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    netlist.add_intents(*moderate_match(("R1", "R2")))
    if gate:
        nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(1))
        netlist.add("M1", nmos, d="vss", g="mid", s="vss", b="vss")
    ports = [inp("vin"), ground("vss")] + ([out("mid")] if mid_pin else [])
    return netlist.build("divider", ports)


def _divider_netlist(
    block: Block, vin_ohms: float, vss_ohms: float, mid_ohms: tuple[float, float]
) -> str:
    """`_divider`'s extracted netlist: `vin_ohms` from vin's pin to R1's end,
    `vss_ohms` from R2's end to vss's, and `mid_ohms` from each unit's end on
    mid to mid's pin, or, where mid has none, to a node between them."""
    spice = _Extracted(block)
    spice.passive("R1", "vin.t0", "mid.t0", "vss")
    spice.passive("R2", "mid.t1", "vss.t0", "vss")
    spice.resistor("vin", "vin.t0", vin_ohms)
    spice.resistor("vss.t0", "vss", vss_ohms)
    spice.resistor("mid.t0", "mid", mid_ohms[0])
    spice.resistor("mid", "mid.t1", mid_ohms[1])
    if any(d.name == "M1" for d in block.module.netlist.devices):
        # A gate at the node between the units' ends.
        spice.device("M1", "vss", "mid", "vss", "vss")
    return spice.text()


def _divided(amperes: float = 50e-6, volts: float = 1.0) -> mirror.OperatingPoint:
    """`_divider` across `volts`, carrying `amperes`: each unit half of it."""
    flow = {"a": amperes, "b": -amperes, "body": 0.0}
    return mirror.OperatingPoint(
        {"R1": flow, "R2": flow},
        lambda unit, amperes: 5e-3,
        {
            "R1": {"a": volts, "b": volts / 2, "body": 0.0},
            "R2": {"a": volts / 2, "b": 0.0, "body": 0.0},
        },
    )


def _spread(spread: float = 0.02, value: float = 10e3) -> mirror.PassiveUnit:
    return mirror.PassiveUnit(spread, value, "with Ledare's estimated mismatch")


def _array(pdk: pdk_lib.Pdk) -> Block:
    """A precise group of MIM capacitors on one top plate: C1 of one unit
    on b1, and C2 of two on b2."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim")
    for name, count in (("C1", 1), ("C2", 2)):
        part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=count)
        netlist.add(name, part, a="top", b=f"b{count}")
    netlist.add_intents(*precise_match(("C1", "C2")))
    return netlist.build("array", [out("top"), inp("b1"), inp("b2")])


def _array_netlist(block: Block, coupling: tuple[float, float]) -> str:
    """`_array`'s extracted netlist, each unit's plates on its nets, and its
    bottom plates' wiring `coupling` fF to the top plate, b1's and b2's."""
    spice = _Extracted(block)
    spice.passive("C1", "top", "b1")
    spice.passive("C2", "top", "b2")
    spice.passive("C2", "top", "b2")
    spice.capacitor("b1", "top", coupling[0])
    spice.capacitor("b2", "top", coupling[1])
    return spice.text()


def _array_cells(block: Block, pdk: pdk_lib.Pdk, top: str | None = None) -> bytes:
    """The bytes of `_array`'s cells on `pdk`, or of a top cell `top`, which
    record a plate of each unit, C1's and C2's two, as the layout draws
    them."""
    name = top if top is not None else block.package.top
    library = cell_pb2.Library(top=name, pdk=pdk.name)
    geometry = library.cells.add(name=name).geometry
    for at, device in enumerate(("C1", "C2", "C2")):
        geometry.passives.add(
            device=device,
            rect=cell_pb2.Rect(x0=at * 6000, y0=0, x1=at * 6000 + 5000, y1=5000),
        )
    return library.SerializeToString()


class PassiveGroupsTest(unittest.TestCase):
    """Groups of resistors and of capacitors, wired alike and unalike."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _drops(
        self,
        block: Block,
        spice: str,
        operating: mirror.OperatingPoint | None = None,
        units: mirror.PassiveUnit | None = _spread(),
    ) -> group_comparisons.Rule:
        (group,) = _grouped(
            spice,
            block.package,
            operating if operating is not None else _divided(),
            units=(lambda unit: units) if units is not None else None,
        )
        return _rule(group, mirror_rules.DROPS)

    def test_a_divider_wired_alike(self) -> None:
        """Each unit's wiring takes the same share of its 0.5 V: 6 ohms of
        it at 50 uA, 0.06 %, within a tenth of the units' 2 % spread."""
        block = _divider(self.pdk)
        drops = self._drops(block, _divider_netlist(block, 5, 5, (1, 1)))
        (comparison,) = drops.comparisons
        self.assertEqual((comparison.member, comparison.other), ("R1", "R2"))
        self.assertAlmostEqual(comparison.value, -6 * 50e-6 / 0.5)
        self.assertAlmostEqual(comparison.other_value, -6 * 50e-6 / 0.5)
        self.assertAlmostEqual(comparison.limit, 0.1 * 0.02)
        self.assertEqual(drops.shortfalls, [])
        self.assertAlmostEqual(drops.unit_spread, 0.02)
        self.assertEqual(drops.resting, "with Ledare's estimated mismatch")
        self.assertTrue(drops.passive)

    def test_a_divider_wired_unalike(self) -> None:
        """50 ohms to vin's pin take 0.5 % of R1's voltage, 0.45 % more than
        R2's wiring takes of its own, past the 0.2 % limit."""
        block = _divider(self.pdk)
        drops = self._drops(block, _divider_netlist(block, 50, 5, (1, 1)))
        (shortfall,) = drops.shortfalls
        self.assertAlmostEqual(shortfall.value, -51 * 50e-6 / 0.5)
        self.assertAlmostEqual(shortfall.other_value, -6 * 50e-6 / 0.5)

    def test_a_wire_between_units_without_a_pin_is_both_units(self) -> None:
        """On a net without a pin, the potentials are from the mean of the
        group's terminals there, so that the wire between two units in
        series is half each's, however it divides: 20 ohms, 10 of it each
        with vin's and vss's 5, or 101."""
        block = _divider(self.pdk, mid_pin=False)
        drops = self._drops(block, _divider_netlist(block, 5, 5, (10, 10)))
        (comparison,) = drops.comparisons
        self.assertAlmostEqual(comparison.value, -15 * 50e-6 / 0.5)
        self.assertAlmostEqual(comparison.other_value, -15 * 50e-6 / 0.5)
        self.assertEqual(drops.shortfalls, [])
        unalike = self._drops(block, _divider_netlist(block, 5, 5, (100, 1)))
        self.assertEqual(len(unalike.shortfalls), 0)
        self.assertAlmostEqual(
            unalike.comparisons[0].value, unalike.comparisons[0].other_value
        )

    def test_a_gate_on_a_net_without_a_pin_is_where_its_bias_is(self) -> None:
        """Where a net without a pin connects anything but the group's ends,
        its potentials are from there, as from a pin: 100 ohms from R1's end
        to a gate on mid and 1 ohm from there to R2's move the gate's bias
        by 2.5 mV, R1's wiring taking 1 % more of its voltage than R2's,
        which the mean of the units' ends would split evenly between them.
        Wired alike, 1 ohm each side, they meet it."""
        block = _divider(self.pdk, mid_pin=False, gate=True)
        drops = self._drops(block, _divider_netlist(block, 5, 5, (100, 1)))
        (shortfall,) = drops.shortfalls
        self.assertAlmostEqual(shortfall.value, -105 * 50e-6 / 0.5)
        self.assertAlmostEqual(shortfall.other_value, -6 * 50e-6 / 0.5)
        alike = self._drops(block, _divider_netlist(block, 5, 5, (1, 1)))
        self.assertEqual(alike.shortfalls, [])
        self.assertAlmostEqual(alike.comparisons[0].value, -6 * 50e-6 / 0.5)

    def test_drops_that_arent_compared(self) -> None:
        """Without an operating point, without units' spread, and with a
        member's ends less than 1 mV apart."""
        block = _divider(self.pdk)
        spice = _divider_netlist(block, 5, 5, (1, 1))
        (group,) = _grouped(spice, block.package)
        self.assertEqual(_rule(group, mirror_rules.DROPS).not_checked, mirror.NO_SPEC)
        self.assertEqual(
            self._drops(block, spice, units=None).not_checked,
            "no spread of two of its units was measured",
        )
        off = self._drops(block, spice, _divided(amperes=1e-9, volts=1e-3))
        self.assertIn("R1's ends are 0.0005 V apart", off.not_checked)
        self.assertTrue(mirror.needs_operating_point(block.package))
        self.assertTrue(mirror.needs_units(block.package))

    def _coupling(
        self, coupling: tuple[float, float], spread: float = 0.01
    ) -> group_comparisons.Rule:
        block = _array(self.pdk)
        (group,) = _grouped(
            _array_netlist(block, coupling),
            block.package,
            units=lambda unit: _spread(spread, 50e-15),
        )
        return _rule(group, mirror_rules.COUPLING)

    def test_capacitors_coupled_alike(self) -> None:
        """Each bottom plate's wiring couples 0.1 fF a unit to the top
        plate, within a tenth of the units' 1 % of 50 fF, as members of 1
        and 2 units: 0.05 fF times sqrt(3/4)."""
        coupling = self._coupling((0.1, 0.2))
        (comparison,) = coupling.comparisons
        self.assertEqual(comparison.net, "top")
        self.assertAlmostEqual(comparison.value, 0.1)
        self.assertAlmostEqual(comparison.other_value, 0.1)
        self.assertAlmostEqual(comparison.limit, 0.1 * 0.01 * 50 * math.sqrt(0.75))
        self.assertEqual(coupling.shortfalls, [])
        self.assertAlmostEqual(coupling.unit_spread, 0.01)

    def test_capacitors_coupled_unalike(self) -> None:
        """b1's wiring couples 0.3 fF to the top plate, 0.2 fF more than
        b2's per unit, past the 0.043 fF limit, as the test's summary says it
        of the same array (`test_the_report_and_its_summary`)."""
        coupling = self._coupling((0.3, 0.2))
        (shortfall,) = coupling.shortfalls
        self.assertAlmostEqual(shortfall.value - shortfall.other_value, 0.2)
        self.assertEqual(shortfall.net, "top")
        self.assertAlmostEqual(shortfall.value, 0.3)
        self.assertAlmostEqual(shortfall.other_value, 0.1)
        self.assertAlmostEqual(shortfall.limit, 0.1 * 0.01 * 50 * math.sqrt(0.75))

    def _split(
        self, bit: tuple[tuple[str, int, str, str], ...], b7: float
    ) -> group_comparisons.Rule:
        """The coupling of a DAC's bits on one top plate, C6 of 2 units on
        b6 and `bit`'s members, each its name, units and plates, b7's
        wiring `b7` fF to the top plate and b6's 0.2 fF, a group that asks
        for the coupling alone, of units of 50 fF two of which are 1 %
        apart at one sigma."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        members = [("C6", 2, "top", "b6"), *bit]
        for name, count, a, b in members:
            part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=count)
            netlist.add(name, part, a=a, b=b)
        netlist.add_intents(
            *precise_match(
                tuple(name for name, _, _, _ in members),
                electrical=(EqualCouplingPerUnit(),),
            )
        )
        block = netlist.build("dac", [out("top"), inp("b6"), inp("b7")])
        spice = _Extracted(block)
        for name, count, a, b in members:
            for _ in range(count):
                spice.passive(name, a, b)
        spice.capacitor("b7", "top", b7)
        spice.capacitor("b6", "top", 0.2)
        (group,) = _grouped(
            spice.text(), block.package, units=lambda unit: _spread(0.01, 50e-15)
        )
        self.assertEqual(group.not_checked, "")
        return _rule(group, mirror_rules.COUPLING)

    def test_a_bit_split_in_parallel_is_one_element(self) -> None:
        """A bit of 4 units split into C7_0 of 1 and C7_2 of 3, in parallel
        on top and b7, one of them the other way round, is one element of 4
        units, compared with C6's 2: b7's 0.4 fF over 4 and b6's 0.2 fF
        over 2, within a tenth of 1 % of 50 fF times sqrt(3/8), the same
        figures as of the bit unsplit; 0.6 fF over 4 falls short."""
        split = (("C7_0", 1, "top", "b7"), ("C7_2", 3, "b7", "top"))
        coupling = self._split(split, 0.4)
        (comparison,) = coupling.comparisons
        self.assertEqual(
            (
                comparison.member,
                comparison.other,
                comparison.member_devices,
                comparison.other_devices,
            ),
            ("C6", "{C7_0+C7_2}", ("C6",), ("C7_0", "C7_2")),
        )
        self.assertAlmostEqual(comparison.value, 0.1)
        self.assertAlmostEqual(comparison.other_value, 0.1)
        self.assertAlmostEqual(comparison.limit, 0.1 * 0.01 * 50 * math.sqrt(3 / 8))
        whole = self._split((("C7", 4, "top", "b7"),), 0.4)
        (unsplit,) = whole.comparisons
        self.assertEqual(
            (unsplit.value, unsplit.other_value, unsplit.limit),
            (comparison.value, comparison.other_value, comparison.limit),
        )
        self.assertEqual((unsplit.other, unsplit.other_devices), ("C7", ()))
        (shortfall,) = self._split(split, 0.6).shortfalls
        self.assertEqual(shortfall.other, "{C7_0+C7_2}")

    def test_capacitors_drops(self) -> None:
        """A capacitor carries no DC current: its drops are its nets'
        other currents'; with its plates at one voltage, it is off."""
        block = _array(self.pdk)
        spice = _array_netlist(block, (0.1, 0.2))
        self.assertTrue(mirror.needs_units(block.package))
        operating = mirror.OperatingPoint(
            {},
            lambda unit, amperes: 5e-3,
            {
                "C1": {"a": 1.0, "b": 0.0},
                "C2": {"a": 1.0, "b": 0.0},
            },
        )
        drops = self._drops(block, spice, operating, _spread(0.01, 50e-15))
        self.assertEqual(drops.shortfalls, [])
        self.assertEqual([c.value for c in drops.comparisons], [0.0])
        level = mirror.OperatingPoint(
            {},
            lambda unit, amperes: 5e-3,
            {
                "C1": {"a": 0.0, "b": 0.0},
                "C2": {"a": 0.0, "b": 0.0},
            },
        )
        self.assertIn("less than 1 mV", self._drops(block, spice, level).not_checked)

    def test_the_layouts_cells_change_no_report(self) -> None:
        """The layout's cells, which the report's program reads beside the
        extraction, change no report nor comparison: the program asks each
        unit as without them, each time it runs on the same files; cells
        of another block, or that don't read, are refused."""
        block = _array(self.pdk)
        extraction = _typed(self.pdk, _array_netlist(block, (0.3, 0.2)), block.package)

        def report(
            cells: bytes | None, asked: list[bytes]
        ) -> symmetry_report_pb2.SymmetryReport:
            def units(device: circuit_pb2.Device) -> mirror.PassiveUnit:
                asked.append(device.SerializeToString())
                return _spread(0.01, 50e-15)

            return symmetry_program.symmetry_report(
                self.pdk,
                extraction,
                block.package,
                spec_class=None,
                units=units,
                cells=cells,
            )

        cells = _array_cells(block, self.pdk)
        alone: list[bytes] = []
        drawn: list[bytes] = []
        run = symmetry_program._run
        given: list[bytes | Path | None] = []

        def recorded(*args: Any, **kwargs: Any) -> object:
            given.append(kwargs.get("cells", args[5] if len(args) > 5 else None))
            return run(*args, **kwargs)

        with mock.patch.object(symmetry_program, "_run", side_effect=recorded):
            found = report(cells, drawn)
        self.assertEqual(found, report(None, alone))
        self.assertEqual(drawn, alone)
        self.assertTrue(alone)
        # Each run of the program, the first and every one after an answer,
        # is given the cells.
        self.assertEqual(given, [cells] * (len(drawn) + 1))

        def spread(unit: circuit_pb2.Device) -> mirror.PassiveUnit:
            return _spread(0.01, 50e-15)

        self.assertEqual(
            group_comparisons.groups(
                self.pdk, extraction, block.package, units=spread, cells=cells
            ),
            group_comparisons.groups(self.pdk, extraction, block.package, units=spread),
        )
        with self.assertRaisesRegex(
            ValueError,
            "^the layout's cells: they are of other, not of the circuit's top "
            f"module, {block.package.top}$",
        ):
            report(_array_cells(block, self.pdk, "other"), [])
        with self.assertRaisesRegex(
            ValueError,
            "^the layout's cells: Error parsing message with type 'ledare.Library'$",
        ):
            report(b"\xff\xff", [])
        # The groups' lines are of the cells too, refused there alone.
        with self.assertRaisesRegex(
            RuntimeError,
            "^group_lines.rs: ValueError: the layout's cells: Error parsing "
            "message with type 'ledare.Library'$",
        ):
            group_comparisons.comparison_alone(
                self.pdk, extraction, block.package, b"\xff\xff"
            )

    def test_the_report_and_its_summary(self) -> None:
        """The report keeps the units' spread and what it rests on, and its
        summary says them."""
        block = _array(self.pdk)
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, _array_netlist(block, (0.3, 0.2)), block.package),
            block.package,
            spec_class=None,
            units=lambda unit: _spread(0.01, 50e-15),
        )
        (group,) = report.groups
        drops, coupling = group.rules
        self.assertEqual(drops.not_checked, mirror.NO_SPEC)
        self.assertAlmostEqual(coupling.unit_spread, 0.01)
        self.assertTrue(coupling.passive)
        self.assertEqual(
            _summary(report)[-1],
            "    equal_coupling_per_unit: falls short in 1 of 1 comparisons; the worst, C1's "
            "other end 0.3 fF and C2's 0.1 fF per unit to top, 0.2 fF apart (limit "
            "0.0433 fF); two units at least 1 % apart at one sigma (95 %), with "
            "Ledare's estimated mismatch",
        )

    def _mirrored_array(
        self, coupling: tuple[float, float], c2_units: int = 16
    ) -> group_comparisons.Rule:
        """Two capacitors of 16 units, C1 on b1 and C2 on b2, each other's
        mirror image, whose pairs compare their nets' capacitances, of
        units of 20 fF two of which are 1.2 % apart at one sigma; or C2 of
        `c2_units`, set in the circuit past its validation, which the
        comparison refuses as validation does."""
        package, spice = self._mirrored_pair(coupling, c2_units)
        (group,) = _grouped(spice, package, units=lambda unit: _spread(0.012, 20e-15))
        return _rule(group, mirror_rules.COUPLING)

    def _mirrored_pair(
        self, coupling: tuple[float, float], c2_units: int
    ) -> tuple[circuit_pb2.Package, str]:
        """`_mirrored_array`'s circuit and its extracted netlist."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=16)
        netlist.add("C1", part, a="top", b="b1")
        netlist.add("C2", part, a="top", b="b2")
        netlist.add_intents(
            Symmetric(("C1", "C2")), ParasiticSymmetry(), *precise_match(("C1", "C2"))
        )
        block = netlist.build("pair", [out("top"), inp("b1"), inp("b2")])
        (c2,) = (d for d in block.module.netlist.devices if d.name == "C2")
        c2.pdk_capacitor.multiplier = c2_units
        spice = _Extracted(block)
        for name, bottom, count in (("C1", "b1", 16), ("C2", "b2", c2_units)):
            for _ in range(count):
                spice.passive(name, "top", bottom)
        spice.capacitor("b1", "top", coupling[0])
        spice.capacitor("b2", "top", coupling[1])
        return block.package, spice.text()

    def test_the_pairs_leave_capacitors_to_a_stricter_limit(self) -> None:
        """Mirror images whose pairs' tolerance, 0.01 fF plus 1 % of 16.12
        fF, passes 16 and 16.12 fF, are still held to a tenth of their
        units' spread, 0.006 fF a unit for 16 units, which their 0.0075 fF
        a unit apart falls short of; 0.003 fF a unit apart meets it."""
        coupling = self._mirrored_array((16.0, 16.12))
        self.assertEqual(coupling.covered, 0)
        (shortfall,) = coupling.shortfalls
        self.assertAlmostEqual(shortfall.limit, 0.006)
        self.assertAlmostEqual(shortfall.other_value - shortfall.value, 0.0075)
        self.assertEqual(self._mirrored_array((16.0, 16.05)).shortfalls, [])

    def test_mirror_images_of_other_units_are_refused(self) -> None:
        """Members of 16 and 4 units that are each other's mirror image,
        which the circuit's validation refuses, are refused by the
        comparison too, before it compares the groups, as no mirror images
        (the crate's flat mirror): no rule compares two mirror images of
        other sizes, per unit of the smaller or of either. (mirror.py's
        comparison, given their images past the refusal, compared them per
        unit of the smaller.)"""
        with self.assertRaisesRegex(
            symmetry.SymmetryError, "C1 and C2 differ, so are no mirror images"
        ):
            self._mirrored_array((8.0, 2.1), c2_units=4)
        # The report's program refuses them in its pairs' comparison, before
        # the groups': the crate's comparison of the groups alone refuses
        # them too (commit a73041267).
        package, spice = self._mirrored_pair((8.0, 2.1), c2_units=4)
        with self.assertRaisesRegex(
            RuntimeError,
            r"ledare\.circuit\.symmetry\.SymmetryError: .*C1 and C2 differ, so are "
            "no mirror images",
        ):
            group_comparisons.comparison_alone(
                self.pdk, _typed(self.pdk, spice, package), package
            )

    def test_capacitors_in_series_ask_for_no_units(self) -> None:
        """Three capacitors in series share no net that every member is on:
        their coupling has nothing to compare, so the units' spread isn't
        asked for; a group on one top plate asks for it."""
        netlist = Netlist()
        part = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
        for name, (a, b) in (
            ("C1", ("a", "n1")),
            ("C2", ("n1", "n2")),
            ("C3", ("n2", "b")),
        ):
            netlist.add(name, part, a=a, b=b)
        netlist.add_intents(*precise_match(("C1", "C2", "C3")))
        block = netlist.build("chain", [inp("a"), out("b")])
        spice = _Extracted(block)
        for name, nodes in (
            ("C1", ("a", "n1")),
            ("C2", ("n1", "n2")),
            ("C3", ("n2", "b")),
        ):
            spice.passive(name, *nodes)
        asked: list[str] = []

        def units_of(unit: circuit_pb2.Device) -> mirror.PassiveUnit:
            asked.append(unit.name)
            return _spread(0.01, 50e-15)

        (group,) = _grouped(spice.text(), block.package, units=units_of)
        coupling = _rule(group, mirror_rules.COUPLING)
        self.assertEqual((coupling.comparisons, coupling.not_checked), ([], ""))
        self.assertEqual(asked, [])
        array = _array(self.pdk)
        _grouped(_array_netlist(array, (0.1, 0.2)), array.package, units=units_of)
        self.assertEqual(asked, ["unit"])

    def test_resistors_coupling_is_held_to_the_capacitances_tolerance(self) -> None:
        """A resistor's mismatch is of its resistance: its ends' coupling is
        held as a transistor's drain's, without units."""
        netlist = Netlist()
        unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("R1", unit, a="vdd", b="o1", body="vss")
        netlist.add("R2", unit, a="vdd", b="o2", body="vss")
        netlist.add_intents(*precise_match(("R1", "R2")))
        block = netlist.build(
            "loads", [supply("vdd"), out("o1"), out("o2"), ground("vss")]
        )
        spice = _Extracted(block)
        spice.passive("R1", "vdd", "o1", "vss")
        spice.passive("R2", "vdd", "o2", "vss")
        spice.capacitor("o1", "vdd", 1.0)
        spice.capacitor("o2", "vdd", 1.5)
        (group,) = _grouped(spice.text(), block.package)
        coupling = _rule(group, mirror_rules.COUPLING)
        (shortfall,) = coupling.shortfalls
        self.assertAlmostEqual(shortfall.limit, 0.01 + 0.01 * 1.5)
        self.assertEqual(coupling.unit_spread, 0.0)


class _BiasedSpec(
    Spec[NoParameters, NoRequirements], no_activity="a fixture of a mirror at DC"
):
    """A spec that declares a typical DC state, at which `_operating` gives
    the currents: the report records it, by which the test holds the
    target's opt-out of the drops."""

    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        raise NotImplementedError("the tests give the currents (_operating)")


class _ClockedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="it is clocked",
    no_activity="a fixture of a mirror that nothing drives",
):
    """A spec that refuses DC states, so the drops have nothing to read."""


# What the report records of `_BiasedSpec`.
_TYPICAL = "the DC state biased"


class GroupReportTest(unittest.TestCase):
    """The groups in the symmetry test's report and summary, and the
    shortfalls that a target lists as known."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.block = _mirror(self.pdk)
        self.spice = _mirror_netlist(self.block, [10], [100, 100])
        self.operating = _operating({"M1": 10e-6, "M2": 20e-6})

    def test_report_and_summary(self) -> None:
        """A block without pairs compares its groups."""
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, self.spice, self.block.package),
            self.block.package,
            self.operating,
            spec_class=_BiasedSpec,
        )
        judged = _judged(report, {"M2+M1": "the output is far from the pin"})
        self.assertEqual(judged.problems, [])
        report = judged.report
        self.assertFalse(report.symmetric)
        (group,) = report.groups
        (rule,) = group.rules
        self.assertEqual(
            (group.group, group.level, rule.rule),
            ("M1+M2", "moderate", "wiring_drop_match"),
        )
        self.assertEqual((rule.compared, len(rule.shortfalls)), (2, 1))
        self.assertEqual(rule.known, "the output is far from the pin")
        self.assertEqual(rule.worst, rule.shortfalls[0])
        self.assertAlmostEqual(rule.unit_sigma, 5e-3)
        name = self.block.name
        self.assertEqual(
            judged.summary,
            [
                f"{name} has no symmetric or mirrored pairs, so no mirror images to "
                "compare",
                f"Matched groups of {name} on gf180mcuD: 1 of the 1 compared fall "
                "short of their declared electrical intents",
                "  M1+M2 (moderate):",
                "    wiring_drop_match: falls short in 1 of 2 comparisons; the worst, M1 "
                "at 100 uV and M2 at 1000 uV on vss, 900 uV apart (limit 433 uV); at "
                "10 uA per finger, two units at least 5 mV apart at one sigma (95 %); "
                "known: the "
                "output is far from the pin",
            ],
        )

    def test_what_the_summary_says_of_each_rule(self) -> None:
        """A rule met, with what it leaves to the pairs; a rule left to the
        pairs entirely; and one with nothing to compare, the coupling of a
        mirror of two whose diode is left out."""
        bank = _bank(self.pdk)
        operating = _operating({f"M{k}": 1e-5 for k in range(4)})
        spice = _bank_netlist(bank, [10] * 4, [0, 1.0, 1.0, 2.0])
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, spice, bank.package),
            bank.package,
            operating,
            spec_class=None,
        )
        lines = _summary(report)
        self.assertIn(
            f"Matched groups of {bank.name} on gf180mcuD: 0 of the 2 compared fall "
            "short of their declared electrical intents",
            lines,
        )
        # Each group's heading, then its drops and its coupling.
        at = lines.index(f"  {_BANK} (precise):")
        self.assertRegex(
            lines[at + 2],
            r"^    equal_coupling_per_unit: met in 4 comparisons; the nearest its limit, "
            r"M\d's drain .* fF apart \(limit .* fF\); 2 more left to the pairs$",
        )
        at = lines.index("  M1+M2 (precise):")
        pair_drops, pair_coupling = lines[at + 1], lines[at + 2]
        self.assertRegex(
            pair_drops,
            r"^    wiring_drop_match: met in 2 comparisons; the nearest its limit, M1 "
            r"at .* uV and M2 at .* uV on (ibias|vss), .* uV apart \(limit 500 uV\); "
            r"at 10 uA per finger, two units at least 5 mV apart at one sigma \(95 %\)$",
        )
        self.assertEqual(
            pair_coupling,
            "    equal_coupling_per_unit: left to the pairs, which compare the members as "
            "each other's mirror images (2 comparisons)",
        )
        current_mirror = _mirror(self.pdk, level="precise")
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(
                self.pdk,
                _mirror_netlist(current_mirror, [10], [10, 10]),
                current_mirror.package,
            ),
            current_mirror.package,
            _operating({"M1": 10e-6, "M2": 20e-6}),
            spec_class=None,
        )
        self.assertEqual(
            _summary(report)[-1],
            "    equal_coupling_per_unit: nothing to compare, no net that the members "
            "share has two that it compares",
        )

    def test_listed(self) -> None:
        """The comparison passes if the groups fall short of exactly the
        rules listed, by group in any order of its members, each under its
        check: the drops under `drops`, by group, and the other parasitic
        rules under `symmetry`, by group and rule."""
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, self.spice, self.block.package),
            self.block.package,
            self.operating,
            spec_class=_BiasedSpec,
        )

        def problems(
            report: reports_pb2.SymmetryReport,
            drops: dict[str, str] | None = None,
            rules: dict[tuple[str, str], str] | None = None,
            no_drops: str = "",
        ) -> list[str]:
            return _judged(report, drops, rules, no_drops).problems

        self.assertEqual(problems(report, {"M1+M2": ""}), [])
        # The item as known_violations takes it, the group, which an author
        # copies.
        self.assertEqual(
            problems(report),
            [
                "M1+M2 falls short of the same drops, which known_violations "
                "doesn't list for drops on gf180mcuD"
            ],
        )
        self.assertEqual(
            problems(
                report,
                {"M1+M2": "", "M1+M3": ""},
                {
                    ("M1+M2", "equal_coupling_per_unit"): "",
                    ("M1+M2", "wiring_drop_match"): "",
                },
            ),
            [
                "known_violations lists M1+M2: equal_coupling_per_unit for symmetry, which "
                "isn't checked: M1+M2's intents don't ask for it",
                "known_violations lists M1+M2: wiring_drop_match for symmetry, but the "
                "drops are a check of their own: list M1+M2 under drops",
                "known_violations lists M1+M3 for drops, but it is no matched group "
                f"of {self.block.name}",
            ],
        )
        alike = symmetry_program.symmetry_report(
            self.pdk,
            _typed(
                self.pdk,
                _mirror_netlist(self.block, [10], [10, 10]),
                self.block.package,
            ),
            self.block.package,
            self.operating,
            spec_class=_BiasedSpec,
        )

        self.assertEqual(
            problems(alike, {"M1+M2": ""}),
            [
                "known_violations lists M1+M2 for drops, whose drops are within "
                "their limit: remove it from the list"
            ],
        )
        # Members that are off at the operating point aren't checked: the
        # target lists the group, with why, as it would a shortfall.
        off = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, self.spice, self.block.package),
            self.block.package,
            _operating({"M1": 1e-12, "M2": 2e-12}),
            spec_class=_BiasedSpec,
        )

        (problem,) = problems(off)
        self.assertIn(
            "M1+M2 isn't checked for the same drops, which known_violations "
            "doesn't list for drops on gf180mcuD",
            problem,
        )
        self.assertIn("they are off", problem)
        self.assertEqual(problems(off, {"M2+M1": "off at the typical state"}), [])
        self.assertEqual(
            problems(report, {"M1+M2": "", "X1/M4+M3": ""}),
            [
                "known_violations lists X1/M3+M4 for drops, a group of a placed "
                "block, whose own block's symmetry test compares its drops"
            ],
        )
        # The opt-out is refused where the spec declares a DC state, and
        # what the drops measured there is judged too.
        self.assertEqual(
            problems(report, no_drops="it is clocked"),
            [
                "unchecked names drops ('it is clocked'), but the block's spec "
                f"declares {_TYPICAL}, at which the check takes the drops: remove "
                "it from the target's exceptions file, or, where the file's other "
                "targets keep it, narrow its entry's `target` to them",
                "M1+M2 falls short of the same drops, which known_violations "
                "doesn't list for drops on gf180mcuD",
            ],
        )
        # A geometric rule is the matching test's.
        self.assertEqual(
            problems(report, {"M1+M2": ""}, {("M2+M1", "end_dummies"): ""}),
            [
                "known_violations lists M1+M2: end_dummies for symmetry, but end_dummies is "
                "a geometric rule, which the matching test measures: list it under "
                "matching"
            ],
        )

    def test_the_opt_out(self) -> None:
        """Without a DC state, a group's drops have nothing to read: the
        target names the drops in its `unchecked`, by the spec's refusal or
        the want of a spec that the report records, and the test reports
        them unchecked, with why; no group's drops are listed then. Where no
        group asks for the drops, the opt-out names nothing."""

        def report(
            spec_class: type[Spec] | None, block: Block | None = None
        ) -> reports_pb2.SymmetryReport:
            return symmetry_program.symmetry_report(
                self.pdk,
                _typed(self.pdk, self.spice, (block or self.block).package),
                (block or self.block).package,
                spec_class=spec_class,
            )

        clocked = report(_ClockedSpec)
        self.assertEqual(
            _judged(clocked).problems,
            [
                "the block's spec declares no DC state (no_operating_point='it is "
                "clocked'), so the drops of M1+M2 have nothing to read: its target "
                "says so, with why, in its exceptions file: unchecked { check: "
                '"drops" target: "<target>" why: "<why>" }'
            ],
        )
        opted = _judged(clocked, no_drops="a clocked mirror")
        self.assertEqual(opted.problems, [])
        self.assertEqual(opted.report.drops_unchecked, "a clocked mirror")
        self.assertEqual(
            opted.summary[1:],
            [
                f"Matched groups of {self.block.name} on gf180mcuD: none of 1 compared",
                "  M1+M2 (moderate):",
                "    wiring_drop_match: unchecked: a clocked mirror",
            ],
        )
        self.assertEqual(
            _judged(report(_ClockedSpec), {"M1+M2": "x"}, no_drops="y").problems,
            [
                "known_violations lists M1+M2 for drops, but unchecked says that "
                "the drops have nothing to read"
            ],
        )
        (problem,) = _judged(report(None)).problems
        self.assertTrue(
            problem.startswith(
                "the block has no spec, which would declare its DC states, so the "
                "drops of M1+M2 have nothing to read"
            ),
            problem,
        )
        self.assertEqual(_judged(report(None), no_drops="no spec yet").problems, [])
        # A group that asks for no drops leaves the opt-out nothing to name.
        minimal = _mirror(self.pdk, level="minimal")
        self.assertEqual(
            _judged(report(_ClockedSpec, minimal), no_drops="clocked").problems,
            [
                "unchecked names drops ('clocked'), but no matched group of "
                f"{minimal.name} asks for the same drops: remove it from the "
                "target's exceptions file, or, where the file's other targets keep "
                "it, narrow its entry's `target` to them"
            ],
        )
        self.assertEqual(_judged(report(_ClockedSpec, minimal)).problems, [])


class SymmetryProgramTest(unittest.TestCase):
    """How a sweep and a test give the program a calibration in process:
    asked as the comparison asks it, each request in its order, as the
    Python's comparison called its callables."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.bank = _bank(self.pdk)
        # Every member at 10 uA a finger: the bank's drops and M1+M2's ask
        # for the same unit's spread at the same current, twice.
        self.spice = _bank_netlist(self.bank, [10] * 4, [0, 1.0, 1.0, 2.0])
        self.asked: list[float] = []

    def operating(self, sigma: Callable[[int], float]) -> mirror.OperatingPoint:
        """The bank's operating point, its spread `sigma` of the request's
        number, from 0, each request kept."""
        found = _operating({f"M{k}": 1e-5 for k in range(3)} | {"M3": 2e-5})

        def asked(unit: circuit_pb2.Mosfet, amperes: float) -> float:
            self.asked.append(amperes)
            return sigma(len(self.asked) - 1)

        return mirror.OperatingPoint(found.currents, asked, found.voltages)

    def test_no_spread_is_asked_before_the_pairs_pass(self) -> None:
        """M1's drain cut from its net's pin: the pairs' comparison refuses
        it, and no spread, which a sweep simulates, is asked first."""
        spice = "\n".join(
            line
            for line in self.spice.splitlines()
            if line.split()[1:3] != ["o1", "o1.d0"]
        )
        with self.assertRaisesRegex(mirror.MirrorError, "o1"):
            symmetry_program.symmetry_report(
                self.pdk,
                _typed(self.pdk, spice, self.bank.package),
                self.bank.package,
                self.operating(lambda k: 5e-3),
                spec_class=None,
            )
        self.assertEqual(self.asked, [])

    def test_each_request_is_asked_and_its_error_raised_as_itself(self) -> None:
        """The second request of the same spread raises: that error, with
        its cause, as the comparison's call of it raised it."""
        cause = ValueError("the second simulation's own cause")
        refused = RuntimeError("the second simulation failed")
        refused.__cause__ = cause

        def sigma(k: int) -> float:
            if k == 1:
                raise refused
            return 5e-3

        with self.assertRaises(RuntimeError) as raised:
            symmetry_program.symmetry_report(
                self.pdk,
                _typed(self.pdk, self.spice, self.bank.package),
                self.bank.package,
                self.operating(sigma),
                spec_class=None,
            )
        self.assertIs(raised.exception, refused)
        self.assertIs(raised.exception.__cause__, cause)
        self.assertEqual(self.asked, [1e-5, 1e-5])
        # Answered, each occurrence is asked once, in its order.
        self.asked.clear()
        report = symmetry_program.symmetry_report(
            self.pdk,
            _typed(self.pdk, self.spice, self.bank.package),
            self.bank.package,
            self.operating(lambda k: 5e-3),
            spec_class=None,
        )
        self.assertEqual(self.asked, [1e-5, 1e-5])
        self.assertEqual(
            [rule.unit_sigma for group in report.groups for rule in group.rules[:1]],
            [5e-3, 5e-3],
        )

    def test_a_zero_spread_is_asked_as_the_comparison_asks_it(self) -> None:
        """Units whose samples don't spread: each rule's comparison stops
        at its request, which the program asks once for each rule, as the
        Python's comparison called it, and no more."""
        block = _array(self.pdk)
        spice = _array_netlist(block, (0.1, 0.2))
        operating = mirror.OperatingPoint(
            {},
            lambda unit, amperes: 5e-3,
            {"C1": {"a": 1.0, "b": 0.0}, "C2": {"a": 1.0, "b": 0.0}},
        )
        called: list[str] = []

        def unspread(unit: circuit_pb2.Device) -> mirror.PassiveUnit:
            called.append(unit.name)
            return _spread(0.0, 50e-15)

        # The drops' and the coupling's, as mirror.py's comparison called
        # them before it went (16j's symmetry groups' second MR).
        python = 2
        # A run of the program for each request, which stops at it, and the
        # last, which writes the report: no request asked ahead.
        run = symmetry_program._run
        with mock.patch.object(symmetry_program, "_run", wraps=run) as runs:
            report = symmetry_program.symmetry_report(
                self.pdk,
                _typed(self.pdk, spice, block.package),
                block.package,
                operating,
                spec_class=None,
                units=unspread,
            )
        self.assertEqual(runs.call_count, python + 1)
        self.assertEqual(len(called), python)
        self.assertTrue(
            all("don't spread" in rule.not_checked for rule in report.groups[0].rules)
        )

    def test_an_answer_that_isn_t_asked_for_is_refused(self) -> None:
        """The answers that the comparison takes, and no more: one past
        them, or one that answers no request, is refused."""
        operating = self.operating(lambda k: 5e-3)
        readings = symmetry_program._readings(
            _typed(self.pdk, self.spice, self.bank.package),
            self.bank.package,
            operating,
            None,
        )
        _, answers = symmetry_program._asked(
            self.pdk, self.bank.package, readings, operating, None
        )
        self.assertEqual(len(answers.requests), 2)
        stale = symmetry_program.Asked()
        stale.CopyFrom(answers)
        stale.requests.append(answers.requests[-1])
        with self.assertRaisesRegex(
            RuntimeError, "^1 of the calibration's answers weren't asked for$"
        ):
            symmetry_program._run(self.pdk, self.bank.package, readings, stale)
        empty = symmetry_program.Asked()
        empty.CopyFrom(answers)
        empty.requests.add()
        with self.assertRaisesRegex(
            RuntimeError, "^the calibration's answer 2 answers no request$"
        ):
            symmetry_program._run(self.pdk, self.bank.package, readings, empty)

    def test_a_pdk_s_name_is_its_own(self) -> None:
        """Braces in the PDK's name are its own, not the command line's
        template's."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        descriptor.name = "été{PDK}"
        renamed = dataclasses.replace(self.pdk, descriptor=descriptor)
        report = symmetry_program.symmetry_report(
            renamed,
            _typed(self.pdk, self.spice, self.bank.package),
            self.bank.package,
            spec_class=None,
        )
        self.assertEqual(report.pdk, "été{PDK}")


if __name__ == "__main__":
    unittest.main()
