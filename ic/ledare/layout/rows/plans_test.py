"""Tests the rows library on plans that the generator doesn't make, as
blocks may edit or write them.

The generator's plans are all that the golden test and generating_test
draw, so the library's rules (`routing.place_columns`, the twins' and lost
nets' tracks, `channels.pack_tracks`) have otherwise run only on its
choices. Here each of `testing`'s pictures that can be laid out, and
random pictures of `routing_test`'s kind, on each PDK, are planned in each
of the first `WAYS` ways of turning their rows, those of them that route
(through `testing.Picture`, which runs the generator's steps for a given
way), and the plan is changed at random within the library's rules: the
columns' placing order permuted and the other of a pair listed, the
crossings in channels at random (half of them above the rows, where the
generator puts them) and reordered within each, the other net of a pair
rising and pins on one side or both, each port's pins reaching over the
cell's height or to its top or bottom edge (where the ports' edges, given
to validation, say that a parent joins them), as its mirror image's or
twin's do if that is a port too, the nets without an image paired as twins
otherwise, and each channel's tracks in another order that keeps the
straps apart, cut into other bands that keep a segment with its mirror
image or twin where their tracks don't overlap, a pair's second track
anywhere after its first in their band, and twins that may be listed where
only their columns would give them a track listed or not. Each such plan
must validate, and its drawing must keep the library's rules: mirror
images' and twins' columns at x and -x, on the side of their terminals off
the axis, a segment that is its own image on the axis or as a pair either
side of it, each side of a split net on its side; mirror images' and
twins' tracks on one index where they don't overlap; each pin, and each
port's twin's column, reaching as its port's statement says, which
`pinning.unplanned` finds from the drawn shapes too; each pair crossing
the axis in its channel, which `techniques.misplaced` finds from the drawn
shapes; each net connected, and only to itself; the taps' checks passed;
and what `DrawnRows` says agrees with the shapes. And validation's copy of
`routing.place`'s steps, which `draw` routes from, must give what `place`
gives.

Then plans that may break a rule, each a plan of the generator's with one
change at random (a statement dropped, added, moved, turned or doubled, a
port's pins reaching an edge that no edge of the ports' asks for, a
crossing's pins on both sides, a crossing in another channel, even one
that the plan doesn't have or below a crossing listed after it, a port
added): each that doesn't validate must be a PlanError from `draw` with
validation's problems, never another exception; each that does must draw,
as above, or be a row too far from its tap, which shows only once the rows
are stacked (a row drawn twice moves the others away).
"""

from __future__ import annotations

