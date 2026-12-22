# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The DAC's layout, drawn from its stick diagram (current_dac.stk), on
both PDKs: the source array measured from the channels of the cells that
its layout actions drew, a pin of each port, no m3 over the sources but
ibias's, and other finger and bit counts refused by the diagram before
anything is placed; `bits` outside its range refused by the generator, and
the bits kept keeping their names at five; and the DC states that its spec
of data declares (current_dac.spec).

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the DAC's diagram are in framework_tests.

    current_dac_test --cells=<pdk>=<rlocation>
        --circuit=<pdk>=<rlocation> ... --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from collections import Counter
from functools import cache
from pathlib import Path

from python.runfiles import runfiles

from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.fingers import Finger, fingers
from ledare.layout.geometry import Rect
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import SchematicError
from ledare.spec import data_spec
from ledare.spec.conditions import nominal
from ledare.spec.spec import dc_states, typical_state

CURRENT_DAC = block_lib.load("//blocks/current_dac:current_dac")
current_dac = CURRENT_DAC.generator

_PDKS = CURRENT_DAC.processes
_BLOCK = "//blocks/current_dac:current_dac"
# The DAC's spec of data, by its path in the runfiles.
_SPEC = own_path("blocks/current_dac/current_dac_verification_data_spec.binpb")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each PDK's cells and circuit
    as the layout action wrote them, and what draws the diagram in the
    test's process."""

    cells: dict[str, Path] = {}
    circuits: dict[str, Path] = {}
    layout: diagram_drawer.DiagramLayout


def _params(name: str) -> CurrentDacParameters:
    return CURRENT_DAC.parameters(name, CurrentDacParameters)


@cache
def _drawn(name: str) -> tuple[Cell, circuit_pb2.Package]:
    """The cell that the layout action drew on `name`, and the circuit
    that it drew it of."""
    library = cell_pb2.Library.FromString(_Files.cells[name].read_bytes())
    package = circuit_pb2.Package.FromString(_Files.circuits[name].read_bytes())
    return from_library(library), package


def _centroid(found: list[Finger]) -> tuple[float, float]:
    """Channel-area weighted centre in nm, independently of the rows."""
    area = sum(f.channel.area for f in found)
    return (
        sum(f.channel.area * (f.channel.x0 + f.channel.x1) / 2 for f in found) / area,
        sum(f.channel.area * (f.channel.y0 + f.channel.y1) / 2 for f in found) / area,
    )


class SourceArrayTest(unittest.TestCase):
    def test_source_centroids_fingers_and_end_dummies(self) -> None:
        """A centroid is a property of the shapes, not just the name grid.

        The diagram keeps the circuit's finger counts, a common centroid in
        both directions, and a dummy at both ends of every source row.
        """
        for name in _PDKS:
            with self.subTest(name=name):
                pdk = pdk_testing.load(name)
                params = _params(name)
                block = current_dac(params, pdk)
                cell, package = _drawn(name)
                found = fingers(cell, package, pdk.descriptor.layout)
                devices = {
                    device.name: device.mosfet
                    for device in block.module.netlist.devices
                }
                # The sources, by name, M0 to M4: the devices whose gates
                # are on ibias, read from the circuit.
                source_names = tuple(
                    device for device, mos in devices.items() if mos.g == "ibias"
                )
                self.assertEqual(
                    Counter(f.device for f in found if not f.dummy),
                    Counter(
                        {
                            device: mos.fingers * mos.multiplier
                            for device, mos in devices.items()
                        }
                    ),
                )
                unit = params.unit.fingers * params.unit.multiplier
                reference = unit * params.reference_units
                self.assertEqual(
                    {
                        source: sum(f.device == source for f in found)
                        for source in source_names
                    },
                    dict(
                        zip(
                            source_names,
                            (
                                reference,
                                reference,
                                2 * reference,
                                4 * reference,
                                reference,
                            ),
                            strict=True,
                        )
                    ),
                )
                sources = [f for f in found if f.device in source_names]
                centres = {
                    source: _centroid([f for f in sources if f.device == source])
                    for source in source_names
                }
                xs, ys = zip(*centres.values(), strict=True)
                self.assertLessEqual(max(xs) - min(xs), 1)
                # Precise matching's 0.014 um centroid bound.
                self.assertLessEqual(max(ys) - min(ys), 14)

                dummy_fingers = [f for f in found if f.dummy]
                self.assertEqual(len(dummy_fingers), 12)
                self.assertEqual(
                    sum(d.mosfet.fingers * d.mosfet.multiplier for d in cell.dummies),
                    12,
                )
                for dummy in cell.dummies:
                    mos = dummy.mosfet
                    self.assertEqual((mos.d, mos.g, mos.s, mos.b), ("vss",) * 4)
                    self.assertEqual(
                        (mos.finger_width_nm, mos.length_nm),
                        (devices["M0"].finger_width_nm, devices["M0"].length_nm),
                    )
                rows = {f.channel.cy for f in sources}
                self.assertEqual(len(rows), 6)
                for y in rows:
                    active = [f.channel.cx for f in sources if f.channel.cy == y]
                    ends = sorted(
                        f.channel.cx for f in dummy_fingers if f.channel.cy == y
                    )
                    self.assertEqual(len(ends), 2)
                    self.assertLess(ends[0], min(active))
                    self.assertGreater(ends[1], max(active))


