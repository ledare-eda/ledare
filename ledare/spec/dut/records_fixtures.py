# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes parity fixtures holding `dut_records` (Rust) directly to Python's
`extracted.py`, `block.py`, `dut.py`, `stress.py`, `mismatch_estimates.py`, and
`stress_estimates.py`.

    records_fixtures <directory>

writes `extracted.binpb`, `resting.binpb`, `coupling.binpb`, `estimates.binpb`,
and `layout_size.binpb` there, each pairing the exact inputs of the ported test
cases with Python's own results (strings, floats, messages, deterministic bytes,
and error words).
"""

from __future__ import annotations

import sys
from collections.abc import Mapping, Sequence
from dataclasses import replace
from pathlib import Path

from ledare import units
from ledare.circuit import (
    cards_testing,
    circuit_pb2,
    extraction_pb2,
    extraction_testing,
)
from ledare.layout import cell_pb2, extracted, extracted_marks
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import (
    estimate_part_pb2,
    mismatch_estimates,
    stress_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity import quantity_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic.intents import Aggressor, Mirrored, Sensitive, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    clock,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import stress
from ledare.spec import spec_report_pb2
from ledare.spec.dut import block as block_lib
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2, records_fixtures_pb2


def _extracted_schematic(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", resistor, a="a", b="y", body="vss")
    return netlist.build(
        "cell",
        [out("y"), inp("a"), supply("vdd", no_connect=True), ground("vss")],
    )


def _base_extraction(schematic: Block) -> extraction_pb2.Extraction:
    found = extraction_pb2.Extraction(
        gds_sha256="5c1e",
        subcircuit=schematic.name,
        ports=["a", "y", "vss", "vdd"],
        text=extraction_pb2.Extraction.Text(
            pins=["a", "y", "vss", "vdd"],
            widths=[2, 2],
            ends=[".ends"],
            tail=[""],
        ),
    )
    found.own_fill.SetInParent()
    found.cards.add(comment="* extracted")
    found.cards.add(
        name="R0",
        resistor=extraction_pb2.Extraction.Parasitic(nets=["a", "y"], value="1000"),
    )
    found.cards.add(
        name="C0",
        capacitor=extraction_pb2.Extraction.Parasitic(nets=["y", "vss"], value="1f"),
        end_comment=" ; **FLOATING",
    )
    return found


def _base_lvs(cell: str, sha256: str = "5c1e") -> lvs_report_pb2.LvsReport:
    return lvs_report_pb2.LvsReport(
        cell=cell,
        netlists_match=True,
        properties_match=True,
        result="Circuits match uniquely.",
        gds_sha256=sha256,
    )


def _record_extracted_case(
    suite: records_fixtures_pb2.ExtractedSuite,
    name: str,
    schematic: Block,
    extraction: extraction_pb2.Extraction,
    lvs: lvs_report_pb2.LvsReport,
    block_label: str = "//blocks/cell:cell",
    pdk_name: str = "sky130A",
) -> None:
    case = suite.cases.add(
        name=name,
        schematic=schematic.package,
        extraction=extraction,
        lvs=lvs,
        block_label=block_label,
        pdk_name=pdk_name,
    )
    try:
        made = extracted.of_extraction(schematic, extraction, lvs)
    except Exception as error:  # noqa: BLE001 - captured for parity check.
        case.error.kind = type(error).__name__
        case.error.message = str(error)
        if isinstance(error, extracted.UnverifiedError):
            case.error.not_simulated = (
                f"Not simulated: {error}. See {block_label}_{pdk_name}_lvs for "
                "netgen's report."
            )
        return
    case.ok.package.CopyFrom(made.block.package)
    case.ok.package_bytes = made.block.package.SerializeToString(deterministic=True)
    for device, (x_nm, y_nm) in sorted(made.points.items()):
        case.ok.points[device].CopyFrom(
            records_fixtures_pb2.Point2(x_nm=x_nm, y_nm=y_nm)
        )
    for card_name, (width_nm, length_nm) in sorted(made.sizes.items()):
        case.ok.sizes[card_name].CopyFrom(
            records_fixtures_pb2.Size2(width_nm=width_nm, length_nm=length_nm)
        )
    if made.estimated_squares is not None:
        case.ok.has_estimated_squares = True
        case.ok.estimated_count = made.estimated_squares.estimated
        case.ok.estimated_total = made.estimated_squares.total
        case.ok.estimated_ohms = made.estimated_squares.ohms
    case.ok.own_fill_squares = made.own_fill.squares
    case.ok.own_fill_stated = made.own_fill.stated


def _build_extracted_suite() -> records_fixtures_pb2.ExtractedSuite:
    suite = records_fixtures_pb2.ExtractedSuite()
    pdk = pdk_testing.load("sky130A")
    schematic = _extracted_schematic(pdk)
    lvs = _base_lvs(schematic.name)

    _record_extracted_case(
        suite, "ok_basic", schematic, _base_extraction(schematic), lvs
    )

    # Fields: points, passive size, estimated squares (exact and .6g-rounded), own fill.
    for label, ohms in (("fields_52_25", 52.25), ("fields_0_05250001", 0.05250001)):
        ext = _base_extraction(schematic)
        ext.points.add(device="R0", x_nm=-120, y_nm=3400)
        ext.points.add(device="C0", x_nm=5, y_nm=0)
        ext.cards.add(
            name="XR1",
            device=extraction_pb2.Extraction.Device(
                cell="sky130_fd_pr__res_high_po_0p35",
                nets=["a", "y", "vss"],
                size=extraction_pb2.Extraction.Size(width_nm=350, length_nm=10_000),
            ),
        )
        ext.estimated_squares.estimated = 1
        ext.estimated_squares.transistors = 3
        ext.estimated_squares.ohms = ohms
        ext.own_fill.squares = 4
        ext.own_fill.stated_exclusions = 2
        _record_extracted_case(suite, label, schematic, ext, lvs)

    # No element on a card.
    no_elem = _base_extraction(schematic)
    no_elem.cards.add(name="X0")
    _record_extracted_case(suite, "card_no_element", schematic, no_elem, lvs)

    # Extra pin.
    extra_pin = _base_extraction(schematic)
    extra_pin.ports.append("VSUBS")
    _record_extracted_case(suite, "extra_pin", schematic, extra_pin, lvs)

    # Wrong subcircuit name.
    wrong_subckt = _base_extraction(schematic)
    wrong_subckt.subcircuit = "other"
    _record_extracted_case(suite, "wrong_subcircuit", schematic, wrong_subckt, lvs)

    # Failing LVS (netlists_match=False and properties_match=False).
    for field in ("netlists_match", "properties_match"):
        bad_lvs = _base_lvs(schematic.name)
        setattr(bad_lvs, field, False)
        bad_lvs.result = "Netlists do not match."
        _record_extracted_case(
            suite, f"lvs_fail_{field}", schematic, _base_extraction(schematic), bad_lvs
        )

    # Naming problem (with trailing newline and CRLF) and LVS precedence over it.
    unnamed = _base_extraction(schematic)
    unnamed.naming_problem = "two nets are labelled y\r\nand more\n"
    _record_extracted_case(suite, "naming_problem", schematic, unnamed, lvs)
    bad_lvs = _base_lvs(schematic.name)
    bad_lvs.netlists_match = False
    bad_lvs.result = "Netlists do not match."
    _record_extracted_case(
        suite, "lvs_before_naming_problem", schematic, unnamed, bad_lvs
    )

    # LVS of another cell.
    _record_extracted_case(
        suite,
        "lvs_wrong_cell",
        schematic,
        _base_extraction(schematic),
        _base_lvs("other"),
    )

    # LVS of another GDS (hash mismatch and unrecorded hash).
    _record_extracted_case(
        suite,
        "lvs_other_gds",
        schematic,
        _base_extraction(schematic),
        _base_lvs(schematic.name, "9a0b"),
    )
    _record_extracted_case(
        suite,
        "lvs_no_gds_hash",
        schematic,
        _base_extraction(schematic),
        _base_lvs(schematic.name, ""),
    )

    # Extraction without GDS hash.
    no_hash = _base_extraction(schematic)
    no_hash.gds_sha256 = ""
    _record_extracted_case(suite, "extraction_no_gds_hash", schematic, no_hash, lvs)

    return suite


def _resting_schematic(pdk: pdk_lib.Pdk, mosfet: bool) -> Block:
    netlist = Netlist()
    if mosfet:
        core = pdk.device_class("core")
        nmos = core.nmos(w=core.min_width_nm, l=core.min_length_nm)
        netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    else:
        name = pdk.descriptor.resistor_classes[0].name
        resistor = pdk.resistor_class(name).resistor(l=10_000)
        netlist.add("R1", resistor, a="a", b="b", body="b")
    return netlist.build("dut", [inout("a"), ground("b")])


def _resting_extracted(
    schematic: Block, marks: str = "", body: str = ""
) -> extracted.Extracted:
    module = circuit_pb2.Module(
        name="dut_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        cards=cards_testing.cards(body),
    )
    package = circuit_pb2.Package(top="dut_extracted", modules=[module])
    return extracted.Extracted(
        block=Block(package, schematic=schematic),
        extraction=extraction_pb2.Extraction(),
        points={},
        sizes={},
        estimated_squares=extracted_marks.estimated_squares(marks),
        own_fill=extracted_marks.own_fill(marks) or extracted_marks.OwnFill(0, 0),
    )


def _synthetic_stress() -> estimate_part_pb2.EstimatePart:
    return estimate_part_pb2.EstimatePart(
        name="estimated_diffusion_stress",
        phrase="diffusion's stress",
        firmness=estimate_part_pb2.ROUGH,
        basis=estimate_part_pb2.OTHER_PDK_FIGURE,
        source="SKY130's coefficients",
        missing="the PDK's cards leave it out",
        stress=estimate_part_pb2.DiffusionStress(
            classes=[
                estimate_part_pb2.ClassStress(
                    device_class="core",
                    polarity="nmos",
                    kvth0=Quantity(value=9.8e-9, unit="V*m"),
                    ku0=Quantity(value=-2.7e-8, unit="m"),
                    wkvth0=Quantity(value=2e-7, unit="m"),
                    wku0=Quantity(value=0, unit="m"),
                    reference=Quantity(value=4.4e-7, unit="m"),
                )
            ]
        ),
    )


def _finger_line(pdk: pdk_lib.Pdk, polarity: str = "nmos", name: str = "X0") -> str:
    cell = getattr(pdk.device_class("core").descriptor, polarity).cell
    return f"{name} a a b b {cell} w=1e-06 l=2.8e-07 sa=4.4e-07 sb=1e-06\n"


def _record_resting_case(
    suite: records_fixtures_pb2.RestingSuite,
    name: str,
    pdk: pdk_lib.Pdk,
    dut: Block | extracted.Extracted,
    is_extracted: bool,
    stressed: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: frozenset[str] = frozenset(),
    overrides: Mapping[str, float] | None = None,
) -> None:
    overrides_dict = dict(overrides or {})
    of = dut if isinstance(dut, extracted.Extracted) else None
    block_dut = dut.block if isinstance(dut, extracted.Extracted) else dut
    netlist_kind = (
        spec_report_pb2.SpecReport.EXTRACTED
        if is_extracted
        else spec_report_pb2.SpecReport.SCHEMATIC
    )
    report = spec_report_pb2.SpecReport(pdk=pdk.name, netlist=netlist_kind)
    block_lib.record_resting(
        block_dut, pdk, report, stressed, declined, overrides_dict, extracted=of
    )
    block_lib.record_stressed(
        block_dut, pdk, report, stressed, declined, overrides_dict
    )

    case = suite.cases.add(
        name=name,
        pdk=pdk.descriptor,
        dut=block_dut.package,
        netlist=netlist_kind,
        stressed=list(stressed),
        declined=sorted(declined),
        overrides=overrides_dict,
        report=report,
        report_bytes=report.SerializeToString(deterministic=True),
    )
    if block_dut.schematic is not None:
        case.has_schematic = True
        case.schematic.CopyFrom(block_dut.schematic.package)
    if of is not None:
        case.has_extracted = True
        if of.estimated_squares is not None:
            case.has_estimated_squares = True
            case.estimated_count = of.estimated_squares.estimated
            case.estimated_total = of.estimated_squares.total
            case.estimated_ohms = of.estimated_squares.ohms
        case.own_fill_squares = of.own_fill.squares
        case.own_fill_stated = of.own_fill.stated
    try:
        scaled = block_lib.with_stress(
            block_dut, pdk, stressed, declined, overrides_dict
        )
    except ValueError as error:
        case.with_stress_error = str(error)
    else:
        if scaled.stress_scale is not None:
            case.has_stress_scale = True
            case.stress_scale = scaled.stress_scale


def _build_resting_suite() -> records_fixtures_pb2.RestingSuite:
    suite = records_fixtures_pb2.RestingSuite()
    for value in (
        0.0,
        0.000001,
        0.00004,
        0.0009996,
        0.0041234,
        0.0523416,
        0.0525,
        0.05250001,
        0.58,
        0.9996,
        7.24,
        9.99,
        10.0,
        999.6,
        1234.0,
        10000.0,
    ):
        suite.ohms_cases.add(value=value, words=block_lib._ohms(value))  # noqa: SLF001

    for est, tot, val in (
        (2, 6, 0.0523416),
        (1, 1, 0.004),
        (1, 2, 0.0525),
        (3, 4, 1234.0),
    ):
        suite.estimated_squares_cases.add(
            estimated=est,
            total=tot,
            ohms=val,
            words=block_lib.estimated_squares(
                extracted_marks.EstimatedSquares(est, tot, val)
            ),
        )

    # Stress fingers cases on typed cards.
    for case_name, body, cells in (
        (
            "counts_positive_sa_sb",
            "X0 a a b b nfet_03v3 sa=4.4e-07 sb=1e-06\n"
            "X1 a a b b nfet_03v3 sa=0 sb=1e-06\n"
            "X2 a a b b pfet_03v3 sa=4.4e-07 sb=1e-06\n"
            "D0 a b nfet_03v3 sa=1u sb=1u\n"
            "X3 a a b b nfet_03v3 sa=0 sa=0.5u sb=0.5u\n",
            ["nfet_03v3"],
        ),
        (
            "missing_sa",
            "X7 a a b b nfet_03v3 sb=1u\n",
            ["nfet_03v3"],
        ),
        (
            "missing_sb",
            "X8 a a b b nfet_03v3 sa=1u\n",
            ["nfet_03v3"],
        ),
        (
            "bad_number",
            "X9 a a b b nfet_03v3 sa=abc sb=1u\n",
            ["nfet_03v3"],
        ),
    ):
        module = circuit_pb2.Module(
            name="dut_extracted",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            cards=cards_testing.cards(body),
        )
        fc = suite.fingers_cases.add(name=case_name, module=module, cells=cells)
        try:
            fc.count = stress.fingers(module, set(cells))
        except ValueError as error:
            fc.error = str(error)

    # Estimated squares, own fill, and schematic diffusion stress on both PDKs.
    for pdk_name in ("gf180mcuD", "sky130A"):
        pdk = pdk_testing.load(pdk_name)
        mos = _resting_schematic(pdk, True)
        res = _resting_schematic(pdk, False)
        _record_resting_case(
            suite,
            f"{pdk_name}_squares_nonzero",
            pdk,
            _resting_extracted(
                mos,
                "* ledare: estimated squares 2 of 6, at most 0.0523416 ohms a terminal\n",
            ),
            True,
        )
        _record_resting_case(
            suite,
            f"{pdk_name}_squares_zero",
            pdk,
            _resting_extracted(
                mos,
                "* ledare: estimated squares 0 of 6, at most 0 ohms a terminal\n",
            ),
            True,
        )
        _record_resting_case(
            suite, f"{pdk_name}_resistor_extracted", pdk, _resting_extracted(res), True
        )
        _record_resting_case(suite, f"{pdk_name}_schematic_mos", pdk, mos, False)
        _record_resting_case(suite, f"{pdk_name}_schematic_res", pdk, res, False)
        _record_resting_case(
            suite,
            f"{pdk_name}_fill_plural",
            pdk,
            _resting_extracted(
                res, "* ledare: own fill 120 squares, 2 stated exclusions\n"
            ),
            True,
        )
        _record_resting_case(
            suite,
            f"{pdk_name}_fill_singular",
            pdk,
            _resting_extracted(
                res, "* ledare: own fill 1 squares, 1 stated exclusions\n"
            ),
            True,
        )
        _record_resting_case(
            suite,
            f"{pdk_name}_fill_empty",
            pdk,
            _resting_extracted(
                res, "* ledare: own fill 0 squares, 0 stated exclusions\n"
            ),
            True,
        )

    # Stress estimates (synthetic and real gf180mcuD).
    gf = pdk_testing.load("gf180mcuD")
    mos = _resting_schematic(gf, True)
    res = _resting_schematic(gf, False)
    syn = _synthetic_stress()
    real_stressed = tuple(stress_estimates.load(gf))
    two_fingers = _resting_extracted(
        mos, body=_finger_line(gf, "nmos", "X0") + _finger_line(gf, "nmos", "X1")
    )
    pmos_only = _resting_extracted(mos, body=_finger_line(gf, "pmos", "X0"))

    _record_resting_case(suite, "stress_default", gf, two_fingers, True, (syn,))
    _record_resting_case(
        suite,
        "stress_declined",
        gf,
        two_fingers,
        True,
        (syn,),
        declined=frozenset({syn.name}),
    )
    _record_resting_case(
        suite,
        "stress_override_0_5",
        gf,
        two_fingers,
        True,
        (syn,),
        overrides={syn.name: 0.5},
    )
    _record_resting_case(
        suite,
        "stress_override_sci",
        gf,
        two_fingers,
        True,
        (syn,),
        overrides={syn.name: 1e-5},
    )
    _record_resting_case(suite, "stress_schematic_default", gf, mos, False, (syn,))
    _record_resting_case(
        suite,
        "stress_schematic_declined",
        gf,
        mos,
        False,
        (syn,),
        declined=frozenset({syn.name}),
    )
    _record_resting_case(
        suite, "stress_resistor_extracted", gf, _resting_extracted(res), True, (syn,)
    )
    _record_resting_case(suite, "stress_resistor_schematic", gf, res, False, (syn,))
    _record_resting_case(suite, "stress_pmos_default", gf, pmos_only, True, (syn,))
    _record_resting_case(
        suite,
        "stress_pmos_declined",
        gf,
        pmos_only,
        True,
        (syn,),
        declined=frozenset({syn.name}),
    )
    _record_resting_case(
        suite,
        "stress_pmos_override",
        gf,
        pmos_only,
        True,
        (syn,),
        overrides={syn.name: 0.25},
    )
    _record_resting_case(
        suite, "stress_real_gf180", gf, two_fingers, True, real_stressed
    )
    # Multiple stress estimates (sorted in record_stressed; with_stress refuses).
    syn2 = estimate_part_pb2.EstimatePart()
    syn2.CopyFrom(syn)
    syn2.name = "a_second_stress"
    syn2.stress.classes[0].polarity = "pmos"
    _record_resting_case(
        suite,
        "stress_two_estimates",
        gf,
        _resting_extracted(
            mos, body=_finger_line(gf, "nmos", "X0") + _finger_line(gf, "pmos", "X1")
        ),
        True,
        (syn, syn2),
    )

    # Full of_extraction -> resting/stressed with 0.05250001 rounding.
    cell = gf.device_class("core").descriptor.nmos.cell
    found = extraction_pb2.Extraction(
        gds_sha256="5c1e",
        subcircuit=mos.name,
        ports=["a", "b"],
        text=extraction_pb2.Extraction.Text(
            pins=["a", "b"], widths=[2], ends=[".ends"], tail=[""]
        ),
    )
    found.estimated_squares.estimated = 2
    found.estimated_squares.transistors = 6
    found.estimated_squares.ohms = 0.05250001
    found.own_fill.squares = 120
    found.own_fill.stated_exclusions = 2
    found.cards.add(
        name="X0",
        device=extraction_pb2.Extraction.Device(
            cell=cell,
            nets=["a", "a", "b", "b"],
            parameters=[
                extraction_pb2.Extraction.Parameter(name=k, value=v)
                for k, v in (
                    ("w", "1e-06"),
                    ("l", "2.8e-07"),
                    ("sa", "4.4e-07"),
                    ("sb", "1e-06"),
                )
            ],
        ),
    )
    made = extracted.of_extraction(mos, found, _base_lvs(mos.name))
    _record_resting_case(suite, "of_extraction_0_05250001", gf, made, True, (syn,))
    bare = extracted.diagnostic(made.block, "bare", lambda _: circuit_pb2.Cards())
    cleared = replace(
        made,
        block=bare,
        own_fill=extracted_marks.OwnFill(0, 0),
        estimated_squares=None,
    )
    _record_resting_case(suite, "of_extraction_cleared", gf, cleared, True, (syn,))

    return suite


def _extracted_caps(pdk: pdk_lib.Pdk, source: Block, capacitors: str) -> Block:
    spice = (
        "* ledare: extracted from the GDS with sha256 test\n"
        f".subckt {source.name} {' '.join(source.pins)}\n{capacitors}\n.ends\n"
    )
    return extracted.of_extraction(
        source,
        extraction_testing.extraction(spice, pdk, list(source.pins)),
        lvs_report_pb2.LvsReport(
            cell=source.name,
            gds_sha256="test",
            netlists_match=True,
            properties_match=True,
        ),
    ).block


def _build_coupling_suite() -> records_fixtures_pb2.CouplingSuite:
    suite = records_fixtures_pb2.CouplingSuite()
    pdk = pdk_testing.load("gf180mcuD")

    # Single block (coupling_test.py).
    nl_single = Netlist()
    nl_single.add_intents(
        Aggressor("outd.n1"), Aggressor("missing"), Aggressor("ibias")
    )
    single = nl_single.build(
        "single",
        [
            bias("ibias", no_connect=True),
            clock("clk", no_connect=True),
            out("outd.n1", no_connect=True),
            out("missing", no_connect=True),
            ground("vss", no_connect=True),
        ],
    )
    single_dut = _extracted_caps(
        pdk,
        single,
        """
