"""Tests the rows library on plans that the generator doesn't make, as
blocks may edit or write them.

The generator's plans are all that the golden test and generating_test
draw, so the library's rules (`routing.place_columns`, the twins' and lost
nets' tracks, `channels.pack_tracks`) have otherwise run only on its
choices. Here each of `testing`'s pictures that can be laid out, and
random pictures of `routing_test`'s kind, on each PDK, are planned in
each of the first `WAYS` ways of turning their rows, those of them that
route (through `testing.Picture`, which runs the generator's steps for a
given way), and the plan is changed at random within the library's
rules: the columns' placing order permuted and the other of a pair
listed, the crossings reordered and the other net of a pair rising, the
nets without an image paired as twins otherwise, and each channel's
tracks in another order that keeps the straps apart, cut into other
bands that keep a segment with its mirror image or twin where their
tracks don't overlap, a pair's second track anywhere after its first in
their band, and twins that may be listed where only their columns would
give them a track listed or not. Each such plan must validate, and its
drawing must keep the library's rules: mirror images' and twins' columns
at x and -x, on the side of their terminals off the axis, a segment that
is its own image on the axis or as a pair either side of it, each side of
a split net on its side; mirror images' and twins' tracks on one index
where they don't overlap; each net connected, and only to itself; the
taps' checks passed; and what `DrawnRows` says agrees with the shapes.
And validation's copy of `routing.place`'s steps, which `draw` routes
from, must give what `place` gives.

Then plans that may break a rule, each a plan of the generator's with one
change at random (a statement dropped, added, moved, turned or doubled, a
port added): each that doesn't validate must be a PlanError from `draw`
with validation's problems, never another exception; each that does must
draw, as above, or be a row too far from its tap, which shows only once
the rows are stacked (a row drawn twice moves the others away).
"""

from __future__ import annotations

import dataclasses
import random
import unittest
from collections.abc import Mapping, Sequence
from typing import cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import connectivity
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import (
    PlanError,
    RowsError,
    drawing,
    routing,
    testing,
    validating,
)
from ic.ledare.layout.rows.channels import cycles, must_be_below, overlap, units
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.plan import (
    Channel,
    Crossing,
    Part,
    Row,
    RowsPlan,
    Sd,
    Seg,
    Taps,
    Transistors,
    Twins,
)
from ic.ledare.layout.tech import Tech

# Random pictures per PDK; the ways of turning each picture's rows tried,
# cheapest first; and the plans drawn of each way that routes.
RANDOM = 40
WAYS = 4
PLANS = 3
# Plans of each picture's first way that routes changed at random, each in
# one way that may break a rule.
BROKEN = 12


def _drawables(tech: Tech, rng: random.Random) -> list[tuple[str, testing.Drawable]]:
    """`testing`'s pictures that can be laid out, with their ports, and
    random pictures of `routing_test`'s kind (a tap row below them)."""
    found = [
        (name, drawable)
        for name, drawable in testing.pictures(tech.pdk).items()
        if name != "stuck"
    ]
    for trial in range(RANDOM):
        picture, transistors, ports = testing.random_picture(rng)
        devices = testing.nmos(tech.pdk, *transistors)
        found.append((f"random {trial}", (picture, devices, ports)))
    return found


def _ways(picture: testing.Picture) -> list[tuple[tuple[bool, ...], RowsPlan]]:
    """The generator's plans of the first `WAYS` ways of turning the rows
    of `picture`, those of them that route."""
    found = []
    for ups in picture.ways[:WAYS]:
        try:
            found.append((ups, picture.plan(ups)))
        except RowsError:
            continue
    return found


