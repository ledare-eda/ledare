"""Planning the rows: the transistor rows' finger groups, which way they
are turned, and the tap rows' kinds (`plan`).

Rows are bottom up: row 0 is the last row declared, as it is a picture's
last line. A transistor row (`MosRow`) holds its groups left to right,
each some fingers of one device (`mos.Group`), turned to share diffusion
with its neighbours; a mirrored row holds its left half's groups, and its
right half's as the left half's images, in the same order and turned the
same way, which `building` draws and mirrors. A row's kind is "nmos" or
"pmos", and a tap row's "ptap" (substrate taps, the bulk of NMOS rows) or
"ntap" (well taps, the bulk of PMOS rows), as `mos.Row.kind`; PMOS rows
and well taps are in an n-well (`in_well`), and a run of neighbouring
rows in one shares it.

A transistor row's `up` is which way its declaration turns it
(`Transistors.sd`): sources and drains up (True) or down; and up where the
turning is open, as the tests' rows leave it. Its `dummies` are its
declaration's (`Transistors.dummies`): dummy fingers at each of its outer
ends (`ends`), which the row draws (`mos.mos_row`), their gates on the
row's bulk. Its `marks` are its declaration's between its groups (a
mirrored row's left half's, which its right half's mirror): a sharing
mark makes its neighbours share their diffusion, whatever their widths,
so the groups are turned to put one net between them, or the row is
refused; a break mark keeps them apart (`mos.shares`).

Of the ways of turning a row that share as often, `_flips` takes the one
with the most groups unflipped; but where a matched group asks for the
same current direction (`plan`'s `current`), and its members' fingers
have their sources on the left in different fractions as the rows are
turned so, the rows that hold its members are turned another of those
ways that shares as often as drawn, the whole row (`shared`), where one
makes the fractions nearer (`_parallel`): the same current direction as
a placement choice, GF180MCU's MP.7.

Errors about a row start with its source: the line of code that declared
it, or, in the tests, a picture's "line 4". After `plan`, every name in the
rows is a core MOSFET of the schematic, each device's fingers are split evenly
between its places, mirrored places have as many fingers, each tap row
is the bulk of transistors of one polarity, and each well tap row has a
PMOS row in its well.
"""

from __future__ import annotations

import itertools
import math
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows.declarations import (
    RowsError,
    Source,
    Taps,
    Transistors,
    located,
    tap_item,
)


@dataclass
class MosRow:
    # Where the row was declared, for errors: "ota_layout.py:27", or a
    # test's picture's "line 4".
    source: Source
    # The groups of the row, or of its left half if it is symmetric.
    groups: list[mos.Group]
    symmetric: bool
    # For a symmetric row, the groups of its right half before mirroring:
    # the left half's images, turned the same way.
    images: list[mos.Group] = field(default_factory=list)
    # Sources and drains up (True) or down.
    up: bool = True
    # Dummy fingers at each outer end (see `mos.mos_row`).
    dummies: int = 0
    # A tap butted against each outer end, whose region is on the bulk
    # (see `mos.mos_row`).
    butted: bool = False
    # The marks between the groups (`mos.MARKS`), one fewer than the
    # groups, or none, which is no mark anywhere; a mirrored row's right
    # half's are the same, between its images.
    marks: tuple[str, ...] = ()

    @property
    def bulk(self) -> str:
        """The bulk net of the row's transistors."""
        return self.groups[0].mosfet.b

    def ends(self) -> list[str]:
        """The nets of the regions at the row's outer ends, where its
        dummies stand: its left and right ends', or each half's end away
        from the axis if it is mirrored."""
        if self.symmetric:
            return [self.groups[0].regions[0], self.images[0].regions[0]]
        return [self.groups[0].regions[0], self.groups[-1].regions[-1]]


@dataclass
class TapRow:
    source: Source
    net: str
    kind: str  # "ptap" or "ntap"
    # The guard ring of which the row is a tap, and the ring that that ring
    # surrounds, if any (`Taps.ring`, `Taps.around`).
    ring: str = ""
    around: str = ""


# A row as planned; `mos.Row` is a row as drawn.
Row = MosRow | TapRow


# A way of turning the groups so far: ((shares, ends on the bulk, groups
# unflipped), each group's option).
_State = tuple[tuple[int, int, int], list[int]]


