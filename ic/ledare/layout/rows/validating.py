"""Validation of a plan (`validate`): the rules that a plan must keep for
the library to draw it, checked against the schematic's MOSFETs and the
ports on a PDK, each broken rule a `Problem` that names the plan's
statement, what is wrong and what would be valid. And the checks of some
of those rules that the generator runs on a partial plan's rows, before
it has a plan, raising the errors that pictures have always had
(`check_taps`, `check_ports`, `check_straps`).

Validation runs in stages, as each stage's checks assume the rules of
those before it, and reports the problems of the first stage that has
any, all of them but those of checks that wait within the stage (below):

1. The rows: a plan to draw is complete, so its rows are rows, none a
   crossing's place, which only a partial plan has (checked before
   anything else, as it would make every other rule wrong); one channel
   more than there are rows, at least one row of
   transistors, each naming at least one and a mirrored row as many on
   each side, turned up or down (no turning
   is open), its dummies a whole number from 0; every name a core MOSFET
   of the schematic, a row's all NMOS
   or all PMOS; each device's fingers split evenly between its places,
   mirrored devices of one size and as many fingers per place, each
   mirrored to one device; each tap row the bulk of NMOS or of PMOS
   transistors, and a well's taps in a well with a PMOS row; a row's
   transistors on one bulk net, a well's rows on one (with its taps), and
   the rows outside wells on one, the substrate's; a tap row of each
   transistor row's bulk that reaches it, outside wells for NMOS and in
   its well for PMOS; and, once the taps are as they must be, every port
   on a transistor or tap of the rows.
2. The twins, the crossings and the ports: twins are two nets without an
   image, each in one pair; a crossing is two nets that cross the axis and
   are each other's image, each net in one crossing, with a style and pins
   of the plan's choices, in one of the plan's channels; the crossings
   are listed from the lowest up, a crossing in a lower channel before
   any in a higher one; every such pair is in a crossing; and each port
   of the rows is in one `Port`, whose reach is one of the plan's choices,
   its mirror image's or its twin's if that is a port too, and keeps the
   edge where the schematic says that a parent joins the port (`edges`):
   "top" only that a parent joins at the top edge, "bottom" only the
   bottom edge, and "full" any; no port of the rows is joined at the left
   or right edge, which the rows' columns don't reach.
3. The columns: each a segment of the rows, a split net's by its side;
   each segment that needs a column placed once, by itself or by its
   mirror image or twin; no column for a segment that needs none.
4. The channels: each lists exactly the segments that have tracks in it,
   each once, in bands that aren't empty (a twin whose track there only
   its column would give it may be listed whether it gets one or not);
   a segment and its mirror image or twin whose tracks don't overlap are
   in one band; and the order keeps the straps apart: a track whose
   straps from below meet another's from above is listed before it,
   counting a pair that shares an index where the first of the two is
   listed, which the straps must allow at all.

Within a stage, some checks wait for others whose rules they assume. In
the rows, the taps and bulks are checked only once every row names
devices, a mirrored row as many on each side, all core MOSFETs of the
schematic, a row's of one polarity. Then the tap rows' nets are checked
first; once they are right, the well taps' wells and each row's bulk
net; once those are, the bodies' nets; once those agree, the taps'
reach; and once the taps are right, the ports. In the channels, a
channel's bands are checked only once it lists exactly its tracks, and
its order against the straps only once its bands are right; each channel
is checked, whatever the others' problems.

To check stages 2 to 4, validation runs the library's steps on the plan's
rows as `draw` does (`checked`): it plans and builds them, finds their
segments, places the columns and takes the tracks' extents, as
`routing.place` does, but checking the plan between the steps; the last
step, `routing.place_segments`, is `place`'s own. `draw` continues from
there (`routing.routed`), so that validating costs it only the checks. A
plan that validates draws (`draw` raises nothing for it but a row too far
from its tap, which shows only once the rows are stacked), and so does a
plan that the generator makes (`generating_test` checks it).

The generator's checks raise a `RowsError` which names a row by its
source (the line of code that wrote it, or a test's picture's "line 4")
and a channel by the plan's numbering, from the top, as a plan's
problems do.
"""

from __future__ import annotations

import re
from collections import defaultdict
from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import get_args

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows import accessing, building, mirroring, planning
from ic.ledare.layout.rows import routing as routing_lib
from ic.ledare.layout.rows.channels import (
    Unit,
    cycles,
    listed_units,
    must_be_below,
    overlap,
)
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.plan import (
    Access,
    CellRow,
    Columns,
    Crossing,
    CrossingPlace,
    Edge,
    Extent,
    Group,
    PartialRow,
    Pins,
    PlanError,
    Port,
    Problem,
    Reach,
    RowsError,
    Sd,
    Seg,
    Stack,
    Style,
    Taps,
    Transistors,
    grouped,
    located,
    pictured,
    tap_item,
)
from ic.ledare.layout.rows.planning import MosRow, TapRow, in_well, sides
from ic.ledare.layout.rows.routing import (
    Extents,
    NoRoom,
    Place,
    Placed,
    Segments,
    column_extent,
    crossed,
    keep_outs,
    place_segments,
    segments,
    shield_columns,
    shield_map,
    twin_map,
    wanted_columns,
)
from ic.ledare.layout.rows.taps import reaching
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Checked:
    """A valid plan's rows as validation leaves them: planned, built, and
    routed as far as placing their columns (`placed`), which `draw`
    continues from (`routing.routed`)."""

    # Bottom up, turned as the plan turns them, and drawn so.
    rows: list[planning.Row]
    built: list[mos.Row]
    image: dict[str, str]
    lost: frozenset[str]
    placed: Placed
    routing: Dimensions
    accesses: tuple[accessing.Demand, ...] = ()


def validate(
    tech: Tech,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge] | None = None,
    places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
) -> list[Problem]:
    """Every problem of `plan` with `devices`, the schematic's MOSFETs by
    name, and `ports` on this PDK, of which those in `edges` are joined by
    a parent at the cell's top or bottom edge, by stage (see the module's
    docstring): the rows, then the twins, crossings and ports, then the
    columns, then the channels; a stage runs only if those before it have
    none."""
    problems, _ = _validated(tech, plan, devices, ports, edges or {}, places, accesses)
    return problems


def checked(
    tech: Tech,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge] | None = None,
    places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
) -> Checked:
    """`plan`'s rows, planned, built and routed up to packing their
    channels, if the plan is valid; a PlanError with its problems (see
    `validate`) if it isn't."""
    problems, result = _validated(
        tech, plan, devices, ports, edges or {}, places, accesses
    )
    if result is None:
        raise PlanError.invalid(plan, problems)
    return result


