<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layout coverage

The layout techniques that analog designers and layout engineers use, set
against what Ledare can express and check. Reviewed on 2026-10-28 against
`1098ca2c`, including completed picture composition and removal of the automatic
rows router; updated on 2026-11-29 where the stick diagrams, which replaced the
pictures, change what it says. The 63 techniques below are the original
inventory's 62 and dummy switches; the assessment and evidence describe the
current code, rather than the first stress-test layouts. ESD, pads, seal rings
and whole-chip fill remain outside the block-level inventory.
[A proposal][pdk-rules] inventories the PDKs' rules and guidelines that their
decks don't check, by rule ID, each with the technique that serves it where one
does.

## Direction

A block should offer implementation techniques as choices that an agent can
explore alongside device sizes. [Concepts][direction] asks four things of each
technique: a statement, a library drawing rule, an independent check, and a
reward in simulation or a schematic requirement. Being able to draw a technique
does not mean all four exist, or that a sweep can select it in every block.

## Current interfaces

The main construction is **native placement plus routing authored on its
terminals**. Stick diagrams and procedural layouts declare transistors, taps,
resistor rows, capacitor rows and frames side by side (each with its own axis
and wells), which `place_rows` places and exposes as actual terminals. Stick
diagrams state topology, layers, vias, local orders and correspondences;
procedural layouts complement them where structure varies with parameters.
Lowering derives the necessary row and frame gaps where they are `auto` or
`at_least`, while keeping the declared placement freedoms. It does not select
topology or placement techniques. See [stick diagrams][pictures],
[procedural layouts][authoring], [routing][routes] and [frames][native-frames].

**The automatic rows router and its public routing plans have been removed.**
The Miller OTA drew from pictures on both PDKs, completing the migration; every
block draws from its stick diagram or its procedural layout since the pictures
went. `Layout.rows`, `plan`, `stack`, `Beside`, `PassiveStack` and their routing
choices are no longer alternatives available to a block. Native row placement
remains, including diffusion sharing, taps and dummies; higher-level automatic
routing is to be rebuilt on the authored-routing API. See
[completed composition][composition-proposal].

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
`least_widths(..., why=...)`, which sign-off names; G13's check finds each line
left at the least where the cell has room, with the reason.
[Details](decisions/layout_library.md#the-layout-library).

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
DFM.11); checks of legality keep the PDK's least. `least_spaces(..., why=...)`
keeps the least where the solve can't make room; G13's check finds every pair
nearer than the relaxed space.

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
rectangle does not. Each row links to implementation, guides or tests; proposals
are identified where they describe unbuilt work. The original stress-test
findings remain in the block READMEs and proposal histories, rather than serving
as current measurements here.

Checks used below:

- **finish**: connection/pin checks and statements checked from drawn shapes
  (`clear`, `spacing`, `shield`, `width`, dummies and abutment). Placement also
  checks mirrored device pairs and tap reach.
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
  each member's share of its voltage that its wiring takes and its other end's
  coupling to the net that they share, held to a fraction of two units' spread.
  Groups of instances aren't compared, nor is a group whose members are in
  parallel on the same nets, which the extracted netlist can't tell apart: the
  report names each as not compared.
- **match**: requested geometric properties measured from the finished cell’s
  recognised fingers, resistors’ strips and capacitors’ plates, including placed
  children and their surroundings. Instance groups are listed as unchecked; the
  CDAC has its own **geom** placement test too.
