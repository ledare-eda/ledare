<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: blocks drawn from stick diagrams, and the pictures removed

Status: built; every step is built, 1 to 8, step 6 the last, with 6e
([Step 6 in detail](#step-6-in-detail)). Step 5 is done: every block draws from
its stick diagram, the resistor preamp the last. Step 6 is done: its reports in
the diagram's names, 6b's draw report, 6c's failures at the diagram's places,
6d's room in the diagram's statements and 6e's choices by the diagram's places,
which each drawing writes beside its cell (`name_<pdk>_choices`) and the draw
report holds. Step 7 is done: the comparisons of the diagrams with the pictures
went with the last picture, and the rest, 7a to 7h
([Step 7 in detail](#step-7-in-detail)), revised after commit 2b3a75a9e, moved
Ledare's cases to Stick (`ledare/layout/stick/cases/`, its replay's acceptance
amended after commit e35577fbb,
[The replay of 7d's faults](#the-replay-of-7ds-faults)), gave every test of the
pictures its counterpart, moved the decisions that outlive them, and deleted the
pictures' package, its tools and its guide. Step 2 is done, the harness's list
empty since a frame's tracks keep their written order strictly (2f, below), step
3 built the framework's build actions that draw a leaf block from its diagram,
and step 4 ported the first block, the mirror bank, which draws from its own.
Step 2 is detailed below into six MRs, 2a to 2f
([Step 2 in detail](#step-2-in-detail)), and step 3 in one
([Step 3 in detail](#step-3-in-detail)), and step 6's remainder in three
([Step 6 in detail](#step-6-in-detail)). What step 2 needs has landed: Stick's
front end ([stick.md](stick.md)), the rows' placement in Rust
([rows_in_rust.md](rows_in_rust.md)), which reads `declarations.proto` and gives
the placed rows (`placed.proto`), and the general IR and its messages
([lowering.md](lowering.md), steps 10 and 11).

## Why

Pictures and stick diagrams say the same of a block, and keeping both means two
clients of the lowering, two guides, and the pictures' framework:
`ledare/layout/routing/pictures/` is about 35,500 lines with its tests, and the
edit tool, pictures.md and the framework tests that pin what the blocks'
pictures mean come with it. The end state: every block that draws a picture
today draws from its stick diagram, authored routing in Python stays the general
client, and the pictures' framework is gone.

## Scope

**The expansion of a stick diagram's variant,** from the front end's `Variant`,
in two parts, as a picture's expansion is drawn today. The expansion is the
crate `stick_expansion` in `ledare/layout/stick/expansion/`, apart from the
front end, which it depends on ([Decided](#decided)):

- **Before the rows are placed:** the rows' declarations, which the rows'
  placement reads in place of a `place_rows` call: the rows, taps, rings and
  passive rows, the frames, and the gap statements.
- **On the rows as placed:** the graph (graph.proto) with its statements
  (statements.proto), keyed by names. The expansion expands what holds at any
  finger count on the placed rows, as a picture expands a collector: a set of
  contacts or gate straps, a half, `over`. It states the written order where it
  binds, and prefers none where it doesn't; the lowering completes the orders
  that it lacks by the IR's rule ([lowering.md](lowering.md), "The orders'
  completion").
- **The statements on the layout:** the expansion gives each statement, and its
  caller states it on the layout, as `Layout.state` states a picture's today,
  refused as it refuses them, so that `finish` checks the drawn cell against
  each, whoever drew it; and the expansion puts each that the IR holds into the
  graph, as a picture's expansion does: a spacing, a width, the same metal, the
  vias' cuts and the orders.
  [stick_format.md, Intents, and where each statement is checked](../../stick_format.md#intents-and-where-each-statement-is-checked)
  says which checks are the front end's, the lowering's and `finish`'s, and what
  sign-off holds of the schematic's intents whatever a diagram says.
- **The provenance** of each name in the graph: the diagram's entry and its text
  range. Labelled things keep their labels as names. Things without a label,
  such as wires, joins and straps, are named from the labels of what they stand
  in and what they join, never from a count in a list ([Naming](#naming)).

**Blocks drawing from their diagrams.** A leaf block's BUILD names its diagram
as its layout, and the framework draws it in build actions, the front end, the
rows' placement, the expansion and the lowering each a step, with no Python of
the block's ([Decided](#decided), 5 to 7). The front end's diagnostics, the
expansion's refusals and the lowering's conflicts are reported at the diagram's
places, through the provenance.

**The port** of the 14 blocks that draw pictures: buck_stage, current_dac,
current_mirror, double_tail, folded_cascode, inverter, miller_ota, mirror_bank,
ota, power_switch, preamp, resistor_preamp, strongarm and voltage_divider. The
paper prototype wrote example diagrams for seven of them, which done/stick.md's
steps checked against their blocks.

**The removal** of the pictures' framework once no block draws one.

## Decided

1. **Two parts, one rule.** The front end is the crate `stick_frontend` in
   `ledare/layout/stick/frontend/`, where commit 1312a9e95 moved it. The
   expansion is new code in `ledare/layout/stick/expansion/`, the crate
   `stick_expansion`: it does steps 1 and 2, a `Variant` to the rows'
   declarations, and a `Variant` with the placed rows to the graph and the
   statements. Their dependency is decisions/routing.md's "Stick's expansion
   depends on its front end, never the reverse, ..."
   ([Stick diagrams](../../internal/decisions/routing.md#stick-diagrams)).
2. **Step 2's bar is the drawn cell, not the pictures' graph.** Each of the
   seven example diagrams (`framework_tests/stick/*.stk`) lowers in every
   declared variant of its block but the Miller OTA's on sky130A, which the
   front end didn't pass then (it does since step 5's frames per variant), and
   the drawn cell passes `finish`, DRC and LVS. The MR that meets it compares
   each layout's area, and per net its count of vias and of segments by layer,
   with the block's picture layout of today, and explains the notable
   differences ([Acceptance](#acceptance)). A graph equal to the pictures'
   expansion up to names isn't asked: a diagram binds less than a picture's
   drawing, and its orders never keep a layout legal (decisions/routing.md, "A
   diagram's orders narrow the lowering's choices and never keep a layout legal,
   ...").
3. **Step 1's bar stays:** for each of the seven, the declarations equal what
   the block's Python declares today, or the MR explains each difference.
4. **A diagram that the lowering fails on is diagnosed first.** Where one of the
   seven is unproven, or reaches the solve's work limit or budget, a fault of
   the lowering's is fixed in the lowering; a request beyond what the lowering
   can reasonably do gets more from the diagram, its MR saying why; and where
   the seven need that often, Stick's conventions change, for instance what the
   written order binds. The diagram stays in the harness's list until its fix
   lands, and step 2 is done when the list is empty (decisions/routing.md, "A
   diagram that the lowering fails on, ..."). So it went: the current DAC and
   the folded cascode left more open choices than the lowering could complete,
   and the convention changed, a frame's tracks keeping their written order
   strictly (decisions/routing.md, "A diagram's orders narrow the lowering's
   choices and never keep a layout legal, ...").
5. **The framework runs the front end and the expansion as build actions,** with
   the rows' placement and the lowering, a step an action, each cached by what
   it reads, whose outputs a target shows; a tool that draws at parameters that
   no target declares runs the same steps in its process (decisions/routing.md,
   "A block's stick diagram is drawn by a chain of build actions, ..." and "A
   tool that draws a diagram block at parameters that no target declares runs
   the same steps in its process, ..."; [Step 3 in detail](#step-3-in-detail)).
   This proposal first leaned to the front end's declarations as an action's
   output, which the layout's process read, running `stick_expand` on the rows
   that it placed, as it runs `lower`. *Rejected:* the steps in the process that
   draws the layout so that parents, sweeps and tests drew a child in their own
   process: parents now place children as data (decisions/layout_library.md, "A
   placed block's cell is the one that its own layout drew, ..."), and a
   lowering, a CP-SAT solve, ran once per ancestor; the repo owner's direction
   was layouts as actions that emit the layout as data, Python's to follow.
6. **The expansion is a program, `stick_expand`,** protobuf in and out, as the
   lowering is and as proposed, not a PyO3 extension (decisions/routing.md,
   "Stick's front end and expansion are programs, ...").
7. **Nothing stays Python beside a diagram, for now: a block's layout is its
   diagram or Python, never both, and Stick draws leaf blocks.** A block that
   needs Python beside its diagram, child blocks, passives, direct drawing, or
   routing lowered together with the diagram's, stays on `layout_py` until Stick
   can say it, as the layers that a block leaves open were until a diagram
   stated them (`leave_open`, stick_format.md, "Other statements"); Stick grows
   hierarchy later (decisions/blocks.md, "A block's layout is its stick diagram
   or Python, ..."). Each port's open question becomes what the diagram must say
   for the block to leave Python. A layout in Python that stays beside a block's
   diagram is a block of its own (8).
8. **A layout drawn by authored routing in Python is a block of its own beside
   the block drawn from its diagram, never a variant of it (the user's decision
   of 2026-11-19).** The voltage divider's authored variants
   (`voltage_divider_authored`, `voltage_divider_units2_2_authored`) drew with
   Python, beside the pictures, from one `layout_py` that a parameter switched
   (`routing: AUTHORED`), as the double tail's (`double_tail_authored`) did.
   Their constructions stay, as the authored routing API's examples, and as the
   escape hatch where Stick can't say what a block needs: in the user's words,
   they "demonstrate the authored API… the Stick format is not always going to
   be sufficiently powerful and then it's good to have an escape hatch". So
   Decided 7 holds block by block: a block's layout is its diagram or Python,
   never both, and a variant draws with its block's layout. At the voltage
   divider's and the double tail's ports, each authored construction becomes a
   block of its own over the same schematic, spec and parameters' message
   (decisions.md, "A block at other sizes, or for another use, is a variant of
   it; another block only where its measurements or layout differ"), whose
   layout is a procedural layout, its construction as a Starlark script
   ([procedural_layouts.md](procedural_layouts.md), steps 5b and 6b), and the
   block itself draws from its diagram; the `routing` parameter goes, and the
   authored variants with it. Whichever of the two proposals' ports reaches the
   block first splits it, and neither splits it again nor keeps the construction
   on `layout_py`, Python's alone: its Python is the block's test code, which a
   parity test holds the script's graph to until done/procedural_layouts.md's
   step 8 deletes `Design` (its user's decision 14). The build needs no change
   for it: a block's `layout` beside `layout_py` fails at analysis today, which
   this keeps. *Rejected:* a variant that draws with its own layout, Python
   beside its block's diagram (two layouts behind one block's name, which the
   macros refuse and Decided 7 rules out); the authored constructions removed
   with the pictures (the API would lose its examples, and a block that Stick
   can't say its escape). Done for the voltage divider:
   `voltage_divider_procedural` and its variant
   `voltage_divider_units2_2_procedural`, named for done/procedural_layouts.md's
   kind, the divider's schematic, spec, parameters' message and files named in
   their BUILD, and `routing` gone; their layout `voltage_divider.stk.star`
   since done/procedural_layouts.md's step 5b, the authored construction test
   code. Done for the double tail: `double_tail_procedural`, the double tail's
   schematic, spec, parameters' message, files and requirements named in its
   BUILD, and `routing` gone; its layout `double_tail.stk.star` since
   done/procedural_layouts.md's step 6b, the authored construction test code.
   The double tail's port here splits no block: `double_tail` draws from its
   diagram, and `double_tail_procedural` stays as it is.
9. **Step 6 reports the lowering's choices and writes none of them back into a
   diagram (the user's decision of 2026-11-22).** Its report gives every choice
   by the diagram's places, and the statement that states a choice exactly only
   for a room, a join's `cuts`, and a gap, an `exact_gap` of labelled bands or
   frames, which stick_format.md, "Stating a choice", defines as the layout's
   statements of those choices. An order gets none. A `left_of` or an `above`
   that names a wire, a track or a column orders each of its joins with metal on
   the layer beside its piece nearest the other (decisions/routing.md, "The
   expansion states the written order as the graph's orders of the things' own
   runs, ..."), more than the one pair that the lowering chose; only two `via`
   joins, each labelled for it, state one pair alone, and few of a lowering's
   open pairs are two such joins: of the preamplifier's 21 at its work limit
   ([Step 6 in detail](#step-6-in-detail)), 11 are a via and a piece of a wire
   or a column, 8 a column's via and a via over a contact or a gate strap, which
   no `left_of` or `above` names, and 2 two columns' vias. A side gets none, as
   Stick has no `side`. A writer of pins, which would draw the edited text
   strictly in every variant, as the search draws a proposal, and write the
   diagram only with `--apply`, and the statements of orders and sides wait for
   a block that needs them (decisions/routing.md, "The lowering is a pure
   function from data to data, ...", which leaves such a writer to Stick). *Not
   chosen:* the writer in step 6, before any block asks to pin a choice (a tool
   whose every use would be a test's, and pins agreed across the variants, a
   search of its own); a statement of an order offered between two wires, tracks
   or columns (it would state more than the choice, and might draw another
   cell).

## Steps

1. **The rows' declarations** as a message, which Stick's expansion writes from
   a `Variant` and the rows' placement reads. Done when, for each of the seven
   example diagrams, they equal what the block's Python declares today, or the
   MR explains each difference. The Miller OTA's needs the side of its
   capacitor's contacts settled first, which step 1b does.

   - Built: `stick_expansion::declarations` (`ledare/layout/stick/expansion/`,
     decisions/routing.md, "Stick's expansion writes a variant's rows'
     declarations as Python's API writes them, ..."), and
     `//framework_tests:stick_declarations_test`, which held each of the seven's
     declarations, in every declared variant of its block on each PDK, to its
     Python's, until step 7's first piece removed it. One difference stayed,
     which it pinned: the buck stage's rings are named by their top rails, as a
     diagram names no ring. The voltage divider's authored variants were
     compared from when their Python placed the pictures' row of resistors
     ([procedural_layouts.md](procedural_layouts.md), step 5a), where it had
     drawn its units with `layout.resistors` and declared no rows, until they
     became a block of their own (Decided, 8). The Miller OTA on sky130A wasn't
     compared until its diagram held that PDK's construction too (step 5), and
     its rows are equal to its Python's there.

   1b. **The side of a capacitor's contacts**, a small MR of its own, before 2c,
   which settles the side and builds it. Proposed:
   `capacitors(pattern, *, contacts: F<HEdge>, turned = [])`, the keyword
   required, as a row's `sd` is, and as today's `capacitors(..., contacts=)`
   requires it, which the expansion's declarations then carry
   (`Capacitors.contacts`, which step 1 leaves unset, and which the rows' crate
   refuses unset). It closes done/stick.md's open question for this side ("What
   today's rows declare that the format doesn't"); a tap's own width stays open
   there. The MR edits stick_format.md's "Passive rows" and the signature, the
   front end's reading, typing, printing and `Variant`, the expansion's
   declarations, and the Miller OTA's diagram, `contacts = "left"`, as its
   Python declares; its fixtures read, print and resolve a row of each side.
   Done when step 1's comparison holds the Miller OTA's rows equal on gf180mcuD.
   *Not chosen:* a side that the rows' placement chooses by default, which
   decisions/routing.md rejects for today's rows ("A row of a capacitor is drawn
   as `Layout.capacitor` draws one, the side of its bottom plate's cuts stated,
   ..."): neither side is the natural one, as the side that terminal b leaves
   from is the routing's choice, and the diagram's straps and columns are
   written on that side.

   - Built: `capacitors(..., contacts = "left")` in stick_format.md, the front
     end and the expansion, and in the Miller OTA's diagram, whose rows
     stick_declarations_test then held equal to its Python's on gf180mcuD.

2. **The graph,** graph.proto from a `Variant` and the placed rows, with the
   statements and the provenance, in six MRs: 2a the wires, contacts and gates
   with the names and the program, 2b the rest of the geometry, 2c the seven
   drawn end to end, 2d the written order, 2e the symmetry statements, and 2f
   the statements and the cuts ([Step 2 in detail](#step-2-in-detail)). Done as
   [Acceptance](#acceptance) says.

3. **The framework's entry:** a leaf block's BUILD names its diagram as its
   layout (`layout = "<block>.stk"`), and the framework draws it in build
   actions, with no Python of the block's, as 2c's harness draws the seven; the
   front end's diagnostics, the expansion's refusals and the lowering's
   conflicts at the diagram's places; the tools that draw at parameters that no
   target declares running the same steps; AGENTS.md's row for stick diagrams,
   and the guide's section on drawing a block from one.

   - Single cuts as decisions/routing.md decides ("A stick diagram states cuts
     in the forms of today's statements, ..."): a block on Stick states them in
     its diagram, and the sign-off table gives the reason of its BUILD's
     `redundant_cuts` decline. decisions.md's entry "Every connection is two
     cuts at least, ...", and decisions/blocks.md's and verification.md's that
     it cites, say so.
   - concepts.md's "Layout" and decisions.md's entry "Routing is authored on
     placed terminals, ..." name stick diagrams beside pictures and authored
     routing.
   - `stick_edit` becomes a target of each block, which checks its edit against
     the block's own parameters on each of its PDKs; each variant's build checks
     the variant.
   - Built ([Step 3 in detail](#step-3-in-detail)): `ledare_block`'s `layout` of
     a diagram, which fails at analysis beside `layout_py` or `children`,
     `name_parameters_descriptors` and `name_stick_edit`; LedareBlockInfo's
     `diagram`; the four actions of `block_layout`, a step each, and
     `name_<pdk>_stick`; `DiagramLayout` and the references by which the sweep,
     a standalone golden test, the profiler and a parent's tool draw a diagram
     block, a diagram child among them, where a parent's matching action reads
     its children's cells, drawing none; the errors at the diagram's places; the
     refusal of parameters that state single cuts and the sign-off table's
     reasons from the BUILD; `stick_edit` with a block's schema; Ledare's own
     block drawn from a diagram, `//ledare/tests/stick_block_test:drawn`, with a
     variant, a Python parent that places it and a sweep;
     `//ledare/layout/stick:diagram_test`; and
     `//framework_tests:stick_chain_test`, which holds the actions' steps on the
     seven diagrams' 20 variants to the harness's declarations and expansions.
     No real block drew from its diagram then; step 4 ported the first.

4. **The first block, the mirror bank,** through DRC, LVS and post-layout
   simulation, with its sign-off tables before and after in the MR description,
   and the framework tests' counterparts for a block on Stick, done as
   [Acceptance](#acceptance) says.

   - Built: `blocks/mirror_bank/mirror_bank.stk`, moved from
     `framework_tests/ stick/`, as the block's `layout`, its layout module and
     `picture_explain` gone. It waited for two changes of the framework's: a
     diagram whose one frame is its own image top to bottom marks its cell so,
     for its fill, as a picture's draw did (`Expanded.top_to_bottom`), and the
     parts of a set, `inner` and `outer`, whose `left_of` holds the crossing's
     four `m3` columns beside their own contacts, as the picture stood them:
     without either, sky130A's symmetry check failed (decisions/routing.md, "A
     diagram names some of a set's contacts by their distance from the frame's
     axis, ..."; decisions/layout_library.md, "A block carries its own fill,
     ..."). Its cell is 2.5 % smaller on gf180mcuD and 5.4 % on sky130A, the
     lowering packing the outer pairs' channels tighter where the diagram binds
     less than the picture's drawing did; its checks and its spec pass with the
     same shortfalls, the sign-off's ratings unchanged, and its MR gives the
     tables. The block's layout test reads the cells that its actions drew and
     runs the diagram's front end at four other reference fingers. In
     `framework_tests`, its diagram is the block's (`_STICK_FILES`), which the
     harness, `stick_diagrams_test`, its unpaired points' file,
     `stick_chain_test`, `stick_expansions_golden`, the size variants' golden
     and the proof's soundness test, which draws a diagram through `references`
     now, still read, and `derived_gaps_test` draws it from its diagram in its
     process, its gaps pinned where its rows' `place_rows` places them; it left
     the comparisons with its Python (`stick_declarations_test`,
     `stick_pictures_test`, `stick_layouts_compare`, `lowering_requests.py`,
     `picture_explain_test`), and the normal form's test took other pictures for
     the three cases that used its picture. `mirror_bank_stick_test` holds the
     counterparts of its picture's test: the rows, the shield refused at its
     place by the front end and in the drawn cell by `finish`, a `mirror_y` over
     part of the array refused by the expansion, the derived gaps' symmetry, a
     swap of the output columns, and labels renamed drawing the same cell. What
     a picture's edit tools did has none (Acceptance, "The pictures' removal,
     step 7").

5. **The other 13,** one MR each, each done as [Acceptance](#acceptance) says,
   in this order (the user's decision of 2026-11-19):

   1. the current DAC and the buck stage, ported in parallel;
   2. the StrongARM and the folded cascode, once a wire's joins on parts of a
      set state their single cuts at some contacts of a set (stick_format.md,
      "Joins on parts"), which their diagrams in `framework_tests/stick/` wrote;
      both done;
   3. the voltage divider, after a small change that lets `cuts` reach a strap's
      landing on a rail, for its single cut at vss's landing on gf180mcuD; its
      authored variants are a block of their own, `voltage_divider_procedural`,
      drawn from its procedural layout (Decided, 8), which the port leaves
      alone; done;
   4. the Miller OTA, whose sky130A picture has two frames where gf180mcuD's has
      three: its diagram serves both by frames per variant, a frame's `when`
      (decisions/routing.md, "A frame takes `when`, as an entry does, ..."),
      which its port's first MR builds, and the second ports it;
   5. the seven without a diagram (current_mirror, double_tail, inverter, ota,
      power_switch, preamp, resistor_preamp); the double tail's authored variant
      is a block of its own already, `double_tail_procedural`, drawn from its
      procedural layout ([procedural_layouts.md](procedural_layouts.md), step
      6b; Decided, 8), which this port leaves alone; the double tail's done.

   - Built: the buck stage, `blocks/buck_stage/buck_stage.stk`, moved from
     `framework_tests/stick/`, as the block's `layout`, its layout module and
     `picture_explain` gone. Its diagram states besides the order that its
     layout module stated beside its picture, the guard ring's vss landing left
     of the outer ring's vdd landing on `m2` and `m3`
     (`left_of(ring_landing, outer_landing)` under `second_ring`), which
     `stick_pictures_test` didn't compare, as it left orders out: without it,
     vss's `m1` rail on gf180mcuD carried 1.03 of its electromigration limit.
     Its cell is 3.8 % smaller on gf180mcuD and 0.7 % on sky130A; its checks and
     its spec pass with the same shortfalls, the guard rings' named by their top
     rails, and gf180mcuD's sign-off rates DMF.5's route end pads Not OK, 13
     landings without a pad; its MR gives the tables. It left the comparisons
     with its Python, and `stick_declarations_test` pinned no difference since.
     `buck_stage_stick_test` holds the counterparts of its pictures' test: its
     rings as its parameters choose them, and labels renamed drawing the same
     cell; its proof's soundness test draws its diagram through `references`.

   - Built, the current DAC: `blocks/current_dac/current_dac.stk`, moved from
     `framework_tests/stick/`, as the block's `layout`, its layout module and
     `picture_explain` gone, and the single cut that its sky130A parameters
     named gone, as the lowering lands two cuts there in the same cell. Its cell
     is 4.8 % smaller on gf180mcuD and 18.3 % on sky130A, the lowering packing
     the switches' gaps, the outer pairs' channels and the controls' columns
     tighter; its checks and its spec pass with the same shortfalls, but for
     gf180mcuD's DMF.5 end pads, 44 of which no longer fit, and its MR gives the
     tables. Its layout test reads the cells that its actions drew;
     `current_dac_stick_test` holds the counterparts of its picture's test (the
     rows, the gaps' symmetry, `clear` refused at its place by the front end and
     in the drawn cell by `finish`, vss's widths, labels renamed drawing the
     same cell), `stick_diagrams_test` its unpaired points, and
     `derived_gaps_test` draws it from its diagram; it left the comparisons with
     its Python, and the normal form's test took the Miller OTA's picture for
     the three cases that used its picture.

   - Built, the power switch: `blocks/power_switch/power_switch.stk`,
     transcribed from its picture and held to it first in
     `framework_tests/stick/`, then the block's `layout`, its layout module and
     `picture_explain` gone. Its picture's layout drew a substrate tap after its
     routing (`layout.substrate_tap`), which no diagram could say, so a tap row
     of a ground port that no transistor's bulk is became the substrate's tie
     (decisions/rows.md, "Taps are rows. ..."), the diagram's `vss_tie`. Its
     cell is 7.9 % smaller on gf180mcuD and 6.3 % on sky130A, the tie a row
     where the tap was a column beside the rows; vvdd's column lands among each
     row's drains, where the picture stood it on the last, and its tracks carry
     less; its checks and its spec pass with the same shortfalls, but for
     gf180mcuD's end pads and relaxed cut enclosure, and its MR gives the
     tables. `power_switch_stick_test` holds the counterparts of its picture's
     test (its widths a width of the graph and arrays where the wide wires meet,
     labels renamed drawing the same cell); its layout test reads the cells that
     its actions drew; `derived_gaps_test` and its proof's soundness draw it
     from its diagram; it left the comparisons with its Python.

   - Built, the current mirror, the first of the seven without a diagram: its
     diagram, written from its two pictures, one `dummied` switch for the
     unity-ratio mirror's dummies on sky130A, held to them by
     `stick_pictures_test` with four differences pinned, then moved to
     `blocks/current_mirror/current_mirror.stk` as the block's `layout`, its
     layout module and `picture_explain` gone. Three are what a diagram can't
     say: `iin`'s pin, an m3 column on its gate strap's via, as a strap takes no
     pin; `vss`'s pin on its rail, not on a strap; and the dummies' gates fed on
     m2 from `vss`'s column, as a rail takes no gate straps. The fourth is a
     statement that the picture's drawing met without it,
     `same_metal(["M1", "M2"], coverage = "equal")`: the lowering, binding less,
     packed the output's collector against the row, its pads over M2's gates.
     Its cell is 8.7 to 9.0 % smaller on gf180mcuD and within 0.6 % on sky130A;
     its checks and its spec pass with the same shortfalls, but gf180mcuD's same
     wiring, which `iin`'s pin on the column meets, and width4p4's DMF.5 end
     pads on gf180mcuD, six of which no longer fit; its MR gives the tables.
     `current_mirror_stick_test` holds the counterparts of its picture's test
     (the rows and pins, odd fingers' gate bars, an output that can't split
     evenly refused at the rows' placement, a pin on another net refused, labels
     renamed drawing the same cell); `current_mirror_case.py`'s m3 collector is
     the block's diagram changed in memory; `derived_gaps_test` and its proof's
     soundness tests draw it from its diagram; it left the comparisons with its
     Python.

   - Built, the preamplifier: its diagram, written from its picture and the
     inputs' columns drawn over it, held to them by `stick_pictures_test` with
     one difference pinned, then moved to `blocks/preamp/preamp.stk` as the
     block's `layout`, its layout module and `picture_explain` gone, and its
     parameters' single cuts its `single_cuts`. The difference is a statement
     that the picture's drawing met without it,
     `width(["vss"], 310, layers = ["m3"])`: the lowering landed `vss`'s columns
     on the ground rail by two cuts beside them, the columns' least width
     carrying 0.91 of their electromigration limit against the picture's 0.82.
     Three `mirror_x` statements over the crossings' outer tracks hold their
     free ends at the other net's steps' images, as the picture's mirror image
     held them, which `stick_pictures_test` didn't compare: without them the
     inputs' capacitances to the outputs differed by 0.75 of the symmetry test's
     tolerance. Its cell is 0.77 % smaller; its checks and its spec pass with
     the same shortfalls, the symmetry test's nearest at 0.49 of its tolerance
     against 0.36, and gf180mcuD's DMF.5 end pads 24 landings without a pad for
     spacing against 16; its MR gives the tables. `preamp_stick_test` holds the
     counterparts of its picture's test (the rows, the tail's landings between
     its drains, rows pinned too near refused with the room, labels renamed
     drawing the same cell); `mismatch_units_test`, `derived_gaps_test` and its
     proof's soundness test draw it from its diagram; it left the comparisons
     with its Python.

   - Built, the OTA: `blocks/ota/ota.stk`, written from its picture in
     `framework_tests/stick/` and held to it by `stick_pictures_test` with three
     differences pinned, `ibias`'s pin on an m2 stub over the bias row's gate
     strap (a strap takes no pin), the supplies' pins on their rails, and no
     single cut of the tail in `ota_fast` on gf180mcuD, where the lowering lands
     two; then moved into the block as its `layout`, `ota_layout.py` and
     `picture_explain` gone, and the parameters' single cuts of `x` and `out` in
     the diagram, re-measured: two make the cells on gf180mcuD 520 nm taller and
     the fast OTA's on sky130A 320 nm, the load's same metal, the picture's
     reason, holding either way. The low-offset OTA, a block of its own in the
     package, stays on its picture. Its cells are 2.0 % larger on gf180mcuD (0.8
     % for `ota_fast`), the via of `ibias`'s stub on the gate strap 225 nm of
     it, and within 0.05 % on sky130A; its checks and its spec pass with the
     same shortfalls, but the load's same wiring on gf180mcuD, which it meets
     with `vdd`'s pin the whole rail, and `ota_fast`'s DMF.5 end pads on
     gf180mcuD, 8 landings without a pad; its MR gives the tables.
     `ota_stick_test` holds the counterparts of its picture's test (the rows and
     pins, an input's stub alone refused at the other's free end, `clear`
     refused at its place by the front end and in the drawn cell by `finish`,
     labels renamed drawing the same cell), and `stick_diagrams_test` the points
     that its `mirror_x` leaves without an image, the diode's and the output's
     pin's, as the picture's `Expansion.asymmetric` listed them;
     `derived_gaps_test` draws it from its diagram, and it left the comparisons
     with its Python.

   - Built, the inverter: `blocks/inverter/inverter.stk`, written from its two
     pictures, `ROUTING` and `WELL_TAP`, and held to them before it moved to the
     block's package as its `layout`, its layout module and `picture_explain`
     gone, and its parameters' single cuts the diagram's `single_cuts`, the
     field reserved. It needed two things of Stick first, each an MR of its own:
     `leave_open`, the layers that the buffer routes over it on (commit
     3b85668cb), and a via shared by two rows' facing gate straps (commit
     dc51bf855). Its cells are 1.5 % larger on gf180mcuD (0.055 µm wider) and 18
     % and 10 % smaller on sky130A, inverter_x3's and the buffer's with them;
     its spec and its parents' after layout move by at most about 1.1 % (the
     inverter's energy budget on sky130A, to 80.3 % of its limit), and their
     checks pass with the same shortfalls, but `a`'s second single via2 with the
     well tap and, on gf180mcuD, `y`'s contested end pads, which the relaxed cut
     enclosure (G13) rates Not OK too. Commit f52b666f5 takes up the end pads.
     `inverter_stick_test` holds the counterparts of its pictures' test, the
     buffer's layout test draws its stages from the diagram and checks that the
     buffer routes over them on m3 and m4, and `derived_gaps_test`, the sweep,
     `mismatch_units_test` and its proof's soundness test draw it from its
     diagram.

   - Built, for the Miller OTA, its first MR: a frame's `when` and `why`
     (stick_format.md, "Entries and conditions"), the front end giving a frame
     that doesn't exist no `Id`, nor any entry of its lists, so that the
     `Variant`'s frames are those that exist and two frames are neighbours where
     none between them exists; and a rail's `gate(row, net)` joins, its gate
     straps strapped to it on m1 as its `contacts` are, for the input pair's
     dummies' gates on sky130A (decisions/routing.md, "A frame takes `when`,
     ..." and "A rail takes a row's gate straps among its joins, ..."). The
     Miller OTA's diagram holds both PDKs' constructions: gf180mcuD's `core` and
     sky130A's are alternatives of one label, each under its `when`, the
     `second` stage's frame gf180mcuD's alone, and the compensation shared. On
     sky130A it lowers and passes `finish`, DRC and LVS in the harness, its cell
     1320 µm² against its picture's 1373 µm² (−3.8 %), out's columns written
     beyond the rails' ends, where the picture stands them within: the m4 strap
     that levels the core's ground rail with RZ's tap's lands on the ground
     rail's end by a via stack of its own, as on gf180mcuD on m2, which leaves
     out's m3 column no room within the rail. Its declarations equal its
     Python's, `stick_pictures_test` pinned that landing as gf180mcuD's, and
     `_STICK_FAILURES` is empty.

   - Built, the Miller OTA, its second MR: `blocks/miller_ota/miller_ota.stk`,
     moved from `framework_tests/stick/`, as the block's `layout`, its layout
     module and `picture_explain` gone, and its parameters' single cuts, which
     the diagram states. Its cell is 0.5 % larger on gf180mcuD and 4.6 % smaller
     on sky130A; its checks and its spec pass with the same shortfalls and
     ratings, gf180mcuD's DMF.5 end pads leaving 38 landings without a pad where
     the picture left 26, and its MR gives the tables. Beside its pictures,
     sky130A's diagram straps vss to RZ's tap on m2 where the picture ran m4,
     and states `same_metal(["M3", "M4"], coverage = "equal")`, which the
     picture's drawing held without a statement, and in both cores a `mirror_x`
     over each outer track of the inputs' crossing alone, which the picture's
     drawing held too: without them the inputs' couplings to `out` on sky130A
     were 94 % of the tolerance apart and to `vss` on gf180mcuD 90 %, with them
     11.6 % and 38.9 % (the picture's 12.5 % and 59 %; the block's README, "The
     stick diagram"). A sweep of the input pair's or the bias devices' sizes
     doesn't draw from the diagram, which writes the inputs' columns within the
     tail row's ends: of the size variants, its pictures drew 11 of 24 and the
     diagram draws gf180mcuD's three driver ones (the user's decision of
     2026-11-20), a follow-up of Stick's (done/stick.md, "Open questions", "A
     column between two bands' ends, whose order the rows' placement decides").
     Its layout test reads the cells that its actions drew and draws the diagram
     at other parameters; `miller_ota_stick_test` holds the counterparts of its
     pictures' test (its frames per PDK, `clear` refused at its place by the
     front end and in the drawn cell by `finish`, labels renamed drawing the
     same cell), `stick_diagrams_test` its unpaired points, and
     `derived_gaps_test` draws it from its diagram; it left the comparisons with
     its Python, and the normal form's test took the StrongARM's and the folded
     cascode's pictures for the four cases that used its pictures.

   - Built, before the voltage divider's port: `cuts` at a strap's landing on a
     rail, `via(rail, cuts = )` among its joins, and a strap's `cuts` of its
     landings too (stick_format.md, "Straps"; decisions/routing.md, "A stick
     diagram states cuts in the forms of today's statements, ..."). The
     expansion names the landing's via by its join, and the front end compares
     its `cuts` with its image's; the fixtures landing_cuts (read, and checked
     with a single cuts' net and an image that says otherwise),
     landing_cuts_alike, and the expansion's rail_landing_cuts, which the
     lowered test draws on both PDKs, one cut at one landing and two along the
     rail at the other's and its column's. The divider's diagram states vss's
     single cut at its landing on the body on gf180mcuD, and
     `stick_pictures_test` pinned that difference no longer; its heads' two
     landings stayed pinned, as `cuts` is room in one via.

   - Built, before the StrongARM's port: a diagram's `no_end_pads` of the vias
     of joins that it names by their labels, `at = [...]`, today's `at` of the
     routing's vias (stick_format.md, "Other statements"; decisions/routing.md,
     "A stick diagram's `no_end_pads` names the vias that it releases by the
     labels of joins, ..."): a join on contacts or gate straps, or a part of
     one, takes a label where a statement names it, and so does a strap's
     landing on a rail, `via(rail)`. `resolve` holds a named join's image under
     the symmetry statements named alike, on the same layers, and the expansion
     names the joins' vias. The StrongARM's diagram releases its four m3 ends
     between the inputs' pins and the ends of M1's and M10's drain collectors,
     the folded cascode's the facing ends of f1's and f2's, and the low-offset
     OTA's its four m3 landings between its pair's gates and the six collector
     ends over its upper pair row, where they had released every via of those
     nets on those layers, and `stick_pictures_test` compared `at`, stack by
     stack, which all three met with no difference pinned. The fixtures
     no_end_pads_at (read, and refused), released and released_landing
     (checked), and the expansion's no_end_pads_at, which the lowered test draws
     on gf180mcuD, the rooms released at the named vias and kept at their wires'
     other ends.

   - Built, the StrongARM: `blocks/strongarm/strongarm.stk`, moved from
     `framework_tests/stick/`, as the block's `layout`, both crossings, the
     three levels the block's and the four tracks `strongarm_four_tracks`'s, its
     layout module and `picture_explain` gone, and its parameters' single cuts,
     which the diagram states, the field reserved. It keeps what the Python
     stated beside its pictures: the clock kept from the tail (`spacing`), the
     rows' diffusion at the least, the vss2-to-pair gap at the least on
     gf180mcuD (`exact_gap`), the per-via `no_end_pads` (above), its edges and
     pins, and its single cuts; and it states the three levels' crossing its own
     image under a `half_turn`, which the picture's drawing held without a
     statement: without it the extracted threshold stood at -6.65 mV on
     gf180mcuD and -1.9 mV on sky130A, past the spec's 1.5 mV
     (decisions/blocks.md, "The StrongARM's default layout is its stick diagram,
     ..."). clk's landing between the PMOS row's middle gate straps, which a
     gate strap's lack of `over` left a pinned difference, the diagram's
     `mirror_x` holds on the axis, as the picture drew it. Of its single cuts,
     the inputs' on sky130A go from the four tracks, where two cuts cost nothing
     measured, and stay on the three levels, whose threshold two move from 0.11
     to 0.64 mV; the others stay, each reason re-measured on the diagram's cells
     (M1.d's, M10.d's and the clock's together take sky130A's decision energy
     past its budget). Its cells are 3.3 % smaller on gf180mcuD (314.0 µm²) and
     6.0 % on sky130A (159.9 µm²), the four tracks' 4.5 % (324.2 µm², 94 % of
     its 345 µm² `max_area`) and 4.1 %; its checks and its spec pass with the
     same shortfalls and ratings, gf180mcuD's DMF.5 end pads leaving 22 landings
     without a pad where the picture left 32, and its MR gives the tables. The
     DAC comparator, which places it, passes its checks with the same ratings.
     `strongarm_stick_test` holds the counterparts of its pictures' test (its
     rows, `clear(pair)` refused at the clock's columns, the clock's spacing
     from the outputs held and widening the rows, rows pinned too near refused
     with the room, the four tracks' ends mirrored across the axis, labels
     renamed drawing the same cells), `stick_diagrams_test` its unpaired points,
     now none, and `derived_gaps_test`, its proof's soundness tests, its size
     variants, of which it draws 22 of 36 against its pictures' 17, and the
     extraction's determinism test draw it from its diagram; it left the
     comparisons with its Python, and the normal form's test took the low-offset
     OTA's and the folded cascode's pictures for the cases that used its
     pictures.

   - Built, the voltage divider: `blocks/voltage_divider/voltage_divider.stk`,
     moved from `framework_tests/stick/`, as the block's `layout`, its layout
     module and `picture_explain` gone, and its parameters' single cuts gone:
     the diagram lands `vss`'s strap on the body with two cuts on gf180mcuD and
     meets `vss`'s column with two on sky130A, which fit and pass DRC and LVS,
     so every connection holds two. Two findings, by class. The heads' two
     landings on gf180mcuD are what a diagram can't say, class (c): a join on a
     terminal is one via, whose `cuts` is its room, and nothing places a second
     via on one terminal or joins two over its label; the diagram lands each
     head once with room for two cuts (`cuts = "two_x"`), which carries what the
     two landings carried, the landings' cuts at 0.72 of their electromigration
     limit, so the gap costs nothing here. And sky130A's cells were wider, the
     lowering's own choice, class (b): left open, the axis of two cuts where the
     heads' straps join `vin`'s and `vss`'s columns tied at every level of the
     lowering's objective, none of which weighs the cell's width, and the solve
     stood them side by side, their pads past the columns, the 2 + 1 cell 96.78
     µm², past its 93 µm² limit; at 2 + 2 the heads took 200 nm of the 400 nm
     that the cell lost, and the wire length's level chose two cuts side by side
     at `vss`'s feed of the body, 155 nm of wire for the other 200 nm of width.
     The port stated them one above the other (`cuts = "two_y"`), as the
     pictures' drawing had them, a workaround that
     [lowering_objective.md](lowering_objective.md)'s step 7 removed, as its
     lengths, which count the cell's width, take them so unstated. Its cells are
     3.7 and 3.0 % smaller on gf180mcuD and 5.4 and 4.9 % on sky130A; its checks
     and its spec pass with the same shortfalls but the redundant cuts', now
     none; its MR gives the tables. `voltage_divider_stick_test` holds the
     counterparts of its pictures' test (the row and the units turned over, no
     single cut, labels renamed drawing the same cell); its layout test draws it
     from its diagram, a parent's connect of each pin among it; its proof's
     soundness tests draw it from its diagram; it left the comparisons with its
     Python, and the normal form's test took the StrongARM's picture for the
     case that used its picture.

   - Built, the double tail: `blocks/double_tail/double_tail.stk`, written from
     its six pictures, its constructions with the dummy switches and without
     under `when`, and held to them by `stick_pictures_test` with two
     differences pinned, `vss`'s pin on its rail and, on sky130A, MD11's clk
     risers C and D beside their gates' vias, joined by `m2`: on the vias they
     would stand 0.115 µm outside the input row's ends, which a column that
     passes a row can't, neither within the row nor clear of it. Its rows equal
     the Python's but the ground rail's width: the rail takes the NMOS latch's
     and the input pair's `vss` contacts, two of them at x 0, and the expansion
     straps each contact to a pin of its own on the rail, where a picture's rail
     straps share one at each place, which a rail as narrow as the PDK's can't
     hold apart, so the diagram widens it, at no cost in area. Two `left_of`s of
     what the pictures drew name the crossing's `m4` vias on N and P, whose runs
     start at N on `high` beside the latch's `m2` run of outn, which the
     expansion would name alike. Then moved into the block as its `layout`,
     `double_tail_layout.py` and `picture_explain` gone, its parameters' single
     cuts the diagram's: gf180mcuD's all kept, each second cut costing 3.3 to
     11.6 % of the cell, and on sky130A only the outputs', whose second cuts
     widen the crossing's via on P and leave `clkb` coupled 1.64 of the symmetry
     test's tolerance unalike to the outputs, against 0.79 with one. Its cells
     are 0.25 % larger on gf180mcuD and 4.0 % smaller on sky130A; its checks and
     its spec pass with the same shortfalls; its MR gives the tables.
     `double_tail_stick_test` holds the counterparts of its pictures' test (the
     crossing turned about the axis, each output over its own side's `clkb`
     riser on both lines, labels renamed drawing the same cell),
     `stick_diagrams_test` its unpaired points, the crossing's vias on N and P
     as the pictures' `Expansion.asymmetric` listed them; its layout test draws
     its construction without the dummy switches, `derived_gaps_test` and its
     proof's soundness test draw it from its diagram, which draws 19 of its 42
     size variants where its pictures drew 21; it left the comparisons with its
     Python. The inspection draws it through `DiagramLayout.drawn`, which gives
     what the lowering drew, as `ScriptLayout.drawn` does.

   - Built, the low-offset OTA's first MR:
     `framework_tests/stick/ota_low_offset.stk`, written from its two pictures,
     `ROUTING` and `COLUMNS`, and held to them by `stick_pictures_test` with two
     differences pinned, `ibias`'s pin on an m2 stub over the bias row's gate
     strap, as the OTA's, and `vss`'s m2 strip on a track of its own below the
     substrate tap's rail, where the picture draws it on the rail's line, which
     no diagram can say. Its rows equal the Python's but the sky130A rings'
     names. Both variants lower and pass `finish`, DRC and LVS in the harness.
     It states commit f52b666f5's `no_end_pads` at the upper pair row's
     collectors by their nets and layers, as no diagram names a join's vias yet;
     its port waits for that form, to narrow them.

   - Built, the low-offset OTA: `blocks/ota/ota_low_offset.stk`, moved from
     `framework_tests/stick/`, as the block's `layout`,
     `ota_low_offset_layout.py` and `picture_explain` gone, and its parameters'
     single cuts, which the diagram states, the field reserved. It keeps what
     the Python stated beside its pictures (`clear` over each quad, the frame's
     `mirror_x` and half turns, gf180mcuD's `least_spaces`, per-via
     `no_end_pads` and the feeds' gate joins' two cuts along x, sky130A's rings
     and outer contact rows), and its single cuts re-measured: gf180mcuD's `x`,
     `out`, tail and `vss` stay, two making the cell 2.37 µm, 965 nm and 60 nm
     taller, and sky130A's tail and `vdd` go, two drawing the same cell. Beyond
     its pictures it states one cut at `x`'s and `out`'s landings on the upper
     pair row's tracks on sky130A: the lowering stands their columns at ±4.62
     µm, where the picture drew them at ±0.515 µm, beside the other net's
     innermost drain contacts, and the landings' two cuts held that row's tracks
     410 nm apart where the lower row's stand 350, so that M2's drain coupled
     0.0109 fF a finger more to the tail than M1's, 72 % of the symmetry test's
     limit; with one cut, 32 % (the picture's 39 %). Its cells are 2.2 % smaller
     on gf180mcuD and 4.0 % on sky130A; its checks and its spec pass with the
     same shortfalls, but gf180mcuD's relaxed cut enclosure, 8 cuts at a corner
     beside a same-net pad, and its MR gives the tables.
     `ota_low_offset_stick_test` holds the counterparts of its pictures' test
     (its rows and pins, `clear` refused at its place by the front end and in
     the drawn cell by `finish`, labels renamed drawing the same cell),
     `stick_diagrams_test` its unpaired points, 18 where the picture's
     `Expansion.asymmetric` listed 5, the same asymmetry read at each join;
     `ota_layout_test` and `ota_gradient_test` read the cells that its actions
     drew, and `derived_gaps_test`, its proof's soundness test and its size
     variants, the same 11 of 18 as its pictures', draw it from its diagram; it
     left the comparisons with its Python, and the normal form's test took the
     resistor preamplifier's picture, which it draws itself, as no diagram gives
     it, for the ten cases that used the low-offset OTA's.

   - Built, the folded cascode: `blocks/folded_cascode/folded_cascode.stk`,
     moved from `framework_tests/stick/`, as the block's `layout`, its layout
     module and `picture_explain` gone, and its parameters' single cuts, which
     the diagram states, the field reserved. It keeps what the Python stated
     beside its picture: the supplies' width, the two same metals, the inputs'
     least spaces, the per-via `no_end_pads` (above), the unrelated conductors
     that it allows, its single cuts, and the finger counts that it is drawn
     for, the picture's `drawable`, as `require`s. It states each crossing's
     outer tracks their own mirror images, a `mirror_x` over each alone, which
     the picture's drawing held without a statement, as the preamplifier's and
     the Miller OTA's do: without them the capacitances between f1 and ibias and
     between f2 and ibias came 86 % of the symmetry test's tolerance apart, with
     them 24.5 % (decisions/blocks.md, "The folded cascode draws from its stick
     diagram, ..."). It states none of the picture's 244 vias' two cuts, which
     pinned a solve's choices on the picture's graph: without them every
     connection but those stated single still holds two cuts, electromigration's
     worst stays 0.93 of its limit, and the symmetry and matching tests meet and
     fall short of the same rules. Of its single cuts, pb's, the inputs' at
     their pins and bp's take two cuts in the same cell and go, 12 of 47; the
     others stay, each reason re-measured on the diagram's cell (f1's and f2's,
     ibias's, the tail's and vss's each make it 60 to 410 nm taller, and p1's
     and p2's leave one of p1's single where p2's takes two). Its cell is 4.2 %
     smaller (3818 µm²); its checks and its spec pass with the same shortfalls
     and ratings, each figure after layout within 0.2 % of the picture's,
     gf180mcuD's DMF.5 end pads leaving 88 landings without a pad where the
     picture left 68, and its MR gives the tables. No block places it.
     `folded_cascode_stick_test` holds the counterparts of its picture's test
     (its rows, the gaps that its one lowering derives, each crossing's outer
     tracks mirrored, labels renamed drawing the same cell), its layout test its
     pins and the parameters that it refuses, `stick_diagrams_test` its unpaired
     points, and `derived_gaps_test` and its proof's soundness test draw it from
     its diagram, the former leaving out of the pins that it states six sides
     that the lowering's draw pass chose and that don't reproduce pinned
     (decisions/routing.md, the sides' entry), pending the lowering's design
     study of its staged solves; it left the comparisons with its Python, and
     the normal form's test took the resistor preamplifier's picture for the six
     cases that used its picture.

   - Built, the resistor preamplifier, the last: its diagram, written from its
     picture and its two overlays, `ROUTING`, `COLUMNS` and `HEADS`, held to
     them by `stick_pictures_test` with two kinds of difference pinned: each of
     the loads' terminals landed once where the picture landed it twice, one
     each side of its label, which no diagram can say, and the outputs' `m2` 0.2
     µm wide, as each output's one strap carries the whole tail (below); then
     moved to `blocks/resistor_preamp/resistor_preamp.stk` as the block's
     `layout`, its layout module and `picture_explain` gone, and its parameters'
     single cuts its `single_cuts`, the field reserved. It places no child
     block, so it needed nothing of Stick's hierarchy. It keeps what the Python
     stated beside its picture: `clear` over the quad, `vdd`'s width, `vss`'s
     single cuts, re-measured, as two make the cell 0.48 µm taller where M1/M2's
     compactness, the picture's reason, holds either way, and its `drawable`'s
     refusals of other tail ratios and finger counts as a `require`, but one
     strip a load, which it draws. Beyond its picture it states two things that
     the picture's drawing held: each crossing's steps within the quad's tail
     contacts second from the axis (`left_of`), without which the lowering stood
     them 3.26 µm from the axis, a tie of its wire length, and the inputs' and
     outputs' capacitances stood up to 5.0 times the symmetry test's tolerance
     apart, with them each step's `m2` 0.14 µm from the other net's free end
     across the axis, as the picture drew them, the inputs' steps' centres 0.14
     µm from it and the outputs', 0.2 µm wide, 0.17 µm, and 19.1 % (the
     picture's 17.4 %); and the outputs' `m2` 0.2 µm wide (`width`), without
     which each output's one strap carried 1.03 of its electromigration limit,
     with it 0.72, where the picture's two runs carried 0.55
     (decisions/blocks.md, "The resistor-load preamplifier's loads are left on
     `m2` by one landing of two cuts on each terminal, ..." and "The
     resistor-load preamplifier's crossings' steps stand within the quad's tail
     contacts second from its axis, ..."). Its cell is 12.6 % smaller (772.99
     µm²); its checks and its spec pass with the same shortfalls and ratings,
     the bandwidth after layout 1.2 % lower, 730.1 MHz, the worst of
     electromigration 0.72 where it was 0.62; its MR gives the tables. Of its
     size variants it draws one of six where its picture drew two: bias devices
     twice as long widen the reference's row past the replica's, which the
     diagram writes the tail's columns within and beside the reference, the
     follow-up that the Miller OTA's port left (done/stick.md, "Open questions",
     "A column between two bands' ends, whose order the rows' placement
     decides"). No block places it. `resistor_preamp_stick_test` holds the
     counterparts of its picture's test (its rows, the gaps that its one
     lowering derives, `clear` refused at its place by the front end and in the
     drawn cell by `finish`, each crossing's outer tracks mirrored by the axis,
     labels renamed drawing the same cell), its layout test its pins, its
     landings and widths, a parent's connections and the parameters that it
     refuses, `stick_diagrams_test` its unpaired points, none, as its picture's
     `Expansion.asymmetric` had none, and `derived_gaps_test` and its proof's
     soundness test draw it from its diagram. With the last picture went the
     comparisons of the diagrams with the pictures (step 7, below).

6. **Reports in the diagram's names,** after lowering.md's step 6: each open
   choice's value, and the conflicts, by the diagram's labels and places, a
   client of what the lowering reports that changes no lowering. It reports the
   choices and writes none of them back into the diagram ([Decided](#decided),
   9).

   - Built, its first slice: 6b's draw report (below): of one variant drawn from
     a diagram, how far it drew and the lowering's failure's kind, the cell's
     size, what the lowering's discovery opened, and where each track, wire and
     column stands, by the diagram's labels, which the expansion's index
     (`Expanded.frames`) gives; and the lowering's objective's levels and its
     CP-SAT work, as the lowering reports them (lowering.md, step 6).
   - Built: 6c ([Step 6 in detail](#step-6-in-detail)), each failure of the
     lowering's that names the diagram's things, at their places, in the build's
     error and the draw report alike, not the conflict alone, every object of
     the placed rows traced to its band's definition and each frame of the index
     with its declared name and its definition's range.
   - Built: 6d ([Step 6 in detail](#step-6-in-detail)), the room that a conflict
     needs said by the diagram's gap statements at their places, which the rows'
     declarations carry (`StatedGap.source`).
   - Built: 6e ([Step 6 in detail](#step-6-in-detail)), the lowering's choices
     by the diagram's places, with the `cuts` and the `exact_gap` that state
     each room and gap, which each drawing, a def's among them, writes beside
     its cell (`name_<pdk>_choices`) and the draw report holds. Step 6 is done.

   6b. **The search for a better track order,** which the designer runs, never
   part of a build (`docs/internal/layout.md`, "Searching for a better track
   order"; decisions/routing.md, "The search for a better track order proposes,
   the designer accepts, ..."). A frame's tracks keep their written order
   strictly (decisions/routing.md, "A diagram's orders narrow the lowering's
   choices and never keep a layout legal, ..."), which costs area where another
   order would pack better.
   `bazel run //framework_tests:stick_search -- --block=<block> --output=<dir>`
   draws the block's diagram strictly in every declared variant, frees each
   channel's tracks and then every track at the build's limits, or at those that
   `--limits` raises, writes each freed solve back as track edits, proposes
   single edits of each list's neighbours besides, draws each candidate strictly
   in every variant, as one text serves them all, combines those better
   everywhere, or better in `--for`'s PDK, and prunes the combination, every
   strict draw at the build's limits; it writes the proposal's text, its diff
   against the diagram, its report and a table into `<dir>`, and the diagram
   only with `--apply`. Without `--for` it is a heuristic over the candidates
   tried, not an optimum across the variants. No lockfile records it: the
   designer accepts the proposal into the text, or doesn't.

   - Built: the track edits, its first MR (stick_format.md, "Editing tracks";
     decisions/routing.md, "A track edit is one operation on the text, ..." and
     "A merge's wires stand in the order that its caller gives, ..."): `move`,
     `merge` and `split` on a `Document` in the front end (edit.rs), each with
     the checks of its text (`apply`) and, through `edit`, a merge's wires in
     each variant and `resolve` of the result, a sequence checked whole; the
     edit fixtures; `stick_edit`, which makes one edit on a file; and
     `//framework_tests:stick_edits_test`, which holds the StrongARM's merge of
     `t_M1_d_M10_d` and `t_outp_outn_latch` and the folded cascode's of `drain0`
     and `t_bnc_bp_tail` accepted in every declared variant, the diagrams
     unchanged.
   - Built: the draw report, its second MR (decisions/routing.md, "A report of a
     lowering in the diagram's names reads the expansion's index, ..."):
     `//framework_tests:stick_draw_report`, which draws one declared variant of
     a block from any diagram file, an edited copy outside the source tree too,
     on the harness's draw (stick_layouts.py), its rows' declarations made from
     that file, and writes the report (stick_draw_report.proto), with DRC and
     LVS where `--check` asks; the expansion's index of each frame's tracks,
     wires and columns with the graph's nodes that each made
     (`Expanded.frames`); and its tests, `stick_draw_report_test` without a
     block and `stick_draw_report_voltage_divider_test` on the voltage divider.
     The lowering's objective's levels and its CP-SAT work, in all and of each
     pass of its discovery, the report holds as the lowering reports them
     (lowering.md, step 6), reading no internal of the lowering's.
   - Built: the search's first part, 3a (decisions/routing.md, "The expansion's
     freeing is the search's own mode, ..."): `stick_expand --free=<tracks>|*`
     and `stick_draw_report --free`, which leave out the orders between each two
     freed tracks, recorded in the `Expanded` and the report; the draw report's
     message moved into the search's crate, `ledare/layout/stick/search/`, which
     owns it and depends on no block; the crate's channels (the tracks between
     two neighbouring bands of `rows`, a row's `above` with the channel above it
     and its `below` with the one below) and its write-back of a freed
     lowering's heights as track edits, splits, moves and merges, which
     `stick_frontend::edit` makes and checks; and `stick_search`, run for a
     block by `//framework_tests:stick_search` (manual), which on one declared
     variant draws the diagram strictly, frees each channel and then every track
     at the build's limits, writes each back, and lowers each proposal strictly
     in parallel draws, its table and texts in a directory. On the StrongARM on
     gf180mcuD it proposed the freed solve's 285.7 µm², confirmed strictly,
     against the strict 310.8; its MR gives every variant's.
   - Built: the search across the variants, 3b (decisions/routing.md, "The
     search for a better track order proposes, the designer accepts, ..."):
     every declared variant at once, each variant's freed solves written back
     and single edits of each list's neighbours (`stick_search::singles`) as
     candidates, each drawn strictly in every variant and judged better
     everywhere, a trade-off, no gain or failing (`stick_search::choose`);
     `--for=<pdk>`, `--allow-loss`, the combination of the admitted candidates
     and its pruning; what a freed solve did that edits can't express, with the
     area left behind; the outputs, `proposal.stk`, `proposal.diff`,
     `report.txtpb` (search_report.proto) and `table.md`; and `--apply`. Its
     tests: the crate's, on made-up results, and
     `//framework_tests:stick_search_voltage_divider_test`, the search end to
     end in the voltage divider's eight variants. On the StrongARM's four
     variants, the compromise proposes four moves, −2.8, −2.4, −2.7 and −2.9 %;
     for gf180mcuD three, −4.0 and −3.9 % there at −1.6 and −2.0 % on sky130A;
     for sky130A the compromise's, as its better orders, as gf180mcuD's freed
     solves, fail strictly on the other PDK. On the folded cascode it proposes
     3627.5 µm² against 3714.3, its two ten-track channels and every track freed
     needing raised limits, in 35 minutes at 24 draws at once. Its MR gives the
     tables.
   - Built: the freed solves at raised limits, its last MR
     (decisions/routing.md, "The search for a better track order proposes, the
     designer accepts, ..."): `stick_search --limits`, which the freed draws
     alone take, every strict draw at the build's; the draw report's `limits`,
     those that the lowering solved at, on every report that it ran in, failures
     included, and the search's report's, of its freed draws and of each draw's
     result; a limit met named, a solve's work or conflict limit or the budget,
     at its value, with the pass and the solve that met it, as the lowering's
     record of the failure holds them (`Outcome.limit_met`); and a write-back
     that `edit` refuses no longer keeps its edits from the single edits. On the
     folded cascode at `--limits=1000,10000000,11000`, its two ten-track
     channels freed reach 3669.0 and 3688.6 µm² and every track 3571.1, against
     3714.3, but `edit` refuses each's write-back, whose moves change the tracks
     that bound a `mirror_x`'s lines (`within = [pc3, pc0]` and `[fc3, fc0]`),
     so the proposal stays 3627.5 µm², as at the build's limits, in 79 minutes
     at 12 draws at once; the StrongARM's freed solves all finish within the
     build's limits, and its proposals don't change. Its MR gives the tables.

7. **The pictures removed:** the `pictures/` package and renaming.py but
   `fingerprints`, which the double tail's procedural test uses
   (`//framework_tests:double_tail_procedural_test`), the edit tool, the
   pictures' fixtures and goldens, the framework tests that pin what pictures
   mean, pictures.md, the "Routing pictures" section of decisions/routing.md
   (what still holds moves to "Stick diagrams"), and CLAUDE.md's "Editing a
   routing picture" and its row. routing_pictures.md moves to `done/` with its
   final status. concepts.md and decisions.md name stick diagrams where they
   name pictures. Not before each test of what a statement or a symmetry does on
   a picture has its counterpart on Stick ([Acceptance](#acceptance)). Detailed
   into its MRs, with what depends on the pictures and each test's fate, in
   [Step 7 in detail](#step-7-in-detail).

   - Begun, with the resistor preamplifier's port, the last picture's: the tests
     that held a diagram to its block's picture or its Python had nothing left
     to compare, and went: `stick_pictures_test`, its normal form's test,
     `stick_pictures.py` and its golden, `stick_declarations_test`,
     `stick_layouts_compare` and `graph_parts.py`, the harness's `GENERATORS` of
     picture layouts, and `lowering_requests.py` with the three tests of the
     blocks' requests through their messages that read its layouts, as no layout
     of Python's lowers since (the messages' own tests in ledare hold them on
     Ledare's fixtures); the recorder,
     `//framework_tests:lowering_requests_record`, records the lowering's and
     the pictures' packages' tests alone. The rest of the step stays.

8. **A column held within its bands' ends, and a strap's landing at its rail's
   end,** once the lowering's IR holds the two relations, which the lowering
   adds in Rust:

   - one that keeps an item within an object's x-extent (decisions/routing.md,
     "A column written within a band's ends is held there by the IR's own
     relation, not by an approximation"): the expansion states it against the
     row's bound for every column written between a band's `left_end` and
     `right_end` whose height reaches the band (`Bound::End`,
     `Against::Within`). Built: orders.rs's `within` states a `Within` of the
     column's run's piece, or of its join at the band where it has none, in the
     object that an order against the band would name, the row's bound or its
     tap's rail for metal on m1, at neither end and by its points (`points`), so
     that its centre line stands within the band's width and its wire may stand
     past an end by up to half its width (stick_format.md, "Row ends"), the form
     in one place, `column_within`; labelled `left_end(r), c, right_end(r)` and
     named by its label and its item, as a landing's within is. The fixture
     column_within has a column within a wide row's ends and outside a narrow
     row's, whose drawn centre line the lowered test's case holds within the
     wide one's and past the narrow one's end, and a column whose 5 µm wire
     overhangs the narrow row's end, its centre line within it. The wire's own
     form failed the Miller OTA and three fixtures on sky130A
     (decisions/routing.md, "A column written within a band's ends is held there
     by the IR's own relation, ..."). Three diagrams wrote a column within a
     band's ends where their layouts stand it outside, and now write it outside:
     the StrongARM's `outn` and `outp`, the latch's, the Miller OTA's `vdd_left`
     and `vdd_right`, the tail's, which land on the input row's dummies' gates,
     and landings.stk's `inp_col`, `tail`'s. Every variant keeps its area but
     the buck stage's on sky130A, 40 nm taller (+0.17 %), the Miller OTA's cell
     drawn otherwise, and passes `finish`, DRC and LVS;
   - one that holds a landing at its rail's end (decisions/routing.md, "A
     strap's landing at its rail's end is held there by the IR's own relation,
     not by an approximation"): the expansion states it for every strap between
     things side by side that lists a rail, at the end on the side where the
     strap's other joins stand, a rail that is taken on past that end too among
     them. Built: run.rs's `rail_end` states a `Within` of the landing's via in
     the rail's object, `native.<row>.rail`, at `LEFT` or `RIGHT`, on m1 alone,
     named and labelled by the end in the diagram's words,
     `right_end(ground)/<via>`, its provenance beside the orders'; the fixture
     rail_landings has a strap landing on each end of a rail and one landing
     where the rail is taken on, and the lowered test's case of it holds each
     drawn landing's m1 pad flush with its rail's end, and its case of a rail
     written after empty brackets at its right end (rail_landing_brackets). The
     front end refuses a rail written between other joins of a strap, or alone,
     which has no end on the side of them, and a second strap landing on one end
     of one rail (check fixture strap_ends), neither of which a diagram has.
     Every variant keeps its area, the Miller OTA's cell alone drawn otherwise,
     and passes `finish`, DRC and LVS; no block's open order choices moved, the
     current DAC's 167 on gf180mcuD and 183 on sky130A (decisions/routing.md, "A
     strap's landing at its rail's end is held there by the IR's own relation,
     ...").

   Both are built on one relation of the IR's, `Within` (graph.proto), an item
   within an object's x-extent, flush with the end that it names, or by its
   points (decisions/routing.md, "A column written within a band's ends is held
   there by the IR's own relation, ..."). Step 2's acceptance, the harness's
   empty list, didn't wait for them.

## Step 2 in detail

### What the expansion reads and gives

`expand(variant, rows, facts)` in `stick_expansion`, beside step 1's
`declarations(variant)`, reads:

- the `Variant` of the variant, which `resolve` gives, checked;
- the rows as the rows' placement places step 1's declarations, `placed.proto`'s
  `Rows`, before any lowering widens a gap: the contacts, their order and their
  names don't depend on the gaps, so the graph made there holds at the gaps that
  the lowering chooses, as a picture's expansion on `draw`'s rows does;
- the front end's `Facts`: the schematic's matched groups, its ports' edges and
  the PDK's layers. A group's facts hold what the front end's checks read, its
  members and whether it asks for the same metal or for no unrelated conductors
  (`Facts::MatchGroup`), and since 2e whether it asks for a common centroid or
  for equal second moments (`COMMON_CENTROID`, `EQUAL_SECOND_MOMENTS`), which
  decide whether the centroids' refusal holds of it, as `draw`'s `_ACROSS_ROWS`
  does, so that the expansion reads the schematic through `Facts` alone, as the
  front end's checks do, rather than decoding the circuit a second time.

It gives an `Expanded`, a message of expansion.proto in the expansion's package,
as the code that owns the format keeps its .proto:

- the graph, graph.proto's `Graph`: its nodes, segments, the orders that the
  text binds, the correspondences, the exports, the accesses, and the spacings,
  widths and same metals that the IR holds;
- the statements, statements.proto's `Statement`s, which the caller states on
  the layout: the vias' cuts, `cut_choices`, `shield`, `clear`, `spacing`,
  `width`, `same_metal`, `allow_unrelated_conductors`, `least_spaces` of metals,
  and the gaps held equal (`Alike`). Those that the rows draw by, `least_spaces`
  of `"poly"` or `"diff"` and `single_cuts` of nets, whose heads then hold one
  cut, are stated before the rows are placed, as `Layout.state` takes them then,
  so they come with step 1's declarations, which 2f adds to its action;
- the cell's abutting edges and its pins' places, which the caller states as
  `Layout.abut` and `Layout.pins_at`, and the layers that it leaves open, each
  with its reason, which the caller states as `Layout.leave_open`
  (`Expanded.open_layers`);
- the provenance: of each name in the graph and in the statements, its entry's
  text range, and what it is in the diagram's words, as `Unpaired.point` says
  it.

2a's `Expanded` holds the graph and the provenance (`Origin`: a name, its
entry's byte range, and its words); 2e adds the statements, a repeated
statements.proto `Statement`, with the gaps held equal (`Alike`) alone, and 2f
the other statements, the abutting edges and the pins' places, with what makes
them. A pinned gap's images aren't declared: the expansion checks them on the
placed rows, and the lowering holds them as wide as it is
([Correspondences](#correspondences)).

A program, `stick_expand`, reads a variant's files as step 1's
`stick_declarations` and `stick_check` read them, and the placed rows, and
writes the `Expanded`, or the diagnostics at their places and exits 1, so that
the expansion is a step with protobuf in and out, as the lowering is
(done/lowering_in_rust.md, "The program"), and the harness and later the
framework reach it through that contract ([Open questions](#open-questions)).

### Naming

Every name that the expansion makes comes from the diagram's labels and words,
never from a count, and the graph lists its nodes and segments in the diagram's
order, so that the solve's ties, which it breaks in the graph's order, follow
the text (decisions/routing.md, "The expansion names what it makes of the graph
and the statements from the diagram's labels, ..."):

| What the expansion makes | Named after | For instance |
| -- | -- | -- |
| A labelled thing's wire or column | its label | `tail_trunk` |
| A wire without a label | its track and its net; where the track holds two wires of the net, also its first join | `t_clk.clk`, `high.outp.outp_gates` |
| Where a column joins a line: a via, a junction or a landing, one for each column and line | its via's label, or the column, `@`, and the track, rail or strap that joins it there first in the text; a landing on a rail's metal with `.pin` after it for its pin | `vdd_left@t_vdd`, `vss@strap.vss.tap3-vss`, `vss_in@ground.pin` |
| A join, where a wire's name holds it | a column by its label, or its via's; `contacts(of, net)` by its `of`, `gate(of, net)` by its `of` and `gate`; an `of` by its band's label, and its half after it | `pair.left`, `pair.right.gate` |
| What a `contacts` or `gate` join makes of one contact or gate strap: its access, its via, its escape, its landing | the wire or strap, `/`, and the rows' name of the contact; the access so, its via and escape with `.via` and `.escape` after it, as `Design.access` names them | `t_tail_pair.tail/pair.tail.sd.4`, `t_tail_pair.tail/pair.tail.sd.4.via` |
| A segment | its wire, column, rail or strap, `/`, and its two nodes' own parts, `-` between them, in its direction: a contact's via by the rows' name of the contact, a column's join by the column on a run and by its line on the column, an end by its side or edge | `t_tail.tail/pair.tail.sd.4-pair.tail.sd.5`, `tail_col/t_tail-top` |
| A free end, an end at an edge, a rail's end | its wire, column or rail, `.`, and its side or edge; a rail's end, its pin, with `_end` after it | `outn.top`, `t_in.inp.right`, `ground.left_end` |
| A rail's strap to a contact | the rail, `/`, the rows' name of the contact: its pin on the rail so, the strap with `.strap` after it | `ground/tail.vss.sd.1.strap` |
| A strap | `strap.`, its net, and its first and last joins, `-` between them, or its one join | `strap.vss.body-vss_pin`, `strap.top1.chain` |
| What a strap makes of a contact or terminal, or of a rail it lands on | the strap, `/`, the rows' name of the contact or the rail's label; a via with `.via` after it, a rail's pin with `.pin`, a diode's joint beside a contact with `.joint` | `strap.vss.tap3-vss/tap3.pin`, `strap.x.load-load.gate/load.x.sd.2.joint` |
| A correspondence | its statement's text as `print` writes it on one line, without its `when`, which says only where it exists, after its frame's name and `.` where the layout has several frames | `half_turn(nets = {"outa": "outb"}, columns = {...}, within = [r3, r2], about = [...])`, `core.mirror_x(...)` |
| An order that the text binds | the statement that would state it, its label, then `/` and its two items | `left_of(m1d_land, clk_left)/m1d_land/clk_left/t_clk-top` |
| A spacing, a width, the same metal, a `left_of` or `above` | its text as `print` writes it, which is also the label that the lowering's reasons quote | `spacing(["clk"], ["tail"], times = 3)` |

A frame is named as step 1's declarations name it, by its label or else its top
labelled band's, and one with neither, or that shares a name, is refused there
(decisions/routing.md, "Stick's expansion writes a variant's rows' declarations
as Python's API writes them, ..."). A correspondence is named by its statement's
whole text, as a spacing is, since two statements of one word over the same
lines may differ only in their columns and `about`, as the mirror bank's two
`half_turn`s within `[r3, r2]` do. 2a settles the spelling of the wires' names
and 2b those of the columns, rails and straps, which their fixtures pin. A name
that two things would share is a fault of the rule, which the expansion refuses
with both entries' places, never told apart by a number. The rows' contacts,
rails and objects keep the rows' names, which are the request's pins and
objects; a name that the expansion makes of one contact carries the rows' name
of the contact, which changes with the fingers, as the contact does, and which
no statement names.

### Contacts

The expansion reads each row's contacts from the placed rows, at the finger
count that the variant's parameters give: `Row.contacts`, left to right, a
transistor's of kind `SD` or `GATE`, and a passive device's of kind `TERMINAL`,
each with its net (`shape.net`); a tap's rail, `Row.rail`; the pins by name
(`Rows.pins`), which the lowering's request takes; and the rows' objects by
their row and role (`Object.row`, `Object.role`), a row's bound where an order
names its end. It selects by row, kind, net and order, and never reads a name's
spelling, as the lowering reads none (proposals/done/lowering.md, "Names are the
clients' keys"): native.rs names a contact `{row}.{net}.{gate|sd}.{i}`, its `i`
counting the row's contacts of both kinds, and a passive device's terminal
`{row}.{device}.{a|b}`, neither of which the expansion takes apart.

- **`contacts(of, net)`** is the row's contacts of `net` of kind `SD`, or the
  passive row's terminals on `net`; **`gate(of, net)`** its contacts of `net` of
  kind `GATE`, one for each strap.
- **A half** is the contacts whose window lies left, or right, of its frame's
  axis, and both halves hold one whose window meets it. A frame's rows stand
  about an axis at x = 0 of its own coordinates (decisions/routing.md, "Frames
  of rows stand side by side, ..."), which the frame's offset moves
  (`Frame.offset`, none where one frame is placed).
- **The side of an escape** is the side of the row that the wire's track stands
  on, as a picture's arrow gives it, not the contact's own `up`.
- **Two contacts that face each other**, of the rows above and below a wire's
  track, their windows overlapping across x, share one via, the upper one's
  (stick_format.md, "Wires and joins"): each keeps its access and its escape, up
  and down to that via. A picture refuses them (`_shared`). 2a's lowered test
  lowers such vias on both PDKs, where the upper row's `sd` is `"down"` and the
  lower's `"up"`; with the upper's `"up"`, its gate straps stand in its escape's
  way, which the lowering refuses.
- **A terminal that a wire of a neighbouring frame takes** is its pin, on the
  wire's run where the wire is on the terminal's metal, else under a via from
  that metal up to the wire's (`Via.at`), as a picture's `_terminals` lands on
  one; a wire below the terminal's metal is refused, and so is a wire that takes
  one terminal alone on its metal, which would draw nothing beyond it: a
  picture's run from a terminal always runs on to something, and the lowering
  refuses a pin that nothing meets. Its pin's native area is off, as
  `Design.pin`'s default. A via on a capacitor's terminal b, which a picture
  refuses as narrower than a via's pad, is the lowering's to refuse, as it reads
  the PDK's figures and the expansion takes no name apart.
- **`over`** is the set's middle contact, where its contacts are odd in number,
  which a column rises from as a collector's spine does; and the gap between the
  middle two where they are even, a landing between their vias (`Via.on`).
- **Brackets** land each column that they hold on the wire's track between the
  vias of the first and the last contact or gate strap in them, as `Design.land`
  lands one (`Via.on`).
- **A strap between rows** pairs each contact of the upper row with the one of
  the lower that faces it, their windows overlapping across x, or the only two
  there are, as a picture's join does (`_facing_pairs`); a contact that faces
  none, or more than one, is refused. A transistor's contacts are strapped on
  m1, their own metal: no via stands on one, as its pad is wider than the
  contact's window, which 2b's lowered test shows, so a strap on another layer
  over them is refused, and a wire on that layer takes them through its
  accesses. A passive row's terminals are taken under a via, or on their own
  metal, as a wire takes them.
- **A diode** joins each contact on m1 to the gate strap that overlaps it across
  x, else to a joint at the gate straps' height, and the gate straps and joints
  by one bus on m1, as `_diode` does; on another layer it is refused.
- **A column's joins** are one node for each column and line, a track, a rail or
  the line of a side-by-side strap, whatever joins it there: a via from the
  lowest layer that meets there to the highest, or a junction where they are
  one. Its segments run up from each to the next, top to bottom, and on to the
  edges of its `to`. Within a frame the text orders its lines; between frames,
  which stand side by side, it doesn't (stick_format.md, "The layout and its
  frames"), and no estimate of the heights holds at every gap that the lowering
  may choose: 2b's first form ordered them by the placed rows' heights, which a
  widened gap reversed, so that the column's segment ran the wrong way and the
  lowering failed. So the diagram states it, `above(a, b)` between two of the
  column's joins, labelled `via`s, which the column's segment holds; 2b reads
  those statements for this, and 2d gives every other `above` its order: one
  between two joins of one column that its pieces already stand in that order
  states nothing more, as two vias that one column joins take no order
  (decisions/routing.md, "An order may name the layers it separates, ..."). A
  column whose joins in two frames no `above` orders is refused.
- **A rail** lands a column within its ends by a via at a pin of the rail, as a
  picture's `_landings`; one beyond an end, which `columns` places, on its m1
  taken on from a pin at that end to each such column in turn and on to the edge
  of its `to`, each piece continuing the rail (`continues`), as `_beyond` and
  `_rails_to_edges` do. Its `contacts` are strapped on m1 straight up or down to
  pins of their own on the rail (`_rail_straps`).
- **The order of a wire's joins** places its columns: the contacts between two
  columns stand as placed, and each group right of the one before, which the
  expansion refuses where the rows place them the other way. Two contacts that
  face each other share a via only where no column is written between them.
- **A free end** is a junction that reaches toward its images (`reaching`). The
  lowering refuses one that no correspondence holds, and `resolve` one without
  an image, so a free end lowers only with 2e's correspondences, which the
  lowered test shows.

### Correspondences

`resolve` pairs points at the diagram's level, a line and a place on it, and
doesn't keep the pairs: symmetry.rs finds each point's image, and the `Variant`
holds only the points without one. 2e makes the `Variant` carry each statement's
images, and its points that are their own images, so that the expansion takes
the pairs from the front end and judges none of the text again
(decisions/routing.md, "The expansion takes the front end's judgements of the
text from the `Variant`, ..."). The expansion pairs the nodes of each two points
that are images:

- of two sets of contacts or gate straps that a wire, a rail or a strap takes,
  each contact with the image set's contact at its mirror place as the rows
  place them, its window (placed.proto's `Contact.shape`) the same across x
  under `mirror_y`, and mirrored about the statement's centre under `mirror_x`
  and `half_turn`, the frame's axis or a written `about`'s; each contact's via
  with its image's, or its pin on a rail, as an escape is a segment, which no
  correspondence pairs (stick_format.md, "Symmetry"). A contact with none of the
  partner net there has no image, and the statement doesn't hold it: so a row
  whose pattern repeats rather than mirrors (the Miller OTA's `M3 M4 | M3 M4`),
  or image rows that place a device on opposite sides (the mirror bank's `r3`
  and `r2` under `mirror_y`), pair only the contacts that stand at mirror
  places. A strap's join is its row's own point, each half's where it names a
  whole row with halves, as the front end's is, and its via on a passive
  terminal pairs with its image's. symmetry.rs takes a whole set as one point,
  so a row's set that spans its axis, as the StrongARM's
  `contacts(pair, "tail")`, is its own image while it holds several contacts,
  each of whose image is another of them; only one that stands on the axis pairs
  with itself, which the lowering holds there. A row's contacts as the rows
  place them, their pins, pair with nothing, as a picture's terminals don't, nor
  a terminal that a wire takes on its own metal, which is its pin;
- of two joins with columns, their vias or junctions; of two free ends, or a
  free end and a join with a column, their nodes; of two rails' ends where
  straps land, the straps' vias there; and of a point that is its own image and
  makes one node, a join with a column paired with itself or a via on a gate
  strap across the axis, that node with itself, but a free end, which only
  another image holds, as a picture's (`_ends_held`). A boundary pairs with
  nothing, as in a picture's expansion.

Each statement is one correspondence, its `about` two contacts that are each
other's images: of a `half_turn`'s `about`, each set's first contact, which
binds, so that no other is searched and one that the graph doesn't take is
refused at its place; otherwise a contact and its image, as above, as a
picture's `_about` takes a bundle and its mate. The front end lists the sets
that may give it (`Judged::centres`): `about`'s alone; else each set and its
image among the statement's points, two sets before a set that is its own image,
contacts before gate straps; and, where the statement needs its centre across
the columns alone, under `mirror_x` or with its centre free across its lines,
and its points hold no set, each set of a half of its frame's rows and the other
half's of the partner net, as a picture's `_about` takes a bundle anywhere in
its frame. The expansion takes the first that holds a contact and its image both
of which the graph holds as pins, as the lowering reads the centre from the pins
of its graph. A `mirror_y` or `half_turn` whose lines from `first` to `last`
hold no band, as a crossing's tracks, has its centre across the lines free
(`free`), which its pairs alone place, as a picture's does (`_free_y`). Under
`mirror_y` and `half_turn` the gaps between rows that are each other's images
are held equal, a statement of the rows' names (`Alike`), where the statement's
correspondence pairs nodes, as a picture's declaration that pairs nothing keeps
no gap (`_gaps_together`, `_alike`): a statement compares points, not rows
(stick_format.md, "Symmetry"). A pinned gap holds its images as wide as the rows
place it, the greater of its length and what the rules ask, which the lowering
holds (`Alike`); the expansion refuses pinned images that the rows place at
different widths, and another image that they place wider than a pinned one,
comparing the widths as placed, as `_held_images` does, not the lengths stated,
since 0 nm and 1 nm may place alike. The rows aren't placed again with the
images as wide, as `_held_images` places a picture's: the lowering widens them,
holding them equal.

### What the expansion refuses

The expansion reads a `Variant`, which passes every check of stick_format.md's
"Each variant checks", and refuses again nothing that `resolve` checks. It
refuses, at the diagram's places, what needs the placed rows:

- a column written between two bands' ends that the rows' widths order the other
  way, which done/stick.md leaves to a refusal once the rows are placed ("Open
  questions", "A column between two bands' ends, ...");
- a matched group whose centroids the gaps that the lowering derives could move
  apart, as `draw` refuses a picture's (`_check_mirrored_rows`);
- a symmetry statement that pairs nodes and has no centre: no set that may give
  it ([Correspondences](#correspondences)) that holds a contact and its image
  both of which the graph takes;
- a written `about` whose sets' first contacts the rows place none of, or the
  graph takes as no pin;
- two pinned gaps that the statements keep each other's images, which the rows
  place at different widths, and another such gap that they place wider than the
  pinned one.

What needs a distance or the PDK's figures is the lowering's to refuse, as
stick_format.md assigns it: a `cuts` on a via that it doesn't choose, a width's
layer or value, an `exact_gap` that can't hold the wider wires, a free end whose
mirror place isn't free, two contacts too near for a via each. What the drawn
cell must hold is `finish`'s. One check of `draw`'s needs neither and moved to
`resolve` with 2b: that a port which the schematic says a parent joins at an
edge, and which the diagram makes a pin of, has a pin piece that reaches that
edge (`_check_edges`), which stick_format.md's "Each variant checks" lists. The
pictures keep their own until they go (step 7).

2b's expansion refuses, besides, what it can't draw and needs the placed rows to
see: the contacts between two columns that the rows place against the written
order, a contact of a strap between rows that faces none or two, a landing among
terminals on the run's own metal, where no via stands, a wire's pin that is no
piece of its run, and a column `over` an odd number of a transistor's contacts
that a strap takes, which would rise from a via on the middle one, whose window
can't hold it; over an even number it rises from a via of the strap between the
middle two. What it can't draw that the text alone shows is `resolve`'s, which
2b adds to stick_format.md's "Each variant checks" ("Drawing"), so that
`stick_check` passes no diagram that the expansion always refuses. The expansion
also refuses a column joined in two frames whose joins there no `above` orders,
as it reads the statements' pairs.

### The harness

Until a block draws from its diagram, a harness in `framework_tests` draws the
seven from theirs, which 2c builds and every later MR runs:

- **The layout:** a variant's `Layout`, of its schematic and parameters, as the
  layout action makes it (ledare/layout/generate.py); the statements that the
  rows draw by, stated; the rows placed from step 1's declarations, the `.binpb`
  that its action writes for the variant, through an entry of `Layout`'s that
  places a `Declarations` message, which 2c adds in ledare/layout if step 1
  doesn't; `stick_expand` on the placed rows (`NativeRows.placed.rows`); the
  graph read through graph_messages.py and the statements through
  statements_messages.py, stated, with the abutting edges and the pins' places;
  the graph lowered once, through the caller's side of the lowering
  (routing/lowered.py's `apply_lowering`), with the rows' pins and objects
  (`objects_of`), as `draw` lowers a picture's; and the cell finished. The
  parameters' `single_cuts` aren't stated: the diagram states its own. Until 2d
  to 2f drew them, `stick_expand` left out, for the harness alone, the orders,
  the symmetry statements, the other statements and the cuts, and said which a
  variant held, which its list's entry recorded (2a, above); 2f deleted the
  option.
- **The tests,** `stick_<block>_check_test_<pdk>`, one for each block and PDK:
  each variant drawn, finished, and checked by DRC and LVS as
  `current_mirror_check_test` checks a cell that no block draws (`drc_check`,
  `lvs_check`). 2c measures each draw and each check, and sets each test's size
  and timeout from what it measured, in a comment beside it in the BUILD file;
  where a block's variants on one PDK take too long for one test, they are split
  further, a test for each variant.
- **The failures,** a list of the variants that fail, each with the stage where
  it fails: placement, the expansion, the lowering, `finish`, DRC or LVS; what
  it fails with there, which the test pins whole: the diagnostics or the error's
  text, `finish`'s problems, DRC's violations by rule with their counts, or
  LVS's mismatches; what its graph was lowered without; and why. A variant that
  passes every stage with part of its diagram left out is listed too, with no
  stage, so that the list is empty only when every variant passes whole. The
  test is strict both ways, as stick_diagrams_test's `_STICK_FAILURES` is: a
  listed variant that passes, fails at another stage or with anything else, and
  an entry for a variant that isn't drawn, fail it. So a regression within a
  failing variant shows, and the test stays green as 2c to 2f empty the list.
- **A golden** of each block's layouts drawn from its diagram, as the size
  variants' are (`layout_golden_test`), so that a change that moves one shows in
  review: each check test holds the cells that it lowers to a golden file of its
  own, which it writes with `--update`, so that each variant is lowered once;
  and a golden of each variant's expansion as text, without lowering, shows a
  change to its graph while its lowering fails.
- **The comparison,** `stick_layouts_compare`, run with `bazel run`, no test:
  for each variant, the cell's area and, by net, the graph's vias and its
  segments by layer, drawn from the diagram and from the block's picture as the
  layout action draws it, whose graph it takes as lowering_requests.py takes a
  layout's first request; a net's are those that join its pins. Each MR from 2c
  on gave its table in its description, until the last picture's port removed
  the comparison, the first piece of step 7 (step 7, "Begun").

The harness reaches the lowering only through routing/lowered.py, whose `lower`
builds the request from the layout's snapshot and sends it to the Rust `lower`
program (done/lowering_in_rust.md, Decided, 8 and 13). The expansion builds the
graph in Rust and could call the lowering's crates in its own process
(done/lowering_in_rust.md, "Why", "Rust's own clients"); the harness doesn't, as
the cell that `finish` checks is a `Layout`'s.

### Where the tests go

As CLAUDE.md's "Where a test goes" says:

- **Ledare's own, in the crate:** each module's unit tests beside it, and
  fixtures of Ledare's own in `ledare/layout/stick/expansion/fixtures/`, each a
  diagram, its parameters and a circuit that copies no block, the rows placed by
  the rows' crate in the test: each fixture's `Expanded`, as text, in a golden
  file that `-- --update` writes, as the front end's fixtures are. One fixture
  for each kind of join, of order, of correspondence and of statement, and each
  refusal. `stick_expand` has a test of its own there, of both outcomes.
- **Ledare's own, lowered:** a test in the expansion's package lowers some of
  those fixtures through `stick_expand` and routing/lowered.py, on schematics of
  Ledare's own, and finishes them, as the pictures' cases
  (pictures/\*\_cases.py) draw theirs.
- **Real blocks', in `framework_tests`:** the harness, its test, its golden and
  the comparison. `ledare` depends on no block.

### What the pictures' Python is the reference for

The pictures' expansion (ledare/layout/routing/pictures/expansion.py) makes what
the expansion makes, through the `Design` API (routing/pictures/\_design.py),
whose `Routing.graph` gives the IR; each part of the expansion follows the
functions below, and makes graph.proto's messages directly:

| The expansion's part | Its reference |
| -- | -- |
| A wire's `contacts`: an access to each contact, and the run between them | `_collectors`, `Design.bundle`, `Design.collect` |
| A wire's `gate`: a via on each strap | `_accesses`, `_access`, `Design.access` |
| A column in brackets with contacts or gate straps | `_track_landings`, `_land`, `Design.land` |
| `over` | `Design.collect`'s `spine`, `_spine` |
| A column's joins with wires, and its segments | `_generic`, `_column`, `_column_end`, `Design.via`, `Design.wire` |
| A rail's contacts, a column landing on it, its continuation, `to` | `_rail_straps`, `_landings`, `_landing`, `_rail_beyond`, `_beyond`, `_rails_to_edges` |
| A diode, a join of two rows, a passive row's terminals | `_diode`, `_join`, `_facing_pairs`, `_terminals`, `_capacitor_landing` |
| `end()`, `to`, `pin` | `Design.junction(reaching=True)`, `_edges_drawn`, `Design.boundary`, `_exports`, `_rail_exports`, `Design.export` |
| The orders | `_orders`, `_beside_row`, `_against`, `_obstacle_for`, for their form; which pairs is stick_format.md's "What the order binds", not the picture's rule |
| The correspondences | `_correspond`, `_about`, `_free_y`, `_ends_held`, for their form; the pairs are the front end's |
| The gaps held equal, the pinned images, the matched groups' centroids | `draw`'s `_gaps_together`, `_alike`, `_held_images`, `_check_mirrored_rows` |
| The statements, and the graph's spacings, widths and same metals with their labels | `draw`'s `Snapshot.state`, `_spacings`, `_widths`, `_same_metals`, and the labels that `_Expander.expand` sets |

What the expansion leaves out of the pictures':

- explain, and what serves it: the notes, extents and elements, `_noted_edges`,
  `beside_rows`, `_mark_narrower`, `asymmetric_at`;
- what a picture's syntax needs, which `resolve` or the rows' crate checks of a
  diagram: `_check_rows`, `_check_frames`, `_trace_nets`,
  `_overlays_joining_nothing`, `_passing_over`; and `statements.check`'s
  verdicts, which are `resolve`'s;
- `_check`'s comparison of a picture's left-to-right claims with the contacts: a
  diagram's claims are the graph's orders, whose contradictions are the
  lowering's conflicts, but for the band ends' order above;
- the errors' rendering at the picture's places (`_unanchored`, `_on_its_axis`,
  `_crowded`, `located`), which step 3 does at the diagram's, through the
  provenance;
- what a stick diagram can't say
  ([What a picture says that a stick diagram can't](#what-a-picture-says-that-a-stick-diagram-cant)).

### The MRs

The geometry is two MRs, 2a and 2b: in one, with its fixtures, it would be more
than about 3,000 lines, as the pictures' functions that it follows are about
1,800 lines of Python.

- **2a. Wires, contacts and gates, with the names and the program.** `expand` of
  the wires on their tracks and their `contacts` and `gate` joins: each
  contact's access, its escape and its via, the run between them, a passive
  row's terminals taken by a wire of a neighbouring frame among them; the names,
  as [Naming](#naming) says, and the provenance; expansion.proto with
  `Expanded`; and `stick_expand`, with its test of both outcomes. Its tests are
  the crate's: unit tests, and fixtures of each kind of join and of each half,
  whose golden pins each access's `NativeAccess.envelope` and each pin's
  `Pin.native_area` explicitly, beside the nodes and segments, as the pictures'
  expansion sets them: a collector's accesses take its vias as their envelope
  (`Design.collect`), an access alone takes none (`Design.access`), and a
  contact taken through a bundle is `auto` (`Design.bundle`). Done when each
  fixture's graph names every node that its segments, accesses and exports name,
  each name once and none from a count, and its golden pins each name's
  provenance. Built: `stick_expansion::expand` (expand.rs, contacts.rs),
  expansion.proto, `stick_expand`, the fixtures in
  `ledare/layout/stick/expansion/fixtures/` with fixtures_golden.txt, and the
  text form that checks every fixture's graph for a dangling or shared name and
  a name without its provenance (text.rs, `problems`), and the lowered fixtures'
  test (lowered_test.py), which lowers facing contacts on shared vias and a
  capacitor's terminal on both PDKs, and a resistor's terminal, on rows written
  in the test, which it holds to the diagram's declarations (rows/declared.py)
  until 2c places those. Until the later MRs draw them, `expand` refuses at its
  place what they add (columns, straps, a rail's contacts, `end()`, `to`, `pin`,
  a `contacts` or `gate` join's own `cuts`, the symmetry statements and the
  statements but the gaps), so that no graph leaves out what its diagram says;
  each MR lifts its own. So `stick_expand` refused each of the seven diagrams
  until 2b, and after 2b refuses each for the statements of 2d to 2f that it
  holds. So that the harness shows the lowering, `finish`, DRC and LVS before
  2f, 2c adds a way for a test alone to have them left out, and say so:
  `stick_expansion::expand_leaving_out` and `stick_expand --leave-out=` of the
  kinds `orders`, `symmetry`, `statements` and `cuts`, which prints
  `left out: <kind>` for each that the variant holds. The default leaves out
  nothing, so that the expansion's contract stays that no graph silently leaves
  out what its diagram says. The harness passes the kinds not built yet, and
  each entry of its list records what its variant was lowered without; 2d, 2e
  and 2f each remove their kind from the harness's set, and 2f deletes the
  option. Its fixtures are on gf180mcuD alone, and none labels a wire, which
  only a statement's naming it allows; both wait for later MRs.

- **2b. The rest of the geometry.** The columns and their joins with wires,
  rails and straps, the landings in brackets, `over`, the rails and their
  continuation, the straps, the diodes and the joins of two rows, the passive
  rows' terminals joined by straps, `end()`, `to`, the pins and their exports;
  and `resolve`'s check of the ports' edges. Its tests are fixtures of each, in
  the crate, done as 2a's are. Built: stations.rs (where each column joins each
  line), run.rs (a wire's or a side-by-side strap's run, its landings and
  `over`), joins.rs (columns, rails, straps, diodes and pins), lines.rs (the
  lines' places), the refusals above, `resolve`'s checks of what the expansion
  can't draw (checks.rs, `drawable`), fixtures of each with one for each
  refusal, the lowered test's cases of a column landing between two contacts,
  `over`, columns to edges with their pins, a wire to an edge with its pin, a
  rail's contacts, landings and metal beyond its ends, straps between rows, a
  diode and a strap beside a rail, and passive terminals joined by straps; and
  `resolve`'s check of the ports' edges (checks.rs, `port_edges`), with its
  check fixture. A free end is drawn and tested on a variant whose symmetry
  statement a unit test drops, as it lowers only with 2e's correspondences. The
  Miller OTA's diagram labels the joins of its four columns joined in two frames
  (`vdd_link`, `ibias_link`, `y_link`, `out_cc`) and states their order by
  `above`, as its picture draws them; with `y_link` the other way the lowering
  finds the rows' heights contradictory whatever the gaps. With the statements
  of 2d to 2f set aside in the variant, a scratch check expands each of the
  seven in its 20 variants with no dangling or shared name; `stick_expand`
  refuses them for those statements but the voltage divider's `units2_2`
  variants on sky130A, which hold none, and expand.

- **2c. The seven end to end.** The `Layout` entry that places a `Declarations`
  message, if step 1 doesn't add it, tested in ledare/layout, by which the
  lowered fixtures' test then places its rows; and in `framework_tests` the
  harness, its tests by block and PDK, sized from what it measures, with the
  list of the variants that fail and what each fails with, the golden and the
  comparison. It comes after step 1b, so that the Miller OTA's rows place. Done
  when the harness draws the seven in their 20 variants, each passing or listed
  with its stage, what it fails with and why, and the MR's description gives the
  comparison's table and the tests' measured times. Built:
  `Layout.place_declarations` (ledare/layout/rows/from_message.py), tested in
  `//ledare/layout:place_declarations_test`, by which lowered_test.py now places
  its rows, rows/declared.py staying for stick_declarations_test until step 7's
  first piece; `expand_leaving_out` and `stick_expand --leave-out` (2a, above);
  and in `framework_tests` the harness (stick_layouts.py), its tests
  `stick_<block>_check_test_<pdk>`, the list (stick_layouts_failures.py), the
  goldens of the cells that lower, which those tests hold, and of the expansions
  as text, without lowering (`stick_expansions_golden`), and
  `stick_layouts_compare`. Of the 20 variants, the voltage divider's eight pass
  `finish`, DRC and LVS, six of them with their `width` statement or a via's
  `cuts` left out; the other twelve fail at the lowering: the Miller OTA's, the
  folded cascode's and the StrongARM's four tracks' for a free end, which needs
  2e's correspondences, and the buck stage's, the current DAC's, the mirror
  bank's and the StrongARM's at the solve's work limit, which 2d's orders and
  2e's correspondences narrow ([Decided](#decided), 4).

- **2d. The written order.** The orders that stick_format.md's "What the order
  binds" says the lowering keeps, as the graph's orders between the things'
  nodes, segments and the rows' bounds: two columns whose metal on one layer
  overlaps in height, a column against the end of a band that it passes or
  joins, a track in `rows` against every band, two tracks whose wires pass each
  other on one layer, and a wire's or strap's columns against the contacts and
  gate vias written before and after them; and `left_of` and `above`, labelled
  by their text. The front end's checks of `left_of` and `above` judge already
  which two columns and which two tracks the text binds (checks.rs's `ordered`),
  and the `Variant` carries those pairs, so that the two read one rule; the
  other orders are the `Variant`'s own, its `columns`, its `rows` and each
  wire's joins, in their order. The refusal of a column between two bands' ends
  that the rows order the other way. Done when each fixture's graph orders
  exactly the pairs that its text binds, one fixture for each kind, and one with
  a pair that its text doesn't bind and that the graph doesn't order; and the
  harness's list and comparison are updated, `orders` gone from what it leaves
  out.

  Built: orders.rs, which states each pair as the graph's orders, of the things'
  own runs (`own`), each labelled by the statement that would state it, and the
  written `left_of` and `above` by their text; the `Variant`'s `bound` pairs
  (`Bound`: two columns, a column against a band's ends, two tracks), which
  `resolve` judges by the rule that its checks of `left_of` and `above` read
  (checks.rs, `bound`, `Index::overlap`, `Index::passing`), and each statement's
  text as `print` writes it (`Statement.text`); the refusal of a column between
  two bands' ends that the rows place the other way; fixtures of each kind
  (order_columns, order_ends, order_tracks, order_frames, order_trunk, left_of,
  above, left_of_layers, left_of_bound) and of the refusal (ends_reversed), each
  with pairs that the text doesn't bind and the graph doesn't order, and the
  lowered test's cases of all nine on both PDKs, each drawn as it orders. What
  building it showed, which the plan above didn't say:

  - A wire's or a strap's columns against the contacts and gate vias written
    before and after them take no order of their own: the run's pieces, each of
    positive length in its direction, stand its stops in the written order
    already, and an order between two stops of one run, or of one rail's metal,
    would keep the pads that its metal joins a space apart.
  - Every bound pair is stated: the current DAC's diagram takes 331 orders. A
    first form left out each pair that two others seemed to imply, and so lost
    pairs whose implying orders it never emitted.
  - One fixture of 2a, terminals.stk, wrote its wire's track above `pair`, where
    the terminal that it takes, held by `align = "top"`, stands at `pair`'s
    height: the track now lies over the row, in its `above`.
  - Two columns of one net whose runs meet at one line alone, where a path of a
    wire's pieces leads from the first's join to the second's, through any stops
    between, as the StrongARM's `m1d_trunk` and `m1d_land`, take no order: the
    pieces stand them in order, and an order between their runs, which `resolve`
    binds at that line, kept m3's space between them, more than the contacts
    that they land among leave (order_trunk.stk, order_through.stk). Two that
    only land among the sets in a wire's brackets there, which no path of pieces
    orders, take theirs (order_landings.stk).
  - A column written within a band's ends has no order against them: no order of
    today's IR holds a thing within another's bound, and the placed rows give no
    object at a row's end. The user decided (2026-11-15) that the IR gains a
    relation that holds an item within an object's x-extent, which the lowering
    adds in Rust, and that until then the expansion states nothing for such a
    column (decisions/routing.md, "A column written within a band's ends is held
    there by the IR's own relation, not by an approximation"); step 8 states it.

  With `orders` gone from what the harness leaves out, of its 20 variants the
  buck stage's on sky130A and the mirror bank's on both PDKs pass `finish`, DRC
  and LVS too, with what 2e and 2f draw left out, as the voltage divider's eight
  still do. Of those that the solve's work limit or budget stopped, the buck
  stage's on gf180mcuD lowers and fails at `finish`, on GF180MCU's I/O latch-up
  rules, its rows nearer than the widths that 2f states would stand them; the
  current DAC's lower past the fewest single cuts and reach the limit in the
  wire length's solve; the StrongARM's on sky130A still reaches it in the first;
  and the StrongARM's on gf180mcuD lowers, but its proof finds its trunks' and
  landings' m3, one net's, unjoined where the placed contacts stand them under
  m3's space apart, which no order can keep apart (stick_layouts_failures.py
  gives each with why).

- **2e. The symmetry statements.** The `Variant` carries each statement's images
  and its points that are their own images; `Facts::MatchGroup` holds whether a
  group asks for a common centroid or for equal second moments, which its
  decoder reads from the circuit's `MatchGroup.geometry`; the correspondences,
  their `about` and `free`, named by their statements' text, the gaps held equal
  and the pinned gaps' images; the refusals (but the first, which the image rule
  after 2e drops, below) of a set whose image's number differs, of a statement
  with no centre, and of a matched group whose centroids the derived gaps could
  move. Done when a fixture of each transform, of `within`, of each `about`, of
  a free centre, of a free end, of a set of several contacts that is its own
  image, whose contacts pair with each other and its middle one alone with
  itself, of two statements of one word over the same lines, and of each refusal
  pins its pairs; when the centroids' fixtures tell a group that asks for a
  common centroid, one that asks for equal second moments and one that asks for
  neither apart, the last not refused; and when the harness's list and
  comparison are updated. Built: the `Variant`'s `Symmetry::judged` (`Judged`:
  the images, each two once and a point that is its own image with itself, the
  lines' images, `free`, the centres' sets) and `Symmetry::text`, which
  symmetry.rs and resolve.rs fill; `Facts::MatchGroup`'s `common_centroid` and
  `equal_second_moments`; the expansion's symmetry.rs (the correspondences, the
  gaps held equal and their pinned images' check, the centroids' refusal) and
  gaps.rs (the gaps that the statements whose correspondences pair nodes keep
  images), `Expanded.statements`, and the fixtures `mirror_x`, `mirror_y`,
  `mirror_y_about`, `half_turn`, `half_turns` (two of one word over the same
  lines, the second with `about`), `within`, `free_centre`, `ends`,
  `own_image_set`, `passive_mirror` (a strap's vias on terminals),
  `unequal_sets`, `no_centre`, `about_untaken` (a written `about` that nothing
  takes), `pinned_images` (0 nm and 1 nm, which place alike),
  `pinned_images_differ`, `pinned_images_wider`, `centroids_common`,
  `centroids_moments`, `centroids_neither`, `centroids_held`, held by a
  `mirror_y` over drawn pairs, and `centroids_unpaired`, refused under one that
  pairs nothing; and the lowered test's mirror_x, mirror_y with its gaps held
  equal, half_turn, a written `about`, free ends, on both PDKs, and a strap's
  paired vias on terminals and pinned images that place alike, on gf180mcuD.
  With 2d's and 2f's statements and the cuts set aside, a scratch check expands
  each of the seven in its 20 variants with no refusal and no dangling or shared
  name: each of the 14 symmetry statements of the five diagrams that state any
  makes its correspondence in every variant where it exists, and the current
  DAC's and the mirror bank's each hold four sets of gaps equal. In the harness,
  on 2d, without `symmetry` left out (`stick_layouts.LEFT_OUT`) and with the
  `Alike`s stated on the layout: the StrongARM's two variants on sky130A pass,
  the voltage divider's eight and the buck stage's on sky130A still do, and the
  buck stage on gf180mcuD fails at `finish` as before; the current DAC lowers
  with its correspondence into the same work limit, and the StrongARM's two on
  gf180mcuD fail with 2d's unproven trunks. The three free ends clear. The
  four-track StrongARM's `mirror_x` couldn't pair its step columns, which only
  that variant has, so its diagram gives that variant a `mirror_x` of its own.
  The folded cascode's has the same lack, and fails on a contradiction for it,
  and the Miller OTA's and the mirror bank's statements make a set the image of
  one that the rows place elsewhere, as the format takes a set's image by its
  row or half and its net, whatever its pattern, which an MR after 2e decides.
  The harness stops a lowering at 600 s of CPU time
  (`stick_layouts.LOWERING_CPU`), as the folded cascode's, on 2c, didn't finish.
  stick_layouts_failures.py says each. After 2e, a contact's image is the one at
  its mirror place as the rows place it (stick_format.md, "Symmetry";
  decisions/routing.md, "A contact's image under a symmetry statement is the
  partner net's contact at its mirror place, ..."), where 2e took the leftmost
  of one set for the rightmost of the other and refused sets whose numbers
  differed: the fixtures `repeating_row` and `swapped_rows` show it, and
  `unequal_sets` pairs what stands at mirror places of two sets of other
  numbers, which 2e refused. The folded cascode's `mirror_x` and the Miller
  OTA's `core.mirror_x` pair their channels' steps, as their half turns do and
  the four-track StrongARM's does. In the harness, the mirror bank passes again
  on both PDKs, and the Miller OTA's and the folded cascode's contradictions
  clear: the Miller OTA's proof finds vss's m1 at a rail's end unjoined, and the
  folded cascode's columns can't all keep off its matched gates without its
  `allow_unrelated_conductors`, which 2f states.

- **2f. The statements and the cuts.** Each statement of stick_format.md's
  "Other statements" and "Stating a choice" but `require` and the gaps, as
  statements.proto's, and in the graph those that the IR holds: `shield`,
  `clear`, `spacing`, `least_spaces`, `same_metal`,
  `allow_unrelated_conductors`, `width`, `single_cuts`, `cuts = ` on a join,
  wire, rail or strap (statements of single cuts at vias and of two cuts along
  an axis), `cut_choices`, `abut` and `pins_at`; the statements that the rows
  draw by, which step 1's action gives beside its declarations; and the
  expansion's option to leave out what it doesn't draw deleted. Done when a
  fixture of each pins its statements, and the harness's list is empty: step 2
  is done, as [Acceptance](#acceptance) says.

  Built: statements.rs (`rows_statements`, the statements that the rows draw by,
  `least_spaces` of `"poly"` or `"diff"` and `single_cuts` of nets, which
  `stick_declarations --statements=` writes beside the declarations, a
  `ledare.Statements`, and each other statement as the layout's) and written.rs
  (the graph's spacings, widths and same metals, named and labelled by their
  text, with their provenance; the layout's statements; `Expanded.abut` and
  `Expanded.pins_at`, which the caller states as `Layout.abut` and
  `Layout.pins_at`; and the joins' `cuts`, a statement of single cuts at vias
  for each net and of two cuts for each axis, naming the vias that the graph
  holds of each join, its column's station or its contacts' and gate straps'
  vias, and nothing where a join makes none); `stick_expand --leave-out`,
  `expand_leaving_out` and `NotYet` deleted, and the harness's `LEFT_OUT` and
  its entries' `lowered_without`; the fixtures `spacing`, `width`,
  `least_spaces`, `clear`, `same_metal`, `shield`, `allow_unrelated`, `abut`,
  `pins_at` and `single_cuts` (with `cut_choices`), and `cuts` and `via_cuts`
  (2a's `not_yet`), the fixtures' block gaining a group that asks for no
  unrelated conductors, one that asks for the same metal and two ports' edges;
  and the lowered test's cases of each but `same_metal`, `allow_unrelated` and
  `pins_at`, whose intents and edges the test's block doesn't declare, on both
  PDKs. A statement's nets, layers and devices are as the diagram writes them.
  The single cuts' reason is a fixed text until step 3 gives the BUILD's.

  In the harness, of its 20 variants, 17 pass `finish`, DRC and LVS whole: the
  buck stage's on both PDKs, gf180mcuD's latch-up gone with its `width`s stated,
  the mirror bank's, the StrongARM's four, gf180mcuD's unproven trunks gone with
  its statements stated, the voltage divider's eight, and the Miller OTA's, its
  diagram corrected (below). Three stay in the list (stick_layouts_failures.py),
  diagnosed as decisions/routing.md asks ("A diagram that the lowering fails on,
  ..."): the current DAC's on both PDKs reach the work limit in the solve of the
  wire length, as pairs of tracks whose contact-ended wires pass each other are
  left open, which today's rule binds but `resolve`'s `bound` (`Bound::Tracks`),
  taking only wires with columns at both ends, and the expansion, which doesn't
  judge them on the placed rows, leave to the lowering, a gap whose fix is to
  come; and the folded cascode's, its `allow_unrelated_conductors` stated, no
  longer contradicts the matched groups, but its tracks leave 1,634 order
  choices open, most of them pairs whose wires don't pass each other, and the
  separation proof's minimizations spend the metric solve's budget: it lowers
  where the tracks keep the order of `rows`, a change to Stick's conventions
  that waits on the user's decision. The Miller OTA's failed too, its proof
  finding vss's m1 unjoined where `ground`'s metal, taken on beyond its end,
  meets `ground2`'s rail in the frame beside it. Its diagram was wrong
  (decisions/routing.md, "A diagram that the lowering fails on, ..."):
  `strap("vss", ground, ground2, layer = "m2")` ran on m2 at `ground`'s height
  past `vss_right`'s via onto `ground`, of its own net and on its layer, without
  joining it, so that no layout held it, and the completion, whose one relation
  left kept the strap left of that via, drew `ground2`'s landing left of
  `vss_right`. Its picture draws the strap from that column; the diagram's strap
  now lists it, `strap("vss", ground, vss_right, ground2, layer = "m2")`, which
  keeps the two rails that level the frames, and the Miller OTA passes `finish`,
  DRC and LVS.

  After 2f, the tracks' orders against the straps on their bands' lines: a strap
  between things side by side stands at the height of each band on whose line it
  stands, a rail that it lands on or a row whose terminals it takes, and
  orders.rs orders each track in `rows` against it as against the nearest band
  above or below it (stick_format.md, "What the order binds"; fixture
  order_straps). It took the current DAC's open order choices from 538 to 393 on
  gf180mcuD and from 387 to 331 on sky130A, and the mirror bank's from 286 to
  256 on gf180mcuD, every layout that lowers drawn the same. The strap's landing
  at its rail's end, which the format states too, is held there since step 8.

  Then the strict order of a frame's tracks, which closed step 2: every two
  tracks of a frame, a row's `above` and `below` among them, are bound on each
  layer where both have wires, whether or not their wires pass each other, and
  every track against the bands, a row's own against those beyond its row
  (stick_format.md, "What the order binds"; decisions/routing.md, "A diagram's
  orders narrow the lowering's choices and never keep a layout legal, ...").
  `resolve`'s `bound` gives every such pair (`Bound::Tracks`), and its check of
  `above` refuses one that stands a track below another of its frame where both
  have wires on one of its layers; the expansion states every such pair, and
  each track of a row's `above` or `below` against the nearest band beyond its
  row on each side and the straps on those bands' lines (fixtures
  order_unpassing, order_row_track and order_row_track_far). A track is a place
  in the order, not a height: nothing holds its wires at one height. The current
  DAC lowers at 4368.0 µm² on gf180mcuD and 2601.5 µm² on sky130A, and the
  folded cascode at 3714.3 µm², against its picture's 3739.7 µm²; the
  StrongARM's four variants grow by 1.0 to 3.4 %, and the others keep their
  areas. All 20 variants pass `finish`, DRC and LVS: the harness's list is
  empty.

Step 1b, 2b, 2d and 2e each change the front end as well as the expansion. 2a
comes after step 1, whose crate it adds to; 2a and 2b come in order, then 2c,
after step 1b. 2d comes before 2f, as a shield and a `clear` hold through the
written orders (stick_format.md, "Each statement's checks"); 2e may come before
or after either.

## Step 3 in detail

Step 3 is one MR: the BUILD's side, the actions, the tools that draw at
parameters that no target declares, the errors at the diagram's places, the
single cuts' reasons, `stick_edit` of a block, and their docs, without a port.

### The BUILD's side

```starlark
ledare_block(
    name = "mirror_bank",
    ...
    layout = "mirror_bank.stk",
)
```

`layout` names the diagram in the block's package; `layout_py` and
`layout_py_srcs` name a layout of Python's, and a block names one or the other:
its `name` fails at analysis where it names both, or a diagram and `children`,
saying why and what to do ([Decided](#decided), 7). LedareBlockInfo's `layout`
is then the diagram's short path, so every rule that asks whether a block has a
layout treats it as one that has, and its `diagram` holds the file, the
descriptor set of the protos of the block's code (`name_parameters_descriptors`,
which an aspect gathers through the code's `py_proto_library`s), the block's
PDKs, its label and Stick's programs. A `ledare_variant` draws with its block's
diagram at its own parameters, in its own actions; there is no list of a block's
variants.

### The actions

`block_layout` (ledare/layout/layout.bzl) makes four actions of a diagram's
block on a process, each a step of `stick_layout`
(ledare/layout/stick/stick_layout.py), whose functions are diagram.py's:

| Step | Reads | Writes |
| -- | -- | -- |
| `declarations`: `stick_declarations` | the diagram, the descriptors, the variant's built files | the rows' declarations and the statements that they draw by |
| `rows`: the rows' placement | the declarations and statements, the parameters, the circuit | the rows placed, as `stick_expand` reads them |
| `expand`: `stick_expand` | the diagram, the descriptors, the variant's built files, the rows | the `Expanded`, in binary and as text |
| `draw`: placement again, lowering, `finish` | all of these | the drawn GDS, the cells, the Drawing, LVS's netlist and the circuit |

The variant's built files are its parameters in binary, its circuit from its
schematic and its nets' images (`name_<pdk>_parameters_binary`,
`name_<pdk>_schematic_circuit`) and the PDK's descriptor; the parameters
message's full name is the head of its built parameters. The fill action fills
the drawn GDS, as a Python layout's. `name_<pdk>_stick` shows the first three
steps' outputs. The granularity is the programs' and the caching's: each of
Stick's programs is a step, the rows' placement a step between them, which the
diagram doesn't feed, so an edit that declares the same rows places none again;
the lowering shares the drawing's action, as it needs the layout's snapshot and
places the rows again between its requests (decisions/routing.md, "A block's
stick diagram is drawn by a chain of build actions, ...").

### Tools at parameters that no target declares

A tool gets a block's layout as a reference that the build writes
(`_drawer_reference`, ledare/ledare.bzl): a layout generator's
"module:attribute", or `stick:` and the diagram's fields, its files by their
paths in the tool's runfiles or inputs. ledare/layout/references.py gives either
as what draws (`child_cells.Drawer`), a diagram's as `DiagramLayout`, which
writes the variant's files from the schematic and the parameters and runs the
four steps in the process, Stick's programs as processes. The sweep
(`--layout`), a standalone golden test, the profiler and the layouts of a
parent's children (`--child-layout`) take it, so a sweep of a diagram block, and
a diagram child of a Python parent, draw as a Python block does.

### Errors at the diagram's places

The front end's diagnostics and the expansion's refusals as the programs render
them, raised as a `DiagramError` with its stage (`declarations`, `placement`,
`expansion`), and a conflict of the lowering's, located: each name in its rows
that the provenance holds followed by its place, and after the conflict each
place's line, what it is in the diagram's words, and carets under it
(decisions/routing.md, "What fails in a diagram is reported at the diagram's
places, ..."). The action that fails prints it with the block, its process and
the step. The lowering's other failures that name the graph's things are located
alike since step 6's 6c.

### Single cuts

A block on a diagram states its single cuts there, and its layout's actions
refuse parameters that state any (`single_cuts`). The expansion states each with
a fixed reason that says where the reason is, and the sign-off table of a block
that draws from a diagram, or places one at any depth (`--diagram`), gives each
stated item's reason from its `guideline_declines`' `redundant_cuts` entry,
which the sign-off test already requires with the item's exact count. So the
reason is written once, and reaches the table, never an action.

### `stick_edit` of a block

`name_stick_edit` runs `stick_edit` with the block's schema and its built files
on each of its PDKs, which reads the diagram with the schema and makes the edit
with `stick_frontend::edit`; given a file alone, `stick_edit` makes the checks
of the text alone, as before. A variant's own build checks it.

### The tests

- **Ledare's own block drawn from a diagram,**
  `//ledare/tests/stick_block_test:drawn`, one transistor below its tap, on
  gf180mcuD, its width a parameter: its actions draw it, and its checks pass,
  DRC, LVS, sign-off, matching, symmetry, golden and spec among them, its
  sign-off giving its single cuts' reasons from its BUILD; `drawn_variant`, a
  wider one, its contacts two; `placing`, a Python parent that places it as the
  cells that its actions drew, with a golden test that draws it in the test's
  process, the child from its diagram (`--child-layout`), held to the parent's
  own golden, as `drawn_drawn_golden` holds the block's; `drawn_sweep_test`, a
  sweep at two widths that no target declares, through DRC, LVS and the spec
  after layout; `drawn_stick_edit_test`; the block's LedareBlockInfo; and
  `fails_to_build_test`s of a layout both a diagram and Python, and of a
  diagram's block with children.
- **`//ledare/layout/stick:diagram_test`:** a front end's diagnostic, an
  expansion's refusal and a lowering's conflict, each of a fixture of its own
  (`fixtures/`) on the block's schematic, with its exact message; parameters
  that state single cuts refused; a schematic that places blocks refused; the
  references; the parameters decoded by their protos' descriptors.
- **`//ledare/layout/stick/frontend:stick_edit_test`,** of `stick_edit` with a
  block's schema and variants: a merge that the text alone passes, refused where
  the variants stand its wires passing each other.
- **`//framework_tests:stick_chain_test`:** for the seven example diagrams' 20
  variants, the actions' first three steps, run as the actions run them with no
  block code, write the declarations and rows' statements that the harness's
  genrules write, and the expansions that `golden/stick_expansions/` holds, byte
  for byte. So the harness's lowered layouts, which pass `finish`, DRC and LVS,
  stand for the actions' on the real diagrams without a port.
- `table_test`, of the reasons from the BUILD.
- **`//framework_tests:stick_pictures_test`,** until the last picture's port
  removed it, the first piece of step 7 (step 7, "Begun"): for the seven
  diagrams' variants that a picture drew, what each diagram said, held to what
  its block's picture said, but for the differences that it pinned with their
  reasons, by variant, and its golden file line for line: the statements, the
  abutting edges and the pins' places, and the routing's connectivity, each via
  and export placed by the rows' terminals nearest it, of each layout's first
  request of the lowering, before any solve; the orders left out
  ([Decided](#decided), 2). So a picture that moved before its port failed it
  until its diagram moved too, and a port started from a diagram that stated
  what its picture stated ([A port, steps 4 and 5](#a-port-steps-4-and-5)).

The harness keeps its own draw: its stages' times and outcomes, its limit on a
lowering's CPU and the search's modes (`free`, `limits`), which no build gives,
are its own; `stick_chain_test` holds the two ways of reading a variant to one
result instead.

### What step 4 does with it

The mirror bank's BUILD names its diagram, `layout = "mirror_bank.stk"`, moved
from `framework_tests/stick/`, and drops `layout_py`, `layout_py_srcs` and its
layout module; its parameters' single cuts, if any, move into the diagram, and
their reasons into its BUILD's `guideline_declines`; its golden, sign-off tables
and post-layout results are compared before and after, as
[Acceptance](#acceptance) says; and `framework_tests`' counterparts of its
picture's tests are written for a block on Stick, the harness then drawing it
from the block's own diagram.

## Step 6 in detail

Written on 2026-11-22 from a read of the code at 5968a7e91, and from probes run
there, none of them kept: the preamplifier's diagram drawn by
`stick_draw_report`, and by the build's four steps in a probe's process, as
`DiagramLayout` runs diagram.py's functions, as it is, with its rows pinned too
near, and at limits low enough to stop its decide pass. Revised the same day
after commit 0311c4aac, the user's decision that step 6 reports and writes no
pins ([Decided](#decided), 9), and Hierarchical Stick's answer to what step 6
asks of its code. Step 6's remainder was three MRs, 6c to 6e, all built. Each is
a client of what the lowering reports (proposals/done/lowering.md, step 6) and
changes no lowering.

### What a designer sees today

| A draw that | The build's error (the draw step's) | The draw report (`Outcome.message`) |
| -- | -- | -- |
| fails in the front end, the rows' placement or the expansion | at the diagram's places (step 3) | the same words |
| meets a conflict | each name of the diagram's with its place, and each place's line after (`located`) | the lowering's words: the graph's names, no place |
| is unproven, unanchored or decided by the box, or meets a work limit | the lowering's words | the same |
| is refused, or meets a fault | the lowering's text | the same |
| draws | nothing of its choices, which only the drawing's process holds (`Layout.lowered_choices`) | where each track and column stands, the levels and the work; nothing of its choices |

The build's error leads with the block, its process and the step: "The layout of
preamp on gf180mcuD can't be drawn from its stick diagram, preamp.stk (step
draw): nothing that reads the layout can be built until it can." In Rust, the
lowering's program writes a failure's records and none of their words
(decisions/routing.md, "A lowering's failure holds as records ..."), the search
reads a draw report's kind, its limit met and its area (search/outcome.rs), not
its message, and `stick_check` checks the text in each variant and lowers
nothing. So every word that a designer reads of a lowering is Python's,
failures.py's and diagram.py's.

### Four examples

**Rows pinned too near.** The preamplifier with an `exact_gap` of 0 between each
two neighbouring bands, as preamp_stick_test pins them, lines 126 to 130 of its
copy. The draw report gives the lowering's words, cut here:

```text
ConstraintError: contradictory geometry constraints: these 5 can't all hold, as they add up to 0 >= 1.235 um:
  order completed: native.vss.rail below t_bias.ibias/tail.ibias.sd.2.via: native.vss.rail below t_bias.ibias/tail.ibias.sd.2.via on m1, native.vss.rail 0.5 um tall, keeping the room of t_bias.ibias/tail.ibias.sd.2.via's end pad on m2, which no_end_pads('ibias', layers='m2', at='t_bias.ibias/tail.ibias.sd.2.via', why=...) would release: t_bias.ibias/tail.ibias.sd.2.via.y >= 1.065 um
  t_bias.ibias/tail.ibias.sd.1-tail.ibias.sd.2: right alignment: t_bias.ibias/tail.ibias.sd.1.via.y = t_bias.ibias/tail.ibias.sd.2.via.y
  order completed: t_bias.ibias/tail.ibias.sd.1-tail.ibias.sd.2 below t_tail.tail/tail.tail.sd.3.via: ...
  above(tail, t_tail): row.tail above t_tail.tail/tail.tail.sd.3-tail.tail.sd.4: $row.tail >= t_tail.tail/tail.tail.sd.3.via.y + 2.145 um
  tail above vss as placed, pinned: $row.tail <= 2.75 um
More room between the rows would let them all hold, at the least load to quad1 1075 nm (placed 190), quad1 to quad2 1105 nm (placed 190), quad2 to tail 995 nm (placed 255) and tail to vss 1075 nm (placed 100): Layout.place_rows's gaps=[100, 1075, 1105, 995, 1075] nm, top to bottom.
```

The build says the same with each name of the diagram's followed by its place,
`t_bias.ibias/tail.ibias.sd.2.via (preamp.stk:82:48)`, and after it, among five
places:

```text
Where the diagram writes them:
preamp.stk:82:48: t_bias.ibias/tail.ibias.sd.2.via: the via of the wire of "ibias" on `t_bias` over one of `tail`'s contacts of "ibias"
                t_bias := track(wire("ibias", [contacts(tail, "ibias"), ibias])),
                                               ^^^^^^^^^^^^^^^^^^^^^^^
preamp.stk:80:17: row.tail: the bound of `tail`, as the rows place it
                tail := row("M5 M0 | M0 M5", sd = "down"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Three things fall short. The ground tap's rail, `native.vss.rail`, stays bare,
as the provenance places a rows' object only where one of the expansion's own
orders or withins names it, and the completion named this one. The place is put
inside the statement that the reason quotes,
`at='t_bias.ibias/tail.ibias.sd.2.via (preamp.stk:82:48)'`. And the room is said
as `Layout.place_rows`'s gaps, where the diagram states five `exact_gap`s, each
at its line, which the designer raises or removes. 6c places the rail and leaves
the quoted statement as it is; 6d says the room by the diagram's statements, in
a form that its MR settles:

```text
More room between the rows would let them all hold, at the least these, which the diagram pins nearer: raise each, or remove it to let the lowering derive the gap:
preamp.stk:127:9: exact_gap(load, quad1, 0): 1075 nm at the least (placed 190)
        exact_gap(load, quad1, 0),
        ^^^^^^^^^^^^^^^^^^^^^^^^^
...
```

**Contacts too near on one track.** The expansion's fixture
`shared_too_near.stk`, whose tail's one drain stands next to the pair's middle
source on one track, too near for a via each, which `lowered_test` refuses on
both PDKs, in the build and in the draw report alike in the graph's names alone:

```text
t_tail.tail/pair.tail.sd.5.via (via1, tail) and t_tail.tail/tail.tail.sd.1.via (via1, tail) lack a proven separation …
```

The provenance places both, at 12:46 and 12:70 (`fixtures_golden.txt`), so 6c
gives them as a conflict's are:

```text
t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) (via1, tail) and t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) (via1, tail) lack a proven separation …
Where the diagram writes them:
shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.via: the via of the wire of "tail" on `t_tail` over one of `pair`'s contacts of "tail"
                t_tail := track(wire("tail", contacts(pair, "tail"), contacts(tail, "tail"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.via: the via of the wire of "tail" on `t_tail` over one of `tail`'s contacts of "tail"
                t_tail := track(wire("tail", contacts(pair, "tail"), contacts(tail, "tail"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
```

**A work limit.** The preamplifier at `--limits=0.05,1000,0.5`. Its report says
how many choices the pass left open, by the IR's kinds, and nothing of which:

```text
WorkLimit: the decide pass's metric solve of the cell's extent reached its work limit, 0.05 of CP-SAT's deterministic units (its 1 solve spent 0.1324 of them): it proves nothing of the layouts that the routing states; the pass left open 21 order choices (11 between a via and a segment and 10 between two vias), 2 choices of vias' cuts, 5 gaps between rows and 1 latch-up step choice: state an order between two items, a via's cuts or a gap in nm
```

Its record (`OpenChoices`) holds each of the 21 pairs by its two items, the
graph's names, and the 2 rooms by their choices' names alone, `vdd_left@vdd` and
`vss_left@vss`, each its group's first via's, without the vias that choose with
them, `vdd_right@vdd` and `vss_right@vss`. The provenance placed every item and
both names in the probe. 6c lists the pairs after the words, by the diagram's
tracks and columns that hold their items, the most pairs first, each item at its
place, as these three of the probe's, in a form that its MR settles:

```text
preamp.stk:37:76 the via where `inp` joins the wire of "inp" on `i3`, and preamp.stk:38:62 a piece of the wire of "inn" on `i2`
preamp.stk:40:41 the via where `inn` joins the wire of "inn" on `i0`, and preamp.stk:24:17 a piece of `outp_step`
preamp.stk:81:47 the via of the wire of "tail" on `t_tail` over one of `tail`'s contacts of "tail", and preamp.stk:83:59 the via where `vss_left` lands on `vss`
```

**A draw that passes.** The preamplifier as it is: its lowering takes 2 rooms,
163 open orders, no side and 5 gaps, each by the graph's names, which the
drawing's process alone holds. The provenance places today every name among them
but ten of the orders' items, the ground tap's rail, `native.vss.rail`, and nine
contacts' supports, which the completion's orders name and none of the
expansion's own; 6c places those too. So it places the room `vdd_left@vdd`, two
cuts along x among every way, its vias where `vdd_left` and `vdd_right` land on
`vdd`, 45:59 and 45:69; the order
`order('i2.inp/inp_left-inp_step', 'inn@i3', 'below', layers=('m2',))`, a piece
of the wire of "inp" on `i2` (38:29) below the via where `inn` joins the wire of
"inn" on `i3` (37:41); and the gap of 1260 nm between `load` and `quad1`, open
(`auto`), the bands' own labels, defined at 46:17 and 56:17. 6e writes them so.

### How a name maps back to the diagram

| A name in a failure or a choice | Through | To |
| -- | -- | -- |
| A node or a segment: a via, a pin, a junction, an edge's boundary, a piece of a wire or of a column | the provenance (`Expanded.provenance`) | the entry that made it, a wire's or a column's definition or a join's call, and what it is in the diagram's words |
| A rows' contact | the provenance | the first join that takes it |
| An order of the graph's | its label, a `left_of` or `above` statement's text or the written order's (`above(tail, t_tail)`), and its provenance | a stated one's place; the written order's by its two things' |
| A correspondence, a spacing, a width, a same metal, a within | the provenance | its statement's place |
| A rows' object: a band's bound (`row.tail`), a tap's rail (`native.vss.rail`), a contact's support, a row's metal | the provenance, today only where an order or a within of the expansion's names it | its band's definition, which 6c gives every one, by the object's row and role (`Object.row`, `Object.role`) |
| A room's choice | in a drawing's report, its vias (`RoomTaken.vias`); in a work limit's record, its name alone, its group's first via's (`OpenChoices.rooms`) | its vias' joins, where `cuts` would state it; a work limit's, its first via's join alone |
| A row, in a gap, a room or a variable (`$row.tail`) | the rows' names, which are the bands' labels | the band's definition; and a gap that a statement pins, that `exact_gap` or `least_gap`, whose place 6d gives the declarations (`StatedGap.source`) |
| A frame, in a gap, a room or a variable (`$frame.first`) | the expansion's index (`Expanded.frames`), which 6c gives each frame's declared name and its definition's range beside its label | the frame's definition; a gap statement only where the frame has a label: one without is declared by its top labelled band's label, which names the band in a statement, not the frame |
| A point's coordinate (`p.x`) | its node | as a node |
| A name in a statement that a reason quotes (`no_end_pads(..., at='...')`) | none | its words as written, the reason being the lowering's text (decisions/routing.md, "A lowering's failure holds as records ...", "What stays text"); the name is placed in the list after |

Each name is looked up whole, never split by its spelling (decisions/routing.md,
"A report of a lowering in the diagram's names reads the expansion's index,
..."). A subcell's own drawing names its derived source's lines, as its steps do
(decisions/routing.md, "A step of a diagram's build names the diagram's file
only at its own lines: ..."), and a script's places show their callers, as
`located` shows a conflict's.

### The MRs

**6c. The lowering's failures at the diagram's places.** `located` (diagram.py)
takes each failure of the lowering's whose records name the graph's things, not
the conflict alone: an unproven separation, each lack's two items and a
ruled-out pair's rows; a work limit's or a budget's open choices, every pair
listed after its words by the diagram's tracks and columns that hold its items,
as the expansion's index gives them (`Expanded.frames`), the most pairs first,
and each room by its name, its group's first via, which is all that the record
holds of it (`OpenChoices.rooms`): the message says that the via stands for
those that choose with it, as listing them would change the lowering's record,
which step 6 doesn't; and unanchored coordinates and values that the box
decides, by their points' nodes. Each such name is followed by its place, and
each place's line is shown after, as a conflict's are. A name inside a statement
that a reason quotes keeps its words. A subcell's failure, in its own chain,
cites its def's derived source, under `layout` or the def's name, as its steps'
errors do (decisions/routing.md, "A step of a diagram's build names the
diagram's file only at its own lines: ..."). The harness's draw locates as the
build's does, so the draw report's message is the build's, and the report holds
the places as records, each name with its text range, line, column and what it
is (`Outcome.places`), for a reader that points at the text, the routing view
(proposals/done/routing_view.md) among them. Of the expansion: each object of
the placed rows that the lowering may name, every band's bound, tap's rail,
contact's support and row's metal, has its provenance, its band's definition,
whatever names it, each found by its row and its role (`Object.row`,
`Object.role`), never by its name's spelling; and each frame of its index has
its declared name, its label or its top labelled band's, and its definition's
range (`FrameIndex`), so that a frame in a gap or a variable (`$frame.first`) is
placed, and a frame's own label is told from its band's. decisions/routing.md's
"What fails in a diagram is reported at the diagram's places, ..." says so, and
loses "until the reports in the diagram's names". Done when:

- diagram_test's conflict names the tap's rail at its place
  (`native.ground.rail (conflict.stk:12:17)`), and the preamplifier's rows
  pinned too near name every thing of the diagram's at its place, its ground
  tap's rail among them;
- lowered_test's `shared_too_near`, through `located`, gives its two vias at
  12:46 and 12:70;
- diagram_test locates an `Unanchored` and a `BoxDependent`, each made of the
  conflict fixture's nodes, every name placed, as no diagram's draw is known to
  give either (orders_test makes an `Unproven` so);
- a diagram's work limit, in a test of the draw report's at limits that stop the
  decide pass, lists its every pair placed, and its rooms by their names, each
  said to stand for its group;
- a draw report's conflict holds the build's words and its places;
- `cut_diagnostics_test` (ledare/tests/subcell_test), the regression of a
  subcell's places, passes, with a def's lowering failure among its cases, cited
  at the def's derived source;
- in a block with `def`s, a note's edit elsewhere in the file leaves each def's
  `Expanded` the same bytes, its frames' declared names and ranges
  (`FrameIndex`) among them, as a def's expansion takes its derived source's
  lines, and its drawing cached, as Hierarchical Stick's Q4 measured of a def's
  isolation: of subcell_test's `cut`, with its defs `held` and `ringed`. A block
  without `def`s changes nothing here, its provenance following the file's lines
  already.

6c started once Hierarchical Stick's Q5 merged, which draws `DiagramLayout`
level by level, as both edit `DiagramLayout` in diagram.py. Its provenance
rewrites the expansion's golden (`fixtures_golden.txt`), as commit 17ede70d4,
commit 1cf5a9dc9 and [stick_column_places.md](stick_column_places.md)'s step 7
do, so it rebases onto them just before its merge train.

**Built: 6c.** As specified, with these readings of it:

- `located` (diagram.py) takes every failure of `LOCATED`, the lowering's
  conflict, unproven separation, unanchored coordinates, values that the box
  decides and work limit or budget; each failure class takes a client's `locate`
  and notes, as `ConstraintError` did (`Unproven.located`, `Unanchored.located`,
  `BoxDependent.located`, `WorkLimit.noted`), of the same class with the same
  records and limits, which `messages.failure_of` refuses as the client's;
  `placed` gives its places as records.
- An unproven separation lists every lack after its words where it lacks more
  than one, `lacks` holding them all; a work limit lists its pairs grouped by
  the tracks and columns that hold their items, a node by the first track whose
  wire's run stops at it, else its column, a segment by what holds both its
  ends, and what neither holds, a rows' object or a strap's piece, as "what no
  track or column holds". The pads' sides and the other counted choices, which
  the record holds by count alone, aren't listed.
- The lowering's own variables are placed by what the expansion records:
  `$row.<row>` by `Origin.row`, which every rows' object's provenance carries,
  `$frame.<name>` by `FrameIndex.name`, `$centre.<name>` by its correspondence.
- A name that a quote opens in a reason, a statement's argument
  (`no_end_pads(..., at='v')`), keeps its words (metric.py's `_located`), where
  a name before a possessive's `'s` is placed.
- The room's description of a conflict whatever the gaps names its rows' things
  with their places, and the list after holds the conflict's, not the room's:
  `located` doesn't solve the room, which a test that reads only the conflict
  would pay for; 6d says the room.
- `FrameIndex.name` is "" for the layout's one frame, as the declarations name
  it none.
- The draw report's conflict test is the preamplifier's rows pinned too near, in
  `stick_draw_report_voltage_divider_test`, as no copy of the voltage divider
  that its front end accepts gives a conflict; its work limit is the voltage
  divider's at `--limits=0.001,1000,0.05`, its decide pass's. The draw report
  runs the front end as the build's declarations step does, given the subcells'
  directories, and draws from the derived source, so that a copy under a note or
  of noncanonical text says the build's words at `layout`'s lines; the test
  holds both to them.
- A subcell's rows refusal names the subcell by its def, in `place_rows` and in
  a tool's process (`DiagramError.subcell`), and a stated gap that the rows'
  placement refuses stands after the derived source's line of the row above it,
  the declarations holding no gap's place until 6d's `StatedGap.source`.

**6d. The room in the diagram's statements.** Where a conflict ends with the
room between rows or frames that it needs, a diagram's error says the room by
the diagram's gap statements, in place of `Layout.place_rows`' and
`place_frames`' gaps: each gap that must widen by its two bands' labels, or its
two frames', which a pinned gap between frames has, as its statement names them,
the `exact_gap` that pins it at its place, the least that would hold and where
it stands placed, to raise it or remove it, and a `least_gap` alike; that no
gaps would do stays as said, its rows placed by 6c. The rows' names are the
bands' labels and 6c's index gives the frames', so the room's records (`Room`,
`RowGap`, `FrameGap`) are read as they are, with each stated gap's place, which
`stick_declarations` gives the declarations (`StatedGap.source`) from the same
place as its row's: in a block with `def`s, a def's declarations carry its
derived source's lines, not the file's, as the rows' placement hashes the
declarations' bytes, so that a note's or a docstring's edit reruns no def's rows
(decisions/routing.md, "A step of a diagram's build names the diagram's file
only at its own lines: ...", S1's rule). Done when:

- preamp_stick_test's rows pinned too near name the four `exact_gap`s that must
  widen, each at its line, with 1075, 1105, 995 and 1075 nm, and the fifth,
  which the room keeps, nowhere;
- diagram_test's conflict, whose room widens the gap that it pins, names
  `exact_gap(ground, m1, 0)` at its line;
- the stick cases' frames_top, its second pinned gap at 1000 nm, as
  [lowering.md](../../lowering.md)'s example of frames pins it, too narrow for
  out's column, names `exact_gap(second, compensation, …)` at its line, with the
  least that the room finds;
- a note's edit above a def leaves that def's declarations the same bytes, its
  gaps' places among them.

**Built: 6d.** As specified, with these readings of it:

- `stick_declarations` writes each stated gap's place (`StatedGap.source`) as it
  writes a row's, the file and line of its `exact_gap` or `least_gap`, of a
  def's derived source in its declarations; `located` reads the declarations
  that `draw` is given (`declared`), from the build's drawing step, a tool's
  process, the harness and the cases, and gives the room's words to the conflict
  (`ConstraintError.located`'s `room_words`), the lowering's records unchanged.
- The words: "More room between the rows would let them all hold, at the least
  these, which the diagram pins nearer: raise each, or remove it to let the
  lowering derive the gap:", then each gap that must widen that an `exact_gap`
  pins, at its line, the call quoted whole on one line where the formatter wraps
  it, with carets, with its least and where it stands placed; then, in one
  sentence, "The lowering widens the others itself, at the least: ...", by their
  rows' or frames' names, a `least_gap`'s with its statement's place and those
  that no statement states. A `least_gap` is not "alike": the lowering widens
  past its at least already, so it binds nothing that the room asks, and naming
  it to raise would cure nothing. A room that widens no pinned stated gap, as of
  declarations that a test edits, keeps `Room.describe`'s words.
- frames_top's acceptance holds on sky130A: there the rules stand the second gap
  at 1375 nm, under the 1515 that the room finds; on gf180mcuD they stand it at
  1630 nm, past a pinned 1000, and the cell draws.
- The rows' placement refuses a stated gap at its statement (Hierarchical
  Stick's condition): before it places the rows, in rows/messages.rs's
  `declared`, a gap below 0 or of no number, or at least a length below 0, in
  the placement's words, a gap between frames among them; a gap that no
  statement states, as before, at the row above it. Python's placement, which
  decodes a gap at least a length below 0 before the crate sees it
  (rows/from_message.py), names it at its statement alike. A tool's process
  carries the sources as it carries the meets, so its request is the build's
  step's, byte for byte.
- The byte test's def with a successful stated gap is cut's `ringed`, which
  states `least_gap(ring_top, m, 0)`, as its rows place unstated; its drawing
  and goldens stay the same. The refusal at the statement is tested of cut's
  `ringed` at level 1 and cut_nested's at level 2, through the build's chain and
  `drawn_with_subcells`.
- The procedural host writes no gap's place, and procedural_comparisons_test
  compares the two formats' declarations without them, as without the rows'.

**6e. The choices by the diagram's places.** Each drawing writes beside its
drawn cell what the lowering chose of the diagram, in the diagram's names, as
text (`ledare.stick.DiagramChoices`, in `ledare/layout/stick/`, diagram.py's
package, which writes it): the lowering's `Choices` as it reports them
(lowering.proto), its rooms, orders, sides, gaps and frames' gaps, each value as
reported, and each name in them with its place, as 6c's places hold them. A
target shows them, `name_<pdk>_choices`, which builds the drawing, as each
step's outputs are build outputs that a target shows (decisions/routing.md, "A
block's stick diagram is drawn by a chain of build actions, ..."); so every
declared variant of every diagram block, in framework_tests' tables or not, has
them, cached with its drawing, to which they add no solve. Each room says the
`cuts` that would state it at its vias' joins, and each gap between bands the
`exact_gap` of their labels at its nm, which stick_format.md, "Stating a
choice", defines as the layout's `two_cuts` or `single_cuts` at those vias and
its pinned gap. A gap between frames says its `exact_gap` where both frames have
labels. A frame without one is declared by its top labelled band's label, which
a statement takes for the band: the expansion's fixture frames_unordered
declares its frames `pair` and `roof`, and `resolve` refuses
`exact_gap(pair, roof, 10000)`, as those labels name bands of two frames. So
such a frame is named by its definition's place, and the statement is given with
`<label>` in its stead, to be written once the designer labels the frame there
(`<label> := frame(...)`), as the report can't know which labels the designer
will take. An order gives its two items' places, its relation and its layers,
and a side its via's place and its item's, or the existing geometry that it
names, each without a statement ([Decided](#decided), 9).

A block with `def`s is lowered once for each def, in level 1's chain, and once
for the block, and each lowering writes its own: each def's drawing writes its
choices into its level's directory beside its cells, an output that level 1's
`map_directory` template declares under a name of its own for each def, as an
output declared twice crashes Bazel's server (decisions/routing.md, "A diagram's
subcells are drawn by chains of their own, ..."); the block's drawing writes
`name_<pdk>_choices.txtpb`, of its own lowering alone; and the target gathers
the block's file and each def's, so that the block's drawing, a solve's action,
reads none of the defs' choices and its inputs stay as they are. A def's names
are placed at its derived source's lines, under `layout` or the def's name, as
its steps name them. In a tool's process, `DiagramLayout` draws level by level
since Hierarchical Stick's Q5, so the choices that it gives, each def's and the
block's, come through that path (`Drawn.choices`). The draw report draws a leaf
alone, as it refuses a diagram that calls subcells, so it holds its own draw's,
which the harness's draw gives by the build's function (`DrawReport.choices`); a
draw report of a block with subcells, each def's choices among it, is a
follow-up. Done when:

- Ledare's block drawn from a diagram (`//ledare/tests/stick_block_test:drawn`)
  builds its choices, every name in them placed; its rooms' `cuts` and its gaps'
  `exact_gap` written into a copy of its diagram draw the same cell, whose
  choices then say each stated (`RoomTaken.stated`, a gap's `stated` exact);
- the stick cases' frames_top, whose frames have labels, gives its two frames'
  gaps with `exact_gap(first, second, …)` and
  `exact_gap(second, compensation, …)`, which written back draw the same cell,
  its frames' gaps then stated; and frames_level, whose frames have none, gives
  each frame by its definition's place and no statement by a band's label, and,
  once its frames are labelled there, the statements given draw the same cell;
- the cases whose lowerings take sides, dummy_switches' stepped on sky130A and
  widths' square on gf180mcuD (requests_test), give each side with its via
  placed and its item placed or named as existing geometry;
- in each of these, every value of the choices equals the lowering's `Choices`,
  field for field;
- a block with `def`s in ledare/tests/subcell_test builds each def's choices and
  the block's, each at its derived source's lines, the target gathering them,
  and no output declared twice;
- the voltage divider's draw report holds the choices that its build writes, in
  `stick_draw_report_voltage_divider_test`.

**Built: 6e.** As specified, with these readings of it:

- Each record is the lowering's own, as it is (`Room.taken`, ...;
  lowering.proto's `RoomTaken`, ...), beside its places, so that "field for
  field" compares the records themselves. A room gives its choice at its first
  via's join, which stands for the group, its `cuts`, and each via at its join
  with the `cuts` written on it, on one line, as the write-back writes it in the
  join's place: `gate(m1, "g", cuts = "two_y")`, and a column's label in a
  wire's list as `via(g_col, cuts = "two_x")`; "" where the join is none of
  those, or writes a `cuts` of its own already. A gap's `exact_gap` is "" where
  a band has no label, which the report tells by its definition, which starts
  with the label. A band is placed at its definition, which every object of its
  row is traced to (6c).
- The files: the block's drawing writes `name_<pdk>_choices.txtpb`; each level's
  template a directory of its own beside its `work`, `cells` and `drawings`,
  `name_<pdk>_stick_level_<k>_choices`, each def's drawing writing
  `<def>/choices.txtpb` there, as level 1's `cells` is the block's drawing's
  input. `name_<pdk>_choices` is a filegroup of the layout's `choices` output
  group, of the package's visibility rather than the layout's private one, as
  framework_tests reads the voltage divider's. A drawing whose lowering leaves
  nothing open writes its file empty: cut's `held`, and its own layout.
- In a tool's process `drawn_with_subcells` gives each drawing's
  (`Drawn.choices`): each subcell's, the deepest level first, each level's by
  its defs' names, then the block's. The draw report draws no subcell, as it
  refuses a diagram that calls one, so its `choices` holds its draw's own, which
  the harness's draw gives by the build's function (`diagram.chosen`).
- A procedural layout's drawing writes none: its places are its host's
  provenance, with their callers, and `--choices` is refused with `--script`.
- The tests: drawn_choices_test of the stick test block, on both PDKs; the
  cases' diagram_choices_test, frames_top's `top gaps=auto` on gf180mcuD, its
  two statements `when = pinned` and the formula that only they read replaced by
  those given, and frames_level's labelled `f1` to `f3` at their definitions;
  cut_choices_test and cut_nested_choices_test, levels 1 and 2, each against the
  block drawn in the test's process; and the voltage divider's draw report.

6c comes first; 6d and 6e build on its places and may go in either order.

### What stays out

- **`Layout.finish`'s failures.** They name nets and the layout's statements in
  the layout's words (`clear("pair")`), of the drawn cell after the lowering. On
  a diagram's block a stated technique that the drawn cell breaks is the
  lowering's fault, as the lowering holds each statement, and a short or an open
  after it the lowering's or a cell's. A statement's place in `Expanded`, which
  `finish`'s refusal could then name, waits for a block whose failure needs it.
- **`stick_check`.** It lowers nothing; its diagnostics and the points that it
  lists are at their places already.
- **The lowering's words.** A row's reason, a refusal, a fault and an invalid
  value stay its text (decisions/routing.md, "A lowering's failure holds as
  records ..."), and the advice in them that names the layout's statements,
  `no_end_pads(...)`, `least_spaces(...)`, keeps those names, which
  stick_format.md's statements of the same names follow; the room, a record, 6d
  says in the diagram's. Nor does a work limit's record list a room's vias.
- **The search.** It reads nothing new: its candidates are the text's edits,
  which a freed draw's write-back gives, not a strict draw's choices.
- **A writer of pins, and statements of orders and sides,** until a block needs
  them ([Decided](#decided), 9).

### Agreed with Hierarchical Stick

That thread owns the front end, the expansion, the rows' crate and the build
(step 7's [With Hierarchical Stick](#with-hierarchical-stick)). On 2026-11-22 it
agreed to the changes in its code that step 6 asks, with the constraints that
the MRs above hold; step 6's MRs build them, and the thread reviews what they
change of its code:

- 6c: the expansion's provenance of every object of the placed rows, by their
  rows and roles, and of each frame in its index, its declared name and its
  definition's range (`FrameIndex`), which commit 0311c4aac asked for, an
  unlabelled frame named by its place with a `<label>` left to write, a def's
  `Expanded` the same bytes after a note's edit elsewhere; a subcell's failure
  at its def's derived source; once its Q5 has merged; and rebased just before
  its merge train, its golden's rewrite meeting commit 17ede70d4's, commit
  1cf5a9dc9's and stick_column_places.md's step 7's;
- 6d: `StatedGap.source` in the rows' declarations (declarations.proto), which
  `stick_declarations` sets from the same place as a row's, a def's at its
  derived source's lines;
- 6e: the drawing's new output and its target, in ledare.bzl, layout.bzl and
  stick_layout.py, each def's declared in level 1's `map_directory` template
  under a name of its own and the block's beside its cell, the target gathering
  them, and the choices of a tool's process through `DiagramLayout`'s draw level
  by level;
- 6c and 6e: diagram.py's `located` and `draw`, which the thread's subcells'
  steps edit too.

Its D3 and D4 change nothing that step 6's MRs change.

## Step 7 in detail

Written on 2026-11-21 from a read of the code at 1d27eae06, by `bazel query` of
what depends on the pictures' package and `git grep`; nothing was built or run.
No block draws a picture, and no block's code imports the package. What still
does is Ledare's own: its tests, three of its fixture blocks, its formatter and
its lint. So step 7 is no longer a port of blocks but a rehosting of Ledare's
tests, and its rule is the one that the lowering's work depends on:

**Every test of what the lowering, a statement or a symmetry does keeps running
on every MR.** A test of the pictures' fixtures is deleted only in an MR after
the one that added its counterpart, and the tests of the lowering's invariants,
`derived_gaps_test`, `choices_alone_test` and `shapes_before_test`, run on the
pictures' fixtures until they run on Ledare's cases on Stick with the lowering's
known faults replayed against both
([The fixtures that replace the pictures'](#the-fixtures-that-replace-the-pictures)).

### What depends on the pictures

`ledare/layout/routing/pictures/` is 69 Python files, 36,270 lines, eight golden
files and a proto, in 79 targets: 57 tests, 19 libraries, the edit tool's binary
and a proto's two. Outside it, 1,183 targets reach it, 245 of them `py_test`s,
through 31 that name it:

| What | Where | Uses |
| -- | -- | -- |
| A cell of transistors for Ledare's tests | `//ledare/layout:inverter_case`, which 50 tests of `ledare/layout`, `ledare/signoff`, `ledare/spec`, `ledare/sweep` and `ledare` reach for their cell | `parse`, `expand`, `draw` of two pictures |
| Tests that draw a picture of their own | `//ledare/layout`'s `check_test_<pdk>`, `generate_test`, `layout_test`, `pinning_test`, `latchup_test` (`ring_cases`), `techniques_test` (`dummy_switch_cases`' schematic and rows, no picture); `//ledare/layout/fill:fill_exclusion_test` (`capacitor_cases`); `//ledare/signoff:gaps_alike_test`; `//ledare/signoff/matching:matching_test` | the same |
| Three fixture blocks | `//ledare/tests/known_failure_test:mismatched`, `//ledare/tests/layout_size_test:measured`, `//ledare/tests/variant_test:sized` with its variants there and in `elsewhere`: 1,100 of the 1,183 targets | their `layout_py` draws a picture |
| Every fixture as a corpus | `//ledare/layout/routing:graph_messages_test`, `//ledare/layout:statements_messages_test`, the lowering's `messages_test`, `rows_messages_test` (`ring_cases` too) and `results_messages_test` | `fixture_goldens`: each fixture's graph, statements, rows, first request and results through their messages and back |
| Some fixtures by name | the lowering's `requests_test` | `fixture_goldens`: frames, widths, landings and capacitors, for the two requests, the rows' objects and the choices stated back |
| The derived gaps' helper | `//framework_tests:derived_gaps_test` | `pictures/derived_gaps.py`, whose `lowerings` patches `expansion.lower` and `lowered.lower`, and whose `discovered` reads what `lowerings` records (7d's first MR; it read `expansion.lower` alone before) |
| Names reversed | `//ledare/layout/routing:renaming`, so `renaming_test` and `//framework_tests:double_tail_procedural_test`; five of the pictures' check tests | renaming.py imports `Expansion`, `Symmetry`, `draw`, `parse` |
| The recorder | `//framework_tests:lowering_requests_record` | `pictures:tests`, every test of the package as a library |
| The formatter | `//tools/format:ruff_format`, so `//:format` and `//:format.check` | `pictures:formatting`, on `*_picture.py` and `*_layout.py` files, of which none holds a picture |
| The build's macros | `picture_explain`, `picture_explain_test` and `_explain_arguments` in ledare/ledare.bzl | `pictures:explain`, `pictures:explain_check`; no BUILD file calls either macro |
| The purity lint | ledare/lint/purity.py's `PUBLIC_PACKAGES`, and purity_test.py's case of it | the package's name, which the three fixture blocks' purity tests still need |
| A visibility check | `//framework_tests:tool_limits_visible` (genquery), read by `tool_limits_visibility_test` | the package as one of the three libraries whose sight of a tool's limits it pins |
| The protos' names | `//ledare:proto_names_test`'s `_PROTO_MODULES` | `supplies_test.proto` |
| Docs | pictures.md; decisions/routing.md's "Routing pictures", 35 entries; AGENTS.md's row and section; concepts.md, decisions.md and README.md; links into pictures.md from lowering.md (11), layout.md (11), layout_coverage.md (11) and writing_a_block.md (2); citations by name in decisions/blocks.md and decisions/layout_library.md; routing_pictures.md |  |

Outside the package, 225 files of code, tests and blocks name pictures, their
READMEs among them, on 1,945 lines. Most are history, what a block's diagram was
written from, and stay; the last MR rewrites those that describe what the code
does today by a picture's `draw` (layout.py, statements.py, ledare.bzl). The
rows' crate's "pictures" (rows/testing.py, planning_tests.rs) are its tests'
texts of rows, another thing, and stay.

### Dead code, checked

- **renaming.py:** `fingerprints` needs `reversing`, `_reversed`, `_restated`,
  `renamed_statements` and the record `Drawn`, about 190 lines with it, none of
  which reads a picture. The module imports the pictures for `drawn`, which five
  of the pictures' check tests call, and for `relabelling`, `relabelled`,
  `relabelled_symmetry`, `relabelled_name`, `relabelled_statements` and
  `relabelled_fingerprints`, about 130 lines, which only renaming_test.py calls
  since the blocks' picture tests went: dead today. 7a splits it.
- **`routing/runs.py` and `_core.straight_runs`:** the pictures' expansion and
  three cases of the lowering's `segments_test` call `runs.straight_runs`, and
  nothing else calls the binding (core_extension.rs). They go with the package
  (7h), the three cases onto the crate's own tests (straight_runs_tests.rs),
  which hold the chain, the turn and the cycle already. The crate
  `straight_runs` stays: the lowering and Stick's expansion read it.
- **`routing/pins.py` is not dead, and stays.** Besides the lowering's
  `sides_test` and `requests_test`, `derived_gaps.py`'s `chosen` calls
  `pinning`, and that helper outlives the pictures: the tests of the lowering's
  invariants and `//framework_tests:derived_gaps_test` state a lowering's report
  back through it.
- **`PUBLIC_PACKAGES`:** names the pictures' package alone. It goes in 7c, once
  the three fixture blocks import no picture, with `_allowed`'s clause,
  purity_test.py's case and decisions.md's sentence of it.
- **Found besides:** the two explain macros and their rule, which no BUILD file
  calls (7b); the formatter's pass over pictures, which finds none (7b); and
  `transforms.py` and `orders.py`, which the graph's messages read, and stay.

### The fixtures that replace the pictures'

Three forms, each for what its tests need. None is a block's, and none copies
one (AGENTS.md, "Where a test goes").

**Ledare's cases on Stick,** for every test that draws a whole circuit to test
the lowering: the invariants, the DRC and LVS checks, the drawings' goldens. A
new package, `ledare/layout/stick/cases/` (its name is 7d's to settle with
Stick's thread), holds each of the pictures' fixture families as stick diagrams:
a case is a diagram, the schematic generator that its picture's `*_cases.py` has
today, moved, and a parameters message of the package's own. A test draws a case
in its process as a tool draws a block's diagram (`DiagramLayout`,
ledare/layout/stick/diagram.py), which is how
`//framework_tests:derived_gaps_test` draws the blocks' today: the rows are
placed by `Layout.place_rows` or `place_frames`, so `derived_gaps.py`'s `stated`
pins them as it does a picture's, and the lowering runs through `lowered.lower`,
which `lowerings` records. `discovered` recorded what a picture's
`expansion.lower` returned and nothing else (`_discoveries`), so on a diagram it
would have listed nothing: `derived_gaps_test` would have held an empty
discovery equal to an empty one, with the gaps pinned and at least their values,
and its check of the arrays' rule on the widths, which asserts that the rule
held vias, would have failed. So 7d's first MR ([Step 7's MRs](#step-7s-mrs)),
before any case, made `discovered` read what `lowerings` records, both paths,
and each test that compares a discovery asserts that what it compares is not
empty (`candidates_found`, `vias_held`). The library keeps
`fixture_goldens.py`'s interface (`FAMILIES`, `PDKS`, `fixtures(family)`,
`Fixture.drawn(pdk)`, `Fixture.entry(pdk)`), so that, with that change to the
helper, the three tests change their imports and their lists of cases.

Why Stick, and not each picture's graph kept as data: the invariants should hold
on the graphs that blocks lower. A diagram's graph differs from a picture's in
what the lowering reads: a frame's tracks ordered strictly and the rest left
open, the names, shared vias, and `Within`, which no picture states. A frozen
graph of 40 fixtures on two PDKs is also a text that nobody reads or edits, and
it goes stale when graph.proto changes. *Not chosen* for the same reason: a
recorded corpus of the fixtures' requests (lowering_corpus.proto), which besides
can't place the rows again at pinned gaps, as each of the three tests does.

No existing fixture serves. The expansion's fixtures
(`ledare/layout/stick/expansion/fixtures/`) are one construction each on one
shared block, lowered by `lowered_test` at gaps that the test states, and
Ledare's block drawn from a diagram (`//ledare/tests/stick_block_test:drawn`) is
one transistor. Neither has a group of several vias in one cut's room, frames
with nine free gaps, or a stack of rows that the lowering widens, which the
invariants' cases are chosen for.

**A graph kept as text,** for a test that needs only a finished cell of
transistors: `inverter_case` and the tests that draw a small picture of their
own. Each picture's expansion is written once as graph.proto's text, by a
scratch program that isn't kept, into the test's `testdata/`, a file for each
PDK where the two differ; the test places its rows as it does today and lowers
the graph with `lowered.apply_lowering`, as `lowered_graphs_test` and
`native_access_test` lower "an author's graphs, kept in textproto"
(graph_texts.py). The cell is the same, byte for byte, so the 50 tests that
reach the inverter keep every golden and every expected number, and
`//ledare/layout` gains no dependency on Stick's programs. An inverter's graph
is small enough to read; a comment beside it keeps the picture's sketch. *Not
chosen:* the inverter as a diagram drawn in each test's process, which would
move its cell, and with it the sign-off tests' expected values, for no test's
gain.

**A diagram as the block's layout,** for the three fixture blocks: block code
may import no routing once `PUBLIC_PACKAGES` is empty, so each names a diagram,
`layout = "<name>.stk"`, as `//ledare/tests/stick_block_test:drawn` does.

### Each test's fate

By test target: 77 in all, the package's 57 and 20 outside it. (a) 7 are
deleted, (b) 19 are ported, (c) 51 are kept on another fixture.

**(a) Deleted: tests of the picture's format, its tools and its explanations.**

| Test | What it tests |
| -- | -- |
| `picture_test` (80 cases) | reading a picture, and its kept form |
| `editing_test` (62), `edit_test` (9), `testing_test` (37) | the edits of a picture's text, the edit tool's command line, and the edit check's own judgements |
| `sources_test` (8) | finding the pictures in a block's source |
| `naming_test` (4) | names from a picture's columns and lines |
| `contacts_test` (23) | explain's listing of the contacts, and a picture's left-to-right claims checked against them. Its two cases of the completion (`CompletionTest`) are the lowering's: 7e gives them their counterpart with expansion_test's |

With them go the cases of the same kinds inside the tests of (b), judged method
by method and never by a class's name: a case goes only where all that it checks
is a picture's text, an edit of it or explain, and 7b and 7e list each with what
it checks. The eight `EditTest` classes, `ParseTest`, `ExplainTest`, `NamesTest`
and `MarginTest`, and renaming_test.py's `RelabellingTest` and its cases of a
relabelled picture's statements, are expected to go whole. The classes of the
statements' declarations are not. A picture's `shield`, `clear`, `spacing`,
`same_metal` and `allow_unrelated_conductors` are `Layout`'s own constructors
with the error's class changed (pictures/statements.py), so most of their cases
test the framework's statements, which outlive the pictures:

| Class | Cases | Fate |
| -- | -- | -- |
| same_metal_test.py's `DeclarationTest` | a declaration names what it states | the framework's: the statement's text |
|  | a declaration that means nothing is refused | the framework's: `layout.same_metal` refuses one member, a member twice, an empty name and a coverage that isn't one. Its `PictureError` half goes |
|  | the layout refuses members that aren't a group asking for it | the framework's: `Layout.state` refuses a device that the schematic lacks, members that aren't a matched group, and a group without the intent |
| statements_test.py's `DeclarationTest` | a declaration names what it states; a declaration that means nothing is refused; a spacing reads one way whichever set comes first; a spacing that means nothing is refused | the framework's: the text, the normal form and the refusals of `shield`, `clear` and `spacing` |
|  | a layout without a picture states them too | the framework's: `Layout`'s constructors refuse with a `LayoutError`. Its comparison with the picture's goes |
|  | a picture states no vias that keep one cut; a picture holds no gaps equal by a statement | a picture's alone: what `expand` refuses of the statements given it |
| unrelated_conductors_test.py's `StatementTest` | a statement names what it states; a statement that means nothing is refused; the layout refuses members that aren't one such group; the cell records it | the framework's, all four: the constructor's text and refusals, `Layout.state`'s refusal, and the waiver in the cell's library and back |
| frame_symmetry_test.py's `DeclarationTest` | its five | a picture's alone: `mirror_x(frame=)` against a picture's columns and rows |

So 12 of those 19 cases are the framework's. The crate `statements`' tests hold
their words (ledare/layout/statements/statements_tests.rs: a written
`same_metal`'s and `allow_unrelated_conductors`' refusals and texts, and
`Layout.state`'s check of members that aren't MOSFETs of the block, aren't a
matched group, or whose group doesn't ask for the same metal). They don't hold
that Python's entries raise them: that `ledare.layout.layout`'s constructors and
`Layout.state` refuse with a `LayoutError` in those words, nor the cell's record
of a waiver. 7e's first MR keeps each of the 12 as a test in `ledare/layout/`,
beside `techniques_test`, on `Layout`'s constructors and a layout whose rows are
placed, or names in its table the test there that already holds it.

What `resolve` refuses of a diagram's text has its own tests in the front end
(check_fixtures); they are not these tests' counterparts and nothing is ported
to them.

**(c) Kept, on another fixture.**

| Test | What it tests | Its fixture |
| -- | -- | -- |
| `derived_gaps_test` | pinned equals derived: the gaps, the rooms and the orders that a lowering reports, stated, draw the same cell; the discovery is the same with the gaps pinned or at least their values; each drawing reaches its decide pass's levels | every case of the eight families on both PDKs, on Stick. `FAMILIES`, those with free gaps, and `LEVELS_UNLIKE` as now |
| `choices_alone_test`, `choices_alone_sharding_test` | each whole choice stated alone keeps every other | its 15 cases, on Stick: the latch on both PDKs (a group of several vias in one cut's room), the mirrored frames on both, `bottom` at least its gaps on sky130A, `top`, `wide` and `level` with free gaps, the capacitors' `over` and `among`. Each case pins its inventory of rooms, orders and free gaps, which 7d measures anew |
| `shapes_before_test` | the pads' sides near shapes drawn before the routing break their ties by the holders' keys, never by the order drawn or by where the rows stand | its five cases, on Stick: `latch_below_resets` on both PDKs, `quad` on sky130A, the frames' `top` on gf180mcuD and `bottom` on sky130A. It patches `Layout.snapshot` and `lowered.first`, which a diagram's draw calls too |
| `<family>_check_test_<pdk>` (18) | the cases pass DRC and LVS; names reversed draw the same cell (capacitors, crossings, frames, landings, resistors); the crossings' parasitic symmetry; the dummy switches' extraction; `finish` refuses the guarded capacitor's rows and holds each ring closed | the nine families' cases, the rings among them, on Stick. `fingerprints` takes a case's graph from its `Expanded` |
| `<family>_golden_test` (8), `fixture_goldens_test` | each case's finished drawing, and the library's names and shards | the cases on Stick, new golden files |
| `renaming_test`, its cases of `reversing` and `fingerprints` | every name's order reversed, and the vias that a statement names renamed with it | `segment_cases`' specimens, and a graph kept as text for the statement of single cuts |
| `//framework_tests:double_tail_procedural_test` | names reversed draw the script's graph the same | none: it imports `fingerprints`, which 7a frees of the pictures |
| `//framework_tests:derived_gaps_test` | the same invariants on the blocks' layouts | none: it imports the helper, which 7f moves |
| `graph_messages_test`, `statements_messages_test`, the lowering's `messages_test`, `rows_messages_test`, `results_messages_test` | each message both ways, on values built by hand, on hand-written text, and on every fixture | the first two legs stay where they are. The leg "on every fixture" becomes one test in the cases' package, `messages_test`, of every case's graph, statements, rows, first request and results, so that the lowering's package depends on no case |
| the lowering's `requests_test` | the two requests, the rows' objects' records, the choices stated back | its cases that draw a named fixture move into the cases' package beside the invariants; the rest stays |
| `//ledare/layout`'s `check_test_<pdk>`, `generate_test`, `layout_test`, `pinning_test`, `latchup_test`; `fill_exclusion_test`; `gaps_alike_test`; `matching_test` | the layout library's, the fill's and sign-off's own behaviour on a finished cell | a graph kept as text, the statements that `draw` stated stated by the test |
| `techniques_test` | a stray dummy switch, on a switch's rows | none: `switch` and `place` move out of `dummy_switch_cases.py`, which it reads no picture of |
| `//ledare:proto_names_test` | every proto's names in one pool | none: its entry of `supplies_test.proto` follows that test's parameters |

**(b) Ported: a lowering behaviour, a statement or a symmetry.** Each of these
mixes what a picture's text says, which is (a), with what the expansion, the
lowering, `Layout.state` or `finish` then does. The second part gets a
counterpart of one of four forms, by what it tests:

- **what a diagram's statement or symmetry expands to and lowers as:** a fixture
  in the expansion's crate and a case of `lowered_test`
  (`ledare/layout/stick/expansion/`), as step 2 put them;
- **what the lowering does of a graph,** whoever wrote it: a graph by hand or
  kept as text, in `ledare/layout/routing/lowering/` or beside
  `lowered_graphs_test`;
- **what `Layout.state`, the rows or `finish` check:** a test in
  `ledare/layout/`, on a cell from a graph kept as text;
- **what only a whole circuit shows:** a case in `ledare/layout/stick/cases/`.

| Test (cases) | What it tests beyond the picture | Its counterpart |
| -- | -- | -- |
| `axis_test` (4) | a point that is its own image is held on the axis | exists: fixtures `own_image_set`, `gates_facing_mirrored`, `half_turn` and their `lowered_test` cases |
| `ends_test` (15) | a free end is held by its image, and lowers towards it | exists: fixtures `ends`, `ends_reversed`, the front end's `mirror_y_ends` and `pin_ends`, `lowered_test`'s free ends |
| `frame_symmetry_test` (10) | each frame mirrored about its own axis, its gaps paired | the frames' `mirrored` case (7d); a `lowered_test` case of two frames' statements, to write |
| `image_gaps_test` (11) | gaps that are each other's images are held equal, a pinned one holding the others | exists in part: `gaps.rs`'s fixtures `mirror_y`, `pinned_images`, `pinned_images_differ`, `pinned_images_wider`; the refusals of a free gap against its pinned image, to check |
| `mirrored_rows_test` (8) | a matched group across a derived gap needs a statement that holds its centroids | exists: fixtures `centroids_common`, `centroids_held`, `centroids_moments`, `centroids_neither`, `centroids_unpaired` |
| `statements_test` (45) | `shield`, `clear` and `spacing`: stated to the layout, kept by the lowering, checked by `finish` in the drawn cell | `StateTest` and `FinishTest`, 15 cases, and five of `DeclarationTest`'s, to `ledare/layout/` beside `techniques_test`; the spacing kept: fixtures `spacing`, `shield`, `clear` and `lowered_test`'s, which exist |
| `same_metal_test` (22) | the same metal over a matched group's gates, held by the solve, checked by `finish` and read by the matching test | the lowering's 12 cases to its package, on graphs by hand; `finish`'s and `DeclarationTest`'s three to `ledare/layout/`; the fixture `same_metal` exists |
| `unrelated_conductors_test` (7) | the keep-off of a matched group's gates, and its waiver | the lowering's to its package; `StatementTest`'s four to `ledare/layout/`; the fixture `allow_unrelated` exists; the report's to `matching_test` |
| `widths_test` (44) | wide wires, arrays of cuts, a rail's width, wide metal's spacing, and what refuses them | the fixtures `width`, `via_cuts`, `cuts` and the widths' cases (7d); the arrays' and the refusals' to the lowering's package; the rails' to the rows' own tests; `finish`'s to `ledare/layout/` |
| `capacitor_terminals_test` (15), `terminals_test` (17) | a passive row's terminals landed on and run from; the plate's space; resistor and capacitor rows as the layout makes them | exists: fixtures `capacitor`, `terminals`, `passive_straps`, `passive_mirror`, `lone_terminal`, and the lowering's `capacitor_edges_test`; `LayoutTest`'s nine cases, of rows alone, to `ledare/layout/` |
| `landings_test` (15), `track_landings_test` (24) | a landing on a rail or on a track, its pad the rail's or the track's metal, and a wire that continues a rail | exists: fixtures `rails`, `rail_landings`, `landings`, `landing_on_pins`; the IR's four cases and the lowering's refusals of a landing, to the lowering's package |
| `shared_tracks_test` (17) | two rows' contacts on one track | exists: fixtures `contacts`, `gates_facing`, `over_shared`; contacts nearer than a via's pitch refused, to write in `lowered_test` |
| `edges_test` (35) | pins at the cell's edges, the schematic's edges, a port under a symmetry | exists: fixtures `columns`, `layer_change`, `pin_landings`, the front end's `port_edges`, `mirror_y_pins`; `LoweringTest`'s 11 cases to check one by one |
| `supplies_test` (32) | rails and straps to the edges, abutment, stated pins, a wire that continues a rail | fixtures `rails`, `straps`, `abut`, `pins_at`; `AbutmentTest` and `StatedPinsTest`, 13 cases, to `ledare/layout/`, with supplies_test.proto; the IR's to the lowering's package |
| `frames_test` (37) | the lowering on frames side by side: each row within its frame, the gaps derived or held, the frames placed again | `LowerTest` and `FreeGapsTest`, 17 cases, to the cases' package on the frames' cases |
| `room_test` (23) | the room that a failed lowering needs, and the rows placed again there | the lowering's `room_of_test` exists; the rest to the cases' package on the landings' `track` case |
| `expansion_test` (23) | a stated order in place of the solve's; a conflict located without lowering again; one lowering | `OrderOptionsTest` and `ColumnTest`, 10 cases, with contacts_test.py's two: fixtures `left_of`, `above`, `placed_order`, `own_orders_test`, `diagram_test`'s conflict, which exist, and `ledare/layout/` for `finish`'s refusal of an order that no lowering held |

Where the table says "exists", the counterpart was found by its name and its
description, not case by case: 7e's MRs list every case of these 19 tests with
its counterpart's name, or "a picture's alone", and add what is missing, before
7h deletes any.

### The cases

Each family's cases, what tests read them, and what a diagram writes otherwise
([What a picture says that a stick diagram can't](#what-a-picture-says-that-a-stick-diagram-cant)).
A case states what its picture states with its meaning; where a diagram binds
less, as where along a rail a column lands, the case is written as Stick writes
it, and the placement that the picture held, if a test reads it, is a graph by
hand in the lowering's package. Step 7 asks nothing new of the format.

A case keeps the PDKs that its picture's case draws on, and its outcome on each:
drawn and passing, or refused, by what and in which words. The library's
`Fixture` carries a case's PDKs, as `ring_cases.py`'s `Case.pdks` and
`capacitor_cases.py`'s texts by PDK do today, and no test draws a case on a PDK
that it doesn't name. The invariants' lists name their PDKs too, as now: the
frames' `top` with its open orders on sky130A, the shapes before on `quad` on
sky130A alone. Three of the crossings (`latch_below_resets`, `quad`,
`two_quads`) and every width draw on the tests' PDK at another tap distance
(`fixture_pdk`, ledare/layout/rows/taps/tap_distance_testing.py), which is no
descriptor's file; whether a case drawn through `DiagramLayout` can take it as
it stands is 7d's first family's to find, with the build's thread if it can't.

| Family | Cases | Read by | Notes |
| -- | -- | -- | -- |
| dummies | `two`, `one_finger`, `butted` | the gaps; DRC and LVS | `dummies`, `butted` are a row's words |
| dummy switches | `switch`, `stepped` | the gaps; DRC, LVS and the extraction | the rows' pattern, `~` |
| resistors | `pair`, `chain`, `between` | the gaps; names reversed | one landing on a terminal, with room for its cuts |
| landings | `between`, `over`, `near`, `beyond`, `track` | the gaps; names reversed; the room | where along the rail is the lowering's |
| capacitors | `over` and `among`, on both PDKs; `guarded`, on gf180mcuD alone, which draws and passes; and `guarded`'s schematic on its unguarded rows (`UNGUARDED_ROWS`), the tap row below the input, which `finish` refuses there as the PDK's DRC finds it (DCF.11b) | the gaps, each alone; names reversed; the fill's exclusion | `guarded`'s 85 µm capacitor breaks sky130A's capm.12. The refused rows have no routing: a case of the check test whose rows the test places, with no diagram |
| widths | `arrays`, `wide`, `layers`, `stacked`, `pads`, `stacked_pads`, `neighbours`, `square`, `square_small` | the arrays' rule with the gaps at least their values; the rooms alone | every gap pinned |
| rings | `nmos` and `pmos`, each also butted and with a side feed, on both PDKs; `nmos_marked` and `pmos_marked` on sky130A alone, which gives no second ring's figures; `nmos_double` on gf180mcuD alone, as sky130A's deck allows no hole in an n-well; `pmos_double` on both: ten | DRC and LVS; the latch-up test; the rows' messages | no golden today; a guard ring's own tap width has no word, and takes the default |
| crossings | `latch`, `latch_below_resets`, `quad`, `two_quads` | each choice alone; the shapes before; names reversed; the parasitic symmetry | four tracks written out, with free ends |
| frames | `top`, `bottom`, `wide`, `level`, `top` and `bottom` at pinned gaps, `mirrored` | each choice alone, 99 open orders on `top`; the shapes before; the room of frames | a frame's tracks are strict, so its open orders are other than its picture's |

### Step 7's MRs

Eight kinds, smallest first. 7a to 7c touch no fixture that the lowering's
invariants read, and may start now; 7d to 7h wait for the lowering's steps 3 and
4
([Against the lowering's steps 3 and 4](#against-the-lowerings-steps-3-and-4)).

- **7a. `fingerprints` apart from the pictures.** renaming.py keeps `reversing`,
  `renamed_statements`, `fingerprints` and `Drawn`, a record that its caller
  fills. `drawn`, which builds one from an expansion, moves into the pictures'
  package beside the five check tests that call it. The relabelling of a
  picture's text, dead, is deleted with its tests. `renaming_test` takes its
  graphs from `segment_cases` and a text. *Acceptance:*
  `bazel query 'somepath(//ledare/layout/routing:renaming, //ledare/layout/routing/pictures/...)'`
  and the same from `//framework_tests:double_tail_procedural_test` are empty;
  `//ledare/layout/routing/...` and that test pass.

- **7b. The pictures' tools.** The edit tool (`edit.py`, `editing.py`,
  `testing.py`, `sources.py`, the two edits fixtures) with `edit_test`,
  `editing_test`, `testing_test`, `sources_test`, `naming_test`'s two cases of
  edits and the cases of the edit tools inside other tests, the eight `EditTest`
  classes' among them; the explain binary (`explain.py`, `explain_check.py`)
  with the two macros and `_explain_arguments` in ledare.bzl, and the cases of
  `contacts_test` and `shared_tracks_test` that run its main; `formatting.py`
  and the formatter's pass (tools/format); AGENTS.md's "Editing a routing
  picture"; README.md's words of the formatter; and the decisions whose subject
  is then gone ([The docs](#the-docs), "with its tool"). `Expansion.explain`, a
  method, stays until 7h. *Acceptance:* `//:format.check` passes on the tree;
  `bazel query 'rdeps(//..., //ledare/layout/routing/pictures:formatting)'` is
  empty; the package's other tests pass; the MR lists each deleted case by its
  method, with what it checked, none by its class's name
  ([Each test's fate](#each-tests-fate)).

- **7c. Ledare's cells without a picture.** `inverter_case` and the tests of
  (c)'s last rows lower graphs kept as text; `switch` and `place` move out of
  `dummy_switch_cases.py`, and what `latchup_test` and `fill_exclusion_test`
  read of `ring_cases` and `capacitor_cases` alike; the three fixture blocks
  name diagrams; then `PUBLIC_PACKAGES` and its clause go, with purity_test.py's
  case, ledare.bzl's mention under `layout_deps` and decisions.md's "Strict
  scope" sentence. Two MRs if one is too large: the tests' cells, then the
  blocks and the lint. *Acceptance:* every golden and every expected value of
  the tests that draw those cells is unchanged, the fixture blocks' apart, whose
  MR gives their sign-off tables before and after;
  `bazel query 'rdeps(//ledare/..., //ledare/layout/routing/pictures/...)'`
  names, outside the package, only the tests that read every fixture as a
  corpus, `requests_test` and `proto_names_test`; `//ledare/...` passes. *Open:*
  `sized`'s tests name its Python layout by reference
  (`layout = "ledare.tests.variant_test.sized:sized_layout"`). Where a test's
  subject is a Python layout's reference, its fixture keeps one that needs no
  routing, as `placing` places a child; the MR settles which with the build's
  thread.

- **7d. Ledare's cases on Stick,** an MR a family, in [the cases](#the-cases)'
  order, the two that the invariants name most last, after one MR of the
  helper's. *The helper first,* done: `derived_gaps.py`'s `discovered` reads
  what each lowering found from what `lowerings` records on both paths, a
  picture's `expansion.lower` and `lowered.lower`, each lowering once and in the
  order lowered, and `_discoveries` is gone; `candidates_found` and `vias_held`
  count what a listed discovery holds. Its test in its package,
  `discovered_test`, draws Ledare's own block drawn from its diagram
  (`//ledare/tests/stick_block_test:drawn`'s drawn.stk, through `DiagramLayout`,
  which lowers through `lowered.apply_lowering`) and a picture fixture (the
  widths' `square_small`), on both PDKs: `discovered` lists each lowering's
  discovery once and in order, against what `lowered.lower_with` returns, which
  both paths call once a lowering; what it lists holds orders' candidates, and
  on the picture vias that the arrays' rule holds; and it lists the same with
  the gaps pinned and at least their values. A graph of `segment_cases`, which
  the plan named, isn't drawn: the diagram goes through the same
  `apply_lowering` and is the path that the cases take. The pictures'
  `derived_gaps_test`, `choices_alone_test` and `shapes_before_test` pass,
  recording as before, and the comparisons of the discovery in
  `derived_gaps_test` and `room_test` assert that the orders' candidates that
  they compare are not empty, as the widths' check asserts `held > 0`. *Then the
  families:* the first adds the package, its library with `fixture_goldens.py`'s
  interface and each case's PDKs, the parameters' message and the dummies; each
  adds its family's diagrams and schematics, its golden, its
  `<family>_check_test_<pdk>` with the names reversed, and its cases in the
  three invariants' tests there, which import `derived_gaps.py` from where it
  is. The pictures' tests are untouched: both sets run. *Acceptance, each:*
  every case passes `resolve` and has, on each PDK that its picture's case draws
  on, its picture's outcome: drawn, and passing `finish`, DRC and LVS, or
  refused as its picture's is ([The cases](#the-cases)); no case is drawn on a
  PDK that its picture's isn't; the invariants pass on it, or its failure is in
  a list that is strict both ways, as `LEVELS_UNLIKE` is, with the lowering's
  fault named; the discovery that `derived_gaps_test` compares is not empty,
  which the test asserts by family as it asserts `checked > 0`, the orders'
  candidates wherever its pictures' lowerings found any and on the widths the
  vias that the arrays' rule holds (`held > 0`), so that a recording that lists
  nothing fails; and the MR gives, for each case, its rooms, open orders, free
  gaps and discovered candidates and clusters beside its picture's. Where a case
  has none of a kind that a test reads on its picture, the MR adds one that has.
  *Acceptance, the last,* as amended after commit e35577fbb: of the three faults
  that these tests caught, each is replayed on both sets in a scratch worktree
  and never committed, failing at least the tests on the cases that it fails on
  the pictures, or retired with its reason
  ([The replay of 7d's faults](#the-replay-of-7ds-faults)). The sides' first
  repair (lowering_objective.md, step 3, "the fixtures' six tests that the first
  repair broke") is retired, as its premise is gone; a tie broken by the order
  in which the layout drew its shapes is retired, as a test of the cases states
  the property directly; and a derivation that reads a stated gap is replayed,
  the MR giving the two lists of failing tests, which that section keeps.

- **7e. The counterparts,** three MRs by subject: the statements (`statements`,
  `same_metal`, `unrelated_conductors`, `widths`, with the 12 cases of the
  statements' constructors and `Layout.state`); the symmetries and the gaps
  (`axis`, `ends`, `frame_symmetry`, `image_gaps`, `mirrored_rows`); and the
  geometry (the terminals, the landings, `shared_tracks`, `edges`, `supplies`,
  `frames`, `room`, `expansion`, and contacts_test.py's two). Each adds what
  [(b)](#each-tests-fate) lacks and deletes nothing. *Acceptance:* a table of
  every case of its tests, by method, with its counterpart's name or "a
  picture's alone"; the tests that it adds pass.

- **7f. The lowering's tests on the cases.** The cases' `messages_test` takes
  the five tests' leg "on every fixture"; `requests_test`'s cases of named
  fixtures move beside the invariants; `derived_gaps.py` moves to
  `//ledare/layout/routing:derived_gaps`, without its patches of
  `expansion.lower`, and `//framework_tests:derived_gaps_test` and the cases'
  tests import it there; the recorder records the lowering's package and the
  cases'; `tool_limits_visible` drops the pictures' package from the libraries
  that it asks of. *Acceptance:* the pictures' package is reached only from
  itself,
  `bazel query 'rdeps(//..., //ledare/layout/routing/pictures/...) except //ledare/layout/routing/pictures/...'`
  empty; `//ledare/...` and `//framework_tests/...` pass.

- **7f2. A case that meets a tie of the shapes' order: retired.** It was to add
  a case that meets a tie that the order of the shapes drawn before the routing
  would break, so that `shapes_before_test`'s reversed drawing exercises the
  property that [the replay](#the-replay-of-7ds-faults)'s second fault retired
  to it. *The evidence (7f):*

  - Every case, the 40 targets of every family on both PDKs, was drawn with the
    shapes in reverse under mutation 2a and under 2b. The reversed drawings
    never differ from the first, so no case meets such a tie on today's
    lowering. Five cases, the capacitors' `over` on both PDKs and the landings'
    `between` on both and `beyond` on gf180mcuD, fail the test's last check
    under either mutation and without one: their derived gaps are the gaps that
    they were placed at, so their rows stand where they stood, which that check
    assumes they don't.
  - The pictures meet no such tie either, so 7h deletes no test that holds it.

  *Why no case was written:* the tie that decisions/routing.md's graph's order
  leaves to the shapes' keys is between pads' sides ("Then the pads' sides, by
  members, ..."). Where the cases' pads take sides of shapes drawn before the
  routing (the frames' top and bottom, the crossings' quad), each via takes the
  same side of all its shapes, so their order never decides a tie. And every
  arrangement that could force one, a landing whose free place brings its pad
  near two such shapes too close together for it to stand between them, ran the
  row's routing into the rail that its landing sits on.

- **7g. The decisions that outlive the pictures, moved.** Docs only
  ([The docs](#the-docs)): the entries that still hold move out of "Routing
  pictures" under titles that name no picture, every citation of an old title
  follows, and every link into pictures.md is pointed at the guide that holds
  its subject now. *Acceptance:* `//tools/lint:markdown_links` passes;
  `git grep` finds no old title, and no `pictures.md` outside the package,
  AGENTS.md's row, routing_pictures.md and `proposals/done/`.

- **7h. The package deleted.** Built. `ledare/layout/routing/pictures/` whole,
  its tests, cases and goldens; `runs.py`, `_core.straight_runs` and the three
  cases of `segments_test`; `supplies_test.proto`'s entry in `_PROTO_MODULES`;
  pictures.md; what is left of "Routing pictures"; AGENTS.md's row; concepts.md,
  decisions.md and decisions/routing.md's opening; routing_pictures.md to
  `done/` with its final status, and the links to it; framework_tests'
  README.md; and the comments and docstrings that say what a picture's `draw`
  does of what the code does today. *Acceptance:* 7d's replay and 7e's tables
  are in merged MRs; `git grep -n 'routing\.pictures\|routing/pictures'` finds
  history alone; `bazel test //...` and the lint pass on the merge result. The
  MR says how many lines it removes.

### The replay of 7d's faults

In step 7d, the tests replayed the faults on both the pictures' fixtures and the
cases. That check established that the cases caught the same faults before step
7h deleted the pictures' tests. See commit e35577fbb.

1. **The sides' first repair: retired.** It carried the decide pass's sides into
   a draw pass that solved again, and chose them anew there. Since
   lowering_objective.md's step 4 (commit cf0522df1, "The decision is the
   point"), the drawing request checks and draws the decide pass's point,
   minimises nothing and breaks no tie ("The drawing request draws the decided
   point"): no pass after the decide pass chooses a side, so the fault has
   nothing left to break. `derived_gaps_test`'s
   `test_each_drawing_draws_its_decide_passs_point` holds that on every case.
   Its branch, `t3/lowering-sides-reproduce`, is gone.

2. **A tie broken by the order in which the layout drew its shapes: retired,**
   as a test of the cases states the property directly:
   `ledare/layout/stick/cases/shapes_before_test.py`'s
   `test_the_shapes_in_reverse_draw_the_same_cell` draws each of its five cases
   again with the shapes drawn before the routing in reverse as the lowering
   reads them (`Layout.snapshot`), which turns every pair's order, and, where
   the rows leave a gap free, again in reverse at the derived gaps pinned, where
   the rows and so the shapes stand elsewhere; each draws the same cell. The
   fault's fix predates the tree's move to the root and can't be replayed as it
   was; rebuilt twice on today's lowering in `Places::shape`
   (ledare/layout/routing/lowering/passes/graph_order.rs), every shape drawn
   before the routing given one key (2a), or keyed where it stands in the
   layout's frame (2b), neither fails a test on either set: on today's lowering
   no case, nor any picture, meets a tie that those keys break. The fault is
   closed: the test holds the property as a guard for a tie that a case may come
   to meet, none meeting one today (7f2, retired with its evidence).

3. **A derivation that reads a stated gap: replayed.** The mutation, in
   ledare/layout/layout.py: `Layout.place_rows` and `Layout.place_frames` each
   read every gap given as a number, the frames' own and those between them, 5
   nm wider than written (`g + 5` for an `int` that isn't a `bool`; `auto` and
   `at_least` as written), so that pinning a derived gap moves the rows. It
   fails, on the pictures (`//ledare/layout/routing/pictures`) and on the cases
   (`//ledare/layout/stick/cases`):

   | Test | Pictures: failing | Cases: failing |
   | -- | -- | -- |
   | `derived_gaps_test`'s `test_fixtures_draw_the_cells_that_their_gaps_draw_stated` | `DerivedGaps_` capacitors, dummies, dummy_switches, frames, landings, resistors | the same five families' classes; the frames' 14, `DerivedGaps_frames_<case>_<pdk>` for `top gaps=auto`, `top gaps=2000_2500`, `bottom gaps=2000_2500`, `bottom gaps=at_least_2500_1000`, `wide gaps=auto`, `level gaps=auto` and `mirrored gaps=auto` on both PDKs; and `DerivedGaps_rings` |
   | `choices_alone_test`'s `test_each_gaps_bucket_<n>` | 13 cases: `ChoicesAlone_capacitors_among` and `_over`, and `ChoicesAlone_frames_` `top`, `wide`, `level` and `mirrored gaps=auto`, on both PDKs each, and `bottom gaps=at_least_2500_1000` on sky130A | the same 13 (targets `choices_alone_test_capacitors` and `_frames_*`) |
   | `shapes_before_test`'s `test_the_shapes_in_reverse_draw_the_same_cell` | `ShapesBefore_frames_top_gaps_auto_gf180mcuD`, `ShapesBefore_frames_bottom_gaps_at_least_2500_1000_sky130A` | the same two |

   The crossings and the widths, which pin every gap, fail on neither set; the
   rings fail on the cases alone, as the pictures' derived gaps have no rings.

### Against the lowering's steps 3 and 4

[lowering_objective.md](lowering_objective.md)'s steps 3 and 4 change what the
lowering decides and draws, and their acceptance is these tests on these
fixtures: "the fixtures' six tests that the first repair broke pass", "the
goldens that move are listed", "every block layout and every fixture that draws
today draws". Step 3's branch, `t3/lowering-objective-step3`, already edits the
pictures' `frames`, `landings` and `widths` goldens, `requests_test.py`,
`sides_test.py` and `framework_tests/derived_gaps_test.py`.

**Recommended: every MR here that adds, moves or deletes a lowered fixture, its
golden or an invariant's test waits until step 4 has merged: 7d to 7h. 7a, 7b
and 7c may run before, and writing the cases' diagrams as text may start.**

- The pictures' fixtures are the base that steps 3 and 4 are judged on. A
  fixture set that changes under them turns "the goldens that move are listed,
  each among equal optima or explained" into a comparison across two changes.
- 7d's goldens and inventories, written before step 4, would be written twice:
  step 3 moves the sides and step 4 the coordinates' ties.
- The two steps are the best evidence that the cases are as sharp as the
  pictures: once merged, the faults that they repaired are what 7d replays.
  Before, the replay has one fault to use, and its repair is still moving.
- 7f moves files that both branches edit, and 7g moves decisions/routing.md's
  entry of the completion, 226 lines of the lowering's, which they edit too.

7a and 7b touch none of those files. 7c's graphs kept as text lower as any
layout does and move with steps 3 and 4 as any golden does; its acceptance
compares before and after at its own base. *Not chosen:* 7d's first family
merged before step 3, so that steps 3 and 4 would be accepted on a case too. It
would add a second fixture set to both steps' acceptance while they are in
flight, for one small family that the invariants hardly read.

### With Hierarchical Stick

That thread owns Stick's front end, the expansion, the rows' crate and the
build. Step 7 changes none of their code, and meets them here:

- **The build, ledare.bzl:** 7b deletes two macros and a rule, and 7c a sentence
  of a docstring; 7c's three fixture blocks use `layout = "<name>.stk"` as it
  stands. A fixture that would need more of the build is that thread's to add,
  or keeps a layout of Python's that needs no routing.
- **diagram.py and `DiagramLayout`:** the cases are drawn through them as a tool
  draws, with no change. How a test gets a case's reference is 7d's first MR's
  to settle with that thread: arguments, as
  `//framework_tests:derived_gaps_test` takes a block's diagram, or a small rule
  beside the cases. `_drawer_reference` in ledare.bzl stays private.
- **The expansion's fixtures:** 7e adds fixtures and `lowered_test` cases, and
  changes none. `fixtures_golden.txt` and `check_fixtures_golden.txt` are one
  file each, which every change of the expansion's output rewrites, so 7e's MRs
  are agreed with that thread before they start and rebased just before they
  merge. A counterpart that shows the expansion lacking what the pictures did, a
  refusal for instance, is reported to that thread, and its picture's test stays
  until it is answered.
- **The format:** no case asks for a new word. What a diagram can't say is
  written as it can, or tested as a graph in the lowering's package.
- **The rows' crate:** nothing. rows/declared.py stays, which the layout's and
  the expansion's tests read.
- **decisions/routing.md's "Stick diagrams":** 7g adds entries there, where that
  thread adds its own.

### The docs

**decisions/routing.md's "Routing pictures",** entry by entry, from each entry's
decision and its opening; 7g reads each whole. An entry that moves is reworded
to name no picture, its reasons and rejected alternatives kept, and where an
entry of the target section holds the same decision already, it is merged into
that one (AGENTS.md, "Recording decisions").

| Entry | Fate |
| -- | -- |
| The lowering keeps other nets' routing off the gates of a matched group ... | moves to "Routing statements", beside the same metal's |
| A picture's width names the metals that it sizes (`layers=`) ... | merged into "Routing statements", "A width is a statement on nets, ...": the pads' rule and the two forms weighed and not built |
| An order may name the layers it separates, and a picture's orders do | the IR's half moves to "Routing statements"; a picture's goes |
| A picture's layout completes its orders in the lowering's solve, ... | moves to "The lowering", as every layout's: "Every layout completes its orders in the lowering's solve, by the IR's rule, ..." |
| A completed order holds the shapes that the proof lacked an order for ... | moves to "The lowering" |
| Nets that cross the axis cross on four `m2` tracks, ... | moves to "Stick diagrams": how a diagram writes a crossing, with the measurement that decided it |
| A picture's run may end at nothing where its mirror image holds it | moves to "Stick diagrams", as a free end's |
| A point that is its own image is held on the axis | moves to "Stick diagrams" |
| A group in several rows across a derived gap is declared symmetric top to bottom | moves to "Stick diagrams" |
| A landing's pad on a rail is the rail's metal, ... | moves to "Stick diagrams", beside "A strap's landing at its rail's end ..." |
| A column lands on a collector's track where it stands, ... | moves to "Stick diagrams", as a landing in brackets (`Via.on`) |
| A passive row's labels are its devices' terminals, ... | moves to "Stick diagrams" |
| A port marked `↕` exports its whole column, ... | moves to "Stick diagrams", as a pin's whole column |
| A picture's arrow on a rail takes the rail on to the cell's edge, ... | its IR's half, a wire that continues a rail, moves to "Stick diagrams", beside the cells' rails' |
| A declaration over channel lines keeps its centre across them free | merged into "Routing statements", "An image frees any axis that it reflects" |
| A run may end at a port alone where the picture places its end | moves to "Stick diagrams" if the expansion holds the same, else goes; 7g checks |
| A picture states its techniques, which `expand` checks ... and `finish` ... | merged into "Each statement of a stick diagram is today's technique or choice of its name, ...", which then defines each statement itself |
| A run between labels of the rows either side of a channel line ... | merged into "Two rows' contacts, or two rows' gate straps, that face each other on one wire share one via, ..." |
| A picture draws a symmetric layout whole, both sides of its axis | merged into "Everything in a stick diagram is written out, ..." |
| One picture draws frames side by side, ...; On a picture of frames side by side, a symmetry declaration holds one frame, ... | their reasons merged into the frames' and the symmetry statements' entries; the margin's syntax goes |
| A picture's arrow ends a run at the cell's edge; A picture's item faces every item ...; A row is ordered against the nearest item beyond each of its brackets, ...; `draw` checks a picture's left-to-right claims ...; A picture's elements are named after its own names ...; An overlay may cover the picture below ...; A run that passes over what it doesn't join is drawn in an overlay; Explain warns ...; Explain lists each column or point ... | go with the package (7h): a picture's syntax, its orders' rule and explain, which Stick's own entries replace |
| A block's pictures are module-level constants ...; A picture's kept form ...; A test of each picture block in framework_tests checks every edit ...; A move or a swap of columns ...; The explain binary compares a picture's meaning on every PDK by default | go with its tool (7b) |

Entries are cited by their titles, from other entries, the guides and the code
(the completion's from nine files), so each title that changes is changed where
it is cited. "Stick diagrams" has entries that define themselves by the
pictures', "today's technique", "today's `at`", "as a picture does": 7g writes
out what each means, there and in stick_format.md, so that nothing refers to
what is gone. The section's opening paragraph loses the pictures and its stale
list of the blocks that draw from a diagram.

**The guides.** pictures.md is deleted in 7h. Before that, 7g points each link
into it at stick_format.md's section of the same subject (techniques, symmetry,
passive rows, pins and edges, free ends), or writes the sentence in the guide
that linked, where it was the lowering's or the layout's own: lowering.md's 11,
layout.md's 11 with its table's row of `parse`, `expand` and `draw`,
layout_coverage.md's 11, and writing_a_block.md's two.

**AGENTS.md** (CLAUDE.md is a link to it). 7b deletes "Editing a routing
picture". 7h deletes the table's row "Write, edit or expand a routing picture",
and the rows that name `<block>_layout.py`'s pictures nowhere else need no
change.

**concepts.md,** in its paragraph on routing: the sentence "Routing pictures,
drawings of the routing in a block's Python, expand into the same IR, and
diagrams are to replace them" goes; "which a picture's block has too" goes; and
the list of guides starts at stick diagrams.

**decisions.md:** the table's row of routing.md drops "routing pictures";
"Strict scope, ..." says that the allowlist admits no layout module beside
`layout.layout` (7c); and "Routing is authored on placed terminals, ..." says
that stick diagrams are the default where they can state the construction, where
it says that pictures are and that diagrams are to replace them.

**routing_pictures.md** moves to `done/` in 7h, its status: implemented,
adopted, and replaced by stick diagrams, the package removed. Its gaps that
still stand for a diagram are named there with where each is tracked now
(done/stick.md's open questions). layout_coverage.md's two links and the
citations in decisions/blocks.md and decisions/layout_library.md follow it. This
proposal moves to `done/` when step 6 is built too.

### After the review

Commit 2b3a75a9e confirmed the inventory (1,183 targets outside the package, 245
`py_test`s, 31 that name it), the counterparts that it sampled, the graphs kept
as text against the format's decisions, the decisions' table and the
coordination, and found that 7a to 7c can proceed. It found three faults in the
plan, each checked against the code and fixed above:

- **The discovery wasn't recorded on Stick's path.** `discovered` patches a
  picture's `expansion.lower` alone, so the plan's "imports and lists of cases
  and nothing else" was wrong: on a diagram the comparisons of the discovery
  would have held an empty list equal to an empty one, and the widths' check
  failed its `held > 0`. The helper records both paths since an MR of its own
  before any case, with a test in its package, and each family's tests assert
  that the discovery compared is not empty
  ([The fixtures that replace the pictures'](#the-fixtures-that-replace-the-pictures),
  7d).
- **`DeclarationTest` was to go whole, by its name.** A picture's statements are
  `Layout`'s constructors, so 12 of the 19 cases of the four declaration classes
  test the framework: the constructors' texts and refusals, `Layout.state`'s
  refusals of a device that isn't the block's, of members that aren't a matched
  group and of a group without the intent, and the cell's record of a waiver.
  They stay in `ledare/layout/`, and no case goes by its class's name
  ([Each test's fate](#each-tests-fate), 7b, 7e).
- **Every case was to draw on both PDKs.** `nmos_double` draws on gf180mcuD
  alone, the marked rings on sky130A alone, and `guarded` on gf180mcuD alone;
  and `guarded` draws and passes, where the plan said that `finish` refuses it:
  the refused rows are its schematic's on `UNGUARDED_ROWS`. A case keeps its
  picture's PDKs and its outcome on each ([The cases](#the-cases), 7d).

Found while fixing the third: three of the crossings and every width draw on the
tests' PDK at another tap distance (`fixture_pdk`), which 7d's first family must
show that a diagram's draw can take.

## Acceptance

### The expansion, step 2

Step 2 is done when each of the seven example diagrams lowers in every declared
variant of its block, but the Miller OTA's on sky130A, which the front end
didn't pass then ([stick.md](stick.md), "Open questions", "Frames per variant";
it does since step 5): 20 in all, the voltage divider's two authored variants
among them, which the diagram's `require` admits. Each is drawn as
[the harness](#the-harness) draws it, lowered once, and the cell passes
`finish`, DRC and LVS. The MR that empties the harness's list compares each
layout with the block's layout of today, its picture's or, for the voltage
divider's authored variants, its authored construction's: the cell's area, and
per net the vias and the segments by layer; and it explains the notable
differences. A graph equal to the pictures' expansion isn't asked
([Decided](#decided), 2).

### A port, steps 4 and 5

A port is done when:

- its diagram states each technique that its pictures state, with its meaning,
  and `resolve` passes in every variant of the block;
- its matching, symmetry and extracted electrical checks, its DRC and LVS, its
  post-layout specs and its sign-off pass as before, with the same shortfalls
  listed; or its MR says what moved and why, with the sign-off tables before and
  after, as "What a port may move" ([Open questions](#open-questions)) allows;
- the points that its diagram's symmetry statements leave without an image are
  pinned by its test in `framework_tests`, as its picture test pins
  `Expansion.asymmetric`, and its MR compares the two lists;
- `stick_pictures_test` passes with its diagram before the block draws from it,
  and its MR lists the differences that the test pins for the block, with their
  reasons, as what the port changes of what the block states. Once the block
  draws from its own diagram, it has no picture to hold the diagram to: the MR
  takes the block out of the test, with its pinned differences and their lines
  in the test's golden file, and the block's own diagram is then what its
  goldens and checks hold. Every port met it; the resistor preamplifier's, the
  last, removed the test with the other comparisons, as no picture remained
  (step 7, "Begun").

### The pictures' removal, step 7

The pictures are removed only once each test that pins what a statement or a
symmetry does on a picture has a counterpart on Stick: in `framework_tests` for
a block's, and in the crate's fixtures or the lowering's tests for Ledare's own
(ledare/layout/routing/pictures/'s `statements_test.py`, `widths_test.py`,
`frame_symmetry_test.py`). In `framework_tests`, these kinds:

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
  `test_widths_size_the_same_graph` and `test_arrays_where_the_wide_wires_meet`
  (since the power switch's port, `power_switch_stick_test`'s);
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

The mirror bank's have theirs since step 4, in
`framework_tests/mirror_bank_stick_test.py` and `stick_diagrams_test`'s unpaired
points; its picture's test is gone with its picture. So have the other blocks'
since their ports in step 5, the resistor preamplifier's last, in
`framework_tests/resistor_preamp_stick_test.py` (`clear` refused at its place
and checked by `finish` in the drawn cell, the gaps that its lowering derives)
and in `stick_diagrams_test`'s unpaired points, none, as its picture had none;
its technique of `vdd`'s width, which `test_states_its_techniques` held, its
layout test holds on the drawn cell.

A test of what only a picture has, an edit tool's or a picture's text, goes with
the pictures. [Each test's fate](#each-tests-fate) says which those are, and
where each of Ledare's own has or gets its counterpart.

## Porting a picture

What a picture says maps onto a stick diagram as below; the words are defined in
[../stick_format.md](../../stick_format.md). A diagram writes what a picture
holds, not everything that it draws.

### What a picture says that a stick diagram can't

- A wire has one layer. A run that changes layer midway is written as two wires
  that join a column of no height at the change, or as a wire that lists a
  column on the other layer.
- Where along a gate strap its via stands, other than by its order against the
  columns that its wire lists.
- Where a column that passes a wire of its own net without a via stands against
  that wire's contacts.
- Where a column of another net stands against a wire's gate vias. A picture
  draws a place: on another layer than the wire it holds none, and on the wire's
  own layer its expansion holds the side. A diagram writes none, and states the
  side with `left_of` where the design needs it. Against contacts, `left_of`
  names a set or a part of one, counted from the frame's axis (stick_format.md,
  "Halves"), and holds the column beside each contact's support, on every layer.
- A via held on the axis of a `mirror_x` when its net has a partner net.
- Where on a passive terminal each of several landings or cuts stands, and two
  separately placed landing stacks on one terminal joined by overlays (the
  divider's heads on gf180mcuD, a cut of via1 each side of the label). `cuts` is
  room for cuts in one via, not two landings: the divider's diagram lands each
  head once with room for two cuts, which carries what the two landings carried,
  so it cost nothing there.
- That runs which a picture draws on one line stand at one height. A diagram
  writes them as one track, a place in the order whose wires the lowering may
  stand at different heights; the lowering never held a picture's runs on one
  line at one height either, as it reads no line.
- Where along a rail a column lands (a picture says it only at a rail's end).
- That two columns whose heights do not overlap stand at one place. They may;
  nothing says that they do.
- A header name that stands over no vertical wire. (An axis needs none; a joint
  between two units is lost.)
- One contact of a set as a join on its own: a wire takes a whole set. A part of
  a half's contacts or gate straps, `inner(set, n)` or `outer(set, n)`, counted
  from the frame's axis and nested for one in mid-set, places a column `over`
  it, as on one end of a set, orders a column beside it, and is a wire's join
  with `cuts` of its own beside its complement, which takes the rest of the set
  (stick_format.md, "Joins on parts"): the StrongARM's clkb and the folded
  cascode's single cuts at single contacts of a set are written so. A strap's
  landing on a rail states its cuts as a join with a column does,
  `via(rail, cuts = )` (stick_format.md, "Straps"): the voltage divider's
  picture kept one cut at vss's landing, and its diagram now states two cuts
  there (`two_x` on gf180mcuD).
- Stubs, collectors, accesses and feeds are all `wire`. Which contact gets which
  short metal 1 piece is the lowering's business.

What the Python beside a picture stated, a diagram states too: the orders
(`left_of`, `above`), the techniques, the edges that the cell abuts and its
pins' places, and the layers that it leaves open for its parents (`leave_open`,
which kept the inverter on Python until a diagram could say it). What it can't
is what a diagram's block can't have: children, passives drawn directly, other
direct drawing, and routing lowered together with the diagram's (Decided, 7).

Some of what a picture's expansion holds by default a diagram doesn't, and the
diagram states it where the design needs it: a missing default, which a
statement says, not a limit of the language. A picture's expansion orders each
item below what faces it in its columns on the nearest line above, its pads too,
so that a via stands below the run that passes over it on the next line; a
frame's tracks keep their wires apart and not their joins' pads, so a via whose
pad rises past its track may stand beside the next track's wire, short of its
end. The diagram writes `above(track, via, layers = ["m2"])`, as each crossing's
lowest track above the vias just below it (decisions/routing.md, "Nets that
cross the axis cross on four `m2` tracks, ...").

### From a picture to a stick diagram

| In a picture | In a stick diagram |
| -- | -- |
| Row band `name [ ... ]` and its `row(...)` in `place_rows` | `name := row(pattern, sd = , dummies = , butted = )` |
| Tap row with its rail and its `tap(...)` | `name := rail(net, contact_rows = , width = )` |
| `ring(...)` around rows | `ring = ` on the rail that is its bottom, naming the rail that is its top |
| `resistors(...)`, `capacitors(...)` | `name := resistors(pattern, body := rail(net), turned = [...])`, `name := capacitors(pattern, contacts = side)`, its side the one that `capacitors(..., contacts=)` declares; terminals joined by straps |
| Channel line (a line outside every row's brackets) with runs | `name := track(...)` in `rows`, its runs its wires: runs on one line, which share a place in the order, are one track |
| Run on a channel line that today may stand inside the row's outline, over its narrower fingers: its landing on the contact's access (the `•` beside the label) is not on the line next to the row, and every nearer line is empty in that landing's columns | `track(...)` in that row's `above` / `below`, by itself; the line's other runs stay in `rows` |
| Run on a line inside a row's brackets, with `↑` / `↓` labels | `track(...)` in that row's `above` / `below`, by the arrow and not by which of the band's lines it is drawn on |
| Named column, or an unnamed vertical run | `name := column(net)` in `columns` |
| Brackets `[` `]` | `left_end`, `right_end` |
| Collector `x.sd↑ ━━━━ x.sd↑` | `wire("x", contacts(row, "x"))` |
| `◆` on a collector, between its labels | `wire("x", [contacts(row, "x"), name])` |
| `•` on a collector where a column rises: at the last contact (labels left of it), the first (labels right), the middle (labels on both sides) | The same brackets. For the middle, `over = contact_set(row, "x")` on the column too; for the outermost or innermost of a half's, `over = outer(contact_set(left(row), "x"))` or `inner(...)`, and for two next to each other, `inner(..., 2)` or `outer(..., 2)` |
| A run that goes on past the collector's last contact to a column (a feed) | `wire("x", contacts(row, "x"), name)`; the column first if it stands left |
| Access `• x.g↑` or `x.g↓ •` | `wire("x", name, gate(row, "x"))` or `wire("x", gate(row, "x"), name)` by the side the column is drawn on; `wire("x", [gate(row, "x"), name])` if it is drawn on the via. Where the access is on one of several straps: a half's (`gate(left(row), "x")`) if that names it, and otherwise all of them |
| Stub label with `│` to a via on a track | The same wire lists `contacts(row, net)` or `gate(row, net)` |
| Rail straps `vss.sd↑` in a band | `contacts(row, "vss")` on the rail |
| Rail straps of gates, `vdd.g↑` in a band | `gate(row, "vdd")` on the rail |
| Diode `x.sd+g` | `strap("x", contacts(row, "x"), gate(row, "x"))` |
| Join `x.sd↕` on a channel line | `strap("x", contacts(upper, "x"), contacts(lower, "x"))` |
| `◆`, `•` where a column meets a run | The wire lists the column's name |
| A landing drawn between two stubs or two contacts | The column in brackets with the contacts, `[contacts(row, net), name]`; the lowering chooses the gap |
| Each contact of a group labelled in a mirrored row, so that columns can be drawn among them | `[contacts(left(row), net), name, ...]`, or `right(row)` |
| `║` through a run or rail of the column's own net | The run or rail does not list the column |
| `║` of another net drawn across a run, or beside its end | Not written. On the run's own layer, `left_of(a, b)` where the design needs the side |
| `║` of another net drawn beside a contact of a row | `left_of(column, inner(contact_set(left(row), net)))`, or the part on the column's other side, where the design needs the side |
| Labels of one bundle spread over two lines | Counted left to right as one list, whatever line each stands on |
| A row of resistors' own rail (`[─── vss ───]` in its band) | Its `body` |
| A blank line that stands as a track's image under `mirror_y` | `about = ` the track on the axis |
| A list of vias with `two_cuts(..., along = )` stated to pin the solve | Not written: the solve chooses them again |
| `two_cuts(at, along = )`, `single_cuts(nets, at = )` for some vias | `cuts = "two_x"`, `"two_y"` or `"one"` on those joins; `via(column, ...)` for a join with a column |
| `no_end_pads(nets, layers = , at = )` for some vias | `no_end_pads(layers = [...], at = [a, b], why = ...)`, its joins labelled, `a := via(column)`, `b := inner(contacts(left(row), net))`; a part for the end contacts of a set |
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
| `layout.leave_open(...)` beside the picture | `leave_open(..., why = "...")` |
| A gap in `place_rows`, `frame` or `place_frames`: `at_least(n)`, or nm | `least_gap(a, b, n)`, `exact_gap(a, b, n)` |
| `place_frames(align = )` | `align = ` on the layout; for named rows, straps that join one rail of each frame in one group |
| A layout function that refuses parameters it has no picture for | `require(formula, why = "...")` |

## Open questions

- **Size variants.** `framework_tests` draws the picture layouts at sizes that
  no block declares. Their counterparts draw the diagrams there, where the
  written order binds less than a picture's drawing did: the mirror bank's
  golden of its size variants draws its diagram since step 4, the same target,
  as a standalone golden test draws a diagram block through its reference.
- **What a port may move.** Keeping a layout the same isn't a goal of its own
  (decisions/routing.md, "A diagram's orders narrow the lowering's choices and
  never keep a layout legal, ..."), so a port may move a block's layout. Its
  MR's tables say how much, and DRC, LVS and the post-layout specs decide.

## Not chosen

- **Pictures kept beside stick diagrams:** two clients, two guides and two sets
  of tests for one job.
- **A converter from pictures to diagrams.** A diagram writes what a picture
  holds, not everything it draws, which takes judgment; the paper prototype's
  readers made that judgment, and there are 14 blocks to port.
- **Step 2 done when its graph equals the pictures' expansion up to names:** a
  diagram binds less than a picture's drawing, and the lowering completes what
  it leaves, so the graphs differ wherever the IR's rule completes otherwise;
  explaining each difference would judge the diagram by the picture's drawing,
  where the drawn cell's checks judge what matters ([Decided](#decided), 2).
- **The harness last, once the expansion is whole:** with the harness in 2c,
  each later MR shows what it changes of the seven in the harness's list and the
  comparison's table, and a fault of the expansion's or the lowering's on a real
  diagram shows in the MR that makes it.
- **The front end and the expansion run in the process that draws the layout**,
  block code calling them: a parent, a sweep and a test drew a child in their
  own process then, which children placed as data made needless, and a lowering
  ran once per ancestor ([Decided](#decided), 5).
- **Every failure of the lowering's on a diagram either fixed in the lowering or
  worked around in the diagram:** some requests are beyond what any lowering can
  complete within reasonable work, and workarounds would become a diagram's
  routine while the lowering's faults stayed ([Decided](#decided), 4).