class _Unshared(Exception):
    """The groups before `index`, and that one, which a sharing mark joins,
    can't be turned to put one net between them: `facing` are the nets
    that the marks before let the group before it end on, beside it."""

    def __init__(self, index: int, facing: Sequence[str]) -> None:
        super().__init__(index, facing)
        self.index = index
        self.facing = tuple(facing)


def _flips(
    groups: list[mos.Group],
    axis_net: str | None,
    bulk: str | None = None,
    own: Collection[str] = (),
    marks: Sequence[str] = (),
    ends_first: bool = False,
) -> list[mos.Group]:
    """`groups`, each turned to share diffusion with its neighbours as
    often as possible, as the marks between them say (`mos.shares`): those
    with a sharing mark between them always, turned to put one net there,
    which raises `_Unshared` where no way of turning them does; those with
    a break mark never. If `axis_net` is given, the groups are the left half
    of a mirrored row, and the last group's right end prefers it (to share
    diffusion across the axis).

    With `bulk`, the row has dummies at its outer ends (the left end, and
    the right end unless the row is mirrored), which share the end
    regions' nets: of the ways that share as often, counting the axis as
    shared wherever the net there is its own image (`own`), and so the
    same as its image's, the row then ends on its bulk at as many of those
    ends as it can, so that its dummies' terminals are all on the bulk.
    Without dummies, the axis counts as shared only where the net is
    `axis_net`, as it always has: so a source and a drain that are both
    their own images tie only with dummies, where the bulk at the row's
    end decides between them. With `ends_first`, as a butted row's taps
    need its outer ends on the bulk, the most of those ends on it come
    first, then the most shares."""
    options = [[g, g.flip()] for g in groups]

    def rank(state: tuple[tuple[int, int, int], list[int]]) -> tuple[int, int, int]:
        shares, ends, unflipped = state[0]
        return (ends, shares, unflipped) if ends_first else (shares, ends, unflipped)

    between = list(marks) or [""] * (len(groups) - 1)

    def on_bulk(group: mos.Group, region: int) -> int:
        return int(bulk is not None and group.regions[region] == bulk)

    # best[i][k]: ((shares, ends, unflipped), choices) for groups[:i+1]
    # with option k last, or None where the sharing marks before it leave
    # no way: the most shares, however many groups that flips; of those,
    # the most outer ends on the bulk so far (the left one); and of those,
    # the most groups unflipped.
    best: list[list[_State | None]] = [
        [((0, on_bulk(options[0][k], 0), 1 - k), [k]) for k in (0, 1)]
    ]
    for i in range(1, len(groups)):
        row: list[_State | None] = []
        for k in (0, 1):
            candidates: list[_State] = []
            for j in (0, 1):
                state = best[i - 1][j]
                previous, current = options[i - 1][j], options[i][k]
                if state is None or (
                    between[i - 1] == mos.SHARE
                    and previous.regions[-1] != current.regions[0]
                ):
                    continue
                (shares, ends, unflipped), choices = state
                if mos.shares(previous, current, between[i - 1]):
                    shares += 1
                candidates.append(((shares, ends, unflipped + 1 - k), choices + [k]))
            row.append(max(candidates, key=rank) if candidates else None)
        if row == [None, None]:
            facing = sorted(
                {options[i - 1][j].regions[-1] for j in (0, 1) if best[i - 1][j]}
            )
            raise _Unshared(i, facing)
        best.append(row)
    final: list[tuple[tuple[int, int, int], list[int]]] = []
    for k in (0, 1):
        state = best[-1][k]
        if state is None:
            continue
        (shares, ends, unflipped), choices = state
        last = options[-1][k].regions[-1]
        if bulk is None:
            preferred = int(axis_net is not None and last == axis_net)
            final.append(((shares + preferred, 0, unflipped), choices))
            continue
        shared = int(axis_net is not None and last in own)
        right = on_bulk(options[-1][k], -1) if axis_net is None else 0
        final.append(((shares + shared, ends + right, unflipped), choices))
    _, choices = max(final, key=rank)
    return [options[i][k] for i, k in enumerate(choices)]


# The most groups in a row, or in a mirrored row's left half, of which
# `_turnings` tries every way of turning (2 ** 12 = 4096 ways), and the
# most ways of turning the rows together that `_parallel` tries: a row of
# more keeps `_flips`'s, as do rows of more together.
_MOST_GROUPS = 12
_MOST_WAYS = 4096

# By device, of its fingers that conduct: (those with their source on the
# left, all), as `directions` counts them.
Counts = dict[str, tuple[int, int]]