C1 outd.n1 ibias.t0 2f
C2 outd.n1.t2 ibias.n1 0.5f
C3 clk.n0 ibias 3f
C4 ibias.n1 ibias.t0 100f
C5 vss ibias 10p
C6 outd.n1 ibias.n2 0.1f
C7 outd.n1 ibias.n3 0.2f
Xmos outd.n1 ibias vss vss nfet_03v3 w=1u l=1u
""",
    )

    # Pair block (coupling_test.py).
    nl_pair = Netlist()
    unit = pdk.device_class("core").nmos(w=1000, l=500)
    nl_pair.add("M1", unit, d="outp", g="inp", s="vss", b="vss")
    nl_pair.add("M2", unit, d="outn", g="inn", s="vss", b="vss")
    nl_pair.add_intents(
        Symmetric(("M1", "M2")),
        Sensitive("inp"),
        Sensitive("inn"),
        Aggressor("inp"),
        Aggressor("inn"),
        Aggressor("outp"),
    )
    pair = nl_pair.build(
        "pair",
        [
            inp("inp"),
            inp("inn"),
            clock("clk", no_connect=True),
            out("outp"),
            out("outn"),
            ground("vss"),
        ],
    )
    pair_dut = _extracted_caps(
        pdk,
        pair,
        """
