# Layout

A block's layout generator draws its layout with a `Layout`, which holds the
block's schematic: sizes come from the schematic, every shape carries the
net it belongs to, and `finish` checks the connections before DRC and LVS
run. The result is a `Cell`: data (`ic/ledare/layout/cell.proto`), which
the framework writes to GDS.

```python
@layout(schematic=inverter)
def inverter_layout(p: InverterParams, layout: Layout) -> None:
    layout.rows(
        """
        tap vdd
        MP
        MN
        tap vss
        """
    )
```

There are four ways to draw, from the most to the least automatic. A
block can mix them.

| | For | How |
|---|---|---|
| `layout.rows(picture)` | Transistors: amplifiers, comparators, mirrors, logic-like cells | A picture of rows; placement and routing by net are automatic |
| `layout.instance`, `side_by_side`, `connect` | Blocks made of blocks | Place the blocks' cells, join their pins by net |
| `layout.resistors`, `layout.capacitor` | PDK resistors and MIM capacitors | Drawn at their sizes; placed and wired by the generator |
| `layout.add`, `via`, `wire`, `column`, `route`, `pin` | Anything else: arrays, special wiring | Rectangles on named layers, in nm |

[layout_coverage.md](layout_coverage.md) sets the analog layout techniques
that designers use (common centroid, dummies, guard rings, ...) against
what these four ways can express, and how each can be checked.

## Rows

A picture lists rows from the top of the layout down:

```text
tap vdd
M7 M5 | M6 M8
M9    | M10
M3    | M4
M1    | M2
M0    | M0
tap vss
```

* A row of transistors names schematic devices, left to right. A device's
  fingers (fingers × multiplier) are split evenly between all its names in
  the picture: `M1 M2 M2 M1` interdigitates two devices.
* Neighbouring transistors share diffusion where their facing ends are on
  the same net and their fingers are of one width; each is turned to make
  that happen as often as possible. Neighbours of different widths each
  get a diffusion region of their own, with a gap between them, even where
  their facing ends are on one net.
* `|` is the axis of a symmetric layout: each half is drawn from its own
  transistors and the right one mirrored, so names at mirrored places are
  pairs, of one size, or the same device (`M0 | M0`). Mirroring
  maps nets too (M1's drain to M2's), and the routing follows it, so that
  the two sides get the same parasitics. The schematic's symmetric and
  matched pairs must be mirrored, and every pair of different transistors
  that the picture mirrors must be one of them, so that its parasitics are
  checked: symmetric pairs if they are a symmetry of the circuit (with the
  pairs of other parts that it needs, which the error names), and matched
  pairs (`matched=` in `@schematic`) if they are mirrored only to match
  them, as a current mirror load is, whose diode is on one side.
* `tap <net>` is a row of taps for the transistors whose bulk is `<net>`:
  substrate taps for NMOS, well taps for PMOS. Every transistor row needs
  one within the PDK's latch-up distance: in its well for PMOS, and without
  a well between them for NMOS. A well tap row needs a PMOS row in its well.
  A well joins the bulks of the rows in it, so PMOS rows on different bulk
  nets need a row outside wells between them; NMOS rows are all on the
  substrate, one net.
* `#` starts a comment.