def _score(
    turned: Sequence[mos.Group],
    axis_net: str | None,
    bulk: str | None,
    own: Collection[str],
    marks: Sequence[str],
) -> tuple[int, int] | None:
    """How `_flips` rates the groups turned as `turned`, but for the groups
    that it leaves unflipped: (shares, ends on the bulk), with the axis
    counted as `_flips` counts it; None where a sharing mark's neighbours
    don't face one net."""
    between = list(marks) or [""] * (len(turned) - 1)
    shares = 0
    for a, b, mark in zip(turned[:-1], turned[1:], between, strict=True):
        if mark == mos.SHARE and a.regions[-1] != b.regions[0]:
            return None
        shares += mos.shares(a, b, mark)
    last = turned[-1].regions[-1]
    if bulk is None:
        return shares + int(axis_net is not None and last == axis_net), 0
    ends = int(turned[0].regions[0] == bulk)
    if axis_net is None:
        ends += int(last == bulk)
    return shares + int(axis_net is not None and last in own), ends


def _turnings(
    groups: list[mos.Group],
    axis_net: str | None,
    bulk: str | None,
    own: Collection[str],
    marks: Sequence[str],
    ends_first: bool = False,
) -> list[list[mos.Group]]:
    """Every way of turning `groups`, as `_flips` takes them, that it rates
    as high as the way that it chooses but for the groups unflipped, with
    `ends_first` as it takes it; none for a row of more than
    `_MOST_GROUPS` groups."""
    if len(groups) > _MOST_GROUPS:
        return []
    rated: list[tuple[tuple[int, int], list[mos.Group]]] = []
    for flips in itertools.product((False, True), repeat=len(groups)):
        turned = [g.flip() if f else g for g, f in zip(groups, flips, strict=True)]
        score = _score(turned, axis_net, bulk, own, marks)
        if score is not None:
            rated.append((score, turned))
    best = max(
        (score[::-1] if ends_first else score for score, _ in rated), default=None
    )
    return [
        turned
        for score, turned in rated
        if (score[::-1] if ends_first else score) == best
    ]


def _images(
    row: Transistors,
    groups: list[mos.Group],
    devices: Mapping[str, circuit_pb2.Mosfet],
    fingers: Mapping[str, int],
    device_image: Mapping[str, str],
    matched: Collection[str],
) -> list[mos.Group]:
    """The groups of `row`'s right half, before mirroring, if it is
    mirrored: the images of `groups`, its left half's, turned the same
    way; none if it isn't."""
    if row.right is None:
        return []
    marks = tuple(row.marks)
    images: list[mos.Group] = []
    for g in groups:
        image = device_image[g.device]
        if fingers[image] != g.fingers:
            raise RowsError(
                located(
                    row.source,
                    f"{g.device} and {image} are mirror images but have "
                    f"{g.fingers} and {fingers[image]} fingers per place",
                )
            )
        images.append(
            mos.Group(
                image,
                devices[image],
                g.fingers,
                g.flipped,
                matched=image in matched,
            )
        )
    for k, mark in enumerate(marks):
        left, right = images[k], images[k + 1]
        if mark == mos.SHARE and left.regions[-1] != right.regions[0]:
            a, b = groups[k].device, groups[k + 1].device
            raise RowsError(
                located(
                    row.source,
                    f"{right.device} {mos.SHARE} {left.device}, the image "
                    f"of {a} {mos.SHARE} {b}: turned as {a} and {b} are, "
                    f"{right.device}'s end beside {left.device} is on "
                    f"{right.regions[0]}, and {left.device}'s beside "
                    f"{right.device} on {left.regions[-1]}, so they can't "
                    f"share diffusion there: {right.device}'s source and "
                    f"drain are the other way round from {b}'s, or "
                    f"{left.device}'s from {a}'s",
                )
            )
    return images


def shared(
    groups: Sequence[mos.Group], images: Sequence[mos.Group], marks: Sequence[str]
) -> int:
    """How often a row of `groups`, the left half of a mirrored row whose
    right half is `images` mirrored if there are any, shares diffusion as
    drawn: between neighbouring groups (`mos.shares`) in each half, a
    right half's between its images by the same marks, and at the axis,
    where both halves end on one net at one width (`building.build_mos`)."""
    between = list(marks) or [""] * (len(groups) - 1)
    count = 0
    for half in (groups, images) if images else (groups,):
        count += sum(
            mos.shares(a, b, mark)
            for a, b, mark in zip(half[:-1], half[1:], between, strict=True)
        )
    if images:
        last, image = groups[-1], images[-1]
        count += last.regions[-1] == image.regions[-1] and last.width == image.width
    return count