class _Planner:
    """Plans of a picture's rows turned one way, with the generator's other
    choices changed at random within the library's rules."""

    def __init__(
        self,
        picture: testing.Picture,
        ups: tuple[bool, ...],
        base: RowsPlan,
        rng: random.Random,
    ) -> None:
        self.picture = picture
        self.ups = ups
        self.base = base
        self.rng = rng
        self.routing = dimensions(picture.tech)

    def plan(self) -> RowsPlan | None:
        """A plan at random, or None if its twins leave a channel whose
        straps can't be ordered."""
        try:
            plan = self.picture.plan(
                self.ups, twins=self._twins(), crossings=self._crossings()
            )
        except RowsError:
            return None
        placed = self.picture.placed(plan)
        plan = dataclasses.replace(plan, columns=self._columns(plan, placed))
        placed = self.picture.placed(plan)
        count = placed.segmented.count
        channels: list[Channel] = []
        # From the top, as the plan lists them.
        for c in reversed(range(count + 1)):
            channel = self._channel(placed, c)
            if channel is None:
                return None
            channels.append(channel)
        return dataclasses.replace(plan, channels=tuple(channels))

    def _twins(self) -> dict[str, str]:
        """The generator's twins, or the nets without an image paired at
        random."""
        lost = sorted(self.picture.lost)
        if len(lost) < 2 or self.rng.random() < 0.4:
            return dict(self.picture.twins)
        self.rng.shuffle(lost)
        twins: dict[str, str] = {}
        for a, b in zip(lost[::2], lost[1::2], strict=False):
            if self.rng.random() < 0.7:
                twins[a], twins[b] = b, a
        return twins

    def _crossings(self) -> tuple[Crossing, ...]:
        """The generator's crossings in an order at random, each with its
        other net rising or not."""
        found = list(self.base.crossings)
        self.rng.shuffle(found)
        return tuple(
            dataclasses.replace(c, rising=c.falling, falling=c.rising)
            if self.rng.random() < 0.5
            else c
            for c in found
        )

    def _columns(self, plan: RowsPlan, placed: routing.Placed) -> tuple[Seg, ...]:
        """`plan`'s columns, permuted or not, each pair's other listed or
        not."""
        wanted = routing.wanted_columns(
            placed.segmented.places, self.picture.ports, placed.mates, placed.twins
        )
        order = list(plan.columns)
        if self.rng.random() < 0.7:
            self.rng.shuffle(order)
        for k, s in enumerate(order):
            other = placed.mates.get(s, s)
            if other != s and other in wanted and self.rng.random() < 0.5:
                order[k] = other
        return tuple(order)

    def _channel(self, placed: routing.Placed, c: int) -> Channel | None:
        """Channel `c`'s tracks (numbered from the bottom), in an order at
        random that keeps the straps apart, cut into bands at random that
        keep a pair that shares an index together; None if its straps
        can't be ordered."""
        extents = placed.extents[c]
        tracks = extents.tracks
        segmented = placed.segmented
        listed = units(tracks, placed.mates, self.routing)
        below = must_be_below(
            listed, segmented.lower[c], segmented.upper[c], self.routing
        )
        if cycles(listed, below):
            return None
        order: list[tuple[Seg, ...]] = []
        remaining = list(listed)
        while remaining:
            ready = [u for u in remaining if below.get(u, set()) <= set(order)]
            unit = self.rng.choice(ready)
            remaining.remove(unit)
            order.append(unit)
        bands: list[list[Seg]] = [[]]
        seconds: list[tuple[int, Seg, Seg]] = []
        for unit in order:
            if bands[-1] and self.rng.random() < 0.3:
                bands.append([])
            pair = list(unit)
            self.rng.shuffle(pair)
            bands[-1].append(pair[0])
            if len(pair) == 2:
                seconds.append((len(bands) - 1, pair[0], pair[1]))
        # A pair's second track anywhere after its first, in their band.
        for b, first, second in seconds:
            band = bands[b]
            band.insert(self.rng.randint(band.index(first) + 1, len(band)), second)
        optional = sorted(
            Seg(net)
            for net, other in placed.twins.items()
            if Seg(net) not in extents.own
            and Seg(other) in extents.own
            and Seg(net) not in tracks
        )
        for s in optional:
            if self.rng.random() < 0.5:
                band = self.rng.choice(bands)
                band.insert(self.rng.randint(0, len(band)), s)
        if not bands[0]:
            return Channel(source=None)
        return Channel(tuple(tuple(band) for band in bands), source=None)


