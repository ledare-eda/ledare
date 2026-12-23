<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layout

A block's layout is drawn by the Rust drawing program (`ledare/layout/draw/`)
against the block's schematic: sizes come from the schematic, every shape
carries the net it belongs to, and `finish` checks the connections before DRC
and LVS run. The result is a `Cell`: data (`ledare/layout/cell.proto`), which
the framework writes to GDS.

A block's layout is one of two kinds, which its BUILD names: a stick diagram,
`layout = "<block>.stk"`, a text of a block's rows and routing, which may place
its children as cells in rows; or a procedural layout,
`layout = "<block>.stk.star"`, a script that builds the same IR by a program,
for what a diagram can't state. No layout is Python. The framework's build
actions draw a diagram or a script, placing its transistors in named rows or in
frames of rows side by side; its routing is the routing IR, which
[the lowering](lowering.md) sizes and places. The inverter's diagram
(`blocks/inverter/inverter.stk`) is the example that
[writing_a_block.md](writing_a_block.md#layout) walks through. The ways to draw:

|  | For | How |
| -- | -- | -- |
| A stick diagram, which the block's BUILD names, `layout = "<block>.stk"` | The rows and routing of a block, its children placed as cells in rows among them, in a text that people and agents read and write, with no Python of the block's | The diagram ([stick_format.md](stick_format.md)) declares the rows and the routing; the framework's build actions place, expand, lower and finish it ([Drawing a block from its stick diagram](#drawing-a-block-from-its-stick-diagram)) |
| A procedural layout, which the block's BUILD names, `layout = "<block>.stk.star"` | The rows and routing of a block that a diagram can't state, as routes that the sizes choose between, its children placed as cells in rows among them, with no Python of the block's | A Starlark script ([procedural_layouts.md](procedural_layouts.md)) declares the rows with Stick's words, places them, reads them and the PDK's rules, and states the routing IR; the framework's build actions evaluate it and draw it as they draw a diagram's |

[layout_coverage.md](layout_coverage.md) sets the analog layout techniques that
designers use (common centroid, dummies, guard rings, ...) against what these
ways can express, and how each can be checked. This page describes drawing a
block from its stick diagram, the rows, the pins and the edges where a parent
joins them, which hold for every layout, then blocks of blocks, passives,
shapes, checks and golden files.

## Drawing a block from its stick diagram

A leaf block's stick diagram, `<block>.stk` in its package, states its rows and
its routing in the Stick format ([stick_format.md](stick_format.md)). Its BUILD
names it as the block's layout, and the block has no layout code:

```starlark
ledare_block(
    name = "mirror_bank",
    srcs = [...],
    parameters_message = "blocks.mirror_bank.MirrorBankParameters",
    schematic = "mirror_bank.schi",
    layout = "mirror_bank.stk",
    exceptions = "mirror_bank_exceptions.txtpb",
    ...
)
```

A block's layout is its diagram or its procedural layout
([procedural_layouts.md](procedural_layouts.md)), one of them, never Python. A
block draws only what Stick or a script can say; what neither can is a gap of
theirs to close. A parent routes over a block on any of `m1` to `m5`, where the
block's fill gives way under the parent's metal in the parent's layout
([Fill](#fill)); the block states nothing for it.

A diagram places the blocks that its BUILD names in `children`, in rows of
cells, `cells("X1 X2")`
([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)): each instance
as the cell that its block's own layout action drew, found by its module's name,
never drawn again. Its tracks may lie over a cell on any of `m1` to `m5`, where
the child's own shapes are objects of their own that the routing keeps its
spaces from, and land on its pins, which the rows give as contacts; the child's
fill gives way under the parent's metal ([Fill](#fill)). A child's pin that
spans its cell from edge to edge is a rail, which a wire on its layer continues
where it lies across, and a column on its layer where a quarter turn stands it
upright ([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)), as
`tapping_upright` and `subcell_test`'s `cut_upright` continue a turned child's
and a turned subcell's. Ledare's fixtures are `ledare/tests/stick_block_test`'s
`parent_drawn`, a diagram that places the fixture's own diagram block,
`drawn_opened`, its three ports' tracks on m4 over it, each pinned from edge to
edge; `grandparent_drawn`, a diagram that places `parent_drawn` twice side by
side and continues each of its m4 rails from one to the other; and `placing`, a
diagram that places `drawn_railed`, whose source's pin is an m2 rail, four times
in two mirrored rows of cells,
`cells("X1 | X2", mirrored = [part("X1")], turned = [part("X1"), part("X2")])`
above `cells("X3 | X4", mirrored = [part("X3")])`, the upper pair flipped top to
bottom, its tracks over each row on m4, its wires on m2 continuing the cells'
rails, and a track of its own on m2 between the rows, which keeps from the
cells' own m2 more than the gap leaves it on gf180mcuD, so that its lowering
widens the gap between them there and the cells move with their rows
(`placing_widened_test`). Of its sign-off checks, those that read its turned
children's geometry, flattened through each placement, are the tap distance, the
redundant cuts and the contact coverage, its children's diffusion and cuts, on
both PDKs (gf180mcuD's coverage against Ledare's default estimate), and
gf180mcuD's tap contacts, its children's contacts and channels: the well bias
reads the circuit's body connections, wherever a cell stands; the butted taps
read the parent's own fingers and taps, and the guard rings its own rings, of
which it has none; and the source taps find no transistor of its own to measure.
Its child has no matched group either, so the matching test measures nothing of
a turned cell. Children turned a quarter have three fixtures of their own.
`quartered` places `drawn_opened` four times, each alone in a row of cells,
turned 90, turned 270, and mirrored and turned each, its pins m3 bars across
after the turn, which its tracks land on from m4, each to the side of the cell
where its pin stands. `turned_checks` puts the checks that `placing` leaves idle
under turned children (`turned_checks_test`): `matched`, a symmetric pair in a
`minimal_match` group, turned 90 alone in its row, stands by its box's middle on
the axis, not by its own x = 0, and the matching test keeps its gates along its
own y, as its own test measured them, `every gate along y (axes of XM)`; on
gf180mcuD the source taps measure M5, the parent's own transistor whose source
is off its body, against its nearest tap, the turned pair's, and the guard rings
read the turned child right above M6's ring, which leaves its top side no room
for another row of contacts. `capped` places `mim`, a MIM capacitor 5 um wide
and 8 um long, turned a quarter, its pins passed through: its LVS matches, as
netgen compares the child's cell on its own, and Magic reads the flat extraction
with the capacitor 8 um wide and 5 um long, its width along the parent's x,
which the extraction swaps back to its own 5 by 8, as the placements compose its
turn (`capped_turn_test`; see [Checks](#checks)). A tool such as a sweep draws
such a diagram by running the Rust steps as subprocesses through
`DiagramLayout`, drawing its children first by the layouts of the children that
its target declares, and giving their cells to the parent's drawing
(`DiagramLayout`'s `children`, as `child_cells.drawn` draws them), which refuses
a parent drawn without them; `parent_drawn_drawn_golden`,
`grandparent_drawn_drawn_golden` and `placing_drawn_golden` hold such drawings
to the cells that the build drew. Ledare's tests that need a parent of blocks
share `ledare/tests/chain_fixture`'s `chain`, a diagram that places two stages,
each a diagram of two NMOS joined by an internal net, 2 and 1 µm wide, the
second mirrored: their ground rails continued on m1, and a track on m4 over them
for each other net, mid's where the first's output's pin, from its drain up to
its top edge, and the second's input's, from its bottom edge up to its gate,
overlap (`cell_rows_test`). Its `testing` library gives a test what the chain's
build wrote and draws the chain in the test's process, at its parameters or at
others. Its `vias` places the stage under via stacks up to m5, from its ground
rail continued out beside it and from its output's pin continued up above it.
`ledare/tests/passives_fixture` holds blocks of passives, an RC and a diode,
each drawn from its diagram, under diagram parents: two RCs joined over their
capacitors, an RC beside the parent's own resistor, and two diodes, whose
extraction `passives_check_test` reads.

The framework draws the diagram on each of the block's processes, and each
variant's at the variant's own parameters, in four build actions, and a chain of
its own for each of its subcells ([Subcells](#subcells))
(`ledare/layout/stick/diagram.py`):

1. **declarations**: Stick's front end, `stick_declarations`, reads, evaluates
   and checks the diagram in the variant (stick_format.md, "Each variant
   checks"), and writes its rows' declarations and the statements that the rows
   draw by;
2. **rows**: the rows placed from them by `place_rows`
   (`@ledare//ledare/layout/rows:place_rows`), a parent's rows of cells given
   its children's cells;
3. **expand**: Stick's expansion, `stick_expand`, on the rows: the routing IR's
   graph, its statements, the authored physical interface (`authored_interface`,
   including forwarded child sites, abutting edges, landmarks, guarantees, and
   parent requirements), and of its rows of cells, each `meet`'s two sets of
   pins and each `exclude_fill`'s instances and passive devices
   (`Expanded.meets`, `fill_exclusions`);
4. **draw**: the drawing program (`@ledare//ledare/layout/draw:draw`) places the
   rows again, placing a row of cells' cells as instances of its cell, checks
   them against step 2's rows, states the expansion's abutting edges, pin
   positions and statements, lowers the graph once, applies what the lowering
   drew and copies the expansion's fill-mirroring flag onto the cell where the
   expansion says so; then, where the rows stand once lowered, draws and pins a
   copy of each forwarded child site's metal as its port, checks each meet's
   pins touching on the drawn cell (refused at the meet's line where they
   don't), records each fill exclusion, and runs `finish`. `draw` writes the
   finished cell and its GDS (and the other layout files that the block's
   checks, golden, tables and parents read) after `finish` succeeds. On refusal,
   a caller can request diagnostic records.

`bazel build :<block>_<pdk>_stick` shows what the first three wrote, the
expansion as text too (`<block>_<pdk>_stick_expanded.txt`), and
`bazel build :<block>_<pdk>_layout` draws it. An edit of the diagram reruns the
steps whose inputs it changes; the lowering, a CP-SAT solve, runs once for each
declared variant, which a parent places as data, never drawing it again. A
sweep, a standalone golden test or a parent's tool that draws the block at
parameters that no target declares runs the same Rust steps as subprocesses
through `DiagramLayout` (or `ScriptLayout` for a procedural layout), a parent
given the cells of its children, which the tool draws first.

**What the lowering chose** of what the diagram leaves open, each drawing writes
beside its cell, in the diagram's names: `bazel build :<block>_<pdk>_choices`
shows it, `<block>_<pdk>_choices.txtpb` (ledare/layout/stick/choices.proto).
Each room of vias' cuts, order, side, gap between bands and gap between frames
is the lowering's own record, with each name in it at its line and column, and
each room and gap with what would state it as chosen (stick_format.md,
[Stating a choice](stick_format.md#stating-a-choice)): the room's `cuts` on each
of its vias' joins, written out (`gate(m1, cuts = "two_y")`), and the gap's
`exact_gap` (`exact_gap(ground, m1, 515)`), a frame without a label standing at
its definition with `<label>` in its stead, to write once it is labelled there.
Written back, they draw the same cell. Nothing writes them back but the
designer, who may state some of them where a solve meets its work limits, which
leaves it less to search; an order or a side has no statement.

**Single cuts** are stated in the diagram (`single_cuts([...])`, or
`cuts = "one"` on a join), not in the parameters, which the actions refuse for a
block on a diagram: their reasons are its exceptions file's `redundant_cuts`
entries, which the sign-off table gives, as the diagram's statement gives none.
A parent that places the block directly inherits them and lists only the single
cuts that it adds
([What a parent inherits from its children](writing_a_block.md#what-a-parent-inherits-from-its-children)).

**What fails** is reported at the diagram's places, and fails the action, so
nothing that reads the layout builds. The spec check before layout reads none of
the layout, so `:<block>_<pdk>` still builds and runs on the schematic, leaving
the tests that need the drawn layout, its area's and its gradients', to the
check after layout. The front end's diagnostics and the expansion's refusals are
the programs', each at its line with carets under its place:

```text
@ledare//ledare/tests/stick_block_test:drawn: its stick diagram fails in the variant:
diagnostic.stk:15:50: `d_col` is on "d", where a wire on "g" lists only columns of its own net (in drawn on gf180mcuD)
                t_g := track(wire(net("g"), gate(m1), d_col, g_col)),
                                                 ^^^^^
```

A failure of the lowering's that names the graph's things, a conflict, an
unproven separation, unanchored coordinates or values that the box decides,
names each thing of the diagram's in it with its place, the rows' objects among
them at their bands' definitions, and then shows each place's line; a name in a
statement that a reason quotes keeps its words:

```text
contradictory geometry constraints: these 4 can't all hold, as they add up to 0 >= 0.305 um:
  above(t_d, m1): t_d.d/m1.d.sd.1-d_col (conflict.stk:13:30) above row.m1 (conflict.stk:14:17): ...
  ...
  order completed: t_d.d/m1.d.sd.1.via (conflict.stk:13:40) below native.ground.rail (conflict.stk:12:17): ...
  ...
Where the diagram writes them:
conflict.stk:13:30: t_d.d/m1.d.sd.1-d_col: a piece of the wire of "d" on `t_d`
                t_d := track(wire(net("d"), contacts(m1), d_col)),
                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
More room between the rows would let them all hold, at the least these, which the diagram pins nearer: raise each, or remove it to let the lowering derive the gap:
conflict.stk:20:9: exact_gap(ground, m1, 0): 515 nm at the least (placed 160)
        exact_gap(ground, m1, 0),
        ^^^^^^^^^^^^^^^^^^^^^^^^
```

The room that it needs is said by the diagram's `exact_gap` statements that pin
a gap that must widen, each at its line, the call quoted whole where it is
wrapped, and after them, by their rows' names, the gaps that the lowering widens
itself: a `least_gap`'s, at its statement's place, which binds nothing that the
room asks, and those that no statement states. A gap statement that the rows'
placement refuses, as one below 0, is refused at its line.

A work limit, or the budget, met in a pass's solve keeps its words. A work
limit's say that it applies to each level of a solve and to each query
separately, so that the units that the solve spent in all are no measure of what
its stopped level needs, which is unknown, and a conflict limit's that CP-SAT
applies it to each search of a solve. They advise, in this order and each where
it applies: stating the vias' cuts and the gaps between rows and between frames
that the pass left open as a drawing chose them; subcells for a large layout,
always; and an order between two items, where an order or a pad's side is open
(the single-cut pass, which models every via with room for one cut, frees every
gap and opens no choice among ambiguous orders, is advised subcells alone), then
count what the pass left open. A stick diagram's notes then say, where the pass,
not the single-cut pass, left a via's cuts or a gap open, where what a drawing
chose is (`:<block>_<pdk>_choices`, "What the lowering chose" above), with the
statement that states each as chosen where it has one (a gap's needs its bands
or frames labelled), whether or not the failure names an item to place; and they
list each pair whose order the pass left open by the diagram's tracks and
columns that hold its two items, the most pairs first, each item at its place,
and each choice of vias' cuts by its group's first via, which stands for the
vias that choose with it. A subcell's own drawing names its def's derived
source, `ringed:25:17`, as its steps do.

**Track edits.** One diagram covers every variant of its block on every PDK, by
its formulas and `when`. `<block>_stick_edit` makes a track edit
(stick_format.md, "Editing tracks") on the diagram in the source tree, checked
against the block's own parameters on each of its PDKs; each variant's build
then checks the variant:

```sh
bazel run //blocks/mirror_bank:mirror_bank_stick_edit -- move t_a --above=t_b
bazel run //blocks/mirror_bank:mirror_bank_stick_edit -- --in-place merge t_a t_b --order=upper,lower
```

`@ledare//ledare/tests/stick_block_test:drawn` is a block of Ledare's own drawn
so, one transistor below its tap, with a variant, a diagram parent that places
it, `parent_drawn`, and a sweep; the mirror bank
(`blocks/mirror_bank/mirror_bank.stk`) is the first real block drawn so, the
current DAC (`blocks/current_dac/current_dac.stk`) the second, the current
mirror (`blocks/current_mirror/current_mirror.stk`) the first whose diagram was
written at its port, the Miller OTA (`blocks/miller_ota/miller_ota.stk`) draws a
frame per variant so, three on gf180mcuD and two on sky130A, and the buck stage
(`blocks/buck_stage/buck_stage.stk`) draws its guard rings so, a second one on
gf180mcuD where its parameters ask, and the power switch
(`blocks/power_switch/power_switch.stk`) its substrate's tie, a rail of a ground
port that no transistor's bulk is, and the RC low-pass
(`blocks/rc_lowpass/rc_lowpass.stk`) passive rows alone, its capacitor's above
its resistor's, laid across.

### Subcells

A diagram may draw parts of its block apart, as subcells, each a `def` of the
diagram that a row of cells of its `layout(...)`, or of another subcell's, calls
alone in its row, `cell(name())`
([stick_format.md, Subcells](stick_format.md#subcells)). A subcell has no
target, schematic or module of its own: its part is a cut of the block's
circuit, and its BUILD names nothing of it but the levels that its subcells
nest, `ledare_block(subcell_depth = ...)`, 1 by default, where no subcell calls
another.

Use subcells to keep large layouts tractable within one block and one schematic.
Each subcell lowers its own routing in a separate build action once the subcells
it places are ready. Independent actions can run in parallel and have separate
cache entries. The block's own layout places the finished parts and routes
between their pins in its own lowering. A layout of frames side by side may hold
a subcell in each frame, each standing on its own frame's axis, so that each
frame keeps its own fill (see [Frames side by side](#frames-side-by-side)). A
subcell whose one frame is its own image top to bottom records the height about
which in its cell, on which its placer's frame may rely for its fill
([Fill](#fill)). Measure both the parts and their placer when choosing the cut.
See [Lowering boundary and limits](lowering.md#lowering-boundary-and-limits) and
[Partitioning a large array](procedural_layouts.md#partitioning-a-large-array).

The build draws, of each variant on each process:

1. **declarations**, the front end on the whole diagram, which checks its call
   tree, refuses a call deeper than the block's `subcell_depth`, and writes, for
   each subcell of the variant's call tree, at its level k, its derived source,
   its rows' declarations and statements, its part and a `call.<callee>` per
   subcell that it calls, under `<block>_<pdk>_stick_subcells/level_<k>/<def>/`,
   level 1's parts apart under `<block>_<pdk>_stick_parts/`, and the block's own
   declarations, of its own layout's derived source, in
   `<block>_<pdk>_stick_source/`, named `layout` as it isn't the diagram, which
   the block's later steps read in the diagram's place;
2. each subcell's **rows**, **expand** and **draw**, a chain on its own files
   alone and the parts and cells of the subcells that it calls, which a
   `map_directory` template of the build expands once the front end has written
   them, one template per level, from the block's `subcell_depth` down to 1,
   each once the level below has drawn its cells: its rows placed of its part,
   its rows of cells placing its callees' cells, its expansion, and its drawing,
   of the block's whole circuit masked by its part, which flattens its callees
   as the block flattens level 1's and writes its cells, under
   `<block>_<pdk>_stick_level_<k>_cells/<def>/`, and its Drawing, under
   `..._level_<k>_drawings/`, and nothing else;
3. the block's own **rows**, **expand** and **draw**, given the subcells' parts
   and cells, its rows of cells placing each subcell's cell as a child's, its
   drawing holding it placed through `finish`'s checks and flattening it as
   their last step, so that its GDS, LVS, extraction, golden and checks read one
   cell, with none of a subcell's.

An edit of a subcell reruns its own chain, and each step of each placer that
reads what the edit changes, up to the block: a placer's rows and its drawing
read its callees' cells, so they run again where those change, even where the
rows come out the same bytes, while its expansion reads its callees' parts and
the placed rows alone, so it runs again only where those change; and a placer's
drawing that draws the same cells again reruns nothing above it. An edit of a
note reruns the front end alone; the other subcells stay cached, its siblings at
its level among them. `bazel build :<block>_<pdk>_stick` shows what each step
wrote, a subcell's among it. A subcell's steps fail at its derived source's
lines, naming the subcell, `ringed:12:9`, and the block's own steps at its own
layout's derived source's, `layout:15:49`, the expansion and the drawing quoting
the line. What each lowering chose is at those lines too, a subcell's in its
level's directory of `:<block>_<pdk>_choices`,
`<block>_<pdk>_stick_level_<k>_choices/<def>/choices.txtpb`. The block's steps
name the file only where its derived source is the diagram itself, byte for
byte, as a diagram without subcells or a note is in the formatter's canonical
text, which `format.check` holds every `.stk` file to: its steps then name the
file at its own lines, as before. Anywhere else, its layout's lines aren't the
file's, in a diagram with subcells, whose defs stand above its layout, with a
note, which the derived source leaves out, or in a text that the formatter would
change, a leading blank line being enough, so no step names the file there
(`cut_diagnostics_test`). Ledare's fixtures are `ledare/tests/subcell_test`'s
`cut`, `cut_paired`, `cut_nested` and `cut_paired_nested`, drawn on both PDKs
through DRC, LVS and sign-off. `cut` has two subcells: `ringed`, a transistor of
two fingers in a guard ring whose lower side is its tap rail, and `held`, which
places `drawn_opened` in a row of cells of its own and passes its pins through,
the block's tracks over each subcell on m4 joining its pins. Its `cut_paired` is
a block with pairs and `parasitic_symmetry()` cut between its rows across its
axis, as the double tail would be cut into an input stage and a latch: each
subcell draws its pair about its own axis and stands on the block's, its pins at
the cut images, and `cut_paired_test` holds that the flat cell's pins are the
block's alone, that the symmetry test compares the block's wires between the
subcells' pins, and that the block's one fill is mirrored about that axis. Its
`cut_turned` turns two of its three subcells a quarter, `ringed` 90 and `first`
270, as a parent turns a child block, their pins lying across at their sides,
where the block's tracks land on them, and `cut_turned_test` holds that the
guard rings', the source taps' and the matching checks read each subcell where
its placement puts it, its matched group, which stands in `first` and in the
upright `second`, falling short of gate direction, as it should, and that a
`mirror_x` within `first`'s band lists its turned pins without an image. Its
`cut_turned_passives`, at `subcell_depth = 2`, turns passives with their
subcells: `upper`, turned 90, draws R1 and C1 upright, and `wrap`, turned 270,
places `capped`, which turns C2 90, so that C1 stands turned 90 in the block and
C2 upright; `cut_turned_passives_test` holds that the block's cell records C1
and R1 turned, that LVS's reference states C1's width and length swapped and
C2's not, that LVS matches, its MIM sizes too, and that the extraction gives
each capacitor its own back. `cut_nested`, at `subcell_depth = 2`, places
`cut`'s subcells one level deeper: its own layout places `both`, cut's own
layout as a subcell, which places `ringed` and `held` and joins their pins, and
whose pins the block passes through; its scopes nest, `both/ringed/ring_top`
naming the ring that its sign-off reads. `cut_paired_nested` places
`cut_paired`'s subcells, mirrored, in `both`, each of `load`'s and `both`'s
boxes asymmetric about its axis, so that `cut_paired_nested_test` holds that
each placer stands its callee by its axis, composed level by level up to the
block's, about which the fill is mirrored. A subcell may hold rows of capacitor
units, drawing some of a capacitor's units, the rest drawn by other diagrams of
the call tree, its part counting its share: `ledare/tests/paired_tiles_test`'s
`diagram_paired` draws a symmetric pair of MIM capacitors in two tiles, each a
subcell of one unit of each member in a mirrored row of units, standing on the
block's axis, and `diagram_paired_through` places them in a subcell, both
through DRC, LVS and the symmetry test, which compares the pair's parasitics, on
both PDKs. A tool such as a sweep or standalone golden test runs the Rust steps
as subprocesses through `DiagramLayout`, drawing each level's subcells first,
the deepest first, and then the block, at the depth that the block's reference
gives, which each fixture's `_drawn_golden` and `_goldens_alike_test` hold to
the cells that its build's actions drew. A block's `name` with a `subcell_depth`
below 1 fails, saying so (`no_levels_test`), and a call deeper than the block's
depth fails its front end, naming the depth that the block needs, in the build
and through `DiagramLayout` alike. A procedural layout draws subcells too, each
a function of its script's top level that a row of cells places, its cut read
from its declarations, a subcell that draws some units of a capacitor in rows of
capacitor units among them, and the build draws them by the same templates, at
the block's `subcell_depth`: the host's plan in step 1's place, which writes the
parts, and each level's chains of the host's run and the drawing in place of the
rows, the expansion and the drawing, under
`<block>_<pdk>_layout_script_level_<k>_*`, as a tool draws them alike through
`ScriptLayout`
([procedural_layouts.md, Subcells](procedural_layouts.md#subcells)).

## Rows

A block declares its rows from the top of the layout down, each with a name,
which diagrams, scripts, and messages call it by, and row placement places them
about an axis at x = 0 before routing (shown here in procedural layout syntax;
see [stick_format.md](stick_format.md) for the stick diagram form):

```python
placed = place_rows([
    rail("top", net("vdd")),
    row("load", "M3 | M4", sd = "down"),
    row("pair", "M1 | M2", sd = "up"),
    row("tail", "M0 | M0", sd = "down"),
    rail("ground", net("vss")),
])
```

- `row("M1 M2 M2 M1", name="pair", sd="up")` is a row of transistors: a row
  string of schematic devices, left to right, separated by spaces. A device's
  fingers (fingers × multiplier) are split evenly between all its places in the
  rows: `"M1 M2 M2 M1"` interdigitates two devices. `sd` turns the row: its
  sources and drains up and its gates down (`"up"`), or the other way
  (`"down"`), which `row` requires, as nothing chooses it.
- One device may stand in several rows, so a transistor drawn in parts is best
  written as one device, not as several in parallel
  ([A transistor in parts](#a-transistor-in-parts)).
- Neighbouring transistors share diffusion where their facing ends are on the
  same net and their fingers are of one width; each is flipped to make that
  happen as often as possible. Neighbours of different widths each get a
  diffusion region of their own, with a gap between them, even where their
  facing ends are on one net, unless a mark between them says otherwise.
- A mark between two names, apart from them, states the diffusion between those
  neighbours. `~` shares it, at any widths: `row("MD3 ~ M3 | M4 ~ MD4", ...)`
  turns MD3 and M3 to put one net between them, or refuses the row, naming them,
  where no turning does. Where their widths differ, the region is stepped: the
  wider group's end region, as long as at a diffusion's end and as tall as its
  fingers, with its contacts, then the narrower width to the narrower gate, at
  least poly's space to diffusion from it, so that each gate keeps the diffusion
  past it that the rules ask (SKY130's poly.7 and poly.4, GF180MCU's DF.6 and
  PL.5b). `/` never shares it, even at one width: `row("M7 / M5", ...)`. `.`
  shares it as `~` does and keeps the shared region's contact, which the rows
  would otherwise draw without one (below): `row("MNA . MNB", ...)`; it is
  refused where `~` would be, and accepted on a region that keeps its contact
  anyway. A mirrored row's right half has the same marks at the mirrored places,
  written out, or the row is refused. `finish` checks the drawn cell against the
  marks: a step only where a `~` or a `.` stands, at those distances, shared
  diffusion where a `~` or a `.` stands, and none where a `/` does. The matching
  test reads a step as the wider finger's diffusion end, and the narrower's
  diffusion as running on.
- Where a transistor finger is narrower than a straight contact column fits in
  diffusion (`220–355 nm` ordinary and `220–415 nm` with `butted=True` on
  gf180mcuD; driven from the PDK's contact, diffusion-enclosure,
  poly-to-diffusion, and butting rules on any PDK, while all supported sky130A
  widths `>= 420 nm` stay straight), each contacted source/drain region keeps a
  short neck at the finger's width beside each gate (at poly's drawn space to
  diffusion, `110 nm` default or `100 nm` under `allow_min_space(layers="poly")`
  on gf180mcuD) and flares upward from `y = 0` ("dog-bone") around the contact
  column to the region's required pad height. Bare uncontacted shared regions
  (below) have no contact and do not flare; `.` keeps the contact and flares
  when narrow. When two different narrow widths share diffusion via `~` or `.`,
  the region flares if both are narrower than the pad height, and uses a normal
  step into the wider finger's contact column when the wider finger holds a
  straight column. Schematic construction still enforces each device class's
  minimum finger width (`220 nm` core on gf180mcuD, `420 nm` on sky130A), and
  row placement refuses fingers narrower than the PDK's minimum diffusion width.
  On gf180mcuD, each gate between two taller flared pads forms a U-shaped COMP
  outline that `u_shaped_diffusion` reports under SH.6 (see [Checks](#checks)).
- A region of diffusion shared between two transistors whose net nothing else
  joins, a series node such as a NAND's inner node or the node between a current
  source and its switch, is drawn without a contact, its strap or its pad, as
  short as the PDK allows gates on one diffusion (260 nm on gf180mcuD, 210 nm on
  sky130A), or as the gates' heads beside it need, which the rows move off their
  gates' centres to shorten it. The rows decide, when they place a row, where
  all of these hold: the net is no port of the block's module; the module has
  exactly two terminals on it, the source or the drain of a transistor each (a
  gate, a bulk, a passive's end, a diode or a block's pin on it is a third thing
  to join, and so is a tap row of the net anywhere among the rows placed, in any
  frame of frames side by side, a ring's among them); each of the two is of one
  gate in the whole layout, its fingers times its multiplier 1; the two share
  the region at one width, with no mark or `~`; no dummy shares it and it
  doesn't stand at a mirrored row's axis; in a mirrored row, its image qualifies
  too; and it is no wider than the PDK's widest source or drain without a
  contact, where the PDK publishes one (sky130A's licon.12, 5.7 um). A chain of
  three is judged region by region. A subcell's rows read the block's module, so
  a net that crosses the subcell's cut because a parent's wire reaches it is
  still drawn without a contact. The decision reads no routing: write `.`
  between the two to keep the contact, to route the node or to keep a layout as
  it was. A device of two fingers keeps its contacts; two stacks side by side,
  `vss A x B y B x A vss`, are the schematic's to state, a transistor a finger
  and each stack's node a net of its own, `xa` and `xb`. A matched group's
  members are compared by where their contacts stand, each member's source, and
  each member's drain, all with a contact or all without, so the rows keep a
  matched group contacted alike: where the regions that they would draw without
  a contact leave some members' sources, or drains, with a contact and others'
  without, every such region that touches a member keeps its contact, until no
  group is unalike. A group that they would draw alike keeps its regions without
  a contact: two stacks matched member by member draw both nodes without one,
  and so does a matched pair that shares its two drains. A matched pair in
  series through its node, one member's drain and the other's source on it,
  keeps that node's contact. The rule keeps every region that touches an unalike
  group, which can keep more contacts than matching needs; a `.` on some of the
  regions that it would take lets a designer choose another layout that is
  alike. A `.` on one member's region keeps its partners' too. The rows judge
  the rows of one placement together, a frame's of a layout of frames side by
  side, so a group whose members stand in two frames, or in a subcell and its
  parent, keeps the contacts that touch its members wherever one is drawn
  without one.
- Where a matched group asks for the same current direction (from
  `moderate_match` up, or `CurrentDirection()`), and its members' fractions of
  fingers with their source on the left differ as the rows share diffusion, the
  rows turn its members' places another way that shares as often as drawn, both
  halves and the axis, the one that brings them nearest, the same where one
  does: `M1 / M2 | M1 / M2`, three fingers a place, then turns M1 over as M2 is,
  half each. Where every such way shares less, the rows keep their turning, and
  the check shows the shortfall: `M1 M2 | M1 M2` shares the tail between M1 and
  M2 in each half, and could share it only once, at the axis, the other way.
  Turnings can't help a plain mirrored pair of an odd number of fingers a side,
  as a mirror turns each of the image's fingers: it needs an even number each. A
  `/` between neighbours frees their turnings, at the cost of the diffusion that
  they shared.
- `|` is the axis of a symmetric layout: each half is drawn from its own
  transistors and the right one mirrored, so names at mirrored places are pairs,
  of one size, or the same device (`M0 | M0`). Mirroring maps nets too (M1's
  drain to M2's), so that a layout can draw the two sides' wiring as mirror
  images, which gives them the same parasitics
  ([stick_format.md](stick_format.md#symmetry)). The schematic's symmetric and
  mirrored pairs must be mirrored, and every pair of different transistors that
  the rows mirror must be one of them. Electrical equality is declared
  separately with `parasitic_symmetry()`. Declare pairs as symmetric pairs if
  they are a symmetry of the circuit (with the pairs of other parts that it
  needs, which the error names), and mirrored pairs (`mirrored(...)` in the
  schematic's `intents`) if they are mirrored only to match them, as a current
  mirror load is, whose diode is on one side.
- `tap("vss", name="ground")` is a row of taps for the transistors whose bulk is
  `vss`: substrate taps for NMOS, well taps for PMOS. A tap row on a ground port
  that no transistor of the rows has as its bulk is a substrate tie, where no
  NMOS transistor has another bulk: the substrate's taps, which tie it to the
  port, as a block of PMOS alone needs, and a block of passive rows or rows of
  cells alone, beside which it spans them; tap rows alone, with no transistor,
  passive row or row of cells, are refused. Every transistor row needs a tap row
  of its bulk: in its well for PMOS, and without a well between them for NMOS.
  Each point of a row's diffusion must be within the PDK's latch-up distance of
  the nearest contact of a tap of its region, around wells, as the sign-off test
  measures a finished cell (see [Checks](#checks)); on gf180mcuD that is 15 um
  where an n-well is within 1 um of n-diffusion near it, and 20 um elsewhere,
  and on sky130A 6 um. A well tap row needs a PMOS row in its well. A well joins
  the bulks of the rows in it, so PMOS rows on different bulk nets need a row
  outside wells between them; NMOS rows are all on the substrate, one net. A tap
  row spans the rows. Its optional `width` (`rail(..., width = nm)` in a stick
  diagram or procedural layout; `tap(..., rail_width=nm)` in Python rows tests)
  requests the height of its M1 rail, taken from the block's PDK-specific
  parameters for a rail that carries current. Omitted, the PDK's rules determine
  it; via-pad, matching and grid requirements still apply (see
  [Tap rails](#tap-rails)). Its optional `contact_rows=n` draws n rows of
  contacts along the tap instead of one, for a region whose channels need more
  tap contacts than one row holds (GF180MCU's LU.7, see [Checks](#checks)). A
  tap row's net, a ring's and a second ring's among them, is one of the
  schematic's: on any other, or on none, the rows refuse it as they place it, at
  the row, on every PDK alike, in the words in which the drawing refuses a shape
  on such a net, `<module> has no net '<net>'`, so a typo in a script's `rail`
  stops there, rather than in `finish` as an open or a short through the
  substrate; a stick diagram's front end refuses its rail before, in these words
  too, as it refuses every net that the diagram names.
  - The tap is as tall as holds the rows, at the contacts' space and its
    enclosure of them. Where the PDK gives contacts a larger space in an array
    (GF180MCU's CO.2b, 0.28 um in one of 4 x 4 or more), its rows and columns
    keep that space once both are that many at it; four rows on a tap with room
    for four columns at the contacts' space alone, as one 1.77 to 1.86 um long
    on gf180mcuD, draw three columns at it, no array. One row, the default,
    draws what a tap drew before `contact_rows`.
  - The strap stack covers every row: `m1` on gf180mcuD, so that its rail is at
    least as tall as the rows, 0.70 um for two; `li` on sky130A, whose `m1` rail
    stays at its least until the mcons between `li` and `m1` are two rows, at
    three rows of contacts.
  - `width` (`rail_width` in Python rows tests) states the rail's height as
    before, but at least the metal over the rows, or it is an error. A matched
    net's rail grows from that least as from one row's.
  - On a PDK with an array rule, the rows beside a tap of more than one row,
    long enough for an array as the PDK's deck reads one (1.5 um on gf180mcuD,
    three contacts and three array spaces), keep their contacts the array's
    pitch from the tap's, 0.50 um on gf180mcuD. GF180MCU's deck takes contacts
    within 0.32 um of each other for one array, so that a gate's head 0.32 um
    from a tap of two rows fails CO.2b, and 0.325 um passes; the pitch is
    Ledare's conservative figure, the descriptor's own, as the descriptor has no
    field for the deck's 0.32 um. Beside one row, or a shorter tap, they keep
    the contacts' space.
  - A diagram writes the tap as before: one row, its rail, whatever its rows of
    contacts. So a block can choose `contact_rows` by PDK without a diagram's
    construction of its own for each.
- `row("M4 M4 | M4 M4", name="mirror", sd="up", dummies=1)` puts a dummy finger
  at each end of the row's diffusion (each half's outer end, in a mirrored row)
  (see [Dummies](#dummies)).
- `row("MN MN", name="nmos", sd="up", butted=True)` butts a tap of the other
  implant, on the row's bulk, against each outer end of its diffusion (each
  half's, in a mirrored row) that is a source on the bulk, as GF180MCU's LU.8
  asks of a source tied to its body (see [Butted taps](#butted-taps)).
- `*ring(tap("vss", name="top"), row("M1 | M2", name="pair", sd="up"), tap("vss", name="bottom"), name="guard")`
  draws a guard ring of taps around the rows between its two taps, joining their
  ends with columns of taps (see [Guard rings](#guard-rings)).
- A dummy switch, which cancels a clocked switch's charge injection
  (`DummySwitch` in the schematic, see [intents.md](intents.md#dummy-switches)),
  is a device of the schematic, which a row names beside its switch, so that the
  two share the switch's node: `row("MD11 M11 M9 | M10 M11 MD11", ...)` puts
  MD11 at the row's outer ends, beside M11's regions on `tail2`. `finish`
  refuses a layout where a group of a dummy switch's fingers shares no diffusion
  of its node with a finger of its switch. It is no dummy of `dummies=`: its
  gate is on a clock, not on the bulk.
- `resistors("loads", "R1 | R2", tap = "down")`,
  `capacitors("cc", "CC", contacts = "left")` and
  `capacitor_units("units", "C1 C2 C1 C2", legs = "down")` are rows of the
  schematic's resistors, of a MIM capacitor and of MIM capacitors' units among
  the others (see [Resistors and capacitors](#resistors-and-capacitors),
  [Rows of resistors and of a capacitor](#rows-of-resistors-and-of-a-capacitor)
  and [Rows of capacitor units](#rows-of-capacitor-units)).
- A row string holds nothing else: `#` starts a comment outside the string; each
  row is a `row(...)` of its own; and a row of taps is `rail(...)` (`tap(...)`
  in Python rows tests). A string that isn't a row (a second `|`, sides of
  different lengths, no names, several lines, `"tap vss"`) is an error at once,
  after its line:
  `<file>:<line>: row("tap vss", sd="up"): a row string names devices; write a tap row as tap("vss")`.
- In a procedural layout, rows are Starlark values, so a script can compute them
  with helper functions and parameters; in a stick diagram, `when` chooses
  between rows by variant. Messages name a row by the file and line that
  declared it, and its declaration:
  `ota.stk:31: pair := row("M1 | M2", sd = "up"): ...`.

`place_rows` checks the rows before it draws them, and refuses rows that break
the rules above, listing each problem after its row, then the rows as it took
them. Placement produces the placed rows (`Rows` in `rows/placed.proto`,
`NativeRows` in Python rows tests, and `placed.contacts` in a procedural
layout): each row's contacts, rails and terminals, which a diagram's joins name
and its routing joins, its bounds and its envelope, the fingers it drew and the
dummies. Gaps between rows are as near as the rules allow (`auto`), which the
lowering widens as far as the routing needs, unless the block states them
([Gaps between rows](#gaps-between-rows)). `place_rows` also places frames of
such rows side by side, each about an axis of its own
([Frames side by side](#frames-side-by-side)).

`DrawnLayout.describe()` (and `Drawing.description` in the drawing output)
describes the rows as placed, from the top, with where each row's diffusion is
and the gaps between the rows, and the errors that `finish` raises end with the
description.

Blocks declare rows in a stick diagram or a procedural layout (`row`, `rail`,
`resistors`, `capacitors`, `capacitor_units`, `cells`, `frame`;
[stick_format.md](stick_format.md),
[procedural_layouts.md](procedural_layouts.md)). In Python rows tests that build
row declarations directly, `tap`, `row`, and `ring` live in
`ledare.layout.rows.declarations`; `resistors`, `Capacitors`, `CapacitorUnits`,
`Instances`, and `frame` live in `ledare.layout.rows.native`, and `instances`,
which writes a row of cells, in `ledare.layout.rows.testing`; and the gaps
(`auto`, `at_least`) live in `ledare.layout.rows.placed`; the rows' tests also
write corpora of rows as text, a line per row with `tap <net>` for a row of taps
and `#` before a comment, which `rows/testing.py` reads into rows.

Limits, for now:

- Rows draw the MOSFET classes that the PDK's descriptor gives a layout: `core`
  (thin-oxide) on every PDK, and on gf180mcuD its 6 V devices, `thick_oxide`,
  which the rows draw at the design manual's 5 V/6 V figures under a band of
  Dualgate over their rows. Other classes, sky130A's `thick_oxide` among them,
  are refused, naming the PDK and the classes that its rows draw
  ([layout_coverage.md, Isolation](layout_coverage.md#isolation)).
- A row's transistors are of one class. A frame may hold rows of several
  ([Classes in one frame](#classes-in-one-frame)), or a block may put each class
  in a frame of its own, side by side
  ([Frames side by side](#frames-side-by-side)). A frame with a transistor of a
  class with a marker holds transistor and tap rows alone.
- A ring surrounds rows of transistors of one class, and their taps.
- A tap row must be the bulk net of NMOS or of PMOS transistors in the rows, or
  a substrate tie (above). PMOS rows next to each other (or to well tap rows)
  are in one well, so they share its bulk net, and all NMOS transistors share
  the substrate's.
- `place_rows` draws one set of rows per cell (one frame, or frames side by
  side).

### A transistor in parts

A transistor drawn in parts is one device in the schematic, with a finger or
more for each part. One in two halves, each the other's image about a horizontal
axis, has two fingers and a `w` of the two halves' widths added up. It stands in
a row on each side of the axis, under a `mirror_y`:

```python
rows = [
    ...
    upper := row("M1", sd = "up"),
    t_in_a := track(wire(net("in"), gate(upper), in_pin)),
    tie := rail(net("vss"), vss_a, contact_rows = 2),
    t_in_b := track(wire(net("in"), gate(lower), in_pin)),
    lower := row("M1", sd = "down"),
    ...
],
symmetry = [mirror_y()],
```

The halves need no `symmetric(...)`, as they are one device.

Write two devices in parallel where something needs them apart: where they
differ in length, class or finger width, or where the circuit names each, as a
`symmetric` of the two does. The cell records which device each finger was drawn
for, so that sign-off, post-layout simulation and Monte Carlo each find a
finger's own device, also of two alike. The symmetry test compares their wiring
with each other's, and a matched group that holds them, by each one's own
fingers ([Intents](intents.md#electrical-scope-and-sign-off)).

### Classes in one frame

A frame may hold rows of several MOSFET classes, each row of one class. Each row
stands under its class's markers, and each run of consecutive rows under a
marker gets one band of it. A tap row stands under the markers that the
transistors on both sides of it share, or those of its one neighbour: a well's
taps under those of the transistors in their own well. So the substrate's taps
between a 6 V row and a 3.3 V one stand under no band, and a 6 V PMOS's well
taps stand under its band. Each row is drawn at its own class's figures, two
neighbouring rows at the larger of their figures, and each row outside a band at
the band's outside spaces from it. Two bands of one marker stand at least its
own space apart, whatever stands between them.

PMOS rows of classes whose markers keep wells of their own (Dualgate, by DV.9)
stand in wells of their own: two such PMOS rows that would share a well are
refused, and a row outside wells between them, an NMOS row or a row of the
substrate's taps, gives each well its own, each with its taps. On gf180mcuD, a
core inverter above a 6 V one in one frame:

| Row, top down | Class | Under |
| -- | -- | -- |
| `vdd` taps |  | no band, in the core PMOS's well |
| PMOS | `core` | no band |
| NMOS | `core` | no band |
| `vss` taps |  | no band |
| NMOS | `thick_oxide` | Dualgate |
| PMOS | `thick_oxide` | Dualgate |
| `vdd` taps |  | Dualgate, in the 6 V PMOS's well |

The band over the 6 V rows ends DV.3's 0.24 um from the `vss` taps, which stand
at the 3.3 V figures from the core NMOS above them. A ring surrounds rows of one
class, and the band of a class with a marker covers its ring.

### Dummies

`row(..., dummies=n)` puts n dummy fingers at each outer end of the row: fingers
of the end finger's width and length, sharing its outer region, so that the end
fingers have a gate beside them on both sides, as the others do, and more
diffusion beyond them. A dummy's gate is on another net than the end finger's
(unless that is on the bulk too), so the region they share is as long as between
any two neighbouring groups on different gates: the row's pitch where the gates'
heads allow it, and longer where a head, a contact and its enclosure, reaches
past the gates it joins. That is always the pitch on gf180mcuD, and on sky130A
for gates of 300 nm and more; but at sky130A's 150 nm a head reaches 90 nm past
a single gate, so a dummy is 300 nm from an end group of two fingers or more and
390 nm from one of a single finger, against the 280 nm between a group's own
gates (two dummies, whose head spans both, are 280 and 300 nm from them). A
dummy's sources and drains are on the net of the region it shares, so that it
conducts nothing, and its gate on the row's bulk, so that it stays off:

- A row that ends on its bulk (the mirror bank's, whose units' sources are on
  `vss` at the row's ends) gets dummies whose terminals are all on the bulk,
  tied where they are: their regions joined to the end region on `m1`, and their
  gates to the outermost region round the row's end. They need nothing routed
  and add no terminal to the row.
- A row that ends on another net (an input pair's, on its tail; a load's, on an
  output) gets dummies whose sources and drains are on that net, joined to the
  end region on `m1`, and whose gates are a contact on the bulk, which the
  routing joins to the bulk as it joins any gate (a diagram's join of that row's
  gates on the bulk's rail, `gate(row)`). The dummies then load the net with
  their junctions and their gates' overlap.

Placement flips a row's groups to share diffusion as often as it can (above); a
row with dummies then ends on its bulk where it can, of the ways that share as
often. So a row may end on its bulk only because it has dummies, and its
terminals then differ from what they are without them: the mirror bank's top row
ends on `outd` without dummies and on `vss` with them, and two fingers whose
drain is on the bulk share it without dummies, and their source with them, so
that the row ends on the drain. Dummies at a row's ends don't reach fingers
whose diffusion ends inside the row: at an axis where the halves' nets differ,
or beside a neighbour of another width. The cell reports the dummies that it
draws (`Cell.dummies`, each a MOSFET of its nets and size, named `dummy1`,
`dummy2`, ... by the drawing program), as the schematic doesn't have them: LVS
compares the layout with the schematic's netlist and these devices added to it,
and the checks that compare its devices with the schematic's take them as
dummies (see [Checks](#checks)).

### Butted taps

`row(..., butted=True)` butts a tap against each outer end of the row's
diffusion whose region is a source on the row's bulk, a source that the circuit
ties to its body, at the left end and at the right, or at a mirrored row's two
outer ends; a row with no such end is refused. The tap is of the other implant,
on the bulk, as tall as the diffusion and abutting it with no gap, its implant
meeting the row's at the butting edge. The descriptor gives the figures
(`MosRules.butted`): the source region at least the PDK's space from its gate to
the butting edge (GF180MCU's NP.4a and PP.4a, 0.32 um; SKY130's poly.6, 0.30
um); every contact on a run of diffusion that a tap butts within it by the PDK's
butting contact-enclosure figure on every side (Ledare conservatively sizes
diffusion enclosure on all four sides to `contact_space_nm`, 0.1 um on
gf180mcuD, where `CO.5a`/`CO.5b` governs implant overlap over contacts while
COMP enclosure stays 0.07 um under `CO.4`), so that fingers narrower than that
contact-column height (`220–415 nm` on gf180mcuD, down to the PDK's minimum
diffusion width) flare each contacted region upward from `y = 0` to `0.42 um`
and draw the abutted tap at that flared height (meeting both the tap contact
column and DF.11's 0.3 um minimum butting edge), except where a narrow finger
shares a contacted region (`~` or `.`) with a wider finger that already holds a
straight contact column (such as `385 ~ 830 nm` butted), which uses the wider
finger's straight contact column rather than flaring to `0.42 um`; runs behind a
`/` that no tap butts use the ordinary pad height (`0.36 um` on gf180mcuD); the
tap's own column of contacts as far from the edge, its straps joined to the
region's; the tap at least the PDK's length (NP.6, 0.22 um; difftap.4, 0.29 um);
and the butting edge at least DF.11's 0.3 um.

- A butted row stands next to no row of its implant, of transistors or of taps,
  nor to another butted row, with no passive row between: put a tap row of its
  bulk between them. Its implant is then a band of its own, which stops at the
  butting edges, and its taps' implant runs from each to the rows' edge across
  that band, meeting its neighbours'.
- The rows turn a butted row to end on its bulk at as many of its outer ends as
  they can, before sharing diffusion as often as they can.
- The row's outer regions are longer, its contacts' columns stand a little
  further in, and the tap rows span the butted taps, so a diagram's columns may
  stand elsewhere: a butted inverter's NMOS row, its PMOS row not, put its
  drain's contact off the PMOS's column.
- `finish` checks the drawn cell against the statements
  (`techniques::unbutted`): a tap at each outer end on the bulk of a row stated
  butted, none touching a row that isn't, and none touching a region on another
  net.
- A row that doesn't state it draws what it drew before.

### Guard rings

A guard ring surrounds rows between a top tap rail and a bottom tap rail on the
same net by naming the top rail in the bottom rail's `ring` argument (in a
procedural layout, `rail("ground", net("vss"), ring = upper)`; in a stick
diagram, `ground := rail(net("vss"), ring = upper)`; in Python rows tests,
`ring(top, *rows, bottom, name=...)` from `ledare.layout.rows.declarations`).
Placement joins the two tap rails' ends with a column of taps at each end, from
the one to the other, so that the ring's tap, its contacts and its metal are
closed around the rows between them, as GF180MCU's DFM.9 ranks best of a
device's substrate or well taps:

```python
upper = rail("upper", net("vss"))
placed = place_rows([
    rail("top", net("vdd")),
    row("load", "M3 | M4", sd = "down"),
    upper,
    row("pair", "M1 | M2", sd = "up"),
    row("tail", "M0 | M0", sd = "down"),
    rail("ground", net("vss"), ring = upper),
])
```

- The rows between its taps are its net's: transistors whose bulk it is, and its
  taps, which its columns join too. So a ring of the substrate's taps surrounds
  NMOS rows and one of a well's taps PMOS rows, in its well. A passive row can't
  stand in it, nor a row in two rings.

- Each column is a tap row turned upright, with the top tap's rows of contacts
  (`contact_rows`) and its rail's height, as many contacts as fit between the
  ring's tap rows, and stands as near the rows as the rules between their shapes
  let it, the two implants meeting halfway between the rows' edge and the
  column's tap. The ring's tap rows stop at its columns, flush with them in
  diffusion and in metal, so that its outline has no step, however far the rows
  outside it reach. Rows outside the ring stand as before.

- A butted row in a ring faces its columns with its taps.

- A ring is never broken: a diagram's columns cross its tap rows as they cross
  any rail, on a layer above `m1`, and a route out at its side crosses a column
  so too. A diagram writes a ring's tap rows as before, one row each, their
  rails; its columns are placement's.

- `NativeRows.rings` gives each ring as placed: its net, its taps, the rows that
  it surrounds and its columns.

- A ring may surround one ring of the other region's taps, and nothing else, a
  second ring: an n-well's taps around a ring of the substrate's, in an annulus
  of n-well, or the substrate's outside the n-well around a well's ring. Its
  taps are the other region's whatever their net is the bulk of, on one of the
  schematic's nets, as every tap row is:

  ```python
  outer_top = rail("outer_top", net("vdd"))
  top = rail("top", net("vss"))
  placed = place_rows([
      outer_top,
      top,
      row("n", "MN", sd = "up"),
      rail("bottom", net("vss"), ring = top),
      rail("outer_bottom", net("vdd"), ring = outer_top),
  ])
  ```

  Its columns stand beside the first ring's, the n-well's edge between them.
  Where the PDK gives a second ring's width (2 um on gf180mcuD, IO.2 and IO.4),
  its taps are drawn at least that wide, with as many rows of contacts as fit;
  in Python rows tests, `tap(..., width=nm)` draws any tap so (neither stick
  diagrams nor procedural layouts expose tap diffusion width directly; a second
  ring gets the PDK's width automatically, and `rail(..., contact_rows = n)`
  adds rows of contacts). On a PDK whose deck allows no hole in an n-well but
  over a deep n-well (sky130A's nwell.6), an n-well's ring around the
  substrate's is refused.

- A junction that the block states forward-biased (`ForwardBiased`, see
  [intents.md](intents.md#forward-biased-junctions)) has its run of diffusion
  marked by the PDK's layer for it (GF180MCU's Latchup_MK), at zero overlap, and
  `finish` refuses its device unless its row stands in a ring. Where the PDK
  gives a second ring's figures (gf180mcuD; sky130A gives none), that ring must
  stand in a second ring, and `finish` holds the finished cell to them: each
  side of the second ring 2 um wide, its contacts more than 5 % of its tap's
  area, the marked diffusion at most 15 um from it, and, within 15 um of a
  marked NMOS, every point of PMOS diffusion at most 2 um from an n-well tap's
  contacts (within 10 um of a marked PMOS, NMOS diffusion 5 um from a substrate
  tap's), on the assembled cell, so a child's diffusion beside a parent's marked
  row counts too, and each row that holds a stated device's fingers is held so.
  A PMOS row of wide fingers beside a marked NMOS needs a tap row on each side.
  The well bias holds an n-well's second ring on a supply port's net, and the
  substrate's on a ground port's.

- `finish` checks the drawn cell (`techniques::rings::unringed`): each ring's
  tap on its net is closed around its rows' diffusion, and of their region's
  type.

- On gf180mcuD the guard rings' sign-off check holds each stated ring to 14.3.4
  items 4 and 5, guidelines: each side holds as many contacts as fit, its metal
  is closed and as wide as the finished cell leaves room for, no strip of m1's
  least width fitting beside a side's metal, and no side has room beside it for
  another row of contacts. A ring as the rows draw it falls short of its metal's
  width wherever the stacking leaves its rails room; the block widens them
  (`rail(..., width = nm)` in a stick diagram or procedural layout;
  `tap(..., rail_width=nm)` in Python rows tests) or declines the side in its
  exceptions file (`guideline_decline` under `guard_rings`),
  `"pair_ring: top width"`.

- Each column widened the low-offset OTA by 0.89 um on gf180mcuD and 0.78 um on
  sky130A, where it states its rings around its quads.

### Rows of resistors and of a capacitor

A row of resistors (`resistors` in a stick diagram or procedural layout;
`resistors("R1 | R2", name="loads", tap="down")` from
`ledare.layout.rows.native` in Python rows tests) stands among the rows that
placement places, as a row and a tap do. It draws the schematic's resistors that
it names, left to right, each once, as the device library draws matched
resistors (one size, side by side at the descriptor's strip space, merging each
marker where its gap is narrower than its layer's minimum space, each multiplier
a strip, a substrate tap below them when `tap = "down"` or above them when
`tap = "up"` whose `m1` rail is their body terminal), with those flipped (turned
180° in Stick or a script) turned over, terminal b at the top, and those turned
a quarter counterclockwise (90 or 270) laid across:

```python
placed = place_rows([
    resistors("loads", "R1 | R2", tap = "down"),
    row("pair", "M1 | M2", sd = "up"),
    rail("vss", net("vss")),
])
r1a = placed.contacts["loads.R1.a"]    # terminal a of R1
body = placed.contacts["loads.rail"]   # the tap's rail, the resistors' body
```

To lay a mirrored pair of resistors across, declare `turned` before
`place_rows`:

```python
placed = place_rows([
    resistors("across", "R1 | R2", tap = "down", turned = {part("R1"): 90, part("R2"): 270}),
    row("pair", "M1 | M2", sd = "up"),
    rail("vss", net("vss")),
])
# R1's a at its left end, R2's a at its right end: mirror images
```

- `tap` (`"down"` or `"up"`) states which side of the strips carries the row's
  substrate tap, with no default: `"down"` puts the tap below the strips, and
  `"up"` reflects the row top to bottom so the tap stands above them while
  preserving each resistor's `turned` orientation in the placed cell (terminal a
  at the top unflipped, b at the top turned 180, a at the left turned 90 and at
  the right turned 270). Two rows of resistors without a `|`, one with
  `tap = "down"` and the other with `tap = "up"`, may be paired as top-to-bottom
  images by a frame's `mirror_y`, by a `half_turn` about the frame's axis, or by
  a procedural script's `images`, as two rows of a capacitor are (below):
  placement checks that their netted shapes and resistor bodies are mirror
  images as drawn, and `place_rows` checks each paired resistor's ends and body
  nets against the schematic's symmetry (under `mirror_y`, matching positions
  left to right with upright ends swapped top for bottom and quarter-turned ends
  matched left to left; under `half_turn`, reversed positions with upright ends
  swapped top for bottom and quarter-turned ends matched left to right).
- It is centred on the axis, x = 0, the middle of its strips. With `|`, as in a
  row of transistors, the resistors at mirrored places are mirror images, of as
  many strips, and the row's halves are mirror images about the axis, which
  placement checks, so that the schematic's symmetric and mirrored pairs are
  drawn as a row of transistors draws them, which `place_rows` checks alike. As
  a resistor's ends are either way round in the circuit's symmetry, `flipped`
  turns each of a pair so that its terminals at mirrored places, the tops and
  the bottoms, are on nets that are each other's mirror images, where they have
  one, which `place_rows` checks too, saying which to turn over.
- `turned` lays a resistor across, 90 or 270: its strips run along x, its ends
  are at its left and right, terminal a at its left end turned 90 and at its
  right end turned 270, and the row is as high as the unit is wide. A unit is
  turned or flipped, not both. A mirrored row's pair is turned both or neither,
  and `place_rows` checks that a turned pair's left end and its image's right
  end are on nets that are each other's mirror images, saying which way to turn
  it. Turned, a unit's strips stand one above the other, its markers merged as
  they are side by side; a turned unit beside a unit whose markers are of
  another height stands further off where their layers' space asks it.
- Its contacts are its resistors' terminals, `"{row}.{device}.{a or b}"`, each a
  window of `m1` at the resistor's head, which placement draws at least as large
  as a via's pad either way, as a rail is, so that a via lands on it anywhere
  within it; and its `rail`, `"{row}.rail"`. Its bound, `row.<name>`, is the box
  of its conductors and cuts, its `object_layers` theirs.
- It stacks among the other rows, its gaps `auto` unless stated, by the rules
  between their shapes and its drawing's clearance (the largest space that its
  markers ask): every other row's shapes, its implant and its well among them,
  keep that from the drawing's box, a row beyond its neighbour's too, so that a
  thin row between leaves no row nearer to it than those rules allow (see
  [Gaps between rows](#gaps-between-rows)). It draws its own implants and
  markers, so the other rows' implants and wells end at it, reaching past their
  diffusion by their own enclosures there. Outside wells, as an NMOS row is, it
  ends a well for the rows' rules about wells and taps too: a PMOS row either
  side of it needs a well tap row on its own side, in its well, within the
  latch-up distance.
- It moves with the rows when a lowering places them again, wider.
  `NativeRows.strips` (and `Placed.strips`) gives each resistor's strips, which
  `finish` counts.

A row of a capacitor (`capacitors` in a stick diagram or procedural layout;
`Capacitors(("CC",), "cc", "left")` from `ledare.layout.rows.native` in Python
rows tests) stands among them likewise. It draws the schematic's MIM capacitor
that it names, one, as the device library draws it, each multiplier a top plate
on one bottom plate, whose cuts stand on the `contacts` side of the top plates,
which the row states, "left" or "right", as a row of transistors states `sd`,
and which `turned` turns, 90, 180 or 270, counterclockwise:

```python
placed = place_rows([
    capacitors("cc", "CC", contacts = "left"),
    resistors("rz", "RZ", tap = "down"),
])
a = placed.contacts["cc.CC.a"]  # over the top plates
```

To turn the capacitor 90° counterclockwise (putting the bottom plate's cuts,
terminal b, below the top plates), declare `turned` before `place_rows`:

```python
placed = place_rows([
    capacitors("cc", "CC", contacts = "left", turned = {part("CC"): 90}),
    resistors("rz", "RZ", tap = "down"),
])
```

- It is centred on the axis by its top plates, the middle of their span at x =
  0\. Its contacts are its terminals, `"cc.CC.a"` over the top plates and
  `"cc.CC.b"` over the bottom plate's cuts, windows of the metal above the
  bottom plate (`m4` on SKY130, `m5` on GF180MCU), as drawn; it has no rail.
  `NativeRows.plates` gives its top plates, which `finish` counts.
- `contacts` states the side of the cuts as drawn, and `turned` turns the
  drawing about its origin before the row centres it, so the cuts turn with it:
  with `contacts="left"`, below the top plates turned 90, at their right turned
  180, above them turned 270, and terminal b with them. Turned a quarter, its
  width runs along y, which the cell records, and LVS and the extraction take it
  at its own width and length (see [Checks](#checks)).
- It stacks among the rows by the rules between their shapes, as a row of
  resistors does, but its drawing's clearance, the capacitor rules' space
  between the bottom plate and other metal (1.2 µm), is kept from its box by the
  other rows' metal of the bottom plate's layer alone, as its bound keeps it
  (below); their shapes on the layers that its top plates mustn't straddle stand
  off the plates, and their other layers keep the rules alone, so that a row of
  transistors or a tap stands nearer than 1.2 µm. It keeps them from the rows
  beyond its neighbours too: two rows of a capacitor about a substrate tie stand
  their bottom plates at least 1.2 µm apart, however thin the tie, and no more
  where the lowering widens nothing else (see
  [Gaps between rows](#gaps-between-rows)). It draws no well, so it ends a well
  as a row of resistors does, the rows' wells and implants reaching past their
  diffusion by their own enclosures, which may stand within its box.
- Its bound, `row.<name>`, the box of its conductors and cuts, keeps other metal
  of the bottom plate's layer that space: `native.object_spaces` gives it, and
  an order against the bound keeps it on that layer (its record's `spaces`,
  which `objects_of` gives and the drawing step passes). The lowering's proof
  keeps unrelated metal from the plate itself; its own net's keeps the layer's
  space from it, unless the proof takes the two as one conductor (see
  [lowering.md, Lowering boundary and limits](lowering.md#lowering-boundary-and-limits)).
  On the descriptor's no-straddle layers the bound instead carries zero space:
  shapes may abut the bound, and the proof requires disjointness from each top
  plate or enclosure of the whole plate.

A row of a capacitor has no axis, so it pictures no pair of its own. A symmetric
pair of capacitors, `symmetric(part("C1"), part("C2"))`, is drawn as two rows of
a capacitor that a top-to-bottom symmetry statement of their frame makes each
other's images: a stick diagram's `mirror_y`, or its `half_turn` about the
frame's axis, whose bands pair off in reverse order, so that the rows' order
under the statement states the pair (see
[stick_format.md, Symmetry](stick_format.md#symmetry)):

```python
frame(
    rows = [
        c1 := capacitors("C1", contacts = "right"),
        tie := rail(net("vss")),
        c2 := capacitors("C2", contacts = "right"),
    ],
    symmetry = [mirror_y(nets = schematic())],
)
exclude_fill(c1, c2, why = "the pair of capacitors, kept from the fill alike")
```

- The placement holds the two rows to be mirror images as drawn, comparing their
  conductors and cuts by layer and box, the markers aside: the one's turned top
  to bottom, and across the axis under a `half_turn`, are the other's. Of rows
  that aren't turned, under `mirror_y` two of one `contacts` side are images
  (gf180mcuD's `mim_l_mk` marker stands at the bottom of both, which isn't
  compared), and so are the other side with one turned 180; under a `half_turn`
  the other side is. A row turned t has as image, under `mirror_y`, the same
  side turned −t (270 for 90) or the other side turned 180 − t, and under a
  `half_turn` the other side turned t or the same side turned t + 180. Rows that
  aren't images are refused, after their sources, naming the layers on which
  they differ.
- `place_rows` then checks the pair as a mirrored row's: each capacitor the
  image of the other, as the schematic pairs them, and their plates the
  circuit's: a capacitor's `a` is its top plate and its `b` its bottom plate,
  which no drawing swaps, so the image of one's `a`'s net must be the other's
  `a`'s net, and likewise `b`'s. A pair declared symmetric whose plates the
  circuit's symmetry takes top for bottom is refused, and so is a pair declared
  only `mirrored` where the mirrored pairs, or a net that both capacitors stand
  on, show its plates the other way round. A row that a statement pairs with
  itself, the middle band of an odd number, shows its capacitor as its own
  image, which stands between nets that are each their own mirror image. A
  paired capacitor whose row no statement pairs with its pair's row is refused,
  saying what to write.
- The rows of transistors without an axis beside the pair are checked as before:
  a statement's pair doesn't make `place_rows` hold them to the schematic's
  pairs, where no row has an axis of its own.
- The statement holds the pair's wires as it holds any points: write them as
  images, each strap or wire of one capacitor with its image at the other's, and
  the gaps to a rail between them are kept alike.
- A procedural layout states the same row pairs with `images` on `frame` or
  single-frame `place_rows`
  ([procedural_layouts.md, The rows](procedural_layouts.md#the-rows)); a
  single-frame subcell may pair passive rows top to bottom when its layout
  states a whole-frame `mirror_y` (without `within`) or calls
  `top_to_bottom(...)` before `place_rows(...)`, which records its own
  top-to-bottom fill/axis flag (`Part.top_to_bottom`, never inherited from
  callees and conferring no pair credit by itself), verified horizontal
  `mirror_y` paired devices (`Part.top_to_bottom_devices`, never `half_turn` and
  never schematic child-block instance rows, with Stick subcell transistor rows
  verified on placed geometry and composed device-by-device across lone 0°/180°
  callees), vertical `|` paired devices (`Part.left_to_right_devices`,
  explicitly required for vertical pair credit and kept apart so a dual-axis
  subcell keeps left-to-right fill in its parent while an unpaired vertical axis
  never credits an unmirrored pair), and horizontal axis height
  (`Geometry.twice_axis_y`, refusing disagreeing sources before writing a
  height), while scoped `mirror_y(within = ...)` or `half_turn` without
  whole-frame `mirror_y` in a stick subcell, `half_turn` `images` in a script
  subcell, multi-frame subcells, and scripts calling `top_to_bottom(...)` after
  `place_rows(...)` remain refused (flat multi-frame block layouts keep their
  midpoint axis height for
  `frame(..., top_to_bottom = True, images = [(_, _, "half_turn")])`).

A passive row needs no transistors. A frame of passive rows stands beside frames
of transistors (see [Frames side by side](#frames-side-by-side)). A tap row on a
ground port among passive rows alone is a substrate tie, centred on the axis and
spanning them, as beside rows of cells: a capacitor ties no substrate, and a
diagram's rail is such a tie as a tap row is (Ledare's `mim.stk` ties its
substrate so beside its capacitor).

### Rows of capacitor units

A row of capacitor units, `capacitor_units(name, pattern, legs = ...)` in a
procedural layout, `units := capacitor_units(pattern, legs = ...)` in a stick
diagram (or `CapacitorUnits(places, name, legs, turned=..., right=...)` from
`ledare.layout.rows.native` in Python rows tests), stands among the rows as a
row of a capacitor does. At each place of its pattern it draws one unit of the
schematic's capacitor named there, as `passives.capacitor_unit` draws one, a top
plate on a bottom plate of its own, with the PDK's markers and its own fill
exclusion, and nothing at a `-`, for an array whose units are dealt over a grid,
as a common centroid's are, or for a symmetric pair about a vertical axis (`|`).
A script writes it
([procedural_layouts.md](procedural_layouts.md#rows-of-capacitor-units)), and so
does a diagram without subcells
([stick_format.md, Passive rows](stick_format.md#passive-rows)), whose wire of a
track in the row's channel takes its feet. A script's rows:

```python
placed = place_rows([
    capacitor_units("upper", "C1 CD", legs = "down"),
    capacitor_units("lower", "C0 C1", legs = "down", turned = {part("C0"): 180}),
    rail("tie", net("vss")),
])
foot = placed.contacts["lower.C1.b.0"]  # the leg's foot
```

- Its places stand at one pitch, the units' extent across as drawn and the
  capacitor rules' space between bottom plates (1.2 µm), an empty place keeping
  its pitch, and the row is centred on the axis by its places, so rows of as
  many places stand column over column. A row's units are of one capacitor
  class, which one rule draws, and of one extent as drawn, across and along, or
  the placement refuses the row, naming two.
- A capacitor may stand at many places, in several rows of units of one frame,
  its units together as many as its multiplier, and in no row of its own
  (`capacitors`): the placement refuses the rows otherwise, naming the
  capacitor, its count and the rows, and placing frames side by side refuses a
  capacitor's units in two frames, as it refuses any passive device drawn in
  two. A layout's subcells, a script's or a diagram's, may each draw some of a
  capacitor's units, the layout's rows then as many as its own count of them
  ([procedural_layouts.md, Subcells](procedural_layouts.md#subcells),
  [stick_format.md, Subcells](stick_format.md#subcells)). `NativeRows.plates`
  gives each one's units, and `finish` counts a capacitor's units by the top
  plates among the drawing's shapes, not by its rows' patterns.
- Each unit has a leg of the bottom plate's metal, on the row's `legs` side,
  "down" or "up", towards the channel that its net's track stands in: centred
  under the unit, as wide as a via's pad of one cut between the bottom plate's
  metal and the metal above, and as long as the PDK's decks take the bottom
  plate to reach past its edge, at least as long as it is wide: 0.46 µm on
  gf180mcuD (`CapacitorLayout.plate_reach_nm`, 1.06 µm from the top plate, less
  the plate's 0.6 µm around it) and 0.32 µm on sky130A.
- Its contacts are each unit's terminals, `"{row}.{capacitor}.a.{k}"`, the pad
  over its top plate on the metal above the bottom plate, and
  `"{row}.{capacitor}.b.{k}"`, the leg's foot, a window of the bottom plate's
  metal as wide as the leg and as long, at its end; k counts the capacitor's
  units in the row from the left. Route a bottom plate from its foot, never from
  the plate: a stub on the plate's metal from the foot to a via in the channel.
- Its bound, `row.<name>`, is the box of its conductors and cuts, the legs among
  them, so it ends at the feet, and keeps other metal of the bottom plate's
  layer the plate's space, whatever its net, as a row of a capacitor's does: as
  the feet stand where the decks' plate ends, or beyond, a pad that an order
  keeps beyond the bound stands the space from the plate as the decks take it.
  Its envelope holds the legs too, so the gap to the next row, the channel, is
  measured from the feet.
- `turned` turns a capacitor's units, each about its own centre, 90, 180 or 270,
  counterclockwise; its leg doesn't turn, and leaves on the row's side from the
  edge that then faces it, as long as upright. A unit turned a quarter is as
  high as it is wide; the pitch and the row's height follow the units as drawn.
  A capacitor that isn't square has its units turned a quarter in every row of
  units or in none, which the placement checks, as LVS compares one width and
  length for all of its units; the cell records each unit turned a quarter with
  its top plate, as it records a turned row of a capacitor, so that LVS compares
  it swapped.
- On gf180mcuD each unit's bottom plate keeps its own fill exclusion, which
  `finish` refuses within 20 µm of another unmerged (DE.4): the rows merge none
  unasked, and keep the exclusion's space between them, across the rows between
  them too. A script's `exclude_fill` names the passive rows to merge, and the
  rows' placement keeps no fill exclusion's space between two passive rows of
  one `exclude_fill`, neighbours or not, where no row of cells stands between
  them; a capacitor's rows may stand in several `exclude_fill` statements
  (keeping DE.4's 20 µm between groups, e.g. to stay under DE.3's area limit) or
  some in none, each unit keeping its own exclusion
  ([procedural_layouts.md, Rows of capacitor units](procedural_layouts.md#rows-of-capacitor-units)).
- A row of capacitor units' pattern takes at most one `|` for an axis, e.g.
  `"C1 | C2"`, `"C1 C2 | C1 C2"`, or `"CD C1 - | - C2 CD"` (carried in
  `CapacitorUnits.right`, `None` without `|`). Its halves must have equal
  lengths, and an empty place `-` must mirror an empty place; halves of
  different lengths or an empty place opposite a capacitor are refused at
  declaration. Places mirror across the axis (the first of the left half with
  the last of the right), and a pair's units must be turned a quarter both or
  neither. Every unit of a capacitor must have units of one capacitor as its
  images across every row that draws it (whether mirrored by `|` or paired top
  to bottom by `images`); a mirrored row of units pictures its pairs to
  `place_rows`, holds their plates to the circuit's symmetry as above, and
  switches on the transistor rows' pair check as a row with an axis of its own
  (while two rows of units without `|` paired only by `images` do not). A
  subcell of one frame that draws a capacitor pair in a mirrored row of
  capacitor units carries that vertical axis at x = 0 (as a subcell with a
  mirrored row of resistors does; a subcell of frames side by side has no one
  axis), so its parent's pairs check credits the pairs that it owns. The
  placement checks that the drawn row's netted shapes (conductors and cuts with
  a net, markers aside) are their own mirror images about x = 0, and refuses a
  row whose span or whose units' drawn width across the row isn't a multiple of
  two grid steps so its axis or a leg's middle falls between grid points.
- Two rows of capacitor units can also be stated as top-to-bottom images with
  `images` on `frame` or single-frame `place_rows` (`"mirror_y"` or
  `"half_turn"`), with legs on opposite sides (`"up"` and `"down"`), checked by
  the same mirror check on netted shapes, pairs check and plates check; the two
  forms combine when they agree on every unit's image.
- A script leaves each foot by a stub to a via that an order holds beyond the
  row's bound; the host refuses a via on a foot, and a stub that no such order
  holds. A diagram's expansion writes the stub, the via and the order of each
  foot that a wire of a track in the row's channel takes, and is held to the
  same rule.

### Rows of cells

A row of cells, Stick's `cells` and the rows' tests'
`instances("X1 X2", name="stages", mirrored=("X1",), turned={"X2": 90})` (from
`ledare.layout.rows.testing`), names the schematic's instances, each placed as
the cell that its block's own layout drew, which the placement's request carries
(`PlaceRequest.cells`, by module, and the modules below the layout's,
`modules`). The rows' placement puts each cell mirrored left to right where
`mirrored` names it, then turned counterclockwise by `turned`'s 90, 180 or 270
degrees, the cells side by side from left to right as near as the rules between
their shapes allow, their boxes' bottoms level, the row's middle on the axis
unless a `meet` or a `line_up` moves it; two neighbouring cells stand edge to
edge where both cells state `abut` at the edges that face, after their mirror
and turn, and the seam between the two holds, each two cells that face on their
own: every shape of either that reaches the edge, the metal that it exports
there, touches one of the other's; any two of theirs that touch are of one
parent net and aligned edge for edge along the seam; and any two that don't, one
of them at the edge, keep the seam's space for their layers, but two of one
merged piece of metal across the seam, through any number of others, two shapes
both within their edges keeping their cells' margins instead, unless either asks
more than its layer's ordinary space, which a margin sized by its rectangle may
not keep (a piece of wide metal, a stub of it too; a MIM capacitor's bottom
plate; a layer that the seam's table holds further for every shape), each such
shape against every layer (the inverter's `abut("left", "right")` stands two
inverters of one size edge to edge, their rails meeting, and the buffer's two,
of two heights, by the rules). Their `abut` is their authors' promise that each
keeps its margins from the edge but for that metal, whose meeting `finish`
checks for shorts and opens and DRC for notches; where the edges don't match, or
another cell, or an array that every cut across the seam would make, or metal
that joins across every seam so far into more than a cell held its piece of it
to (a wide plate of narrow ones), needs more, the two stand by the rules between
their shapes instead; and once the rows stand, a check of the final geometry
refuses a placement whose metal, merged across every seam that stands closed,
asks more than a cell's own piece of it, at a meet's source for a meet's join. A
lone cell whose module declares pairs stands with its own x = 0, its axis, on
the row's instead, unless it is turned a quarter. A mirrored row,
`instances("XP | XN", name="arrays", mirrored=("XP",))`, has halves that are
mirror images about the axis: each two cells at mirrored places one cell, one of
them in `mirrored`, the left one turned the other way (`turned={"XP": 270}`
where XN turns by 90), each pair as near the axis as the rules between a cell
and its image allow. A stick diagram's or procedural layout's `line_up` moves a
row, or a mirrored row's half with its image, across so that the middle of its
pins on a net stands at the middle of another row's of its frame, above or below
it, the move rounded towards zero to the grid, and joins nothing, as a wire of
the net joins the pins (`Declarations.line_ups`); its `meet`, a `line_up` whose
pins touch, moves one so that its pins on a net stand at a neighbouring row's,
pin for pin (`Declarations.meets`). The rows' placement refuses either where it
can't, and places both in one order, each row once the rows that its statements
read stand; both are sent to `place_rows` and to the drawing program with the
rows, so that a lowering's placing again lines the rows up again. The row stacks
among the others by the rules between its cells' shapes and theirs where they
face, a meet's pins' metal keeping no space, and edge to edge with a row of
cells below it across a gap pinned at 0 (`exact_gap`) where every two of their
cells that face, within the rules' and the cuts' reach, stand flush with their
rows' facing edges and abut there, the seam of each such pair holding, and no
array or joined metal through every row below asks more, else by the rules; it
is outside wells, as a passive row is; a frame of rows of cells may hold tap
rows and no transistors, each a substrate tie spanning the cells where they
stand, a row lined up past the others among them. Its contacts are its cells'
pins, `stages.X1.y`, on the layout's nets, each a `rail` where it spans its cell
edge to edge and else a `terminal`, several pins of one port `stages.X1.a.0`,
`stages.X1.a.1`, in the cell's order. The row reads every cell's own shapes on
the metals that blocks route on, `m1` to `m5`, and the cuts between them, as a
parent routes over a block there and the block's fill gives way. The row's bound
stands for the other layers, none of the routing's metals; its cells' shapes on
those metals and cuts are objects of their layer and net (`metal.stages.X1.0`),
a metal's with the space that other shapes keep from it as its own
(`native.object_spaces`, more from a piece of wide metal), and, where less, the
space that the routing's shapes of its own net keep from it
(`native.object_net_spaces`): what the decks ask whatever the nets, its layer's
least space and the wide metal's, without Ledare's relaxed space, which the
layout keeps between two nets alone, as gf180mcuD's m2 asks 0.31 um of other
nets and 0.28 of its own. Its `placements` are where the layout places them, and
the bound gives its cells' boxes too (`native.object_cells`), which the layout
view draws. A row's own tracks may complete over the row. The bound stands too
for a layer that the decks can't tell from one that its cells draw below the
routing's metals, as a top plate's cuts are on via3's GDS layer on sky130A, and
keeps from the routing's cuts the largest space that any rule asks between them
and such a layer, less how far within the bound that layer's shapes are, as a
MIM top plate asks 0.4 um of via3 on gf180mcuD's via4 layer. Two cells across a
seam, side by side or stacked, still keep the seam's table's space whatever
their widths. Each contact names the cuts that no via may draw on its pin's
metal or on the routing's metal of its layer joined to it, each with why
(`NativeContact.no_cuts`): those that a shape of the row's cells stands nearer
the pin than the decks ask of them, past the rules between the layers, as
sky130A's capm.8 holds via2 0.14 um from a top plate, and gf180mcuD's via3 on a
MIM capacitor's bottom plate metal, which its decks refuse (MIMTM.10), and a pin
that a meet joins to another, what the other refuses; the lowering refuses a via
that draws one there. A child that a parent lands on draws its pins clear of
them. A cell's shape on a routing metal stands too for the routing's layers on
its GDS layer and those that the decks ask more of than the rules, as a top
plate for via3. Where the PDK holds an array's cuts further apart (GF180MCU's
V\*.2b), two cells' cuts stand more than the arrays' reach apart where, nearer,
they would join into an array, each cut layer checked again wherever that moves
a cell, and a cluster taken for an array by its count and span alone, which
spaces some that the decks wouldn't read as one: more than they ask, never less.
Each pair of shapes across a seam keeps the largest space that any rule asks
between their layers, whatever their widths, nets or merging (`rows/seams.rs`:
the descriptor's figures and a table of what the decks ask beyond them,
`licon.9`'s poly contact to p+ implant among them), but a MIM capacitor's bottom
plate's space, which only the plate's own metal keeps, and none between two fill
markers of cells that one `exclude_fill` groups, each within its cell's stated
areas, whose markers the layout merges over the box of those areas, where that
box is shown to stand the space from every other marker and every other group's
box, a touching one counting as nearer, else the whole space (so grouping a row
of cells pulls its cells closer side by side when the fill-exclusion space would
otherwise govern the seam, shifting its pins across relative to ungrouped rows,
and `place_rows` refuses a group whose merged exclusion as placed already passes
the PDK's area limit, `LayoutRules.fill_exclusion_limit`, before lowering runs);
and a marker keeps the other cell's shapes that it could mark at the marked
rule's space, so that it marks none of them; a parent draws no marker over its
cells. Rows of cells one above the other, and a row of cells and another row,
keep the same table between their shapes where they face, the other row's
implants and wells among them, but the metal of a meet's pins. What no seam can
promise, other checks catch: the block's DRC of the composed cell, a dummy row
needed beside a large resistor marker (gf180mcuD's DCF.8b) and notches that the
parent's wires make between two cells; Ledare's own flat tap-distance check
(`tap_distance`), the latch-up tap distances that another cell's well can
shorten (gf180mcuD's LU.3, LU.4); and the whole die's physical verification,
gf180mcuD's density, which the block's DRC leaves out. No shape of its cells is
among `native.shapes`. A row of cells in a guard ring isn't placed; a frame
among frames side by side places one as one frame's rows do, its cells' shapes
keeping the frames apart ([Frames side by side](#frames-side-by-side)).

The drawing program (`ledare/layout/draw/`) places each cell of a row of cells
as a placement of the cell (`Geometry.placements`, each `transform` the row's),
refusing an instance placed before it, and, of frames side by side, each frame's
cells where the solve put the frame, as its rows are placed again there. It
finds each cell among the children's cells that the drawing program is given
(`--child-cells`, `child_cells::Children`) by its module's name, the Library's
`top`, not by the generator and the parameters that made its block as
`ChildCells.cell` does. The build's draw step gives a parent's children by their
module alone (`ChildCell.of_library` / `--child-cells`); a tool that draws the
parent outside a build action draws them first (`child_cells.drawn`) and passes
their Libraries to `draw` via `DiagramLayout` or `ScriptLayout`, and the row
finds them by their Library's `top` all the same. Only the modules that the rows
place are looked up and checked: where none is given of one, two different ones
are, or they are another PDK's, the drawing program refuses the row before
placing it, after the row's source, naming the instance and the module. The
drawing program reads and decodes each supplied library up front, and builds its
cell tree only when a row first places it. A lowering that widens the gaps moves
the cells with their row, in the drawing and in its lowering snapshot, whose
shapes are theirs where they then stand; as with every row, nothing else may be
drawn before the routing that widens a gap. `finish` checks them as it checks
any placed cell: each instance placed, a pin on its net's own metal (a cell's
pin is the instance's, so a parent draws its own metal to pin a port there), and
a parent's shapes kept off a cell's fill on its diffusion, its poly and
sky130A's li; on `m1` to `m5` the cell's fill gives way ([Fill](#fill)).

### Tap rails

A tap row's `m1` rail is the least that holds a via's pad either way, unless
`rail(..., width = nm)` (in a stick diagram or procedural layout;
`tap("vdd", name="mid", rail_width=nm)` in Python rows tests) states its
requested height, from the block's parameters for this PDK, for a rail that
carries current, such as a supply's that the rows' sources strap to: at least
that least, and an even number of grid steps, as a wire that continues the rail
is centred on its middle. Placement keeps the rows the space that the rail's
`m1` needs from theirs, wide metal's beyond the layer's wide width, and the
lowering takes the rail as it is drawn: a landing's pads within it, an array of
cuts across its height, and a wire that continues it as tall (a segment's
`continues`). Where the lowering widens the gaps, the rows placed again keep
their rails' widths. A matched net's enclosure rules may increase the requested
height to keep its rows of via cuts. Omit the width to use the PDK's derived
minimum. The older `rail_widths` mapping (`PlaceRequest.rail_widths` in
`rows/placement.proto`, and `rail_widths={"mid": nm}` in Python rows tests)
remains accepted for taps without their own `rail_width`; giving both is an
error.

### Gaps between rows

`gaps` says how far apart neighbouring native row envelopes stand, top to
bottom. Normally every gap is `auto` (`ledare.layout.rows.placed`; omitted gaps
in a diagram or script), which omitting `gaps` means too: as near as the rules
let the rows be, and as far apart as the routing needs, which the lowering
derives. `at_least(n)` is likewise, from n nm; a number of nm is pinned, for a
gap that something other than the routing sets, such as a parent's pins:

```python
load = row("load", "M3 | M4", sd = "up")
quad1 = row("quad1", "M1 M2 | M1 M2", sd = "up")
placed = place_rows(
    [rail("vdd", net("vdd")), load, quad1],
    gaps = [least_gap(load, quad1, 1000)],
)
```

The placer increases each gap for PDK device, implant and well clearances and
snaps upward to the grid; it also checks tap reach and maximum body-contact
distance. A passive row, and a row of cells, keeps those rules from every row
above and below it, not its neighbours' alone, so that a thin row between two
rows leaves them no nearer than the rules between their own shapes allow: two
rows of a capacitor about a substrate tie, `c1`, `tie`, `c2`, stand their bottom
plates the capacitor rules' 1.2 µm apart, and on GF180MCU, whose fill exclusion
covers each bottom plate, 20 µm apart unless one `exclude_fill` names both (see
[Fill exclusion](#fill-exclusion)). Across a row of cells, the rules between the
facing shapes hold the fill exclusions apart even where one `exclude_fill` names
both rows. A lowering that widens the gaps keeps every such pair at least that
far apart. Across a row of cells it keeps each gap at least as placed; a passive
row's bound it keeps itself, between the two rows, so the gaps between them may
trade: the rows between stand as near each other as the routing lets them, and
the passive rows' own gaps take the rest, split evenly where `alike` or a
symmetry statement holds them equal. Under a `mirror_y`, `c1`, `tie`, `c2` stand
their bottom plates 1.2 µm apart, 0.41 µm either side of the tie on GF180MCU
(0.44 µm on SKY130); `c1` over two rows of transistors and their rails over `c2`
stands its capacitors' fill exclusions 20 µm apart on GF180MCU, the transistors'
rows where the routing alone stands them. With no such statement, the slack
stands in the two passive rows' own gaps, divided as the wire that it saves
asks. Where the rows as placed keep another rule beyond a neighbour by a gap
stated wider elsewhere, as two rows in wells across a tie with the gap below the
tie stated wide, the lowering keeps each gap at least as placed, as across a row
of cells, and the bound's slack may then stand on both sides of a symmetry
statement. Tap rails span the native diffusion width. Native rows keep their
usual horizontal origin and the bottom row its primitive vertical origin. The
lowering decides the gaps that the layout lets widen in its one solve, in three
passes: its single-cut pass finds the vias whose connections a cut makes alone,
every gap free, and proves nothing of what it would draw; its decide pass solves
their rooms, the gaps and the orders that a layout leaves open under the
objective ("The lowering's objective is lexicographic: ..."), each transistor
row within the latch-up distance of the tap rows that hold it with every gap at
its least, the one that holds it alone, or the two either side that hold it
together, at a step of its limit that the solve chooses where the space to an
n-well raises it, and each row as low as it can be among the optima, from the
bottom up; and its draw pass draws once, every choice as decided, on the rows
placed again there, every row's order and x kept, the routing's pins and objects
of a row moved with it, and proves what it draws, as the decide pass does where
it draws, nothing being open. Those two passes are two requests: where the
decide pass moves the rows, the first returns its decision, the drawing program
(`draw/lowering.rs`) places the rows again on its snapshot (`Snapshot`), and the
drawing request draws on them. Applying its result places them so in the cell.
So a layout with derived gaps draws what the same gaps, stated, draw. `draw`
writes the finished cell and its GDS after `finish` succeeds. On refusal, a
caller can request diagnostic records; the error describes the rows as given,
each gap's "placed" and the obstacles' coordinates. The rows are placed again,
with their implants and wells, so tools read the final rows from
`DrawnLayout.lowered_rows`, filled from `--lowered-rows`, or use
`DrawnLayout.rows` for the converted records, and nothing else is drawn before
the routing. Where no gaps fit, or only gaps that the layout pins, the error
says what can't hold whatever the gaps, or which pinned gap needs more room, the
least gaps at which the constraints would hold, a diagnostic that places nothing
(a request with `Request.widen = false` leads with the conflict where the rows
stand instead); on pinned gaps, edit the routing or the gap, which the error
gives where more room would do (see
[lowering.md, When constraints contradict](lowering.md#when-constraints-contradict)).

### Frames side by side

`place_rows` places one frame of rows, about one axis, or frames side by side,
left to right, each a `frame` of rows (`frame` in a stick diagram or procedural
layout; `ledare.layout.rows.native` in Python rows tests), as a two-stage
amplifier's stages and its compensation, which the frames' cases draw from their
diagrams (`ledare/layout/stick/cases/frames_top.stk`):

```python
first = frame("first", [
    rail("power", net("vdd")),
    row("load", "MP1", sd = "up"),
    row("input", "MN1", sd = "down"),
    rail("ground", net("vss")),
])
second = frame("second", [
    rail("power2", net("vdd")),
    row("source", "MP2", sd = "up"),
    row("driver", "MN2", sd = "down"),
    rail("ground2", net("vss")),
])
compensation = frame("compensation", [
    capacitors("cc", "CC", contacts = "left"),
    resistors("rz", "RZ", tap = "down", turned = [part("RZ")]),
])
placed = place_rows([first, second, compensation], align = "top")
```

- Each frame's rows are placed as `place_rows` places them, about an axis of the
  frame's own, with the frame's `gaps` between them (omitted, every gap `auto`).
  Rows' names are unique across the frames, as a diagram names them.
- The frames are aligned at their top rows' tops (`align="top"`), their bottom
  rows' bottoms (`"bottom"`), the horizontal axes of named single rows — one row
  of each frame, left to right: a rail (a tap row or a resistor or diode row
  with its tap, `align = (ground, rz)`), a single-subcell row of cells whose
  subcell records a horizontal axis (not quarter-turned), or a self-image
  passive row (`DeclaredFrame.images` with `a == b`) — or, in a stick diagram
  combining `align_lines(...)` on a subset of frames with `align="top"` /
  `"bottom"` or inter-frame rail straps, a spanning tree of single-row links
  across the frames. Named rails stand with their middles level, so that a run
  along one line joins them: a resistor row's envelope holds its tap's implant,
  which reaches below its rail, so aligned at their bottoms its rail stands
  higher than a tap row's. Two aligned row axes must share grid parity (their
  difference in `2 * y` must be a multiple of `2 * grid`), or placement refuses
  them. None is the natural alignment; the layout states it. The first frame
  stands where `place_rows` would put its rows, its axis at x = 0 and its bottom
  row's diffusion from y = 0, from which `line_at` coordinates count.
- Each frame stands as near the frames before it as the rules between their
  shapes allow, as a row of cells places blocks (`spacing.clearance`, implants
  and wells among them; a passive row's drawing's clearance kept from its
  envelope as the rows above and below it keep it, a resistor's by every shape
  of the other frames, a capacitor's by their shapes on its bottom plate's layer
  alone, its top plates kept from the layers that they mustn't straddle; n+ and
  p+ implants, which no rule spaces, never overlapping), but at least the gap
  stated from the one before, between their envelopes, the boxes of their rows'.
  `gaps` gives one between each two neighbouring frames, as `place_rows` takes a
  gap between rows: `auto`, as near as the rules allow, which the lowering
  widens to the room that the routing needs; `at_least(n)`, which it widens
  likewise, for a least that something other than the routing sets, such as a
  well's edge; or a number of nm, pinned. Omitted, as above, every gap is
  `auto`.
- `native.frames` gives each frame as placed: its offset across, its envelope
  and its extent (`NativeFrame`); `native.frame_gaps` the gaps between them as
  stated, `native.frames_free` which of them a lowering may widen,
  `native.align` how they are aligned and `native.aligned` the row of each frame
  that the alignment holds; and each row's `frame` its frame's name.
  `native.stated` holds each frame's gaps in turn, and `native.adjacent` each
  gap's two rows.
- The lowering decides the gaps that the layout lets widen, between a frame's
  rows and between frames, in its one solve: each frame's aligned row held at
  its placed offset from its reference frame's, the first frame's bottom row
  where it stands, and each two shapes of two frames that the rules between them
  keep apart apart across or up and down, at the heights that it gives the
  frames; a gap between frames at least its stated least and at least the
  required gap that those rules give there, and a pinned one the larger of the
  stated gap and the required gap, as row placement places frames. The frames'
  span, their height and then their width, is the objective's rows' span. The
  drawing program then places every frame again on its snapshot where the solve
  put it, every row's x within its frame kept, a frame moving across as a whole,
  and the drawing request draws on them, the routing's pins and objects of its
  rows moved with them.
- A frame of a class with a marker, gf180mcuD's `thick_oxide`, stands under a
  band of the marker (Dualgate) that reaches past its diffusion and taps by the
  marker's enclosure (DV.6's 0.24 µm) and past its poly by its poly enclosure
  (DV.8's 0.40 µm, and what `finish` may add to a gate's end cap), and holds its
  wells. Between it and another frame the larger of the two classes' figures
  holds (NW.2b's 1.7 µm between two frames' n-wells, DF.16's 0.60 µm from one's
  n-well to the other's diffusion), the band keeps the other frame's diffusion,
  taps, poly and n-wells 0.24 µm from it, and two bands keep DV.2's 0.44 µm. A
  cell with a band at a seam keeps the seam's table's figures, which take the
  marker's view where either side draws it and keep an n-well 0.60 µm from
  diffusion and taps alike. Beside a core frame of the same rows, a thick-oxide
  frame stands 0.3 µm further off, where its n-well faces the core frame's.
- A frame may hold rows of cells, and so subcells, each frame's as one frame's
  rows place them, about its own axis: a lone cell or subcell with an axis of
  its own stands on its frame's. Its cells' shapes, every one at every depth, as
  the row's own stacking reads them, keep the frames apart by the rules above,
  each moving with its row, and the lowering keeps them so where it moves the
  frames, its frame-clearance pairs those of the cells' shapes that face a
  neighbouring frame. The seam's table between two facing shapes reads the
  layers that their two rows draw, a row of cells' its cells'. An
  `exclude_fill`'s members stand in one frame: one whose rows of cells or
  passive rows stand in two is refused, as its box would join the frames across
  gaps that the lowering moves; state one for each frame. The other frames' fill
  exclusions keep their space (20 µm on GF180MCU) from the box that a statement
  draws over one row's cells, which moves with the row, and across from the span
  of a statement's cells' areas in two rows or more, whatever the rows' heights,
  as its box grows as the lowering moves the rows apart. So a large layout of
  frames side by side can be cut into subcells, each frame holding one, each
  lowered apart (see [Subcells](#subcells)). A frame of rows of cells aligns at
  a single-subcell row of cells whose subcell records a horizontal axis (not
  quarter-turned), a tap row that it holds, a substrate tie spanning its cells,
  or at its top or bottom: a row of cells has no rail of its own. A `meet` joins
  two rows of one frame; one whose rows stand in two frames is refused, as
  frames stand as far apart as the rules between their shapes ask, and so no
  cell abuts another frame's.
- `finish` checks each frame's rows on their own: their dummies, and the rows
  that a `keep_clear` keeps clear, which are one frame's. The schematic's pairs
  are checked as `place_rows` checks them, each frame's rows mirrored about its
  own axis, a subcell's pairs credited left to right where `Part.axis` and
  `Part.left_to_right_devices` mirror them about its vertical axis, or top to
  bottom where its members are verified in `Part.top_to_bottom_devices` (leaving
  left-to-right fill to vertical pairs alone, while a pair mirrored both ways
  keeps both left-to-right and top-to-bottom fill).
- A symmetry statement speaks of its frame, so a pair that it pictures, two rows
  of a capacitor among them, is its frame's image and no more: the rows' order
  under that frame's statement is what states the pair, and two capacitors in
  two frames are no pair. Nothing but the frames' alignment puts one frame's
  axis at the height of another's. Aligning them at their horizontal axes — by
  `align_lines(...)` in a stick diagram (taking frames whose `mirror_y` has a
  rail, a single-subcell row of cells, or a self-image passive row on its axis,
  authored landmarks, and rails of any net), by naming those rows in a
  procedural layout's `align = (...)`, or by an inter-frame strap between two
  axis rails — stands both axes at one height whatever the frames' heights.
  Aligned at their tops or bottoms, two axes stand at one height where each
  stands as far from the aligned edge: for frames each its own image as a whole,
  where their heights match, and otherwise, as where a `mirror_y(within = ...)`
  leaves bands of a frame outside its region, where the distances happen to
  agree. So give a frame of a pair of capacitors beside other frames a rail on
  its axis, a tie between the two rows, to align on: without one, its axis
  stands where its rows and the alignment at the frames' tops or bottoms put it,
  as in a fixture of Ledare's 1.76 µm from its transistors' frame's, whose gate
  and drain wires then coupled 0.176 and 0.205 fF, which the symmetry test
  refuses. Each frame's strip of the fill is mirrored about its own axes
  ([Fill](#fill)), so a frame of a pair of capacitors under its `mirror_y` gets
  fill mirrored top to bottom about the height that its tie, its rows' images
  and its correspondence establish, and needs no `exclude_fill` for the fill's
  symmetry. On gf180mcuD, state one `exclude_fill` over the two rows of a
  capacitor where the matching's proximity needs their fill exclusions merged
  across the tie: without it the stacking keeps the two exclusions at least
  their space apart, which stood a fixture's top plates 21.2 µm apart, past the
  matching's 20 µm proximity; with it the fixture passes the symmetry test and
  the matching check on both PDKs. The wires between the frames are judged by
  the symmetry test alone, so write them as images, each frame's half of a wire
  under its frame's statement.

### What the placed rows give

`place_rows` takes one flat list of rows, top to bottom. Each row and tap needs
a unique name (letters, digits and underscores); transistor rows must state
`sd`. The `|` axis of a mirrored row, diffusion sharing, finger splitting and
`dummies` work as layout.md's [Rows](layout.md#rows) says. `NativeRows.row`
resolves a row by its name. Contacts have stable names, real M1 landing windows,
supporting rectangles and escape directions; `.sources` selects bundle bindings
in physical left-to-right order. Tap rails are also named contacts. These
bindings in `native.pins` are **not exported module pins**. The author must
connect and export every required net.

`native.objects` contains `row.<name>` active-region bounds,
`native.<contact-name>` supporting rectangles (including rails), and
`metal.<row-name>.<net>` per-net M1 bounding boxes. `.obstacle` on a row or
contact returns the corresponding name. `native.object_layers` gives each row's
bound the row's own layers, those that its shapes conduct on or join (its
diffusion, poly, contacts and metal, not its wells and implants), a row of
cells' those below the routing's metals, none of `m1` to `m5` and their cuts,
and a cell's shape on one of those, that layer (see
[Rows of cells](#rows-of-cells)); the other objects stand for every layer.
`draw/lowering_request.rs`'s `objects_of` builds the `Object` records that the
lowering takes, each with its layers and spaces of its own, its row, its role
there (its bound, rail, box of one net's metal or contact's support) and its
net, which the lowering's tie-breaks read in place of the names. A bounding box
can contain empty space; native shapes in the drawn cell remain the physical
clearance obstacles. The result also exposes the native shapes, actual row
envelopes and finger/dummy accounting.

Placement checks devices, body topology and mirrored pairs (the rows' own rules,
`rows/checking.rs`, and the schematic's pairs, `rows/inputs.rs`) before any
shapes are added. The drawing program registers real and dummy fingers, keeps
the rows' description for errors, and checks promised dummy placement, port
exports, device counts and connectivity in `finish`. One cell gets one set of
rows. Statements of techniques on the native rows — `shield(net, by=...)`,
`keep_clear(first, through=last)`, `spacing(a, b, times=k)`,
`min_width(nets, nm)` and `same_metal(*members, coverage=...)`
(`ledare.layout.statements`) — are checked by `finish` from the drawn cell; a
diagram and a script state their own so (see
[stick_format.md](stick_format.md#other-statements)). The statements' check
refuses them on rows that aren't placed, after `finish`, for a shield that isn't
a supply or ground port, a net shielded by two, a spacing of a net that isn't
the schematic's, or of a net from its own shield, and the same metal over
devices that aren't one of the schematic's matched groups that asks for it.

### The rows' code

Native placement is the rows' package's (`@ledare//ledare/layout/rows`): each
stage is a module of the crate `rows` there (`rows/*.rs`), tested beside it,
which Python calls through the extension `_placement`, and `native.py` places
through one call on messages, `place` (`rows/placement.proto`), which checks the
rows with `checking::native_problems` (`rows/checking.rs`). The crate
`rows_inputs` (`rows/inputs.rs`), which `rows/inputs.py` calls, derives that
request from the layout's schematic and statements and checks the schematic's
pairs; what the lowering reads of the placed rows is `rows/placed.py` and
`rows/facing.py`, in the crate `placed`; the devices' drawing is `devices/`
(`primitives.py`, `mos.py`, `passives.py`, in the crate `devices`), and the
spacing `spacing.py`, in the crate `spacing`, both through the extension
`_core`.

## Pins

A cell's pins are where a parent joins its ports, with edge reach, mating ends,
and fixed line positions declared in the layout's physical interface.

### Pins and the edges a parent joins

Which edges a port reaches and offers for abutment is declared by the layout's
physical interface (`interface(...)` with `reaches(...)` / `continuable(...)`),
not on schematic ports. Which wires are a port's pins, and how far they reach,
is technique, which the layout states: a stick diagram's `to` takes a wire or a
column on to an edge of the cell, which `interface(exports = [...])` exports, as
a procedural layout's `boundary` ends a port's wire there
([lowering.md](lowering.md#the-graphs-things)), and exporting a column whole
(`expose(port("clk"), col)`) makes it a pin over its whole length, wherever its
ends are: from the bottom edge to the top, from the join where it starts to an
edge, or between two joins ([stick_format.md](stick_format.md#edges-and-pins)).
A pin beyond the places that its wire joins is only pin, which a parent joins at
one height: the rest of it adds capacitance, and couples to the wires beside it.

In standalone parasitic extraction, each top-cell pin rectangle attaches to its
net's resistor network at one point: its centre (rounded on Magic's internal
grid, exact for even-width pins and reflections about 0, within one internal
unit on odd-grid rectangles about a translated axis; within the tile holding or
nearest that centre). Separate pin rectangles of the same port each attach at
their own centre and are joined into the port node, while incidental tile splits
along a single pin rectangle neither add extra port attachments nor short the
wire along its length. This gives a symmetric modelling convention for
standalone checks without depending on Magic's internal tiling; when the block
is placed in a parent, its pins are replaced by the parent's drawn connections,
so any resistance difference from where a parent actually lands along a strap is
captured by the parent's own flat extraction.

For blocks with an authored `interface(...)`, post-lowering checks verify every
declared `reaches(...)`, `continuable(...)`, and `line_at(...)` guarantee
directly on the finished cell geometry.

### Stated pin positions

Where a pin or landmark stands is part of the block's layout, fixed before any
parent exists: a parent never changes it, and places the block so that its pins
meet a neighbour's. A block that a parent needs to meet at a given coordinate
states ordinary length parameters in its parameters proto and constrains the
relevant line with `line_at(...)` (either in `statements` or in `interface`
`guarantees`, in both top-level and private subcell drawings).

Coordinates are in the cell's own frame: x from the axis (x = 0) for rows, y
from the bottom of the lowest row's diffusion (y = 0) for rows; for frames of
rows side by side, the first frame's axis and its lowest row's. The lowering
enforces each `line_at(...)` as a `BoundLine` constraint in the block's own
solve ([lowering.md](lowering.md#the-graphs-things)), and post-lowering
verification checks it in exact quarter-nm on the drawn cell. A block's
parameter files state the coordinates that the parent it is drawn for needs, as
the StrongARM's `input_offset` does for the SAR ADC's DAC under it
([blocks/strongarm](../blocks/strongarm/README.md#standing-on-the-dac)); an
arrangement for another consumer is a variant of the block, which states what
differs from its block's parameters in its files (see
[writing_a_block.md](writing_a_block.md#variants)).

## Blocks of blocks

A block's layout places its children in a row of cells of its stick diagram, as
the buffer does
([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)), or of its
procedural layout, as Ledare's fixture `paired` does
([procedural_layouts.md, Rows of cells](procedural_layouts.md#rows-of-cells)):

```python
place_rows([cells("pair", "X1 | X2", mirrored = [part("X1")])])
```

- The layout draws no child and imports no child's layout module: it is given
  its children's cells as data. The build gives a parent's layout action the
  cells that its children's own layout actions drew, from the targets that it
  names in `children`; a tool or a test that draws a parent outside a build
  action, at sizes that no target declares, runs the Rust steps as subprocesses
  through `DiagramLayout` or `ScriptLayout`, drawing the children first with
  their own layouts and giving their cells to it, as
  `child_cells.draw(buffer, p, pdk, [inverter])` does, `buffer` and `inverter`
  their diagrams' layouts (`DiagramLayout`), as a script parent is given them
  too (`ScriptLayout`); a sweep and a standalone golden test draw them so with
  the layouts of the children that the block's target declares, and theirs
  (`--child-layout`). The matching check draws none: it reads the cells that the
  children's layout actions drew. An instance whose cells aren't given fails,
  naming the instance and the fix.

`finish` checks that each instance of the schematic is placed once, by a row of
cells or by `Cell.place`, naming those that aren't. A cell placed in another is
drawn once however often it is used, and LVS compares each cell with its own
subcircuit. A block may offer parameters that change only its layout.
Independent hierarchies may choose different layouts of the same circuit;
`finish` checks that every module has one layout within the hierarchy it
finishes, including nested blocks. Equal cells share one library entry;
different cells of one name fail before the connections are checked. A parent
reaches a child's pin from outside the child's cell, as a diagram parent reaches
the divider's m3 pins at its edges (`blocks/voltage_divider`'s
`voltage_divider_parent.stk`), or lands on it from over the child, on any of
`m1` to `m5`, by a via whose pad the pin holds.

### Cells that abut their neighbours

Blocks compose the way a designer composes them by hand. A child's layout never
depends on its parent: its pins are where its own layout puts them, reaching the
edges its physical interface offers, at coordinates that its parameters may
state via `line_at(...)` ([Stated pin positions](#stated-pin-positions)). The
parent adapts locally: it places the children, moving and mirroring them, so
that their pins meet, or draws a short route of its own between pins that don't
line up. Nothing is solved across the hierarchy.

Pins meet best by abutment, the children edge to edge with nothing between them.
A stick diagram or procedural layout states the abutting sides:

```python
abut("top", "bottom", "left", "right")    # the StrongARM's
```

Or on two edges alone:

```python
abut("top", "bottom")
```

`abut()` without sides is refused: a side keeps its margins only where the
routing places that edge (a diagram's wire reaches it), so a cell names the
sides where it meets its neighbours.

It then keeps every shape its margin from those edges (the crate `margins`):
half its layer's spacing, or, for a shape that needs more space around it (wide
metal, a MIM capacitor's bottom plate), what it needs less the half that a
neighbour's narrow shape keeps. So two such cells keep the rules' spacing across
them, but for the shapes that are to meet a neighbour's: a wire that the routing
ends at that edge and exports (a wire to a pin at the edge, a strap) or that
takes a rail on to it. The lowering of a diagram or a script keeps that margin
where it places the edges that its wires reach, and `finish` checks it from the
drawn cell, naming each shape too near an abutting edge. Rules between two
layers are DRC's. The cell records the sides where it abuts (`Geometry.abutting`
in `ledare/layout/cell.proto`), so that a parent reads them in the child's
library. A cell that abuts is larger by its margins (the StrongARM, drawn to
abut on every side with its inputs' jogs, is 16 % larger on gf180mcuD, whose
wells keep 0.7 um from its edges, and 20 % on sky130A), and a parent that places
cells by their clearance, as a row of cells does, needs none, so the rule holds
only for the cells that state it.

Supplies compose by abutment and straps, by a convention of each PDK: a tap
row's `m1` rail drawn on to the cell's left and right edges continues into an
abutting neighbour's rail at the same height, and a strap, a vertical `m3`
column from the bottom edge to the top, exported whole, lets a parent's
horizontal `m4` grid land anywhere along it. A stick diagram draws both and
exports them in `interface(exports = [...])`
([stick_format.md](stick_format.md#edges-and-pins)).

`blocks/dac_comparator` composes a SAR ADC's DAC and its comparator so, from its
stick diagram: the comparator, which abuts its neighbours and states where its
inputs stand, in a row of cells on the two capacitor arrays, a mirrored row of
cells, whose rows abut (`exact_gap(comparator, arrays, 0)`), each array moved so
that its top plate's column, which its own layout places, stands under an input
(`meet`); the pins meet at the seam with no wire between them, the comparator's
rails go on across the arrays' tops to the cell's edges, at their own width, and
each array's ground column, on m2, goes on up from the array's top edge to the
ground rail, which a via1 joins.

## Resistors and capacitors

A block draws its resistors and capacitors in rows of its diagram or its script
([Rows of resistors and of a capacitor](#rows-of-resistors-and-of-a-capacitor);
[stick_format.md, Passive rows](stick_format.md#passive-rows)), each drawn as
the device library draws it (ledare/layout/devices/passives.py).

- A row of resistors draws matched resistors of one size side by side, each
  multiplier a strip, with a substrate tap for their body terminal: the body net
  is the substrate's.
- A row of a capacitor draws its multipliers on one bottom plate. Its width is
  along x, as Magic extracts it. Turned a quarter (the row's `turned`), the cell
  records it (`Cell.turned`), and LVS and the extraction take it at its own
  width and length (see [Checks](#checks)). A capacitor that isn't square can't
  have some units turned a quarter and others not (a row of capacitor units),
  which the rows' placement refuses, as LVS compares one size for all its units.
- A capacitor's plates are on the metals a parent's wires use (`m3`/`m4` on
  SKY130, `m4`/`m5` on GF180MCU): a parent's route over such a block keeps the
  space its bottom plate needs (1.2 um) and that of wide metal, so it needs pins
  that reach above or below the capacitor.
- A descriptor may also name layers that the top plate must not straddle
  (`CapacitorLayout.no_straddle`): on sky130A, nwell, diff, tap, poly, li, m1
  and m2, capm.10 by the decks' reading one metal up, not SkyWater's N/A figure.
  Shapes are disjoint from the plate or enclose it, even on the capacitor's own
  nets. Abutment is allowed; an edge under the plate is refused, including a
  shape wholly inside it. The lowering keeps its routing so, and `finish` checks
  every shape of the cell and of its placed cells. A PDK without the list draws
  as before.
- On GF180MCU, NDMY over a capacitor's bottom plate, and a unit's, keeps the
  foundry's fill out, which DRC would otherwise ask for under a large one
  (DCF.1a). NDMY shapes are 20 µm apart or merged (DE.4): capacitors closer
  together in a block need NDMY over both, an area that the block states (see
  [Fill exclusion](#fill-exclusion)), and a row of cells keeps blocks with it
  that far apart.
- On GF180MCU, a channel within 20 µm of NDMY or RES_MK larger than 80 µm both
  ways, a capacitor's of more than about 78 µm a side or a stated area's, needs
  a contacted substrate tie between them (DCF.8b and DCF.11b): a tap row of the
  substrate's net between the passive row and the transistor row, `tap("vss")`,
  the transistors' own tap row where that is enough. `finish` refuses a cell
  that leaves a channel without one, naming its row and the tap row to state.
- On GF180MCU, each top plate carries MIM_L_MK, which marks the capacitor's
  length for the foundry's LVS (MIMTM.12), and without which the PDK's KLayout
  LVS deck sees no capacitor: a strip 0.1 µm deep inside the plate along its
  edge at y = 0, across its width (`CapacitorLayout.length_marker`). It turns
  and mirrors with the plate.

The RC of Ledare's passives fixture, `ledare/tests/passives_fixture/rc.stk`, and
the RC low-pass, `blocks/rc_lowpass`, draw their passives as rows of their
diagrams instead, below, which land on each PDK's plates as it asks.
`blocks/voltage_divider`'s procedural block, `voltage_divider_procedural`, joins
resistors on a row of them by a script instead (see
[procedural_layouts.md](procedural_layouts.md)).

Resistors that stand among a block's rows, or that a diagram routes, as the
voltage divider's units and the resistor-load preamplifier's loads are, are a
row of `place_rows` instead, `resistors("loads", "R1 | R2", tap = "down")` in a
procedural layout (or
`loads := resistors("R1 | R2", body := rail(net("vss")), tap = "down")` in a
stick diagram), drawn as the device library draws them, centred on the axis and
stacked among the other rows by the rules between their shapes and the drawing's
clearance, which a lowering places again with them; a stick diagram joins their
terminals by net (`contacts(chain)` in a strap on `out`, see
[stick_format.md](stick_format.md#passive-rows), and
[Rows of resistors and of a capacitor](#rows-of-resistors-and-of-a-capacitor)
for the row). So is such a capacitor, a row of its own,
`capacitors("cc", "CC", contacts = "left")`, drawn as the device library draws
it, its top plates centred on the axis; the lowering keeps other metal of its
bottom plate's layer the plate's space (1.2 µm) from unrelated metal, and keeps
its top plates from straddling the restricted layers. A diagram lands on its
terminals, by net, from the metal above the plate. Passive rows that stand
beside the rows rather than among them, as a Miller compensation does beside its
stages, are a frame of their own, placed beside the rows' frames
([Frames side by side](#frames-side-by-side)).

## Diodes

A block repairs a gate whose wire breaks its antenna ratio with a junction diode
on the gate's net, which the decks credit by its area: the N+ diode in the
substrate, the diode class `ndiode`, its anode the substrate's net and its
cathode the gate's, or the P+ diode in an n-well, `pdiode`, its anode the gate's
net and its cathode the well's, a supply.

```python
"D1": diode("ndiode", w = 2000, l = 2000, at = (10, 10)),
```

among a drawn schematic's `parts`, with `wires` or `labels` connecting its anode
`term("D1.a")` and cathode `term("D1.c")` (for example
`label(net("vss"), at = term("D1.a"))` and `label(net("g"), at = term("D1.c"))`,
[schematic_format.md](schematic_format.md)), or, in a script,
`diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 2000, l = 2000)`.

- A row of a diode draws the diode's diffusion, its width along x and its length
  along y, in its implant, under the class's marker (GF180MCU's DIODE_MK,
  SKY130's areaid.diode), with its contacts and the metal over them up to `m1`,
  its terminal; and a tap of the other implant below it, whose rail on `m1` is
  the other terminal, the substrate's or the well's, as the PDK's generators
  draw them (`DiodeLayout` in pdk.proto). A diode is a device of its circuit:
  both LVS, Ledare's and the PDK's KLayout deck, extract it as its class's cell
  at its drawn area, and none without its marker (`foundry_lvs_test`).
- On GF180MCU the N+ diode and its tap are in LVPWELL, which GF's KLayout LVS
  takes the anode from, and finds no N+ diode without. On SKY130 its tap is a
  ring around it, whose lower side alone is contacted, as SKY130's KLayout LVS
  takes the anode from the holes of the p-taps around it; a wire leaves the
  diffusion upward over the ring's other sides.
- The conformance suite's repaired antenna fixture (`repaired_antenna` in
  ledare/signoff/hazard_fixtures.py) writes the device library's drawing of one
  (`passives.diode`), 2 µm square, into its cell beside a gate whose m1 wire is
  about eight times each PDK's limit, which then breaks no rule, in its cell or
  in a cell of its own.
- Its models simulate it: SKY130's vary with the MOSFET corners, whose sections
  hold them, and GF180MCU's are at their typical corner at every corner, as GF
  gives them corners of their own that pair with none of Ledare's.
- A stick diagram or a script draws it as a row of its own among the rows,
  `diodes("D1", body := rail(net("vss")))` and `diodes("guard", "D1")`, its
  tap's rail the row's, its other terminal the row's contact, which the routing
  joins ([stick_format.md, Passive rows](stick_format.md#passive-rows);
  [procedural_layouts.md, The rows](procedural_layouts.md#the-rows)).
- No block draws a diode yet, as every block passes the antenna rules of both
  decks.

## Shapes

Coordinates are integer nanometers on the PDK's grid. Layers have the same names
on every PDK, mapped to GDS layers by the PDK's descriptor (`layout` in
`pdks/<pdk>/<pdk>.txtpb`):

| Layer | What |
| -- | -- |
| `diff`, `tap` | Diffusion of transistors and of taps |
| `poly` | Gates and poly wires |
| `li` | Local interconnect (SKY130 only) |
| `m1` to `m5` | Metals |
| `contact`, `mcon`, `via1` to `via4` | Cuts: diffusion and poly to the first conductor, `li` to `m1`, `m1` to `m2`, ... |
| `nplus`, `pplus`, `nwell`, `npc` | Implants, wells, SKY130's nitride poly cut |
| `resistor`, `capm`, `capm_via`, and markers | Resistor bodies, MIM capacitors' top plates and their cuts, and the PDK's markers around them, which the passive rows draw |

A pin must be on the shapes of its net. A block states its shapes and pins
through its stick diagram or its procedural layout; Rust drawing tests build
`Shape` and `Pin` records on `Geometry` (`ledare/layout/cell.proto`) directly.

`Rect.centered`, `grown`, `moved` and `Rect.bounding` help with arithmetic. A
procedural layout reads the PDK's rules through `rules()`
(`rules().width("m2")`, `rules().space("m2")`,
`rules().enclosure("m2", "via1")`), and Rust code through `tech::Tech`.

On a PDK whose descriptor gives G13's width figure, `finish` also widens the
cell's metal and pads its cuts where room allows: see
[G13: wider lines and end pads](#g13-wider-lines-and-end-pads).

For arrays of passives, a row of capacitor units draws one of a MIM capacitor's
multipliers on a bottom plate of its own at each place of its pattern (see
[Rows of capacitor units](#rows-of-capacitor-units) and
[blocks/cdac](../blocks/cdac)); a block without transistors ties its substrate
to a net with a tap row of the net, a substrate tie.

### Fill

Every layout carries its own fill. After the layout action draws the cell
(`<block>_<pdk>_drawn.gds`), a second action runs the PDK's configured fill tool
(`ledare_pdk.fill`, configured by `<pdk>_fill.txtpb` while the fill policy stays
in the descriptor; see [pdks.md](pdks.md#layout-tools)) with the PDK's own
generator, GF180MCU's KLayout fill scripts or SkyWater's Magic fill style, and
writes the block's GDS (`<block>_<pdk>.gds`), which every check reads: DRC, LVS,
extraction and every post-layout spec include the fill, which extraction reads
as floating metal, and the Spec line of the sign-off table says so after layout.
The fill keeps a ring inside the block's box, as wide as the generator keeps its
fill from anything that a neighbour may draw beyond it, so a block needs nothing
of its neighbours; and the box then gets the PDK's marks, which keep a parent's
fill and a chip's off it (SkyWater's waffle drops; GF180MCU's `Metal1_BLK` to
`MetalT_BLK`, `PR_bndry` and two blockages of its diffusion and poly fill,
`COMP_BLK` and `Poly2_BLK`). A block whose schematic declares mirror images gets
fill mirrored across its axis, x = 0, inside the symmetric band `[-half, +half]`
that its drawn box `(x0, y0, x1, y1)` spans on both sides of x = 0
(`half = min(-x0, x1)`), with the generator's own fill beyond the band when
`-x0 != x1`. Where the layout also asks for fill mirrored across the middle
(`Cell.top_to_bottom`: a `mirror_y` without `within` in a one-frame stick
diagram, or `top_to_bottom()` in a procedural layout), the fill is mirrored
across the drawn box's middle row `y = (y0 + y1) / 2` as well: inside
`[-half, +half]` it is mirrored across both x = 0 and the middle row (so
invariant there under `mirror_x`, `mirror_y`, and a half turn about
`(0, (y0 + y1) / 2)`), while beyond the band it is mirrored across the middle
row alone (not across x = 0 or by a half turn). That suits a drawing that is its
own image top to bottom or by a half turn (for example, a bank whose crossing
tracks are half-turn images). Nothing checks the drawn geometry against the
flag: mirroring keeps fill off the union of real shapes and their images, so a
stray flag cannot put fill on metal, but where the drawing is neither kind of
image it can drop fill squares (down to none on a small top-to-bottom asymmetric
block). With the fill mirrored across the middle, the fill action must know how
each well or thick-oxide boundary that a fill rule measures continues across the
middle row, and refuses a layout where it can't be sure, naming the layer, the
shape, and how to fix it (redraw the boundary as one rectangle across the row or
overlapping rectangles past it, or stop requesting fill mirrored across the
middle when the layout isn't top-to-bottom symmetric). That refusal does not
depend on whether the drawing is symmetric, and is separate from the unchanged
refusal about the axis: for example, a single rectangle across the middle row
fills (even unevenly), whereas two mirrored rectangles meeting at a 70 µm middle
row are refused; likewise, an L-shape spanning 60 to 90 µm across a 70 µm middle
row is refused, whereas an L-shape spanning 70.002 to 90 µm across a 70.0025 µm
middle row (starting 0.5 nm below the row) fills.

A layout of several frames side by side is filled strip by strip, each frame's
strip about that frame's own axes, rather than about the first frame's axis
alone. The drawing cuts the cell's box across into one strip for each frame
(`Cell.strips`), over the box's full height, the first strip from the box's left
edge and the last to its right edge. Between two neighbours the seam stands in
the gap between their rows' envelopes, at the gap's middle rounded down to the
grid, unless a frame mirrored left to right needs it elsewhere to keep its strip
as wide on each side of its axis as on the other: then as near the middle as
that need allows, within the gap. Where two mirrored neighbours' needs conflict,
the seam stays at the middle. A strip spans its gaps, so a frame's end columns
and the tracks that reach past its rows are mirrored with it. A strip's fill is
mirrored:

- **left to right** about its frame's axis, x = where the frame's rows' x = 0
  stands once placed, where the frame's rows mirror a pair of the schematic's,
  two different devices, about it, or where the frame's statements include a
  `mirror_x` without `within`, which states its wiring mirrored though it may
  hold no pair;
- **top to bottom** about its frame's axis height, where the frame's statements
  include a `mirror_y` without `within`, or where a procedural layout's frame
  states `top_to_bottom = True`; the height is what the layout establishes,
  never a guess: the statement's correspondence's centre, the midpoint of each
  two rows of a capacitor, of capacitor units or of resistors that it makes each
  other's images, the centre of a rail that it makes its own image, and the axis
  of a subcell that is its own image top to bottom, where the statement says
  that it relies on it by naming its row of cells (a `mirror_y`'s `axis`; a
  procedural frame names its rail, its correspondence or its row of cells as
  `axis`, or takes its `images`). A subcell's own drawing records that height in
  its cell, as its own sources give it (`Geometry.twice_axis_y`), and its
  placement moves it into the frame; a quarter turn lays it across, which is
  refused. The drawing refuses a frame whose sources give two heights, naming
  each, one with none, and one whose statements stand about two heights;
- **both ways** inside both of its bands, so that its fill there is invariant
  under a half turn about the frame's centre too.

A strip's left-right band is the part of its width symmetric about its axis, and
its top-bottom band the part of the box's height symmetric about its axis
height. A frame that holds no pair and states no such symmetry, such as a bias
frame, keeps the generator's own fill, beside its neighbours' mirrored squares,
and so does a strip's part beyond its bands. Every square stands inside its
strip, half the generator's space from a seam with another strip. The gate is
the same: the PDK's mirrored fill, and a schematic that declares mirror images.
A layout of one frame keeps the rule above, and `Cell.top_to_bottom`.

When the top cell's fill is mirrored across the middle, or any of its strips is
mirrored top to bottom, a separate counting action
(`<block>_<pdk>_fill_mirrored.binpb`, the `fill_mirrored` output group of
`<block>_<pdk>_layout`, consumed only by sign-off) counts the top cell's own
fill polygons (excluding placed children's fill) against mirroring across the
axis alone, with every strip's top-to-bottom mirror dropped, by fill layer; if
the axis-only comparison's generator reports failure (exiting with a non-zero
code, writing no output, or writing an invalid fill GDS) or the axis-only
mirrored fill refuses the layout, the counting action still succeeds and records
a fixed reason beside the top cell's actual count so a comparison failure cannot
block the filled GDS or downstream checks (such as DRC), while fatal faults of
the counting action (such as a missing or signalled tool, corrupt input, or I/O
error) leave the filled GDS untouched but still fail the sign-off report that
the DRC test reads. The sign-off table lists the result as an ungraded `Note`
line "Fill mirrored across the middle" (left out of the Rules pass tally; it
names the frames whose strips are mirrored top to bottom; a layout whose top
cell's fill isn't mirrored across the middle, including a parent whose only
flagged cell is a placed child, has no such line). The render
(`<block>_<pdk>_render`) hides the marks.

A parent fills its blocks first, as each fills itself, and then its own area
around them. It routes over a block on any of `m1` to `m5`, the metals that
blocks route on, where the block's fill gives way to its metal (below), and
neither states anything for it. Every block has its fill and its marks on every
layer that the PDK fills.

A parent's shape over a block on another layer that the block fills, its
diffusion or its poly, or sky130A's li1, beyond the ring at its edge and its own
shapes and pins, fails the parent's `finish`, which names both, as two blocks
whose boxes overlap do; on `m1` to `m5` a short with the block's own shapes is
the connection check's, and a space to them DRC's. On a PDK whose rules cap the
top plate over one merged bottom plate (GF180MCU's MIMTM.11, 10,000 µm² of
FuseTop on one Metal4; SKY130 has no such rule), `finish` merges the capacitors'
bottom plate's metal of the whole layout, the parent's and every placed block's,
as the PDK's deck merges it, shapes that meet at a corner joined, and refuses a
piece whose top plate passes the limit, naming the rule, the area against the
limit and each block whose top plates the piece holds. So a parent may join
blocks' bottom plates on their metal, through the blocks or around them, while
the plates that it joins hold no more than the limit together. The block's
results hold its whole fill and nothing that a parent draws over it.

Where a parent's metal on `m1` to `m5` stands over a block, the block's fill in
the parent's layout gives way to it: the parent leaves out, for that placement
alone, the block's squares that the PDK's generator keeps from that metal, on
its layer and on the layers beside it, and a block that its parent places gives
way to the metal of every cell above it too. So two placements of one block can
hold different fill, and a wire of the parent's can run through a block's
interior with no statement of either's, as `crossed`'s wire on `m5` runs through
its first RC (`ledare/tests/passives_fixture/crossed.stk`). Only the fill that
extraction reads as metal gives way; where the generator would place other dummy
diffusion, or on GF180MCU other dummy poly2, under a parent's metal, the fill
action fails, naming the block and the layer. The block's own GDS keeps its
whole fill, and its marks stay whole in every placement, but for those that the
PDK strips once a parent's fill has kept out, which no foundry should see
(GF180MCU's `COMP_BLK` and `Poly2_BLK`): only the top cell keeps them. The fill
action writes how many squares it left out of each placement, by fill layer,
beside the GDS (`<block>_<pdk>_fill_removed.binpb`, the `fill_removed` output
group of `<block>_<pdk>_layout`). The parent's sign-off table lists them in its
line "Fill under the parent's metal", each placement whose fill gave way by its
path and its block's cell, with its squares by layer; a parent whose blocks'
fill gave nothing up has no such line. Extraction fails a layout where a fill
square touches the metal that extraction reads it as.

#### Fill exclusion

A foundry's fill changes the parasitics and the matching of what it surrounds.
Where a block's area is fill-sensitive, as a capacitor array is, or a large area
without diffusion would break a rule that fill meets, a procedural layout states
it after declaring the passive rows (or rows of cells) and before `place_rows`,
with why
([procedural_layouts.md, Rows of capacitor units](procedural_layouts.md#rows-of-capacitor-units)):

```python
upper = capacitor_units("upper", "C1 CD", legs = "down")
lower = capacitor_units("lower", "C0 C1", legs = "down")
exclude_fill(
    upper,
    lower,
    why = "the array has no diffusion across gaps of 20 um and more, ...",
)
placed = place_rows([upper, lower, rail("tie", net("vss"))])
```

In a stick diagram, `exclude_fill` takes rows of cells, of resistors and of a
capacitor, by their row labels (`exclude_fill(arrays, why = "...")`,
`exclude_fill(c1, c2, why = "...")`;
[stick_format.md, Rows of cells](stick_format.md#rows-of-cells)).

Each `exclude_fill` statement names passive rows (and/or rows of cells), each
row named at most once across the layout's calls; a capacitor's rows of units
may stand in several statements (each keeping the PDK's fill-exclusion space, 20
µm on GF180MCU, from the others, for example to keep each merged NDMY shape
under GF180MCU's DE.3 15,000 µm² limit, which `place_rows` checks early for
guaranteed excesses as placed and `finish` and DRC enforce on the complete cell)
or some in none, each unit keeping its own exclusion. Passive rows near each
other whose exclusions DE.4 would merge go in one statement, an area. `finish`
draws the PDK's fill exclusions over the bounding box of the named passive rows'
drawn bounds (and any named placed blocks' stated areas): on GF180MCU NDMY, the
diffusion fill's, and PMNDMY, the poly and metal fill's; on SKY130 its seven
waffle drops, which no rule of SkyWater's asks for, so that drawing them is
Ledare's reading, which the sign-off names. The block's own fill keeps out of
them. `finish` then checks the cell: NDMY covers every MIM capacitor's bottom
plate and each stated area, the others each stated area, and none anything else,
so a marker placed outside a bottom plate or stated area fails. Nothing is
stated by default: GF180MCU asks for the exclusions "only if necessary" (DE.1).

A block that a parent places states its own areas. A statement naming placed
blocks alone merges their areas where the PDK asks areas nearer each other than
its exclusion's space to merge (GF180MCU's DE.4, 20 µm): it draws the bounding
box of each cluster of the blocks' own areas, an area or a cluster joining
another whose box stands nearer than that, over the gaps between them and the
strips between their areas and their edges, where their fill doesn't stand, and
nothing where no two of them are that near, as on SKY130. A statement naming
placed blocks together with passive rows of the cell's own draws one bounding
box over all of the blocks' stated areas and the passive rows' drawn bounds (not
clustered by distance). `finish` refuses any statement's area (box or bridge)
that overlaps or touches an exclusion stated by another statement (including the
units' exclusions of a passive row named by another statement) or an exclusion
stated by a placed block or flattened subcell that the statement doesn't name,
naming both; where another statement's passive row stands between a statement's
first and last named passive rows in one frame, the host (or diagram front end)
refuses it early at the statement before drawing (mixed placed-block and passive
spans and blocks-only bridges are left to `finish`). `finish` also refuses any
statement's box that reaches further into a block or that names a block that
states no area, as a block drawn elsewhere, and holds the fill exclusion that
the cell and its blocks draw, merged, the blocks', the boxes and its own
devices', to the space, notches within one piece included: a box near an
unstated MIM's NDMY is refused, and a statement that names that row too joins
them. Placement spaces statements in frames side by side by their rows' drawn
shapes, not by the boxes the statements draw, so `finish` may refuse two such
boxes nearer than the exclusion's space (DE.4 on gf180mcuD); widen the gap
between the frames. A passive row that no statement names is covered when it
stands between rows of one statement, just as a rail between two rows of a
capacitor is. Where the PDK caps the area of one merged fill exclusion
(GF180MCU's DE.3, 15,000 µm²; SKY130 has no such limit), `finish` also merges
every shape of the exclusion's layer across the finished cell — the cell's own
units' and statements' boxes, and placed blocks' and subcells' at any depth,
joining shapes that overlap, abut or meet at a corner — and refuses each piece
whose merged area (excluding holes) exceeds the limit, naming the rule, the area
against the limit, the statements whose boxes are in the piece and the placed
cells by their paths. A block drawn elsewhere has no shapes for `finish` to
read, so its own exclusion is the block's DRC's to hold, at sign-off.

#### For an integrator

A delivered block carries its fill and its marks. A chip's fill keeps off the
block where it honours the marks: SkyWater's Magic fill style does as published,
GF180MCU's KLayout scripts with the repository's patches
(third_party/pdk/gf180mcu_klayout_fill\_\*.patch), whose findings the DRC
package records for upstream. After filling a chip, strip `COMP_BLK` (22/5) and
`Poly2_BLK` (30/5), which GF180MCU's layer table doesn't define. Two blocks'
NDMYs nearer than 20 µm merge (DE.4). SkyWater's metal density under waffle
drops (m1.x.1 to m4.x.1, in 700 µm windows) is the chip's to check; a block's
own fill is below its least on most of today's blocks.

The marks need Magic's tech files patched too, as the repository's are, for its
LVS and extraction of a delivered block:
[sky130_magic_waffle_drop_import.patch](../third_party/pdk/sky130_magic_waffle_drop_import.patch)
and
[gf180mcu_magic_blockage_import.patch](../third_party/pdk/gf180mcu_magic_blockage_import.patch)
read them onto Magic's fill-block plane. A stock Magic reads them as
obstructions of the planes that devices and wires are on: on SKY130 the
diffusion and poly waffle drops overwrite the devices under them, and on
GF180MCU the metal blockages the contacts and vias under them, so that LVS
fails, and on both the extraction's capacitances shift (an OTA's from 36.2 fF to
23.9 fF under SkyWater's metal waffle drops).

## Checks

`finish` (called after the generator returns) checks that every port has a pin
on a shape of its net (see
[Pins and the edges a parent joins](#pins-and-the-edges-a-parent-joins)), each
row has the dummies at its ends that its declaration states (the outermost
fingers of its band of diffusion, their gates on its bulk and their diffusion of
one net, the innermost sharing it with the row's end finger), the techniques
that the routing states hold in the drawn cell (rows kept clear, shields,
spacings and widths: see
[stick_format.md](stick_format.md#intents-and-where-each-statement-is-checked)),
authored physical-interface guarantees (`reaches`, `continuable`, `line_at`, see
[Stated pin positions](#stated-pin-positions)), a cell that abuts its neighbours
keeps its shapes from those edges (see
[Cells that abut their neighbours](#cells-that-abut-their-neighbours)), every
schematic device is drawn with all its fingers, every instance is placed, shapes
and placements are on the PDK's grid, the fill exclusions cover the bottom
plates and the stated areas alone, keep their space and stay within the PDK's
largest merged exclusion area, and no parent's shape stands over a block's own
fill (see [Fill](#fill)), and that the shapes connect as their nets say: a short
names both nets and where they touch, an open names the net and its pieces, and
taps of two nets in one n-well or in the substrate short the nets through it.
Blocks placed in the cell are checked with it, their own nets named by their
path (`X1/n3`). These checks take milliseconds; DRC and LVS
(`:<block>_<pdk>_signoff --test_filter=drc`, `:<block>_<pdk>_lvs`) are what
decides.

LVS tells a device's class by its layers, as the PDK's rules of device
recognition say (GF180MCU's truth table, 4.4). The devices that Ledare draws are
held to them by `@ledare//ledare/signoff/lvs:foundry_lvs_test_<pdk>`, which
draws each fixture of `<pdk>_foundry_lvs.txtpb`, an inverter, resistors or a
capacitor, and runs the PDK's KLayout LVS deck, with the repository's patches of
its comparison (third_party/pdk/), and Ledare's LVS on it, as drawn and with a
layer dropped or added, each as the fixture says. A change to the layers that a
device's drawing puts it on, a resistor's markers, say, runs it; a new device
class adds a fixture.

LVS also fails a layout whose extraction Magic warns of, whatever netgen says of
the netlist, as what it compared may not be the layout as drawn: a transistor
that misses a terminal, say, whose diffusion is then on its other terminal
alone. The LVS test prints each warning with its place in the block's cell, in
µm, and the extraction (`:<block>_<pdk>_extraction`) fails, naming them too. No
exceptions file accepts one; the drawing there is what to change:

```text
LVS of dummy_switch_fa48b7af79e1 on sky130A: Circuits match uniquely.
The extraction warns, so what LVS compared may not be the layout as drawn:
  device missing 1 terminal; connecting remainder to node y, at (-0.515, 1.55) to (-0.365, 2.55) um
```

Each check below `finish`, DRC and LVS, sign-off, matching, symmetry,
electromigration, the voltages, the resistors' currents, the poly's currents and
the high-voltage wells, is a build action that writes its report, whether or not
the layout passes, `<block>_<pdk>_<check>_report.binpb` in `bazel-bin`, and a
small test that reads it and judges it by what the block lists. The layout tools
come from the PDK's `ledare_pdk` target ([pdks.md](pdks.md#layout-tools)): DRC
runs the PDK's `drc_tool` in two actions—the PDK-independent DRC runner on the
PDK's `drc_config` (`decks`, separate from judge-only `config`) and Ledare's
report adapter (`ledare/toolbox/drc`), so that an edit of the adapter reruns no
deck; LVS (`:<block>_<pdk>_lvs_report`) runs the PDK's `lvs` tool in two actions
on the layout's drawn circuit, writing the reference netlist
(`<block>_<pdk>.spice`) and comparing the layout against it
(`<block>_<pdk>_lvs_report.binpb` and `<block>_<pdk>_lvs.report`); and
extraction (`:<block>_<pdk>_extraction`) runs the PDK's `extraction` tool to
write its typed result (`<block>_<pdk>_extraction.binpb`, as the target's file
and in its `extraction` output group, read by the post-layout spec and symmetry
checks, which simulate the block's extracted cards). LVS, symmetry and matching
have a report and test target each (`:<block>_<pdk>_lvs_report` /
`:<block>_<pdk>_lvs`, ...). The checks that the PDK lists are runs of one
reports target on the PDK, `:<block>_<pdk>_signoff_reports`, one run of each
tool that the PDK lists, with an output group of each check that a run answers,
named by its key, so that
`bazel build :<block>_<pdk>_signoff_reports --output_groups=drc` runs DRC alone
and `bazel build :<block>_<pdk>_signoff_reports` runs every check; and one small
test, `:<block>_<pdk>_signoff`, judges every entry of the PDK's list in list
order, writing one JUnit case per entry (marking unimplemented, spec-held and
opted-out entries skipped) and honouring `--test_filter=<key>` (a filter naming
no listed key judges nothing and passes). Because the tests read the reports and
judge them by what the block lists, a change to what the block lists reruns only
the test; each test prints what the reports say and writes them as textproto to
its outputs, `<check>_report.txtpb` in
`bazel-testlogs/<package>/<test>/test.outputs/` (under
`<block>_<pdk>_signoff/test.outputs/` for PDK-listed checks), marked with what
the block lists (DRC's rules are printed beside each rule instead). An action
that can't run its check, a DRC deck that fails, say, fails the build with the
check's error. The block's sign-off table, which
`bazel run :<name>_signoff_table` renders, reads every one of these reports, a
line per check on each PDK but those that the PDK can't support in the block,
rated OK, Not OK, Not followed, Unchecked or Unsupported (see
[writing_a_block.md](writing_a_block.md#sign-off-tables)); rendered before and
after a change, it shows what the change moves of what a check reports, or of
what the block lists.

Guideline-deck findings have their own Guidelines part of that table, separate
from mandatory rules. They are on by default: an undeclined finding fails the
block. A block can decline a package deck's guideline in its exceptions file
(`guideline_decline`), naming the `guideline` ID, `pdk`, `why` and each `output`
with its exact finding count (for example, `guideline: "DFM.2"`,
`pdk: "gf180mcuD"`, `output { name: "DFM.2_Metal2" count: 1 }`). A new finding
changes the count and fails the DRC test. The rendered sign-off table shows the
finding places for review. Its line is rated Not followed with the block's
reason. The DRC count and the Rules part count mandatory violations alone. A
framework reason covers only a finding whose drawn landing Ledare records as
generated; the report leaves unknown origins unassigned.

### G13: wider lines and end pads

On a PDK whose descriptor gives G13's width figure
(`relaxed_line_width_percent`, gf180mcuD's 10 %), `finish` widens each
least-width metal line of the cell by that share, the increase rounded up to the
grid (30 nm on m3), where the cell, with its children, has room, without moving
a wire, a pin or a child. It keeps the cell's box, abutment margins, other nets'
pins and cuts, the spaces of wide metal and of capacitors' bottom plates, the
block's spacing statements and the gates kept off other nets' metal
(`same_metal`, and a matched group that asks for no unrelated conductors, but
one that the layout's own `allow_unrelated_conductors` waives, as its lowering
doesn't keep its routing off that group either; what G13 adds is the layout's
own drawing's metal, which a subcell's or a placed block's waiver doesn't
cover), and widens a mirrored pair, and a matched group's private lines, alike
or not at all. Beside a DFM.2 neighbour at the least space it takes the largest
grid step that fits, and it may widen a stretch of at least 1 µm when already
wide metal supports its ends. It then pads each cut that Ledare generated in the
cell, at the end of a line at most twice the cut's width, by the cut's end
enclosure on each side, where room allows, on the conductors that the descriptor
names for the cut (`end_pad_layers`: poly at a contact, both metals at a via);
mirrored cuts get both pads or neither. A pad that would stand nearer than the
layer's space to more of its net, leaving a notch, is drawn with that net's
metal filling the room between them over the run along which they face each
other, where the fill keeps the rules: other nets' spaces, pins, cuts and gates,
no capacitor's bottom plate joined and no transistor's gate covered. Two pads of
one net that would leave a notch between them are filled together. A fill joins
only metal that its layer already joins: a notch beside metal that only other
layers join to the pad's, at a corner, or over a run narrower than a line, keeps
the pad out. A mirrored pair's fill is its own mirror image, and a matched
group's pads are filled alike, or not at all. The pass pads only cuts marked
`GENERATED` (`Shape.source` in `cell.proto`).

The pass also pads a placed block's or subcell's end on a conductor where the
cell's own unscoped metal draws or creates that end (reaching its far station,
bridging foreign metal to create an end the foreign geometry alone lacked, or
overlapping its cut for relaxed enclosures — excluding forwarded child-site
copies), or where the cell's own via lands on the block's line, and the block
had no room; it leaves a child's other conductors at its cut as the child judged
them. A statement of the cell's explains only an end that the cell's own metal
alone draws. It keeps pads alike across the cell's own mirror images and matched
groups alone: on a block's port that the cell's symmetry doesn't pair, it may
pad one side of the block's matched pair. Matching may not see that pad:
`equal_metal_coverage` sees it only over a member's gate, `equal_wiring` weighs
resistance, which a stub off the current path barely moves, and no matching rule
weighs its coupling, which extraction and post-layout simulation do.

Before the end pads, on a PDK whose descriptor gives the figure
(`relaxed_enclosure_percent`, gf180mcuD's 10 %, GF180MCU 5.3 item 3), the same
rounds grow the metal past each of those cuts to its least enclosure plus that
share, where room allows, except over a pin of the cut's net, where a parent
lands. Last, each of the cell's own gates whose end stands at the least past its
diffusion takes a longer end cap (`relaxed_end_cap_percent`, DMF.6), 0.245 µm on
gf180mcuD, where its poly keeps the rules and the other implant's space;
mirrored gates take theirs both or neither, and a matched group's fingers all or
none.

G13's check then finds each least-width line that the finished cell leaves below
the figure although it has room for it, apart from how the pass pairs lines, and
the sign-off table's Guidelines part lists the findings, Not followed, under
"Relaxed metal line width", each with what explains it: the pass's reason for
the line (its mirror image had no room, a facing line wanted the same room,
...), or the block's statement. One that nothing explains, which the pass
shouldn't leave, fails the DRC test unless the block declines `G13` in its
exceptions file (`guideline_decline`), pinned to its count by layer
(`guideline: "G13"`, `output { name: "G13_m3" count: 2 }`). Cuts left short of
the relaxed enclosure and end caps left at the least are found in the same way,
under "Relaxed cut enclosure" and "Relaxed gate end cap", pinned as
`G13_enclosure_<layer>` and `G13_end_cap_poly`. A block whose circuit needs the
least drawing states it in its stick diagram or procedural layout, scoped by
nets and layers, with its reason:

```python
no_end_pads(nets = [net("clk")], layers = ["m2", "m3"], why = "...")
allow_min_space(nets = [net("clk")], layers = ["m3"], why = "...")
no_widening(nets = [net("clk")], layers = ["m3"], why = "...")
```

The statements proto (`ledare/layout/statements.proto`) holds the full set of
G13 relaxation statements (`no_widening`, `no_end_pads`, `no_notch_fill`,
`least_enclosures`, `least_end_caps`, and `allow_min_space`), and matched-device
least enclosures are stated in parameters (`ledare.NoMatchedEnclosures`).

On such a PDK the layout also draws two nets' metal at Ledare's relaxed space
(`relaxed_space_percent`, gf180mcuD's 10 % of the least, so m3's 280 nm drawn at
310), the rows their poly to COMP and a step's wider gate likewise (DFM.7,
DFM.8, DFM.11), while every check of legality reads the PDK's least.
`allow_min_space` lets the pairs that its nets are in stand at the least where
the solve can't make room, which the lowering's error names;
`allow_min_space(layers = ["diff"], why = ...)`, or `["poly"]`, stated before
`place_rows`, keeps the rows' step or poly figures at the least, which the
sign-off names under "Relaxed poly-to-diffusion space" or "Relaxed step gate
end". A via whose second cut fits only at the least stands there only where
`allow_min_space` names its nets, as any other pair does. G13's check finds
every pair nearer than the relaxed space, the cell's own, its own against a
child's and two children's, under "Relaxed metal space".

The routing lowering keeps the room of the end pads at its vias' cuts, on the
metals above the first, so that G13 finds it there
([lowering.md](lowering.md#the-graphs-things)); `no_end_pads` releases that room
too, and a lowering that can't keep one names the `no_end_pads` that would
release it, with the via: `at` names the routing's vias whose cuts alone go
without, taking no `nets`, as `single_cuts`' `at` names vias
(`no_end_pads(layers = ["m3"], at = [tail_via], why = "...")`). `no_notch_fill`
keeps out the pads that need a fill and draws the rest.

A stick diagram states `allow_min_space`, `no_widening` and `no_end_pads` among
its other statements ([stick_format.md](stick_format.md#other-statements)). Two
statements of one kind may not cover the same line, and a paired net's covers
its mirror image too. The G13 findings that a `no_widening` statement covers
show as `Accepts no_widening (count): <why>`, the DMF.5 findings at the cuts
that a `no_end_pads` statement covers as `Accepts no_end_pads (count): <why>`,
and those at the pads that `no_notch_fill` keeps out as
`Accepts no_notch_fill (count): <why>`; `least_enclosures` and `least_end_caps`
show as theirs do. A DMF.5 finding on a landing that Ledare generated shows what
kept its pad out, Not followed: no room, a notch that no fill closes and why,
the pad left out to keep a mirrored pair or a matched group alike, or a
neighbouring pad that wanted the same room. One where the pass recorded no
blocker fails, as a difference between Ledare's reading of DMF.5 and the deck's,
and so does the other way: an end that the pass left without a pad where the
deck finds none, which the DRC test names with its cut, metal and reason. "Route
end pads" is rated by the deck's findings alone.

The sign-off check, a run of `:<block>_<pdk>_signoff_reports`
(`ledare/signoff`), holds the cells and the circuit that the layout action drew
to the hazards of the PDK's list that Ledare's checks answer from them: the tap
distance, the well bias, the device sizes, the tap contacts, the contact
coverage, the redundant cuts and the matched cuts. Each transistor's diffusion,
the run of each of its fingers (below), is held to what the PDK's rules allow
it, at its space to an n-well, by its furthest point from the nearest contact of
a tap of its region, around wells: what the rows hold themselves to as they
place their taps, here with every tap and well of the finished cell, its
children's, a resistor row's and a substrate tie's among them. The block's
sign-off test, `:<block>_<pdk>_signoff`, judges these entries alongside DRC and
the pool checks, printing each device that falls short, or the one that comes
nearest, that a check that found nothing ran, and skipping entries that the PDK
leaves unimplemented:

```text
Sign-off of inverter_319030bd2adb on gf180mcuD:
  tap_distance: MP: 2.990 um, 0.20 of 15 um, at (-0.58, 2.91) um; n-well 0.73 um from n-diffusion
    (GF180MCU design manual, 7.5 (DF.13 and DF.14) and 14.3.1 (LU.3 and LU.4))
  well_bias: none falls short
    (GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a guideline)
preferred_resistor_currents: skipped (unimplemented: GF180MCU's design manual states no preferred current for its resistors, only PRES.8's and HRES.11's limit of 1 mA per um, which the resistor current line holds)
```

A block that can't fix a device further than that yet lists it for the check in
its exceptions file (`known_violation` under `tap_distance`), `"M3"`, or
`"XC/M3"` for one of the block placed as XC, its instance's path and the device,
as every check names a placed block's device, with the worst ratio that it
accepts (`at_most`), and names the PDK in `unfinished` in `BUILD.bazel` (see
[writing_a_block.md](writing_a_block.md#build)); as with DRC, a listed one marks
the block unfinished, so that nothing uses it until it is fixed: the tap
distance is a foundry's rule (on GF180MCU, one that its deck doesn't code).

The well bias reads the circuit alone: each PMOS's body, an n-well, must be on a
net of a `supply(...)` port of the block, and each NMOS's and resistor's, the
substrate, on a net of a `ground(...)` port's, a placed block's bodies where the
block connects them, as GF180MCU's LU.9 and LU.10 ask, guidelines that its deck
doesn't code (SKY130 answers it unchecked, as its latch-up rules are under NDA,
so sky130A holds Ledare's rough estimate, GF180MCU's rules, which the test and
the sign-off table name). The test prints each device whose body isn't:

```text
  well_bias: M1: breaks the rule; its body, an n-well, on tail, no port; LU.9 asks for a SUPPLY port's net
    (GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a guideline)
```

A block that keeps a well on a net of its own on purpose, as a source-tied
pair's, lists each of its devices for `well_bias`, `"M1"`, with why and no
`at_most`, as the rule states no figure.

The device sizes read the circuit alone too: each transistor's finger width and
length must lie within a bin of its cell's models, as the simulations load them,
and each resistor's and capacitor's within what its class's source allows: the
sizes that the PDK publishes, as SKY130's res_high_po's 0.35 µm and GF180MCU's
MIM's 25 to 10000 µm² (MIMTM.8a and MIMTM.8b), and, where it publishes no
figure, its Magic generator's, as SKY130's MiM's 30 µm a side (the PDK's
sign-off file, `device_sizes`). The test prints each device that its class
doesn't allow:

```text
  device_sizes: C1: breaks the rule; its width, 40 um, is above the most that mim allows, 30 um; its length, 40 um, is above the most that mim allows, 30 um
    (Magic's generator of sky130_fd_pr__cap_mim_m3_1 (sky130A.tcl))
```

A transistor outside its bins is one for which ngspice selects no model, and a
passive outside its sizes one that the PDK's published rules refuse, or its
generator where they give no figure, so a listed one marks the block unfinished:
resize it.

The tap contacts hold each region's taps' contacts against the area of the
channels in it, every poly over diffusion: each n-well's, the n-wells that touch
as one, and the substrate's, against GF180MCU's LU.7, more than 3 %, a guideline
(SKY130 answers it unchecked, and sky130A holds Ledare's rough estimate, LU.7's
3 %, against which the report keeps every region, so that a block's own figure
in its place holds each). The figure is a least, so the test prints the value's
ratio to it and the figure's to the value, which an entry's `at_most` bounds; a
region is `substrate` or an n-well by the first of its devices:

```text
  tap_contacts: n-well of M1: 3.258 %, 1.09 of at least 3 %, the figure 0.92 of it, at (0.00, 18.83) um; 70 contacts of 3.388 um^2 on its taps, against 104 um^2 of channels
    (GF180MCU design manual, 14.3.1 (LU.7), a guideline)
```

A region that falls short gets more contacts from more rows of them in its tap
rows, `tap(..., contact_rows=n)` (see [Rows](#rows)), whose every row the check
counts, or from another tap row.

The butted taps hold each of a block's own devices at an outer end of a row
whose source is on its body's net, where the rows could butt a tap, turning it
to put its source there, against a tap butted there (`row(..., butted=True)`,
see [Butted taps](#butted-taps)), on gf180mcuD against LU.8, "Butted substrate
contact to source is always the best for latch-up immunity wherever possible",
and 14.3.4 item 3, a guideline without a figure; sky130A answers it unchecked,
as SkyWater's latch-up rules are under NDA. An item is a device, which the block
may decline in its exceptions file (`guideline_decline` under `butted_taps`)
with why:

```text
  butted_taps: M2: breaks the rule; its source on vss, its body's net,
    stands at its row's left and right ends, where the rows can butt a
    tap, and none butts it there; LU.8 asks for a butted tap wherever
    possible
    (GF180MCU design manual, 14.3.1 (LU.8) and 14.3.4 item 3, a guideline)
```

A placed block's sources are its own layout's, which its own sign-off holds.

The source's distance to its taps holds each of a block's own fingers whose
source and drain are off its body, which no tap can butt, on gf180mcuD against
14.3.4 item 3, "If because of required body bias reason they cannot be butted
then keep minimum distance between source active region and the substrate-tap
active regions", a guideline without a figure; sky130A answers it unchecked. A
finger's source falls short where the nearest tap of its region stands further
from it than a tap row that the rows stack beside its row with no gap asked for
would, the least distance that the rows' stacking gives its row's devices and
that tap as the rows build them, reading none of the cell's metal, and on to the
source within its row: a tap row beside the row passes, and one beyond a gap
asked for, a routing channel or another row falls short, whatever routing joins
them. An item is a device, by its worst finger, which the block may decline in
its exceptions file (`guideline_decline` under `source_tap_distance`) with why:

```text
  source_tap_distance: M1: 3.945 um, 4.05 of 0.975 um, at (-15.08, 5.30) um; its source on tail, off its body's vss, stands 3.945 um from its nearest tap, at its row's bottom, where a tap row that the rows stack beside its row would stand 0.975 um from it; 14.3.4 item 3 asks for the least distance to its taps where a source can't be butted
    (GF180MCU design manual, 14.3.4 item 3, a guideline)
```

The U-shaped diffusion reports every U of a block's own diffusion and taps,
merged as a deck merges COMP, on gf180mcuD against SH.6, "No U-shaped COMP,
especially when X \<1.0um and/or Y\<0.5um", the shallow Us too, which the DRC
package's guideline deck leaves out: the rows draw one where a `~` stands on
each side of a group narrower than both its neighbours, and on each narrow
flared ("dog-bone") finger between two taller flared pads (see [Rows](#rows)); a
hole's outline is no U's. Flared narrow fingers have no dog-bone exemption. An
item is the devices on the U's floor (or a generated row dummy's name such as
`dummy1` when `dummies > 0` draws a flared dummy), which the block may decline
with why and the count of its Us in its exceptions file (`guideline_decline`
under `u_shaped_diffusion`, `item { name: "M7+MD7" at_most: 1 }`), so that a U
more under it fails the decline; sky130A answers it unchecked:

```text
  u_shaped_diffusion: M7+MD7: breaks the rule; a U of COMP with a mouth 1.3 um wide between walls 1.5 and 0.2 um deep, M7+MD7's diffusion narrower than its neighbours' on both sides; SH.6 advises against U-shaped COMP
    (GF180MCU design manual, 5.1 (SH.6), a guideline)
```

The contact coverage holds each source or drain's widest stretch along its gate
that no contact reaches, and each stretch of li that no licon or mcon reaches,
in squares of its width, to SKY130's licon.12, 5.7 µm, and li.2, 10 squares,
guidelines that no deck checks, by a net and its layer, `vdd: diff`, `vss: li`.
GF180MCU answers it unchecked, and gf180mcuD holds its sources and drains to
Ledare's rough estimate of DMF.4, what a centred column of contacts at CO.2a's
space leaves past its end, 0.305 µm, against which the report keeps every net,
so that a block's own figure in its place holds each. A column drawn from one
end of a region can leave more and fall short. A stretch runs on into the shapes
of its net that touch it where no cut does, so an L of li is measured from its
nearest cut around the corner. The rows draw such a column in every source and
drain and li only over cuts, so today's blocks meet them: sky130A's by far, and
gf180mcuD's at 0.29 µm at worst, where a region's leftover length is too short
for another contact. Equal-width flared narrow regions and flared
narrow-to-narrow steps also stay within gf180mcuD's 0.305 µm estimate; a narrow
finger stepped (`~` or `.`) into a wider single-cut finger inherits the same
stretched path as a straight step (for example, `220 ~ 830 nm` butted meets
`0.305 µm` at `ratio = 1.0`, while `385 ~ 830 nm` exceeds it at `0.385 µm`; when
a finding exceeds the limit, widen the wider partner to hold two cuts or decline
the guideline).

The redundant cuts hold each connection by one cut, between a piece of its
conductor below and one above, whether or not a second would fit: SKY130's x.18,
"Use redundant mcon, via, via2, via3 and via4", and GF180MCU's notes on single
contacts and vias, recommendations, by a net and the cut's layer. A single cut
on a net that the block states keeps single cuts (its parameters' `single_cuts`,
[lowering.md, Single cuts](lowering.md#single-cuts)), or that a via of the
routing that it names drew (`at`), is a shortfall that the block accepts
instead, which the report lists apart and the sign-off table rates Not followed,
naming what the block accepts, its vias, and why. So is a single cut that the
rows drew where the size of what it contacts holds one: a source's or a drain's
contacts are as many as its width holds, so a finger too narrow for two keeps
one, and its strap's cuts up to `m1` may too, as may a tap's or a resistor's
head's, and the report gives what holds it as the reason, "MD3's source holds
one mcon at its width: widen it for a second". The exceptions file's
`guideline_decline` pins each item's count, the sign-off judge's entry to paste
giving it. Any other single cut fails the check, whether or not the exceptions
file lists it, and the failure says how to state it, naming the routing's via
that drew it as the block's choices name it
([Drawing a block from its stick diagram](#drawing-a-block-from-its-stick-diagram)):

```text
  redundant_cuts: g: via3: breaks the rule, at (-0.39, 3.62) um; a connection by one via3, between m3 and m4, which guideline_declines lists on gf180mcuD, but no statement covers it, and a listing accepts no single cut: the routing's via `t_g.g/x1.X1.g.via` of the top cell's layout drew it: state it with `cuts = "one"` on the join that makes it in that layout's stick diagram (`.stk`), whose block's `:<block>_gf180mcuD_choices` gives the join by the via's name, with its place and written so, and the same on the join of each via's mirror image under the diagram's symmetry statements, as Stick requires a via and its image to say the same, then pin the item to the count of its single cuts that remain, or remove the item where none remains
```

The block's choices give that via at its join, with the join written to state
it, `contacts(x1, cuts = "one")`. A via of a placed block's layout or of a
subcell's drawing is named so, as its own drawing's choices name it, with that
layout or subcell said apart, a subcell's choices under its def's name. A
procedural layout's via is named in its parameters' `single_cuts` `at` instead,
by its subcell's path, `/` and its name, `first/landing`, as the cell records
which kind of layout drew it.

A finding's cuts that no via drew ask for the `single_cuts` of their net as the
layout that drew them names it, a placed block's port `g` and not the parent's
net on it: in that drawing of a stick diagram, and in a procedural layout's
parameters, which state it in every drawing. The report holds what each finding
asks as edits of the layouts' statements (`SignoffFinding.edits`), decided once
for every finding: of each source layout, every placement of a block's layout
alike, of each net with its mirror image under the schematic's symmetry, and of
every statement of single cuts that the layout's drawings record. Where any cut
there needs a net whole, every finding there asks for it, with its image, its
vias then stating nothing of their own, and names what goes of the statements
that name a via or a head of those nets: a join's `cuts = "one"`, a `gate`
join's `head_cuts = "one"` at a head of the net, or of a procedural layout's
entry its nets, vias and heads, the entry dropped where it names no via then, as
`single_cuts` refuses a net stated both whole and at its vias. A via stated
alone is in one edit however many findings name it, so a procedural layout's
parameters name it once. What can't be decided, a statement's via whose net the
cell records no cut of, the failure says as a conflict and its rule, prescribing
nothing.

What the report can't see, the failure says as rules where they apply, and the
layout's own checks hold them: a statement of two cuts on a net stated whole
goes too, as the net leaves the lowering no cut to choose; a diagram's symmetry
statements' partners of those nets go into `single_cuts` with them; a `cuts` to
drop may be one that the join inherits, from a wire, rail or strap; and a via
stated alone takes its mirror images with it.

The rows fill a tap's strips with as many cuts as fit and give a gate's head two
contacts and two cuts up its straps, and the lowering makes room for a second
cut at every via that would make a connection by one, so they leave none of
their own but on stated nets, at stated heads, where a size holds one, and where
the lowering finds no room: there the check names the via, which the block
states with `cuts = "one"` on its join, or draws otherwise. A head that a
statement names by its pin, a diagram's `head_cuts = "one"` on its `gate` join
or a script's parameters' `at`, keeps one cut, which the check takes as the
statement's ([lowering.md](lowering.md#single-cuts)). Beside a matched device's
cut, the lowering fills another only where the metal that the matched cuts ask
for fits around it too.

The matched cuts hold each matched device's contacts, a transistor's on its
sources, drains and gates and a resistor's on its heads, the cuts of the straps
over them up to `m1`, and its first vias, every via on the `m1` of its net that
joins the cuts below, its strap or head, the routing's `m1` that leaves it and a
tap row's rail that the routing joins it to, to the metal around them on every
side that the PDK asks for: GF180MCU's CO.6iii and its Vn.3iii and Vn.4iii at
Via1, 0.12 um each, guidelines; SKY130's TCONOVLP, li over the mcons between a
matched device's li straps and its `m1`, 0.12 um, a guideline that no deck
codes. It reads a device and the cut's layer, at least the figure:

```text
  matched_cuts: M1: via1: 0.010 um, 0.08 of at least 0.12 um, the figure 12.00 of it, at (-1.94, 1.25) um; m2 reaches 0.01 um past a via1 on its narrowest side
    (GF180MCU design manual, 7.12 (CO.6iii) and 7.14 (Vn.3iii and Vn.4iii, of Via1, the first via above a matched device's Metal1), a guideline)
```

A device that carries a net that the block states resistance-critical, its
source or drain or a resistor's end on it (`ResistanceCritical`, see
[intents.md](intents.md#resistance-critical-nets)), is held and drawn as a
matched device is. Via2 to Via4 are held to none of these figures, as their
cost, measured, outweighed what they hold.

The rows and the resistors draw the figure around a matched device's contacts,
and the lowering around every via whose `m1` the routing joins to a matched
strap, head or terminal, so a block's layout has none short.

The check reads the resistors of each placed cell that has a matched or
resistance-critical resistor of a class that the PDK draws, and of no other
cell. In such a cell, whenever the cell's record of the strips and plates that
its rows drew has any entry, a capacitor plate's alone too, each strip takes its
resistor from the record, and every resistor of the cell that the PDK draws,
unmatched too, is held to it: each strip must still be a body between heads on
two opposite ends, on its resistor's nets, of its size and layers, under its
class's markers where those tell the module's classes apart, and overlapping no
other body; and the record must name each strip once, and each resistor its
multiplier of strips. Only the matched and resistance-critical resistors' strips
give the heads whose cuts the check holds, so resistors in parallel on the same
nets each hold their own. A record that misses, repeats or contradicts a strip,
as one of plates alone in such a cell does, fails the check until the cell is
drawn again. Such a cell whose record is empty, drawn before the record or built
by hand, is read by its strips' nets, size and markers, which refuse a matched
resistor that a resistor in parallel can't be told apart from.

A block declines the guideline where its spec or its layout forbids what the
figure costs, with a statement and why, which its parameters give for a variant
on a PDK in a repeated `ledare.NoMatchedEnclosures` field, as they give its
single cuts:

```text
no_matched_enclosures {
  why: "with li 0.12 um around its matched mcons (TCONOVLP), ..."
}
```

It names matched groups whole (`devices`), or every matched device where it
names none, and the framework states it from the block's parameters before the
rows are placed. The rows and the resistors then draw those devices' cuts as any
other device's, the check states them, and the sign-off table's line is Not
followed, "Accepts no_matched_enclosures (n cuts of m devices): <why>", a
sentence a statement. A cut that another matched group's metal joins too, as a
shared rail's via, stays that group's. A statement that waives no cut fails the
sign-off test, each on its own.

The MOS capacitors read the circuit and the cells' dummies: the gate area of the
block's MOSFETs wired as capacitors, each with its drain and source on one net
and its gate on another, of every class, its placed blocks' and the dummies that
its rows draw on a net other than their bulk too, summed, as GF180MCU's 5.3 item
5 asks to "avoid using large gate oxide areas as decoupling capacitors", for the
yield that the oxide's random defects cost, which grows with the area together.
Neither PDK gives a figure, so both hold Ledare's rough estimate, 10,000 µm²,
from a gate oxide's defect density and a yield loss of Ledare's, which the test
and the sign-off table name. Its one item is `MOS capacitors`:

```text
  mos_capacitor_area: MOS capacitors: 12000.000 um^2, 1.20 of 10000 um^2; 1 MOSFET wired as a capacitor, M1, 12000 um^2
    (GF180MCU design manual, 5.3 item 5, a guideline)
```

A block whose capacitors need more lists the item in its exceptions file
(`guideline_decline` under `mos_capacitor_area`) with the worst ratio that it
accepts (`at_most`), or declines the estimate, or gives its own figure in its
place, each with why; a MIM capacitor is another dielectric, which the check
doesn't hold.

The speed-critical fanout reads the circuit too: each net that a module states
speed-critical (`SpeedCritical`, see
[intents.md](intents.md#speed-critical-nets)), the devices whose gates it
drives, each device once whatever its fingers or multiplier, its placed blocks'
through their ports, against GF180MCU's 14.1.4.1 c, "high fanout (>10)", on
gf180mcuD, and Ledare's rough estimate of it, the same figure, on sky130A, which
gives none. An item is a stated net, a placed block's by its path:

```text
  speed_critical_fanout: clk: 11.000 devices, 1.10 of 10 devices;
    M1, M2, M3 and 8 more
    (GF180MCU design manual, 14.1.4.1 c, a guideline)
```

A block whose net needs to drive more lists it in its exceptions file
(`guideline_decline` under `speed_critical_fanout`) with the worst ratio that it
accepts (`at_most`) and why, or, on sky130A, declines the estimate or gives its
own figure. A block that states no net shows the line OK, "No net stated
speed-critical", as one without a matched group shows the matching test's.

The routing over resistors reads the cell flat: each strip of a resistor of a
class that the PDK names, matched or not, its body between its heads, the
resistor that the matching test reads it of, of resistors in parallel each its
own, and every other net's conductor over or under it, metal, a MIM's top plate,
poly, diffusion or a tap, as SKY130's rcx.rst asks that "Routing and placement
of devices over or under Precision resistors (xhrpoly_X_X) should be avoided",
of every res_high_po, its `poly_high`, a guideline. It accepts none of a body's
area, with no figure; gf180mcuD answers it unchecked, as GF180MCU asks it of
matched resistors alone, which the matching test's no unrelated conductors
holds. An item is a resistor:

```text
  routing_over_resistors: R: breaks the rule; 3 % of a strip's body under m3 of x
    (SkyWater's rules on parasitic extraction, rcx.rst, a guideline)
```

Route another net beside a precision resistor rather than over it, or decline
the item in the block's exceptions file (`guideline_decline` under
`routing_over_resistors`) with why.

`ledare/layout/fingers.py` recognises every transistor finger of a finished cell
from its shapes, the blocks placed in it included: a `diff` shape without a net
is a channel, the `poly` across it its gate, and the `diff` on either side its
source and drain. Its device is the one that the cell's rows recorded drawing it
for (`Cell.fingers`), so devices in parallel are each their own. The record is
held to the drawing: the channel must be on its device's gate, source and drain,
of its finger width and length, under the implant of its polarity, `nplus` or
`pplus`, and under the markers of its MOSFET class, which the PDK's layout rules
name. A finger that the record gives no name is a dummy's, the one that the cell
reports of those nets, size, implant and class. A channel without an entry, an
entry without a channel and one that differs from the drawing are errors that
name the channel and what differs, and so is a device or a dummy with other than
its fingers times its multiplier in the cell.

A cell that records no finger, built by hand or drawn before the record, is read
by its nets. A channel is then the device's, or the reported dummy's (of its
width and length, if several are), on its nets. Candidates of two polarities are
told apart by the implant that covers the channel whole. A channel that is still
either of two is an error: parallel devices of one polarity on the same nets, a
device and a dummy of one polarity, dummies none of which is its size, or any
two under no implant whole, or under both.

Each finger comes with which way its gate runs, which side its source is on, the
run of diffusion it is in, the n-wells' edges within 20 um, and whether it is a
dummy.

A cell's dummies (see [Dummies](#dummies)) reach the checks that compare its
devices with the schematic's by the cell: `ledare_block`'s layout writes the
cells as data beside the GDS (`<block>_<pdk>_cells.binpb`, a `Library`), and the
LVS target's first action (`ledare/toolbox/lvs/reference_netlist.rs`;
`ledare/layout/dummies.py` in tests) writes the reference netlist that LVS
compares the layout with from the schematic with each cell's dummies added to
its module's subcircuit, so that LVS checks them by their connections and sizes
as it checks every device; the extraction's names check takes an extracted
device on a dummy's nets as that dummy, and reports a dummy that isn't
extracted; and the symmetry test's terminals leave them out, as devices that
aren't the schematic's. Post-layout simulation has them from extraction, as
devices that stay off and load the nets of the regions they share. Each pinned
layout golden test recognises the fingers of every layout it reads or draws (see
[Changing what layout code draws](#changing-what-layout-code-draws)).

The cells record the MIM capacitors and resistors that they turn a quarter, by a
row's `turned` (`Cell.turned`). Magic reads a MIM capacitor's width along x, so
it reads one turned a quarter with its width and its length swapped; a resistor
it reads along its strip, whatever its turn. So the netlist that LVS compares a
cell with states each MIM capacitor that the cell turns a quarter with the two
swapped, and the extraction that post-layout simulation reads, flat, swaps back
each capacitor whose top plate stands turned a quarter in the top cell's frame,
as its own cell's turn and the placements above it compose, found by its plate,
so that a model that reads the two apart, as sky130A's series resistance does,
reads the schematic's capacitor. netgen's setups take the MIM cells for black
boxes and compare no size of theirs, so the LVS check compares the MIM
capacitors' sizes itself, in each cell's frame, capacitor by capacitor on its
nets, and lists what differs, or a cell with MIM capacitors that Magic didn't
extract (`toolbox/lvs/lvs.rs`'s `unlike`); a difference fails the LVS test, as a
property that doesn't match does. `turned_rc_drawn` and `turned_rc_script`
(ledare/tests/turned_passives_test), drawn by a diagram and by a script, and
their `_270` variants, hold all of this on a row of resistors laid across and a
capacitor turned a quarter, and `capped` (ledare/tests/stick_block_test) on a
child turned a quarter.

The matching check, `:<block>_<pdk>_matching_report`, measures the schematic's
matched groups (matching presets in its `intents`; see
[intents.md](intents.md#matching-helpers-and-overrides)) from those fingers, by
the geometric properties that each group declares, and its test,
`:<block>_<pdk>_matching`, says which fall short. It reads the cells that the
block's layout action drew, as the golden test reads its Drawing, so it takes
about a second however long the layout takes to draw, without PDK files or
extraction:

| Level | Rules, by their intents' words (`ledare/circuit/match_properties.rs`) |
| -- | -- |
| minimal | `unit_devices` (one channel width and length), `gate_direction`, `proximity` (members joined by fingers within 20 um of each other), `same_well` (every finger's channel in one connected n-well, the n-well shapes that overlap or touch, or every one in none, none across a well's edge, GF180MCU's MP.13), `same_contact_positions` (each member's sources' and drains' contacts, apart: their number equal, and their offset from the middle of its gates' width, widest stretch without one and nearest and farthest distances from the gate within 10 nm, compared as whole distributions per unit, GF180MCU's DFM.10) |
| moderate | also: `current_direction` (the same fraction of each member's sources on the left), `interdigitation` (centroids within 0.4 of the group's extent of each other), `end_dummies` (a gate beside every finger on both sides, in its diffusion: another member's, a schematic dummy's or one that the cell reports), `equal_diffusion_lengths` (within 2 %), `equal_metal_coverage` (within 1 % of the gate area, layer by layer), `no_mim_above` (none of any member's gate area under a MIM capacitor's top plate, GF180MCU's G.MIM), `non_minimum_size` (every finger's L and W at least the PDK's multiple of its class's least, GF180MCU's MP.9, twice, where the PDK's sign-off file states it, and on sky130A by Ledare's rough estimate, MP.9's twice), `equal_wiring` (each member's wiring to each net that the members share, its resistance per unit to the net's pins, or to its other devices on a net without one (for a placed block's group on its port, those outside the block), within 10 % of the largest member's, GF180MCU's MP.6; a block placed as the cell that its own test checks keeps its own) |
| precise | also: `common_centroid` (within 10 nm), `equal_second_moments` (within 5 %), `compact_placement` (nothing else in the group's array, no gap over 5 um in a row or between rows), `equal_well_edges` (within 0.01 plus 2 % of the largest), `no_unrelated_conductors` (at most 1 % of each member's gate area over or under other nets' metal, poly or diffusion, GF180MCU's MP.10) |

Members are compared per unit, finger for finger, so a ratioed mirror is
compared as a pair of one size is. The groups of the blocks placed in the cell
are measured too, by every rule of their levels, where the parent places them:
named by their instance's path and their members (`X1/M1+M2`), under the
parent's metal and beside its transistors, diffusion and wells, and at the sizes
that the parent gives the block. Of a group of a block placed as the cell that
one of the block's `children`'s own matching test checks, the rules that the
parent can't change aren't measured again: the same wiring, to the block's own
pins, and the rules of the block's drawing alone (`unit_devices`,
`gate_direction`, `proximity`, `current_direction`, `interdigitation`,
`non_minimum_size`, `common_centroid`, `equal_second_moments`) are that test's
measurement, their shortfalls the block's. The report shows the block's words,
labelled by the instance whose names they use, `(names of X1)`, and, where the
block is turned a quarter (or mirrored / turned 180° for details that name a
side or signed centroid offset), by the instance whose axes they name,
`every gate along y (axes of X1)`. The rest, which the parent's shapes near the
block can change, are measured again only where something of the parent's
reaches them, and are otherwise the block's own measurement too: the same metal
and no unrelated conductors where a wire of the parent's crosses the group's own
array, or where the parent joins two of the block's ports and the block's own
measurement found another net over or under it; no MIM above where a MIM top
plate crosses it; the well rules where an n-well comes within 20 um of the
block; the compactness and a passive group's end dummies where a device of the
parent's, or of another block, meets the block's box; and a transistor group's
diffusion lengths, contact positions and end dummies where diffusion, poly or a
contact meets the box, or where joined ports could join its diffusion. A rule
measured again is measured with every shape of the parent's that it reads, along
the block's own axes (those of the cell that its own test measured the group
along, a tested child of its own, `X1/X2`, where it is one), so that a turned
block's capacitor rows or plate sizes measure as in its own test; a transistor
group's diffusion lengths, contact positions and end dummies are measured where
the parent places it. So a block that nothing of the parent's reaches costs its
parent no reading of its cells, and a wire across one copy of an array placed
many times reads that copy alone. A passive group's end dummies count the units
of the block and those that meet its box: an identical unit of the parent's
beyond the box doesn't make up for one that the block lacks. The matching test
recognises the devices of the cells that it reads, so a block that nothing
reaches has its devices recognised by its own matching test where it has a
group, not by its parent's. The sign-off of the block and of its parent
recognises every cell's fingers, and holds every cell that records its strips
and plates to that record, whatever groups the block declares: a record that
isn't the cell's drawing fails the matched cuts. A parent's wiring to a block's
ports is the parent's to check, by its own simulation: a block's test meets a
long pin whole, and the matching test doesn't see a parent feeding one end of
it. A rule that such a group falls short of is the placed block's, not the
parent's, only if the cell of the parent's instance that holds the group, one
level down (X1's, for `X1/X3/M1+M2`), is the cell that the own matching test of
one of the block's `children` checks, and the group falls short there, by
itself, by as much as that child's own check measured: that test reports it
then. A block that a child without a layout names counts as tested but is no
child of the parent's for this. Otherwise it counts against the parent: its
shapes added to it, or the cell is of the parent's own code, such as an array's
unit cell, which no test of its own checks. A cell that another block's code
made must be one that a block's own test checks, of the blocks that the block
depends on, and the children test holds its module to a child's parameters: the
matching test fails for one that no test draws, naming the instance and whose
code it is. `ledare_block` tells the test which cells blocks' own tests draw,
and whose code each module is, from every block that the block's library depends
on. A sweep's variant that places a child at other sizes (the buffer with its
second stage wider) places a variant of the child that the sweep makes, whose
own matching report the variant's compares with, as a block's with its
children's ([Children](sweeps.md#children)). A group of resistors or of MIM
capacitors is measured by the same rules, from its strips and top plates, which
the test recognises in the cell's shapes by the layers of the PDK's layouts of
them: a strip's current and terminal a give its gate and current directions, its
two long sides need an identical strip beside them for its dummies, as a plate's
four sides do, its heads' cuts are part of its unit, and the well under it is
held as a channel's is; a rule that its kind can't break, a poly strip's
diffusion lengths or a plate's current direction or well, passes, saying why,
and the block can't list it. Each strip or plate is the device that the cell's
rows recorded drawing it, so that resistors or capacitors in parallel on the
same nets are each their own; its nets and layers, and its size and its class's
markers where they tell the devices on its nets apart, must still be that
device's, and a cell whose record misses, repeats or contradicts a unit fails
the test until it is drawn again. A cell that records no units, drawn before the
record or built by hand, is read by its units' nets, which can't tell passives
in parallel apart and refuse them
([Intents](intents.md#matching-helpers-and-overrides)). Any group's compactness
counts another device's strip or plate in its array as it counts a finger.
Groups of instances are listed as not checked; their rules are to come. The test
prints each rule that a group falls short of, with what it measured and the
limit, for example
`@ledare//ledare/tests/known_failure_test:mismatched_gf180mcuD_matching`, a pair
drawn side by side that is to match precisely:

```text
Matching of mismatched_78dcbfe8c50d on gf180mcuD: 1 of 1 groups fall short of their level
  M1+M2 (precise): meets minimal; current_direction: sources on the left: 0 of
    M1's 1 finger and 1 of M2's 1, 100 % apart (limit 0 %), known: the pair
    shares its source, between its halves; interdigitation: centroids 0.8 um
    apart along x, 1.00 of the group's extent there (0.8 um) (limit 0.4),
    ...
```

A placed block's shortfalls that are its own are named at the end of its group's
line, as `mismatched_parent_gf180mcuD_matching`'s, which places that pair under
wires across its gates, `b`'s over M1's, shows:

```text
  X1/M1+M2 (precise): meets minimal; equal_metal_coverage: m4 over 35.9 % of
    M2's gate area and 32.1 % of M1's (limit 1 %), known: the parent's wires
    cross the pair's gates by unequal shares, and the block states no same
    metal; no_unrelated_conductors: 27.7 % of M1's gate area under m4 of b
    (limit 1 %), known: a test of what a parent adds: the wire of b across M1's
    gate; as in X1's cell by itself, which its block's own test checks:
    current_direction, interdigitation, end_dummies, common_centroid and
    non_minimum_size
```

Its report (a `MatchingReport`) has every rule's value, limit and verdict, and
the highest level that each group meets. A layout that falls short on purpose,
such as a pair drawn side by side because a quad is too slow, lists the rules in
its block's exceptions file, by PDK, each a group and a rule,
`M1+M2: common_centroid`, by the rule's word as the test names it, with why
(`known_violation` or `guideline_decline` under `matching`; see
[writing_a_block.md](writing_a_block.md#build)); the test passes if the rules
that fall short are exactly those, so a group's other rules stay checked. The
groups' electrical properties are the symmetry test's
(`:<block>_<pdk>_symmetry`, `ledare/signoff/symmetry/mirror.py`): in the
extracted netlist, the members' drops in the wiring at the operating point that
the spec names (`moderate_match` and `precise_match` ask for them by default),
and their drains' coupling to the nets that they share, where the pairs don't
compare it (`precise_match`'s default); the exceptions file lists a coupling
that falls short under `symmetry`, `M1+M2: equal_coupling_per_unit`, a group
that the test doesn't compare, of instances, alone under `symmetry`, `X1+X2`,
and a group whose drops fall short, or whose members' cards in parallel no point
of the extraction tells apart, under `drops`, `M1+M2`, and the symmetry test
reads them; a group listed alone that the test compares fails it as stale. A
block whose spec declares no DC state names `drops` in its exceptions file's
`unchecked`, as the drops have nothing to read.

The electromigration check, `<block>_<pdk>_electromigration_report.binpb`
(`ledare/signoff/electromigration`), also reads the cells that the layout action
drew: it splits each net's current, at the DC states and over the periods of the
activities that the spec declares, at the junction temperature and each supply
that the use states and every MOSFET corner with every passive corner, over a
mesh of the net's metal on each layer, and holds each wire's cross-sections,
their current over their length, the wire's width, and each cut, to the PDK's
limits there, the worst of every state, activity and condition: an activity's
current by each figure that the PDK limits, its average, its average in a
direction and its RMS. So a width that a diagram states (`width`) is what it
measures, and a wire at its layer's least width that carries a supply's current
fails it, as the Miller OTA's did until it stated widths; a block that accepts
one lists its net and layer for the check in its exceptions file
(`known_violation` under `electromigration`), `"vdd: m3"`, with the worst ratio
to its limit that it accepts (`at_most`; see
[writing_a_block.md](writing_a_block.md#build)). The voltage check,
`<block>_<pdk>_voltages_report.binpb`
(`ledare/toolbox/signoff/voltages/voltages.rs`), reads none of the layout but
its circuit: the voltages across each device's terminals at the DC states, from
the electromigration check's simulations, and the use's highest supply against
each class of its devices, held to the PDK's figures. So does the resistor
current check, `<block>_<pdk>_resistor_currents_report.binpb`
(`ledare/toolbox/signoff/resistor_currents/resistor_currents.rs`): each
resistor's current per µm of its width at the DC states; and its guideline's,
`<block>_<pdk>_preferred_resistor_currents_report.binpb`, the same currents
against the current that the PDK prefers. The poly current check,
`<block>_<pdk>_poly_currents_report.binpb`
(`ledare/toolbox/signoff/poly_currents/poly_currents.rs`), reads the cells too:
each run of poly's current per µm of its width at the DC states, poly meshed in
each net's network as the electromigration check meshes metal; and its
guideline's, `<block>_<pdk>_narrow_poly_report.binpb`, each run of poly whose DC
drop is critical against a width below which it is narrow. The hot carrier
check, `<block>_<pdk>_hot_carriers_report.binpb`
(`ledare/toolbox/signoff/hot_carriers/hot_carriers.rs`), reads the circuit
alone: each MOSFET at its class's least length, its channel's current and its
terminals' voltages at the DC states and over the activities' periods (the
electromigration pool's activity transients save each metered MOSFET's static
drain current), a guideline (GF180MCU's 14.1.4.1 a, b and e, at Ledare's rough
estimates), b of the devices that the block states aging-critical. The diode
bias check, `<block>_<pdk>_diode_bias_report.binpb`
(`ledare/toolbox/signoff/diode_bias/diode_bias.rs`), reads the circuit alone:
each diode's anode less its cathode at the DC states and over the activities'
periods, against the forward bias that the voltage check allows its junction, a
rule. The high-voltage wells' check,
`<block>_<pdk>_high_voltage_wells_report.binpb`
(`ledare/toolbox/signoff/high_voltage_wells/high_voltage_wells.rs`), reads the
cells too: each well's net, from the taps in it, its voltage at the DC states
and over the activities' periods at the supply that the PDK's rule states, and
whether the PDK's marker covers it where the net is above the PDK's voltage
(SKY130's hvi over an n-well above 1.8 V at its nominal supply). Each of these
checks but the electromigration check holds what a block may not have, which its
report counts, flat: the voltage check the PDK's devices, the resistor current
checks the resistors, the poly checks the cells' poly, the hot carrier check the
MOSFETs, the diode bias check the diodes and the high-voltage wells' check the
cells' n-wells. A block without it passes, with nothing at risk, and names the
check in no `unchecked` entry of its exceptions file, which the test refuses;
one with it whose spec declares no DC state and no activity, or that has no
spec, names it there, with why, but needn't where the PDK answers the check's
hazard unchecked, as the line is then the PDK's. A cell that places others is
measured with the cells that it places, flat, its children's wires carrying its
currents ([Blocks of blocks](writing_a_block.md#blocks-of-blocks)). A shortfall
in a child's cell is its own to list too, unless it inherits it from the child
([What a parent inherits from its children](writing_a_block.md#what-a-parent-inherits-from-its-children)).
Each worst cross-section names the drawn shapes that it crosses, and the state
or activity and the condition at which it is worst, with the figure, and a layer
over its limit counts its wires, each a straight run of metal however its shapes
were drawn:

```text
  vdd: 0.521 mA at most
    m3: 1.86 mA per um, m3 0.28 um wide across (24.54, 8.305)-(24.82,
      8.685) um, (24.54, -0.16)-(24.82, 30.145) um, at (24.68, 8.30) um,
      2.78 of its limit, 0.67; idle at ff, 125 °C, vdd 3.63 V, typical
      resistances, pin m3 (24.54, -0.16)-(24.82, 30.145) um alone, at its
      lower end; 3 wires over the limit; known, at most 2.8: a strap, ...
```

The fingers also give a spec the places that a gradient across the die shifts
(`ledare/spec/dut/places/places.rs`; see "Gradients across the die" in
[writing_a_block.md](writing_a_block.md#gradients-across-the-die)). After
layout, the extraction says where Magic found a point of each transistor's
channel, and every block's post-layout spec test checks, in its `Places` case,
that each extracted transistor is in one drawn channel, of the schematic device
on its nets, and each channel holds one.

## When a layout fails

`bazel build //blocks/<block>:<block>_<pdk>_layout` runs the generator and shows
a `LayoutError` with its traceback.

- Raised while drawing, by `place_rows`, the drawing of a diagram and the like,
  it says what the call can't do, e.g. for rows, after the line that declared
  the row:
  `` <file>:<line>: row("MN", sd="down", name="nmos"): no `tap("vss")` row reaches these NMOS transistors' bulk without crossing a well; ... ``,
  for rows whose only `tap("vss")` is left out, then the rows as `place_rows`
  took them. A string that isn't a row fails at once, after its line.
- Raised by a diagram's expansion or a script's `contacts`, where a join, or a
  statement that orders against contacts, names the net of a region that the
  rows draw without a contact (see [Rows](#rows)), which has no contact:
  `` `nmos`'s contacts of "x" are none: x is drawn without a contact, between MNA and MNB in the row `nmos`, as nothing but those two transistors joins it, so the wire finds no contact of it: drop the wire, or write "." between MNA and MNB in the row's string to keep its contact ``,
  naming what asks for the contact, the wire, the strap, the rail, the column or
  the statement, and of a mirrored row's region naming its image too. A script's
  terminal or support that names the region's contact by its placed name,
  `<row>.<net>.sd.<k>`, which the rows place no pin of, is refused so too
  (`` `source` is "m1.d.sd.2", which is no pin of the placed rows: d is drawn without a contact, ... ``).
  A subcell's own wire on such a node, which metal outside the subcell's cut
  reaching it makes the subcell export, is refused so in the subcell's steps,
  which say that the join of that metal at the cut finds no contact either
  (`` ...; and x leaves the subcell `stack`, as metal of it outside the subcell's cut joins it, ... ``),
  without naming that metal, so that an edit of the parent's that leaves which
  nets cross the cut as they were, a rename or a line moved, leaves the
  subcell's drawing as it was; metal of the parent's on another net that reaches
  the cut changes which nets cross it, which every step of the subcell's reads.
  A subcell's pin of such a node that stands alone, which the subcell exports
  and its parent joins across the cut, and which nothing in the subcell joins to
  a contact, is an open at the subcell's `finish`, which names the region, its
  two transistors and its row:
  `` x is in 2 unconnected pieces, e.g. at ...: x is drawn without a contact, between MNA and MNB in the row `nmos`, as nothing but those two transistors joins it, so no metal of x can reach it: write "." between MNA and MNB in the row's string to keep its contact, and join the metal of x to that contact, as a join of `contacts` on the row and x does; or remove the metal of x ``.
  Where the subcell doesn't export the net, the parent's join is refused as any
  join on a net that a subcell doesn't pin. Where such a region stands a row's
  gates off another row's, two straps of a gate on one wire, too near for a via
  each and not aligned for one, share one via that the other reaches where the
  reach's rule takes them (see
  [stick_format.md](stick_format.md#wires-and-joins)); the expansion's refusal
  of a pair that the reach doesn't join also names each region without a contact
  in their rows, which stands the gates nearer, and offers `.` there, which
  draws the row with its contacts and its gates where they were, beside a track
  for each row's gate straps.
- Raised by the rows, where a net none of whose source and drain contacts in the
  row any routing takes has a contact's pad under its layer's least area that no
  rectangle grows to it within the drawn space of the row's other metal, after
  the row's line. The rows search the box of the pad and the rectangle of
  diffusion that holds the pad's middle: at a `~` step, the side that the pad
  stands on, not the step's whole region, so a row may be refused that a pad
  across the step would have fitted:
  `<file>:<line>: row("MNA . MNB", sd="down", name="nmos"): its contact on x, which no wire, rail or strap takes, has m1 of 0.0884 um^2 over it, under m1's least area, ..., and its region of diffusion holds none that keeps its space from the row's other m1: give it room, with wider fingers, or take it by a wire of its own, ...`;
  or where the pad stands nearer another net's metal of the row, across a
  mirrored row's axis among it, than the space at which the rows draw their
  metal, or nearer its own net's than the layer's space
  (`... has m1 that stands 0.2 um from y's, under the space at which the rows draw it, 0.255 um, ...`).
  A procedural layout's words say to take it by routing of its own, a segment or
  an access from `contacts(nmos, net("x"))`. The rows draw such a pad at the
  least area wherever that box holds one that keeps those spaces (see
  [stick_format.md](stick_format.md#wires-and-joins)). A subcell grows its own
  such pads, on the nets that cross its cut too, but none of a net one of whose
  contacts in the row its own routing takes: such a pad stays as drawn. A piece
  under the least area on a net that crosses a subcell's cut is not that
  subcell's `finish` to refuse: it is left to the cell that places it, and
  through each further cut that the net crosses, to the cell that holds the net
  whole. A cell can run `m1` on from such a pin of a subcell, which its `finish`
  measures with the pad as one piece. The lowering keeps the metal that a via
  lands on a pin within the pin's window, so it refuses a via on the window of
  one contact at the rows' usual enclosure, which is shorter than that metal:
  0.34 um tall against 0.38 um on gf180mcuD, and on sky130A 0.29 um as first
  drawn, 0.305 um where the pad grew along its fingers, against 0.32 um.
- Raised by `finish`, it lists every problem: ports without pins, devices with
  the wrong number of fingers, unplaced instances, pins off their net's shapes;
  once those are fixed, shorts
  (`a and y are shorted: m1 (...)-(...) um (a) touches m1 (...)-(...) um (y)`),
  opens (`y is in 2 unconnected pieces, e.g. at ...`), floating conductors,
  pieces of a net that reach no gate, diffusion, tap, resistor head, capacitor
  plate or pin
  (`a piece of net y floats: m2 (...)-(...) um reaches no gate, ...`), and one
  net's gaps under a conductor's space between two of its shapes that face each
  other, which nothing drawn fills
  (`b leaves a gap narrower than m2's space, 0.28 um: m2 (...)-(...) um and m2 (...)-(...) um face each other 0.18 um apart, ...`),
  a notch or a space that DRC would find, which the routing's lowering fills
  between shapes that it joins, its proof lacking one that no fill closes, so
  that `finish` names those of native metal and direct drawing: move one shape,
  or draw the gap's metal. On a layer whose decks hold a stub of wide metal to
  the wide metal's space, a narrow shape of a wide plate's piece whose metal so
  held stands nearer another shape than that space, the cell's or a placed
  block's: on sky130A's m1 to m4 its metal within the space of the plate (m3.3c,
  `... whose metal within 0.4 um of its wide region the decks hold to its space ...`),
  on gf180mcuD's `m5` all of it (MT.2b,
  `m5 (...)-(...) um (p) is of a wide piece of p's merged metal, with m5 (...)-(...) um among it, which the decks hold wide whole, ... and stands 0.520 um from m5 (...)-(...) um (q), under the wide metal's space, 0.6 um, ...`):
  move the other shape, or keep the plate under the wide width. Once the nets
  connect, each piece of a routing conductor's merged metal (sky130A's `li`, and
  `m1` to `m5`), the layout's own and its blocks' alike, under its layer's least
  area, which DRC finds (gf180mcuD's M1.3, sky130A's met1.6 and their like):
  where it is a row's source or drain contact that no wire, rail or strap takes,
  after the row's line,
  `<file>:<line>: row("MNA . MNB", sd="down", name="nmos"): its contact nmos.x.sd.3 on x is m1 at (...)-(...) um of 0.0936 um^2, under m1's least area, 0.1444 um^2, ...`,
  which says how to take it, by a diagram's wire or a script's routing; two
  nets' metal that meets at a corner alone, which connectivity doesn't join but
  the decks merge into one piece, a short there
  (`a's m1 at (...)-(...) um and b's at (...)-(...) um meet at a corner alone, ...`),
  not measured as two pieces, each pair of nets that meet so named; a piece that
  holds a pin of a placed cell drawn elsewhere (`ExternalGds`) isn't measured,
  as the check sees its pins and not its metal, so that the decks alone judge it
  and may find it under the least; else as a piece,
  `a piece of net x's m2 within (...)-(...) um, 1 shape, covers 0.0784 um^2, under m2's least area, 0.1444 um^2, ...`:
  draw it larger, or join it to more of its net's metal. A placed block's pin
  ends no piece in its parent: where a floating piece holds one
  (`it holds X1's pin of p, ...`), the block's port reaches none of its devices,
  so connect the parent's net to a terminal, or delete the pin and what it is on
  in the block. Coordinates are in um, in the cell's frame (rows are centred on
  x = 0). After the problems comes the rows' description, as
  `DrawnLayout.describe()` prints it, to tell which row is where. A layout that
  `finish` rejects has no GDS, so it can't be rendered either.

`DrawnLayout.describe()` (and `Drawing.description` in the drawing output) also
gives each transistor row's furthest diffusion point from its holding taps, its
distance and PDK limit, and the holding tap rows' names. These are the checked
measurements of the current placement, including widened gaps. For frames they
are each frame's own tap checks, with points translated into the layout's
coordinates. Printing them starts no new tap-distance solve.

Once it is drawn, `bazel test` the block's `_signoff` (pass `--test_filter=drc`
to judge DRC alone, or
`bazel build :<block>_<pdk>_signoff_reports --output_groups=drc` to build DRC's
report alone) and `_lvs` targets. The sign-off test prints DRC violations by
deck and rule, and its outputs
(`bazel-testlogs/blocks/<block>/<block>_<pdk>_signoff/test.outputs/`) have the
report (`drc_report.txtpb`) and KLayout's `drc/drc.lyrdb`, which has where each
violation is. On sky130A, the package's own KLayout deck reports Table Ig
antenna ratios under the published rule IDs (`.poly.1`, `.met1.1`, `via4.1`, and
the others). Its marker includes the etched and gate areas, diode area, and
EGAR. GF180MCU's KLayout deck reports antennas among its rules (`ANT.1`,
`ANT.8`, `ANT.16_i_ANT.2`, ...). The test prints a rule that is the antenna's,
as the PDK's answer to the hazard claims it, with `(antenna)`: its check key in
the block's exceptions file (`known_violation`), where a rule of DRC's own has
`drc`. A violation that the block can't fix yet is listed there, by its rule as
the test prints it, `M1.1` or Magic's description, with whose it is in `why`,
and the PDK is named in `unfinished` in `BUILD.bazel` (see
[writing_a_block.md](writing_a_block.md#build)); a listed one marks the block
unfinished, so that nothing uses it until it is fixed. To fix an antenna, join
the gate to its long wire through a higher layer near the gate: a plane's pieces
count against a gate only once that plane joins them to it, so the lower plane's
long wire then counts for no gate (Ledare draws no antenna diode; see
[layout_coverage.md](layout_coverage.md), "Antenna protection"). A deck that
fails fails the build of DRC's run of `:<block>_<pdk>_signoff_reports`, printing
its log. The LVS test prints netgen's verdict, with its report, `lvs.report`, in
its outputs, and each MIM capacitor size that differs from the reference's. To
see where shapes are, render the layout (below).

## Looking at a layout

```sh
bazel build //blocks/strongarm:strongarm_sky130A_render
# bazel-bin/blocks/strongarm/strongarm_sky130A.png
```

See [writing_a_block.md](writing_a_block.md#looking-at-a-layout) for zooming in.

## Changing what layout code draws

Golden files are opt-in on `ledare_block` and `ledare_variant`. Leave
`layout_golden` unset to rely on `finish`, DRC, LVS, sign-off and post-layout
specs without pinning geometry hashes. Set `layout_golden` when you want a
change meant to draw the same to prove that it does (for example across a layout
refactor, a frozen block, or a Ledare upgrade), and one meant to draw something
else to show which layouts it changes:

- Set `layout_golden = "<block>_layout_golden.txtpb"` (or a path in a
  subdirectory, such as `"golden/<block>_layout_golden.txtpb"`) on
  `ledare_block` or `ledare_variant` to generate `:<block>_layout_golden` (or
  `:<variant>_layout_golden`): the block's layout on every PDK of its
  parameters, with the cells of the blocks it places, an entry per PDK, which
  the test reads from what the block's layout action (`:<block>_<pdk>_layout`)
  drew, rather than drawing it again
  ([Keeping another layout](writing_a_block.md#keeping-another-layout)).
- `layout_golden` names a file of the package, which must exist, as the test
  reads it: a new golden is an empty file first, which `--update` writes.

```sh
touch my_blocks/ota/ota_layout_golden.txtpb
bazel run //my_blocks/ota:ota_layout_golden -- --update
```

To include an SPDX notice in a layout golden, set `golden_spdx` alongside
`layout_golden` on `ledare_block` or `ledare_variant`, or on
`layout_golden_test`. The label names a `golden_spdx_header` target from
`@ledare//ledare/layout/golden:spdx.bzl`, which takes `copyright_holder` and
`license_identifier`. With the label omitted, `--update` writes the golden
without an SPDX notice.

An entry is the SHA-256 of a layout's canonical form (`Drawing` in
`ledare/layout/golden.proto`: every cell whole, its shapes, pins, placements and
dummies and every other field of its geometry, such as whether it is drawn top
to bottom, its tap rows and its G13 outcomes, which the fill, the checks and the
sign-off read, those whose order means nothing sorted, and its shapes without
what drew them, which only the checks read; what was drawn of each device and
the bounding box), with supplementary hashes of its pins, shapes and other data,
so a change can say which differs, and its numbers of shapes, pins and cells and
its bounding box beside it, and the SHA-256 of the rows' description
(`Drawing.description`); or, if it can't be drawn, the error, word for word
aside from source-file line numbers and carets (a block's own layout that can't
be drawn fails its layout action instead, and its golden test fails to build). A
block's cells are named after the hash of its schematic's circuit, and the names
are part of what is drawn, so a change to a block's schematic changes its
entries even if it draws the same shapes. The tests take seconds. One that fails
names each entry that changed and how: which of those facts changed, or that the
drawing or only the description differs, or how the error changed. It also
writes the golden file that `--update` would write to
`bazel-testlogs/<package>/<test>/test.outputs/`.

A block's golden test also recognises the transistor fingers of each layout it
reads (`ledare/layout/fingers.py`; see [Checks](#checks)), and fails, naming the
entries, if they aren't the schematic's devices'. That isn't in the golden file,
so `--update` doesn't clear it: it writes the file, names those entries and
doesn't fail for them, so that `golden_update` goes on to the other files, and
the test fails until the layout draws the schematic's fingers.

After an intended change to what is drawn, or to a block's parameters (such as
adopting a sweep's variant), update the golden files and commit them with the
change so that its diff shows which layouts changed:

```sh
bazel run @ledare//ledare/layout:golden_update -- //my_blocks/...
```

`golden_update` ends by running `bazel run //:format -- <paths>` in the calling
workspace so each updated golden is written in canonical checked-in form; the
calling workspace must define a `//:format` target (without one, `golden_update`
writes the files and then fails on the formatting step). To update a single
target without running the bulk updater:

```sh
bazel run //my_blocks/ota:ota_layout_golden -- --update
```

A single golden test run with `--update` writes entries one per line without
formatting, so format the file afterward (for example
`bazel run //:format -- <file>`) if your project uses canonical textproto
formatting. Each update writes a golden file anew from what the current code
draws (including resolving merge conflicts). A block's own golden test reads
what its layout action drew, so a layout that can't be drawn fails it to build:
`golden_update` updates the others, then names it with the layout's error, and
fails. To see which shapes changed, write each entry's `Drawing` as a textproto
before and after the change, and diff them; a dump has a shape, pin or placement
per line, so the diff shows each one that changed whole, with its layer and net:

```sh
bazel run //my_blocks/ota:ota_layout_golden -- --dump=/tmp/before
# ... with the change:
bazel run //my_blocks/ota:ota_layout_golden -- --dump=/tmp/after
diff -r /tmp/before /tmp/after
```
