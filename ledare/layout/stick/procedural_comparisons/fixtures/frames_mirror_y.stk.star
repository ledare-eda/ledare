# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's frames_mirror_y.stk, as a script states it.

Two frames side by side, aligned at their bottoms, each named as the
diagram's front end names a frame without a label, by its top labelled
band: the pair over its ground rail, its tail contacts collected on a
track that a column lands on between the first and the last, up to the
top edge; and a stack of one device in two rows between two ground rails,
each row's tail contact on a track of its own, a column landed on each
track's one via, the two tracks the images of each other under the second
frame's `mirror_y`, whose correspondence pairs their vias, and whose gaps
it holds alike; the second frame's strip of the fill mirrored top to
bottom about that correspondence's centre, which the frame names as its
`axis`, as the diagram's `mirror_y` asks of its frame. Each thing is named as the diagram's expansion names it,
`~` standing for its `/`, the correspondence by the frame's name and the
statement's text, and made in the order in which the expansion writes
it, each contact's terminal by `terminal` so that its via follows it; the
orders and the withins are labelled by its statements' text.
"""

# Why Stick's expansion holds the gaps that a symmetry statement keeps
# each other's images alike.
_WHY = "the diagram's symmetry statements keep the gaps each other's images"

def _order(upper, lower, label, layers = None):
    """`upper` above `lower`, of their own shapes, named as Stick names it.

    Args:
      upper: the thing above.
      lower: the thing below.
      label: the statement's text, which the lowering's reasons give.
      layers: the metals that it orders on, or None for every metal.
    """
    top_to_bottom(
        upper,
        lower,
        own = True,
        layers = layers,
        name = "%s~%s~%s" % (label, upper.name, lower.name),
        label = label,
    )

def _within(item, row, column, name):
    """`item` held within `row` by its points, as Stick's columns hold it.

    Args:
      item: the column's segment.
      row: the row.
      column: the column's label.
      name: the segment's name as the diagram names it.
    """
    label = "left_end(%s), %s, right_end(%s)" % (row.name, column, row.name)
    within(item, bound(row), points = True, name = label + "~" + name, label = label)

def _contact(source):
    """The terminal at the contact `source`, as `contacts` makes it.

    Args:
      source: the contact's name among the placed rows' pins.

    Returns:
      The terminal.
    """
    return route_point(source, source = source, native_area = "auto")

def layout():
    """The two frames, their tracks and columns, and the second's mirror_y."""
    pair_row = row("pair", "M1 M2", sd = "up")
    ground = rail("ground", net("vss"))
    pair = frame("pair", [pair_row, ground])
    top = rail("top", net("vss"))
    upper_row = row("upper", "M0", sd = "up")
    lower_row = row("lower", "M0", sd = "down")
    bottom = rail("bottom", net("vss"))
    stack = frame(
        "top",
        [
            top,
            upper_row,
            lower_row,
            bottom,
        ],
        mirrored_fill = True,
        axis = "top.mirror_y()",
    )
    rows = place_rows([pair, stack], align = "bottom")

    # The nodes, in the expansion's order: the pair's tail contacts, each
    # with its via, the column's landing between the first and the last;
    # then each row of the stack's tail contact, its via and the column's
    # landing on it.
    edge = boundary("tail_up.top", layer = "m3", side = "top")
    sources = sorted([
        name
        for name, at_pin in rows.contacts.items()
        if name.startswith("pair.") and ".sd." in name and at_pin.net == net("tail")
    ])
    contacts_of = []
    vias = []
    for source in sources:
        contacts_of.append(_contact(source))
        vias.append(via("t_pair.tail~%s.via" % source, bottom = "m1", top = "m2"))
    lift = via("tail_up@t_pair", bottom = "m2", top = "m3", on = (vias[0], vias[-1]))
    upper = _contact("upper.tail.sd.1")
    upper_via = via("t_upper.tail~upper.tail.sd.1.via", bottom = "m1", top = "m2")
    upper_station = via("tail_col@t_upper", bottom = "m2", top = "m3", on = (upper_via, upper_via))
    lower = _contact("lower.tail.sd.1")
    lower_via = via("t_lower.tail~lower.tail.sd.1.via", bottom = "m1", top = "m2")
    lower_station = via("tail_col@t_lower", bottom = "m2", top = "m3", on = (lower_via, lower_via))

    # The segments and accesses, in the expansion's order.
    column = segment("tail_up~t_pair-top", lift, edge, layer = "m3", direction = "up")
    for i, contact in enumerate(contacts_of):
        access("t_pair.tail~" + contact.name, contact, side = "down", landing = vias[i], envelope = vias)
    buses = [
        segment(
            "t_pair.tail~%s-%s" % (sources[i], sources[i + 1]),
            vias[i],
            vias[i + 1],
            layer = "m2",
            direction = "right",
        )
        for i in range(len(vias) - 1)
    ]
    stack_column = segment(
        "tail_col~t_lower-t_upper",
        lower_station,
        upper_station,
        layer = "m3",
        direction = "up",
    )
    access("t_upper.tail~upper.tail.sd.1", upper, side = "up", landing = upper_via, envelope = [upper_via])
    access("t_lower.tail~lower.tail.sd.1", lower, side = "down", landing = lower_via, envelope = [lower_via])

    # The orders that the frames' lines write, in the expansion's order.
    _order(upper_via, lower_via, "top_to_bottom(t_upper, t_lower)", layers = ["m2"])
    _order(bound(pair_row), buses[0], "top_to_bottom(pair, t_pair)")
    _order(buses[0], bound(ground), "top_to_bottom(t_pair, ground)")
    _order(rail_bound(top), upper_via, "top_to_bottom(top, t_upper)")
    _order(upper_via, bound(upper_row), "top_to_bottom(t_upper, upper)")
    _order(bound(lower_row), lower_via, "top_to_bottom(lower, t_lower)")
    _order(lower_via, rail_bound(bottom), "top_to_bottom(t_lower, bottom)")

    # The second frame's mirror_y: its tracks' vias, each the other's
    # image, about the two rows' contacts, and the gaps that it keeps each
    # other's images held alike; and the columns held within their rows.
    correspondence(
        "top.mirror_y()",
        [(upper_station, lower_station), (upper_via, lower_via)],
        kind = "mirror_y",
        about = (upper, lower),
    )
    _within(column, pair_row, "tail_up", "tail_up~t_pair-top")
    _within(stack_column, upper_row, "tail_col", "tail_col~t_lower-t_upper")
    _within(stack_column, lower_row, "tail_col", "tail_col~t_lower-t_upper")
    alike([(top, upper_row), (lower_row, bottom)], why = _WHY)
