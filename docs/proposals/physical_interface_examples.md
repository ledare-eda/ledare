<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Four layouts with explicit physical interfaces

These are complete replacements for the final `layout(...)` calls, on paper, for
the [physical interface proposal](physical_interface.md). Keep the formulas and
definitions above each call. The current reader cannot accept these yet. The
point of including the routing is to see which choices move to the interface and
which stay with the assembly.

## Inverter

In [the source](../../blocks/inverter/inverter.stk) the same supply column label
has two conditional definitions. Its interface uses that label once. The
`landing` is a new commitment. The trial calculation in the proposal does not
certify it.

```python
layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", y_pin),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
        guarantees = [
            abut("left", "right"),
            landing("a", from_layer = "m4", min_cuts = 1),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column(
                    "a",
                    min_width = pin_width,
                    to = ["top", "bottom"],
                    why = """
                        a parent's vias land on the pin columns, the buffer's from m4 by via3, and
                        the lowering holds a via's pad within the pin: a pin column is the greater
                        of m3's least width and the widest pad across it of a via that lands on it,
                        on sky130A 330 nm, via2's from m2 (via3's is 320 nm, m3's least 300 nm); on
                        gf180mcuD both pads are 280 nm across, m3's least
                    """,
                ),
                vdd_pin := column(
                    "vdd",
                    min_width = pin_width,
                    to = ["top", "bottom"],
                    when = sky130,
                ),
                left_end(vdd, pmos, well, nmos, vss),
                vdd_pin := column(
                    "vdd",
                    min_width = pin_width,
                    to = ["top", "bottom"],
                    when = gf180,
                ),
                y_pin := column("y", min_width = pin_width, to = "top"),
                right_end(vdd, pmos, well, nmos, vss),
                vss_pin := column("vss", min_width = pin_width, to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", contacts(pmos, "vdd"), vdd_pin, to = ["left", "right"]),
                pmos := row(
                    "MP",
                    below = [
                        t_y_pmos := track(wire("y", [contacts(pmos, "y"), y_pin])),
                        t_a_pmos := track(wire("a", a_pin, gate(pmos, "a")), when = well_tap),
                    ],
                    sd = "up",
                ),
                t_a := track(
                    wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a")),
                    when = not well_tap,
                ),
                well := rail("vdd", vdd_pin, to = ["left", "right"], when = well_tap),
                nmos := row(
                    "MN",
                    above = [t_a_nmos := track(wire("a", a_pin, gate(nmos, "a")), when = well_tap)],
                    below = [t_y_nmos := track(wire("y", [contacts(nmos, "y"), y_pin]))],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin, to = ["left", "right"]),
            ],
        ),
    ],
    statements = [
        single_cuts(["vdd"], when = gf180),
        single_cuts(["a", "vdd"], when = sky130 and well_tap),
    ],
)
```

## Buffer

[The parent](../../blocks/buffer/buffer.stk) still selects both contacts of
`mid`. The two placements of the conditional track do not affect its public
interface. Each export names a particular wire, even on a single-wire track.

```python
layout(
    interface = interface(
        ports = [
            port("a", a_run),
            port("y", y_run),
            port("vdd", vdd_run),
            port("vss", vss_run),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_mid := track(
                            wire("mid", contacts(stages, "mid"), layer = "m4"),
                            when = not wider,
                        ),
                        t_y := track(
                            y_run := wire(
                                "y",
                                contacts(stages, "y"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_vdd := track(
                            vdd_run := wire(
                                "vdd",
                                contacts(stages, "vdd"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_mid := track(
                            wire("mid", contacts(stages, "mid"), layer = "m4"),
                            when = wider,
                        ),
                        t_a := track(
                            a_run := wire(
                                "a",
                                contacts(stages, "a"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        t_vss := track(
                            vss_run := wire(
                                "vss",
                                contacts(stages, "vss"),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
```

## Preamp wrapper