def _validated(
    tech: Tech,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    edges: Mapping[str, Edge],
    places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
) -> tuple[list[Problem], Checked | None]:
    problems = _rows(plan, devices, ports, places)
    if problems:
        return problems, None
    cells = plan.cell_rows()
    device_image, image = mirroring.mirror_map(cells, devices)
    rows = planning.plan(cells, devices, image, device_image, places)
    routing = dimensions(tech)
    built = building.facing(rows, building.upright(tech, rows))
    lost = frozenset(planning.lost_nets(rows, image))
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)}
    segmented = segments(rows, built, image, rails)
    nets = _nets(rows)
    problems = _twins(plan, image, lost, nets, _nets(rows, mirrored=True))
    problems += _crossings(plan, image, lost, segmented, nets)
    problems += _pins(plan, ports, edges, image)
    if problems:
        return problems, None
    segmented = crossed(segmented, plan.crossings)
    twins = twin_map(plan.twins)
    mates = mirroring.mates(segmented.every(), {**image, **twins})
    problems = _columns(plan, segmented, ports, mates, twins, nets)
    problems += shields(plan, segmented, ports, mates, twins)
    problems += spacings(plan, segmented, ports, mates, twins)
    if problems:
        return problems, None
    keep = keep_outs(grouped(plan.rows), rows, built)
    try:
        placed = place_segments(
            tech, segmented, plan, ports, lost, twins, mates, routing, keep
        )
    except NoRoom as error:
        if not error.kept:
            if error.spacings:
                return [
                    Problem(
                        "spacings[0]",
                        str(error),
                        "reduce spacing or change the column order",
                    )
                ], None
            raise
        return [_no_room(plan, error, mates)], None
    demands = accessing.prepare(
        tech,
        accesses,
        cells,
        devices,
        built,
        segmented,
        placed.columns,
        placed.extents,
        mates,
        routing,
        [
            s.x
            for s in shield_columns(
                plan.shields, mates, placed.columns, routing.column_pitch
            )
        ],
    )
    problems = _channels(plan, segmented, placed.extents, mates, twins, routing)
    if problems:
        return problems, None
    return [], Checked(rows, built, image, lost, placed, routing, demands)


# --- The rows -------------------------------------------------------------


def _rows(
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    global_places: Mapping[str, int] | None = None,
) -> list[Problem]:
    """The problems of the plan's rows: crossings' places among them, in
    groups or not, alone, as every other rule would count them as rows;
    else the groups (`_groups`), and the cell's rows': their number
    against the channels', each row's devices and turning, the devices'
    fingers and mirror images, and, once the rows' devices are known, the
    taps, the bulks and the ports. A problem of one of the cell's rows
    names it by its path among the plan's rows."""
    places = [
        Problem(
            path,
            "a crossing's place is a partial plan's, not a row",
            "layout.plan completes a partial plan, which makes it a "
            "Crossing with its channel, and layout.rows(plan) draws a complete one",
        )
        for path, row in _statements(plan.rows)
        if isinstance(row, CrossingPlace)
    ]
    if places:
        return places
    paths = [path for path, row in _statements(plan.rows) if not isinstance(row, Group)]
    found = _cell_problems(plan, plan.cell_rows(), devices, ports, global_places)
    # The cell's row k is at paths[k] among the plan's rows.
    return _groups(plan) + [
        Problem(paths[int(p.path[5:-1])], p.wrong, p.valid)
        if p.path.startswith("rows[")
        else p
        for p in found
    ]


def _statements(
    rows: Sequence[PartialRow], prefix: str = ""
) -> list[tuple[str, PartialRow]]:
    """The statements among `rows`, each with its path, from the top down,
    a group before its rows."""
    found: list[tuple[str, PartialRow]] = []
    for k, row in enumerate(rows):
        path = f"{prefix}rows[{k}]"
        found.append((path, row))
        if isinstance(row, Group) and isinstance(row.rows, (tuple, list)):
            found += _statements(row.rows, f"{path}.")
    return found


def _groups(plan: Stack) -> list[Problem]:
    """The problems of the plan's groups: a name that isn't letters, digits
    and "_", or that another group has too; rows that aren't a tuple, or
    that hold no row of transistors, in the group or in a group inside it;
    and an extent or columns that aren't the plan's choices."""
    problems: list[Problem] = []
    named: dict[str, str] = {}
    for g in grouped(plan.rows):
        group, path = g.group, g.path
        name: object = group.name
        if not isinstance(name, str) or not _NAME.fullmatch(name):
            problems.append(
                Problem(
                    path,
                    f"its name is {_literal(name)}",
                    'a group\'s name is letters, digits and "_"',
                )
            )
        elif name in named:
            problems.append(
                Problem(
                    path,
                    f"{named[name]} is named {name} too",
                    "name each group once",
                )
            )
        else:
            named[name] = path
        if not isinstance(group.rows, tuple):
            problems.append(
                Problem(
                    path,
                    f"its rows are {_a(type(group.rows).__name__)}",
                    "a group's rows are a tuple",
                )
            )
        elif not any(
            isinstance(row, Transistors)
            for row in plan.cell_rows()[g.first : g.last + 1]
        ):
            problems.append(
                Problem(
                    path,
                    "it holds no row of transistors",
                    "a group holds one, in it or in a group inside it; put the rows "
                    "in the groups around it, or leave it out",
                )
            )
        for field, value, choices in (
            ("extent", group.extent, get_args(Extent)),
            ("columns", group.columns, get_args(Columns)),
        ):
            if value not in choices:
                listed = _or([_literal(c) for c in choices])
                problems.append(
                    Problem(
                        path,
                        f"{field} is {_literal(value)}",
                        f"a group's {field} is {listed}",
                    )
                )
    return problems


def _cell_problems(
    plan: Stack,
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    global_places: Mapping[str, int] | None = None,
) -> list[Problem]:
    """The problems of the cell's `rows`, each of a row named by the row's
    number among them, as "rows[k]"."""
    problems: list[Problem] = []
    if len(plan.channels) != len(rows) + 1:
        problems.append(
            Problem(
                "",
                f"{_count(len(plan.channels), 'channel')} for "
                f"{_count(len(rows), 'row')}",
                "a plan has one above each row and one below the last, "
                f"{len(rows) + 1}",
            )
        )
    return problems + native_problems(rows, devices, ports, global_places)


def native_problems(
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    global_places: Mapping[str, int] | None = None,
) -> list[Problem]:
    """Device, orientation, finger, symmetry and body checks before routing."""
    problems: list[Problem] = []
    transistors = [(k, r) for k, r in enumerate(rows) if isinstance(r, Transistors)]
    if not transistors:
        problems.append(
            Problem(
                "", "no row has transistors", "list the schematic's MOSFETs in rows"
            )
        )
    # Whether every transistor row names some, as many on each side if it
    # is mirrored, all core MOSFETs of the schematic and of one polarity.
    drawable = True
    for k, row in transistors:
        path = f"rows[{k}]"
        if not row.left and not row.right:
            problems.append(
                Problem(
                    path,
                    "the row names no transistors",
                    "name at least one, or leave the row out",
                )
            )
            drawable = False
        elif row.right is not None and len(row.left) != len(row.right):
            problems.append(
                Problem(
                    path,
                    f"the row names {_count(len(row.left), 'transistor')} left of "
                    f"the axis and {len(row.right)} right of it",
                    "a mirrored row names as many on each side, each the mirror "
                    "image of the one at the mirrored place, or right=None for a "
                    "row that isn't mirrored",
                )
            )
            drawable = False
        if row.sd is None:
            problems.append(
                Problem(
                    path,
                    "its turning is open",
                    "a plan to draw states every turning: layout.plan "
                    "completes a partial plan, and layout.rows(plan) draws a "
                    "complete one",
                )
            )
        elif row.sd not in get_args(Sd):
            problems.append(
                Problem(
                    path,
                    f"sd is {_literal(row.sd)}",
                    'a row\'s sources and drains are "up" or "down"',
                )
            )
        dummies: object = row.dummies
        if not isinstance(dummies, int) or isinstance(dummies, bool) or dummies < 0:
            problems.append(
                Problem(
                    path,
                    f"dummies is {_literal(dummies)}",
                    "a row's dummies are a whole number from 0, the dummy fingers "
                    "at each of its ends; 0 for none",
                )
            )
        found = _devices(row, devices)
        if found:
            problems += [Problem(path, *wrong) for wrong in found]
            drawable = False
    problems += _fingers(transistors, devices, global_places)
    problems += _mirrored(transistors, devices, global_places)
    if drawable and transistors:
        taps = _taps(rows, devices)
        problems += taps or _ports(rows, devices, ports)
    return problems


