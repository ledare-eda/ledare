<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layout coverage

The layout techniques that analog designers and layout engineers use, set
against what Ledare can express and check. ESD, pads, seal rings and whole-chip
fill remain outside this block-level inventory.

## Direction

A block should offer implementation techniques as choices that an agent can
explore alongside device sizes. [Concepts][direction] asks four things of each
technique: a statement, a library drawing rule, an independent check, and a
reward in simulation or a schematic requirement. Being able to draw a technique
does not mean all four exist, or that a sweep can select it in every block.

## Current interfaces

The main construction is **native placement plus routing authored on its
terminals**. Stick diagrams and procedural layouts declare transistors, taps,
resistor rows, capacitor rows, rows of cells and frames side by side (each with
its own axis and wells, its rows of cells and subcells among its rows), which
`place_rows` places and exposes as actual terminals. Stick diagrams state
topology, layers, vias, local orders and correspondences; procedural layouts
complement them where structure varies with parameters. Lowering derives the
necessary row and frame gaps where they are `auto` or `at_least`, while keeping
the declared placement freedoms. It does not select topology or placement
techniques. See [stick diagrams][pictures], [procedural layouts][authoring],
[routing][routes] and [frames][native-frames].

**The automatic rows router and its public routing plans have been removed.**
The Miller OTA drew from pictures on both PDKs, completing the migration; every
block draws from its stick diagram or its procedural layout since the pictures
went. `Layout.rows`, `plan`, `stack`, `Beside`, `PassiveStack` and their routing
choices are no longer alternatives available to a block. Native row placement
remains, including diffusion sharing, taps and dummies; higher-level automatic
routing is to be rebuilt on the authored-routing API.

**Cell hierarchy is a separate form of composition.** Native frames are groups
inside one module, not child cells. Child layouts keep fixed pins and are drawn
independently of parents; parents place and connect them. A stick diagram places
them in rows of cells.

**End pads on generated routes follow G13 where room allows.** At each cut that
Ledare generated, the routing's vias and the rows' and passives' contacts and
taps, the finishing pass measures the attached line on the conductors that the
DMF.5 deck reads (poly at a contact, both metals at a via) and adds the cut's
end enclosure beyond it on both sides, mirrored cuts both or neither. The deck
asks this only of a line at most twice the cut's width; a wider line needs no
pad. A landing left without one keeps a Guidelines finding with what kept it
out: no room, a notch that no fill closes, its mirror image's or its matched
group's want of a pad alike, or a neighbouring pad that wants the same room.
Where a pad would leave a notch with more of its own net, the pass fills the
room between them with the net's metal, where the fill keeps the rules, and
draws the pad. A block may state `no_end_pads(..., why=...)` or
`no_notch_fill(..., why=...)` for a justified exception.

**GF180MCU's G13 widens least-width metal where room allows.** Ledare reads the
low end of 5.3 item 2's 10 % to 20 %, rounded up to the grid. It adds width
within each cell without moving a wire, pin or published edge; mirrored and
matched lines change alike, whatever order they were drawn in. Beside a close
parallel line, where the full figure does not fit, it takes a smaller grid step,
which the DFM.2 deck asks for. A block that must keep the least width states
`no_widening(..., why=...)`, which sign-off names; G13's check finds each line
left at the least where the cell has room, with the reason.

**G13 relaxes cut enclosures and gate end caps where room allows.** On
gf180mcuD, the pass grows a cut's metal past its least enclosure by 5.3 item 3's
low end, except over a pin of the cut's net, where a parent lands, and lengthens
each gate end cap at PL.4's least to 0.245 µm (DMF.6), mirrored and matched
alike or not at all, without moving a wire, pin or edge.
`least_enclosures(..., why=...)` and `least_end_caps(..., why=...)` keep the
least; G13's check finds each cut and end cap left short with room for the
figure.

**Two nets' metal stands at Ledare's relaxed space on gf180mcuD.** Every drawer
places at `Tech.drawn_space`, 10 % above the least space (5.3 item 2, DFM.2),
and the rows their poly to COMP and a step's wider gate likewise (DFM.7, DFM.8,
DFM.11); checks of legality keep the PDK's least.
`allow_min_space(..., why=...)` keeps the least where the solve can't make room;
G13's check finds every pair nearer than the relaxed space.

## Reading the table

- **yes**: the public construction API expresses the technique in the stated
  scope. Block adoption and missing models/checks are called out separately;
  this does not promise automatic synthesis or all four parts.
- **partly**: a stated part of the technique is supported and another is
  missing. Gap kinds are **library** (construction/API), **intent**
  (declaration/budget), **check**, **model**, or **chip** (outside block
  layout). Several can apply.
- **no**: no supported construction of the technique. Recognition of a geometric
  shortfall alone does not provide a placement choice.

Native terminals and routing-IR calls, a diagram's and a script's, count as
construction support; hand-drawing diffusion, wells and contacts rectangle by
rectangle does not. Each row links to guides, example blocks, or implementation
files.

Checks used below:

- **finish**: connection/pin checks and statements checked from drawn shapes
  (`keep_clear`, `spacing`, `shield`, `width`, dummies and abutment). Placement
  also checks mirrored device pairs and tap reach.
- **DRC/LVS**: physical rules and extracted circuit identity. LVS does not
  establish matching; both PDK flows permit source/drain interchange and omit
  junction area/perimeter comparisons.
- **sym**: extracted electrical checks requested by `ParasiticSymmetry` and
  explicit group properties, including wiring drops at the spec’s declared
  typical DC state. Specs declare states in `dc_states`, each a `dc_state(...)`,
  or refuse them with `no_dc_state`; the symmetry test still needs a listed
  exception where drops are unchecked. Structural `Symmetric`/`Mirrored`
  declarations alone do not request electrical equality. [Intent scope][intents]
  explains the distinction. Groups of resistors and capacitors are compared by
  each member's share of its voltage that its wiring takes, held to a fraction
  of two units' spread, and by its other end's coupling to the net that they
  share, the members on the same two nets as one element, per unit of all their
  units, held to the same fraction for capacitors and to 0.01 fF plus 1 % of the
  larger value per unit for resistors. A member's drops are of its own cards,
  which, of passives or MOSFETs in parallel on the same nets, the layout's cells
  tell apart by the strip, plate or finger that holds each card's point; where a
  point or the cells' record is missing, the drops alone are unchecked, listed
  under `drops`. MOSFETs' coupling is of elements too, the members whose drains
  are on one net, per finger. Groups of instances aren't compared: the report
  names each as not compared, and the symmetry test fails unless the block's
  exceptions file lists the group alone, with why. A sweep's symmetry column
  counts rules alone, so it can show `-` for a block whose only group is listed
  so.
- **match**: requested geometric properties measured from the finished cell’s
  recognised fingers, resistors’ strips and capacitors’ plates, including placed
  children and their surroundings. A finger is of the device that the cell's
  rows recorded drawing it for, so MOSFETs in parallel are each their own, and
  must be on its nets and of its size, implant and class markers; a record that
  misses, repeats or contradicts a finger fails the whole check. When any group
  is checked and the circuit has passives (and in the routing-over-resistors
  sign-off check where the PDK sets its limits and the circuit has resistors of
  those classes), passive recognition runs per placed cell and gives each strip
  and plate the device that the cell's rows recorded drawing it, so that
  passives in parallel are each their own; the unit must still be on its
  device's nets and layers, and of its size and class markers where those tell
  the devices on its nets apart, and a record that misses, repeats or
  contradicts a unit fails the whole check until the cell is drawn again. The
  sign-off's matched cuts take a matched resistor's strips from the same record,
  held to its nets, size, layers and markers. A cell that records no units,
  drawn before the record or built by hand, is read by its units' nets, which
  fails the whole check on any module with two capacitors on the same plates'
  nets the same way round (whatever their sizes or cells) or two resistors on
  the same two end nets (whatever their sizes, cells or body nets), in a group
  or not; two capacitors back to back are recognised, and tied-end dummies (both
  ends on one net) are told apart by size and pooled where of one size. Where no
  intent needs two alike passives apart, write two capacitors of one cell and
  size on the same plates' nets the same way round, or two resistors of one
  cell, size and body net on the same two nets, as one device with a multiplier.
  The refusal of two such capacitors says so, and a layout may draw such a
  capacitor's units in several subcells and fill exclusions. Instance groups are
  listed as unchecked; the CDAC has its own **geom** placement test too.
