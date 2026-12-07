# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the Python-to-Rust parity fixture suite for `dut_places`
(`places_fixtures.proto`'s `FixtureSuite`).

Builds every case of `ledare/layout/places_test.py` (without running ngspice
simulations), additional edge cases covering every refusal branch in
`ledare/layout/places.py`, and drawn-cell cases for the real blocks frozen in
`//ledare/layout/model:cells_files`, running `places.py` on each and recording
both the inputs and `places.py`'s exact places, units, deterministic wire
protobufs, or raised exception kind/words/problems.
"""

from __future__ import annotations

import argparse
import dataclasses
import functools
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare import units as ledare_units
from ledare.circuit import cards as cards_lib
from ledare.circuit import cards_testing, circuit_pb2
from ledare.layout import (
    cell_pb2,
    extracted_marks,
    placed_rows_testing,
    places,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.fingers import FingerError, fingers
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import figures, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
)
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Place
from ledare.sim.mismatch import Unit
from ledare.spec.dut.places import places_fixtures_pb2
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.toolbox.ngspice import simulation as simulation_lib

PDKS = ("gf180mcuD", "sky130A")
QUAD = "places_quad.stk"
PLAIN = "places_plain.stk"

_TESTDATA = Path(__file__).parent / "testdata"
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_FIXTURE_TAP_DISTANCE_NM = {"sky130A": 15_000}


@functools.cache
def _fixture_pdk(name: str) -> Pdk:
    """As `tap_distance_testing.fixture_pdk`: sky130A at 15 um tap distance,
    other PDKs unchanged."""
    pdk = pdk_testing.load(name)
    distance = _FIXTURE_TAP_DISTANCE_NM.get(name)
    if distance is None:
        return pdk
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    hazard = descriptor.signoff.tap_distance
    figures.required(hazard, "tap_distance", pdk=pdk.name)
    for rule in hazard.limits.rules:
        for step in rule.steps:
            step.distance_nm = distance
    return dataclasses.replace(pdk, descriptor=descriptor)


pair = schematic_script(
    "pair",
    """
    ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
    nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
    nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
    nmos("M0", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 4000, l = 500, fingers = 4)
    intents([symmetric("M1", "M2"), parasitic_symmetry()])
    """,
    module=__name__,
)


@schematic_script
def loaded_pair(p: NoParameters, pdk: Pdk) -> str:
    """`pair` with resistors and a MIM capacitor, as in `places_test.py`."""
    del p
    side = pdk.capacitor_class("mim").descriptor.min_width_nm
    return f"""
        ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
        nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
        nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 4000, l = 500, fingers = 4)
        nmos("M0", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 4000, l = 500, fingers = 4)
        resistor("R1", "poly_high", a = "outn", b = "bias", body = "vss", l = 5000, multiplier = 2)
        resistor("R2", "poly_high", a = "outp", b = "bias", body = "vss", l = 5000, multiplier = 2)
        capacitor("C1", "mim", a = "outn", b = "outp", w = {side}, l = {side})
        intents([symmetric("M1", "M2"), symmetric("R1", "R2")])
    """


def _pair(pdk: Pdk) -> Block:
    return pair(NoParameters(), pdk)


def _drawn_cell(
    block: Block, pdk: Pdk, rows: str, parameters: CaseParameters | None = None
) -> Cell:
    placed = placed_rows_testing.stick_placed(
        block,
        pdk,
        label=f"//ledare/spec/dut/places:{rows.removesuffix('.stk')}",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        path=_TESTDATA / rows,
        name=rows,
        parameters=parameters if parameters is not None else CaseParameters(),
    )
    return placed_rows_testing.cell_of_placed(block, placed)


def _extracted_spice(
    block: Block, cell: Cell, moved: dict[int, tuple[int, int]] | None = None
) -> str:
    mosfets = {d.name: d.mosfet for d in block.module.netlist.devices}
    mosfets |= {d.name: d.mosfet for d in cell.dummies}
    lines = [f"* ledare: extracted from the GDS with sha256 {'0' * 64}"]
    devices = []
    for index, finger in enumerate(fingers(cell, block.package)):
        x, y = (moved or {}).get(index, (finger.channel.x0, finger.channel.y0))
        lines.append(f"* ledare: device X{index} at {x} {y}")
        m = mosfets[finger.device]
        nodes = " ".join(f"{net}.t{index}" for net in (m.d, m.g, m.s, m.b))
        devices.append(f"X{index} {nodes} {m.cell} w=1 l=0.5")
    ports = " ".join(port.name for port in block.module.ports)
    return "\n".join(
        [*lines, f".subckt {block.name} {ports}", *devices, f".ends {block.name}"]
    )


@dataclass(frozen=True)
class _Parsed:
    cards: circuit_pb2.Cards
    points: Mapping[str, tuple[int, int]]


def _parsed(spice: str) -> _Parsed:
    return _Parsed(cards_testing.cards(spice), extracted_marks.device_points(spice))


def _passive_spice(cards: Sequence[str]) -> _Parsed:
    return _parsed("\n".join(cards))


def _sizes(pdk: Pdk, spice: _Parsed) -> dict[str, tuple[int, int]]:
    unit_m = simulation_lib.cards_of(pdk).length_unit_m
    geometry: dict[str, tuple[str, str, int]] = {}
    for resistor in pdk.descriptor.resistor_classes:
        geometry[resistor.cell] = (
            resistor.spice.width.lower(),
            resistor.spice.length.lower(),
            resistor.fixed_width_nm,
        )
    for capacitor in pdk.descriptor.capacitor_classes:
        for cell in (capacitor.cell, capacitor.extracted_cell):
            if cell:
                geometry[cell] = (
                    capacitor.spice.width.lower(),
                    capacitor.spice.length.lower(),
                    0,
                )

    def nm(value: str | None) -> int | None:
        if value is None:
            return None
        found = round(cards_lib.number(value) * unit_m * 1e9)
        return found if found >= 1 else None

    found: dict[str, tuple[int, int]] = {}
    for card in spice.cards.cards:
        if not card.name.upper().startswith("X") or card.device.cell not in geometry:
            continue
        width, length, fixed = geometry[card.device.cell]
        parameters = {p.name.lower(): p.value for p in card.device.parameters}
        width_nm = (fixed or None) if not width else nm(parameters.get(width))
        length_nm = nm(parameters.get(length)) if length else None
        if width_nm is not None and length_nm is not None:
            found[card.name] = (width_nm, length_nm)
    return found


def _cap_card(
    pdk: Pdk, instance: str, top: str, bottom: str, w_um: float, l_um: float
) -> str:
    cap = pdk.capacitor_class("mim").descriptor
    cell = cap.extracted_cell or cap.cell
    suffix = "u" if simulation_lib.cards_of(pdk).length_unit_m == 1 else ""
    return (
        f"{instance} {top} {bottom} {cell} "
        f"{cap.spice.width}={w_um:g}{suffix} {cap.spice.length}={l_um:g}{suffix}"
    )


def _res_card(
    pdk: Pdk,
    instance: str,
    class_name: str,
    a: str,
    b: str,
    body: str,
    l_um: float,
    w_um: float | None = None,
) -> str:
    res = pdk.resistor_class(class_name).descriptor
    suffix = "u" if simulation_lib.cards_of(pdk).length_unit_m == 1 else ""
    params: list[str] = []
    if res.spice.width:
        width = (res.min_width_nm / 1000) if w_um is None else w_um
        params.append(f"{res.spice.width}={width:g}{suffix}")
    params.append(f"{res.spice.length}={l_um:g}{suffix}")
    return f"{instance} {a} {b} {body} {res.cell} {' '.join(params)}"


def _places_bytes(items: Sequence[Place]) -> bytes:
    msg = compile_pb2.Places()
    for p in items:
        msg.places.add(
            device=p.device,
            polarity=p.polarity,
            x=Quantity(value=p.x, unit="nm"),
            y=Quantity(value=p.y, unit="nm"),
            instance=p.instance,
        )
    return msg.SerializeToString(deterministic=True)


def _units_bytes(items: Sequence[Unit]) -> bytes:
    msg = compile_pb2.Units()
    for u in items:
        msg.units.add(
            instance=u.instance,
            device=u.device,
            index=u.index,
            cell=u.cell,
        )
    return msg.SerializeToString(deterministic=True)


def _record_error(outcome: places_fixtures_pb2.Outcome, error: Exception) -> None:
    outcome.error_kind = type(error).__name__
    outcome.error_message = str(error)
    if isinstance(error, (places.PlacesError, FingerError)):
        outcome.error_problems.extend(error.problems)


def _record_places(
    outcome: places_fixtures_pb2.Outcome, items: Sequence[Place]
) -> None:
    for p in items:
        outcome.places.add(
            device=p.device,
            polarity=p.polarity,
            x=p.x,
            y=p.y,
            instance=p.instance,
        )
    outcome.places_proto = _places_bytes(items)
    outcome.has_places_proto = True


def _record_units(outcome: places_fixtures_pb2.Outcome, items: Sequence[Unit]) -> None:
    for u in items:
        outcome.units.add(
            instance=u.instance,
            device=u.device,
            index=u.index,
            cell=u.cell,
        )
    outcome.has_units = True
    outcome.units_proto = _units_bytes(items)
    outcome.has_units_proto = True


def _add_drawn_case(
    suite: places_fixtures_pb2.FixtureSuite,
    name: str,
    library_bytes: bytes,
    package: circuit_pb2.Package,
) -> None:
    case = suite.drawn.add(name=name, library=library_bytes)
    case.package.CopyFrom(package)
    try:
        cell = from_library(cell_pb2.Library.FromString(library_bytes))
        found = places.drawn(cell, package)
    except Exception as error:  # noqa: BLE001 - captured verbatim for Rust parity.
        _record_error(case.expected, error)
    else:
        _record_places(case.expected, found)


def _add_extracted_case(
    suite: places_fixtures_pb2.FixtureSuite,
    name: str,
    library_bytes: bytes,
    package: circuit_pb2.Package,
    cards: circuit_pb2.Cards,
    points: Mapping[str, tuple[int, int]],
) -> None:
    case = suite.extracted.add(name=name, library=library_bytes)
    case.package.CopyFrom(package)
    case.cards.CopyFrom(cards)
    for device, (x, y) in sorted(points.items()):
        case.points.add(device=device, x_nm=x, y_nm=y)
    try:
        cell = from_library(cell_pb2.Library.FromString(library_bytes))
        found = places.extracted(cards, cell, package, points)
    except Exception as error:  # noqa: BLE001 - captured verbatim for Rust parity.
        _record_error(case.expected, error)
    else:
        _record_places(case.expected, found)


def _add_units_case(
    suite: places_fixtures_pb2.FixtureSuite,
    name: str,
    cards: circuit_pb2.Cards,
    package: circuit_pb2.Package,
    pdk: Pdk,
    found_places: Sequence[Place],
    estimated: Sequence[str] = (),
    sizes: Mapping[str, tuple[int, int]] | None = None,
) -> None:
    case = suite.units.add(name=name)
    case.cards.CopyFrom(cards)
    case.package.CopyFrom(package)
    case.pdk.CopyFrom(pdk.descriptor)
    case.facts.CopyFrom(pdk_lib.simulator_facts_of(pdk))
    for p in found_places:
        case.places.add(
            device=p.device,
            polarity=p.polarity,
            x=p.x,
            y=p.y,
            instance=p.instance,
        )
    case.estimated.extend(estimated)
    if sizes is not None:
        case.has_sizes = True
        for device, (w, length) in sorted(sizes.items()):
            case.sizes.add(device=device, width_nm=w, length_nm=length)
    try:
        found = places.units(cards, package, pdk, found_places, estimated, sizes)
    except Exception as error:  # noqa: BLE001 - captured verbatim for Rust parity.
        _record_error(case.expected, error)
    else:
        _record_units(case.expected, found)


def _add_attach_case(
    suite: places_fixtures_pb2.FixtureSuite,
    name: str,
    dut: Block,
    library_bytes: bytes,
    package: circuit_pb2.Package,
    pdk: Pdk,
    estimated: Sequence[str] = (),
    points: Mapping[str, tuple[int, int]] | None = None,
    sizes: Mapping[str, tuple[int, int]] | None = None,
) -> None:
    case = suite.attach.add(name=name, library=library_bytes)
    case.dut.CopyFrom(dut.module)
    case.package.CopyFrom(package)
    case.pdk.CopyFrom(pdk.descriptor)
    case.facts.CopyFrom(pdk_lib.simulator_facts_of(pdk))
    case.estimated.extend(estimated)
    if points is not None:
        case.has_points = True
        for device, (x, y) in sorted(points.items()):
            case.points.add(device=device, x_nm=x, y_nm=y)
    if sizes is not None:
        case.has_sizes = True
        for device, (w, length) in sorted(sizes.items()):
            case.sizes.add(device=device, width_nm=w, length_nm=length)

    def cell_fn() -> Cell:
        return from_library(cell_pb2.Library.FromString(library_bytes))

    attached = places.attach(dut, cell_fn, package, pdk, estimated, points, sizes)
    try:
        # Call places() then units() (and verify fixture_proto wire encoding).
        assert attached.places is not None
        found_places = attached.places()
        found_units = attached.units() if attached.units is not None else None
        fixture = fixture_proto(attached)
    except Exception as error:  # noqa: BLE001 - captured verbatim for Rust parity.
        _record_error(case.expected, error)
    else:
        _record_places(case.expected, found_places)
        (annotated,) = [a for a in fixture.annotated if a.module == dut.name]
        case.expected.places_proto = annotated.places.SerializeToString(
            deterministic=True
        )
        case.expected.has_places_proto = True
        if found_units is not None:
            _record_units(case.expected, found_units)
            case.expected.units_proto = annotated.units.SerializeToString(
                deterministic=True
            )
            case.expected.has_units_proto = True


def _add_finger_shapes(
    cell: Cell,
    x: int,
    y: int,
    w: int,
    length: int,
    d: str,
    g: str,
    s: str,
    pmos: bool,
) -> None:
    cell.add("diff", Rect(x - 500, y, x, y + w), net=d)
    cell.add("diff", Rect(x, y, x + length, y + w))
    cell.add("diff", Rect(x + length, y, x + length + 500, y + w), net=s)
    cell.add("poly", Rect(x, y - 300, x + length, y + w + 300), net=g)
    cell.add(
        "pplus" if pmos else "nplus",
        Rect(x - 700, y - 500, x + length + 700, y + w + 500),
    )
    if pmos:
        cell.add("nwell", Rect(x - 1000, y - 800, x + length + 1000, y + w + 800))


def _build_places_test_cases(suite: places_fixtures_pb2.FixtureSuite) -> None:
    """Every case of `ledare/layout/places_test.py`."""
    gf = pdk_testing.load("gf180mcuD")
    sky = pdk_testing.load("sky130A")
    sky_quad_pdk = _fixture_pdk("sky130A")

    # 1. DrawnTest: plain and quad on both PDKs.
    for name in PDKS:
        for picture, items in (("plain", PLAIN), ("quad", QUAD)):
            pdk = _fixture_pdk(name) if picture == "quad" else pdk_testing.load(name)
            block = _pair(pdk)
            cell = _drawn_cell(block, pdk, items)
            lib_bytes = cell.library(pdk.name).SerializeToString(deterministic=True)
            _add_drawn_case(suite, f"drawn_{picture}_{name}", lib_bytes, block.package)

    # 2. ExtractedTest on gf180mcuD QUAD.
    quad_block = _pair(gf)
    quad_cell = _drawn_cell(quad_block, gf, QUAD)
    quad_lib = quad_cell.library(gf.name).SerializeToString(deterministic=True)
    quad_fingers = fingers(quad_cell, quad_block.package)
    quad_spice_text = _extracted_spice(quad_block, quad_cell)
    quad_parsed = _parsed(quad_spice_text)

    _add_extracted_case(
        suite,
        "extracted_quad_gf180mcuD",
        quad_lib,
        quad_block.package,
        quad_parsed.cards,
        quad_parsed.points,
    )
    quad_places = places.extracted(
        quad_parsed.cards, quad_cell, quad_block.package, quad_parsed.points
    )
    _add_units_case(
        suite,
        "units_quad_gf180mcuD",
        quad_parsed.cards,
        quad_block.package,
        gf,
        quad_places,
        sizes=_sizes(gf, quad_parsed),
    )
    # Reversed card order yields the same units.
    lines = quad_spice_text.splitlines()
    dev_lines = [line for line in lines if line.startswith("X")]
    other_lines = [line for line in lines if not line.startswith("X")]
    shuffled = _parsed(
        "\n".join([*other_lines[:-1], *dev_lines[::-1], other_lines[-1]])
    )
    shuffled_places = places.extracted(
        shuffled.cards, quad_cell, quad_block.package, shuffled.points
    )
    _add_units_case(
        suite,
        "units_quad_gf180mcuD_reversed",
        shuffled.cards,
        quad_block.package,
        gf,
        shuffled_places,
        sizes=_sizes(gf, shuffled),
    )

    # Resistors + capacitor on sky130A (`loaded_pair`).
    sky_loaded = loaded_pair(NoParameters(), sky_quad_pdk)
    sky_pair_block = _pair(sky_quad_pdk)
    sky_quad_cell = _drawn_cell(sky_pair_block, sky_quad_pdk, QUAD)
    sky_spice_lines = _extracted_spice(sky_pair_block, sky_quad_cell).splitlines()
    sky_parsed = _parsed("\n".join(sky_spice_lines))
    sky_fingers_places = places.extracted(
        sky_parsed.cards, sky_quad_cell, sky_pair_block.package, sky_parsed.points
    )
    sky_resistor = "sky130_fd_pr__res_high_po_0p35 l=5"
    sky_passives = [
        f"X20 outn.t1 bias.t1 vss.t9 {sky_resistor}",
        f"X21 bias.t2 outp.t2 vss.t9 {sky_resistor}",
        f"X22 outn.t3 bias.t3 vss.t9 {sky_resistor}",
        f"X23 outp.t4 bias.t4 vss.t9 {sky_resistor}",
        "X24 outn.t5 outp.t5 sky130_fd_pr__cap_mim_m3_1 l=2 w=2",
    ]
    sky_loaded_parsed = _parsed(
        "\n".join([*sky_spice_lines[:-1], *sky_passives, sky_spice_lines[-1]])
    )
    _add_units_case(
        suite,
        "units_loaded_pair_sky130A",
        sky_loaded_parsed.cards,
        sky_loaded.package,
        sky_quad_pdk,
        sky_fingers_places,
        sizes=_sizes(sky_quad_pdk, sky_loaded_parsed),
    )
    sky_missing_r2 = _parsed(
        "\n".join(
            [
                *sky_spice_lines[:-1],
                *sky_passives[:3],
                sky_passives[4],
                sky_spice_lines[-1],
            ]
        )
    )
    _add_units_case(
        suite,
        "units_loaded_pair_sky130A_missing_r2",
        sky_missing_r2.cards,
        sky_loaded.package,
        sky_quad_pdk,
        sky_fingers_places,
        sizes=_sizes(sky_quad_pdk, sky_missing_r2),
    )

    # Resistors + capacitor on gf180mcuD (`loaded_pair`, estimated and plain).
    gf_loaded = loaded_pair(NoParameters(), gf)
    gf_spice_lines = quad_spice_text.splitlines()
    gf_resistor = "ppolyf_u_1k r_width=1u r_length=5u"
    gf_passives = [
        f"X20 outn.t1 bias.t1 vss.t9 {gf_resistor}",
        f"X21 bias.t2 outp.t2 vss.t9 {gf_resistor}",
        f"X22 outn.t3 bias.t3 vss.t9 {gf_resistor}",
        f"X23 outp.t4 bias.t4 vss.t9 {gf_resistor}",
        "X24 outn.t5 outp.t5 cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
    ]
    gf_loaded_parsed = _parsed(
        "\n".join([*gf_spice_lines[:-1], *gf_passives, gf_spice_lines[-1]])
    )
    _add_units_case(
        suite,
        "units_loaded_pair_gf180mcuD_estimated",
        gf_loaded_parsed.cards,
        gf_loaded.package,
        gf,
        quad_places,
        estimated=["ppolyf_u_1k"],
        sizes=_sizes(gf, gf_loaded_parsed),
    )
    _add_units_case(
        suite,
        "units_loaded_pair_gf180mcuD_plain",
        gf_loaded_parsed.cards,
        gf_loaded.package,
        gf,
        quad_places,
        sizes=_sizes(gf, gf_loaded_parsed),
    )

    # ExtractedTest refusals.
    no_chan = _parsed(_extracted_spice(quad_block, quad_cell, {3: (10**6, 10**6)}))
    _add_extracted_case(
        suite,
        "extracted_device_in_no_channel",
        quad_lib,
        quad_block.package,
        no_chan.cards,
        no_chan.points,
    )
    first_ch = quad_fingers[0].channel
    two_in_one = _parsed(
        _extracted_spice(quad_block, quad_cell, {1: (first_ch.x0 + 5, first_ch.y0 + 5)})
    )
    _add_extracted_case(
        suite,
        "extracted_two_devices_in_one_channel",
        quad_lib,
        quad_block.package,
        two_in_one.cards,
        two_in_one.points,
    )
    m1_idx = next(i for i, f in enumerate(quad_fingers) if f.device == "M1")
    m2_idx = next(i for i, f in enumerate(quad_fingers) if f.device == "M2")
    other_nets = _parsed(
        _extracted_spice(
            quad_block,
            quad_cell,
            {
                m1_idx: (
                    quad_fingers[m2_idx].channel.x0,
                    quad_fingers[m2_idx].channel.y0,
                ),
                m2_idx: (
                    quad_fingers[m1_idx].channel.x0,
                    quad_fingers[m1_idx].channel.y0,
                ),
            },
        )
    )
    _add_extracted_case(
        suite,
        "extracted_other_nets_than_channel",
        quad_lib,
        quad_block.package,
        other_nets.cards,
        other_nets.points,
    )
    no_point = _parsed(
        "\n".join(
            line
            for line in quad_spice_text.splitlines()
            if not line.startswith("* ledare: device X2 ")
        )
    )
    _add_extracted_case(
        suite,
        "extracted_device_without_point",
        quad_lib,
        quad_block.package,
        no_point.cards,
        no_point.points,
    )

    # 3. DummiesTest (gf180mcuD PLAIN with dummies=1).
    dummy_cell = _drawn_cell(quad_block, gf, PLAIN, CaseParameters(dummies=1))
    dummy_lib = dummy_cell.library(gf.name).SerializeToString(deterministic=True)
    dummy_fingers = fingers(dummy_cell, quad_block.package)
    _add_drawn_case(suite, "drawn_dummies_gf180mcuD", dummy_lib, quad_block.package)
    dummy_parsed = _parsed(_extracted_spice(quad_block, dummy_cell))
    _add_extracted_case(
        suite,
        "extracted_dummies_gf180mcuD",
        dummy_lib,
        quad_block.package,
        dummy_parsed.cards,
        dummy_parsed.points,
    )
    d_idx = next(i for i, f in enumerate(dummy_fingers) if f.dummy)
    dm1_idx = next(i for i, f in enumerate(dummy_fingers) if f.device == "M1")
    swapped_dummy = _parsed(
        _extracted_spice(
            quad_block,
            dummy_cell,
            {
                d_idx: (
                    dummy_fingers[dm1_idx].channel.x0,
                    dummy_fingers[dm1_idx].channel.y0,
                ),
                dm1_idx: (
                    dummy_fingers[d_idx].channel.x0,
                    dummy_fingers[d_idx].channel.y0,
                ),
            },
        )
    )
    _add_extracted_case(
        suite,
        "extracted_device_in_dummys_channel",
        dummy_lib,
        quad_block.package,
        swapped_dummy.cards,
        swapped_dummy.points,
    )
    missing_dummy_points = {
        k: v for k, v in dummy_parsed.points.items() if k != f"X{d_idx}"
    }
    _add_extracted_case(
        suite,
        "extracted_dummy_without_point",
        dummy_lib,
        quad_block.package,
        dummy_parsed.cards,
        missing_dummy_points,
    )

    # 4. AttachTest (pre-layout and extracted).
    plain_cell = _drawn_cell(quad_block, gf, PLAIN)
    plain_lib = plain_cell.library(gf.name).SerializeToString(deterministic=True)
    _add_attach_case(
        suite,
        "attach_drawn_ok",
        quad_block,
        plain_lib,
        quad_block.package,
        gf,
    )
    other_cell = Cell("other")
    other_cell.freeze()
    other_cell_lib = other_cell.library(gf.name).SerializeToString(deterministic=True)
    _add_attach_case(
        suite,
        "attach_cell_of_another_module",
        quad_block,
        other_cell_lib,
        quad_block.package,
        gf,
    )
    other_net = Netlist()
    other_net.add(
        "M1",
        gf.device_class("core").nmos(w=4000, l=500),
        d="d",
        g="g",
        s="vss",
        b="vss",
    )
    other_block = other_net.build("other", [inp("g"), out("d"), ground("vss")])
    _add_attach_case(
        suite,
        "attach_block_whose_cell_it_isnt",
        other_block,
        plain_lib,
        quad_block.package,
        gf,
    )
    _add_attach_case(
        suite,
        "attach_wrong_block_and_wrong_cell",
        other_block,
        other_cell_lib,
        quad_block.package,
        gf,
    )
    ext_name = f"{quad_block.name}_extracted"
    ext_mod = circuit_pb2.Module(
        name=ext_name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=quad_block.module.ports,
        cards=quad_parsed.cards,
    )
    ext_block = Block(
        circuit_pb2.Package(top=ext_name, modules=[ext_mod]),
        schematic=quad_block,
    )
    _add_attach_case(
        suite,
        "attach_extracted_ok",
        ext_block,
        quad_lib,
        quad_block.package,
        gf,
        points=quad_parsed.points,
        sizes=_sizes(gf, quad_parsed),
    )
    _add_attach_case(
        suite,
        "attach_extracted_without_points",
        ext_block,
        quad_lib,
        quad_block.package,
        gf,
        points=None,
    )
    _add_attach_case(
        suite,
        "attach_extracted_without_points_and_wrong_cell",
        ext_block,
        other_cell_lib,
        quad_block.package,
        gf,
        points=None,
    )
    _add_attach_case(
        suite,
        "attach_extracted_wrong_cell",
        ext_block,
        other_cell_lib,
        quad_block.package,
        gf,
        points=quad_parsed.points,
    )

    # 5. ParallelPassivesUnitsTest (all cases on both PDKs).
    for pdk, side in ((gf, 5), (sky, 2)):
        cap = pdk.capacitor_class("mim").capacitor(
            w=ledare_units.um(side), l=ledare_units.um(side)
        )
        netlist = Netlist()
        netlist.add("C2", cap, a="top", b="bot")
        netlist.add("C1", cap, a="top", b="bot")
        block = netlist.build("caps", [inout("top"), inout("bot")])
        spice = _passive_spice(
            [
                _cap_card(pdk, "X10", "top.t1", "bot.t1", side, side),
                _cap_card(pdk, "X11", "top.t2", "bot.t2", side, side),
            ]
        )
        _add_units_case(
            suite,
            f"units_two_caps_same_size_pooled_{pdk.name}",
            spice.cards,
            block.package,
            pdk,
            (),
            sizes=_sizes(pdk, spice),
        )

    for pdk, small, big in ((gf, 5, 8), (sky, 2, 4)):
        mim = pdk.capacitor_class("mim")
        netlist = Netlist()
        netlist.add(
            "C1",
            mim.capacitor(w=ledare_units.um(small), l=ledare_units.um(small)),
            a="top",
            b="bot",
        )
        netlist.add(
            "C2",
            mim.capacitor(w=ledare_units.um(small), l=ledare_units.um(big)),
            a="top",
            b="bot",
        )
        netlist.add(
            "C3",
            mim.capacitor(w=ledare_units.um(big), l=ledare_units.um(small)),
            a="top",
            b="bot",
        )
        block = netlist.build("caps", [inout("top"), inout("bot")])
        spice = _passive_spice(
            [
                _cap_card(pdk, "X0", "top.t0", "bot.t0", big, small),
                _cap_card(pdk, "X1", "top.t1", "bot.t1", small, big),
                _cap_card(pdk, "X2", "top.t2", "bot.t2", small, small),
            ]
        )
        _add_units_case(
            suite,
            f"units_two_caps_two_sizes_separate_{pdk.name}",
            spice.cards,
            block.package,
            pdk,
            (),
            sizes=_sizes(pdk, spice),
        )

    for pdk, side in ((gf, 5), (sky, 2)):
        cap = pdk.capacitor_class("mim").capacitor(
            w=ledare_units.um(side), l=ledare_units.um(side)
        )
        netlist = Netlist()
        netlist.add("C1", cap, a="x", b="y")
        netlist.add("C2", cap, a="y", b="x")
        block = netlist.build("back_to_back", [inout("x"), inout("y")])
        spice = _passive_spice(
            [
                _cap_card(pdk, "X0", "y.t0", "x.t0", side, side),
                _cap_card(pdk, "X1", "x.t1", "y.t1", side, side),
            ]
        )
        _add_units_case(
            suite,
            f"units_two_caps_back_to_back_{pdk.name}",
            spice.cards,
            block.package,
            pdk,
            (),
            sizes=_sizes(pdk, spice),
        )

    for pdk, cls_name, width_um in ((gf, "poly_p", 1.0), (sky, "poly_high", None)):
        cls = pdk.resistor_class(cls_name)
        r5 = cls.resistor(
            l=ledare_units.um(5),
            w=None if width_um is None else ledare_units.um(width_um),
        )
        r8 = cls.resistor(
            l=ledare_units.um(8),
            w=None if width_um is None else ledare_units.um(width_um),
        )
        netlist = Netlist()
        netlist.add("R2", r5, a="b", b="a", body="vss")
        netlist.add("R1", r5, a="a", b="b", body="vss")
        netlist.add("R3", r8, a="a", b="b", body="vss")
        block = netlist.build("res", [inout("a"), inout("b"), ground("vss")])
        spice = _passive_spice(
            [
                _res_card(pdk, "X0", cls_name, "b.t0", "a.t0", "vss.t0", 8, width_um),
                _res_card(pdk, "X1", cls_name, "b.t1", "a.t1", "vss.t1", 5, width_um),
                _res_card(pdk, "X2", cls_name, "a.t2", "b.t2", "vss.t2", 5, width_um),
            ]
        )
        _add_units_case(
            suite,
            f"units_two_res_same_size_pooled_{pdk.name}",
            spice.cards,
            block.package,
            pdk,
            (),
            sizes=_sizes(pdk, spice),
        )

    # Different body nets & different cells.
    r_gf = gf.resistor_class("poly_p").resistor(
        w=ledare_units.um(1), l=ledare_units.um(5)
    )
    bodies_net = Netlist()
    bodies_net.add("R1", r_gf, a="a", b="b", body="vss")
    bodies_net.add("R2", r_gf, a="a", b="b", body="vdd")
    bodies_block = bodies_net.build(
        "bodies", [inout("a"), inout("b"), ground("vss"), inout("vdd")]
    )
    bodies_spice = _passive_spice(
        [
            _res_card(gf, "X0", "poly_p", "b.t0", "a.t0", "vdd.t0", 5, 1.0),
            _res_card(gf, "X1", "poly_p", "a.t1", "b.t1", "vss.t1", 5, 1.0),
        ]
    )
    _add_units_case(
        suite,
        "units_two_res_different_body_gf180mcuD",
        bodies_spice.cards,
        bodies_block.package,
        gf,
        (),
        sizes=_sizes(gf, bodies_spice),
    )

    cells_net = Netlist()
    cells_net.add("R1", r_gf, a="a", b="b", body="vss")
    cells_net.add(
        "R2",
        gf.resistor_class("poly_high").resistor(
            w=ledare_units.um(1), l=ledare_units.um(5)
        ),
        a="a",
        b="b",
        body="vss",
    )
    cells_block = cells_net.build("cells", [inout("a"), inout("b"), ground("vss")])
    cells_spice = _passive_spice(
        [
            _res_card(gf, "X0", "poly_high", "b.t0", "a.t0", "vss.t0", 5, 1.0),
            _res_card(gf, "X1", "poly_p", "a.t1", "b.t1", "vss.t1", 5, 1.0),
        ]
    )
    _add_units_case(
        suite,
        "units_two_res_different_cells_gf180mcuD",
        cells_spice.cards,
        cells_block.package,
        gf,
        (),
        estimated=["ppolyf_u_1k"],
        sizes=_sizes(gf, cells_spice),
    )

    # Tied-end dummy capacitors and resistors.
    mim_gf = gf.capacitor_class("mim")
    cap_dum_net = Netlist()
    cap_dum_net.add(
        "CD2",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
        a="vss",
        b="vss",
    )
    cap_dum_net.add(
        "CD1",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
        a="vss",
        b="vss",
    )
    cap_dum_net.add(
        "CD3",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(8)),
        a="vss",
        b="vss",
    )
    cap_dum_block = cap_dum_net.build("cap_dummies", [ground("vss")])
    cap_dum_spice = _passive_spice(
        [
            _cap_card(gf, "X0", "vss.t0", "vss.t1", 5, 8),
            _cap_card(gf, "X1", "vss.t2", "vss.t3", 5, 5),
            _cap_card(gf, "X2", "vss.t4", "vss.t5", 5, 5),
        ]
    )
    _add_units_case(
        suite,
        "units_tied_end_dummy_caps_gf180mcuD",
        cap_dum_spice.cards,
        cap_dum_block.package,
        gf,
        (),
        sizes=_sizes(gf, cap_dum_spice),
    )

    for pdk, cls_name, width_um in ((gf, "poly_p", 1.0), (sky, "poly_high", None)):
        r = pdk.resistor_class(cls_name).resistor(
            l=ledare_units.um(5),
            w=None if width_um is None else ledare_units.um(width_um),
        )
        rnet = Netlist()
        rnet.add("RD2", r, a="vss", b="vss", body="vss")
        rnet.add("RD1", r, a="vss", b="vss", body="vss")
        rblock = rnet.build("res_dummies", [ground("vss")])
        rspice = _passive_spice(
            [
                _res_card(
                    pdk, "X0", cls_name, "vss.t0", "vss.t1", "vss.t2", 5, width_um
                ),
                _res_card(
                    pdk, "X1", cls_name, "vss.t3", "vss.t4", "vss.t5", 5, width_um
                ),
            ]
        )
        _add_units_case(
            suite,
            f"units_tied_end_dummy_res_{pdk.name}",
            rspice.cards,
            rblock.package,
            pdk,
            (),
            sizes=_sizes(pdk, rspice),
        )

    # Child capacitor with joined ports pooled as tied-end.
    cap5_gf = mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(5))
    leaf_net = Netlist()
    leaf_net.add("C", cap5_gf, a="p", b="q")
    leaf_block = leaf_net.build("leaf", [inout("p"), inout("q")])
    joined_net = Netlist()
    joined_net.add("A1", leaf_block, p="vss", q="vss")
    joined_net.add("CD", cap5_gf, a="vss", b="vss")
    joined_block = joined_net.build("joined", [ground("vss")])
    joined_spice = _passive_spice(
        [
            _cap_card(gf, "X0", "vss.t0", "vss.t1", 5, 5),
            _cap_card(gf, "X1", "vss.t2", "vss.t3", 5, 5),
        ]
    )
    _add_units_case(
        suite,
        "units_child_cap_joined_ports_gf180mcuD",
        joined_spice.cards,
        joined_block.package,
        gf,
        (),
        sizes=_sizes(gf, joined_spice),
    )

    # Exact whole-nm sizes, 1 nm off, non-positive sizes, missing sizes, 5 nm resistor drift.
    for pdk in (gf, sky):
        cap_cls = pdk.capacitor_class("mim")
        spec = cap_cls.descriptor
        cell_name = spec.extracted_cell or spec.cell
        card = f"X0 top.t0 bot.t0 {cell_name}"
        exact_net = Netlist()
        exact_net.add(
            "C1",
            cap_cls.capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
            a="top",
            b="bot",
        )
        exact_block = exact_net.build("exact", [inout("top"), inout("bot")])
        exact_spice = _passive_spice([card])
        _add_units_case(
            suite,
            f"units_exact_nm_ok_{pdk.name}",
            exact_spice.cards,
            exact_block.package,
            pdk,
            (),
            sizes={"X0": (5000, 5000)},
        )
        _add_units_case(
            suite,
            f"units_exact_nm_off_by_1nm_{pdk.name}",
            exact_spice.cards,
            exact_block.package,
            pdk,
            (),
            sizes={"X0": (5000, 5001)},
        )
        for tag, refused in (
            ("0_0", (0, 0)),
            ("5000_0", (5000, 0)),
            ("neg5000_5000", (-5000, 5000)),
        ):
            _add_units_case(
                suite,
                f"units_exact_nm_non_positive_{tag}_{pdk.name}",
                exact_spice.cards,
                exact_block.package,
                pdk,
                (),
                sizes={"X0": refused},
            )
        _add_units_case(
            suite,
            f"units_exact_nm_no_sizes_{pdk.name}",
            exact_spice.cards,
            exact_block.package,
            pdk,
            (),
            sizes=None,
        )

    res_exact_net = Netlist()
    res_exact_net.add("R1", r_gf, a="a", b="b", body="vss")
    res_exact_block = res_exact_net.build(
        "res_exact", [inout("a"), inout("b"), ground("vss")]
    )
    res_exact_spice = _passive_spice(
        ["X0 a.t0 b.t0 vss.t0 ppolyf_u r_width=1u r_length=5.005u"]
    )
    _add_units_case(
        suite,
        "units_res_exact_5nm_drift_gf180mcuD",
        res_exact_spice.cards,
        res_exact_block.package,
        gf,
        (),
        sizes=_sizes(gf, res_exact_spice),
    )

    # Two children capacitors on same parent nets.
    child_cap_net = Netlist()
    child_cap_net.add("C", cap5_gf, a="top", b="bot")
    child_cap_block = child_cap_net.build("leaf", [inout("top"), inout("bot")])
    parent_caps_net = Netlist()
    parent_caps_net.add("X2", child_cap_block, top="top", bot="b0")
    parent_caps_net.add("X1", child_cap_block, top="top", bot="b0")
    parent_caps_block = parent_caps_net.build("children", [inout("top"), inout("b0")])
    parent_caps_spice = _passive_spice(
        [
            _cap_card(gf, "X10", "top.t0", "b0.t0", 5, 5),
            _cap_card(gf, "X11", "top.t1", "b0.t1", 5, 5),
        ]
    )
    _add_units_case(
        suite,
        "units_two_children_caps_same_parent_nets_gf180mcuD",
        parent_caps_spice.cards,
        parent_caps_block.package,
        gf,
        (),
        sizes=_sizes(gf, parent_caps_spice),
    )

    # Multipliers 3 and 1 interleaved (both PDKs).
    for pdk, side in ((gf, 5), (sky, 2)):
        mim = pdk.capacitor_class("mim")
        pool_net = Netlist()
        pool_net.add(
            "C1",
            mim.capacitor(
                w=ledare_units.um(side), l=ledare_units.um(side), multiplier=3
            ),
            a="top",
            b="vss",
        )
        pool_net.add(
            "C2",
            mim.capacitor(
                w=ledare_units.um(side), l=ledare_units.um(side), multiplier=1
            ),
            a="top",
            b="vss",
        )
        pool_block = pool_net.build("pool", [inout("top"), ground("vss")])
        pool_spice = _passive_spice(
            [
                _cap_card(pdk, "X_c1_a", "top.t0", "vss.t0", side, side),
                _cap_card(pdk, "X_c2", "top.t1", "vss.t1", side, side),
                _cap_card(pdk, "X_c1_b", "top.t2", "vss.t2", side, side),
                _cap_card(pdk, "X_c1_c", "top.t3", "vss.t3", side, side),
            ]
        )
        _add_units_case(
            suite,
            f"units_multipliers_3_and_1_interleaved_{pdk.name}",
            pool_spice.cards,
            pool_block.package,
            pdk,
            (),
            sizes=_sizes(pdk, pool_spice),
        )

    # Pool count mismatches.
    cnt_net = Netlist()
    cnt_net.add(
        "C1",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(5), multiplier=3),
        a="top",
        b="bot",
    )
    cnt_net.add(
        "C2",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(5), multiplier=1),
        a="top",
        b="bot",
    )
    cnt_block = cnt_net.build("pool", [inout("top"), inout("bot")])
    few = _passive_spice(
        [_cap_card(gf, f"X{k}", "top.t0", "bot.t0", 5, 5) for k in range(3)]
    )
    _add_units_case(
        suite,
        "units_pool_count_too_few_gf180mcuD",
        few.cards,
        cnt_block.package,
        gf,
        (),
        sizes=_sizes(gf, few),
    )
    many = _passive_spice(
        [_cap_card(gf, f"X{k}", "top.t0", "bot.t0", 5, 5) for k in range(5)]
    )
    _add_units_case(
        suite,
        "units_pool_count_too_many_gf180mcuD",
        many.cards,
        cnt_block.package,
        gf,
        (),
        sizes=_sizes(gf, many),
    )

    sized_net = Netlist()
    sized_net.add("C1", cap5_gf, a="top", b="bot")
    sized_net.add(
        "C2",
        mim_gf.capacitor(w=ledare_units.um(5), l=ledare_units.um(8)),
        a="top",
        b="bot",
    )
    sized_block = sized_net.build("sized", [inout("top"), inout("bot")])
    only_first = _passive_spice([_cap_card(gf, "X0", "top.t0", "bot.t0", 5, 5)])
    _add_units_case(
        suite,
        "units_pool_count_empty_other_size_gf180mcuD",
        only_first.cards,
        sized_block.package,
        gf,
        (),
        sizes=_sizes(gf, only_first),
    )

    flip_net = Netlist()
    flip_net.add("C1", cap5_gf, a="top", b="bot")
    flip_net.add("C2", cap5_gf, a="bot", b="top")
    flip_block = flip_net.build("flip", [inout("top"), inout("bot")])
    _add_units_case(
        suite,
        "units_pool_count_empty_flipped_plates_gf180mcuD",
        only_first.cards,
        flip_block.package,
        gf,
        (),
        sizes=_sizes(gf, only_first),
    )

    # Missing/unmatched size, reversed plates, passthrough, non-varying.
    cap_ext_cell = mim_gf.descriptor.extracted_cell
    for tag, card_line in (
        ("no_width", f"X0 top.t0 bot.t0 {cap_ext_cell} c_length=5u"),
        ("no_length", f"X1 top.t0 bot.t0 {cap_ext_cell} c_width=5u"),
        ("neither", f"X2 top.t0 bot.t0 {cap_ext_cell}"),
    ):
        sp = _passive_spice([card_line])
        _add_units_case(
            suite,
            f"units_missing_size_{tag}_gf180mcuD",
            sp.cards,
            sized_block.package,
            gf,
            (),
            sizes=_sizes(gf, sp),
        )

    sky_res_net = Netlist()
    sky_res_net.add(
        "R1",
        sky.resistor_class("poly_high").resistor(l=ledare_units.um(5)),
        a="a",
        b="b",
        body="vss",
    )
    sky_res_block = sky_res_net.build(
        "sky_res", [inout("a"), inout("b"), ground("vss")]
    )
    no_len = _passive_spice(["X7 a.t0 b.t0 vss.t0 sky130_fd_pr__res_high_po_0p35"])
    _add_units_case(
        suite,
        "units_missing_size_fixed_width_res_sky130A",
        no_len.cards,
        sky_res_block.package,
        sky,
        (),
        sizes=_sizes(sky, no_len),
    )

    wrong_size = _passive_spice(
        [
            _cap_card(gf, "X0", "top.t0", "bot.t0", 5, 5),
            _cap_card(gf, "X9", "top.t1", "bot.t1", 5, 6),
        ]
    )
    _add_units_case(
        suite,
        "units_wrong_size_multiple_candidates_gf180mcuD",
        wrong_size.cards,
        sized_block.package,
        gf,
        (),
        sizes=_sizes(gf, wrong_size),
    )

    reversed_extra = _passive_spice(
        [
            _cap_card(gf, "X0", "top.t0", "bot.t0", 5, 5),
            _cap_card(gf, "X1", "top.t1", "bot.t1", 5, 8),
            _cap_card(gf, "X8", "bot.t2", "top.t2", 5, 5),
        ]
    )
    _add_units_case(
        suite,
        "units_reversed_plates_extra_card_gf180mcuD",
        reversed_extra.cards,
        sized_block.package,
        gf,
        (),
        sizes=_sizes(gf, reversed_extra),
    )

    unmatched = _passive_spice(
        [
            _cap_card(gf, "X0", "top.t0", "bot.t0", 5, 5),
            _cap_card(gf, "X1", "top.t1", "bot.t1", 5, 8),
            _cap_card(gf, "X99", "other1", "other2", 5, 5),
        ]
    )
    _add_units_case(
        suite,
        "units_unmatched_passthrough_card_gf180mcuD",
        unmatched.cards,
        sized_block.package,
        gf,
        (),
        sizes=_sizes(gf, unmatched),
    )

    non_varying_net = Netlist()
    r_high = gf.resistor_class("poly_high").resistor(
        w=ledare_units.um(1), l=ledare_units.um(5)
    )
    non_varying_net.add("R1", r_high, a="a", b="b", body="vss")
    non_varying_net.add("R2", r_high, a="a", b="b", body="vss")
    non_varying = non_varying_net.build(
        "non_varying", [inout("a"), inout("b"), ground("vss")]
    )
    non_varying_spice = _passive_spice(
        [
            "X0 a.t0 b.t0 vss.t0 ppolyf_u_1k",
            "X1 a.t1 b.t1 vss.t1 ppolyf_u_1k",
        ]
    )
    _add_units_case(
        suite,
        "units_non_varying_resistors_gf180mcuD",
        non_varying_spice.cards,
        non_varying.package,
        gf,
        (),
        sizes=_sizes(gf, non_varying_spice),
    )


def _build_extra_edge_cases(suite: places_fixtures_pb2.FixtureSuite) -> None:
    """Extra edge cases covering every remaining branch in `places.py`."""
    gf = pdk_testing.load("gf180mcuD")
    nfet_cell = gf.device_class("core").descriptor.nmos.cell
    pfet_cell = gf.device_class("core").descriptor.pmos.cell

    # 1. Overlapping child channels -> "in 2 channels", plus boundary tests.
    leaf_net = Netlist()
    leaf_net.add(
        "M1",
        gf.device_class("core").nmos(w=1000, l=500),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    leaf_block = leaf_net.build("leaf", [inout("d"), inp("g"), ground("s")])
    top_net = Netlist()
    top_net.add("U1", leaf_block, d="d1", g="g", s="s")
    top_net.add("U2", leaf_block, d="d2", g="g", s="s")
    top_block = top_net.build(
        "overlap", [inout("d1"), inout("d2"), inp("g"), ground("s")]
    )

    leaf_cell = Cell(leaf_block.name)
    _add_finger_shapes(leaf_cell, 0, 0, 1000, 500, "d", "g", "s", pmos=False)
    leaf_cell.freeze()

    overlap_cell = Cell(top_block.name)
    overlap_cell.place("U1", leaf_cell)
    overlap_cell.place("U2", leaf_cell).move(200, 0)
    overlap_cell.freeze()
    overlap_lib = overlap_cell.library(gf.name).SerializeToString(deterministic=True)

    overlap_cards = cards_testing.cards(
        "\n".join(
            [
                f"X0 d1 g s s {nfet_cell}",
                f"X1 d2 g s s {nfet_cell}",
            ]
        )
    )
    _add_extracted_case(
        suite,
        "extracted_device_in_2_channels",
        overlap_lib,
        top_block.package,
        overlap_cards,
        {"X0": (300, 500), "X1": (600, 500)},
    )

    # 2. Hierarchical cell with rotated & mirrored child, child dummy, PMOS+NMOS,
    # pins expanding bbox, and exact channel boundaries.
    inv_net = Netlist()
    inv_net.add(
        "MN",
        gf.device_class("core").nmos(w=1000, l=500),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    inv_net.add(
        "MP",
        gf.device_class("core").pmos(w=2000, l=500),
        d="y",
        g="a",
        s="vdd",
        b="vdd",
    )
    inv_block = inv_net.build("inv", [inp("a"), out("y"), inout("vdd"), ground("vss")])
    inv_cell = Cell(inv_block.name)
    _add_finger_shapes(inv_cell, 1000, 0, 1000, 500, "y", "a", "vss", pmos=False)
    _add_finger_shapes(inv_cell, 1000, 3000, 2000, 500, "y", "a", "vdd", pmos=True)
    _add_finger_shapes(inv_cell, 4000, 0, 1000, 500, "vss", "vss", "vss", pmos=False)
    dummy_proto = circuit_pb2.Device(name="dummy1")
    dummy_proto.mosfet.CopyFrom(inv_block.module.netlist.devices[0].mosfet)
    dummy_proto.mosfet.d = "vss"
    dummy_proto.mosfet.g = "vss"
    dummy_proto.mosfet.s = "vss"
    dummy_proto.mosfet.b = "vss"
    inv_cell.dummies.append(dummy_proto)
    inv_cell.pin("a", "m1", Rect(-2000, -1000, -1500, -500))
    inv_cell.freeze()

    hier_net = Netlist()
    hier_net.add("X1", inv_block, a="in1", y="mid", vdd="vdd", vss="vss")
    hier_net.add("X2", inv_block, a="mid", y="out1", vdd="vdd", vss="vss")
    hier_block = hier_net.build(
        "hier", [inp("in1"), out("out1"), inout("vdd"), ground("vss")]
    )
    hier_cell = Cell(hier_block.name)
    hier_cell.place("X1", inv_cell)
    hier_cell.place("X2", inv_cell).orient(rotation=90, mirror=True).move(20000, 10000)
    hier_cell.pin("out1", "m2", Rect(25000, 25000, 26000, 26000))
    hier_cell.freeze()
    hier_lib = hier_cell.library(gf.name).SerializeToString(deterministic=True)

    _add_drawn_case(
        suite,
        "drawn_hierarchical_pmos_nmos_pins_dummies",
        hier_lib,
        hier_block.package,
    )
    hier_fingers = fingers(hier_cell, hier_block.package)
    hier_card_lines = []
    hier_points_ok: dict[str, tuple[int, int]] = {}
    hier_points_upper_bound: dict[str, tuple[int, int]] = {}
    hier_points_exclusive: dict[str, tuple[int, int]] = {}
    net_lookup = {
        ("X1", "MN"): ("mid", "in1", "vss", "vss", nfet_cell),
        ("X1", "MP"): ("mid", "in1", "vdd", "vdd", pfet_cell),
        ("X1", "dummy1"): ("vss", "vss", "vss", "vss", nfet_cell),
        ("X2", "MN"): ("out1", "mid", "vss", "vss", nfet_cell),
        ("X2", "MP"): ("out1", "mid", "vdd", "vdd", pfet_cell),
        ("X2", "dummy1"): ("vss", "vss", "vss", "vss", nfet_cell),
    }
    for i, f in enumerate(hier_fingers):
        d_net, g_net, s_net, b_net, c_name = net_lookup[(f.path, f.device)]
        hier_card_lines.append(
            f"X{i} {d_net}.t{i} {g_net}.t{i} {s_net}.t{i} {b_net}.t{i} {c_name}"
        )
        hier_points_ok[f"X{i}"] = (f.channel.x0, f.channel.y0)
        hier_points_upper_bound[f"X{i}"] = (f.channel.x1 - 1, f.channel.y1 - 1)
        hier_points_exclusive[f"X{i}"] = (
            (f.channel.x1, f.channel.y0)
            if i == 0
            else (f.channel.x0, f.channel.y1)
            if i == 1
            else (f.channel.x0, f.channel.y0)
        )
    hier_cards = cards_testing.cards("\n".join(hier_card_lines))
    _add_extracted_case(
        suite,
        "extracted_hierarchical_child_dummies_ok",
        hier_lib,
        hier_block.package,
        hier_cards,
        hier_points_ok,
    )
    _add_extracted_case(
        suite,
        "extracted_hierarchical_boundary_inclusive_max",
        hier_lib,
        hier_block.package,
        hier_cards,
        hier_points_upper_bound,
    )
    _add_extracted_case(
        suite,
        "extracted_hierarchical_boundary_upper_exclusive",
        hier_lib,
        hier_block.package,
        hier_cards,
        hier_points_exclusive,
    )
    # Empty MOSFET card name with its channel point under `""`: Python's
    # `card.name[:1] in _EXTRACTED_PREFIXES` accepts `""`, emitting a place
    # with `instance=""`.
    first_non_dummy = next(i for i, f in enumerate(hier_fingers) if not f.dummy)
    empty_name_cards = circuit_pb2.Cards()
    empty_name_cards.CopyFrom(hier_cards)
    cleared = empty_name_cards.cards[first_non_dummy].name
    empty_name_cards.cards[first_non_dummy].name = ""
    empty_name_points = {
        ("" if k == cleared else k): v for k, v in hier_points_ok.items()
    }
    _add_extracted_case(
        suite,
        "extracted_hierarchical_empty_card_name",
        hier_lib,
        hier_block.package,
        empty_name_cards,
        empty_name_points,
    )

    # 3. Drawn cell with FingerError (missing finger).
    missing_pkg = circuit_pb2.Package()
    missing_pkg.CopyFrom(inv_block.package)
    extra = missing_pkg.modules[0].netlist.devices.add()
    extra.CopyFrom(missing_pkg.modules[0].netlist.devices[0])
    extra.name = "MX"
    inv_lib = inv_cell.library(gf.name).SerializeToString(deterministic=True)
    _add_drawn_case(suite, "drawn_finger_error", inv_lib, missing_pkg)

    # 4. Units: unknown passive class in `estimated` (a diode cell).
    diode_cls = gf.descriptor.diode_classes[0]
    diode_pkg = circuit_pb2.Package(
        top="diode_top",
        modules=[
            circuit_pb2.Module(
                name="diode_top",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[
                    circuit_pb2.Port(name="a"),
                    circuit_pb2.Port(name="c"),
                ],
                netlist=circuit_pb2.Netlist(
                    nets=["a", "c"],
                    devices=[
                        circuit_pb2.Device(
                            name="D1",
                            pdk_diode=circuit_pb2.PdkDiode(
                                a="a",
                                c="c",
                                cell=diode_cls.cell,
                                device_class=diode_cls.name,
                                width_nm=1000,
                                length_nm=1000,
                            ),
                        )
                    ],
                ),
            )
        ],
    )
    diode_cards = cards_testing.cards(f"D0 a c {diode_cls.cell}")
    _add_units_case(
        suite,
        "units_unknown_passive_class",
        diode_cards,
        diode_pkg,
        gf,
        (),
        estimated=[diode_cls.cell],
        sizes={},
    )

    # 5. Units: wrong terminal count (2-terminal cap using a resistor class's cell).
    res_cell_name = gf.resistor_class("poly_p").descriptor.cell
    bad_term_pkg = circuit_pb2.Package(
        top="bad_term",
        modules=[
            circuit_pb2.Module(
                name="bad_term",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[
                    circuit_pb2.Port(name="a"),
                    circuit_pb2.Port(name="b"),
                ],
                netlist=circuit_pb2.Netlist(
                    nets=["a", "b"],
                    devices=[
                        circuit_pb2.Device(
                            name="C1",
                            pdk_capacitor=circuit_pb2.PdkCapacitor(
                                a="a",
                                b="b",
                                cell=res_cell_name,
                                device_class="mim",
                                width_nm=5000,
                                length_nm=5000,
                                multiplier=1,
                            ),
                        )
                    ],
                ),
            )
        ],
    )
    bad_term_cards = cards_testing.cards(f"X0 a b {res_cell_name}")
    _add_units_case(
        suite,
        "units_wrong_terminal_count",
        bad_term_cards,
        bad_term_pkg,
        gf,
        (),
        sizes={},
    )

    # 6. Units: multiple failing pools preserve schematic insertion order.
    multi_net = Netlist()
    multi_net.add(
        "R2",
        gf.resistor_class("poly_p").resistor(
            w=ledare_units.nm(1050), l=ledare_units.nm(5005)
        ),
        a="b",
        b="a",
        body="vss",
    )
    multi_net.add(
        "C1",
        gf.capacitor_class("mim").capacitor(
            w=ledare_units.nm(5500), l=ledare_units.nm(5000), multiplier=2
        ),
        a="a",
        b="b",
    )
    multi_block = multi_net.build("multi", [inout("a"), inout("b"), ground("vss")])
    _add_units_case(
        suite,
        "units_multiple_failing_pools_order",
        circuit_pb2.Cards(),
        multi_block.package,
        gf,
        (),
        sizes={},
    )

    # 7. Units: passive card with an empty name and its size under `""`.
    empty_cap_net = Netlist()
    empty_cap_net.add(
        "C1",
        gf.capacitor_class("mim").capacitor(w=ledare_units.um(5), l=ledare_units.um(5)),
        a="top",
        b="bot",
    )
    empty_cap_block = empty_cap_net.build("empty_cap", [inout("top"), inout("bot")])
    empty_cap_cards = _passive_spice(
        [_cap_card(gf, "X0", "top.t0", "bot.t0", 5, 5)]
    ).cards
    empty_cap_cards.cards[0].name = ""
    _add_units_case(
        suite,
        "units_empty_passive_card_name_gf180mcuD",
        empty_cap_cards,
        empty_cap_block.package,
        gf,
        (),
        sizes={"": (5000, 5000)},
    )


def _add_real_model_cells(
    suite: places_fixtures_pb2.FixtureSuite,
    cells_paths: Sequence[Path],
    circuit_paths: Sequence[Path],
) -> None:
    """Real drawn cells frozen in `//ledare/layout/model:cells_files`."""
    circuits_by_stem = {
        p.name.removesuffix("_circuit.binpb"): p
        for p in circuit_paths
        if p.name.endswith("_circuit.binpb")
    }
    for cells_path in sorted(cells_paths, key=lambda p: p.name):
        if not cells_path.name.endswith("_cells.binpb"):
            continue
        stem = cells_path.name.removesuffix("_cells.binpb")
        circuit_path = circuits_by_stem.get(stem)
        if circuit_path is None:
            continue
        library_bytes = cells_path.read_bytes()
        package = circuit_pb2.Package.FromString(circuit_path.read_bytes())
        _add_drawn_case(suite, f"real_model_{stem}", library_bytes, package)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--out", required=True)
    parser.add_argument("--model-cells", nargs="*", default=[])
    parser.add_argument("--model-circuits", nargs="*", default=[])
    args = parser.parse_args(argv)

    suite = places_fixtures_pb2.FixtureSuite()
    _build_places_test_cases(suite)
    _build_extra_edge_cases(suite)
    _add_real_model_cells(
        suite,
        [Path(p) for p in args.model_cells],
        [Path(p) for p in args.model_circuits],
    )
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(suite.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
