"""Tests the rows engine's generator (`generating`): the plans it makes of
the tests' pictures, their sources, that they validate, the ways of
turning the rows it lists and tries, the twins it pairs, the order of a
channel's tracks in bands, that a plan it makes draws the same once
stored and read back, and how it completes a partial plan: the rows that
a block's items state, with their turnings stated or open."""

from __future__ import annotations

import dataclasses
import inspect
import random
import re
import unittest
from collections.abc import Sequence
from typing import cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows import (
    RowsError,
    drawing,
    generating,
    planning,
    testing,
    validate,
)
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import (
    Crossing,
    Group,
    Item,
    PartialRow,
    Plan,
    Port,
    Row,
    Seg,
    Stack,
    Taps,
    Transistors,
    Twins,
    crossing,
    group,
    rows_of,
    segs,
    tap,
    tracks,
)
from ic.ledare.layout.rows.plan import (
    _stack_from_proto as from_proto,
)
from ic.ledare.layout.rows.plan import (
    _stack_to_proto as to_proto,
)
from ic.ledare.schematic.schematic import Netlist


def _full(nets: str) -> tuple[Port, ...]:
    """The ports `nets`, separated by spaces, with their pins over the cell's
    height, as the generator states them."""
    return tuple(Port(net, reach="full") for net in nets.split())


# The inverter's plan (`testing.INVERTER`), on both PDKs: its rows turned
# to put each source on its tap's rail.
INVERTER = Stack(
    rows=(
        Taps("vdd"),
        Transistors(("MP",), sd="up"),
        Transistors(("MN",), sd="down"),
        Taps("vss"),
    ),
    twins=(),
    crossings=(),
    ports=_full("a y vdd vss"),
    columns=segs("a vdd vss y"),
    channels=(
        tracks(),
        tracks("y"),
        tracks("a"),
        tracks("y"),
        tracks(),
    ),
)

# A five-transistor OTA's (`testing.MIRROR_LOAD`), on both PDKs: x and out,
# which have no image, are twins; the inputs' columns are placed first, with
# inp's, then the twins', then those that span the most.
MIRROR_LOAD = Stack(
    rows=(
        Taps("vdd"),
        Transistors(("M3",), ("M4",), sd="up"),
        Transistors(("M1",), ("M2",), sd="up"),
        Transistors(("M5",), ("M5",), sd="down"),
        Taps("vss"),
    ),
    twins=(Twins("out", "x"),),
    crossings=(),
    ports=_full("inp inn out bias vdd vss"),
    columns=segs("inn out bias vdd vss t"),
    channels=(
        tracks(),
        tracks("x out"),
        tracks("t x out"),
        tracks("bias inp inn"),
        tracks("t"),
        tracks(),
    ),
)

# A cross-coupled quad's (`testing.QUAD`) on gf180mcuD: its inputs and its
# outputs cross, in the order of their names, i1 and o1 rising.
QUAD = Stack(
    rows=(
        Taps("vdd"),
        Transistors(("M3",), ("M4",), sd="down"),
        Transistors(("M1", "M2"), ("M1", "M2"), sd="up"),
        Transistors(("M2", "M1"), ("M2", "M1"), sd="up"),
        Transistors(("M0",), ("M0",), sd="down"),
        Taps("vss"),
    ),
    twins=(),
    crossings=(
        Crossing("i1", "i2", style="four_tracks", pins="one"),
        Crossing("o1", "o2", style="four_tracks", pins="one"),
    ),
    ports=_full("i1 i2 o1 o2 b bias vdd vss"),
    columns=segs("i1(L) i1(R) o1(L) o1(R) b bias vdd vss t"),
    channels=(
        tracks(),
        tracks("b"),
        tracks("t vdd o2(L) o1(R) o1(L) o2(R)"),
        tracks("t o2(L) o1(L) o2(R) o1(R) i1(L) i2(R) i2(L) i1(R)"),
        tracks("i2(L) bias i1(R) i1(L) i2(R)"),
        tracks("t"),
        tracks(),
    ),
)


def _plan(name: str, picture: str) -> Stack:
    """The generator's plan of `testing`'s picture `picture` on PDK `name`,
    with its ports."""
    tech = testing.tech(name)
    text, devices, ports = testing.pictures(tech.pdk)[picture]
    return generating.generate(tech, text, devices, ports)


class PlansTest(unittest.TestCase):
    maxDiff = None

    def test_the_plans_of_the_tests_pictures(self) -> None:
        """The quad's columns are placed alike on both PDKs, but the
        tracks of two of its channels are in another order on sky130A,
        where the straps from its middle rows are elsewhere."""
        sky130 = QUAD.with_tracks(
            3, "t o2(L) o1(R) o1(L) o2(R) i1(L) i2(R) i2(L) i1(R)"
        ).with_tracks(4, "bias i2(L) i1(L) i2(R) i1(R)")
        cases = {
            "inverter": {"gf180mcuD": INVERTER, "sky130A": INVERTER},
            "mirror_load": {"gf180mcuD": MIRROR_LOAD, "sky130A": MIRROR_LOAD},
            "quad": {"gf180mcuD": QUAD, "sky130A": sky130},
        }
        for picture, plans in cases.items():
            for name, expected in plans.items():
                with self.subTest(name, picture=picture):
                    self.assertEqual(_plan(name, picture), expected)

    def test_rows_whose_cheapest_turning_cant_be_routed_are_turned_another_way(
        self,
    ) -> None:
        """`TURNED`'s straps cross in the channel between its transistor
        rows if they are turned the cheapest way: both rows' sources and
        drains are up in its plan, which isn't that way."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "b", "d", "f", "vdd", "vss"]
                picture = testing.Picture(
                    tech, testing.TURNED, testing.turned(tech.pdk), ports
                )
                plan = _plan(name, "turned")
                sds = [r.sd for r in plan.rows if isinstance(r, Transistors)]
                self.assertEqual(sds, ["up", "up"])
                self.assertNotEqual(picture.ways[0], (True, True))
                self.assertEqual(plan, picture.plan((True, True)))

    def test_rows_that_cant_be_routed_however_turned_have_no_plan(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            r"^channels\[1\]: the straps of a, b, d cross each other's tracks "
            "whichever way they are ordered, however the rows are turned; try "
            "another order of rows or of the transistors in them$",
        ):
            _plan("sky130A", "stuck")

    def test_a_plans_rows_have_their_lines_and_nothing_else_a_source(
        self,
    ) -> None:
        """The rows' sources are their lines in the picture; the plan and
        its other statements have none, so that a message about them names
        no line of the generator's."""
        for name in testing.PDKS:
            for picture in ("inverter", "quad", "mirror_load"):
                with self.subTest(name, picture=picture):
                    plan = _plan(name, picture)
                    text = testing.pictures(testing.tech(name).pdk)[picture][0]
                    lines = [
                        f"line {k}"
                        for k, line in enumerate(text.splitlines(), start=1)
                        if line.split("#")[0].strip()
                    ]
                    self.assertEqual([r.source for r in plan.rows], lines)
                    others = [plan, *plan.twins, *plan.crossings, *plan.channels]
                    self.assertEqual({s.source for s in others}, {None})


