# Ledare design decisions: authored routing

Authored routing on placed terminals, and native row placement
(`Layout.place_rows`). See [routing.md](../routing.md) for its use and
[proposals/routing.md](../proposals/routing.md) for which blocks use it and
what remains.

The decisions that every change must respect are in
[../decisions.md](../decisions.md); this file has the rest for its area,
and the full entries that some of those summarise. Entries refer to each
other by title; a title that isn't in this file is in another file of
this directory or in ../decisions.md. A new entry records a choice that
later changes must respect, with the reason and the rejected
alternatives; see "Recording decisions" in AGENTS.md.

## Authored routing

**Extract the routing-construction core on placed terminals first.**
`layout/routing` owns typed authoring, retained groups and paths, graph values,
spatial orders, transforms, metric constraints and geometry lowering. Explicit
metal layers, topology and obstacle-side choices stay above lowering; bounded
metric solving assigns coordinates, and clearance proofs use the original
constraints rather than an optimizer's selected solution. Names remain inspectable
while layout Python uses typed object references. Thin imports preserve the active
research entry points, but the production dependency graph excludes experiments,
blocks, baseline-generation workflows and private row reconstruction. *Rejected:*
promoting the whole research package; requiring source round-trip or automatic
routing before integration; using an already routed rows result as a public
placement API. Native placement through rows and block-default changes are later
steps, with separate qualification.

**Preserve physical meaning while extracting the core.** Pre-extraction resistor
specimens pin bends, branches, doglegs and explicit layer transitions on both PDKs
using the existing golden format and update workflow. Transferred tests exercise
native access bounds, straight-run normalization, partial correspondence, ambiguous
orders, contradictory constraints and typed reference ownership. DRC/LVS check the
finished specimens. The constructor exporter uses supported module paths, without
promising to recover arbitrary original Python. *Rejected:* making geometric
reflection an electrical-matching claim; changing solver objectives during a
package extraction; treating unchanged bounding boxes as equivalent geometry.

**Expose native rows before authored routing, with explicit spacing.**
`Layout.place_rows` consumes the existing named `row` and `tap` objects, top to
bottom, with stated transistor orientations. It shares device building, native
row validation, implant/well construction and the spacing calculation with
`Layout.rows`, but never completes a routing plan. Public results resolve the
original declaration objects and expose real terminal windows, supporting metal,
active regions, envelopes and named bindings. Layout owns finger/dummy
registration and preserves schematic pair checks, tap reach, dummy placement and
normal finish checks. The automatic routing geometry goldens are unchanged.
*Rejected:* drawing automatic routes merely to recover placement; allowing groups,
stacks or completed plans while ignoring their routing directives; duplicating
MOS/tap geometry in the routing package; registering devices from block code via
private Layout fields.

**Minimum native-envelope gaps are placement choices, not inferred capacity.**
A gap list specifies nonnegative integer nm between adjacent rows, top to bottom;
omission means zero additional space, with PDK clearances still enforced. Tap
rails span native diffusion, and routing cannot move the rows. Insufficient
space requires a placement or routing edit. This is an initial flat-stack
contract, not a claim that every useful placement is expressible yet.
*Rejected:* using automatic routing track counts to silently reserve space;
choosing orientations by topology search; adding a joint placement/routing solver
before a concrete need. The complete current-mirror specimen validates the public
boundary with M2/M3 collectors and dummies on both PDKs; adopting it as a block
default remains separate from this placement integration.

**Adopt authored routing one complete block at a time.** The interleaved current
mirror owns its native-row/M1/M2 construction and uses it by default. The core's
mirror regression fixtures call that construction through a test-only adapter,
so there is one implementation and no production dependency from routing to
blocks. The previous automatic generator remains callable for paired sweeps.
Parameters, electrical limits and the two existing dummy/diffusion matching
exceptions are unchanged; SKY130's obsolete same-metal exception is removed.
Geometry goldens, physical parameter tests and paired full-spec sweeps establish
the documented discrete qualification points. Larger or odd-finger cases remain
useful boundary probes, not implicitly qualified variants. *Rejected:* adopting
all experimental blocks together; weakening limits to pass a new default;
claiming that DRC/LVS alone qualifies every accepted parameter combination.

