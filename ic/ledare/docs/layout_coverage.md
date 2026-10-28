# Layout coverage

The layout techniques that analog designers and layout engineers use, set
against what Ledare can express today. It is a cheap measure of how
complete Ledare's layout vocabulary is: the stress-test blocks measure
what a gap costs a block, and this table says where the gaps are,
including those that no block has met yet. MOSFETs come first, in detail,
then resistors, MIM capacitors and, briefly, the devices that the PDKs
have and Ledare's descriptors don't (bipolar transistors, diodes, MOM and
MOS capacitors). What belongs to the chip rather than to a block (ESD,
pads, seal rings, the chip's fill) is left out.

[layout.md](layout.md) describes the ways a block draws: rows of
transistors, routed from routing pictures or by authored routing, blocks
of blocks, passives and shapes.

## Direction

The aim is design led by agents: a block offers implementation alternatives
as parameters, and a sweep compares them after layout. An agent can then
explore sizes and techniques together, perhaps with a solver that writes
pictures. [Concepts](concepts.md#where-layout-is-going-techniques-stated-not-drawn)
states the four parts each technique needs: a way to state the choice, a
drawing rule, an independent check and a reward or schematic requirement.

ALIGN and MAGICAL infer constraints from a netlist and leave placement and
routing to an algorithm, so a constraint's effect depends on that
algorithm's other choices. BAG generators instead encode placement and
routing in each block. Ledare's vocabulary makes techniques explicit,
checked choices that different designs can use. Shapes remain available
for what the vocabulary cannot express.

A technique may arrive before it has all four parts, for a designer to
choose by hand. A search needs all four: dummies cost area, but no current
netlist models the etch or stress effects they even out; matching intent
can require them. A cross-coupled quad costs wiring, and a gradient test
can measure its offset benefit where Monte Carlo alone cannot; that
benefit can fall short of its cost, as the comparators' plain pairs show
(their READMEs' "Plain pair or quad"). The coverage table records what
each technique has and what is still missing.

## Reading the table

Each technique is a row: what it is for; how Ledare expresses it today,
and the file that does it; its status; how Ledare can check it; and the
stress-test findings that point at it.

**Status:**

* **yes**: Ledare expresses it today, in a block's rows, a routing
  picture, a schematic declaration or the layout API, for the cases a
  block meets.
* **partly**: Ledare expresses some of it; the gap kinds after it are for
  the rest.
* **no**: Ledare can't express it; the gap kinds say what it would take.

Raw shapes (`add`) can draw any rectangle, so they would make every
technique a yes. A technique counts as expressed by the layout API where
its calls (`wire`, `route`, `via`, `column`, `pin`, `substrate_tap`, the
passives) draw it, on what a generator can reach: passives' terminals,
instances' pins, and the rows' contacts and terminals, which native
placement gives out (`NativeRows`). It doesn't count where a block would
have to draw diffusion, implants and wells rectangle by rectangle.
Whether a block already does it doesn't matter.

**Gap kinds:**

* *intent*: a declaration of what matters (which nets are critical,
  sensitive or carry current, which devices must match and how well), as
  `Symmetric` and `Mirrored` in `intents=` declare mirror images.
* *library*: something that the library (native placement, the lowering
  of pictures and authored routing, the passives) can't draw yet.
* *picture*: something that a block's rows, or a routing picture on them,
  can't say.
* *out of scope*: something that a block's layout doesn't do; the row says
  what does (the hierarchy, the passives, raw shapes, the chip).

**Picture**, in the table and the stress tests' findings, is what a
block's rows say: the order of the devices' places in each row, the axis,
the tap rows and each row's turning, from the top down. Blocks wrote them
as a picture's lines until !50, then as the rows engine's items, and
declare them now for native placement (`row("M1 M2 | M1 M2", name="pair",
sd="up")`, `tap("vss", name="ground")`; see [layout.md](layout.md#rows)).
A *routing picture* ([pictures.md](pictures.md)) draws the routing on
those rows, with the symmetry declarations and the techniques that it
states beside it; the table names it so, and the gap kind *picture* is
for both.

**The plan**, in the findings and in the table's history, was the format
designed in !28
([proposals/done/rows_scaffolding.md](proposals/done/rows_scaffolding.md)):
the rows engine's decisions as data, a `Plan` with a placement `Stack`,
which a block's layout generator could edit before the rows were drawn,
or write in full, from step 1c (!44). It went with the rows engine in
!230 ([proposals/done/composition.md](proposals/done/composition.md), step 9), and
with it the status **plan** (only a plan expressed it, not a block's
rows) and the gap kind *plan option* (a choice that the plan format could
offer, as a crossing's channel, !56, and style), which the table had
until then.

**Checks:**

* DRC, LVS: the block's `_drc` and `_lvs` tests, and before them
  `Layout.finish` (connections and pins) and the rows' check of each row's
  distance to its tap. LVS runs netgen with the PDK's own setup, which
  compares connections and sizes but drops the junctions' areas and
  perimeters (`as`, `ad`, `ps`, `pd`) and treats a MOSFET's source and
  drain as interchangeable, on both PDKs.
* sym: the symmetry test, `_symmetry` (`mirror.py`), which compares each
  capacitance and resistance of a net with its mirror image's, within
  0.01 fF plus 1 % and 1 Ω plus 2 %. It compares only nets that the
  schematic's symmetric and mirrored pairs give an image; and the members
  of matched groups of MOSFETs by their wiring's drops at the operating
  point that the spec names (moderate and precise), and by their drains'
  coupling where the pairs don't compare it (precise).
* post: the spec run on the extracted netlist (`_postlayout`), with
  coupling capacitance, wire resistance and the junctions as drawn. It
  sees a parasitic only through what the spec measures.
* MC: Monte Carlo in the spec, random mismatch per device (per finger
  after extraction). It has no gradients.
* grad: a spec's test under gradients across the die (`Gradients`,
  proposals/done/gradient.md), which shifts each finger's threshold or current
  factor by its place along a direction, before layout at the places of
  the drawn cell and after it at the extracted devices', and bounds the
  offset per unit of gradient. Linear gradients only, at the sizes that
  `ic/blocks/process.py` assumes for every spec. The specs of the blocks
  that proposals/done/gradient.md's step 5 lists, whose pairs or arrays are
  drawn to cancel them or plain by choice, have one: the low-offset
  OTA's, the preamplifier's, the StrongARM's and the double tail's (from
  where their regeneration starts), the folded cascode's and the mirror
  bank's (of its outputs' ratios). The Miller OTA's, which came after the
  step, hasn't, nor has the current mirror's, which the step didn't list
  (see "Gradients" in ic/blocks/README.md).
* geom: a test of a placement's geometry. The capacitor array has one
  (`ic/blocks/cdac/cdac_placement_test.py`), which checks that each
  capacitor's centroid is at the array's centre and that its units are
  spread to the edges in proportion; for transistors, see match.
* pins: `Layout.finish`'s check of a cell's pins (`pinning.py`, !49), from
  the drawn cell: that each port's pins reach the edge where its
  schematic says that a parent joins it (`unreached`), and that the pins
  whose places along their edges the block's parameters state are
  centred there (`misplaced`).
* match: the matching test, `_matching` (`matching.py`), which measures
  each matched group of transistors that the schematic declares, its
  placed blocks' included, by the rules of its level, from the fingers
  that `fingers.py` recognises in the drawn cell (see "Checks" in
  [layout.md](layout.md#checks)). The rule that a row names is in
  brackets. It checks a technique only where a block declares a group,
  as every block whose transistors must match does since
  proposals/done/matching.md's step 4, listing what its layout falls short of
  in `known_mismatches`; groups of resistors and capacitors have no rules
  yet.
* none: nothing in Ledare checks it, for one of two reasons, or both,
  which the rows give in brackets. *Not modelled*: no simulation can show
  the effect, as the models don't have it or the netlists don't give them
  what it depends on (die stress and well proximity on both PDKs, and
  gradients beyond the linear ones that grad applies; the diffusion
  length's stress, which GF180MCU's models don't have and SKY130's get no
  SA or SB for, see its row; and no thermal model computes differences of
  temperature between devices). *No check*: it could be measured, but
  nothing does. Most of what matching asks of a layout is geometry (a
  centroid, the spread of a device's units, the gates' orientation, which
  side the sources face, the distances from a gate to its diffusion's and
  its well's edges), which the matching test computes from each finger's
  place in the drawn cell.

**Findings** are cited by MR and number: !33/4 is finding 4 under "Layout
findings" in the README of the block of !33. They are those of the first
stress-test blocks, whose MRs are open, as of these commits (2026-10-16):

| MR | Block | Branch, commit | README |
|---|---|---|---|
| !33 | StrongARM comparator, sized to pass on SKY130 | `t3code/strongarm-sky130`, 39a6a9f | `ic/blocks/strongarm/README.md` |
| !34 | Mirror bank: binary-weighted sinks in a common-centroid array | `t3code/mirror-bank`, 565ee40 | `ic/blocks/mirror_bank/README.md` |
| !36 | Double-tail comparator | `t3code/double-tail`, c1c7c44 | `ic/blocks/double_tail/README.md` |
| !38 | OTA variants: fast, and low-offset with quads | `t3code/ota-variants`, 9174fd7 | `ic/blocks/ota/README.md` |

Files are under `ic/ledare/layout/` unless the path says otherwise.

## MOSFETs: matching

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Mirror symmetry about an axis | The two halves of a differential circuit drawn as mirror images, so that their devices and wiring match | Picture: `\|` (`M1 \| M2`). Schematic: `Symmetric(...)` in `intents` for pairs that are a symmetry of the circuit, `Mirrored(...)` in `intents` for pairs mirrored only to match them. `Layout._check_pairs` (`layout.py`) checks that the rows and the schematic agree; `rows/mirroring.py` maps devices and nets to their images. A routing picture draws both sides' wiring and declares its symmetry (`mirror_x`, pictures.md, "Symmetry"); frames side by side each have an axis of their own (`frame=`). The rows mirror about a vertical axis only; a picture's `mirror_y` declares rows that the block wrote as each other's images top to bottom, as the mirror bank's are | yes | sym; DRC, LVS; MC; grad (the offset or the ratios per unit of gradient: the low-offset OTA's, the preamplifier's, the comparators', the folded cascode's and the mirror bank's specs) | !36/4, !38/1, !38/10 |
| Common centroid in one dimension | Each device's fingers placed about one centre along a row (ABBA), so that a linear gradient along it changes both alike | Picture: the order of places, `M2 M1 M2` without an axis (`ic/blocks/current_mirror`) or `M1 M2 \| M2 M1` with one; a device's fingers are split evenly between its places (`rows/planning.py`). Without an axis, the wiring is what the routing picture draws: the current mirror's collects its output's drains on one track across the row and ties its input's drains to their gates in the row (`iin.sd+g`), with no column. The rows engine put a net's column at its terminals' upper median, so that where every net's terminals were symmetric about the row's middle, every column went right of it | yes | DRC, LVS; sym compares nothing between the two devices as mirror images (each is its own image, or there is no axis), but compares a declared group of MOSFETs' members by their drops in the wiring (moderate) and their drains' coupling (precise), which a centroid doesn't make equal (the current mirror's, whose sources' drops are within their limit); match (common centroid, dispersion); grad where a spec measures gradients (the folded cascode's, whose mirror load is ABBA BAAB in one row); none for higher-order gradients (not modelled) | !34/6 |
| Common centroid in two dimensions | A ratioed group's units (a mirror bank, a DAC's sources) in pairs about the array's centre, so that linear gradients in both directions cancel, and spread over the array, near its centre and its edges in proportion (dispersion), so that higher-order gradients (from stress or heat) are reduced | Picture: several rows, the lower ones written as the upper ones turned half a turn, with an axis (the mirror bank's six rows of three units, !34); the spread of the units is the picture's too, and each row's turning its declaration's (`sd`), which the bank alternates so that its rows face each other in pairs. A routing picture declares the array its own image top to bottom (`mirror_y(r0="r5", ...)`, pictures.md, "Symmetry"), which `expand` checks against the picture and the lowering keeps, the gaps that it derives within the declaration each other's images; `draw` refuses a matched group whose centroids the gaps that it derives could move apart. Nothing knows the array's centre: a symmetry declaration states the array's point symmetry where a picture declares one, and no intent asks for it | partly: picture, intent | DRC, LVS; sym compares devices that are each other's images, and a declared group of MOSFETs' members by their drops and coupling (the mirror bank's, whose outputs' drains fall short of the same coupling), not a device's units among themselves; match (common centroid, dispersion, per unit); grad (the mirror bank's spec, of each output's ratio); none for higher-order gradients (not modelled) | !34/4, !34/7, !34/10 |
| Cross-coupled quad | A pair in four places on the diagonals (AB over BA on each side), so that both devices have one centroid and a linear gradient along x or along y changes both alike: the usual layout of a low-offset input pair | Picture: `M1 M2 \| M1 M2` over `M2 M1 \| M2 M1` (`ic/blocks/preamp/preamp_layout.py`; the low-offset OTA's pair and load, !38; the resistor-load preamplifier's pair, a tap row between its rows; the folded cascode's sinks and input pair). A routing picture crosses the nets that then cross the axis in the channel where it draws their tracks, each pair on four `m2` tracks with runs that end at nothing, which a `half_turn` over the crossing's lines holds (pictures.md, "Ends at nothing"): the preamplifier's above its supply's tap row, the low-offset OTA's inputs above its pair, the folded cascode's folding nodes between its lower sink row and its input pair. The rows engine crossed them above the top row, or, from !56, in the channel where a `crossing("inp")` item stood, between the quad's rows or next to them, and couldn't face the quad's two rows, as a net had one track per channel; the double tail's and the StrongARM's rows-engine layouts offered their pairs so (`input_pair`, `quad_crossings`) until they were removed, and neither adopted them: their specs' gradient tests measure what the quad buys, which at the gradients that the specs assume is microvolts, and their parameter files stated the plain pair, as their pictures draw it (their READMEs' "Plain pair or quad") | yes | sym; post (the crossings' cost); MC; match (common centroid, dispersion, compactness: a crossing between the quad's rows spreads them past its 5 µm); grad for what the quad gains (the low-offset OTA's, the preamplifier's, the folded cascode's and the comparators' specs) | !33/3, !36/1, !36/2, !38/3, !38/4, !38/10 |
| Interdigitation | Two devices' fingers alternated along a row (ABAB), so that a gradient along it changes both nearly alike | Picture: `M1 M2 M1 M2`, or `M1 M2 \| M1 M2` with an axis; fingers split evenly between places (`rows/planning.py`) | yes | DRC, LVS; sym if mirrored; MC; match (interdigitation); grad where a spec measures gradients (the low-offset OTA's, the preamplifier's, the comparators', the folded cascode's and the mirror bank's; not the Miller OTA's, whose pair and load are interdigitated); none for higher-order gradients (not modelled) | !33/3, !34/10 |
| Unit devices | Ratios made of whole numbers of one unit transistor, so that edges, contacts and junctions scale with the ratio | Schematic: `nmos(w=, l=, fingers=, multiplier=)` of a device class, or `nmos_of` of a `ledare.MosfetSize` (`ic/ledare/pdk/pdk.py`); a device's fingers × multiplier are split evenly between all its places in the picture, in one row or several (the quad's M1 and M2 are in two rows, the mirror bank's M4 in four) | yes | LVS (sizes); MC; post; match (unit devices: every finger of one width and length, which LVS, adding parallel fingers' widths, doesn't check) | !34/10 |
| Dummies | Unused fingers at the ends of a matched row, so that the end fingers have the neighbours (poly, diffusion, etch) that the inner ones have | Picture: `row(..., dummies=n)` (`Transistors.dummies`, proposals/done/matching.md's step 6; layout.md, "Dummies"), n fingers of the end finger's width and length at each outer end of a row, sharing its end region: their sources and drains on its net, their gates on the row's bulk, tied where they are if the row ends on its bulk, otherwise routed to it as a gate; a row with dummies is flipped to end on its bulk where it can (`mos.py`, `rows/planning.py`). The layout reports them in its cell, and LVS compares them as devices of the module. The mirror bank chooses them in place of its schematic `MD`, the current DAC at its source rows' ends, and the resistor-load preamplifier at every row's ends; the other blocks don't yet, each for what its `known_mismatches` says they would cost (routed gates, rows turned otherwise, 3.3 to 51 % of the area). They don't reach diffusion ends inside a row (at an axis, beside fingers of another width), which a row can't state | partly: picture, library | LVS (as devices that the cell reports); `finish` (each row's dummies at its ends, from the drawn cell); match (dummies: a gate beside every matched finger on both sides; compactness lets dummies into a group's array); none for what they do (not modelled: see diffusion length and well proximity below) | !33/8, !34/2, !34/11, !36/8, !38/7 |
| Same gate orientation | Matched gates all in one direction, so that orientation-dependent mobility, stress and lithography don't tell them apart | By rule: every gate that rows draw runs along y (`mos.py`) | yes | match (gate direction), for raw shapes and blocks placed turned; none for what it does (not modelled) | |
| Same current direction | Matched devices conducting the same way, source on the same side, so that source-drain asymmetries (an angled implant's shadow) don't tell them apart | Not stated: each finger group is turned to share diffusion with its neighbours (`rows/planning.py`), and mirroring reverses each finger, so a mirrored pair of one finger each conducts in opposite directions; an even number of fingers per device has as many each way. A row's declaration states no flips; the rows engine's plan (!28) left them out too, as they change with finger counts, and its open question `joins=` would have stated shared diffusion on a row | no: picture | match (current direction: the same fraction of each member's sources on one side, from the drawn cell); none for what it does (not modelled: the models have no source-drain asymmetry) | !33/8 |
| Proximity | Matched devices as close together as they can be, so that a gradient between them is small | Picture: neighbouring places in a row, neighbouring rows, one above the other in a frame, with a channel between rows (`rows/stacking.py`), and frames side by side (`Layout.place_frames`): the StrongARM's pair halves are 4.6 µm apart, centroid to centroid, in its drawn picture on SKY130 (6.1 µm on GF180MCU), and 7.1 µm with its NMOS in one row, `M0 M1 M3 \| M4 M2 M0` (!33 README); a quad would put them on one centroid | partly: picture | match (distance, compactness); grad (the comparators' specs measure what their plain pairs' distance costs: 4 to 7 µm, µV of offset per mV/mm); none for higher-order gradients (not modelled) | !33/9, !38/8 |
| Gate pitch and poly neighbours | Every matched gate with poly neighbours at the same spacing, so that lithography and poly density treat them alike | By rule within a run of shared diffusion: fingers at one pitch, and a gap where neighbours don't share (`mos.py`, `rows/planning.py`). End gates get neighbours only from dummies: a row's own (`dummies=`), of the end finger's length, or schematic devices | partly: picture, library | match (dummies: a neighbour on both sides, not its spacing); none for the pitch (lithography isn't modelled; and no check) | !33/8, !36/8 |
| Diffusion length (LOD) | Every matched finger the same distance from its gate to the diffusion's edges, as STI stress shifts threshold and mobility by it | Partly by the picture: a row's places share diffusion where they can, and dummies extend it; nothing states it per finger. In the mirror bank on GF180MCU, an end unit's outer finger has 9.0 µm of diffusion beyond its gate, its inner one 17.5 µm and a centre unit's 26.0 µm (8.5, 16.8 and 25.1 µm on SKY130; !34/7) | partly: picture | match (same diffusion lengths: each member's mean of BSIM4's 1/(SA + L/2) + 1/(SB + L/2)); none in simulation (not modelled). On SKY130 the models have stress terms (`ku0` and `kvth0` of the NMOS, the PMOS's `ku0_diff` and `kvth0_diff`, relative to `saref` and `sbref`), but no transistor gets an SA or SB: the netlister gives it its junctions' areas and perimeters besides its size, and Magic, as the PDKs' tech files set it up, extracts `l`, `w` and the same. On GF180MCU the terms are zero (`ku0`, `kvth0` and `kvsat` in every card of `sm141064.ngspice`), so SA and SB would change nothing. `fingers.py` computes each finger's SA and SB from the drawn cell (the run of diffusion it is in), which the matching test compares | !34/7, !34/11, !38/7 |
| Well proximity | Matched devices far from well edges, and equally far, as implant scattered from the well's edge shifts thresholds | A picture can put a tap row between a well and an NMOS row (the low-offset OTA keeps its pair away from the load's well so, !38). A well spans its frame's rows (`rows/stacking.py`), so a row's end fingers are nearer its edge than its middle ones, alike on both sides of an axis, with no margin to choose | partly: library | match (same well edges: BSIM4's weighting of the distances to the n-wells' edges, per member); none in simulation (not modelled). Neither PDK's models have well proximity (SKY130's have no WPE parameters; GF180MCU's set `wpemod` and its coefficients to 0), so well distances in the extracted netlist would change nothing. `fingers.py` gives each finger the n-wells' edges within 20 µm, from the drawn cell, which the matching test compares | !38/6, !38/7 |
| Metal over matched devices | No unrelated metal over matched gates, or the same metal over each, as metal above a channel changes its stress and hydrogen passivation and couples to its gate | A routing picture draws each net's metal where the block wants it, over the rows or beside them, and states rows kept clear, `clear("pair")`, of every other net's metal on any layer (pictures.md, "Techniques"), as the OTA's picture layouts do, the low-offset OTA's both its quads, the current DAC's its sources' rows, whose picture also draws no metal over their gates but one `vss` track across each row and, on SKY130, the edges of `ibias`'s column over a sixth of a percent of the middle members', so that its precise group meets the same metal, the resistor-load preamplifier's its quad, whose inputs' and outputs' columns stand beside it, where the rows engine's crossed 10.6 % of each member's gates, and the Miller OTA's its pair and its mirror, whose mirror's gates join M3's drains in its row (`x.sd+g`), so that x's column ends above it and only y's crosses it, on sky130A, on the axis, over its middle contact, the members' gates alike either side. Nothing states the same metal over each member, which a picture draws or doesn't. The rows engine put an `m3` column on every net in more than one place and every port's over the cell's height unless its plan's `Port` made it reach one edge, so columns crossed the transistor rows between; a group whose columns were clear (`group(name="pair", columns="clear", rows=(...))`, proposals/groups.md's step 10, !69) kept the columns of nets that weren't its own beside its rows' diffusion, but its own nets' columns still crossed it, and so a member's gates, as a quad's inputs crossed each other's; and without an axis, a common centroid's columns all went right of its middle (!34/6) | partly: picture | `clear` (`expand`, against the picture, and `finish`, from the drawn cell: `techniques.uncleared_rows`); sym (coupling, between mirror images); post (coupling, where the spec measures it); match (same metal, no unrelated metal: which nets' metal crosses which member, a parent's wires over its blocks included); none for stress and passivation (not modelled) | !34/6 |
| Mechanical stress across the die | Matched devices away from stress (die edges and corners, pads, the package), on a common centroid that cancels a stress gradient | Nothing at a block's level beyond common centroid and orientation (above); where a block is on the die is the chip's | no: out of scope (the chip's floorplan) | none (not modelled) | |
| Thermal symmetry | Matched devices on one isotherm of the heat sources (output stages, power devices), or about them in common centroid | Nothing knows which devices dissipate; a heat source on a picture's axis is symmetric by construction, one elsewhere isn't | no: intent, out of scope (heat sources in other blocks are the chip's) | none (not modelled: simulations are at one temperature, and no thermal model computes self-heating or coupling) | |
| What must match, and how well | Tell the layout and its checks which devices form a matched group, of what ratio, and how closely they must match | Schematic: `*minimal_match(members)`, `*moderate_match(members)` or `*precise_match(members)` in `intents=` declares a matched group (`MatchGroup` in `ic/ledare/circuit/circuit.proto`) at a level, minimal, moderate or precise, of parts of one kind and one unit, whose numbers of units state a ratio; validation checks the explicit requirements, kind and unit; requirements on the same members combine additively (`ic/ledare/circuit/validate.py`). The capacitor array's group is precise, the divider's moderate, and every block whose transistors must match declares its groups, its README saying why each has its level (proposals/done/matching.md's step 4). Pairs: `Symmetric` and `Mirrored` in `intents=`, which a picture with an axis must mirror; `ParasiticSymmetry()` separately requests electrical equality. The rows don't read a group; the matching test and the symmetry test do. A block lists the rules that its layout falls short of on purpose in `known_mismatches`, which both tests read | yes | sym (pairs, and groups' drops and coupling at the spec's operating point); MC (random mismatch, against the spec's limits); match (groups of transistors, against their levels); grad (the offset, or a ratio's error, per unit of a linear gradient, against the spec's limits: the low-offset OTA's, the preamplifier's, the comparators', the folded cascode's and the mirror bank's); none for groups of resistors and capacitors (no rules yet) or gradients beyond linear ones (not modelled) | !34/7, !36/4, !38/10 |

## MOSFETs: building the devices

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Row orientation (which side the sources face) | Sources towards the supply's rail, the drains of facing rows into one channel, gates away from aggressors | Picture: a block states every row's turning in its declaration, `row("M5 M0 \| M0 M5", name="tail", sd="up")` or `"down"`, which `place_rows` requires (layout.md, "Rows"), and its routing picture draws on the rows so turned. The rows engine turned the rows that a block left open so that nets were joined in the fewest places, every net's places counted alike, ties broken by the order it listed the ways, and decided the columns and the tracks for the turnings stated (!50) | yes | post; sym | !33/5, !34/1, !36/5, !38/9 |
| Shared diffusion and stacked devices | Neighbours on one net share a source or drain (series stacks, a latch beside its reset switch), for less junction and area | By rule: neighbouring finger groups share their facing ends where these are on one net and their fingers are of one width (`_flips` in `rows/planning.py`); between widths, a gap and two junctions, not a step in the diffusion | partly: library | post (the junctions as drawn; the schematic gives a device that shares diffusion the junctions of a device alone, decisions/netlists_and_simulation.md); LVS checks the connections only | !33/4, !36/7 |
| Fingers with the drains inside | A wide device split into fingers with its fast or sensitive terminal (usually the drain) in the inner regions, for less junction on it | Schematic: `fingers`. Which terminal is at a group's ends follows from sharing with its neighbours (with an even number of fingers both ends are one terminal), not from a choice (`_flips` in `rows/planning.py`). A row's declaration states no flips; the rows engine's plan (!28) left them out too, and its open question `joins=` would have stated it | partly: picture | post (junctions); not LVS, to which source and drain are interchangeable | |
| Gate contacts | Gates contacted often enough, and at both ends of wide fingers, that their resistance costs neither speed nor noise | By rule: a poly head per finger group (or per run of neighbouring groups on one gate net), on the gates' side of the row, contacted along its length (`mos.py`); neither side nor density is a choice | partly: library | post sees the heads' and contacts' resistance; the resistance along a finger, and its noise, are in neither the extraction (the gate over the channel is the device) nor the models (`rgatemod` = 0 on both PDKs), so nothing checks it (not modelled) | !34/9 |

## Routing

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Symmetric and matched wiring | A net and its mirror image with wiring of the same length, layers, vias and surroundings, so that the layout adds no systematic offset | A routing picture draws both sides' wiring and declares its symmetry, `mirror_x(x="out", inp="inn", X="O")`, and `half_turn` or `mirror_y` where wiring turns or rows are each other's images (pictures.md, "Symmetry"): `expand` checks the drawing against the declarations, and the lowering keeps each point and its image as a geometric correspondence, a point that is its own image on the axis. A net that is its own image (a mirror's `vss`) is drawn symmetric about the axis, but its branches to different units are alike only as far as the picture draws them so. The rows engine routed each net that the schematic's pairs gave an image as its image by rule, columns at x and -x, tracks on one index | yes | sym; post; the symmetry declarations (`expand`, against the picture: `Expansion.asymmetric`, which the block's picture test in `ic/framework_tests` pins) | !34/1, !34/7 |
| Balancing wiring where the circuit isn't symmetric (dummy wiring) | Where the circuit isn't symmetric (a mirror load's diode on one side), wiring added so that the symmetric nets still see the same on both sides | A routing picture draws it: a symmetry declaration may pair two nets that the circuit doesn't make each other's images, as the OTA's pairs its diode's `x` with `out` (`mirror_x(x="out", ...)`), whose wiring it then holds mirror images (`x`'s column and track are `out`'s, its `m2` going on to the load's gate on the axis), and the picture draws what else balances a pair, as the low-offset OTA's draws an `m2` strip of `vss` over its substrate tap's rail, so that its inputs, crossing next to it, couple to `vdd` alike (`ota_low_offset_layout.py`). `expand` lists what no declaration matches. The rows engine did it by rule: two nets that the rows mirrored only to each other were twins, whose columns and tracks were mirror images, and other nets without an image got tracks across both sides, each its own mirror image, which a plan could edit (`twins`, !28); a lost net's column without a twin could still stand beside one net of a pair and not the other | yes | sym (it lists the nets it can't compare); the symmetry declarations (`expand`, against the picture: `Expansion.asymmetric`) | !38/1, !38/3 |
| Crossovers of differential nets | Two nets that swap sides (a latch's outputs, a quad's nets) cross so that both see the same | A routing picture draws each crossing in the channel where it draws its tracks: on four `m2` tracks of its own, between two that are mirror images, each net running on the other's tracks towards the axis and ending at nothing where its image holds it, under a `mirror_x` and a `half_turn` over the crossing's lines (pictures.md, "Ends at nothing"; decisions/authored_routing.md, "Nets that cross the axis cross on four `m2` tracks, between two that are mirror images"), as the preamplifiers', the low-offset OTA's, the folded cascode's (each pair in the channel where its contacts are), the Miller OTA's and the StrongARM's alternative's do; or otherwise, as the StrongARM's outputs cross on three levels between two `vdd` tracks and the double tail's feedback on two `m4` lines. Which net rises, the pairs' order and which columns are pins are the picture's too. The rows engine crossed each pair by rule on four `m2` tracks of its own above the top row, pairs one above the other, and its plan (!28) stated the pairs' order, which net rose, the style (four tracks, or two, one per net with different surroundings), the pins (one column of each net, or both from !49) and, from !56, the channel, which a block's `crossing("inp")` item placed between two rows | partly: intent | sym; post; the symmetry declarations (`expand`, against the picture: `Expansion.asymmetric`) | !33/1, !33/3, !34/4, !36/1, !38/5 |
| Coupling between a pair's two nets | Little capacitance between the two nets of a pair where it counts twice, as between a comparator's integrating nodes or a latch's outputs | No circuit-specific requirement is stated, and `Spec.coupling` leaves a net's image out of its aggressors. A routing picture keeps a pair's nets apart where it draws them so, as the resistor-load preamplifier's keeps its outputs apart by order, an input's column between their columns and its sources' track between their tracks; a spacing of the two, `spacing(("outn",), ("outp",), times=2)`, would hold on every shape of theirs, and so spread the four adjacent tracks that they cross on, as a spacing over some of their lines can't be stated (proposals/routing_pictures.md, gap 12). The rows engine's plan offered a two-track crossing, which took the StrongARM's output-to-output coupling from 1.364 to 0.923 fF on gf180mcuD in its experiment, and packed a pair's columns next to each other | partly: intent, picture | post, where the spec measures it (!36/2: in the wanted picture, a 3-sigma offset of 18.5 mV, 16.2 mV without the 3.7 fF between `fn` and `fp`); sym can't, as both nets have the same | !33/1, !36/2, !38/3 |
| Short critical nets | The nets whose capacitance or resistance sets speed, gain or noise kept short | Picture: a net's devices next to each other, in neighbouring rows, and the rows' turning (`sd`). A routing picture draws each net's tracks and columns where the block wants them, and a port's pin only as far as an arrow takes it, to the edge where the schematic says that a parent joins it (pictures.md, "Pins at the cell's edge"); with an arrow or a symmetry declaration, the lowering places the whole picture by its wires' length. The rows engine joined nets in as few places as it could, every net alike, and gave every port a column over the cell's height unless its plan's `Port` made it reach one edge (!49) | partly: intent | post | !33/1, !33/2, !33/5, !36/5, !38/1, !38/2 |
| Aggressors away from sensitive nets | Switching nets (clocks, outputs, a DAC's switches) kept away from high-impedance and input nets, to limit coupling and kickback | A routing picture places each net's tracks and columns, which decides who is beside whom, and states a distance between nets' metal, `spacing(a, b, times=k)`, a whole number of each layer's least spacing on every routed shape from `m2` up, which the lowering keeps (pictures.md, "Techniques"), as the StrongARM's picture keeps its clock from its outputs; not the rows' own metal, `m1` and below, which the lowering can't move. [proposals/coupling.md](proposals/coupling.md) implements `Sensitive` and `Aggressor` in `intents=` and `Spec.coupling`, measuring extracted wiring into each classified signal; explicit Spec limits check regressions, and nothing in the layout reads the classes. In the rows engine, the rows moved a net's terminals, and so its column (the double-tail's input pair at the ends of its row, away from the outputs' columns, !36); its default columns were ordered by those classes, then kind, reach and name, and a plan stated a distance between nets' columns (`Stack.spacing`), with which the mirror bank met coupling.md's evidence gate, a transient improvement that kept the metal-coverage equality that its shield lost on GF180MCU (coupling.md, steps 3 and 4) | partly: intent, library | post, where the spec measures the effect (the double-tail's kickback; the mirror bank's nominal output-step regression test, whose DAC-derived sampling budget is still gated); sym doesn't see a net coupling unequally to a pair's two nets (!36/4); a picture's spacing: `finish` from the drawn cell (`techniques.unspaced_nets`) | !33/2, !33/6, !34/3, !36/3, !36/4, !36/6, !36/10 |
| Shielding | A grounded wire between an aggressor and a victim, or a grounded plane under a sensitive net | Raw shapes: the capacitor array's `vss` tracks at the edges of each channel (`ic/blocks/cdac/cdac_layout.py`). In rows, tap rows shield rows from each other, and a routing picture states a net's columns shielded, `shield("ibias", by="vss")`: its vertical runs on `m3` and above flanked by the shield net's, nearest on both sides, landing on its rails or being its port (pictures.md, "Techniques"), as the mirror bank's picture does. A shield of a net's tracks, or a plane under it, can't be stated; coupling.md gates the tracks' on a block whose tracks carry a share of the coupling that a bench sees (its step 5). In coupling.md's spike, `vss` between the mirror bank's `ibias` and `outd` took 46 % (GF180MCU) and 30 % (SKY130) of their coupling in no area, and a plane under two wires nothing, as Magic extracts it; the rows engine's plans stated shield columns (`Stack.shield`, coupling.md's step 2) | partly: intent, library | post (the capacitor array's DNL: 0.06 LSB without its shields, 0.005 with them, on SKY130); a picture's shield: `expand` against the picture and `finish` from the drawn cell (`techniques.unshielded_columns`) | !33/6, !36/10 |
| Kelvin connections | A voltage sensed at a device's terminal on a wire that carries no current, apart from the wire that does (a mirror's sources, a sense resistor) | Raw shapes: a second wire of a net from a passive's terminal (`route`, `wire` in `layout.py`). In rows, native placement gives out the contacts (`NativeRows`) that a routing picture or authored routing joins, but nothing states a sense wire; the rows engine routed each net as one tree and gave out no terminals | partly: intent, library | sym (a declared group of MOSFETs' members' drops on the nets that they share, a mirror's sources among them, at the spec's operating point, from moderate up; the mirrors' sources are within their limits); post (extraction has the wiring's resistance, so a drop shows where the spec measures it) | !34/1 |
| Star connections | The returns of several branches joined at one point, so that one branch's current doesn't move another's reference | Raw shapes: wires from passives' terminals or blocks' pins to one point (`wire`, `via`); `connect` joins blocks' pins with one horizontal wire instead. In rows, a routing picture joins a net's wires where it draws them, so it can bring several branches to one via, but nothing states a star, and where the net meets the parent is the parent's; the rows engine joined a net's tracks by its columns wherever they were | partly: intent | post | !34/1 |
| Widths for current and IR drop | Wires that carry current (tails, supplies, a mirror's sources) wide enough that their drops don't matter | A routing picture states a width of nets, `width(("vdd", "vvdd"), nm)`, which the lowering draws on their wires from `m2` up (`Design.width`), and native placement a tap's rail's, `place_rows(..., rail_widths=...)` (pictures.md, "Techniques"), as the power switch's picture does, and the current DAC's of its sources' return, the first stated for a matched group's drops (its README's finding 8). Raw shapes: `wire(..., width=)` and `column(..., width=)`, and `connect(net, width=)` between blocks (`layout.py`). A contact's `m1` stubs and straps, in its lane, keep the least width that the rows' contacts set; the rows engine drew every strap, track and column at its layer's minimum width, or its vias' pads' | partly: library (a contact's `m1`) | sym (the drops of a declared group of MOSFETs' members, a mirror's sources among them, at the spec's operating point, within a tenth of their random mismatch, from moderate up; the blocks' groups are within it); post (extraction has the wires' resistance: the power switch's drop fails at least width on both PDKs); a picture's width: `finish` from the drawn cell (`techniques.narrow_wires`) | !33/7, !34/1, !36/9 |
| Via arrays | Several cuts where current flows or resistance must be low and alike, and for yield | By rule, where wires of a stated width meet (routing.md, "Wire widths"): the largest array that the narrowest of them holds, GF180MCU's large arrays at their larger space. Raw shapes: `via` draws one cut per level (`layout.py`), so an array is a loop of calls. A contact's via stays one cut, in its lane, and so does every via that no wire of a stated width meets; the rows engine joined each track and rail with one via of each level | partly: library (a contact's via, one cut in its lane) | post (vias are extracted: 4.5 Ω for each from a track to a column of the mirror bank's `vss`, !34/1); none for yield | !34/1 |
| Electromigration | Current density in wires and vias within the foundry's limit for the circuit's lifetime | A width of a path's wires and arrays where they meet can be stated (above), but no currents are declared, and the PDK descriptors have no current-density rules; the folded cascode's parameters state its supplies 0.90 µm wide for the manual's 0.67 mA per µm at 125 °C and two cuts a level where they meet (decisions/blocks.md, "The folded cascode's supplies are as wide as electromigration asks of one strap and its vias"; decisions/verification.md, Deferred) | partly: library; no: intent | none (DRC has no current rules); [proposals/electromigration.md](proposals/electromigration.md) designs a check | !36/9 |
| Layer assignment | Which metals carry which nets: sensitive nets high above the substrate, crossings on other layers, the parent's wiring above the block's | A routing picture draws each run on the layer that its line style says, `m1` to `m5` (pictures.md, "Wires"), so a net can run high above the substrate and a crossing on another layer, as the double tail's feedback crosses on `m4`; the rows' own straps are `m1` (from `li` on SKY130); `connect` joins blocks on `m4` only; capacitors' plates on `m3` and `m4` (SKY130) or `m4` and `m5` (GF180MCU). Raw shapes use any layer. The rows engine drew straps on `m1`, tracks on `m2` and columns on `m3`, which its plan kept (!28: not a general router) | partly: library | post | |

## Isolation

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Substrate and well taps | Every body tied to its net within the latch-up distance, through little resistance | Picture: tap rows (`tap("vss", name="ground")`) across their frame's rows, substrate taps for NMOS and well taps for PMOS; the rows check each transistor row's distance to a tap of its bulk (`rows/taps.py`, against the descriptor's `max_tap_distance_nm`: 15 µm on SKY130, 20 µm on GF180MCU). `resistors` draws a tap below its strips, and `substrate_tap` ties the substrate of a block without transistors (`layout.py`) | yes | the rows' tap check; `finish` (taps of two nets in one well or in the substrate short them); DRC, LVS | !34/1, !34/11, !38/6 |
| Guard rings | A ring of substrate or well taps around a sensitive or noisy group, which collects carriers and holds the body's potential around it | None: taps are rows across their frame's rows, and a ring, or taps at a row's ends, can't be said. `substrate_tap` draws a horizontal strip only, so a ring's sides, and any well tap ring, would be drawn rectangle by rectangle (diffusion, implant, contacts, metal, well) | no: picture, library | DRC, LVS if drawn; none for the isolation: Magic's substrate is no model of it (on GF180MCU it ties the tap rails to one node through 0.072 Ω each, on SKY130 not at all, !34/1) | !38/6 |
| Separate wells | A PMOS group in a well of its own, with its own body net (a source-tied pair), or apart from a noisy well | Picture: PMOS rows on different bulk nets, each with a tap row of its bulk in its well, and a row outside wells (an NMOS row, a substrate tap row or a passive row) between them (`rows/checking.py`). A well spans its frame's rows, and a row's transistors share one bulk; frames side by side (`Layout.place_frames`) have wells of their own, as the Miller OTA's second stage's on gf180mcuD, its rows at least `stage_gap` from the core's, which puts the wells 0.86 µm nearer (their reach past the rows) | partly: library, picture | LVS (bulks); `finish` (taps of two nets in one well) | |
| Deep n-well and isolated NMOS | NMOS in a p-well isolated from the substrate, for a body of their own or less substrate noise | None: rows put every NMOS on the substrate (`rows/checking.py`), and the descriptors have no deep n-well layer | no: library | none | |
| Separating noisy and quiet circuits | Distance, tap rows, or grounds and substrate ties of their own between switching parts and sensitive ones | Picture: a tap row between groups (the double-tail has one between its stages, !36). A parent places blocks apart with `move` and `place`. A cell's substrate is one net, which `finish` checks, so a quiet and a noisy ground can't each have taps of their own | partly: library, out of scope (the chip's floorplan) | none (no substrate model to measure coupling by) | |

## The cell as a whole

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Pin placement for a parent | Pins where the parent joins them, on the edge facing it and in a consistent order, so that the parent's wiring is short and doesn't cross the block | Schematic (!49): a port's `edge` (`out("y", edge="top")`) says that a parent joins it at the cell's top, bottom, left or right edge; without one, anywhere. A routing picture exports a wire as a port's pin (`@out`) and ends it at any edge with an arrow (`↑@out`), takes a tap's rail on to the left or the right edge (`←`, `→`), and marks a column as one pin whole (`║@vss↕`), from the bottom edge to the top or from the contact where it starts to an edge (pictures.md, "Pins at the cell's edge" and "Whole columns"), as authored routing's `boundary` and `export(..., run=True)` do (routing.md); the pins' order along an edge is the picture's columns', left to right. Where along its edge a pin stands, a block's parameters state (`repeated ledare.EdgePin pins`, `Layout.pins_at`, layout.md, "Stated pin positions"), which the lowering fixes: the StrongARM states its inputs', where the DAC under it meets them, and its picture ends its outputs' pins at the top edge and its inputs' at the bottom. A parent's `connect` joins pins where they overlap, with a trunk where its `m4` finds room: so two stages side by side, an output at the top and the next's input at the bottom, overlap for `connect` (`inverter_case.draw_stage`), as the rows engine's `reach="top"` made them; but a trunk across the Miller OTA on sky130A finds no room below its top edge, where its compensation's `m4` stands, and a parent that runs its top-edge nets across it draws its own route (proposals/framework_feedback.md, "On sky130A, a parent's `connect` across the Miller OTA finds no room for its top-edge pins"). Raw shapes put pins anywhere (`pin`, `column` in `layout.py`). The rows engine's pins were `m3` columns at the x that its routing chose, over the cell's height or, by its plan's `Port` (!49), from what each joined to the top or the bottom edge, which the StrongARM chose through its parameters | yes | pins (`finish`, from the drawn cell: each port's pins reach its edge, and stated pins are where stated); post (a pin's capacitance is the block's: the StrongARM's sweep, !49); the parent's own post for its wiring | !33/2, !34/5, !34/8, !36/3, !36/11, !38/2, !38/5 |
| Aspect ratio | A cell of the shape its parent's floorplan needs, without empty area | Picture: the number of rows, a device's places spread over rows, and frames of rows side by side (`Layout.place_frames`); finger counts in the schematic set the rows' widths. The widest row sets its frame's width, which its tap rows, implants and wells span (`rows/stacking.py`), and the columns that a routing picture draws beside the rows add to it. In the rows engine, every port and every net in more than one place added an `m3` column | partly: picture | post, and the spec before layout, which measures the same cell: every block's spec limits its cell's area (`Spec.layout_size`), and the comparators' and the preamplifier's its width, no wider than the capacitor array whose column they stand in; as no block's README gives it a floorplan, the areas are what the cells took when the limits were set, with a quarter more, but for the Miller OTA's, its alternative's for the same stage (`ic/blocks/README.md`, "Area and power"); a sweep reports each variant's size | !33/9, !34/11, !36/11, !38/6, !38/8 |
| Floorplan of several groups | Groups beside each other as well as above (a bias beside a pair, two stages each with its own axis), each where its nets want it | Picture: frames of rows side by side (`Layout.place_frames`, proposals/done/composition.md, steps 5 and 6), each a stack about its own axis, aligned at their top or bottom rows, one picture drawing them all, its lanes in the gaps, which the lowering widens to the room that they need, as the Miller OTA's core, second stage and compensation stand on gf180mcuD and its stack and compensation on sky130A; resistors and capacitors among them as rows (`resistors`, `capacitors`). A symmetry declaration holds one frame (`frame=`); frames that are each other's mirror images wait for a block (composition.md, decision 6) | partly: picture | post | !33/9, !36/1, !36/3, !38/8 |
| Decoupling of supplies and bias nets | Capacitance from a block's supply to its ground, or from a bias net to the rail it is referred to, beside the circuits that draw current from them, often in area that the layout leaves empty | Schematic devices only, which no block has: a MIM capacitor, drawn with `capacitor` and placed by the generator outside the rows, or as a row of its own among them (`capacitors("CC", name="cc", contacts="left")`), whose terminals a picture routes, or a transistor with its gate on one net and its source, drain and body on the other, which a picture places as any other (the PDKs' own MOS capacitors aren't in the descriptors, below). A capacitor's row is a row of its own among the rows, so it can't fill the area beside a short row (about half of the fast OTA is empty, !38/8), but it can stand in a frame of its own beside the others (`Layout.place_frames`), as the Miller OTA's compensation does | partly: picture | post for a bias net, where the spec measures it; none for the supplies (the benches' supplies are ideal sources, `parts.vsource`) | |
| Hierarchy | A block built of blocks, each drawn once however often it is used, checked cell by cell | `instance`, `side_by_side`, `move`, `place`, `orient` and `connect` (`layout.py`): a cell per module, LVS per cell, flat extraction. `connect` joins pins with a horizontal `m4` wire only, so a block whose pins are `connect`'s wires can't be joined by `connect` one level up; a cell drawn elsewhere (`ExternalGds`) can't be placed yet | yes | DRC, LVS (per cell); post (flat) | |
| Arrays of cells and abutment | Many copies of a cell in a grid on one pitch, sharing rails and wells where they abut | `move`, `place` and `orient` put instances anywhere, `side_by_side` in a line at the rules' space. A cell drawn to abut its neighbours (`Layout.abut`) keeps its shapes their margins from those edges (half their spacing, more for wide metal) but for its pins and rails, which a picture draws to the edges (`←`, `→` on a rail's line) and a parent meets by abutment, as the DAC and the comparator do (ic/blocks/dac_comparator). Cells that share their wells were rejected (decisions/layout_library.md: their rows would have to be drawn to fit), and placement helpers for arrays are deferred | partly: library | the boundary rule (`finish`, from the drawn cell: `abutment.crowded`); DRC, LVS | |
| Antenna protection | Diodes or jumpers on gates that long wires reach, so that charge collected during manufacture doesn't damage their oxide | None: nothing draws a diode (the descriptors have no diode class, below), and nothing states a gate's wire taken up a level near the gate, which a routing picture draws or doesn't. In the rows engine's layouts, a gate net in more than one place had `m2` tracks and an `m3` column, and a port's column spanned the cell: `ibias`, the gate of every unit of the mirror bank, had a column 31 µm long (!34/3) and a poly head 49.4 µm long (!34/9), and the StrongARM's inputs, its pair's gates, had pins over the cell (!33/2). Longer wires are the parent's or the chip's | no: library, out of scope (the parent's and the chip's wires) | DRC on GF180MCU, whose deck has antenna rules (`rule_decks/antenna.rb`, which `decks=all,-density` keeps); not on SKY130, whose decks as run have none (Magic's antenna check is a separate command) | |
| Fill near sensitive devices | The foundry's fill kept out of matched devices and capacitors, or symmetric over them, so that it changes neither their parasitics nor their matching | `exclude_fill` draws the PDK's fill exclusion (GF180MCU's NDMY; SKY130 has none), and `capacitor` covers its bottom plate with it (`layout.py`, `passives.py`). Fill is the chip's | partly: out of scope (the chip's fill) | DRC (GF180MCU's DCF.1a); GF180MCU's block DRC leaves out the density rules | |

## Resistors

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Unit resistors side by side | Matched resistors of one width and length, as parallel strips at one space, so that ends and edges scale alike | `layout.resistors(*names)` (`passives.py`): one size and one body net, each multiplier a strip, side by side at the space where their markers merge; heads and markers from the descriptor's `ResistorLayout`. A row of them among the rows of `place_rows` (`resistors("R1 \| R2", name="loads")`), centred on the axis, a mirrored one's halves mirror images, whose terminals a picture routes (pictures.md, "Passive terminals"), as the resistor-load preamplifier's loads and the voltage divider's units are | yes | DRC, LVS; post (the voltage divider's total resistance 0.32 % over the schematic's on SKY130, 0.14 % on GF180MCU, measured at its M3 pins, the vias between the chain and its pins included) | |
| Interdigitation and common centroid | Matched resistors' segments alternated or placed about a centre, as for transistors | One dimension: the order of names, with each segment a schematic device of its own (`ic/blocks/voltage_divider`); a device's multipliers are always neighbouring strips. Two dimensions: several `resistors` rows, each with its tap, placed by the generator | partly: library | post (ratios); none for gradients (not modelled) | |
| Dummy resistors | Strips at the ends of a matched row, so that the end strips are etched as the inner ones are | Only as schematic devices, which LVS then compares; no block has any | partly: library | LVS | |
| Orientation and current direction | Matched strips parallel, in one orientation, so that piezoresistance and etch don't tell them apart; and each resistor's segments in pairs with opposite currents, so that the thermoelectric voltages at its contacts cancel | `resistors` draws every strip upright, and `Devices.orient` turns the row as a whole; `flipped` turns chosen devices end for end, which sets each one's current direction, so that a resistor of segments, each a schematic device, can have half of them each way (the divider flips every other one to chain them) | yes | none (not modelled) | |
| Body and isolation | The substrate or well under a resistor tied to a quiet net, which sets where its capacitance returns | The substrate under the strips is their body, tied by the tap below them to the devices' body net (`passives.py`); resistors over an n-well, with its net as their body, aren't drawn | partly: library | LVS; post (the body's capacitance) | |

## MIM capacitors

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Unit capacitors in a common-centroid array | A capacitor array of identical units, each value's units placed about the array's centre, so that a linear gradient changes every value in proportion to it, and spread from the centre to the edges as the array's units are (dispersion) | `capacitor_unit(name)` (`layout.py`, `passives.py`): one unit on a bottom plate of its own, placed by the generator, as `common_centroid` in `ic/blocks/cdac/cdac_placement.py` says | yes | geom (`cdac_placement_test.py`: the centroids and the spread); LVS (units merged into the schematic's multiplier); post (DNL, gain); none for gradients (not modelled) | |
| Dummy units around an array | Unused units at the edge, so that the outer units are etched and coupled as the inner ones are | Only as schematic devices drawn with `capacitor_unit`, which draws the descriptor's markers (GF180MCU's CAP_MK, without which MIMTM.7 fails), and which LVS then compares, as a top plate over a bottom plate is a capacitor to it; rejected for the capacitor array, as its schematic would need them (decisions/blocks.md) | partly: library | LVS (as devices); post (the outer units' coupling to them); none for the etch (not modelled) | |
| Shielded plate wiring | Each plate's wiring kept from coupling to other nets, above all to the top plates' high-impedance node | Raw shapes: grounded tracks at the edges of each channel (`ic/blocks/cdac/cdac_layout.py`) | yes | post (DNL 0.06 LSB without them, 0.005 with them, on SKY130) | |
| The same wiring to every unit | Every unit reached alike, so that the wiring's capacitance scales with the unit count | Raw shapes: every bottom plate its own wire to its net's track, every row's top plates one wire (`ic/blocks/cdac/cdac_layout.py`) | yes | post | |
| Bottom plate on the driven node | The bottom plate, with the larger capacitance to the substrate, on the low-impedance node, the top plate on the sensitive one | The schematic connects terminal `a` (the top plate) and `b` (the bottom plate) by name; `capacitor` and `capacitor_unit` draw them so | yes | post (extraction gives each plate its capacitance to the substrate) | |
| Fill kept out from under the plates | No fill under or over the plates, where it would change their capacitance | By rule: `capacitor` covers its bottom plate with the fill exclusion (GF180MCU's NDMY), and `exclude_fill` covers an array (`passives.py`, `layout.py`) | yes | DRC (GF180MCU's DCF.1a and DE.4) | |

## Other devices

The descriptors have classes of MOSFETs, resistors and MIM capacitors only
(`ic/ledare/pdk/pdk.proto`); these are the devices that the PDKs have
besides, which analog blocks use.

| Technique | For | Ledare today | Status | Checked by | Findings |
|---|---|---|---|---|---|
| Bipolar transistors in a common-centroid array | A bandgap's or a temperature sensor's vertical PNPs, ratioed 1 : 8 in a 3 × 3 array with the unit in the centre and dummies around it, so that the ratio of their current densities, which sets the difference of their base-emitter voltages, is the ratio of their counts alone | None: no bipolar class, though both PDKs have vertical PNPs (SKY130's `pnp_05v5`, GF180MCU's `pnp_10p00x10p00` and others) | no: library | none | |
| Diodes | Junction diodes as devices: clamps, temperature sensing, and the antenna diodes above | None: no diode class, though both PDKs have them (SKY130's `diode_pw2nd_05v5` and `diode_pd2nw_05v5`, GF180MCU's `diode_nd2ps_03v3` and `diode_pd2nw_03v3`) | no: library | none | |
| MOM capacitors | Interdigitated metal fingers on several layers: a capacitor without MIM's extra layer, of small units matched by their geometry | None as a device: SKY130 has models of the `cap_vpp` family, GF180MCU none. Raw `wire`s could draw the fingers, but a schematic can't declare the capacitor, so it would be in the extracted netlist only, as coupling | no: library | none | |
| MOS capacitors and varactors | A gate over its channel, or over an accumulation-mode well, as a dense capacitor (decoupling, filters) or a tunable one | A transistor with its source, drain and body on one net, in a picture's row, is a capacitor in inversion; the PDKs' MOS capacitors and varactors (GF180MCU's `cap_nmos_03v3`, SKY130's `cap_var_lvt`) aren't in the descriptors | partly: library | LVS, post, as for any transistor | |

## Summary

| | Techniques | yes | partly | no |
|---|---|---|---|---|
| MOSFETs: matching | 17 | 7 | 7 | 3 |
| MOSFETs: building the devices | 4 | 1 | 3 | 0 |
| Routing | 13 | 2 | 10 | 1 |
| Isolation | 5 | 1 | 2 | 2 |
| The cell as a whole | 8 | 2 | 5 | 1 |
| Resistors | 5 | 2 | 3 | 0 |
| MIM capacitors | 6 | 5 | 1 | 0 |
| Other devices | 4 | 0 | 1 | 3 |
| All | 62 | 20 | 32 | 10 |

The 42 techniques that aren't a plain yes have gaps: library in 26 of
them, picture in 14, intent in 10 and out of scope in 5 (a technique can
have more than one). What the rows engine's routing and its plans
expressed, a routing picture expresses now, by what it draws and the
symmetry and techniques that it states, but for the order of columns
that the engine took from the nets' classes; so the cross-coupled quad,
which four blocks' pictures draw with its crossings, wiring that
balances an asymmetric circuit, which a picture's symmetry declaration
states, and the pins' placement are yes. The metal over matched
devices is a gap of the picture alone: a routing picture keeps every
other net's metal off a group's rows (`clear`) and puts the group's own
nets' columns where it draws them, and what remains is a statement of
the same metal over each member, which only the matching test asks for.
Five of the library gaps are devices that the descriptors have no class
for: the four other devices, and the diodes that antenna protection needs.

The checks are weakest where matching is. Before the matching test, 8 of
the 17 matching techniques had no check at all, and 6 more (the two common
centroids, the quad, interdigitation, dummies and the metal over matched
devices) were checked for their devices and wiring (DRC, LVS, sym) but not
for what they are for. The matching test measures, from each finger's
place in the drawn cell, the geometry that all of them ask for but mirror
symmetry (whose parasitics sym compares), die stress and thermal symmetry
(the chip's), and the gate pitch's spacing: whether a layout is a common
centroid, how a device's units are spread, which way its gates and sources
face, how far apart its members are, whether every finger has a neighbour,
how far each finger is from its diffusion's and its well's edges, and
which nets' metal is over it. So it tells a common-centroid layout from a
plain pair, as `ic/ledare/known_failure_test`'s `mismatched` block shows,
but only for the groups that a schematic declares, as every block whose
transistors must match does since proposals/done/matching.md's step 4. What is
still missing is, for most techniques, a model of what they gain: a
spec can apply linear gradients across the die since proposals/done/gradient.md's
steps 2 to 5, which show what common centroids and quads gain (the specs
of the six blocks that its step 5 lists, drawn with them or plain by
choice, bound it), but the models have no die stress or well proximity,
have the diffusion length's stress only on SKY130 (where no transistor gets
the SA and SB that it depends on), and no thermal model computes
differences of temperature, so no simulation shows what dummies,
orientation or well edges gain, and the geometric rules stand in for it.
Outside matching, a gate's resistance along its fingers is in neither the
extraction nor the models, so nothing checks what contacting wide fingers
at both ends is for.

The gaps that the 41 findings hit most often, and what each cost there:

* **Pins: every port a column over the whole cell, where the routing put
  it** (7 findings: !33/2, !34/5, !34/8, !36/3, !36/11, !38/2, !38/5). The
  StrongARM's output pins below the rows that used them were 19 % of each
  output's wiring and 3 % of its decision time on SKY130 (386 against
  398 ps); the fast OTA's output pin was 28 % of its wiring, and with it
  cut to the places it joined (and `x`'s column cut too, to stay its
  twin's image) the worst unity-gain frequency was 1.2 to 1.3 % higher;
  the double-tail's pins passed the other stage, and its wanted picture
  kicked back 792 µV against 36 µV in the schematic, over the 1 mV limit
  in two other pictures tried with earlier sizes; the same picture's 23
  `m3` columns, pins and others, took 14.5 µm of its 15.8 µm width on
  SKY130; a second full-height pin cost a mirror-bank output about
  2.7 fF. From !49 a schematic says where a parent joins a port (its
  edge), and a plan said how far its pins reached, to that edge, and
  whether a crossing port had a pin on both sides: the StrongARM, which
  adopted its outputs' pins reaching the top and its inputs' the bottom,
  decided in 386 rather than 398 ps on SKY130 and 695 rather than 715 ps
  on GF180MCU, its inputs had 22 % and 31 % less capacitance on the DAC,
  `inn` coupled 0.010 rather than 0.303 fF to `outp` on SKY130, and the
  cell there was 18 % narrower. Where along an edge a pin went, and the
  left and right edges, a plan couldn't say; a routing picture's arrow
  ends a pin at any edge, the pins stand along it in the order of the
  picture's columns, and the block's parameters may state where
  (`Layout.pins_at`).
* **Aggressors and sensitive nets that the engine wasn't told** (7: !33/2,
  !33/6, !34/3, !36/3, !36/4, !36/6, !36/10). The mirror bank's `outd`
  columns ran 0.56 µm from `ibias`'s over 31 µm, and a 1 V step on `outd`
  kicked `ibias` by 7.05 mV against 2.77 mV in the schematic, which took
  45 to 50 ns longer to settle; the double-tail's clock got 1.43 fF to
  each input, 2.7 mV at each edge, in its wanted picture. The rows engine
  placed columns by kind, reach and then name. sym can't see it: the
  kickback depends on one net's coupling to both of a pair, which it
  doesn't compare. [proposals/coupling.md](proposals/coupling.md)
  measured what spacing and shields buy in both cases: a `vss` column
  between `ibias` and `outd` took the kick from 7.05 to 5.38 mV in no
  area. The double tail's quad, its outputs' columns two pitches from
  its inputs', kicked back 246 rather than 347 µV at its worst condition
  on GF180MCU, but with its ports' edges declared and its pairs crossing
  below the quad, 194 µV in a cell 21 % narrower, with nothing left for
  spacing to do. Net classifications and the Spec's extracted coupling
  query are built (coupling.md, step 1). The rows engine's column shields
  and spacing (steps 2 and 3), with which the mirror bank met the evidence
  gate for explicit spacing, as it kept the metal-coverage equality that
  the shield lost on GF180MCU, with a smaller transient gain, went with
  it in !230; a routing picture states a shield and a spacing, which
  `finish` checks from the drawn cell (pictures.md, "Techniques"), as the
  mirror bank's shields `ibias` and the StrongARM's keeps its clock from
  its outputs. A generator's automatic use of these techniques keeps its
  own gate.
* **The crossing's channel: always above the top row** (4: !33/1, !33/3,
  !34/4, !36/1). It was one reason why the StrongARM and the double-tail
  drew plain pairs rather than the quads their designers wanted: with
  every pin over the cell's height, the StrongARM's quad decided in
  880 ps at worst, failing 5 of the 20 conditions, against 398 ps; the
  double-tail's was 16.2 × 42.0 µm against 12.3 × 29.6 µm, and 751
  against 646 ps. In the drawn StrongARM, the outputs' columns up to the
  crossing cost 4 % of the decision time on SKY130 (9 % at ss, -40 °C
  and a common mode of 0.8 of the supply). From !56 a plan stated the
  channel too, and a block's items placed it (`crossing("inp")`): with
  the pins at their edges, the StrongARM's quad crossing next to its rows
  decided in 405 rather than 588 ps on SKY130, within its limit (the
  plain pair: 386 ps), and the double-tail's in 698 rather than 730 ps on
  GF180MCU, but its plain pair still decided in 628 ps, with half the
  area and less kickback, as the quad's own rows and wiring cost more
  than its crossings' place (the READMEs, "Plain pair or quad"). A
  routing picture crosses a pair in the channel where it draws the
  crossing's tracks (pictures.md, "Ends at nothing").
* **Row orientation: which side the sources face** (4: !33/5, !34/1,
  !36/5, !38/9). The engine counted every net's places alike and broke
  ties by the order it listed the ways: in the double-tail's wanted
  picture it turned the latch's tail so that `tail2`, the latch's
  current, went round through columns near the cell's edges, 13.0 Ω from
  the tail to the latch (0.8 Ω in the picture used, where they shared
  diffusion); the StrongARM's tail, split over two channels, cost 4 ps and
  1.26 µm, 10 % of the cell's width while every pin spanned the cell
  (from !49 its inputs' pins reached only the bottom, and the tail's
  columns stood inside the pair's row). A block states every row's
  turning in its declaration, `row(..., sd="up")`, which `place_rows`
  requires, and its routing picture draws on the rows so turned, which
  is why the table has it as yes; for a generator to choose it alone, it
  would have to be told which net's path matters (intent, as !33/5 and
  !38/9 class it).
* **Dummies, which only the mirror bank, the current DAC and the
  resistor-load preamplifier choose** (5: !33/8, !34/2, !34/11, !36/8,
  !38/7). A row states them since proposals/done/matching.md's step 6
  (picture, library), and the matching test checks that the end fingers
  have a gate beyond them.
  What they are for can't be simulated, as no model sees the
  diffusion's length (SKY130's would, but no transistor gets an SA or
  SB; GF180MCU's terms are zero). What they cost can be measured: tied
  where they are, at a row that ends on its bulk, they leave the
  turning to the block (the mirror bank's, with its rows turned to
  face each other in pairs as `MD`'s gates turned them, moves its
  ratios as `MD` does; turned by the engine, `outc` and `outd` by +326
  and +358 ppm at tt rather than +99 and +130 ppm on gf180mcuD), and
  at the units' length they are 25 % of each row's diffusion; at rows
  that end on other nets their gates are routed, which turns rows
  otherwise in the base, fast and Miller OTAs, the preamplifier and
  the comparators, and every other block's cell would be 3.3 to 51 %
  larger with them (the Miller OTA's 3.3 and 3.4 %, the others' 8 % or
  more): the current mirror's, whose dummies would be tied where they
  are, 31 %, beyond its area limit.
* **One stack of rows, each across the cell** (4: !33/9, !34/11, !38/6,
  !38/8). The StrongARM was 155 µm² for 28 µm² of diffusion on SKY130
  (188 µm² while every pin spanned the cell); about half of the fast OTA
  was empty; and the low-offset OTA needed four tap rows across the cell
  on SKY130, about 2 µm of height each, where rings around its quads were
  wanted (picture). Frames of rows stand side by side now
  (`Layout.place_frames`, proposals/done/composition.md, steps 5 and 6), but a
  ring around a group can't be said.
* **Current-carrying nets at minimum width** (3: !33/7, !34/1, !36/9). The
  double-tail's wanted picture dropped 20 mV on its latch's tail at
  1.5 mA; the mirror bank's source drops moved its ratios by up to
  +165 ppm, and the drops would be 40 times as large at 100 µA per unit
  (intent, library). A routing picture states a width of nets now
  (`width`), as the power switch's and the current DAC's do, but no
  currents are declared, and a contact's `m1` keeps its least width.
* **Matching that isn't declared or checked** (3: !34/7, !36/4, !38/10):
  the low-offset OTA's plain pair passes its spec, its Monte Carlo and sym
  as well as its quads do, in 918 against 1033 µm² (intent). Groups and
  their levels can now be declared, and the matching test tells the two
  apart by 20 µm or more between the pair's centroids; every block whose
  transistors must match declares its groups since
  proposals/done/matching.md's step 4.

Of these, a block's rows state their turning and their dummies, and
frames of rows stand side by side; a routing picture states where each
pair crosses, the edge that each pin reaches, the rows kept clear of
other nets' metal, shields, spacings and widths, and the block's
parameters where a pin stands along its edge (`Layout.pins_at`). Rings
around a group, dummies inside a row, track shields, a spacing over some
of a net's lines, a layout that chooses what keeps aggressors off
sensitive nets, and matching beyond the matching test's rules need
picture, library or intent work.

## The four things

[concepts.md](concepts.md#where-layout-is-going-techniques-stated-not-drawn)
asks four things of each technique: a statement, a rule in the library
that draws it, a check made from the drawn cell, and something that
rewards it. A technique may come in with fewer, for blocks to choose by
hand; a search should choose it only once it has all four. Of the
techniques above:

* **Pin placement: all four.** A routing picture states a pin by an
  arrow that ends the port's wire at an edge
  ([pictures.md](pictures.md#pins-at-the-cells-edge)), and the block's
  parameters may state where along it
  ([layout.md](layout.md#stated-pin-positions)); the lowering ends the
  wire at that edge, there; `finish` checks from the drawn cell that
  each port's pins reach the edge where the schematic says that a parent
  joins it, which bounds the choice
  ([layout.md](layout.md#pins-and-the-edges-a-parent-joins)), and that
  stated pins are where stated; and the extraction gives the spec the
  capacitance that a shorter pin saves. The rows engine's plan stated how
  far a port's pins reached (`Port`, !49), as the StrongARM's
  `outputs_reach` and `inputs_reach` chose for its rows-engine layout; a
  picture states it by the wire that its port exports, or by the whole
  column, from a contact to an edge, which a port marked `↕` exports.
* **Where a pair crosses the axis: all four, its check the symmetry
  test.** A routing picture draws the crossing's four tracks in the
  channel where the pair is to cross, with runs that end at nothing,
  which a `mirror_x` and a `half_turn` over its lines hold
  ([pictures.md](pictures.md#ends-at-nothing)); the lowering draws each
  end as near its image as the orders let it; `expand` checks the drawing
  against the declarations, and the symmetry test checks from the
  extracted cell that each net's parasitics are its image's; and the spec
  after layout sees the wiring that a crossing next to its nets saves.
  Nothing checks from the drawn cell where a pair crosses, as `finish`
  checked a plan's `Crossing.channel` until !230: the picture states it
  only by drawing it.
* **Rows kept clear: all four.** A routing picture states rows kept clear
  of every other net's metal, `clear("pair")`
  ([pictures.md](pictures.md#techniques)), which `expand` checks against
  the picture; the lowering draws no other net's metal within their
  brackets, as the picture draws none; `finish` checks from the drawn
  cell that no other net's shape on any conductor crosses the rows' span
  (`techniques.uncleared_rows`); and intent rewards it: the matching
  test's "no unrelated metal", which a precise group asks for, while the
  spec after layout sees what the moved columns cost. The rows engine's
  groups (`group(name="pair", columns="clear", rows=(...))`, !69) kept
  the columns of nets that weren't the group's own off its rows; they
  went with it.
* **Common centroids and cross-coupled quads: all but a statement by
  name.** They have a rule, a check (the matching test's common centroid)
  and, where a spec measures gradients (`Gradients`), something that
  rewards them: a quad's reward over a plain pair is its offset under
  gradients. But they are stated only as orders of places, which a search
  would vary place by place (see "Techniques by name" below).

## What the direction still needs

Each is to be proposed on its own, as the plan was
([proposals/done/rows_scaffolding.md](proposals/done/rows_scaffolding.md)) and
matching was ([proposals/done/matching.md](proposals/done/matching.md)):

* **A unit above the row.** Several techniques belong to a group of
  devices rather than to a row or to the cell: a guard ring around a
  mirrored pair, a common centroid in two dimensions with dummies around
  the array, a well only as wide as its rows, a bias group beside the
  core rather than at the ends of the core's rows. So they need a group of
  rows, placed beside other groups in one cell ("One stack of rows, each
  across the cell", above). Native placement has part of it: frames of
  rows side by side, each about its own axis, with wells of their own,
  which one picture draws, as the Miller OTA's stages and compensation
  stand (proposals/done/composition.md, steps 5 to 7). The rows engine's
  independent stacks ([proposals/groups.md](proposals/groups.md)) went
  with it in !230. What remains is shared wells, guard rings, which wait
  for a substrate-coupling measure, and checked two-dimensional patterns
  and dummy coverage, for which the DAC supplies the requirements.
* **Sensitive nets and aggressors.**
  [proposals/coupling.md](proposals/coupling.md)'s first step is built:
  `Sensitive` and `Aggressor` intents and `Spec.coupling`. Its steps 2 to
  4, the rows engine's column shields, column spacing and a default
  column order that put sensitive units first and aggressors last, went
  with it in !230; a routing picture states shields and spacings instead
  (pictures.md, "Techniques"), a spacing on tracks as well as columns.
  Shields of tracks still need their own evidence (coupling.md, step 5),
  and nothing in the layout reads the classifications.
* **Techniques by name.** A block's rows state a common centroid as an
  order of places, which a search would vary place by place, mostly among
  orders that are no common centroid, and nothing says which order is
  which technique: a mirrored pair in one mirrored row is a common
  centroid only as ABBA BAAB (proposals/done/matching.md, finding !40/2). A
  choice that names the technique and its parameters (a cross-coupled
  quad of M1 and M2, a dummy at each end) is what a designer chooses
  among, and what a search should; the rows stay the form that people
  read.
* **Checks from cheap to expensive, and a scorecard.** The spec after
  layout takes minutes per variant (about three for the StrongARM), too
  long for most of a search's variants, where `place_rows` checks the
  rows and `finish` the connections in milliseconds, and the matching test
  takes about a second. So a search could drop most variants before DRC,
  LVS, extraction and simulation, by a scorecard of each layout's
  measures (size, each net's wiring capacitance, the symmetry test's
  worst ratio) weighted by the spec's sensitivities to each net's
  parasitics (proposals/done/rows_scaffolding.md, "Directions";
  proposals/coupling.md, "Checks and measures, from cheap to expensive").
* **Models of what techniques buy.** SA and SB for each finger in
  SKY130's netlists (proposals/done/matching.md, "Not yet at all"), so that a
  search sees what dummies gain, not only what they cost. Linear
  gradients across a block are conditions of its spec
  ([proposals/done/gradient.md](proposals/done/gradient.md)); second-order
  profiles, temperature gradients and gradients of resistors and
  capacitors are not yet.
