# ASCII schematic syntax

A drawing is text in which elements are connected by wires. The parser
(`ledare/schematic/parser`) finds which pin of which element is on which net;
sizes and device types come from the parts beside the drawing, a `.schi` file's
`parts` ([schematic_format.md, Parts](schematic_format.md#parts)) or a bench
fixture's elements ([bench_format.md, Fixtures](bench_format.md#fixtures)), not
the drawing.

```text
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
```

## Elements

An element name starts with an upper-case letter and continues with upper-case
letters and digits: `MP`, `R1`, `X2`. Each element appears once. A wire that
ends next to a name, in any of the eight directions, connects to the element.

## Wires

| Characters | Meaning |
| -- | -- |
| `-` | Horizontal wire |
| `\|` | Vertical wire |
| `/`, `\` | Diagonal wires |
| `*` | Junction: connects everything around it |
| `+` | Crossing of a horizontal and a vertical wire, not connected |
| `x` | Crossing of two diagonal wires, not connected |

## Nets

`[name]` labels a net. All labels with the same name are the same net, and a net
cannot have two different names. Net names are letters and digits. A block's
ports are labeled nets.

Brackets are junctions, so labels must not touch each other: write `[a] [b]`,
not `[a][b]`, which would connect the two nets (an error, since a net cannot
have two names).

Nets without a label get a name from the alphabetically first pin on them, for
example `MP.d`.

A net reaches two pins at least, unless it is a port. A pin on an unlabelled net
that no other pin is on is an error, with its line and column, in a testbench's
drawing too. So is a label on one pin that is no port, in a block's drawing,
which the schematic's build refuses, naming the nearest net, as it is often a
mistyped name; a testbench may label a node on one pin, to read it. A drawing
can't leave a pin open; a schematic that must is a script, with `no_connect()`
([Schematic scripts](schematic_scripts.md#nets)). A port that no pin is on, as a
substrate that only the layout taps, is declared so with its port,
`ground("vss", no_connect=True)`.

## Pins

Pins are identified by lower-case labels:

- **Next to the name**: `gMPb` labels the pins `g` (left) and `b` (right).
- **Above or below the name**, or diagonally next to it: the `s` and `d` above.
- **In a pin list** directly after the name: `X1(a y vdd vss)`. Each label
  connects to the wire that touches it from above or below.

A pin list label in brackets is also a net label: `X1(a y [vdd] [vss])` puts pin
`vdd` on net `vdd` and pin `vss` on net `vss`, with no wires. This only works
where the pin and the net have the same name, as supplies and ports passed down
usually do; other connections are drawn. As a net's name does, a bracketed label
takes digits after its first letter, `X1([top] [b0] [b1])`, where a pin's label
alone, beside a name or in a pin list, is lower-case letters. A two-inverter
buffer:

```text
X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
       |                     |
       *-------[mid]---------*
```

Like other net labels, the brackets are junctions, so a wire touching `[vdd]` is
on net `vdd`, and labels in a pin list must be separated by spaces. A lone `x`
is a crossing, so a pin named `x` can only be in a pin list as `[x]`.

Pin labels must be names of the element's pins. A label belongs to exactly one
element. Connections without a label fill the element's pins in order, which is
only unambiguous for two-terminal elements; label the pins of everything else. A
diode's pins are `a`, its anode, and `c`, its cathode, in that order; label them
too, as the order in which the parser finds a wire says nothing of a diode's
polarity:

```text
[g]---cD1a---[vss]
```

Letters only connect to each other horizontally, as parts of one word. Labels
touching vertically or diagonally are separate, so a compact symbol like the
MOSFETs above does not short its pins, and neither do pin lists on adjacent
lines, brackets included. To connect two labels, draw a wire.

## Errors

Errors give the line and column, for example a wire character the parser doesn't
know, an unmatched bracket, a pin label next to no element, or an element with
more connections than pins.