def _devices(
    row: Transistors, devices: Mapping[str, circuit_pb2.Mosfet]
) -> list[tuple[str, str]]:
    """What is wrong with the devices that `row` names, and what would be
    valid: names that aren't core MOSFETs of the schematic, and devices of
    both polarities."""
    found: list[tuple[str, str]] = []
    names = list(dict.fromkeys(row.left + (row.right or ())))
    for name in names:
        if name not in devices:
            mosfets = (
                f"the schematic's MOSFETs are {_and(sorted(devices))}"
                if devices
                else "the schematic has no MOSFETs"
            )
            found.append((f"{name} is not a MOSFET of the schematic", mosfets))
        elif devices[name].device_class != "core":
            found.append(
                (
                    f"{name} is a {devices[name].device_class} device",
                    "rows only draw core devices",
                )
            )
    known = [n for n in names if n in devices]
    if known:
        first = known[0]
        other = next(
            (n for n in known if devices[n].polarity != devices[first].polarity), None
        )
        if other is not None:
            found.append(
                (
                    f"{first} is {_polarity(devices[first])} and {other} "
                    f"{_polarity(devices[other])}",
                    "a row's transistors are all NMOS or all PMOS, so give them "
                    "rows of their own",
                )
            )
    return found


def _fingers(
    transistors: Sequence[tuple[int, Transistors]],
    devices: Mapping[str, circuit_pb2.Mosfet],
    global_places: Mapping[str, int] | None = None,
) -> list[Problem]:
    """The devices whose fingers (fingers x multiplier) can't be split
    evenly between their places, each at the first row it is in."""
    places, first = _places(transistors)
    own: set[str] = set()
    for _, row in transistors:
        if row.right is not None and len(row.left) == len(row.right):
            own |= {a for a, b in zip(row.left, reversed(row.right)) if a == b}
    problems: list[Problem] = []
    for name, count in places.items():
        count = count if global_places is None else global_places[name]
        if name not in devices:
            continue
        total = devices[name].fingers * devices[name].multiplier
        if total % count:
            problems.append(
                Problem(
                    f"rows[{first[name]}]",
                    f"{name} has {_count(total, 'finger')}, which can't be split "
                    f"evenly between its {count} places in the plan",
                    _split(total, count, name in own),
                )
            )
    return problems


def _places(
    transistors: Sequence[tuple[int, Transistors]],
) -> tuple[dict[str, int], dict[str, int]]:
    """Each device's number of places in the rows, and the first row it is
    in."""
    places: dict[str, int] = defaultdict(int)
    first: dict[str, int] = {}
    for k, row in transistors:
        for name in row.left + (row.right or ()):
            places[name] += 1
            first.setdefault(name, k)
    return places, first


def _split(total: int, count: int, own: bool) -> str:
    """What would split `total` fingers evenly, where `count` places
    don't; `own` if the device is its own image in a mirrored row, which
    gives it two places there."""
    divisors = [d for d in range(1, total + 1) if total % d == 0]
    if own and total % 2:
        fingers = (
            "an even number of fingers"
            if count == 2
            else f"a multiple of {count} fingers"
        )
        start = (
            "as its own image in a mirrored row, it has an even number of places "
            f"there, so give it {fingers}"
        )
        more = [d for d in divisors if d > count]
        if not more:
            return start
        if more[0] == count + 1:
            return f"{start}, or {_ordinal(more[0])} place in a row without an axis"
        return f"{start}, or {more[0]} places, some in rows without an axis"
    places = _or([str(d) for d in divisors])
    return (
        f"give it a multiple of {count} fingers, or "
        f"{places} {'place' if divisors == [1] else 'places'}"
    )


def _ordinal(n: int) -> str:
    """'a third', 'a fourth', ...: the article and ordinal of place n."""
    words = {3: "third", 4: "fourth", 5: "fifth", 6: "sixth", 7: "seventh"}
    word = words.get(n, f"{n}th")
    return f"an {word}" if word[0] in "ae" else f"a {word}"


def _mirrored(
    transistors: Sequence[tuple[int, Transistors]],
    devices: Mapping[str, circuit_pb2.Mosfet],
    global_places: Mapping[str, int] | None = None,
) -> list[Problem]:
    """The problems of the mirrored rows' pairs: a device mirrored to two,
    and mirror images that differ in size or in fingers per place, each at
    the row where it is found."""
    places, _ = _places(transistors)
    if global_places is not None:
        places = dict(global_places)
    found: dict[str, str] = {}
    seen: set[frozenset[str]] = set()
    problems: list[Problem] = []
    for k, row in transistors:
        if row.right is None or len(row.left) != len(row.right):
            continue
        path = f"rows[{k}]"
        for a, b in zip(row.left, reversed(row.right), strict=True):
            for x, y in dict.fromkeys(((a, b), (b, a))):
                known = found.setdefault(x, y)
                if known != y:
                    problems.append(
                        Problem(
                            path,
                            f"{x} is mirrored to both {known} and {y}",
                            "a device is mirrored to one other, or to itself on the "
                            "axis",
                        )
                    )
            pair = frozenset((a, b))
            if a == b or pair in seen or a not in devices or b not in devices:
                continue
            seen.add(pair)
            ma, mb = devices[a], devices[b]
            differences = _differences(ma, mb)
            if differences:
                problems.append(
                    Problem(
                        path,
                        f"{a} and {b} are mirror images but differ in size "
                        f"({differences})",
                        "mirrored places hold devices of one size, or one device on "
                        "the axis",
                    )
                )
                continue
            # Fingers that can't be split evenly are `_fingers`' problem.
            total = ma.fingers * ma.multiplier
            even = total % places[a] == 0 and total % places[b] == 0
            if places[a] != places[b] and even:
                problems.append(
                    Problem(
                        path,
                        f"{a} and {b} are mirror images but have {places[a]} and "
                        f"{places[b]} places in the plan, so "
                        f"{total // places[a]} and {total // places[b]} fingers "
                        "per place",
                        "give them as many places, so that mirrored places hold "
                        "as many fingers",
                    )
                )
    return problems


def _differences(a: circuit_pb2.Mosfet, b: circuit_pb2.Mosfet) -> str:
    """How two transistors differ in size, "" if they don't."""
    found: list[str] = []
    if a.cell != b.cell:
        found.append(f"{a.cell} and {b.cell}")
    if a.finger_width_nm != b.finger_width_nm:
        found.append(
            f"fingers {a.finger_width_nm / 1000:g} and "
            f"{b.finger_width_nm / 1000:g} um wide"
        )
    if a.length_nm != b.length_nm:
        found.append(f"{a.length_nm / 1000:g} and {b.length_nm / 1000:g} um long")
    if a.fingers != b.fingers:
        found.append(f"{a.fingers} and {b.fingers} fingers")
    if a.multiplier != b.multiplier:
        found.append(f"multipliers {a.multiplier} and {b.multiplier}")
    return ", ".join(found)