class LayoutTest(unittest.TestCase):
    def test_a_pin_of_each_port(self) -> None:
        # The controls', vdd's and ibias's pins are their columns down to
        # the bottom edge, the outputs' theirs up to the top edge, and vss's
        # its right column's length beside the middle of the source rows.
        for name in _PDKS:
            with self.subTest(pdk=name):
                cell, _ = _drawn(name)
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in cell.pins},
                    {
                        *(
                            (net, "m3")
                            for net in ("a", "an", "b", "bn", "c", "cn", "vdd")
                        ),
                        ("ibias", "m3"),
                        ("outp", "m3"),
                        ("outn", "m3"),
                        ("vss", "m3"),
                    },
                )

    def test_only_ibias_has_m3_over_the_sources(self) -> None:
        # vss's columns and the bits' (xa to xd) stand beside the source
        # rows, which the diagram writes outside the rows' ends (`left_end`,
        # `right_end`), and `keep_clear` keeps every other net's metal off the
        # rows; but a lowering that moved a column of the rows' own nets
        # over their gates would pass finish's clear. The rows' gates span
        # their sources' and dummies' channels, from the cell. vss's
        # columns stand flush beside the rows' diffusion, so their landings'
        # pads overhang the end dummies' outer sources and drains, which are
        # vss's, by up to 0.145 um on gf180mcuD.
        for name in _PDKS:
            with self.subTest(pdk=name):
                cell, package = _drawn(name)
                pdk = pdk_testing.load(name)
                block = current_dac(_params(name), pdk)
                sources = {
                    device.name
                    for device in block.module.netlist.devices
                    if device.mosfet.g == "ibias"
                }
                span = Rect.bounding(
                    f.channel
                    for f in fingers(cell, package, pdk.descriptor.layout)
                    if f.dummy or f.device in sources
                )
                self.assertEqual(
                    {
                        s.net
                        for s in cell.shapes
                        if s.layer == "m3" and s.rect.overlaps(span)
                    },
                    {"ibias"},
                )

    def test_refuses_other_finger_counts(self) -> None:
        # The diagram names one contact of each net a place, which the rows
        # give with one finger a place: its `require`s, which its front end
        # checks in the variant before it declares any row.
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            for size, field, value, refusal in (
                ("unit", "fingers", 4, "four reference fingers"),
                ("unit", "multiplier", 2, "four reference fingers"),
                ("steering", "fingers", 4, "two fingers of each LSB switch"),
            ):
                with self.subTest(pdk=name, size=size, field=field):
                    p = _params(name)
                    setattr(getattr(p, size), field, value)
                    with self.assertRaises(diagram.DiagramError) as raised:
                        _Files.layout.draw(p, pdk)
                    self.assertEqual(raised.exception.stage, "declarations")
                    self.assertRegex(str(raised.exception), re.escape(refusal))

    def test_refuses_other_bit_counts(self) -> None:
        # The schematic draws any count of bits (`bits`), but the diagram's
        # rows are written for three, which its `require` holds, naming the
        # field.
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            for bits in (2, 5):
                with self.subTest(pdk=name, bits=bits):
                    p = _params(name)
                    p.bits = bits
                    with self.assertRaises(diagram.DiagramError) as raised:
                        _Files.layout.draw(p, pdk)
                    self.assertEqual(raised.exception.stage, "declarations")
                    self.assertRegex(
                        str(raised.exception),
                        re.escape("written for three bits (`bits`)"),
                    )


class BitsTest(unittest.TestCase):
    def test_a_direct_call_refuses_bits_outside_its_range(self) -> None:
        # The generator, called with parameters that no file read, holds
        # `bits` to its field's range, 1 to 8, naming it: 0 isn't drawn as
        # no bits, nor 9 as the letters' eight.
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            for bits, refusal in (
                (0, "bits is 0, but must be at least 1"),
                (9, "bits is 9, but must be at most 8"),
            ):
                with self.subTest(pdk=name, bits=bits):
                    p = _params(name)
                    p.bits = bits
                    with self.assertRaisesRegex(SchematicError, re.escape(refusal)):
                        current_dac(p, pdk)

    def test_the_bits_kept_keep_their_names(self) -> None:
        # At five bits, the three bits' sources and switches keep their
        # names and weights, the fourth and fifth take e and f, and the
        # dummy LSB is M6, on xd, with MD.
        for name in _PDKS:
            with self.subTest(pdk=name):
                p = _params(name)
                p.bits = 5
                devices = {
                    d.name: d.mosfet
                    for d in current_dac(
                        p, pdk_testing.load(name)
                    ).module.netlist.devices
                }
                units = p.reference_units
                drains = {"M0": "ibias", "M1": "xa", "M2": "xb", "M3": "xc"}
                drains |= {"M4": "xe", "M5": "xf", "M6": "xd"}
                weights = {"M0": 1, "M1": 1, "M2": 2, "M3": 4, "M4": 8, "M5": 16}
                weights["M6"] = 1
                for source, drain in drains.items():
                    self.assertEqual(devices[source].d, drain)
                    self.assertEqual(
                        devices[source].multiplier * devices[source].fingers,
                        units * weights[source] * p.unit.fingers,
                    )
                self.assertEqual((devices["MD"].s, devices["MD"].d), ("xd", "outn"))
                self.assertEqual(
                    sorted(n for n in devices if n.startswith("M") and n[1].isalpha()),
                    sorted(
                        ["MD"] + ["M%s%s" % (b, s) for b in "ABCEF" for s in ("p", "n")]
                    ),
                )
                built = current_dac(p, pdk_testing.load(name))
                self.assertEqual(
                    [port.name for port in built.port_group("controls")],
                    ["a", "an", "b", "bn", "c", "cn", "e", "en", "f", "fn"],
                )