def _broken(
    rng: random.Random, plan: RowsPlan, nets: Sequence[str], ports: Sequence[str]
) -> tuple[RowsPlan, list[str]]:
    """`plan` with one change at random that may break a rule, and the
    ports, with a net added at random to some."""
    rows, channels = list(plan.rows), list(plan.channels)
    segments = [s for channel in channels for band in channel.bands for s in band]
    parts: list[Part] = ["", "L", "R", "X"]
    seg = Seg(rng.choice([*nets, "nowhere"]), rng.choice(parts))
    k = rng.randrange(len(channels))
    r = rng.randrange(len(rows))
    change = rng.randrange(16)
    if change == 0 and plan.columns:
        columns = list(plan.columns)
        columns.pop(rng.randrange(len(columns)))
        return dataclasses.replace(plan, columns=tuple(columns)), list(ports)
    if change == 1:
        columns = list(plan.columns)
        columns.insert(rng.randint(0, len(columns)), seg)
        return dataclasses.replace(plan, columns=tuple(columns)), list(ports)
    if change == 2 and segments:
        drop = rng.choice(segments)
        channels[k] = Channel(
            tuple(
                tuple(s for s in band if s != drop)
                for band in channels[k].bands
                if band != (drop,)
            ),
            source=None,
        )
        return dataclasses.replace(plan, channels=tuple(channels)), list(ports)
    if change == 3:
        bands = list(channels[k].bands) or [()]
        b = rng.randrange(len(bands))
        bands[b] = (*bands[b], seg)
        channels[k] = Channel(tuple(bands), source=None)
        return dataclasses.replace(plan, channels=tuple(channels)), list(ports)
    if change == 4 and channels[k].bands:
        flat = [s for band in channels[k].bands for s in band]
        rng.shuffle(flat)
        cut = rng.randint(0, len(flat))
        bands = tuple(band for band in (tuple(flat[:cut]), tuple(flat[cut:])) if band)
        channels[k] = Channel(bands, source=None)
        return dataclasses.replace(plan, channels=tuple(channels)), list(ports)
    if change == 5:
        turnable = [i for i, row in enumerate(rows) if isinstance(row, Transistors)]
        i = rng.choice(turnable)
        row = cast(Transistors, rows[i])
        sd: Sd = "down" if row.sd == "up" else "up"
        return plan.with_row(i, sd=sd), list(ports)
    if change == 6:
        twins = Twins(rng.choice(nets), rng.choice([*nets, "nowhere"]), source=None)
        return dataclasses.replace(plan, twins=(*plan.twins, twins)), list(ports)
    if change == 7 and plan.twins:
        return dataclasses.replace(plan, twins=plan.twins[1:]), list(ports)
    if change == 8:
        crossing = Crossing(
            rng.choice(nets),
            rng.choice(nets),
            style="four_tracks",
            pins="one",
            source=None,
        )
        crossings = (*plan.crossings, crossing)
        return dataclasses.replace(plan, crossings=crossings), list(ports)
    if change == 9 and plan.crossings:
        return dataclasses.replace(plan, crossings=plan.crossings[:-1]), list(ports)
    if change == 10:
        rows.pop(r)
        if rng.random() < 0.5:
            channels.pop(rng.randrange(len(channels)))
        return dataclasses.replace(
            plan, rows=tuple(rows), channels=tuple(channels)
        ), list(ports)
    if change == 11:
        rows.insert(r, rows[r])
        if rng.random() < 0.5:
            channels.insert(k, Channel(source=None))
        return dataclasses.replace(
            plan, rows=tuple(rows), channels=tuple(channels)
        ), list(ports)
    if change == 12:
        s = rng.randrange(len(rows))
        rows[r], rows[s] = rows[s], rows[r]
        return dataclasses.replace(plan, rows=tuple(rows)), list(ports)
    if change == 13:
        row = rows[r]
        changed: Row
        if isinstance(row, Transistors):
            choices: list[Row] = [
                dataclasses.replace(row, left=row.left[::-1]),
                dataclasses.replace(row, left=(*row.left, "M99")),
                dataclasses.replace(row, right=None if row.right else row.left),
                dataclasses.replace(row, left=()),
                Taps(rng.choice(nets), source=None),
            ]
            changed = rng.choice(choices)
        else:
            changed = Taps(rng.choice([*nets, "nowhere"]), source=None)
        rows[r] = changed
        return dataclasses.replace(plan, rows=tuple(rows)), list(ports)
    if change == 14:
        bands = list(channels[k].bands)
        bands.insert(rng.randint(0, len(bands)), () if rng.random() < 0.5 else (seg,))
        channels[k] = Channel(tuple(bands), source=None)
        return dataclasses.replace(plan, channels=tuple(channels)), list(ports)
    return plan, [*ports, rng.choice([*nets, "nowhere"])]


