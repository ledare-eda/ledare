<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Worked examples of explicit references

These are proposed rewrites for [review](explicit_references.md). The current
readers take the linked originals. Follow `out` from the filter's output
terminal to the bench and then into a result. The second example uses actual
terminals in a script, where taking the net from an enclosing wire would fail.

## RC low-pass filter

### Schematic

Compare the [drawing](../../blocks/rc_lowpass/rc_lowpass.schi). In the symbol,
`port("out")` selects the declared output. In the wire, the same reference
attaches its flag. `pin("R.b")` selects the resistor's other end. The net name
stays the same on both pieces of wire.

```python
schematic(
    ports = [
        inp("in", at = (4, 6)),
        out("out", at = (16, 6)),
        ground("vss"),
    ],
    symbol = box(
        left = [port("in")],
        right = [port("out")],
        bottom = [port("vss")],
        label = "RC",
    ),
    parts = {
        "R": resistor("poly_high", l = p().r_length, at = (8, 6), flip = True, turn = 90),
        "C": capacitor("mim", w = p().c_width, l = p().c_length, at = (13, 10)),
    },
    wires = [
        wire(net("in"), [port("in"), pin("R.a")]),
        wire(net("out"), [pin("R.b"), port("out")]),
        wire(net("out"), [pin("C.a"), y(6)]),
    ],
    labels = [
        label(net("vss"), at = pin("R.body")),
        label(net("vss"), at = pin("C.b")),
    ],
    doc = "A first-order RC low-pass filter.",
)
```

### Stick

Compare the [layout](../../blocks/rc_lowpass/rc_lowpass.stk). First apply
[physical interfaces](physical_interface.md) by moving the three whole-column
exports into one interface. Then apply the reference changes. The example makes
no additional promises about edge access. The strings in the two row patterns
still use the pattern grammar. The key of `turned` selects a part. Both straps
on `out` keep their original order and layers.

```python
top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]
pin_width = {"gf180mcuD": None, "sky130A": 330}[pdk()]

layout(
    interface = interface(
        ports = [
            expose(port("in"), in_pin),
            expose(port("out"), out_pin),
            expose(port("vss"), vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                vss_pin := column(net("vss"), min_width = pin_width, to = ["top", "bottom"]),
                in_pin := column(net("in"), min_width = pin_width, to = ["top", "bottom"]),
                left_end(cap, r, body),
                right_end(cap, r, body),
                out_pin := column(net("out"), min_width = pin_width, to = ["top", "bottom"]),
            ],
            rows = [
                cap := capacitors("C", contacts = "left"),
                r := resistors("R", body := rail(net("vss"), vss_pin), tap = "down", turned = {part("R"): 90}),
            ],
            straps = [
                strap(net("vss"), vss_pin, contacts(cap), layer = top),
                strap(net("out"), contacts(cap), out_pin, layer = top),
                strap(net("in"), in_pin, contacts(r)),
                strap(net("out"), contacts(r), out_pin),
            ],
        ),
    ],
)
```

### Bench

Compare the [bench](../../blocks/rc_lowpass/rc_lowpass.bench). Here `net("out")`
is the fixture net. Its attachment to `pin("DUT.out")` connects it to the block.
The two could have different names. The
[response schema](../../ledare/spec/measurements/library/low_pass_response.proto)
asks for a net and a voltage source. Both measurements use the same source.

```python
passband = p().target_cutoff / 100

unloaded = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 6)),
        "VIN": vsource(q("0 V"), ac = q("1 V"), at = (4, 10)),
    },
    wires = [
        wire(net("in"), [pin("VIN.p"), pin("DUT.in")]),
        wire(net("out"), [pin("DUT.out"), (21, 6)]),
    ],
    labels = [
        label(net("in"), at = (9, 6), side = "top"),
        label(net("out"), at = (21, 6), side = "right"),
        label(net("vss"), at = pin("VIN.n")),
        label(net("vss"), at = pin("DUT.vss")),
    ],
    doc = "The filter's input driven by a source of 0 V and 1 V of AC, its output unloaded.",
)

bench(
    measurements = {
        "response": low_pass_response(
            unloaded,
            output = net("out"),
            source = source("VIN"),
            start = passband,
            stop = p().target_cutoff * 100,
            per_decade = 50,
            doc = """
                The response from in to out, from a hundredth of the target cutoff to a hundred
                times it, 50 points a decade: its gain at a hundredth of the cutoff, the passband's,
                and where it has fallen 3 dB from there, the cutoff.
            """,
        ),
        "input_capacitance": input_capacitance(
            unloaded,
            source = source("VIN"),
            frequency = passband,
            doc = """
                The capacitance that the filter's input presents to what drives it, from the current
                into it at a hundredth of the target cutoff, where it is the capacitor's, with the
                wiring's, through the resistor: what a driver charges every time that it moves the
                input.
            """,
        ),
    },
)
```