def _taps(
    rows: Sequence[CellRow], devices: Mapping[str, circuit_pb2.Mosfet]
) -> list[Problem]:
    """The problems of the rows' taps and bulks (see the module's
    docstring), for rows whose devices are all core MOSFETs of the
    schematic, each row's of one polarity."""
    # The polarities of the transistors on each bulk net.
    polarities: dict[str, set[int]] = defaultdict(set)
    for row in rows:
        if isinstance(row, Transistors):
            for name in row.left + (row.right or ()):
                polarities[devices[name].b].add(devices[name].polarity)
    problems: list[Problem] = []
    for k, row in enumerate(rows):
        if not isinstance(row, Taps):
            continue
        on = polarities.get(row.net, set())
        if not on:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"{row.net} is the bulk of no transistor in the rows",
                    _bulks(polarities),
                )
            )
        elif len(on) > 1:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"{row.net} is the bulk of both NMOS and PMOS transistors, so "
                    "its taps would be both substrate and well taps",
                    "the substrate is NMOS transistors' bulk and a well PMOS "
                    "transistors', so give them different bulk nets",
                )
            )
    if problems:
        return problems
    # Each row's kind, as `mos.Row.kind`, and whether it is in a well.
    kinds = [_kind(row, devices, polarities) for row in rows]
    wells = [in_well(kind) for kind in kinds]
    for k, row in enumerate(rows):
        if not isinstance(row, Taps) or kinds[k] != "ntap":
            continue
        low, high = k, k
        while low > 0 and wells[low - 1]:
            low -= 1
        while high < len(rows) - 1 and wells[high + 1]:
            high += 1
        if "pmos" not in kinds[low : high + 1]:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"{row.net} is the bulk of PMOS transistors, so these are a "
                    "well's taps, but no PMOS row is in their well",
                    "put the row next to a PMOS row, or to a well's taps next to one",
                )
            )
    # Each row's bulk net, once each transistor row's devices share one.
    bulks: list[str] = []
    for k, row in enumerate(rows):
        if isinstance(row, Taps):
            bulks.append(row.net)
            continue
        names = list(dict.fromkeys(row.left + (row.right or ())))
        first = devices[names[0]].b
        other = next((n for n in names if devices[n].b != first), None)
        if other is not None:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"{names[0]}'s bulk is {first} and {other}'s is {devices[other].b}",
                    "a row's transistors share a bulk net, so give "
                    f"{other} a row of its own",
                )
            )
        bulks.append(first)
    if problems:
        return problems
    return _bodies(rows, bulks, wells) or _reach(rows, bulks, wells)


def _kind(
    row: CellRow,
    devices: Mapping[str, circuit_pb2.Mosfet],
    polarities: Mapping[str, set[int]],
) -> str:
    """A row's kind, as `mos.Row.kind`: "nmos" or "pmos", or the taps'
    "ptap" or "ntap", for the polarity of the transistors on their net."""
    if isinstance(row, Taps):
        return "ptap" if circuit_pb2.NMOS in polarities[row.net] else "ntap"
    return "nmos" if devices[row.left[0]].polarity == circuit_pb2.NMOS else "pmos"


def _bulks(polarities: Mapping[str, Collection[int]]) -> str:
    """The transistors' bulk nets, with their polarities: what a tap row
    may be of."""
    named = [
        f"{net} ({' and '.join(_polarity_name(p) for p in sorted(polarities[net]))})"
        for net in sorted(polarities)
    ]
    if len(named) == 1:
        return f"theirs is {named[0]}"
    return f"theirs are {_and(named)}"


def _bodies(
    rows: Sequence[CellRow], bulks: Sequence[str], wells: Sequence[bool]
) -> list[Problem]:
    """The rows that don't share their body's bulk net: each run of rows in
    a well is a body, and so are all the rows outside wells, on the
    substrate; the first row of each, from the top, gives its net."""
    bodies: list[list[int]] = [[k for k in range(len(rows)) if not wells[k]]]
    for k in range(len(rows)):
        if wells[k]:
            if k and wells[k - 1]:
                bodies[-1].append(k)
            else:
                bodies.append([k])
    problems: list[Problem] = []
    for b, body in enumerate(bodies):
        for k in body[1:]:
            if bulks[k] == bulks[body[0]]:
                continue
            others = _and(sorted({bulks[j] for j in body} - {bulks[k]}))
            if b:
                wrong = (
                    "the rows in a well share a bulk net, and this row's is "
                    f"{bulks[k]} where the others' in its well are {others}"
                )
                valid = "put a row that isn't in a well between them"
            else:
                wrong = (
                    "the rows outside wells are all on the substrate, so they share "
                    f"a bulk net, and this row's is {bulks[k]} where the others' "
                    f"are {others}"
                )
                valid = (
                    "give its transistors the others' bulk"
                    if isinstance(rows[k], Transistors)
                    else "make it a row of the others' taps, or leave it out"
                )
            problems.append(Problem(f"rows[{k}]", wrong, valid))
    return problems


def _reach(
    rows: Sequence[CellRow], bulks: Sequence[str], wells: Sequence[bool]
) -> list[Problem]:
    """The transistor rows that no tap row of their bulk reaches: for NMOS,
    one outside wells with no row in a well between them; for PMOS, one in
    their well."""
    problems: list[Problem] = []
    for k, row in enumerate(rows):
        if not isinstance(row, Transistors):
            continue
        reached = any(
            isinstance(other, Taps)
            and other.net == bulks[k]
            and all(wells[m] == wells[k] for m in range(min(j, k) + 1, max(j, k)))
            for j, other in enumerate(rows)
        )
        if reached:
            continue
        tap = repr(Taps(bulks[k], source=None))
        if wells[k]:
            wrong = f"no {tap} row reaches these PMOS transistors' bulk in their well"
            valid = f"add {tap} in their well, next to this row or to another in it"
        else:
            wrong = (
                f"no {tap} row reaches these NMOS transistors' bulk without crossing "
                "a well"
            )
            valid = f"add {tap} with no row in a well between it and this row"
        problems.append(Problem(f"rows[{k}]", wrong, valid))
    return problems