C1 clk inp.n0 2f
C2 clk inn.n1 5f
C3 outp.t0 inp 4f
C4 outp.n1 inn 1f
C5 inp inn 99p
""",
    )

    # Partial symmetry (MirroredPair rather than full Symmetric) + hierarchical child.
    nl_child = Netlist()
    nl_child.add("MC", unit, d="d", g="g", s="s", b="s")
    child = nl_child.build("child", [inout("d"), inp("g"), ground("s")])

    nl_partial = Netlist()
    nl_partial.add("M1", unit, d="outp", g="inp", s="vss", b="vss")
    nl_partial.add("M2", unit, d="outn", g="inn", s="vss", b="vss")
    nl_partial.add("XC", child, d="aux", g="outp", s="vss")
    nl_partial.add_intents(
        Mirrored(("M1", "M2")),
        Sensitive("inp"),
        Sensitive("inn"),
        Aggressor("clk"),
        Aggressor("aux"),
    )
    partial_block = nl_partial.build(
        "partial_hier",
        [
            inp("inp"),
            inp("inn"),
            clock("clk", no_connect=True),
            out("outp"),
            out("outn"),
            out("aux"),
            ground("vss"),
        ],
    )
    partial_dut = _extracted_caps(
        pdk,
        partial_block,
        """
