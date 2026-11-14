# Proposal: blocks drawn from stick diagrams, and the pictures removed

Status: a skeleton, proposed; step 1 is built, the rest isn't. It comes after
Stick's front end, which is built ([done/stick.md](done/stick.md)), and the
general IR and its messages ([lowering.md](lowering.md), steps 10 and 11). Its
steps are to be detailed as those land.

## Why

Pictures and stick diagrams say the same of a block, and keeping both means two
clients of the lowering, two guides, and the pictures' framework:
`ic/ledare/layout/routing/pictures/` is about 35,500 lines with its tests, and
the edit tool, pictures.md and the framework tests that pin what the blocks'
pictures mean come with it. The end state: every block that draws a picture
today draws from its stick diagram, authored routing in Python stays the general
client, and the pictures' framework is gone.

## Scope

**The lowering of a stick diagram's variant,** from the front end's `Variant`,
in two parts, as a picture's expansion is drawn today:

- **Before the rows are placed:** the rows' declarations, which the rows'
  placement in Python reads in place of a `place_rows` call: the rows, taps,
  rings and passive rows, the frames, and the gap statements.
- **On the rows as placed:** the graph (graph.proto) with its statements, keyed
  by names. The front end expands what holds at any finger count on the placed
  rows, as a picture expands a collector: a set of contacts or gate straps, a
  half, `over`. It states the written order where it binds, and prefers none
  where it doesn't.
