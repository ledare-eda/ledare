# Legacy ASCII schematic syntax (benches)

A drawing is text in which elements are connected by wires. The parser
(`ledare/schematic/parser`) finds which pin of which element is on which net;
element kinds and values come from the bench fixture's `elements` beside the
drawing ([bench_format.md, Fixtures](bench_format.md#fixtures)), not the
drawing.

Drawn block schematics (`.schi` files) no longer use ASCII drawings; they use
explicit integer-grid geometry (`at`, `wires`, `labels`, and `symbol`) described
in [schematic_format.md](schematic_format.md) and
[schematic_symbols.md](schematic_symbols.md). This syntax remains only for
legacy `.bench` fixtures.

```text
   [vdd]     [in]     [out]
     |        |         |
     p        p         a
    VDD      VIN        CL
     n        n         b
     |        |         |
   [vss]    [vss]     [vss]

      DUT(a y [vdd] [vss])
          | |
       [in] [out]
```

## Elements

An element name starts with an upper-case letter and continues with upper-case
letters and digits: `DUT`, `VDD`, `CL`, `XDRIVER`. Each element appears once. A
wire that ends next to a name, in any of the eight directions, connects to the
element.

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
cannot have two different names. Net names are letters and digits. A fixture
declares no ports of its own; it names its reference ground net with
`ground = "<net>"` (for example `ground = "vss"`), which must appear as a
labelled net in the drawing.

Brackets are junctions, so labels must not touch each other: write `[a] [b]`,
not `[a][b]`, which would connect the two nets (an error, since a net cannot
have two names).

Nets without a label get a name from the alphabetically first pin on them, for
example `CL.a`.

Every pin of every element in the fixture (including every port of `DUT`) must
be connected in the drawing; omitting a pin fails bench validation. A pin on an
unlabelled net that no other pin is on is an error, with its line and column. A
fixture may label a single-pin node — such as an unloaded output probe `[out]`
on `DUT` — so that a measurement can read its voltage.

## Pins

Pins are identified by lower-case labels:

- **Next to the name**: `pVINn` labels the pins `p` (left) and `n` (right).
- **Above or below the name**, or diagonally next to it: `p` and `n` on `VDD`
  and `VIN`, and `a` and `b` on `CL` above.
- **In a pin list** directly after the name: `DUT(a y vdd vss)`. Each label
  connects to the wire that touches it from above or below.

A pin list label in brackets is also a net label: `DUT(a y [vdd] [vss])` puts
pin `vdd` on net `vdd` and pin `vss` on net `vss`, with no wires. This only
works where the pin and the net have the same name, as supplies usually do;
other connections are drawn. As a net's name does, a bracketed label takes
digits after its first letter, `DUT([top] [b0] [b1])`, where a pin's label
alone, beside a name or in a pin list, is lower-case letters. A driver feeding
`DUT`:

```text
XDRIVER(a y [vdd] [vss])
        | |
        | *---[in]
        |
        [insource]

DUT(a y [vdd] [vss])
    | |
 [in] [out]
```

Like other net labels, the brackets are junctions, so a wire touching `[vdd]` is
on net `vdd`, and labels in a pin list must be separated by spaces. A lone `x`
is a crossing, so a pin named `x` can only be in a pin list as `[x]`.

Pin labels must be names of the element's pins. A label belongs to exactly one
element. Connections without a label fill the element's pins in order, which is
only unambiguous for symmetric two-terminal passives (`resistor`, `capacitor`,
`inductor`); label the pins of polarized sources (`p`, `n`) and `DUT` /
`driver(...)` instances explicitly, as wire order says nothing of polarity:

```text
[vdd]---pVDDn---[vss]
```

Alphanumeric cells connect only horizontally, as parts of one word, and pin-list
brackets (`[vdd]` inside `DUT(...)`) stay separate vertically and diagonally
from neighboring alphanumeric and bracket cells, so a compact element like
`pVDDn` does not short its pins and pin lists on adjacent lines stay separate. A
standalone `[net]` label's `[` and `]` brackets, by contrast, connect
horizontally, vertically, and diagonally to any adjacent standalone bracket or
alphanumeric cell of another label (including the name inside a pin-list label
such as `DUT([a])`), so keep whitespace around standalone `[net]` labels. To
connect two separate labels, draw a wire.

## Errors

Errors give the line and column, for example a wire character the parser doesn't
know, an unmatched bracket, a pin label next to no element, or an element with
more connections than pins.