**Keep terminal-specific topology in the block construction.** Odd finger groups
can expose multiple native gate bars. The mirror's picture joins every bar and
reference drain with M1 through its diode connection (`sd+g`), which the
expansion does for any row, merging coincident x positions and connecting the
resulting points in physical order. It explicitly reserves a 2 um collector channel rather than
searching placements during lowering. This favors an inspectable first adoption
over minimum area; the SKY130 area overhead and parasitic tradeoffs are recorded
in the block's qualification. The optional regression-fixture dummies require
native ties to VSS; isolated dummy gates raise a named error. *Rejected:* relying
on the nominal row's single gate/drain contact; silently leaving dummy gates
open; adding new routing or topology-inference machinery for this block.

**Keep intent assistance optional and bound to the authoring context.**
`MatchedNets` validates full flat circuit symmetry and directly scoped parasitic
requirements, including additive capacitance exclusions. Both public construction
forms validate; device matching alone cannot manufacture a net pair. The query
retains its schematic identity and snapshot, and terminal selection resolves the
actual row declaration through `Layout.native_rows`. One atomic native bundle
prevents a missing, ambiguous or colliding second terminal from leaving partial
state. Layers, escape sides, topology, orders and physical frames remain explicit.
*Rejected:* querying intents implicitly during lowering; selecting the first of
several contacts; accepting another schematic merely because net strings match;
silently extending partial correspondence or descending through hierarchy.

**Inspect exact geometric unions with explicit scope and candidate provenance.**
The optional `routing:inspection` library accepts named lowering results and a
native-geometry snapshot, with an explicit reflection/half-turn frame, layer list
and radius. It compares rectangle unions and clipped surroundings without
changing geometry. Unmapped neighbors are reported, and unsupported hierarchy or
partial intent selection raises an error. The report uses a package-owned proto;
normalized runs retain every contributing segment name as candidate provenance,
not exact per-segment attribution. Native row shapes use geometric owner names.
*Rejected:* summing overlapping rectangles; choosing a physical frame from circuit
symmetry; presenting equal geometry as matching/signoff; calling the viewing
radius a coupling cutoff; requiring a persistent routing schema or Python source
round-trip to provide useful inspection.

**Separate assistance integration from further block adoption.** A complete
native-row specimen checks explicit versus assisted construction equivalence,
inspection and DRC/LVS on both PDKs. Existing block defaults and geometry goldens
stay unchanged. The bank and comparator need independent parameter, matching and
electrical qualification before changing defaults; the archived comparator's
selected measurements are not full qualification. *Rejected:* promoting the
archived private row reconstruction with these optional helpers, or bundling
unqualified whole-block migrations into a diagnostic facility.

**Budget metric CPU work separately from scheduling delay.** A metric lowering
keeps a 60 CPU-second work limit and a 300 wall-second outer limit, with each MILP
call bounded by the smaller remaining budget. Parallel Bazel simulation exposed
false failures from the former 30-second wall-only limit in otherwise identical
nominal geometry. A subsequent parallel repository run also exhausted a 30 CPU-second
work limit on nominal GF180, so the retained work budget is 60 CPU seconds.
Objectives, integer validation and original-constraint clearance
proofs are unchanged. The complete double-tail parameter golden can select a
larger Bazel test size through `layout_golden_size`; the bank retains medium and
other blocks retain the small default. *Rejected:* removing finite limits, changing geometric acceptance
or compaction to avoid a timeout, or treating scheduling failures as stable
unsupported parameter cases in goldens.

**Export a native terminal as a port without a wire.** `Design.export` accepts a
`Terminal` as well as a `Wire`; the port's pin is then the terminal's placed
window, which already carries the net. Lowering accepts such a terminal without
an incident segment or via, constraining its point to its window; an unexported
terminal without one is still an error. The divider's input has nothing to
connect inside the cell. *Rejected:* a stub wire whose only purpose is to carry
the pin; pinning the terminal with `Layout.pin` outside the routing design, which
would leave the retained `Routing` without the complete port interface.

**Block code imports the pictures package as it imports the routing package.**
`ic.ledare.layout.routing.pictures` is a front end to the routing IR, made for
layout code, so the purity boundary admits it beside `ic.ledare.layout.routing`.
*Rejected:* re-exporting the pictures from `ic.ledare.layout.routing`, which would
make the IR package depend on its own front end.