def _items(picture: str) -> list[Item]:
    """`picture`'s rows as a block writes them: each tap row `tap(...)`, and
    each other row its row string."""
    items: list[Item] = []
    for line in picture.splitlines():
        text = line.split("#", 1)[0].strip()
        if text:
            words = text.split()
            items.append(tap(words[1]) if words[0] == "tap" else text)
    return items


def _unsourced(message: str) -> str:
    """`message` without the source of the statement it starts with, a
    picture's line or this file's."""
    return re.sub(r"^(line \d+|generating_test\.py:\d+): ", "", message)


def _drawables(name: str, trials: int) -> list[testing.Drawable]:
    """The tests' pictures on PDK `name`, those that can't be laid out, and
    `trials` random ones, with a tap row above them or not."""
    tech = testing.tech(name)
    drawables = [
        *testing.pictures(tech.pdk).values(),
        *testing.faulty(tech.pdk).values(),
    ]
    rng = random.Random(f"complete {name}")
    for trial in range(trials):
        picture, transistors, ports = testing.random_picture(
            rng, 6, tap_above=trial % 2 == 1
        )
        drawables.append((picture, testing.nmos(tech.pdk, *transistors), ports))
    return drawables


class CompleteTest(unittest.TestCase):
    """Completing a partial plan: the rows that items state, each turning
    stated kept, the open ones searched, and the rest decided for them."""

    maxDiff = None

    def test_column_classes_prioritize_whole_pairs_and_internal_nets(self) -> None:
        cases = (
            (("bias",), ("inp",), "bias out vdd vss t inn"),
            (("bias",), ("bias",), "bias inn out vdd vss t"),
            (("x",), ("out",), "out inn bias vdd vss t"),
            (("t",), (), "t inn out bias vdd vss"),
            ((), ("x",), "inn bias vdd vss t out"),
            (("bias", "t"), ("inp", "out"), "bias t vdd vss inn out"),
        )
        for name in testing.PDKS:
            tech = testing.tech(name)
            text, devices, ports = testing.pictures(tech.pdk)["mirror_load"]
            partial = Plan(placement=Stack(rows=testing.rows_of(text)))
            for sensitive, aggressors, expected in cases:
                with self.subTest(
                    name=name, sensitive=sensitive, aggressors=aggressors
                ):
                    completed = generating.complete(
                        tech,
                        partial,
                        devices,
                        ports,
                        sensitive=sensitive,
                        aggressors=aggressors,
                    )
                    self.assertEqual(completed.placement.columns, segs(expected))
                    self.assertEqual(
                        generating.complete(
                            tech,
                            partial,
                            devices,
                            ports,
                            sensitive=tuple(reversed(sensitive)),
                            aggressors=tuple(reversed(aggressors)),
                        ),
                        completed,
                    )
                    self.assertEqual(
                        validate(tech, completed.placement, devices, ports), []
                    )
                    drawing.draw(tech, completed, devices, ports)
                    self.assertEqual(
                        generating.complete(
                            tech,
                            completed,
                            devices,
                            ports,
                            sensitive=aggressors,
                            aggressors=sensitive,
                        ),
                        completed,
                    )

    def test_items_that_state_a_pictures_rows_complete_to_its_plan(self) -> None:
        """Each line of a picture written as an item, a row string or
        `tap(...)`, and read as `Layout.rows` reads items: their completion
        is the picture's plan, or the picture's error but for its line, for
        the tests' pictures, those that can't be laid out, and 150 random
        ones on each PDK."""
        planned = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            for k, (picture, devices, ports) in enumerate(_drawables(name, 150)):
                with self.subTest(name, picture=k):
                    rows = rows_of(_items(picture))
                    try:
                        expected = generating.generate(tech, picture, devices, ports)
                    except RowsError as error:
                        with self.assertRaises(RowsError) as raised:
                            generating._complete_rows(tech, rows, devices, ports)
                        self.assertEqual(
                            _unsourced(str(raised.exception)), _unsourced(str(error))
                        )
                        continue
                    plan = generating._complete_rows(tech, rows, devices, ports)
                    self.assertEqual(plan, expected)
                    self.assertEqual(plan.describe(), expected.describe())
                    planned += 1
        self.assertGreater(planned, 200)

    def test_stating_the_generators_own_turnings_changes_nothing(self) -> None:
        """Of the rows of the tests' pictures and random ones, any of them
        turned as the generator turns them, and all of them: the first way
        that routes among those that agree with the stated turnings is the
        generator's, so the completion is the generator's plan."""
        rng = random.Random("stated")
        stated = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            for k, (picture, devices, ports) in enumerate(_drawables(name, 100)):
                try:
                    plan = generating.generate(tech, picture, devices, ports)
                except RowsError:
                    continue
                rows = testing.rows_of(picture)
                some = [
                    dataclasses.replace(r, sd=p.sd)
                    if isinstance(r, Transistors)
                    and isinstance(p, Transistors)
                    and rng.random() < 0.5
                    else r
                    for r, p in zip(rows, plan.rows, strict=True)
                ]
                for kind, partial in (("some", some), ("all", plan.rows)):
                    with self.subTest(name, picture=k, stated=kind):
                        completed = generating._complete_rows(
                            tech, partial, devices, ports
                        )
                        self.assertEqual(completed, plan)
                stated += 1
        self.assertGreater(stated, 150)

    def test_a_turning_stated_otherwise_is_kept_and_the_rest_decided_for_it(
        self,
    ) -> None:
        """The inverter's PMOS with its sources and drains down, where the
        generator turns them up: the plan keeps it so, turns the NMOS as
        the search does among the ways that turn the PMOS so, and decides
        the columns and the tracks for those turnings; it validates and
        draws. So does the quad with its pair's upper row turned down, the
        other rows searched."""
        cases: list[tuple[str, int, bool]] = [
            ("inverter", 1, False),
            ("quad", 2, False),
        ]
        for name in testing.PDKS:
            tech = testing.tech(name)
            for picture, k, up in cases:
                with self.subTest(name, picture=picture):
                    text, devices, ports = testing.pictures(tech.pdk)[picture]
                    rows = list(testing.rows_of(text))
                    rows[k] = dataclasses.replace(rows[k], sd="up" if up else "down")
                    plan = generating._complete_rows(tech, rows, devices, ports)
                    generated = generating.generate(tech, text, devices, ports)
                    self.assertNotEqual(plan.rows[k], generated.rows[k])
                    self.assertEqual(plan.rows[k], rows[k])
                    # The row's turning, bottom up, among the transistor rows.
                    transistors = [
                        j for j, r in enumerate(rows) if isinstance(r, Transistors)
                    ]
                    i = len(transistors) - 1 - transistors.index(k)
                    drawn = testing.Picture(tech, text, devices, ports)
                    ways = [ups for ups in drawn.ways if ups[i] == up]
                    self.assertEqual(
                        plan, generating.first_way(tech, drawn.draft, ways, ports)
                    )
                    self.assertEqual(validate(tech, plan, devices, ports), [])
                    drawing.draw(tech, Plan(placement=plan), devices, ports)

    def test_a_rows_dummies_are_kept(self) -> None:
        """Dummies at the ends of the tests' pictures' rows, stated in some
        of them: the plan keeps them as stated. Where a row ends on its
        bulk at both ends, its dummies are tied where they are and give
        routing nothing, so the generator decides what it decides without
        them; and the plans validate and draw, with the dummies that each
        row states reported."""
        rng = random.Random("dummies")
        unchanged = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            for picture, (text, devices, ports) in testing.pictures(tech.pdk).items():
                try:
                    plain = generating.generate(tech, text, devices, ports)
                except RowsError:
                    continue
                planned, _ = testing.planned(text, devices)
                # Bottom up, as planned; the rows from the top down.
                mos_rows = [r for r in planned if isinstance(r, planning.MosRow)]
                on_bulk = [
                    all(net == row.bulk for net in row.ends())
                    for row in reversed(mos_rows)
                ]
                rows = list(testing.rows_of(text))
                stated: dict[int, int] = {}
                transistors = [
                    k for k, r in enumerate(rows) if isinstance(r, Transistors)
                ]
                for k in transistors:
                    if rng.random() < 0.6:
                        stated[k] = rng.choice((1, 2))
                        rows[k] = dataclasses.replace(rows[k], dummies=stated[k])
                with self.subTest(name, picture=picture, dummies=stated):
                    plan = generating._complete_rows(tech, rows, devices, ports)
                    for k, row in enumerate(plan.rows):
                        if isinstance(row, Transistors):
                            self.assertEqual(row.dummies, stated.get(k, 0))
                    if all(on_bulk[transistors.index(k)] for k in stated):
                        self.assertEqual(
                            dataclasses.replace(
                                plan,
                                rows=tuple(
                                    dataclasses.replace(r, dummies=0)
                                    if isinstance(r, Transistors)
                                    else r
                                    for r in plan.rows
                                ),
                            ),
                            plain,
                        )
                        unchanged += 1
                    self.assertEqual(validate(tech, plan, devices, ports), [])
                    drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                    # A row's two outer ends, each half's if it is mirrored.
                    self.assertEqual(
                        sum(m.fingers for m in drawn.dummies),
                        2 * sum(stated.values()),
                    )
        self.assertGreater(unchanged, 3)

    def test_the_rows_sources_are_kept(self) -> None:
        """A partial plan's rows are the completed plan's, sources and all;
        its other statements have none."""
        tech = testing.tech("sky130A")
        text, devices, ports = testing.pictures(tech.pdk)["mirror_load"]
        rows: tuple[Row, ...] = tuple(
            dataclasses.replace(r, source=f"ota_layout.py:{25 + k}")
            for k, r in enumerate(testing.rows_of(text))
        )
        plan = generating._complete_rows(tech, rows, devices, ports)
        self.assertEqual([r.source for r in plan.rows], [r.source for r in rows])
        others = [plan, *plan.twins, *plan.crossings, *plan.channels]
        self.assertEqual({s.source for s in others}, {None})

    def test_no_rows_is_an_error(self) -> None:
        tech = testing.tech("sky130A")
        with self.assertRaisesRegex(
            RowsError, "^there are no rows; give them from the top down$"
        ):
            generating._complete_rows(tech, (), {}, [])

    def test_rows_that_route_no_way_say_which_were_turned(self) -> None:
        """`STUCK`'s straps cross however its rows are turned: with one
        turning stated, the others were searched, and with every turning
        stated, none."""
        tech = testing.tech("sky130A")
        text, devices, _ = testing.pictures(tech.pdk)["stuck"]
        rows = list(testing.rows_of(text))
        one = [dataclasses.replace(rows[0], sd="up"), *rows[1:]]
        both = [*one[:1], dataclasses.replace(rows[1], sd="down"), *rows[2:]]
        advice = (
            "; leave more turnings open, or try another order of rows or of the "
            "transistors in them$"
        )
        for partial, tried in (
            (one, ", however the rows whose turning is open are turned"),
            (both, ", with every row turned as stated"),
        ):
            with self.subTest(tried):
                with self.assertRaisesRegex(
                    RowsError, rf"^channels\[\d+\]: .*{re.escape(tried)}{advice}"
                ):
                    generating._complete_rows(tech, partial, devices, [])


