# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's specimen of a script's array of subcells: the current DAC at
five bits, each bit drawn apart by a call of `bit(i)`, its pair of
switches above its source and a tap row between them, the calls side by
side in one row of cells (procedural_layouts.md, "Subcells").

The sources' precise group, M0, the bits' sources and the dummy LSB, is
split across the slices and the block's own rows: on gf180mcuD each slice
states the same metal of the source that it draws at "none", and the block
the group whole. The block's own rows hold MD, the dummy LSB's switch,
above M0 and the dummy LSB, a tap row between them. The block joins the
slices' pins in its own channel, between them and its rows: it lands on each
pin from m4, within the slice, rises on m4, over the slices, and
joins each net's risers there by a track on m3, which goes on to its column
beside the array. It passes the slices' controls' and ibias's pins through
at the bottom edge."""

# The bits' letters, as the schematic names each bit's control, its
# complement and its source's drain, a, an and xa for the LSB
# (blocks/current_dac/current_dac.schi.star): d is the dummy LSB's, xd.
LETTERS = ["a", "b", "c", "e", "f", "g", "h", "i"]

# The width of the slices' pin columns that the block lands on from m4: a
# via's pad wide (decisions/routing.md, "A block whose pins a parent lands on
# draws its pin columns a via's pad wide, ..."), 330 nm on sky130A, where
# m3's least is 300; on gf180mcuD m3's least, which a pad fits exactly.
PIN_WIDTH = {"gf180mcuD": 0, "sky130A": 330}[pdk()]

r = rules()

def _two_cuts(below, above):
    """The width of a pin on `below` that holds two cuts up to `above` side by side.

    Two pads a drawn space apart, which holds the cuts' own space, as
    `rules()` gives no cut's space.
    """
    cut = r.cut_between(below, above)
    pad = cut.size_nm + 2 * r.enclosure(below, cut.name).ends
    return 2 * pad + r.drawn_space(below)

# The width of the outputs' pins. Each stands from its switches' collector
# to the slice's top edge, too short for the block's landing to hold two
# cuts along it, so on gf180mcuD, whose redundant cuts' check holds every
# connection to two, it is wide enough for two across.
OUTPUT_WIDTH = _two_cuts("m3", "m4") if pdk() == "gf180mcuD" else PIN_WIDTH

# Whether the slices and the block state the sources' same metal at "none".
# On sky130A the rows draw a matched device's li straps 0.41 um wide, 65 nm
# over the gates beside them, which "none" refuses unless the block declines
# the figure (decisions/rows.md, "A matched device's contacts are enclosed by
# the PDK's figure on every side ..."), and the DAC's parameters can't: there
# neither states it, and each slice's lowering holds its source as a split
# group's member that asks for no unrelated conductors.
STATES_NONE = pdk() == "gf180mcuD"

# The gaps that the centroid guard holds pinned
# (proposals/done/parallel_passives.md, "The centroid guard"): each slice draws one
# source of the sources' precise group and not all of it, so it states every
# gap between its rows, switches to tap and tap to source; and the block states
# its gap from the reference row to the slices, as M0 and the dummy LSB stand
# wholly above it and the bits' sources wholly below. Each is the width that
# the lowering solved where it was free, the same in every slice, so that the
# drawing stays as it was. A change of the devices' sizes or of a PDK's rules
# can need more room than a pin gives, which the lowering then refuses. To
# solve a pin's width again, in a probe: drop the sources' group's centroid
# and second-moment requirements for the run (the schematic's
# `precise_match(..., without = ["common_centroid", "equal_second_moments"])`),
# as the guard refuses the gap free while the group asks for them; leave the
# pin out and draw the layout; read the width that the lowering solved from
# the rows' description in the drawing (`gaps (nm)`), the slice's from a
# slice's drawing; then state it here and restore the requirements.
SLICE_GAPS = {"gf180mcuD": (925, 1110), "sky130A": (200, 65)}[pdk()]
REFERENCE_GAP = {"gf180mcuD": 2260, "sky130A": 2010}[pdk()]

def _foot(name, terminals, side):
    """`terminals`' via up to m3 on `side` of their row.

    Several are collected on an m2 track, landed up to m3 on it; one is
    reached on m3 from its own metal.
    """
    if len(terminals) > 1:
        track = collect(name + "_track", terminals, layer = "m2", side = side)
        return land(name + "_foot", track, top = "m3")
    return access(name + "_reach", terminals[0], layer = "m3", side = side).landing

def _feed(name, terminals, side, direction):
    """`terminals` on an m2 track on `side` of their row, fed to a via up to m3.

    The feed leaves the track's first tap or its last, as `direction` says,
    for the via beyond it, which it gives; one terminal is reached on m2 and
    fed from its landing.
    """
    if len(terminals) > 1:
        track = collect(name + "_track", terminals, layer = "m2", side = side)
        start = track.taps[0] if direction == "left" else track.taps[-1]
    else:
        start = access(name + "_reach", terminals[0], layer = "m2", side = side).landing
    turn = via(name + "_turn", bottom = "m2", top = "m3")
    segment(name + "_feed", start, turn, layer = "m2", direction = direction)
    return turn

def _edge(name, start, side, width = 0):
    """A column on m3 from `start` to the cell's `side` edge."""
    return segment(
        name,
        start,
        boundary(name + "_edge", layer = "m3", side = side),
        layer = "m3",
        direction = "up" if side == "top" else "down",
        min_width = width,
    )