C1 clk.n0 inp.t0 0.002p
C2 clk.n1 inn.t1 5.5f
C3 aux inp 1.25e-15
C4 aux.t0 inp.n2 0.75f
C5 aux inn 0.5f
""",
    )

    # Prefix keys at both map levels: victims `bias` / `bias_ref` and
    # aggressors `clk` / `clk_b` / `clkb`, where upb writes the longer key
    # before its prefix (`bias_ref` before `bias`, `clk_b` before `clkb`
    # before `clk`) while buffa's lexicographical BTreeMap writes the prefix
    # first.
    nl_prefix = Netlist()
    prefix_block = nl_prefix.build(
        "prefix_keys",
        [
            bias("bias", no_connect=True),
            bias("bias_ref", no_connect=True),
            clock("clk", no_connect=True),
            clock("clk_b", no_connect=True),
            clock("clkb", no_connect=True),
            ground("vss", no_connect=True),
        ],
    )
    prefix_dut = _extracted_caps(
        pdk,
        prefix_block,
        """
C1 clk.n0 bias.t0 1.25f
C2 clk_b bias 2.5f
C3 clkb.n1 bias.n0 0.75f
C4 clk bias_ref 3.0f
C5 clk_b.t0 bias_ref.n1 4.5f
""",
    )

    # Plain block (no sensitive nets) and bias-only block (no aggressors).
    plain = Netlist().build("plain", [out("out", no_connect=True)])
    bias_only = Netlist().build(
        "bias_only", [bias("ibias", no_connect=True), ground("vss", no_connect=True)]
    )
    bare = Block(_extracted_caps(pdk, single, "").package)

    def add_coupling(name: str, dut: Block, net: str, difference: bool = True) -> None:
        case = suite.cases.add(
            name=name, dut=dut.package, net=net, difference=difference
        )
        if dut.schematic is not None:
            case.has_schematic = True
            case.schematic.CopyFrom(dut.schematic.package)
        try:
            values = dut_lib.coupling(dut, pdk, net, difference=difference)
        except ValueError as error:
            case.error = str(error)
        else:
            for aggr, farads in values.items():
                case.values[aggr] = farads

    add_coupling("single_extracted", single_dut, "ibias")
    add_coupling("single_schematic", single, "ibias")
    add_coupling("single_bad_net", single, "typo")
    add_coupling("single_clock_not_sensitive", single, "clk")
    add_coupling("bare_no_schematic", bare, "ibias")
    add_coupling("pair_inp_diff", pair_dut, "inp", True)
    add_coupling("pair_inn_diff", pair_dut, "inn", True)
    add_coupling("pair_inp_abs", pair_dut, "inp", False)
    add_coupling("pair_inn_abs", pair_dut, "inn", False)
    add_coupling("pair_schematic", pair, "inp", True)
    add_coupling("partial_hier_inp_diff", partial_dut, "inp", True)
    add_coupling("partial_hier_inp_abs", partial_dut, "inp", False)
    add_coupling("prefix_keys_bias", prefix_dut, "bias")
    add_coupling("prefix_keys_bias_ref", prefix_dut, "bias_ref")

    def add_wiring(name: str, dut: Block) -> None:
        wc = suite.wiring_cases.add(name=name, dut=dut.package)
        if dut.schematic is not None:
            wc.has_schematic = True
            wc.schematic.CopyFrom(dut.schematic.package)
        try:
            found = dut_lib.wiring_coupling(dut, pdk)
        except ValueError as error:
            wc.error = str(error)
        else:
            holder = dut_pb2.BlockUnderTest()
            for net_name, into in found.items():
                wc.expected[net_name].CopyFrom(into)
                holder.coupling[net_name].CopyFrom(into)
            wc.block_bytes = holder.SerializeToString(deterministic=True)

    add_wiring("wiring_single_extracted", single_dut)
    add_wiring("wiring_pair_extracted", pair_dut)
    add_wiring("wiring_pair_schematic", pair)
    add_wiring("wiring_partial_hier", partial_dut)
    add_wiring("wiring_prefix_keys_extracted", prefix_dut)
    add_wiring("wiring_prefix_keys_schematic", prefix_block)
    add_wiring("wiring_plain", plain)
    add_wiring("wiring_bias_only", bias_only)
    add_wiring("wiring_bare_fails", bare)

    return suite


def _build_estimates_suite() -> records_fixtures_pb2.EstimatesSuite:
    suite = records_fixtures_pb2.EstimatesSuite()
    gf = pdk_testing.load("gf180mcuD")
    sky = pdk_testing.load("sky130A")

    gf_mismatches = mismatch_estimates.load(gf)
    sky_mismatches = mismatch_estimates.load(sky)
    assert len(gf_mismatches) == 1
    assert sky_mismatches == []
    m_name = gf_mismatches[0].name

    def add_mismatch(
        name: str,
        estimated: Sequence[estimate_part_pb2.EstimatePart],
        declined: frozenset[str],
        overrides: Mapping[str, float],
    ) -> None:
        overrides_dict = dict(overrides)
        chosen_declined, chosen_overrides = block_lib.mismatch_choices(
            estimated, declined, overrides_dict
        )
        mc = suite.mismatches.add(
            name=name,
            estimated=list(estimated),
            declined=sorted(declined),
            overrides=overrides_dict,
            expected_declined=sorted(chosen_declined),
            expected_overrides=chosen_overrides,
        )
        holder = dut_pb2.BlockUnderTest()
        for estimate in sorted(estimated, key=lambda e: e.name):
            rec = dut_lib.chosen_mismatch(estimate, declined, overrides_dict)
            mc.expected.add().CopyFrom(rec)
            holder.mismatches.add().CopyFrom(rec)
            taken = mc.expected_taken.add(
                name=estimate.name, declined=estimate.name in chosen_declined
            )
            if estimate.name in chosen_overrides:
                taken.figure.CopyFrom(
                    quantity_pb2.Quantity(
                        value=float(chosen_overrides[estimate.name]), unit="%*um"
                    )
                )
            holder.taken.add().CopyFrom(taken)
        mc.block_bytes = holder.SerializeToString(deterministic=True)

    add_mismatch("gf180_dealt", gf_mismatches, frozenset(), {})
    add_mismatch("gf180_declined", gf_mismatches, frozenset({m_name}), {})
    add_mismatch("gf180_override", gf_mismatches, frozenset(), {m_name: 2.5})
    add_mismatch(
        "gf180_filters_other_names",
        gf_mismatches,
        frozenset({"estimated_diffusion_stress"}),
        {m_name: 1.75, "estimated_diffusion_stress": 0.5},
    )
    add_mismatch("sky130_none", sky_mismatches, frozenset(), {})

    # Synthetic mismatch covering every Basis enum value and ROUGH firmness.
    all_bases = [
        estimate_part_pb2.SAME_PDK_FIGURE,
        estimate_part_pb2.OTHER_PDK_FIGURE,
        estimate_part_pb2.OTHER_PDK_RULE,
        estimate_part_pb2.OTHER_PDK_MODEL_RANGE,
        estimate_part_pb2.OTHER_PDK_FORMULA,
        estimate_part_pb2.MEASUREMENT,
        estimate_part_pb2.RULE_OF_THUMB,
    ]
    synthetic_mismatches = [
        estimate_part_pb2.EstimatePart(
            name=f"m_{i}",
            phrase=f"phrase {i}",
            firmness=(
                estimate_part_pb2.MEASURED if i % 2 == 0 else estimate_part_pb2.ROUGH
            ),
            basis=basis,
            source=f"source {i}",
            missing=f"missing {i}",
            mismatch=estimate_part_pb2.MismatchEstimate(
                cell=f"cell_{i}",
                parameter="p",
                area=["l", "w"],
                parallel="m",
                coefficient=Quantity(value=1.25 + 0.1 * i, unit="%*um"),
            ),
        )
        for i, basis in enumerate(all_bases)
    ]
    add_mismatch(
        "all_bases_and_firmnesses",
        list(reversed(synthetic_mismatches)),
        frozenset({"m_1"}),
        {"m_2": 4.5},
    )

    # Stress coefficients cases.
    def add_stress_coeffs(
        name: str,
        pdk: pdk_lib.Pdk,
        parts: Sequence[estimate_part_pb2.EstimatePart],
    ) -> None:
        sc = suite.stress_coefficients.add(
            name=name, pdk=pdk.descriptor, parts=list(parts)
        )
        try:
            coeffs = stress_estimates.coefficients(pdk, parts)
        except Exception as error:  # noqa: BLE001 - captured for parity check.
            sc.error = str(error)
        else:
            holder = dut_pb2.BlockUnderTest()
            for cell_name, c in sorted(coeffs.items()):
                entry = dut_pb2.StressCoefficients(
                    cell=cell_name,
                    kvth0=c.kvth0,
                    ku0=c.ku0,
                    wkvth0=c.wkvth0,
                    wku0=c.wku0,
                    reference=c.reference,
                )
                sc.expected.add().CopyFrom(entry)
                holder.cells.add().CopyFrom(entry)
            sc.block_bytes = holder.SerializeToString(deterministic=True)

    add_stress_coeffs("gf180_real", gf, stress_estimates.load(gf))
    add_stress_coeffs("sky130_empty", sky, stress_estimates.load(sky))
    add_stress_coeffs("gf180_synthetic", gf, [_synthetic_stress()])

    bad_class = _synthetic_stress()
    bad_class.stress.classes[0].device_class = "no_such_class"
    add_stress_coeffs("error_unknown_class", gf, [bad_class])

    bad_polarity = _synthetic_stress()
    bad_polarity.stress.classes[0].polarity = "diode"
    add_stress_coeffs("error_bad_polarity", gf, [bad_polarity])

    dup_cell = _synthetic_stress()
    dup_cell.stress.classes.add().CopyFrom(dup_cell.stress.classes[0])
    add_stress_coeffs("error_duplicate_cell", gf, [dup_cell])

    return suite


def _build_layout_size_suite() -> records_fixtures_pb2.LayoutSizeSuite:
    suite = records_fixtures_pb2.LayoutSizeSuite()

    def add_library(name: str, library: cell_pb2.Library) -> None:
        lc = suite.cases.add(name=name, library=library)
        try:
            getter = block_lib.layout_size(block_lib.read_cell(library))
            assert getter is not None
            size = getter()
        except Exception as error:  # noqa: BLE001 - captured for parity check.
            lc.error = str(error)
        else:
            lc.width.CopyFrom(size.width)
            lc.height.CopyFrom(size.height)
            lc.area.CopyFrom(size.area)
            holder = dut_pb2.BlockUnderTest()
            holder.area.CopyFrom(size.area)
            holder.width.CopyFrom(size.width)
            lc.block_bytes = holder.SerializeToString(deterministic=True)

    # 1. Single cell as in block_test.py's _CountingLayout.
    inv = Cell("inv")
    inv.add("m1", Rect(0, 0, 2000, 3000), "y")
    inv.pin("a", "m1", Rect(0, 0, 500, 500))
    inv.pin("y", "m1", Rect(1500, 0, 2000, 500))
    inv.pin("vdd", "m1", Rect(0, 2500, 2000, 3000))
    inv.pin("vss", "m1", Rect(0, 0, 2000, 500))
    inv.freeze()
    add_library("counting_layout", inv.library("sky130A"))

    # 2. Exact nm_to_m boundary (37575 nm width, negative coordinates, pin extending beyond shapes).
    exact = Cell("exact")
    exact.add("m1", Rect(-10_000, -2_500, 20_000, 5_000), "a")
    exact.pin("p", "m1", Rect(25_000, 4_000, 27_575, 11_325))
    exact.freeze()
    add_library("exact_37575_nm", exact.library("sky130A"))

    # 3. Hierarchical cell with placed children at all four rotations and both mirrors.
    leaf = Cell("leaf")
    leaf.add("m1", Rect(-300, -100, 700, 1400), "a")
    leaf.pin("a", "m1", Rect(-300, -100, 100, 200))
    leaf.freeze()

    top = Cell("top")
    top.add("m2", Rect(0, 0, 500, 500), "a")
    for idx, (rot, mir, x, y) in enumerate(
        (
            (0, False, 1000, 2000),
            (90, False, -500, 300),
            (180, True, 4000, -1500),
            (270, True, -2000, -3000),
        )
    ):
        top.place(f"X{idx}", leaf).orient(rotation=rot, mirror=mir).move(x, y)
    top.freeze()
    add_library("hierarchical_transforms", top.library("gf180mcuD"))

    # 4. ExternalGds cell placed in parent.
    ext_lib = cell_pb2.Library(top="parent", pdk="sky130A")
    ext_cell = ext_lib.cells.add(name="ext")
    ext_cell.external_gds.cell = "ext"
    ext_cell.external_gds.pins.add(
        net="p", layer="m1", rect=cell_pb2.Rect(x0=0, y0=0, x1=1000, y1=4000)
    )
    parent = ext_lib.cells.add(name="parent")
    parent.geometry.placements.add(
        name="X1", cell="ext", x=500, y=-100, rotation=90, mirror=True
    )
    add_library("external_gds_placed", ext_lib)

    # 5. Error cases: empty cell, missing top cell, bad rotation, duplicate instance, cycle.
    empty_lib = cell_pb2.Library(top="empty", pdk="sky130A")
    empty_lib.cells.add(name="empty").geometry.SetInParent()
    add_library("error_empty_cell", empty_lib)

    missing_lib = cell_pb2.Library(top="missing", pdk="sky130A")
    add_library("error_missing_cell", missing_lib)

    bad_rot = cell_pb2.Library(top="top", pdk="sky130A")
    c_leaf = bad_rot.cells.add(name="leaf")
    c_leaf.geometry.shapes.add(
        layer="m1", rect=cell_pb2.Rect(x0=0, y0=0, x1=100, y1=100)
    )
    c_top = bad_rot.cells.add(name="top")
    c_top.geometry.placements.add(name="X1", cell="leaf", rotation=45)
    add_library("error_bad_rotation", bad_rot)

    dup = cell_pb2.Library(top="top", pdk="sky130A")
    dup.CopyFrom(bad_rot)
    dup.cells[1].geometry.placements[0].rotation = 0
    dup.cells[1].geometry.placements.add(name="X1", cell="leaf", rotation=0)
    add_library("error_duplicate_instance", dup)

    cyc = cell_pb2.Library(top="a", pdk="sky130A")
    ca = cyc.cells.add(name="a")
    ca.geometry.placements.add(name="XB", cell="b")
    cb = cyc.cells.add(name="b")
    cb.geometry.placements.add(name="XA", cell="a")
    add_library("error_cycle", cyc)

    empty_rect = cell_pb2.Library(top="bad", pdk="sky130A")
    bad_cell = empty_rect.cells.add(name="bad")
    bad_cell.geometry.shapes.add(
        layer="m1", rect=cell_pb2.Rect(x0=100, y0=0, x1=100, y1=200)
    )
    add_library("error_empty_rect", empty_rect)

    return suite


def main(argv: Sequence[str]) -> int:
    (directory,) = argv
    out_dir = Path(directory)
    out_dir.mkdir(parents=True, exist_ok=True)
    outputs = {
        "extracted.binpb": _build_extracted_suite(),
        "resting.binpb": _build_resting_suite(),
        "coupling.binpb": _build_coupling_suite(),
        "estimates.binpb": _build_estimates_suite(),
        "layout_size.binpb": _build_layout_size_suite(),
    }
    for filename, message in outputs.items():
        (out_dir / filename).write_bytes(message.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