def _runs(rows: Sequence[Row]) -> list[tuple[int, int]]:
    """The runs of neighbouring `rows` that hold a row of transistors, as
    the first and the last of each, from the top."""
    return [
        (a, b)
        for a in range(len(rows))
        for b in range(a, len(rows))
        if any(isinstance(r, Transistors) for r in rows[a : b + 1])
    ]


def _wrapped(rows: Sequence[Row], a: int, b: int, name: str) -> tuple[Row, ...]:
    """`rows` with rows `a` to `b` in a group named `name` that shares its
    extent."""
    held = tuple(rows[a : b + 1])
    group = Group(name, held, extent="shared", columns="any")
    return (*rows[:a], group, *rows[b + 1 :])


class GroupsTest(unittest.TestCase):
    """Groups among a partial plan's rows: the generator completes the
    cell's rows as it would without them, and keeps them where they
    stand."""

    maxDiff = None

    def test_rows_in_groups_complete_as_the_rows_without_them(self) -> None:
        """Runs of neighbouring rows that hold a row of transistors, of the
        tests' pictures and random ones, in a group, and a run of that
        group's rows in a group inside it: the completion is the
        generator's plan of the picture with its rows so grouped, which
        `group_rows` makes of it; and its error, if it has none."""
        rng = random.Random("groups")
        completed = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            for k, (picture, devices, ports) in enumerate(_drawables(name, 40)):
                rows = testing.rows_of(picture)
                runs = _runs(rows)
                for a, b in rng.sample(runs, min(3, len(runs))):
                    with self.subTest(name, picture=k, run=(a, b)):
                        partial = _wrapped(rows, a, b, "outer")
                        inner = [(c, d) for c, d in _runs(rows[a : b + 1])]
                        c, d = rng.choice(inner)
                        outer = partial[a]
                        assert isinstance(outer, Group)
                        nested = dataclasses.replace(
                            outer,
                            rows=_wrapped(
                                cast("tuple[Row, ...]", outer.rows), c, d, "inner"
                            ),
                        )
                        partial = (*partial[:a], nested, *partial[a + 1 :])
                        try:
                            expected = generating.generate(
                                tech, picture, devices, ports
                            )
                        except RowsError as error:
                            with self.assertRaises(RowsError) as raised:
                                generating._complete_rows(tech, partial, devices, ports)
                            self.assertEqual(
                                _unsourced(str(raised.exception)),
                                _unsourced(str(error)),
                            )
                            continue
                        plan = generating._complete_rows(tech, partial, devices, ports)
                        grouped = expected._group_indices("outer", a, b)._group_indices(
                            "inner", a + c, a + d
                        )
                        self.assertEqual(plan, grouped)
                        self.assertEqual(plan.cell_rows(), expected.rows)
                        completed += 1
        self.assertGreater(completed, 100)

    def test_a_clear_group_keeps_other_nets_columns_beside_it(self) -> None:
        """The quad's rows in a group whose columns are clear: the
        generator's turnings, twins and crossings are those of the rows
        without it, and the columns of the nets that aren't the quad's
        (the loads' gates', b, on the axis without it, the bias's and the
        supply's), stand beside the quad's diffusion; its own stay."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                text, devices, ports = testing.pictures(tech.pdk)["quad"]
                rows = testing.rows_of(text)
                pair = group(name="pair", columns="clear", rows=tuple(rows[2:4]))
                plan = generating._complete_rows(
                    tech, (*rows[:2], pair, *rows[4:]), devices, ports
                )
                plain = generating.generate(tech, text, devices, ports)
                self.assertEqual(plan.cell_rows(), plain.rows)
                self.assertEqual(plan.crossings, plain.crossings)
                self.assertEqual(plan.group("pair").columns, "clear")
                drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                before = drawing.draw(tech, Plan(placement=plain), devices, ports)
                self.assertEqual(before.column("b"), (0,))
                half = dimensions(tech).column // 2
                # The quad's rows' diffusion, from the drawn rows' bands.
                quad = [
                    s.rect
                    for s in drawn.shapes
                    if s.layer == "diff" and s.net in ("i1", "o1", "t", "o2", "i2")
                ]
                x0 = min(r.x0 for r in quad)
                x1 = max(r.x1 for r in quad)
                for net in ("b", "bias", "vdd"):
                    for x in drawn.column(net):
                        self.assertTrue(
                            x + half <= x0 or x1 <= x - half,
                            f"{net} at x = {x}, half a column {half}; the quad's "
                            f"diffusion from x = {x0} to {x1}",
                        )
                self.assertEqual(drawn.column("i1", "L"), before.column("i1", "L"))

    def test_a_place_in_a_group_counts_the_cells_rows(self) -> None:
        """The inputs' place between the quad's rows, in a group of them:
        the inputs cross in the channel between the cell's rows that it
        stands between, as without the group."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                text, devices, ports = testing.pictures(tech.pdk)["quad"]
                rows = testing.rows_of(text)
                pair = group(name="pair", rows=(rows[2], crossing("i1"), rows[3]))
                partial = (*rows[:2], pair, *rows[4:])
                plan = generating._complete_rows(tech, partial, devices, ports)
                self.assertEqual(plan.crossings[0].channel, 3)
                flat: list[PartialRow] = [*rows]
                flat.insert(3, crossing("i1"))
                self.assertEqual(
                    plan,
                    generating._complete_rows(
                        tech, flat, devices, ports
                    )._group_indices("pair", 2, 3),
                )
                self.assertEqual(validate(tech, plan, devices, ports), [])


