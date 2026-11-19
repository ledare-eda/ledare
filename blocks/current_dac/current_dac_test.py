"""The DAC's layout on both PDKs: the source array measured from its drawn
channels, a pin of each port, the picture kept formatted, no m3 over the
sources but ibias's, and other finger counts refused; and the DC states
that its spec declares.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the DAC's picture are in framework_tests.
"""

from __future__ import annotations

import textwrap
import unittest
from collections import Counter
from functools import cache

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_layout import (
    COLUMNS,
    ROUTING,
    current_dac_layout,
    place_current_dac,
)
from blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from blocks.current_dac.current_dac_spec import CurrentDacSpec
from ledare.layout.fingers import Finger, fingers
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.routing.pictures import parse
from ledare.pdk import pdk as pdk_lib
from ledare.spec.conditions import nominal
from ledare.spec.spec import dc_states, typical_state

_PDKS = current_dac_parameters.PROCESSES
_SOURCE_ROWS = ("r5", "r4", "r3", "r2", "r1", "r0")


def _params(name: str) -> CurrentDacParameters:
    return current_dac_parameters.parameters(name)


@cache
def _default_layout(name: str) -> Layout:
    """One finished default drawing per PDK, shared only by readers."""
    return current_dac_layout.draw(_params(name), pdk_lib.load(name))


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

        The picture keeps the circuit's finger counts, a common centroid in
        both directions, and a dummy at both ends of every source row.
        """
        for name in _PDKS:
            with self.subTest(name=name):
                pdk = pdk_lib.load(name)
                params = _params(name)
                block = current_dac(params, pdk)
                drawn = _default_layout(name)
                found = fingers(drawn.cell, block.package)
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
                    sum(
                        d.mosfet.fingers * d.mosfet.multiplier
                        for d in drawn.cell.dummies
                    ),
                    12,
                )
                for dummy in drawn.cell.dummies:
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
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, COLUMNS):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_a_pin_of_each_port(self) -> None:
        # The controls', vdd's and ibias's pins are their columns down to
        # the bottom edge, the outputs' theirs up to the top edge, and vss's
        # its right column's length beside the middle of the source rows.
        for name in _PDKS:
            with self.subTest(pdk=name):
                drawn = _default_layout(name)
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in drawn.cell.pins},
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
        # rows, but nothing orders those right of them against the rows,
        # as explain's "Free left to right" shows (decisions/authored_routing.md,
        # "Explain lists each column or point whose x no contact fixes, ..."):
        # a lowering that moved them over the rows' ends would pass finish's
        # clear, as their nets are the rows' own.
        for name in _PDKS:
            with self.subTest(pdk=name):
                drawn = _default_layout(name)
                native = drawn.native_rows
                assert native is not None
                span = Rect.bounding(
                    row.active
                    for row in native.rows
                    if row.declaration.name in _SOURCE_ROWS
                )
                self.assertEqual(
                    {
                        s.net
                        for s in drawn.cell.shapes
                        if s.layer == "m3" and s.rect.overlaps(span)
                    },
                    {"ibias"},
                )

    def test_refuses_other_finger_counts(self) -> None:
        # The picture names one contact of each net a place, which the rows
        # give with one finger a place.
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            for size, field, value, refusal in (
                ("unit", "fingers", 4, "four reference fingers"),
                ("unit", "multiplier", 2, "four reference fingers"),
                ("steering", "fingers", 4, "two fingers of each LSB switch"),
            ):
                with self.subTest(pdk=name, size=size, field=field):
                    p = _params(name)
                    setattr(getattr(p, size), field, value)
                    layout = Layout(current_dac(p, pdk), pdk)
                    with self.assertRaisesRegex(LayoutError, refusal):
                        place_current_dac(p, layout)
                    self.assertIsNone(layout.native_rows)


class DcStatesTest(unittest.TestCase):
    def test_midcode_is_typical_and_full_scale_goes_both_ways(self) -> None:
        """Midcode is the typical state, where the symmetry test takes the
        drops; full scale steers every unit's current through outp (code
        7) or outn (code 0), each with the outputs held at the middle of
        the receiver's range, as midcode's are."""
        typical = typical_state(CurrentDacSpec)
        assert typical is not None
        self.assertEqual(typical.name, "midcode")
        states = {state.name: state for state in dc_states(CurrentDacSpec)}
        codes = {"midcode": 4, "full_scale_outp": 7, "full_scale_outn": 0}
        self.assertEqual(set(states), set(codes))
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            params = _params(name)
            spec = CurrentDacSpec(
                current_dac(params, pdk),
                pdk,
                params,
                requirements=current_dac_parameters.requirements(name),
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


if __name__ == "__main__":
    unittest.main()
