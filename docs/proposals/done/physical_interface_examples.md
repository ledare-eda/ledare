<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layouts with explicit physical interfaces

Status: implemented on 2026-12-22; see
[physical_interface.md](physical_interface.md) for the list of pull requests and
decisions recording what was built. The text below is the example set as
approved before implementation.

The [physical interface proposal](physical_interface.md) changes the final
`layout(...)` call in Stick and the return value of each drawing function in
scripts. Keep the existing formulas and definitions above each Stick call. The
examples show which choices belong to the interface and which stay with the
assembly.

## Inverter

In [the source](../../../blocks/inverter/inverter.stk) the same supply column
label has two conditional definitions. Its interface uses that label once. Keep
the column widths chosen for a parent's vias. The buffer below exercises the m4
connection in a real placement. Remove `edge = "top"` from the two
[schematic ports](../../../blocks/inverter/inverter.schi). Keep the top access
promises in the guarantees below. The full input column also reaches the bottom.
This implementation detail can change without breaking the promises.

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
            reaches("a", to = "top"),
            reaches("y", to = "top"),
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

[The parent](../../../blocks/buffer/buffer.stk) still selects both contacts of
`mid`. The two placements of the conditional track do not affect its public
interface. Each export names a particular wire, even on a single-wire track. All
four tracks span the buffer. This example offers them for ordinary access only.
A parent relying on today's automatic rail behaviour needs an explicit offer
here and a matching request there.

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

[The wrapper](../../../blocks/resistor_preamp/resistor_preamp_parent.stk) brings
the five signals out on m4. It makes no supply strap. With the proposed two-site
supplies, both policies continue through this interface. The
[procedural sibling](../../../blocks/resistor_preamp/resistor_preamp_supply_parent.stk.star)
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