def _placed(
    name: str, *places: tuple[int, PartialRow]
) -> tuple[list[PartialRow], Stack]:
    """`testing.QUAD`'s rows on PDK `name`, with `places` inserted, each at
    its index among the rows (those at one index in the order given), and
    the generator's plan of the picture."""
    tech = testing.tech(name)
    text, devices, ports = testing.pictures(tech.pdk)["quad"]
    rows: list[PartialRow] = list(testing.rows_of(text))
    for k, place in reversed(sorted(places, key=lambda p: p[0])):
        rows.insert(k, place)
    return rows, generating.generate(tech, text, devices, ports)


class PlacesTest(unittest.TestCase):
    """Crossings placed among a partial plan's rows (`crossing` items):
    each pair that a place names crosses in the channel where it stands,
    with what it states, and the generator decides the rest."""

    maxDiff = None

    def _complete(self, name: str, rows: list[PartialRow]) -> Stack:
        """The completion of `rows`, of `testing.QUAD`'s devices, which
        validates and draws."""
        tech = testing.tech(name)
        _, devices, ports = testing.pictures(tech.pdk)["quad"]
        plan = generating._complete_rows(tech, rows, devices, ports)
        self.assertEqual(validate(tech, plan, devices, ports), [])
        drawing.draw(tech, Plan(placement=plan), devices, ports)
        return plan

    def test_a_pair_crosses_where_its_place_stands(self) -> None:
        """The inputs' place in each channel, above, between and below the
        rows: the inputs cross there, first listed if they are lower than
        the outputs, which cross above the rows; the rows are the plan's,
        without the place, and the crossing has the place's line."""
        for name in testing.PDKS:
            for k in range(7):
                with self.subTest(name, channel=k):
                    place = crossing("i2")
                    rows, generated = _placed(name, (k, place))
                    plan = self._complete(name, rows)
                    self.assertEqual(plan.rows, generated.rows)
                    inputs = Crossing(
                        "i1", "i2", style="four_tracks", pins="one", channel=k
                    )
                    outputs = Crossing("o1", "o2", style="four_tracks", pins="one")
                    self.assertEqual(
                        plan.crossings,
                        (inputs, outputs) if k else (outputs, inputs),
                    )
                    self.assertEqual(plan.crossings[0 if k else 1].source, place.source)

    def test_a_place_that_states_the_generators_crossing_changes_nothing(
        self,
    ) -> None:
        """The outputs' place above the rows, where the generator puts them
        above the inputs: the generator's plan, sources aside."""
        for name in testing.PDKS:
            with self.subTest(name):
                rows, generated = _placed(name, (0, crossing("o1")))
                self.assertEqual(self._complete(name, rows), generated)

    def test_places_in_one_channel_cross_as_they_stand(self) -> None:
        """Both pairs between the quad's rows: the higher place's pair
        crosses above the other's, either way round."""
        for first, second, lowest_up in (
            ("o1", "i1", ["i1", "o1"]),
            ("i2", "o2", ["o1", "i1"]),
        ):
            with self.subTest(first=first):
                rows, _ = _placed(
                    "sky130A", (3, crossing(first)), (3, crossing(second))
                )
                plan = self._complete("sky130A", rows)
                self.assertEqual(
                    [(c.rising, c.channel) for c in plan.crossings],
                    [(net, 3) for net in lowest_up],
                )

    def test_a_place_states_what_it_gives(self) -> None:
        """Which net rises, and the pins; the style it leaves is the
        generator's."""
        rows, _ = _placed("gf180mcuD", (3, crossing("i1", rising="i2", pins="both")))
        plan = self._complete("gf180mcuD", rows)
        self.assertEqual(
            plan.crossings[0],
            Crossing("i2", "i1", style="four_tracks", pins="both", channel=3),
        )

    def test_places_that_name_no_pair_or_one_twice_are_errors(self) -> None:
        """After the place's line, before any way of turning the rows is
        tried."""
        tech = testing.tech("sky130A")
        _, devices, ports = testing.pictures(tech.pdk)["quad"]
        pairs = "the nets that cross the axis here are i1/i2 and o1/o2"
        own, here = crossing("t"), _line()
        twice, again = crossing("i2"), _line()
        wrong, rising = crossing("o1", rising="i1"), _line()
        cases = [
            (
                [(3, own)],
                f'generating_test.py:{here}: crossing("t"): t crosses nothing; {pairs}',
            ),
            (
                [(3, crossing("i1")), (5, twice)],
                f'generating_test.py:{again}: crossing("i2"): i1/i2 crosses where '
                'crossing("i1") stands too; place each pair\'s crossing once',
            ),
            (
                [(3, wrong)],
                f'generating_test.py:{rising}: crossing("o1", rising="i1"): i1 '
                "isn't in o1's pair, o1/o2; the net that rises is o1 or o2",
            ),
        ]
        for places, message in cases:
            with self.subTest(message):
                rows, _ = _placed("sky130A", *places)
                with self.assertRaises(RowsError) as raised:
                    generating._complete_rows(tech, rows, devices, ports)
                self.assertEqual(str(raised.exception), message)