class DcStatesTest(unittest.TestCase):
    def test_midcode_is_typical_and_full_scale_goes_both_ways(self) -> None:
        """Midcode is the typical state, where the symmetry test takes the
        drops; full scale steers every unit's current through outp (code
        7) or outn (code 0), each with the outputs held at the middle of
        the receiver's range, as midcode's are."""
        spec_class = data_spec.made(data_spec.found_of(_SPEC))
        typical = typical_state(spec_class)
        assert typical is not None
        self.assertEqual(typical.name, "midcode")
        states = {state.name: state for state in dc_states(spec_class)}
        codes = {"midcode": 4, "full_scale_outp": 7, "full_scale_outn": 0}
        self.assertEqual(set(states), set(codes))
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            params = _params(name)
            spec = spec_class(
                current_dac(params, pdk),
                pdk,
                params,
                requirements=CURRENT_DAC.requirements(name, CurrentDacRequirements),
            )
            (condition,) = nominal.resolve(pdk)
            outputs: set[tuple[float, float]] = set()
            for state, code in codes.items():
                with self.subTest(pdk=name, state=state):
                    bench = states[state].testbench(spec, condition)
                    self.assertEqual(
                        [i.module for i in bench.module.netlist.instances],
                        [spec.dut.name],
                    )
                    sources = {
                        device.name: device.voltage_source.value.dc
                        for device in bench.module.netlist.devices
                        if device.WhichOneof("kind") == "voltage_source"
                    }
                    for bit, control in enumerate("ABC"):
                        high = condition.vdd if code >> bit & 1 else 0.0
                        self.assertEqual(sources[f"V{control}"], high)
                        self.assertEqual(sources[f"V{control}N"], condition.vdd - high)
                    outputs.add((sources["VOUTP"], sources["VOUTN"]))
            self.assertEqual(len(outputs), 1)

    def test_sources_for_refuses_resistor_buffered_control_sources(self) -> None:
        """`current_dac.bench` keeps explicit `controls = [...]` because its
        control sources sit behind 100 ohm driver resistors (`RDRIVEA`..`RDRIVECN`):
        replacing that list with `sources_for(dut_port_group("controls"), ...)` is refused."""
        pdk = pdk_testing.load("sky130A")
        params = _params("sky130A")
        built = current_dac(params, pdk)
        self.assertEqual(
            [port.name for port in built.port_group("controls")],
            ["a", "an", "b", "bn", "c", "cn"],
        )
        original = data_spec.found_of(_SPEC)
        mutated = type(original)()
        mutated.CopyFrom(original)
        members = "".join(
            f'                source("{name}"),\n'
            for name in ("VA", "VAN", "VB", "VBN", "VC", "VCN")
        )
        explicit = f"controls = [\n{members}            ],"
        self.assertIn(explicit, mutated.bench)
        mutated.bench = mutated.bench.replace(
            explicit,
            'controls = sources_for(dut_port_group("controls"), [source("VA"), source("VAN"), source("VB"), source("VBN"), source("VC"), source("VCN")], terminal = "p"),',
            1,
        )
        spec_class = data_spec.made(mutated)
        states = {state.name: state for state in dc_states(spec_class)}
        spec = spec_class(
            built,
            pdk,
            params,
            requirements=CURRENT_DAC.requirements("sky130A", CurrentDacRequirements),
        )
        (condition,) = nominal.resolve(pdk)
        with self.assertRaises(ValueError) as raised:
            states["midcode"].testbench(spec, condition)
        self.assertIn(
            'controls: port group "controls" member a expects a source on DUT.a (net a), but VA.p is on net drivea',
            str(raised.exception),
        )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--circuit", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for given, into in ((args.cells, _Files.cells), (args.circuit, _Files.circuits)):
        for item in given:
            pdk, _, rlocation = item.partition("=")
            into[pdk] = _runfile(rlocation)
    _Files.layout = diagram_drawer.DiagramLayout(
        current_dac,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            tuple(_PDKS),
            _BLOCK,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