import dataclasses
import random
import unittest
from collections.abc import Mapping, Sequence
from typing import cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import connectivity, pinning, techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import (
    PlanError,
    RowsError,
    drawing,
    generating,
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
    Edge,
    Group,
    Part,
    Pins,
    Plan,
    Port,
    Reach,
    Row,
    Sd,
    Seg,
    Stack,
    Style,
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


def _edges(plan: Stack) -> dict[str, Edge]:
    """The edges where a parent joins the ports of `plan` whose pins reach
    one edge only: the edge they reach, which their reach keeps."""
    edges: dict[str, Edge] = {}
    for port in plan.ports:
        if port.reach == "top":
            edges[port.net] = "top"
        elif port.reach == "bottom":
            edges[port.net] = "bottom"
    return edges


def _ways(picture: testing.Picture) -> list[tuple[tuple[bool, ...], Stack]]:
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
        base: Stack,
        rng: random.Random,
    ) -> None:
        self.picture = picture
        self.ups = ups
        self.base = base
        self.rng = rng
        self.routing = dimensions(picture.tech)

    def plan(self) -> Stack | None:
        """A plan at random, or None if its twins leave a channel whose
        straps can't be ordered."""
        try:
            twins = self._twins()
            plan = self.picture.plan(
                self.ups,
                twins=twins,
                crossings=self._crossings(),
                reaches=self._reaches(twins),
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
        """The generator's crossings, each in a channel at random (above the
        rows, where the generator puts it, half the time), in an order at
        random within each, from the lowest up, each with its other net
        rising or not, and its pins on one side or both."""
        found = list(self.base.crossings)
        self.rng.shuffle(found)
        last = len(self.base.rows)
        changed: list[Crossing] = []
        for c in found:
            if self.rng.random() < 0.5:
                c = dataclasses.replace(c, rising=c.falling, falling=c.rising)
            pins: Pins = self.rng.choice(["one", "both"])
            style: Style = self.rng.choice(["four_tracks", "two_tracks"])
            channel = self.rng.randint(1, last) if self.rng.random() < 0.5 else 0
            changed.append(
                dataclasses.replace(c, pins=pins, channel=channel, style=style)
            )
        return tuple(sorted(changed, key=lambda c: -c.channel))

    def _reaches(self, twins: Mapping[str, str]) -> dict[str, Reach]:
        """Each port's pins reaching at random: over the cell's height, or
        to its top or bottom edge; a port's as its mirror image's or its
        twin's, if that is a port too (see `twins`, each twin's twin)."""
        choices: list[Reach] = ["full", "top", "bottom"]
        image = self.picture.image
        reaches: dict[str, Reach] = {}
        for port in self.picture.ports:
            mate = image.get(port, twins.get(port, ""))
            reaches[port] = reaches.get(mate, self.rng.choice(choices))
        return reaches

    def _columns(self, plan: Stack, placed: routing.Placed) -> tuple[Seg, ...]:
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
    rng: random.Random, plan: Stack, nets: Sequence[str], ports: Sequence[str]
) -> tuple[Stack, list[str]]:
    """`plan` with one change at random that may break a rule, and the
    ports, with a net added at random to some."""
    rows, channels = list(plan.rows), list(plan.channels)
    segments = [s for channel in channels for band in channel.bands for s in band]
    parts: list[Part] = ["", "L", "R", "X"]
    seg = Seg(rng.choice([*nets, "nowhere"]), rng.choice(parts))
    k = rng.randrange(len(channels))
    r = rng.randrange(len(rows))
    change = rng.randrange(20)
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
        return plan._with_row_index(i, sd=sd), list(ports)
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
        rows.insert(r, dataclasses.replace(rows[r], _identity=object()))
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
    if change == 15 and plan.ports:
        # A port's pins reaching one edge, which no edge asks for.
        reach: Reach = rng.choice(["top", "bottom"])
        changed_ports = list(plan.ports)
        p = rng.randrange(len(changed_ports))
        changed_ports[p] = dataclasses.replace(changed_ports[p], reach=reach)
        return dataclasses.replace(plan, ports=tuple(changed_ports)), list(ports)
    if change == 16 and plan.ports:
        changed_ports = list(plan.ports)
        changed_ports.pop(rng.randrange(len(changed_ports)))
        return dataclasses.replace(plan, ports=tuple(changed_ports)), list(ports)
    if change == 17:
        port = Port(rng.choice([*nets, "nowhere"]), reach="full", source=None)
        return dataclasses.replace(plan, ports=(*plan.ports, port)), list(ports)
    if change == 18 and plan.crossings:
        crossings = list(plan.crossings)
        c = rng.randrange(len(crossings))
        crossings[c] = dataclasses.replace(crossings[c], pins="both")
        return dataclasses.replace(plan, crossings=tuple(crossings)), list(ports)
    if change == 19 and plan.crossings:
        # In another channel, the plan's or not, kept where it is listed.
        crossings = list(plan.crossings)
        c = rng.randrange(len(crossings))
        channel = rng.randint(-1, len(rows) + 1)
        crossings[c] = dataclasses.replace(crossings[c], channel=channel)
        return dataclasses.replace(plan, crossings=tuple(crossings)), list(ports)
    return plan, [*ports, rng.choice([*nets, "nowhere"])]