**A block's pictures are module-level constants that its `*_picture.py`
parses.** The formatter in `bazel run //:format` and the edit tool find them
that way, with the layer defaults of the `parse` call (string literals). An
edit refuses to change what a picture says rather than change it silently.
*Rejected:* wrapping each picture in a marker call, which adds ceremony to
block code; formatting every string constant, which would rewrite pictures
that tests write in ASCII on purpose.

**A picture's kept form writes each label's arrow against its word, and
keeps what the picture says.** The formatter and the edit tools model every
reading that the expansion makes across lines, and share
`picture.collectors` and `picture.attachments` with it rather than copy
them. `parse` refuses a label written apart that it can't attach without
changing what the picture says. Two reviews found the formatter's own model
drifting from the expansion's. *Rejected:* keeping the spaced form beside
the attached one (two spellings, and a label a column wider); always moving
the word (it can leave what touches the label, its stubs and what its
collector faces); refusing spaced input (ASCII `v` must be written apart).

**Each picture block's test checks every edit that the edit tools accept,
with the block's symmetry, and pins what the tools don't check.** The tools
check an edit against the one picture they edit, not against the pictures it
is composed with or the symmetry declarations, which only the block's Python
states. `assert_edits_keep_routing` (`pictures/testing.py`) makes every edit
of one line or column, composes and expands the result as the block does,
declarations included, and compares through the names that the edit moved:
the routing graph, the orders that the picture states between drawn objects,
from which `draw` completes orders, and what the symmetry check finds. An
edit that changes the graph or those orders fails the test. One that changes
the correspondences or the asymmetric report, or that the declarations
refuse, is pinned by name, as is one that adds an order which only a wire
standing at its ends implies, and so is each verdict's count. *Rejected:*
checking edits against the declarations in the tools, which would have to run
the block's layout code; expanding without the declarations (a line inserted
in the bank's crossing moves its axis, drops correspondences without a new
entry in the asymmetric report, and changes what the bank draws); lowering
every edit in the test, which takes minutes per block.

**A picture's layout completes its orders from the lowering's proof.** `draw()`
lowers a picture's expansion. Where the separation proof names two drawn objects
that no generated order relates, it adds the order the picture states between
them (by line, else left to right), lowers again, and returns the orders it added,
which the block's test pins. Columns aren't to scale, so the picture can't tell
which diagonal neighbours end up close; the proof can. *Rejected:* ordering every
pair drawn diagonally apart: most never come close, and one such order conflicted
with the bank's symmetry and made it infeasible. Making the author draw these
orders: a picture has no way to show them.

**`draw` checks a picture's left-to-right claims against the native contacts
before lowering.** One picture serves every PDK, but its contacts are placed
from each PDK's sizes, so the order of different nets' contacts can differ (the
double tail's latch_n row), and a lowering that such an order makes infeasible
names orders and vias, not the cause. An access, a collector's vias and a spine
have their contacts' x or lie between two, a vertical run's ends share one, and
rows are placed. So the expansion's orders and horizontal runs, followed through
objects whose x is free, compare with the contacts, as do its columns; an order
whose side they contradict, or a column whose ends they put at different x,
raises a `PictureError` naming the elements, the contacts, their x and the PDK.
The orders that `draw` adds from the lowering's proof are checked as it adds
them. *Rejected:* comparing every pair of elements drawn apart (it would refuse
pictures that lower, where contacts that nothing relates fall in another order
on another PDK); checking spacing (the lowering's, with the rules it has);
leaving columns to the lowering (its error named escapes and pin windows; the
OTA's golden variants with a doubled length now record the column instead).

**The explain binary compares a picture's meaning on every PDK by default.** It
expands the picture with each PDK's parameters and reports where the notes
differ apart from positions, marking differences only in what the relations
that hold whatever the sizes absorb (a bundle's count, a first or last
contact), each PDK's contradicted claims, and where the picture doesn't expand.
A difference shows on the PDK one isn't looking at. *Rejected:* a flag for the
comparison (it costs one expansion per PDK, and the flag would be forgotten);
marking every difference of numbers alone (which contact faces a stub's via is
a real difference).