- **post**: the block’s spec on the extracted netlist, with wiring R/C and
  junction geometry, limited to what the spec measures. The block's post-layout
  spec check, when it builds the shared fixture for its tests, maps each
  extracted passive for Monte Carlo's mismatch whose cell the PDK lists for
  mismatch or has a loaded Ledare mismatch estimate for (even if the block
  declines that estimate) by pooling schematic passives on the flat netlist that
  an extracted card can't be told apart among — capacitors by cell, ordered top
  and bottom plates' nets and size in whole nm; resistors by cell, unordered end
  nets, body net and size in whole nm — and dealing each pool's cards in netlist
  order to its devices by name, each as many as its multiplier
  ([simulations.md](simulations.md#populations)). Each mapped passive's width
  and length must equal its schematic device's in whole nm (even for resistors,
  where LVS allows a size tolerance); a passive of another cell isn't mapped for
  mismatch and has no such check; a card missing its size, of no candidate's
  plate order or size, or a pool whose count differs from its multipliers' sum
  is refused (even for nominal tests). A reading or a meter of a passive's
  terminal doesn't use this dealing: it takes every PDK passive's cards by its
  key, and those of passives that share a key by their places
  ([A terminal's or a port's voltage](bench_format.md#a-terminals-or-a-ports-voltage)).
- **MC**: random mismatch; no spatial gradients. A PDK’s device mismatch
  coverage also matters: GF180MCU’s 1 kOhm a square poly resistor’s
  (`poly_high`) is Ledare’s estimate, which the results that rest on it name,
  and its unsalicided p+ poly resistor’s (`poly_p`) is GF’s own figure, from its
  Xyce models, which its ngspice models set to 0.
- **grad**: linear MOS threshold/current-factor gradients applied at actual
  finger positions. No passive, higher-order, thermal or mechanical stress
  model. A block benefits from this check only if its spec uses it.

## MOSFETs: matching

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Mirror symmetry about an axis | The two halves of a differential circuit drawn as mirror images, so that their devices and wiring match | Native row `\|` (transistors, resistors, capacitor units, cells) and schematic `Symmetric`/`Mirrored` retain device-pair checks. Stick diagrams declare `mirror_x`, `mirror_y` and `half_turn`; in a multi-frame diagram, each frame's `symmetry` holds its own, about its axis. A symmetric pair of MIM capacitors is drawn in three ways: in a stick diagram, a frame's `mirror_y`, or `half_turn` without `about`, pairs two rows of a capacitor or of capacitor units; in a procedural layout, `images` on `frame` or on a single-frame `place_rows` pairs two rows of a capacitor or of capacitor units; and a row of capacitor units with an axis (`\|`), a script's or a diagram's, pairs within the row. In each case, the rows' placement holds the rows or halves to be mirror images as drawn and checks them against the schematic's pairs and the capacitors' plates. | yes | DRC/LVS; sym where electrical equality is declared; match and grad where requested. Symmetry within each frame is supported, and each frame's strip of the fill is mirrored about its own axes; symmetry across frames remains missing, so a pair in a frame among several is its frame's image and no more. | [Symmetry][picture-symmetry]; [frame symmetry tests][frame-symmetry-tests] |
| Common centroid in one dimension | Each device's fingers placed about one centre along a row (ABBA), so that a linear gradient along it changes both alike | Order repeated device places in a native row, such as `M2 M1 M2` or `M1 M2 \| M2 M1`. Fingers are split evenly among a device’s places. Wiring is authored independently; columns no longer have to follow the automatic router’s median rule. | yes | match (centroid, dispersion); grad if the spec measures it; sym/post for wiring. No named common-centroid placement constructor. | [Native rows][native]; [current mirror][current-mirror] |
| Common centroid in two dimensions | A ratioed group's units (a mirror bank, a DAC's sources) in pairs about the array's centre, so that linear gradients in both directions cancel, and spread over the array, near its centre and its edges in proportion (dispersion), so that higher-order gradients (from stress or heat) are reduced | Several native rows, explicit `sd`, and a diagram's `mirror_y`/`half_turn` hold the routing’s centre across rows; the mirror bank's stick diagram uses a full-array declaration. `draw`, and Stick's expansion, refuse movable gaps that could split declared matched centroids. | yes | match (centroid, dispersion, compactness); grad. Supported within one frame; authored as an array of places, without a named pattern generator. General matched placement across frames remains missing. | [Symmetry][picture-symmetry]; [mirror bank][mirror-bank]; [gap tests][room-tests] |
| Cross-coupled quad | A pair in four places on the diagonals (AB over BA on each side), so that both devices have one centroid and a linear gradient along x or along y changes both alike: the usual layout of a low-offset input pair | Native rows and stick diagrams draw AB/BA quads, facing rows included: the low-offset OTA’s pair and load face opposite ways. Crossings may be placed beside or between their rows, with several tracks of one net in a channel. | yes | match; grad; sym/post. No named quad constructor. The comparators’ former parameter choices are separate block-interface losses, below. | [Low-offset OTA][low-offset]; [crossing fixtures][crossing-cases] |
| Interdigitation | Two devices' fingers alternated along a row (ABAB), so that a gradient along it changes both nearly alike | Order repeated places in native rows (`M1 M2 M1 M2`, with or without `\|`); placement divides the fingers among them. Diagrams choose their wiring. | yes | match (interdigitation); grad where measured; sym/post. Higher-order process profiles remain unmodelled. | [Native rows][native]; [matching rules][match] |
| Unit devices | Ratios made of whole numbers of one unit transistor, so that edges, contacts and junctions scale with the ratio | Schematic finger size, count and multiplier; placement divides the resulting fingers among occurrences of the device across its rows. | yes | LVS (total sizes), match (individual units), MC/post. The accepted counts can be narrower in a particular block's diagram. | [Native placement][native-code]; [matching rules][match] |
| Dummies | Unused fingers at the ends of a matched row, so that the end fingers have the neighbours (poly, diffusion, etch) that the inner ones have | `row(..., dummies=n)` works in native placement; the mirror bank, current DAC and resistor-load preamplifier use it. They are tied and reported as devices for LVS. Coverage is at outer row ends, not every internal diffusion break or an array’s full perimeter. | partly: library, model | finish (stated dummy placement), match (neighbours), LVS. Their stress/etch benefit is not simulated. The old claim that only two blocks choose them, and that the current mirror cannot fit them, is obsolete. | [Dummies]; [resistor preamp][resistor-preamp]; [current mirror README][current-mirror-readme] |
| Same gate orientation | Matched gates all in one direction, so that orientation-dependent mobility, stress and lithography don't tell them apart | Native transistor gates run along y; placed child cells can be oriented explicitly. | yes | match checks actual gate direction, including rotated children. Orientation-dependent process effects are not modelled. | [MOS drawing][mos]; [matching rules][match] |
| Same current direction | Matched devices conducting the same way, source on the same side, so that source-drain asymmetries (an angled implant's shadow) don't tell them apart | Where a group asks for it (`moderate_match` up, or `CurrentDirection()`), planning turns the rows that hold its members, among the ways that share diffusion as often as drawn, so that each member has the same fraction of its fingers with its source on the left, or nearer (rows/planning.rs's `parallel`): `M1 / M2 \| M1 / M2`, three fingers a place, turns M1 over as M2 is, half each; `M1 M2 \| M1 M2` keeps its turning, as the other way would share its tail once rather than twice. Row `sd` still chooses only the side that the row's sources and drains face. A mirrored pair of an odd number of fingers a side can't be turned to meet it, a mirror turning each of the image's fingers; it needs an even number each, which the schematic states, and a `/` frees neighbours' turnings at the cost of their shared diffusion. | yes | match checks equal source-direction fractions; planning's tests check, on the drawn diffusion, that the turnings share as often, and that they never leave the fractions further apart. Every block group that falls short is a mirrored pair of single fingers (the StrongARM's latches, the double tail's NMOS latch). Source/drain process asymmetry is not modelled. GF180MCU MP.7. | [Finger planning][planning]; [matching rules][match] |
| Proximity | Matched devices as close together as they can be, so that a gradient between them is small | Adjacent places, adjacent native rows and side-by-side frames; `auto` gaps grow only as routing needs, with explicit minimum gaps available. No matching-aware placement search or maximum-distance construction. | partly: library | match (distance, compactness); grad. Frames remove the former single full-width-stack restriction. | [Frames][native-frames]; [gap tests][frames-tests] |
| Gate pitch and poly neighbours | Every matched gate with poly neighbours at the same spacing, so that lithography and poly density treat them alike | A shared-diffusion run has its library pitch; row-end dummies supply neighbours. No selectable pitch, equal-pitch rule across diffusion breaks, or internal dummy insertion. | partly: library, check, model | match checks a gate neighbour on each side, not equal spacing; lithography is not modelled. | [MOS drawing][mos]; [finger planning][planning]; [matching rules][match] |
| Diffusion length (LOD) | Every matched finger the same distance from its gate to the diffusion's edges, as STI stress shifts threshold and mobility by it | Placement shares diffusion where possible and dummies extend it. No per-finger SA/SB or diffusion-end constraint; `fingers.py` measures the resulting lengths. | partly: library, model | match compares the LOD weighting. After layout each extracted finger’s SA and SB feed SKY130’s stress model, and on GF180MCU, whose stress coefficients are zero, Ledare’s rough estimate from SKY130’s coefficients. | [Finger recognition][fingers]; [matching rules][match] |
| Well proximity | Matched devices far from well edges, and equally far, as implant scattered from the well's edge shifts thresholds | Tap rows and separate frames can separate devices from well edges; `at_least` can reserve extra separation. No device-by-device equal-well-distance placement constraint. | partly: library, model | match measures actual well edges. Neither supported PDK’s simulation models the well-proximity effect in this flow. | [Frames][native-frames]; [finger recognition][fingers] |
| Metal over matched devices | No unrelated conductors over matched gates, or the same metal over each, as metal above a channel changes its stress and hydrogen passivation and couples to its gate | Diagrams and scripts choose all routes and can state `keep_clear(*rows)` on every conductor, including metal beyond the former router’s M3 columns, and `same_metal(*members, coverage=...)`, which the lowering holds as choices of its solve: with `"none"`, standing each shape that it draws off a matched group’s gates, beside them or over a contact between two where it fits; with `"equal"`, placing the columns and tracks that cross the group’s rows so that each member’s share under each conductor is within 1 % of the others’; or names why it can’t. Routing can be kept beside a pair; the resistor-load preamplifier now meets its precise group with no listed mismatches, and the current mirror's stick diagram states `same_metal([part("M1"), part("M2")], coverage = "equal")`, which its picture's drawing met without stating it. | partly: library, model | finish checks clear rows, and metal kept off a group’s gates or covering them alike, on every conductor that match reads; match checks each member’s metal coverage, and, where a group asks for it (`NoMimAbove`, which the moderate and precise presets include), that no MIM capacitor's top plate stands over its gates (GF180MCU's G.MIM). `keep_clear` allows the union of the rows’ nets, while matching judges each member’s own nets. No unrelated conductors holds other nets' metal, poly and diffusion over or under a precise group's gates, strips and plates (GF180MCU's MP.10), and the sign-off checks' routing over resistors other nets' conductors over or under every resistor of a class that the PDK names (SKY130's rcx.rst). Equal coverage places the metal that the layout draws and adds none, so where that metal can’t match the shares wherever it stands (the mirror bank’s collectors), it refuses; stress/passivation remain unmodelled. | [Techniques][picture-techniques]; [resistor preamp README][resistor-preamp-readme]; [current mirror][current-mirror] |
| Mechanical stress across the die | Matched devices away from stress (die edges and corners, pads, the package), on a common centroid that cancels a stress gradient | Common centroid and orientation are available locally; no die/package stress model or chip placement vocabulary. | no: chip, model | No stress check. A linear process-gradient test is not a mechanical stress model. | [Gradients] |
| Thermal symmetry | Matched devices on one isotherm of the heat sources (output stages, power devices), or about them in common centroid | A designer can place groups about an axis, but there is no declaration of heat sources or thermal placement rule. | no: intent, model | Simulations use one temperature; no self-heating or thermal-coupling model, including heat from other blocks. | — |
| What must match, and how well | Tell the layout and its checks which devices form a matched group, of what ratio, and how closely they must match | `minimal_match`, `moderate_match` and `precise_match` expand to explicit geometric and electrical properties; overrides replace only their helper’s electrical contribution. Structural `Symmetric`/`Mirrored` and `ParasiticSymmetry` are independent. Blocks declare groups and list intentional shortfalls. | yes | match checks requested geometry of MOS, resistor and capacitor groups; sym checks requested parasitic equality and group drops/coupling of MOS, resistor and capacitor groups. Instance groups are declared, but neither check has rules for them. A block's sign-off table rates its matching, symmetry or drops line Unsupported where no group was checked. | [Intents]; [matching rules][match]; [electrical checks][mirror] |

## MOSFETs: building the devices

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Row orientation (which side the sources face) | Sources towards the supply's rail, the drains of facing rows into one channel, gates away from aggressors | Native rows require explicit `row(..., sd="up"/"down")`. The former engine’s automatic choice of an omitted orientation has been removed; native placement leaves that choice to the author. | yes | DRC/LVS; match, sym/post as applicable. Each place's source end is planning's, turned for a group's current direction where it asks (Same current direction, above). | [Native rows][native]; [native placement][native-code] |
| Shared diffusion and stacked devices | Neighbours on one net share a source or drain (series stacks, a latch beside its reset switch), for less junction and area | Native placement retains automatic end sharing for same-width adjacent finger groups whose facing nets can join. A row string's mark between two neighbours states it: `~` shares their diffusion at any widths, stepped between them where they differ, which fixes the net between them and so their turnings, `/` keeps them apart, and `.` shares it as `~` does and keeps its contact. A series node that nothing but its two transistors joins is drawn without a contact, as short as PL.3b's guideline (gf180mcuD) or poly's space (sky130A) allows, its gates' heads moved off their centres; `.` keeps the contact. | partly: library | finish/LVS check connectivity, and finish the marks: a step only where a `~` or a `.` stands, at a diffusion end's length from the wider gate and poly's space from the narrower, shared diffusion where a `~` or a `.` stands and none where a `/` does; a join on a node drawn without a contact is refused; post sees the junctions as drawn, the node named by its label on its diffusion. LVS does not check junction area/perimeter. | [Finger planning][planning]; [MOS drawing][mos] |
| Fingers with the drains inside | A wide device split into fingers with its fast or sensitive terminal (usually the drain) in the inner regions, for less junction on it | Finger count is schematic data; which terminal occupies a group’s outer ends still follows from diffusion sharing, without a public end-selection choice, but a `~` between a group and its neighbour fixes the net of the ends that they share. | partly: library | post sees the junction cost; LVS permits source/drain interchange. | [Finger planning][planning]; [MOS drawing][mos] |
| Gate contacts | Gates contacted often enough, and at both ends of wide fingers, that their resistance costs neither speed nor noise | Native drawing contacts a poly head along one side of each finger group/run. No double-ended gate contact or selectable contact density. | partly: library, model | Extraction sees heads and contacts, but not distributed gate resistance along a channel; `rgatemod` remains zero on both PDKs. | [MOS drawing][mos] |
| Dummy switches | A clocked switch's charge injection and clock feedthrough cancelled by a device on its node, gated by the opposite clock, which takes back as it turns on the charge that the switch pushes into the node as it turns off | `DummySwitch(dummy, switch=, node=, ratio=)` in the schematic; two clock ports state each other as their complement (`clock("clk", complement=port("clkb")), clock("clkb", complement=port("clk"))`); `dummy_switch_size` gives the dummy's size from its switch's; a block's parameters choose it with a `ledare.Ratio` field of its own. Rows place it beside its switch as any device, sharing diffusion where their fingers are of one width, and stepped between their widths where a `~` marks them (`row("MD3 ~ M3", ...)`). | yes | Validation holds the nets, the clocks and the width against the stated ratio; finish checks that each group of its fingers shares its node's diffusion with a finger of its switch; pre- and post-layout simulation measure what it cancels. | [Dummy switches][dummy-switches] |

## Routing

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Symmetric and matched wiring | A net and its mirror image with wiring of the same length, layers, vias and surroundings, so that the layout adds no systematic offset | Stick diagrams explicitly reflect or half-turn chosen wiring, within each named frame of a composition as well as in one frame. Procedural layouts supply counterpart construction too. Topology, layers, accesses and surroundings determine electrical equality. | yes | Stick's symmetry and the lowering check geometry; sym checks declared extracted equality; post checks behavior. Reflection alone does not prove equal parasitics; declarations across frames remain missing. match's same wiring compares a moderate or precise group's members' wiring to each net that they share, its resistance per unit from the drawn widths and lengths, within 10 % (GF180MCU's MP.6, similar wiring to each identical node); its capacitance sym holds where declared. MC varies no extracted wire on either PDK: every sample keeps the wiring's nominal resistance and capacitance, so equal nominal drops and couplings pass with no random spread. Varying them would take a figure for the wires' local variation, which neither PDK publishes, and a variation of each extracted wire in the samples that doesn't depend on how extraction divides a net. | [Symmetry][picture-symmetry]; [frame symmetry tests][frame-symmetry-tests]; [electrical checks][mirror] |
| Balancing wiring where the circuit isn't symmetric (dummy wiring) | Where the circuit isn't symmetric (a mirror load's diode on one side), wiring added so that the symmetric nets still see the same on both sides | Authored counterparts and a diagram's free ends (`free_end`) can add balancing metal. `mirror_x`, `mirror_y` or `half_turn` holds each free end through its counterpart. The OTA pairs internal and output wiring explicitly. | yes | Stick's expansion and the lowering check the correspondence; sym/post check the result. No automatic synthesis of compensating wiring or parasitic targets. | [Ends at nothing][ends]; [OTA diagram][ota]; [ends tests][ends-tests] |
| Crossovers of differential nets | Two nets that swap sides (a latch's outputs, a quad's nets) cross so that both see the same | Author the crossing’s channel, tracks, layers, vias and stubs directly. Both two- and four-track layouts are kept; the double tail also has an M4 feedback crossing. Crossings are no longer forced above the stack. | yes | Stick's symmetry; DRC/LVS; sym/post. No generic named crossing-style selector in diagrams: the alternatives are written out, chosen by `when`. | [Crossing fixtures][crossing-cases]; [StrongARM alternative][four-tracks]; [double tail][double-tail] |
| Coupling between a pair's two nets | Little capacitance between the two nets of a pair where it counts twice, as between a comparator's integrating nodes or a latch's outputs | Diagrams choose shorter crossings and wider separation with `spacing(a, b, times=k)`, including between a pair’s nets. There is no dedicated mutual-coupling budget or automatic technique selection. | partly: intent, check | finish checks stated spacing; post sees the capacitance. sym cannot limit a pair’s mutual capacitance, and a spec's `layout().coupling` excludes the victim and its image from aggressors. | [Spacing][picture-techniques]; [coupling query][spec-code] |
| Short critical nets | The nets whose capacitance or resistance sets speed, gain or noise kept short | Author local routes, pin reach, crossing locations and layers on actual native terminals; lowering compacts that construction. No forced full-height column per port, but no critical-net length/RC budget or topology search. | partly: intent, library | post and extracted measurements; compaction minimizes the chosen construction, not circuit-specific delay or noise. | [Routing][routes]; [pins][picture-pins] |
| Aggressors away from sensitive nets | Switching nets (clocks, outputs, a DAC's switches) kept away from high-impedance and input nets, to limit coupling and kickback | `Sensitive`/`Aggressor` and a spec's `layout().coupling` exist. Diagrams state checked spacing between sets of nets, on M2 and above, tracks as well as columns. The StrongARM uses it for clock/output separation. | yes | finish checks drawn spacing; specs bound coupling/kickback. Classifications alone supply no budget or automatic routing. No cross-layer distance rule, or movable native M1 geometry. | [Classifications][sensitive]; [techniques][picture-techniques]; [StrongARM] |
| Shielding | A grounded wire between an aggressor and a victim, or a grounded plane under a sensitive net | `shield(net, by=...)` checks flanking, connected supply/ground columns on M3 and above, including adjacent-layer aggressors. The mirror bank's stick diagram states it, which Stick's front end checks against the diagram. Track shields and planes can be authored with wires but have no corresponding general shield statement. | partly: library, check | expand and finish check stated column shields; post measures benefit. A diagram shields only the named net; its mirror image needs its own statement. | [Techniques][picture-techniques]; [mirror bank][mirror-bank]; [shield tests][technique-tests] |
| Kelvin connections | A voltage sensed at a device's terminal on a wire that carries no current, apart from the wire that does (a mirror's sources, a sense resistor) | Public native contact windows and authored branches remove the old terminal-access barrier: force and sense routes can meet at a selected device/passive terminal. No force/sense intent or check that the sense branch carries negligible current. | partly: intent, check | finish/LVS check the net connection, not Kelvin semantics; extracted IR-drop checks and post can measure its electrical result. | [Native terminals][native-code]; [authoring]; [electrical checks][mirror] |
| Star connections | The returns of several branches joined at one point, so that one branch's current doesn't move another's reference | Choose one `junction` in a procedural layout and route branches from native terminals to it; a diagram can draw branches meeting at a tee/via. No imposed per-net tree from the automatic router. | yes | finish/LVS check connectivity; post sees common impedance. No dedicated star-return declaration/check or automatic star construction. | [Authoring]; [wires][picture-wires] |
| Widths for current and IR drop | Wires that carry current (tails, supplies, a mirror's sources) wide enough that their drops don't matter | `min_width(nets, nm)` sets the minimum width of routed M2-and-up wires, or those on the metals that `layers=` names; `rail(..., width = nm)` sizes native tap rails. The power switch, the current DAC, the folded cascode, the voltage divider and the Miller OTA choose widths, and the preamplifier's diagram its `vss` columns' on `m3`. Native contact escapes start at the least width; G13 widens eligible metal below the relaxed width where room allows unless `no_widening` opts it out. No operating current chooses a width automatically. | partly: library, intent | finish checks widths; sym checks requested group drops; post sees IR drop; the electromigration test holds each wire's current per µm of its width to the PDK's limit. The remaining limit is native access/current sizing, not an inability to widen authored routing. | [Widths]; [power switch][power-switch]; [current DAC][current-dac] |
| Via arrays | Several cuts where current flows or resistance must be low and alike, and for yield | Lowering draws the largest cut array that stated wide wires at a junction and its landing window can hold, including GF180MCU’s large-array spacing; every other via at least two cuts, room made for the second, mirror images alike, and as many as fit within its shapes; the rows' gate heads two contacts or mcons; a block's `single_cuts(nets, why=...)` keeps one cut on its nets, and at the vias and heads that its `at` names (a diagram's `cuts = "one"` and `head_cuts = "one"`). | partly: intent, library, check | DRC/LVS and post for resistance; the electromigration test holds each cut's current to its limit, an array's cuts sharing it; the redundant cuts' check holds every connection to two cuts but on stated nets and vias, and where a source's, a drain's, a tap's or a resistor's head's size holds one, which the sign-off table names; no via-count requirement beyond two or per-contact array choice. | [Widths]; [via primitives][primitives]; [width tests][width-tests] |
| Electromigration | Current density in wires and vias within the foundry's limit for the circuit's lifetime | Manual wire widths and via arrays are available; specs declare DC states in `dc_states` and activities in `activities`, each a `dc_state(...)` or an `activity(...)` (or refuse them with `no_dc_state` and `no_activity`), and each use states its lifetime's junction temperature and supplies (`ledare.Lifetime`). GF180MCU's and SKY130's limits are in their descriptors, with Ledare's rough estimates of what SKY130's source leaves out, its limits at 125 °C, where the inverter's use runs, and its licon's, which the results name; `li` and both PDKs' MIM top plates stay unchecked, no figure found. The check splits each net's current over its drawn metal, at every MOSFET corner with every corner of the resistors and capacitors, and each supply that the use states: a DC state's, and an activity's over its period, held as each PDK's source holds a current that reverses; a block of blocks with its children's cells, flat, and each child's lifetime no cooler than its parent's. | partly: intent, library, check | `:<block>_<pdk>_signoff` (`--test_filter=electromigration`) fails on a wire over its limit unless `known_violations` lists it; blocks without a DC state or an activity are reported unchecked, and a block of blocks lists a shortfall in a child's cell too, unless it [inherits it from the child](writing_a_block.md#what-a-parent-inherits-from-its-children); a sweep counts each variant's shortfalls (`em`). | [Layout checks][layout-checks]; [declared hooks][spec-hooks]; [widths] |
| Layer assignment | Which metals carry which nets: sensitive nets high above the substrate, crossings on other layers, the parent's wiring above the block's | Stick diagrams and procedural layouts draw M1–M5 runs and explicit vias, choosing conductor layers directly. The former M1-strap/M2-track/M3-column automatic router has been removed. Device terminal layers remain physical constraints. | yes | Lowering clearances, DRC/LVS, sym/post. No automatic layer selection. A diagram reaching a capacitor uses that PDK’s terminal metal. | [Wires][picture-wires]; [passive terminals][picture-passives]; [authoring] |

## Isolation

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Substrate and well taps | Every body tied to its net within the latch-up distance, through little resistance | Native tap rows, resistor-row taps and substrate ties; placement checks bulk topology, and each row's tap distance within each frame by the sign-off check's measure (each point to its taps' contacts, around wells, by the space to an n-well). Rails may be widened, extended and landed along their length; a tap holds as many rows of contacts as it states (`tap(..., contact_rows=n)`). | yes | Tap reach, the sign-off test's tap distance and tap contacts (GF180MCU's LU.7, each region's contacts against its channels; on sky130A, whose rules are under NDA, Ledare's rough estimate, LU.7's 3 %) over the finished cell (`:<block>_<pdk>_signoff`), finish connectivity, DRC/LVS. Substrate service regions do not isolate different grounds. | [Native placement][native-code]; [tap rules][taps]; [rail landings][rail-landings] |
| Guard rings | A ring of substrate or well taps around a sensitive or noisy group, which collects carriers and holds the body's potential around it | `ring(tap(...), *rows, tap(...), name=...)` closes two tap rows of one net into a ring around the rows between them with columns of taps at their ends, the substrate's p+ around NMOS rows or a well's n+ around PMOS rows; routes cross it on a layer above its metal. A stick diagram states it with `ring = ` on the ring's bottom rail, naming its top rail, by whose label the ring is named. A schematic's `forward_biased(...)` requires a ring around every row that holds the stated device's fingers, and on gf180mcuD a second ring of the other region's taps around that. No intent asks for a ring for isolation: `sensitive` and `aggressor` classify nets for the wiring's coupling alone. The low-offset OTA rings its quads on sky130A; the buck stage's diagram rings MN's row, in a second ring of n-well taps on gf180mcuD. | partly: intent, model | finish holds each stated ring's tap and metal closed around its rows, of their region's type (`techniques::rings::unringed`), and every row that holds a stated forward-biased device's fingers in a ring; on gf180mcuD it marks that device's diffusion (Latchup_MK) and holds the second ring's width, contacts and distance, and the other polarity's diffusion near it to its taps (IO.1 to IO.4). The sign-off's `guard_rings`, a guideline on gf180mcuD and unchecked on sky130A, holds each ring's contacts as many as fit, its metal closed and as wide as the cell leaves room for, and no room beside it for another row of contacts (14.3.4 items 4 and 5); DRC/LVS. Against latch-up the technique has all four parts on gf180mcuD, the voltage check comparing the `forward_biased` statements with the junctions' simulated forward bias. Against substrate noise it has the statement, the drawing and the geometric checks, but no electrical substrate-noise model: Ledare's post-layout extraction treats the global p-substrate as zero lateral resistance to each device's nearest reachable substrate tap (preserving tap-contact and metal wiring resistance and all `.ext` capacitances, leaving local n-wells and isolated p-wells within their drawn boundaries, and falling back to standard extraction if a net has no reachable substrate tap or would strand non-substrate terminals or conductor/tap islands), rather than relying on Magic's bounding-box 1D p-well sheet, which shifts with unrelated geometry and parent placement and does not isolate inside guard rings. Neither PDK's files give the bulk's resistivity or doping profile (though SkyWater's documentation gives its background concentration), no intent states which groups a ring should isolate, so no check holds a group to one, and no bench measures what passes from an aggressor to a victim through the substrate. | [Guard rings][guard-rings]; [forward-biased junctions][forward-biased]; [ring tests][ring-tests] |
| Separate wells | A PMOS group in a well of its own, with its own body net (a source-tied pair), or apart from a noisy well | PMOS groups can occupy independent native frames with separate wells and taps, side by side as well as stacked. Each frame’s own bulk/well topology is validated; equal bulk nets do not merge the frames’ wells. | yes | Placement/finish, DRC and LVS; the sign-off test's well bias, whose GF180MCU rule (LU.9) a well on its own body net breaks, which its block lists, and which sky130A holds as Ledare's rough estimate. No shared-well abutment or isolated NMOS; those are separate gaps. | [Native frames][native-frames]; [frame placement][native-code]; [frame checks][frames-checks] |
| Deep n-well and isolated NMOS | NMOS in a p-well isolated from the substrate, for a body of their own or less substrate noise | NMOS still uses the common substrate; descriptors and native construction have no deep-n-well/isolated-p-well support. | no: library | No supported construction/check of isolated NMOS. | [PDK format][pdk-format]; [native placement][native-code] |
| MOSFET device classes | Thin-oxide (`core`), higher-voltage (`thick_oxide`) and other PDK MOSFET classes (low- or high-threshold, native), where a circuit selects voltage ratings or thresholds from the PDK | Schematics can place, and pre-layout benches can simulate, any MOSFET class that a PDK's descriptor defines (including `core` and `thick_oxide` on both gf180mcuD and sky130A). Native layout rows draw the classes that the descriptor gives a layout: `core` on every PDK, and gf180mcuD's `thick_oxide` (6 V), at the design manual's 5 V/6 V figures under a Dualgate band over each run of its rows. A row is of one class; a block mixes classes by rows within a frame, each run of a marked class under a band of its own and each tap row under the markers that its neighbours share, or with frames side by side, or cells at a seam, which keep each shape's own figures and the band's spaces between them. | partly: library | DRC (the band's DV rules and the 6 V figures in the foundry's deck), `finish` (the band's enclosures, crossings and outside spaces, a gate under no class's markers, and a well holding PMOS of both classes), LVS and extraction (`nfet_06v0`, `pfet_06v0`). sky130A draws `core` alone; low- and high-threshold and native classes, and 5 V devices (V5_XTOR) remain missing. Downstream checks and models (voltage ratings, tap distances, device-size model bins, hot carriers, diffusion-stress estimates) are class-aware where the descriptor defines the class. | [Native rows][native]; [finger planning][planning]; [PDK format][pdk-format] |
| Separating noisy and quiet circuits | Distance, tap rows, or grounds and substrate ties of their own between switching parts and sensitive ones | Place tap rows, separate native frames with minimum gaps, or separate child cells. These improve physical separation but cannot give quiet and noisy grounds independent substrate taps without isolation. | partly: library, model, chip | finish catches incompatible substrate nets; no substrate-noise model or chip-level floorplanner. | [Native frames][native-frames]; [hierarchy] |

## The cell as a whole

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Pin placement for a parent | Pins where the parent joins them, on the edge facing it and in a consistent order, so that the parent's wiring is short and doesn't cross the block | A diagram's pins and authored boundaries reach all four edges; `line_at(...)` constrains conductor and landmark coordinates along them. Rails reach side edges and `interface(exports = [expose(port("a"), col), ...])` exports a column whole, straight through vias, whether it reaches zero, one or two edges. A child’s pins are fixed before its parent places it. | yes | authored interface checks verify edge reach, continuable ends, and `line_at(...)` coordinates; abutment checks margins; post sees pin parasitics. Parent adaptation is local, with no solve across hierarchy. | [Pins][picture-pins]; [stated positions][pin-positions]; [hierarchy] |
| Aspect ratio | A cell of the shape its parent's floorplan needs, without empty area | Choose finger counts, repeated places, rows and native frames beside one another, aligned at tops/bottoms or named rows’ rails; routing derives row/frame gaps. No requested-aspect-ratio solver or general packing into leftover space. | partly: library | A spec's `layout().area` and `layout().width` check the actual drawing’s area/dimensions; sweeps compare sizes. Composition removes the full-cell width imposed on every group. | [Frames][native-frames]; [layout measures][spec-code] |
| Floorplan of several groups | Groups beside each other as well as above (a bias beside a pair, two stages each with its own axis), each where its nets want it | Frames (`frames = [frame(...), ...]`, `align = ...` in a stick diagram, or `place_rows([frame(...), ...], align = ...)` in a procedural layout) put transistor and passive groups side by side in one cell, with independent axes, wells and derived gaps. Stick diagrams and procedural layouts route all frames with frame-local symmetry. The Miller OTA uses three frames on GF180MCU and two on SKY130. | yes | DRC/LVS and complete Miller OTA qualification; finish checks local rows. Alignment supports tops, bottoms and named rails. General nested/2D compositions and symmetry across frames remain unsupported. | [Frames][native-frames]; [Miller OTA][miller-ota]; [frame symmetry tests][frame-symmetry-tests] |
| Decoupling of supplies and bias nets | Capacitance from a block's supply to its ground, or from a bias net to the rail it is referred to, beside the circuits that draw current from them, often in area that the layout leaves empty | Declare a MIM capacitor or gate-tied MOSFET in the schematic. Native capacitor rows can stand within a frame or beside the active frame; diagrams route their terminals. The former full-stack-width placement barrier is gone. | yes | DRC/LVS and post. No automatic empty-area fill/decap insertion; ideal supply benches provide no supply-impedance reward unless a bench models it. | [Passive rows][picture-passives]; [frame fixtures][frame-cases] |
| Hierarchy | A block built of blocks, each drawn once however often it is used, checked cell by cell | A stick diagram's rows of cells place children as the cells that their own layouts drew, mirrored and turned, joined by the diagram's routing on their pins; a test's fixture may place a cell by `Cell.place`, with `move`, `place` and `orient`. Cell-per-module hierarchy, hierarchical LVS and flat extraction. | yes | DRC/LVS, finish and parent matching/post. ExternalGds placement remains missing. | [Hierarchy]; [drawing program][layout-code] |
| Arrays of cells and abutment | Many copies of a cell in a grid on one pitch, sharing rails and wells where they abut | Rows of cells in a stick diagram, mirrored halves, `meet` and `exact_gap(…, 0)`, and `abut` with checked edge margins; a diagram's rails, straps and edge pins meet neighbours. The DAC/comparator composes this way. No array-placement helper or shared-well abutment. | partly: library | finish (draw/finishing_techniques.rs's `abutment`), DRC/LVS; parent matching/post. | [Abutment]; [DAC/comparator][dac-comparator] |
| Antenna protection | Diodes or jumpers on gates that long wires reach, so that charge collected during manufacture doesn't damage their oxide | Routing on placed terminals can explicitly take a gate wire up a layer near the gate, removing the fixed-layer barrier. A block adds a diode on the gate's net (a row of a diode, below). No antenna-specific jumper helper, automatic repair or antenna budget. | partly: library, check | GF180MCU’s invoked DRC includes antenna rules, and SKY130’s own KLayout deck checks Table Ig antenna ratios; both credit a diode's area, as the conformance suite's repaired antenna fixture shows. `diode_bias`, a rule, holds each diode reverse-biased at the DC states and over the activities, as the decks' credit of its area asks. Parent/chip wires also need protection. GF180MCU 5.4 item 2, 8.0 notes. | [Layer choices][picture-wires]; [PDK format][pdk-format]; [checks][layout-checks] |
| Fill near sensitive devices | The foundry's fill kept out of matched devices and capacitors, or symmetric over them, so that it changes neither their parasitics nor their matching | Each block carries its PDK's own fill, which its extraction and specs include, mirrored across its axis where its schematic declares mirror images, and in a layout of several frames each frame's strip about its own axes, left to right where its rows mirror a pair or a whole-frame `mirror_x` states its wiring mirrored, top to bottom where a whole-frame `mirror_y` or a script's `frame(..., mirrored_fill = True)` asks, about the height that its correspondence, its capacitor or resistor rows' images, a rail on its axis or a subcell that is its own image top to bottom, which the statement names, establish; a block states fill-sensitive resistors or capacitors, with why (`exclude_fill`), and the layout draws GF180MCU’s NDMY and PMNDMY, or SkyWater's waffle drops (Ledare's reading), over their bounding box, which its fill keeps out of; a parent merges its blocks' areas where DE.4 asks; capacitor drawing includes NDMY. No transistors by name. | partly: statement, library, check, outcome | `finish` holds the exclusions to the bottom plates and the stated areas, each alone; GF180MCU DRC checks their sizes and spaces and the dummies'; the symmetry test reads the filled extraction; block DRC omits density. A chip's fill keeps off a block where it honours the block's marks, GF180MCU's scripts with the repository's patches. | [Drawing program][layout-code]; [passives] |

## Resistors

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Unit resistors side by side | Matched resistors of one width and length, as parallel strips at one space, so that ends and edges scale alike | Native `resistors("R1 \| R2", name="loads", tap="down")`: equal-size strips, one per multiplier, matched spacing and shared markers, with a body tap below (`tap = "down"`) or above (`tap = "up"`), and top-to-bottom paired rows of resistors with opposite `tap` sides under `mirror_y`, `half_turn` or procedural `images`; diagrams route their real terminals. | yes | DRC/LVS and post; match (unit devices, distance, same well, same metal, non-minimum size) on the strips. sky130A’s descriptor offers one of SKY130’s five res_high_po widths, 0.35 µm, its least, so no matched strip there meets the non-minimum size, which the voltage divider and the resistor-load preamplifier list. The lowering keeps no via’s pads off a matched strip, as it keeps metal off a group’s gates: the divider on sky130A lists its same metal. On GF180MCU, Monte Carlo varies `poly_high` by Ledare’s estimate, as GF publishes no mismatch of it, and `poly_p` by GF’s own figure, which its ngspice models set to 0. | [Passive rows][picture-passives]; [resistor fixtures][resistor-cases]; [PDKs][concepts-pdks] |
| Interdigitation and common centroid | Matched resistors' segments alternated or placed about a centre, as for transistors | Choose the order of separately named unit resistors in native rows and place several rows/frames. A device’s multiplier strips stay together; there is no unit-distribution or common-centroid constructor for resistors. | partly: library, model | match (interdigitation, common centroid, dispersion, compactness) on the strips; LVS/post for ratios; no spatial-gradient model of resistors. | [Passive rows][picture-passives]; [matching rules][match] |
| Dummy resistors | Strips at the ends of a matched row, so that the end strips are etched as the inner ones are | Declare real schematic dummy resistors and draw them at row ends; no layout-only passive dummy mechanism. | partly: library, model | match (dummies): an identical strip beside each long side of every strip of a group; LVS compares the devices; no etch model. GF180MCU MP.4. | [Passives]; [matching rules][match] |
| Orientation and current direction | Matched strips parallel, in one orientation, so that piezoresistance and etch don't tell them apart; and each resistor's segments in pairs with opposite currents, so that the thermoelectric voltages at its contacts cancel | `flipped` turns chosen resistors end for end; a chain can alternate current directions. A row's `turned` turns its resistors a quarter or a half, each by name. | yes | DRC/LVS for geometry/connections; match (gate and current direction) on the strips; no thermoelectric or piezoresistive model. | [Passive rows][picture-passives]; [divider] |
| Body and isolation | The substrate or well under a resistor tied to a quiet net, which sets where its capacitance returns | The strips’ body is the common substrate, tied by the row’s own tap. No resistor-in-n-well/isolated-body construction. | partly: library | LVS checks body connection; post sees substrate capacitance. Quiet-net naming does not isolate the substrate. | [Passives]; [native placement][native-code] |

## MIM capacitors

For a large unit array, see
[Partitioning a large array](procedural_layouts.md#partitioning-a-large-array)
for splitting the drawing into subcells and checking the assembled geometry.

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Unit capacitors in a common-centroid array | A capacitor array of identical units, each value's units placed about the array's centre, so that a linear gradient changes every value in proportion to it, and spread from the centre to the edges as the array's units are (dispersion) | Rows of capacitor units (`capacitor_units`, a script's word and a diagram's) draw units on separate bottom plates, as `capacitor_unit` does; the CDAC’s script deals them in its common-centroid pattern. A unit row also accepts `\|` for mirror symmetry about a vertical axis (e.g. `"C1 C2 \| C1 C2"` over `"C2 C1 \| C2 C1"`), and pairs top to bottom with `images` on `frame` or `place_rows`. A layout's subcells, a script's or a diagram's, may each draw some of a capacitor's units, so that a large array is drawn in tiles, each under a fill exclusion of its own, one capacitor a bit in the schematic; a pair stands in tiles where each draws as many units of each member and pictures the pair about its axis, the tiles in a column on the block's. Native capacitor rows instead draw one named capacitor, its multipliers on one bottom plate. | yes | match (unit devices, interdigitation, common centroid, dispersion, compactness) on the plates, a group in tiles measured whole on the block's cell; `finish` counts each layout's units by its top plates, a tile's held to its plan where it is placed; `cdac_grid_test` checks the CDAC's grid of names as its rows declare it; LVS and post check units and DNL/gain. No spatial-gradient model of capacitors. | [CDAC script][cdac-script]; [CDAC grid test][cdac-geom]; [passives] |
| Dummy units around an array | Unused units at the edge, so that the outer units are etched and coupled as the inner ones are | Declare real schematic capacitors and draw them as dummy units, including required markers; no layout-only capacitor-dummy/perimeter helper. | partly: library, model | match (dummies): an identical plate beside each side of every plate of a group; LVS and post see actual capacitors/coupling. No etch model; the CDAC does not adopt them. | [Passives]; [CDAC README][cdac-readme] |
| Shielded plate wiring | Each plate's wiring kept from coupling to other nets, above all to the top plates' high-impedance node | Wires/rails can shield plate routes; the CDAC draws grounded tracks at its channel edges. Diagrams can also draw such wires, although `shield` only checks columns. | yes | post (CDAC DNL). No generic plate/track shielding statement; column-shield support should not be read as one. | [CDAC script][cdac-script]; [techniques][picture-techniques] |
| The same wiring to every unit | Every unit reached alike, so that the wiring's capacitance scales with the unit count | The CDAC explicitly gives each bottom plate a wire to its net’s track, and each row’s top plates a wire. Generic routing primitives can state the same construction. | yes | match's same wiring holds each matched unit's wiring's resistance to the net's pin, from moderate up, which the CDAC's top plates, fed from one side, fall short of; post checks electrical consequences; no generic check of the wiring's capacitance per unit. | [CDAC script][cdac-script]; [authoring] |
| Bottom plate on the driven node | The bottom plate, with the larger capacitance to the substrate, on the low-impedance node, the top plate on the sensitive one | Schematic terminals `a` (top) and `b` (bottom) are preserved by native capacitor rows and rows of capacitor units. | yes | LVS/post; extraction retains the different plate parasitics. | [Passives]; [capacitor terminal tests][capacitor-tests] |
| Fill kept out from under the plates | No fill under or over the plates, where it would change their capacitance | Capacitor drawing covers every bottom plate, a unit's too, with GF180MCU’s fill exclusion, and a stated area (`exclude_fill`, in a stick diagram or a script) can cover capacitor rows or an array, merging their exclusions on GF180MCU and drawing SkyWater's waffle drops on SKY130. On SKY130, which asks for no intrinsic exclusion, the block's own fill keeps its style's space, about 3 µm, from the plates' metals and the metals beside them. | partly: library, check | `finish` checks that NDMY covers every bottom plate; GF180MCU DRC checks the dummies' spaces from FuseTop and NDMY; the extraction includes the block's own fill. | [Passives]; [drawing program][layout-code] |

## Other devices

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Bipolar transistors in a common-centroid array | A bandgap's or a temperature sensor's vertical PNPs, ratioed 1 : 8 in a 3 × 3 array with the unit in the centre and dummies around it, so that the ratio of their current densities, which sets the difference of their base-emitter voltages, is the ratio of their counts alone | No bipolar device class, schematic/netlisting support or native layout primitive for the PDKs’ PNP devices. | no: library | No supported device/array check. | [PDK format][pdk-format]; [circuit format][circuit-format] |
| Diodes | Junction diodes as devices: clamps, temperature sensing, and the antenna diodes above | The N+ diode in the substrate and the P+ diode in an n-well, the classes `ndiode` and `pdiode` on both PDKs, devices of the circuit with their models; a row of a diode among a diagram's or a script's native rows draws one of a given width and length with its marker and its tap. No diode in a deep n-well. | partly: library, check | DRC/LVS, both Ledare's and the PDK's KLayout LVS extracting each as its class; post with its model; the voltage check holds its voltage where the PDK gives a figure (SKY130's 5.0 V). `diode_bias` holds it reverse-biased at the DC states and over the activities, its forward bias within the voltage check's figure of its junction. GF180MCU 5.4 item 2, 14.3.3. | [Passives]; [PDK format][pdk-format]; [circuit format][circuit-format] |
| MOM capacitors | Interdigitated metal fingers on several layers: a capacitor without MIM's extra layer, of small units matched by their geometry | Metal fingers can be drawn, but there is no schematic PDK MOM class/model contract or native MOM primitive; extraction-only coupling does not provide one. | no: library | No supported MOM-device check. | [PDK format][pdk-format]; [circuit format][circuit-format] |
| MOS capacitors and varactors | A gate over its channel, or over an accumulation-mode well, as a dense capacitor (decoupling, filters) or a tunable one | A MOSFET with source, drain and bulk tied together is drawable and simulatable. No dedicated PDK MOS-capacitor or varactor class/primitive. | partly: library | LVS/post for the tied MOSFET; their gate area together, a drain and source on one net and a gate on another, against Ledare's estimate (`mos_capacitor_area`, GF180MCU 5.3 item 5); no qualification of the missing dedicated devices. | [PDK format][pdk-format]; [MOS drawing][mos] |

## Summary

Counts summarize each row’s status within its stated scope, not parameter
coverage in blocks.

| Area | Techniques | yes | partly | no |
| -- | -- | -- | -- | -- |
| MOSFETs: matching | 17 | 9 | 6 | 2 |
| MOSFETs: building the devices | 5 | 2 | 3 | 0 |
| Routing | 13 | 6 | 7 | 0 |
| Isolation | 6 | 2 | 3 | 1 |
| The cell as a whole | 8 | 4 | 4 | 0 |
| Resistors | 5 | 2 | 3 | 0 |
| MIM capacitors | 6 | 4 | 2 | 0 |
| Other devices | 4 | 0 | 2 | 2 |
| All | 64 | 29 | 30 | 5 |

[abutment]: layout.md#cells-that-abut-their-neighbours
[authoring]: procedural_layouts.md
[capacitor-tests]: ../ledare/layout/stick/cases/passives_test.py
[cdac-geom]: ../blocks/cdac/cdac_grid_test.py
[cdac-readme]: ../blocks/cdac/README.md
[cdac-script]: ../blocks/cdac/cdac.stk.star
[circuit-format]: ../ledare/circuit/circuit.proto
[concepts-pdks]: concepts.md#pdks
[crossing-cases]: ../ledare/layout/stick/cases/crossings.py
[current-dac]: ../blocks/current_dac/current_dac.stk
[current-mirror]: ../blocks/current_mirror/current_mirror.stk
[current-mirror-readme]: ../blocks/current_mirror/README.md
[dac-comparator]: ../blocks/dac_comparator/dac_comparator.stk
[direction]: concepts.md#where-layout-is-going-techniques-stated-not-drawn
[divider]: ../blocks/voltage_divider/voltage_divider.stk
[double-tail]: ../blocks/double_tail/double_tail.stk
[dummies]: layout.md#dummies
[dummy-switches]: intents.md#dummy-switches
[ends]: stick_format.md#free-ends
[ends-tests]: ../ledare/layout/stick/expansion/fixtures/ends.stk
[fingers]: ../ledare/layout/fingers.py
[forward-biased]: intents.md#forward-biased-junctions
[four-tracks]: ../blocks/strongarm/strongarm.stk
[frame-cases]: ../ledare/layout/stick/cases/frames.py
[frame-symmetry-tests]: ../ledare/layout/stick/cases/frames_mirrored.stk
[frames-checks]: ../ledare/layout/stick/cases/frames_check_test.py
[frames-tests]: ../ledare/layout/stick/cases/frames_test.py
[gradients]: writing_a_block.md#gradients-across-the-die
[guard-rings]: layout.md#guard-rings
[hierarchy]: layout.md#blocks-of-blocks
[intents]: intents.md
[layout-checks]: layout.md#checks
[layout-code]: ../ledare/layout/draw/draw.rs
[low-offset]: ../blocks/ota/ota_low_offset.stk
[match]: ../ledare/signoff/matching/report.rs
[miller-ota]: ../blocks/miller_ota/miller_ota.stk
[mirror]: ../ledare/signoff/symmetry/mirror.py
[mirror-bank]: ../blocks/mirror_bank/mirror_bank.stk
[mos]: ../ledare/layout/devices/mos.py
[native]: layout.md#rows
[native-code]: ../ledare/layout/rows/native.py
[native-frames]: layout.md#frames-side-by-side
[ota]: ../blocks/ota/ota.stk
[passives]: ../ledare/layout/devices/passives.py
[pdk-format]: ../ledare/pdk/pdk.proto
[picture-passives]: stick_format.md#passive-rows
[picture-pins]: stick_format.md#edges-and-pins
[picture-symmetry]: stick_format.md#symmetry
[picture-techniques]: stick_format.md#other-statements
[picture-wires]: stick_format.md#wires-and-joins
[pictures]: stick_format.md
[pin-positions]: layout.md#stated-pin-positions
[planning]: ../ledare/layout/rows/planning.rs
[power-switch]: ../blocks/power_switch/power_switch.stk
[primitives]: ../ledare/layout/devices/primitives.py
[rail-landings]: stick_format.md#rails
[resistor-cases]: ../ledare/layout/stick/cases/resistors.py
[resistor-preamp]: ../blocks/resistor_preamp/resistor_preamp.stk
[resistor-preamp-readme]: ../blocks/resistor_preamp/README.md
[ring-tests]: ../ledare/layout/stick/cases/rings_check_test.py
[room-tests]: ../ledare/layout/stick/cases/room_test.py
[routes]: lowering.md
[sensitive]: intents.md#sensitive-nets-and-aggressors
[spec-code]: bench_format.md#a-spec
[spec-hooks]: bench_format.md#a-spec
[strongarm]: ../blocks/strongarm/strongarm.stk
[taps]: ../ledare/layout/rows/taps.rs
[technique-tests]: ../ledare/layout/techniques_test.py
[width-tests]: ../ledare/layout/stick/cases/widths_test.py
[widths]: lowering.md#wire-widths