Each transistor row has its sources and drains on one side and its gates
on the other, and the rows are turned so that each net is joined in as few
places as possible (or the next fewest, where the straps in a channel would
cross each other's tracks). Between rows are channels of horizontal `m2`
tracks; straps on `m1` join each terminal to its net's track, or straight
to the rail of a neighbouring tap row. A net that is in more than one place
gets a vertical `m3` column joining its tracks and rails. Every port gets a
column over the whole height of the cell, which is its pin (one, if the
net crosses the axis; see below).

`layout.describe()` shows the plan, and the errors `finish` raises end
with it. For the StrongARM on GF180MCU (some columns left out):

```text
    tracks: outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X)
ntap vdd
    tracks: M1.d M10.d outn(L) outp(R)
pmos M9x1 M7x1 M5x1 | mirrored (sources and drains up)
    tracks: outn(R) outp(L) | clk
nmos M3x1 | mirrored (sources and drains down)
    tracks: outn(L) outp(R) | M1.d M10.d | tail
nmos M1x6 | mirrored (sources and drains up)
    tracks: clk inn inp
nmos M0x1 | mirrored (sources and drains down)
    tracks: tail
ptap vss
column M1.d at x = -2.48 um
column M10.d at x = 2.48 um
column clk at x = 0 um
...
column outn(L) at x = -0.89 um
column outn(R) at x = 1.45 um
...
column vdd at x = -3.92, 3.92 um
```

Rows are listed from the top. A transistor row shows its places (`M1x6`:
six fingers of M1 in one place), only the left half's if it is mirrored,
and which way it is turned. A `tracks:` line is the channel between the
rows above and below it (the first, above the top row): the nets on its
`m2` tracks from the top track down, `|` between tracks, and nets on one
track side by side. A `column` line gives the x of a net's `m3` columns.
Nets without a name in the schematic are named after a terminal on them
(`M1.d`).

In a symmetric layout, a net with terminals on both sides of the axis whose
mirror image is another net (the outputs of a cross-coupled latch) is routed
on each side separately, `outn(L)` and `outn(R)`, and its two columns are
joined in the channel above the rows, where it crosses its image (`outn(X)`
and `outp(X)`) on four `m2` tracks, above any others there. One net runs on
the lowest track from its left column, steps up to the second just short
of the axis and crosses it there to its right column; the other does the
same turned half a turn, from its right column on the highest track down
to the third and across. Each also runs on the other's tracks from its
columns towards the axis, so that each side's column meets the tracks its
image's does, and the lowest and highest tracks are mirror images. Two nets
that swap sides can't be mirror images where they cross the axis, but they
cross it only on the middle two tracks, which are each other's image turned
half a turn, so the two get the same parasitics (see
[decisions.md](decisions.md)); apart from nets with no image (see below),
the crossings are the only place where the layout isn't symmetric. Each
pair of such nets has four tracks of its own, the pairs one above the
other. If the net is a port, only one of its two columns is its pin, over
the whole height of the cell: the left one of the net whose name comes
first (`outn(L)`), and the right one of its image (`outp(R)`), so that the
pins are mirror images; the other column reaches only from the channels
it joins to the crossing. A net on both sides whose image is on one side
only, because its other terminals are in a row that isn't mirrored, has
nothing to cross: one track (`net(X)`) joins its two columns, both pins if
it is a port.

`layout.rows` returns what it drew, and where (`DrawnRows`), in nm in the
cell's coordinates, so that a block can draw beside its rows without
reading their pins back out of the cell:

* `bbox`: the extent of the rows' shapes.
* `column(net)`: the x of the net's `m3` columns, from the left;
  `column("outn", "L")` for one side of a net routed on each side of the
  axis. `columns` has every segment's.
* `full`: the segments whose columns span the cell's height, the ports'
  pins (of a port that crosses its image, the pinned side's) and the
  columns of ports' twins. The others span only the channels and rails
  they join.
* `tracks`: the y of each segment's `m2` track centre, by channel, from 0
  above the top row down, and segment. A crossing's tracks are left out.
* `channels`: by channel, numbered as in `tracks`, the y of its track
  indices from the bottom up, the crossings' included.
* `description`: what `describe()` shows.

Limits, for now:

* Rows draw only core (thin-oxide) transistors.
* A picture has at most 12 rows of transistors.
* A tap row must be the bulk net of NMOS or of PMOS transistors in the
  picture. PMOS rows next to each other (or to well tap rows) are in one
  well, so they share its bulk net, and all NMOS transistors share the
  substrate's.
* A net whose terminals mirror to more than one net, such as a current
  mirror's gates when the diode is on one side (a five-transistor OTA's
  load, `M3 | M4`), has no image, and neither have the nets it would mirror
  to: those nets are routed as they come, and `describe()` lists them as
  "not mirrored". The transistors are still mirror images where both halves
  share diffusion alike, as a mirror load's do. So that the nets with images
  still have the same around them on both sides, two such nets that the
  picture mirrors only to each other (and to themselves) are twins, which
  `describe()` names (the OTA's `x` and `out`): their columns are mirror
  images, both as tall as either needs, or as the cell if one is a port, and
  so are their tracks, each reaching as far as the other's image, and in a
  channel where only one has terminals, the other has a track there from its
  column. Where twins' tracks in a channel would overlap (each has a
  terminal on the other's side), they are at different heights, each across
  both sides as far as either reaches, and if their straps there all come
  from one row, next to it. The columns of other such nets (a net that would
  mirror to two others, and those two) go where their terminals are, but
  their tracks too reach across both sides, and if their straps there all
  come from one row, keep beyond the tracks of nets with images, away from
  it. Such tracks' straps, though, end at different heights where their
  images' don't, so the nets with images beside them may differ by up to
  about the symmetry test's tolerance. And the straps come first: where a
  strap from below meets another net's from above, the one from below has
  the lower track; of the tracks kept low (overlapping twins' whose straps
  come from below, other such nets' whose straps come from above), the
  others, and the tracks kept high, a track is below one of a group before
  its own only where the straps put it, directly or through other tracks,
  below a track of that group or of one before it. Nothing mirrors such a
  net's column: it can stand beside one net of a mirrored pair's columns
  and not the other's, which can break the pair's symmetry many times over
  (with a mirrored pair at the ends of `no_twins`' row, `x`'s column beside
  `m`'s and not `o`'s made their capacitances to `x` differ by 25 times the
  tolerance on GF180MCU). Keeping columns a few pitches apart barely helps:
  a port's column runs the whole height, as its pin, and its field reaches
  far (see `decisions.md`). Make nets with images whose columns would pass
  such nets' columns or tracks internal where they can be, so that their
  columns stay in their rows (in `rows_check_test`'s `above_no_twins`,
  making `c` and `e` internal took the worst difference from 0.38 and 0.47
  of the tolerance to 0.12 and 0.06, on SKY130 and GF180MCU), and check the
  layout's symmetry.
* `rows` draws one picture per cell, centred on x = 0.
* A channel whose straps from above and below must cross each other's tracks
  both ways round, however the rows are turned, is an error; reorder the
  rows or the transistors in them.

## Blocks of blocks

```python
@layout(schematic=buffer)
def buffer_layout(p: BufferParams, layout: Layout) -> None:
    layout.side_by_side(
        layout.instance("X1", inverter_layout),
        layout.instance("X2", inverter_layout),
    )
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
```

* `instance(name, generator)` places the layout of schematic instance
  `name`, made by `generator` from the parameters the schematic gave it.
  Move it with `move`, `place` and `orient`.
* `side_by_side(*instances)` places them left to right, bottoms level, as
  close as the rules between their shapes allow (e.g. their wells' space).
* `connect(net)` joins the instances' pins on `net` with a horizontal `m4`
  wire across them, at the lowest height clear of everything drawn so far
  (by the rules' spaces, from shapes of its own net too unless it joins
  them), with vias down to each. If `net` is a port, the wire spans the cell
  and is its pin. Connect after placing every block and device.

The contract between levels: cells drawn with rows use `m1` to `m3`, with
pins on vertical `m3` columns over their height; `connect` uses `m4` over
them. A cell placed in another is drawn once however often it is used, and
LVS compares each cell with its own subcircuit. A block whose pins are
`connect`'s `m4` wires can't be joined by `connect` one level up yet.

## Resistors and capacitors

```python
@layout(schematic=rc_lowpass)
def rc_lowpass_layout(p: RcLowpassParams, layout: Layout) -> None:
    r = layout.resistors("R")
    pitch = layout.column_pitch()
    x_in = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    x_out = x_in + pitch
    c = layout.capacitor("C")
    c.place(left=x_out + pitch // 2 + c.clearance, bottom=r.bbox.y0)
    x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch // 2)
    layout.route("in", r.terminal("R", "a"), x_in)
    layout.route("out", r.terminal("R", "b"), x_out)
    layout.route("out", c.terminal("C", "a"), x_out)
    layout.route("vss", c.terminal("C", "b"), x_vss)
    layout.route("vss", r.terminal("R", "body"), x_vss)
    for net, x in (("in", x_in), ("out", x_out), ("vss", x_vss)):
        layout.column(net, x)
```

* `resistors(*names)` draws matched resistors of one size side by side,
  each multiplier a strip, with a substrate tap for their body terminal: the
  body net is the substrate's.
* `capacitor(name)` draws a MIM capacitor's multipliers on one bottom
  plate. Its width is along x, as Magic extracts it, so it can't be turned
  by a quarter unless it is square.
* Both return `Devices` at the origin, placed like instances (`move`,
  `orient`, `place`), with their terminals (`terminal(name, "a")`) and the
  space they need around them (`clearance`). `route(net, shape, x)` joins a
  terminal to a `column` of the net at x; `column(net, x)` spans the
  finished cell and is the pin of a port; `wire(net, layer, *points)` draws
  a Manhattan path.
* A capacitor's plates are on the metals a parent's wires use (`m3`/`m4` on
  SKY130, `m4`/`m5` on GF180MCU): `connect` across such a block keeps the
  space its bottom plate needs (1.2 um) and that of wide metal, so it
  needs pins that reach above or below the capacitor.
* On GF180MCU, NDMY over a capacitor's bottom plate keeps the foundry's fill
  out, which DRC would otherwise ask for under a large one (DCF.1a). NDMY
  shapes are 20 µm apart or merged (DE.4): capacitors closer together in a
  block need NDMY over both, and `side_by_side` keeps blocks with it that
  far apart.

See `ic/blocks/rc_lowpass` and `ic/blocks/voltage_divider`.

## Shapes

Coordinates are integer nanometers on the PDK's grid. Layers have the same
names on every PDK, mapped to GDS layers by the PDK's descriptor
(`layout` in `ic/ledare/pdk/<pdk>.textproto`):

| Layer | What |
|---|---|
| `diff`, `tap` | Diffusion of transistors and of taps |
| `poly` | Gates and poly wires |
| `li` | Local interconnect (SKY130 only) |
| `m1` to `m5` | Metals |
| `contact`, `mcon`, `via1` to `via4` | Cuts: diffusion and poly to the first conductor, `li` to `m1`, `m1` to `m2`, ... |
| `nplus`, `pplus`, `nwell`, `npc` | Implants, wells, SKY130's nitride poly cut |
| `resistor`, `capm`, `capm_via`, and markers | Resistor bodies, MIM capacitors' top plates and their cuts, and the PDK's markers around them, which `resistors` and `capacitor` draw |

```python
layout.add("m2", Rect(0, 0, 4000, 280), net="out")
layout.via("out", x=2000, y=140, bottom="m2", top="m3")
layout.wire("out", "m3", (2000, 140), (2000, 3000))
layout.pin("out", "m3", Rect(1860, 0, 2140, 3000))
```

A pin must be on one shape of its net, here the wire. `layout.column("out",
2000)` would draw an `m3` column over the cell's height instead, and make
it the pin.

`Rect.centered`, `grown`, `moved` and `Rect.bounding` help with
arithmetic. `layout.tech` has the PDK's rules (`tech.width("m2")`,
`tech.space("m2")`, `tech.enclosure("m2", "via1")`).

For arrays of passives, `layout.capacitor_unit(name)` draws one of a MIM
capacitor's multipliers on a bottom plate of its own, to place one by one
(see [ic/blocks/cdac](../../blocks/cdac)); a block without transistors
ties its substrate to a net with `layout.substrate_tap`, and keeps the
foundry's fill out of a large area without diffusion with
`layout.exclude_fill` (GF180MCU's NDMY).

## Checks

`finish` (called after the generator returns) checks that every port has a
pin on a shape of its net, every schematic device is drawn with all its
fingers, every instance is placed, shapes and placements are on the PDK's
grid, and that the shapes connect as their nets say: a short names both nets
and where they touch, an open names the net and its pieces, and taps of two
nets in one n-well or in the substrate short the nets through it. Blocks
placed in the cell are checked with it, their own nets named by their path
(`X1/n3`). These checks take milliseconds; DRC and LVS
(`:<block>_<pdk>_drc`, `_lvs`) are what decides.

## When a layout fails

`bazel build //ic/blocks/<block>:<block>_<pdk>_layout` runs the generator
and shows a `LayoutError` with its traceback.

* Raised while drawing, by `rows`, `instance`, `connect` and the like, it
  says what the call can't do, e.g. for a picture, by its line: ``line 4:
  no `tap vss` row reaches these NMOS transistors' bulk without crossing a
  well``.
* Raised by `finish`, it lists every problem: ports without pins, devices
  with the wrong number of fingers, unplaced instances, pins off their
  net's shapes; once those are fixed, shorts (`a and y are shorted: m1
  (...)-(...) um (a) touches m1 (...)-(...) um (y)`) and opens (`y is in 2
  unconnected pieces, e.g. at ...`). Coordinates are in um, in the cell's
  frame (rows are centred on x = 0). After the problems comes the rows'
  plan, as `describe()` prints it, to tell which row, track or column is
  where. A layout that `finish` rejects has no GDS, so it can't be
  rendered either.

Once it is drawn, `bazel test` the block's `_drc` and `_lvs` targets. The
DRC test prints the violations by rule, and its outputs
(`bazel-testlogs/ic/blocks/<block>/<block>_<pdk>_drc/test.outputs/`) have
the report; on GF180MCU, KLayout's `drc/drc.lyrdb` has where each violation
is. The LVS test prints netgen's verdict, with its report, `lvs.report`, in
its outputs. To see where shapes are, render the layout (below).

## Looking at a layout

```sh
bazel build //ic/blocks/strongarm:strongarm_sky130A_render
# bazel-bin/ic/blocks/strongarm/strongarm_sky130A.png
```

See [writing_a_block.md](writing_a_block.md#looking-at-a-layout) for
zooming in.

## Changing what layout code draws

Golden files pin every block's layout and the rows engine's pictures, so
that a change meant to draw the same (a refactor of the rows engine, a
port) shows that it does, and one meant to draw something else shows which
layouts it changes:

* `<block>_layout_golden.textproto` in each block's package, checked by
  `:<block>_layout_golden`: the block's layout on every PDK of its
  parameters, with the cells of the blocks it places, and variants of its
  sizes, each `ledare.MosfetSize` field with one more finger, twice the
  fingers (each half as wide), fingers 3/2 and 2/3 as wide, twice the
  length or twice the multiplier (see `ic/ledare/layout/block_golden.py`);
  a block without MosfetSize fields has no variants;
* `ic/ledare/layout/rows/golden.textproto`, checked by
  `//ic/ledare/layout/rows:golden_test`: on every PDK, the nine pictures of
  `rows/testing.py`, with their ports and without, the eight that can't be
  laid out, and 400 random pictures from fixed seeds (see
  `rows/golden_test.py`).

The tests' other pictures and layouts aren't pinned: the pictures that the
rows engine's tests draw inline; the layouts of `rows_check_test.py`,
`layout_test.py`, `hierarchy_test.py` and `check_test.py`, some with tap
rows between rows of transistors, or NMOS below their substrate tap, which
no pinned picture has; and the resistors, capacitors and via stacks of
`passives_test.py`, `passives_check_test.py` and `primitives_test.py`. A
change meant to draw the same compares what those draw before and after
it, as well as running the golden tests (see "The rows engine's golden
test" in [decisions.md](decisions.md)).

An entry is the SHA-256 of a layout's canonical form (`Drawing` in
`ic/ledare/layout/golden.proto`: every cell's shapes, pins and placements,
sorted, what was drawn of each device and the bounding box), with its
numbers of shapes, pins and cells and its bounding box beside it, and the
SHA-256 of the rows' description (`describe()`); or, if it can't be drawn,
the error, word for word. A block's cells are named after the hash of its
schematic's circuit, and the names are part of what is drawn, so a change
to a block's schematic changes its entries even if it draws the same
shapes. The tests take seconds. One that fails names each entry that
changed and how: which of those facts changed, or that the drawing or only
the description differs, or how the error changed. It also writes the
golden file that `--update` would write, with every error in full, to
`bazel-testlogs/<package>/<test>/test.outputs/`.

After a change to what is drawn, or to a block's parameters (such as
adopting a sweep's variant), update every golden file and commit them with
the change, so that its diff shows which layouts changed. A change that
rewords the description and draws the same changes only the entries'
`description_sha256`, so its diff shows that nothing drawn changed (but for
an entry that `Layout.finish` fails, whose error ends with the
description; none does yet):

```sh
bazel run //ic/ledare/layout:golden_update
```

(`bazel run //ic/blocks/ota:ota_layout_golden -- --update` updates one.)
Either writes a golden file that a merge left conflicts in anew, from what
the merged code draws. To see which shapes changed, write each entry's
Drawing as a textproto without the change and with it, and diff them; a
dump has a shape, pin or placement per line, so the diff shows each one
that changed whole, with its layer and net:

```sh
bazel run //ic/ledare/layout/rows:golden_test -- --dump=scratch/before
# ... with the change:
bazel run //ic/ledare/layout/rows:golden_test -- --dump=scratch/after
diff -r scratch/before scratch/after
```

## Adding a PDK

1. Fill in the PDK's descriptor (`ic/ledare/pdk/pdk.proto`) from its
   signoff rules, with the rule names in comments: the `layout` section
   (`LayoutRules`, with the `resistors` and `capacitors` layouts of its
   resistor and capacitor classes) and `source_drain`.
2. Add the PDK to the layout tests, which list the PDKs they run on: the
   three `for pdk in [...]` loops in `ic/ledare/layout/BUILD.bazel`
   (`check_test_<pdk>`, `rows_check_test_<pdk>` and
   `passives_check_test_<pdk>`), the PDK tuples of `tech_test`,
   `primitives_test`, `passives_test`, `hierarchy_test`, `layout_test` and
   `source_drain_test`, with its descriptor in their `deps`, and the rows
   engine's tests' `PDKS` in `ic/ledare/layout/rows/testing.py`, with its
   descriptor in the `deps` of the `testing` target there.
3. Run `//ic/ledare/layout/...`: on the new PDK, the tests draw rows of
   every kind, via stacks, resistors and capacitors and check them with its
   DRC decks and LVS, and check that DRC, LVS and extraction catch what they
   should. `//ic/ledare/layout/rows:golden_test` fails until step 4: it
   draws the rows engine's pictures on the new PDK, which its golden file
   doesn't have yet.
4. Update the golden files (see
   [Changing what layout code draws](#changing-what-layout-code-draws)),
   which then pin the rows engine's pictures on the new PDK too.
