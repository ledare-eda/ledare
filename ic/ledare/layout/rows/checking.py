"""The rows' own rules (`native_problems`), which native rows
(`native.place`, for `Layout.place_rows` and `Layout.place_frames`) must
keep to be placed at all, before anything is routed. Each broken rule is
a `Problem` that names the row by its number among the rows of
transistors and taps ("rows[k]"), says what is wrong and what would be
valid.

The rules: at least one row of transistors, each naming at least one,
and a mirrored row as many on each side, turned up or down, its dummies a
whole number from 0; every name a core MOSFET of the schematic, a row's
all NMOS or all PMOS; each device's fingers split evenly between its
places, mirrored devices of one size and as many fingers per place, each
mirrored to one device; each tap row the bulk of NMOS or of PMOS
transistors, and a well's taps in a well with a PMOS row; a row's
transistors on one bulk net, a well's rows on one (with its taps), and
the rows outside wells on one, the substrate's; a tap row of each
transistor row's bulk that reaches it, outside wells for NMOS and in its
well for PMOS; and a butted row (`Transistors.butted`) next to no row of
its implant, of transistors or taps, nor to another butted row, so that
its implant is a run of its own, which the butted taps' implant can meet
at its butting edges and beside them, where the neighbours' implant is
whole (`stacking`).

Native placement's passive rows, of resistors or of a capacitor, which
aren't among the rows here, are outside wells, as NMOS rows are, and so
end a well's run where they stand (`native_problems`'s `breaks`).

The taps and bulks are checked only once every row names devices, a
mirrored row as many on each side, all core MOSFETs of the schematic, a
row's of one polarity. Then the tap rows' nets are checked first; once
they are right, the well taps' wells and each row's bulk net; once those
are, the bodies' nets; once those agree, the taps' reach.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from typing import get_args

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows.declarations import CellRow, Problem, Sd, Taps, Transistors
from ic.ledare.layout.rows.planning import in_well


def native_problems(
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    breaks: Collection[int] = (),
) -> list[Problem]:
    """Device, orientation, finger, symmetry and body checks before routing.

    ``breaks`` are the rows (by index) above which a row of no transistors
    or taps stands, between them and the row before: native placement's
    passive rows, of resistors or of a capacitor, which are outside wells,
    as an NMOS row is, and so end a run of rows in a well, as they are
    drawn (`stacking`): a well's
    taps reach only the rows in their well, and a substrate tap the NMOS
    rows across them."""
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
        if row.sd not in get_args(Sd):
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
    problems += _fingers(transistors, devices)
    problems += _mirrored(transistors, devices)
    if drawable and transistors:
        problems += _taps(rows, devices, breaks)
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
        if name not in devices:
            continue
        total = devices[name].fingers * devices[name].multiplier
        if total % count:
            problems.append(
                Problem(
                    f"rows[{first[name]}]",
                    f"{name} has {_count(total, 'finger')}, which can't be split "
                    f"evenly between its {count} places in the rows",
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
) -> list[Problem]:
    """The problems of the mirrored rows' pairs: a device mirrored to two,
    and mirror images that differ in size or in fingers per place, each at
    the row where it is found."""
    places, _ = _places(transistors)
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
                        f"{places[b]} places in the rows, so "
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
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    breaks: Collection[int] = (),
) -> list[Problem]:
    """The problems of the rows' taps and bulks (see the module's
    docstring), for rows whose devices are all core MOSFETs of the
    schematic, each row's of one polarity; a run of rows in a well ends at
    each of ``breaks`` (see `native_problems`)."""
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
        if row.around:
            # A second ring's taps are the other region's of the ring that it
            # surrounds, whatever transistors' bulk its net is, but not the
            # bulk of transistors of that region.
            inner = next(
                r for r in rows if isinstance(r, Taps) and r.ring == row.around
            )
            inside = polarities.get(inner.net, set())
            if on & inside:
                problems.append(
                    Problem(
                        f"rows[{k}]",
                        f"ring {row.ring!r} on {row.net} surrounds ring "
                        f"{row.around!r} on {inner.net}, but {row.net} is the bulk "
                        f"of {_polarity_name(min(on & inside))} transistors too, "
                        "as its ring's are",
                        "a second ring is of the other region's taps: put it on "
                        "a net of the other region, or on none's bulk",
                    )
                )
            continue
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
    for k, row in enumerate(rows):
        if isinstance(row, Taps) and row.around:
            inner = next(
                j
                for j, r in enumerate(rows)
                if isinstance(r, Taps) and r.ring == row.around
            )
            kinds[k] = "ntap" if kinds[inner] == "ptap" else "ptap"
    wells = [in_well(kind) for kind in kinds]
    for k, row in enumerate(rows):
        if not isinstance(row, Taps) or kinds[k] != "ntap" or row.around:
            continue
        low, high = k, k
        while low > 0 and wells[low - 1] and low not in breaks:
            low -= 1
        while high < len(rows) - 1 and wells[high + 1] and high + 1 not in breaks:
            high += 1
        if "pmos" not in kinds[low : high + 1]:
            ended = (
                ", with no passive row between them, which ends a well"
                if breaks
                else ""
            )
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"{row.net} is the bulk of PMOS transistors, so these are a "
                    "well's taps, but no PMOS row is in their well",
                    "put the row next to a PMOS row, or to a well's taps next to "
                    f"one{ended}",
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
    return (
        _bodies(rows, bulks, wells, breaks)
        or _reach(rows, bulks, wells, breaks)
        or _butted(rows, kinds, breaks)
        or _rings(rows, bulks, breaks)
    )


def _rings(
    rows: Sequence[CellRow], bulks: Sequence[str], breaks: Collection[int]
) -> list[Problem]:
    """The problems of the rows' guard rings (`declarations.ring`): each
    ring's two taps, its top and its bottom, and between them, with no
    passive row (`breaks`), the rows that it surrounds, each on its net, in
    no other ring; or, for a ring around a ring (`Taps.around`), that ring
    alone. So a ring of substrate taps surrounds NMOS rows and one of well
    taps PMOS rows, as their bulk is the net of the one or the other's,
    never both (`_taps`), and a second ring the other region's ring."""
    problems: list[Problem] = []
    at: dict[str, list[int]] = defaultdict(list)
    for k, row in enumerate(rows):
        if isinstance(row, Taps) and row.ring:
            at[row.ring].append(k)
    held: dict[int, str] = {}
    for name, taps in at.items():
        if len(taps) != 2:
            problems.append(
                Problem(
                    f"rows[{taps[0]}]",
                    f"ring {name!r} has {_count(len(taps), 'tap row')}",
                    "a ring has two, its top and its bottom: state it with "
                    "ring(...), which states both",
                )
            )
            continue
        top, bottom = taps
        outer = rows[top]
        assert isinstance(outer, Taps)
        if outer.around:
            first, last = rows[top + 1], rows[bottom - 1]
            if not (
                isinstance(first, Taps)
                and isinstance(last, Taps)
                and first.ring == last.ring == outer.around
            ):
                problems.append(
                    Problem(
                        f"rows[{top}]",
                        f"ring {name!r} surrounds ring {outer.around!r}, but "
                        "other rows stand between them",
                        "a ring around a ring surrounds it alone: state it "
                        "with ring(tap(...), *ring(...), tap(...), name=...)",
                    )
                )
            continue
        for k in range(top + 1, bottom + 1):
            if k in breaks:
                problems.append(
                    Problem(
                        f"rows[{k}]",
                        f"a passive row stands in ring {name!r}",
                        "a ring surrounds rows of transistors and taps: put the "
                        "passive row outside it",
                    )
                )
                break
        for k in range(top + 1, bottom):
            if k in held:
                problems.append(
                    Problem(
                        f"rows[{k}]",
                        f"the row is in rings {held[k]!r} and {name!r}",
                        "rings stand apart: end one before the other begins",
                    )
                )
            held[k] = name
            row = rows[k]
            if bulks[k] != bulks[top]:
                what = "taps are" if isinstance(row, Taps) else "bulk is"
                problems.append(
                    Problem(
                        f"rows[{k}]",
                        f"the row is in ring {name!r} on {bulks[top]}, but its "
                        f"{what} {bulks[k]}",
                        "a ring surrounds rows on its net, of the transistors "
                        "whose bulk it is and their taps: put the row outside it",
                    )
                )
        for k in (top, bottom):
            if k in held:
                problems.append(
                    Problem(
                        f"rows[{k}]",
                        f"ring {name!r}'s tap is in ring {held[k]!r}",
                        "rings stand apart: end one before the other begins",
                    )
                )
    return problems