def directions(row: MosRow) -> Counts:
    """By device, the fingers of `row` that conduct, their source and drain
    on two nets, as drawn: (those with their source on the left, all). A
    group's fingers alternate, its first with its source on the left
    unless it is flipped; a mirrored row's right half is drawn as its
    images mirrored, which turns each of their fingers the other way. A
    row turned over (`MosRow.up`) keeps its left and right."""
    out: Counts = {}
    for groups, mirrored in ((row.groups, False), (row.images, True)):
        for g in groups:
            if g.mosfet.s == g.mosfet.d:
                continue
            left = g.fingers // 2 if g.flipped else (g.fingers + 1) // 2
            if mirrored:
                left = g.fingers - left
            before, total = out.get(g.device, (0, 0))
            out[g.device] = (before + left, total + g.fingers)
    return out


def _apart(
    counts: Counts, current: Sequence[Collection[str]], scale: int
) -> tuple[int, int]:
    """How far apart the groups of `current` are in the fractions of their
    members' fingers, by `counts` (`directions`), that have their source on
    the left, as the matching test's current direction measures them: how
    many groups' fractions differ, and the differences, the highest less
    the lowest, added up, times `scale` (`_scale`), a whole number ordered
    as the fractions' sum is. A member with no fingers counted is left
    out."""
    differ, spread = 0, 0
    for members in current:
        scaled: list[int] = []
        for m in members:
            left, total = counts.get(m, (0, 0))
            if total:
                assert scale % total == 0, f"{m}'s {total} fingers don't divide {scale}"
                scaled.append(left * (scale // total))
        if scaled and max(scaled) != min(scaled):
            differ += 1
            spread += max(scaled) - min(scaled)
    return differ, spread


def _scale(counts: Counts, current: Sequence[Collection[str]]) -> int:
    """The least common multiple of the counts of fingers of `current`'s
    members, by `counts`, by which `_apart` scales their fractions to whole
    numbers. A way of turning a row turns its fingers and moves none, so
    one scale serves every way that `_parallel` tries."""
    return math.lcm(
        *(counts[m][1] for members in current for m in members if m in counts)
    )


def _added(*counts: Counts) -> Counts:
    """`counts` added up, device by device."""
    out: Counts = {}
    for each in counts:
        for device, (left, total) in each.items():
            before, all_ = out.get(device, (0, 0))
            out[device] = (before + left, all_ + total)
    return out


def _parallel(
    planned: list[Row],
    ways: Mapping[int, list[tuple[list[mos.Group], list[mos.Group]]]],
    current: Sequence[Collection[str]],
) -> None:
    """Turn the rows of `planned` that hold members of the groups of
    `current` another of their `ways`, each a way of turning its groups
    that shares as often, the first `_flips`'s, where the groups' fractions
    of fingers with their source on the left differ as `_flips` turned
    them: the ways together that make the fewest groups' fractions differ,
    and by the least; of those, the fewest rows turned otherwise than
    `_flips` turned them, and then the most groups unflipped. Rows whose
    ways together are more than `_MOST_WAYS` keep `_flips`'s."""
    counts = [directions(row) if isinstance(row, MosRow) else {} for row in planned]
    scale = _scale(_added(*counts), current)
    if not _apart(_added(*counts), current, scale)[0]:
        return
    # Each row's ways, one for each count of its devices' fingers that
    # they give (`directions`): `_flips`'s where it gives that count, else
    # the one with the most groups unflipped; each with what it costs, its
    # index in the row's ways and the count.
    options: dict[int, list[tuple[tuple[int, int], int, Counts]]] = {}
    for i, turnings in ways.items():
        row = planned[i]
        assert isinstance(row, MosRow)
        by_counts: dict[object, tuple[tuple[int, int], int, Counts]] = {}
        for k, (groups, images) in enumerate(turnings):
            found = directions(replace(row, groups=groups, images=images))
            cost = (int(k != 0), -sum(not g.flipped for g in groups))
            key = tuple(sorted(found.items()))
            if key not in by_counts or cost < by_counts[key][0]:
                by_counts[key] = (cost, k, found)
        options[i] = list(by_counts.values())
    if not options or math.prod(len(o) for o in options.values()) > _MOST_WAYS:
        return
    fixed = _added(*(c for i, c in enumerate(counts) if i not in options))
    best: tuple[tuple[int, int, int, int], dict[int, int]] | None = None
    for chosen in itertools.product(*options.values()):
        apart = _apart(
            _added(fixed, *(found for _, _, found in chosen)), current, scale
        )
        rank = (
            *apart,
            sum(cost[0] for cost, _, _ in chosen),
            sum(cost[1] for cost, _, _ in chosen),
        )
        if best is None or rank < best[0]:
            best = rank, {i: k for i, (_, k, _) in zip(options, chosen, strict=True)}
    assert best is not None
    for i, k in best[1].items():
        groups, images = ways[i][k]
        row = planned[i]
        assert isinstance(row, MosRow)
        planned[i] = replace(row, groups=groups, images=images)


def plan(
    rows: Sequence[Taps | Transistors],
    devices: Mapping[str, circuit_pb2.Mosfet],
    net_image: Mapping[str, str],
    device_image: Mapping[str, str],
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
) -> list[Row]:
    """The planned rows of `rows` (from the top down), bottom up, with
    their groups, turned as their declarations say, those of the devices
    in `matched`, the schematic's matched transistors, matched
    (`mos.Group.matched`). `current` are the matched groups, by their
    members, that ask for the same current direction, whose rows are
    turned for it where turning them can (`_parallel`)."""
    counts: dict[str, int] = defaultdict(int)
    for row in rows:
        if isinstance(row, Transistors):
            for name in row.left + (row.right or ()):
                counts[name] += 1
    for name in counts:
        if name not in devices:
            raise RowsError(f"{name} is not a MOSFET of the schematic")
    fingers: dict[str, int] = {}
    for name, count in counts.items():
        m = devices[name]
        total = m.fingers * m.multiplier
        if total % count:
            raise RowsError(
                f"{name} has {total} fingers, which can't be split evenly between "
                f"its {count} places in the rows"
            )
        fingers[name] = total // count
        if m.device_class != "core":
            raise RowsError(
                f"{name} is a {m.device_class} device; rows only draw core devices"
            )
    planned: list[Row] = []
    # By a transistor row's index in `planned`, the ways of turning its
    # groups that `_parallel` chooses between, each with its images, the
    # one that `_flips` chose first.
    ways: dict[int, list[tuple[list[mos.Group], list[mos.Group]]]] = {}
    for row in reversed(rows):
        if isinstance(row, Taps):
            planned.append(
                TapRow(row.source, row.net, kind="", ring=row.ring, around=row.around)
            )
            continue
        dummies: object = row.dummies
        if not isinstance(dummies, int) or isinstance(dummies, bool) or dummies < 0:
            raise RowsError(
                located(
                    row.source,
                    f"dummies is {dummies!r}; a row's dummies are a whole number "
                    "from 0, the dummy fingers at each of its ends",
                )
            )
        groups = [
            mos.Group(n, devices[n], fingers[n], matched=n in matched) for n in row.left
        ]
        symmetric = row.right is not None
        axis_net = None
        if symmetric:
            # The last group's right end can share diffusion across the
            # axis if its net is its own image.
            last = groups[-1].mosfet
            for net in (last.s, last.d):
                if net_image.get(net) == net:
                    axis_net = net
                    break
        marks = tuple(row.marks)
        if marks and (
            len(marks) != len(groups) - 1 or any(m not in mos.MARKS for m in marks)
        ):
            raise RowsError(
                located(
                    row.source,
                    f"its marks are {marks}; a row has one between each two "
                    f"neighbouring devices of its left half, each one of "
                    f"{mos.MARKS}, or none",
                )
            )
        own = {net for net, other in net_image.items() if net == other}
        bulk = groups[0].mosfet.b if row.dummies or row.butted else None
        unturned = groups
        try:
            groups = _flips(groups, axis_net, bulk, own, marks, ends_first=row.butted)
        except _Unshared as unshared:
            raise RowsError(
                located(row.source, _unshared(groups, marks, unshared))
            ) from None
        images = _images(row, groups, devices, fingers, device_image, matched)
        up = row.sd != "down"
        if any(g.device in m for m in current for g in groups + images):
            # The other ways of turning the row that `_flips` rates as
            # high, which `_parallel` may take for a group that asks for
            # the same current direction: those whose right half's marks
            # hold, and which share as often as drawn, the whole row's,
            # its right half's and the axis too, which `_flips` doesn't
            # count alike: the right half is its images', and a net that
            # isn't its own image can meet its image's at the axis.
            ways[len(planned)] = [(groups, images)]
            for turned in _turnings(
                unturned, axis_net, bulk, own, marks, ends_first=row.butted
            ):
                if turned == groups:
                    continue
                try:
                    mirrored = _images(
                        row, turned, devices, fingers, device_image, matched
                    )
                except RowsError:
                    continue
                if shared(turned, mirrored, marks) >= shared(groups, images, marks):
                    ways[len(planned)].append((turned, mirrored))
        planned.append(
            MosRow(
                row.source,
                groups,
                symmetric,
                images,
                up=up,
                dummies=row.dummies,
                marks=marks,
                butted=row.butted,
            )
        )
    _parallel(planned, ways, current)
    # Tap kinds from the bulk nets of the transistor rows; a ring's around a
    # ring, after, the other of that ring's.
    for row in planned:
        if isinstance(row, TapRow) and not row.around:
            kinds = {
                "ptap" if g.mosfet.polarity == circuit_pb2.NMOS else "ntap"
                for other in planned
                if isinstance(other, MosRow)
                for g in other.groups
                if g.mosfet.b == row.net
            }
            if len(kinds) != 1:
                raise RowsError(
                    located(
                        row.source,
                        f"{tap_item(row.net)} must be the bulk of NMOS or of PMOS "
                        "transistors in the rows",
                    )
                )
            row.kind = kinds.pop()
    for row in planned:
        if isinstance(row, TapRow) and row.around:
            inner = next(
                r for r in planned if isinstance(r, TapRow) and r.ring == row.around
            )
            row.kind = "ntap" if inner.kind == "ptap" else "ptap"
    # A well's taps are for the PMOS rows in it; a second ring's are the
    # ring's own.
    kinds = [row.kind if isinstance(row, TapRow) else _kind(row) for row in planned]
    for i, row in enumerate(planned):
        if isinstance(row, TapRow) and row.kind == "ntap" and not row.around:
            j, k = i, i
            while j > 0 and in_well(kinds[j - 1]):
                j -= 1
            while k < len(planned) - 1 and in_well(kinds[k + 1]):
                k += 1
            if "pmos" not in kinds[j : k + 1]:
                raise RowsError(
                    located(
                        row.source,
                        f"{tap_item(row.net)} is a well's tap, but no PMOS row is in "
                        "its well: put it next to one",
                    )
                )
    return planned


def _unshared(
    groups: Sequence[mos.Group], marks: Sequence[str], unshared: _Unshared
) -> str:
    """Why the sharing mark before `groups[unshared.index]` can't be met:
    the two groups' nets, or, where they alone could be turned to meet it,
    the marks before it, which pin the turning of the group before it."""
    a, b = groups[unshared.index - 1], groups[unshared.index]
    head = (
        f"{a.device} {mos.SHARE} {b.device}: no way of turning the row's devices "
        f"puts one net between {a.device} and {b.device}, so they can't share "
        "diffusion there: "
    )
    alone = {x.regions[-1] for x in (a, a.flip())} & {
        y.regions[0] for y in (b, b.flip())
    }
    if not alone:
        return f"{head}{a.device}'s ends are on {_ends(a)}, {b.device}'s on {_ends(b)}"
    first = unshared.index - 1
    while first > 0 and marks[first - 1] == mos.SHARE:
        first -= 1
    chain = f" {mos.SHARE} ".join(g.device for g in groups[first : unshared.index])
    return (
        f"{head}{chain} puts {a.device}'s end beside {b.device} on "
        f"{' or '.join(unshared.facing)}, and {b.device}'s ends are on {_ends(b)}"
    )


def _ends(group: mos.Group) -> str:
    """The nets that `group`'s ends can be on, either way it is turned:
    "a and b" for an odd number of fingers, "a or b" for an even one."""
    first, second = group.regions[0], group.regions[-1]
    if first == second:
        other = group.flip().regions[0]
        return first if other == first else f"{first} or {other}"
    return f"{first} and {second}"


def in_well(kind: str) -> bool:
    return kind in ("pmos", "ntap")


def _kind(row: MosRow) -> str:
    return "nmos" if row.groups[0].mosfet.polarity == circuit_pb2.NMOS else "pmos"