class PlansTest(unittest.TestCase):
    maxDiff = None

    def _check(
        self,
        tech: Tech,
        drawn: DrawnRows,
        plan: Stack,
        devices: Mapping[str, circuit_pb2.Mosfet],
        ports: Sequence[str],
    ) -> None:
        """Checks that `drawn`, drawn from `plan`, keeps the library's rules
        and agrees with its shapes."""
        valid = validating.checked(tech, plan, devices, ports, _edges(plan))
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
        self.assertIs(drawn.plan.placement, plan)
        self.assertEqual(connectivity.check(drawn.shapes, tech), [])
        drawn_devices = {
            name
            for row in plan.cell_rows()
            if isinstance(row, Transistors)
            for name in row.left + (row.right or ())
        }
        self.assertEqual(
            drawn.fingers,
            {n: devices[n].fingers * devices[n].multiplier for n in drawn_devices},
        )
        self.assertEqual(drawn.bbox, Rect.bounding(s.rect for s in drawn.shapes))
        # Pins on "m3" columns, of every port, and the columns of ports'
        # twins, reaching as their ports' statements say: over the whole
        # height, or from the column's lowest "m3" to the top, or from its
        # highest to the bottom, as the rows' wiring drew them: the shapes
        # before the pins and the twins' columns, which are drawn last.
        self.assertEqual({pin.net for pin in drawn.pins}, set(ports))
        reaches = {p.net: p.reach for p in plan.ports}
        self.assertEqual(drawn.full, {s for s, r in drawn.reach.items() if r == "full"})
        wired = len(drawn.shapes) - sum(len(drawn.columns[s]) for s in drawn.reach)
        half = dimensions(tech).column // 2
        box = drawn.bbox
        columns: list[Shape] = []
        for s, reach in drawn.reach.items():
            port = s.net if s.net in reaches else placed.twins[s.net]
            self.assertEqual(reach, reaches[port], s)
            for x in drawn.columns[s]:
                m3 = [
                    t.rect
                    for t in drawn.shapes[:wired]
                    if t.layer == "m3" and t.net == s.net and t.rect.x0 <= x < t.rect.x1
                ]
                y0 = box.y0 if reach != "top" else min(r.y0 for r in m3)
                y1 = box.y1 if reach != "bottom" else max(r.y1 for r in m3)
                columns.append(Shape("m3", Rect(x - half, y0, x + half, y1), s.net))
        self.assertCountEqual(drawn.shapes[wired:], columns)
        self.assertEqual(
            drawn.shapes[wired : wired + len(drawn.pins)],
            tuple(Shape("m3", pin.rect, pin.net) for pin in drawn.pins),
        )
        self.assertEqual(
            pinning.unplanned(tech, drawn.pins, drawn.shapes, drawn.bbox, plan), []
        )
        self.assertEqual(techniques.misplaced(drawn.shapes, drawn.bbox, plan), [])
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
        count = len(plan.cell_rows())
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
                    generated = drawing.draw(tech, Plan(placement=base), devices, ports)
                    planner = _Planner(picture, ups, base, rng)
                    for trial in range(PLANS):
                        plan = planner.plan()
                        if plan is None:
                            continue
                        with self.subTest(name, picture=title, ups=ups, trial=trial):
                            edges = _edges(plan)
                            problems = validating.validate(
                                tech, plan, devices, ports, edges
                            )
                            self.assertEqual(problems, [], plan)
                            try:
                                drawn = drawing.draw(
                                    tech, Plan(placement=plan), devices, ports, edges
                                )
                            except RowsError as error:
                                # A crossing's four tracks between a row and
                                # its tap may put it out of reach, which
                                # shows only once the rows are stacked.
                                self.assertTrue(any(c.channel for c in plan.crossings))
                                self.assertRegex(
                                    str(error), r"^line \d+: the nearest `tap\("
                                )
                                continue
                            self._check(tech, drawn, plan, devices, ports)
                            drawn_count += 1
                            other += drawn.shapes != generated.shapes
        # Most plans differ from the generator's in what they draw.
        self.assertGreater(drawn_count, 500)
        self.assertGreater(other, drawn_count // 2)

    def test_rows_in_groups_that_share_draw_as_without_them(self) -> None:
        """The shared-group oracle: any run of neighbouring rows that holds
        a row of transistors, of `testing`'s pictures and random ones, put
        in a group (`group_rows`), and a run of its rows in a group inside
        it, draws the shapes, pins, columns and tracks of the plan without
        them, whose description differs only by the groups' lines; and
        each group's region is its rows across the cell."""
        wrapped = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            rng = random.Random(f"groups {name}")
            for title, (text, devices, ports) in _drawables(tech, rng):
                try:
                    plan = generating.generate(tech, text, devices, ports)
                except RowsError:
                    continue
                plain = drawing.draw(tech, Plan(placement=plan), devices, ports)
                rows = plan.rows
                runs = [
                    (a, b)
                    for a in range(len(rows))
                    for b in range(a, len(rows))
                    if any(isinstance(r, Transistors) for r in rows[a : b + 1])
                ]
                for a, b in rng.sample(runs, min(4, len(runs))):
                    inner = [
                        (c, d)
                        for c in range(a, b + 1)
                        for d in range(c, b + 1)
                        if any(isinstance(r, Transistors) for r in rows[c : d + 1])
                    ]
                    c, d = rng.choice(inner)
                    with self.subTest(name, picture=title, run=(a, b), inner=(c, d)):
                        grouped = plan._group_indices("outer", a, b)
                        grouped = grouped._group_indices("inner", c, d)
                        drawn = drawing.draw(
                            tech, Plan(placement=grouped), devices, ports
                        )
                        self.assertEqual(drawn.shapes, plain.shapes)
                        self.assertEqual(drawn.pins, plain.pins)
                        self.assertEqual(drawn.bbox, plain.bbox)
                        self.assertEqual(drawn.columns, plain.columns)
                        self.assertEqual(drawn.tracks, plain.tracks)
                        self.assertEqual(drawn.channels, plain.channels)
                        lines = drawn.description.splitlines()
                        self.assertEqual(
                            [line for line in lines if not line.startswith("group ")],
                            plain.description.splitlines(),
                        )
                        self.assertEqual(
                            [line.split(" at ")[0] for line in lines[-2:]],
                            ["group outer", "group inner"],
                        )
                        # Each group's region: across the cell, holding its
                        # rows' diffusion and taps, and none of the others',
                        # between the channels above and below it.
                        bands = techniques.bands(drawn.shapes, drawn.bbox)
                        self.assertEqual(len(bands), len(rows))
                        for group, first, last in (("outer", a, b), ("inner", c, d)):
                            region = drawn.groups[group]
                            self.assertEqual(
                                (region.x0, region.x1), (drawn.bbox.x0, drawn.bbox.x1)
                            )
                            for k, (y0, y1) in enumerate(bands):
                                inside = region.y0 <= y0 and y1 <= region.y1
                                outside = y1 <= region.y0 or region.y1 <= y0
                                self.assertTrue(
                                    inside if first <= k <= last else outside,
                                    (group, k),
                                )
                            self.assertTrue(
                                all(y > region.y1 for y in drawn.channels[first])
                            )
                            self.assertTrue(
                                all(y < region.y0 for y in drawn.channels[last + 1])
                            )
                        wrapped += 1
        self.assertGreater(wrapped, 300)

    def test_clear_groups_keep_other_nets_columns_off_their_rows(self) -> None:
        """Runs of neighbouring rows that hold a row of transistors, of
        `testing`'s pictures and random ones, put in a group whose columns
        are clear: as an edit of the generator's plan, whose columns' order
        was made without it, and completed by the generator. Each plan
        validates, draws by the library's rules (`_check`), and the check
        from the cell finds no m3 of another net over the group's span, its
        rows and their diffusion's extent, where the plan without the
        group, stated clear, has some in many of them. An edited plan's
        channels may list the tracks of twins that the moved columns give
        or take otherwise, which validation says."""
        kept = 0
        crossed = 0
        stale = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            rng = random.Random(f"clear {name}")
            for title, (text, devices, ports) in _drawables(tech, rng):
                try:
                    plan = generating.generate(tech, text, devices, ports)
                except RowsError:
                    continue
                plain = drawing.draw(tech, Plan(placement=plan), devices, ports)
                rows = plan.rows
                runs = [
                    (a, b)
                    for a in range(len(rows))
                    for b in range(a, len(rows))
                    if any(isinstance(r, Transistors) for r in rows[a : b + 1])
                ]
                for a, b in rng.sample(runs, min(3, len(runs))):
                    edited = plan._group_indices("pair", a, b, columns="clear")
                    crossed += bool(
                        techniques.uncleared(plain.shapes, plain.bbox, edited, devices)
                    )
                    partial = testing.rows_of(text)
                    group = Group(
                        "pair", partial[a : b + 1], extent="shared", columns="clear"
                    )
                    completed = generating._complete_rows(
                        tech, (*partial[:a], group, *partial[b + 1 :]), devices, ports
                    )
                    for kind, clear in (("edited", edited), ("completed", completed)):
                        with self.subTest(name, picture=title, run=(a, b), plan=kind):
                            problems = validating.validate(tech, clear, devices, ports)
                            if kind == "edited" and problems:
                                # A column moved off the group may give its
                                # twin a track, or take one, that the plan
                                # made without the group doesn't list, as
                                # with_row's turning may leave the tracks
                                # stale; the channels say so.
                                self.assertTrue(
                                    all(
                                        p.path.startswith("channels[") for p in problems
                                    ),
                                    problems,
                                )
                                stale += 1
                                continue
                            self.assertEqual(problems, [])
                            drawn = drawing.draw(
                                tech, Plan(placement=clear), devices, ports
                            )
                            self._check(tech, drawn, clear, devices, ports)
                            self.assertEqual(
                                techniques.uncleared(
                                    drawn.shapes, drawn.bbox, clear, devices
                                ),
                                [],
                            )
                            kept += 1
        self.assertGreater(kept, 400)
        self.assertGreater(crossed, 30)
        self.assertLess(stale, kept // 20)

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
                            drawn = drawing.draw(
                                tech, Plan(placement=changed), devices, changed_ports
                            )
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