def _butted(
    rows: Sequence[CellRow], kinds: Sequence[str], breaks: Collection[int]
) -> list[Problem]:
    """A butted row next to a row of its implant, of transistors or taps,
    or to another butted row, above or below it with no passive row between
    them (`breaks`): its butted taps' implant, the other, stands beside its
    diffusion across the band of its own implant, which would be a
    neighbour's too, or would meet the neighbour's butted taps' implant,
    its own, beside them in pieces narrower than an implant."""
    implant = {"nmos": "n+", "ntap": "n+", "pmos": "p+", "ptap": "p+"}
    problems: list[Problem] = []
    for k, row in enumerate(rows):
        if not isinstance(row, Transistors) or not row.butted:
            continue
        near = [j for j in (k - 1, k + 1) if 0 <= j < len(rows)]
        near = [j for j in near if max(j, k) not in breaks]
        same = [j for j in near if implant[kinds[j]] == implant[kinds[k]]]
        butted = [
            j
            for j in near
            if isinstance(rows[j], Transistors) and getattr(rows[j], "butted", False)
        ]
        if butted and not same:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"the row is butted, and so is rows[{butted[0]}] next to it, "
                    "whose taps' implant would meet its own beside its taps",
                    "put a tap row between two butted rows, or butt one of them",
                )
            )
        if same:
            problems.append(
                Problem(
                    f"rows[{k}]",
                    f"the row is butted, and rows[{same[0]}] next to it is a "
                    f"{kinds[same[0]]} row, of its {implant[kinds[k]]} implant",
                    "a butted row's neighbours are rows of the other implant, as "
                    "its taps' are, or a passive row: put a tap row of its bulk "
                    "or a row of the other polarity between them",
                )
            )
    return problems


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
    rows: Sequence[CellRow],
    bulks: Sequence[str],
    wells: Sequence[bool],
    breaks: Collection[int] = (),
) -> list[Problem]:
    """The rows that don't share their body's bulk net: each run of rows in
    a well, which each of ``breaks`` ends, is a body, and so are all the
    rows outside wells, on the substrate; the first row of each, from the
    top, gives its net."""
    bodies: list[list[int]] = [[k for k in range(len(rows)) if not wells[k]]]
    for k in range(len(rows)):
        if wells[k]:
            if k and wells[k - 1] and k not in breaks:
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
    rows: Sequence[CellRow],
    bulks: Sequence[str],
    wells: Sequence[bool],
    breaks: Collection[int] = (),
) -> list[Problem]:
    """The transistor rows that no tap row of their bulk reaches: for NMOS,
    one outside wells with no row in a well between them; for PMOS, one in
    their well, which each of ``breaks`` ends."""
    problems: list[Problem] = []
    for k, row in enumerate(rows):
        if not isinstance(row, Transistors):
            continue
        reached = any(
            isinstance(other, Taps)
            and other.net == bulks[k]
            and all(wells[m] == wells[k] for m in range(min(j, k) + 1, max(j, k)))
            and not (
                wells[k]
                and any(m in breaks for m in range(min(j, k) + 1, max(j, k) + 1))
            )
            for j, other in enumerate(rows)
        )
        if reached:
            continue
        tap = repr(Taps(bulks[k], source=None))
        if wells[k]:
            wrong = f"no {tap} row reaches these PMOS transistors' bulk in their well"
            valid = f"add {tap} in their well, next to this row or to another in it"
            if breaks:
                valid += ", with no passive row between them, which ends a well"
        else:
            wrong = (
                f"no {tap} row reaches these NMOS transistors' bulk without crossing "
                "a well"
            )
            valid = f"add {tap} with no row in a well between it and this row"
        problems.append(Problem(f"rows[{k}]", wrong, valid))
    return problems


# --- Messages ---------------------------------------------------------------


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
    """A choice as a declaration writes it, "up", or the value as Python prints
    it if it isn't a string."""
    if isinstance(value, str) and '"' not in value and "\\" not in value:
        return f'"{value}"'
    return repr(value)


def _polarity(mosfet: circuit_pb2.Mosfet) -> str:
    return _polarity_name(mosfet.polarity)


def _polarity_name(polarity: int) -> str:
    return "NMOS" if polarity == circuit_pb2.NMOS else "PMOS"