Use the [proposed port groups](https://github.com/ledare-eda/ledare/pull/543)
with [the assembly](../../../blocks/dac_comparator/dac_comparator.stk). The seam
makes two local joins. The array columns still serve as the external top-plate
pins. Forward the columns once each, never the mating comparator inputs too. The
m1 supplies request the
[StrongARM's declared continuations](physical_interface.md#3-strongarm-on-the-two-dac-arrays).
The assembly checks its own offers again at its wider boundary. Here the
assembly offers the entire rail for access, including the middle. Taking each
whole extension preserves the ground metal beyond the intermediate columns. The
two bottom-plate groups expand through the actual connections, independently of
the mirrored row.

Move the assembly's schematic edges to the guarantees below. `positive` and
`negative` are the assembly's own groups after the port group migration. For
example, the check for `positive` visits `b0p` through `bdp`. A plate ending
short of the bottom fails even if the other plates reach it. The assembly offers
each clock end independently of XC's feed policy. At the seam each CDAC offers
`reaches("top", to = "top")` and the comparator offers the bottom ends of `inp`
and `inn`. These offers let the assembly use `meet` even in a variant with no
fixed input positions.

The array exports the full straight `top` column. Its top end serves the seam.
The assembly uses that same strip to offer a bottom end on `topp` or `topn`. It
checks the new end against the assembly outline. No bottom offer from the array
is required.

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
            port("vdd", union(
                run_at_end(supply_run, "left"),
                site("XC.vdd"),
                run_at_end(supply_run, "right"),
            )),
            port("vss", union(
                run_at_end(ground_run, "left"),
                site("XC.vss"),
                run_at_end(ground_run, "right"),
            )),
        ],
        guarantees = [
            reaches("topp", to = "bottom"),
            reaches("topn", to = "bottom"),
            reaches_group("positive", to = "bottom"),
            reaches_group("negative", to = "bottom"),
            reaches("clk", to = "top"),
            reaches("clkb", to = "top", site = "left"),
            reaches("clkb", to = "top", site = "right"),
            reaches("outp", to = "top"),
            reaches("outn", to = "top"),
            continuable("vdd"),
            continuable("vss"),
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
                                contacts(comparator, "vdd", continues = True),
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
                                contacts(comparator, "vss", continues = True),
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
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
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

### The same drawing with separate feeds

To retain today's two exposed wings per supply, replace the two `union`
declarations with these entries and replace the guarantees below as well. Keep
the requests on XC unchanged. Each wing reaches only one outer edge. Requiring
both wings is a design choice here. The old pin records tell us only where the
metal is.

```python
ports = [
    # Same forwards as above.
    port("vdd", sites = {
        "left": run_at_end(supply_run, "left"),
        "right": run_at_end(supply_run, "right"),
    }),
    port("vss", sites = {
        "left": run_at_end(ground_run, "left"),
        "right": run_at_end(ground_run, "right"),
    }),
],
guarantees = [
    # Keep the mating guarantees above.
    continuable("vdd", site = "left", to = "left"),
    continuable("vdd", site = "right", to = "right"),
    continuable("vss", site = "left", to = "left"),
    continuable("vss", site = "right", to = "right"),
],
requires_from_parent = [
    connect("vdd", all_of = ["left", "right"]),
    connect("vss", all_of = ["left", "right"]),
],
```

Consider the supply alone in a parent that brings two such rails together at a
legal seam and feeds the far left. With a single site on each instance, the seam
joins two rails and the feed reaches both. With separate wings, the seam joins
only the inner wings. Neither instance offers the middle to the parent. Even
changing both policies to `any_of` cannot bring a wing of the second instance
onto the feed's component. A parent strap reaching all four wings satisfies both
`all_of` requirements.

This comparison assumes a legal placement. A supply declaration alone gives no
abutment guarantee. Use an abuttable fixture for the seam test if the assembly
needs space for other layers. Compare the DAC exports and parent routes on both
PDKs, including changes to labels, extraction and excitation when the middle
becomes public.

## Procedural supply wrapper

This is the complete proposed
[supply parent](../../../blocks/resistor_preamp/resistor_preamp_supply_parent.stk.star).
The helper builds metal and returns the segment it made. The author can read the
whole boundary at the end of `layout`. The two m3 connections on each supply use
ordinary access. The parent joins them locally on m4, so it exports just one
site per supply.

```python
def _join_supply(net, direction):
    pins = contacts("preamp", net)
    vias = []
    for k, pin in enumerate(pins):
        v = via("%s_via_%d" % (net, k), bottom = "m3", top = "m4", cuts = "two_y")
        segment("%s_run_%d" % (net, k), pin, v, layer = "m3", direction = direction)
        vias.append(v)
    track = segment("%s_track" % net, vias[0], vias[1], layer = "m4", direction = "right")
    if direction == "up":
        above(track, bound("preamp"), name = "%s_above" % net)
    else:
        above(bound("preamp"), track, name = "%s_below" % net)
    return track

def layout():
    place_rows([cells("preamp", "X")])
    supply = _join_supply("vdd", "up")
    ground = _join_supply("vss", "down")
    return interface(
        landmarks = {
            "supply": midline(supply),
            "ground": midline(ground),
        },
        ports = [
            port("vdd", supply),
            port("vss", ground),
            forward("X.inp"),
            forward("X.inn"),
            forward("X.outp"),
            forward("X.outn"),
            forward("X.ibias"),
        ],
    )
```

A private drawing returns the same kind of value. For example, in the
[mixed row](../../../ledare/tests/script_layout_test/sliced_row.stk.star) keep
the bound call for the middle slice. Here are the two lookups after placement,
each using its own local port name.

```python
middle = subcell(slice, 1)
placed = place_rows([cells(
    "row",
    [subcell(slice, 0), middle, subcell(slice, 2), "X3"],
    mirrored = [middle.name],
)])
drain = placed.instance(middle).port("d1").site()
ground = placed.instance("X3").port("vss").site()
```

For a private function `pair` placed without arguments use
`placed.instance(pair)`. A string always selects a schematic instance. Inside
`unit` the local `drain_column` can be positioned with
`statement(line_at(midline(drain_column), x = offset))`. To advertise the
coordinate instead, include the following in that unit's returned interface.

```python
landmarks = {"drain": midline(drain_column)}
guarantees = [line_at(landmark("drain"), x = offset)]
```

The position uses the unit's origin. The enclosing slice can publish the line in
turn, using the transformed geometry. It must check any coordinate it promises
in its own frame.

### Positioning the wrapper's tracks

Suppose a variant must centre the two m4 supply tracks at a particular height.
After constructing the tracks and before returning the interface it can make a
local request.

```python
statement(line_at(midline(supply, ground), y = p().supply_height))
```

This leaves their separation free within the existing `above` and spacing
constraints. The preamp remains fixed. For a public promise instead, include the
following entries in the returned interface, keeping the same ports.

```python
landmarks = {
    "supply": midline(supply),
    "ground": midline(ground),
    "supply_centre": midline(supply, ground),
}
guarantees = [line_at(landmark("supply_centre"), y = p().supply_height)]
```

Both forms should produce the same drawing for the same feasible height. Check
the published line in the finished drawing. Raising the midpoint can simply move
the supply farther up. Lowering it can move the ground farther down. Neither
track has an outer bound here. For a negative test instead fix just the supply
with `line_at(midline(supply), y = p().supply_height)`. Choose a height inside
the preamp. That conflicts with `above` even if ground can move.

## Joining two rails in a script

In the
[tapping script](../../../ledare/tests/stick_block_test/tapping_script.stk.star)
the left and right ends of each rail already have distinct terminals. Assume
both children offer `continuable("s")`. Here is the proposed supply routing,
omitting the other nets. Each request stays on its terminal whichever way the
segment is written.

```python
placed = place_rows([cells("stages", "X1 X2")])
s1 = placed.instance("X1").port("s").site()
s2 = placed.instance("X2").port("s").site()

a = terminal("x1_left", source = s1, continues = True)
b = terminal("x1_right", source = s1, continues = True)
c = terminal("x2_left", source = s2, continues = True)
d = terminal("x2_right", source = s2, continues = True)

west = boundary("west", layer = "m1", side = "left")
east = boundary("east", layer = "m1", side = "right")
left = segment("left", a, west, layer = "m1", direction = "left")
bridge = segment("bridge", b, c, layer = "m1", direction = "right")
right = segment("right", d, east, layer = "m1", direction = "right")
```

Reversing the middle call to
`segment("bridge", c, b, layer = "m1", direction = "left")` must produce the
same constraints. Drop the request on c alone to allow an ordinary landing
there. Drop both to use ordinary routing across the gap. Requests on a and d
remain unchanged. To offer one through site in the compatible case, use
`port("s", union(left, s1, bridge, s2, right))` and declare the assembly's own
`continuable("s")`. This expands access beyond the fixture's outer pieces.

An intermediate via does not need its own continuation flag. Replace the bridge
above with these three calls.

```python
j = via("j", bottom = "m1", top = "m2")
segment("from_x1", b, j, layer = "m1", direction = "right")
segment("from_x2", c, j, layer = "m1", direction = "left")
```

Both requests reach j. A branch leaving j on m2 takes its own width. The two m1
pieces must agree even when both were authored towards j. Include both pieces
instead of `bridge` in any through export.

## Nested private tiles

In the
[paired tiles fixture](../../../ledare/tests/paired_tiles_test/diagram_paired_through.stk)
each of `t0()` and `t1()` draws half the capacitor pair. Both use the same local
column labels. Give each tile's anonymous top strap the label `top_link`. Remove
the three inline pin declarations per tile. The same interface works in both
scopes.

```python
interface = interface(
    ports = [
        port("bn", bn_col),
        port("bp", bp_col),
        port("top", top_link),
    ],
)
```

The next private layout, `tiles()`, places the tiles as `upper` and `lower`.
Keep the six straps that join their pins to the three columns. The unturned
full-height columns in these tiles are ordinary connections today. Test upright
continuation separately with a turned rail. Replace `pass_through(upper, lower)`
with these exports. Each contact set selects the sole site of a different
occurrence. There is no need to reach into the tiles to find the columns or
distinguish the identically named straps.

```python
interface = interface(
    ports = [
        port("bn", sites = {
            "upper": contact_set(upper, "bn"),
            "lower": contact_set(lower, "bn"),
        }),
        port("bp", sites = {
            "upper": contact_set(upper, "bp"),
            "lower": contact_set(lower, "bp"),
        }),
        port("top", sites = {
            "upper": contact_set(upper, "top"),
            "lower": contact_set(lower, "top"),
        }),
    ],
)
```

Only the outer layout chooses a public policy. Here the designer accepts either
entry to each already joined net. Remove `pass_through(col)` and the `pin` on
the substrate tie. Keep the two exact gaps, tile ordering, fill exclusions and
symmetries unchanged.

```python
interface = interface(
    ports = [
        port("top", sites = {
            "upper": contact_set(col, "top", only_sites = ["upper"]),
            "lower": contact_set(col, "top", only_sites = ["lower"]),
        }),
        port("bn", sites = {
            "upper": contact_set(col, "bn", only_sites = ["upper"]),
            "lower": contact_set(col, "bn", only_sites = ["lower"]),
        }),
        port("bp", sites = {
            "upper": contact_set(col, "bp", only_sites = ["upper"]),
            "lower": contact_set(col, "bp", only_sites = ["lower"]),
        }),
        port("vss", tie),
    ],
    requires_from_parent = [
        connect("top", any_of = ["upper", "lower"]),
        connect("bn", any_of = ["upper", "lower"]),
        connect("bp", any_of = ["upper", "lower"]),
    ],
)
```

Removing the named selection from
`contact_set(col, "bn", only_sites = ["upper"])` should report two sites,
`upper` and `lower`, at the exporting line. Removing a joining strap must still
expose any resulting open in the block. The six private exports supply access
and add no straps. A later parent sees only the public site keys, even if the
private columns are renamed or the layout is redrawn without subcells.

## Driver bank supply

This additional fragment spells out one port of the downstream fixed-size bank.
The parent of the bank sees only these 37 names. The driver tracks join the
columns locally first. Assume the three bit columns have the proposed names `a`,
`b` and `right`, and the reset cell has one unnamed column.

```python
port("vref", sites = {
    "bit0_a": site("X0.vref", "a"),
    "bit0_b": site("X0.vref", "b"),
    "bit0_right": site("X0.vref", "right"),
    "bit1_a": site("X1.vref", "a"),
    "bit1_b": site("X1.vref", "b"),
    "bit1_right": site("X1.vref", "right"),
    "bit2_a": site("X2.vref", "a"),
    "bit2_b": site("X2.vref", "b"),
    "bit2_right": site("X2.vref", "right"),
    "bit3_a": site("X3.vref", "a"),
    "bit3_b": site("X3.vref", "b"),
    "bit3_right": site("X3.vref", "right"),
    "bit4_a": site("X4.vref", "a"),
    "bit4_b": site("X4.vref", "b"),
    "bit4_right": site("X4.vref", "right"),
    "bit5_a": site("X5.vref", "a"),
    "bit5_b": site("X5.vref", "b"),
    "bit5_right": site("X5.vref", "right"),
    "bit6_a": site("X6.vref", "a"),
    "bit6_b": site("X6.vref", "b"),
    "bit6_right": site("X6.vref", "right"),
    "bit7_a": site("X7.vref", "a"),
    "bit7_b": site("X7.vref", "b"),
    "bit7_right": site("X7.vref", "right"),
    "bit8_a": site("X8.vref", "a"),
    "bit8_b": site("X8.vref", "b"),
    "bit8_right": site("X8.vref", "right"),
    "bit9_a": site("X9.vref", "a"),
    "bit9_b": site("X9.vref", "b"),
    "bit9_right": site("X9.vref", "right"),
    "bit10_a": site("X10.vref", "a"),
    "bit10_b": site("X10.vref", "b"),
    "bit10_right": site("X10.vref", "right"),
    "bit11_a": site("X11.vref", "a"),
    "bit11_b": site("X11.vref", "b"),
    "bit11_right": site("X11.vref", "right"),
    "reset": site("XR.vref"),
})
```

For this example add `connect("vref", all_sites = True)` to
`requires_from_parent`. The ground port can reuse the same local names. Changing
the order of the row leaves every mapping alone. A consumer of
`site("XB.vref", "bit1_a")` knows nothing about X1. These keys are ordinary
identifiers. The digits and underscores have no meaning to the reader.

### Partial ground export

The ADC probe at `55beaf244` takes the first of the driver's 37 ground columns
to a local track serving the sampler and array. It exports the remaining 36
columns. Consider migrating that drawing **if** the driver requires all 37 feeds
and the local track has no further external connection. The following reduced
example keeps just three columns.

```python
ports = [
    port("vss", sites = {
        "sampler_bus": ground_wire,
        "middle": site("XDRV.vss", "middle"),
        "right": site("XDRV.vss", "right"),
    }),
    ...
],
requires_from_parent = [
    connect("vss", all_sites = True),
    ...
],
```

Here `ground_wire` lands on the driver's left site and the other two blocks.
Omit `sampler_bus` and feeding every remaining export can still leave the track
connected to ground only through XDRV. The sampler and array are loads. Adding
the mandatory track export as shown above covers the left site. Another solution
is to join the track to a mandatory feed with parent metal. Preserve ordinary
connectivity in both drawings. This is a proposed contract test, not a claim
about the electrical performance of the probe.