### Spec

Keep the [complete spec](../../blocks/rc_lowpass/rc_lowpass.spec) unchanged. Its
measurement handles and result fields already identify their objects. For
example, the cutoff test binds the following two handles.

```python
measures = [response := bench().response, capacitance := bench().input_capacitance]
```

Its expressions use `response.bandwidth`, `response.gain` and
`capacitance.capacitance`. The PDK table key in `pdk().capacitor_classes["mim"]`
stays a string. Renaming just the fixture net would require changing the bench's
wires, label and measurement argument. The DUT pin, spec and circuit would stay
unchanged.

## Procedural supply wrapper

Compare the
[procedural example](physical_interface_examples.md#procedural-supply-wrapper).
The script needs a spelling for its generated via names, a net for each contact
lookup and a logical port for each exposure. A helper argument named `net` or a
loop variable named `pin` could hide a constructor. Call them `name` and
`contact`. Keep the actual terminals returned by `contacts`. Here `"preamp"` is
a row name and `part("X")` selects its only child.

```python
def _join_supply(name, direction):
    pins = contacts("preamp", net(name))
    vias = []
    for k, contact in enumerate(pins):
        v = via("%s_via_%d" % (name, k), bottom = "m3", top = "m4", cuts = "two_y")
        segment("%s_run_%d" % (name, k), contact, v, layer = "m3", direction = direction)
        vias.append(v)
    track = segment("%s_track" % name, vias[0], vias[1], layer = "m4", direction = "right")
    if direction == "up":
        above(track, bound("preamp"), name = "%s_above" % name)
    else:
        above(bound("preamp"), track, name = "%s_below" % name)
    return track

def layout():
    place_rows([cell("preamp", part("X"))])
    supply = _join_supply("vdd", "up")
    ground = _join_supply("vss", "down")
    return interface(
        landmarks = {
            "supply": midline(supply),
            "ground": midline(ground),
        },
        ports = [
            expose(port("vdd"), supply),
            expose(port("vss"), ground),
            forward(pin("X.inp")),
            forward(pin("X.inn")),
            forward(pin("X.outp")),
            forward(pin("X.outn")),
            forward(pin("X.ibias")),
        ],
    )
```

## Turned capacitor tiles

The [tiled array](../../ledare/tests/tiled_array_test/turned.stk.star) places
two units of CL at different angles. A wrapper places a unit of CU and turns the
whole tile. These excerpts show the row declarations and leave out routing and
exports.

```python
def unit(capacitor, turn, copy = 0):
    turns = {capacitor: turn} if turn else {}
    place_rows([
        capacitor_units("u", capacitor.name, legs = "down", turned = turns),
    ])
    # Route this unit and return its interface.

def wrap(capacitor, turn):
    tile = subcell(unit, capacitor, turn)
    place_rows([cell("v", tile, turned = 90)])
    # Expose the cut ports using the tile's access sites.

def layout():
    tiles = [
        ("l0", subcell(unit, part("CL"), 90)),
        ("l1", subcell(unit, part("CL"), 270)),
        ("wu", subcell(wrap, part("CU"), 0)),
        # Other tiles omitted.
    ]
    rows = [cell(name, tile) for name, tile in tiles]
    # Add the tie, place the rows with their gaps and route the array.
```

In `unit`, `capacitor_units` reads a row pattern, so it needs the spelling
`capacitor.name`. The angle dictionary selects a part, so its key is `capacitor`
itself. The wrapper can pass that same reference on to another private call. Its
90-degree turn affects placement of the finished tile. The
[call identity rules](explicit_references.md#passing-circuit-references-to-private-subcells)
give the two CL cuts distinct names even though both select the same device.
Where two units have identical arguments, retain the fixture's `copy` argument
to distinguish them.

## A StrongARM look

Compare the [slow-corner query](../looks.md#quick-start). Its test still comes
from the spec. The columns read fixture nets. The exported table still has the
voltage columns `v(clk)`, `v(outp)` and `v(outn)`.

```python
look(
    queries = {
        "slow": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = """
                The decisions at ss, 125 degC and a common mode of 0.8 of the supply, as the check
                simulated them.
            """,
        ),
    },
)
```

## Five checks against larger blocks

These examples focus on what changes at the point of use. For the trial I
rewrote reference arguments in the full StrongARM schematic and Stick file, DAC
comparator schematic script and Stick file, double-tail script and fully
differential OTA bench. I applied the reference changes separately to the
proposed physical interface version of the DAC comparator below. Stripping the
wrappers, restoring each join's net from its owner and undoing the local rename
gave the original Python syntax trees in all seven cases. This checks the
sampled source transformations. It does not validate the proposed grammar,
Starlark types or resulting drawings. The trial kept legacy exports on the
existing layouts to isolate the reference changes.

### StrongARM

A drain name follows a particularly revealing path through the
[schematic](../../blocks/strongarm/strongarm.schi). These excerpts give the net
three roles. The first wire also addresses the drain itself.

```python
wire(net("M1.d"), [pin("M3.s"), pin("M1.d")])
wire(net("M1.d"), [pin("MD9.d"), (25, 22)])
dummy_switch(
    part("MD9"),
    switch = part("M9"),
    node = net("M1.d"),
    ratio = p().internal_dummy_switches,
)
```

In [Stick](../../blocks/strongarm/strongarm.stk) the same net appears in a track
and a reflection. The column labels refer to actual layout objects. The two
dictionaries specify corresponding electrical and physical objects.

```python
wire(net("M1.d"), m1d_trunk, contacts(latch))
mirror_x(
    nets = {net("M1.d"): net("M10.d"), net("inp"): net("inn"), net("outp"): net("outn")},
    columns = {
        vss_left: vss_right,
        clkb_left: clkb_right,
        vdd_left: vdd_right,
        m1d_trunk: m10d_trunk,
        m1d_land: m10d_land,
        clk_left: clk_right,
        outp_gates: outn_gates,
        outn: outp,
        inp: inn,
        clk: clk,
        tail_trunk: tail_trunk,
    },
    when = three_levels,
)
```

The trial removed 30 repeated join arguments in this layout. A conditional cut
choice still belongs to exactly one join, including through `inner`.

```python
wire(
    net("clkb"),
    clkb_left,
    outer(gate(left(pmos)), -1),
    inner(gate(left(pmos), cuts = "one" if gf180 else None)),
    inner(gate(right(pmos), cuts = "one" if gf180 else None)),
    outer(gate(right(pmos)), -1),
    clkb_right,
)
```

### DAC comparator

Compare the [complete assembly](physical_interface_examples.md#dac-comparator)
with the same layout below. Use `cell` for XC and keep the pattern for the two
arrays in `cells`. The `mirrored` list names a part. In `forward_group` the part
selects the child whose group supplies the pins. In `reaches`, `port` and
`port_group` select an individual port and an ordered group on the assembly. The
first positive plate is `b0` on XP and `b0p` on the assembly. The corresponding
negative plate belongs to XN and reaches the same edge as `b0n`.

```python
layout(
    interface = interface(
        ports = [
            forward(pin("XP.top")),
            forward(pin("XN.top")),
            forward_group(part("XP"), "bottom_plates"),
            forward_group(part("XN"), "bottom_plates"),
            forward(pin("XC.clk")),
            forward(pin("XC.clkb")),
            forward(pin("XC.outp")),
            forward(pin("XC.outn")),
            expose(port("vdd"), union(
                run_at_end(supply_run, "left"),
                site(pin("XC.vdd")),
                run_at_end(supply_run, "right"),
            )),
            expose(port("vss"), union(
                run_at_end(ground_run, "left"),
                site(pin("XC.vss")),
                run_at_end(ground_run, "right"),
            )),
        ],
        guarantees = [
            reaches(port("topp"), to = "bottom"),
            reaches(port("topn"), to = "bottom"),
            reaches(port_group("positive"), to = "bottom"),
            reaches(port_group("negative"), to = "bottom"),
            reaches(port("clk"), to = "top"),
            reaches(port("clkb"), to = "top", site = "left"),
            reaches(port("clkb"), to = "top", site = "right"),
            reaches(port("outp"), to = "top"),
            reaches(port("outn"), to = "top"),
            continuable(port("vdd")),
            continuable(port("vss")),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(arrays),
                vss_left := column(net("vss"), over = contact_set(left(arrays), net("vss")), layer = "m2"),
                left_end(comparator),
                right_end(comparator),
                vss_right := column(net("vss"), over = contact_set(right(arrays), net("vss")), layer = "m2"),
                right_end(arrays),
            ],
            rows = [
                comparator := cell(
                    part("XC"),
                    above = [
                        t_vdd := track(
                            supply_run := wire(
                                net("vdd"),
                                contacts(comparator, continues = True),
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                    below = [
                        t_vss := track(
                            ground_run := wire(
                                net("vss"),
                                vss_left,
                                contacts(comparator, continues = True),
                                vss_right,
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
                arrays := cells("XP | XN", mirrored = [part("XP")]),
            ],
            straps = [
                strap(net("vss"), [contacts(left(arrays)), vss_left], layer = "m2"),
                strap(net("vss"), [contacts(right(arrays)), vss_right], layer = "m2"),
            ],
            symmetry = [
                mirror_x(nets = schematic(), columns = {vss_left: vss_right}),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp"))),
        meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn"))),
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

### The double-tail comparator

In the [routing script](../../blocks/double_tail/double_tail.stk.star) both gate
selection and the interface need the input pair. Follow these values from the
first lookup to the two entries of the returned interface.

```python
inputs = matched_nets(net("inp"))
[inp_gate] = gate("input", inputs.a)
[inn_gate] = gate("input", inputs.b)
input_left = access("input_left", inp_gate, layer = "m2", side = "down")
input_tip = junction("input_tip", layer = "m2")
input_wire = segment("input_wire", input_tip, input_left.landing, layer = "m2", direction = "right")
input_right = image(
    "input_right",
    [input_left, input_wire],
    kind = "mirror_x",
    attach = {inp_gate: inn_gate},
    about = (inp_gate, inn_gate),
)
input_ports = [
    expose(port(inputs.a), input_wire),
    expose(port(inputs.b), input_right.counterpart(input_wire)),
]
```

The script also calls `matched_nets(net("fn"))`. Those two nets are internal to
the block. The following lookup is useful for routing either side. An attempt to
expose `port(stages.a)` on the block must fail.

```python
stages = matched_nets(net("fn"))
stage_rows = [("precharge", contacts), ("input", contacts), ("latch_n", gate)]
left = [word(name, stages.a) for name, word in stage_rows]
right = [word(name, stages.b) for name, word in stage_rows]
```

### SAR logic

This small independent example exercises the downstream design's use of names,
dictionary keys and ordering. The route generator wants one track per net
regardless of how many contacts it serves. It needs text only when naming a
route or breaking a tie in the ordering.

```python
def track_inputs(placed):
    by_net = {}
    for contact in placed.pins.values():
        by_net.setdefault(contact.net, []).append(contact)
    supplies = [net("vdd"), net("vss")]
    tracks = []
    for signal in sorted(by_net, key = lambda item: item.name):
        tracks.append((signal, "track_" + signal.name, signal in supplies, by_net[signal]))
    return tracks
```

I replayed both complete procedural programs in Python with stand-ins for
Starlark references, placement and routing. The comparisons covered the ordered
routing calls, including arguments and exports, after mapping references to
their spellings. In the double tail I varied the presence of dummies, room on
the supply rails and the relative gate positions independently. All eight
comparisons agreed. For the SAR I supplied twelve synthetic slices and a
controller with narrow, wide and closely spaced access in separate runs. All
three comparisons agreed, including the case that needed jogs. The
[half-width experiment](explicit_references.md#moving-from-strings-to-references-in-scripts)
shows why changing the consumers of `.net` at the same time matters.

### Fully differential OTA

The [OTA bench](../../blocks/fd_ota/fd_ota.bench) uses the same fixture in these
three measurements. Each fragment is a value in the measurements dictionary with
its documentation omitted. The fixture establishes the scope. The measurement
establishes the role.

```python
operating_point(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    voltages = [net("outp"), net("outn")],
    currents = [source("VDD")],
)
open_loop_response(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    output = net("diff"),
    source = source("VAC"),
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
)
broken_loop_gain(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    broken_at = pin("DUT/M11.g"),
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
)
```

A direct substitution of `pin("VDD.p")` for `source("VDD")` identifies an
endpoint of the right element but fails the source role. A current source in the
fixture is a valid element too. It fails the
[voltage source requirement](../../ledare/spec/measurements/roles.proto). For
the loop break the MOSFET gate is essential. Substituting its net loses the
location of the break.