def _ports(
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> list[Problem]:
    """The ports on no transistor or tap of the rows."""
    nets = {row.net for row in rows if isinstance(row, Taps)}
    for row in rows:
        if isinstance(row, Transistors):
            for name in row.left + (row.right or ()):
                m = devices[name]
                nets.update((m.d, m.g, m.s))
    return [
        Problem(
            "",
            f"port {port} is not on any transistor or tap in the rows",
            "a port must be a source, drain or gate of the rows' transistors, or a "
            "tap row's net",
        )
        for port in dict.fromkeys(ports)
        if port not in nets
    ]


# --- The twins and the crossings ------------------------------------------


def _nets(rows: Sequence[planning.Row], mirrored: bool = False) -> set[str]:
    """The nets of the planned rows' sources, drains and gates, and of
    their tap rows; or, if `mirrored`, of the mirrored rows only."""
    nets: set[str] = set()
    for row in rows:
        if isinstance(row, TapRow):
            if not mirrored:
                nets.add(row.net)
        elif row.symmetric or not mirrored:
            nets |= set().union(*sides(row))
    return nets


def _twins(
    plan: Stack,
    image: Mapping[str, str],
    lost: Collection[str],
    nets: Collection[str],
    mirrored: Collection[str],
) -> list[Problem]:
    """The problems of the plan's twins: nets that have an image, or that
    aren't the rows', a net paired with itself, and a net in two pairs."""
    problems: list[Problem] = []
    paired: dict[str, int] = {}
    for k, twins in enumerate(plan.twins):
        path = f"twins[{k}]"
        names = list(dict.fromkeys((twins.first, twins.second)))
        for net in names:
            why = _imaged(net, image, lost, nets, mirrored)
            if why:
                problems.append(
                    Problem(path, f"{why}, so it can't be a twin", _lost(lost))
                )
        if len(names) == 1:
            problems.append(
                Problem(
                    path,
                    f"{twins.first} is paired with itself",
                    "a net's twin is another net without an image",
                )
            )
        for net in names:
            if net in paired:
                problems.append(
                    Problem(
                        path,
                        f"{net} is in twins[{paired[net]}] too",
                        "a net has one twin at most",
                    )
                )
            else:
                paired[net] = k
    return problems


def _imaged(
    net: str,
    image: Mapping[str, str],
    lost: Collection[str],
    nets: Collection[str],
    mirrored: Collection[str],
) -> str:
    """Why `net` isn't a net without an image; "" if it is one."""
    if net in lost:
        return ""
    if net not in nets:
        return f"{net} is no net of the rows"
    if net not in mirrored:
        return f"{net} is in no mirrored row"
    if image[net] == net:
        return f"{net} is its own image"
    return f"{net} has an image, {image[net]}"


def _lost(lost: Collection[str]) -> str:
    """The nets without an image, which twins may pair."""
    if not lost:
        return "these rows have no nets without an image, so they have no twins"
    if len(lost) == 1:
        return f"the only net without an image here is {next(iter(lost))}"
    return f"the nets without an image here are {_and(sorted(lost))}"


def _crossings(
    plan: Stack,
    image: Mapping[str, str],
    lost: Collection[str],
    segmented: Segments,
    nets: Collection[str],
) -> list[Problem]:
    """The problems of the plan's crossings: nets that don't cross the axis
    or aren't each other's image, a net in two crossings, choices that
    aren't the plan's, a channel that the plan doesn't have, crossings
    that aren't listed from the lowest up, and pairs that cross but that no
    crossing names."""
    twisted = segmented.twisted
    pairs = sorted((net, image[net]) for net in twisted if net < image[net])
    crossing = (
        f"the nets that cross the axis here are {_and([f'{a}/{b}' for a, b in pairs])}"
        if pairs
        else "no net crosses the axis here, so leave the crossing out"
    )
    problems: list[Problem] = []
    crossing_of: dict[str, int] = {}
    last = len(plan.cell_rows())
    # The crossing listed last before each, in a channel of the plan's, and
    # its index.
    before: tuple[int, Crossing] | None = None
    for k, c in enumerate(plan.crossings):
        path = f"crossings[{k}]"
        if not isinstance(c.channel, int) or not 0 <= c.channel <= last:
            problems.append(
                Problem(
                    path,
                    f"channel is {_literal(c.channel)}",
                    f"the plan has channels 0, above the top row, to {last}, below "
                    "the bottom row",
                )
            )
            continue
        if before is not None and c.channel > before[1].channel:
            j, under = before
            problems.append(
                Problem(
                    path,
                    f"it crosses in channels[{c.channel}], lower than crossings"
                    f"[{j}], {under.rising}/{under.falling}, in channels"
                    f"[{under.channel}], which is listed before it",
                    "list the crossings from the lowest up: those of lower "
                    "channels, which have higher numbers, first",
                )
            )
        before = (k, c)
    for k, c in enumerate(plan.crossings):
        path = f"crossings[{k}]"
        names = list(dict.fromkeys((c.rising, c.falling)))
        uncrossed = [net for net in names if net not in twisted]
        for net in uncrossed:
            problems.append(
                Problem(path, _uncrossed(net, image, lost, segmented, nets), crossing)
            )
        if not uncrossed and image[c.rising] != c.falling:
            problems.append(
                Problem(
                    path,
                    f"{c.falling} isn't {c.rising}'s image",
                    f"{c.rising}'s image is {image[c.rising]}",
                )
            )
        for net in names:
            if net in crossing_of:
                problems.append(
                    Problem(
                        path,
                        f"{net} is in crossings[{crossing_of[net]}] too",
                        "a net crosses its image once",
                    )
                )
            else:
                crossing_of[net] = k
        if c.style not in get_args(Style):
            choices = _or([_literal(s) for s in get_args(Style)])
            problems.append(
                Problem(
                    path,
                    f"style is {_literal(c.style)}",
                    f"a crossing's style is {choices}",
                )
            )
        if c.pins not in get_args(Pins):
            choices = _or([_literal(p) for p in get_args(Pins)])
            problems.append(
                Problem(
                    path,
                    f"pins is {_literal(c.pins)}",
                    f"a crossing's pins are {choices}",
                )
            )
    for a, b in pairs:
        if a in crossing_of or b in crossing_of:
            continue
        add = Crossing(a, b, style="four_tracks", pins="one", source=None)
        problems.append(
            Problem(
                "",
                f"{a} and {b} have terminals on both sides of the axis, so they cross "
                "it, but no crossing names them",
                f"add {add!r}",
            )
        )
    return problems


def _uncrossed(
    net: str,
    image: Mapping[str, str],
    lost: Collection[str],
    segmented: Segments,
    nets: Collection[str],
) -> str:
    """Why `net` doesn't cross its image."""
    if net not in nets:
        return f"{net} is no net of the rows"
    if not segmented.symmetric:
        return f"{net} doesn't cross the axis, as the rows have none"
    if net in lost:
        return f"{net} has no image, so it doesn't cross the axis"
    if image.get(net, net) == net:
        return f"{net} is its own image, so it doesn't cross the axis"
    if net not in segmented.split:
        return (
            f"{net} has terminals on one side of the axis only, so it doesn't cross it"
        )
    return (
        f"{net}'s image, {image[net]}, has terminals on one side of the axis only, "
        f"so the two don't cross: a track of its own ({net}(X)) joins {net}'s sides"
    )


def _pins(
    plan: Stack,
    ports: Sequence[str],
    edges: Mapping[str, Edge],
    image: Mapping[str, str],
) -> list[Problem]:
    """The problems of the plan's ports: a net that isn't a port of the
    rows, a port in two of them, a reach that isn't one of the plan's
    choices or that doesn't keep the edge where the schematic says that a
    parent joins the port, mirror images (`image`) or twins that are both
    ports reaching otherwise; and ports of the rows that none names."""
    known = list(dict.fromkeys(ports))
    problems = [Problem("", *wrong) for wrong in sideways(known, edges)]
    named: dict[str, int] = {}
    for k, port in enumerate(plan.ports):
        path = f"ports[{k}]"
        if port.net not in known:
            are = (
                f"the rows' ports are {_and(known)}"
                if known
                else "the rows have no ports, so leave it out"
            )
            problems.append(Problem(path, f"{port.net} is no port of the rows", are))
        elif port.net in named:
            problems.append(
                Problem(
                    path,
                    f"{port.net} is in ports[{named[port.net]}] too",
                    "state how far each port's pins reach once",
                )
            )
        else:
            named[port.net] = k
        if port.reach not in get_args(Reach):
            choices = _or([_literal(r) for r in get_args(Reach)])
            problems.append(
                Problem(
                    path,
                    f"reach is {_literal(port.reach)}",
                    f"a port's pins reach {choices}",
                )
            )
        elif port.net in known and port.reach != "full":
            edge = edges.get(port.net)
            if edge != port.reach and edge not in ("left", "right"):
                problems.append(Problem(path, *_unkept(port, edge)))
    # A net's columns mirror its image's, and twins' columns are mirror
    # images too, so mirror images and twins that are both ports reach
    # alike: their pins are mirror images, as a symmetric layout's nets are.
    reaches = {net: plan.ports[k].reach for net, k in named.items()}
    imaged = {(min(net, other), max(net, other)) for net, other in image.items()}
    pairs = [("mirror image", a, b) for a, b in sorted(imaged) if a != b]
    pairs += [("twin", pair.first, pair.second) for pair in plan.twins]
    for mate, first, second in pairs:
        a, b = sorted((first, second), key=lambda n: named.get(n, -1))
        if a in reaches and b in reaches and reaches[a] != reaches[b]:
            problems.append(
                Problem(
                    f"ports[{named[b]}]",
                    f"{b}'s {mate}, {a}, is a port whose pins reach "
                    f"{_literal(reaches[a])}, and {mate}s' columns are mirror images",
                    f"give it reach={_literal(reaches[a])} too",
                )
            )
    for net in known:
        if net not in named:
            add = Port(net, reach="full", source=None)
            problems.append(
                Problem(
                    "",
                    f"port {net} is in no Port, which says how far its pins reach",
                    f"add {add!r}",
                )
            )
    return problems


def sideways(ports: Sequence[str], edges: Mapping[str, Edge]) -> list[tuple[str, str]]:
    """What is wrong with each of the rows' `ports` that the schematic says
    a parent joins at the cell's left or right edge, and what would be
    valid: the rows' pins are columns, which reach the top and bottom edges
    only."""
    wrong: list[tuple[str, str]] = []
    for net in dict.fromkeys(ports):
        edge = edges.get(net)
        if edge in ("left", "right"):
            wrong.append(
                (
                    f"the schematic says that a parent joins {net} at the cell's "
                    f"{edge} edge, but the rows engine reaches the top and bottom "
                    "edges only: its pins are columns",
                    f'declare edge="top", "bottom" or none on {net}, or route the '
                    "block with a picture or authored routing, whose pins reach "
                    "any edge",
                )
            )
    return wrong


def _unkept(port: Port, edge: Edge | None) -> tuple[str, str]:
    """What is wrong with `port`'s reach, "top" or "bottom", where the
    schematic says that a parent joins it at `edge`, or anywhere (None), and
    what would be valid."""
    net, reach = port.net, port.reach
    pins = f"{net}'s pins reach only the cell's {reach} edge"
    if edge is None:
        return (
            f"{pins}, but the schematic declares no edge for {net}, so a parent "
            "may join it anywhere along the cell's height",
            f'give it reach="full", or declare edge="{reach}" on the port in the '
            "schematic, if a parent joins it there",
        )
    return (
        f"{pins}, but the schematic says that a parent joins {net} at the {edge} edge",
        f'give it reach="{edge}" or reach="full"',
    )


# --- The columns ----------------------------------------------------------


def spacings(
    plan: Stack,
    segmented: Segments,
    ports: Collection[str],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
) -> list[Problem]:
    """Every declared/image net has a column, without contradicting a shield."""
    if not plan.spacings:
        return []
    wanted = wanted_columns(segmented.places, ports, mates, twins)
    nets = {s.net for s in wanted}
    by = shield_map(plan.shields, mates)
    problems: list[Problem] = []
    for k, spacing in enumerate(plan.spacings):
        pairs = routing_lib.spacing_pairs((spacing,), mates)
        for net in sorted({net for pair in pairs for net in pair} - nets):
            problems.append(
                Problem(
                    f"spacings[{k}]",
                    f"{net} has no column",
                    "space nets with columns in this stack",
                )
            )
        for (a, b), pitches in pairs.items():
            if a == b:
                problems.append(
                    Problem(
                        f"spacings[{k}]",
                        f"routing images require {a} apart from itself",
                        "choose disjoint net sets and images",
                    )
                )
            elif pitches > 1 and (by.get(a) == b or by.get(b) == a):
                problems.append(
                    Problem(
                        f"spacings[{k}]",
                        f"{a}/{b} spacing conflicts with a one-pitch shield",
                        "keep the shield one pitch from its victim",
                    )
                )
    return problems


def shields(
    plan: Stack,
    segmented: Segments,
    ports: Collection[str],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
) -> list[Problem]:
    """Shield declarations, column existence and a tap rail in every extent.

    Layout additionally checks the shield net's schematic supply/ground role;
    the rows library consumes device nets and tap rows rather than port roles.
    """
    if not plan.shields:
        return []
    wanted = wanted_columns(segmented.places, ports, mates, twins)
    pinned = routing_lib.pins(
        segmented.places, ports, segmented.twisted, plan.crossings, plan.ports
    )
    rails = {
        (len(plan.cell_rows()) - 1 - k): row.net
        for k, row in enumerate(plan.cell_rows())
        if isinstance(row, Taps)
    }
    problems: list[Problem] = []
    seen: set[str] = set()
    effective: dict[str, str] = {}
    for k, shield in enumerate(plan.shields):
        path = f"shields[{k}]"
        if shield.net in seen:
            problems.append(
                Problem(path, f"{shield.net} is shielded twice", "list it once")
            )
            continue
        seen.add(shield.net)
        if shield.net == shield.by:
            problems.append(
                Problem(path, "a net cannot shield itself", "choose a supply or ground")
            )
            continue
        if shield.by not in rails.values():
            problems.append(
                Problem(
                    path,
                    f"{shield.by} has no tap rail",
                    "choose a supply or ground with a tap row",
                )
            )
            continue
        local = shield_map((shield,), mates)
        for net, by in local.items():
            if net in effective and effective[net] != by:
                problems.append(
                    Problem(
                        path,
                        f"{net} has conflicting shields: {effective[net]} and {by}",
                        "choose one shield net for the pair",
                    )
                )
                continue
            effective[net] = by
            columns = sorted(s for s in wanted if s.net == net)
            if not columns:
                problems.append(
                    Problem(
                        path,
                        f"{net} has no column",
                        "shield a net with a column in these rows",
                    )
                )
            for s in columns:
                low, high = column_extent(
                    s, segmented.places, pinned, mates, twins, segmented.count
                )
                if not any(
                    n == by and low <= 2 * i + 1 <= high for i, n in rails.items()
                ):
                    problems.append(
                        Problem(
                            path,
                            f"{s}'s column has no {by} tap rail in its extent",
                            "add a tap row inside the shielded column's extent",
                        )
                    )
    return problems


def _columns(
    plan: Stack,
    segmented: Segments,
    ports: Collection[str],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    nets: Collection[str],
) -> list[Problem]:
    """The problems of the plan's columns: segments listed twice, that
    the rows don't have, that need no column, or whose mirror image or twin
    is listed too (which places both); and segments that need a column but
    are placed by none."""
    places = segmented.places
    wanted = wanted_columns(places, ports, mates, twins)
    problems: list[Problem] = []
    listed: dict[Seg, int] = {}
    for k, s in enumerate(plan.columns):
        path = f"columns[{k}]"
        if s in listed:
            problems.append(
                Problem(
                    path, f"{s} is listed at columns[{listed[s]}] too", "list it once"
                )
            )
            continue
        listed[s] = k
        if s not in places:
            problems.append(Problem(path, *_no_segment(s, segmented, nets)))
            continue
        other = mates.get(s, s)
        if s not in wanted:
            where = _where(plan.cell_rows(), places[s])
            if s.net in twins:
                wrong = (
                    f"{s} is in one place ({where}) and isn't a port, nor is its "
                    f"twin {other} in more than one place or a port, so neither "
                    "has a column"
                )
            else:
                wrong = (
                    f"{s} is in one place ({where}) and isn't a port, so it has no "
                    "column"
                )
            problems.append(Problem(path, wrong, "leave it out"))
            continue
        if other != s and other in wanted and other in listed:
            problems.append(
                Problem(
                    path,
                    f"{s} is placed with its {_mate(s, twins)}, {other}, at "
                    f"columns[{listed[other]}]",
                    "list one of them",
                )
            )
    for s in sorted(wanted):
        other = mates.get(s, s)
        paired = other != s and other in wanted
        if s in listed or (paired and other in listed) or (paired and other < s):
            continue
        if not paired:
            why = _wanted(s, plan.cell_rows(), places, ports)
            problems.append(
                Problem("", f"{s} {why} but has no column", f"add {s} to the columns")
            )
            continue
        # Named by the one of the two that needs a column of its own, if
        # only one does, as a twin may need one only for its twin.
        first, second = (
            (s, other) if _wanted(s, plan.cell_rows(), places, ports) else (other, s)
        )
        why = _wanted(first, plan.cell_rows(), places, ports)
        problems.append(
            Problem(
                "",
                f"{first} {why} but has no column, nor has its "
                f"{_mate(first, twins)} {second}",
                "add one of them to the columns",
            )
        )
    return problems


def _no_room(plan: Stack, error: NoRoom, mates: Mapping[Seg, Seg]) -> Problem:
    """The problem of a column that no x within the search's reach keeps
    off the clear groups' spans that take it (`error`), named by the
    column that places it and the groups' statements, with their lines."""
    s = error.segment
    listed = [k for k, c in enumerate(plan.columns) if c in (s, mates.get(s, s))]
    path = f"columns[{listed[0]}]" if listed else ""
    statements = {g.group.name: g for g in grouped(plan.rows)}
    groups = []
    for k in error.kept:
        g = statements[k.group]
        where = f", {g.group.source}," if g.group.source else ""
        groups.append(
            f"group {k.group} ({g.path}{where} from x = {k.x0 / 1000:g} to "
            f"{k.x1 / 1000:g} um)"
        )
    names = _or([f'group {k.group} columns="any"' for k in error.kept])
    return Problem(
        path,
        f"{s}'s column can't be kept off the rows of {_and(groups)}, whose "
        "columns are clear: no x beside them is free within "
        f"{routing_lib.reach()} column pitches of where it should be",
        f"give {names}, so that the column may cross the rows",
    )


def _no_segment(s: Seg, segmented: Segments, nets: Collection[str]) -> tuple[str, str]:
    """Why `s` is no segment of the rows, and what would be valid."""
    net = s.net
    if net not in nets:
        return f"{net} is no net of the rows", "leave it out"
    split = net in segmented.split
    if not s.part and split:
        return (
            f"{net} is split at the axis (it has terminals on both sides)",
            f"name {net}(L) and {net}(R)",
        )
    if s.part == "X" and net in segmented.twisted:
        return (
            f"{net} crosses its image on the crossing's own tracks, so it has no {s}",
            f"{net}'s columns are {net}(L) and {net}(R)",
        )
    if s.part == "X" and split:
        return (
            f"{s} is the track that joins {net}'s sides, which has no column of "
            "its own",
            f"{net}'s columns are {net}(L) and {net}(R)",
        )
    if s.part and not split:
        return f"{net} isn't split at the axis, so it has no sides", f"name {net}"
    return f"{s} is no segment of the rows", "leave it out"


def _wanted(
    s: Seg,
    rows: Sequence[CellRow],
    places: Mapping[Seg, Collection[Place]],
    ports: Collection[str],
) -> str:
    """Why `s` needs a column of its own, "" if it needs one only as the
    twin of a net that needs one (see `routing.wanted_columns`)."""
    if len(places[s]) > 1:
        return f"is in {_where(rows, places[s])}"
    if s.part in ("L", "R"):
        return "is a side of a net split at the axis, which its column joins across it,"
    if s.net in ports:
        return "is a port, whose column is its pin,"
    return ""


def _mate(s: Seg, twins: Mapping[str, str]) -> str:
    """What a segment's mate is to it."""
    return "twin" if s.net in twins else "image"


def _where(rows: Sequence[CellRow], places: Collection[Place]) -> str:
    """Where `places` are, from the top, in the plan's terms: "the channel
    below "M1 | M2"", "the rail of tap("vss")"."""
    count = len(rows)
    channels: list[str] = []
    rails: list[str] = []
    for kind, i in sorted(places, key=lambda p: (p[0] == "rail", -p[1])):
        if kind == "channel":
            k = count - i
            channels.append(
                f"above {pictured(rows[0])}"
                if k == 0
                else f"below {pictured(rows[k - 1])}"
            )
        else:
            rails.append(f"{rows[count - 1 - i]!r}")
    found: list[str] = []
    if channels:
        found.append(f"the channel{'s' if len(channels) > 1 else ''} {_and(channels)}")
    if rails:
        found.append(f"the rail{'s' if len(rails) > 1 else ''} of {_and(rails)}")
    return " and ".join(found)


# --- The channels ---------------------------------------------------------


def _channels(
    plan: Stack,
    segmented: Segments,
    extents: Mapping[int, Extents],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> list[Problem]:
    """The problems of each channel's tracks, from the top: what it lists
    against the tracks it has, then its bands, then its order against the
    straps."""
    count = segmented.count
    problems: list[Problem] = []
    for k, channel in enumerate(plan.channels):
        c = count - k
        path = f"channels[{k}]"
        tracks, own = extents[c].tracks, extents[c].own
        lower, upper = segmented.lower[c], segmented.upper[c]
        # Twins that only their columns would give a track here, which a
        # plan may list whether they get one or not, as that depends on the
        # sizes.
        optional = {
            Seg(net)
            for net, other in twins.items()
            if Seg(net) not in own and Seg(other) in own
        }
        has = _tracks(tracks)
        found: list[Problem] = []
        band_of: dict[Seg, int] = {}
        for b, band in enumerate(channel.bands):
            if not band:
                found.append(
                    Problem(path, f"bands[{b}] is empty", "a band has a track or more")
                )
            for s in band:
                if s in band_of:
                    found.append(Problem(path, f"{s} is listed twice", "list it once"))
                    continue
                band_of[s] = b
                if s not in tracks and s not in optional:
                    found.append(Problem(path, f"{s} has no track here", has))
        for s in sorted(tracks):
            if s not in band_of:
                why = _track(s, lower, upper, twins)
                found.append(Problem(path, f"{s} {why} but isn't listed", has))
        if not found:
            found = _bands(path, tracks, band_of, mates, twins, routing)
        if not found:
            found = _straps(
                plan, k, channel.bands, tracks, lower, upper, mates, routing
            )
        problems += found
    return problems


def _tracks(tracks: Collection[Seg]) -> str:
    """The tracks a channel has, which it must list."""
    if not tracks:
        return "this channel has no tracks: tracks()"
    if len(tracks) == 1:
        return f"this channel's only track is {next(iter(tracks))}"
    return f"this channel's tracks are {', '.join(sorted(map(str, tracks)))}"


def _track(
    s: Seg,
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    twins: Mapping[str, str],
) -> str:
    """Why `s` has a track in a channel."""
    if s in lower or s in upper:
        return "has straps here"
    if s.part == "X":
        return f"joins {s.net}'s sides here"
    if s.net in twins:
        return f"has a track here from its column, as its twin {twins[s.net]} has one,"
    return "has a track here"


def _bands(
    path: str,
    tracks: Mapping[Seg, tuple[int, int]],
    band_of: Mapping[Seg, int],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> list[Problem]:
    """Mirror images and twins whose tracks don't overlap, and so share an
    index, but which are listed in different bands."""
    problems: list[Problem] = []
    for s in sorted(tracks):
        other = mates.get(s, s)
        if (
            s < other
            and other in tracks
            and not overlap(tracks[s], tracks[other], routing)
            and band_of[s] != band_of[other]
        ):
            what = "twins" if s.net in twins else "mirror images"
            problems.append(
                Problem(
                    path,
                    f"{s} and {other} are {what} whose tracks don't overlap here, so "
                    f"they must share an index, but {s} is in bands[{band_of[s]}] "
                    f"and {other} in bands[{band_of[other]}]",
                    "list them in one band",
                )
            )
    return problems


def _straps(
    plan: Stack,
    k: int,
    bands: Sequence[Sequence[Seg]],
    tracks: Mapping[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
) -> list[Problem]:
    """Whether the order of channel `k`'s tracks keeps their straps apart:
    the units whose straps can't be ordered at all, or else each track
    listed after one that it must be below."""
    path = f"channels[{k}]"
    cells = plan.cell_rows()
    listed = [unit for _, unit in listed_units(bands, tracks, mates, routing)]
    below = must_be_below(listed, lower, upper, routing)
    crossed = cycles(listed, below)
    if crossed:
        names = _and(["/".join(map(str, unit)) for unit in crossed])
        # The rows above and below the channel, whose straps these are.
        neighbours = [
            pictured(row)
            for row in cells[max(k - 1, 0) : k + 1]
            if isinstance(row, Transistors)
        ]
        return [
            Problem(
                path,
                f"the straps of {names} cross each other's tracks whichever way "
                "they are ordered",
                f"turn {_or(neighbours)} the other way, or reorder the rows",
            )
        ]
    # A unit counts where the first of its tracks is listed.
    position = {unit: i for i, unit in enumerate(listed)}
    first = {unit: _first(unit, bands) for unit in listed}
    problems: list[Problem] = []
    for unit in listed:
        for under in sorted(below.get(unit, ()), key=lambda u: position[u]):
            if position[under] < position[unit]:
                continue
            a, x, b, y = _meeting(under, unit, lower, upper, routing)
            wrong = (
                f"{a}'s strap from {pictured(cells[k])} below, at x = "
                f"{x / 1000:g} um, meets {b}'s from {pictured(cells[k - 1])} "
                f"above, at x = {y / 1000:g} um, so {a}'s track must be below {b}'s"
            )
            valid = f"list {a} before {b}"
            counted = [
                f"{s} counts where {first[u]} is listed, as they share an index"
                for s, u in ((a, under), (b, unit))
                if first[u] != s
            ]
            if counted:
                valid += f" ({'; '.join(counted)})"
            problems.append(Problem(path, wrong, valid))
    return problems


def _first(unit: Unit, bands: Sequence[Sequence[Seg]]) -> Seg:
    """The track of `unit` that is listed first."""
    for band in bands:
        for s in band:
            if s in unit:
                return s
    raise AssertionError(f"{unit} isn't listed")


def _meeting(
    under: Unit,
    over: Unit,
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    routing: Dimensions,
) -> tuple[Seg, int, Seg, int]:
    """A track of `under` and the x of its strap from below that meets the
    strap from above, at the x given, of a track of `over`."""
    for a in sorted(under):
        for b in sorted(over):
            for x in sorted(lower.get(a, ())):
                for y in sorted(upper.get(b, ())):
                    if abs(x - y) < routing.clearance:
                        return a, x, b, y
    raise AssertionError(f"no strap of {under} meets one of {over}")


# --- Messages ---------------------------------------------------------------

# A group's name: letters, digits and "_".
_NAME = re.compile(r"[A-Za-z0-9_]+")


def _a(name: str) -> str:
    """`name` after its indefinite article: "a tuple", "an int"."""
    return f"{'an' if name[:1].lower() in tuple('aeiou') else 'a'} {name}"


def _count(n: int, word: str) -> str:
    return f"{n} {word}" if n == 1 else f"{n} {word}s"


def _and(items: Sequence[str]) -> str:
    if len(items) == 1:
        return items[0]
    return f"{', '.join(items[:-1])} and {items[-1]}"


def _or(items: Sequence[str]) -> str:
    if len(items) == 1:
        return items[0]
    return f"{', '.join(items[:-1])} or {items[-1]}"


def _literal(value: object) -> str:
    """A choice as plan.py writes it, "up", or the value as Python prints
    it if it isn't a string."""
    if isinstance(value, str) and '"' not in value and "\\" not in value:
        return f'"{value}"'
    return repr(value)


def _polarity(mosfet: circuit_pb2.Mosfet) -> str:
    return _polarity_name(mosfet.polarity)


def _polarity_name(polarity: int) -> str:
    return "NMOS" if polarity == circuit_pb2.NMOS else "PMOS"


# --- A picture's checks -----------------------------------------------------


def check_taps(rows: Sequence[planning.Row], built: Sequence[mos.Row]) -> None:
    """Checks that the rows (bottom up, `built` in any coordinates) share
    bulk nets as the substrate and the wells join them (`_picture_bulks`),
    and that every transistor row has a tap row of its bulk net that
    reaches it: in its well for PMOS rows, and for NMOS rows outside wells,
    with no well between them."""
    bulks = _picture_bulks(rows, built)
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow) or reaching(rows, built, i, bulks[i]):
            continue
        well = in_well(built[i].kind)
        raise RowsError(
            located(
                row.source,
                f"no `{tap_item(bulks[i])}` row reaches these "
                f"{'PMOS' if well else 'NMOS'} transistors' bulk"
                + (" in their well" if well else " without crossing a well"),
            )
        )


def _picture_bulks(rows: Sequence[planning.Row], built: Sequence[mos.Row]) -> list[str]:
    """The bulk net of each row, which must be one net for the transistors
    of a row, for the rows in a well (which joins them), and for the rows
    outside wells, which are all on the substrate (no PDK here isolates
    NMOS transistors from it)."""
    bulks: list[str] = []
    for row in rows:
        if isinstance(row, TapRow):
            bulks.append(row.net)
            continue
        nets = {g.mosfet.b for g in row.groups + row.images}
        if len(nets) != 1:
            raise RowsError(
                located(
                    row.source,
                    "the transistors of a row must share a bulk net, not "
                    f"{', '.join(sorted(nets))}",
                )
            )
        bulks.append(nets.pop())
    # Runs of rows in a well, each its own; and the rows outside wells.
    bodies: list[list[int]] = [[]]
    for i, r in enumerate(built):
        if not in_well(r.kind):
            bodies[0].append(i)
        elif i and in_well(built[i - 1].kind):
            bodies[-1].append(i)
        else:
            bodies.append([i])
    for body in bodies:
        # From the top, as the picture lists them.
        ordered = body[::-1]
        for i in ordered[1:]:
            if bulks[i] != bulks[ordered[0]]:
                nets = ", ".join(sorted({bulks[j] for j in body}))
                if in_well(built[i].kind):
                    raise RowsError(
                        located(
                            rows[i].source,
                            f"the rows in a well must share a bulk net, not {nets}; "
                            "put a row that isn't in a well between them",
                        )
                    )
                raise RowsError(
                    located(
                        rows[i].source,
                        "the rows outside wells are all on the substrate, so they "
                        f"must share a bulk net, not {nets}",
                    )
                )
    return bulks


def check_ports(rows: Sequence[planning.Row], ports: Iterable[str]) -> None:
    """Checks that every port is on a transistor or a tap of the rows."""
    nets = {row.net for row in rows if isinstance(row, TapRow)}
    for row in rows:
        if isinstance(row, MosRow):
            nets.update(*sides(row))
    for net in ports:
        if net not in nets:
            raise RowsError(f"port {net} is not on any transistor or tap in the rows")


def check_straps(
    channel: int, units: Sequence[Unit], below: Mapping[Unit, set[Unit]]
) -> None:
    """Checks that the straps of `channels[channel]` (from the top) can be ordered:
    that none must be above itself, through the units that `below` says
    each must be above. The error names those whose straps cross each
    other's tracks, not those only above them."""
    crossed = cycles(units, below)
    if crossed:
        names = ", ".join("/".join(str(seg) for seg in unit) for unit in crossed)
        raise RowsError(
            f"channels[{channel}]: the straps of {names} cross each other's tracks "
            "whichever way they are ordered"
        )
