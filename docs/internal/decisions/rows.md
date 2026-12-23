<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: the rows' placement

The rows' placement (`//ledare/layout/rows:placement`), which `place_rows` and
the drawing program draw with: rows declared with `row` and `tap`, fingers and
shared diffusion, mirrored rows and the schematic's pairs, taps and wells, rows
of capacitor units, and dummies. Native rows' gaps, the other passive rows, rows
of cells and frames, and the routing on rows, are in [routing.md](routing.md).
The automatic rows engine, which routed rows from a plan of its decisions, was
deleted in commit 6e86266a7; git keeps its decisions. Mentions of layout.md mean
the usage guide, [../layout.md](../../layout.md).

For a placement change, scan [Rows](#rows) for applicable entries. For a test
change, also check [Tests](#tests).
[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Rows

**Transistors are drawn in rows, which a layout declares.** Rows of schematic
devices and taps are declared from the top down, with `|` for a symmetric row's
axis and each row's turning (`sd`) stated. Ledare splits fingers among a
device's places and turns each group to share diffusion with its neighbours;
sizes come from the schematic, and the routing on the rows is a diagram's or a
script's. The turning is required: only the rows engine's routing chose it, and
a default would decide what the block's author didn't. *Rejected:* automatic
device placement (hides the author's arrangement); placing each device in code
(fragile when sizes change); a default turning (above).

**A block writes its rows in its stick diagram or its procedural layout, a call
a row, of which only the row string has a syntax of its own.** A diagram writes
`pair := row("M5 M6 | M6 M5", sd = "down")`, a row of transistors, device names
left to right and `|` the axis, and `rail(net("vdd"))` a row of taps, in
Python's expression syntax, read by Ruff's parser and typed and checked by
Stick's front end, which is the type checker that knows it (routing.md, "A stick
diagram is written in Python's expression syntax with none of Python's meaning,
..."). A procedural layout writes them with Stick's words, a call each, its name
first, `row("pair", "M5 M6 | M6 M5", sd = "down")`, which `place_rows([...])`
takes from the top down, made and checked by the rows' crate as a diagram's are
(routing.md, "Where a script and a stick diagram say the same thing they share
words and write the same IR; ..."). Names and options are keyword arguments,
which every engineer and agent reads without docs. No block writes its rows in
Python, as no block's layout is Python (blocks.md, "A block's layout is its
stick diagram or its procedural layout, one of them: ..."); Ledare's tests write
rows in Python (rows/declarations.py) with the same row string,
`row("M5 M6 | M6 M5", name="pair", sd="down")` and `tap("vdd", name="top")`,
which `place_rows` and `frame` take from the top down, and a technique of theirs
is a Python function that returns rows, which a test puts among its own with
`*`. *Rejected:* a text notation, a line per row (the rows engine's first input,
which `rows/testing.py` still reads for the tests' corpora: a language to learn,
with a parser to keep and no editor or type checker that knows it);
S-expressions (still a language and a parser); a builder object (`b.tap("vdd")`:
state, so a helper can't return rows to put among others); a row's options in
its string (the text notation's keywords again).

**A row's axis mirrors the schematic's pairs.** The pairs and the `|` of a
mirrored row say the same thing twice, so `place_rows` and `place_frames` check
that they agree, before drawing: rows with an axis mirror each symmetric or
mirrored pair that they draw, and put no paired device on the axis or mirror it
to another. Every pair of different transistors, or of resistors, that they
mirror must be declared: as symmetric pairs if they are a symmetry of the
circuit (below), and otherwise as mirrored pairs, as for an OTA's current mirror
load, which the layout mirrors to match it, but whose diode is on one side;
either way, their parasitics are then checked, as far as the circuit allows.
Without the check, a symmetric circuit drawn with an axis but without pairs in
its schematic passed its symmetry test without comparing anything, and so did
the OTA, whose pairs it couldn't declare. Rows of transistors without an axis
aren't checked where no row has an axis of its own (a row of transistors, of
resistors, of capacitor units or of cells with a `|`, or a subcell with an
axis): a common centroid row (`M1 M2 M2 M1`) is symmetric another way, and a
pair that a symmetry statement pictures (below) doesn't switch the check on, as
a block mirrored about a horizontal axis draws each half's transistors in rows
without an axis. But nothing then makes their wiring mirror images: the
preamplifier's input pair, drawn by the rows engine as a common-centroid quad
without an axis (`M1 M2 M2 M1` over `M2 M1 M1 M2`), had 18 parasitics that
differed from their mirror images' on GF180MCU, resistances by up to 22 % and
capacitances by up to a factor of 2.9; drawn as a cross-coupled quad with an
axis (`M1 M2 | M1 M2` over `M2 M1 | M2 M1`), it is common-centroid and mirror
symmetric, and passed the symmetry test. A device that the schematic pairs, in a
passive row without an axis, is refused whatever the other rows: a passive row
names each device once, so one without an axis mirrors no pair, and whether a
device is refused doesn't depend on rows that don't draw it. A capacitor is no
longer the only passive row that pairs top to bottom: two rows of a capacitor,
of capacitor units, or of resistors without a `|` that a top-to-bottom symmetry
statement of their frame makes each other's images, Stick's `mirror_y`, or its
`half_turn` about the frame's axis, picture their devices as pairs, the one
row's the other's images, which the declarations carry (`DeclaredFrame.images`,
by the rows' places in the frame, which `stick_declarations` writes from the
front end's judgement of the statement's lines, routing.md, "Everything in a
stick diagram is written out, ..."), and which the placement holds to be mirror
images as drawn (routing.md, "A row of a capacitor is drawn as
`passives.capacitor` draws one, ..."). A row of a capacitor that a statement
pairs with itself, the middle band of an odd number, shows its capacitor as its
own image, refused where the schematic pairs it, as a device on a row's axis is;
a row of resistors has its substrate tap on one side (`tap = "down"` or `"up"`),
so it cannot be its own top-to-bottom image and is refused when paired with
itself or with a row of the same `tap` side. Two rows of capacitor units so
paired picture the capacitor at each place as the image of the one at the same
place of the image row, or at the mirrored place under a `half_turn`, each row
centred on the axis by its places, as a procedural layout states by `images` on
`frame` or single-frame `place_rows` (routing.md, "A procedural layout states
that two passive rows are each other's images ..."); two rows of resistors so
paired (neither with a `|`) picture their resistors at matching places (`i` with
`i` under `mirror_y`, `i` with `n - 1 - i` under `half_turn`), checked against
the schematic's pairs as a mirrored row of resistors is, without switching on
the transistor rows' vertical axis check, and their ends and body nets are held
to the circuit's symmetry (routing.md, "A mirrored row of resistors, or two rows
of resistors paired top to bottom, turns each pair by its nets."); and a row of
capacitor units with an axis (`|`) pictures its pairs across its axis as a
mirrored row of resistors does, switching on the transistor rows' check as a row
with an axis of its own while a statement's pair alone does not. Both feed one
rule: every unit of a capacitor has units of one capacitor as its images, in
every row that draws it (and under every row-image statement that names its
row), or the rows are refused, naming the two, and a capacitor whose units'
images are its own is its own image. The pairs so pictured are held to the
schematic's as a mirrored row's are: a pictured pair that the schematic doesn't
declare is to be declared, and a passive pictured as another's image than the
schematic's is refused. And capacitors' plates are held to the circuit's
symmetry: a capacitor's `a` is its top plate and its `b` its bottom plate as
drawn, which no drawing swaps, where the circuit's symmetry takes a capacitor's
ends either way round, so the mirror image of one's `a`'s net is the other's
`a`'s net, and of `b`'s its `b`'s (as a mirrored row of resistors' ends are
held, "A mirrored row of resistors, or two rows of resistors paired top to
bottom, turns each pair by its nets.", routing.md), and a pair that the symmetry
takes the other way round is refused, with no turn to suggest; a capacitor that
is its own image stands between nets that are each their own mirror image, as
one between two nets that the schematic's pairs exchange would have its plates
swapped. What holds them is evidence of which plate of one is which of the
other, plate by plate, from both capacitors' sides, so that a net known on one
plate of one and on the other plate of the other is refused whichever holds the
evidence: of a pair declared symmetric, and of a capacitor that is its own
image, the symmetric pairs' map (`symmetry::mirror`), in which every net has an
image, so that a net without one is a mismatch; of a pair declared mirrored and
no more, a plate's net's image is the map's with the mirrored pairs too
(`symmetry::partial`) where it has one, else the net itself where both
capacitors stand on it, as a net that the two share is on the same plate of both
whatever the circuit's other intents leave that map without, else unknown; and
of a capacitor that is its own image where there are mirrored pairs, that
evidence too. A plate whose net's image is known must be on the image
capacitor's same plate's net; a pair of which nothing is known passes, as
nothing says which way round it is and `mirrored` asks no more. A supply's or a
ground's port isn't taken as its own image where one capacitor alone stands on
it: a block may have two supplies or two grounds, two domains, that a mirrored
relationship makes each other's images, which the map says where its pairs map
them. The check's advice to declare a pair that the rows picture and the
schematic doesn't is the undeclared symmetry's search's, which checks a symmetry
of the circuit alone: of capacitors that a row's axis or its frame's images
picture, it says that it checks neither their plates under the declarations nor
that those validate, which the rows' check and the schematic's validation do
once they are declared. A paired capacitor or resistor in a row without an axis
that nothing pictures is refused with what to write: a `mirror_y`, or a
`half_turn` without `about`, of its frame whose band order pairs its row with
the row that draws its pair (or `|` for resistors in one row). A single-frame
subcell may picture a top-to-bottom pair — of transistors (pre-checked in Stick
for opposite `sd`, matching `dummies`/`butted`, matching pattern slots, and
paired terminal sets, leaving diffusion sharing and contact equivalence to
authoritative verification on placed `mos::Row` geometry via
`DeclaredFrame.images` in `rows/native/images.rs::check_transistor_images` for
subcells alone, never altering flat layouts — so syntactically different but
geometrically equivalent rows like `L1 . M1 . R1` over `L2 M2 R2` pass while
geometrically differing rows like `L1 . M1 . R1` over `L2 / M2 / R2` are refused
on placed geometry) or passive rows (capacitors, capacitor units, or resistors)
under a checked whole-frame `mirror_y` in Stick, or of placement-checked
`mirror_y` passive rows (never `half_turn`) under `top_to_bottom(...)` called
before single-frame `place_rows(..., images = ...)` in a script — carrying
`Part.top_to_bottom` (strictly the subcell's own fill/axis declaration, never
inherited from callees and conferring no pair credit by itself),
`Part.top_to_bottom_devices` (strictly verified whole-owned horizontal
`mirror_y` paired devices, composed device-by-device across lone 0°/180°
callees), and `Part.left_to_right_devices` (owned pairs where every own
occurrence mirrors across vertical `|` and every callee drawing either member
stands alone, turned 0°/180°, with `axis` and both members in its own
`left_to_right_devices`), keeping vertical `Part.axis` and horizontal evidence
separate (a subcell of frames side by side has none of them, in both Stick's
`parts.rs` and a script's `plan.rs`; proposals/done/frame_fill.md, step 9).
Schematic child-block instance pairs keep their vertical `|` row-axis rule and
are not credited top to bottom. For passive row pairs in subcells, Stick and
scripts differ precisely in what statements are allowed versus which statements
earn `Part.top_to_bottom_devices` credit: Stick's
`symmetry.rs::subcell_capacitor_pairs` refuses pairing two distinct passive rows
in a multi-frame subcell, or in a single-frame subcell that has no whole-frame
`mirror_y` (without `within`) — i.e., passive pairs scoped only to `within` or
`half_turn` when no whole-frame `mirror_y` is present — whereas a single-frame
subcell that *does* state a whole-frame `mirror_y` may also write `within` or
`half_turn`, and only whole-frame `mirror_y` earns `Part.top_to_bottom_devices`
credit; scripts' `procedural/frames.rs::images_in` refuses pairing two distinct
passive rows in a multi-frame subcell, under `"half_turn"` in any subcell, or in
a single-frame subcell without `top_to_bottom(...)` before `place_rows(...)`
(while flat multi-frame block layouts keep their existing midpoint axis height
behavior for `frame(..., top_to_bottom = True, images = [(_, _, "half_turn")])`
in `frames.rs::axis_in` and `recorder.rs::frame_fills`). Inside a subcell,
`statement_transistor_images` feeds verified transistor `DeclaredFrame.images`
into `pictured` *after* `let axis = ...` so a local top-to-bottom transistor
pair passes alongside a local `|` pair without switching on `axis` when alone.
In `cuts::Tree::rules` (for every pair owned whole) and in a parent layout's
`rows/inputs.rs::check_pairs_for` and `frames_mirroring_pairs`, explicit
evidence is always required with no empty-list fallback: pairs in
`left_to_right_devices` (with `part.axis`) credit left-to-right before
`let axis = ...` and mirror the parent frame left to right (even when also in
`top_to_bottom_devices`, such as `C1 | C2` over `C2 | C1` with `images`), while
pairs only in `top_to_bottom_devices` credit *after* `let axis = ...` (so
neither a `mirror_y`-only subcell nor a subcell combining `M0 | M0` with a
top-to-bottom-only pair triggers the parent's `|` check or left-to-right fill; a
wrapper borrowing an unpaired vertical axis like `M5 | M5` from a callee beside
unmirrored `M1 / M2` has empty `left_to_right_devices` and is refused rather
than credited or mirroring fill; unmirrored devices beside a rail-only
`top_to_bottom` declaration get zero pair credit; and a wrapper composing
verified `top_to_bottom_devices` from a callee still credits those verified
pairs even with `part.top_to_bottom = false`). Partial-unit capacitor pairs
split across subcells keep `Part.pictured` / `|` rules. A row of cells is
checked as a row of resistors: an instance that the schematic pairs stands in a
row with an axis, its image the other of its pair, and is refused in one
without, whatever the other rows; instances that a row mirrors and the schematic
doesn't pair are to be declared, as transistors are (routing.md, "A mirrored row
of cells' halves are mirror images about the axis, ..."). *Rejected:* filling in
a row's right half from the pairs (a row is a drawing of the layout, to be
read); allowing undeclared mirroring where it is no symmetry, as the first
version did (nothing was compared for such rows); refusing a device in a passive
row only where another row has an axis, as the check first did (commit
edfb989bf's `capacitor_terminals_test` added a mirrored row of transistors to
see the refusal): the condition for a pair of capacitors is a statement over
both rows, not another row's axis; accepting two alike rows of a capacitor
without a statement (they would be images about their own midline, which nothing
ties to the frame's other pairs' axis); adding the pairs that a statement
pictures to the rows' pictured pairs and no more (it switches on the check of
the rows of transistors without an axis, every frame's, and refuses a block
mirrored about a horizontal axis, "M1 is in no row with an axis"); the same
statement picturing rows of transistors (it would close the allowance that the
18 parasitics above cost, and change what every existing block under a
`mirror_y` is held to); `capacitors("C1 | C2")`, a row of a capacitor with an
axis (it reopens two rejections, several capacitors in a row, routing.md, and
several names in a row of a capacitor's pattern, "A row of capacitor units draws
...", and a capacitor's drawing isn't its own image across x, its cuts on one
side, so its right half would be drawn mirrored, which no row is;
proposals/done/capacitor_pairs.md, "Not chosen"); a capacitor's plates held by
the map with the mirrored pairs alone, a net without an image taken as agreement
(equal resistors declared mirrored across outn and outp leave the two nets
without images there, where the symmetric pairs still exchange them, and a
mirrored pair of resistors from vss to q and from r to q leaves vss without one
in a current mirror, though both capacitors of a pair stand on it, on opposite
plates: the reviews of PR #59, now rows of the check's table,
`the_plates_are_held_by_their_evidence_with_or_without_a_mirrored_pair_beside`);
the advice to declare pictured capacitors rechecked under the pairs that it
proposes (it missed a pair declared before, and gave advice that validation
refused).

**The rows' pairs are completed into a symmetry.** The rows draw the
transistors, and the resistors of their passive rows, so a symmetry often needs
more pairs than they show: a differential pair's capacitors or blocks are drawn
elsewhere. Tried with only the rows' pairs, and every other part its own mirror
image, a resistor-loaded pair was no symmetry, so its missing declaration went
unnoticed. `symmetry.complete` searches for a symmetry that has one of the rows'
pairs that aren't declared symmetric (each in turn, mirrored ones too) and the
declared ones. The rows' other pairs may be pairs or their own mirror images (a
current mirror's, mirrored only to match it, doesn't hide a symmetric pair
beside it), and so may mirrored pairs drawn elsewhere; every other device that
they draw, on the axis or in a row without one, is its own mirror image; and a
part drawn elsewhere may be its own mirror image or that of another of its kind
and size. Each step gives a mirror image to the part with the fewest left, by
the nets' mirror images so far, trying each in turn, and which way round its
ends are; a part with one left gets it without a guess. `mirror` checks declared
pairs with the same search, so a part on the axis that joins the two sides, such
as an equalising switch, doesn't depend on its name for which way round its ends
are taken. The error names the first symmetry's pairs to declare, also those
drawn elsewhere, and a mirrored pair among them is to be declared symmetric
instead: the search finds a mirrored pair's symmetry with resistors, capacitors
and blocks, but takes other transistors for their own mirror images, so a
differential pair declared mirrored, whose cascodes the rows mirror, is left to
the rows. The pairs that are in no symmetry, and not mirrored, are to be
declared mirrored. The search gives up after 1000 tries (162 parts take 0.1 s),
and then takes the pair for no symmetry. *Rejected:* finding every symmetry of a
schematic without the rows (a circuit has many that nobody draws as mirror
images: interchangeable bias branches, identical buffers); asking only about the
rows' pairs (above); pairing parts one after another in name order, guessing
which way round each one's ends are (it missed symmetries that a later part
decided).

**A device's fingers and multipliers are fingers of one row.** The rows split
fingers × multiplier fingers between a device's places, and the fingers of a
place share diffusion, as do neighbouring places on the same net: a multiplier
is a parallel device to LVS and to simulation alike, so nothing requires it to
have diffusion of its own.

**A mark between two neighbours in a row's string states their diffusion: `~`
that they share it, at any widths, stepped between them where they differ, `/`
that they don't, and `.` that they share it as `~` says and the shared region
keeps its contact; without a mark, they share it where their facing ends meet on
one net at one width.** A mark stands apart from the names, as the axis does:
`row("MD3 ~ M3 | M4 ~ MD4", ...)`, `row("M7 / M5", ...)`,
`row("MNA . MNB", ...)`. A `~` or a `.` fixes the net between its neighbours,
and so their turnings: planning turns the row's groups to put one net there, or
refuses the row, naming the two devices, the mark as written and the nets that
their ends can be on (mos.rs's `sharing`). A `.` keeps a region's contact that
the rows' rule would draw without one ("A row draws a shared region without a
contact where its net is a series node ...", below), to route the node or to
hold a layout to what it was, and is accepted on a region that keeps its contact
anyway, at two widths or by the rule; at one width it draws as no mark does, and
it turns the row as no mark does wherever that region is shared, as planning's
ways that share there rate alike. `finish` reads a `.` as a `~`. A mirrored
row's right half has the same marks at the mirrored places, written out, and a
right half whose marks aren't the left's images is refused, as a row is a
drawing of the layout, to be read ("A row's axis mirrors the schematic's pairs"
rejects filling in a row's right half from the pairs). `~` and `/` appear in
neither the row strings nor the pictures, and leave room for later marks, such
as uncontacted stacks, whose gates' space PL.3b's guideline asks and
proposals/done/pdk_rules.md's G1 would check, and butted taps (its G3).

The library's rule for a step: the wider group's end region, as long as at a
diffusion's end (`Dimensions.end`, 265 nm on sky130A and 440 nm on gf180mcuD)
and as tall as its fingers, with its contacts where they are at a diffusion's
end, then the narrower width across the whole region, at least poly's space to
diffusion (`tech.space("poly", "diff")`) from the narrower gate
(`mos::step_room`), bottom-aligned as every row is. So each gate keeps the
diffusion past it that a diffusion's end keeps (SKY130's poly.7, GF180MCU's
DF.6), and the narrower gate's end cap its space to the step (SKY130's poly.4,
GF180MCU's PL.5b); the region is at least 340 nm long on sky130A (280 to 390 nm
between groups of one width) and 540 nm on gf180mcuD (520 nm), and the wider
gate stands the further from the step, as GF180MCU's DFM.11 recommends (its
layout c). The region is drawn as two overlapping rectangles, the wider end
region and the narrower width across it, so that each finger's diffusion, as the
fingers' recognition and the sign-off checks read it, is a rectangle of its own
width. Magic takes a finger's W from its gate's edges beside diffusion, which
the step leaves whole, and divides a shared region's AS/AD/PS/PD equally between
the devices sharing it, as at one width, the net's totals right; both PDKs'
netgen setups delete those and compare W and L, so LVS doesn't see the step. The
matching test reads a step as the wider finger's diffusion end, whose band of
diffusion stops there, and the narrower finger's diffusion as running on, as its
band does. `finish` checks the drawn cell against the marks
(`techniques::unmarked_sharing`): a step only where a `~` stands, at those
distances; shared diffusion where a `~` stands; and none where a `/` does, as no
deck knows the marks. A group narrower than both its neighbours, a `~` on each
side, as a dummy switch between two switches on its node (`M1 ~ MD1 ~ M2`),
draws a U of diffusion, which GF180MCU's SH.6 guideline advises against: the
rows draw it where the marks state it, and gf180mcuD's rules index answers SH.6
and SH.7 so. The package's guideline deck reads the U as SH.6 where its walls
are as deep as its mouth is wide, and as SH.7 where a gate stands on each arm
and on its floor; a block's DRC test fails on those findings unless the block
declines them, as any guideline's (signoff.md, "Each process has separate Rules
and Guidelines parts ..."); and the U-shaped diffusion's check reports every U,
the shallow ones too, which a block's sign-off test fails on unless the block
declines it (signoff.md, "Every U of a block's own diffusion and taps ..."). A
block avoids the U by its sizes: a switch of two fingers has a dummy switch half
as wide of one finger as wide as the switch's (`dummy_switch_size`), with no
step between them. *Rejected:* a flag on the row (`stepped=True`: it steps every
pair of widths in the row that faces one net, and states no "never"); sharing at
any widths without a mark (it would change the double tail's input row on both
PDKs and its NMOS latch's on sky130A, the folded cascode's cascode rows on
gf180mcuD, the StrongARM's PMOS row on gf180mcuD, and the size variants of the
double tail and of the StrongARM; and it wouldn't lift the double tail's
`M1+M2: end_dummies` or the StrongARM's `M5+M6: end_dummies`, the matched device
being the wider); a figure for poly.7 and DF.6 in the descriptors (an edit of a
descriptor's value reruns every layout, spec check, LVS and extraction on both
PDKs, proposals/framework_feedback.md, "An edit to a PDK's descriptor ..."),
where a diffusion's end already keeps them; a step at the least distance from
the wider gate, or midway (DFM.11 keeps the wider gate further); contacts across
the narrower width only (less contact for the wider device, for nothing); a mark
written against the names (`MD3~M3`, as "|" isn't); refusing a `~` on each side
of a narrower group (it would rule out a dummy switch between two switches on
its node, for a yield guideline).

**Where a matched group asks for the same current direction, the rows turn its
members' places for it, among the ways of turning that share diffusion as
often.** GF180MCU's MP.7 asks that matched devices "run in parallel and not in
perpendicular or anti Parallel". Its figure (10.6.2's `match_pair2.png`) crosses
out a pair drawn perpendicular beside one drawn parallel, and draws no
anti-parallel pair; its sample layouts (10.6.3, `match_pair4.png` and
`match_pair5.png`) draw each unit of A and B on a diffusion of its own, every
source on one side. The matching test's current direction (moderate) holds the
same fraction of each member's fingers with its source on the left: shared
diffusion turns every other finger, so a member's even number of fingers in a
run has half each way, and an asymmetry of the source and drain sides (an angled
implant's shadow) shifts every member alike. Ledare reads "anti parallel" as
members whose fractions differ. Planning took, of the ways that share as often,
the one with the most groups unflipped, which can leave the fractions apart
where another would not: `M1 / M2 | M1 / M2`, three fingers a place, left M1
unflipped and M2 flipped, M1 with 4 of its 6 sources on the left and M2 2. So
where a group that asks for it, from moderate up or by `CurrentDirection()`, has
fractions that differ, the planning's `parallel` (rows/planning.rs) turns the
rows that hold its members another way that `flips` rates as high and that
shares as often as drawn, both halves and the axis (`planning::shared`), the one
that leaves the fewest groups' fractions apart, and the least, turning the
fewest rows: that pair then has M1 flipped too, half each. Where every such way
shares less, the row keeps `flips`'s turning, and the check shows the shortfall:
`M1 M2 | M1 M2`, three fingers a place, shares the tail between M1 and M2 in
each half, and turned for the current direction would share it once, at the
axis, a run of diffusion more. Mirroring is kept, an image turned as its twin,
so a plain mirrored pair of an odd number of fingers a side (the StrongARM's
latches and the double tail's NMOS latch, a finger each) still falls short: a
mirror turns each of the image's fingers, so the pair meets it only with an even
number each, a size that the schematic states. A common centroid that shares its
diffusion, as `M1 M2 M2 M1` does, has each member half each way, and keeps its
turning; a row turned over keeps its left and right; a butted row's turnings are
rated as `flips` rates them, its ends on the bulk first; each frame's rows are
turned by what they hold alone; and rows of more than 12 groups (a half's), or
more than 4096 ways together, keep `flips`'s. No block's layout changed: every
group that falls short is such a mirrored pair. *Rejected:* a row option
(`row(..., current=...)`: the group's intent states it, and a block asks it of a
minimal group with `CurrentDirection()`); giving up shared diffusion unasked (it
costs area; a `/` between neighbours frees their turnings, which the rows then
choose); turning an image against its mirror (its wiring would no longer be its
twin's mirror image, which pictures draw and the symmetry test compares);
turning each row for its own share (a quad's rows balance each other).

**Taps are rows.** `tap("vss", name=...)` is a row of substrate taps for the
NMOS rows whose bulk is `vss`; `tap("vdd", name=...)` of well taps for the PMOS
rows. A tap row on a ground port of the module that no transistor of the rows
has as its bulk is a substrate tie, of the substrate's taps outside wells, which
ties the substrate to its net, where no NMOS transistor of the module has
another bulk net, which the tie would short to it (`checking::substrate_tie`):
so a block whose transistors are all PMOS states its substrate's tie as a row,
as the power switch's diagram does (`vss_tie`); any other tap row of no
transistor's bulk is refused, naming the bulks. A frame of rows of cells or of
passive rows, and no transistors, may hold tap rows, each such a tie, its tap
spanning those rows as a tap row spans the transistors' diffusion: a parent's
cells stand on a substrate that it may tie beside them
(proposals/done/stick_hierarchy.md, "What the placement does"), and a capacitor
ties no substrate, where a cell without a tap has a floating substrate in its
extracted netlist, which moved the capacitor array's DNL from 0.005 to 0.08 to
0.10 LSB (proposals/done/expressivity_gaps.md, "What is there today"). The
refusal of a frame where no row has transistors holds for a frame of tap rows
alone. The rows' check is one, which both front ends reach, so a diagram's rail
on a ground port among passive rows alone is such a tie, as a script's tap row
is, with nothing of Stick's own (the user's decision of 2026-11-23): Ledare's
fixture `mim.stk` ties its substrate so beside its capacitor, where it tied it
by the tap of a dummy NMOS. The rows' checks require every transistor row to
have a tap of its bulk within the PDK's latch-up distance (in its well, for
PMOS), and implants and wells follow from the rows. Tap rows span the rows, so
they also shield rows from each other. A well is drawn over each run of rows in
one, and joins their bulks, so the rows in a well must share a bulk net, as must
the rows outside wells, which share the substrate; a passive row, outside wells,
ends a well's run (routing.md, "A passive row is outside wells, ..."). The tie
as a row is what a stick diagram can state, which draws nothing after the
lowering (proposals/done/stick_blocks.md, Decided, 7), and the rows place it and
the lowering knows it, so its routing keeps off it and may land on it: the power
switch's tie row, above its well's taps, drew 416.1 µm² on gf180mcuD and 503.1
µm² on sky130A, where its picture's `substrate_tap` beside the rows drew 451.6
and 537.1, passing `finish`, DRC and LVS. *Rejected:* the tie drawn after the
lowering, a statement that the drawing step applies, as the power switch's
Python drew `substrate_tap` after its picture's routing (outside the IR: the
lowering keeps nothing off it, lands nothing on it and counts none of its area,
and a field of `Expanded` that draws after the lowering would be a second
channel beside the IR, which procedural layouts are to share); any tap row of no
transistor's bulk taken as a tie (a misnamed net would pass); the substrate's
ring around a ring of the well's taps, which the rows allow already (638.5 µm²
of the power switch on gf180mcuD, against its 481 µm² limit); a tie ring per
device or row by default (glayout's; area, and the rings' wires were most of the
StrongARM's wiring), where a block states the ring that it wants ("A block
states a guard ring around rows, ...", below); starting a new well where the
bulk net changes (wells on different nets need their space between them, as a
row outside wells gives them); the refusal of a tie among passive rows alone, as
a resistor row ties its own substrate (a capacitor's row doesn't, nor a row of
its units); a tie among passive rows for a script alone, with a refusal in
Stick's front end of a diagram's (a diagram found the gap and has the word, and
the rule would be in two places that must agree); a tie that a script places in
a corner, as the capacitor array's Python draws its tap (a row is centred on the
axis, and a tap that no row draws is outside the IR).

**A tap row's net is one of the schematic's, a ring's and a second ring's among
them: the rows' placement refuses a tap row on any other net, or on none, at the
row, before it places anything, in the words in which the drawing refuses a
shape on such a net, `<module> has no net '<net>'` (`checking::unknown_nets`,
which `messages::place` runs over every frame of the request;
`statements::net_problem`, `generated_problem`'s test).** A second ring's net
may be any net's ("A ring may surround one ring of the other region's taps,
...", below), so the bulk checks read it against its inner ring's region, whose
transistors' bulk it mustn't be, a shared well's bulk and the substrate's, but
none of them held it to the schematic: the review's script ringed two frames'
PMOS rings with a second ring on `d is in other`, which the schematic doesn't
name, and the rows placed it. The PDKs then refused it differently, both in
`finish`, after the lowering's solve: gf180mcuD's G13 pass padded a contact of
the ring's tap with an m1 strip on the net, which `generated_problem` refused in
these words (draw_finishing's `strips::add_strip`), naming the net but at a pad,
not at the rail that declared it, as only gf180mcuD's descriptor gives G13's
figures; sky130A, which pads nothing, drew the rings, and `finish` found the net
"in 2 unconnected pieces" and "shorted through the substrate" with `s`. A plain
tap row or a first ring on such a net was refused, but as "the bulk of no
transistor in the rows", which says nothing of a net that the schematic hasn't.
The rows read the block's module (`PlaceRequest.circuit`), a subcell's rows the
block's whole module, as their other checks do, and every front end's rows reach
the placement through `messages::place`: a script's, Python's in Ledare's tests,
and a diagram's. Stick's front end and a script's `net(...)` refuse the net
first, where it is written, in these words too, as they refuse every net that a
layout names: every front end refuses such a net in `net_problem`'s words, at
whichever step finds it first (routing.md, "A net that the schematic hasn't is
refused in one wording, ..."). No tap row's net is implicit: a butted row's taps
and a diode row's tap are on its devices' nets, of the schematic's, which no
declaration names, and every `rail` and `tap` names its net. Tests: the rows'
checking_tests and messages_tests, a second ring's net refused through the
request and placed on `vss`; and draw/'s drawers_test,
`NetReferenceScriptTest`'s script's rail and a subcell's, and
`DiagramDrawerTest`'s diagram's rail, each refused by its front end on both PDKs
in these words. Every `block_layout` output was the same, byte for byte.
*Rejected:* leaving it to `finish` (it refused only after the lowering's whole
solve: on sky130A as an open and a short through the substrate, which don't say
that the schematic hasn't the net; on gf180mcuD in these words, but at a G13
pad, not at the rail that declared the net); a check in the script host's `rail`
(one place for each front end's word, where the rows are the one place that all
reach, Python's tests among them, and read the module already); the bulk check
extended to a second ring (its net is any net's by its own decision, and the
bulk words would still not say that the net is none of the schematic's); a tap
of no net passing, as a shape of no net passes `generated_problem` (a tap ties
its well or the substrate to its net, and a second ring of no net was placed, a
ring tied to nothing, where Stick's front end refuses a rail of no net already).

**A row of capacitor units draws one unit of a capacitor of the schematic at
each place of its pattern, on a bottom plate of its own, with a leg of the
bottom plate's metal on the row's side whose foot is the unit's terminal b, at
least as long as the PDK's decks take the bottom plate to reach.**
`capacitor_units("units", "C1 C2 - C1 C2", legs = "down")` (the script host's
word, proposals/done/expressivity_gaps.md, step 3; `CapacitorUnits` in
native.py) draws each named unit as `passives.capacitor_unit` draws it, a top
plate on a bottom plate, with the PDK's markers and its own fill exclusion,
nothing at a `-`; its places at one pitch, the units' extent across and the
capacitor rules' `space_nm`, the row centred on the axis by its places, so that
rows of as many places stand column over column; its pattern takes `|` at most
once to declare an axis (`CapacitorUnits.right`, absent without `|`), with equal
left and right halves whose places mirror across the axis (the first of the left
half with the last of the right, `-` mirroring `-`, halves of different lengths
or an empty place opposite a capacitor refused at declaration), and a pair's
units turned a quarter both or neither (refused at declaration), its drawn
netted shapes (conductors and cuts with a net, markers aside) held to be their
own mirror images about x = 0 by the placement's mirror check (rows/units.rs),
which refuses a row whose axis or whose units' plates' middles are off the grid
so a leg can't stand centred on the grid (proposals/done/capacitor_pairs.md,
open question 2); a capacitor named in several places and several rows, its
units together as many as its multiplier, in rows of units of one frame alone,
which the placement checks against the rows that it takes (rows/units.rs,
native/passive_rows.rs's `units_counted`; `place_frames` refuses any passive
device in two frames); of a capacitor that the layout and its subcells draw in
part, a script's or a diagram's, as many as its own count, the units that its
part counts, or the block's multiplier, less those that the parts of the
subcells that it places count, which the placement's request carries
(`PlaceRequest.units`, `rows_inputs::own_units`), each frame's rows held to it
where they draw some, as a capacitor's units stand in one frame, and a count
that no frame's rows draw refused of the whole layout, the call tree holding the
drawings' counts to the multiplier and one quarter turn's parity across them
(routing.md, "A subcell's part is a cut of its block's circuit, ...", its bullet
"A capacitor drawn in part"); and `finish` counts a drawing's units by the top
plates among its shapes, not by its rows' patterns (layout_library.md, "A layout
flattens each subcell of its stick diagram as `finish`'s last step, ..."); a
row's units of one capacitor class, which one rule draws. A tie beside passive
rows alone stands on the frame's axis, as far either side of it as their farther
edge, as a passive row is centred by its places or plates, not its box; beside
rows of cells, it spans their cells as before, whatever passive row stands by.
Each unit's leg is as wide as a via's pad of one cut between the bottom plate's
metal and the metal above, centred under the unit, on the `legs` side, and as
long as the descriptor's `plate_reach_nm` less the bottom plate's enclosure of
the top plate, at least as long as it is wide: 0.46 um on gf180mcuD, whose decks
take the plate as the top plate grown by 1.06 um within the metal that touches
it (MIMTM.1), and 0.32 um, its width, on sky130A, whose decks don't grow it
(`units::leg`); a shorter leg is refused. Its terminals are each unit's pad over
its top plate, `a`, and its leg's foot, `b`, a window as wide as the leg and as
long, at its end, `<row>.<C>.<a or b>.<k>`, k counting C's units in the row from
the left. Its bound is the box of its conductors and cuts, the legs among them,
so it ends at the feet, and keeps the plate's space on the plate's layer as a
capacitor row's bound does: the feet stand where the decks' plate ends or
beyond, so a pad that an order holds the bound's space beyond the bound stands
the space from the decks' plate, whatever its net, which the lowering, taking a
pad and its plate as one conductor, proves nothing of
(proposals/done/expressivity_gaps.md, R66). The probe on a placed row
(draw/lowering_cases/capacitor_units_tests.rs) draws a channel of two nets'
tracks between shields below the row, clean on both PDKs, and on gf180mcuD the
shortest leg with its pad at the bound's space, of units upright and of units 5
um by 8 um turned a quarter, clean too, where the proposal's probe found MIMTM.1
with a leg 40 nm shorter; of the misses that a script's host is to refuse, the
lowering refuses a track ordered above a legs-down row's bound, and on the
probe's graphs completes the order of a pad below the bound itself where no
order, or one of the tracks' metal alone, holds it, as of any route's shape and
an object that the proof doesn't take as one conductor (docs/lowering.md,
"Orders, withins and correspondences"). That holds of those graphs alone: one
pinned too near was refused, and the final proof keeps no space between a
route's shape and a netless bound that it overlaps
(lowering/passes/proofs/declared.rs), so a script's host still refuses a stub
whose via no order holds off its row's bound (step 3). `turned` turns a
capacitor's units, each about its own centre, 90, 180 or 270 (the user's
decision of 2026-11-23, where the proposal recommended waiting for a block with
units that aren't square): its top plate, cuts, markers and bottom plate turn,
and its leg doesn't, leaving on the row's side from the edge that then faces it,
centred under the unit, as long as upright, as the plate encloses the top plate
alike on every side; the pitch and the row's height follow the units as drawn, a
row's units are of one extent as drawn or the placement refuses the row, naming
two, and a capacitor that isn't square has its units turned a quarter in every
row of units or in none, as LVS compares one width and one length for all of a
capacitor's units, which the placement refuses otherwise, naming two rows. A
unit turned a quarter is recorded in the cell with its top plate
(`Cell.turned`), as a turned row of a capacitor's is, so that LVS compares a
reference with its width and length swapped (layout_library.md, "A cell records
each MIM capacitor and resistor that it turns a quarter, ..."). *Rejected:* the
bottom plate as terminal b, as `passives::capacitor_unit` gives it (the lowering
stood a via on the plate or against it, which gf180mcuD's DRC refused 24 times,
R66); a long leg whose foot is a landing the plate's space clear of the plate
(nothing held a pad within a foot, and a via at the foot stood its pad within
the space); a leg as short as its width on every PDK (on gf180mcuD the bound
would end 40 nm or more short of the decks' plate, and a pad at the bound's
space would be within the decks' plate's); a unit drawn as a capacitor of one
multiplier, its bottom plate's cuts beside the top plate (both terminals on the
metal above, the tracks' metal, the top metal on gf180mcuD, so a bottom plate's
wire couldn't pass under another net's track); several names in a row of a
capacitor's pattern (`capacitors("CC")` draws all of CC on one bottom plate, so
a pattern of one name would mean two drawings); a unit per device in the
schematic (the schematic would follow the layout and simulate more devices);
merging the units' fill exclusions in the rows (`finish` would hold an exclusion
that no statement gives a reason for, which DE.1 asks; a script states one over
the units, step 3); a capacitor's units drawn in part held to the multiplier by
each drawing's rows (no drawing draws them all), or to nothing (a drawing's rows
that the plan and its run read apart would pass); a leg that turns with its unit
(it would leave sideways, into the plate's space between two units, where no
track stands); a non-square capacitor's units turned a quarter in one row and
not in another (LVS states one width and length for a capacitor); snapping the
right half's legs the other way when a unit's plate middle is off the grid in a
mirrored row (adds a second drawing rule for one unit before any block's sizes
ask for it; refusing names the unit width and grid so the author chooses a
grid-aligned width).

**A tap row's strips carry as many cuts between them as fit, from end to end of
the tap, at no area (decided by the user, 2026-10-30); a strap stack draws its
cuts between two straps in one place, from the straps at their final extents.**
`tap_row` (mos.rs) draws a tap's contacts along it and the strap stack over them
up to `m1` (`strap_stack`), each strap running from end to end of the tap before
the cuts above it are drawn: as many cuts between two strap layers as fit along
both strips, by the larger of their end enclosures, in the rows that the strip
below holds, where more fit than within the pad over the contacts: sky130A's
mcons between `li` and `m1`, which the stack drew over the contacts alone, so
that a tap one contact long had one mcon in strips with room for two, which the
redundant cuts' check found (signoff.md, "The redundant cuts hold every
connection to two cuts ..."). gf180mcuD's taps contact `m1` directly, with no
cut between straps. The layouts that it moved are proposals/done/signoff.md's
step 8b-2. A source's, a drain's and a head's straps end at their pads in the
row, and the `m1` that the routing runs on from them gains no room for a cut, as
the `li` below bounds them, so their stacks draw their cuts from those pads.
*Rejected:* more cuts only where the stack put one (it would leave a long strip
with fewer cuts than fit, against the proposal's "as many as fit", which the
user confirmed after commit ff33bfa9e); redrawing every strip's cuts (it would
drop a cut where the pad over the contacts reaches further than the strips
allow: on sky130A a tap 2.79 um long, eight licons, whose `li` holds eight
mcons, its `m1` 10 nm past the tap's ends, and its strips seven within `m1`'s
end enclosure); a second row of cuts (the strips are one cut tall, but where a
tap's rows of contacts make them taller, "A tap row draws as many rows of
contacts as it states, ...", and the stack's rows are as many as fit); a second
pass that refills a tap's cuts after its straps take their extents
(`strip_cuts`, until proposals/done/cleanups.md's D2: two places drew one
stack's cuts, and the rows' sources, drains and heads didn't pass through the
second). A tap whose length still holds one cut on a layer of its stack has it
recorded with the tap row's name, which the redundant cuts accept by that size
(the user's decision of 2026-12-06; "A gate's head holds two cuts at least,
...").

**A tap row draws as many rows of contacts as it states, one by default, the tap
as tall as holds them; where the PDK's contacts keep a larger space in an array,
its rows and columns keep that space once both are as many at it as the rule
counts, and the rows beside a tap of more than one row long enough for an array
keep their contacts the array's pitch from its own, Ledare's conservative figure
(G17 of proposals/done/pdk_rules.md).** GF180MCU's LU.7 holds a region's tap
contacts against its channels' area, which grows with a row's width as well as
its length, where a tap's one row of contacts grows with its length alone
(signoff.md, "The tap contacts are held per region, ..."): the Miller OTA's M7
well needed a third tap row, 1.07 um of height and a band in its picture
(blocks.md, the Miller OTA's entry). `tap(..., contact_rows=n)` states n rows
(`Taps.contact_rows`), which `tap_row` (mos.rs) draws from the descriptor alone:
the contacts' size and space and the tap's enclosure of them, or its least width
where that is more, and the strap stack over them all; its rail is at least the
metal over them, which a `rail_width` must hold too, and a matched net's rail
grows from that least as `_rail_width` grows one row's. One row draws what a tap
drew before: no golden of a layout that states none moved. gf180mcuD's
descriptor now gives its contacts CO.2b's 0.28 um in an array of 4 x 4 or more
(`array_space_nm`, `array_cuts`), which no layout drew before: no golden moved,
and no two contacts of a gf180mcuD layout stand more than 0.25 and at most 0.28
um apart, so the electromigration network's arrays of cuts, which read that
space, are as they were. Four rows on a tap with room for four columns at the
contacts' space but three at the array's (1.77 to 1.86 um long on gf180mcuD)
draw three columns at the contacts' space, no array, as many contacts as the
array's space would draw in a tap 0.09 um less tall. The rows beside a tap of
more than one row keep their contacts at least a contact and the array's space,
its pitch, 0.50 um on gf180mcuD, from the tap's (`stacking::tap_array_gap`): its
deck takes contacts within 0.32 um of each other for one array, and holds every
space in one of 16 contacts or more, 1.5 um or more across, to 0.28 um, as the
DRC package's own coding of CO.2b does. A gate's head 0.255 um above a tap of
two rows joined the tap's contacts to the head's row and the sources' and
drains' columns beyond it, and the decks found the 0.25 um spaces among them, as
they did with the head 0.28 um away and 0.32 um away; at 0.325 um they found
none, nor at 0.50 um (rows_check_test's taps of rows of contacts, the clearance
set by hand for the probe). So an array forms on a tap as long as the deck's
least array, three contacts and three array spaces (1.5 um), its coding's
`co2b_egde_length`, and only there do the rows keep the pitch, as the contacts
of the rows of transistors beside a tap stand within its length, which spans
their diffusion; beside a passive row, whose contacts may stand beyond it, on
any tap. A tap of three rows 1.16 um long keeps a head 0.25 um from its
contacts, and the decks find nothing. sky130A has no array rule, and its rows
keep their layers' rules alone. A diagram draws a tap as it did, one line, its
rail, so that a block states its rows of contacts by PDK in its layout code
without a diagram of its own for each, as the mirror bank and the low-offset OTA
do on sky130A (blocks.md, "Where one construction draws a block on both PDKs,
...", is of tap rows). *Rejected:* another tap row (a band and a landing in the
picture, and more height: the Miller OTA's 1.07 um, against about 0.94 um for a
second row of contacts in the taps above and below, as commit 56136bbf9
estimated); rows of contacts that placement derives from the region's channels
(the rows don't know a region's channels until every row is placed, and a
block's tap is a technique that a search explores, so the layout states it); the
array's space in every tap of more than one row (two and three rows are no 4 x 4
array, and would hold fewer contacts); the neighbours at the array's space, 0.28
um (the decks still found the case's head among the tap's contacts); the least
clearance that the decks don't group, 0.325 um, as a figure of Ledare's or of
the descriptor (the deck's 0.32 um is a selector of its coding, not the PDK's
rule; a field of pdk.proto would rerun every action that loads its Python, every
block's layouts, plans and checks, where the pitch is the descriptor's already,
for 0.175 um beside a tap that no block draws on gf180mcuD); the pitch beside
every tap of more than one row (a short tap's neighbours stood 0.25 um further
away for nothing); a tap's rows of contacts in its picture's line (the line is
the rail, and nothing that the routing reads changes).

**A channel near a large fill-excluding marker needs a substrate tie row between
them, which a block states as a tap row of the substrate's net and `finish`
holds every channel to, as the DRC package's deck reads GF180MCU's DCF.8b and
DCF.11b (G26 of proposals/done/pdk_rules.md).** The rules ask for "at least one
row of dummy COMP (or substrate tie) between" RES_MK or NDMY "and the transistor
channel active if" the marker is larger than 80 um both ways; the package reads
it within DCF.1a's 20 um, where the foundry's fill would draw no row, and lets
the row's pieces stand DCF.2a's 3 um apart
(third_party/drc/gf180mcuD/sections/dummy_rows.drc). The descriptor gives the
markers, their rules and the figures (`LayoutRules.intervening_rows`; sky130A,
whose rules ask for no such row, none), and the crate `intervening_rows`'
`unprotected` reads them from the finished cell, flat, as the deck does: whoever
drew the marker (a capacitor's bottom plate, a stated fill-excluded area, a
resistor's body, a child), the channel (a row's, a dummy's, whose channel the
deck reads as any other's) or the tie (a tap row, a resistor row's tap, a butted
tap, and a guard ring of substrate taps, G6's `ring`, whose tap between them is
one). A tie inside the marker isn't between them, so a stated area's tap rows
must stand outside it. The reading is the deck's where a simpler one differs:
shapes merged as KLayout merges them, those that touch at a corner alone joined,
which Ledare's connectivity doesn't join; a channel selected by the deck's
`separation`, parallel edges facing each other, by their Euclidean distance, so
that a diffusion wholly inside the marker, as a child's under a stated exclusion
over it, needs none; and the corridor's corners sorted as `RBA::Box` sorts them,
so that a channel inside a concave marker's box has its corridor all the same.
Fixtures compare `finish` with DRC on each kind of tie (a ring's column beside
the marker, a resistor row's tap, a row's butted taps, which cross no corridor)
and on such a child. Where none crosses the space between them, `finish` refuses
the cell, naming the channel's row, the marker and the tap row to state,
`tap("vss")`, or, beside the marker, a guard ring, whose column stands between
them, as the rows refuse a row beyond its tap distance; a tap row spans the
rows, so one between a passive row and a transistor row crosses each channel of
the transistor row. Its cost is a tap row's height, 0.71 um on gf180mcuD beside
an 85 um capacitor, or nothing where the rows' own tap row moves between them
(the guarded capacitor case, a fixture of Ledare's, in its DRC and LVS test). No
gf180mcuD block draws a marker larger than 80 um both ways (the dac_comparator's
NDMY, 115.8 by 69.5 um, is the largest), so the check moved no layout.
*Rejected:* the rows drawing the row by default (a row that no declaration
states has no line in the block's routing picture, and its contacts' metal would
stand in the routing between the rows); a row of dummy COMP (Ledare has no layer
of it, and DCF.2a's 5 um squares cost more height than a tap row); the check at
`place_rows` alone (the markers of stated areas and of children are drawn by
`finish` and by other cells); leaving it to DRC (the DRC test finds it after the
routing, with no word of the tap row that answers it).

**A row states its butted taps, `row(..., butted=True)`: a tap of the other
implant, on its bulk, butted against each outer end of its diffusion that is a
source on the bulk, by the descriptor's butting figures, the row next to no row
of its implant nor another butted row; `finish` holds the drawn taps to the
statements (G3 of proposals/done/pdk_rules.md).** GF180MCU's LU.8 and 14.3.4
item 3 ask for a source's substrate contact butted to it wherever possible,
guidelines that the sign-off check holds (signoff.md, "A source on its body at a
diffusion's end is held to a tap butted there, ..."). The technique is a
statement of the row's, as its dummies are, which the layout's author or a
search chooses: a tap can butt a source only at an end of a run of diffusion,
since a source between gates has a gate on each side, and the rows butt the
row's outer ends, those that its regions on the bulk reach, a mirrored row's
two, never the axis. mos.rs's `mos_row` draws the tap as tall as the end region
(at `tap_pad_h`, 420 nm on gf180mcuD, when a narrow finger flares; see "A row
draws flared diffusion pads around contacts where a finger is narrower than its
region's contact-column height...", below), which the descriptor's
`MosRules.butted` sizes: the region from the end gate to the butting edge at
least `gate_space_nm` (GF180MCU's NP.4a and PP.4a, 0.32 um; SKY130's poly.6,
0.30 um), and its contacts' column at least as far from the end gate as the
group's own end would stand it, a matched group's as far as its straps' pads
need to keep their space across the gate from the next region's (mos.rs's
`matched_dimensions`; a matched group's column at the tap's own figures put
sky130A's li pad 95 nm from the drain's, li.3), the tap at least `tap_length_nm`
(NP.6, PP.6; difftap.4), each column of contacts at least `contact_space_nm`
from the edge (CO.5a, CO.5b; licon.5b) and the two columns as far apart as the
contacts' and the strap cuts' spaces need, their straps joined; every contact on
a run of diffusion that a tap butts within it by `contact_space_nm` on every
side (Ledare conservatively applies `contact_space_nm`, 100 nm on gf180mcuD, to
COMP enclosure on all four sides in `mos::butted_dimensions`, whereas GF180MCU's
deck checks 100 nm implant overlap under CO.5a and CO.5b and 70 nm COMP
enclosure under CO.4), the row's runs that no tap butts as they were, so that a
narrow device apart from the butted runs, behind a `/`, keeps its ordinary
minimum; and the butting edge at least `edge_length_nm` (DF.11). A PDK whose
descriptor gives no `butted` has the rows refuse them. A row none of whose outer
ends is on its bulk is refused, naming the ends' nets, and planning turns a
butted row to end on its bulk at as many outer ends as it can before sharing
diffusion as often as it can. A butted row's implant is a band of its own, as no
neighbour shares its implant (`checking::butted`): `stacking::implants` stops it
at the butting edges, and runs the taps' implant from each to the rows' edge
across the band, where it meets the neighbours' band, theirs too, cut around
gate contacts where the PDK keeps p+ off them (SKY130's licon.9). Two butted
rows side by side, of the two implants, put each one's taps' implant beside the
other's, in pieces that both PDKs' decks found too narrow (NP.1, NP.2, PP.1,
PP.2; nsdm.1, nsdm.2) on the inverter; a tap row between them leaves each band
whole. The rows report the taps (`mos.Row.butts`) apart from their diffusion,
and the wells, the implants and the tap rows span them (`mos.Row.extent`).
`techniques::unbutted` holds the drawn cell to the statements in `finish`, as
`undummied` holds the dummies: a tap at each outer end on the bulk of a row
stated butted, none touching a row that isn't, and none touching a region on
another net, which a butted tap on a source off its body would be, each tap
outside its end region's outer edge (identified by the band's outermost edges
`left_x0 = min(r.x0)` and `right_x1 = max(r.x1)` so overlapping `[base, pad]`
flared outer ends pass while inner edges remain refused), none on an inner one.
A row that doesn't state it draws what it drew before: no golden moved.
rows_check_test's butted cases pass both PDKs' DRC, turned both ways, mirrored,
with dummies, at the narrowest fingers, at one end alone, and beside a row of
the other implant, and dummy_cases' butted row passes DRC and LVS on both.
*Rejected:* a butted tap between the sources of a row (a source between gates
has a gate on each side; splitting it would move every finger after it); a
statement of devices in the schematic (the circuit is the same butted or not,
and a technique of the layout is the row's, as its dummies are); butted taps
that placement chooses wherever a source is on its body (it would change every
block's layout, for a guideline that no result of a spec reads, which G3
measured: the current mirror's row butted at both ends 8.7 % larger on gf180mcuD
and 9.3 % on sky130A, its results after layout within 0.06 %); the figure on
every contact of a butted row, as it first was (it refused a narrow device
between `/` marks whose own run no tap butts, which the deck doesn't hold); a
butted row beside rows of its implant, its implant cut around its taps (the
run's band would cover a neighbour's diffusion beside the taps, or leave slivers
narrower than an implant); the neighbours' contacts kept out of the tap's array
as G17's are (a butted tap is one column of contacts, no array).

**A row draws flared ("dog-bone") diffusion pads around contacts where a finger
is narrower than its region's contact-column height (`w < region_pad_height`),
down to `tech.width("diff")` in `mos_row` while schematic construction enforces
each device class's `min_finger_width_nm`
([proposals/done/narrow_finger_contacts.md](../../proposals/done/narrow_finger_contacts.md)).**
A PDK can allow transistor fingers narrower than a straight contact column fits
in diffusion (on gf180mcuD, core devices allow `220 nm` by `DF.2a`, while a
straight contact column requires `360 nm` ordinary and `420 nm` in a
`butted=True` run; on sky130A, the `420 nm` minimum exceeds both `290 nm`
ordinary and `410 nm` tap-butting column heights so no supported sky130A width
flares today). Refusing `220–355 nm` ordinary or `220–415 nm` butted fingers in
layout blocked legitimate weak bias or keeper devices that already passed
schematic simulation, while raising `min_finger_width_nm` would distort rules
derived from it (such as `MP.9`). Flaring is purely rule-driven from `Tech`
across device classes and PDKs with zero PDK-name branches, leaving every
straight row (`w >= pad_h`) bit-for-bit unchanged:

- **Upward-only flare (`y = 0` flush):** Diffusion stays anchored at `y = 0` and
  flares only in `+y` (away from gate heads at `y < 0`), leaving gate-head
  clearance and `pplus_cuts` untouched while producing identical mandatory DRC,
  LVS, and extracted `W`/`L`/`ad`/`as`/`pd`/`ps` to a centered flare.
- **Per-region `region_pad_height` vs per-group `group_min_widths`:** Each
  region's required pad height is `run_pad_h` (ordinary
  `contact_column_width(dims.contact, dims.diff_ends)`, raised by `limits.run`
  when inside a butted run: `360 nm` / `420 nm` on gf180mcuD, `290 nm` on
  sky130A) for non-tap-butting regions (internal shared, shared between groups,
  shared-axis, and non-bulk outer ends), and `tap_pad_h` (additionally raised by
  `limits.tap_contacts` and `limits.edge`: `420 nm` on gf180mcuD, `410 nm` on
  sky130A) strictly on outer ends physically butting a tap, where `tap_pad_h` is
  the minimum tap height and `butted_tap` draws the abutted tap at the outer end
  region's actual height (`max(w, tap_pad_h)`, which is `w` when
  `w >= tap_pad_h`). `mos::group_min_widths` computes this pre-flare
  position-specific straight minimum per group (driving
  `building::newly_admitted`, whereas `mos::narrow_fingers` now enforces
  `w < tech.width("diff")`) so PDKs where `limits.tap_contacts` or `limits.edge`
  exceeds `limits.run` never leak `tap_pad_h` into internal or shared-axis
  regions.
- **Single-source `effective_dimensions` shared by `sketched` and `drawn`:**
  Computed once after dummy insertion and `diffusion_runs`, returning `dims`
  unchanged when `w >= run_pad_h` and otherwise computing
  `neck = tech.drawn_space("poly", Some("diff"), least)` (`110 nm` default /
  `100 nm` under `allow_min_space(layers="poly")` on gf180mcuD),
  `g_to_c = dims.contact_to_gate.max(neck + dims.diff_sides)`,
  `end = dims.end.max(snap_up(g_to_c + contact + diff_sides))`, and `shared`
  rounded up to `even = 2 * tech.grid()` (`470 / 580 nm` default ordinary and
  `530 / 640 nm` default non-tap-butting butted on gf180mcuD), while a narrow
  tap-butting outer end widens `Butt.region` via `butt_for`'s butting-side
  contact clearance (`125 nm` on gf180mcuD, giving `210 + 220 + 125 = 555 nm`
  default `Butt.region`). Both `sketched` and `drawn` feed `span`,
  `head_spacing`, `overhang`, `strap_overhang`, and `GroupHead.x1` from these
  effective dimensions, and `row.top` clears both `max(g.width) + endcap` and
  any taller flared pad or strap. `mos::flared_dimensions` exposes the canonical
  default unbutted values so `source_drain_test.py` holds
  `DeviceClass.flared_source_drain` equal to them
  ([pdks_and_tools.md](pdks_and_tools.md#pdks)).
- **`head_contact_top` clamping:** `head_contact_top` unconditionally clamps
  each sampled finger width to `width.max(ordinary_pad_h)` before calling
  `contact_column` (so even Case A-only rows emitting zero flared pads, such as
  `500 ~ 220 ~ 500 nm`, draw cleanly while remaining a no-op on every straight
  row) and takes `below = below.max(...)` against each actually flared region's
  `(region_pad_h, strap_dims)` so no straight row's head moves.
- **Mirrored-row normalization (`building.rs`):** Before calling `placed_halves`
  or `mos_row`, `building::newly_admitted` tests whether either half has any
  group narrower than `mos::group_min_widths`. Three distinct guards preserve
  every previously valid straight mirrored row (including mixed-run
  `830 830 ~ 500 nm`) bit for bit:
  1. Strictly when `axis == "shared" && newly_admitted`, `build_halves`
     propagates `axis_butted` across both halves' entire axis-touching diffusion
     run and shares `axis_matched` on the central region; when the initial
     `join` flag is also true (`axis == "shared" && newly_admitted && join`), it
     further unifies joined-head `head_contact_top = min(left, right)` and
     verifies full reflected joined-head agreement (`mos::joined_head_spec`,
     falling back to `join = false` on any disagreement).
  2. For any `newly_admitted` mirrored row (including `axis == "gap"`),
     `build_halves` normalizes S/D terminal `y1` to the unified
     `top = left.top.max(right.top)` so shared central terminals deduplicate
     cleanly when halves differ in height.
  3. On every mirrored row unconditionally, `build_halves` sets
     `Row.active.y1 = left.active.y1.max(right.active.y1)` so `Row.active` is
     symmetric even if halves differ in height.
- **Emitted diffusion shapes, steps, and checker contracts:** Flared diffusion
  shapes carry their explicit `net` directly (rather than relying on
  `regions_diff` inferring nets from contact overlap):
  - Equal-width contacted shared regions emit a continuous `base` (`0..w`
    gate-to-gate, satisfying `finish::undummied`) plus `pad`
    (`x0 + neck..x1 - neck`, `0..pad_h`).
  - Outer flared ends emit overlapping `[base, pad]` (`base` spanning outer edge
    to gate at `0..w`, `pad` flush at the outer edge at `0..pad_h`), which
    preserves `Finger.diffusion` and `butted_taps` attribution while
    `finish::unbutted` checks outer-end identity by the band's outermost edges
    (`left_x0`, `right_x1`).
  - Unequal-width `~` and `.` shared regions split by
    `w_max = max(left, right)`: **Case A (`w_max >= pad_h`)** keeps
    `stepped(...)` with pre-flare `base_dims` unchanged, assigning `net`
    directly to both `[wide, narrow]` rectangles whenever `w_min < pad_h` or
    `narrow` misses `wide`'s centered cut (e.g., `220 ~ 700 nm` ordinary or
    `220 ~ 830 nm` butted); **Case B (`w_max < pad_h`)** emits
    `[base, wide_step, pad]` with
    `length = spacing.max(flared_shared).max(step_len)` where `step_len` rounds
    `relaxed_step_end(base_dims.end, least) + neck` up to `2 * tech.grid()`,
    satisfying `finish::unmarked_sharing` in both orientations and under
    `allow_min_space`.
  - Bare uncontacted joins have no contact and do not flare; `.` keeps the
    contact and flares when narrow.
  - For untaken contacts on flared regions only (where neither `base` nor `pad`
    alone holds gf180mcuD's `M1.3` `144,400 nm²`), `mos_row` passes the flared
    region's bounding box `Rect(x0, 0, x1, pad_h)` to `untaken_pads`, keeping
    single-rectangle lookup unchanged for all straight regions and straight `~`
    steps.
- **Width diagnostics and qualification:** Placement runs
  `mos::check_butted_row` before width aggregation, then calls
  `mos::narrow_fingers` on every planned transistor row: missing contact,
  enclosure, poly-to-diff, or (when `butted=True`) butting rule lookup errors
  propagate immediately, while fingers with `w < tech.width("diff")` are
  returned as `NarrowFinger` items and aggregated into structured `Problem`s
  (`FrameProblems`), admitting `w >= tech.width("diff")` for flaring when all
  required rules exist. Full 5 nm routed DRC + LVS sweep qualification results
  are recorded in
  [proposals/done/narrow_finger_contacts.md](../../proposals/done/narrow_finger_contacts.md).
  *Rejected:* centered flaring (same DRC/LVS/extraction while complicating
  gate-head clearance and `pplus_cuts`); refusing narrow fingers in layout or
  raising `min_finger_width_nm` (blocks legal narrow devices and distorts
  derived rules like `MP.9`); applying `tap_pad_h` to every region of a butted
  run (would unnecessarily flare internal and shared-axis regions on PDKs where
  `tap_pad_h > run_pad_h`); using `d.diff_sides` (`70 nm`) instead of
  `bd.diff_sides` (`100 nm`) on butted gate-facing steps (relies on a
  gf180mcuD-specific assumption that `CO.5a/b` checks implant rather than COMP
  on all four sides); applying `axis_butted` / `axis_matched` unification to
  already-valid straight rows (would alter existing straight mixed-run layouts
  such as `830 830 ~ 500 nm`); widening `untaken_pads` to multi-rectangle
  regions on straight `~` steps (changes the established straight-step
  contract); weakening `finish::undummied` or `finish::unbutted`.

**A block states a guard ring around rows,
`ring(tap(...), *rows, tap(...), name=...)`: its top and bottom tap rows, on one
net, joined at their ends by columns of taps from the one to the other, closed
in diffusion and metal around the rows between them, the ring's net's; routes
cross it on a layer above its metal, never through it (G6 of
proposals/done/pdk_rules.md).** GF180MCU's DFM.9 ranks taps by their reach
around a device: a single tap is to be avoided, taps along one side (layout b)
are better, along two (c) better still, and a ring (d) best. The rows' tap rows
above and below a row are layout c; a ring closes them. The ring is the block's
choice, as DFM.9's row in the index says, so it is a statement of the block's, a
technique function that returns rows to put among others with `*` ("A block
writes its rows in its stick diagram or its procedural layout, ..."), which
states its two taps the ring's (`Taps.ring`); the rows between them are the rows
that it surrounds, which `NativeRows.rings` gives with the columns as placed,
for a check or a later step to read (G7, the forward-biased diffusions that
rings surround).

- **Where the columns stand.** `rings::of` places each column, a tap row turned
  upright (`mos::tap_column`), of its top tap's rows of contacts and rail
  height, beside the rows that the ring surrounds, as near as the rules between
  their shapes and the column's let it, and far enough that the two implants
  meet halfway between the rows' edge and the column's tap, each reaching past
  its own diffusion, as stacking meets two rows' (`stacking::boundary`), with
  the column's p+ the PDK's clearance from the rows' gate contacts where it has
  one (SKY130's licon.9). The ring's net's tap rows from its top to its bottom
  stop at the columns, flush, so that the ring's outline has no step in its
  diffusion or its metal, however far the block's other rows reach: their
  diffusion at the columns' taps' outer edges, their rails on to the columns'
  conductors' (`native::tap_rows::closing`), and a column's conductors out to
  its outermost shape where they stop short of it, as a wide tap's rail is
  narrower than its tap (`rings::drawn`). Within the ring the columns shield
  what the tap rows don't reach; a row outside it that reaches further keeps the
  DRC deck's latch-up distances to its taps, as any row does. *Rejected:* the
  tap rows spanning every row's extent, as tap rows outside a ring do ("Taps are
  rows."), which ran them 4.145 um past the buck stage's ring on gf180mcuD, two
  U's of COMP that SH.6 advises against; their diffusion on to the columns'
  outermost shape, past their taps where a column's m1 overhangs its tap (10 nm
  on gf180mcuD, 75 nm on sky130A), a notch in every ring's sides; a wide ring's
  rails ending at its columns' narrower m1, where every tap row's rail runs its
  tap's length (`mos.tap_row`), for a column or a wire to join it anywhere.
- **What placement draws.** Once the rows are stacked, each column runs from the
  bottom tap's diffusion to the top tap's, its conductors on into the tap rows'
  at the corners, its contacts as many as fit in each span between the ring's
  net's tap rows (`rings::drawn`), at the largest of their cuts' spaces from
  theirs. A column is one geometry across along all its spans, which placement
  measured: where the PDK keeps contacts at a larger space in an array
  (GF180MCU's CO.2b) and the column's rows are as many as an array counts, at
  the array's space across in every span, short or long (`mos::tap_row`'s
  `array_across`), and a span drawn otherwise is an error. A column that took
  each span's own spacing, as a tap row does, was 1.86 um wide beside a long
  span of four rows and 1.77 um where placement measured it, its implant 0.14 um
  past its tap rather than 0.16 um, and a longer span after a short one stood
  its contacts outside the tap and its metal. Within the ring the columns'
  implant stands from their taps to where it meets the rows', which stops there
  (`stacking::columned`). The columns' conductors are in a piece beside each of
  the ring's rows, which moves with it as a lowering spreads them
  (`NativeRows.owners`), and placed again further apart, a ring holds more
  contacts, so `place_again` takes a different number of shapes where rows have
  rings. A piece that reaches the next row's bottom gives its edges too
  (`NativeRows.edges`), its bottom by its own row and its top by that row, so
  that a lowering's model reaches it from piece to piece wherever the rows
  stand, as placement draws it again, and keeps a via's pads clear of it
  (proposals/done/lowering_objective.md's step 5); the seams and the stacking
  read a shape's owner before its edges, so they read the piece as before.
  *Rejected:* a field of placed.proto's for the pieces, where `edges` already
  gives a shape's bottom and top each by a row.
- **What a ring surrounds.** Rows on its net, transistors whose bulk it is and
  its taps, so that a ring of the substrate's taps surrounds NMOS rows and a
  ring of a well's taps PMOS rows, in its well; no passive row and no row of
  cells (a ring around cells is later work: proposals/done/stick_hierarchy.md,
  "Later"), which the placement refuses where it stands among all the rows as
  declared, after its own source, so that one between an outer ring's tap and
  its inner ring's is found too (rows/native/prepare.rs's `ringless`); in no
  other ring (`checking::rings`), but for a ring around a ring ("A ring may
  surround one ring of the other region's taps, ...", below). A butted row in it
  faces its columns with its taps, of their implant and net, at the taps' space.
- **By PDK.** A ring is a statement of the rows' placement, as a tap's rows of
  contacts are (G17), so a block may state it by PDK: one diagram that serves
  both draws the ring's tap rows as before, one line each, and its columns are
  placement's, outside the diagram, so the ring leaves the diagram's tap rows as
  they are ("Where one construction draws a block on both PDKs, its tap rows go
  on both; ...", blocks.md). The low-offset OTA rings its quads on sky130A
  alone.
- **How a ring meets routing.** Its diffusion and its metal are closed, so a
  diagram's column crosses its tap rows as it crosses any rail, on a layer
  above, and a route out at its side crosses a column so too. GF180MCU calls a
  guard ring a "Non broken NCOMP ring" (IO.1(a2)); a ring broken for a route
  would be no ring of DFM.9's.
- **Checked.** `finish` holds each ring's drawn tap closed around its rows'
  diffusion, of their region's type, and its metal closed around them too, on
  its own (`techniques::rings::unringed`; signoff.md, "A guard ring's tap is
  closed around the rows that it surrounds, ...").

A layout that states no ring draws what it drew before: no golden moved but the
low-offset OTA's on sky130A, which states its rings there. rows_check_test's
ring cases pass both PDKs' DRC: a ring around a row, around a mirrored pair with
two rows of contacts in its taps and a row below it outside it, around two rows
turned both ways with a tap row of its net between them, around a butted row,
around a row with dummies, of taps of four rows of contacts around a short row
and a long one with a tap row between them, an NMOS and a PMOS ring stacked, and
rings in frames side by side; the stick cases' rings (`rings_check_test`), NMOS
and PMOS, butted or not, at the cell's edge, whose diagrams' columns cross the
ring's top tap to pins at the edge, or whose drain leaves it across a column,
pass DRC and LVS on both. Each column widened the low-offset OTA by 0.89 um on
gf180mcuD and 0.78 um on sky130A. *Rejected:* a ring by default around every row
or group (area; the blocks' measurements are G6's in
proposals/done/pdk_rules.md); a ring as an option of a frame (`place_rows` has
none, and a frame's rows above and below the ring would stand in it); a ring
broken where a route crosses it, in its diffusion or its metal (no ring, above);
a ring of its own tap rows (two more rows, and two more lines in each picture,
where the block's tap rows above and below its rows are there already); a ring
around rows of both polarities (a ring is of one region's taps: NMOS rows and
PMOS rows each need their own, as GF180MCU's double guard rings are two rings);
columns unowned by any row (a lowering that spread the rows held them where they
were placed, and found the low-offset OTA's input length\*2 variant, which drew
before, contradictory).

**A stated forward-biased junction's diffusion is marked by the PDK's layer for
it, over each run of diffusion that holds the device's fingers at zero overlap,
and the device's row must stand in a guard ring of its region's taps: `finish`
draws the marker and refuses a stated device outside a ring (G7 of
proposals/done/pdk_rules.md).** GF180MCU's 14.3 and its IO.0 (b) mark a
forward-biased diffusion by Latchup_MK at zero overlap of its COMP, and IO.1
(a1) and IO.3 (a1) surround it by its region's own taps (schematics.md, "A block
states the junctions that its circuit may forward-bias, ..."). The crate
`latchup` (finish/latchup.rs) marks every diffusion shape that joins a run
holding a stated device's channels, so that the markers' union is the COMP
polygon, which a mirrored row's shared run makes its image's too, and holds the
device's row to a ring (`ring`). The descriptor names the layer
(`LayoutRules.latchup_mark`, gf180mcuD's 137/5); sky130A has none, and the ring
still goes around a stated row. Where the PDK gives a second ring's figures, the
ring must stand in a second ring of the other region's taps (IO.1 a2, IO.3 a2;
"A ring may surround one ring of the other region's taps, ...", below). The
stick cases' marked NMOS and PMOS rings pass DRC and LVS on sky130A, and on
gf180mcuD in their second rings, the marker exactly their runs; the crate's
recordings of latchup_test's placements (finish/latchup_tests.rs,
`marks_{gf180mcuD,sky130A}_M1`) hold a mirrored row's run whole, and
latchup_test checks that `finish` refuses a stated device without a ring on both
PDKs. *Rejected:* a marker over the junction's own region alone (the marker is
to coincide with the COMP polygon, IO.0 b's zero overlap); marking by the
simulations (rows draw by statements); a ring drawn by the marker (a ring is the
block's statement, around the rows that it chooses).

**A ring may surround one ring of the other region's taps, and nothing else:
`ring(tap("vdd", ...), *ring(tap("vss", ...), *rows, tap("vss", ...), name="guard"), tap("vdd", ...), name="second")`,
its taps the other region's whatever their net is the bulk of (`Taps.around`),
an annulus of n-well around a ring of the substrate's taps, the substrate's
outside the n-well around a well's; and where the PDK requires a second ring
around a stated forward-biased junction's, `finish` requires it (G7 of
proposals/done/pdk_rules.md).** GF180MCU's 14.3 asks a forward-biased diffusion
to "follow the I/O latchup rules", whose IO.1 (a2) surrounds an NCOMP's
substrate ring "directly" by "an Nwell guard ring (Non broken NCOMP ring inside
Nwelll)" on the most positive supply, and IO.3 (a2) a PCOMP's n-well ring by a
"PCOMP guard ring outside Nwell" on the lowest, each at most 15 um away. A
second ring is a ring, so it is `ring`'s statement, around the ring that it
surrounds: its columns stand beside that ring's taps, as near as the rules
between their shapes, their implants and the n-well's edge between them let them
(`rings::of`, its enclosure of the one and its space from the other), placed
after the rings that they surround; its taps' kind is the other of that ring's
(`planning`), as its net may be no transistor's bulk; its n-well is an annulus
over its columns and tap rows, each side at least the well's least width, grown
outwards, or the inner ring's well stops its enclosure past that ring's taps
(`stacking::seconds`). `checking` refuses other rows between the two rings, a
second ring on the bulk of the inner ring's transistors, and `ring` a ring
around a second ring or on the inner ring's net. Where the descriptor gives the
second ring's figures (`LayoutRules.second_ring`, gf180mcuD's), `finish` refuses
a stated junction whose ring stands in none, and holds the second ring and what
stands near the marked diffusion to them (signoff.md, "A stated junction's
second ring and the tap distance near it ..."). sky130A gives none, its latch-up
rules being under NDA, so `finish` asks no second ring there; a block may still
state one where its deck allows it (below). Measured first on ring_cases' NMOS
and PMOS of two fingers 1 um wide, their rows alone: on gf180mcuD, the single
ring's 12.1 um^2 and 13.8 um^2 become 68.4 um^2 each in a second ring 2 um wide,
5.6 and 5.0 times, 4.9 and 4.4 um wider and 4.6 um taller; one of one row of
contacts would have been 29.4 and 24.9 um^2. On sky130A the PMOS's 7.5 um^2
becomes 13.4 um^2 in one of one row. The double rings pass DRC and LVS on both
PDKs, but the NMOS's on sky130A, which is refused; the substrate inside
gf180mcuD's annulus extracts as Magic's one substrate node, on which the NMOS's
body and the inner ring's taps stand. *Rejected:* a primitive of its own,
`double_ring(...)` (a second ring is placed, checked and given as a ring,
`NativeRows.rings`, and a statement of two rings at once would state both of
their taps again); a ring around rows of both polarities (still rejected, above:
the second ring surrounds a ring, of one region's taps, and the rows in it);
other rows between the two rings (IO.1 a2's "directly surrounded").

**A second ring is drawn at least the PDK's width for it, a tap of a width, as
many rows of contacts in it as fit: `tap(..., width=nm)` states one, and
placement draws a second ring's tap rows and columns at least the descriptor's
`SecondRing.width_nm` (G7 of proposals/done/pdk_rules.md; decided in G7's
review, 2026-11-06, pending the user's audit).** IO.2 and IO.4 ask a second ring
2 um wide, "Maximize contact to guard uniformly"; a tap drawn by its rows of
contacts is 1.86 um at four and 2.36 um at five on gf180mcuD (CO.2b's array
space), so a ring of five would cost 0.36 um a side more than the rule asks. So
`mos::tap_row` draws a tap at least a height, its rows of contacts as many as
fit in it at the array's space (`mos::contact_rows_within`), four in 2 um, in
its middle; a ring's columns take its top tap's (`mos::tap_column`'s
`TapOptions.height`), drawing their own least rail where the array's space
across needs more than the tap rows' (`mos::tap_column`). The figure is the
descriptor's, beside the marker's layer, and `finish` reads the drawn cell
against it. A second ring 2 um wide drew ring_cases' fixtures at 68.4 um^2,
where five rows of contacts drew 81.6 um^2. *Rejected:* the block stating rows
of contacts (it would hold each block to a PDK's figure, and five rows overshoot
it); a width of every ring (no rule asks one of a first ring, signoff.md, "A
stated junction's second ring ...").

**On a PDK whose deck allows no hole in an n-well but over a deep n-well, an
n-well's ring around a ring of the substrate's taps is refused, naming the rule
(`LayoutRules.nwell_hole_rule`, sky130A's nwell.6; decided in G7's review,
2026-11-06, pending the user's audit).** The annulus around an NMOS's ring is an
n-well with a hole in it, and sky130A's deck holds "nwellHole" to a deep
n-well's enclosure of 1.03 um: the probe's NMOS double ring, its rows alone,
fell short of it once, the PMOS's, whose second ring of substrate taps needs no
hole, passed. `ring` reads no PDK, so placement refuses it, at the second ring's
tap's line, saying to leave the second ring out there
(`native::tap_rows::holes`). ring_cases' fixtures cover the PMOS's double ring
on sky130A, both on gf180mcuD. *Rejected:* a deep n-well under the annulus (the
NMOS would stand in an isolated p-well, another device, which no rule asks for
and the descriptor has none of); a ring broken where the hole would close (no
ring, "A block states a guard ring around rows, ...").

**A gate's head holds two cuts at least, a second row of contacts below the
first where its gates' span holds one, its straps' pads reaching down for two
cuts between them, but on the nets that the block states keep single cuts whole
and at the heads that a statement names (two cuts by default decided by the
user, 2026-10-31; the second row below the first, the author's call, pending the
user's review).** The redundant cuts hold every connection to two cuts
(signoff.md, "The redundant cuts hold every connection to two cuts ..."), and
the user asked that the rows' heads draw two by default. A head (mos.rs,
`draw_head`) draws its contacts along its gates' span, as many as fit; where
they are one, a single gate's, it draws them two tall instead, the second row
below the first, the head's poly and its straps reaching down, and `strap_stack`
reaches each strap's pad down until the cuts between two straps are two
(sky130A's mcons, 0.53 um of `li` for two where two licons give 0.51 um), so
that the heads' tops, and so the rows' spacing from their diffusion, stay where
they were (`head_contact_top`). Down, not along the row: a single gate's
neighbours on other gates stand a gate's pitch away, where two contacts side by
side (0.83 um of poly on gf180mcuD) would push every group apart; two tall cost
the row one contact's pitch once, below its heads. A source's or a drain's
contacts are as many as its width holds, as before: a finger too narrow for two
is a size that the block chose, so the rows record each cut of its contacts and
of its strap stack up to "m1" that stands alone on its layer (`Sized`, the
cell's `sized_cuts`), as they do a butted tap's, a tap row's and a resistor's
head's, and the redundant cuts accept it by that size, without a statement (the
user's decision of 2026-12-06; signoff.md, "The redundant cuts hold every
connection to two cuts ..."). A head's count is the rows' choice, so its cuts
are no such record. On a net that the block states keeps single cuts whole (a
`single_cuts` statement without `at`), or at a head that a statement names by
its pin ("A head keeps one cut where a statement names it by its pin, ...",
below), a head keeps one cut: `place_rows` reads the statements made before it,
and a statement made after it places the rows again where they stood, as a
lowering that widens them does (draw/lowering.rs's `replaced`), so that a
diagram's or a script's statement reaches its rows. *Rejected:* two contacts
along the row (above); a head as it was, its single cut stated by every block
(the default would be the exception that the user's reason rules out); the rows
deciding by room alone (a row has no room to measure before the routing that it
serves).

**A head keeps one cut where a statement names it by its pin, apart from its
net: a diagram's `head_cuts = "one"` on a `gate` join, and a script's
parameters' `single_cuts` `at` naming the head's gate terminal's pin,
`<row>.<net>.gate.<i>` (the user's decision of 2026-12-06 and 2026-12-07).**
Before, a head dropped to one cut only on a net that the block stated whole,
which gives up the second cut at every via of that net too. The two are
independent choices. The StrongARM on gf180mcuD shows it: two inner gate joins
of `clkb` keep one cut at their vias (`cuts = "one"`), as the track has no room
along it for a second, while their heads keep two, as room below the row is
cheap. The user's principle: "I don't like incoherence, but it is also bad to
force a designer to break a guideline just because of API elegance." So the head
has its word, written on the join that lands on it, as a choice about one thing
is written on that thing (stick_format.md, "Stating a choice"), its only value
`"one"`, and `None` the rows' two, so that a formula states it for some
variants.

Either form is the layout's `single_cuts` at the head's pin, of the head's net.
The expansion writes a diagram's as it writes a join's `cuts = "one"`, once the
rows are placed, as only they name the pins, and stating it places the rows
again where they stood (`replaced`); the lowering is then given the pins as the
rows stand, as its graph names pins alone, and the heads stay out of the `at`
that it reads (draw/lowering.rs, `lowered_stated`), as a head is no via of the
routing. A script's parameters are stated before its rows, which draw the head
so from the start. `place_rows` is given every name of the statements' `at`
(`PlaceRequest.single_at`) and draws each that names one of its heads with one
cut: a row whose pins name one is drawn again with those heads, each by its net
and its place among the row's heads of that net, and a mirrored row's by each
half that draws it, a head joined across the axis by both, as the rows name a
row's pins only once it is drawn (native/transistor_rows.rs, `named_heads`;
building.rs, `build_mos_with`). The head is drawn as on a net stated whole: one
cut where its gates' span holds one, and as many as fit along it where that is
more, as gf180mcuD's heads over two gates of the crossings' quad hold two. The
cell records each cut of the head, its contacts' and its stack's up to "m1",
under the pin's name (`Geometry.named_cuts`, `NamedCut.head`), as the lowering
records a named via's, so that the redundant cuts take its single cuts as the
statement's, the item as any cut's, `clkb: contact`, which the exceptions file
pins by exact count (signoff.md, "The redundant cuts hold every connection to
two cuts ...").

A join takes whole heads, as a gate strap is a head, the poly of a run of
neighbouring gates on one net, and a part counts heads from the axis, so no join
takes part of one. A head across a mirrored row's axis, which both halves' last
gates on one net join, is in both halves, so that `gate(left(r), n)` and
`gate(right(r), n)` both land on it; it is stated whole, as it is one poly that
both halves draw alike, and every join that lands on it states the same, one
that states it beside one that doesn't refused at both, rather than either
taken. Refused besides: any value but `"one"` and `head_cuts` on any join but
`gate` (reading); on a net that `single_cuts` names, whose heads hold one cut
already, as `cuts` is refused there (`resolve`); a join whose image under a
symmetry statement doesn't say the same, as a via's `cuts` is compared, a
strap's gate join's among them, upright or a diode's (`resolve`, symmetry.rs); a
mirrored row's named head whose image across the axis, the head at the mirrored
place, keeps two cuts, as the halves are drawn alike and a script has no
symmetry statement to refuse it (the rows); a script's correspondence or image
that pairs two heads of which the statements keep one at one cut and not the
other, the head that `at` names or one on a net stated whole, by terminals at
them or vias that stand at those (the host's `correspondence` and `image`,
correspondences.rs, `heads_unalike`); and a head of another net than its
statement's, as the lowering refuses such a via (`finish`).

**Every pairing of heads is checked once, at the drawing step, on the heads that
the routing records as paired by what wrote it (draw/lowering.rs,
`heads_paired`; graph.proto's `HeadPairs`; the reviewer's requests of
2026-12-07).** Each authoring path records the pairs that it makes, in a list of
the graph's own, apart from the correspondences, so that a statement that pairs
no node of the routing, which makes no correspondence, as one that asks for
mirrored fill alone, still records its heads (the fifth review): a diagram's
expansion, of two sets of gate straps that a statement pairs, each gate strap
with the image set's at its mirror place as placed, whatever their parts, on the
rows' own lines as on tracks, from the sets that the statement pairs and not
from the joins that take them, as two rows whose gate wires leave unlike, and
are no images, still pair their gate straps (the fourth review); a script's
host, of the terminals that a `correspondence` or an `image` pairs, or the vias
that stand at those, the heads that they stand at. Two recorded heads whose
statements keep one at one cut and the other at two are refused, the message
naming the pairing, both heads and the statement behind each, or that none names
it or states its net whole. It is the guarantee: the recorded pairings are every
pairing of heads that the drawing holds, whatever made them, a diagram's
`mirror_x`, `mirror_y` and `half_turn` with their `within` and `about`, its
parts and crossings among them, and a script's `correspondence` and `image`; a
mirrored row's own axis the rows hold (above), and a mirrored placement of a
cell places one cell, drawn once by its own statements; distinct subcells or
placed blocks that a layout pairs are checked beside `heads_paired` from
`Expanded.cell_pin_pairs` (below). The routing records heads only where a
statement names a head (`at`), so that a layout that names none writes the graph
that it wrote before this check. The earlier refusals stay where their words are
better, at the join or the call where the text pairs two heads, but none of them
is the guarantee: two reviews found a pairing path that one skipped (a strap's
gate join; a `half_turn` about two sets, whose parts the text can't pair; a
script's `image`), and a check at each path would miss the next. *Rejected:* the
heads on each correspondence (a statement that pairs no node makes none, as the
lowering refuses a correspondence of no pairs, so its heads were dropped, as the
fifth review showed); a check at each place that pairs joins (each new pairing
path would need its own, as those found did); inferring pairs at the drawing
step from the graph, the nodes that stand at heads and the escapes that meet a
paired node from heads in mirrored directions (it paired heads that no statement
paired: a via on a track paired with itself under a half turn whose centre is
free across, its escapes meeting heads above and below that stand nowhere near
each other's images, refused a layout that names one of them, as the third
review showed); the centre, `about`, as a pair (it places the axis, and its two
terminals are images of each other only where a pair says so, as an image of a
junction about two gate terminals showed); comparing heads at mirror places on
the placed rows, whatever pairs them (a statement `within` some rows pairs
nothing outside them, which such a check would refuse or would need the
statements' scopes to skip).

**Paired pins of placed subcells and blocks are compared for their stated
single-cut choices in the placing layout's drawing step (`draw/cell_cuts.rs`),
from `Expanded.cell_pin_pairs`.** When a placing layout pairs pins of placed
subcells or child blocks—through a stick diagram's `mirror_x`, `mirror_y`, or
`half_turn`, or through a procedural script's `correspondence` or `image`—the
expansion or procedural host records each distinct paired cell-pin contact pair
on `Expanded.cell_pin_pairs` (`expansion.proto`, `CellPinPairs`), excluding
`about` (which places the axis alone). Stick expansion
(`stick/expansion/symmetry/pairs.rs`) captures pairs directly from
`Expander::pairs`'s existing `images(...)` matcher over placed-cell sets
(covering vias, same-metal joins, rails, `pass_through`, and node-less
statements), following the decision in [routing.md](routing.md) ("A contact's
image under a symmetry statement is the partner net's contact at its mirror
place ..."): a `(layer, x)` bucket with one candidate on each side pairs
directly; a stacked bucket pairs two candidates only when the statement's
vertical centre is rigidly known in placed coordinates—specifically, a
`half_turn` with a written `about` whose two contacts stand on those same two
rows (invariant under lowering's gap widening, and independent of row
bounds)—and `q`'s window is the unique exact vertical reflection of `p`'s about
that centre. It never pairs by order and never refuses differing bucket sizes;
every candidate left without a unique partner is listed in `Expanded.unpaired`
(noting why when the vertical centre is unknown at expansion, and that a written
`about` on those two rows gives it for `half_turn`). The procedural host
(`procedural/correspondences.rs`, `images.rs`) captures pairs of direct cell
terminals and vias chained via `via.at` to a cell terminal, and records the
subcell's full slash-separated path from the parameters' root on
`Expanded.subcell_path` (`procedural/plan.rs::own_path`).

`draw/lowering.rs::prepare()` runs `cell_cuts::check()` beside `heads_paired`,
before CP-SAT lowering, reading only the cells already available in
`Inputs.subcells` and `Inputs.children` (with no new proto fields on `Cell` or
`Graph`). For each paired pin, the check walks the pin's electrical connected
component inside its placed cell—sharing `finish/connectivity.rs::components`'s
spatial union-find over conductors and cuts across flattened `SubcellScope`s and
nested child-block `Placement`s, following port connections—and compares the
**stated** single-cut choices reaching that component across all three statement
kinds, keyed by `(scope_path, local_net)` so tied ports of one child block keep
their individual choices: whole-net statements (`single_cuts` with empty `at`,
keeping geometry-forced `sized_cuts` in connectivity while excluding them from
coverage classification so scopes whose only cuts on the component are sized
count as cut-free, dropping nested drawings that draw no non-sized cuts on the
component before classifying coverage while keeping the top scope, and comparing
the top-scope flag and the cut-layer multisets of covered and uncovered
cut-bearing drawings whenever coverage is partial), named gate heads
(`single_cuts.at` matching `NamedCut.head == true`, compared by cut-layer
multiset), and named routing vias (`single_cuts.at` matching
`NamedCut.head == false`, compared by cut-layer multiset). Two fast paths avoid
unnecessary work: two instances of the same cell at the same port and pin index
(such as `dac_comparator`'s `XP | XN`), and cells with no `single_cuts` anywhere
in their tree. Refusals name the pairing, both pins by their exact placed
contact names (preserving pin ordinals such as `.0`/`.1`), and each side's
choices in that layout's own authoring syntax—stick diagrams'
`single_cuts([...])`, `cuts = "one"`, and `head_cuts = "one"`, and procedural
layouts' `single_cuts { nets: [...], why: "..." }` and
`single_cuts { nets: [...], at: ["<path>/<item>"], why: "..." }` with the full
path from the parameters' root at any nesting depth—with copy-pasteable advice
computed from the multiset difference of cut-layer sets (naming only excess
items and lacking layers, and for procedural removal advising removing that
entry from `at`—or deleting the statement if it is its last `at` entry, since an
empty `at` states the net whole). Because paired pins are now checked where the
placing layout pairs them, the coarse subcell-level refusal
`procedural/checks.rs::exported_heads` is removed: an unpaired subcell's head on
an exported net may be named by its path without false refusal, while a paired
one is held alike to its partner.

*Known limit:* Comparing named heads and vias by cut-layer multiset assumes two
paired subcells' nets have matching cut structure. If two paired subcells differ
in structure so one has a via the other lacks, matching by count may be
impossible; the designer drops the single cut or does not pair those pins. This
is acceptable because the parent's pairing claims the two are mirror images;
there is no escape hatch.

*Rejected:* Carrying `cell_pin_pairs` on `Graph` instead of `Expanded` (`Graph`
is the lowering's input and is hashed and serialized into lowering requests,
whereas cell-pin pairings are checked before lowering and belong beside
`Expanded.unpaired`); comparing unstated solver outcomes (single-cut vias chosen
by the solver without `single_cuts`) or geometry-forced `sized_cuts` (it would
make a check about author statements depend on the solver's result; unstated
single cuts belong to redundant-cuts sign-off); adding an early call-site check
in the procedural host (the host runs before `Inputs.subcells` and
`Inputs.children` are loaded for the placing layout, would duplicate profile
extraction, and would diverge from stick diagrams, whereas `prepare()` already
runs before CP-SAT lowering); keeping `procedural/checks.rs::exported_heads` (it
falsely refused path-named heads on exported nets of unpaired subcells while
missing whole-net and via choices); inferring cell-pin pairs from geometry or
treating `about` as a pair (same reasons as `heads_paired` above).

The name is the head's gate terminal's pin, as `place_rows` names a row's pins,
`pair.inp.gate.1`: the row, the net, `gate`, and its place among the row's
terminals sorted by side, net and place across; in a script's parameters with a
subcell's path and `/` before it, as `at` names a subcell's via
(procedural_layouts.md, "Subcells"). It is the name that a script's `place_rows`
gives in its pins and its routing's `route_point` takes, that the expansion's
graph and the errors show, one per head; and `at` stays one list of what keeps
one cut in each drawing. A name of `at` is a head's or a via's, never both: a
script's via named as a head's pin, which a terminal named otherwise at the pin
leaves free, is refused by the host's checks after the run, once the rows are
placed and every via exists, whatever its `cuts` and wherever it was made,
before `place_rows` or as an image's copy, at the call that made it (checks.rs),
as a check at the via's word would miss the first and a check of the vias with
`cuts` the copies without; and the drawing step refuses a name of `at` that is
both a head's pin and a via of the graph, whatever wrote it (draw/lowering.rs,
`named_alike`), as a diagram's vias' names, `/` and `.via` among them, never
are. The records keep the two apart too: the cell marks a head's cuts
(`NamedCut.head`), and the redundant cuts cover a via's cut recorded under a
name of `at` that names a head with nothing, so that a via never takes a head's
waiver by its name. *Rejected:* `cuts` on a gate join covering its head too (the
StrongARM would lose head cuts that it doesn't need to lose, the user's call);
statements of nets whole alone, as before (a designer gives up every via's
second cut of a net to drop one head's); a statement in the diagram,
`single_cuts(at = [...])` naming heads (a choice about one thing is written on
that thing, and the diagram would name pins that only the placed rows know); a
head's name of its own, the row, the net and its place among its net's heads
(`pair.inp.0`, a second name for what the pins name) or its device's (`M1.g`,
which a head over several devices' gates hasn't); a field of the parameters'
`SingleCuts` for heads (a second list of what keeps one cut, which `at` already
holds, by each drawing's names); the heads' cuts in a record of their own
(`Geometry.head_cuts`, which every flatten and copy of the cell would carry,
where `named_cuts` already gives a cut the name that a statement names it by,
and `head` tells the advice a head from a via); and a mirrored row's named head
alone left unrefused (its halves would draw unalike).

**A matched device's contacts are enclosed by the PDK's figure on every side:
the rows draw a matched transistor's sources' and drains' straps and its heads'
pads around their contacts by it, and the resistors a matched resistor's heads';
a matched group's regions are as long as its straps need, an unmatched group's
in its row as an unmatched row's, and a matched strap wider than its region
reaches over the gate edges beside it, its own device's metal; a device whose
block states its least enclosures (`no_matched_enclosures`) is drawn as an
unmatched one; a row with a matched transistor keeps its heads and its groups
that don't share diffusion as far apart as those need, and as the pads of the
first vias on its straps need, which the lowering draws by the figure, at a
mirrored row's axis too; a matched resistor's head holds two such vias side by
side; a tap row's rail on a matched group's net is as tall as such a via's pad;
no other device's cuts are drawn otherwise (decided by the user, 2026-10-30,
proposals/done/signoff.md's decision 15 and its step 8c; the first vias' room
since commit 5e67809eb; the regions' lengths since proposals/done/pdk_rules.md's
G22; the gate edges, and that a block may decline the figure, by the user,
2026-11-06, the statement's form following single cuts').** GF180MCU's CO.6iii
asks for 0.12 um of metal around a contact "for minimum contact resistance
variation", and its Vn.3iii and Vn.4iii the same of a via, guidelines that the
sign-off check holds on matched devices' cuts, their contacts and every Via1 on
the Metal1 that joins them (signoff.md, "The matched cuts hold each matched
device's contacts ..."), and the user had the rows draw them there, so that the
blocks comply. The figure is the descriptor's (`Signoff.matched_cuts`,
`Tech.matched_enclosure`; pdks_and_tools.md, "A PDK's matched cuts are each
cut's conductors and the least metal around it, ..."), as the tap distance is,
so that the rows and the check hold to one rule; a matched device is a member of
any of its module's matched groups, or a device that carries a net that it
states resistance-critical (`intents.enclosed_as_matched`; schematics.md, "A
block states its resistance-critical nets, ..."), which the rows' request gives
`place_rows`, `place_frames` and `resistors` (the crate `rows_inputs`,
`mos.Group.matched`). In `mos_row`:

- a matched group's straps over its contacts, up to "m1", enclose the cuts below
  and above them by the figure on every side (`strap_stack`), on gf180mcuD m1
  0.46 um wide over a contact column, 50 nm past the diffusion's ends, and a
  head's pad 0.46 um tall, where they were 0.26 um; a region or a head that a
  matched group shares with another is matched too;
- the heads' contacts of a row with a matched group stand as far below the
  diffusion as a matched head's pad and a matched region's strap need
  (`_head_contact_top`), 0.165 um lower on gf180mcuD, so that each matched row
  is that much taller; heads of neighbouring groups on different gates keep
  their straps' spacing as well as poly's (`_head_spacing`); groups that don't
  share diffusion stand as far apart as their end regions' straps need
  (`_apart`), 50 nm more between two matched ones, and a mirrored row's halves
  likewise at the axis;
- a matched group's top strap, "m1", keeps its neighbours' straps away as if it
  were as wide as the pad of the first via that the routing lands on it, the
  via1 and the figure each side, 0.50 um on gf180mcuD (`Dimensions.room`, which
  `_apart` and a mirrored row's axis read), as the lowering draws that pad by
  the figure, wider than the 0.46 um strap (routing.md, "A matched device's
  first vias, ..."): the StrongARM's two `outp` collectors on neighbouring PMOS
  straps, 0.69 um apart, were 0.04 um short of their pads and Metal1's space;
  and a mirrored row's halves keep the Metal2 pads of those vias, 0.50 um, their
  space across the axis (`building::axis_clearance`), where a variant of the
  double tail's latch fell 0.05 um short;
- a tap row's rail on the net of a matched group's strap is no less tall than
  holds as many rows of a first via's cuts at the PDK's figure as of another
  via's at the layers' own enclosure (`native::tap_rows::rail_width`,
  `primitives.array_inset`), and no taller: 0.50 um on gf180mcuD where 0.38 um
  is the least that holds a via's pad, one row, and 1.02 um where a block states
  0.9 um (`tap(..., rail_width=...)`, the Miller OTA's), two rows, where a
  stated height that holds them already stays, as the lowering draws by the
  figure every via that the routing stands on a rail that it joins to a matched
  device's sources (routing.md, "A matched device's first vias, ..."): at 0.38
  um their pads, which the rail's window holds, didn't fit, and seven layouts
  didn't draw; at 0.9 um the Miller OTA's rail vias held one row of cuts where
  they had two, 0.206 mA a cut against the electromigration limit's 0.18 mA;
- a PDK that answers the hazard unchecked draws a matched group as any other
  (`Tech::holds_matched_cuts`), and one that doesn't answer it, or answers it by
  a deck, is an error, as the rows draw by the figure;
- a matched group's regions between gates are as long as its straps and their
  space need (`_matched_dimensions`), and its end regions' contacts stand as far
  from their gates as a shared region's do (`Dimensions.end`), so that an end
  region's strap keeps its space from the next region's across a short gate; an
  unmatched group's regions in the same row keep the length of an unmatched
  one's.

On sky130A, whose figure is li's over an mcon (TCONOVLP, since
proposals/done/pdk_rules.md's G22; pdks_and_tools.md), a matched region's li
strap is 0.41 um wide, an mcon and the figure each side, where it was 0.17 um,
and its mcons stand 0.12 um inside the strap's ends, so that a column holds
fewer of them; its m1 is as before. The regions between a matched group's gates
are then 0.43 um at the least length, 0.15 um, where they were 0.28 um, and as
before from a gate 0.3 um long; a strap wider than its region reaches over the
gates beside it, its own device's li, by up to 65 nm each side, from a gate 0.18
um long, which the matching test's no unrelated metal passes, as the nets are
the device's own, but which `same_metal(..., coverage="none")` refuses, so that
a sky130A block states it of such a group only where it declines the figure
there (`no_matched_enclosures`; none does). Its end regions were the first to
collide: at 0.15 um, the StrongARM's latch switches' end strap stood 0.095 um
from the next region's, under li's 0.17 um space, which `finish` found. Before
G22 every region of a row with a matched group took the matched length, the
unmatched groups' too: on sky130A the double tail's tail, eight fingers at the
least length in its input pair's row, would have made that cell 26.9 % larger
rather than 12.6 %. On gf180mcuD neither change moves a layout: a shared region
there, a contact and its space to the gate each side, 0.52 um, is longer than a
matched strap needs at the least length, so the matched and the unmatched
lengths are one, as are the end regions'.

The resistors (passives.py) enclose a matched resistor's head contacts likewise,
which costs the voltage divider no area, and widen a cut's pad to hold one at
the figure where it is narrower, as sky130A's li over a 0.19 um licon slot is,
which held its mcons 10 nm inside; and a row of resistors draws a matched
resistor's terminal's Metal1 as wide as two first vias side by side, each within
it by the figure, 1.02 um on gf180mcuD, wider than the 1 um strip
(native/passive_rows.rs, `resistor_row`; passives.py, `matched_heads`), as the
divider leaves each head by two vias for its electromigration limits, which 0.93
um held only at Metal1's own enclosure; at no area. What the rows' change cost
each gf180mcuD layout, and the placements that two blocks state for it, are
proposals/done/signoff.md's step 8c and blocks.md's entries of the preamplifier
and the StrongARM. *Rejected:* every cut by the descriptor's own enclosures
(decision 15: 8 of 25 layouts needed a picture edit, for every device's cuts,
where only matched ones' resistance varying is mismatch); on sky130A, a matched
strap's mcons on a pad past the diffusion's end, where its li could be wide, the
strap narrow over the diffusion (a new drawing, whose pads would meet their
neighbours' as the straps do, and which moves the mcons from the contacts that
they serve); every region of a matched row at the matched length (above: the
double tail's 26.9 %, for regions whose straps are unmatched); on sky130A, each
matched region at least as long as its strap, which keeps the li off the gates
(measured: the current mirror's layouts 10.1 % to 13.2 % larger than on main,
the fast OTA's 14.5 % and the StrongARM's 18.0 %, 209.4 um², over its 193.75 um²
ceiling, where letting the li reach over them cost those 2.6 % at most, and the
four tracks' threshold scan, which the li over its gates was suspected of,
failed so too); a matched strap drawn as wide as its first via's pad (more
Metal1 along every strap, where the room is needed beside the via alone, and the
pad encloses a via past the strap's ends, which a wider strap doesn't); one via
per matched resistor's head (its electromigration limits need two) and wider
strips (another resistance, which the divider's sweep chose); a rail as tall
only where a via that the routing joins to a matched device lands on it (the
rows don't know where the routing lands, and the rails that a matched net's
routing doesn't land on cost a grid step or two of height, which a tap's
`rail_width` can't lower past the pad); sources and drains alone, sparing the
heads (cheaper, but CO.6iii holds every contact; signoff.md's entry gives its
figures); the gate terminal's strap as wide as a matched head's pad (tried for
the StrongARM's notch: the notch was another pad's); each head at a height of
its own (heads of one row stand on one line, which the row's routing and its
neighbours' heads read); the head's contacts inset so that its pad stays over
the poly (fewer contacts for nothing that the spacing check doesn't keep).

**A row's taps hold it within its devices' tap distance by the module that the
sign-off check holds a finished cell to: each point of its diffusion to the
contacts of the nearest tap rows that reach it, around wells, within what the
PDK's rules allow at its space to an n-well.** The latch-up distance is a hazard
of the descriptor's catalogue (`Pdk.signoff.tap_distance`; pdks_and_tools.md, "A
PDK's tap distance is per device class, ..."), and the rows call the crate
`taps`, ledare/layout/rows/taps/taps.rs (signoff.md, "The tap distance is the
furthest point's, ..."), which the sign-off test holds the finished cell to, on
the rows as placed: the wells that `stacking` draws, the tap rows' contacts and
the NMOS rows' diffusion, n-type outside wells (rows/taps.rs's `drawing`). The
placement's `check_distances` (rows/taps.rs, which calls the crate's `limit`)
measures a transistor row from the nearest tap row that reaches it below it and
above it (`reaching`), alone, and for feasibility from both together where
neither holds it alone. Separately, a `Held`'s `actual` always measures the
nearest of both together, reusing that solve where it was needed for
feasibility, so the reported distance and point do not depend on the PDK's
limit. Descriptions retain this measurement without solving again; widening
keeps the existing single-tap or joint feasibility hold. As the tap rows span
the rows, a further one on one side holds no point nearer, so that is the
module's measure with every tap row of the rows, or more. It refuses a row whose
furthest point is beyond what `Tech.tap_distance` gives its class at its space
to an n-well, naming the point, the distance, what the PDK allows and that
space. As the gaps between the rows widen, the rows give the lowering what keeps
each transistor row within reach, measured with every gap at its least, at each
step of its limit (`Reach`, `Stepped`; "As a lowering spreads the rows, ...").
The rows hold themselves to their own taps and wells; a cell's other shapes
(another frame's well, a parent's taps) are the sign-off test's. A descriptor
that leaves the hazard unanswered, answers it by a deck or as unchecked, or
gives a class no rule is an error that names the hazard, as the rows draw their
taps by the figure and a deck gives them none. *Rejected:* the rows' own
measure, from the middle of the nearest tap row that reaches a row to the row's
far edge, as before step 5a (where taps stand on both sides it reads more than
the furthest point's distance to the nearer, which LU bounds: the Miller OTA's
middle PMOS row 10.19 um against 8.29; and the check would hold a cell to
another rule than the one the rows draw by); the least distance that any step
allows, whatever the space to an n-well, as 2a held them (15 um on gf180mcuD
wherever any rule has a step of it, where DF.13 and DF.14 allow 20 beyond 1 um);
no limit where the descriptor gives no figure, as `max_tap_distance_nm`'s 0 was,
"a PDK without a latch-up distance allows any", without a word (a descriptor
without the field, a third PDK's or a fixture's, drew taps anywhere); a deck's
answer that leaves the rows unchecked (they would place taps by nothing, and
only the deck would find the shortfall, at DRC); every tap row of the rows at
once, as the sign-off check takes every tap of a cell (a third search a row,
each with every contact, where the nearest on each side hold every point nearer;
with it, and a coarser bound in the module, the current DAC's layout took
seconds more, and framework tests that draw many timed out).

**As a lowering spreads the rows, a row's tap rows may move apart by what the
premise allows, less the module's tolerance, from the rows placed with every gap
at its least: L − t − d from one tap row, max(L − t − F, 2(L − t) − S) between
two, at each step of L that the space to an n-well reaches as they move apart, a
choice of the solve's.** rows/taps.rs's `limits` gives the lowering the rows
that keep each transistor row within its tap distance L as the gaps between them
widen (`Reach`), from the measures of the rows placed with every gap at its
least, as placement places them with no gap stated (`NativeRows.least`), which
no statement changes: d, the furthest point's distance from the one tap row that
holds it alone; or, where only the nearest tap rows either side hold it
together, F, the furthest point's distance from both together (the greatest,
over its points, of the nearer of the two), and S, the greatest sum of a point's
distances to each (the module's `widest_sum`). Each reach keeps the row's
distance, measured again, within L − t, t being the module's tolerance, by which
its measure may exceed the furthest point's distance, which each measure carries
beside its value (`Furthest`'s `tolerance`, the module's `TOLERANCE_NM`), so
that a reach reads t from the measure that it is derived from: the nearer tap
row's alone in L − t − d, and both together's in L − t − F and in 2(L − t) − S.
L is what the rules allow the row at its space to an n-well
(`Tech.tap_distance`), which only grows as the gaps widen, and a rule of several
steps allows more at a wider space, never less (`DescriptorTest` holds each
rule's steps so). So each step that a wider space reaches from the space at the
least placement is an option of the solve's (`Tech::tap_limits`, `Stepped`), one
choice for each row: its L's reach, from the tap rows that hold the row at the
least placement at that L, the nearer alone where it holds it there, the lower
of two as near, else the two either side together, a step at which neither holds
it no option; and every piece of n-type diffusion outside wells within the
rule's reach of the row at the least placement at least the step's space from
every n-well, each such space a difference of the offsets of the rows that set
the two's edges, the piece's own row's and the well's first or last row's
(rows/stacking.rs's `edged`), exact as the rows' x is fixed: a piece dx across
from a well stands √(s² − dx²) above or below it. The pieces within the reach at
the least placement include those within it wherever the rows stand further
apart, so a step asks its space of more pieces than the rules do, a conservative
rule written down so (routing.md, "The lowering's input, the IR and the
statements, ..."). The discovery and the room read what every option holds, no
space: the rows that every option's reach spans, from the highest lower row to
the lowest upper one, at most the largest of the options' slacks further apart
than at their least, which each option implies as no gap narrows below its
least. So the discovery reads no statement, and a step is what the rules allow
wherever its space holds, which the solve's choice holds exactly. On gf180mcuD,
whose LU.3 and LU.4 allow 15 µm under 1 µm of an n-well and DF.13 and DF.14 20
µm, 18 rows of four of the 59 layouts that proposals/done/lowering.md profiles
have a step, each to 20 µm, which their cells hold, and no layout moves. The
rule is derived from the premise that a point's distance to a tap row grows by
no more than the gaps between them widen. Widened by s1 below the row and s2
above it, a point is then at most min(dA + s1, dB + s2) from the two tap rows,
which is at most min(dA, dB) + s1 + s2 and at most (dA + dB + s1 + s2) / 2:
within L − t where s1 + s2 ≤ L − t − F, or where (S + s1 + s2) / 2 ≤ L − t. The
rows keep the premise. Placed again wider (draw/lowering.rs's `again`), each row
moves up whole by the gaps below it, its x kept, and rows/stacking.rs's `edged`
draws each run of rows in a well as one rectangle from edge to edge of the rows,
which stretches where a gap within the run widens. As no row of the other kind
stands between a row and a tap row that reaches it (rows/taps.rs's `reaching`),
no well stands between them, and a point's shortest path to the tap row's
contacts is a straight segment, outside every well or within the one rectangle
of both, which crosses each gap between them once and no other. A well that sent
a path across a widened gap and back, as one beside the row whose arm the path
climbs over does, would lengthen it by up to twice that gap's widening, a gap
that needn't be between the row and the tap row at all; the rows draw none
(rows/taps_tests.rs widens random gaps of rows in wells and outside them, and
layout/rows/taps/taps_test.py draws such a well). If the premise ever failed,
the rows placed again, which `check_distances` measures again, or the sign-off
test, which measures the finished cell, would find the row beyond its distance.
*Rejected:* the measures of the rows as placed, with their statements (a
statement changes what the discovery reads, and pinning a gap at its solved
value the tap row that holds a row: room_test's upper row, which the lower tap
row holds alone as placed, the upper holds with the gap below it pinned at its
solved 425 nm on gf180mcuD; and the preamplifier's `at_least(590)` on gf180mcuD
stood the n-well 1 µm from its quad's n-diffusion, which made its four reaches 5
µm longer at DF.14's 20 µm than at LU.4's 15 µm); the rows placed with every gap
at its least at the limit there alone (the preamplifier's quad, which its cell
stands 15.28 µm above the ground's tap, has 11.28 µm at LU.4's 15 µm: the
lowering refused the cell without the `at_least`, 0.285 µm short); the pieces
within the reach where the rows stand (each piece a disjunction, in reach or far
enough, where LU.3's and LU.4's 50 µm reach spans every block); the two tap rows
that hold a row together moving apart by L − F alone, as step 5a had them (up to
half what the premise allows: for a row midway between straight tap rows D
apart, L − D/2 against 2L − D; the low-offset OTA's routing at sky130A's 6 µm
needs its tap rows 10.29 µm apart, which L − F held to 9.63 µm, and 2L − S holds
to 12.0); reaches that leave out the module's tolerance (a lowering that takes
one whole places rows that the module, measuring them again, refuses: a row 8 µm
tall between tap rows 8 µm from it, placed again 2L − S further apart, measured
1 to 3 nm beyond 15 µm); a Reach from the row to its nearest tap row alone where
two hold it together (it would be broken as placed, so that a lowering found no
room).

**Rows draw the MOSFET classes whose `LayoutRules.mos_classes` entry the
descriptor supplies: `core` on both shipped PDKs, and gf180mcuD's `thick_oxide`,
its 6 V devices, under a band of Dualgate (proposals/done/mosfet_classes.md,
steps 1, 3 to 6).** `LayoutRules.mos_markers` and `LayoutRules.mos_classes` make
the drawable MOSFET classes a matter of descriptor data rather than a hardcoded
`"core"` check, shared by the rows' refusal (`tech::draws_mos_class_entry`) and
the rules ledger (`drawable_classes`). A class with markers is drawn at the
figures of its markers' view (`Tech::of_class`). A row is of one class; a frame
may hold rows of several, and a block mixes classes by rows within a frame, with
frames side by side or with cells at a seam. A class without an entry is refused
naming the PDK and its drawable classes: sky130A's `thick_oxide`, which needs
`hvi` and its figures, among them. gf180mcuD's frames of `thick_oxide` pass the
foundry's deck, the package's own and its guidelines deck, both LVS and
extraction, as first placed and after the lowering, beside a core frame or cell,
and with fill inside a band and beside it, of a mirrored block and of frames
each mirrored about its own axis; each band broken by moving or cutting it is
refused by `finish`'s check and the foundry's deck under the same rule
(ledare/tests/thick_oxide_test). A block that mixes the classes, a thick-oxide
transmission gate beside the core inverter that drives it, passes its spec
before and after layout and its sign-off, and each check whose figure varies by
class holds each class's devices to that class's figure
(ledare/tests/thick_oxide_specimen_test). Beside a core frame a thick-oxide
frame stands 0.3 um further off than a core frame would, NW.2b's 1.7 um between
their n-wells against 1.4; at a seam of cells, DF.16's 0.60 um from a core
cell's n-well to the thick-oxide diffusion and taps sets the gap. *Rejected:*
keeping `"core"` implicit in rows code and the ledger; the 6 V figures for every
device on gf180mcuD (area in every core block, and every golden).

**A marker's band reaches past each of its run's contributors by the marker's
enclosures and by what `finish` may add, its top and bottom edges are each set
by one outer row, and bounds between rows hold every contributor inside it
wherever the lowering places the rows (step 3 of
proposals/done/mosfet_classes.md).** Native placement assembles one rectangle of
each marker over a run after the frame's wells, implants and rings
(`native::marker_bands::assemble_marker_bands` for a single-class frame;
`native::mixed::mixed_bands` for runs in a mixed frame). Its contributors are
the run's shapes on the layers that its marker stands over, whether or not the
marker changes a figure of theirs:

- diffusion, with butted taps, and taps, a guard ring's tap columns and ring
  taps among them, by the diffusion enclosure (DV.6's 0.24 um);
- poly by the poly enclosure (DV.8's 0.4 um) and, up and down, by the end cap's
  growth that G13 may add beyond PL.4's least;
- the wells as drawn, a ring around a ring's n-well annulus among them, by
  nothing more.

The implants aren't contributors, as an implant's recorded edge can stand at the
midpoint between two rows. Across, the band spans all of its run's contributors
(plus horizontal enclosures). Up and down, each edge is its run's outer row's
place and a constant, so that the placement after a solve draws the same band.
The band is widened to its marker's least width about its contributors, rounded
outward to the grid, and sized up and down so that it spans that width with its
outer rows at their least distance. A contributor that follows another row is
held inside the band by a bound between the two rows. Placement checks each
bound and refuses a frame that breaks one, naming the row and the shape. It
raises no row. The lowering holds each bound as a constraint (routing.md, "A
band's contributors are held inside it by the lowering, ..."). On gf180mcuD's
thick-oxide fixtures every bound held with room: at least 605 nm in a plain
frame and one with a guard ring (`vss` to `nmos`, `pmos` to `vdd`), and at least
2,320 nm in a ring around a ring, whose n-well annulus a `Setter::Second` grows.
So no raise was added to the stacking. Two bands whose runs share a row
(coincident, nested or overlapping runs of different markers, as `{A}` beside
`{A, B}`) overlap by construction. Two bands of runs that share no row keep the
marker layer's own space (DV.2) or two marker layers' (`Tech::marker_space`). A
frame with a class with markers holds transistor and tap rows alone: a passive
row or a row of cells there is refused, and a child draws its own bands.
*Rejected:* a band's edge proven to be the outer rows' alone (an argument about
each PDK's enclosures and least widths, which a ring around a ring already
strains); a statement in the layout that names a frame's class or draws the
marker (the class is the schematic's, and a hand-drawn marker is found wrong by
DRC); merging two bands nearer than their marker's space, and passive rows and
rows of cells under a band (left for later).

**A band stands over each run of rows under its marker, and a row stands under
its class's markers, a tap row under those that its neighbours share
(proposals/done/mosfet_classes.md, "Step 6 design").** The rows of a frame form
units, top down: a ring that no other ring surrounds, with the ring inside it,
is one, and every other row one of its own. A transistor row stands under its
class's markers, a ring under its rows' class's, and a tap row outside rings
under the markers that the nearest transistor units above and below it share, or
those of its one neighbour: for a well's taps the nearest with a row in its own
connected well (`checking::row_markers`). A marker's runs are the longest
sequences of consecutive rows under it, each under one band of the marker, whose
contributors are its run's (`rows::runs`). A ring surrounds rows of one class,
and at least one row of transistors. Each row is drawn by its own view, two
neighbours keep each figure at the larger of their views', and a connected well
keeps the largest of its rows' views' figures, figure by figure, never the view
under the union of their markers, which can be smaller than the base where a
marker's figure is. A band's space from a shape or band outside its run, a well
span's enclosure of a row in it and two wells' space are bounds between two
rows: between neighbours part of their gap's least, beyond a neighbour raised by
the stacking and given whole in `Rows.beyond` where the leasts don't hold it
(routing.md, "A bound beyond a row's neighbour is the lowering's, ..."). A frame
of one class places byte for byte as before. gf180mcuD's mixed frames (taps
between the classes, thick, core and thick, a ring around the thick row, a mixed
frame between a core frame and a thick one, fill inside a band and beside it,
mirrored and not) pass the foundry's deck, the package's own and its guidelines
deck and both LVS; a core PMOS in the thick well, the band across the next core
row, the core rows moved towards the band and the band over the core inverter
are refused by `finish` and the deck, or by LVS (ledare/tests/mixed_frame_test).
The substrate's taps between a thick NMOS and a core one stand DV.3's 0.24 um
from the band, which sets their gap; two wells of a frame stand NW.2b's 1.7 um
apart; a mixed frame's core well stands 1.4 um from a core frame's, where one
view for the frame would ask 1.7. The specimen in one frame
(ledare/tests/thick_oxide_specimen_test's pass_gate_one_frame) is 5.52 by 17.38
um, 95.8 um2, against step 5's two frames' 6.50 by 10.90 um, 70.9 um2: it stacks
the inverter's rows above the gate's, where two frames stand them side by side.
The band's bound stands its `vss` taps 0.34 um further from the thick NMOS's
poly than the rules between the two rows ask; its row outside wells is the taps
of both NMOS, which add nothing beyond them. *Rejected:* a band over each
class's run (two bands of a marker edge to edge where a class of two markers
meets one of them); a tap row between two classes under one of their bands by a
rule of which neighbour wins (a rule of its own for every pair of classes); one
view for a mixed frame (the 6 V figures for its core rows, or less than the base
where a marker's figure is); a run's least span read from the frame's stack (a
raise from outside the run can narrow it); passive rows and rows of cells
outside the marked runs (bounds beyond a neighbour that the bands' were not
designed against).

**The rows of one connected well stand under the same markers with
`own_wells`.** Where two transistor units of one connected well (runs of rows in
wells, joined by a ring around a ring's annulus) differ in them, the rows'
checks refuse the later unit's row, naming both devices, their classes and the
markers, with "put a row outside wells between them, an NMOS row or a substrate
tap row, and give each well its taps", as two bulk nets in one run of wells are
refused (`checking::bodies`). A well tap row takes its markers from its well's
transistor units, so it agrees with them. *Rejected:* a well broken where its
rows' own-wells markers differ (a second way of ending a well beside the row
outside wells, and a tap row beside the break in either well by no rule that the
block states).

**Where the PDK keeps p+ implant off poly contacts, rows split that implant into
full-width bands around every row's gate contacts and keep only bands with
diffusion.** `MosRules.poly_contact_to_pplus_nm` gives the clearance (SKY130
licon.9, 0.11 um). `stacking::implants` cuts the run's rectangle across its full
width at each contact's clearance, its own rows' and its neighbours'; scraps
without diffusion are dropped. Each gap is at least a contact and two clearances
tall, on SKY130 0.39 um against psdm.2's 0.38 um, and there are no notches. The
heads' placement (`mos._head_contact_top`) and the rows' spacing
(`stacking::active_gap`) keep contacts clear of enclosed p-diffusion and p-taps,
so each remaining band still encloses its rows' diffusion. A PDK without the
rule keeps the run's rectangle. *Rejected:* holes or local cutbacks around
contacts (introduce notches and narrow implant necks); larger gaps between rows
with the run's implant left whole (cannot clear a run's own heads between two of
its rows).

**Where two neighbouring rows' implants meet half a grid step off the grid, the
n+ implant takes the half step.** The seam stands halfway between the edges that
the two implants must reach (`stacking::boundary`), and those edges stand an odd
number of grid steps apart often enough. A reflection top to bottom, or a half
turn, swaps which implant is below, so a seam that rounds up with n+ below has
an image that rounds down with n+ above. The two stand at each other's
reflection whatever the axis, with no statement of the symmetry: a stack that is
its own image has implants that are their own image, nested and scoped
symmetries included. Either choice stays between the two edges, so every
enclosure holds, and an on-grid seam doesn't move. *Rejected:* rounding every
seam down (a mirrored stack's seam and its image stand 5 nm off each other's
reflection: six implant shapes on the gf180mcuD mirror bank, three on
gf180mcuD's `one_frame` and three on the sky130A mirror bank); rounding toward
the axis of each span that a symmetry statement mirrors (leaves unmirrored
stacks as they were, but needs the spans carried from Stick's and procedural
layouts' statements through the declarations to the stacking, and leaves a span
nested off-centre in another 5 nm off the outer reflection); the half step to p+
(as good, but moves more layouts).

**The rows' placement is a package of its own, its stages modules of the Rust
crate `rows`, tested there and called from Python only where a caller outside
the crate needs one, and `place` on messages its entry.**
`//ledare/layout/rows:placement` places the rows in stages that pass plain data
on: `declarations` (the rows' declarations, `row` and `tap`, and their errors),
`checking` (the rows' own rules, which rows must keep to be placed at all),
`mirroring` (devices' and nets' images), `planning` (the rows bottom up, each
device's fingers split between its places and its groups turned to share
diffusion), `building` (each row's shapes in its own coordinates, a mirrored
row's halves `axis_clearance` from the axis where their diffusion doesn't meet),
`stacking` (the rows' y, implants and wells), `rings`, `taps` (the tap rows that
reach a row, and the latch-up distance once the rows are placed, by shared tap
geometry, ledare/layout/rows/taps/taps.rs), `instances` (a row of cells: the
cells that the children's own layouts drew, which the request carries, mirrored,
turned and side by side; routing.md, "A row of cells places the schematic's
instances ..."), `seams` (the spaces across a seam between two cells;
routing.md, "At a seam between two cells, ...") and `native` (the assembly: the
rows placed, their contacts and bounds, for `place_rows` and `place_frames`).
Each stage is the module of its name in the crate `rows` (rows/checking.rs,
...), which says what it relies on and guarantees, so that a change to one stage
needs only that module and what it names, and each uses only those of earlier
stages; its tests are the crate's, beside it (rows/planning_tests.rs, ...;
proposals/done/rows_in_rust.md). Python calls a stage through the extension
`_placement` only where a caller outside the crate needs it: declarations.py
checks the declarations and reads a row's pattern (rows/declarations.rs),
native.py places the rows (below), which checks them with
`checking::native_problems` inside Rust's `native::place`; sign-off draws again
what a cell records of the rows in Rust, its crate `signoff_cells` calling the
crate's `building::redrawn`, `building::shifted`, `rings::recorded` and
`stacking::least_gap` itself (signoff/cells/sources.rs); redrawing.py, their
Python wrappers, served only mos_test since step 15j deleted source_taps.py, and
deletion B removed redrawing.py, mos_test.py and native.py's `rules` cache, and
deletion E their unused `_placement` bindings; the stacking and the rows' taps
have no Python, as the placement calls them whole. native.py also holds the
transistor row as planned, `MosRow`, a value in both languages
(layout_library.md, "A value type's data may be in both languages, ..."), and
rows/testing.py the tests' seams (`place`, `place_frames`, `parse_row`). The
placement's entry is one function on messages,
`place(PlaceRequest) -> PlaceResult` (rows/placement.proto, which imports
declarations.proto and placed.proto, the lowering's rows): native.py's `request`
writes the declarations as given into a request, and `placed` reads its result
into a `NativeRows`, so that a placement crosses the extension once, and the
Stick front end calls it in Rust. The crate `rows_inputs` (rows/inputs.rs),
beside `rows`, derives the rest of the request from a layout's schematic module,
statements and rules (`request`: the rows' least figures, the matched devices,
the groups that ask for one current direction and the nets that keep single
cuts), and checks the rows' pairs against the schematic's symmetry
(`check_pairs`, "A row's axis mirrors the schematic's pairs"), on the circuit's
intents and symmetry, `circuit`'s copies of the Python's (schematics.md, "The
circuit's library is Python's and Rust's, ..."), and the statements' crate, so
that a program that places rows calls no Python
(proposals/done/procedural_layouts.md, step 2a). `rows:inputs` (inputs.py) calls
it through `_placement`, the module, the statements and the declarations as
their messages' bytes.

The crates, each a `rust_library` with its tests beside it:

- `rows` (rows/): the declarations' checks and patterns, the rows' checks and
  each stage, a row of cells among them, the assembly and `place`, the rows'
  problems in words (`messages::rendered`), and Python's words, the whitespace
  that `str.split()` splits at and a frame name's word characters (`text`);
- `rows_inputs` (rows/): the request's derivation and the rows' pairs' check, on
  `rows`, `circuit` and `statements`, a crate of its own so that `rows` depends
  on neither the circuit's library nor the statements';
- `placed` (rows/): what the placement and the lowering both read, the gaps,
  reaches and steps (placed.py), the frames' facing (facing.py) and a pin's
  landing window (rows/window.rs's `vertical_window`);
- `devices` (devices/): primitives, `mos` and `passives`;
- `taps` (rows/taps/): the tap distance;
- `tech`, `spacing`, `geometry` and `joined` (the layout package's): the rules
  from the PDK's descriptor, the spacing, geometry's algorithms over many
  rectangles, and the joined pieces (the old relaxed_rules.py's); and `figures`
  (ledare/pdk), the PDK's figures;
- `python_format`, `ledare_literals` and `mirrored`: Python's formats and
  divisions and Ledare's literals, a float and a quoted name, which the crates'
  words and floats follow, and `mirrored!`, by which `_core` lists its copies of
  value types' methods, the rows' placement's having gone with their Python
  (layout_library.md, "A value type's data may be in both languages, ...").

The two extensions are split as the Bazel targets are kept apart:
`ledare.layout._core` links `tech`, `figures`, `geometry`, `joined`, `spacing`,
`devices`, `taps` and `placed`, which sign-off calls through it and the
lowering's records and conversions may import, and the helpers that the lowering
shares with them, `statements`, `fingers`, `cut_connections`, `margins`,
`cornered` and `straight_runs`; the lowering's program links the crates that it
reads of these itself (proposals/done/lowering_in_rust.md, "Helpers outside the
package"); `ledare.layout.rows._placement` links `rows` and `rows_inputs`, with
its own copy of the crates that they read, `circuit` and `statements` among
them: the declarations' checks, the stages, `place`, the request's derivation
and the pairs' check, which the lowering's records and conversions don't import
(their library, `routing/lowering:lowering`, depends on no module of the rows
but rows:placed). No Rust value crosses between them.

What stays Python's:

- the calls of the crate that callers outside it need (above), as thin wrappers;
- the declarations' types, whose constructors take their source from the stack
  before they call the crate, so that an error stands at the call that wrote the
  row ("A row's declaration records the line of code that made it"), and a row
  of cells' (`Instances`), which checks the types of what it mirrors and turns
  before the crate checks the rest;
- `DeclarationError`, which raises the problems in the crate's words with the
  declarations placed ("Native placement's problems are plain data, ...");
- `NativeRows`, Python's values read from `Placed`, which the checks and the
  tests read and replace;
- inputs.py's wrappers of `rows_inputs`: `place`, and `least_rows`,
  `with_least_rows` and `matched`: until step 17, `Layout.state` called
  `least_rows` and `Snapshot.state` called `with_least_rows` for the rules that
  the statements keep, and sign-off's tests call `matched` for the devices
  enclosed as matched.

These were the rows engine's stages, whose routing was a library beside them, so
deleting it left placement, and what it draws, as it was: every block's golden
is unchanged. *Rejected:* one module (a change to one stage meant reading the
rest to find what it relied on); the modules in the layout package's `cells`
library (what placement needs would be hidden among what the cells need, and its
tests would be the layout package's); flat `rows_*.py` modules beside
`layout.py` (nothing would set placement's internals apart from the layout
package's modules); a class per stage (the stages are functions of plain data,
and objects would add state to follow without hiding any); the tap checks in
`planning` (it would need the PDK's rules and the drawn rows for them alone);
one extension (the lowering would carry the placement); the stages crossing the
extension one by one (each row converted at each crossing, where the message
crosses once); the request's inputs and the pairs' check in Python, as they were
until proposals/done/procedural_layouts.md's step 2a (a program that places rows
without Python, a procedural layout's host or Stick's rows step, would need them
again in Rust, two to keep alike; they were Python's while the circuit's
symmetry was Python's alone, which the procedural schematics' step 7c copied
into Rust, held to it by the circuit's parity test); the derivation and the
check in the crate `rows` (the placement would carry the circuit's library and
the statements'); each stage's Python module kept as wrappers of the crate for
Python's tests, as the port left them (modules that only tests called, and tests
of the crate that reached it through the extension, where the crate's own tests
test it beside it); the request's inputs and the pairs' check in layout.py
(`Layout` would hold what the placement reads, apart from it).

**A row's declaration records the line of code that made it.** Each row (`Taps`,
`Transistors`, the passive rows, `Resistors` and `Capacitors`, and a row of
cells, `Instances`) has a `source`: the file and line of the call that made it
("ota_layout.py:31"), from the first frame whose module isn't in the rows
package, so that a helper that returns rows names its own line; a stick
diagram's rows have the diagram's line ("mirror_bank.stk:12"), which Stick's
expansion writes. A source stays out of equality. `source` is keyword-only,
declared once on a private base class whose `__post_init__` sets it, so that an
argument too many isn't taken for a source. `row` refuses at once, after its
line, a string that isn't a row (a second `|`, sides of different lengths, no
names, several lines, `tap ...` or `#`), a turning that is none of "up" and
"down", and dummies that aren't a whole number from 0: a `DeclarationError`,
which `Layout.place_rows` and `place_frames` turned into a `LayoutError` that
named the block until step 17. `resistors` and `Capacitors` refuse after theirs
(a `RowsError`), and so do the placement and the pairs' check of a passive row,
as of a row of transistors: until proposals/done/procedural_layouts.md's step
2a, a passive row had no source, and its refusals named it by its declaration
alone. What a declaration refuses, its pattern and its code are the rows'
crate's (rows/declarations.rs), which the constructors call after taking their
source from the stack, and which the Stick front end checks a diagram's rows
with. A gap that a statement states carries the statement's place too
(`StatedGap.source`), the file and line of a diagram's `exact_gap` or
`least_gap`, which the front end writes as it writes a row's source, of a
subcell's derived source in its def's declarations (`ringed:47`), so that a
note's edit leaves them the same bytes. A frame's gap that the placement
refuses, one below 0 or none, or at least a length below 0, stands after its
statement where one states it, refused before the rows are placed
(rows/messages.rs, `declared`; a gap at least a length below 0 alike where
Python's placement decodes it first, rows/from_message.py's `_gap`), and else
after the source of the row above it, which names the row and the gap
(`the gap below tap("s", ...) is -1`); a gap between frames alike. A Python
layout's own `place_rows` and `place_frames` stated no sources, and a stick
diagram's reach the drawing program as its meets do, in the declarations'
message: it reads them from `StatedGap.source` and keeps them in its rows' state
(draw_state.rs's `Rows.gap_sources`) when it places the rows again, as Python's
`inputs.place` takes them (`gap_sources`), so that its request is the build's
step's, byte for byte. *Rejected:* rows named only by their content (the line is
cheap and says where to change the layout); `source` as each declaration's last
positional field (an argument too many would be taken for it); a gap's refusal
with no place (a subcell's named no line of the text); a gap's source carried by
Python's gap values (every layout's call takes them, and none but a diagram's
has a source); the statement's text range in the declarations (a row's source is
a file and a line, and the declarations' bytes would move with a column); a
passive row's place found by a procedural layout's host alone, from a problem's
path (a passive row's refusals carry no path, and a source on the declaration
serves Python's and Stick's errors too).

**A step that reads a declarations message whole reads it as
`Layout.place_declarations` read it, through rows/from_message.rs: each value of
the type that Python took, an unset one its default, refused otherwise in
rows/from_message.py's words and order.** The rows step (rows/placing.rs) reads
Stick's front end's message so before it places the rows, and so does the
drawing program (proposals/done/layout_in_rust.md, step 6), by the same crate
(`rows_placing`, draw/draw_rows.rs), before it places them again. Its order is
from_message.py's: the gaps between the frames first; then one frame of no name,
`place_rows`'s, its rows each read and then made by its constructor's checks,
and its gaps; or each frame's rows, gaps and frame, then the alignment. It gives
the message back as Python's declarations wrote it into the placement's request,
the same bytes: dummies 0, butted False and contact rows 1 where unset, a
resistor's flipped names a tuple with its names, an alignment's list a tuple;
the declarations, their frames, rows, values and gaps written again of their
known fields, a field that the schema doesn't know left out, and the meets and
fill groups copied whole, as Python copied them, and the line-ups too, which no
Python holds (routing.md, "A `line_up` places its `b` row, ..."). A
declaration's source given as "" is none, in both readers, where Python's
constructor put its caller's line, one of Ledare's own, in its place. The
crate's own reading of a message took values that only a message can hold
otherwise than Python did: it placed `butted` of an int and gaps between frames
of one frame, which the drawing step then refused; refused an unset
`contact_rows`, which Python took as 1; and refused the rest in other words
(rows/from_message_test.py holds the rows step to `place_declarations` on each,
its request byte for byte). A layout's own `place_rows` and the script host
aren't read so: they give Python's or the host's declarations, whose values were
typed as they were made, the host's at each word's call. *Rejected:* the crate's
own reading for every step (the checks of from_message.py, which step 8 deletes,
would be lost, and the rows step would place what the drawing refused); a reader
of the drawing program's own (two readers in Rust, the rows step still placing
what the drawing refuses); the checks in `rows::messages::place` (a layout's own
`place_rows`, whose values Python typed, would be refused in the reader's words,
not its constructors').

**Native placement's problems are plain data, which the rows' crate says in
words and `DeclarationError` raises.** The rows' checks
(`checking::native_problems`) return `Problem`s, a row's path, what is wrong and
what would be valid, plain data that checks in another language could return
too. `rows::messages::rendered` says each on a line, which
`DeclarationError.invalid_native` raises, as "{source}: {row}: {wrong};
{valid}", without the source if the row has none and without "; {valid}" if
`valid` is empty, then an empty line, a line `Rows:` and the rows as
`place_rows` takes them, passive rows included, numbering its problems' paths
among them, and naming a problem of them all `place_rows(...)`'s. A path names a
row (`rows[2]`, or "" for the rows); one that names none, such as a path into a
row (`rows[2].sd`), is printed as it is, without a source. In `place_frames`, a
frame's rows are numbered within it, as its `frame(...)` lists them
(`frames[1].rows[2]`), after a line `Rows of frame('core', ...):`, and a problem
of them all is the frame's (`frames[1]`), named `frame('core', ...)`, so that a
path finds the row in the call as written: numbered across all the frames, a row
would be found by counting the frames before its own. The placement's result
carries them so (placement.proto's `Problems`: each problem with its path among
its frame's rows of transistors and taps, the source of the row that it names,
and the frame's name and index; or, when more than one frame of `place_frames`
fails together, each affected frame's own in `Problems.frames`, which `rendered`
lists in frame order after the problem lines), and native.py has the crate say
them with the declarations that it placed (`rendered`, and `numbered`, the
problems with their paths among all the frame's rows, which
`DeclarationError.problems` holds), as a program in Rust that places rows says
them with its own; an error that is no problem of the rows' own comes back as
the class that Python raised it of and its words (`Failure`). Planned
finger-width refusals (for fingers narrower than `tech.width("diff")`, checked
after declaration validation, planning, and `check_butted_row`; missing contact
or butted rule lookup errors propagate immediately) are carried as these same
structured `Problem`s rather than pre-formatted text. *Rejected:* checks that
format their own messages (each would need the rows' sources and their listing);
numbering the problems among the rows of transistors and taps only (the numbers
would skip the passive rows); the result carrying the rendered words (another
caller's rows would be written as Python writes them); rendering them in Python,
as `DeclarationError` did until proposals/done/procedural_layouts.md's step 2a
(a program that places rows without Python would write them again).

**The placement computes as another language can, to the bit: lengths and their
comparisons in integers where they are whole nm, and the tap distance in floats
of IEEE's correctly rounded operations, in an order that the code states.** The
placement is ported to Rust and held to Python's answers
([proposals/done/rows_in_rust.md](../../proposals/done/rows_in_rust.md),
"Exactness"), so its Python uses only what Rust computes alike. A distance
compared with a length compares squares (`Rect.squared_distance`), exact at any
length, where the float's square root rounds to a length that it is short of
from 2^26 nm (67 mm, spacing_tests.rs); a ceiling square root is `math.isqrt`
and a correction; a ratio that a search ranks is a whole number over a
denominator that the search shares (rows/planning.rs's `scale`), not a
`Fraction`. The tap distance (rows/taps/taps.py, computed by taps.rs) sums
lengths that are no whole nm: a length is the square root of the sum of the
squares, as is `Rect.distance`; no array of floats is summed in an order that a
library chooses, as NumPy's was; a selection orders its ties by index, as
Dijkstra's queue does; and the whole nm that the rows take of a distance is its
floor. The rows' words quote a str as Ledare's literal (layout_library.md,
"Ledare writes floats and names as literals of its own, ..."), and the crate
splits a row's string at `str.split`'s whitespace, as Python does (by tables of
the hermetic interpreter's Unicode that placement_extension_test holds to it
over every character), while reading a frame's name after its leading ASCII
letter or `_` by Rust's `char::is_alphanumeric() || '_'` rather than CPython
3.12's frozen Unicode 15.0.0 `\w` table (so no frame name accepted before is
refused apart from Unicode-version deltas, without carrying a CPython character
table); and a row's widths are passed sorted and unique (`building::Widths::of`)
for gate-head clearance and as the low-level contact guard, while placement
(`native::place` and `native::place_frames`) validates and plans every frame
first (running `mos::check_butted_row` before width aggregation) and then checks
every planned transistor row's finger widths via `mos::narrow_fingers`
(propagating missing contact/butted rule lookup errors immediately while
returning `NarrowFinger` items for fingers narrower than `tech.width("diff")`
and admitting narrow widths `>= tech.width("diff")` that flare to
`region_pad_height`), refusing once with structured `Problem`s for every
offending device across all rows and frames in deterministic order (frame order,
row order, left-to-right first-appearance order within each row, upgraded to the
strictest limit when a device appears more than once in a row), rather than
stopping at the narrowest width inside `mos::contact_column` without naming the
row or device. *Rejected:* `math.hypot` and `np.hypot` (libm's and Python's own
algorithms, which round otherwise); `** 0.5` (libm's pow, which needn't round
correctly); `Fraction` (no such type in Rust's standard library);
`np.argpartition` (its ties fall as its algorithm leaves them).

**The placement moves no row or frame further than 2^53 nm from its origin, and
refuses a gap or a rail that would, so that its sums of a declaration's lengths
stay within 64 bits and none ends in a panic.** The rows' crate is built with
overflow checks, so that a length past what its ints hold panics rather than
wraps; but a declaration's gaps, rails' heights and taps' rows of contacts have
no upper bound, whether a script, a diagram or Python states them, and a gap
near 64 bits panicked in the stacking (proposals/done/procedural_layouts.md's
step 3b, its review). `stacking::REACH`, 2^53 nm, far beyond any layout, bounds
each row's and each frame's offset, which the stacking and the frames' placement
compute exactly (`stacking::reached`), and each row's top, a `RowsError` past
it; a rail stated taller is refused at its declaration, and a tap whose rows of
contacts span more, in the tap's words. The stages after the stacking add a few
coordinates of the placed rows, so the bound keeps them within 64 bits.
*Rejected:* checked arithmetic at every sum of every stage (thousands of sums,
whose inputs the reach bounds); catching the panic (an overflow would read as a
fault of Ledare's, at no declaration).

**A row's dummies are a statement of its declaration: fingers at its outer ends,
tied to its bulk, which the layout reports for LVS and the checks.** The
matching test's dummies rule asks that every finger of a moderate or precise
group have a gate beside it on both sides.
`row("M4 M4 | M4 M4", name="mirror", sd="up", dummies=n)` puts n dummy fingers
at each outer end of the row's diffusion, each half's outer end in a mirrored
row, so that the halves stay mirror images, and `row` refuses at once, with its
line, dummies that aren't a whole number from 0 (proposals/done/matching.md,
step 6). Placement never adds any: choosing them from a group's level would
change every block drawn from such rows, a decision of its own, with
measurements across blocks. Zero is what every row meant before dummies were
stated.

The library's rule: a dummy is a finger of the end finger's width and length, so
that the end gate has a poly neighbour of its own length and its diffusion runs
on, sharing the end finger's outer region; its sources and drains are on that
region's net, so that it conducts nothing; and its gate is on the row's bulk, so
that it is off. The region it shares with the end finger is sized as between any
two neighbouring groups on different gates, since their gates are on different
nets and their heads apart: the row's pitch, as between a group's own gates,
where the heads allow it, and longer where a head reaches past the gates it
joins (a head is a contact and its enclosure, 330 nm long on sky130A, against a
single 150 nm gate). So the dummy is at the row's pitch on gf180mcuD and on
sky130A for gates of 300 nm and more, the mirror bank's 8 µm units among them,
but at sky130A's 150 nm, where a head reaches 90 nm past a single gate, it is
300 nm from an end group of two fingers or more and 390 nm from one of a single
finger, against the row's 280 nm (two dummies, whose head spans both, are 280
and 300 nm from them). Its own regions get no terminal: a strap on `m1` across
the tops of their pads joins them to the shared region's. Where a row ends on
its bulk, as the mirror bank's units' sources do, every terminal of the dummy is
on the bulk, and its head is tied where it is, on `m1` round the row's end below
the diffusion to its outermost region: the dummy needs nothing routed and adds
no terminal to the row. Where a row ends on another net (an input pair's tail, a
load's output) the dummy's gate is a terminal on the bulk, which the routing
joins to the bulk as it joins a gate; the dummy loads the net with its junctions
and its gate's overlap. A row with dummies prefers to end on its bulk: of the
flips that share diffusion as often, counting the axis as shared wherever the
net there is its own image (and so its image's), the one with the most outer
ends on the bulk. Without that the mirror bank's rows ended on their outputs'
drains, as the flips' preference for a source at the axis put the units' sources
there, and every dummy's gate needed routing. So a row may end on its bulk only
because it has dummies, and its terminals then differ from what they are without
them (the mirror bank's top row ends on `outd` without dummies and on `vss` with
them). Rows without dummies keep the old preference.

The layout reports the dummies, as the schematic doesn't have them: the rows
give them (`NativeRows.dummies`, those of one size on one set of nets as one
MOSFET with their fingers added up), `finish` names them `dummy1`, `dummy2`,
..., skipping the module's devices' and instances' names, and the cell keeps
them (`Cell.dummies`, cell.proto's `repeated Device dummies = 4` in `Geometry`),
so that a placed block's dummies come with its cell, from a cache too. LVS
compares the layout with the circuit as drawn: the schematic's netlist with each
cell's dummies added to its module's subcircuit (`reference_netlist.netlist` in
a test's process), which `ledare_block`'s layout writes from the cell, of the
circuit as drawn that its drawing writes beside the cell as data
(`<block>_<pdk>_cells.binpb`). LVS then checks the dummies as it checks every
device, by their connections and sizes, in the netlist that Magic extracts,
which stays as extracted; it needs nothing of the PDKs' netgen setups; and
post-layout simulation has the dummies from extraction, as what they are,
devices that stay off and load the nets they share. The extraction's names check
takes an extracted device on a reported dummy's nets as that dummy, through the
instances' connections in a placed block, and reports a dummy that isn't
extracted and a device that is "no schematic device or dummy". The fingers'
recognition takes a channel that the cell records as a dummy's as a finger of
the reported dummy on its nets (`Finger.dummy`), dummies on one set of nets told
apart by their size, implant and class, and checks each dummy's count as it
checks a device's; the matching test's dummies rule counts their gates as
neighbours, its diffusion lengths their diffusion, and compactness lets them
into an array as it does the schematic's. The places of a block's fingers for
simulations under a gradient (`ledare/spec/dut/places/places.rs`) leave dummies
out: the schematic has none to shift before layout, and after it the device in a
dummy's channel must be that dummy, on its nets, and stays as it is, off.
`finish` checks them from the drawn cell (`techniques::undummied`): each row of
transistors has as many at each outer end of its band as its declaration states,
none where it states none: the outermost fingers, their gates on the row's bulk,
their diffusion of one net, the innermost sharing it with the next finger in,
which is the end device's, with its gate and its source and drain.

Dummies at a row's ends don't reach every diffusion end that the rule finds: at
an axis where the halves' nets differ (the StrongARM's NMOS latch, a quad of a
finger a place), and beside a neighbour of another width (the double tail's pair
beside its tail), which a `~` between them doesn't change for the wider, whose
diffusion the rule takes to end at the step. A block lists those in its
`known_violations`, under `matching` (`M3+M4: end_dummies`). And dummies cost
area: with a dummy at each end of every row (a scratch probe on the blocks'
parameters, under the rows engine), the current mirror's row, which ends on
`vss`, met the dummies rule and brought its diffusion lengths from 68 to 30 %
apart on SKY130 (−5.8 % to −1.5 % of the ratio, by proposals/done/matching.md's
measure), but its cell was 31 % larger, past its area limit of a quarter more,
and other blocks' cells were 3.3 to 51 % larger. Each is a trade-off for a sweep
after layout, which the blocks' `known_violations` say. *Rejected:* a dummy
whose head is off its gate's centre, on the side away from the end finger, or
above the diffusion, so that the region it shares is always the row's pitch
(off-centre, it gains 20 nm beside an end group of two fingers or more on
sky130A at 150 nm, and leaves 300 nm beside one of a single finger, whose own
head reaches towards the dummy; above the diffusion, it sits among the sources'
and drains' straps, a geometry that no row has had through DRC; and the
difference is that between any two groups on different gates in the same rows);
a dummy's gate on its own sources' and drains' net, so that every dummy is tied
where it is (on another net than the bulk its gate would load that net with its
channel's capacitance to the bulk, and the matching test, as practitioners,
takes a dummy to be off by its gate on the bulk); a dummy's outer region on the
bulk, as the field ties a dummy that stands apart (beside a region on another
net, it would be an off transistor from that net to the bulk, leaking, more so
when hot, and a terminal of the bulk on the row's other side); its outer region
left without contacts (a net of one terminal, which LVS and the names check
flag, and a node that charges); every dummy's gate routed (the in-place ties
need nothing routed and give the same results); dummies shorter than the end
finger (less area, 1 µm dummies making the mirror bank's array 20 % narrower,
but a gate pitch and a diffusion's stress that differ from the row's, its end
units' outer fingers having 2.0 rather than 9.0 µm of diffusion beyond their
gates; a later option, as the field draws dummies like the devices beside them);
naming a dummy by the device beside it (two ends of different devices on one set
of nets would be two names for parallel devices); the dummies in the schematic
(a part and a parameter that only the layout needs, simulated before layout);
netgen told to ignore them (its setups are the PDKs', for every block; ignoring
devices whose terminals are all on one net would leave out those at a row that
ends on another net, and hide a device drawn there by mistake); removing them
from the extracted netlist before LVS (LVS would no longer compare what Magic
extracted, and post-layout simulation would need its own netlist); marking them
in the GDS (neither Magic nor netgen reads such a mark, and the cell's data is
where Ledare keeps what a layout drew); reporting them only in `Layout.drawn` (a
placed block comes from a cache as a cell, and a parent's LVS needs its
children's dummies).

**A row draws the pad of a source's or drain's contact that nothing takes at its
layer's least area, where it is under it, within its region of diffusion, told
which nets nothing takes by the drawing program, which reads the routing's
graph; it may refuse a row that it can't draw so, but never draws metal nearer
than the rules allow.** A contact's top strap, m1, is a pad over its contacts
that the routing runs on into a strap or a rail, which gives it the least area
(devices/mos.rs's `strap_stack`), so a contact that no wire, rail or strap takes
kept a pad of one contact, under it at the rows' usual enclosure, on fingers
narrower than hold two (0.83 um on gf180mcuD, 0.63 um on sky130A), as a NAND's
inner node does, which `finish` refuses (layout_library.md, "Every piece of a
finished cell's merged routing metal holds its layer's least area, ..."), and
which downstream blocks gave a track of their own.

The line that it holds: it is unsound to draw metal nearer than the rules allow,
to pass a piece that the decks fail in a layout that Ledare can draw, or to
change a layout whose contacts are taken; it is incomplete, and allowed, to
refuse a row that a cleverer search could draw, at the row's line, with the way
out of a wire of the contact's own, the code, this decision and the guides
claiming no more than the code does.

The drawing program reads the expansion's graph once it has placed the rows. A
contact is taken where a pin of the graph names it (`Pin.source`) and the graph
draws metal at that pin: a segment that ends at it, a via that stands at it or
an access that leaves it; an export that names a contact alone draws none, its
pin the contact's own window (lowering.md), so the contact is untaken. A row's
net whose source and drain contacts none is taken, of which one's m1, merged
with the rows' own, is under the least, is untaken (draw/draw_rows.rs,
`small_untaken`, which measures the metal of untaken contacts alone, each window
through a spatial index of the rows' metal: 100,000 contacts against 100,000
rectangles of m1, all taken, took 0.23 s in a test's unoptimized build, where
measuring every contact first took 70 s; 16,000 rows' untaken contacts on one
net 0.13 s, where an index by net alone took 0.82 s). Where there is one, the
program places the rows again, once, with them by row in the request
(`PlaceRequest.untaken`), which every placement of them again carries, and keeps
that request among those that placed its rows again, so that a drawer that
places them again by the last (`--placed-again`) places what it drew on; a
layout whose contacts are taken, or whose pads hold their area, is placed and
drawn as before, byte for byte, as every block's golden holds.

`mos_row` grows each such pad (`untaken_pads`), but a region's that only dummies
own, whose terminal the row drops and whose pad a strap joins to the shared
region's, and a pad that some of its own net's metal of the row touches. Its
region is the rectangle of its net's diffusion that holds the pad's middle: at a
`~` step, the side that the pad stands on, as the region's other side, of the
other width, is no rectangle of it; the search stays within the box of that
rectangle and the pad (for a flared narrow region only, where neither `base` nor
`pad` alone holds gf180mcuD's `M1.3` minimum area, `mos_row` supplies the flared
region's bounding box `Rect(x0, 0, x1, pad_h)` while straight regions and
straight `~` steps keep the single-rectangle lookup unchanged). It tries the pad
grown along its fingers alone first, at its own width, which narrows no lane
beside it where a neighbour's access lands; then rectangles there that hold the
pad and the area (`untaken_pad`): by height, from the pad's own up; at each, of
the least width that grows the pad alike on both sides, then of the least at
all; at each place, its middle nearest the pad's first. A rectangle keeps its
space where it stands Ledare's drawn space from each of the half row's other
shapes of its layer on other nets, the pads that grew before it as they grew
among them, as the rows draw all of their metal at it (layout_library.md, "The
layout draws two nets' metal at Ledare's relaxed space, ...", which a block's
`allow_min_space` changes for the rows' poly and diffusion alone, never their
metal); and the layer's space from its own net's, which it doesn't touch, so
that it leaves no notch and no neck with them (`keeps`). That test holds of
every rectangle within one that it holds of, so that the search finds a pad
wherever the box holds one that keeps it; it doesn't search a step's whole
region, nor beyond the box. The first that it finds is the first in that order:
the centre is preferred within each size that it tries, not across them, so the
pad grown along stands off its centre where its region allows that and a centred
pad grown across would keep its space too. The search reads nothing but the pad,
the box, the area, the rules' figures and the half row's other shapes, and a
mirrored row draws each half as a half of its own, of its own nets, and mirrors
the right one; so two halves that give the search the same of each, and the same
untaken nets, draw mirror images, off the pad's centre too. Halves that differ
in any of them may draw pads that differ: where a join takes a net in one half
alone, only its image's pad may grow (untaken_one_side.stk's narrow fingers draw
0.26 by 0.34 um beside 0.43 by 0.34 um on gf180mcuD, 0.26 by 0.29 um beside 0.26
by 0.32 um on sky130A), and where one side's contacts are enclosed otherwise, as
a resistance-critical net's are, the pads differ as drawn, before any grows.
Each pad is held to the pads that grew before it as they grew, found through the
index of the row's metal as first drawn by a query that reaches as much further
as any pad has grown; so where one pad grows far, each after it reads more of
the row, and the growth is quadratic in the untaken pads of one row at worst. A
test's unoptimized build drew a row of 2,047 untaken pads in 50 ms on gf180mcuD
and 53 ms on sky130A, against 32 and 36 ms without the growth, where scanning
every grown pad for each candidate took 226 ms on gf180mcuD (the review's probe;
its 511 pads took 22 ms); those pads grow little, so each query reads its
neighbours alone. A row holds a handful, so no index of the grown pads is kept.
The rows then hold the whole assembled row, both halves of a mirrored one, to
the same spaces: each untaken net's m1 against every other net's at the drawn
space and its own net's that it doesn't touch at the layer's space
(rows/native/transistor_rows.rs, `untaken_room`, through a spatial index), as a
half's search can't see across its axis; and its pieces to the least area. A pad
grows covering no gate, so no matched group's coverage and no `same_metal`
statement changes, and within the row's extent. Beyond the row, nothing fixed
stands nearer than before: the gaps between native rows are found of their
shapes, each layer's space raised by the wide metal's among them by each shape's
short side (rows/stacking.rs, `rules_gap` and `wide_space`), so other rows keep
the rules from it; and the lowering's proof reads it as a shape drawn before the
routing, against every route, at the wide metal's space too (routing.md, "An
order keeps a shape's wide-metal space ..."). No m1 of a row of transistors is
wide: its widest, a butted tap's on both PDKs, is 830 nm across on gf180mcuD and
620 nm on sky130A, under their wide widths of 10.005 um and 3 um, and a grown
pad stays within its region, narrower still, so no wide metal's space stands
beside a grown pad. A pad that no rectangle grows, or whose metal stands nearer
the row's other metal than those spaces, is refused at the row's line, with its
net and the ways out, wider fingers or routing of its own, in a diagram's words
or a script's (`PlaceRequest.script`); `finish`'s check stays the backstop of
what no row draws, a direct drawing's and a Python layout's.

On gf180mcuD's 0.36 um fingers the pad of 0.26 by 0.34 um grows across to 0.43
by 0.34 um, and on sky130A's 0.42 um along to 0.26 by 0.32 um. A pad grown
across narrows the lanes beside it, and the lowering then lands a neighbour's
access otherwise: on a downstream NAND of 0.6 um fingers, where a pad grown
along stands too near the gate heads' metal at its corners, x's pad grew across
to 0.43 by 0.34 um, y's two-cut via beside it could no longer stand across its
pad, and the lowering stood its cuts along it, below the row, the row's gap to
its tap row growing from 160 nm to 555 nm, 0.395 um taller than the layout
without the grown pad, which DRC refused for that pad's area. That cost is known
and kept: a pad grown across can take a neighbouring net's via lane, and the
lowering then spreads the rows; the rows don't anticipate the routing, so no
search for a pad that leaves the lanes is made. A wire of the net's own, the way
the refusal offers, costs a track of its own instead. A net of a row whose
contacts some join takes keeps its pads as drawn. Whether its contacts are
joined stays connectivity's to judge, which this changes nothing of: of a
subcell's net that crosses its cut, each unconnected piece of it must hold an
export of the net, or the subcell is refused for the open (the review's case
with one drain's export removed was, on both PDKs). Taps', resistors' and cells'
contacts are no sources or drains, so none of them grows. A subcell's own
drawing reads its own graph and grows the pads of its untaken contacts on the
nets that cross its cut too, as the subcell is drawn before any cell places it.
Its own `finish` refuses a piece under the least on the nets within its cut
alone, and says a corner between two nets' metal on any net; a piece under the
least on a net that crosses the cut it leaves to the cell that places it, which
may join it with metal of its own and measures it merged, and which leaves it in
turn where the net crosses its own cut, up to the cell that holds the net whole
(layout_library.md, "Every piece of a finished cell's merged routing metal holds
its layer's least area, ..."). The lowering keeps the metal that a via lands on
a pin within the pin's window, so it refuses the placing cell's via on a pad of
one contact at the rows' usual enclosure: its window is shorter than that metal,
0.34 um tall against 0.38 um on gf180mcuD, and on sky130A 0.29 um as first drawn
and 0.305 um where the pad grew along its fingers, against 0.32 um (a
resistance-critical net's wider enclosure draws it 0.46 um tall on gf180mcuD,
and the review's probe had the landing refused for its width). It can run m1
from it, a segment from the pin along the layer to a via or an edge, which joins
the pad as one piece; that piece, grown pad or not, is the placing cell's to
hold, and its `finish` measures the merged piece as the decks do. A subcell's
net that one of its contacts' routing takes keeps its other pads as drawn, which
may be under the least (0.0884 um^2 on gf180mcuD and 0.0754 um^2 on sky130A in
the review's case, of narrow fingers at the usual enclosure), and which the
subcell's `finish` then passes as its net crosses the cut; a placing cell that
runs m1 from such a pad passes where the merged piece holds the least (the
review's case joined it on m1 to a via up to m3 and on to the other drain's
column, which passed `finish` and DRC on both PDKs), and one that lands a via on
it is refused.

The tests: untaken_check_test\_<pdk> draws the series pair of
untaken_series.stk, its sources and drains down and up, with its gap pinned
where the lowering moves no row; a mirrored pair whose drains nothing takes and
one whose one drain a wire takes; x across a `~` step of two widths, two open
drains facing each other across a `/` break, and the series pair with butted
taps; each passing DRC and LVS on both PDKs, the mirrored pads mirror images;
and refuses a pad whose region holds no area and one whose space rules out every
rectangle. draw/drawers_test.py draws a script's series pair, an exported drain
and a subcell's drain on a net that crosses its cut on both PDKs, holds the
refusals where a cell lands a via on a subcell's pad of one contact, grown or of
a taken net, draws a cell's m1 run from each of them through `finish`, and
checks a script's refusal. The devices' tests hold the search, a flush join of
its own net's metal, two pads of one half that grow toward each other, a pad
found beyond its indexed square as it grew, a pad grown between dummies and the
dummies' pads kept; the rows' tests the whole row's check at the drawn space and
a mirrored row's pads grown off their centres as mirror images. Not tested: DRC
of a cell's m1 run from a subcell's pad in the test (the review's cases passed
it on both PDKs), a single cut stated of the pad's net, a pair's matching and
its parasitics with one side's node taken, which the matching test and the
extraction judge as any asymmetric routing, and a step whose narrow side's
rectangle holds no pad of the area where the whole region would, which the rows
refuse, as no real PDK's narrowest fingers ask (the review's case raised
sky130A's least area to 0.12 um^2). *Rejected:* every pad drawn at the least
area (it would change every layout whose contacts are routed, for a pad that the
routing's metal already sizes); the lowering sizing the pad (it would draw metal
of a row's, which its request holds as placed and its proof reads as drawn
before the routing, and sizes only what it draws, routing.md, "A run meets its
minimum area with the pads at its ends"); the front end or a script's host
saying what is untaken in the declarations (each would derive it apart from the
graph that the lowering reads, and a script's host places the rows before its
joins are known); every pin that the graph names taken (an export that names a
contact draws no metal on it); the PDK's least space in the whole row's check (a
pad grown at 0.245 um across the axis on gf180mcuD, where the rows draw their
metal 0.255 um apart); a pad that touches its own net's metal (it can leave a
notch or a neck under the layer's width); one rectangle tried, across first (one
that misses its space by a little was refused where a taller, narrower one holds
the area and keeps it); the half row's search alone (it can't see the other half
across the axis); the nets that cross a subcell's cut left to the cell that
places it (the subcell is drawn and finished first, and a placing cell that
lands a via on such a pad is refused, so one that runs no m1 from it would leave
it short); a pad grown beyond its region (into the channel between rows, which
the rows' gaps and the routing hold, so that a pad could move the rows); a track
of the net's own, as downstream blocks drew (a track of height for a node that
needs no routing).

**A row draws the shared regions that its plan names without a contact, as long
as the descriptor's figure or as the heads beside them need, its heads placed as
one problem over the row, a mirrored row's over both halves, and the cell
records them with its plan, which the rows' rule fills (step 2 of
proposals/done/uncontacted_stacks.md, and its step 4).** A row's plan holds the
joins between its groups, each by the left one's index, a mirrored row's with
their images, whose regions it draws without a contact (`MosRow.uncontacted`,
placement.proto's `Plan.uncontacted`). The placement sets them by the rows' rule
("A row draws a shared region without a contact where its net is a series node
...", below), of which `mos::uncontacted_joins` keeps those whose groups share
diffusion at one width, neither a dummy nor marked `.`, in both halves of a
mirrored row, on a PDK whose descriptor gives such a region's length, so that a
region and its image are both drawn without a contact or both with one, a region
stepped between two widths keeps its contact, a geometry of its own, and a
descriptor without the figure draws every region contacted (pdks_and_tools.md,
"A PDK's descriptor gives the length of a region between two gates that the rows
draw without a contact, ..."); a join that no two groups make is refused. Until
step 4, Ledare's tests named the regions in the declarations
(`Declarations.uncontacted`), which the rule replaced.

`mos_row` draws such a region as the diffusion between the gates alone: no
contact, strap, pad or terminal, so that `contacts(row, net)` has none of it to
give and #228's growth no pad to size, its diffusion of the net between its
groups, which the region carries, as no contact gives it (`regions_diff`). Its
length is the descriptor's `uncontacted_nm`, or what the heads beside it need,
on the grid, where a contacted region's is `shared_nm`, a matched group's
straps' need or `head_spacing`'s, as before.

The heads: where a row has such a region, the rows place its heads, the merged
heads that `mos_row` draws, one per run of groups on a gate net, as one problem
over the row in its upright frame (devices/heads.rs, from what `mos_row` draws,
`placed_sketches`):

- **What may move.** Each head may stand off the centre of its run of gates on
  the grid, left by no more than its poly reaches past that run on the right
  when centred and right by no more than it reaches on the left, which differ by
  a grid step where its centre snaps (an unmatched 285 nm gate on gf180mcuD
  reaches 40 nm left and 35 nm right), so that its poly still covers its gates
  (`head_offsets`). A head with the matched enclosure doesn't move, as its
  straps and its members' surroundings are to stay alike, nor one drawn whole
  across a mirrored row's axis.
- **What must hold.** Between every two neighbouring heads, across the fixed gap
  or the region without a contact between them, poly's least space and, where
  either is matched, each strap's drawn space, measured on the heads as drawn at
  their places, their straps and a gate terminal's strap on "m1" among them
  (`head_reaches`). A contacted region keeps the length that the rows give it
  with centred heads, so a head moves into it only as far as that length still
  holds; a region without a contact is at least the figure. At a mirrored row's
  axis, where the halves' last heads are two, those spaces hold between them as
  placed, the right one reflected, across the contacted region there or the
  halves' gap, which keep their lengths and `axis_clearance`.
- **What it chooses.** The regions without a contact shortest in sum; then the
  heads nearest their centres in sum; then the heads read left to right, the
  left half's and then the right half's in its own frame, each nearest its
  centre first, left of it before right of it by as much.
- **A mirrored row** is one problem over both halves: each half's heads are its
  own, in its own frame, which may run unlike its image's where gate nets have
  no image (building_tests.rs's `heads`), and a region without a contact and its
  image take one length, the longer that either half's heads need, counted once.

The solution is exact over the problem as modelled: dynamic programming over the
groups' places, a state the places of the heads that hold the group at that
place in each half, its cost the three criteria in turn, the third a vector of
each head's rank among its places, which every way to a state has filled for the
same heads (devices/heads.rs's `placed`). Every head's reaches are measured
where it stands, but one: a head of a mirrored row whose run spans a region
without a contact whose image stands between two heads of the other half, the
other half setting the region's length and so its span. It may not move, and is
held to an envelope, the most that it reaches at any length that the region
could take, as its contacts' places move with its span; the envelope is
conservative, and can rule out a shorter placement that the head as drawn would
keep (a gf180mcuD probe of three groups a half, the left's matched, chose 355
and 260 nm where 300 and 260 nm kept every space). Such a head is refused where
its span is shorter than its contacts need, as its place would then move with
the region's length (`placed_sketches`), which no head on either PDK is: its two
gates and the region between them are longer than its contacts' poly. A place's
states are the products of the halves' heads' places there, so a row that isn't
mirrored takes its places times P² steps at most, and a mirrored one its places
times P⁴, P the most places of a head, 37 on sky130A at the least length; each
step copies its cost, the vector of a rank a head, and on a tie compares two of
them whole, so the work is at most those steps times H, the row's heads, as is
the memory that the states' costs hold. The review measured mirrored rows of 20,
64 and 128 heads a half, 37 places each, at 2.4, 8.7 and 19.2 CPU seconds, 103
MB at 128, and a row of 1,000 heads that isn't mirrored at 0.13 s. A row with no
region without a contact draws as before, every head centred, byte for byte. By
that arithmetic an isolated pair of gate nets draws the region at the figure,
260 nm on gf180mcuD and 210 nm on sky130A at the least length, gf180mcuD's heads
20 nm left and 40 nm right, the first nearest its centre; a chain of three's two
regions at 280 nm each on gf180mcuD and 300 nm on sky130A, its middle head
centred; and two matched gf180mcuD groups 360 nm long at 355 nm, their matched
pads 50 nm past their gates and "m1"'s drawn space, where `head_spacing`'s
allowance of a grid step for a centred head of unknown place gives 370 nm.

The cell records them with the row's plan (cell.proto's
`TransistorRow.uncontacted`, finishing_records.rs), and sign-off draws the row
again from its record (`building::redrawn`), its regions without a contact as
recorded and its heads placed by the same rule, of the row's plan, the
descriptor and the cell's records of the rows' figures kept at the PDK's least
and the nets that keep single cuts (`least_rows`, `single_cuts`;
signoff/cells/sources.rs), by which the rows drew it; a record without them,
every cell before them, draws every region contacted, as it was drawn. Python's
values of the plan and the record carry them too (native.py's `MosRow`,
cell.py's `TransistorRowRecord`). The region's net, which has no metal, is
labelled on its diffusion in the GDS, by which the extraction names its node
(signoff.md, "A net without metal is labelled on its diffusion, ...").

The tests: devices/heads_tests.rs holds the problem case by case, on each PDK's
descriptor (the pair, its tie-break, the chain's middle, the review's four gates
of sky130A, 150, 280, 280 and 150 nm long, the outer regions without a contact
and the middle one contacted, matched heads, a head that reaches unlike amounts
on its two sides, a descriptor without the figure and a step, which draws and
keeps its contact) and the solver on problems of its own (a fixed gap that holds
its heads, a mirrored row's axis); rows/building_tests.rs a mirrored row of
unlike heads, a head across the axis and the halves' last heads across a
contacted axis region, and a recorded row drawn again; and
stick/cases/uncontacted_check_test\_<pdk> draws a series pair, a chain of three,
a mirrored pair of stacks and a matched pair, at the least length and twice it,
of the narrowest fingers that hold a contact, through DRC, LVS and the sign-off
checks, which read the record, and fail without it: the contact coverage leaves
the regions out however the cell tiles them, and the source's distance to its
taps, whose findings the fixtures' tracks between their rows and taps make,
holds each least to the case's drawn contacted. *Rejected:* step 1's local rule,
each head moved away from its region alone (two moved heads met across a
contacted region, as the review's four gates of sky130A showed, and ties were
open); `head_spacing`'s allowances for the regions without a contact (they hold
a centred head of unknown place, where the problem measures each head where it
stands); each half of a mirrored row placed alone (the halves' regions and their
images would take unlike lengths); enumerating every placement (exponential in
the heads, where the chain's states are a few dozen places a head); recording
the heads' places in the cell (the rule reads what the drawing again reads
already, the plan, the devices that it names, the descriptor and the cell's
`least_rows` and `single_cuts` records, so a record of the places could only
disagree); a syntax of the regions in a row's string before step 4 (the mark
`.`, the rule and their refusals were its step's, below).

**A row draws a shared region without a contact where its net is a series node
that nothing else joins, as the rows decide when they place a row, after its
groups are planned, of the block's module, the request's tap rows and the
descriptor's figures and never of the routing, and keeps a matched group's
members contacted alike; `.` between the two keeps its contact (step 4 of
proposals/done/uncontacted_stacks.md).** A downstream ADC met the contact's pad
on a NAND's inner node, a comparator's tail banks and a split PMOS, and a
framework that draws a contact and a pad where a layout needs none draws what an
analog designer reviewing its GDS would not; the user decided on 2026-12-06 to
draw such a node without one by default, with a mark that keeps it
(proposals/done/uncontacted_stacks.md, "Why", "The user's decisions", 1 and 2).
The placement applies rules 1 to 7 to each planned row of transistors
(native/drawn_rows.rs's `leave_uncontacted`, rows/uncontacted.rs's `joins`),
then rule 8 to the rows placed together (`alike`), and keeps their joins in the
plan (`MosRow.uncontacted`), which the rows draw by and the cell records (the
entry above). A region between two groups is drawn without a contact where all
of these hold:

1. its net is no port of the block's module;
2. the module has exactly two terminals on it, each the source or the drain of a
   MOSFET: a gate, a bulk, a passive's end, a diode's, an instance's port or an
   ideal element's terminal on it is a third thing to join, and so is a MOSFET's
   other terminal (`uncontacted::series_nodes`); and no tap row of the
   placement's request is of it, every frame's of a layout of frames side by
   side, a ring's among them, which is a third thing too, though the module
   holds it nowhere where the net is no device's bulk, as an outer ring's
   (`uncontacted::untapped`, native/frames.rs's `frames_placed`);
3. the two MOSFETs are of one gate each in the whole layout, fingers times
   multiplier 1, so that the net stands in one region, and those terminals are
   the facing ends of the two groups that share it;
4. the two share it at one width, with no mark or a `~`: a `/` shares nothing, a
   `~` step between two widths keeps its contact, a geometry of its own, and a
   `.` keeps it;
5. no dummy shares it, and it stands at no mirrored row's axis, which is no join
   of a half's;
6. in a mirrored row, its image qualifies too: where only one of a region and
   its image does, both keep their contacts, and nothing is refused;
7. where the descriptor publishes a widest source or drain without a contact
   (`source_drain.widest_uncontacted_nm`, sky130A's licon.12, 5.7 um), the
   region is no wider along its gate;
8. no matched group of the module would stand contacted unalike: where the
   regions that rules 1 to 7 take, over the rows placed together, would leave
   some members' sources with a contact and others' without, or some members'
   drains, every such region that touches a member keeps its contact, and a
   mirrored row's region and its image, which rule 6 took together, keep theirs
   together. Keeping one can leave another group unalike, as a region touches
   members of two, so the rule repeats until nothing changes; it only keeps
   contacts, so it ends. Nothing is refused. The rows placed together are one
   placement's, a frame's in a layout of frames side by side, a subcell's apart
   from its parent's. A member that none of them draws, drawn by another
   placement, counts as unalike to one drawn without a contact, so that two
   placements, which judge their own rows, never leave a group unalike between
   them: a group split across frames, or across a subcell and its parent, keeps
   the contacts that touch its members. The groups are every matched group of
   the module, whatever its level, as the matched enclosure reads its members,
   read of its intents (`Circuit::of`, as the rows' crate depends on no circuit
   library).

A descriptor without the region's length (`uncontacted_nm`) draws every region
contacted. Three or more transistors in series are a chain, each region judged
on its own. The module is the block's, which the placement's request carries for
every row that the block draws (`PlaceRequest.circuit`), a subcell's rows too: a
part's ports that a cut derives from the drawing count for nothing, so a
parent's wire on a subcell's inner node changes nothing that the rows decide,
and is refused as any wire on such a node (below). A device of two fingers has
its net in two regions and keeps its contacts; two stacks side by side are the
schematic's to write, a transistor a finger and each stack's node a net of its
own (the proposal's "Folded devices"). A matched group's members may stand
without contacts, contacted alike (the user's decision 3), which rule 8 holds,
as the matching test's same contact positions compares each role's number of
contacts among the members (matching_measures.rs's `contact_places`,
`same_contact_positions`). A group that rules 1 to 7 leave alike keeps its
regions: two stacks matched member by member draw both inner nodes without a
contact, and so does a matched pair that shares its two drains. Step 2's matched
series pair, whose node joins one member's drain and the other's source, keeps
that node's contact. Rule 8 keeps every region that touches an unalike group,
not the fewest that matching needs, which can keep more contacts than an alike
layout needs: of two stacks of three matched member by member, whose two drains
each share a region, a `.` on both drains leaves both sources without a contact,
alike, where rule 8 alone keeps the sources' contacts too. So a `.` on regions
that it would take lets a designer choose another alike layout. Rule 8 holds the
user's decision in the rows, for two reasons: a group drawn unalike would fail
sign-off by Ledare's own default, not by anything the designer wrote; and the
rows already shape their geometry by declared matching, the matched enclosure,
matched heads that don't move and rule 6's mirrored halves. After it, no `.` can
leave a group unalike either, as the rule runs after the marks.

The rule decides once, in the rows, so that a diagram and a script draw alike
and a wire added elsewhere moves no gate. It replaced step 2's naming of the
regions in the declarations, which Ledare's tests alone wrote
(`Declarations.uncontacted`, now reserved): step 2's fixtures draw without a
contact by the rule, as nothing but their pairs joins their nodes, and their
tests draw the same cases contacted with `.` written in a copy of their diagrams
(fixture_goldens.py's `WithoutContacts.contacted`). No block of this repository
holds a region that the rule takes; Ledare's fixtures that did, #228's untaken
pads' (untaken_series.stk, untaken_series_up.stk, untaken_break.stk,
untaken_butted.stk and procedural/drawing/untaken.stk.star) and the sign-off
hazards' speed-critical fanout (signoff/testdata/fanout.stk, eleven NMOS in
series), write `.` there and draw as before, byte for byte in their GDS. That
census covers the configurations that the `block_layout` targets build, each
block's and fixture's declared variants on each PDK; parameters outside them can
change fingers, widths or rows, and with them what the rule takes. Rules 2's
taps and 8 only keep contacts, so they change none of it. The Python tests'
modules (rows/testing.py's `module`) state their grounds and the ports that a
test gives (`ports`), and nothing else. `series_nodes` reads a net there as of
any module, from the module alone: no port, exactly two terminals, each the
source or the drain of a different MOSFET of one gate; whether a row draws it
without a contact is then the placement's, by the rest of the rules (a tap row
on it, its facing ends, its marks, its width, its dummies, its image, its
matched groups), which the tap rows' test shows on one pair placed with and
without a tap on x.

The tests, each of which lists its cases where it begins:
rows/uncontacted_tests.rs holds the rule case by case on each PDK's descriptor,
every rule among them, and as a third thing on a net a gate, a bulk, a PDK
resistor's, capacitor's and diode's ends, an instance's port and a third source;
the ideal elements and sources, which `series_nodes` reads as it reads those,
have no case of their own; rows/uncontacted_test.py places a part of them
through the request on both PDKs, rules 1 to 8 each by at least one case; and
stick/cases/uncontacted_check_test\_<pdk> draws the cases of the fixtures, with
their DRC, LVS and sign-off. *Rejected:* reading the routing, as #228's growth
does (the rows would be placed twice, and a wire added to probe a node would
move gates); deciding in a diagram's front end (before the rows plan fingers,
turnings, images and dummies, and a script would need the rule again); a row
option, or the regions named by row as step 2's tests did (it states what the
schematic says, and a default changes layouts that say nothing, which the user
chose); counting a cut's derived ports (a parent's wire would change a subcell
that is drawn before its parent, and its refusal says what to write); deciding
again at sign-off (the source-to-tap check reads the record, so that what it
checks is what the rows drew); the matching check failing a matched group drawn
contacted unalike and offering `.` (a plain schematic would draw a layout that
fails sign-off by Ledare's own choice); failing it with matching's usual words
(the same, with the remedy unstated).

**A join on the net of a region drawn without a contact is refused where it is
resolved, naming the region, its two transistors and the two ways out, the join
dropped or a `.` between the two; and a refusal of two rows' gate straps names
the regions without a contact in their rows, with the `.` that keeps each.**
Such a region has no contact, so a join on its net has none to take; the rows
know which, and say so once, for a diagram and a script alike (proposals/done/
uncontacted_stacks.md, "A wire that names the node"). The placed rows carry each
row's regions without a contact, its net, its two transistors as its string
names them and a mirrored row's image (placed.proto's `Row.uncontacted`,
rows/messages.rs's `uncontacted_view`), which the lowering doesn't read: a
diagram's expansion refuses a contact set of such a net at its place
(expand.rs's `set_contacts`, `Untaken::Uncontacted`), naming what asks for the
contact as the expansion knows it, the wire, the strap, the rail, the column or
the statement that orders against it, "so the strap finds no contact of it: drop
the strap, or write "." between MNA and MNB in the row's string to keep its
contact", and a script's `contacts()` at its call, "drop this join, ...", and a
script's lookup of a pin of the placed rows by its name, `<row>.<net>.sd.<k>`,
which a route point's `source` or a support's `pin` names, where the row draws
the net without a contact and so places no such pin (rows/uncontacted.rs's
`missed_pin`; procedural/routing.rs's `pin_of`, holds.rs's `support`); a join
that names the net on another row names the region where it is; a mirrored row's
region names its image's place too (rows/uncontacted.rs's `refusal`). A parent's
wire on a subcell's inner node fails one of two ways: where the subcell doesn't
export the net, the front end refuses it before any row is placed, in today's
words, a parent's contact set that finds no export or a cut's port that the
subcell doesn't pin, both true and both earlier than the rows; where the subcell
exports it and joins it to its contacts, the subcell's own expansion refuses its
join in the region's words, and says that the net leaves the subcell, as metal
outside its cut joins it, whose join at the cut finds no contact either. Only
metal outside the cut makes such a net cross it, as a port of the block, a
device's terminal or an instance's port outside it would be a third thing on the
net. It names none of that metal: the part is an input of each of the subcell's
steps, so a parent's thing named in it would draw the subcell again on a
parent's edit, and the subcell's chain fails before any step of the parent's
after its front end, which no step reports, so nothing on the parent's side can
add it either (routing.md, "A part names nothing of the drawings outside its
cut, ..."). Metal on such a node that no ask for a contact reaches leaves the
net in pieces; the earlier checks let one such path through, a subcell's pin of
the net that stands alone, which the subcell exports as its part's port and its
parent joins across the cut, as a pin of the block's own needs a port, which the
rule never takes, and floating metal, or a wire whose piece meets no terminal
and no export, are refused before. The subcell's `finish` finds the net in
pieces: its open of the net, matched by the net that connectivity carries with
it (connectivity.rs's `Problem.net`, never read back out of the words, which a
net's own name may hold), names the region, its two transistors and its row,
that no metal of the net can reach the region, as it has no contact, and the two
ways out: a `.` between the two with the metal joined to the contact that it
keeps, as a join of `contacts` on the row and the net does, as the `.` alone
leaves the pin joined to nothing; or the metal removed (finishing_checks.rs's
`connectivity`, rows/uncontacted.rs's `open`, of the placed rows that the
drawing holds); every other open keeps its words. The refusals above stay the
first, at the joins that ask; the open catches what no join asks for, whichever
way the metal got there. Where such a region stands a row's gates off another
row's, two straps of one gate that one wire takes may stand too near for a via
each and not aligned for one, which the lowering joins as the construction
catalogue offers (routing.md, "Two rows' contacts, or two rows' gate straps,
..."), one via that the other strap's escape reaches along the track among them;
until step 4 of proposals/done/lowering_construction_choices.md the expansion's
refusals of such pairs added each region without a contact in either strap's row
and the `.` that draws the row with its contacts and its gates where they were
(rows/uncontacted.rs's `gates_moved`), which the lowering now has no need of.
The tests: stick/cases/uncontacted_refusals_test\_<pdk> refuses a wire, a strap
and an ordering statement on the series pair's node, each by its name, and draws
them with `.`, a mirrored row's marks and a `.` where a `~` would be refused, a
NAND whose moved gates' straps the lowering joins on gf180mcuD, where step 1
found them refused, and a parent's wire across a cut, both ways, and the
review's parent of a column and the wire that joins the cut, the refusal naming
neither; the review's subcell whose pin of x stands alone, its open at `finish`
naming the region, of the node named x, x_b and x.b, the same marked keeping the
generic words, and its control, the subcell's own wire joining the pin to x's
kept contact, drawn; finish/connectivity_tests.rs an open of a net named "d is
in other", whose net is carried whole, and draw/drawers_test.py the review's
script of rings of that net beside the pair, whose open blames no other net's
region, on sky130A; stick/expansion/stick_declarations_test.rs a parent's rename
and added line, which leave every subcell's outputs byte for byte;
draw/drawers_test.py a script's `contacts()`, and a terminal's `source` and a
support's `pin` by a bare region's placed name, each refused and drawn with `.`,
on both PDKs; rows/uncontacted_tests.rs the words. *Rejected:* drawing the
contact where a wire names the node (the rows would read the routing, "A row
draws a shared region without a contact ...", above); refusing in a diagram's
front end (before the rows decide, and a script would need its own); leaving it
to `finish` (an open far from the wire, with no word of the region or the mark).

## Tests

**A matrix of rows is checked with each PDK's signoff DRC, unrouted, and dummies
with LVS on rows of their own.** `rows_check_test_<pdk>` places 52 cases as
`place_rows` does, over the range of devices that blocks use (finger counts,
widths and lengths from the least up, multipliers split across rows, mirrored
and interdigitated rows, both polarities with their taps, taps of two to four
rows of contacts, butted taps, dummies), turned up and down. Unrouted, a case
can pass neither LVS nor `finish`'s connectivity check, so it gets the PDK's DRC
decks but for `m1`'s least area (SKY130's met1.6, GF180MCU's M1.3), which only
routing meets, or the rows where the routing's graph leaves a contact untaken
("A row draws the pad of a source's or drain's contact that nothing takes ...",
above), which an unrouted matrix has none of, the test checking instead that
every smaller piece of `m1` stands on a contact; the checks of `finish` that an
unrouted cell can pass (the grid, the dummies, shorts); and the fingers'
recognition. Dummies keep LVS on rows of their own, routed from stick diagrams
(`dummies_check_test_<pdk>`); via stacks up to m5 and the wires between blocks
are the shared chain fixture's `vias` and `chain`
(`ledare/tests/chain_fixture`), which their own DRC and LVS check. What the
matrix lost with the engine's routing is LVS, the extraction and the symmetry
test at its sizes, which only blocks' tests check, at theirs. Where the PDKs'
rules can't be expressed in `LayoutRules`, rows are conservative: wells keep the
spacing of wells on different nets, NMOS rows' substrate taps aren't across a
well (SKY130's latch-up rule measures around wells), and a well tap row needs a
PMOS row in its well. *Rejected:* deleting the matrix with the engine's routing
(blocks draw only the sizes that they need); exempting every rule of `m1`'s area
(SKY130's least area of holes, met1.7, would go unchecked); a picture per case
to keep LVS (41 pictures for what a quick automatic default would route;
proposals/framework_feedback.md, "Nothing routes rows that no picture was
written for").

**A fixture of Ledare's whose subject isn't the tap distance draws sky130A at
Magic's 15 um where the descriptor's 6 um would refuse it; one whose subject is
the tap distance is held to the descriptor's figure, as the blocks are.**
sky130A's descriptor gives SkyWater's 6 um (pdks_and_tools.md, "A PDK's tap
distance is per device class, ..."), and the rows refuse a row that its tap rows
don't hold within it ("A row's taps hold it within its devices' tap distance
..."). Ledare's fixtures size their rows for what they test, the rows' fingers
and checks, the lowering, the stick cases' crossings, widths and statements,
hierarchy and matching, and a tap row that 6 um asked of one would change what
it tests, for a hazard that isn't its subject. So a fixture that 6 um refuses
takes its PDK from `fixture_pdk`
(ledare/layout/rows/taps/tap_distance_testing.py, a test-only library that only
Ledare's packages see), case by case, or by family where a seed draws the cases
(the random pictures), which gives sky130A at 15 um from a tap, as Magic's
drc(full) codes LU.2 and LU.3 for every diffusion, its reading of SkyWater's
"15um between taps" where a chip marks areaid.ld: the rule rests on Magic's DRC
passing what such a fixture draws, which the check tests among them run. A
fixture that 6 um draws keeps the descriptor, so that it draws what sky130A
draws; commit 45887d106 lists the fixtures that 6 um refused. A fixture whose
subject is the tap distance, the reaches of rows/taps_tests.rs,
rows/native_test.py's `TapDistanceTest` and the conformance suite's, is held to
6 um. A layout generator caches a copy's cells apart from the descriptor's
(layout_library.md, "A layout generator caches a cell by its parameters and the
`Pdk` object that drew it, ..."), so a test may draw at both. *Rejected:* tap
rows or narrower devices in every fixture that 6 um refuses (each would be
another fixture, whose figures its tests pin, for a hazard that isn't their
subject, and the random pictures would need a tap row beside every row); every
fixture that 6 um refuses at 15 um, the reaches' too (the reach would be tested
only at a figure that no block draws at, where it was at 6 um that the
low-offset OTA needed its tap rows to move further apart than 5a let them, "As a
lowering spreads the rows, ..."); every fixture of Ledare's at 15 um, those that
6 um draws too (41 test files, which would stop drawing what sky130A draws where
they can).