class PlansTest(unittest.TestCase):
    maxDiff = None

    def _check(
        self,
        tech: Tech,
        drawn: DrawnRows,
        plan: RowsPlan,
        devices: Mapping[str, circuit_pb2.Mosfet],
        ports: Sequence[str],
    ) -> None:
        """Checks that `drawn`, drawn from `plan`, keeps the library's rules
        and agrees with its shapes."""
        valid = validating.checked(tech, plan, devices, ports)
        placed = valid.placed
        # Validation's copy of `routing.place`'s steps, which `draw` routes
        # from, gives what `place` gives.
        self.assertEqual(
            placed,
            routing.place(
                tech,
                valid.rows,
                valid.built,
                plan,
                valid.image,
                ports,
                valid.lost,
                valid.routing,
            ),
        )
        self.assertIs(drawn.plan, plan)
        self.assertEqual(connectivity.check(drawn.shapes, tech), [])
        drawn_devices = {
            name
            for row in plan.rows
            if isinstance(row, Transistors)
            for name in row.left + (row.right or ())
        }
        self.assertEqual(
            drawn.fingers,
            {n: devices[n].fingers * devices[n].multiplier for n in drawn_devices},
        )
        self.assertEqual(drawn.bbox, Rect.bounding(s.rect for s in drawn.shapes))
        # Pins on full-height "m3" columns, of every port, and the columns
        # of ports' twins over the whole height too.
        self.assertEqual({pin.net for pin in drawn.pins}, set(ports))
        half = dimensions(tech).column // 2
        for s in drawn.full:
            for x in drawn.columns[s]:
                rect = Rect(x - half, drawn.bbox.y0, x + half, drawn.bbox.y1)
                self.assertIn(Shape("m3", rect, s.net), drawn.shapes)
        # Columns: mirror images' and twins' at x and -x, on the side of
        # their terminals off the axis where those are all on one side; a
        # segment that is its own image in a symmetric layout on the axis
        # or as a pair either side of it; and each side of a split net on
        # its side.
        m3 = {(s.net, s.rect.cx) for s in drawn.shapes if s.layer == "m3"}
        terminals = placed.segmented.terminal_x
        centred = routing.centred_segments(placed.segmented, placed.mates, valid.lost)
        for s, xs in drawn.columns.items():
            for x in xs:
                self.assertIn((s.net, x), m3, s)
            if s.part in ("L", "R"):
                side = -1 if s.part == "L" else 1
                self.assertTrue(all(side * x > 0 for x in xs), s)
            if s in centred:
                self.assertTrue(
                    xs == (0,) or (len(xs) == 2 and xs[0] == -xs[1] and xs[1] > 0), s
                )
            other = placed.mates.get(s, s)
            if other == s:
                continue
            if other in drawn.columns:
                self.assertEqual(drawn.columns[other], tuple(sorted(-x for x in xs)), s)
            off = [
                x
                for x in terminals.get(s, []) + [-x for x in terminals.get(other, [])]
                if x
            ]
            if off and len({x > 0 for x in off}) == 1:
                self.assertGreater(xs[0] * off[0], 0, s)
        # Tracks: each listed segment's that has one, at the centre of an
        # "m2" shape of its net, on one of its channel's indices.
        m2 = {(s.net, s.rect.cy) for s in drawn.shapes if s.layer == "m2"}
        count = len(plan.rows)
        expected = {
            (k, s)
            for k, channel in enumerate(plan.channels)
            for band in channel.bands
            for s in band
            if s in placed.extents[count - k].tracks
        }
        self.assertEqual(set(drawn.tracks), expected)
        for (k, s), y in drawn.tracks.items():
            self.assertIn((s.net, y), m2, s)
            self.assertIn(y, drawn.channels[k], s)
            # A track and its mirror image's or twin's, where they don't
            # overlap, on one index, wherever in their band each is listed.
            other = placed.mates.get(s, s)
            spans = placed.extents[count - k].tracks
            if (
                other != s
                and (k, other) in drawn.tracks
                and not overlap(spans[s], spans[other], valid.routing)
            ):
                self.assertEqual(drawn.tracks[(k, other)], y, s)

    def test_plans_that_keep_the_rules_draw_by_them(self) -> None:
        drawn_count = 0
        other = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            rng = random.Random(f"plans {name}")
            for title, (text, devices, ports) in _drawables(tech, rng):
                picture = testing.Picture(tech, text, devices, ports)
                for ups, base in _ways(picture):
                    generated = drawing.draw(tech, base, devices, ports)
                    planner = _Planner(picture, ups, base, rng)
                    for trial in range(PLANS):
                        plan = planner.plan()
                        if plan is None:
                            continue
                        with self.subTest(name, picture=title, ups=ups, trial=trial):
                            problems = validating.validate(tech, plan, devices, ports)
                            self.assertEqual(problems, [], plan)
                            drawn = drawing.draw(tech, plan, devices, ports)
                            self._check(tech, drawn, plan, devices, ports)
                            drawn_count += 1
                            other += drawn.shapes != generated.shapes
        # Most plans differ from the generator's in what they draw.
        self.assertGreater(drawn_count, 500)
        self.assertGreater(other, drawn_count // 2)

    def test_plans_that_break_a_rule_are_plan_errors(self) -> None:
        broken = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            rng = random.Random(f"broken {name}")
            for title, (text, devices, ports) in _drawables(tech, rng):
                picture = testing.Picture(tech, text, devices, ports)
                ways = _ways(picture)
                if not ways:
                    continue
                _, plan = ways[0]
                nets = sorted({n for m in devices.values() for n in (m.d, m.g, m.s)})
                for trial in range(BROKEN):
                    changed, changed_ports = _broken(rng, plan, nets, ports)
                    with self.subTest(name, picture=title, trial=trial):
                        problems = validating.validate(
                            tech, changed, devices, changed_ports
                        )
                        try:
                            drawn = drawing.draw(tech, changed, devices, changed_ports)
                        except PlanError as error:
                            self.assertNotEqual(problems, [])
                            self.assertEqual(error.problems, tuple(problems))
                            broken += 1
                            continue
                        except RowsError as error:
                            # A valid plan whose rows, stacked, are too far
                            # from their tap, as when a row is drawn twice.
                            self.assertEqual(problems, [])
                            self.assertRegex(
                                str(error), r"^line \d+: the nearest `tap\("
                            )
                            continue
                        self.assertEqual(problems, [])
                        self._check(tech, drawn, changed, devices, changed_ports)
        self.assertGreater(broken, 500)


if __name__ == "__main__":
    unittest.main()
