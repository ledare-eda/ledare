# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's cells_layers.stk, as a script states it.

A lone cell's four pins, each strapped on m4 to a column on m5 up to the
top edge, two beyond each of the row's ends, ordered as the diagram's
columns are written; and the diagram's `mirror_x`, whose correspondence
pairs the nodes that stand at each other's mirror places, the columns'
vias and the outputs' straps' vias, about the outputs' pins, and lists
the inputs' pins, which stand at mirror places on other layers, so have no
image as placed (`unpaired`). Each thing is named as the diagram's
expansion names it, `~` standing for its `/`, the correspondence by the
statement's text, and made in the order in which the expansion writes it,
but for the cells' pins, which enter the graph with what first meets
them; the orders are labelled by its statements' text.
"""

def _order(a, b, label, layers = None):
    """`a` left of `b`, of their own shapes, named as Stick names it.

    Args:
      a: the thing on the left.
      b: the thing on the right.
      label: the statement's text, which the lowering's reasons give.
      layers: the metals that it orders on, or None for every metal.
    """
    left_to_right(
        a,
        b,
        own = True,
        layers = layers,
        name = "%s~%s~%s" % (label, a.name, b.name),
        label = label,
    )

def _strap(signal, column, contact, outward):
    """The vias of `signal`'s strap on m4 between `contact` and `column`, and its name.

    Args:
      signal: the strap's net.
      column: the column's label.
      contact: the cell's pin, a terminal.
      outward: whether the column stands left of the pin, its strap from
        the column to the pin, else from the pin to the column.

    Returns:
      The strap's name, the column's via and the pin's via.
    """
    strap = "strap.%s.%s" % (signal, ("%s-lone" % column) if outward else ("lone-%s" % column))
    landing = land("%s~%s.via" % (strap, contact.name), contact, top = "m4")
    station = via("%s@%s" % (column, strap), bottom = "m4", top = "m5")
    return strap, station, landing

def _join(strap, column, contact, station, landing, outward):
    """The strap's piece on m4 between the column's via and the pin's.

    Args:
      strap: the strap's name.
      column: the column's label.
      contact: the cell's pin, a terminal.
      station: the column's via.
      landing: the pin's via.
      outward: whether the column stands left of the pin.
    """
    if outward:
        segment(
            "%s~%s-%s" % (strap, column, contact.name),
            station,
            landing,
            layer = "m4",
            direction = "right",
        )
    else:
        segment(
            "%s~%s-%s" % (strap, contact.name, column),
            landing,
            station,
            layer = "m4",
            direction = "right",
        )

def layout():
    """The cell, its four straps and columns, their orders and the mirror_x."""
    lone_row = cell("lone", part("X7"))
    place_rows([lone_row])
    [inp] = contacts(lone_row, net("inp"))
    [outp] = contacts(lone_row, net("outp"))
    [outn] = contacts(lone_row, net("outn"))
    [inn] = contacts(lone_row, net("inn"))

    # The columns' ends at the top edge, then each strap's vias, then the
    # columns' segments and the straps', as the expansion writes them.
    tops = [boundary(c + ".top", layer = "m5", side = "top") for c in ["ci", "co", "cn", "cq"]]
    straps = [
        ("inp", "ci", inp, True),
        ("outp", "co", outp, True),
        ("outn", "cn", outn, False),
        ("inn", "cq", inn, False),
    ]
    made = [_strap(signal, column, contact, outward) for signal, column, contact, outward in straps]
    rises = [
        segment(c + "~lone-top", made[i][1], tops[i], layer = "m5", direction = "up")
        for i, c in enumerate(["ci", "co", "cn", "cq"])
    ]
    for (_, column, contact, outward), (strap, station, landing) in zip(straps, made):
        _join(strap, column, contact, station, landing, outward)
    ci, co, cn, cq = [m[1] for m in made]
    co_pin, cn_pin = made[1][2], made[2][2]
    ci_rise, co_rise, cn_rise, cq_rise = rises

    # The columns' orders, as the diagram writes its columns, each pair on
    # the columns' metal and on the straps', then the outer columns against
    # the row.
    columns = [("ci", ci, ci_rise), ("co", co, co_rise), ("cn", cn, cn_rise), ("cq", cq, cq_rise)]
    for i in range(len(columns)):
        for j in range(i + 1, len(columns)):
            a, b = columns[i], columns[j]
            label = "left_to_right(%s, %s)" % (a[0], b[0])
            _order(a[2], b[2], label, layers = ["m5"])
            _order(a[1], b[1], label, layers = ["m4"])
    lone = bound(lone_row)
    _order(ci_rise, lone, "left_to_right(ci, lone)")
    _order(co_rise, lone, "left_to_right(co, lone)")
    _order(lone, cn_rise, "left_to_right(lone, cn)")
    _order(lone, cq_rise, "left_to_right(lone, cq)")

    correspondence(
        "mirror_x(nets = {net(\"inp\"): net(\"inn\"), net(\"outp\"): net(\"outn\")}, columns = {ci: cq, co: cn})",
        [(ci, cq), (co, cn), (cn_pin, co_pin)],
        kind = "mirror_x",
        about = (outn, outp),
        unpaired = [inn, inp],
    )
