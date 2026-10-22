"""The rows engine's generator (`complete`): the plan that completes a
partial plan, made by the engine's heuristics, which the library
(`drawing.draw`) draws.

A partial plan is a plan's rows, from the top down, as a block's items
state them (`plan.rows_of`): each row's devices or tap, and each row's
turning, stated or open (`Transistors.sd` None); and among the rows, the
places where pairs of nets cross the axis (`CrossingPlace`), each in the
channel where it stands, after k of the rows: channel k, from the top.
Everything else is open. The generator keeps what the rows state and
decides the rest; the places leave the rows, as the plan's `Crossing`s in
their channels. A picture, which the tests draw, is a partial plan whose
turnings are all open: `generate` reads it (`picture.parse`), makes each
line a row (`picture_rows`) with the line as its source ("line 4"), and
completes those rows.

The generator runs the library's steps on the rows, so it raises their
errors itself, in the order and with the text that a picture's have
always had, before there is a plan to draw (`draft`); and it decides from
the geometry that the library will draw, so that the library, drawing the
plan, draws what the engine drew before it was split:

* Which way each row is turned: a row whose turning is stated, as stated;
  the others, of the ways to turn them (`orientations`), those that join
  nets in the fewest places first, the first of up to 256 (`first_way`)
  whose channels' straps can all be ordered, and in which there is room
  for every column. Stating a turning only narrows the search: the ways
  are those of every turning open, in their order, less those that turn
  a stated row otherwise.
* The twins: lost nets (see `mirroring`) that the mirrored rows map only
  to each other, or to themselves, as they do a current-mirror load's
  diode node and output (`twin_nets`). Lost nets that map to more than one
  other have no twin.
* The crossings: each pair of split nets that are each other's image, on
  four tracks, with one pin each, the first name rising (so the left
  column of the net whose name comes first is its pin, and the right one
  of its image), unless a place states otherwise. A pair that a place
  names crosses in the place's channel; the higher of two places in one
  channel crosses above the other. The others cross in channel 0, above
  the top row, in the order of their names, below any that a place puts
  there.
* The ports' pins: each port's over the cell's height ("full"), so that a
  parent may join it anywhere, whether the schematic declares the top
  edge, the bottom or none (it refuses the left and right).
* The columns' placing order: sensitive nets first, unclassified nets next,
  aggressors last. A mirror pair or twins are one unit; sensitivity of either
  takes precedence over aggression. Within each class, mirror images and twins
  first, then by how far a column spans (a port's every row, so that a side of a net that
  crosses its image is placed among the ports' columns, whether its column
  is its pin or not), then by segment; one of each pair is listed, the one
  that comes first, which places the other too.
* Each channel's track order (`order_tracks`), in bands, below.

The tracks of lost nets that can't be mirror images of others' (see
`routing`) have tiers (`_tiers`), which keep them to one side of those of
nets with images, as the straps let them. Their straps may end at
different heights where their mirror images' don't, so where their straps
in a channel (both twins' together, for overlapping twins) all come from
one row, overlapping twins' tracks are of tier 0, next to that row if it
is the row below, or 2 if it is the row above, so that the step between
their straps' ends is clear of the others; and a lost net's without a twin
of the tier beyond the others, away from that row, so that its straps
pass the others' tracks, and run beside the others' straps from that row,
alike on both sides of the axis. The others are of tier 1. The straps
come first (`channels.must_be_below`): each index takes, of the tracks
whose straps let them go on it, those of the lowest rank, from the left as
they fit; a track's rank is the lowest tier of it and of the tracks that
the straps put above it, directly or through others, and then its own
tier. So the tracks on one index are of one tier, a track is below one of
a lower tier only where the straps put it below a track of that tier or
lower, and tracks of different tiers never share an index. The order is
those tracks by index, then from the left, cut into bands where the rank
changes from one index to the next, which the library packs onto the same
indices (`channels.pack_tracks`).

If no order of a channel's straps works, the error names the channel by
the plan's numbering, from the top, and the tracks whose straps cross
each other's (`validating.check_straps`); the search's error is the first way's, with how many ways it tried.
"""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows import accessing, mirroring, planning, validating
from ic.ledare.layout.rows.building import facing, upright
from ic.ledare.layout.rows.channels import Unit, must_be_below, overlap, units
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.picture import Line, parse
from ic.ledare.layout.rows.plan import (
    Access,
    CellRow,
    Channel,
    Crossing,
    CrossingPlace,
    Edge,
    Group,
    PartialRow,
    Plan,
    PlanError,
    Port,
    Reach,
    Row,
    RowsError,
    Seg,
    Shield,
    Spacing,
    Stack,
    Taps,
    Transistors,
    Twins,
    cell_of,
    grouped,
    located,
)
from ic.ledare.layout.rows.planning import MosRow, TapRow, lost_nets, sides
from ic.ledare.layout.rows.routing import (
    Segments,
    centred_segments,
    channel_extents,
    column_extent,
    crossed,
    keep_outs,
    overlapping,
    pins,
    place_columns,
    segments,
    shield_columns,
    wanted_columns,
)
from ic.ledare.layout.tech import Tech, TechError