- **post**: the block’s spec on the extracted netlist, with wiring R/C and
  junction geometry, limited to what the spec measures.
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
| Mirror symmetry about an axis | The two halves of a differential circuit drawn as mirror images, so that their devices and wiring match | Native row `\|` and schematic `Symmetric`/`Mirrored` retain device-pair checks. Stick diagrams declare `mirror_x`, `mirror_y` and `half_turn`; in a multi-frame diagram, each frame's `symmetry` holds its own, about its axis. | yes | DRC/LVS; sym where electrical equality is declared; match and grad where requested. Symmetry within each frame is supported; symmetry across frames remains missing. | [Symmetry][picture-symmetry]; [frame symmetry tests][frame-symmetry-tests] |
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
| Diffusion length (LOD) | Every matched finger the same distance from its gate to the diffusion's edges, as STI stress shifts threshold and mobility by it | Placement shares diffusion where possible and dummies extend it. No per-finger SA/SB or diffusion-end constraint; `fingers.py` measures the resulting lengths. | partly: library, model | match compares the LOD weighting. After layout each extracted finger’s SA and SB feed SKY130’s stress model, and on GF180MCU, whose stress coefficients are zero, Ledare’s rough estimate from SKY130’s coefficients ([diffusion_stress.md](proposals/done/diffusion_stress.md)). | [Finger recognition][fingers]; [matching rules][match]; [model gaps][model-gaps]; [estimates' inventory, "Stress from the diffusion's length (LOD)"][estimates] |
| Well proximity | Matched devices far from well edges, and equally far, as implant scattered from the well's edge shifts thresholds | Tap rows and separate frames can separate devices from well edges; `at_least` can reserve extra separation. No device-by-device equal-well-distance placement constraint. | partly: library, model | match measures actual well edges. Neither supported PDK’s simulation models the well-proximity effect in this flow. | [Frames][native-frames]; [finger recognition][fingers]; [model gaps][model-gaps] |
| Metal over matched devices | No unrelated conductors over matched gates, or the same metal over each, as metal above a channel changes its stress and hydrogen passivation and couples to its gate | Diagrams and scripts choose all routes and can state `clear(*rows)` on every conductor, including metal beyond the former router’s M3 columns, and `same_metal(*members, coverage=...)`, which the lowering holds as choices of its solve: with `"none"`, standing each shape that it draws off a matched group’s gates, beside them or over a contact between two where it fits; with `"equal"`, placing the columns and tracks that cross the group’s rows so that each member’s share under each conductor is within 1 % of the others’; or names why it can’t. Routing can be kept beside a pair; the resistor-load preamplifier now meets its precise group with no listed mismatches, and the current mirror's stick diagram states `same_metal(["M1", "M2"], coverage = "equal")`, which its picture's drawing met without stating it. | partly: library, model | finish checks clear rows, and metal kept off a group’s gates or covering them alike, on every conductor that match reads; match checks each member’s metal coverage, and, where a group asks for it (`NoMimAbove`, which the moderate and precise presets include), that no MIM capacitor's top plate stands over its gates (GF180MCU's G.MIM). `clear` allows the union of the rows’ nets, while matching judges each member’s own nets. No unrelated conductors holds other nets' metal, poly and diffusion over or under a precise group's gates, strips and plates (GF180MCU's MP.10), and the sign-off checks' routing over resistors other nets' conductors over or under every resistor of a class that the PDK names (SKY130's rcx.rst). Equal coverage places the metal that the layout draws and adds none, so where that metal can’t match the shares wherever it stands (the mirror bank’s collectors), it refuses; stress/passivation remain unmodelled. | [Techniques][picture-techniques]; [resistor preamp README][resistor-preamp-readme]; [current mirror][current-mirror] |
| Mechanical stress across the die | Matched devices away from stress (die edges and corners, pads, the package), on a common centroid that cancels a stress gradient | Common centroid and orientation are available locally; no die/package stress model or chip placement vocabulary. | no: chip, model | No stress check. A linear process-gradient test is not a mechanical stress model. | [Gradients]; [model gaps][model-gaps] |
| Thermal symmetry | Matched devices on one isotherm of the heat sources (output stages, power devices), or about them in common centroid | A designer can place groups about an axis, but there is no declaration of heat sources or thermal placement rule. | no: intent, model | Simulations use one temperature; no self-heating or thermal-coupling model, including heat from other blocks. | [Model gaps][verification-deferred]; [estimates' inventory, "Self-heating and thermal coupling"][estimates] |
| What must match, and how well | Tell the layout and its checks which devices form a matched group, of what ratio, and how closely they must match | `minimal_match`, `moderate_match` and `precise_match` expand to explicit geometric and electrical properties; overrides replace only their helper’s electrical contribution. Structural `Symmetric`/`Mirrored` and `ParasiticSymmetry` are independent. Blocks declare groups and list intentional shortfalls. | yes | match checks requested geometry of MOS, resistor and capacitor groups; sym checks requested parasitic equality and group drops/coupling of MOS, resistor and capacitor groups (G29 of proposals/done/pdk_rules.md). Instance groups are declared, but neither check has rules for them. A block's sign-off table rates its matching, symmetry or drops line Unsupported where no group was checked. | [Intents]; [matching rules][match]; [electrical checks][mirror] |

## MOSFETs: building the devices

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Row orientation (which side the sources face) | Sources towards the supply's rail, the drains of facing rows into one channel, gates away from aggressors | Native rows require explicit `row(..., sd="up"/"down")`. The former engine’s automatic choice of an omitted orientation has been removed; native placement leaves that choice to the author. | yes | DRC/LVS; match, sym/post as applicable. Each place's source end is planning's, turned for a group's current direction where it asks (Same current direction, above). | [Native rows][native]; [native placement][native-code] |
| Shared diffusion and stacked devices | Neighbours on one net share a source or drain (series stacks, a latch beside its reset switch), for less junction and area | Native placement retains automatic end sharing for same-width adjacent finger groups whose facing nets can join. A row string's mark between two neighbours states it: `~` shares their diffusion at any widths, stepped between them where they differ, which fixes the net between them and so their turnings, and `/` keeps them apart. No uncontacted stack, whose gates' space PL.3b's guideline asks and proposals/done/pdk_rules.md's G1 would check, nor butted tap (its G3). | partly: library | finish/LVS check connectivity, and finish the marks: a step only where a `~` stands, at a diffusion end's length from the wider gate and poly's space from the narrower, shared diffusion where a `~` stands and none where a `/` does; post sees the junctions as drawn. LVS does not check junction area/perimeter. | [Finger planning][planning]; [MOS drawing][mos] |
| Fingers with the drains inside | A wide device split into fingers with its fast or sensitive terminal (usually the drain) in the inner regions, for less junction on it | Finger count is schematic data; which terminal occupies a group’s outer ends still follows from diffusion sharing, without a public end-selection choice, but a `~` between a group and its neighbour fixes the net of the ends that they share. | partly: library | post sees the junction cost; LVS permits source/drain interchange. | [Finger planning][planning]; [MOS drawing][mos] |
| Gate contacts | Gates contacted often enough, and at both ends of wide fingers, that their resistance costs neither speed nor noise | Native drawing contacts a poly head along one side of each finger group/run. No double-ended gate contact or selectable contact density. | partly: library, model | Extraction sees heads and contacts, but not distributed gate resistance along a channel; `rgatemod` remains zero on both PDKs. | [MOS drawing][mos]; [model gaps][model-gaps] |
| Dummy switches | A clocked switch's charge injection and clock feedthrough cancelled by a device on its node, gated by the opposite clock, which takes back as it turns on the charge that the switch pushes into the node as it turns off | `DummySwitch(dummy, switch=, node=, ratio=)` in the schematic; two clock ports state each other as their complement (`clock("clk", complement="clkb"), clock("clkb", complement="clk")`); `dummy_switch_size` gives the dummy's size from its switch's; a block's parameters choose it with a `ledare.Ratio` field of its own. Rows place it beside its switch as any device, sharing diffusion where their fingers are of one width, and stepped between their widths where a `~` marks them (`row("MD3 ~ M3", ...)`). | yes | Validation holds the nets, the clocks and the width against the stated ratio; finish checks that each group of its fingers shares its node's diffusion with a finger of its switch; pre- and post-layout simulation measure what it cancels. | [Dummy switches][dummy-switches] |

## Routing

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Symmetric and matched wiring | A net and its mirror image with wiring of the same length, layers, vias and surroundings, so that the layout adds no systematic offset | Stick diagrams explicitly reflect or half-turn chosen wiring, within each named frame of a composition as well as in one frame. Procedural layouts supply counterpart construction too. Topology, layers, accesses and surroundings determine electrical equality. | yes | Stick's symmetry and the lowering check geometry; sym checks declared extracted equality; post checks behavior. Reflection alone does not prove equal parasitics; declarations across frames remain missing. match's same wiring compares a moderate or precise group's members' wiring to each net that they share, its resistance per unit from the drawn widths and lengths, within 10 % (GF180MCU's MP.6, similar wiring to each identical node); its capacitance sym holds where declared. MC varies no extracted wire on either PDK: every sample keeps the wiring's nominal resistance and capacitance, so equal nominal drops and couplings pass with no random spread. Varying them would take a figure for the wires' local variation, which neither PDK publishes, and a variation of each extracted wire in the samples that doesn't depend on how extraction divides a net. | [Symmetry][picture-symmetry]; [frame symmetry tests][frame-symmetry-tests]; [electrical checks][mirror]; [estimates' inventory, "Wire mismatch"][estimates] |
| Balancing wiring where the circuit isn't symmetric (dummy wiring) | Where the circuit isn't symmetric (a mirror load's diode on one side), wiring added so that the symmetric nets still see the same on both sides | Authored counterparts and a diagram's free ends (`end()`) can add balancing metal. `mirror_x`, `mirror_y` or `half_turn` holds each free end through its counterpart. The OTA pairs internal and output wiring explicitly. | yes | Stick's expansion and the lowering check the correspondence; sym/post check the result. No automatic synthesis of compensating wiring or parasitic targets. | [Ends at nothing][ends]; [OTA diagram][ota]; [ends tests][ends-tests] |
| Crossovers of differential nets | Two nets that swap sides (a latch's outputs, a quad's nets) cross so that both see the same | Author the crossing’s channel, tracks, layers, vias and stubs directly. Both two- and four-track layouts are kept; the double tail also has an M4 feedback crossing. Crossings are no longer forced above the stack. | yes | Stick's symmetry; DRC/LVS; sym/post. No generic named crossing-style selector in diagrams: the alternatives are written out, chosen by `when`. | [Crossing fixtures][crossing-cases]; [StrongARM alternative][four-tracks]; [double tail][double-tail] |
| Coupling between a pair's two nets | Little capacitance between the two nets of a pair where it counts twice, as between a comparator's integrating nodes or a latch's outputs | Diagrams choose shorter crossings and wider separation with `spacing(a, b, times=k)`, including between a pair’s nets. There is no dedicated mutual-coupling budget or automatic technique selection. | partly: intent, check | finish checks stated spacing; post sees the capacitance. sym cannot limit a pair’s mutual capacitance, and a spec's `layout().coupling` excludes the victim and its image from aggressors. | [Spacing][picture-techniques]; [coupling query][spec-code] |
| Short critical nets | The nets whose capacitance or resistance sets speed, gain or noise kept short | Author local routes, pin reach, crossing locations and layers on actual native terminals; lowering compacts that construction. No forced full-height column per port, but no critical-net length/RC budget or topology search. | partly: intent, library | post and extracted measurements; compaction minimizes the chosen construction, not circuit-specific delay or noise. | [Routing][routes]; [pins][picture-pins] |
| Aggressors away from sensitive nets | Switching nets (clocks, outputs, a DAC's switches) kept away from high-impedance and input nets, to limit coupling and kickback | `Sensitive`/`Aggressor` and a spec's `layout().coupling` exist. Diagrams state checked spacing between sets of nets, on M2 and above, tracks as well as columns. The StrongARM uses it for clock/output separation. | yes | finish checks drawn spacing; specs bound coupling/kickback. Classifications alone supply no budget or automatic routing. No cross-layer distance rule, or movable native M1 geometry. | [Classifications][sensitive]; [techniques][picture-techniques]; [StrongARM] |
| Shielding | A grounded wire between an aggressor and a victim, or a grounded plane under a sensitive net | `shield(net, by=...)` checks flanking, connected supply/ground columns on M3 and above, including adjacent-layer aggressors. The mirror bank's stick diagram states it, which Stick's front end checks against the diagram. Track shields and planes can be authored with wires but have no corresponding general shield statement. | partly: library, check | expand and finish check stated column shields; post measures benefit. A diagram shields only the named net; its mirror image needs its own statement. | [Techniques][picture-techniques]; [mirror bank][mirror-bank]; [shield tests][technique-tests] |
| Kelvin connections | A voltage sensed at a device's terminal on a wire that carries no current, apart from the wire that does (a mirror's sources, a sense resistor) | Public native contact windows and authored branches remove the old terminal-access barrier: force and sense routes can meet at a selected device/passive terminal. No force/sense intent or check that the sense branch carries negligible current. | partly: intent, check | finish/LVS check the net connection, not Kelvin semantics; extracted IR-drop checks and post can measure its electrical result. | [Native terminals][native-code]; [authoring]; [electrical checks][mirror] |
| Star connections | The returns of several branches joined at one point, so that one branch's current doesn't move another's reference | Choose one `junction` in a procedural layout and route branches from native terminals to it; a diagram can draw branches meeting at a tee/via. No imposed per-net tree from the automatic router. | yes | finish/LVS check connectivity; post sees common impedance. No dedicated star-return declaration/check or automatic star construction. | [Authoring]; [wires][picture-wires] |
| Widths for current and IR drop | Wires that carry current (tails, supplies, a mirror's sources) wide enough that their drops don't matter | `width(nets, nm)` sizes routed M2-and-up wires, or those on the metals that `layers=` names; `rail(..., width = nm)` sizes native tap rails. The power switch, the current DAC, the folded cascode, the voltage divider and the Miller OTA choose widths, and the preamplifier's diagram its `vss` columns' on `m3`. Native contact escapes start at the least width; G13 widens eligible metal where room allows. No operating current chooses a width automatically. | partly: library, intent | finish checks widths; sym checks requested group drops; post sees IR drop; the electromigration test holds each wire's current per µm of its width to the PDK's limit. The remaining limit is native access/current sizing, not an inability to widen authored routing. | [Widths]; [power switch][power-switch]; [current DAC][current-dac] |
| Via arrays | Several cuts where current flows or resistance must be low and alike, and for yield | Lowering draws the largest cut array that stated wide wires at a junction and its landing window can hold, including GF180MCU’s large-array spacing; every other via at least two cuts, room made for the second, mirror images alike, and as many as fit within its shapes; the rows' gate heads two contacts or mcons; a block's `single_cuts(nets, why=...)` keeps one cut on its nets. | partly: intent, library, check | DRC/LVS and post for resistance; the electromigration test holds each cut's current to its limit, an array's cuts sharing it; the redundant cuts' check holds every connection to two cuts but on stated nets, which the sign-off table names; no via-count requirement beyond two or per-contact array choice. | [Widths]; [via primitives][primitives]; [width tests][width-tests] |
| Electromigration | Current density in wires and vias within the foundry's limit for the circuit's lifetime | Manual wire widths and via arrays are available; specs declare DC states in `dc_states` and activities in `activities`, each a `dc_state(...)` or an `activity(...)` (or refuse them with `no_dc_state` and `no_activity`), and each use states its lifetime's junction temperature and supplies (`ledare.Lifetime`). GF180MCU's and SKY130's limits are in their descriptors, with Ledare's rough estimates of what SKY130's source leaves out, its limits at 125 °C, where the inverter's use runs, and its licon's, which the results name; `li` and both PDKs' MIM top plates stay unchecked, no figure found. The check splits each net's current over its drawn metal, at every MOSFET corner with every corner of the resistors and capacitors, and each supply that the use states: a DC state's, and an activity's over its period, held as each PDK's source holds a current that reverses; a block of blocks with its children's cells, flat, and each child's lifetime no cooler than its parent's. | partly: intent, library, check | `:<block>_<pdk>_electromigration` fails on a wire over its limit unless `known_violations` lists it; blocks without a DC state or an activity are reported unchecked, and a block of blocks lists a shortfall in a child's cell as its own; a sweep counts each variant's shortfalls (`em`). The EM proposal is built: steps 1 to 6 and 8 to 10, and step 7 for each block that listed shortfalls, the voltage divider (commit 7cd391373), the Miller OTA (commit b542cbaf7) and the resistor-load preamplifier (commit cc95d4e15). | [EM proposal][em]; [declared hooks][dc-states]; [widths] |
| Layer assignment | Which metals carry which nets: sensitive nets high above the substrate, crossings on other layers, the parent's wiring above the block's | Stick diagrams and procedural layouts draw M1–M5 runs and explicit vias, choosing conductor layers directly. The former M1-strap/M2-track/M3-column automatic router has been removed. Device terminal layers remain physical constraints. | yes | Lowering clearances, DRC/LVS, sym/post. No automatic layer selection. A diagram reaching a capacitor uses that PDK’s terminal metal. | [Wires][picture-wires]; [passive terminals][picture-passives]; [authoring] |

## Isolation

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Substrate and well taps | Every body tied to its net within the latch-up distance, through little resistance | Native tap rows, resistor-row taps and substrate ties; placement checks bulk topology, and each row's tap distance within each frame by the sign-off check's measure (each point to its taps' contacts, around wells, by the space to an n-well). Rails may be widened, extended and landed along their length; a tap holds as many rows of contacts as it states (`tap(..., contact_rows=n)`). | yes | Tap reach, the sign-off test's tap distance and tap contacts (GF180MCU's LU.7, each region's contacts against its channels; on sky130A, whose rules are under NDA, Ledare's rough estimate, LU.7's 3 %) over the finished cell (`:<block>_<pdk>_signoff`), finish connectivity, DRC/LVS. Substrate service regions do not isolate different grounds. | [Native placement][native-code]; [tap rules][taps]; [rail landings][rail-landings] |
| Guard rings | A ring of substrate or well taps around a sensitive or noisy group, which collects carriers and holds the body's potential around it | `ring(tap(...), *rows, tap(...), name=...)` closes two tap rows of one net into a ring around the rows between them with columns of taps at their ends, the substrate's p+ around NMOS rows or a well's n+ around PMOS rows; routes cross it on a layer above its metal. A stick diagram states it with `ring = ` on the ring's bottom rail, naming its top rail, by whose label the ring is named. A schematic's `forward_biased(...)` requires a ring around every row that holds the stated device's fingers, and on gf180mcuD a second ring of the other region's taps around that. No intent asks for a ring for isolation: `sensitive` and `aggressor` classify nets for the wiring's coupling alone. The low-offset OTA rings its quads on sky130A; the buck stage's diagram rings MN's row, in a second ring of n-well taps on gf180mcuD. | partly: intent, model | finish holds each stated ring's tap and metal closed around its rows, of their region's type (`techniques::rings::unringed`), and every row that holds a stated forward-biased device's fingers in a ring; on gf180mcuD it marks that device's diffusion (Latchup_MK) and holds the second ring's width, contacts and distance, and the other polarity's diffusion near it to its taps (IO.1 to IO.4). The sign-off's `guard_rings`, a guideline on gf180mcuD and unchecked on sky130A, holds each ring's contacts as many as fit, its metal closed and as wide as the cell leaves room for, and no room beside it for another row of contacts (14.3.4 items 4 and 5); DRC/LVS. Against latch-up the technique has all four parts on gf180mcuD, the voltage check comparing the `forward_biased` statements with the junctions' simulated forward bias. Against substrate noise it has the statement, the drawing and the geometric checks, and a model that nothing measures: the post-layout extraction resolves the substrate into a resistor network from the p-well's sheet resistance, and each n-well into one of its own; NMOS bodies join the substrate's network and PMOS bodies their n-well's, at nodes spread across the cell, so a ring changes the extracted networks; but no intent states which groups a ring should isolate, so no check holds a group to one, and no bench measures what passes from an aggressor to a victim through the substrate. The substrate's network is a sheet at the p-well's resistance, with no bulk below it: neither PDK's files give the bulk's resistivity or doping profile, though SkyWater's documentation gives its background concentration. | [Guard rings][guard-rings]; [forward-biased junctions][forward-biased]; [ring tests][ring-tests] |
| Separate wells | A PMOS group in a well of its own, with its own body net (a source-tied pair), or apart from a noisy well | PMOS groups can occupy independent native frames with separate wells and taps, side by side as well as stacked. Each frame’s own bulk/well topology is validated; equal bulk nets do not merge the frames’ wells. | yes | Placement/finish, DRC and LVS; the sign-off test's well bias, whose GF180MCU rule (LU.9) a well on its own body net breaks, which its block lists, and which sky130A holds as Ledare's rough estimate. No shared-well abutment or isolated NMOS; those are separate gaps. | [Native frames][native-frames]; [frame placement][native-code]; [frame checks][frames-checks] |
| Deep n-well and isolated NMOS | NMOS in a p-well isolated from the substrate, for a body of their own or less substrate noise | NMOS still uses the common substrate; descriptors and native construction have no deep-n-well/isolated-p-well support. | no: library | No supported construction/check of isolated NMOS. | [PDK format][pdk-format]; [native placement][native-code] |
| Separating noisy and quiet circuits | Distance, tap rows, or grounds and substrate ties of their own between switching parts and sensitive ones | Place tap rows, separate native frames with minimum gaps, or separate child cells. These improve physical separation but cannot give quiet and noisy grounds independent substrate taps without isolation. | partly: library, model, chip | finish catches incompatible substrate nets; no substrate-noise model or chip-level floorplanner. | [Native frames][native-frames]; [composition][composition-contract] |

## The cell as a whole

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Pin placement for a parent | Pins where the parent joins them, on the edge facing it and in a consistent order, so that the parent's wiring is short and doesn't cross the block | A diagram's pins and authored boundaries reach all four edges; `pins_at`/`EdgePin` states positions along them. Rails reach side edges and a column's `pin = True` exports it whole, straight through vias, whether it reaches zero, one or two edges. A child’s pins are fixed before its parent places it. | yes | finish checks edge reach and stated position; abutment checks margins; post sees pin parasitics. Parent adaptation is local, with no solve across hierarchy. | [Pins][picture-pins]; [stated positions][pin-positions]; [composition contract][composition-contract] |
| Aspect ratio | A cell of the shape its parent's floorplan needs, without empty area | Choose finger counts, repeated places, rows and native frames beside one another, aligned at tops/bottoms or named rows’ rails; routing derives row/frame gaps. No requested-aspect-ratio solver or general packing into leftover space. | partly: library | A spec's `layout().area` and `layout().width` check the actual drawing’s area/dimensions; sweeps compare sizes. Composition removes the full-cell width imposed on every group. | [Frames][native-frames]; [layout measures][spec-code] |
| Floorplan of several groups | Groups beside each other as well as above (a bias beside a pair, two stages each with its own axis), each where its nets want it | Frames (`frames = [frame(...), ...]`, `align = ...` in a stick diagram, or `place_rows([frame(...), ...], align = ...)` in a procedural layout) put transistor and passive groups side by side in one cell, with independent axes, wells and derived gaps. Stick diagrams and procedural layouts route all frames with frame-local symmetry. The Miller OTA uses three frames on GF180MCU and two on SKY130. | yes | DRC/LVS and complete Miller OTA qualification; finish checks local rows. Alignment supports tops, bottoms and named rails. General nested/2D compositions and symmetry across frames remain unsupported. | [Frames][native-frames]; [Miller OTA][miller-ota]; [frame symmetry tests][frame-symmetry-tests] |
| Decoupling of supplies and bias nets | Capacitance from a block's supply to its ground, or from a bias net to the rail it is referred to, beside the circuits that draw current from them, often in area that the layout leaves empty | Declare a MIM capacitor or gate-tied MOSFET in the schematic. Native capacitor rows can stand within a frame or beside the active frame; diagrams route their terminals. The former full-stack-width placement barrier is gone. | yes | DRC/LVS and post. No automatic empty-area fill/decap insertion; ideal supply benches provide no supply-impedance reward unless a bench models it. | [Passive rows][picture-passives]; [frame fixtures][frame-cases] |
| Hierarchy | A block built of blocks, each drawn once however often it is used, checked cell by cell | A stick diagram's rows of cells place children as the cells that their own layouts drew, mirrored and turned, joined by the diagram's routing on their pins; a test's fixture may place a cell by `Cell.place`, with `move`, `place` and `orient`. Cell-per-module hierarchy, hierarchical LVS and flat extraction. | yes | DRC/LVS, finish and parent matching/post. ExternalGds placement remains missing. | [Hierarchy]; [drawing program][layout-code]; [instance-picture proposal][instance-pictures] |
| Arrays of cells and abutment | Many copies of a cell in a grid on one pitch, sharing rails and wells where they abut | Rows of cells in a stick diagram, mirrored halves, `meet` and `exact_gap(…, 0)`, and `abut` with checked edge margins; a diagram's rails, straps and edge pins meet neighbours. The DAC/comparator composes this way. No array-placement helper or shared-well abutment. | partly: library | finish (draw/finishing_techniques.rs's `abutment`), DRC/LVS; parent matching/post. | [Abutment]; [DAC/comparator][dac-comparator] |
| Antenna protection | Diodes or jumpers on gates that long wires reach, so that charge collected during manufacture doesn't damage their oxide | Routing on placed terminals can explicitly take a gate wire up a layer near the gate, removing the fixed-layer barrier. A block adds a diode on the gate's net (a row of a diode, below). No antenna-specific jumper helper, automatic repair or antenna budget. | partly: library, check | GF180MCU’s invoked DRC includes antenna rules, and SKY130’s own KLayout deck checks Table Ig antenna ratios; both credit a diode's area, as the conformance suite's repaired antenna fixture shows. `diode_bias`, a rule, holds each diode reverse-biased at the DC states and over the activities, as the decks' credit of its area asks. Parent/chip wires also need protection. GF180MCU 5.4 item 2, 8.0 notes. | [Layer choices][picture-wires]; [PDK format][pdk-format]; [DRC setup][drc-decisions] |
| Fill near sensitive devices | The foundry's fill kept out of matched devices and capacitors, or symmetric over them, so that it changes neither their parasitics nor their matching | Each block carries its PDK's own fill, which its extraction and specs include, mirrored across its axis where its schematic declares mirror images; a block states fill-sensitive resistors or capacitors, with why (`exclude_fill`), and the layout draws GF180MCU’s NDMY and PMNDMY, or SkyWater's waffle drops (Ledare's reading), over their bounding box, which its fill keeps out of; a parent merges its blocks' areas where DE.4 asks; capacitor drawing includes NDMY. No transistors by name. | partly: statement, library, check, outcome | `finish` holds the exclusions to the bottom plates and the stated areas, each alone; GF180MCU DRC checks their sizes and spaces and the dummies'; the symmetry test reads the filled extraction; block DRC omits density. A chip's fill keeps off a block where it honours the block's marks, GF180MCU's scripts with the repository's patches. | [Drawing program][layout-code]; [passives] |

## Resistors

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Unit resistors side by side | Matched resistors of one width and length, as parallel strips at one space, so that ends and edges scale alike | Native `resistors("R1 \| R2", name="loads")`: equal-size strips, one per multiplier, matched spacing and shared markers, with a body tap; diagrams route their real terminals. | yes | DRC/LVS and post; match (unit devices, distance, same well, same metal, non-minimum size) on the strips. sky130A’s descriptor offers one of SKY130’s five res_high_po widths, 0.35 µm, its least, so no matched strip there meets the non-minimum size, which the voltage divider and the resistor-load preamplifier list. The lowering keeps no via’s pads off a matched strip, as it keeps metal off a group’s gates (proposals/framework_feedback.md, “The lowering keeps no via’s pads off a matched strip”): the divider on sky130A lists its same metal. On GF180MCU, Monte Carlo varies `poly_high` by Ledare’s estimate, as GF publishes no mismatch of it, and `poly_p` by GF’s own figure, which its ngspice models set to 0. | [Passive rows][picture-passives]; [resistor fixtures][resistor-cases]; [Ledare’s estimates][estimates-decisions] |
| Interdigitation and common centroid | Matched resistors' segments alternated or placed about a centre, as for transistors | Choose the order of separately named unit resistors in native rows and place several rows/frames. A device’s multiplier strips stay together; there is no unit-distribution or common-centroid constructor for resistors. | partly: library, model | match (interdigitation, common centroid, dispersion, compactness) on the strips; LVS/post for ratios; no spatial-gradient model of resistors. | [Passive rows][picture-passives]; [matching rules][match] |
| Dummy resistors | Strips at the ends of a matched row, so that the end strips are etched as the inner ones are | Declare real schematic dummy resistors and draw them at row ends; no layout-only passive dummy mechanism. | partly: library, model | match (dummies): an identical strip beside each long side of every strip of a group; LVS compares the devices; no etch model. GF180MCU MP.4. | [Passives]; [matching rules][match] |
| Orientation and current direction | Matched strips parallel, in one orientation, so that piezoresistance and etch don't tell them apart; and each resistor's segments in pairs with opposite currents, so that the thermoelectric voltages at its contacts cancel | `flipped` turns chosen resistors end for end; a chain can alternate current directions. A row's `turned` turns its resistors a quarter or a half, each by name. | yes | DRC/LVS for geometry/connections; match (gate and current direction) on the strips; no thermoelectric or piezoresistive model. | [Passive rows][picture-passives]; [divider] |
| Body and isolation | The substrate or well under a resistor tied to a quiet net, which sets where its capacitance returns | The strips’ body is the common substrate, tied by the row’s own tap. No resistor-in-n-well/isolated-body construction. | partly: library | LVS checks body connection; post sees substrate capacitance. Quiet-net naming does not isolate the substrate. | [Passives]; [native placement][native-code] |

## MIM capacitors

| Technique | For | Ledare today | Status | Checks and remaining gaps | Evidence |
| -- | -- | -- | -- | -- | -- |
| Unit capacitors in a common-centroid array | A capacitor array of identical units, each value's units placed about the array's centre, so that a linear gradient changes every value in proportion to it, and spread from the centre to the edges as the array's units are (dispersion) | Rows of capacitor units (`capacitor_units`, a script's word) draw units on separate bottom plates, as `capacitor_unit` does; the CDAC’s script deals them in its common-centroid pattern. Native capacitor rows instead draw one named capacitor, its multipliers on one bottom plate. | yes | match (unit devices, interdigitation, common centroid, dispersion, compactness) on the plates; `cdac_grid_test` checks the CDAC's grid of names as its rows declare it; LVS and post check units and DNL/gain. No spatial-gradient model of capacitors. | [CDAC script][cdac-script]; [CDAC grid test][cdac-geom]; [passives] |
| Dummy units around an array | Unused units at the edge, so that the outer units are etched and coupled as the inner ones are | Declare real schematic capacitors and draw them as dummy units, including required markers; no layout-only capacitor-dummy/perimeter helper. | partly: library, model | match (dummies): an identical plate beside each side of every plate of a group; LVS and post see actual capacitors/coupling. No etch model; the CDAC does not adopt them. | [Passives]; [CDAC README][cdac-readme] |
| Shielded plate wiring | Each plate's wiring kept from coupling to other nets, above all to the top plates' high-impedance node | Wires/rails can shield plate routes; the CDAC draws grounded tracks at its channel edges. Diagrams can also draw such wires, although `shield` only checks columns. | yes | post (CDAC DNL). No generic plate/track shielding statement; column-shield support should not be read as one. | [CDAC script][cdac-script]; [techniques][picture-techniques] |
| The same wiring to every unit | Every unit reached alike, so that the wiring's capacitance scales with the unit count | The CDAC explicitly gives each bottom plate a wire to its net’s track, and each row’s top plates a wire. Generic routing primitives can state the same construction. | yes | match's same wiring holds each matched unit's wiring's resistance to the net's pin, from moderate up, which the CDAC's top plates, fed from one side, fall short of; post checks electrical consequences; no generic check of the wiring's capacitance per unit. | [CDAC script][cdac-script]; [authoring] |
| Bottom plate on the driven node | The bottom plate, with the larger capacitance to the substrate, on the low-impedance node, the top plate on the sensitive one | Schematic terminals `a` (top) and `b` (bottom) are preserved by native capacitor rows and rows of capacitor units. | yes | LVS/post; extraction retains the different plate parasitics. | [Passives]; [capacitor terminal tests][capacitor-tests] |
| Fill kept out from under the plates | No fill under or over the plates, where it would change their capacitance | Capacitor drawing covers every bottom plate, a unit's too, with GF180MCU’s fill exclusion, and a stated area (`exclude_fill`) can cover an array. On SKY130, which asks for none, the block's own fill keeps its style's space, about 3 µm, from the plates' metals and the metals beside them. | partly: library, check | `finish` checks that NDMY covers every bottom plate; GF180MCU DRC checks the dummies' spaces from FuseTop and NDMY; the extraction includes the block's own fill. | [Passives]; [drawing program][layout-code] |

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
| Isolation | 5 | 2 | 2 | 1 |
| The cell as a whole | 8 | 4 | 4 | 0 |
| Resistors | 5 | 2 | 3 | 0 |
| MIM capacitors | 6 | 4 | 2 | 0 |
| Other devices | 4 | 0 | 2 | 2 |
| All | 63 | 29 | 29 | 5 |

## What changed, and what remains missing

The main gains are access to transistor terminals, explicit routing
topology/layers, local crossings and balancing stubs, checked spacing on tracks
as well as columns, wider wires and via arrays, edge pins/rails/ straps, passive
rows, and frames beside frames with derived gaps. Quads can face each other; a
port need not have a full-height column; groups need not span the whole cell;
separate PMOS wells can stand side by side. These remove the old table’s broad
picture/plan restrictions. They do not add isolated NMOS, per-finger orientation
choices, or the missing PDK device classes.

### Composition gaps

- **Symmetry across frames is missing; symmetry within them is built.**
  `mirror_x`, `mirror_y` and `half_turn` go in their frame's `symmetry` in a
  diagram of frames, keeping each frame’s own axis and row-gap correspondences.
  The Miller OTA uses this, and [frame symmetry tests][frame-symmetry-tests]
  exercise two mirrored pairs side by side. A declaration that spans frames is
  refused.
- **Matched centroids across movable gaps need a supported proof.** In one
  frame, `mirror_y`/`half_turn` can keep derived row gaps paired. Across frames,
  `draw` rejects groups with unequal member shares on the two sides of a gap
  that can move them apart. Even a numerically stated frame gap can be reset by
  clearance rules when row heights change. There is no cross-frame
  correspondence mechanism to compensate for that movement yet.
  [Frame tests][frames-tests] cover these refusals.
- **Frames are a flat horizontal composition**, aligned at tops, bottoms or
  named rows’ rails. Nested/general 2D placement, shared wells and matched array
  construction are not supplied by this API; a frame's rows may stand in guard
  rings. The old `Beside` allowed nested compositions; that interface has been
  removed and has no general native-frame replacement.
- **Side-edge pin coordinates need care with top-aligned frames.** `pins_at`
  measures y from the first frame’s bottom row, which moves when its gaps widen
  while the room calculation holds the top row. No current block combines these
  features; tying the rows to such a pin waits for a block that states one
  ([routing decisions][room-decision], "A lowering that can't hold on native
  rows says what room ..."), so this is no general fixed-pin composition
  contract.
- **Child cells are rows of cells.** A stick diagram's rows of cells place and
  route children. See [the instance-picture proposal][instance-pictures].

### Block choices and parameter coverage that narrowed

The framework can express more constructions while a block's diagram accepts
fewer variants than its former automatic generator. These losses matter for
sweeps, even though the blocks’ declared targets still work:

- **Automatic routing and editable plans:** arbitrary row declarations no longer
  get a default route. The old orientation search, column/track priorities,
  crossing/port plan edits and nested `Beside` constructions have been removed.
  Stick diagrams and procedural layouts can author replacements, but there is no
  quick automatic router yet. The broad transistor/dummy placement corpora now
  test unrouted DRC and geometry, with routed LVS covered by Stick's fixtures
  and blocks; they no longer establish routed coverage for arbitrary rows.
  [Framework feedback][feedback] records the lost default and the narrower
  verification coverage.
- **Comparator technique parameters:** the StrongARM and double tail no longer
  expose `input_pair`/`quad_crossings` or the StrongARM’s old pin-reach choices.
  Their diagrams choose the plain pair and pin reach. The StrongARM keeps a
  separate four-track-crossing layout, but a sweep of its default cannot select
  a quad by changing a field.
  [Current StrongARM parameters][strongarm-parameters] and
  [double-tail parameters][double-tail-parameters] show the interface.
- **Counts named by a diagram:** the mirror bank's stick diagram requires four
  reference fingers, one per place, the current DAC's four reference fingers and
  two of each LSB switch, and the preamplifier's eight fingers of each input
  transistor, and the folded cascode's and the resistor-load preamplifier's the
  parameter file's counts of every device, the latter's tail ratio among them
  (`require`). These are restrictions of the blocks' diagrams, not a
  native-placement limit. [Mirror bank][mirror-bank],
  [current DAC][current-dac], [preamplifier][preamp],
  [folded cascode][folded-cascode] and [resistor preamp][resistor-preamp]
  contain the guards. Stick collects one half of a row
  (`contacts(left(row), net)`) and moves, merges and splits a frame's tracks
  ([stick_format.md, Editing tracks](stick_format.md#editing-tracks)), where the
  pictures lacked a collector of one side of a bundle
  ([routing pictures, gap 20][picture-gaps]) and structural editing.
- **Divider lengths:** the stick diagram draws only the two declared chains, 2 +
  1 and 2 + 2. A chain of any length is drawn by a block of its own,
  `voltage_divider_procedural`, whose [procedural layout][divider-procedural]
  draws any; a sweep of it can visit other chains.
  [The divider’s guard][divider] names it.
- **Structural/generative edits:** Stick's formatter and its track edits
  (`move`, `merge`, `split`) exist. A tool to repeat fragments or change
  topology for a new count does not. Sweeping dimensions within a diagram’s
  accepted pattern works; changing the pattern often needs another diagram. See
  [pictures’ remaining work][picture-next].

### Constructions available in procedural layouts but missing from pictures, at the review

A procedural layout's terminal access and routing words provided a broader
escape hatch than the picture notation. A picture port exported a wire, whereas
a procedural layout's `export` can export a native terminal directly. A picture
also couldn't join a passive terminal straight to its row’s rail on M1: the rail
took a via landing, requiring another layer. The divider’s authored example
draws that direct M1 connection; its picture added routes and vias. Two M1 runs
leaving one passive terminal on the same line were also ordered apart, which
held the resistor-load preamplifier’s picture to two strips a load or more.
These were concrete notation gaps, with costs in area and parasitics, rather
than missing underlying wire primitives. [Framework feedback][feedback] records
the last two.

**Whole-column pin export is now supported:** a column's `pin = True` exports
the complete straight column through its vias, including one that reaches only
one edge. The Miller OTA’s input pins and the inverter-stage chain use it; the
former short-pin limitation has been fixed. A parent's horizontal M4 wire across
such pins needs an unobstructed lane below the edge that the pins reach, which a
block’s own metal there can take: the Miller OTA’s SKY130 compensation left none
across the cell, so that a parent had to route locally, until its tap row stood
the cell 0.57 µm taller (commit 3b891e2f4). A small step between joined runs can
also be forced to a full spacing, which named-rail alignment avoids in the
Miller OTA but does not fix generally. [Whole columns][whole-columns] and
[framework feedback][feedback] document the support and remaining gaps.

The order completion reads no extent of the client's: it offers every relation
that keeps two objects apart, so a lack between shapes that the client draws no
place for, as an access's escape, is completed where any relation fits, and a
draw fails unproven only where the constraints rule out every relation. Blocks
that met the older limit, when the completion took only the relations that the
picture drew, keep their workarounds, which nothing has tried without. See the
same feedback’s “Two shapes of one net at one x that `draw` can’t order”.

## The four things

The geometric MOS matching checks and the schematic matching contract exist; the
old statement that blocks do not declare groups is obsolete. Passive groups
still lack generic geometric checks. Linear MOS gradients provide a reward for
common centroids where the spec measures them, but dummy etch, WPE, distributed
gate resistance, thermal effects, substrate coupling, passive gradients and the
extracted wires' variation in Monte Carlo still lack effective models.
GF180MCU’s 1 kOhm a square poly resistor’s mismatch is Ledare’s estimate, as GF
publishes none; its unsalicided p+ poly resistor’s is GF’s own.
[Unmodelled matching effects][model-gaps],
[deferred verification work][verification-deferred] and
[framework feedback][feedback] record these gaps.

Stick diagrams now have a statement, drawing, independent drawn-cell check and
an electrical or schematic reward for edge pins, clear rows, spacing, column
shields, widths and metal kept off a matched group's gates, whose reward is the
group's intent alone. Availability of all four must still be judged for the use:
widths do not prove EM lifetime, `clear` does not prove equal metal over every
member, and a shield that reduces coupling can worsen a matching property. A
spec must measure the desired benefit and keep the other requirements. The
[power switch][power-switch] and [current DAC][current-dac] expose widths as
parameters; many other choices are fixed in the diagrams.

## What the direction still needs

The direction still needs named pattern constructors (centroid, quad,
interdigitation and dummy coverage), structurally editable diagram alternatives
for sweeps, broader passive/matching and current checks, and models that reward
the missing physical effects. The existing sweep records dimensions, geometric
matching, extracted checks and spec margins; an automatic cheap-to-expensive
search/scorecard and a new automatic router on the authored-routing API are not
implemented.

[abutment]: layout.md#cells-that-abut-their-neighbours
[authoring]: procedural_layouts.md
[capacitor-tests]: ../ledare/layout/stick/cases/passives_test.py
[cdac-geom]: ../blocks/cdac/cdac_grid_test.py
[cdac-readme]: ../blocks/cdac/README.md
[cdac-script]: ../blocks/cdac/cdac.stk.star
[circuit-format]: ../ledare/circuit/circuit.proto
[composition-contract]: decisions/layout_library.md#composition
[composition-proposal]: proposals/done/composition.md
[crossing-cases]: ../ledare/layout/stick/cases/crossings.py
[current-dac]: ../blocks/current_dac/current_dac.stk
[current-mirror]: ../blocks/current_mirror/current_mirror.stk
[current-mirror-readme]: ../blocks/current_mirror/README.md
[dac-comparator]: ../blocks/dac_comparator/dac_comparator.stk
[dc-states]: decisions/specs.md#hooks-dc-states-and-activities
[direction]: concepts.md#where-layout-is-going-techniques-stated-not-drawn
[divider]: ../blocks/voltage_divider/voltage_divider.stk
[divider-procedural]: ../blocks/voltage_divider/voltage_divider.stk.star
[double-tail]: ../blocks/double_tail/double_tail.stk
[double-tail-parameters]: ../blocks/double_tail/double_tail.proto
[drc-decisions]: decisions/verification.md#drc-and-lvs
[dummies]: layout.md#dummies
[dummy-switches]: intents.md#dummy-switches
[em]: proposals/done/electromigration.md
[ends]: stick_format.md#free-ends
[ends-tests]: ../ledare/layout/stick/expansion/fixtures/ends.stk
[estimates]: proposals/done/estimates.md#the-inventory
[estimates-decisions]: decisions/pdks_and_tools.md#estimates
[feedback]: proposals/framework_feedback.md
[fingers]: ../ledare/layout/fingers.py
[folded-cascode]: ../blocks/folded_cascode/folded_cascode.stk
[forward-biased]: intents.md#forward-biased-junctions
[four-tracks]: ../blocks/strongarm/strongarm.stk
[frame-cases]: ../ledare/layout/stick/cases/frames.py
[frame-symmetry-tests]: ../ledare/layout/stick/cases/frames_mirrored.stk
[frames-checks]: ../ledare/layout/stick/cases/frames_check_test.py
[frames-tests]: ../ledare/layout/stick/cases/frames_test.py
[gradients]: decisions/specs.md#gradients
[guard-rings]: layout.md#guard-rings
[hierarchy]: layout.md#blocks-of-blocks
[instance-pictures]: proposals/done/composition.md#blocks-of-blocks
[intents]: intents.md
[layout-code]: ../ledare/layout/draw/draw.rs
[low-offset]: ../blocks/ota/ota_low_offset.stk
[match]: ../ledare/signoff/matching/report.rs
[miller-ota]: ../blocks/miller_ota/miller_ota.stk
[mirror]: ../ledare/signoff/symmetry/mirror.py
[mirror-bank]: ../blocks/mirror_bank/mirror_bank.stk
[model-gaps]: proposals/done/matching.md#not-yet-at-all
[mos]: ../ledare/layout/devices/mos.py
[native]: layout.md#rows
[native-code]: ../ledare/layout/rows/native.py
[native-frames]: layout.md#frames-side-by-side
[ota]: ../blocks/ota/ota.stk
[passives]: ../ledare/layout/devices/passives.py
[pdk-format]: ../ledare/pdk/pdk.proto
[pdk-rules]: proposals/done/pdk_rules.md#the-inventory
[picture-gaps]: proposals/done/routing_pictures.md#what-the-rows-engine-draws-that-a-picture-cant
[picture-next]: proposals/done/routing_pictures.md#next
[picture-passives]: stick_format.md#passive-rows
[picture-pins]: stick_format.md#edges-and-pins
[picture-symmetry]: stick_format.md#symmetry
[picture-techniques]: stick_format.md#other-statements
[picture-wires]: stick_format.md#wires-and-joins
[pictures]: stick_format.md
[pin-positions]: layout.md#stated-pin-positions
[planning]: ../ledare/layout/rows/planning.rs
[power-switch]: ../blocks/power_switch/power_switch.stk
[preamp]: ../blocks/preamp/preamp.stk
[primitives]: ../ledare/layout/devices/primitives.py
[rail-landings]: stick_format.md#rails
[resistor-cases]: ../ledare/layout/stick/cases/resistors.py
[resistor-preamp]: ../blocks/resistor_preamp/resistor_preamp.stk
[resistor-preamp-readme]: ../blocks/resistor_preamp/README.md
[ring-tests]: ../ledare/layout/stick/cases/rings_check_test.py
[room-decision]: decisions/routing.md#the-lowering
[room-tests]: ../ledare/layout/stick/cases/room_test.py
[routes]: lowering.md
[sensitive]: intents.md#sensitive-nets-and-aggressors
[spec-code]: bench_format.md#a-spec
[strongarm]: ../blocks/strongarm/strongarm.stk
[strongarm-parameters]: ../blocks/strongarm/strongarm.proto
[taps]: ../ledare/layout/rows/taps.rs
[technique-tests]: ../ledare/layout/techniques_test.py
[verification-deferred]: decisions/verification.md#deferred
[whole-columns]: stick_format.md#edges-and-pins
[width-tests]: ../ledare/layout/stick/cases/widths_test.py
[widths]: lowering.md#wire-widths
