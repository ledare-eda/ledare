# Proposal: rows in Python, and groups of rows to which wells, rings, dummies and patterns attach

Status: step 1 is implemented. Blocks write their rows in Python, as
items (`tap`, `row` and bare strings) that state a partial plan, which
`generating.complete` completes (!50; decisions.md, "Blocks write their
rows in Python, as items that state a partial plan, which the generator
completes"). Its statements and `describe` now print in the items' form
too ("1, rest" below), with constructors for what the items can't hold, and
[Step 1 as built](#step-1-as-built) says where else it differs from the
design below. Step 2 is implemented too: a plan states the channel where
each pair crosses the axis (`Crossing.channel`), a block places it with a
`crossing(...)` item among its rows, `finish` checks it from the drawn
cell, and the StrongARM and the double tail offer their input pairs as
cross-coupled quads crossing next to them, which a sweep compared with
their plain pairs and neither adopts yet (!56; decisions.md, "A
pair crosses the axis in the channel that its plan names");
[Step 2 as built](#step-2-as-built) says where it differs from the design
and what the sweep found. Steps 3 and 10 are implemented too, before own
extent (step 4), of which only the plans that a `Layout` drew, which step
10's check needs, are built (!69; decisions.md, "Groups of rows
come before own extent, for the keep-out", and "A group whose columns are
clear keeps other nets' columns beside its rows"): a block puts rows in a
group, `group(name="pair", rows=(...))`, which shares its extent, and a
group may state `columns="clear"`, which keeps the columns of nets that
aren't its own beside its rows' diffusion, pins included, and which
`finish` checks from the drawn cell. The StrongARM, the low-offset OTA
and the Miller OTA offer their precise groups so, by parameters that
sweeps compared: the low-offset OTA keeps its input pair clear and the
Miller OTA its pair and mirror, on both PDKs, and the StrongARM keeps
nothing clear;
[Step 3 as built](#step-3-as-built) and
[Step 10 as built](#step-10-as-built) say where they differ from the
design and what the sweeps found. The rest is a proposal. It designs the first of
the needs that concepts.md lists under
[Where layout is going](concepts.md#where-layout-is-going-techniques-stated-not-drawn)
(!45), a unit above the row, before guard rings and dummies are added one
by one, so that they attach to groups rather than to rows. Its first step
moves the rows that blocks write from a picture's syntax into Python, as
a partial plan that the generator completes, so that groups and what
attaches to them are Python's nesting and keywords rather than more
syntax. It meets the need in part: groups one above the other. Groups
placed beside other groups, which the need also names, are outlined and
left until these have been measured ([Later](#later)). Of its steps,
three more came now (2 to 4, of which 2 and 3 are built, and of 4 the
plans that a `Layout` drew), each with evidence and a measure that
exist, though what own extent's measure finds in the merged blocks is
small; the others are gated, each on the block or the measure that would
supply what it lacks, and nothing of them is built before then. The
measure that step 10's keep-outs were gated on, matching_proposal's
matching test, exists, and step 10 is built, but for its case of a
ringed group, which waits on rings (step 9, gated) ([Steps](#steps)).
The current-steering DAC has since opened steps 6 to 8's evidence gate:
they remain unimplemented, with the requirements in
[DAC requirements for steps 6 to 8](#dac-requirements-for-steps-6-to-8).

It builds on the rows plan of
[rows_scaffolding.md](rows_scaffolding.md), whose step 1 is merged (!37,
!41, !44), and whose pins (!49) let a plan state how far each port's
pins reach (`Port(net, reach=...)`): over the cell's height, or from
what their column joins to the edge where the schematic says that a
parent joins the port (`out("outp", edge="top")`). And it builds on
[matching_proposal.md](matching_proposal.md), whose steps 1 to 5 are
implemented (!52 to !55): matched groups with levels, fingers recognised
from the drawn cell (`ic/ledare/layout/fingers.py`), the matching test
(`ic/ledare/layout/matching.py`, a test per block and PDK), the
parasitic rules in the symmetry test, and every block's groups declared,
with what its layout falls short of listed in `known_mismatches`. Claims
(step 6) take their fingers from it and their checks sit beside its
matching test, and keep-outs (step 10) are measured by that test's "no
unrelated metal". Its step 6, dummies at a row's ends, on which step 8
builds, is implemented: `Transistors.dummies`, written `row(...,
dummies=1)`, which the layout reports in its cell, for LVS, the names
check and the fingers (decisions.md, "A row's dummies are a statement of
its plan"), and which the mirror bank chooses in place of its schematic
`MD` (matching_proposal.md,
[Step 6 as built](matching_proposal.md#step-6-as-built)). Its step 7,
gates clear of columns, isn't built and won't be: step 10, built (!69),
took its place, so that there is one keep-out, on a group. When a step
below is merged, its decision goes into
[decisions.md](decisions.md) and this file is updated.
The code that the Background and the design describe as today's is
`main` at 91ebd1f, before step 1 and !49's pins; where that matters, the
text says what has changed since (step 1 in [Steps](#steps), the pins in
[Pins, symmetry and crossings](#pins-symmetry-and-crossings)). The folded
cascode's findings are those of its README, merged since (!40, `main` at
e3aa89c), and so are the counts of layout generators, golden entries and
tests that step 1 moves; the other blocks' findings are their READMEs' on
`main` then. The
measurements of drawn cells are a scratch probe's, described in the
[appendix](#appendix-the-probe).

## Summary

The rows engine draws a block's transistors as one stack of rows across
the cell. Every row is centred on one axis, every tap row, implant and
well spans the cell, any net's column may cross any row, and every pair
of nets that cross the axis crosses above the top row. Several techniques
that designers use belong to a group of devices instead, and can't be
stated: a guard ring around one pair, a common centroid in two dimensions
with dummies around the array, a well only as wide as its rows, a bias
device beside the core rather than split across the axis.

This proposal does two things.

**Rows in Python.** A block writes its rows today as a picture, a string
in a syntax of its own: device names, `|` for the axis, `tap <net>` and
`#`. Groups would have grown it: this proposal's first version had
`group pair_well: ring tail, cross_coupled_quad M1 M2` ... `end`, and
`||`, and every technique after them would have added keywords. In such
a line nothing shows which words are keywords and which are names, or
which belong together. So blocks write their rows in Python instead:

```python
layout.rows(
    tap("vdd"),
    "M3 | M4",  # a bare string is a row: device names left to right, "|" the axis
    group(
        name="pair",  # a group's name and what attaches to it are keywords:
        ring="vss",  # here a guard ring of taps on vss,
        claim=CrossCoupledQuad("M1", "M2"),  # and the pattern its rows are;
        rows=(  # its rows are the tuple in rows=
            tap("vss"),
            "M1 M2 | M1 M2",
            "M2 M1 | M2 M1",
            tap("vss"),
        ),
    ),
    row("M5 M6 | M6 M5", sd="up"),  # row(...) when the row carries options
    tap("vss"),
)
```

This is how `ruff format` lays the call out, as it does every block's
code. Nesting, names and options are plain Python, which every engineer
and every agent reads without docs; only the row string has a syntax of
its own, device names and the axis. A pattern is a Python name, never a
string: a class with fields of its own, such as
`CrossCoupledQuad("M1", "M2")` above, for rows written by hand, or a
helper that returns its rows and the pattern they claim as one value, so
that `rows=(tap("vss"), cross_coupled_quad("M1", "M2"), tap("vss"))`
writes the same group's rows and its claim in one call. Strings stay for
a row's device names, and for flags such as `sd="up"`, each a word from a
small closed set, which a `Literal` types.

The items build a partial plan: the plan's statements
(rows_scaffolding.md) with some decisions left open, here the turning of
every row that doesn't state `sd`, and the twins, the crossings, the
columns' order and the channels' track orders of all of them. The
generator completes what is open and keeps what is stated, which is
rows_scaffolding.md's "completing a partial plan".
`layout.plan_rows(...)` takes the same items and returns the completed
plan, and `layout.rows(plan)` still draws a complete one. Every block's
picture moves to Python, and the golden hashes show that each draws the
same. A message names the Python line of the statement it is about.

**Groups of rows.** A unit above the row, the **group** (`Group`, written
`group(...)`): a named run of the plan's rows, which may hold groups of
its own. Four things attach to a group:

- **Extent.** `shared`, today's: the taps, implants and wells of the rows
  around it reach across it, as if it weren't a group. Or `own`: its tap
  rows, implants and wells are only as wide as its rows, and its well is
  apart from other wells.
- **Ring.** A guard ring of taps on a net around its rows. Its first and
  last rows are tap rows on that net, and the library draws the ring's
  sides. A substrate ring around a PMOS group's well ring is one group
  inside another. (An NMOS group's double ring, an n-well ring around its
  substrate ring, is left for [later](#later).)
- **Columns.** `any`, today's, or `clear`: only the columns of the
  group's own nets (its devices' terminals and bulks, its tap rows' and
  its ring's) cross its rows' diffusion. The others, pins included,
  stand beside it.
- **A claim.** The pattern that its rows are, such as a cross-coupled
  quad of M1 and M2, ABBA BAAB, or a common centroid in two dimensions
  with its rows and dummies. Each pattern is a class with fields of its
  own (`CrossCoupledQuad("M1", "M2")`), and in the proto a message of its
  own, so that a stored plan keeps it. It changes nothing that is drawn;
  a check of the drawn cell verifies it, whoever wrote the rows.

There are two more statements of the plan, one of the partial plan, and
one more field:

- `Beside`, written `beside(...)`: rows of transistors side by side in
  one row of the cell, for a device on one side of the axis only;
- `Dummies`, written `dummies(...)`: a row of dummy fingers, for dummies
  around an array, beside matching_proposal's dummies at a row's ends;
- `Crossing.channel`: the channel in which a pair crosses the axis. A
  block writes it as a `crossing(...)` item where the pair is to cross, a
  `CrossingPlace`, which only a partial plan holds and which completing
  makes the plan's `Crossing`, with its channel.

A group is neither a cell, nor a module, nor a stack with routing of its
own. The cell keeps one stack of rows, with each group's rows in their
places. It keeps one routing: channels of `m2` tracks between the cell's
rows, each across the cell; `m3` columns placed in the plan's one order;
one axis at x = 0; every port's pin an `m3` column, over the cell's
height or, since !49, from what it joins to one edge, as the plan's
`Port` states. It is still one cell per module for LVS. So nets between
groups are routed as nets between rows are today, nothing changes for a
parent, and a plan without groups is today's plan: the same bytes, and
the same drawing. A block can offer techniques in its parameters as an
`Arrangement`, such as
`pair { cross_coupled_quad {} dummies: 1 ring: SUBSTRATE }`, so
that an agent chooses among techniques by name, not among finger orders
or the rows' turning, which the generator's search still decides.

**What comes now, and what waits.** The proposal touches many problems,
and where its evidence is thin, a design could aim wrong. So it builds now
only what rests on evidence and a measure that exist, and whose design
doesn't wait on what that measure would show. It gates the rest on the
block or the measure that would show what it buys:

| | Steps | Evidence | Measure, or what it waits for |
|---|---|---|---|
| Done (!50) | 1. Rows in Python, completed by the generator | a picture syntax that every technique would grow, starting with the crossings and groups that come now | the golden hashes: each block's rows in Python draw what its picture drew, and every drawn hash held |
| Done (!56) | 2. Where a pair crosses the axis (`Crossing.channel`, a `crossing` item) | three blocks: the double tail (!36/1), the folded cascode (!40/1) and the mirror bank (!34/4); and the Miller OTA, whose inputs' crossing at the cell's top runs two of their columns beside its output's (!58/9) | speed and parasitics, by extraction and the spec after layout: the StrongARM's quad, crossing next to its rows rather than above them, decides in 405 rather than 588 ps on SKY130, within its limit (its plain pair: 386 ps); the double tail's in 698 rather than 730 ps on GF180MCU, and kicks back 308 rather than 347 µV (its plain pair: 628 ps and 181 µV). Offered, not adopted ([Step 2 as built](#step-2-as-built)) |
| Done (!69) | 3. Groups that share | the first half of own extent, and the unit that step 10's keep-out attaches to | the golden hashes and the shared-group oracle: rows put in a group draw what they drew ([Step 3 as built](#step-3-as-built)) |
| Now | 4. Own extent (of it, the plans that a `Layout` drew are built, with step 10) | in 11 of the 13 layouts with wells, a well as wide as its rows would be 32 to 86 % narrower, though all are on `vdd`; the folded cascode's input pair's well, on `tail` (!40/3) | each well's area, from the drawn cell, and on a signal net its capacitance, by extraction and the spec after layout. What it finds is small: no cell narrows before step 5, the specs' area limits (!57) are mostly what the blocks took, with a quarter more, and all of `tail`'s wiring is worth 0.28° of phase margin. So own extent comes for blocks to choose by hand, with step 5 |
| Gate open | 5. Rows beside rows | !40/7, and the Miller OTA's findings (!58/1 to !58/4) | the Miller OTA (!58), whose sweep of where its second stage stands, symmetry test and spec after layout measure what standing across the cell costs: built (!58), so step 5 waits on its design against it, which revises rule 7's outline where the block shows it aims wrong (its twin, !58/1) |
| Gate open; not built | 6 to 8. A common centroid in two dimensions, with dummies and claims | the mirror bank (!34/2, !34/4, !34/7, !34/11) and [the current-steering DAC](../../blocks/current_dac/README.md) | the DAC bounds signed DNL and INL sensitivity to linear MOSFET gradients and compares its hand-written array with grouped sources; its measured diffusion, metal and second-moment shortfalls inform the helper and claim design |
| Gated | 9. Guard rings | !38/6, !40/8 | a measure of substrate coupling, which nothing has |
| Done (!69) | 10. Keep-outs (`clear`) | other nets' metal over the gates of 15 of the blocks' 16 precise groups and PDKs (!55), and of all 4 of the Miller OTA's (!58) | matching_proposal's matching test, whose "no unrelated metal" is the rule that `clear` serves (!53), and the spec after layout: the low-offset OTA's pair and the Miller OTA's pair and mirror are kept clear on both PDKs, the StrongARM's pair on neither ([Step 10 as built](#step-10-as-built)). Its case of a ringed group waits on step 9 |

A gated step's design is kept here as an outline, for its gate's block
to test, and to change where the block shows it aims wrong. Nothing of a
gated step is built before its gate opens.

A probe of the merged blocks' drawn cells finds:

- **Wells.** Every n-well of the merged blocks is on `vdd`. As wide as its
  rows, it would be 32 to 86 % narrower in 11 of the 13 layouts that have
  wells, but a supply's well costs the circuit nothing (!40/3). The one
  well on a signal net among the stress-test blocks is the folded
  cascode's input pair's, on `tail`: a well as wide as its rows would take
  about 26 fF off its 68.4 fF (!40/3).
- **Rows.** In the StrongARM, the base and fast OTAs, the preamplifier
  and the double tail, whose rows differ in width, the rows' diffusion
  fills 37 to 64 % of the width it spans. In the low-offset OTA and the
  arrays (the mirror bank, the current mirror) it fills 73 to 100 %.
  That bounds what rows beside rows could recover. But in the StrongARM
  and the double tail on SKY130, the columns outside the rows, not the
  rows, set the width (their READMEs' findings 12 and 11). In the
  StrongARM they no longer do since !49: with its inputs' pins reaching
  only the bottom, the columns placed after them stand inside the pair's
  row, and the cell is 9.89 rather than 12.03 µm wide, 155 rather than
  188 µm² (its golden file's bbox).

So the steps that come now buy a crossing near its rows, measured as
speed and parasitics, and wells no wider than their rows, of which the
merged blocks gain little: wells' area, which no spec limits, and on one
signal net about 26 fF. Patterns and array dummies now have the DAC's
evidence for their design; rings still wait for a substrate measure.
Keep-outs had their measure, the matching test's "no unrelated metal"
(!53), and came before own extent,
as their check needs only the plans that a `Layout` drew, and their
case, a precise pair kept clear, a group that shares; their case of a
ringed group waits on rings. The cell's area comes later, and only in
part.

## Background

### What one stack can't say

| Technique | Findings | What it costs today |
|---|---|---|
| A guard ring around one group | !38/6, !40/8 | Tap rows span the cell. The low-offset OTA has four on SKY130, each about 2 µm of height with its channel, where its designer wanted a ring around each quad; without the substrate tap row between the load and the pair, the pair's upper row is 20.9 µm from a tap (15 µm allowed). The folded cascode's input pair, in a well of its own on `tail`, has a tap row below it and none above, where a ring would close it. |
| Common centroid in two dimensions, with dummies around the array | !34/2, !34/4, !34/7, !34/11 | The mirror bank draws its array as a picture of six rows. Its dummies are a schematic device, `MD`, sized by a parameter that only the layout needs; at the units' length they are 25 % of each row's diffusion, and their gates steer the rows' turning. Nothing knows the array's centre, and nothing checks it. |
| Rows beside rows; a device on one side only | !40/7 | A picture's rows are centred one above the other, and a device in a mirrored row is split across the axis. So the folded cascode's seven bias devices go into the core's rows with two fingers each, and `bnc`'s columns run 51.8 µm through the core beside the inputs' pins, coupling 2.19 fF to each. Beside the rows they would leave the cell's area as it is. |
| Wells only as wide as their rows | !40/3 | The folded cascode's input-pair well is 40.7 × 13.6 µm under rows 24.8 µm wide (GF180MCU). Its capacitance to the substrate is on `tail`: 68.4 fF of `tail`'s 112.7 fF, at about 1.8 fF per µm of width. |
| Full-width rows | !33/9, !34/11, !38/6, !38/8, and !36/11 | The StrongARM is 155 µm² for 28 µm² of diffusion on SKY130 (188 µm² before !49's pins), and about half of the fast OTA is empty. In the double tail's wanted picture, 23 `m3` columns take 14.5 µm of its 15.8 µm width on SKY130. |

layout_coverage.md's summary counts four findings under "One stack of
rows, each across the cell" (!33/9, !34/11, !38/6, !38/8). Its
aspect-ratio row lists a fifth, !36/11, in which the columns set the
width.

### How blocks write rows today

Ten layout generators on `main` draw rows, each from one picture of 2 to
15 lines: the nine blocks', the folded cascode's among them since !40
(15 lines), and `ic/ledare/known_failure_test/unfinished.py`'s, a block
that tests `ledare_block` (`M1` above `tap s`). `picture.parse` reads a
picture's lines: a line's words are device names, `|` is the axis,
`tap <net>` is a row of taps and `#` starts a comment. A plan can also be
written in code, as statements: `Transistors(("M1", "M2"), ("M1", "M2"),
sd="up")` is the picture's `M1 M2 | M1 M2`, with a tuple for each side
and every choice stated.

decisions.md records the picture as how blocks draw their transistors
("Transistors are drawn in rows, from a picture"): "A picture is short,
reviewable and easy to change, and says what designers decide (order,
matching, symmetry); the rest is mechanical." It rejects "turning rows in
the picture (one more thing to write, which only the routing needs)".
Step 1 supersedes the picture's syntax for blocks, and its decisions.md
entry amends that one. The items keep what the decision valued: a row is
still a line of names in order, with `|` for the axis, as short as a
picture's line. And they keep its rejection of turnings to write: a bare
string leaves the turning open, as a picture's line does, so nothing more
has to be written. A block may state a turning, with `row(..., sd=)`, but
never has to. "The rows' decisions are a plan" already let a block turn a
row (`with_row`), at the cost of restating the columns and track orders;
the items let it state one without that cost.

A picture states rows so far: orders of names, and taps. What comes
next isn't: groups and what attaches to them, rows side by side, where a
pair crosses, rows of dummies. This proposal's first version gave them
syntax:
`group <name>: <attachment>, ...` ... `end`, with the attachments `own`,
`ring <net>`, `clear` and a pattern with its members, and `||` between
the parts of a row of the cell. Its folded-cascode picture had the line

```text
group pair_well: ring tail, cross_coupled_quad M1 M2
```

in which `group`, `ring` and `cross_coupled_quad` are keywords and
`pair_well`, `tail`, `M1` and `M2` names, and only the parser knows that
`tail` belongs to the ring, `M1 M2` to the pattern, and the comma ends an
attachment. Every later technique would add a keyword and a rule of its
own. That is a language for every new engineer and agent to learn, with
a parser to keep and to port, and no editor or type checker that knows
it. Python has the nesting (a call's arguments, a tuple), the keywords
(`ring="vss"`), the names (strings), the comments and the errors with
their lines that every engineer and agent already reads, and the block's
layout generator is Python already.

### What the engine assumes

From the code at 91ebd1f:

- **One stack.**
  - `stacking.stack` places the rows bottom up, each as close above the
    one below as its channel's tracks and the rules between their shapes
    allow. It measures from the highest edge of each layer below to the
    lowest edge above, "wherever they are across": the space between rows
    doesn't depend on their shapes' x.
  - `building.build_mos` centres every transistor row on x = 0.
- **Taps, implants and wells across the cell.**
  - `drawing._widen_taps` draws every tap row again across the cell's
    extent: the rows' diffusion and every column.
  - `stacking.implants_and_wells` draws each run of rows of one implant,
    and each run of rows in a well, between one `left` and one `right`,
    the extremes of every placed row.
- **Reach in y only.** `taps.reaching` finds the tap rows that reach a
  transistor row by their net and by the wells between them, and measures
  the distance in y. It assumes that a tap row spans every row, as it does
  today.
- **Columns anywhere.** `routing.place_columns` places each column at the
  nearest free x to its terminals, searching outward without bound
  (`_search`). Every column may cross every row, and every port's column
  spans the cell's height, as its pin (`drawing._full_height`); since
  !49, as far as the plan's `Port` states, over the height or to one
  edge.
- **Crossings at the top.** `routing.segments` gives each side of a split
  net a place in channel `len(rows)` (the engine numbers channels from
  the bottom, so that is the plan's channel 0). `channel_extents` gives
  the `X` tracks only that channel, and `routed` puts the crossings above
  its other tracks.
- **Taps only as rows.** `mos.tap_row` draws a horizontal tap only.
  `mos._strap_stack(..., vertical=True)` already stacks contacts and
  straps along a vertical run, as sources and drains have them.
- **The search.** The generator turns the rows in up to 256 ways
  (`generating._TRIES`), of a picture of at most 12 rows of transistors
  (`orientations`).
- **The generator's input.** `generating.generate` takes a picture's
  text. `draft` parses it and lists the ways of turning every row of
  transistors, and `plan_way` decides the rest for a way, taking twins
  and crossings given to it already, as the tests give them. A row's
  turning can't be given: a block that wants one turned otherwise edits
  the generated plan (`with_row`), and has to restate the columns and the
  track orders, which validation says the turning made stale
  (rows_scaffolding.md, Later).
- **Sources.** A statement made outside the rows package takes the file
  and line of the call that made it (`plan._caller`, about 0.9 µs), and
  the generator gives a picture's rows their lines (`line 4`). In Python
  3.12, measured with a scratch probe: within one call over several
  lines, each call in it (`tap("vdd")`) runs at its own line, and a
  string given directly as an argument is loaded at its own line, but a
  tuple of strings (`rows=("M1 M2 | M1 M2", "M2 M1 | M2 M1")`) is folded
  into one constant, at the tuple's first line.

### What !45 asks of a technique

concepts.md asks four things of every technique that the vocabulary
gains:

1. a way to state it;
2. a rule in the library that draws it;
3. a check, from the drawn cell, that the layout does it;
4. something that rewards it: a model that simulation includes, or until
   there is one, intent that asks for it.

It also keeps intent (what must hold) apart from technique (how):

- **Intent:** matching levels (matching_proposal.md), sensitive nets and
  aggressors, current-carrying nets, where the parent connects.
- **Technique:** a pattern, a crossing's style and channel, dummies,
  rings.

It wants techniques chosen by name, and checks run from cheap to
expensive. A group of rows is technique. A *matched group*, in
matching_proposal's sense, is intent: devices that must match, at a
level. A group often holds a matched group's members, and its claim names
them, but neither implies the other.

## Goals and non-goals

Goals:

- **Rows that read as Python.** A block's rows are Python items: nesting,
  names and options as anyone who knows Python reads them, and only a
  row's device names and axis in a syntax of their own.
- **Evidence and a measure for each step.** Each step names the findings
  that ask for it and what measures what it buys. A step without both
  waits, gated on the block or the measure that would bring them.
- **One unit above the row** to which every technique of a group of
  devices attaches, so that a ring, a well's extent, dummy rows, a keep-out
  and a pattern each attach to the same thing.
- **Nothing drawn changes.** Every block's rows, moved to Python, draw
  exactly what its picture draws today, every plan draws as today, gated
  by the golden hashes, and today's one stack is one group.
- **The plan stays the plan.** Groups are statements of the one format,
  with a proto form. The generator, block code and a solver produce them;
  the library draws them by rules that are its contract. A block's items
  are a partial plan of the same statements.
- **Checked from the cell.** Each technique gets a check from the drawn
  cell, and says which of !45's four things it has and which it waits for.
- **By name.** Techniques can be chosen by name, in a block's parameters.
- **Language-neutral.** Every statement is data, every rule a function of
  plain data, every problem a path and two strings, for the Rust port
  (decisions.md, "The layout engine stays in Python until its model
  holds").

Non-goals:

- **A syntax of rows beyond device names and the axis.** Everything else
  is Python's.
- **A second router or placer.** Groups have no routing of their own;
  decisions.md rejects a general router for blocks of blocks as "hard to
  keep predictable".
- **Intent.** Sensitive nets, aggressors and currents are each a
  proposal of their own; where a parent joins a port is the schematic's
  since !49 (`edge=` on the port); and levels are matching_proposal's.
- **Pins.** Pins are the contract with parents (layout.md, "Blocks of
  blocks"). How far each port's pins reach is a plan option of its own,
  which !49 added (`Port(net, reach=...)`, kept to the port's edge), and
  groups change nothing of it (see
  [Pins, symmetry and crossings](#pins-symmetry-and-crossings)).
- **Choosing a technique from intent.** No group infers a ring or a
  pattern from a level.
- **Groups beside groups,** for now (see [Later](#later)).

## The concept

**A group** is a run of the plan's rows that the plan treats as one, with
what attaches to it. It is a row of the plan: `RowsPlan.rows` lists taps,
transistors, groups and rows of parts from the top down, and a group's
rows count in their places, so groups nest. The **cell's rows** are the
plan's rows with every group's rows in their places. Channels, and the
edits that take a row's number, number the cell's rows, as they number
the plan's rows today; in a plan without groups the two are the same.

Today's cell is the group around everything, which no statement names.

What attaches to a group:

- **Extent** (`shared` or `own`), as in the Summary. An own group is an
  *island*: its **region** is as wide as its rows' diffusion, or its
  ring's outer edges if it has one, and its tap rows, implants and wells
  stop there, so its tap rows shield the rows around it only across that
  width. Its *inside* is its region less its ring's sides.
- **Ring**, a net or none. The group's first and last rows are tap rows
  on the ring's net. The library draws a vertical strip of taps on each
  side from the top one to the bottom one. A tap row of the ring's net
  between them joins the sides, as a rung. A ring needs an own extent.
- **Columns** (`any` or `clear`), as in the Summary. A group's **nets**
  are those of its devices' terminals and bulks and of its tap rows, its
  ring's among them. A clear group keeps the columns of other nets off
  its **span**: its rows in y, and in x its rows' diffusion, out to its
  ring's outer edges. An own group's span is its region. A shared
  group's region spans the cell, and its span is only its rows'
  diffusion, so that the columns kept off it can stand beside it in the
  cell.
- **Claim**, the pattern that its rows are, or none: an instance of one
  of the patterns' classes, whose fields are what that pattern's check
  measures (the devices it arranges, and for a common centroid in two
  dimensions its rows and dummies).

**Parts in a row of the cell** (`Beside`): rows of transistors side by
side, left to right, each drawn as a row of its own, with the diffusion
broken between them. At most one is mirrored, and it is on the axis; the
others stand beside it, on one side or both. That is how a bias device
stands at the end of a core row with one finger, on one side only
(!40/7). In this proposal the parts of a row are of one polarity, so a
row of the cell is still of one kind for implants, wells and stacking.

**Dummies around an array** (`Dummies`): a row of dummy fingers above or
below an array's rows, in its group. Dummies at a row's ends stay the
row's (`Transistors(dummies=)`, written `row(..., dummies=1)`), as !45
says. That field is matching_proposal's step 6, built, which this
proposal's step 8 builds on rather than adds.

**What a group is not.**

- **Not a cell or a module.** Cells stay one per module and pair with
  subcircuits by name for LVS (decisions.md, "A layout is a cell per
  module").
- **Not routed apart.** It has no channels, columns or axis of its own;
  `m1` to `m3` stay the rows' and `m4` the parent's.
- **Not intent.** Groups and what attaches to them are technique. A
  matched group's level bounds which techniques pass the matching test,
  and nothing makes a group from a level.

Commercial tools' module generators (Virtuoso's Modgens, which are
figure groups in one cellview) are the model for a group with a pattern,
dummies and a ring. They also route each module's devices within it;
here, as in the rows today, the routing is the cell's.

## Rows in Python

### The items

A block gives `layout.rows` its rows from the top down, as items:

| Item | What it states | Step |
|---|---|---|
| `tap("vdd")` | a row of taps, `Taps("vdd")` | 1 |
| `"M3 \| M4"` | a row of transistors, its turning open | 1 |
| `row("M3 \| M4", sd="up")` | a row of transistors with options: `sd`, and `dummies`, which matching_proposal's step 6 added | 1 |
| `crossing("inp")` | the pair of nets that `inp` is in crosses the axis in the channel where the item stands (a `CrossingPlace`) | 2 |
| `group(name="pair", ..., rows=(...))` | a group of the items in `rows`, with what attaches to it as keywords | 3; `extent="own"` 4; `claim=CrossCoupledQuad("M1", "M2")` 6; `ring=` 9; `columns=` 10 |
| `beside("M7 \| M8", "MB7 MB9", sd="up")` | rows of transistors side by side in one row of the cell, from left to right, turned together as `sd` says, or open | 5 |
| `dummies("M3", sd="up")` | a row of dummy fingers like M3's, its turning open without `sd` | 8 |
| `cross_coupled_quad("M1", "M2")`, `abba_baab`, `common_centroid_2d` | a technique's rows and the pattern they claim, as one value (a `Claimed`), which a group takes as its rows and its claim | 7 |

- **The row string** has device names, separated by spaces, from left to
  right, and at most one `|`, with as many names on each side. Nothing
  else: a tap row is `tap(...)`, a comment is Python's `#`, and each row
  is an item of its own. A row string that isn't one (a second `|`, sides
  of different lengths, no names, a newline, `tap`) is refused at once,
  with its line and what to write instead: `ota_layout.py:25: "tap vdd":
  a row string names devices; write a tap row as tap("vdd")`.
- **A missing comma joins two rows.** Two strings with nothing between
  them are one string to Python, and `ruff format` writes `"M3 | M4"`
  over `"M1 | M2"` as `"M3 | M4M1 | M2"`. The repository's Ruff rules
  don't catch it (no flake8-implicit-str-concat rule is selected, and
  once the formatter has joined the strings, none could). The joined row
  is refused: at once if it has a second `|`, and before anything is
  planned if it has a name that is no device, such as `M4M1`. Where a
  refused string has a second `|`, or a name that is two of the
  schematic's devices' names run together, the message adds "is a comma
  missing between two rows?".
- **Names and options are keywords** next to what they qualify, and a
  group's children are the tuple in `rows=`. So in a group laid out a
  line per argument, as `ruff format` lays out any call that doesn't fit
  on one line, the only bare strings are its rows. A block's own function
  that returns a tuple of rows goes among other items with `*`, as any
  tuple does in a call, or is a group's `rows=` itself.
- **A pattern is a Python name, never a string.** Rows written by hand
  state their pattern with the pattern's class,
  `claim=CrossCoupledQuad("M1", "M2")`, whose fields are that pattern's
  own: a quad's two devices, and an array's members, rows and dummies
  for a common centroid in two dimensions. A pattern's helper (step 7)
  returns its rows and the pattern they claim as one value, a `Claimed`,
  so that its call states both and no `claim=` is written:
  `group(name="pair", rows=cross_coupled_quad("M1", "M2"))`. A
  `Claimed` stands where a group's rows do, as its `rows=` or among the
  items of its `rows=` tuple, as a ring's tap rows need:
  `rows=(tap("vss"), cross_coupled_quad("M1", "M2"), tap("vss"))`. Its
  rows take its place, and its pattern is the group's claim. A group has
  one claim, so a second `Claimed` in its rows, or one beside `claim=`,
  is refused at once, at the group's line. ty refuses one beside
  `claim=` before that, and `ring=` beside one given as `rows=`, which
  has no tap rows for the ring (`group`'s overloads, in
  [the Python types](#the-python-types-planpy)). ty refuses a `Claimed`
  among `layout.rows`'s items or `beside`'s parts, where no group would
  hold its claim, and it isn't iterable, so `*cross_coupled_quad(...)`
  fails rather than drop the claim. A block that wants a pattern's rows
  without its claim writes `.rows`.
- **A `crossing` item isn't a row.** It is a `CrossingPlace`, which marks
  a place among the rows: completing makes it the plan's `Crossing` of
  the pair that its net is in, in the channel between the rows above and
  below it, and leaves to the generator what it doesn't give (which net
  rises, the style, the pins).
- **A group's attachments default to as if it weren't one:** a shared
  extent, no ring, columns `any` and no claim, except that `ring=` makes
  the extent own, as a ring needs one. These are today's behaviour, which
  the library's contract fixes, so, like `Transistors.dummies` and
  `Crossing.channel` (below), they can't change under a block. The plan's
  `Group` states all of them.
- **Block code imports the items** from `ic.ledare.layout.layout`, which
  re-exports them as it re-exports the plan's statements. They are
  functions of the format's module, `plan.py`, which reads a row string
  as `segs` and `tracks` read theirs.

Only `tap`, `row` and the bare string come with step 1. The others come
with the steps that add what they state; the items leave room for them
as Python leaves room for another function.

### A partial plan, which the generator completes

The items build a partial plan: the plan's statements with some
decisions left open.

- **Stated:** the rows, their order and their devices' places; each
  turning that a `row` gives; from step 2, each crossing that an item
  places, with its channel and whatever else it gives; from step 3, the
  groups and what attaches to them.
- **Open:** each other row's turning; the twins; every crossing not
  placed by an item, and of a placed one, which net rises, its style and
  its pins unless the item gives them; the columns' order; each channel's
  track order.

A partial plan is its rows, a `tuple[PartialRow, ...]` (see
[the Python types](#the-python-types-planpy)): the items with their row
strings read, each a row of the plan with its turning open or stated, or
from step 2 a `CrossingPlace`. The items state nothing else of a plan, so
a partial plan has no twins, crossings, columns or channels to leave
empty: all of them are open. It isn't a `RowsPlan`, which is a complete
plan's type, and `to_proto` takes only a `RowsPlan`.

`layout.plan_rows(*items)` completes it. The generator's search turns the
open rows, as it turns a picture's lines today, and decides the rest for
each way, as it does today; it keeps every stated turning and crossing.
It returns the plan, which a block may edit and draw with
`layout.rows(plan)`. `layout.rows(*items)` is
`layout.rows(layout.plan_rows(*items))`. `layout.rows(plan)` draws a
complete `RowsPlan`, as today, and validation refuses one with a turning
left open, or from step 2 a crossing's place left in a group.

So a block that wants one row turned otherwise writes
`row("M5 M6 | M6 M5", sd="down")` and gets the rest decided for that
turning, which is the need of rows_scaffolding.md's "Completing a partial
plan": with `with_row`, it has to restate the columns and the track
orders. That isn't the re-solving that rows_scaffolding.md rejects
("Overrides with a re-solve"), where an override means something only
relative to the engine's other choices and the engine must keep those
choices fixed around it. A stated turning, or a crossing's channel, is a
relation of the plan's own vocabulary that means the same whatever else
is decided. Completing is what the generator does for a picture today,
over fewer open choices, and its result is a plan that the block gets
back (`drawn.plan`) and the golden hashes pin.

### Blocks' rows, moved

The OTA's picture becomes:

```python
layout.rows(
    tap("vdd"),
    "M3 | M4",
    "M1 | M2",
    "M5 M6 | M6 M5",
    tap("vss"),
)
```

Each line is an item, and a picture's line left its turning open as a
bare string does. So the partial plan is the picture's rows, and its
completion the picture's plan, object for object but for the rows'
sources, which take no part in equality and are in neither the proto nor
the description. Step 1 moves all ten layout generators so,
`unfinished.py`'s `M1` over `tap s` included, which as a multi-line
string would be refused, and the golden hashes show that each draws the
same (see
[How today's layouts stay identical](#how-todays-layouts-stay-identical)).

The tests keep their pictures. The rows golden test's nine pictures, its
eight that can't be laid out and its 400 random ones, the pictures that
the stages' tests draw inline, and those that the layout package's tests
give to their 36 calls of `Layout.rows` and `plan_rows` (`layout_test`
28, `check_test` 4, `rows_check_test` 3, `hierarchy_test` 1; a few of
them give plans), are read into items by a helper of `rows/testing.py`
(today's `rows_of`, with the turnings open), which `picture.parse` stays
for. Neither is re-exported to blocks, which may import only
`layout.py`.

### Where a message points

A message names the Python line of the statement it is about.

- `tap(...)`, `row(...)`, `group(...)`, `beside(...)`, `crossing(...)`
  and the rows that helpers return, those in a pattern's `Claimed` among
  them, take the line of the call that made them, as statements do today
  (`_caller`). `_caller` skips the frames of `ic.ledare.layout.layout` as
  it skips the rows package's, so that rows made inside a `Layout` method
  (`Layout.arrange`, step 7) take the line of the block's call, not one
  of `layout.py`'s.
- A bare string has no call of its own. Its source is the call that holds
  it, which takes bare strings as rows: `layout.rows`, `layout.plan_rows`,
  `group`, `beside` or, from step 7, `ringed`. The holding call is the one
  the block made, in progress in the first frame outside the rows package
  and `ic.ledare.layout.layout`, the frame whose line `_caller` takes.
  That call's position in its file, which Python 3.12 keeps for every
  instruction (PEP 657), and the string's index among the items that the
  call received, are a third form of `Source`, beside a line and none. A
  message finds the string's line from them and the file's syntax tree,
  read through `linecache` as a traceback reads its lines, by the rule
  below. So drawing reads no file; only a message does.

The items that a call receives are its positional arguments, or the
elements of the tuple in its `rows=`. Each argument gives one item, a
`Claimed` too, though it holds several rows; but a starred one
(`*quad("M3", "M4")`, where `quad` is a block's own function that returns
row strings) gives any number. So:

- with no starred argument, the k-th argument gives the k-th item. With
  some, the arguments before the first starred one give the first items,
  in order, and those after the last starred one give the last items,
  counted from the end. Each such item takes its argument's line, a
  literal's or a variable's alike;
- the items between come from the starred arguments. If there is one,
  they take its line: for `*quad(...)`, the line of the call that made
  them. If there are several, which of them gave an item can't be told,
  and the item takes the holding call's line and its index, counted from
  0 as paths count: `ota_layout.py:24, item 3`;
- a `rows=` that isn't a tuple written out (a variable, or a call of a
  block's function) gives each of its items that expression's line.

In `layout.rows(tap("vdd"), *quad("M3", "M4"), tap("vdd"), tap("vss"),
"M1 | M2", tap("vss"))`, "M1 | M2" is item 5 but argument 4. It is the
second item from the end, so it takes the line of the second argument
from the end, its own. The strings that `quad` returned take the line of
`*quad(...)`. Where the file can't be read (code given to `exec`), or
has no call at the recorded position, a message names the holding call's
line and the item's index too.

The bytecode alone wouldn't give the line, as Python folds a tuple of
strings into one constant at one line (above).

The preamplifier's error at 1.5 times its input pair's width, which the
golden file pins, begins ``line 4: the nearest `tap vss` row is 21.11 um
away``; written in Python, it begins with that row's line in
`preamp_layout.py`.

The engine's own messages that name a tap row by the picture's words
(`` the nearest `tap vss` row ``, `tap vdd is a well's tap`,
`` no `tap vss` row reaches ``, `tap s must be the bulk of NMOS or of
PMOS transistors`) name it as the items write it
(`` the nearest `tap("vss")` row ``), as statements and channels do
(below): after step 1 no block can write `tap vss`. That moves ten error
entries: the preamplifier's, which changes for its line anyway, and nine
of the rows golden test's 21 (`well_tap_alone`, `no_substrate_tap`,
`substrate_tap_across_a_well` and `well_without_tap` on both PDKs, and
`random 78`), whose pictures and drawn entries stay. A block author then
sees one form of a tap row in every message.

### Listing a plan

Statements print as the items write them, and so `describe` lists a
plan's rows: `tap("vdd")`, `row("M3 | M4", sd="up")`,
`group(name="pair", ring="vss", rows=(...))`, and a row whose turning is
open as `row("M3 | M4")`, which gives back a `Transistors` with `sd`
open, where its bare string would give back a `str`. Each item's keyword
is printed where its value isn't what the item would give without it: a
group's `extent=` where it isn't what `ring=` implies (a ringed group
that shares, which validation refuses but a listing must still give
back), its `columns=` where it isn't `any`. A statement that its item
can't make is listed as the dataclass's constructor that makes it, as
`describe` lists a segment that a label can't name: a row whose names a
row string can't hold (a space or a `|` in a name, which no schematic
has) as `Transistors(...)`, and a `Beside` whose parts turn differently
as `Beside(...)`. So the listing still evaluates back to the plan, open
turnings and invalid plans included, which `PlanError.invalid` prints
after the problems, and messages show a statement as the block would
write it. A group's claim is listed as its class's call
(`claim=CrossCoupledQuad("M1", "M2")`), with the group's rows written
out, whether a helper or the block wrote them: the plan doesn't record
which, and both forms give it back.

What step 1 changes in the tests' expectations, beyond the ten error
entries above: plan_test's listings and reprs (about a dozen lines that
show a statement's `repr`, and six that name a tap row in a channel's
comment or name), and validating_test's expected messages, about 40
lines that show a statement's `repr` (`'inverter_layout.py:21:
Transistors((), sd="up"): ...'`, `'... Taps("vcc"): ...'`) or a tap row in
a channel's name (`channels[1] (below "tap vdd")`, which becomes
`(below tap("vdd"))`). No golden entry is built from a `repr`. The rows'
description (`Layout.describe()`), which the golden hashes pin, doesn't
change.

### The folded cascode, as far as the steps would draw it

The folded cascode's wanted layout (!40), with each item's step:

```python
layout.rows(
    tap("vdd"),
    "M9 M10 M10 M9 | M10 M9 M9 M10",
    beside("M7 | M8", "MB7 MB9"),  # 5: the bias beside the cascodes, a finger each
    tap("vdd"),
    tap("vss"),
    beside("M5 | M6", "MB5 MB8 MB2 MB6"),
    "M3 M4 | M3 M4",
    tap("vss"),
    "MB1 M4 M3 | M4 M3 MB1",
    group(
        name="pair",
        ring="vss",  # 9: a substrate ring
        rows=(
            tap("vss"),
            group(
                name="pair_well",
                ring="tail",  # 4 and 9: a well of its own, in a well ring
                claim=CrossCoupledQuad("M1", "M2"),  # 6: checked from the cell
                rows=(
                    tap("tail"),
                    "M1 M2 | M1 M2",
                    crossing("inp"),  # 2: the inputs cross between the quad's rows
                    "M2 M1 | M2 M1",
                    tap("tail"),
                ),
            ),
            tap("vss"),
        ),
    ),
    beside("MB3 M0 | M0 MB3", "MB4"),  # 5: the tail, with its diode at its centroid
    tap("vdd"),
)
```

The quad's rows are written by hand, as the inputs cross between them,
so the group states their pattern by its class;
`cross_coupled_quad("M1", "M2")` would write the rows and the claim in
one call, with no place between the rows for the crossing.

As in the wanted picture, the tail's diode MB3 stays at its copies'
centroid, split across the axis, and the seven bias devices that carry
only DC (MB2, MB4 to MB9) stand beside the core. The wanted picture's
dummies (`D`) at the ends of every core row would be `row(...,
dummies=1)` on those rows, the option that matching_proposal's step 6
added; the example leaves them out, as the folded cascode doesn't choose
them yet (its `known_mismatches` says what they would cost). The inputs,
whose other columns run up the cell to channel 0 today, cross between
the quad's rows. The folding nodes, whose terminals span the input
pair's rows to the NMOS cascodes', would cross in a channel among those,
which step 2's sweep chooses (!40/1).

The lower sink row, wider than the pair's ring, stands on the ring's top
row, whose rail is only as wide as the ring. Its terminals on `vss`
beyond that rail go to a track and `vss`'s columns instead (rule 5).

## The plan model

### `plan.proto`

Additions only. No field or value is renumbered, and every number is new.

```proto
message RowsPlan {
  // From the top down: rows of taps and of transistors, rows of parts side
  // by side, and groups of rows. The cell's rows are these with each
  // group's rows in its place, from the top down.
  repeated Row rows = 1;
  repeated Twins twins = 2;
  // The pairs of nets that cross the axis, from the lowest crossing up:
  // in a channel by their order there, and a crossing in a lower channel
  // (a higher number) before any in a higher one.
  repeated Crossing crossings = 3;
  // !49's, unchanged here: how far each port's pins reach.
  repeated Port ports = 6;
  repeated Segment columns = 4;
  // One more than the cell's rows, from the top down: channel k is above
  // the cell's row k, and the last is below its bottom row. A crossing is
  // in the channel it names, above that channel's other tracks.
  repeated Channel channels = 5;

  message Row {
    oneof kind {
      string tap = 1;
      Transistors transistors = 2;
      Group group = 3;      // step 3
      Beside beside = 4;    // step 5
      Dummies dummies = 5;  // step 8
    }
  }

  message Transistors {
    repeated string left = 1;
    repeated string right = 2;
    Sd sd = 3;
    // matching_proposal.md's step 6, on which step 8 builds: dummy
    // fingers at each outer end of the row's diffusion (each half's, if it
    // is mirrored). 0, as before dummies, for none.
    uint32 dummies = 4;
  }

  // Rows that the plan treats as one, and what attaches to them.
  message Group {
    // Unique in the plan: letters, digits and "_".
    string name = 1;
    // From the top down; groups inside it among them.
    repeated Row rows = 2;
    Extent extent = 3;
    // Step 9: the net of a guard ring around its rows; "" for none. Its
    // first and last rows are tap rows on this net, and the library draws
    // the ring's sides between them. A ring needs an own extent.
    string ring = 4;
    Columns columns = 5;
    // Step 6: what its rows are said to be, which a check of the drawn
    // cell verifies; unset for no claim. It changes nothing that is drawn.
    Claim claim = 6;

    enum Extent {
      EXTENT_UNSPECIFIED = 0;
      // The taps, implants and wells of the rows around it reach across
      // it, as if it weren't a group.
      SHARED = 1;
      // Its own (step 4): its tap rows, implants and wells stop at its
      // region, and its wells are apart from others.
      OWN = 2;
    }

    enum Columns {
      COLUMNS_UNSPECIFIED = 0;
      // Any net's column may cross its rows.
      ANY = 1;
      // Step 10: only the columns of its nets (its devices' terminals and
      // bulks, its tap rows' and its ring's) cross its span (its rows'
      // diffusion, out to its ring); the others, pins included, stand
      // beside it.
      CLEAR = 2;
    }
  }

  // Step 6: the pattern that a group's rows are, as a message of its own
  // with the fields that its check measures. Each is defined by what its
  // check measures from the drawn cell's fingers (matching_proposal's
  // rules and tolerances). The devices named are the group's that the
  // pattern arranges; others in the group, such as a diode at the array's
  // ends, are left out of it. A Claim states one pattern: plan.py refuses
  // one without, as it refuses a Row without a kind.
  message Claim {
    oneof pattern {
      Mirrored mirrored = 1;
      Interdigitated interdigitated = 2;
      Abba abba = 3;
      AbbaBaab abba_baab = 4;
      CrossCoupledQuad cross_coupled_quad = 5;
      CommonCentroid2d common_centroid_2d = 6;
    }

    // Each member's fingers the mirror images about the axis of a
    // member's: another's, or its own for a device on the axis.
    message Mirrored {
      repeated string members = 1;
    }

    // The members' centroids within 0.4 of the group's extent of each
    // other, along x and along y.
    message Interdigitated {
      repeated string members = 1;
    }

    // In one row of the cell, a's and b's centroids coinciding: a common
    // centroid in one row.
    message Abba {
      string a = 1;
      string b = 2;
    }

    // As Abba, and a's and b's second moments along the row equal.
    message AbbaBaab {
      string a = 1;
      string b = 2;
    }

    // a and b in two rows, each with half its fingers in each row and half
    // on each side of the group's centroid, so on its diagonals, their
    // centroids coinciding: `a b` over `b a`, or the rows' `a b | a b`
    // over `b a | b a`.
    message CrossCoupledQuad {
      string a = 1;
      string b = 2;
    }

    // The members in `row_count` rows of the cell, their centroids
    // coinciding along x and along y. Nothing of their second moments,
    // which a ratioed array can't make equal.
    message CommonCentroid2d {
      repeated string members = 1;
      // Rows of the array's fingers, two or more; tap rows between them
      // don't count.
      uint32 row_count = 2;
      // Step 8: dummy fingers at each outer end of each of those rows, and
      // rows of dummy fingers above the array and as many below; 0 for
      // none.
      uint32 dummies = 3;
      uint32 dummy_rows = 4;
    }
  }

  // Step 5: rows of transistors side by side in one row of the cell,
  // from left to right, each drawn as a row of its own, the diffusion
  // broken between neighbours, all of one polarity and turned alike. At
  // most one is mirrored, and it is on the axis; with none mirrored, the
  // parts are centred together, as a row that isn't mirrored is.
  message Beside {
    // Rows of transistors (later, perhaps groups; see groups_proposal.md).
    repeated Row parts = 1;
  }

  // Step 8: a row of dummy fingers of device `like`'s finger width and
  // length, across the widest transistor row of its group, in one
  // diffusion, every terminal on `like`'s bulk.
  message Dummies {
    string like = 1;
    Sd sd = 2;
  }

  // Two split nets that are each other's image cross the axis in their
  // channel, above its other tracks.
  message Crossing {
    string rising = 1;
    string falling = 2;
    Style style = 3;
    Pins pins = 4;
    // Step 2: the channel, from the top, above whose other tracks the pair
    // crosses the axis. 0, above the top row, is where every crossing was
    // before this field, and what a plan stored without it reads as.
    uint32 channel = 5;
  }
}
```

Enums' zero values stay invalid. Two new fields are numbers whose zero
means today's behaviour, `Transistors.dummies` and `Crossing.channel`.
In proto3 a zero isn't written, so a plan stored before them reads as it
was meant. `CommonCentroid2d`'s `dummies` and `dummy_rows`, which step 8
adds, are numbers whose zero claims none, as an array before step 8 has
none. A plan without groups, parts, dummies or crossings off channel 0
writes the bytes it writes today.

A claim is a `oneof` of a message per pattern, not an enum beside a list
of members, so that each pattern has the fields its check needs and a
stored plan keeps them: a two-dimensional array's rows and dummies, which
a list of members has no place for.

A partial plan isn't a message: `to_proto` takes a `RowsPlan` and refuses
an open choice in it, a turning left open or a group that holds a
`CrossingPlace`, and `SD_UNSPECIFIED` stays invalid. A stored plan is a
complete one, as the library draws only complete plans; a solver that
wants to store partial plans can give that a format when it exists.

`Beside.parts` are `Row`s, not `Transistors`, so that parts which are
groups can come later without a new field. Until then validation takes
only rows of transistors there.

### The Python types (`plan.py`)

Frozen dataclasses beside the proto, as today, and the items that write
them.

```python
Extent = Literal["shared", "own"]
Columns = Literal["any", "clear"]


# Step 6: the patterns, a class each, with the fields that its check
# measures. Their docstrings define them, as plan.proto's comments do
# (above). Like the statements, each is a dataclass with repr=False and a
# __repr__ on _quote and _code, so that it prints as the call that makes
# it, as CrossCoupledQuad's below: CrossCoupledQuad("M1", "M2"), where the
# default would print CrossCoupledQuad(a='M1', b='M2').
@dataclass(frozen=True, repr=False)
class Mirrored:
    members: tuple[str, ...]


@dataclass(frozen=True, repr=False)
class Interdigitated:
    members: tuple[str, ...]


@dataclass(frozen=True, repr=False)
class Abba:
    a: str
    b: str


@dataclass(frozen=True, repr=False)
class AbbaBaab:
    a: str
    b: str


@dataclass(frozen=True, repr=False)
class CrossCoupledQuad:
    a: str
    b: str

    def __repr__(self) -> str:
        return f"CrossCoupledQuad({_quote(self.a)}, {_quote(self.b)})"


# Its count of rows is row_count, not rows, which is a tuple of rows
# wherever else it is a keyword or a field (group's, ringed's, Claimed's,
# Group's). Its __repr__ prints dummies= and dummy_rows= where they
# aren't 0, as describe prints a row's dummies=.
@dataclass(frozen=True, repr=False)
class CommonCentroid2d:
    members: tuple[str, ...]
    row_count: int = field(kw_only=True)  # rows of its fingers, two or more
    dummies: int = field(default=0, kw_only=True)  # step 8: at each row's ends
    dummy_rows: int = field(default=0, kw_only=True)  # step 8: above, and below


# A group's claim: one of the patterns, as a Row is one of the rows.
Claim = (
    Mirrored | Interdigitated | Abba | AbbaBaab | CrossCoupledQuad | CommonCentroid2d
)


# Step 7: what a pattern's helper returns, its rows and the pattern they
# claim. Only a group's rows take one: group reads it into the group's
# rows and claim, so no plan holds one. Not iterable.
@dataclass(frozen=True)
class Claimed:
    rows: tuple[Transistors | Dummies, ...]  # Dummies from step 8
    claim: Claim


@dataclass(frozen=True)
class Group(_Statement):
    name: str
    # From the top down. In a complete plan, rows only: validation and
    # to_proto refuse a CrossingPlace, as they refuse an open turning.
    rows: tuple[PartialRow, ...]
    extent: Extent = field(kw_only=True)
    ring: str = field(kw_only=True)  # "" for none, as in the proto
    columns: Columns = field(kw_only=True)
    claim: Claim | None = field(default=None, kw_only=True)


@dataclass(frozen=True)
class Beside(_Statement):
    parts: tuple[Row, ...]  # left to right


@dataclass(frozen=True)
class Dummies(_Statement):
    like: str
    sd: Sd | None = field(kw_only=True)  # None: open, only in a partial plan


# Step 2. Where the pair that `net` is in crosses the axis: in the channel
# where it stands among a partial plan's rows. Completing makes it the
# plan's Crossing, with that channel, and decides what it leaves None.
@dataclass(frozen=True)
class CrossingPlace(_Statement):
    net: str
    rising: str | None = field(kw_only=True)
    style: Style | None = field(kw_only=True)
    pins: Pins | None = field(kw_only=True)


# Transistors(..., sd: Sd | None): None, open, only in a partial plan.
# One keyword more each, defaulting to today's behaviour:
# Transistors(..., dummies: int = 0), matching_proposal's step 6;
# Crossing(..., channel: int = 0), step 2. Crossing's other fields stay
# required: a complete plan states every crossing in full.

Row = Taps | Transistors | Group | Beside | Dummies  # a row of a plan
# A partial plan is a tuple of these: rows, each turning open or stated,
# and from step 2 the places where pairs cross, which only it has.
PartialRow = Row | CrossingPlace
# What a block writes among its rows: a partial plan's row, or a row string.
Item = str | PartialRow


# The items (step 1 has tap, row and str). row, group and beside read
# their row strings at once, as layout.rows and layout.plan_rows do: each
# a Transistors, with sd open unless given.
def tap(net: str) -> Taps: ...
def row(names: str, *, sd: Sd | None = None) -> Transistors: ...
def crossing(
    net: str, *, rising: str | None = None, style: Style | None = None,
    pins: Pins | None = None,
) -> CrossingPlace: ...  # step 2
def beside(*parts: str | Transistors, sd: Sd | None = None) -> Beside: ...  # step 5
def dummies(like: str, *, sd: Sd | None = None) -> Dummies: ...  # step 8


# group, step 3: extent "own" if ring, else "shared"; claim, step 6; ring,
# step 9. Until step 7 it is one function, the first overload. From step 7
# a group states its claim once: by claim= beside rows written out, or by
# a Claimed, as its rows= or among them. A Claimed as rows= holds no tap
# rows, which a ring's first and last rows are, so it takes no ring= either.
@overload
def group(
    *, name: str, rows: tuple[Item, ...], extent: Extent | None = None,
    ring: str = "", columns: Columns = "any", claim: Claim | None = None,
) -> Group: ...
@overload
def group(
    *, name: str, rows: tuple[Item | Claimed, ...], extent: Extent | None = None,
    ring: str = "", columns: Columns = "any",
) -> Group: ...
@overload
def group(
    *, name: str, rows: Claimed, extent: Extent | None = None,
    columns: Columns = "any",
) -> Group: ...
```

`rows` is a `tuple`, not a `Sequence`, so that ty refuses
`rows=("M1 M2 | M2 M1")`, a string where a one-row tuple's comma was
forgotten, which as a `Sequence[str]` would be read a character at a
time. `beside`'s parts turn together: `sd=` states their turning, or
leaves it open, and a part given as `row(...)` with an `sd` of its own is
refused at once, as the parts' turning is the `Beside`'s. A group's
`rows` may be a `Claimed`, or hold one among its items (see
[The items](#the-items)); `Item` doesn't include it, so ty refuses one
among `layout.rows`'s items. `group`'s overloads have ty refuse a claim
stated twice: none takes `claim=` beside a `Claimed`, whether it is the
`rows=` or among the tuple's items. Nor does any take `ring=` beside a
`rows=` that is a `Claimed`, whose rows have no tap rows to be the ring's
first and last. So `group(name="pair", ring="vss",
rows=cross_coupled_quad("M1", "M2"))`, which reads as a ringed quad and
is the form most likely to be written, is refused where it is written,
not by validation later. A ringed group puts the helper's value between
its tap rows, or is `ringed(...)`, whose overloads, like `group`'s,
take no `claim=` beside a `Claimed` (see
[Helpers](#helpers-that-write-a-techniques-rows-and-arrangements-step-7-gate-open)).
A tuple's type doesn't count its `Claimed`s, so `group` refuses two in
one group itself, at once, at the group's line, as it refuses each of the
others in code that ty doesn't check. Its message for `ring=` beside a
`Claimed` names `ringed` and the tap rows around the helper's value. The
repository's ty, 0.0.84, resolves these overloads so (see
[the appendix](#appendix-the-probe)).

**Classes for patterns, `Literal`s for flags.** A pattern is a class,
never a string: `CrossCoupledQuad("M1", "M2")`, not
`"cross_coupled_quad"`. Each pattern has fields of its own (a quad's two
devices; a two-dimensional array's members, rows and dummies), a check of
its own and, from step 7, a helper, and the set grows with every
technique. As a class, Python and ty see it: ty checks each pattern's
fields, a misspelt pattern is an undefined name, and an editor goes from
a claim to the class, whose docstring says what its check measures. A
string carries no fields, so a pattern named by one needs a generic claim
to carry them, whose fields can only be what every pattern shares, the
devices (see [Rejected](#rejected)). The flags stay `Literal`s: `sd`,
`extent`, `columns`, and a crossing's `style` and `pins`. Each is a word
from a closed set of one or two, which changes only with the library's
contract, and has no fields and nothing to define beyond the word and
the field that takes it. ty checks a `Literal` as it checks a class
(`sd="upp"` is an error); the word reads as what it says at every row
(`sd="up"`, where an enum would be `sd=Sd.UP`); the plan's statements
take their choices as `Literal`s already (decisions.md, "A plan's Python
types are frozen dataclasses beside its proto"); and the proto writes
each as an enum. `Layout.arrange`'s `taps` (step 7) is a `Literal` too,
for the same checking and reading, though it is neither the plan's nor
the contract's: a keyword of a producer's helper, with no field in the
plan or in `Arrangement`, which changes with the helper.

The defaults need a reason, as rows_scaffolding.md makes every choice of
a producer a required keyword, so that a plan draws the same if a
generator's default changes.

- `dummies` and `channel` default to what every plan meant before them,
  which is the library's contract, so it can't change. The generator
  never sets `dummies`, and sets `channel` only to 0, for the crossings
  that no item places.
- A required keyword would make every `Transistors` and `Crossing` that
  blocks write today restate it.
- A claim draws nothing, so it isn't a choice of what is drawn.
  `CommonCentroid2d`'s `dummies` and `dummy_rows` default to none, as
  the proto's zero does.
- The new statements' choices (`extent`, `ring`, `columns`, `sd`, and a
  `CrossingPlace`'s `rising`, `style` and `pins`) are required keywords,
  as the old statements' are. The items' defaults (`group`'s, above) are
  the same contract's, and an open `sd` or a `crossing`'s `None` is no
  default: it is the generator's to decide, and stated in the plan it
  returns.

An open turning is `None` in the statement itself, rather than a type of
partial rows beside the plan's: one set of statements, which helpers,
blocks and the generator all write. `CrossingPlace` is the one statement
that only a partial plan has, and it isn't a second form of a row: it
states where a crossing is by where it stands, which only rows being
written have, and completing makes it the `Crossing` that a complete plan
states, with its channel. A `Group` holds `PartialRow`s so that a
crossing can be placed between a group's rows; validation and `to_proto`
refuse a place left in a plan to draw, as they refuse an open turning.
The library's stages read turnings and crossings only from a plan that
validation has passed, whose turnings are stated and whose crossings are
in `crossings`.

`RowsPlan` keeps its fields and gains:

| Method | What it does |
|---|---|
| `cell_rows()` | The cell's rows, from the top down: the plan's rows with each group's rows in their places. Each `Beside` is one row. |
| `group(name)` | The group named `name`. |
| `row_of(name, k=0)` | The number of the group's `k`th row among the cell's rows. Channel k is above the cell's row k, so `plan.row_of("pair", 1)` is also the channel above the pair's second row. |
| `group_rows(name, first, last, *, extent, ring, columns)` | The cell's rows `first` to `last` put in a new group. They must be neighbours in one list of the plan (no group cut in two). Wrapping adds no row, so the channels stay as they are. |
| `with_group(name, *, extent=, ring=, columns=, claim=)` | The group's attachments changed: a keyword left out leaves its attachment as it is, `ring=""` removes the ring and `claim=None` the claim. |
| `with_row(row, *, sd)` | As today, `row` numbering the cell's rows. A `Beside`'s parts turn together. |
| `crossing(net, *, ..., channel=None)` | As today, with the channel (step 2). |

Each fails at once if it names a group, row or channel that the plan
doesn't have, as the edits do today.

**Paths and messages.**

- Problems name statements by their paths in the tree: `rows[4]` (a
  group), `rows[4].rows[1]`, `rows[6].parts[1]`. `plan._PATH` and
  `_statement` learn nested paths.
- A message adds the cell's row where it differs from the path:
  `rows[4].rows[1] (the cell's row 5)`.
- Channels are named by the cell's rows, as today, and say which group
  they are in: `channels[6] (between tap("tail") and "M1 M2 | M1 M2", in
  pair_well)`.

**`describe`** prints rows as the items write them (from step 1; see
[Listing a plan](#listing-a-plan)), groups nested, each row with its path
and, if it differs, its cell row, and its listing evaluates back to the
plan. `channel=` and `dummies=` are printed only where they aren't 0.
plan_test's walks of the descriptor, the dataclasses and the `Literal`s
cover the new fields and values, as they cover every field today, and
from step 6 every pattern's class against its message in `Claim`'s
`oneof`, so that a pattern added to only one of them fails.

`layout.py` re-exports the items as their steps bring them, `Item`,
`PartialRow`, `CrossingPlace`, `Group`, `Beside`, `Dummies`, `Extent`,
`Columns`, `Claim` and the patterns' classes, `Claimed`, and the helpers
and `Arrangement` below.

**`DrawnRows`** gains `groups: Mapping[str, Rect]`, each group's region
as drawn. For a shared group that is its rows across the cell. A block
can draw beside a group as it draws beside the rows today.

**Relations, not positions.** A group says which rows belong together and
what attaches to them. Its region, its ring's place and its wells' edges
come from the rules at each size and on each PDK, as everything else
does (rows_scaffolding.md, "Relations, not positions").

### Helpers that write a technique's rows, and arrangements (step 7, gate open)

A technique's name is a helper that returns its rows and the pattern
they claim, as one value, a `Claimed`. Helpers are producers, like the
generator; the library never expands a pattern. They live in
`ic/ledare/layout/rows/patterns.py`, and `layout.py` re-exports them.

The helper's call is the statement of both, rows and claim:

```python
group(name="pair", rows=cross_coupled_quad("M1", "M2"))
```

is a group whose rows are the quad's two and whose claim is
`CrossCoupledQuad("M1", "M2")`, with no `claim=` written. A ringed group
puts the helper's value between its ring's tap rows,
`rows=(tap("vss"), cross_coupled_quad("M1", "M2"), tap("vss"))`, or is
`ringed(name="pair", net="vss", rows=cross_coupled_quad("M1", "M2"))`,
which adds them; `ring=` beside the helper's value alone, which has no
tap rows, is no call that `group`'s overloads take. The helper knows the
pattern it wrote, so its rows and its claim can't disagree, and the
claim can't be left off by mistake: a `Claimed` goes only where a group
takes its claim, and a block that wants the rows alone writes `.rows`.
Rows that a block writes by hand, before step 7 or where a helper's rows
won't do (the folded cascode's quad, with its inputs crossing between
its rows), state the pattern by its class,
`claim=CrossCoupledQuad("M1", "M2")`. Either way the check from the cell
verifies the claim, whoever wrote the rows; `Layout.arrange`, below,
calls the helpers.

With `sd` left out, a helper's rows' turning is open, and the generator's
search turns them, as it turned the low-offset OTA's input quad's two
rows alike (`ic/blocks/ota/README.md`, "sources and drains down" on
both). With `sd`, the helper turns its rows by one rule: the top row as
`sd` says, and each row the other way from the row that is its point
image about the array's centre (a row that is its own point image, the
middle one of an odd number, as `sd` says). The array turned half a turn
is then itself, each member's straps and the channels that its fingers
face included, as its fingers are. It is how the generator's search
turned the mirror bank's array. The turning is a routing choice that no
claim depends on, so a block or an agent needn't make it.

```python
# a b | a b over b a | b a, claiming CrossCoupledQuad(a, b)
def cross_coupled_quad(a: str, b: str, *, sd: Sd | None = None) -> Claimed: ...

# a b b a | b a a b, claiming AbbaBaab(a, b)
def abba_baab(a: str, b: str, *, sd: Sd | None = None) -> Claimed: ...

# Each member's units in pairs about the array's centre, in `row_count`
# rows, claiming CommonCentroid2d(tuple(units), row_count=row_count).
def common_centroid_2d(
    units: Mapping[str, int], *, row_count: int, sd: Sd | None = None
) -> Claimed: ...


# `rows` in a group named `name`, own and ringed on `net`, between
# tap(net) rows, its claim taken as group takes it. Keywords only, as
# group's are. Overloaded as group is, so that a claim is stated once: by
# claim= beside rows written out, or by a Claimed, which here may be the
# rows= itself, as ringed adds the tap rows that a ring needs.
@overload
def ringed(
    *, name: str, net: str, rows: tuple[Item, ...], claim: Claim | None = None
) -> Group: ...
@overload
def ringed(
    *, name: str, net: str, rows: tuple[Item | Claimed, ...] | Claimed
) -> Group: ...
```

Step 8 gives the first three `dummies: int = 0`, dummy fingers at each
end of every row, and `common_centroid_2d` also `dummy_rows: int = 0`
and `like: str = ""`, the device whose fingers the dummy rows copy. The
defaults are what the helpers wrote before step 8.
`common_centroid_2d`'s claim states its `dummies` and `dummy_rows`, so
that its check holds the array to them.

So a helper takes its pattern's fields and what drawing the rows needs
besides: `sd`, which no claim depends on; a two-dimensional array's
units, of which its claim keeps the members; and `like`.

`common_centroid_2d` deals the members' units in pairs about the array's
centre, ring by ring outward, each to the member furthest behind its
share, as the capacitor array places its units (decisions.md, "The
capacitor array is a common-centroid grid"). This is a proposed dealing
rule: transistor neighbours must also be able to share diffusion, as the
DAC's internal-edge example shows. Its tests must check the drawn
channels, not only the dealt names (see
[DAC requirements](#dac-requirements-for-steps-6-to-8)). It keeps each declared
mirrored pair at mirrored places. So the members' centroids coincide,
which is what its claim says. Their second moments are equal only where
the units allow it, which the claim doesn't ask: no dealing gives the
mirror bank's 2 : 2 : 2 : 4 : 8 units equal moments. M0, M1 and M2 have
one pair of units each, at places that are each other's point images
about the centre, and of the array's 6 × 3 places at most two such
pairs are at the same distances from it along x and along y. So one of
the three is at least a place further out or further in than another
along x or along y, and its second moment along that axis differs by a
place's pitch squared or more: far outside dispersion's 5 % of the
group's mean squared distance (matching_proposal measures the bank
failing it). Equal moments are the precise level's rule, not the
pattern's.

A block offers the choice in its parameters as an `Arrangement`, in
`ic/ledare/layout/rows/patterns.proto`, the package of the code that owns
it:

```proto
import "ic/ledare/layout/rows/plan.proto";

// How a group's devices are arranged, for a block to offer in its
// parameters; Layout.arrange writes the group.
message Arrangement {
  // The pattern, one of those that a helper writes, as a message of what
  // it alone takes; the devices are the block's, which it gives to
  // Layout.arrange. Layout.arrange refuses an arrangement without one.
  oneof pattern {
    CrossCoupledQuad cross_coupled_quad = 1;
    AbbaBaab abba_baab = 2;
    CommonCentroid2d common_centroid_2d = 3;
  }
  // Step 8: dummy fingers at each end of every row of the array.
  uint32 dummies = 4;
  Ring ring = 5;
  // Unset, as group() infers it: OWN with a ring, SHARED without.
  // Layout.arrange refuses SHARED with a ring.
  ledare.RowsPlan.Group.Extent extent = 6;
  // Unset, ANY, as group()'s default.
  ledare.RowsPlan.Group.Columns columns = 7;
  // The top row's turning, by the helpers' rule. Unset (SD_UNSPECIFIED),
  // the group's turnings are open, for the generator's search: unlike the
  // plan's, an arrangement's unset turning has a meaning.
  ledare.RowsPlan.Sd sd = 8;

  // Two devices, `a b | a b` over `b a | b a`.
  message CrossCoupledQuad {}

  // Two devices, `a b b a | b a a b`.
  message AbbaBaab {}

  message CommonCentroid2d {
    // Rows of the array, two or more.
    uint32 row_count = 1;
    // Step 8: rows of dummies above the array, and as many below.
    uint32 dummy_rows = 2;
  }

  enum Ring {
    RING_UNSPECIFIED = 0;
    NONE = 1;
    // On the members' bulk, outside wells: for NMOS members.
    SUBSTRATE = 2;
    // On the members' bulk, in their well: for PMOS members.
    WELL = 3;
    // A well ring, and a substrate ring around it: for PMOS members.
    WELL_AND_SUBSTRATE = 4;
  }
}
```

Unlike the plan's, an arrangement's unset extent and columns have a
meaning, as its unset turning has: what `group()` gives without them, so
that an arrangement and the items follow one rule for the same
attachments. A pattern is no enum value here either: each is a message,
with the fields that it alone takes, as in the plan's `Claim`, so that a
two-dimensional array's rows are its own and not a field that every other
pattern leaves unset. So `pattern` is a second list of patterns, those
that have helpers, beside `Claim`'s; a test of step 7 keeps it in step
with the helpers and with `Claim`, as plan_test keeps `Claim`'s classes
and messages. In a parameter file:

```textproto
pair { cross_coupled_quad {} dummies: 1 ring: SUBSTRATE columns: CLEAR }
array { common_centroid_2d { row_count: 4 dummy_rows: 1 } dummies: 1 ring: SUBSTRATE }
```

`Layout.arrange(name, members, arrangement, *, taps) -> Group`, with the
members a tuple of names (a quad's or ABBA BAAB's two, `a` and `b`, or a
two-dimensional array's members), reads what the schematic says and
calls the pattern's helper, whose `Claimed` gives the group its rows and
its claim. It takes the members' units from their fingers, the ring's
net from their bulk (and the substrate's for an outer ring), the
mirrored pairs from `Symmetric` and `Mirrored` in `intents=`, and from step 8 the
dummy rows' `like`, which an `Arrangement` doesn't hold: the first of
the members, whose fingers' width and length the dummy rows copy. It
draws nothing, and its group, with the claim, is an item like any other.

- **Tap rows.** A ring's first and last rows are tap rows of its net.
  Without a ring, `taps` (`"above"`, `"below"`, `"both"` or `"none"`)
  says which tap rows of the members' bulk the group has, as rows that
  share. So `ring: NONE` gives the rows that a picture of the array
  would, its tap rows where the block wants them.
- **Names.** `WELL_AND_SUBSTRATE` gives two groups: the array ringed on
  the members' bulk, named `<name>_well` and holding the claim, and
  around it a group named `<name>`, ringed on the substrate's net, as the
  folded cascode's example above names them.
- **Turning.** With `sd` set, the group as the helpers turn it; unset,
  its rows' turnings open.

The block puts the group among its rows. The low-offset OTA, with its
load and its pair each an arrangement:

```python
layout.rows(
    layout.arrange("load", ("M3", "M4"), p.load, taps="both"),
    layout.arrange("pair", ("M1", "M2"), p.pair, taps="above"),
    "M5 M6 | M6 M5",
    # A ring's bottom row reaches the tail; without one, the cell's does.
    *((tap("vss"),) if p.pair.ring == Arrangement.NONE else ()),
)
```

With `cross_coupled_quad {} ring: NONE`, the extent and columns
unset (`SHARED` and `ANY`), and `sd` unset for both, these are today's
picture's rows, turned by the same search, so the shapes and pins are
today's. Only the description gains the two groups' lines, and with it
the golden entries' description hashes. With `ring: WELL` for the load
and `ring: SUBSTRATE` for the pair, the load's tap rows are its ring's,
and the pair's ring has a new bottom row between the pair and the tail,
in place of the cell's bottom tap row.

So an agent, or a sweep, varies an arrangement by its names and numbers,
and the matching test says whether it meets the matched group's level.
A helper's expansion is a producer's heuristic, outside the library's
contract. A change to one moves every block that uses it, which the
golden hashes show.

## The generator, the validator and the library

### The generator

- **Reading the items.** `plan_rows` reads the items into a partial
  plan, a `tuple[PartialRow, ...]`: each bare string into a
  `Transistors` with its turning open, and the other items as they were
  made (`group` and `beside` have read the bare strings they hold). A row
  string's errors are raised there, or by `row`, `group` or `beside`
  itself, before anything is planned.
- **Places.** From step 2, `complete` numbers the cell's rows through the
  partial plan's tree and makes each `CrossingPlace` the plan's
  `Crossing` in the channel where it stands: after k of the cell's rows,
  in a group or not, channel k. The higher of two places in one channel
  crosses above the other. The places then leave the rows, so that every
  group of the plan it returns holds rows only.
- **Turning.** The ways to turn the rows are over the open rows of
  transistors, a `Beside` counting as one row whose parts turn together,
  and from step 8 the open rows of dummies; a stated row is kept as it
  is. So the 256 tries and the limit of 12 rows count the open rows, and
  grouping adds no way to the search.
- **The rest.** Twins, the crossings that no item places (in channel 0),
  the columns' order and the channels' track orders are found for each
  way as today, over the cell's rows and channels, and a placed
  crossing's channel and what else it states are kept, as `plan_way`
  keeps the crossings that the tests give it today. So grouping alone
  changes no decision, and items without a stated turning or crossing
  give today's plan of the same rows, object for object.
- **Completing** (step 1). This is the item of rows_scaffolding.md's
  "Later" by that name: the search's loop body, without the search, for
  the rows whose turning is stated.
  - `generating.complete(tech, rows: Sequence[PartialRow], devices,
    ports) -> RowsPlan` takes the partial plan and decides what it leaves
    open.
  - `generate(picture)` stays, for the tests: `complete` of the
    picture's rows, every turning open.
  - The errors that the generator raises for a picture today (bulks and
    taps, ports, straps that can't be ordered) it raises for the items,
    with their lines where a picture's have `line 4`.

### The validator

New rules, each in the stage whose rules it assumes. Each waits within
its stage for the checks it relies on, as the taps wait for the devices
today. The rows stage checks the taps' reach on the statements alone,
and the rows are planned and built only once it has found nothing
(`validating._validated`). So the taps' coverage in x, which needs the
rows' extents, is checked then, on the built rows, before the twins and
crossings ("rows, built" below).

| Stage | Rule | Example |
|---|---|---|
| rows | Every turning stated, and from step 2 no crossing's place left: a plan to draw is complete (step 1) | `ota_layout.py:27: rows[2]: row("M1 \| M2"): its turning is open; layout.plan_rows completes a partial plan, and layout.rows(plan) draws a complete one`; `rows[4].rows[3]: crossing("inp"): a crossing's place is a partial plan's; layout.plan_rows makes it a Crossing with its channel` |
| rows | Group names are unique, of letters, digits and `_`; a group holds a row of transistors, directly or in a group inside it | `ota_low_offset_layout.py:31: rows[9]: group(name="pair", ...): two groups are named pair; name each once` |
| rows | A ring: its group's extent own; its first and last rows `Taps` of its net, with at least one row between; its net, as a tap row's, the bulk of NMOS rows (a substrate ring) or of PMOS rows (a well ring), so that its kind follows from its net, as a tap row's does | `ota_low_offset_layout.py:30: rows[4]: group(name="pair", ring="vss", ...): its last row is row("M2 M1 \| M2 M1", sd="up"), not tap("vss"); a ring's first and last rows are tap rows of its net` |
| rows | An own group's well is its own: between its rows in a well and any row in a well outside it, a row outside wells, as rows on different bulk nets need today | `rows[8]: group(name="pair_well", extent="own", ...): its first row is in a well, as is the row above it, rows[7]; an own group's well is apart from others, so put a row that isn't in a well between them` |
| rows, built | Taps reach a row (today's rule: the bulk's tap row, with no well between for NMOS, in its well for PMOS) only if the tap covers the row's diffusion in x. Once the rows are built, validation knows their extents and the groups' regions | `rows[12] (the cell's row 15): row("M5 M6 \| M6 M5", sd="down"): the tap("vss") rows of group pair reach -9.84 to 9.84 um, short of this row's -12.40 to 12.40 um; add a tap row across the cell, or put the row in the group` |
| rows | A `Beside`: two parts or more, each a row of transistors, all of one polarity and one bulk, turned alike, at most one of them mirrored; and none in an own group, whose region, ring and well are centred on the axis (a part off the axis inside a ring is a group beside a group, Later) | `rows[2]: beside(...): parts[0] and parts[2] are mirrored; at most one part has an axis` |
| rows | No device of a declared symmetric or mirrored pair, and no net that the mirrored rows give an image other than itself, in a part off the axis: its image would have nothing there (`Layout._check_pairs` too) | `rows[2].parts[1]: row("M8", sd="up"): the schematic mirrors M8 with M7, and a part off the axis has no image; put both in the mirrored part` |
| rows | A claim's devices (its `a` and `b`, or its members, two or more) are core MOSFETs in its group's rows, none named twice; a `CommonCentroid2d`'s `row_count` two or more | `rows[4]: group(name="pair", ..., claim=CrossCoupledQuad("M1", "M5")): the claim names M5, which isn't in the group` |
| crossings | A crossing's channel is one of the plan's; the pair's sides have columns that reach it, as they reach channel 0 today; the crossings are listed from the lowest up, a crossing in a lower channel before any in a higher one | `crossings[0]: Crossing("inn", "inp", ..., channel=17): the plan has channels 0 to 16` |
| columns | A column that joins a rail of an own group's tap row stands over that rail, and there is room for it there; no column of a net that isn't a clear group's crosses its span, and there is room beside it | `columns[3] vss: its column joins group pair's rails, -9.84 to 9.84 um, and no free x is left there` |
| channels | In a crossing's channel other than 0, no strap from the row above, and none from below to the rail of a tap row above, within the crossing's middle tracks and steps, which aren't mirror images | `channels[6] (...): a strap of tail from "M1 M2 \| M1 M2" above passes the crossing of inn and inp at x = 0.31 um; cross them in another channel` |

The claim's pattern isn't validation's to check. The check from the cell
does that, below, so that it holds for whatever drew the rows.

### The library

These rules join the contract (layout.md, "What the library decides").
Like the rules there, they change only for a DRC fix, a new PDK or a bug.

1. **The cell's rows.** A group's rows are in their places. Each part of
   a `Beside` is drawn as a row of its own (`building.build_mos`), and
   the parts stand level, as the places of one row do. The mirrored
   part is centred on the axis, and the parts on each side of it go
   outward from it. With none mirrored, the parts are centred together.
   Each part is as close to its neighbour as the rules between their
   shapes allow: the computation that `side_by_side` uses
   (`layout._clearance`), moved where the rows can use it.
2. **A group's span, region and inside.**
   - A group's span covers its rows in y, and in x from the leftmost to
     the rightmost diffusion of its rows of transistors and the regions
     of own groups inside it, out to its ring's outer edges if it has
     one.
   - A shared group's region is its rows across the cell.
   - An own group's region is its span, and its inside is its region
     less its ring's sides: its region, if it has no ring. Validation
     keeps parts off the axis out of own groups, so their rows are
     centred on the axis as every row is, and the region is too.
3. **Taps, implants and wells.** Each is drawn across an extent in x,
   past it by its enclosure, as today's are across the cell's.
   - Rows outside own groups get them across the cell, as today.
   - A row in an own group gets them from the innermost own group it is
     in. A tap row on that group's ring's net (the ring's top and bottom,
     and its rungs) gets its tap, rail and implant across the group's
     region. Every other row gets its implant, and a tap row its tap and
     rail, across the group's inside, so that no row's implant covers the
     ring's sides: the rows' implants meet each side's implant halfway
     between the edges they must reach, as runs of rows meet above and
     below.
   - Runs of rows of one implant, or in one well, are drawn per extent,
     meeting the runs above and below halfway, as they do today.
   - An own group's well spans its region if its ring is a well ring,
     enclosing the ring's tap by the well's enclosure of tap; otherwise
     its inside, enclosing its rows' diffusion.
4. **Rings.** A ring's top and bottom are the group's first and last
   rows, tap rows across its region. Its sides:
   - each is a vertical strip of tap of the ring's kind, from the top row
     to the bottom one, with its implant around it by the implant's
     enclosure of tap, contacted along its length, with rails on the
     strap layers up to `m1`, joined to the top and bottom rails;
   - each stands as far from the rows' diffusion as the rules between
     diffusion, tap and their implants need, its implant meeting the
     rows' (rule 3);
   - a well ring is in the group's well;
   - a substrate ring around a well stands its distance from the well's
     edge.

   A tap row of the ring's net between its first and last rows spans the
   region too, joining the sides as a rung.
5. **Rails and columns.**
   - An own group's tap rows span only its region, or its inside
     (rule 3).
   - A column that joins one of their rails is placed over it: the
     search for its x is bounded to the rail, less half a via's pad.
   - A terminal that faces a tap row's rail on its net straps straight
     to it only within the rail's x, less half a via's pad. Beyond a
     narrowed rail (a row wider than an island, beside its tap row) it
     goes to its channel's track and its net's column, as a terminal of
     another net does. Today every rail spans the cell, so every such
     terminal is within it.
   - A clear group's span is taken, for the columns of nets that aren't
     the group's, wherever their extents meet its rows.
6. **Taps' reach.** A tap row reaches a row of transistors as today, and
   only if its tap covers the row's diffusion in x. The distance stays a
   distance in y, which is the true distance where the tap covers the
   row. A ring's sides don't count, until there is a distance in two
   dimensions.
7. **Nets of parts off the axis.** A terminal counts here only if it
   goes to a channel's track; one that straps straight to a tap row's
   rail (rule 5) needs no column.
   - The nets of tap rows, the supplies and bulks, keep today's columns:
     on the axis or a mirrored pair, placed by their terminals in the
     mirrored rows and their rails, so that their pins stay where they
     are and the mirrored pairs see them alike. Their terminals in a part
     off the axis reach those columns by tracks that reach equally far
     on both sides of the axis, as below.
   - Any other net that is its own image in the mirrored rows and also
     has terminals in a part off the axis (a bias net that the core's
     gates share with a diode beside them) is routed as a lost net
     without a twin is today. Its tracks reach equally far on both sides
     of the axis (`routing._lost_tracks`), so that the nets with images
     beside them see the same on both sides. Its column goes by its
     terminals in the parts off the axis, so that it stands beside them,
     outside the core's mirrored columns, rather than through the core.
   - A net whose terminals are all in parts off the axis has no image and
     isn't centred. Its column goes by its terminals, as a lost net's
     does, and its tracks span their own reach, as a track balanced
     across the axis would be as long as the core is wide.
   - Open (!58/1): a net that is a twin in the mirrored rows and also has
     terminals in a part off the axis, such as a mirror load's output,
     the Miller OTA's `y` (its twin `x` is the load's gates' net), with
     the second stage's gate and the nulling resistor's head beside the
     core. Its column is its twin's mirror image, so it can't go by its
     terminals off the axis as the cases above do: either it stays beside
     the axis and a track joins it to the part across half the core, as
     the Miller OTA's wire does today (!58/2), or it goes beside the part
     and its twin's column loses its image. The design against the Miller
     OTA chooses, and measures what each costs.

   (Today a net only in rows that aren't mirrored is taken for its own
   image, with columns on the axis or in pairs either side
   (`mirroring`'s docstring); that stays so for whole rows.)
8. **Crossings** go above the other tracks of the crossing's channel.
   `routing.segments` gives a split net's sides the plan's channel as a
   place where it gives `len(rows)` today; `channel_extents` gives the `X`
   tracks that channel, and `routed` puts the crossings there.

### In the code

- **The items (step 1):** `tap`, `row`, the reading of a row string and
  of bare strings, `Item`, `PartialRow` and an open `Transistors.sd` in
  `plan.py`; statements' `__repr__` and `describe` in the items' form,
  `pictured` naming a tap row `tap("vdd")`; bare strings' sources, a
  third form of `Source`, and `_caller` skipping `ic.ledare.layout.layout`
  as well as the rows package. The engine's messages that name a tap row
  (`taps.py`, `planning.py`, `validating.py`) in the items' form.
  `generating.complete`, with `draft` taking a partial plan's rows and
  `orientations` the open ones. `Layout.rows(*items)` and
  `Layout.plan_rows(*items)`, which check the items' mirrored pairs
  before completing them, as they check a picture's today. `picture.py`
  and `testing.rows_of` for the tests only. Every block's `*_layout.py`,
  `known_failure_test/unfinished.py`, and layout.md's "Rows" and
  "Plans", writing_a_block.md and `rows/__init__.py`'s docstring.
  decisions.md's "Transistors are drawn in rows, from a picture",
  amended by step 1's entry. CLAUDE.md's note on writing a layout says "a
  picture of rows", which the items still are, and stays the user's to
  change.
- **`plan.py`:** the types, conversion, `describe`, the edits, and nested
  paths. The code that walks a plan's rows today walks
  `plan.cell_rows()` instead: in `generating`, `validating`, `testing`
  and `plan.py` itself, the stages that take the rows from them, and
  `Layout._rows_ports` and `_check_pairs`.
- **`planning`:** `MosRow` and `TapRow` gain their innermost own group's
  name, for the stages that need a row's extent.
- **Spans, regions and insides:** a function of the built rows,
  computed in `validating` (which builds the rows, so that reach can be
  checked) and passed on, as the rows and their routing are.
- **Extents:** `stacking.implants_and_wells` and `drawing._widen_taps`
  take each row's extent instead of one `left` and `right`, and the
  implants of rings' sides. With every extent the cell's, they compute
  today's shapes in today's order.
- **Rings:** `rings.py` draws a ring's sides with a new
  `mos.tap_column`, a vertical tap from `_strap_stack(vertical=True)`.
- **Reach and columns:** `taps.reaching` checks coverage in x;
  `routing._ends` sends a terminal to a rail only within the rail's x;
  `routing.place_columns` takes each column's bounds and the clear
  groups' spans.
- **Parts (step 5):** `building` composes a row of the cell from its
  parts into one `mos.Row` (shapes, terminals, and `bottom`, `top` and
  `active` over all of them), so that `routing`, `stacking` and `wiring`
  still see one row per row of the cell. That works because the space
  between rows doesn't depend on x, and because one polarity per row
  keeps `mos.Row.kind` single. `mirroring.images` maps the mirrored
  part's devices only.
- **The description:** `drawing._describe` lists groups only in plans
  that have them: a line per group, with its extent, ring and region.
- **The plans drawn (step 4):** `Layout` keeps the plans that it drew,
  beside what `drawn` and `describe` report, and the layout that
  `LayoutGenerator.draw` returns carries them, so that the checks from
  the cell check the groups of the plans that the block's layout drew. A
  block placed in another comes back from its cache as a cell only, so
  its groups are checked in its own block's tests: where it is placed
  moves none of its fingers relative to the others.

## Routing within and between groups

There is one routing, so there is nothing new between groups.

- **Within a group.**
  - Its channels are the cell's channels between its rows, and its
    straps, tracks and columns are as today.
  - Inside a ring, a channel is inside the ring over the group's inside,
    and continues outside it.
  - Straps go from terminals to tracks over the inside, so they never
    meet a ring's side.
  - Tracks pass over the sides on `m2`, and columns pass over them on
    `m3`, as they cross tap rows today.
- **Between groups one above the other.** The channel between one group's
  last row (often its ring's bottom) and the next row is an ordinary
  channel. A net in both groups has tracks there and a column, and its
  columns cross the groups between, as they cross rows today.
- **Between the parts of a row.**
  - The channels above and below are the cell's.
  - A net with terminals in two parts gets one track across both, and no
    column if that is its only place.
  - Tracks of different parts that don't overlap share indices
    (`pack_tracks` packs by overlap), so a channel is as tall as its
    busiest part needs, not as the parts' needs added up.
- **Columns.** One order, across the cell, as now. `place_columns` gains
  the rails' bounds and the clear groups' spans.

What a group gives up, by having no routing of its own:

- its nets' tracks and columns pass out over its ring;
- other nets' columns cross it unless it is clear;
- it can't have a row pitch or an axis of its own.

[Later](#later) says what would bring routing apart back.

## Pins, symmetry and crossings

- **Pins.**
  - As !49 draws them. A port's pin is its column, over the cell's height
    or, as the plan's `Port` states, from what it joins to the edge where
    the schematic says that a parent joins the port, passing over islands
    and rings at its x; a parent's `connect` joins pins on `m4` where they
    overlap (layout.md, "Pins and the edges a parent joins").
  - A pin that reaches only its edge crosses no group beyond what its
    column joins. The StrongARM's outputs' pins, reaching the top from
    the NMOS latch's drains, no longer cross its input pair, whose gates
    have 12.5 rather than 16.7 % of their area under other nets' metal on
    SKY130 (its README, "Matching"); the clock's and `vdd`'s columns,
    whose pins span the cell, still cross it.
  - A clear group keeps the other ports' pins that would cross it beside
    its span, whatever their reach: rule 5 takes its span only where a
    column's extent meets its rows, so a pin that stops short of them
    stands where it would without the group. `connect` needs no change.
    It costs width instead.
  - It takes the place of matching_proposal's step 7, gates clear of
    columns as a row's option, which also asked for a plan statement for
    which ports' columns are full-height pins: !49's `Port` is that
    statement now. There is one keep-out, on a group: step 10 is built
    (!69), and matching_proposal's step 7 isn't, as its text says.
    Its columns over a row's sources and drains, between the gates, are a
    refinement of rule 5 for when a block's width asks for it.
- **The axis.** One per cell, at x = 0.
  - Every group is centred on it, and mirrored rows in any group mirror
    about it. An own group of mirrored rows is its own mirror image,
    ring and well included, by rules 2 to 4.
  - The mirror map is over the cell's rows and the mirrored parts.
  - A part off the axis has no image: a device on one side only breaks
    the symmetry of what is near it. Rule 7 keeps the nets with images
    from seeing it on one side only, where it can, and keeps the
    supplies' and bulks' columns, their pins among them, centred as they
    are today; the validation rule keeps the nets with images' own
    terminals out of such parts. What remains is
    for the symmetry test to measure. A lost net's column beside one net
    of a mirrored pair and not the other has cost 25 times the test's
    tolerance (layout.md, `no_twins`), so step 5's cases measure how far
    from the core's mirrored pairs a part off the axis must stand.
- **Crossings.**
  - By default in channel 0, above the top row, as today. With
    `Crossing.channel`, in the plan's channel, which a block states with
    a `crossing` item where the pair is to cross, or with the edit
    `plan.crossing(net, channel=)`: in the folded cascode's example
    above, `crossing("inp")` between the input quad's rows.
  - That answers the crossing-channel findings (!33/1, !33/3, !34/4,
    !36/1, !40/1). In the double tail, its wanted quad, whose nets cross
    above the latch, makes the cell 16.2 × 42.0 µm rather than a plain
    pair's 12.3 × 29.6 µm, and its decisions take 751 rather than 646 ps
    after layout (!36/1). In the mirror bank, a scratch copy that crossed
    its unit outputs in the channel between the middle rows took 1.3 fF
    (14 %) off each and was 0.15 µm taller (!34/4). The folded cascode's
    folding nodes' columns run 28.3 and 43.2 µm above their highest
    terminals to reach channel 0, about 5.8 fF of the 10.7 fF that its
    quads cost each (!40/1).
  - decisions.md put crossings above the rows because a crossing between
    a quad's rows pushed the upper row 21.85 µm from its tap on GF180MCU
    (20 µm allowed), and because one between the quad and the loads
    coupled the outputs more (1.6 rather than 0.9 fF). The taps' distance
    check still catches a row pushed out of reach, and a tap row next to
    the quad (or a ring, once step 9 is in) brings it back. So the
    channel is a plan option that a block chooses and a sweep measures,
    and channel 0 stays the generator's.

## What each technique becomes

In the order the steps bring them, now and then gated. For each: the
statement, the rule, the check from the drawn cell, and what rewards it,
as !45 asks, and what it waits for if it is gated.

**A crossing in a channel of its own: step 2, built (!56).**

- *Statement:* a `crossing("inp")` item where the pair is to cross, or
  `Crossing(..., channel=k)`.
- *Rule:* the library's rule 8.
- *Check from the cell:* the pair's `m2` crossing at x = 0 lies in the
  stated channel, between its rows (`techniques.misplaced`, which
  `finish` runs).
- *Reward and measure:* the spec after layout, through the wiring it
  saves, and extraction for the wiring itself: the double tail's decision
  time and kickback, the folded cascode's folding nodes and phase margin,
  the mirror bank's unit outputs (above).

**A well only as wide as its rows (!40/3): steps 3 and 4, now.**

- *Statement:* `group(name="pair_well", extent="own", rows=(...))`
  around the well's rows.
- *Rule:* the library's rules 2 and 3.
- *Check from the cell:* the n-well over the group's PMOS diffusion
  reaches no further past it than its enclosure (and its well ring's),
  measured from the cell's shapes as the probe measures wells; of the
  fingers that matching_proposal's step 2 recognises (`fingers.py`), no
  other device's is in it; and matching_proposal's well-edge rule, for a
  group that is matched. As wide as its rows, the folded cascode's pair
  would have its end fingers 0.43 µm from the well's edge on GF180MCU
  (!40/3), where they are 7.95 µm inside it today.
- *Measure:* area: each well's area against its rows', which the probe
  takes from the drawn cell; in 11 of the 13 layouts with wells, a well
  as wide as its rows would be 32 to 86 % narrower. On a signal net,
  also the well's capacitance, through the post-layout spec: for the
  folded cascode about 26 fF of `tail`'s 68.4 fF to the substrate; all of
  `tail`'s wiring is worth 0.28° of phase margin there (!40/3). For a
  well on a supply, the area only, as its capacitance costs the circuit
  nothing; and the cell's own area changes only once rows beside rows
  can use what a narrower well leaves.
- *What it costs:* the well's edges come nearer the devices (above), and
  its tap rows no longer shield the rows above them from those below
  beyond its width. decisions.md ("Taps are rows of the picture") gives
  that shielding as a reason for tap rows across the cell, and
  layout_coverage.md's Shielding row repeats it. A tap row across the
  cell between an aggressor's row and a victim's collects the surface
  current of the substrate between them; cut to an island's width, it
  lets that current pass around the island's ends. A ring keeps a shield
  all around the island, and a bare own extent keeps none past its
  ends. In the folded cascode's example above, the `tap("vss")` below the
  input pair, which spans the cell today and which !40/3 counts on when
  it finds the narrower well's tap row worth little as a shield, becomes
  the pair ring's bottom row: the ring shields the pair on every side,
  but past the ring's ends the lower sink row above it, which sets the
  cell's width, no longer has a tap row between it and the rows below.
  Without the ring (step 9 is gated), the folded cascode's own well
  narrows with its `tap("tail")` row, and the `tap("vss")` rows outside
  the group still span the cell, so the shield that !40/3 counts on
  stays. Nothing measures this shielding: Magic's substrate is no model
  of it (!34/1). So step 4's decision records that the shielding reason
  holds for rows outside own groups, and that a block that makes a group
  own trades it for the well's width, or keeps it with a ring.
- *What the probe says:* every well of the merged blocks is on `vdd`, so
  none of them gains anything but the wells' area.
- *Why it comes now, though it buys little:* its measure exists, unlike
  rings' (step 9). Extraction gives a well's capacitance on its net, the
  spec after layout what that costs, and the drawn cell the well's area.
  What the measure finds in the merged blocks is small: wells' area,
  which no spec limits and which narrows no cell before step 5, and on
  the one signal net, `tail`, about 26 fF, where all of `tail`'s wiring
  is worth 0.28° of phase margin (0.59° on SKY130; the folded cascode's
  README, finding 3: "Here `tail` hardly matters"). So own extent comes
  as concepts.md lets a technique come in: unused, for blocks to choose
  by hand and a sweep to compare. A search has nothing to choose it for
  until a spec rewards it: a block whose well is on a signal net that its
  spec sees, or a spec that limits area, with step 5 to use the room. It
  isn't gated as step 5 was, on a block that would test its design,
  because its design doesn't wait on what the measure would show: the
  well's edge is the PDK's enclosure from its rows, and its taps and
  implants are today's rules over a narrower extent. What a block's sweep
  would show is whether it pays, not how to draw it. And a ring (step 9)
  needs an own extent, so the island is in place when that gate opens.

**A device on one side only: step 5, its gate open: a two-stage Miller
OTA (!58).**

- *Statement:* `beside("M7 | M8", "MB7 MB9")`.
- *Rules:* the library's rules 1 and 7.
- *Check from the cell:* DRC, LVS and `finish`; that the part's devices'
  fingers are all on its side of the axis, in its row; the symmetry test,
  for what the part costs the mirrored pairs; and the matching test, for
  any matched group that a part holds.
- *Reward:* the spec after layout, through the bias nets' wiring. `bnc`,
  the NMOS cascodes' gate net, joins MB4 in the bottom row to MB5 in the
  cascodes' row. Its columns run 51.8 µm through the core at ±2.37 µm
  today, beside the inputs' pins. With MB4 and MB5 beside the core, its
  column would stand beside them, by rule 7. The bias devices beside the
  core get one finger each instead of two; MB3 stays split across the
  axis, at its copies' centroid. Area counts as the spec limits it: the
  folded cascode's to its cell's 3469 µm² when the limit was set, with a
  quarter more, as no README gives it a floorplan (`ic/blocks/README.md`,
  "Area and power").
  The Miller OTA's limits it to 3500 µm², its alternative's room for
  the same stage on GF180MCU (and on SKY130 for want of its own). It
  left 56 % of that unused on SKY130 in !58's original sizing (1544 µm²
  drawn; the later 1 pF re-sizing takes 1366 µm²) and 16 % on GF180MCU
  (2930 µm²), so the 13 % that standing beside the core would
  save on GF180MCU (!58/1) is room that the spec doesn't reward yet.
- *Why it waits:* the evidence is one finding, whose coupling the
  folded cascode's spec doesn't see (`bnc` couples alike to both inputs,
  so to their common mode only), and rule 7 and the mirror pre-check are
  guesses about what symmetry costs until a block measures them. A
  two-stage Miller OTA has devices with no mirror image in its circuit,
  its second stage and its bias, so its spec after layout and its
  symmetry test measure what standing beside the core costs and saves.
  !58 adds it, which opens the gate: step 5 is designed against it.
- *What the Miller OTA measured* (!58, `ic/blocks/miller_ota`, its
  README's findings 1 to 6, 9 and 10): with the rows of one stack, its
  second stage is split across the axis, in rows of its own or at the ends
  of the first stage's, and its compensation stands beside the rows but
  joins columns in the core. In rows of their own, M7's row sets the rows'
  width (23.65 against 10.49 to 12.73 µm of diffusion on SKY130) and
  `out`'s columns run between the inputs', 1.02 and 1.00 fF from them,
  about half of it through the inputs' columns that climb past them to the
  inputs' crossing at the cell's top, which is step 2's (!58/9); at the
  row ends, 0.40 fF (61 % less) and 13 % less area on GF180MCU, but M6 at
  both ends of the mirror's row stretches the first stage's output `y`'s
  track across it, 3.0 fF more, for 1.0° less phase margin after layout
  (on SKY130, where CC had to be made flatter to fit, 14 % less area and
  nothing that the spec sees). The compensation's wire from beside the
  rows to `out`'s column couples to one input more than the other, on
  SKY130: 0.77 of the symmetry test's tolerance over the tap rows, 1.67
  times it with the input pair turned as the generator turns it (its gates
  towards the wire), 3.3 times with the inputs' pins over the cell's
  height; the tolerance grows with the coupling, so the crossing's share,
  alike on both inputs, widens what passes (without the crossing, 2.7
  times it, with the pair's columns in another order). `out`'s coupling to
  `ibias`, M7's own row's, takes a third to a half of the rising slew
  rate that layout costs (36 % on SKY130, 48 % on GF180MCU; !58/10),
  which no floorplan changes. And it shows a case
  that rule 7's outline marks open: `y` is a twin in the mirrored rows
  (the mirror load's gates map `x` to itself and its drains to `y`) and
  would have terminals in a part off the axis, M6's gate and the nulling
  resistor's head; rule 7 places nets that are their own image or have no
  terminal in the mirrored rows, but a twin's column is its twin's mirror
  image. Every two-stage amplifier with a mirror load has such a net.

**A pattern stated by name, and a common centroid in two dimensions with
dummies around: steps 6 to 8, their gate open with the current-steering
DAC and the assumed-gradient measure; not built.**

[The current-steering DAC](../../blocks/current_dac/README.md) is now the
second transistor-array block. Its exhaustive three-bit transfer bounds
DNL and INL, including their signed linear-gradient sensitivities, before
and after layout. Its layout sweeps compare a hand-written common
centroid with grouped sources, end dummies, turning and clear columns.
The layout findings show why a helper must deal whole neighbouring
finger pairs, why equal centroids do not establish equal second moments,
and why a group's own drain columns can still cover other members' gates.
It uses today's rows and end dummies: these steps' claims, helpers and
dummy rows remain follow-up work. Their design below is still an outline
to test against this block; rings remain separately gated on step 9's
measure.

- *Statement:* a pattern's helper among a group's rows, whose call
  states the rows and their claim
  (`group(name="pair", rows=cross_coupled_quad("M1", "M2"))`, step 7);
  for rows that the block writes, the pattern's class as the group's
  claim (`claim=CrossCoupledQuad("M1", "M2")`, step 6); or an
  `Arrangement` in the block's parameters (step 7). For two dimensions:
  a group whose rows `common_centroid_2d(..., dummies=1,
  dummy_rows=1)` writes, with a dummy at each end of each row and a
  `dummies(...)` row above and below, claiming
  `CommonCentroid2d(..., row_count=..., dummies=1, dummy_rows=1)` (step
  8). For the mirror bank, whose inner `tap("vss")` rows stand between
  its array's rows, rows written by hand in
  `group(name="bank", claim=CommonCentroid2d(("M0", "M1",
  "M2", "M3", "M4"), row_count=6, dummies=1, dummy_rows=1), rows=(...))`.
  matching_proposal's step 6 has replaced `MD` first, with dummies at
  the rows' ends; step 8 then offers the bank this array too, by a
  parameter that a sweep compares with that.
- *Rules:* a pattern has none of its own. The rows are the pattern, and
  the library draws them by its rules, so a pattern adds nothing to the
  contract. The dummies follow matching_proposal's step 6 (the row's
  unit, sharing its diffusion, gate on the bulk), the dummy rows the
  `Dummies` statement, and each row's `sd` the helpers' rule or the
  search's.
- *Check from the cell,* in the matching test, which shares its
  recognised fingers. It takes the claims from the plans that the layout
  drew, and judges them only by the fingers, each pattern by what its
  class's fields and definition say (plan.proto's `Claim` above), a
  check per class:
  - `Mirrored(members)`: each member's fingers are the mirror images
    about x = 0 of a member's;
  - `Interdigitated(members)`: the centroids within 0.4 of the group's
    extent of each other, along x and along y (matching_proposal's
    interdigitation);
  - `Abba(a, b)`: every finger of `a` and `b` in one row of the cell,
    and their centroids coincide (10 nm);
  - `AbbaBaab(a, b)`: also equal second moments along the row
    (dispersion, 5 % of the group's mean squared distance from its
    centroid);
  - `CrossCoupledQuad(a, b)`: the fingers in two rows, each of `a` and
    `b` with half of its fingers in each row and half on each side of
    the group's centroid (which puts as many in each quadrant as in the
    opposite one), and the centroids coincide. The textbook 2 × 2 quad
    passes, as does the rows' `a b | a b` over `b a | b a`, with a
    quarter of each in each quadrant; the two side by side, or one above
    the other, fail;
  - `CommonCentroid2d(members, row_count=, dummies=, dummy_rows=)`: the
    members' fingers in `row_count` rows of the cell, and their centroids
    coincide along x and along y; from step 8, `dummies` dummy fingers
    at each outer end of each of those rows, and `dummy_rows` rows of
    dummy fingers beyond the array's outer rows, above and below, in its
    group. Rings are a separate step 9 choice once its gate opens; dummy
    rows do not require a ring.

  The names follow matching_proposal's terms: its "common centroid", the
  centroids coinciding, is `Abba` in one row and `CommonCentroid2d` in
  more, and equal second moments are its dispersion, which only
  `AbbaBaab` asks of a pattern. The tolerances are matching_proposal's.
  A claim that the cell doesn't bear out is the producer's bug, so the
  check takes no list of known shortfalls, unlike the levels. Around an
  array, matching_proposal's dummies, diffusion lengths and compactness
  rules apply too, for a matched group's level. Compactness ("nothing
  but the group in its array") holds for an island by construction, and
  the dummies around it are the claim's own, which its check counts.
- *Reward:* the matching level that the pattern meets (intent); SKY130's
  LOD terms for dummies, once netlists carry SA and SB (the current
  mirror's ratio moves by −5.8 % at tt, and by −1.5 % with a dummy at
  each end, matching_proposal); and a spec's offset per unit of a
  linear gradient (gradient_proposal.md), where the block's spec
  measures it. Their cost is area: the mirror bank's dummies are 25 % of
  each row's diffusion (!34/11).
- *Why their gate is now open:* until gradient_proposal.md's steps 2 to 5,
  nothing measured what a common centroid buys. On GF180MCU the low-offset OTA's
  Monte Carlo passes a plain pair as well as its quads, and so does the
  symmetry test (concepts.md); its matching test fails the plain pair on
  its centroids since the pair is declared precise (!55), which is
  intent asking for the quads, not a measure of what they buy. The
  assumed-gradient measure is built now: a spec measures its offset per
  unit of a linear gradient of threshold or current factor, each finger
  shifted in proportion to its position along a direction
  (`per_gradient`), which compares layouts without the real gradient's
  size, and the specs of the blocks that gradient_proposal.md's step 5
  lists bound it (the low-offset OTA's quads 0.025 and 0.056 µm, in
  µV of offset per mV/mm, the plain pair 23.4 and 139 µm).
  Its first-order term a common centroid cancels; the second-order term
  that would rank how the fingers are spread isn't built. And one block,
  the mirror bank, is too little evidence for the two-dimensional
  helper's dealing, the dummy rows and the claim's tolerances. The
  current-steering DAC now supplies that second array, whose unit
  sources' spread sets its linearity; its README records what the
  hand-written rows draw and what their alternatives measure. Steps
  6 to 8 can now be designed against it; they also need
  matching_proposal's steps 2, 3 and 6, which are built (`fingers.py`,
  `matching.py`; !52, !53; and `Transistors.dummies`, reported by the
  layout).

### DAC requirements for steps 6 to 8

The [DAC's layout findings](../../blocks/current_dac/README.md#layout-findings)
and [independent channel test](../../blocks/current_dac/current_dac_test.py)
add these implementation and test requirements to the outlines below:

- **Step 6, claims from channels.** Count every member's actual channels
  against its schematic fingers times multiplier, retaining the weighted
  ratios; the DAC's M0 to M4 are 1 : 1 : 2 : 4 : 1, with 4 : 4 : 8 : 16 : 4
  channels at the selected sizes. Measure channel-area weighted centroids
  along both axes, rather than centroids of row labels. Include the
  grouped control as a negative case, and a deliberately missing or
  misweighted member. Whether the claim stores unit counts remains an
  API question; the checker must establish them either way.
- **Step 7, compatible diffusion neighbours.** A dealing that cancels
  first moments can still isolate active fingers inside a row. The DAC's
  initial middle rows had a common centroid and end dummies but left all
  eight M1/M4 fingers at diffusion edges. Its corrected picture pairs
  identical fingers before sharing sources between pairs. Exercise both
  pictures, both PDKs, ratios and nondivisible finger counts: the helper
  must produce compatible neighbours or reject the unsupported case
  explicitly. Never repair an unsupported ratio by silently changing its
  channel count. Check the resulting shapes independently of the helper.
- **Step 8, claimed dummy coverage.** Verify the requested counts, sizes,
  off-state ties and positions from the cell, including both outer ends
  of every active row and the full claimed top/bottom dummy rows. End
  dummies alone cannot fix internal diffusion breaks. Test zero coverage,
  missing and misplaced dummies, and channels at internal edges; run the
  matching dummies rule as well as the claim's coverage check. Compare
  dummy-row alternatives without rings while step 9 remains gated.
- **Keep precise matching separate.** A `CommonCentroid2d` claim establishes
  its stated first moments and coverage. Precise intent additionally
  checks dispersion, diffusion lengths, metal, well edges, wiring drops
  and coupling. The DAC's coincident centroids leave unequal second
  moments and diffusion extents; its clear group still admits its own
  drain columns over other members' gates. Keep these measured shortfalls
  explicit, including when the claim passes. A passing linear-gradient
  spec establishes neither quadratic-gradient rejection nor an unmodelled
  stress benefit. Do not weaken precise intent to make a helper pass.

The DAC sweeps pass DRC, LVS and selected area/linear-gradient tests for
all six layouts on both PDKs; full electrical acceptance is for the chosen
parameters. Retain that distinction when comparing helper output. The
README holds the measurements; these requirements do not revise the older
probe's tables. Higher-order gradients and stress models remain separate
follow-ups, and substrate isolation remains step 9's gate.

**A guard ring around one group (!38/6, !40/8): step 9, gated on a
measure of substrate coupling.**

- *Statement:* `ring="vss"` on a group whose first and last rows are
  `tap("vss")`; the helper `ringed(name="pair", net="vss", rows=(...))`
  adds the tap rows. A PMOS group's double ring, a substrate ring around
  its well ring, is two groups, one in the other. An NMOS group's double
  ring, an n-well ring around its substrate ring, can't be stated yet, as
  its kind doesn't follow from its net ([Later](#later)).
- *Rule:* the library's rules 2 to 4.
- *What it costs, by the rules:*

  | | GF180MCU | SKY130 |
  |---|---|---|
  | From an NMOS row's diffusion to a substrate ring's tap: the larger of the space between diffusion and tap and the two implants' enclosures | 0.39 µm (0.23 + 0.16, against a space of 0.28) | 0.27 µm (the space; 0.125 + 0.125) |
  | The tap, with its contacts | 0.36 µm | 0.17 µm |
  | So each side, before the metal over it | 0.75 µm | 0.44 µm |
  | A well ring: the well past its PMOS diffusion | 0.87 µm, against 0.43 µm without a ring | 0.62 µm, against 0.18 µm |
  | A substrate ring around that well, from the well's edge | 0.12 µm | 0.13 µm |
  | Two wells on different nets, apart | 1.40 µm | 1.27 µm |

  A tap row with its channel is about 2 µm of height (!38/6). The
  low-offset OTA would keep its four tap rows with rings. The load's well
  ring is its two well tap rows. The pair's substrate ring is the tap row
  above the pair and a new one between the pair and the tail, which also
  reaches the tail's row, so the cell's bottom tap row goes.
- *Check from the cell:* the shapes of `tap` on the ring's net, with their
  implant, form a closed loop, contacted along every side. The hole of
  the loop holds every finger of the group's devices, recognised as
  matching_proposal's step 2 recognises them, and no other device's. A
  well ring lies in the n-well under those fingers; a substrate ring lies
  outside wells. This is milliseconds, on top of DRC, LVS and the taps'
  distances.
- *Reward:* none from simulation. Magic's substrate is no model of
  isolation: on GF180MCU it ties the tap rails to one node through
  0.072 Ω each, and on SKY130 not at all (!34/1). What a ring costs is
  measured: area, and a well ring's capacitance on its net.
- *Why it waits:* designers ask for rings (!38/6, !40/8), but nothing
  measures substrate coupling, so no sweep could tell a ring from none,
  and a search doesn't choose it (decisions.md: "a search chooses it
  only once it has all four"). And what a ring should be (how far its
  sides stand, whether NMOS groups need the double ring of
  [Later](#later), whether its sides count for the latch-up distance)
  is for that measure to show; built before it, the design above would
  be a guess that every block then has to keep passing, as
  [Rejected](#rejected) says of building every step now. So nothing of
  step 9 is built before its gate opens, its cases and its check from
  the cell included; until then the blocks keep their tap rows across
  the cell. Own extent, which rings need, comes now (step 4), as its
  measure exists.
- decisions.md rejected a tie ring per device or row (glayout's: "area,
  and the rings' wires were most of the StrongARM's wiring"). This one is
  a block's choice, per group.

**Columns kept off a group: step 10, built (!69; see
[Step 10 as built](#step-10-as-built)), but for its case of a ringed
group, which waits on step 9.**

- *Statement:* `columns="clear"` on a group.
- *Rule:* the library's rule 5.
- *Check from the cell:* no `m3` of a net that isn't one of the group's
  nets crosses its span, measured from the cell: the box around its
  devices' fingers, recognised as matching_proposal's step 2 recognises
  them, out to its ring's taps if it has one (as built, the span and the
  check's box are the group's rows and their diffusion's extent, dummies
  included; see [Step 10 as built](#step-10-as-built)). The nets are its
  devices' terminals and bulks, from the schematic, and its tap rows' and
  ring's, from the plan that the layout drew. This checks what `clear`
  states.
  matching_proposal's "no unrelated metal", the fraction of a member's
  gate area under metal of nets other than its own terminals', is the
  intent beside it, and asks more: in a clear quad each input's column
  still crosses the other device's gates, which that rule counts.
- *Reward:* the matching level that asks for it (intent), and the spec
  after layout where the coupling shows. Of the 16 precise groups and
  PDKs that the blocks declare, 15 have 2.1 to 28 % of their gate area
  under other nets' metal, which their `known_mismatches` list as "no
  unrelated metal" (!55; the blocks' READMEs, "Matching"). Pins that
  reach only their edge (!49) took the StrongARM's outputs' columns off
  its pair, but not the clock's or `vdd`'s, whose pins span the cell
  ([Pins, symmetry and crossings](#pins-symmetry-and-crossings)).
- *Why it came when it did:* its gate was that measure, which came with
  matching_proposal's matching test (its step 3, !53); the spec after
  layout doesn't see it in the one block measured, where `bnc` couples
  2.19 fF to each of the folded cascode's inputs, alike (!40/7). With the
  test, a block's sweep can compare `clear` by what it serves. Of step 4
  it needed only the plans that a `Layout` drew, which its check takes
  the group's nets from, and its case, a precise pair kept clear, a
  group that shares (step 3); so it came before own extent, and its
  case of a ringed group waits on step 9.

**Full-width rows (!33/9, !34/11, !36/11, !38/6, !38/8): partly.**

- An own group narrows its taps and wells, not the cell, which stays as
  wide as its widest row and its columns.
- `beside` lets a short row of one polarity share a row of the cell.
- What remains:
  - In the StrongARM on SKY130, the widest row was 9.53 µm of the cell's
    12.03 µm. Placing each column at the nearest free x to its terminals,
    rather than in whole pitches, made the cell 155 rather than 188 µm²
    (its README, finding 12): a rule of the columns, not of the rows.
    !49's pins did as much: with the inputs' pins reaching only the
    bottom, the columns placed after them moved inside the pair's row,
    and the cell is 9.89 µm wide, 155 µm², the row and the n-well's
    0.18 µm past it on each side.
  - Its PMOS row beside its NMOS latch would need a row of the cell of
    both polarities, which is groups beside groups (Later).
  - The fast OTA's empty half needs its load beside its tail, of the
    other polarity, too. Folding its tail into two rows, which a picture
    can do today, already takes a quarter off (285 to 220 µm² on
    GF180MCU, its README's finding 8).

The order follows the evidence and the measures. The items and their
completion come first: every later statement is written in them, and
they change nothing that is drawn. The crossing's channel comes next,
with findings in three blocks and a measure that shows what it buys.
Groups that share came next, with keep-outs on them, which have findings
in nearly every precise group and their measure in the matching test,
and need of own extent only the plans that a `Layout` drew. Own extent
comes for blocks to choose by hand, with one finding on a signal net and
a measure that exists but finds little in the merged blocks: its design
waits on no measure, and a group alone in its rows changes only taps,
implants, wells and where some columns may stand, not how a row is drawn
or routed. Parts beside each other change how a row of the cell is built
and routed, and put symmetry at risk; the Miller OTA opened that evidence
gate. Claims, helpers and dummy rows now have matching_proposal's fingers,
test and dummies (!52, !53, !61), the linear MOSFET gradient measure
(gradient_proposal.md's steps 2 to 5), and the DAC's second-array evidence.
Their gates are open, with the design requirements above. Rings have
findings, but nothing yet that measures what they buy, and keep-outs'
case of a ringed group waits on them.

## Checks and measures, from cheap to expensive

A search can drop most variants before the expensive stages:

| Stage | Time | What it gives |
|---|---|---|
| 1. Plan validation | about 1.62 ms per picture for `validate` alone, which builds and routes the rows as far as the columns, against 2.97 ms for a draw (decisions.md) | whether the plan is valid, and why not |
| 2. Drawing and `finish` | milliseconds; a block's layout generator takes 2 to 21 ms | the cell and its connections |
| 3. Technique checks from the cell (`ic/ledare/layout/techniques.py`) | milliseconds, after recognising fingers (at most 7 ms per layout, matching_proposal) | whether own wells keep to their rows, and as their steps come, whether rings close around their groups, keep-outs, dummies' neighbours, the claims; for parts off the axis, the mirror pre-check |
| 4. The matching test's levels (intent) | seconds | whether the matched groups meet their levels |
| 5. DRC and LVS | about a minute (decisions.md) | |
| 6. Extraction and the symmetry test | minutes | each net's wiring, the mirror images' parasitics |
| 7. The spec after layout | minutes (about three for the StrongARM) | everything the spec measures |

A variant dropped at stage 1 costs `validate` alone, a little over half
of a draw. For a variant that goes on to be drawn, validation's checks
add only about 0.17 ms to the draw's 2.97 ms, as `draw` continues from
what validation built.

The technique checks check the stated plan (the plans that the `Layout`
drew, which step 4 has it keep) against the cell's shapes, not the
engine's account of what it drew. A claim says what the rows are meant
to be, as a schematic says what the layout is meant to connect, and the
shapes decide. They run on the steps' cases, on random plans in
`plans_test`, and on the layouts of the blocks that choose a technique.

Step 5 adds a **mirror pre-check** to stage 3, aimed at parts off the
axis. For each net with an image, its shapes and the other nets' shapes
near them, mirrored about the axis with each net taken to its image,
must be shapes of the cell, but at crossings. It runs in milliseconds on
the drawn cell and names the shape that breaks the symmetry; the
symmetry test, after extraction, still decides. How near counts, and how
it treats lost nets' straps, which differ by design (layout.md), are for
step 5's cases to settle.

The cheap stages' order, and a scorecard of what they measure, are
concepts.md's "Checks from cheap to expensive, and a scorecard", a
proposal of their own. What this one would give that proposal is in
[Later](#later).

Which of !45's four things each technique has, once its steps are done,
and when it comes:

| Technique | When | Statement | Rule | Check from the cell | Reward |
|---|---|---|---|---|---|
| Crossing's channel | built (2) | yes | yes | yes | spec after layout |
| Own well | now (4; 3 is built) | yes | yes | yes, its width from the shapes, and the fingers in it, which `fingers.py` recognises | area, which no spec limits yet; spec after layout, on a signal net (0.28° at most in the one merged block) |
| A device on one side | gate open, not built (5) | yes | yes | yes, and the symmetry test | spec after layout; area once a spec limits it |
| Pattern by name | gate open, not built (6, 7) | yes | the rows' | yes | matching level; the assumed-gradient measure |
| Dummies around an array | gate open, not built (8) | yes | yes | yes | matching level; SA and SB on SKY130 later |
| Ring | gated (9) | yes | yes | yes, with the fingers that `fingers.py` recognises | none yet: a measure of substrate coupling, or intent, to come |
| Keep-out | built (10), but for a ringed group | yes | yes | yes (`techniques.uncleared`), on the span that rule 5 keeps clear, the group's rows and their diffusion's extent, read from the cell's shapes | matching level (the matching test's no unrelated metal, !53); spec after layout |

## How today's layouts stay identical

- **Blocks' rows.** Each block's picture, written as items, is the same
  rows with the same open turnings, so `complete` gives the picture's
  plan, object for object, and the drawing is the same. The golden gate
  shows it: every drawn entry's hashes stay (340 on `main` at e3aa89c:
  the blocks' 339, and `unfinished.py`'s one in
  `known_failure_test/unfinished_layout_golden.textproto`). Of the
  blocks' 29 error entries, 28 say that a device's fingers "can't be
  split evenly between its places in the picture", which step 1 doesn't
  reword, and one, the preamplifier's `input width*3/2`, begins with the
  picture's `line 4`, which becomes its row's line in `preamp_layout.py`,
  and names `` `tap vss` ``, which becomes `` `tap("vss")` ``: the one
  entry of the blocks' that changes.
- **The tests' pictures.** The rows golden test's pictures stay
  pictures, read into items by the tests' helper, with their lines as
  sources, so its drawn entries stay as they are. Of its 21 error
  entries, the nine that name a tap row as the picture writes it
  (`line 1: tap vdd is a well's tap, ...`) name it as the items do
  (`line 1: tap("vdd") is a well's tap, ...`; see
  [Where a message points](#where-a-message-points)); the other twelve
  stay.
- **Plans.** A plan without groups, parts, dummies or crossings off
  channel 0 is today's plan. `cell_rows()` is its rows, and `to_proto`
  writes the same bytes, as the new fields are unset and proto3 leaves
  out zeros. plan_test pins those messages.
- **The library.** Such a plan has every row outside own groups, each one
  part, every rail across the cell, no column bounded or kept out, and
  every crossing in channel 0. So every stage computes today's numbers,
  in today's order.
- **Golden gate.** Every MR passes it: every block with its size
  variants, the rows golden test's pictures and its 400 random ones, and
  `plans_test`.
- **Inline pictures.** The golden tests don't pin the pictures that the
  stages' tests draw inline, nor the layouts of the layout package's
  tests (`rows_check_test`, `layout_test`, `hierarchy_test`,
  `check_test`), and `--dump` writes only the golden entries' drawings
  (decisions.md, "The rows engine's golden test"). So the MRs that
  refactor stages (1, 3, 4 and 5) draw those before and after and
  compare them, as the split of the engine into a package did for the
  114 calls of `Layout.rows` and the 67 pictures (decisions.md, "The rows
  engine is split into a generator and a library"): a scratch probe,
  described in the MR, records the shapes and pins of every call of
  `Layout.rows` and every inline picture that those tests draw, on the
  commit before and the one after, and compares the records. If
  decisions.md's deferred "Pinning what the layout tests draw" is done
  first, the golden gate covers them instead.
- **New property tests.**
  - For step 1: the completion of any test or random picture's rows,
    every turning open, is the generator's plan of the picture; and
    stating any of the generator's own turnings in it changes nothing,
    as the search's first valid way among the ways that agree with them
    is the generator's.
  - Wrapping any run of neighbouring rows that holds a row of
    transistors, of a test or random picture, in a shared group draws
    the same shapes and pins, whose description differs only by the
    group's line. (A run of tap rows alone can't be wrapped: validation
    refuses a group without a row of transistors.) That is an oracle for
    the group machinery, for every MR from step 3 on.
  - For random own groups, and ringed ones from step 9, `plans_test`'s
    checks of the library's rules: every net connected and only to
    itself, the taps' distances, and implants, wells and rails within
    their extents.
- **Descriptions.** `layout.describe()` lists groups only for plans that
  have them, so the description hashes hold.

## Steps

Each step is an MR with its tests, and records its decision in
decisions.md. Each option comes in unused, with the golden hashes
unchanged; then a block chooses it through its parameters, and a sweep
compares it, as rows_scaffolding.md's first options do.

The steps are in two sets. Steps 1 to 4 rest on evidence and a measure
that exist now, and their designs don't wait on what those measures
would show, so they can be built now: 1 first, then 2 beside 3 and 4
(see the dependencies below). Step 1 is merged (!50), and the separate
change that prints its statements in the items' form is built too
("1, rest" below; [Step 1 as built](#step-1-as-built)). Step 2 is
merged (!56). Steps 3 and 10 came next, in one MR (!69), before
own extent, with of step 4 only the plans that a `Layout` drew, which
step 10's check needs: step 10's gate, matching_proposal's matching
test, was open, its findings are in nearly every precise group, and its
case, a precise pair kept clear, is a group that shares, which step 3
gives ([Step 3 as built](#step-3-as-built),
[Step 10 as built](#step-10-as-built)). Step 4's measure finds little in
the merged blocks, so own extent comes for blocks to choose by hand,
with step 5 (see
[What each technique becomes](#what-each-technique-becomes)). Steps 5
to 8 have their evidence gates open: the Miller OTA for 5, and the DAC
for 6 to 8. They are unimplemented; their designs still need those
blocks' findings. Step 9 remains gated on a substrate-coupling measure.
Until its gate opens, a gated step's design here is an outline, which
its gate's block is to test and may change, and nothing of it is built.
Step 10's case of a ringed group
waits on step 9's gate.

### Now

| MR | What | Evidence, and measure | Changes what is drawn |
|---|---|---|---|
| 1 (merged, !50) | Rows in Python, completed by the generator: `tap`, `row` and bare strings, an open `Transistors.sd` in a partial plan (`PartialRow`), `generating.complete`, `Layout.rows(*items)` and `Layout.plan_rows(*items)`, bare strings' lines in messages, statements, `describe` and the engine's messages' tap rows in the items' form; the ten layout generators' pictures moved to items, `unfinished.py`'s among them; the tests' pictures through `testing.rows_of`; the docs that show pictures; its decision amending decisions.md's "Transistors are drawn in rows, from a picture". `generating_test`: `complete` of a picture's rows, every turning open, is `generate` of the picture; the property test that stating the generator's own turnings changes nothing; a turning stated otherwise kept, and the columns and tracks decided for it. `plan_test`: every listing evaluates back to its plan, open turnings, invalid groups and `Beside`s included. Messages naming a bare string's line: in a call over several lines; in a tuple in `rows=`; after a starred argument; from a block's helper, spread with `*` and given as `rows=`; held in a variable; between two starred arguments (the call's line and the item); in code given to `exec`; and a missing comma's hint. A statement made inside a `Layout` method names the block's line | the picture syntax that every technique would grow, starting with the crossing items and groups of steps 2 to 4; no block turns a row today, but an open turning is what lets a bare string mean what a picture's line means, and a stated one is the same field's other value. Measured by the golden hashes | no (golden gate: the drawn entries unchanged; the preamplifier's error entry, for its line and its tap row, and nine of the rows golden test's, for their tap rows; inline pictures compared) |
| 1, rest (built) | Statements' `__repr__` and `describe` in the items' form, as [Listing a plan](#listing-a-plan) has them (`tap("vdd")`, `row("M3 \| M4", sd="up")`, an open turning as `row("M3 \| M4")`), so that every listing evaluates back to its plan; plan_test's listings and about 40 of validating_test's expected messages change with them | as 1: messages that show a statement as the block writes it | no (no golden entry is built from a `repr`, and the rows' description doesn't change) |
| 2 (!56; see [Step 2 as built](#step-2-as-built)) | Where a pair crosses: `Crossing.channel`, the `crossing` item (`CrossingPlace`, in `PartialRow`, which step 1 as built leaves to this step, made a `Crossing` by `complete`; validation and `to_proto` refusing one left in a plan), the edit's `channel=`, the crossings' order across channels, the rule for straps past a crossing; cases: a quad crossing between its rows, through DRC, LVS and the symmetry test on both PDKs. Then the double tail, the folded cascode and the mirror bank compare channels, each by a parameter and a sweep | three blocks (!36/1, !40/1, !34/4); measured by speed (the double tail's decision time and kickback) and parasitics (the folding nodes', the unit outputs'), by extraction and the spec after layout | no; then those blocks, if adopted |
| 3 (!69; see [Step 3 as built](#step-3-as-built)) | Groups that share: `group(...)` with a shared extent; `Group` in the proto and Python, conversion, `describe`, nested paths, the edits and `row_of`, `cell_rows`, validation of names and nesting, `DrawnRows.groups`; every stage on `cell_rows()`; the shared-group oracle | the first half of own extent; measured by drawing the same | no (golden gate, inline pictures compared) |
| 4 (the plans that a `Layout` drew built with 10, !69; the rest with step 5) | Own extent: spans, regions and insides; taps, implants and wells per extent; rails' bounds for columns, and straps to a rail only within its x; taps' reach by coverage, on the built rows; the own-well rule; the plans that a `Layout` drew; `techniques.py` with the own well's check from the cell's shapes. `rows_check_test` cases through DRC and LVS on both PDKs: an NMOS island, a PMOS island in its own well, an island between shared rows, an island in an island, a row wider than an island beside the island's tap row with terminals on the tap's net. Its decision records why the shielding of decisions.md's "Taps are rows of the picture" holds only for rows outside own groups. Then the folded cascode's input pair in its own well, by a parameter and a sweep | in 11 of 13 layouts, wells as wide as their rows would be 32 to 86 % narrower, all on `vdd`; the folded cascode's `tail` (!40/3). Measured by area (each well's, from the cell) and, on `tail`, its capacitance and the phase margin. What it finds is small (the specs' area limits, !57, are mostly what the blocks took, with a quarter more, and `tail`'s wiring is worth 0.28°), so own extent comes for blocks to choose by hand, and its decision says so | no; then the folded cascode, if adopted |
| 10 (!69; see [Step 10 as built](#step-10-as-built)) | Keep-outs: `columns="clear"`, `place_columns`' taken spans, the keep-out's check from the cell; cases: a precise pair kept clear in a shared group, the quad kept clear, whose own inputs cross each other's gates, and the StrongARM's pair kept clear of its clock's and supply's columns (on gf180mcuD); then the StrongARM's pair, the low-offset OTA's quads and the Miller OTA's pair and mirror offered clear, each by a parameter and a sweep. Its case of a ringed group, whose ring's net crosses it, waits on step 9 | matching_proposal's matching test (its step 3), whose "no unrelated metal" measures what `clear` serves (!53), and the blocks list that rule for 15 of their 16 precise groups and PDKs (!55); measured by that rule and the spec after layout | no; then the blocks that adopt it |

### Follow-up steps and remaining gates

| MR | What | Evidence gate | Until then |
|---|---|---|---|
| 5 | Rows beside rows: first the library's stages on rows of the cell made of parts, every row one part (golden gate, inline pictures compared); then `beside`, `Beside`, rules 1 and 7, the mirror pre-check in `techniques.py`, and cases: parts off the axis on one side and on both, in PMOS and NMOS rows, with terminals on bias nets and on the supplies, through DRC, LVS, the mirror pre-check and the symmetry test, at distances that find how far from the mirrored pairs a part must stand, the supplies' pins staying where they are; then the Miller OTA's devices without an image beside its core, and the folded cascode's bias beside its core, each by a parameter and a sweep | a two-stage Miller OTA: devices with no image in its circuit, and a spec after layout and a symmetry test to measure what standing beside the core costs; !58 adds it, with what standing across the cell costs (its README, findings 1 to 6 and 9) | blocks put parts off the axis across the cell, split either side of it, as the Miller OTA's second stage (!58/1), and draw resistors and capacitors beside the rows by hand, joined to the rows' columns (!58/2, !58/6) |
| 6 | Claims: a class per pattern in `plan.py` (`Mirrored`, `Interdigitated`, `Abba`, `AbbaBaab`, `CrossCoupledQuad`, and `CommonCentroid2d` with its members and `row_count`), their union `Claim`, and in `plan.proto` a `Claim` message with a `oneof` of a message per pattern; `group`'s and `with_group`'s `claim=`, conversion, `describe`, and validation of a claim's devices; plan_test's walks over every class and message. Each pattern's check from the cell in `techniques.py`, beside the matching test, whose finger recognition they share; cases that each class's check passes and fails, including the actual channel counts, weighted ratios and centroids in [DAC requirements](#dac-requirements-for-steps-6-to-8) | gate open: [the current-steering DAC](../../blocks/current_dac/README.md) bounds its code linearity under assumed linear MOSFET gradients and measures alternative source layouts; matching_proposal's fingers, matching test and row-end dummies are built too. This step is not implemented yet | nothing |
| 7 | Helpers: `cross_coupled_quad`, `abba_baab` and `common_centroid_2d`, each returning its rows and its claim as a `Claimed`, which `group` and `ringed` take as their `rows=` or among their items; `group`'s overloads, and `ringed` with its own, none of which takes `claim=` beside a `Claimed`; the rows turned by the helpers' rule when `sd` is given; `Arrangement` in `rows/patterns.proto`, with a `oneof` of a message per pattern; `Layout.arrange`. Messages for a `Claimed` beside `claim=`, two in one group, and one among `layout.rows`'s items in code that ty doesn't check. A file of calls that the overloads must refuse, each with a `# ty: ignore[...]` comment, beside calls that they must accept, which the repository's ty checks as it checks all code: if an overload stops refusing a call, its comment matches nothing, which ty reports as `unused-ignore-comment`, a warning and so an error here. A test that walks `Arrangement`'s `pattern` `oneof`: for each field, `Layout.arrange` gives a group whose claim is the class whose message is the field of the same name in `Claim`'s `oneof`, and each function of `patterns.py` that returns a `Claimed` is one of the fields, so that a helper added without its message, or a message without its helper, fails, as plan_test fails a pattern with a class and no message in `Claim`'s `oneof`, or the reverse. A test that the quads and ABBA BAAB, among the rest of their picture's rows, give the generator's plan of the picture they stand for but for the group, and its shapes and pins (the preamplifier's and the low-offset OTA's quads, and the folded cascode's mirror row, `M9 M10 M10 M9 \| M10 M9 M9 M10`); and that `common_centroid_2d`'s arrays, the mirror bank's and DAC's included, pass their claims' checks and have compatible diffusion neighbours, with explicit rejection of unsupported ratios/counts ([DAC requirements](#dac-requirements-for-steps-6-to-8)); stronger precise checks remain separate (including the bank's dispersion shortfall). Then the low-offset OTA states its quads by arrangement: its shapes and pins as today, its description with the groups' lines | as 6 | a block writes its own functions of row strings, and states their pattern by its class (step 6) |
| 8 | Dummy rows: `dummies(...)` and `Dummies` rows; the helpers' `dummies`, `dummy_rows` and `like`, and the arrangements' `dummies` and `dummy_rows`, `Layout.arrange` giving `like` as the first of the members; `CommonCentroid2d`'s `dummies` and `dummy_rows`, in its class, its message and its check; the dummy rows' check from the cell, including the coverage, ties and internal-edge cases in [DAC requirements](#dac-requirements-for-steps-6-to-8). On matching_proposal's step 6, built, which added `Transistors.dummies` and has the layout report its dummies in its cell, for LVS (as devices of the module, added to the netlist that it compares), `names.check` and the fingers: a `Dummies` row's are reported so too. Then the DAC array, and the mirror bank, whose `MD` matching_proposal's step 6 has replaced with dummies at the rows' ends, offered an array with dummies around, by a parameter and a sweep, without requiring step 9's gated rings | as 6 | dummies at a row's ends, matching_proposal's step 6 |
| 9 | Rings: `ring=`, in `group`'s overloads for a tuple of rows and not in its overload for a `Claimed`, which holds no tap rows (in code that ty doesn't check, `group` refuses it there with a message naming `ringed` and tap rows around the helper's value, and step 7's file of refused calls gains the call); `mos.tap_column`, `rings.py`, the ring's rules and its sides' implants, rungs, `ringed`'s ring; the ring's check from the cell. Cases: a substrate ring around NMOS rows, a well ring around PMOS rows inside a substrate ring, a ring with a rung, a quad crossing inside its ring, through DRC and LVS on both PDKs. Then the low-offset OTA's quads and the folded cascode's input pair in rings, each by a parameter and a sweep | a measure of substrate coupling, which nothing has (Magic's substrate is no model of isolation, !34/1) | nothing: tap rows across the cell, as the low-offset OTA's four are today |

Dependencies:

- 1 needed nothing, and is merged (!50); the rest of 1 needed nothing
  more, and is built too. 2 needed 1, whose items its `crossing` joins,
  and is merged (!56); 3 needed 1, as `group` is an item, and is built
  (!69); 4 needs 3.
- 5 needs 3 (nested paths, `cell_rows`) and 4, whose `techniques.py`
  its mirror pre-check joins.
- 6 needs 4 and matching_proposal's steps 2 and 3, which are built (!52,
  !53): it adds the claims to `techniques.py`, which step 2 began
  (!56), takes them from the plans that a `Layout` drew, which step 4 has
  it keep,
  and checks them on the fingers that `fingers.py` recognises, beside the
  matching test.
- 7 needs 6.
- 8 needs 7, and matching_proposal's step 6, which owns
  `Transistors.dummies` and the mirror bank's change from `MD`, and is
  built.
- 9 needs 4, as a ring needs an own extent; its case of a crossing inside
  a ring needs 2.
- 10 needed of 4 only the plans that a `Layout` drew, as its check takes
  the group's nets from them, and those came with it (!69); its
  case of a ringed group needs 9. Its measure, the matching test, is
  built (!53). It needs nothing more of !49's pins: a clear group keeps a
  column off its span wherever the column's extent meets its rows,
  whatever the pin's reach (rule 5).
- A block whose arrangement is a parameter, and which another block
  places, needs rows_scaffolding.md's step 4 first: one layout per
  module checked per hierarchy, not per process.

### Step 1 as built

!50 is step 1, with its decision in decisions.md ("Blocks write their
rows in Python, as items that state a partial plan, which the generator
completes"), which amends "Transistors are drawn in rows, from a
picture". Every block's picture moved to items row for row, the
known-failure test's too, and every golden drawing hash held; a scratch
probe found the 3,099 drawings and 940 errors that `main` made in 24
tests the same, before the messages were reworded. It differs from the
table in these ways:

- **Statements and `describe` came in a change of their own, "1, rest".**
  !50 left them printing as the plan's constructors. They now print in
  the items' form, as [Listing a plan](#listing-a-plan) designs, with
  constructors for what the items can't hold: a row's names, empty or
  unequal sides, or an invalid turning, and a crossing's place with
  choices that its item refuses. Tests evaluate statements and whole
  plans back, partial and invalid ones included; the listing tests and
  expected diagnostics change, and no drawing or golden entry does.
  Groups and `Beside` still wait on their own steps.
- **A bare string's line is found when the items are read,** at every
  call of `Layout.rows` and `plan_rows` with items, not when a message
  is rendered: a statement's source stays a plain string, which every
  stage formats into its messages, rather than a third form of `Source`
  formatted late. So the framework reads the block's file, through
  `linecache` as a traceback does, at every such call; block code still
  does no I/O.
- **Strings that a block's helper returns behind `*`** are named by the
  call's line and their index (`ota_layout.py:24, item 3`), not the
  line of the `*`: the syntax doesn't show which items such a `*` gave.
  Strings in a tuple or list written out after `*` take their own lines,
  and so do the strings before the first `*` of anything else, counted
  from the front, and after the last, counted from the end. Without
  positions (`-X no_debug_ranges`), or where the file doesn't hold the
  call as it ran, every string is named so.
- **Messages name a device's places "in the rows"** where they said "in
  the picture", and a pair check says "the rows mirror", besides naming
  tap rows `tap("vss")`. That moved 38 golden error entries rather than
  ten: the blocks' 28 that say a device's fingers can't be split evenly,
  nine of the rows golden test's, and the preamplifier's, which names
  `preamp_layout.py:28`. The open question on the picture's words is
  settled so.
- **No `PartialRow` yet.** With no `CrossingPlace` before step 2, a
  partial plan is a sequence of the plan's own rows, `Taps` and
  `Transistors` with `sd` open where a bare string leaves it, `Item` is
  `str | Taps | Transistors`, and `complete` takes `Sequence[Row]`.
- `row(..., sd=...)` refuses at once a turning that is none of "up",
  "down" and None, which the generator would otherwise take for down.

### Step 2 as built

!56 is step 2, with its decision in decisions.md ("A pair crosses
the axis in the channel that its plan names"). `Crossing.channel` is
plan.proto's `uint32 channel = 5`; a `crossing(...)` item makes a
`CrossingPlace`, a `PartialRow`, which `generating.complete` makes the
plan's `Crossing` in the channel where it stands; `plan.crossing(net,
channel=)` moves a crossing; validation checks each crossing's channel
and the crossings' order across channels; the library draws each pair's
four tracks above its channel's other tracks, and joins each side's
column to them there; and `finish` checks from the drawn cell that each
pair crosses where its plan says. Every golden hash held, the blocks'
and the rows engine's, and `plans_test` draws its random plans with
their crossings in random channels. It differs from the table in these
ways:

- **No rule for straps past a crossing.** The design had validation
  refuse a strap from the row above, or from below to a tap row's rail,
  within a crossing's middle tracks and steps, which aren't mirror
  images. Away from the axis a strap passes one net on both middle
  tracks and its image passes the other at the same heights, which are
  mirror images; only within the steps, about 0.5 µm either side of the
  axis, does a strap pass the rising net on the second track and the
  falling one on the third, which agree to first order. Measured in
  `rows_check_test`'s cases, the quad's inputs crossing between its
  rows, where the upper row's gates pass the crossing, and below its
  tail, whose straps to the ground's rail pass it at the axis, the
  parasitics that the passing straps touch differ from their mirror
  images' by at most 0.22 of the symmetry test's tolerance on SKY130
  and 0.38 on GF180MCU, the inputs' coupling to the tail's net where
  they cross below the tail. The largest, 0.37 on SKY130 and 0.61 on
  GF180MCU, are of the loads' gate column on the axis beside the
  outputs' crossing above the rows, as in the StrongARM's finding 10.
  The rule would have refused the crossing between a quad's rows
  wherever a terminal of the row above is near the axis, as the
  innermost gates of a quad's row are, so the symmetry test decides, as
  it does for a column on the axis.
- **The check from the cell** finds each net of a pair as `m2` across the
  axis in the channel that its crossing names, between the bands of
  diffusion and taps that are the rows above and below it
  (`techniques.misplaced`). It doesn't require that nothing else of the
  pair cross the axis: a split net's side whose terminal is on the axis,
  in a row that isn't mirrored, has a track across it, which
  `plans_test`'s random pictures draw. `ic/ledare/layout/techniques.py`
  begins here, rather than with step 4's own well.
- **Places.** A place in channel 0 crosses above the crossings that the
  generator puts there, as its item is written above the top row, and so
  that the pairs that no item places keep the tracks next to the row that
  they have without it; the generator refuses at once, after the place's
  line, a place whose net crosses nothing, a second place for one pair,
  and a `rising=` that isn't in the pair. `CrossingPlace` prints as its
  item, `crossing("inp")`, ahead of "1, rest". `RowsPlan.rows` stays a
  tuple of rows, with no groups yet to hold a place; a place among a
  plan's rows, which only code that ty doesn't check can put there, is the
  rows stage's one problem.
- **The edits.** `crossing(net, channel=)` keeps the crossings listed
  from the lowest up by sorting them by channel, each keeping its place
  among those of its channel; `crossings_from_bottom`, which names every
  crossing's place, refuses at once an order that names a crossing
  before one of a lower channel.
- **Blocks.** The double tail and the StrongARM offer their input pairs as
  cross-coupled quads (`input_pair`), crossing above the rows, between the
  quad's rows or below them (`quad_crossings`); the folded cascode and the
  mirror bank don't offer a channel yet. A sweep after layout compared
  them with each block's plain pair (each block's README, "The quad,
  crossing next to it"). Next to the quad, the crossings make the
  StrongARM's quad pass on SKY130, 405 rather than 588 ps (too slow at one
  of 20 conditions above the rows), against 386 ps for its plain pair in
  half the area; and they take 4.4 % off the double tail's decision time
  on GF180MCU (698 rather than 730 ps). The double tail's kickback, 308
  rather than 347 µV, follows which columns the inputs' end up beside more
  than where they cross: scratch layouts crossing elsewhere next to the
  quad kicked back 298 to 359 µV. Its plain pair still decides in 628 ps,
  kicks back 181 µV rather than 308 µV, and is half the area, and on
  SKY130 its quad fails the spec at the slow corners at 0.9 of the supply
  wherever it crosses. Between the quad's rows the crossings spread them
  8.23 µm apart, past the matching test's compactness; below the quad they
  keep it compact, as fast. No block adopts the quad: what it buys, offset
  under process gradients, the assumed-gradient measure has since shown to
  be a fraction of a percent of the plain pair's random offset at
  10 mV/mm (gradient_proposal.md, "The comparators' quads"), so the plain
  pairs stay.
- **Random plans** with crossings off channel 0 may put a row out of its
  tap's reach, which shows only once the rows are stacked; `plans_test`
  takes that error for such plans, as for a row drawn twice.

### Step 3 as built

!69 builds step 3, with its decision in decisions.md ("A plan's
rows may be groups, and the cell's rows are theirs in their places"),
together with step 10 and of step 4 the plans that a `Layout` drew
(decisions.md, "Groups of rows come before own extent, for the
keep-out"). Every golden hash held, the blocks' and the rows engine's.
It differs from the table in these ways:

- **`Group` has what is built.** Its fields are `name`, `rows`, `extent`
  and `columns`; `ring` and `claim` come with steps 9 and 6, and the
  proto keeps their numbers, 4 and 6, free for them. `Extent` is
  `"shared"` alone, and plan.proto's enum `SHARED` alone, until own
  extent adds `"own"`. `group(name=, rows=, extent=None, columns="any")`
  is one function, as no `Claimed` exists yet.
- **A group's row strings take their lines from its `rows=` tuple**, as
  a call's positional arguments do: `_calls` gives a call's items as its
  positional arguments or, without those, the elements of its `rows=`.
  A `rows=` that isn't a tuple written out, as a block's helper's value,
  names its strings by the call's line and their index, as step 1 as
  built names those behind a `*`.
- **`group` refuses at once** a name that isn't letters, digits and `_`,
  a choice that isn't one, and rows that aren't a tuple (a string, where
  a tuple of one row's comma was forgotten, with `rows=("M1 | M2",)`
  suggested), as `row` refuses a turning that isn't one. Validation
  refuses these too, for statements made directly, and a name that
  another group has and a group without a row of transistors.
- **The edits** are `group_rows(name, first, last, *, extent="shared",
  columns="any")`, whose rows must be the whole of neighbouring
  statements of one list, and which puts them in a group inside the
  innermost group that holds them all; and `with_group(name, *,
  extent=None, columns=None)`, which sets those of the two that it is
  given, at least one, and keeps the other. `group(name)`,
  `row_of(name, k)` and `row_name(k)` read the plan's groups and the
  cell's rows, and the module function `grouped(plan.rows)` (which
  `ic.ledare.layout.layout` re-exports) gives every group with its path
  and the cell's rows it holds.
- **Messages** name a row by its path, with the cell's row where they
  differ (`rows[1].rows[1].rows[0] (the cell's row 2): row("M1 M2 | M1
  M2", sd="up"): ...`); a top-level row whose path is its cell row as
  before, by its statement alone, so that no message of a plan without
  groups changed; a group by its name, `group(name="pair", ...)`, after
  its path if it is in another group; and a channel by the cell's rows
  and the group it is in, `channels[3] (below "M1 M2 | M1 M2", in
  quad)`.
- **The description** has a line per group at its end, only for plans
  that have groups: `group pair at rows[2]: shared, columns clear, the
  cell's rows 2 to 3 from the top, y = 4.34 to 10.37 um`. A group's
  region (`DrawnRows.groups`) spans the cell's extent in x and its rows,
  from the bottom of its lowest to the top of its highest, as their
  routing counts them.
- **Inline pictures** weren't drawn before and after by a probe: for a
  plan without groups every stage takes the same rows as before
  (`cell_rows()` is `rows`), the only path that changed for it, and the
  tests that draw inline, `rows_check_test` through DRC, LVS and the
  symmetry test on both PDKs among them, pass unchanged.
- The base on which it was built listed a row with dummies as
  `row(...)` without them, where the items' form (1, rest) and the rows'
  dummies (matching_proposal.md's step 6) had been merged apart; a row
  lists its dummies now, and its constructor where they aren't a whole
  number from 0.

### Step 10 as built

!69 builds step 10 but for its ringed case, with its decision in
decisions.md ("A group whose columns are clear keeps other nets' columns
beside its rows"). Every golden hash held, the blocks' and the rows
engine's, for every layout that doesn't state `clear`; the low-offset
OTA's and the Miller OTA's changed where their parameter files then
chose it (below). It differs from the table in these ways:

- **The span is the rows' diffusion**, as rule 5 has it, dummies
  included, not the gates' extent: a column also stays off the end
  regions beyond the outermost gates, which costs width where a column
  crossed only those (`matching_test`'s plain pair on gf180mcuD, with
  nothing over its gates, is 0.72 µm wider kept clear).
- **The check** (`techniques.uncleared`) takes the span that rule 5
  keeps clear, from the cell's shapes: in y the bands of the group's
  rows, and in x the extent of every `diff` shape in them, channels,
  sources and drains and the dummies', rather than the box around its
  devices' fingers that the design names, which would leave out the end
  regions beyond the outermost gates and the dummies, so that a column
  over them would pass. It counts `m3`, the columns' layer, of nets that
  aren't the group's own, and `finish` runs it on `Layout.plans`.
- **No room** has a message but no case among today's plans: nothing
  bounds a column's x but other columns, as the rails span the cell, so
  the search always finds room within its reach (10000 column pitches).
  Validation names a column that it doesn't, with the group's line and
  span (`validating_test` narrows the reach to show it), for when own
  extent bounds a column to a rail.
- **An edit that makes a group clear** may leave the plan's channels
  stale, as a turning's edit may: a kept-off column can give a twin a
  track from its column, or take one, which validation names: 7 of the
  284 plans of `plans_test`'s pictures and random ones so edited, where 61
  had another net's column over the group's span without it. A block
  states the group in its items, and the rows engine lists the channels.
- **Cases**: `rows_check_test`'s precise pair kept clear in a group inside
  one that shares, the quad kept clear, whose own inputs cross each
  other's gates, and the StrongARM's pair kept clear, whose clock's
  column, on the axis over the tail, and supply's pins stand beside it on
  gf180mcuD (on sky130A, at the case's earlier sizes, they are beside it
  already), through DRC, LVS and the symmetry test on both PDKs; the
  ringed case waits on step 9.
- **The blocks** that offer it, by a parameter that a sweep compared
  through layout, DRC, LVS, the matching test, the symmetry test and the
  spec after layout, are the StrongARM (`input_pair_columns`), the
  low-offset OTA (`pair_columns`, and `load_columns` for its load's
  quad) and the Miller OTA (`pair_columns` and `load_columns`, its
  pair's row and its mirror's), the last as all four of its groups and
  PDKs had other nets' metal over their gates (!58). The low-offset OTA
  keeps its pair's quad clear on both PDKs (no area on gf180mcuD, where
  the metal over the
  pair's gates falls from 8.31 to 1.31 %, its own drains' over each
  other's gates; 3.0 % on sky130A, from 2.12 to 0.475 %) and its load's
  on neither (21 % more area on gf180mcuD, and on both PDKs more than
  twice the inputs' coupling to each other); the Miller OTA keeps its
  pair and its mirror clear on both PDKs (no area on gf180mcuD, 5.6 % on
  sky130A, for none of the 4.5 to 14.1 % of other nets' metal over their
  gates); the StrongARM keeps nothing clear (over its area limit on
  sky130A, and 20 % more area on gf180mcuD for 2.67 % of `vdd`'s metal,
  which is its pin's, over the cell's height: reaching the top edge only,
  it would leave the pair none of other nets' metal on gf180mcuD in the
  same cell, which its README weighs).
  decisions.md ("The blocks offer their precise groups kept clear, and
  adopt it where it costs little") has the sweeps' numbers and the rule
  that chose.

## Later

**Groups beside groups.**

- *What it is:* `Beside` parts that are groups: a band of the cell's rows
  in which several groups stand side by side, each with its own rows,
  rings and wells. Its rows might be of either polarity, the StrongARM's
  PMOS row beside its NMOS latch.
- *What it needs:*
  - implants, wells and stacking per part, the gap between rows taken
    over each pair of parts that overlap in x;
  - shorter parts' rows aligned within the band;
  - for a net whose rails no one column can reach (`vss` in two rings
    side by side), segments per group, joined by a track in a channel
    both face, as a split net's sides are joined by their `X` track.
- *What it would buy:* at most what the rows leave empty: 37 to 47 % of
  the StrongARM's rows' span is filled on the two PDKs, 39 to 42 % of the
  fast OTA's. Less where the columns set the width.
- *What to measure it against:*
  - a fold of the rows, which a picture can do today;
  - a block per group;
  - groups drawn as cells of their own and inlined into the module's
    cell (below).

  It is designed when a block's measurements ask for it, after step 5.

**Routing apart.** If a block needs a group with its own row pitch, its
own axis, or routing that stays inside it (a quiet group with its own
ground), the group can be drawn by the rows library as a plan of its own,
at the origin, moved into place and added to the module's cell, as
`Devices` are ("Layout places resistors and capacitors like blocks"). It
is joined by channels and lanes of a floor around it. Never as a GDS
subcell:

- `eda._labels_inside` names the nets inside a reference with its
  instance's path (`names.inside`), and `names.check` then refuses
  devices on nets that the schematic doesn't have;
- the GDS would no longer be a cell per module.

That floor is the second router that this proposal rejects for now (see
[Rejected](#rejected)).

**Pins that span less than the cell** were listed here as a plan option
of their own, with intent for where a parent connects. !49 built them:
the schematic declares the edge where a parent joins a port, the plan's
`Port(net, reach=...)` reaches over the cell's height or from what the
column joins to that edge, `finish` checks both from the drawn cell, and
`connect` joins pins where they overlap (decisions.md, "A port's pins
reach over the cell's height, or from what they join to one edge, as the
plan states"). Groups don't depend on them
([Pins, symmetry and crossings](#pins-symmetry-and-crossings)).

**An NMOS group's double ring, and deep n-well.** Around an NMOS group,
designers put an n-well ring on a supply outside its substrate ring: the
inner `p+` ring on `vss` collects holes, and the outer ring collects the
electrons that the group injects into the substrate, or that reach it
from outside. It is the NMOS half of the pairing whose PMOS half, a well
ring inside a substrate ring, the rings above state. It isn't one of
them yet:

- A ring's kind follows from its net, as a tap row's does: a substrate
  ring on the bulk of NMOS rows, a well ring on the bulk of PMOS rows,
  in their well. An n-well ring around NMOS rows is on a net that is no
  row's bulk in its group, and in a block of NMOS alone (the mirror
  bank) on no row's at all. So it needs its kind stated: a ring kind in
  the plan, and an `Arrangement.Ring` such as `SUBSTRATE_AND_WELL`.
- Its well holds only its taps. The rows refuse a well of taps alone,
  as too narrow (decisions.md, "Taps are rows of the picture"): a
  contacted tap and the well's enclosure of it on both sides are
  0.60 µm on GF180MCU and 0.53 µm on SKY130, against wells at least
  0.86 and 0.84 µm wide. So the ring needs a rule of its own: its well
  at least the PDK's minimum width, apart from the inner ring's tap and
  the group's diffusion by the well's spaces to them (0.12 and 0.43 µm
  on GF180MCU, 0.13 and 0.34 µm on SKY130).
- Its check from the cell: a loop of well tap on the ring's net, in an
  n-well loop of its own, around the inner ring, with no other device
  between them.
- Nothing rewards it yet, as nothing rewards a ring (Magic's substrate is
  no model of isolation, !34/1), and no finding asks for it: !38/6 asks
  for substrate rings around the low-offset OTA's NMOS quads, and !40/8
  for rings around the folded cascode's PMOS pair. It waits behind
  step 9's gate too.

Deep n-well isolates NMOS in a p-well of their own, with a body net of
their own. Neither PDK's descriptor has its layer, and the rows put
every NMOS on the substrate (layout_coverage.md, "Deep n-well and
isolated NMOS"), so it waits for the descriptors to gain the layer and
its rules. A group would be what it attaches to.

**More of the plan in the items.** Step 1's items state rows and their
turnings, and step 2's crossings' channels. Twins, a crossing's style
and pins, or a column's place in the order could be items too, when a
block needs one of them without restating the rest, as a turned row
needs today.

**What the cheap checks give a scorecard.** concepts.md leaves checks
from cheap to expensive, and a scorecard, to a proposal of their own.
This one would give it these columns, all from the drawn cell:

- the cell's area;
- its row fill: the rows' diffusion against the width they span;
- the diffusion's share of the cell;
- the area of n-wells beyond their devices' enclosure, and of those on
  signal nets;
- other nets' `m3` over matched gates;
- the `m3` of pins beyond the places their nets join.

## Rejected

**Picture syntax for groups and parts** (this proposal's first version:
`group <name>: <attachment>, ...` ... `end`, with `own`, `ring <net>`,
`clear` and a pattern with its members as attachments, and `||` between
the parts of a row of the cell).

- In `group pair_well: ring tail, cross_coupled_quad M1 M2` nothing shows
  which words are keywords and which names, or which belong together,
  and each later technique would add a keyword and a rule. Every new
  engineer and agent would have to learn the language, which no editor
  or type checker knows, and the engine would keep and port its parser.
- Python's nesting, keywords and strings say the same, and anyone who
  knows Python reads them without docs.

**The picture and the items side by side, for blocks.** Two ways to
write the same rows, both to learn and to keep, and two kinds of message
for one mistake. The tests keep pictures, through a helper that blocks
can't import, for their corpora.

**A call for every row** (`row("M3 | M4")`, never a bare string). The
commonest item would cost a call each, and a bare string's line is found
anyway. Bare strings cost one mistake that calls don't: a missing comma
joins two rows into one string, where between two calls it is a syntax
error. The joined row is refused before anything is planned, at its
line, and the message asks whether a comma is missing (see
[The items](#the-items)), which seems a smaller cost than a call on
every row.

**A group's name as its first argument** (`group("pair", ring="vss",
rows=(...))`, and `ringed("pair", "vss", rows)`). `ruff format` lays out
a group a line per argument, so the name would be a bare string on its
own line among bare strings that are rows. As `name=`, it reads as what
it is.

**The statements alone** (`Transistors(("M1", "M2"), ("M1", "M2"),
sd="up")`). A tuple for each side and every choice to state, where a
picture line had neither. They stay the format, for code that builds
rows, and the items make them.

**Rows in a textproto** (a block's rows in its parameters, or in a file
beside its code). Blocks compute their rows from their parameters, as the
low-offset OTA's arrangement drops a tap row that its ring replaces,
which data can't; the plan's proto is the form a plan is stored in, not
the one people write.

**A row's options in its string** (`M1 M2 | M1 M2 sd=up`). The picture's
problem again: a syntax of keywords inside a string.

**A wrapper for rows that the search turns** (this proposal's first
version's `Turn(row)`, an input of `plan_rows` beside rows kept as
stated). An open `sd` in the row says the same, and a bare string, the
commonest row, leaves it open without a wrapper.

**Partial rows as a type of their own** (rows that aren't the plan's
statements, made into them by the generator). Two sets of row types to
keep in step, and helpers that would write one or the other. An open
`sd` costs one `None` that validation refuses in a plan to draw. The one
statement that only a partial plan has, `CrossingPlace`, has no row
type beside it to keep in step: it states where a crossing is by where
it stands, which a complete plan states as `Crossing.channel`.

**A bare string's line from the bytecode** (the instruction that loads
it). Python folds a tuple of strings into one constant, at one line.

**Every step now, in the first version's order** (own extent and rings
first, as the most findings ask for them, parts last). Rings have
findings but no measure, and parts and common centroids in two
dimensions rest on one block each. Built before a block and a measure
test them, their designs would be guesses, which every block then has
to keep passing. Own extent still comes now, though its measure finds
little in the merged blocks, as its design is the PDK's enclosures and
today's rules over a narrower extent, which no measure would change
(step 4).

**Groups as cells of their own** (each group's rows a plan of its own,
drawn by the unchanged library in its own frame, the cell a floor of
tiers joined by channels and lanes of their own).

- It keeps the rows library as it is, and gives each group its own pitch,
  axis and crossings, and no foreign metal over it.
- But it is a second format above the plan and a second compiler: floor
  channels, lanes, floor crossings, a floor generator and validator.
  That is the router for blocks of blocks that decisions.md rejects, and
  it is a larger Rust port.
- Every boundary costs the group's own tap rows (each about 2 µm with its
  channel, !38/6), the rules' space and a channel.
- A device can't straddle groups, and a pair split between two groups
  crosses twice.
- Mirrored groups side by side have no shared axis.
- It is the way back for routing apart (Later).

**Groups as blocks** (instances).

- It splits the schematic to suit the layout (concepts.md).
- Joins would be on `m4`, the parent's layer.
- Wells and taps couldn't be shared (decisions.md rejects cells that abut
  and share their wells).

**Groups as spans over the rows** (`RowsPlan.groups`, each naming its
first and last row, with the rows left flat in `RowsPlan.rows`).

- It keeps one numbering, and a plan without groups is unchanged by
  construction.
- But every composition must shift the spans (a fragment type to carry
  them), and spans written by hand can overlap in part, which validation
  must refuse.
- The listing can't show a group's rows inside it, and neither could the
  items: `group(..., rows=(...))` is the nesting that reads.
- Parts that are groups (Later) can't be spans.
- A group that holds its rows has none of these problems. Everything
  numbered (rows in edits, channels) still numbers the cell's rows, and
  only problems' paths follow the tree.

**Rings, wells and dummy rows on rows** (`Transistors(ring=)`).

- A ring around several rows isn't a row's.
- Each would have to be redone for groups (!45).
- A tie ring per device or row is glayout's, which decisions.md rejected.

**The library inserting a ring's tap rows.** The plan's rows and
channels would no longer be what the producer wrote. `ringed` adds them
as rows, which `describe` shows.

**Patterns that the library expands** (`Group(pattern=quad)` drawn as
rows by the library).

- The rows would be hidden from edits and from `describe`.
- An expansion is a heuristic that another producer might make otherwise,
  so by the plan's principle it is a producer's.
- The contract would grow with every pattern.

Helpers write rows and state the pattern they wrote; the library draws
the rows.

**A pattern named by a string** (`claim=Claim("cross_coupled_quad",
("M1", "M2"))` with the pattern a `Literal`, this proposal's earlier
revisions, and a `Pattern` enum in the proto). ty checks a `Literal`'s
spelling, but a string has no fields and no definition. What the
pattern takes besides its devices can't follow from it, an editor can't
go from it to what its check measures, and the check would dispatch on
it. A class per pattern is a Python name, which Python and ty see (see
[Classes for patterns, `Literal`s for flags](#the-python-types-planpy)).

**A generic `Claim(pattern, members)`**, one class for every pattern. Its
fields would be what every pattern shares, the devices, so a common
centroid in two dimensions couldn't state its rows and dummies. Each
field that one pattern needs would be every other's too, unset, and
validation would have to say which pattern may set which. A class per
pattern, and in the proto a message per pattern in a `oneof`, gives each
its own fields, and a stored plan keeps them.

**A claim stated apart from a helper's rows** (this proposal's earlier
revisions: a helper returned a tuple of rows, and the group stated
`claim=` beside them). Two statements of one thing, which can disagree:
a quad's rows claimed as ABBA BAAB, which only the check from the cell
finds, or not claimed at all, which nothing finds. The helper knows the
pattern it wrote, so it returns it with the rows, and its call states
both; `group`'s and `ringed`'s overloads have ty refuse a `claim=`
beside it.

**Claims outside the plan** (in the block's code, or in a sweep's
report). A claim draws nothing, but kept elsewhere, a helper's value
would be split between the plan and that place, and a stored plan, a
solver's among them, would lose what its rows are meant to be: drawn
again, its check would have nothing to hold the rows to. In the plan, a
claim costs a field of `Group` and a message per pattern, which only the
checks from the cell read.

**Claims checked by validation** (pattern labels that validation compares
with the rows). That checks the plan against itself. The check from the
cell holds for raw shapes and blocks placed in a cell too, and catches the
library's bugs, as matching_proposal argues when it rejects checking
`DrawnRows`.

**Claims and regions in `cell.proto`** (`Cell.regions`). The check takes
the claims from the plans that the layout drew, and must judge the
geometry from the fingers anyway, never from a region's rectangle. Data in
the cell format that a check mustn't trust is a liability.

**Groups that make themselves from intent** (a precise group drawn as a
ring around a quad). The engine would choose the technique: "Fixing each
case in the engine" again, and ALIGN's and MAGICAL's way, which
decisions.md rejects.

**Every group own by default.** Grouping alone would change what is
drawn, and the shared-group oracle would be lost.

**Several rings on one group.** Nested groups say the same with one rule.

**An axis per group.** It needs a mirror map per axis, and a net between
groups would have no single image. A second axis is a block of its own
for now.

**Mixed polarity in one row of the cell now** (parts of either polarity
beside a row, such as the StrongARM's NMOS latch beside its PMOS row).

- Implants, wells, taps and stacking would be per part at once.
- `mos.Row.kind` would no longer be single.
- No measured block gains enough to need it first.

It is part of groups beside groups (Later).

**Positions** (grid slots, offsets in nm). See rows_scaffolding.md,
"Relations, not positions".

**A ring's sides counting for the latch-up distance now.** That needs a
distance in two dimensions, and the conservative rule comes first.

## Open questions

- **The picture's words in messages.** Settled by step 1 as built
  (!50): messages name tap rows as the items write them, `tap("vss")`
  for `tap vss`, as no block can write the picture's form any more, and a
  device's places as "in the rows" where they said "in the picture",
  which moved 38 golden error entries rather than this design's ten
  ([Step 1 as built](#step-1-as-built)). Keeping `tap vss` would have
  shown a block's author both forms for one row.
- **Straps past a crossing in a middle channel** (step 2). The rule that
  keeps them off the crossing's middle tracks is a guess until
  `rows_check_test` measures it. It may be enough for the row above to be
  a tap row whose rail no strap from below reaches there.
- **A margin between an own well's edge and its rows** (step 4). An own
  well puts its end fingers at the well's enclosure from its edge
  (0.43 µm on GF180MCU, 0.18 µm on SKY130). matching_proposal asks
  whether a precise group needs a minimum distance from a well's edge. A
  margin stated as dummies or as a ring keeps to relations; one in
  nanometres wouldn't.
- **Nets of parts off the axis** (step 5). Rule 7 is a first rule. Must a
  one-sided net's tracks be kept in a band apart from those of nets with
  images, as lost nets' are kept by tiers? And how far from the core's
  mirrored pairs must a part off the axis stand? Step 5's cases answer
  both, on the Miller OTA, whose layout today puts a wire 5.8 µm below the
  inputs' lowest track within the symmetry test's tolerance on SKY130, and
  one 0.7 µm from it at 1.67 times it (its README, findings 3 and 4), a
  tolerance that the inputs' crossing's share of their coupling widens
  (finding 9). And where does a twin go, one of whose nets has terminals
  in a part off the axis (its `y`, finding 1)?
- **More of Hastings's rules in the two-dimensional claim** (step 6). Its
  check asks only that the centroids coincide. `common_centroid_2d` also
  puts each member's units in pairs about the centre and spreads them
  ring by ring, which are Hastings's symmetry and dispersion. Should the
  claim check the half-turn symmetry of each member's fingers, and how is
  the spreading of ratioed members to be measured, as equal second
  moments can't be? The assumed-gradient measure's second-order term may
  answer the second.
- **Claims in the plan.** Settled: a claim is in the plan, as a message
  per pattern in a `oneof`, so that a stored plan keeps it with its
  rows, and a helper's value, rows and claim, goes into one group of the
  plan whole ([Rejected](#rejected), "Claims outside the plan"). What
  stays open is what each pattern's class states. Its fields are what
  its check measures: a quad's two devices, a two-dimensional array's
  members, rows and dummies. Should `CommonCentroid2d` also state each
  member's units, which `common_centroid_2d` takes and the check could
  count, rather than leave them to the rows? Should a quad or ABBA BAAB
  state the dummies at its rows' ends, as the two-dimensional array
  does, rather than leave them to `Transistors.dummies` and
  matching_proposal's dummies rule? Should `Abba` and `AbbaBaab` take
  more than two devices? Each field more is one more thing that the
  check holds the rows to, and one more for rows written by hand to
  state. Step 6 decides, with the DAC array to try them on.
- **Two names for a row.** A message names a statement by its path and,
  where it differs, its cell row, after the Python line it was written
  on. Is "row 1 of group pair" clearer than `rows[4].rows[1] (the cell's
  row 5)`?
- **Groups beside groups, or groups drawn apart.** Which to build, if a
  block's measurements ask for either (Later).

## Appendix: the probe

Scratch code, not part of this MR (`scratch/` is git-ignored). It ran on
`main` at 91ebd1f, and its code is in the MR's description. It draws each
merged block's layout at its own parameters in process
(`LayoutGenerator.draw`) and measures the flat cell's shapes:

- a row of transistors is a run of `diff` shapes that overlap in y;
- row fill is the sum over the rows of their diffusion's extent in x
  times their height, against the cell's width times their height;
- each n-well's width is set against its PMOS diffusion's extent plus
  twice the PDK's enclosure of diffusion by the well;
- the rules come from `Tech`.

Its StrongARM on SKY130 is the README's then, with every pin over the
cell's height: 188 µm² for 28 µm² of diffusion. Since !49, whose inputs'
pins reach only the bottom, it is 9.89 × 15.655 µm, 155 µm², for the
same diffusion (its golden file's bbox).

| Layout | Cell (µm) | Area (µm²) | Diffusion | Rows' widths, from the top (µm) | Row fill | n-wells (all on `vdd`): width, and as wide as their rows |
|---|---|---|---|---|---|---|
| StrongARM, GF180MCU | 13.46 × 19.10 | 257 | 39.3 µm² (15 %) | 6.44, 2.62, 12.60, 1.96 | 47 % | 13.46 µm, 7.30 µm (−46 %) |
| StrongARM, SKY130 | 12.03 × 15.65 | 188 | 28.1 µm² (15 %) | 3.16, 1.63, 9.53, 1.97 | 37 % | 12.03 µm, 3.52 µm (−71 %) |
| OTA, GF180MCU | 31.46 × 13.68 | 430 | 121.2 µm² (28 %) | 20.52, 30.60, 9.48 | 64 % | 31.46 µm, 21.38 µm (−32 %) |
| OTA, SKY130 | 27.97 × 11.87 | 332 | 108.1 µm² (33 %) | 18.49, 27.61, 7.93 | 64 % | 27.97 µm, 18.85 µm (−33 %) |
| fast OTA, GF180MCU | 21.62 × 13.18 | 285 | 50.0 µm² (18 %) | 4.04, 7.72, 20.76 | 42 % | 21.62 µm, 4.90 µm (−77 %) |
| fast OTA, SKY130 | 16.21 × 11.37 | 184 | 34.4 µm² (19 %) | 2.57, 4.89, 15.85 | 39 % | 16.21 µm, 2.93 µm (−82 %) |
| low-offset OTA, GF180MCU | 27.96 × 36.93 | 1033 | 345.6 µm² (33 %) | 27.10, 27.10, 20.52, 20.52, 9.48 | 73 % | 27.96 µm, as wide (0 %) |
| low-offset OTA, SKY130 | 85.09 × 41.56 | 3536 | 2091.7 µm² (59 %) | 84.73 (four rows), 7.93 | 93 % | 85.09 µm, as wide (0 %) |
| preamplifier, GF180MCU | 22.50 × 28.37 | 638 | 112.2 µm² (18 %) | 3.56, 7.72, 7.72, 21.64 | 42 % | 22.50 µm, 4.42 µm (−80 %) |
| double tail, GF180MCU | 12.34 × 21.93 | 271 | 56.4 µm² (21 %) | 6.76, 5.16, 11.40, 1.96 | 61 % | two: 12.34 µm each, 7.62 and 2.82 µm (−38 and −77 %) |
| double tail, SKY130 | 10.77 × 20.69 | 223 | 34.1 µm² (15 %) | 5.41, 3.12, 5.89, 1.11 | 42 % | two: 10.77 µm each, 5.77 and 1.47 µm (−46 and −86 %) |
| mirror bank, GF180MCU | 68.98 × 31.41 | 2167 | 822.2 µm² (38 %) | 68.52 (six rows) | 99 % | none |
| mirror bank, SKY130 | 66.74 × 26.84 | 1792 | 797.9 µm² (45 %) | 66.49 (six rows) | 100 % | none |
| current mirror, GF180MCU | 9.94 × 5.27 | 52 | 19.0 µm² (36 %) | 9.48 | 95 % | none |
| current mirror, SKY130 | 8.18 × 4.48 | 37 | 15.9 µm² (43 %) | 7.93 | 97 % | none |
| inverter, GF180MCU | 3.62 × 8.44 | 31 | 4.1 µm² (13 %) | 1.16, 1.16 | 32 % | 3.62 µm, 2.02 µm (−44 %) |
| inverter, SKY130 | 3.64 × 6.71 | 24 | 2.0 µm² (8 %) | 0.68, 0.68 | 19 % | 3.64 µm, 1.04 µm (−71 %) |

What the numbers say for the design:

- **Wells.** Every well is on `vdd`, so wells as wide as their rows buy
  these blocks area only, of the wells and not of the cell, as its widest
  row and its columns set its width.
- **Rows beside rows.** Row fill bounds what they could recover. In the
  StrongARM on SKY130 and the double tail there, the widest row is 9.53
  of 12.03 µm and 5.89 of 10.77 µm: columns outside the rows set the
  rest.
- **Arrays.** In the arrays, groups buy rings and dummies, not width.

The rules that a ring and an own well cost, from the descriptors through
`Tech`:

| | GF180MCU | SKY130 |
|---|---|---|
| space between diffusion and tap | 0.28 µm | 0.27 µm |
| n+ or p+ past diffusion | 0.23 µm | 0.125 µm |
| n+ or p+ past tap | 0.16 µm | 0.125 µm |
| a contacted tap's width | 0.36 µm | 0.17 µm |
| n-well past diffusion | 0.43 µm | 0.18 µm |
| n-well past tap | 0.12 µm | 0.18 µm |
| n-well to diffusion outside it | 0.43 µm | 0.34 µm |
| n-well to tap outside it | 0.12 µm | 0.13 µm |
| n-wells apart | 1.40 µm | 1.27 µm |
| latch-up distance | 20 µm | 15 µm |

A second scratch probe, whose code is in the MR's description too, ran
under the repository's Python 3.12 and printed the lines at which a call
over several lines runs its nested calls and loads its strings: each
nested call at its own line, a string given directly as an argument at
its own line, and a tuple of strings as one constant at the tuple's
first line.

A third, also in the MR's description, ran the rule of
[Where a message points](#where-a-message-points) under the same
Python: a holding call found its position from its caller's frame
(`f_lasti` in `co_positions()`), and the `ast.Call` at that position in
the file read through `linecache`. Every item took its own line: strings
before and after a starred argument, a string held in a variable, the
two rows of a helper spread with `*` (the helper's line), a group's
`rows=` tuple with a starred helper in it, and a group whose `rows=` is
a helper's call. With two starred arguments, the items they gave fell
back to the call's line and their index, and a string after them took
its own line.

A fourth, also in the MR's description, ran the repository's ty (0.0.84,
with warnings as errors, as the repository runs it) over `group`'s and
`ringed`'s overloads as [The Python types](#the-python-types-planpy) and
[Helpers](#helpers-that-write-a-techniques-rows-and-arrangements-step-7-gate-open)
sketch them, on stand-ins for the types. It accepted the forms that the
proposal writes: rows written out with or without `claim=` and `ring=`,
a helper's value as `rows=` with `extent=` or `columns=`, one between a
ring's tap rows, and `ringed` with either. It refused each of these:
`claim=` beside a `Claimed` given as `rows=`, beside one among a tuple's
items, and beside a tuple typed as able to hold one, for `group` and for
`ringed`; `ring=` beside a `Claimed` given as `rows=`; and a string as
`rows=`. For `claim=` beside a `Claimed`, its message names the `rows=`
argument, as the one overload that takes `claim=` wants a tuple of items
there; for `ring=` beside one, it says that no overload matches. With a
`ty: ignore` comment on each refused call it passed, and with `ring=`
added to `group`'s overload for a `Claimed`, or `claim=` to `ringed`'s,
it failed on the calls that they then accepted: an ignore comment that
matches nothing is ty's `unused-ignore-comment`, a warning.