def _rail_on(name, rail, direction):
    """`rail`'s tap row's rail continued on m1, `direction`, to a via up to m3."""
    landing = via(name + "_landing", bottom = "m1", top = "m3")
    segment(
        name + "_on",
        route_point(name + "_end", source = rail + ".rail", continues = True),
        landing,
        layer = "m1",
        direction = direction,
    )
    return landing

def _straps(row, rail, direction):
    """Each ground contact of `row` strapped on m1 to a pin of its own on `rail`."""
    for k, contact in enumerate(contacts(row, net("vss"))):
        at_pin = route_point("%s_vss%d" % (row.name, k), source = rail + ".rail")
        segment("%s_strap%d" % (row.name, k), contact, at_pin, layer = "m1", direction = direction)

def bit(i):
    """Bit i's switches above its source, a tap row between them.

    Its outputs', its ground's and ibias's pins rise to its top edge, and its
    controls' and ibias's fall to its bottom edge, beside its source's row;
    its source's drain joins its switches' sources straight down across the
    tap row.

    Args:
      i: the bit's index, 0 for the LSB.

    Returns:
      The authored physical interface of the bit slice.
    """
    letter = LETTERS[i]
    drain = "x" + letter
    source = "M%d" % (i + 1)
    switches = row("switches", "M%sp M%sn" % (letter.upper(), letter.upper()), sd = "up")
    tap = rail("tap", net("vss"))
    source_row = row("source", source, sd = "up", dummies = 1, butted = True)
    place_rows(
        [
            switches,
            tap,
            source_row,
        ],
        gaps = [
            exact_gap(switches, tap, SLICE_GAPS[0]),
            exact_gap(tap, source_row, SLICE_GAPS[1]),
        ],
    )

    # The outputs, each from its switch's drains up to the top edge.
    outp = _edge("outp_column", _foot("outp", contacts(switches, net("outp")), "up"), "top", OUTPUT_WIDTH)
    outn = _edge("outn_column", _foot("outn", contacts(switches, net("outn")), "up"), "top", OUTPUT_WIDTH)

    # The source's drains, from the switches' sources straight down.
    segment(
        drain + "_column",
        _foot(drain + "_switches", contacts(switches, net(drain)), "up"),
        _foot(drain + "_source", contacts(source_row, net(drain)), "up"),
        layer = "m3",
        direction = "down",
    )

    # The source's sources up to the tap row, whose rail goes on beyond the
    # rows' right end to the ground's column, up to the top edge.
    _straps(source_row, "tap", "up")
    ground = _edge("vss_column", _rail_on("vss_rail", "tap", "right"), "top", PIN_WIDTH)

    # The controls from the switches' gates below them down to the bottom
    # edge, and ibias from the source's gates below it to both edges, beside
    # the rows.
    control = _edge(letter + "_column", _feed(letter, gate(switches, net(letter)), "down", "left"), "bottom")
    complement = _edge(
        letter + "n_column",
        _feed(letter + "n", gate(switches, net(letter + "n")), "down", "right"),
        "bottom",
    )
    gates = _feed("ibias", gate(source_row, net("ibias")), "down", "left")
    bias_low = _edge("ibias_low", gates, "bottom", PIN_WIDTH)
    bias_high = _edge("ibias_high", gates, "top", PIN_WIDTH)
    left_to_right(control, bias_low, layers = ["m3"], name = "control_bias")
    left_to_right(control, bias_high, layers = ["m3"], name = "control_bias_high")
    left_to_right(bias_low, bound(source_row), name = "bias_source")
    left_to_right(bias_high, bound(source_row), name = "bias_high_source")
    left_to_right(bias_high, bound(switches), name = "bias_high_switches")
    left_to_right(bound(source_row), complement, name = "source_complement")
    left_to_right(complement, ground, layers = ["m3"], name = "complement_ground")

    if STATES_NONE:
        same_metal([part(source)], coverage = "none")

    return interface(
        exports = [
            expose(net("outp"), outp),
            expose(net("outn"), outn),
            expose(net("vss"), ground),
            expose(net(letter), control),
            expose(net(letter + "n"), complement),
            expose(net("ibias"), union(bias_low, bias_high)),
        ],
        guarantees = [
            reaches(net("outp"), to = "top"),
            reaches(net("outn"), to = "top"),
            reaches(net("vss"), to = "top"),
            reaches(net(letter), to = "bottom"),
            reaches(net(letter + "n"), to = "bottom"),
            reaches(net("ibias"), to = ["bottom", "top"]),
        ],
    )