[The wrapper](../../blocks/resistor_preamp/resistor_preamp_parent.stk) brings
the five signals out on m4. It makes no supply strap. With the proposed two-site
supplies, both policies continue through this interface. The
[procedural sibling](../../blocks/resistor_preamp/resistor_preamp_supply_parent.stk.star)
does the reverse. It joins the supplies and passes on the five signals.

```python
layout(
    interface = interface(
        ports = [
            port("inp", in_p),
            port("inn", in_n),
            port("outp", out_p),
            port("outn", out_n),
            port("ibias", bias),
            forward("X.vdd"),
            forward("X.vss"),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(preamp),
                outn_up := column("outn"),
                inn_down := column("inn"),
                ibias_down := column("ibias"),
                inp_down := column("inp"),
                outp_up := column("outp"),
                right_end(preamp),
            ],
            rows = [
                t_outn := track(out_n := wire("outn", outn_up, layer = "m4", to = "left")),
                t_outp := track(out_p := wire("outp", outp_up, layer = "m4", to = "right")),
                preamp := cells("X"),
                t_inn := track(in_n := wire("inn", inn_down, layer = "m4", to = "left")),
                t_inp := track(in_p := wire("inp", inp_down, layer = "m4", to = "right")),
                t_ibias := track(bias := wire("ibias", ibias_down, layer = "m4", to = "left")),
            ],
            straps = [
                strap("outn", [contacts(preamp, "outn"), outn_up], layer = "m3"),
                strap("outp", [contacts(preamp, "outp"), outp_up], layer = "m3"),
                strap("inn", [contacts(preamp, "inn"), inn_down], layer = "m3"),
                strap("inp", [contacts(preamp, "inp"), inp_down], layer = "m3"),
                strap("ibias", [contacts(preamp, "ibias"), ibias_down], layer = "m3"),
            ],
        ),
    ],
)
```

## DAC comparator

Use the [proposed port groups](port_groups.md#parent-schematic) with
[the assembly](../../blocks/dac_comparator/dac_comparator.stk). The seam makes
two local joins. The array columns still serve as the external top-plate pins.
Forward the columns once each, never the mating comparator inputs too. The m1
supplies are new exports. The two bottom-plate groups expand through the actual
connections, independently of the mirrored row.

```python
layout(
    interface = interface(
        ports = [
            forward("XP.top"),
            forward("XN.top"),
            forward_group("XP", "bottom_plates"),
            forward_group("XN", "bottom_plates"),
            forward("XC.clk"),
            forward("XC.clkb"),
            forward("XC.outp"),
            forward("XC.outn"),
            port("vdd", supply_run),
            port("vss", ground_run),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(arrays),
                vss_left := column("vss", over = contact_set(left(arrays), "vss"), layer = "m2"),
                left_end(comparator),
                right_end(comparator),
                vss_right := column("vss", over = contact_set(right(arrays), "vss"), layer = "m2"),
                right_end(arrays),
            ],
            rows = [
                comparator := cells(
                    "XC",
                    above = [
                        t_vdd := track(
                            supply_run := wire(
                                "vdd",
                                contacts(comparator, "vdd"),
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                    below = [
                        t_vss := track(
                            ground_run := wire(
                                "vss",
                                vss_left,
                                contacts(comparator, "vss"),
                                vss_right,
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
                arrays := cells("XP | XN", mirrored = ["XP"]),
            ],
            straps = [
                strap("vss", [contacts(left(arrays), "vss"), vss_left], layer = "m2"),
                strap("vss", [contacts(right(arrays), "vss"), vss_right], layer = "m2"),
            ],
            symmetry = [
                mirror_x(nets = schematic(), columns = {vss_left: vss_right}),
            ],
        ),
    ],
    constraints = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
    ],
    statements = [
        exclude_fill(
            arrays,
            why = """
                the arrays keep the fill out, and their areas, nearer each other than the layer's
                space, merge over the gap between them
            """,
        ),
    ],
)
```