def _line() -> int:
    """The line of the call."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


class ValidTest(unittest.TestCase):
    def test_the_generators_plans_validate(self) -> None:
        """Of the tests' pictures and random ones, with a tap row below them
        and above them or not, on each PDK: a plan that the generator makes
        is valid, so that a picture's errors are its own, and a generated
        plan, edited, fails validation only for its edits."""
        planned = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            drawables = list(testing.pictures(tech.pdk).values())
            rng = random.Random(f"valid {name}")
            for trial in range(200):
                picture, transistors, ports = testing.random_picture(
                    rng, 6, tap_above=trial % 2 == 1
                )
                drawables.append((picture, testing.nmos(tech.pdk, *transistors), ports))
            for k, (picture, devices, ports) in enumerate(drawables):
                with self.subTest(name, picture=k):
                    try:
                        plan = generating.generate(tech, picture, devices, ports)
                    except RowsError:
                        continue
                    self.assertEqual(validate(tech, plan, devices, ports), [])
                    planned += 1
        self.assertGreater(planned, 300)


class StoredTest(unittest.TestCase):
    def test_a_stored_plan_draws_what_its_picture_draws(self) -> None:
        """A plan converted to its proto and back draws the same shapes,
        pins and description, on each PDK, for the tests' pictures and
        random ones; and a row too far from its tap, as the upper ones of
        five rows of 5 um wide NMOS transistors above their tap are, is the
        same error, without the picture's line, which a stored plan doesn't
        have."""
        far = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            drawables = list(testing.pictures(tech.pdk).values())
            rng = random.Random(name)
            for _ in range(30):
                picture, transistors, ports = testing.random_picture(rng, 6, True)
                drawables.append((picture, testing.nmos(tech.pdk, *transistors), ports))
            core = tech.pdk.device_class("core")
            netlist = Netlist()
            for i in range(5):
                mosfet = core.nmos(w=5000, l=core.min_length_nm)
                netlist.add(f"M{i}", mosfet, d=f"d{i}", g="g", s="vss", b="vss")
            tall = "M0\nM1\nM2\nM3\nM4\ntap vss"
            drawables.append((tall, testing.devices(netlist), []))
            for k, (picture, devices, ports) in enumerate(drawables):
                with self.subTest(name, picture=k):
                    try:
                        plan = generating.generate(tech, picture, devices, ports)
                    except RowsError:
                        continue
                    stored = from_proto(to_proto(plan))
                    self.assertEqual(stored, plan)
                    try:
                        drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                    except RowsError as error:
                        with self.assertRaises(RowsError) as raised:
                            drawing.draw(tech, Plan(placement=stored), devices, ports)
                        line, message = str(error).split(": ", 1)
                        self.assertRegex(line, r"^line \d+$")
                        self.assertEqual(str(raised.exception), message)
                        far += 1
                        continue
                    again = drawing.draw(tech, Plan(placement=stored), devices, ports)
                    self.assertEqual(again.shapes, drawn.shapes)
                    self.assertEqual(again.pins, drawn.pins)
                    self.assertEqual(again.description, drawn.description)
        self.assertGreaterEqual(far, len(testing.PDKS))


class WaysTest(unittest.TestCase):
    def test_the_rows_are_turned_the_first_way_that_routes(self) -> None:
        """Of the ways it is given, in their order: not the first, whose
        straps cross, and not the cheapest of the others."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "b", "d", "f", "vdd", "vss"]
                picture = testing.Picture(
                    tech, testing.TURNED, testing.turned(tech.pdk), ports
                )
                cheapest = picture.ways[0]
                self.assertIn("cross each other's tracks", picture.error(cheapest))
                plan = generating.first_way(
                    tech, picture.draft, [cheapest, (False, False), (True, True)], ports
                )
                sds = [r.sd for r in plan.rows if isinstance(r, Transistors)]
                self.assertEqual(sds, ["down", "down"])
                # The transistor rows' sources and drains down, turned over.
                rows, routes = picture.resolved(plan)
                for i, row in enumerate(rows):
                    if isinstance(row, planning.MosRow):
                        self.assertFalse(row.up)
                        self.assertEqual(
                            routes.built[i].top, -picture.upright[i].bottom
                        )

    def test_rows_that_route_no_way_are_an_error_naming_the_first_ways(
        self,
    ) -> None:
        """Every way of turning the rows is tried: the error is the first
        way's, whichever that is."""
        tech = testing.tech("sky130A")
        picture = testing.Picture(tech, testing.STUCK, testing.stuck(tech.pdk))
        for order in (picture.ways, picture.ways[::-1]):
            with self.subTest(first=order[0]):
                with self.assertRaises(RowsError) as raised:
                    generating.first_way(tech, picture.draft, order, [])
                self.assertEqual(
                    str(raised.exception),
                    f"{picture.error(order[0])}, however the rows are turned; try "
                    "another order of rows or of the transistors in them",
                )

    def test_only_the_cheapest_ways_are_tried(self) -> None:
        """Of more than 256 ways, cheapest first, only the first 256 are
        tried: one past them that would route isn't, and the error says
        how many were. Of 256, all are."""
        tech = testing.tech("sky130A")
        ports = ["a", "b", "d", "f", "vdd", "vss"]
        picture = testing.Picture(tech, testing.TURNED, testing.turned(tech.pdk), ports)
        cheapest = picture.ways[0]
        tries = generating._TRIES
        with self.assertRaises(RowsError) as raised:
            generating.first_way(
                tech, picture.draft, [cheapest] * tries + [(True, True)], ports
            )
        self.assertEqual(
            str(raised.exception),
            f"{picture.error(cheapest)}, in the {tries} ways of turning the rows "
            "that join nets in the fewest places; try another order of rows or of "
            "the transistors in them",
        )
        with self.assertRaises(RowsError) as raised:
            generating.first_way(tech, picture.draft, [cheapest] * tries, ports)
        self.assertIn(", however the rows are turned;", str(raised.exception))
        # With a turning stated, the ways are those of turning the others.
        rows = list(picture.draft.rows)
        k = next(j for j, r in enumerate(rows) if isinstance(r, Transistors))
        rows[k] = dataclasses.replace(rows[k], sd="up")
        stated = dataclasses.replace(picture.draft, rows=tuple(rows))
        with self.assertRaises(RowsError) as raised:
            generating.first_way(
                tech, stated, [cheapest] * tries + [(True, True)], ports
            )
        self.assertEqual(
            str(raised.exception),
            f"{picture.error(cheapest)}, in the {tries} ways of turning the rows "
            "whose turning is open that join nets in the fewest places; leave "
            "more turnings open, or try another order of rows or of the "
            "transistors in them",
        )

    def test_every_way_of_turning_eight_rows_is_tried(self) -> None:
        """Enough ways are tried for any picture of up to eight rows of
        transistors: of 2 ** 8, the last routes if all the others fail."""
        tech = testing.tech("sky130A")
        picture = testing.Picture(tech, testing.TURNED, testing.turned(tech.pdk))
        cheapest = picture.ways[0]
        plan = generating.first_way(
            tech, picture.draft, [cheapest] * (2**8 - 1) + [(False, False)], []
        )
        sds = [r.sd for r in plan.rows if isinstance(r, Transistors)]
        self.assertEqual(sds, ["down", "down"])


class TwinsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = testing.tech("sky130A").pdk

    def _twins(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> tuple[set[str], dict[str, str]]:
        """The lost nets of `picture`, and their twins."""
        planned, image = testing.planned(picture, devices)
        lost = planning.lost_nets(planned, image)
        return lost, generating.twin_nets(planned, lost)

    def test_lost_nets_that_mirror_only_to_each_other_are_twins(self) -> None:
        """A mirrored load's drains map x and out to each other, and its
        gates x to itself, so they are twins; M7's and M8's nets map a to b
        and c to d, and M9's b and d to themselves."""
        lost, twins = self._twins(testing.MIRROR_LOAD, testing.mirror_load(self.pdk))
        self.assertEqual(lost, {"x", "out"})
        self.assertEqual(twins, {"x": "out", "out": "x"})
        devices = testing.nmos(
            self.pdk,
            ("M7", "f", "a", "c", 1),
            ("M8", "e", "b", "d", 1),
            ("M9", "vss", "b", "d", 2),
        )
        lost, twins = self._twins("M7 M9 | M9 M8\ntap vss", devices)
        self.assertEqual(lost, {"a", "b", "c", "d"})
        self.assertEqual(twins, {"a": "b", "b": "a", "c": "d", "d": "c"})

    def test_lost_nets_that_mirror_to_more_than_one_have_no_twin(self) -> None:
        """x would mirror to both y and z, so none of the three has a twin:
        y and z each mirror only to x, but x to both."""
        lost, twins = self._twins(testing.THREE_LOST, testing.three_lost(self.pdk))
        self.assertEqual(lost, {"x", "y", "z"})
        self.assertEqual(twins, {})


class OrientationsTest(unittest.TestCase):
    def _ways(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> list[tuple[bool, ...]]:
        planned, _ = testing.planned(picture, devices)
        return generating.orientations(planned)

    def test_inverter_faces_its_taps(self) -> None:
        """Each transistor's source is on its tap's net, so its sources
        and drains face the tap, and the source reaches the rail directly."""
        pdk = testing.tech("sky130A").pdk
        planned, _ = testing.planned(testing.INVERTER, testing.inverter(pdk))
        names = [
            row.groups[0].device for row in planned if isinstance(row, planning.MosRow)
        ]
        ups = dict(zip(names, generating.orientations(planned)[0]))
        self.assertEqual(ups, {"MP": True, "MN": False})

    def test_rows_face_each_other_on_the_nets_they_share(self) -> None:
        """Two rows on the same sources and drains turn those to the
        channel between them, and two on the same gate turn their gates to
        it: then each net is in one channel. Bottom up, the lower row's
        sources and drains face up, into the channel above it."""
        same_sides = {
            "MA": testing.mosfet("vss", "y", g="a"),
            "MB": testing.mosfet("vss", "y", g="b"),
        }
        self.assertEqual(self._ways("MB\nMA", same_sides)[0], (True, False))
        same_gate = {
            "MA": testing.mosfet("p", "q", g="a"),
            "MB": testing.mosfet("r", "u", g="a"),
        }
        self.assertEqual(self._ways("MB\nMA", same_gate)[0], (False, True))

    def test_rows_turn_to_join_a_net_at_its_tap(self) -> None:
        """A row's sources in the channel next to a tap of their net join
        its rail there: MN1, above a tap, turns its sources down to it; and
        below one, up to it, while MN2 turns its gate up to MN1's."""
        devices = {
            "MN1": testing.mosfet("vss", "y1", g="a"),
            "MN2": testing.mosfet("vss", "y2", g="a"),
        }
        self.assertEqual(self._ways("MN1\ntap vss", devices)[0], (False,))
        self.assertEqual(self._ways("tap vss\nMN1\nMN2", devices)[0], (False, True))

    def test_ways_that_join_nets_alike_turn_the_lowest_rows_up_first(
        self,
    ) -> None:
        """Rows that share no nets join them in one place each however they
        are turned: the ways are in order, those that turn the bottom row's
        sources and drains up first, then the next row's, and so on, which
        decides how such rows are drawn."""
        devices = {
            "MA": testing.mosfet("p", "q", g="a"),
            "MB": testing.mosfet("r", "u", g="b"),
        }
        self.assertEqual(
            self._ways("MB\nMA", devices),
            [(True, True), (True, False), (False, True), (False, False)],
        )

    def test_dummies_gates_count_where_a_row_ends_on_another_net(self) -> None:
        """A row below a tap of its bulk, which ends on nets other than its
        bulk: without dummies, each net is in one place however it is
        turned, so its sources and drains face up, the first way; with
        dummies, their gates are on the bulk, which they join at the tap's
        rail if they face it, and in the channel below the row otherwise,
        so its gates face up. A row that ends on its bulk ties its dummies'
        gates where they are, and is turned as without them."""
        devices = {"M1": testing.mosfet("a", "b", g="g")}
        for dummies, first in ((0, (True,)), (1, (False,))):
            with self.subTest(dummies=dummies):
                planned, _ = testing.planned("tap vss\nM1", devices)
                row = planned[0]
                assert isinstance(row, planning.MosRow)
                row.dummies = dummies
                self.assertEqual(generating.orientations(planned)[0], first)
        on_bulk = {"M1": testing.mosfet("vss", "b", g="g", fingers=2)}
        planned, _ = testing.planned("tap vss\nM1", on_bulk)
        row = planned[0]
        assert isinstance(row, planning.MosRow)
        plain = generating.orientations(planned)
        row.dummies = 1
        self.assertEqual(generating.orientations(planned), plain)

    def test_at_most_twelve_rows_of_transistors(self) -> None:
        """Every way of turning twelve rows is listed once; tap rows aren't
        turned, so they don't count."""
        devices = {f"M{i}": testing.mosfet("vss", f"d{i}") for i in range(13)}
        twelve = "\n".join(f"M{i}" for i in range(12)) + "\ntap vss"
        ways = self._ways(twelve, devices)
        self.assertEqual(len(ways), 2**12)
        self.assertEqual(len(set(ways)), 2**12)
        self.assertEqual({len(ups) for ups in ways}, {12})
        with self.assertRaisesRegex(RowsError, "^at most 12 rows of transistors$"):
            self._ways("M12\n" + twelve, devices)

    def test_only_the_rows_whose_turning_is_open_are_turned(self) -> None:
        """The quad's ways with its pair's rows stated, bottom up: those of
        every row open that turn them so, in the same order."""
        pdk = testing.tech("sky130A").pdk
        planned, _ = testing.planned(testing.QUAD, testing.quad(pdk))
        every = generating.orientations(planned)
        ways = generating.orientations(planned, (None, False, True, None))
        self.assertEqual(ways, [ups for ups in every if ups[1:3] == (False, True)])
        self.assertEqual(len(ways), 4)

    def test_at_most_twelve_rows_whose_turning_is_open(self) -> None:
        """Rows whose turning is stated don't count: thirteen rows, one of
        them stated, are turned the 2 ** 12 ways of the others."""
        devices = {f"M{i}": testing.mosfet("vss", f"d{i}") for i in range(14)}
        thirteen = "\n".join(f"M{i}" for i in range(13)) + "\ntap vss"
        planned, _ = testing.planned(thirteen, devices)
        ways = generating.orientations(planned, (None,) * 12 + (False,))
        self.assertEqual(len(ways), 2**12)
        self.assertEqual({ups[12] for ups in ways}, {False})
        planned, _ = testing.planned("M13\n" + thirteen, devices)
        with self.assertRaisesRegex(
            RowsError, "^at most 12 rows of transistors whose turning is open$"
        ):
            generating.orientations(planned, (None,) * 13 + (True,))

    def test_stated_turnings_are_read_bottom_up(self) -> None:
        """As the ways are: True for sources and drains up, None for open."""
        rows = [
            Taps("vdd"),
            Transistors(("M1",), sd="up"),
            Transistors(("M2",), sd=None),
            Transistors(("M3",), sd="down"),
            Taps("vss"),
        ]
        self.assertEqual(generating.stated(rows), (False, None, True))


class OrderTracksTest(unittest.TestCase):
    def setUp(self) -> None:
        self.routing = dimensions(testing.tech("sky130A"))

    def test_bands_are_cut_where_the_tiers_change(self) -> None:
        """c is of the lowest tier and a of the highest, so though none of
        the tracks overlaps, c's is the lowest, a's the highest, and b's and
        d's, of the middle tier, between them on one index: three bands,
        each from the left."""
        far = 10 * self.routing.pitch
        spans = {
            Seg("a"): (0, 1000),
            Seg("b"): (1000 + far, 2000 + far),
            Seg("c"): (2 * (1000 + far), 3000 + 2 * far),
            Seg("d"): (3 * (1000 + far), 4000 + 3 * far),
        }
        tiers = {Seg("a"): 2, Seg("c"): 0}
        bands = generating.order_tracks(3, spans, {}, {}, {}, self.routing, tiers)
        self.assertEqual(bands, tracks("c / b d / a").bands)

    def test_a_track_above_another_of_its_rank_is_in_its_band(self) -> None:
        """b overlaps a, so it is on the next index, but of a's rank: one
        band, which the library packs onto the same two indices."""
        spans = {Seg("a"): (0, 1000), Seg("b"): (500, 1500)}
        bands = generating.order_tracks(3, spans, {}, {}, {}, self.routing, {})
        self.assertEqual(bands, tracks("a b").bands)

    def test_straps_that_cant_be_ordered_are_an_error(self) -> None:
        """Named by the channel's number, from the top, and the tracks
        whose straps cross each other's."""
        span = (0, 10 * self.routing.clearance)
        x = span[1]
        with self.assertRaisesRegex(
            RowsError,
            r"^channels\[3\]: the straps of a, b cross each other's tracks whichever "
            "way they are ordered$",
        ):
            generating.order_tracks(
                3,
                {Seg("a"): span, Seg("b"): span},
                {Seg("a"): [0], Seg("b"): [x]},
                {Seg("a"): [x], Seg("b"): [0]},
                {},
                self.routing,
                {},
            )


if __name__ == "__main__":
    unittest.main()