def _track(reference, slices, signal, pins, direction):
    """`pins`, the slices' of `signal`, joined by a track on m3 in the block's channel.

    The channel is between the row `reference` and the row `slices`. The block
    lands on each pin from m4, within its slice, and rises on m4 to a via down
    to the track, above the slices. The track goes on `direction` from its end
    riser to a junction, which it gives with the track's first piece, where the
    block's column stands beside the array.
    """
    tops = []
    for k, at_pin in enumerate(pins):
        foot = land("%s_land%d" % (signal, k), at_pin, top = "m4")
        top = via("%s_top%d" % (signal, k), bottom = "m3", top = "m4")
        segment("%s_rise%d" % (signal, k), foot, top, layer = "m4", direction = "up")
        tops.append(top)
    pieces = [
        segment("%s_join%d" % (signal, k), tops[k], tops[k + 1], layer = "m3", direction = "right")
        for k in range(len(tops) - 1)
    ]
    turn = junction(signal + "_turn", layer = "m3")
    end = tops[0] if direction == "left" else tops[-1]
    out = segment(signal + "_out", end, turn, layer = "m3", direction = direction)
    top_to_bottom(bound(reference), out, bound(slices), name = signal + "_channel")
    first = pieces[0] if pieces else out
    return turn, first

def layout():
    """MD above M0 and the dummy LSB, above the bits' slices side by side.

    Returns:
      The authored physical interface of the current DAC.
    """
    bits = p().bits
    dummy = "M%d" % (bits + 1)
    bit_cells = [subcell(bit, i) for i in range(bits)]
    switch = row("switch", "MD", sd = "down")
    reference = row("reference", "M0 %s M0" % dummy, sd = "up", dummies = 1, butted = True)
    bits_row = cells("bits", bit_cells)
    placed = place_rows(
        [
            switch,
            rail("tap", net("vss")),
            reference,
            bits_row,
        ],
        gaps = [exact_gap(reference, bits_row, REFERENCE_GAP)],
    )

    # The reference row's sources up to the tap row, whose rail goes on
    # beyond the rows' right end to the ground's column.
    _straps(reference, "tap", "up")

    # xd: MD's source straight down to the dummy LSB's drains.
    segment(
        "xd_column",
        _foot("xd_switch", contacts(switch, net("xd")), "down"),
        _foot("xd_reference", contacts(reference, net("xd")), "up"),
        layer = "m3",
        direction = "down",
    )

    # The tracks in the channel above the slices: outp's and ibias's left to
    # their columns, outn's and vss's right to theirs. Each slice exports its
    # full-height ibias column so the block can land on it above and forward
    # it as an ibias access site at the bottom edge.
    upper = contacts(bits_row, net("ibias"))
    outp_turn, outp_track = _track(reference, bits_row, "outp", contacts(bits_row, net("outp")), "left")
    outn_turn, outn_track = _track(reference, bits_row, "outn", contacts(bits_row, net("outn")), "right")
    vss_turn, vss_track = _track(reference, bits_row, "vss", contacts(bits_row, net("vss")), "right")
    ibias_turn, ibias_track = _track(reference, bits_row, "ibias", upper, "left")
    top_to_bottom(outp_track, ibias_track, layers = ["m3"], name = "outp_above_ibias")
    top_to_bottom(outn_track, vss_track, layers = ["m3"], name = "outn_above_vss")

    # outp up to the top edge; outn too, MD's drains fed to it on the way.
    outp = _edge("outp_column", outp_turn, "top")
    md_drain = _feed("outn_switch", contacts(switch, net("outn")), "down", "right")
    outn_low = segment("outn_low", outn_turn, md_drain, layer = "m3", direction = "up")
    outn = _edge("outn_column", md_drain, "top")

    # The ground's column from its track up to the tap row's rail.
    vss = segment("vss_column", vss_turn, _rail_on("vss_rail", "tap", "right"), layer = "m3", direction = "up")

    # ibias from its track up to the reference row's gates and then to M0's
    # drains, the diode.
    gates = _feed("ibias_gates", gate(reference, net("ibias")), "down", "left")
    drains = _feed("ibias_drains", contacts(reference, net("ibias")), "up", "left")
    ibias_low = segment("ibias_low", ibias_turn, gates, layer = "m3", direction = "up")
    ibias_high = segment("ibias_high", gates, drains, layer = "m3", direction = "up")

    # vdd from MD's gate, beyond everything at the left, down to the bottom
    # edge.
    vdd = _edge("vdd_column", _feed("vdd", gate(switch, net("vdd")), "up", "left"), "bottom")

    left_to_right(vdd, ibias_low, layers = ["m3"], name = "vdd_ibias_low")
    left_to_right(vdd, ibias_high, layers = ["m3"], name = "vdd_ibias_high")
    left_to_right(ibias_low, outp, layers = ["m3"], name = "ibias_low_outp")
    left_to_right(ibias_high, outp, layers = ["m3"], name = "ibias_high_outp")
    left_to_right(vdd, bound(bits_row), name = "vdd_bits")
    left_to_right(ibias_low, bound(bits_row), name = "ibias_bits")
    left_to_right(outp, bound(bits_row), name = "outp_bits")
    left_to_right(outp, bound(reference), name = "outp_reference")
    left_to_right(bound(bits_row), outn_low, name = "bits_outn")
    left_to_right(bound(reference), outn, name = "reference_outn")
    left_to_right(outn_low, vss, layers = ["m3"], name = "outn_vss")
    left_to_right(outn, vss, layers = ["m3"], name = "outn_column_vss")

    if STATES_NONE:
        same_metal([part("M%d" % k) for k in range(bits + 2)], coverage = "none")

    return interface(
        exports = [
            expose(port("outp"), outp),
            expose(port("outn"), outn),
            expose(port("vdd"), vdd),
            expose(port("vss"), vss),
            expose(
                port("ibias"),
                sites = {
                    "bit%d" % i: placed.cell(bit_cells[i]).site(net("ibias"))
                    for i in range(bits)
                },
            ),
        ] + [
            expose(port(signal), placed.cell(bit_cells[i]).site(net(signal)))
            for i in range(bits)
            for signal in (LETTERS[i], LETTERS[i] + "n")
        ],
        guarantees = [
            reaches(port("outp"), to = "top"),
            reaches(port("outn"), to = "top"),
            reaches(port("vdd"), to = "bottom"),
            reaches(port_group("controls"), to = "bottom"),
        ] + [
            reaches(port("ibias"), to = "bottom", key = "bit%d" % i)
            for i in range(bits)
        ],
        requires_from_parent = [
            connect(port("ibias"), any_of = ["bit%d" % i for i in range(bits)]),
        ],
    )