# Ways of turning the rows that `first_way` tries, cheapest first, before it
# gives up: enough for any rows with up to 8 rows of transistors whose
# turning is open.
_TRIES = 256


def complete(
    tech: Tech,
    plan: Plan[Stack],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
    edges: Mapping[str, Edge] | None = None,
    *,
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> Plan[Stack]:
    """Complete an explicitly owned stack, retaining row identities and labels."""
    placement = plan.placement
    refused = validating.sideways(ports, edges or {})
    if refused:
        raise RowsError("; ".join(f"{wrong}; {valid}" for wrong, valid in refused))
    if placement.channels:
        # A completed/authored routing plan is checked, never overwritten.
        validating.checked(
            tech,
            placement,
            devices,
            ports,
            edges=edges,
            places=places,
            accesses=accesses,
        )
        return plan
    if placement.twins or placement.crossings or placement.ports or placement.columns:
        raise RowsError(
            "partial local routing is unsupported; complete rows before editing routing"
        )
    completed = _complete_rows(
        tech,
        placement.rows,
        devices,
        ports,
        places,
        accesses,
        shields=placement.shields,
        spacings=placement.spacings,
        sensitive=sensitive,
        aggressors=aggressors,
    )
    return plan.with_placement(
        replace(
            completed,
            name=placement.name,
            _identity=placement._identity,
            source=placement.source,
        )
    )


def _complete_rows(
    tech: Tech,
    rows: Sequence[PartialRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    global_places: Mapping[str, int] | None = None,
    accesses: Sequence[Access] = (),
    *,
    shields: Sequence[Shield] = (),
    spacings: Sequence[Spacing] = (),
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> Stack:
    """The plan that completes the partial plan `rows` (see the module's
    docstring) with `devices`, the schematic's MOSFETs by name, and
    `ports`, the nets whose columns are pins: the rows as they are, each
    turned as it states or, if its turning is open, the first way of up
    to 256 whose channels' tracks can be ordered; as twins, lost nets that
    the rows map only to each other; the crossings that places state in
    their channels, and the others in channel 0 in name order, the first
    name rising unless a place says otherwise, one pin each unless it
    does, on four tracks; each port's pins over the cell's height; the
    columns in the engine's placing order; and each channel's tracks in
    its order, cut into bands where the ranks change. Its rows' sources are
    those of `rows`, its crossings' those of their places, and its other
    statements have none. The rows' groups stay as they are, without the
    places among their rows. A place whose net crosses nothing, whose pair
    another place names too, or whose `rising` isn't in its pair, is a
    RowsError, after the place's source."""
    plain = _without_places(rows)
    if not cell_of(plain):
        raise RowsError("there are no rows; give them from the top down")
    try:
        drafted = draft(tech, plain, devices, ports, global_places)
        places = _places_of(rows)
        if places:
            # Which nets cross doesn't depend on how the rows are turned
            # (only a terminal on its tap row's net goes to a rail, and no
            # tap row's net crosses), so a place that names no pair is an
            # error before any way is tried.
            ups = drafted.ways[0]
            _crossings(_segmented(drafted, ups).twisted, drafted.image, places)
        return first_way(
            tech,
            drafted,
            drafted.ways,
            ports,
            places,
            accesses=accesses,
            devices=devices,
            shields=shields,
            spacings=spacings,
            sensitive=sensitive,
            aggressors=aggressors,
        )
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


# A crossing's place, and its channel (from the top) and position among a
# partial plan's rows (its index among them).
_Placed = tuple[CrossingPlace, int, int]


def _places_of(rows: Sequence[PartialRow]) -> list[_Placed]:
    """The crossings' places among `rows`, in groups or not, each with its
    channel, the number of the cell's rows above it, and its position among
    the statements, from the top."""
    found: list[_Placed] = []
    above = 0
    position = 0

    def visit(items: Sequence[PartialRow]) -> None:
        nonlocal above, position
        for row in items:
            position += 1
            if isinstance(row, CrossingPlace):
                found.append((row, above, position))
            elif isinstance(row, Group):
                visit(row.rows)
            else:
                above += 1

    visit(rows)
    return found


def _without_places(rows: Sequence[PartialRow]) -> tuple[Row, ...]:
    """`rows` without the crossings' places among them, in groups or not."""
    kept: list[Row] = []
    for row in rows:
        if isinstance(row, CrossingPlace):
            continue
        if isinstance(row, Group):
            row = replace(row, rows=_without_places(row.rows))
        kept.append(row)
    return tuple(kept)


def generate(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> Stack:
    """The plan that completes `picture`'s rows, every turning open (see
    `complete`), as the tests draw pictures; its rows' sources are the
    picture's lines."""
    return _complete_rows(tech, picture_rows(parse(picture)), devices, ports)


def picture_rows(lines: Sequence[Line]) -> tuple[CellRow, ...]:
    """The rows of a picture's `lines`, from the top down, as a partial
    plan's, each with its line as its source ("line 4"), and with its
    turning open, as a picture states none."""
    rows: list[CellRow] = []
    for line in lines:
        source = f"line {line.number}"
        if line.tap:
            rows.append(Taps(line.tap, source=source))
        else:
            rows.append(Transistors(line.left, line.right, sd=None, source=source))
    return tuple(rows)


@dataclass(frozen=True)
class Draft:
    """A partial plan's rows before the generator turns them: what its
    search over the ways of turning them needs."""

    # The partial plan's rows, from the top down, their turnings stated or
    # open, with their groups, and the cell's rows that they are.
    tree: tuple[Row, ...]
    rows: tuple[CellRow, ...]
    # The rows planned (bottom up) and drawn in their own coordinates.
    planned: tuple[planning.Row, ...]
    upright: tuple[mos.Row, ...]
    image: dict[str, str]
    lost: frozenset[str]
    # Each twin's twin, both ways.
    twins: dict[str, str]
    # The ways to turn the transistor rows, bottom up, cheapest first, each
    # turning the rows whose turnings are stated as stated.
    ways: tuple[tuple[bool, ...], ...]
    routing: Dimensions


def draft(
    tech: Tech,
    rows: Sequence[Row],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
    places: Mapping[str, int] | None = None,
) -> Draft:
    """The partial plan `rows`, without places, the cell's rows planned and
    drawn upright, with the nets' images, the lost nets and their twins, and
    the ways to turn the rows. Raises the rows' errors, in the order the
    engine has always raised a picture's."""
    cells = cell_of(rows)
    device_image, image = mirroring.mirror_map(cells, devices)
    planned = planning.plan(cells, devices, image, device_image, places)
    ways = orientations(planned, stated(cells))
    routing = dimensions(tech)
    drawn = upright(tech, planned)
    # Taps first: a port that is a bulk net without its tap row isn't in
    # the rows either, and the tap is what is missing.
    validating.check_taps(planned, drawn)
    validating.check_ports(planned, ports)
    # Nets of mirrored rows whose terminals mirror to more than one net have
    # no image. Two of them that mirror only to each other are twins, whose
    # columns and tracks are placed as mirror images are, but for tracks
    # that would overlap, which are each their own mirror image; the
    # others' columns go where their terminals are, and their tracks are
    # their own mirror images. Other nets of a symmetric layout are their
    # own images.
    lost = lost_nets(planned, image)
    return Draft(
        tree=tuple(rows),
        rows=cells,
        planned=tuple(planned),
        upright=tuple(drawn),
        image=image,
        lost=frozenset(lost),
        twins=twin_nets(planned, lost),
        ways=tuple(ways),
        routing=routing,
    )


def first_way(
    tech: Tech,
    drafted: Draft,
    ways: Sequence[tuple[bool, ...]],
    ports: Sequence[str],
    places: Sequence[_Placed] = (),
    *,
    accesses: Sequence[Access] = (),
    devices: Mapping[str, circuit_pb2.Mosfet] | None = None,
    shields: Sequence[Shield] = (),
    spacings: Sequence[Spacing] = (),
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> Stack:
    """The plan of the rows turned the first of `ways`, up to 256, whose
    channels' tracks can be ordered, with the crossings that `places`
    state. The error, if none can, is the first way's, and says which rows
    were turned: all of them, those whose turning is open, or none, as
    every turning is stated."""
    errors: list[RowsError] = []
    for ups in ways[:_TRIES]:
        try:
            return plan_way(
                tech,
                drafted,
                ups,
                ports,
                places=places,
                accesses=accesses,
                devices=devices,
                shields=shields,
                spacings=spacings,
                sensitive=sensitive,
                aggressors=aggressors,
            )
        except RowsError as error:
            errors.append(error)
    turnings = stated(drafted.rows)
    if None not in turnings:
        tried = "with every row turned as stated"
    else:
        rows = (
            "the rows"
            if all(up is None for up in turnings)
            else "the rows whose turning is open"
        )
        tried = (
            f"however {rows} are turned"
            if len(ways) <= _TRIES
            else f"in the {_TRIES} ways of turning {rows} that join nets in the "
            "fewest places"
        )
    advice = "try another order of rows or of the transistors in them"
    if any(up is not None for up in turnings):
        advice = f"leave more turnings open, or {advice}"
    raise RowsError(f"{errors[0]}, {tried}; {advice}")


def plan_way(
    tech: Tech,
    drafted: Draft,
    ups: Sequence[bool],
    ports: Sequence[str],
    *,
    twins: Mapping[str, str] | None = None,
    crossings: Sequence[Crossing] | None = None,
    reaches: Mapping[str, Reach] | None = None,
    places: Sequence[_Placed] = (),
    accesses: Sequence[Access] = (),
    devices: Mapping[str, circuit_pb2.Mosfet] | None = None,
    shields: Sequence[Shield] = (),
    spacings: Sequence[Spacing] = (),
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> Stack:
    """The plan of the rows turned as `ups` says (sources and drains up or
    down, bottom up), with the generator's other choices: its twins,
    crossings (with those that `places` state) and pins over the cell's
    height, unless `twins` (each twin's twin, both ways), `crossings` or
    `reaches` (by port; "full" for one left out) are given, and the
    columns' order and each channel's tracks for them. Raises a RowsError
    if a channel's tracks can't be ordered, or a column has no room. (The
    tests give other twins, crossings and reaches, to draw plans that the
    generator doesn't make.)"""
    routing = drafted.routing
    image, lost = drafted.image, drafted.lost
    twins = drafted.twins if twins is None else dict(twins)
    planned = _turned(drafted.planned, ups)
    built = facing(planned, drafted.upright)
    rails = {i: row.net for i, row in enumerate(planned) if isinstance(row, TapRow)}
    segmented = segments(planned, built, image, rails)
    if crossings is None:
        crossings = _crossings(segmented.twisted, image, places)
    else:
        crossings = tuple(crossings)
    segmented = crossed(segmented, crossings)
    mates = mirroring.mates(segmented.every(), {**image, **twins})
    centred = centred_segments(segmented, mates, lost)
    reached = tuple(
        Port(net, reach=(reaches or {}).get(net, "full"), source=None)
        for net in dict.fromkeys(ports)
    )
    pinned = pins(segmented.places, ports, segmented.twisted, crossings, reached)
    order = _columns(segmented, ports, pinned, mates, twins, sensitive, aggressors)
    partial = Stack(
        rows=_sds(drafted.tree, ups),
        shields=tuple(shields),
        spacings=tuple(spacings),
        ports=reached,
        crossings=crossings,
    )
    problems = validating.shields(partial, segmented, ports, mates, twins)
    problems += validating.spacings(partial, segmented, ports, mates, twins)
    if problems:
        raise PlanError.invalid(partial, problems)
    keep = keep_outs(grouped(drafted.tree), planned, built)
    columns = place_columns(
        tech,
        segmented,
        order,
        ports,
        pinned,
        mates,
        twins,
        centred,
        routing,
        keep,
        crossings,
        shields,
        spacings,
    )
    # Bottom up, as the engine has always ordered them, so that the error
    # is the lowest channel's that can't be ordered.
    intervals = {
        c: channel_extents(tech, c, segmented, columns, mates, lost, twins, routing)
        for c in range(len(planned) + 1)
    }
    accessing.prepare(
        tech,
        accesses,
        drafted.rows,
        devices or {},
        built,
        segmented,
        columns,
        intervals,
        mates,
        routing,
        [s.x for s in shield_columns(shields, mates, columns, routing.column_pitch)],
    )
    channels: list[Channel] = []
    for c in range(len(planned) + 1):
        extents = intervals[c]
        lower, upper = segmented.lower[c], segmented.upper[c]
        tiers = _tiers(extents.own, lower, upper, lost, twins, routing)
        bands = order_tracks(
            len(planned) - c, extents.tracks, lower, upper, mates, routing, tiers
        )
        channels.append(Channel(bands, source=None))
    return Stack(
        rows=_sds(drafted.tree, ups),
        twins=tuple(
            Twins(net, other, source=None)
            for net, other in sorted(twins.items())
            if net < other
        ),
        crossings=crossings,
        ports=reached,
        columns=order,
        # The plan lists channels from the top.
        channels=tuple(reversed(channels)),
        shields=tuple(shields),
        spacings=tuple(spacings),
        source=None,
    )


def _turned(rows: Sequence[planning.Row], ups: Sequence[bool]) -> list[planning.Row]:
    """`rows`, bottom up, with their transistor rows turned as `ups` says."""
    turns = iter(ups)
    return [
        replace(row, up=next(turns)) if isinstance(row, MosRow) else row for row in rows
    ]


def _sds(rows: Sequence[Row], ups: Sequence[bool]) -> tuple[Row, ...]:
    """A plan's `rows`, from the top down, with the cell's transistor rows
    turned as `ups` says, bottom up, in their groups."""
    turns = iter(reversed(ups))

    def turned(items: Sequence[PartialRow]) -> tuple[Row, ...]:
        out: list[Row] = []
        for row in items:
            if isinstance(row, Transistors):
                row = replace(row, sd="up" if next(turns) else "down")
            elif isinstance(row, Group):
                row = replace(row, rows=turned(row.rows))
            elif isinstance(row, CrossingPlace):
                continue
            out.append(row)
        return tuple(out)

    return turned(rows)


def _segmented(drafted: Draft, ups: Sequence[bool]) -> Segments:
    """The segments of the drafted rows turned as `ups` says, before they
    are joined to their crossings."""
    planned = _turned(drafted.planned, ups)
    built = facing(planned, drafted.upright)
    rails = {i: row.net for i, row in enumerate(planned) if isinstance(row, TapRow)}
    return segments(planned, built, drafted.image, rails)


def _crossings(
    twisted: Collection[str],
    image: Mapping[str, str],
    places: Sequence[_Placed] = (),
) -> tuple[Crossing, ...]:
    """The crossings of the `twisted` nets with their images, from the
    lowest up: each pair that one of `places` names in its channel, with
    what the place states, the lower of two places in a channel crossing
    lower; and the others in channel 0, in the order of their names, below
    any place there. Of each pair, the net whose name comes first rises,
    unless its place says otherwise, and each has one pin and four tracks,
    unless its place says otherwise. Raises a RowsError, after a place's
    source, for a place whose net crosses nothing, whose `rising` isn't in
    its pair, or whose pair another place names too."""
    pairs = sorted((net, image[net]) for net in twisted if net < image[net])
    listed: list[tuple[tuple[int, int, int], Crossing]] = []
    named: dict[str, CrossingPlace] = {}
    for place, channel, k in places:
        net = place.net
        if net not in twisted:
            labels = [f"{a}/{b}" for a, b in pairs]
            which = (
                "the nets that cross the axis here are "
                + (
                    labels[0]
                    if len(labels) == 1
                    else f"{', '.join(labels[:-1])} and {labels[-1]}"
                )
                if pairs
                else "no net crosses the axis here"
            )
            raise RowsError(
                located(place.source, f"{place!r}: {net} crosses nothing; {which}")
            )
        a, b = sorted((net, image[net]))
        if a in named:
            raise RowsError(
                located(
                    place.source,
                    f"{place!r}: {a}/{b} crosses where {named[a]!r} stands too; "
                    "place each pair's crossing once",
                )
            )
        named[a] = place
        rising = a if place.rising is None else place.rising
        if rising not in (a, b):
            raise RowsError(
                located(
                    place.source,
                    f"{place!r}: {rising} isn't in {net}'s pair, {a}/{b}; the net "
                    f"that rises is {a} or {b}",
                )
            )
        falling = b if rising == a else a
        crossing = Crossing(
            rising,
            falling,
            style=place.style or "four_tracks",
            pins=place.pins or "one",
            channel=channel,
            source=place.source,
        )
        # The lowest first: a lower channel's, then, in a channel, the
        # lower place's, after the generator's in channel 0.
        listed.append(((-channel, 1, -k), crossing))
    for n, (a, b) in enumerate(pairs):
        if a not in named:
            crossing = Crossing(a, b, style="four_tracks", pins="one", source=None)
            listed.append(((0, 0, n), crossing))
    return tuple(c for _, c in sorted(listed, key=lambda item: item[0]))


def _columns(
    segmented: Segments,
    ports: Collection[str],
    pinned: Mapping[Seg, Reach],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    sensitive: Collection[str] = (),
    aggressors: Collection[str] = (),
) -> tuple[Seg, ...]:
    """Sensitive units first, unclassified next, aggressors last. A unit is
    a segment and its mirror image or twin; either's sensitivity takes
    precedence. Ties retain the ordinary kind, reach and segment order."""
    places, count = segmented.places, segmented.count
    wanted = wanted_columns(places, ports, mates, twins)

    def priority(s: Seg) -> int:
        nets = (s.net, mates.get(s, s).net)
        if any(net in sensitive for net in nets):
            return 0
        return 2 if any(net in aggressors for net in nets) else 1

    def reach(s: Seg) -> int:
        """How far a column spans, for the order in which they are placed:
        a port's every row, so that a side of a net that crosses its image
        is placed among the ports' columns, near its terminals, whether
        its column is its pin or not."""
        if s.net in ports:
            return 2 * count
        low, high = column_extent(s, places, pinned, mates, twins, count)
        return high - low

    order: list[Seg] = []
    placed: set[Seg] = set()
    for s in sorted(
        wanted, key=lambda s: (priority(s), mates.get(s, s) == s, -reach(s), s)
    ):
        if s in placed:
            continue
        order.append(s)
        placed.add(s)
        other = mates.get(s, s)
        if other != s and other in wanted:
            placed.add(other)
    return tuple(order)


def order_tracks(
    channel: int,
    intervals: Mapping[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
    tiers: Mapping[Seg, int],
) -> tuple[tuple[Seg, ...], ...]:
    """The order of a channel's tracks, from their `intervals`, bottom up,
    in bands (see the module's docstring): the straps from the row below
    (`lower`) end below those of other nets from the row above (`upper`)
    where they would meet, mirror images (`mates`) share a track, and each
    index takes, from the left as they fit, those of the tracks whose
    straps let them go on it that are of the lowest rank, by `tiers`
    (segments not in it are of the middle one, 1). Raises a RowsError,
    naming `channels[channel]` from the top, if the straps can't be ordered."""
    listed = units(intervals, mates, routing)
    below = must_be_below(listed, lower, upper, routing)
    validating.check_straps(channel, listed, below)

    def tier(unit: Unit) -> int:
        return max(tiers.get(seg, 1) for seg in unit)

    # Each unit's rank: the lowest tier of it and of the units that must be
    # above it, through any others, and then its own tier. So a unit that a
    # track of a lower tier must be above goes as early as that tier's
    # tracks do, but after those of them that are ready.
    above: dict[Unit, set[Unit]] = defaultdict(set)
    for unit, under in below.items():
        for other in under:
            above[other].add(unit)

    def rank(unit: Unit) -> tuple[int, int]:
        seen, stack = {unit}, [unit]
        while stack:
            for other in above[stack.pop()] - seen:
                seen.add(other)
                stack.append(other)
        return min(tier(u) for u in seen), tier(unit)

    ranks = {unit: rank(unit) for unit in listed}
    assigned: dict[Unit, int] = {}
    # The rank of each index's tracks, which are all of one.
    index_rank: list[tuple[int, int]] = []
    remaining = list(listed)
    while remaining:
        ready = [u for u in remaining if all(p in assigned for p in below.get(u, ()))]
        # Straps that can be ordered leave a unit ready.
        assert ready, f"channels[{channel}]: no track is ready"
        lowest = min(ranks[u] for u in ready)
        ready = [u for u in ready if ranks[u] == lowest]
        # Each index takes the ready units that fit, from the left; the
        # first always does, as a unit's tracks don't overlap each other.
        ready.sort(key=lambda u: min(intervals[seg][0] for seg in u))
        taken: list[tuple[int, int]] = []
        for unit in ready:
            spans = [intervals[seg] for seg in unit]
            if any(overlap(s, t, routing) for s in spans for t in taken):
                continue
            taken.extend(spans)
            assigned[unit] = len(index_rank)
            remaining.remove(unit)
        index_rank.append(lowest)
    # By index, then from the left, cut where the rank changes.
    tracks = sorted(
        (assigned[unit], intervals[seg][0], seg) for unit in listed for seg in unit
    )
    bands: list[list[Seg]] = []
    previous = -1
    for k, _, seg in tracks:
        if previous < 0 or index_rank[k] != index_rank[previous]:
            bands.append([])
        bands[-1].append(seg)
        previous = k
    return tuple(tuple(band) for band in bands)


def _tiers(
    intervals: Mapping[Seg, tuple[int, int]],
    lower: Collection[Seg],
    upper: Collection[Seg],
    lost: Collection[str],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> dict[Seg, int]:
    """The tiers (see the module's docstring) of a channel's tracks that
    aren't mirror images of others', from where their straps come from:
    the row below (`lower`) or the row above (`upper`). A lost net's
    without a twin is of tier 2, above the others, if its straps all come
    from below, so that they pass the others' tracks, and of tier 0, below
    them, if they all come from above; twins' whose tracks overlap (in
    `intervals`, before they are made alike) are of tier 0 if both's
    straps all come from below, and of tier 2 if they all come from above,
    so that their straps end short of the others' tracks."""
    tiers: dict[Seg, int] = {}
    for s in intervals:
        net = s.net
        if net not in lost:
            continue
        if net not in twins:
            group, far = [s], True
        elif overlapping(intervals, net, twins[net], routing.track_space):
            group, far = [s, Seg(twins[net])], False
        else:
            continue
        below = any(t in lower for t in group)
        above = any(t in upper for t in group)
        if below != above:
            tiers[s] = 2 if below == far else 0
    return tiers


def twin_nets(rows: Sequence[planning.Row], lost: Collection[str]) -> dict[str, str]:
    """Each lost net's twin, if it has one: the other of two lost nets that
    the mirrored rows map only to each other, or to themselves, as they do
    a current-mirror load's diode node and output (its drains map each to
    the other, its gates the diode node to itself). Lost nets that map to
    more than one other have no twin."""
    near: dict[str, set[str]] = defaultdict(set)
    for row in rows:
        if not (isinstance(row, MosRow) and row.symmetric):
            continue
        for group, image in zip(row.groups, row.images):
            for terminal in ("d", "g", "s", "b"):
                a = getattr(group.mosfet, terminal)
                b = getattr(image.mosfet, terminal)
                if a != b and a in lost:
                    near[a].add(b)
                    near[b].add(a)
    return {
        net: other
        for net, others in near.items()
        if len(others) == 1
        for other in others
        if near[other] == {net}
    }


def _places(
    rows: Sequence[planning.Row], ups: Sequence[bool]
) -> dict[str, set[tuple[str, int]]]:
    """Where each net must be joined, for rows turned as `ups` says: the
    channels it is in (channel i is below row i), or the rails of its tap
    rows, which it reaches directly from the channels next to them."""
    places: dict[str, set[tuple[str, int]]] = defaultdict(set)
    rails: dict[int, str] = {
        i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)
    }
    mos_rows = [(i, row) for i, row in enumerate(rows) if isinstance(row, MosRow)]
    for (i, row), up in zip(mos_rows, ups):
        sd, gates = sides(row)
        for nets, channel in ((sd, i + 1 if up else i), (gates, i if up else i + 1)):
            for net in nets:
                below, above = channel - 1, channel
                if rails.get(below) == net:
                    places[net].add(("rail", below))
                elif rails.get(above) == net:
                    places[net].add(("rail", above))
                else:
                    places[net].add(("channel", channel))
    for i, net in rails.items():
        places[net].add(("rail", i))
    return places


def stated(rows: Sequence[PartialRow]) -> tuple[bool | None, ...]:
    """The turnings that a partial plan's `rows` (from the top down, in
    groups or not) state for the cell's transistor rows, bottom up: True
    for sources and drains up, False for down, and None where the turning
    is open."""
    return tuple(
        None if row.sd is None else row.sd == "up"
        for row in reversed(cell_of(rows))
        if isinstance(row, Transistors)
    )


def orientations(
    rows: Sequence[planning.Row], turnings: Sequence[bool | None] | None = None
) -> list[tuple[bool, ...]]:
    """The ways to turn the transistor rows (sources and drains up or
    down, bottom up), those that join nets in the fewest places first: each
    row whose turning `turnings` states (bottom up, as `stated` gives them;
    every turning open if None) turned as stated, and every way of turning
    the others. So the ways are those of every turning open, in their
    order, less those that turn a stated row otherwise."""
    count = sum(isinstance(row, MosRow) for row in rows)
    given: list[bool | None] = [None] * count if turnings is None else [*turnings]
    free = given.count(None)
    if free > 12:
        raise RowsError(
            "at most 12 rows of transistors"
            + ("" if free == count else " whose turning is open")
        )
    ways: list[tuple[bool, ...]] = []
    for turns in itertools.product((True, False), repeat=free):
        chosen = iter(turns)
        ways.append(tuple(next(chosen) if up is None else up for up in given))
    return sorted(
        ways, key=lambda ups: sum(len(p) - 1 for p in _places(rows, ups).values())
    )