- **The statements on the layout:** the lowering states each statement on the
  layout, as `Layout.state` states a picture's today, refused as it refuses
  them, so that `finish` checks the drawn cell against each, whoever drew it;
  and it puts each that the IR holds into the graph, as a picture's expansion
  does: a spacing, a width, the same metal, the vias' cuts and the orders.
  [stick_format.md, Intents, and where each statement is checked](../stick_format.md#intents-and-where-each-statement-is-checked)
  says which checks are the front end's, the lowering's and `finish`'s, and what
  sign-off holds of the schematic's intents whatever a diagram says.
- **The provenance** of each name in the graph: the diagram's entry and its text
  range. Labelled things keep their labels as names. Things without a label,
  such as wires, joins and straps, are named from the labels of what they stand
  in and what they join, never from a count in a list.

**Blocks drawing from their diagrams.** A block's BUILD names its diagram, and
the framework runs the front end, as it runs the schematic parser
(ic/ledare/schematic/drawing.py), so that a block's layout generator stays free
of side effects. The front end's diagnostics and the lowering's conflicts are
reported at the diagram's places, through the provenance.

**The port** of the 14 blocks that draw pictures: buck_stage, current_dac,
current_mirror, double_tail, folded_cascode, inverter, miller_ota, mirror_bank,
ota, power_switch, preamp, resistor_preamp, strongarm and voltage_divider. !481
wrote example diagrams for seven of them, which done/stick.md's steps checked
against their blocks.

**The removal** of the pictures' framework once no block draws one.

## Steps

1. **The rows' declarations** as a message, which Stick's expansion writes from
   a `Variant` and the rows' placement reads. Done when, for each of the seven
   example diagrams, they equal what the block's Python declares today, or the
   MR explains each difference. The Miller OTA's needs the side of its
   capacitor's contacts settled first ([done/stick.md](done/stick.md), "Open
   questions", "What today's rows declare that the format doesn't").
   - Built: `stick_expansion::declarations`
     (`ic/ledare/layout/stick/expansion/`, decisions/authored_routing.md,
     "Stick's expansion writes a variant's rows' declarations as Python's API
     writes them, ..."), and `//ic/framework_tests:stick_declarations_test`,
     which holds each of the seven's declarations, in every declared variant of
     its block on each PDK, to its Python's. Two differences stay, which it
     pins: the buck stage's rings are named by their top rails, as a diagram
     names no ring; and the Miller OTA's capacitor states no side of its
     contacts, which its Python states as `"left"`, so its declarations don't
     place until that is settled. The Miller OTA on sky130A isn't compared, as
     its diagram is of the gf180mcuD picture alone, nor the voltage divider's
     authored variants, whose Python draws its units with `layout.resistors` and
     declares no rows.
2. **The graph,** after lowering.md's steps 10 and 11: graph.proto from a
   `Variant` and the placed rows, with the statements and the provenance. Done
   when each of the seven lowers, and its graph equals its pictures' expansion
   up to names, or the MR explains each difference.
3. **The framework's entry:** a block's layout draws from its diagram; the
   diagnostics and conflicts at the diagram's places; CLAUDE.md's row for stick
   diagrams, and the guide's section on drawing a block from one.
   - Single cuts as decisions/authored_routing.md decides ("A stick diagram
     states cuts in the forms of today's statements, ..."): a block on Stick
     states them in its diagram, and the sign-off table gives the reason of its
     BUILD's `redundant_cuts` decline. decisions.md's entry "Every connection is
     two cuts at least, ...", and decisions/blocks.md's and verification.md's
     that it cites, say so.
   - concepts.md's "Layout" and decisions.md's entry "Routing is authored on
     placed terminals, ..." name stick diagrams beside pictures and authored
     routing.
4. **The first block, the mirror bank,** through DRC, LVS and post-layout
   simulation, with its sign-off tables before and after in the MR description,
   and the framework tests' counterparts for a block on Stick, done as
   [Acceptance](#acceptance) says.
5. **The other 13,** one MR each, each done as [Acceptance](#acceptance) says:
   the voltage divider first, then the five other blocks that !481 wrote
   diagrams for (the Miller OTA, the StrongARM, the buck stage, the current DAC,
   the folded cascode), then the seven without one (current_mirror, double_tail,
   inverter, ota, power_switch, preamp, resistor_preamp).
6. **Reports in the diagram's names,** after lowering.md's step 6: each open
   choice's value, and the conflicts, by the diagram's labels and places.
7. **The pictures removed:** the `pictures/` package and renaming.py but
   `fingerprints`, which the double tail's authored test uses, the edit tool,
   the pictures' fixtures and goldens, the framework tests that pin what
   pictures mean, pictures.md, the "Routing pictures" section of
   decisions/authored_routing.md (what still holds moves to "Stick diagrams"),
   and CLAUDE.md's "Editing a routing picture" and its row. routing_pictures.md
   moves to `done/` with its final status. concepts.md and decisions.md name
   stick diagrams where they name pictures. Not before each test of what a
   statement or a symmetry does on a picture has its counterpart on Stick
   ([Acceptance](#acceptance)).

## Acceptance

A port, of step 4 or 5, is done when:

- its diagram states each technique that its pictures state, with its meaning,
  and `resolve` passes in every variant of the block;
- its matching, symmetry and extracted electrical checks, its DRC and LVS, its
  post-layout specs and its sign-off pass as before, with the same shortfalls
  listed; or its MR says what moved and why, with the sign-off tables before and
  after, as "What a port may move" ([Open questions](#open-questions)) allows;
- the points that its diagram's symmetry statements leave without an image are
  pinned by its test in `ic/framework_tests`, as its picture test pins
  `Expansion.asymmetric`, and its MR compares the two lists.

The pictures are removed, step 7, only once each test that pins what a statement
or a symmetry does on a picture has a counterpart on Stick: in
`ic/framework_tests` for a block's, and in the crate's fixtures or the
lowering's tests for Ledare's own (ic/ledare/layout/routing/pictures/'s
`statements_test.py`, `widths_test.py`, `frame_symmetry_test.py`). In
`ic/framework_tests`, these kinds:

- a statement that the construction breaks, refused at its place:
  strongarm_picture_test's
  `test_its_clock_over_the_pair_keeps_it_from_stating_it_clear`, the clock over
  the pair under `clear`, and mirror_bank_picture_test's
  `test_states_its_shield_which_a_swap_of_its_columns_breaks`;
- the statements that a block states, and that they hold:
  `test_states_its_techniques` (current_dac, miller_ota, resistor_preamp);
- `finish` on the drawn cell: `test_finish_checks_the_rows_kept_clear`
  (current_dac, miller_ota), resistor_preamp's
  `test_finish_checks_the_quad_kept_clear`, and mirror_bank's
  `test_finish_checks_the_shield_in_the_drawn_cell`;
- what the lowering draws of a statement: strongarm_picture_test's
  `test_keeps_the_clock_from_the_outputs_as_stated`,
  `test_the_rows_widen_for_the_clocks_spacing` and
  `test_draws_the_crossing_a_spacing_apart`, and power_switch_picture_test's
  `test_widths_size_the_same_graph` and `test_arrays_where_the_wide_wires_meet`;
- the symmetry statements' listed points: `test_asymmetric_report` (current_dac,
  miller_ota), `test_only_the_crossing_is_asymmetric` (strongarm, double_tail),
  folded_cascode's `test_only_x_and_out_are_asymmetric`, mirror_bank's
  `test_only_the_output_crossover_is_asymmetric` and
  `test_a_declaration_over_part_of_the_array`, ota's
  `test_only_the_diode_and_the_output_port_are_asymmetric` and
  `test_a_stub_on_either_side_alone_is_asymmetric`, ota_low_offset's
  `test_symmetric_but_for_x_and_outs_ends_and_the_output`, and `test_symmetric`
  (preamp, resistor_preamp, strongarm);
- the gaps that a symmetry holds: mirror_bank's
  `test_derived_gaps_keep_the_array_symmetric`.

A test of what only a picture has, an edit tool's or a picture's text, goes with
the pictures.

## Porting a picture

What a picture says maps onto a stick diagram as below; the words are defined in
[../stick_format.md](../stick_format.md). A diagram writes what a picture holds,
not everything that it draws.

### What a picture says that a stick diagram can't

- A wire has one layer. A run that changes layer midway is written as two wires
  that join a column of no height at the change, or as a wire that lists a
  column on the other layer.
- Where along a gate strap its via stands, other than by its order against the
  columns that its wire lists.
- Where a column that passes a wire of its own net without a via stands against
  that wire's contacts.
- Where a column of another net stands against a wire's contacts and gate vias.
  A picture draws a place: on another layer than the wire it holds none, and on
  the wire's own layer its expansion holds the side. A diagram writes none, and
  states the side with `left_of` where the design needs it.
- A via held on the axis of a `mirror_x` when its net has a partner net.
- Where on a passive terminal each of several landings or cuts stands, and two
  separately placed landing stacks on one terminal joined by overlays (the
  divider's heads on gf180mcuD, a cut of via1 each side of the label). `cuts` is
  room for cuts in one via, not two landings.
- That runs which a picture draws on one line stand at one height, where the
  diagram writes them as two tracks.
- Where along a rail a column lands (a picture says it only at a rail's end).
- That two columns whose heights do not overlap stand at one place. They may;
  nothing says that they do.
- A header name that stands over no vertical wire. (An axis needs none; a joint
  between two units is lost.)
- Which side of a capacitor its contacts stand on (`contacts="left"` today).
- One contact of a set: one end of a set that a wire takes whole, or a contact
  or gate strap in the middle of a set, so no `cuts` of its own.
- Stubs, collectors, accesses and feeds are all `wire`. Which contact gets which
  short metal 1 piece is the lowering's business.

### From a picture to a stick diagram

| In a picture | In a stick diagram |
| -- | -- |
| Row band `name [ ... ]` and its `row(...)` in `place_rows` | `name := row(pattern, sd = , dummies = , butted = )` |
| Tap row with its rail and its `tap(...)` | `name := rail(net, contact_rows = , width = )` |
| `ring(...)` around rows | `ring = ` on the rail that is its bottom, naming the rail that is its top |
| `resistors(...)`, `capacitors(...)` | `name := resistors(pattern, body := rail(net), turned = [...])`, `name := capacitors(pattern, turned = [...])`; terminals joined by straps |
| Channel line (a line outside every row's brackets) with runs | `name := track(...)` in `rows` |
| Run on a channel line that today may stand inside the row's outline, over its narrower fingers: its landing on the contact's access (the `•` beside the label) is not on the line next to the row, and every nearer line is empty in that landing's columns | `track(...)` in that row's `above` / `below`, by itself; the line's other runs stay in `rows` |
| Run on a line inside a row's brackets, with `↑` / `↓` labels | `track(...)` in that row's `above` / `below`, by the arrow and not by which of the band's lines it is drawn on |
| Named column, or an unnamed vertical run | `name := column(net)` in `columns` |
| Brackets `[` `]` | `left_end`, `right_end` |
| Collector `x.sd↑ ━━━━ x.sd↑` | `wire("x", contacts(row, "x"))` |
| `◆` on a collector, between its labels | `wire("x", [contacts(row, "x"), name])` |
| `•` on a collector where a column rises: at the last contact (labels left of it), the first (labels right), the middle (labels on both sides) | The same brackets. For the middle, `over = contact_set(row, "x")` on the column too; the first and the last can't be said |
| A run that goes on past the collector's last contact to a column (a feed) | `wire("x", contacts(row, "x"), name)`; the column first if it stands left |
| Access `• x.g↑` or `x.g↓ •` | `wire("x", name, gate(row, "x"))` or `wire("x", gate(row, "x"), name)` by the side the column is drawn on; `wire("x", [gate(row, "x"), name])` if it is drawn on the via. Where the access is on one of several straps: a half's (`gate(left(row), "x")`) if that names it, and otherwise all of them |
| Stub label with `│` to a via on a track | The same wire lists `contacts(row, net)` or `gate(row, net)` |
| Rail straps `vss.sd↑` in a band | `contacts(row, "vss")` on the rail |
| Diode `x.sd+g` | `strap("x", contacts(row, "x"), gate(row, "x"))` |
| Join `x.sd↕` on a channel line | `strap("x", contacts(upper, "x"), contacts(lower, "x"))` |
| `◆`, `•` where a column meets a run | The wire lists the column's name |
| A landing drawn between two stubs or two contacts | The column in brackets with the contacts, `[contacts(row, net), name]`; the lowering chooses the gap |
| Each contact of a group labelled in a mirrored row, so that columns can be drawn among them | `[contacts(left(row), net), name, ...]`, or `right(row)` |
| `║` through a run or rail of the column's own net | The run or rail does not list the column |
| `║` of another net drawn across a run, or beside its end | Not written. On the run's own layer, `left_of(a, b)` where the design needs the side |
| Labels of one bundle spread over two lines | Counted left to right as one list, whatever line each stands on |
| A row of resistors' own rail (`[─── vss ───]` in its band) | Its `body` |
| A blank line that stands as a track's image under `mirror_y` | `about = ` the track on the axis |
| A list of vias with `two_cuts(..., along = )` stated to pin the solve | Not written: the solve chooses them again |
| `two_cuts(at, along = )`, `single_cuts(nets, at = )` for some vias | `cuts = "two_x"`, `"two_y"` or `"one"` on those joins; `via(column, ...)` for a join with a column |
| `single_cuts(nets)` in the parameters | `single_cuts([...])`, under a formula where it is some variants' |
| `order(first, second, relation)` | `left_of(a, b)`, `above(a, b)` |
| `cut_choices("heuristic")` | `cut_choices("heuristic")` |
| `◦` | `end()` |
| Arrow to the edge | `to = ` |
| `@net↕` | `pin = True` |
| `@net` | `pin = ` the edge it reaches (`"top"`), or the two things its piece lies between |
| A column drawn on the axis | The column paired with itself in `columns` of a symmetry statement |
| A header name on the axis with no vertical wire (`center="X"`) | Nothing: the axis is the rows' middle |
| A parameter that picks a list of names (`flipped=`, a technique's nets) | The list as a formula: `turned = ["R1"] if short else ["R1", "R2"]` |
| A value chosen by the PDK's name in the layout function (a strap's layer) | A table: `{"gf180mcuD": "m2", "sky130A": "m1"}[pdk()]` |
| `overlay(...)` of two pictures | One diagram with all the wires |
| Two pictures chosen by a parameter | One diagram; the test bound to a name at the top, `when = name` on what differs |
| `mirror_x`, `mirror_y`, `half_turn` in `expand` | The same statements; `center="T"` is a column paired with itself |
| `clear`, `same_metal`, `width`, `shield`, `least_spaces`, `spacing`, `allow_unrelated_conductors` techniques | The same statements |
| `layout.abut`, `layout.pins_at` | `abut`, `pins_at` |
| A gap in `place_rows`, `frame` or `place_frames`: `at_least(n)`, or nm | `least_gap(a, b, n)`, `exact_gap(a, b, n)` |
| `place_frames(align = )` | `align = ` on the layout; a strap between the two rails for named rows |
| A layout function that refuses parameters it has no picture for | `require(formula, why = "...")` |

## Open questions

- **Blocks that draw a picture and authored routing in Python** (the double
  tail, the voltage divider's authored construction, and others), or draw
  directly besides (the inverter's `layout.leave_open`, the power switch's
  substrate tap and its pin): whether those parts move into the diagram, or stay
  Python beside it.
- **Size variants.** `ic/framework_tests` draws the picture layouts at sizes
  that no block declares. Their counterparts draw the diagrams there, where the
  written order binds less than a picture's drawing did.
- **What a port may move.** Keeping a layout the same isn't a goal of its own
  (decisions/authored_routing.md, "A diagram's orders narrow the lowering's
  choices and never keep a layout legal, ..."), so a port may move a block's
  layout. Its MR's tables say how much, and DRC, LVS and the post-layout specs
  decide.
- **Where the framework runs the front end:** in the layout's process, as the
  schematic parser runs, or as a build action of its own whose output the layout
  reads.

## Not chosen

- **Pictures kept beside stick diagrams:** two clients, two guides and two sets
  of tests for one job.
- **A converter from pictures to diagrams.** A diagram writes what a picture
  holds, not everything it draws, which takes judgment; !481's readers made that
  judgment, and there are 14 blocks to port.
