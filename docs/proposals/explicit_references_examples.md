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
a row name and `"X"` is its cell pattern.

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
    place_rows([cells("preamp", "X")])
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
