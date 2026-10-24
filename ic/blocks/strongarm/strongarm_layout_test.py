"""The StrongARM's two layouts, the default (strongarm_layout.py) and the
alternative (strongarm_four_tracks_layout.py), tested together, as the
alternative's picture, and so its tests, are the default's but for the
crossing. The default's picture is kept formatted, draws a pin of each port,
its inputs' where the parameters state, and its rails to its left and right
edges, keeps its clock from its outputs, can't keep its pair clear of the
clock, and refuses the parameters' choices that it doesn't draw. The four
tracks' picture, the alternative, is kept formatted, draws what the
default's does but for the crossing, and refuses those choices too.

The default is the block's layout, so DRC, LVS and the parasitic-symmetry
check are the block's own (:strongarm_<pdk>_drc, :strongarm_<pdk>_lvs and
:strongarm_<pdk>_symmetry), and :strongarm_layout_golden pins what it
draws. The alternative's DRC, LVS and parasitic-symmetry check are
:strongarm_four_tracks_check_test_<pdk>, the matched groups' geometry
:strongarm_four_tracks_matching_test_<pdk>, and what it draws
:strongarm_four_tracks_layout_golden. The tests of Ledare that use these
pictures are in ic/framework_tests.
"""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_layout import (
    FOUR_TRACKS,
    draw_four_tracks,
)
from ic.blocks.strongarm.strongarm_layout import (
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_strongarm,
    place_strongarm,
    routing,
    undrawn,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import parameters, units
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import (
    PictureError,
    clear,
    expand,
    parse,
)
from ic.ledare.pdk import pdk as pdks
from tools.python import sharded_unittest


def params(name: str) -> StrongArmParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/strongarm/parameters/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), StrongArmParameters)


def with_choice(p: StrongArmParameters, field: str, value: str) -> StrongArmParameters:
    """`p` with the enum `field` set to `value`, as a sweep's variant sets it."""
    changed = StrongArmParameters()
    changed.CopyFrom(p)
    descriptor = changed.DESCRIPTOR
    assert descriptor is not None
    enum = descriptor.fields_by_name[field].enum_type
    assert enum is not None
    setattr(changed, field, enum.values_by_name[value].number)
    return changed


# The rows-engine layout's choices, deprecated fields that the parameter
# files don't set, which both pictures refuse.
DEPRECATED_CHOICES = [
    ("input_pair", "PLAIN"),
    ("input_pair", "CROSS_COUPLED_QUAD"),
    ("quad_crossings", "BELOW_QUAD"),
    ("input_pair_columns", "ANY"),
    ("input_pair_columns", "CLEAR"),
    ("outputs_reach", "TOP"),
    ("outputs_reach", "FULL"),
    ("inputs_reach", "BOTTOM"),
    ("outputs_pins", "ONE"),
    ("outputs_crossing", "TWO_TRACKS"),
    ("outputs_crossing", "FOUR_TRACKS"),
]


class StrongArmLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, TAIL):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_draws_the_pins_where_stated_and_the_rails_to_the_edges(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                box = cell.bbox
                stated = {pin.port: units.length_nm(pin.at) for pin in p.pins}
                for port in ("inp", "inn"):
                    (pin,) = [q for q in cell.pins if q.net == port]
                    self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * stated[port])
                    self.assertEqual(pin.rect.y0, box.y0)
                # Each supply's pins are its rail's ends, at the left and
                # right edges.
                for net in ("vdd", "vss"):
                    left, right = sorted(
                        (q.rect for q in cell.pins if q.net == net),
                        key=lambda r: r.x0,
                    )
                    self.assertEqual((left.x0, right.x1), (box.x0, box.x1))
                    self.assertEqual((left.y0, left.y1), (right.y0, right.y1))
                self.assertEqual(layout.abutting, {"top", "bottom", "left", "right"})
                # Every port's pins; one a parent joins at an edge has one,
                # reaching it.
                self.assertEqual(
                    {q.net for q in cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "vdd", "vss"},
                )
                for net, edge in layout.schematic.edges.items():
                    (pin,) = [q for q in cell.pins if q.net == net]
                    reach = (
                        pin.rect.y1 == box.y1
                        if edge == "top"
                        else pin.rect.y0 == box.y0
                    )
                    self.assertTrue(reach, (net, edge))

    def test_refuses_the_choices_that_it_does_not_draw(self) -> None:
        # The rows-engine layout's choices (DEPRECATED_CHOICES) are refused,
        # by name, set to anything, the picture's own drawing among them, so
        # that a sweep over one fails rather than drawing the same picture
        # for each variant.
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            files = params(pdk_name)
            self.assertEqual(undrawn(files), [])
            for field, value in DEPRECATED_CHOICES:
                with self.subTest(pdk=pdk_name, field=field, value=value):
                    p = with_choice(files, field, value)
                    layout = Layout(strongarm(p, pdk), pdk)
                    with self.assertRaisesRegex(
                        LayoutError,
                        f"doesn't draw {field}: {value}: .*so these fields are "
                        "deprecated",
                    ):
                        draw_strongarm(p, layout)

    def test_keeps_the_clock_from_the_outputs(self) -> None:
        # In the finished cell, on each layer from m2 up where both are
        # drawn, m2 and m3, twice the layer's least spacing, as TECHNIQUES
        # states (README.md, "The clock kept from the outputs").
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                tech = layout.tech
                for m in ("m2", "m3"):
                    gap = min(
                        max(
                            s.rect.x0 - f.rect.x1,
                            f.rect.x0 - s.rect.x1,
                            s.rect.y0 - f.rect.y1,
                            f.rect.y0 - s.rect.y1,
                        )
                        for f in cell.shapes
                        if f.layer == m and f.net == "clk"
                        for s in cell.shapes
                        if s.layer == m and s.net in ("outp", "outn")
                    )
                    self.assertGreaterEqual(gap, 2 * tech.space(m), m)

    def test_its_clock_over_the_pair_keeps_it_from_stating_it_clear(self) -> None:
        # The pair's matching shortfall, "no unrelated metal" (BUILD.bazel):
        # the clock's columns C and D rise over it, so the picture refuses
        # clear("pair"). What expand says is ic/framework_tests's.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
                with self.assertRaises(PictureError):
                    expand(
                        routing(),
                        native,
                        name="strongarm",
                        symmetry=[SYMMETRY],
                        techniques=[*TECHNIQUES, clear("pair")],
                    )


class FourTracksLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        # TAIL, drawn over it too, is StrongArmLayoutTest's.
        source = textwrap.dedent(FOUR_TRACKS).strip("\n") + "\n"
        self.assertEqual(parse(FOUR_TRACKS).formatted(), source)

    def test_it_draws_what_the_default_picture_does_but_the_crossing(self) -> None:
        # The two pictures name the same columns, and draw the same pins
        # and everything from the vdd rail down, the tail's column that an
        # overlay draws there included (TAIL, over both): they differ in the
        # lines between the outputs' arrows and the vdd rail, where the
        # outputs cross, on three levels or on four tracks.
        default = ROUTING.split("\n")
        four = FOUR_TRACKS.split("\n")

        def at(lines: Sequence[str], label: str) -> int:
            return next(i for i, line in enumerate(lines) if line.startswith(label))

        # The columns' names; the outputs' and the clock's arrows and ports,
        # whose line the default names top.
        self.assertEqual(four[1], default[1])
        self.assertEqual(four[2:4], [default[2].replace("top", "   ", 1), default[3]])
        # From the vdd rail down.
        self.assertEqual(four[at(four, "vdd") :], default[at(default, "vdd") :])
        # Twenty-one lines and the text's last line break.
        self.assertEqual(len(default) - at(default, "vdd"), 22)

    def test_refuses_the_choices_that_it_does_not_draw(self) -> None:
        # As the three levels' picture (StrongArmLayoutTest): every
        # rows-engine choice, four tracks among them.
        pdk = pdks.load("sky130A")
        files = params(pdk.name)
        self.assertEqual(undrawn(files), [])
        for field, value in DEPRECATED_CHOICES:
            with self.subTest(field=field, value=value):
                p = with_choice(files, field, value)
                layout = Layout(strongarm(p, pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError,
                    f"doesn't draw {field}: {value}: .*so these fields are deprecated",
                ):
                    draw_four_tracks(p, layout)


if __name__ == "__main__":
    sharded_unittest.main()
