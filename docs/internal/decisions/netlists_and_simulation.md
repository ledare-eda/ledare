<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: netlists and simulation

Framework-level simulation decisions: external SPICE and extraction netlists,
probes, Arrow waveforms, how bench measurements, Monte Carlo populations and
gradient cases run in Bazel, worker budgets, and test sizes. How a spec uses
gradients is in [specs.md](specs.md). How the toolbox's ngspice simulator writes
decks and netlists, copies and rewrites PDK models, extracts model bins, deals
mismatch, merges stages into sessions, and runs the solver kernel lives in
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md).

[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Netlists

Decisions on how the toolbox's ngspice simulator writes device netlists,
rewrites PDK models for diffusion stress, and reads model text with ngspice's
own card reader live in
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#netlists).

**Ledare writes the SPICE that ngspice reads of an extracted block from the
block's typed cards, which hold no more than a strict grammar whose vocabulary
is its producers' lets them, rather than passing a module's text through.** An
extracted layout's module is a body of typed cards (circuit.proto's `Cards`),
the extraction's typed result's cards, each with its name, its element, its cell
or value, its nets and its parameters (next entry); no format of the circuit
holds SPICE text since step 6 of proposals/done/pdk_packages.md, and the ngspice
simulator writes the SPICE. The extraction reads Magic's ext2spice, as it names
its nets and gives its transistors their diffusion, by the grammar of Magic's
netlist (ledare/circuit/magic_netlist.rs), which refuses anything else, naming
the module and the line; the deck compiler holds a module of cards to the
grammar's vocabulary where it writes it (ledare/toolbox/ngspice/compile/
body.rs, `body`), refusing what the grammar refused of a card's words, naming
the module and the card, so that a module of cards that a tool or a test makes,
which no extraction read, is held alike; and of its `.subckt` card what the
grammar refused there: a module's name outside `[A-Za-z][A-Za-z0-9_]*`, which
the card writes as one word, or one that ngspice reserves (`temper`, `gnd`,
`0`), and a port twice, in `body` itself, which the deck's diodes and noise read
too, not only where the netlister writes the module. The grammar's form: comment
lines, which begin with `*`; one `.subckt` with its pins, continued only by `+`
lines right after it, and its `.ends`; and R, C, X and D cards of words
separated by one blank, with an end comment, ` ;` and anything after it. Its
vocabulary is an allowlist of what the producers write, by card, by parameter
and by value:

- An R or a C card has two nodes and a value, and no parameter: ngspice takes a
  capacitor's `m=` and a resistor's `m=`, `r=` and `scale=` as changing it.
- An X card's cell is one of the descriptor's classes' cells, and its parameters
  are that cell's alone, which the descriptor states where it states the class
  (`vocabulary`): a MOSFET's, the PDK's cards' facts' `mosfet_parameters` (w, l,
  ad, as, pd, ps, nrd, nrs, sa and sb, both PDKs'); a resistor's and a
  capacitor's, its `SpiceGeometry`'s width and length, a capacitor's extracted
  cell's too; a diode's of a subcircuit, its `DiodeSpice`'s area and perimeter.
  A D card's model is a diode's of a model, GF180MCU's, with its area and its
  perimeter (`area`, `pj`). No parameter's name begins with `ledare_stress`,
  which only the netlister writes. ngspice takes an instance's parameter in
  place of any of the subcircuit's own of its name, as it moves every `.param`
  of a subcircuit's body onto its `.subckt` card (inpcom.c,
  `inp_add_params_to_subckt`), so that `ledare_stress_on=0` turned the estimate
  of the stress off; ledare/pdk/vocabulary_test.py holds each allowed parameter
  to its cell's interface in both of Ledare's copies of the models, never one
  that its body computes.
- A node or a pin is names of letters, digits and `_`, the first beginning with
  a letter or `_`, joined by `.`; in Magic's own text, before the extraction
  names its nets, a name that Magic made up ends in `#`. It isn't `gnd` or `0`,
  nor `temper`, in any case, on which ngspice 47 crashes, nor a node of two
  names or more whose first is an X card's, in any case, which ngspice would
  join to the node of that name inside the instance (`x0.11` to node 11 of a
  GF180MCU poly resistor). The first name alone, `x0` beside X0, is a node of
  its own, which the grammar and the deck compiler take; a block's net that
  begins with a name that the extraction gives a device is refused in its
  schematic (schematics.md, "A manufacturable module's net doesn't begin with a
  name that the extraction gives a device").
- The subcircuit's name is letters, digits and `_`, beginning with a letter, and
  not `temper`, `gnd` or `0`, in any case (`reserved_subcircuit`): ngspice
  crashes on `temper` in an X card, and reads `gnd` as `0` in an X card but not
  in the `.subckt` card, so that the instance finds no subcircuit. A probe of
  every identifier that ngspice 47's parsers give a meaning to, 197 names in
  either case, as a module of SPICE text's and a netlist module's subcircuit,
  found these alone to crash or fail; `0` simulates as written, and is refused
  as the ground's name.
- A value is a number of at most 21 digits, with a `.` between two of them or
  none, an exponent of `e`, a sign and one or two digits or none, and a scale's
  suffix of its card's: none on an R card, whose value ngspice reads otherwise
  (`4k7`, no `f` or `a`), and `f`, `p`, `n`, `u` or `m` on a C card and a
  parameter; in lower case. Magic's ext2spice chooses those values' suffixes by
  their magnitude (`esSIvalue`): a transistor's shared diffusion under about 0.1
  µm², 0.36 µm by 0.26 µm, is `93.59999f`, an area over about 100 µm² is in
  nano, a width or perimeter over about 100 µm in milli, and a capacitance over
  about 100 pF in nano, over 100 nF in micro and over 100 µF in milli, so each
  of those positions takes all five, as both of ngspice's readings scale each by
  the same power of ten (they may differ in a double's last bits, below). Its
  `k` and `G`, which values from just under 1000 take, are refused, as no size,
  area or capacitance of a layout reaches them, but for a SKY130 resistor from
  999.9 µm long, whose card writes its length in micrometres, a known limit
  (signoff.md, "The extraction keeps a point of each passive, ..."). The grammar
  took `u` and `p` alone until a downstream block of 0.36 µm transistors sharing
  their diffusion failed extraction on its `as`. An R card's is at least 1 mΩ,
  Ledare's own least, at which `gmin` at a junction stays above a rounding step
  of the wire's conductance, so that rounding leaves the matrix of a wire that
  `gmin` holds one that KLU can factor
  (proposals/done/klu_floating_net_refinement.md, "A rounded matrix that KLU
  cannot factor"); Magic folds what it can under it (`extresist minres 1`), the
  extraction joins the two nodes of what Magic leaves (signoff.md, "Extraction
  joins the two nodes of a resistor that Magic leaves under 1 mΩ"), and only
  Magic's own text, which the extraction parses before that, may hold less
  (`parse_extracted`). ngspice raises a resistance below 1e-12 Ω to 1e-12 Ω.
  Ledare's own reduction of an extraction's floating nodes omits a new
  capacitance under 1e-21 F when both nodes already appear on other cards and
  otherwise writes it as 0, as Ledare's patch of Magic's writer writes one, so
  that it writes within the grammar that Magic's text keeps to (signoff.md, "A
  block's fill is extracted as floating metal, ...").

The netlister refuses alike every subcircuit that it writes of those names, a
netlist module's or a module of cards', naming the module (`_check_subckt`),
and, naming the module and the net, in each module that it writes from a
netlist, a schematic's or a bench's (`_check_nets`): a net named `temper`, in
any case, and a net of a `.` whose name before it is, in any case, that of a
subcircuit's instance that the module writes, a module's (`Xdut`) or a device's
(`XR1`), as a bench's `xdut.n` joins the node `n` inside the instance, and a
module's `XR1.11` node 11 of GF180MCU's poly resistor. A probe of the written
forms found that those, and only those, join or crash, but for a name under an
instance that the instance has no node of yet, which is the same form.

The extraction parses Magic's text by the grammar before anything reads it (the
extraction's own steps, `floating.eliminate` and the names among them); every
reader of an extracted netlist reads its typed cards and the message's fields
(next entry); and the netlister writes those cards, one per line, the `.subckt`
card of the module's ports on one, with its rewrites done on them (the scale of
the estimate of the stress, a gradient's shift, a Monte Carlo sample's units),
never a comment. ngspice reads a number two ways: an R or a C card's value and a
D card's parameter as the integer of its digits times pow(10, n) (inpeval.c,
`INPevaluate`), and an X card's parameter as Python's float of its digits and
its exponent times its suffix's scale (numparam's `fetchnumber`), which a device
of the subcircuit takes through 16 digits. Ledare's readers read every number
the second way (ledare/circuit/cards.rs and cards.py, `number`), which is
ngspice's reading of a parameter to the bit. The two readings differ in the last
bits of a double, for about half of the producers' values, by at most 4.3e-16
relative over the 10,193 distinct values of the 59 extracted netlists and
6.5e-16 over a million spellings within the grammar's bounds, so no one reading
is ngspice's in every position. Nothing that the guard or the stress decides
rests on those bits: the grammar takes or refuses a text by its spelling, but
for an R card's least value, 1 mΩ, nine orders of magnitude above the 1e-12 Ω to
which ngspice raises a resistance; the netlister writes the scale of the
estimate as Python's `repr`, which ngspice reads back as a parameter to the bit;
and `stress.fingers` counts a finger by its sa and sb above 0, which both
readings give alike, while ngspice computes the finger's shift from them itself.
ledare/sim/cards_ngspice_test.py holds what the netlister writes to ngspice, for
every character of a name and a node, for numbers of each form in each position
and at the grammar's bounds (each reading to the bit, a card's value within
2e-15 of Ledare's, and past the bounds, where ngspice's readings part: `0e309`
is a NaN in a C card's value and 0 in a parameter), for each cell and parameter
of both PDKs' vocabularies, and for the refusals of what ngspice would read
otherwise than Ledare's readers, as it would read it: a parameter that overrides
one that the subcircuit computes, a node joined to one inside an instance, an R
or a C card's `m=`, `r=` or `scale=`, `temper`, and an exponent of three digits.
It covers those, not every text that the grammar accepts or refuses;
ledare/circuit/magic_netlist_tests.rs holds each refusal of the grammar,
ledare/toolbox/ngspice/compile/body_tests.rs each of a module of cards, and
ledare/toolbox/ngspice/compile/ spice_writer_tests.rs the netlister's. *Why:*
imitating ngspice's reader kept leaving holes, as each review found another
place where ngspice gives a meaning to text that the reader took as inert
(continuations across comment lines, blanks around `=`, an include folded into a
card that ngspice drops, a NUL, a comment that ngspice runs as a command, a
title that makes the deck a script); a grammar that accepted more than its
producers write left the same class open, as ngspice gave the rest a meaning
that Ledare's readers didn't (an overridden `.param`, a joined node, a
resistor's `r=`, `temper`, an exponent past a double's range); refusing is
simpler than modelling, and the producers' output is small in form. *Rejected:*
imitating ngspice's reader for a module's text; running ngspice's own reader on
it, which works but needs C code and accepts more than the producers write; a
vocabulary of every parameter that a cell declares (ngspice's meaning of each,
as `nf` and `m`, would need modelling in every reader); Ledare's readers reading
a value as ngspice reads a card's (a reading would then depend on the card's
kind, for differences in the last bits that no check can see, and the extracted
netlists' sums of capacitance would change in them).

**Code that reads an extracted netlist reads its typed result, and a block made
of one is a module of its typed cards, which names its module.** The extraction
writes a typed result (signoff.md, "The extraction writes a typed result, ..."),
and no text beside it since step 6 of proposals/done/pdk_packages.md; its
readers read it:

- The block under test (`//ledare/spec/dut:block_under_test`, `--extraction`) is
  made of the message (`ledare/spec/dut/extracted.rs`, `of_extraction`): it
  holds the message's GDS hash to the LVS report and refuses its names check's
  words (signoff.md, "Post-layout results need a layout that passes LVS"), and
  its module is the message's cards (`of_extraction`, from
  `ledare/circuit/cards.rs`), of the schematic's ports in their order, named
  `<schematic>_extracted`. It reads its fingers' places and units, the fingers
  that Ledare's estimate of a finger's stress shifts, its wiring's coupling and
  what its netlist rests on of the message (`ledare/spec/dut/block.rs` and
  `block_under_test.rs`): of its cards, and of its fields, the devices' points,
  the passives' sizes, the estimated squares and the own fill. A diagnostic copy
  (`extracted.diagnostic` in `ledare/layout/extracted.py`) is a module of cards
  that a transform makes of the block's, named apart from it.
- The deck compiler writes a module of cards (ledare/toolbox/ngspice/compile/
  body.rs), holding it to the grammar's vocabulary (previous entry): the
  netlister, the stress, a gradient's shift, a sample's units, the probes, the
  diodes and the noise's resistors read its cards.
- The runner's probe walk takes a module of cards' nodes of its cards and its
  ports (ledare/sim/compile/probed.rs, ledare/circuit/cards.rs's `nodes`), so
  that no probe resolves to a node that the deck hasn't.
- The symmetry check's planner and readings take the message (`--extraction`, a
  block's and a fixture's alike; signoff/symmetry/calibration_files.rs): the
  pool's identity binds the card writer's text of it, the bytes of the SPICE
  text that the extraction wrote before step 6, and its naming is the message's
  field. Before anything is planned or read, the calibration holds the message's
  ports to the schematic's, and its cards to those that the grammar parses of
  the text that the identity binds (signoff/measure/symmetry_plan.rs,
  `validated_cards`): a comment line of a card's words writes the card's line,
  so that a message of the comment and one of the card would share a pool whose
  readings record either's cards. The readings record its netlist, the card
  writer's of it, cards and lines. A block's take the layout's cells beside it
  (`--cells`), whose units hold its passives' points and whose SHA-256 the
  pool's identity binds (signoff.md, "The symmetry check reads the cells that
  its extraction was extracted from, ...").
- Each PDK resistor's and capacitor's width and length are the message's, in
  whole nanometres (`Device.size`, proposals/done/pdk_packages.md, step 6.2):
  the extraction reads them of the parameters that the class's `SpiceGeometry`
  names, in its own unit of length (the PDK's cards' facts' `length_unit_m`), as
  a parameter's number, rounded half to even, a fixed-width resistor's width its
  class's, and writes none where they aren't at least 1 nm
  (ledare/toolbox/extraction/sizes.rs). The block under test's places pool an
  extracted passive by them (`ledare/spec/dut/places/places.rs`, `units`, of
  `ExtractedBlock.sizes`), and the symmetry check's drops attribute a parallel
  passive's current by them (signoff.md, "The symmetry test's drops attribute
  each extracted card ..."), so that neither reads the netlists' unit of length
  of the simulator's configuration. A passive that a reader needs the size of
  and that has none is refused, as #170 refused one whose parameters gave none.
- Each PDK diode's junction, its area in whole square nanometres and its
  perimeter in whole nanometres, is the message's too (`Device.junction`,
  proposals/done/names_and_terminals.md, step 5, "A diode's card"): the
  extraction reads them of Magic's record of the diode's device in its `.ext`
  file, its `a` and `p` in Magic's units, at a unit's whole picometres, and
  pairs the record with its card by their cell and nodes, as it pairs a MIM
  capacitor's plate, and by what the card prints of the junction, its area and
  its perimeter, each exactly what pinned Magic's ext2spice prints of the
  record, so that diodes in parallel are told apart by what their cards print
  (ledare/toolbox/extraction/readers.rs, `diode_junctions` and
  `printed_junction`). It prints them as Magic's code does, by a Rust port of
  that code in Magic's package, under its licence
  (third_party/magic/ext2spice.rs, crate `magic_ext2spice`; decisions.md, "Code
  that translates another project's code keeps its notice"), the reader keeping
  its own refusals and the pairing: EFbuild.c reads a record's `a` and `p`
  through a float, `(int)(0.5 + (float)a)`, which rounds an area past 2^24 units
  squared to the float's even neighbour; ext2spice scales them by its float
  `esScale`, the `.ext` file's `scale` record's units per lambda over 100 (5000
  on SKY130, whose extraction style gives `lambda 1E6`, and 0.005 on GF180MCU),
  as the `.ext` file's `parameters` record declares each (`spcWriteParams`): of
  a factor, SKY130's `a=area*1e+12 p=perim*1e+06`, it prints `%g` of the double
  product, `parmval·esScale²·factor·1E-12` and `parmval·esScale·factor·1E-6`,
  six significant digits; of none, GF180MCU's `a=area p=pj`, `esSIvalue` of its
  float in metres, its SI suffix and five decimals, or the more that six
  significant digits take, as Ledare's `ext2spice_small_values.patch` and
  `ext2spice_diode_perimeter.patch` leave it. So SKY130's diode 21.505 by 26.205
  µm, 563,538,525 nm² exactly, prints `area=5.63538e+14` of the float's
  22,541,540 units squared, where its exact area prints 5.63539e+14, and
  GF180MCU's two diodes in parallel of 511,224 and 511,225 units squared print
  `area=12.7806p` and `area=12.78062p`, each its own record (extract_tests.rs).
  A cell that declares a diode's junction by indexed keys, `a0` and `p0`, is
  refused, usually by the SPICE card's parameters, before the `.ext` file's
  declaration is read: pinned Magic still writes such a device's record by `a`
  and `p`, and prints its card's junction as 0, `perim=0 area=0`, beside
  `p=804 a=40401`, which the parse of Magic's netlist refuses as outside its
  grammar. The extraction reads a diode's junction of `a` and `p` alone, a known
  limit, which a patch of Magic's `extOutputDevParams` would lift and no shipped
  PDK needs. A record that no card is, a card that no record is, naming the
  records on its nodes and what each prints, and cards that print alike two
  records' junctions that differ are the extraction's refusals, each naming the
  cell, the nodes, the cards and the records' corners. The last is a known
  limit: diodes in parallel whose junctions Magic prints alike, area and
  perimeter, can't be told apart, and no block draws such a pair. Rejected: a
  window of the print's sixth digit about the exact junction (it refused
  SKY130's 21.505 by 26.205 µm diode, which Magic's float area puts 525 nm²
  outside it, and tied GF180MCU's two diodes, whose SI prints keep seven
  digits); pairing by the order of the `.ext` file's records (ext2spice writes
  the cards in the order of its hash table of the devices, keyed by their
  corners, EFvisit.c's `EFVisitDevs`, not the records'). A schematic diode's
  width and length give the same, `w·l` and `2(w + l)`, which the netlists write
  in the PDK's units, so that the block under test keys an extracted diode as it
  keys a passive, without the simulator's parameters' names
  (`ledare/spec/dut/places/places.rs`, `pools`). Its unit is the passive's
  size's, whole nanometres, rather than the netlists' units, so that a key
  compares integers, as the netlists' units differ between PDKs (SKY130's
  micrometres, GF180MCU's metres) and a float of one is no exact image of the
  other's. Rejected: reading the card's parameters that the class's `DiodeSpice`
  names, as a passive's size is read. Magic prints them rounded, so a junction
  1.005 µm square, 1,010,025 nm², reads as 1,010,020 nm², and the diode would be
  of no card's key. The record's integers are exact on the grid, and the card's
  bytes stay as Magic wrote them. Rejected too: Magic's float scale squared,
  which rounds an area of about 11 µm² or more to the wrong square nanometre.
  The block under test carries its PDK passives and diodes by their keys and the
  cards of each key, every cell's, varying or not (`Annotated.pools`,
  compile.proto; proposals/done/names_and_terminals.md, "Whose card a passive's
  is"), of which a reading of a terminal takes the cards of a device that is its
  key's only one, and of a passive's pool of several the cards that their places
  give the device (`Pool.placed`: the device whose strip or top plate of the
  drawn cells, `Geometry.passives`, holds the card's point,
  `Extraction.passives`; places.rs's `place_cards`, of the model's lookup,
  model/placed_passives.rs's `Drawn::holding`), and the placed blocks' pins'
  points, as the extraction records them (`Annotated.pins`), each of an
  extracted block that has any, so that the annotations of a block of neither
  are as they were. The pools refuse nothing that the extraction decides, where
  `units` refuses a pool of a varying cell whose cards aren't its devices'
  units: a reading refuses a device of a pool of several of which a card has no
  device by its place, naming the card, a diode's pool of several, which has no
  places, or a device whose cards so taken aren't its units, and nothing else
  fails. Monte Carlo's dealing (`units`) and the matching test read no place
  (proposals/done/names_and_terminals.md, Decided 15).

The module's name is its body's content: every testbench's name is its circuit's
content hash (ledare/spec/runner/testbench.rs, the compiler's `driven` and
`structure`), so a module of cards renamed every testbench of an extracted
block, changed every deck of one and simulated every post-layout session again,
once, at step 6, which simulates everything again anyway; the decks are the
bytes that they were but for the testbench's name and the hashed names of the
modules (the card writer's lines, the `.subckt` card of the module's ports and
`.ends`). Tests that write an extracted netlist as text read it as the
extraction would (ledare/circuit/extraction_testing.rs and .py, by the grammar
and the card writer), and a test that reads an extraction's text reads the card
writer's (`extraction_testing.text`). *Rejected:* the message beside the module
in the compile protocol, with the module's text kept, which 6.2 did so that no
testbench was renamed before step 6 (every reader held the message to the text,
and the circuit kept SPICE text, which step 6 takes out); the module's text
written of the cards and parsed back in the compiler (the text would stay the
compiler's source of the cards); a card writer of the block under test's own, in
Python (two writers, which agree only by a test); a test's netlist of text
turned into cards by a reader of its own in Python (a second grammar, which
agrees with the extraction's only by a test); a field of the message's per
reader in the circuit (the circuit would carry the extraction's format, which
only the readers that read it need).

**A reduction of extracted wiring depends on no name, keeps an exact symmetry
exact, and reduces nearly equal wires alike or not at all.** It orders nodes and
wires by their electrical neighbourhoods, treats a tie that remains alike or
skips the fit, and keeps the wiring of wires whose values pair up within 100 ppm
where their fits would differ ([rc_reduction.md](../rc_reduction.md#symmetry)).
Else the choice between two equal contacts, or a part in a million between two
sides, gives a matched circuit an imbalance of millivolts that its layout
doesn't have. It never averages two sides, which would hide the imbalance that
the layout has. `//ledare/circuit/reduction:reduction_test` holds these on
random circuits. *Rejected:* breaking ties by name in a canonical order (a
renaming of the schematic's nets or the extraction's fingers still changed
models); rounding values before comparing them (two values beside a rounding's
edge differ again); a wider tolerance (it let errors above 1 mV through).

**Under Monte Carlo, a module of cards placed more than once is cloned once per
instance path, carrying its units and places by origin and moving its stress
scale to its copies.** Each placement of a `Body::Cards` module placed at more
than one path in a Monte Carlo deck gets a subcircuit of its own named
`ledare_cards__<module>__<path>` via the same post-order DFS `per_instance` pass
used for `Body::Netlist` modules
(`ledare/toolbox/ngspice/compile/netlister.rs`), while single-placed modules of
cards keep their original name and multi-placed `Body::Netlist` modules keep
`<module>__<path>`, so every deck written from valid input annotations without
multi-placed cards under Monte Carlo stays byte-for-byte identical (pre-existing
orphan stress keys that happen to spell a generated clone name are now refused
rather than silently consumed, and generated clone names colliding
case-insensitively with a PDK subcircuit in the descriptor/mismatch vocabulary
are refused before deck emission). Reserving the `ledare_cards__` subcircuit
prefix — enforced case-insensitively on every `.subckt` in a PDK's model files
by `ledare/toolbox/ngspice/models/models.py` — prevents generated `Cards` clones
from shadowing or duplicating any subcircuit loaded from the PDK's model files
(including cells outside the extracted-card allowlist, such as SKY130's
`sky130_fd_pr__nfet_01v8_lvt`), without requiring `LedareCompile` to read the
model libraries. Because a module of cards carries its annotations keyed by
original module name, the deck compiler resolves `units` and `places`
(`fingers`) for each clone through its `origins` map so every placement receives
independent per-instance mismatch draws under its own path prefix (still
refusing a varying module of cards without `units`, and composing with gradients
when `places` are present), and moves `stress_scales` from replaced `Cards`
modules onto their clones, removing the original key only when the original
module no longer remains in the rewritten package while still capturing and
refusing any pre-existing orphan scale key (including one spelling a generated
clone name). Downstream deck readers (`bindings.rs`, `deck.rs`,
`convert/readback.rs`, `bench_view::op`) walk instance paths, so probes,
operating-point joins, and `gf180mcuD` stress read-back hold across every copy
without changing the testbench or `SessionRequest` formats (verified on
`sky130A` and `gf180mcuD` in
`ledare/toolbox/ngspice/compile/cards_monte_carlo_e2e_test.rs`;
[ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
"Mismatch is dealt by device: ..."). *Why:* an extracted block driven by copies
of itself (`driver(dut())`) or placed more than once in a parent schematic
(`driver(dut(), child = part("X1"))` or spliced extracted children) needs
independent per-instance mismatch draws written directly on each copy's device
cards, and retaining the replaced module's original `stress_scale` key beside
the copies' would trip the orphan-scale guard. *Rejected:* continuing to refuse
multi-placed modules of cards under Monte Carlo (blocks post-layout benches
using `driver(dut())` and spliced parents with repeated extracted children);
passing every dealt parameter through `.subckt` ports instead of cloning the
subcircuit (changes `.subckt` interfaces and single-placed decks, and grows port
lists with every finger); copying `stress_scales` onto clones while relaxing the
orphan-scale check (would hide misspelled or stale scale keys).

## The simulator

Decisions on how the toolbox's ngspice simulator writes decks, model copies,
mismatch dealing, operating-point capture, KLU/SPARSE selection and tolerances,
noise decks, and transient storage live in
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator).

**A switch's law and its values' bounds are the circuit's, so that what a
fixture's switch is doesn't depend on a simulator's deck compilation of it.**
circuit.proto's `Switch`, an ideal element of a testbench as `Vcvs` is, has pins
`a`, `b`, `cp` and `cn` and four values, none of which the bench format's
`switch` defaults ([specs](specs.md#the-format-of-benches-and-specs), "A
fixture's switch and controlled sources are elements, ..."): its resistance from
`a` to `b` is `on` where `v(cp, cn)` is at least `threshold + width / 2`, `off`
where it is at most `threshold - width / 2`, and between them its logarithm goes
from `ln(off)` to `ln(on)` as `3 s^2 - 2 s^3`, with
`s = 1/2 + (v(cp, cn) - threshold) / width`. It has no state, no charge and no
noise of its own. The law is stated on the message, and each simulator's
compiler writes it in its own words. Both validators (ledare/circuit/validate.py
and validate.rs, held equal by the parity cases) refuse it outside a testbench,
and refuse, each naming the device: a value that isn't finite; a resistance
outside 1e-6 Ω to 1e15 Ω; an `off` less than twice `on`; a threshold more than
1e6 V from 0; and a `width` outside 1e-9 V to 1e6 V or below 1e-9 of the
threshold's magnitude. The bounds are conservative, not measured edges of
failure: four cases outside them were measured to go wrong in ngspice without a
word (an `exp` that stops at 1e99, a band that its threshold absorbs, a band too
wide to have a slope, and a slope that the difference of two close logarithms
loses), and cases at the bounds' corners and drawn within them were measured to
hold. Nor are they a promise that every value within them is realised to an
accuracy: that accuracy is each simulator's compiler's to state and hold by a
test, and a compiler that can't hold a switch to it refuses the switch at deck
compilation, naming it. The measurements, of the cubic beside a clamped line, a
quintic, two `tanh` and ngspice's own `S` switch, and of the card at the bounds'
corners, are in [fixture_switches.md](../../proposals/done/fixture_switches.md)
("The transition's law" and "The card at its values' bounds").

The ngspice deck compilation writes a switch as a behavioural current source of
the law, which reads its control from a node that a controlled source holds at
v(cp, cn), and states its accuracy
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md), "A
switch is a behavioural current source of its law, ..."): its current and its
control's transconductance are the law's within 1e-8 of the law's figure and
what the law moves by where v(cp, cn) moves by four last places of the greatest
of |v(cp)|, |v(cn)| and |threshold|, and v(a, b) by four of the greater of
|v(a)| and |v(b)|, and its current has v(a, b)'s sign and lies between its
`off`'s and its `on`'s. Within the bounds it refuses a band too narrow for the
tolerance of the deck's operating points, about 1.3e-15 ln(off/on) |threshold| /
reltol, of 1e-6 at an operating point and 1e-9 under a gradient, where four last
places of the control move the current by more than that tolerance, so that
Newton's iteration may not settle; outside them it refuses a switch by the
validators' own check, as it validates no circuit else. The switch is no
independent source, so a simulation's drive of one is refused as a drive of a
`vcvs` is; it is never a path of the floating-gate check, which reads
manufacturable modules alone; a metered copy of an activity's testbench copies
it as it is; and it has no mismatch, as no ideal element has.

*Rejected:* ngspice's own `S` switch (one in a deck turns the DC KLU refinement
off for the whole deck, and it found no operating point in any of the 70
regulator cases whose point is in its band); the logarithm linear across the
band, clamped at its ends (16 of 75 transients didn't start with the switch in a
loop); a `tanh` (not `on` or `off` at the band's ends, so that a bench's
resistances aren't the switch's there); a default `off` (ngspice's own is
1/GMIN, 1 TΩ, a time constant of 2 s on 2 pF, and 1 GΩ would droop a held 1 V
difference by more than half a 12-bit LSB at 3.3 V in a microsecond, so the
bench states it); the bounds left to each simulator's compiler (a value that one
simulator realises and another silently doesn't would make a bench's meaning the
simulator's).

**A Monte Carlo sample's condition can say which devices draw mismatch
(`Condition.mismatch_mask`): `only` those at or under its paths, every device
but those (`without`), or none (`none`), each device that draws taking the
values that the sample without a mask deals it.** Its paths are references from
the testbench, as a look's terms write a net and as a draw's identity begins
(`DUT/MFP`, `DUT/XC`, `DUT/XC/MFP`; the crate `circuit_references`): each part
an instance's name and the leaf a device's or an instance's, at least one,
strictly sorted and none under another. A connection's form (`DUT/M1.d`) and a
group's (`DUT/M1+M2`) are refused in the references' words, as is a text of no
form, so that a path names a device or what holds devices. A mask is a sample's
of mismatch: a condition that carries one without `mismatch` or a sample is
refused. Every caller of a compile program is held to one contract (for the
ngspice simulator, ledare/toolbox/ngspice/compile/mask.rs, which makes a mask of
valid paths alone, read or built in Rust, and checks it where a simulation is
compiled and where its deck is written):

- Each path names an instance or a device of the testbench as the caller gives
  it, before a drive, a break or a meter edits it, so that a source that a break
  or a meter adds, the compiler's, is no path of a mask's; inside a block
  extracted from its layout, one of its source schematic's
  (`Annotated.schematic`) under the block's placement, so that a group of a
  device that varies and one that doesn't, a diode or a cell that varies not, is
  accepted alike before and after layout, and a typo is refused rather than
  dealing nothing (`only`) or everything (`without`). A direct caller's module
  of cards without its schematic names its units' devices alone.
- `only` that selects no device of a cell that varies is refused, as `none` says
  that; `without` that leaves none deals none, as `none` does.
- After layout, `only` or `without` that selects some of a pool's devices and
  not others (`Annotated.pools`), at any placement of its module, is refused,
  naming the pool's devices and its key: dealing gives a pool's cards to its
  devices in path order, not by the places that a reading of a terminal takes of
  them (`Pool.placed`), so such a mask would vary cards that aren't the
  devices'. A pool is held whole whatever its cell, though one of a cell that
  doesn't vary deals nothing to split, as a rule of pools is simpler to state
  than one of cells; a pool of one is a device's own, and a direct caller's
  module of cards without pools has none to split.

Unset, as every check's sample has it, the mask changes no request, session
digest or report. Testbench paths keep `ledare/sim/compile` free of
`//ledare/spec`. How the ngspice simulator deals under a mask is its own
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
"A Monte Carlo sample's mask deals mismatch to the devices that it selects
alone, ..."). *Why:* a mismatch budget attributes a check's spread to groups of
devices by simulating its samples with a group's devices alone varying, or every
device but the group's, seed for seed, which a downstream project did by editing
the `alterparam` lines of the build's binary requests by hand, outside the build
([mismatch_budget.md](../../proposals/done/mismatch_budget.md), step 1; a look's
`monte_carlo(...)` states it in step 2). *Rejected:* paths from the block under
test (a fixture's devices, a `driver(dut())` copy's among them, would be implied
rather than named); cells, classes or parameters rather than devices (a budget's
group is devices, and parameters' names are the PDK's); an extracted block's
paths checked against its units alone (a device that doesn't vary has none, so a
group would pass before layout and be refused after it); a pool's cards dealt by
their order to the devices that a mask splits it into (cards that aren't the
selected devices' would vary); a split pool's cards dealt by their places
(`Pool.placed` names no device of a card of no place, and dealing every pool by
place would redeal every extracted sample's passives); a pool held whole only
where its cell varies (see above).

**A simulation's condition can leave out part of one extracted block's wiring
(`Condition.wiring_ablation`): the capacitors between nets that it pairs, and
the resistance of nets that it makes one node each.** The rest of the simulation
stays, so that what a figure changes by is what that wiring does. Every caller
of a compile program is held to one contract (for the ngspice simulator,
ledare/toolbox/ngspice/compile/ablation.rs, which makes an ablation of lists
that it holds alone, and takes it out in both of the compiler's entries):

- It is of one instance of the testbench, which places a block extracted from
  its layout with its source schematic. Where the testbench places the block's
  module again, as a `driver(dut())` does, that instance keeps its wiring.
- It names nets as the flat schematic does (`outp`, `XX1.mid`), and never nodes.
  The nodes of a net are those that resistors join to it, as in a reduction, so
  no name of a tap matters, and the wiring may be all of the extraction's or
  what a target's `pex` left of it.
- It is taken out before anything else reads or edits the circuit: a drive, a
  break, a meter, a mask, and the nodes of a probe, a save, a reading after
  layout and the operating point's capture. All of them are then of the circuit
  that is simulated: a terminal on a net that was made one node is read there.
- A net that no device is on may lose its last card, as the CDAC's `vss`, which
  has capacitors alone. A port stays a port, and a net inside is gone, so
  nothing saves it. What is stated is taken out whatever is left:
  `"capacitance_only"`'s join gives the whole extraction back where a net inside
  would go, which here would read as wiring without an effect.
- It refuses an instance that the testbench doesn't have or that is no such
  block, a net that the schematic doesn't have, an ablation that states nothing
  to take out, a pair without nets on one side, a net twice in one list, and a
  pair twice, either way round. It accepts a pair without a capacitor between
  its nets and a net that is one node already, as no effect is then the answer.
- A net that the simulation's loop break cuts isn't one to make one node: with
  every terminal of the net on that node no cut parts the broken one from the
  rest, so that the break is refused, in its own words, as if a dummy shared the
  finger's diffusion. Whoever states an ablation leaves such a net out of it.

It carries a name for a person, `case`, by which a failure and a listing say
what the simulation went without, as its nets' flat names aren't those that
sign-off gives them; no compile program reads it, and it is in no request.

Unset, as every check has it, it changes no request, session digest or report.
How the ngspice simulator takes it out is its own
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
"A wiring ablation edits the fixture before all else, ..."). *Why:* where a
figure falls short after layout, the first question is which of the wiring does
it, and a downstream project answered it three times by taking elements out of a
session's deck by hand, outside the build (#678, which proposes the look's
`wiring_ablation(...)` that states one of these for each class of wiring).
*Rejected:* a flag for all of the wiring (two ways to say one thing, and a net
that a break cuts keeps its resistance, so the lists are needed); cards or nodes
by their names (a redraw moves them, and a list of nets is short); the module
rather than its instance (a `driver(dut())` would lose its wiring too, and the
figure would mix what the driver does); a fixture for each case (a pool has one
block under test, and a stage's file would hold its extraction once for each); a
net whose last card would go refused (the CDAC and the power switch could not be
simulated without capacitance, nor any case of their stage).

**Probes walk the circuit.** A probe of a net is the path to the net, its parts
joined by a slash, `DUT/X1/mid`: the last part is the net, and the parts before
it are instances (proposals/done/looks.md, step 1). A net's name may hold a dot
and never a slash (ledare/circuit/names.rs), so a net named after a terminal is
`DUT/X1/M1.d` in the compile contract, and an instance's name is an identifier.
A probe as an author writes it, a bench's `ledare.Probe` or a look's `v`, says
whether it is of a net or of a connection, a device's terminal or an instance's
port, and a connection is read where it is named ("A voltage at a device's
terminal or an instance's port is a reading of weighted nodes, ...", below), so
the walk of a net by its name, dotted or not, is the compile contract's, of the
probes that a type's simulation states, a look's saves and the nets that
Ledare's own planners probe (proposals/done/names_and_terminals.md, step 5,
"Only what an author writes is read so"). The path was written with dots before,
`DUT.X1.mid`, and the walk then tried a net of the whole rest of the path before
an instance of its first part, at each level, as a path split at dots made a net
named after a terminal (`DUT.M1.d`) instance M1's net `d`. The walk, `probed`
(ledare/sim/compile/probed.rs, which `spec_decode::lookup` re-exports, and the
pool gate's `sim_names::probed`, ledare/sim/names/probe.rs, of the same words),
follows the instances that the path names to the module that holds its net; in a
module of cards, such as an extracted layout, the rest of the path names the
node of its flat netlist inside the cards of its instances, `XX1.mid` of
`X1/mid`. Both walks, and the terminal's below, split a path by the references'
syntax, the crate `circuit_references` (ledare/circuit/references.rs;
proposals/done/names_and_terminals.md, step 0): at its last slash into its
instances and its leaf, which the probe's walk takes whole and the terminal's
splits at its first dot. The crate stands in ledare/circuit, beside the names
that it holds a part to and below every reader of a reference, sign-off's and
the layout's among them, and resolves nothing, so it links no circuit message. A
probe of a net that doesn't exist is an error, not a missing vector later, and
so is a probe of a port inside an instance (`DUT/y`): ngspice has no node of
that name, as the port's node is the parent's net. A dotted path has no refusal
of its own: it holds no slash, so it names a net of the testbench, and the
checker refuses it as any path that names no net inside the block under test, in
words that show the form to write. It is the one walk: the deck compiler saves a
probe's node by it, the runner decodes results and builds each fixture's view
(`FixtureView`) by it, and `spec_runner plan` resolves each call's bound
`ledare.Probe` roles of a net through it, and of a terminal or a port by the
reading's walk, and refuses invalid probes in their words before any measurement
type runs. A look's save of a net inside the block is walked alike, the deck
saving it and the index binding it apart from the probes
(proposals/done/looks.md, step 9; specs.md, "A look's query that simulates saves
each net inside the block ..."): in a look after layout its path may name a node
that only the extracted netlist has, a piece of a wire such as `DUT/opb.t3`,
which the walk of the extracted block's cards finds and the walk on the
schematic, the look's check's, refuses, so the check leaves it to the tables; a
bench's probe can't, as its paths are read on both netlists. Of a fixture that a
look meters (step 15), probes and saves are walked on the fixture as it is
written, and a node that a meter carries up to the testbench, a port of each
module on its way, is the testbench's net that it joins, bound under the probe's
own name ("A look's meter of a device's terminal is a 0 V source ...", below).
decode_test holds it to the answers of the Python walk that it replaced,
recorded before step 8 of proposals/done/measurement_api.md deleted it, on
schematic, nested, dotted, extracted and wrapped probes and each refusal, of the
paths that a slash joins, and `//framework_tests/private:pool_views_test` on
real blocks' fixtures, their pools' first-round views and dac_comparator's
generated extractions, direct and wrapped. Sign-off's planners write the paths
that a DC state's operating point probes with a slash too
(ledare/signoff/measure/transform.rs, `current_probes`), while the names that
the metered transform gives a block's inner nets in an activity's testbench keep
their dots, as they are nets' names there, not paths. *Rejected:* forbidding
dots in net names (the drawing parser names unlabelled nets after a terminal,
`M1.d`); the dotted path, whose walk had a module's dotted net shadow an
instance's net of the same spelling, which the path couldn't name; a refusal of
the dotted form in words of its own (the format's rule for a renamed word, "The
format grows by additions, ...").

**A break moves a device's terminal onto a node of its own, with the probe in
the testbench, and the framework computes the loop gain there, T, by Tian's
method of the two runs of one deck, in Rust beside the terminal's walk; after
layout, the terminal is every finger's that the extracted block's places name,
split from its net at an exact cut, or refused.** A simulation that breaks a
loop names a terminal as a `ledare.Terminal` role does, `DUT/M11.g`
(`Simulation.broken`, compile.proto, one at most), and runs one AC analysis
(proposals/done/loops_inside_blocks.md, the user's decisions 1, 2, 7 and 8 of
2026-12-10).

- **The terminal's walk is its own** (ledare/sim/compile/terminal.rs), never the
  probe walk above. A terminal's path is written as a device's terminal is in a
  path (proposals/done/looks.md, `i(term("DUT/M1.d"))`): the instances that hold
  the device, joined by a slash, and the terminal as a reference is written, the
  device's name and the terminal's joined by a dot, `DUT/M11.g` and
  `DUT/X1/M3.g`. The walk follows the instances, takes the device of the module
  that they reach and the terminal of the device, and refuses anything else, so
  that `DUT/M1.d` is M1's drain beside a net named `M1.d`, which the probe walk
  reads as that net where the compile contract names it; an author's probe of
  the path reads the drain too, by the reading's walk ("A voltage at a device's
  terminal or an instance's port is a reading of weighted nodes, ...", below).
  Instances' and devices' names hold no dot or slash, so the parts are the
  path's own. Through a module of cards it walks the extracted block's source
  schematic (`Annotated.schematic`), the schematic identity that the block's
  places name each finger by. It refuses a device that the module lacks, one
  that isn't a MOSFET, and a terminal other than `d`, `g` or `s`: a body is a
  well that many devices share after layout, and a passive's extracted card has
  no place. `spec_runner plan` resolves each bound `ledare.Terminal` by it and
  refuses a bad one in its words before any type runs, and the deck compiler
  finds the terminal that it moves by it. A look's meter shares the walk, with
  rules of its own (`metered_with`; the entry below).

- **The edit is the deck compiler's**, on the driven fixture's copy
  (ledare/toolbox/ngspice/compile/adapt.rs, `broken`): the terminal moves onto a
  node named apart from every net of its module, ignoring case; each module on
  the path, the device's and each instance's that holds it, gains the node and,
  where it isn't a port already, the net as ports, a copy named
  `<base>_<module_hash[:12]>`, so that no other instance of it shares the edit
  and an instance whose edit is the same shares the copy (`copied_with`, as a
  look's meters of one terminal of two instances of a module edit it alike),
  what no instance reaches any more going with what the fixture carries of it,
  its places moving to its copy; and the testbench gains the probe between the
  two, a voltage source from the node to the net and a current source from
  ground into the node, each 0 at DC. A net that the break adds to the
  testbench, which every deck saves, is named apart from the words that
  ngspice's `save` reads as its own too, so that a block's net `all` brought up
  is `all_1` there (ngspice decisions, "A deck saves no net of a name that
  ngspice's `save` reads as a word of its own, ..."). Every other independent
  source that the testbench reaches, its own and those of the modules below it,
  keeps its DC value, its waveform and its nets and has its AC magnitude and
  phase 0, so that only the probe excites the circuit, as the paper's algorithm
  deactivates the network's inputs first; a module so edited, and each that
  instantiates one, is named by its content anew, in place, as every instance of
  it is quieted alike (`quieted`), so that a fixture whose sources carry AC
  breaks as the one generated with their AC 0, to the deck's byte. The probe's
  node, its series source and a net that the break adds to the testbench are
  bound as the break's (`Bindings.broken`), never as the fixture's. A schematic
  device is one card, its fingers `nf` and its units `m`, and the break takes
  all of them behind its node.

- **After layout, an exact cut or a refusal** (ledare/sim/compile/cut.rs, the
  user's decision 7). Inside a module of cards, an extracted block, the terminal
  is every finger's that the block's places name (`Place.device`, the device's
  path in the block's schematic, `X1/M3`, and `Place.instance`, its card): a
  gate is the card's gate, and a drain or a source the card's drain or source on
  the schematic terminal's net, as the extraction may swap a finger's drain and
  source. The net's wiring is a graph of the nodes that the extraction names
  after the net (`net_names::net`), its edges the resistors and the capacitors
  between two of them, as a capacitor is a path at AC too; a capacitor to
  another net is a parasitic of its node. The break splits the net at one node
  that separates every finger's terminal from every other terminal on the net, a
  card's or the block's port: the fingers' terminals on it, and the ends on it
  of the wiring that leads to their side, move onto the break's node, and
  everything else stays, so that with the probe at 0 V and 0 A the circuit is
  the extracted one exactly. A cut at a wire is the cut at that wire's end on
  the net's side, which moves that end alone, so every cut is a node's. Of
  several, the break takes the one nearest the terminal, whose device side holds
  the fewest nodes of the wiring, a tie going to the node first by name: where
  the device's strap meets the net, the strap's resistance on the device's side,
  and where every finger sits on one node, that node itself. The break's node is
  named apart from the block's nodes and cards, ignoring case, and the cut's
  node is a port where it isn't one, carried up the path as before layout. A
  port on a finger's node is no device, so the cut splits that node. The mapping
  of the fingers is the cut's first step (`mapped`), which a look's meter after
  layout shares (`fingers`; the entry below). It refuses, each refusal naming
  what it found:

  - a finger's mapping missing or ambiguous, naming the place (`Place.device` or
    `Place.instance`) and the finger: a block without places, a device that no
    place names, a place of a card that the block lacks or of no MOSFET's card
    of four terminals, a card that two places name, and a finger whose gate is
    on another net, or whose drain and source are both or neither on the
    terminal's net;
  - another terminal on a finger's node, a dummy's, another device's or the
    device's own other terminal, as a dummy shares a finger's diffusion, naming
    each such node and what is on it;
  - the fingers reaching the rest of the net by paths of its wiring that share
    no node, naming two of them, augmenting paths of a flow of one through each
    node, which reaches two wherever no one node separates them (Menger's
    theorem);
  - fingers whose terminals reach nothing else of their net.

  Where no cut is, the last three, the refusal names what to break instead: the
  device's other terminals that a cut separates, but those on a port of the
  block's of a supply or ground, as the loop through the device passes them;
  where none has one, it says that the break needs a terminal of another device
  on the loop, whose fingers meet their net at one node, as Tian's method needs
  a critical wire, here at the scale of one net. A gate is no general answer: of
  105 gates of 14 extractions of the repository's blocks, sampled in review
  (2026-12-10), 20 had no cut, mirrors' and bias nets' whose fingers interleave
  with another device's (the OTA's M5 and M6, fd_ota's M3 and M4), each with two
  paths that share no node in its resistors alone; so the refusal of a mapping
  suggests no terminal, and the walk's refusal of a passive's terminal or a body
  alone suggests a gate. `spec_runner plan` finds the cut of the fixture's
  annotations, so that a refusal is the call's error before any type runs, and
  the compile program finds it again where it edits the block's cards.

- **One deck runs both injections**, its analysis twice, the probe's AC values
  set by `alter` before each run
  ([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md), "A
  simulation that breaks a loop runs its AC analysis twice in its deck, ...").

- **T is the framework's, in Rust** (ledare/sim/compile/broken.rs): of each
  run's node voltage and series current, S = v_V + i_I + 2 (i_V v_I − v_V i_I)
  and T = S / (1 − S), which is (y12 + y21) / (y11 + y22) of the rest of the
  circuit's admittances at the break, the paper's Eq. 30, its true return ratio.
  The runner's decoder computes it of the two runs' plots
  (`spec_decode::stages`, `decode_broken`), and so does the framework's decode
  extension, which calls the same decoder, so that a type's program and an
  in-process caller read one T, carried by its values
  ([specs](specs.md#measurement-types), "A request of a type's calls has one
  form of a result, ..."). broken_test holds it to the bilateral loop's nodal
  matrix, solved apart from the formula, at the proposal's figures, 36.42 dB,
  1.156 MHz and 60.66°, where the normal return ratio reads 80.68° and
  Middlebrook's single injection 108.7°; broken_e2e_test holds the deck that the
  compiler writes of its probe, on the pinned ngspice, to the same matrix, to
  6.2e-15 relative (2026-12-10); and
  `//framework_tests/private:broken_loop_test` holds the OTA's `in_use` follower
  broken at M2's gate, its `VIN` at 1 V AC, to the same follower with `VIN`'s AC
  zeroed by hand, on both PDKs, to the bit, and the follower whose `VIN`, at 1 V
  AC and 30°, is inside a module of the testbench's to the same with its AC
  zeroed by hand, to the bit, and to the follower's own T, to 2.4e-13.

- **The cut's tests.** cut_test holds the cut nearest the terminal on a small
  mesh of known answer: where the strap meets the net; past it, where a wire
  joins a finger beyond it; at the port's node, where a capacitor joins a finger
  beyond that; and a finger alone on its node, which the cut splits. It holds a
  swapped drain, the cards rejoined, which are the extraction's, and each
  refusal's words. compile_test holds the edit of a module of cards, and
  runner_test the refusal at planning.
  `//framework_tests/private:broken_after_layout_test` holds, on fd_ota's
  gf180mcuD extraction, a cut at M11's gate, of `cm`, and at M16's, of `cmfb`,
  every finger's gate on its device's side, and M11's drain refused, naming the
  dummies on its fingers' nodes (X13 and X31 on 2026-12-10) and M11's gate in
  its place, which a cut separates at `cm`. It holds none of fd_ota's figures,
  as fd_ota's sizes change apart from it. On the OTA's `in_use` follower of the
  extracted OTA, on both PDKs, it holds a cut at M2's gate, of `inn`; the
  follower broken there and rejoined, the probe at 0 V and 0 A, as the extracted
  follower, its operating point within 4.4e-16 V, its sources' currents within
  8.6e-15 of each and its response at `out` within 6.1e-12, of a matrix of one
  more row; and its T positive and real at 1 Hz (2026-12-10). By hand, fd_ota's
  post-layout follower, its outputs idle, at tt, 27 °C and the nominal supply,
  reads 78.79 dB, 40.76 MHz and 50.00° at M11's gate, and 76.00 dB, 37.41 MHz
  and 56.19° at M16's, the proposal's figures of its cut by hand (2026-12-10).

*Rejected:* the probe walk for a terminal (it reads `DUT/M1.d` as the net
`M1.d`); a terminal's path written with dots, `DUT.M11.g`, as the proposal first
wrote it before probes' paths took a slash (a path through instances is written
with a slash everywhere else, and a device's terminal so in a look's query); a
break element drawn in the schematic (it would change the circuit's source, and
has no counterpart in the layout; the user's decision 2); a net and the
terminals on its load side (more general, more to write; the same);
Middlebrook's single voltage injection (inexact where the device's side draws
current, as a gate's capacitance does at crossover; the user's decision 1); the
probe inside the block's subcircuit (ideal elements stay in the testbench, and a
deck saves the testbench's own nets and sources); the two runs combined in
ngspice's control language (the arithmetic that has to be exact would be a
deck's script, tested through a deck, rather than Rust beside the walk, tested
once); the type running two simulations and combining them (the user's decision
8: it would coordinate two runs and pair their results); a source with an AC
value below the testbench's own module refused (a nested testbench's source
would keep a fixture from breaking that simulates as an ordinary AC run); such a
module's sources quieted in place under its own name (its name would no longer
be its content's, and the fixture would break otherwise than the one generated
with their AC 0). After layout (the user's decision 7): the collapse, every
finger's terminal moved onto the break's node and reported as an approximation
(small at a gate, 0.02° and 0.11° on fd_ota, but at a drain or a source it
carries the fingers' DC current past their wiring, 0.77 mV at M16's drains, an
error with no bound); a cut drawn into the layout, a small metal resistor that
LVS holds, whose terminal is the probe point (exact, but a burden on the writer,
and the break after layout would differ from the terminal before it; a possible
later addition, if refusals ever block a real block); a node that another device
shares split at the fingers' terminals (exact too, but no wire carries the loop
there, where a break isn't well defined); the cut found by the compile program
alone (its refusal would fail the stage's compile action, every call of it,
where planning makes it the one call's error).

**A look's meter of a device's terminal is a 0 V source in the testbench for
each pin that makes up the terminal, which the deck compiler adds by the break's
walk and copies, the terminal's current the sum of the sources' currents; before
layout a MOSFET's `d`, `g`, `s` or `b`, a PDK resistor's `a`, `b` or `body`, or
a PDK capacitor's `a` or `b`; after layout a MOSFET's of every finger that the
extracted block's places name, its drain or source by the net of the finger's
channel pin, and a PDK resistor's or capacitor's of each of its cards, a pool's
of several by their places, or refused (proposals/done/looks.md, step 15, "A
device's terminal current"; proposals/done/names_and_terminals.md, step 6).** A
look's query that simulates names the terminals whose currents its columns read,
`i(term("DUT/M1.d"))`, in the compile contract beside its saves, each once,
sorted (`Simulation.meters`, compile.proto; specs.md, "A look's query that
simulates meters each device's terminal ..."), and the ngspice simulator's
compile program meters them on the driven fixture's copy
(ledare/toolbox/ngspice/compile/meters.rs, `metered`):

- **The pins.** The terminal is found by the walk that a break's shares
  (ledare/sim/compile/terminal.rs, `metered_with`), with the meter's rules,
  which refuse any other kind of device and any other terminal;
  `spec_runner plan` walks each so before any type runs, before layout and after
  it, where it walks an extracted block's source schematic, so that the compile
  program refuses only what the extraction decides, below. A schematic device is
  one card, its fingers `nf` and its units `m` with it, so one pin of each
  terminal; under a gradient the netlister's `_f<i>` cards share that pin's
  node, so that its meter meters their sum, and no look plans a gradient. Inside
  a block extracted from its layout a MOSFET's terminal is each finger's that
  the block's places name (`Place`), by the break's mapping of its fingers
  (ledare/sim/compile/cut.rs, `fingers`): a gate and a body by their position in
  the card, each required on the device's net, and a drain or a source by net,
  exactly one of the card's two channel pins on the terminal's net, as an
  extraction swaps some fingers' drain and source (4 of the StrongARM's M1's 8).
  A pin's node is matched against the block's schematic's net as flattened to
  the block (`net_names::net`). It refuses, by the path and the reason, a device
  that no place names, a finger that two name or whose pins don't match so, a
  drain or a source of a device whose drain and source share a net (the
  StrongARM's MD7 to MD10), which no finger's pins tell apart. A PDK resistor's
  or capacitor's terminal is each pin of the cards that the block's pools give
  the device (`Annotated.pools`; ledare/sim/compile/reading.rs, `passive_pins`),
  all of its key's where it is its key's only device, else those that their
  places give it (`Pool.placed`), a card a unit, as a reading takes them: a
  resistor's end by its net either way round, its body and a capacitor's plate
  by their positions. It refuses a resistor's end where its ends share a net,
  which no card's pins tell apart, a device of a pool of several of which a card
  has no device by its place, naming the card, and cards that aren't the
  device's units. The compile program refuses these where it edits the cards,
  and the stage's compile action fails with the words. That a device's places
  name each of its fingers is held where the places are made from the extraction
  (ledare/spec/dut/places/places.rs); the compile program holds only that it
  finds a finger, so a fixture whose places were written otherwise and name some
  of a device's fingers would meter those alone.
- **The edit**, as a break's (`broken`, the entry above): each pin moves onto a
  node of its own, `<device>_<terminal>` named apart from the module's nets or,
  of a module of cards, its nodes and cards; each module on its path, the one
  that holds the pin and each that holds an instance on the path, is copied,
  named by its content, `<base>_<module_hash[:12]>`, gaining the pin's node and,
  where it isn't a port already, the node that the pin was on as ports, so that
  no instance off the path shares the edit. Pins on one node share its port,
  each with a node of its own, and instances whose edits are the same share one
  copy (adapt.rs, `copied_with`, which refuses a module of the copy's name and
  other content). A net that a copy's port joins in the module above it is named
  after the port, a piece's dot made `_`, `mid_t1`, so that no node of the
  testbench reads as a path through instances. Instances' and devices' names
  stay as they were, so that a Monte Carlo sample's draws, which mismatch.rs
  keys by the instance path, the device, the unit and the parameter, are the
  check's; what the fixture carries of a module moves to each copy of it
  (`moved`), as a break's.
- **The sources are the testbench's**, one for each pin,
  `meter_<device>_<terminal>`, its positive side on the node that the pin was on
  and its negative side on the pin's node, 0 at DC with no AC, so that its
  current, ngspice's `i(V)`, is the current into the pin: an extracted block's
  cards hold no voltage source, and the deck saves a source's current of the
  testbench's own alone (ledare/toolbox/ngspice/words/names.rs), as it saves
  each of a fixture's. The nets that the meters add to the testbench are named
  apart from the words that ngspice's `save` reads as its own, as a break's are.
  The index binds each terminal to its pins' sources, in their order
  (`Bindings.meters`), and binds neither the sources nor the nets that they add
  as the fixture's.
- **A node that a meter carries up keeps its probes.** Probes and a look's saves
  are resolved on the fixture as it is written (`Meters::written`), and a node
  that a meter carries up to the testbench, a port of each module on its way,
  which the probe walk refuses inside an instance, is the testbench's net of the
  meter's positive side, which the compiler saves and binds under the probe's or
  the save's own name (deck.rs, `saved_metered`; bindings.rs, `bound_path`); the
  capture holds a node so carried up under its testbench name alone, and no net
  inside an instance binds it (`Bindings.part_nets`), as ngspice names it as the
  testbench's. The resistor preamplifier's `recovery` probes `DUT/tail`, on
  which `M0.d` sits.
- **A metered deck is a request of its own**: its meters are in its deck, so it
  never shares an unmetered session, and its operating points and AC analyses
  merge under the shared-deck rule (ledare/toolbox/ngspice/merge/lib.rs) only
  with those of the same meters. A metered transient, and the operating point
  kept after it, solve on SPARSE, which the compile program sets
  (`simulation_of`; ngspice decisions, "An activity's metered transient solves
  on SPARSE, ..."); a metered deck's other analyses keep their solvers. An empty
  list changes no request: proto3 writes no empty repeated field, and the
  compile program edits nothing.
- **Where it is refused**: a simulation that breaks a loop meters nothing
  (`simulation_of`), as its two runs quiet every other source and its result is
  the loop gain; a test's pool meters nothing, so a test's query refuses the
  term; a look's query of the bias point refuses it (specs.md). A meter's vector
  missing from a plot fails the solve action, whose plot is its request's table
  exactly, and is never a recorded failure.

Tests: terminal_test and cut_test hold the walk's meter rules and the mapping's
refusals; meters_tests.rs the edit before and after layout, the shared copies,
the nodes carried up and the refusals; deck_tests.rs's
`a_metered_sample_deals_the_checks_draws`, that a metered sample's deck deals
each draw of the same units the same value at each seed as the deck of no
meters, on both PDKs; acceptance_e2e_test.rs, compiled and solved on the pinned
ngspice, that a MOSFET's four terminals', a PDK resistor's three and a PDK
capacitor's two currents, each the sum of its meters' as the index binds them,
and the currents into a net that joins meters alone, sum to within 1.4e-16 A of
zero, of currents up to 7.6e-4 A, at every row of a transient, an AC and a DC
analysis on both PDKs (2026-12-11), and that a metered deck's noise analysis
solves, its plots holding no meter and its operating point's each;
cards_monte_carlo_e2e_test.rs, that an extracted inverter whose NMOS's second
finger has its drain and source swapped meters the drain at one finger's drain
and the other's source, whose sum is the current that the supply gives,
2.1658e-5 A of 2.1658e-5 A on sky130A and 9.2368e-5 of 9.2368e-5 on gf180mcuD,
its four terminals summing to within 3.4e-21 A, and that the compile action
refuses a meter of the drain of a device whose drain and source share a net, and
of a passive after layout. Of the research that chose it: of the StrongARM's
M1's drain at 1.6 ns, the attributed meters gave +1.54e-4 A, each card's own
drain meter with the swaps ignored −5.3e-5 A, and the fingers' signed `[id]`
+2.51e-4 A. *Rejected:* the models' saves (both pinned PDKs wrap a MOSFET in a
subcircuit cell, and ngspice-47's BSIM4 names no gate, source or bulk current;
its drain current, `[id]`, is the static channel current, unsigned, without the
currents that charge the device's capacitances, 25 % from a meter's on the
inverter's switching edges, 60 % on the StrongARM's input pair during a
decision, and a constant in an AC analysis; a save of a name that a device
hasn't loses every vector of its plot; and a resistor's or a capacitor's cell's
pin current is a sum of its inner elements' in signs that no table records); the
meters inside the block's subcircuit (an extracted block's cards hold no voltage
source, and the deck's save grammar reads a source's current at the top level
alone); a meter of each finger's card's drain position with its swap ignored
(−5.3e-5 A above, of +1.54e-4); one meter of the terminal's net (it carries
every terminal on the net, not the device's); a meter of each `_f<i>` card under
a gradient (no look plans a gradient, and the meter of their shared pin is their
sum exactly); probes resolved on the metered fixture (a node that a meter
carries up is a port there, which the probe walk refuses); a passive's terminal
after layout by the block's units (a record of which cards vary with it for
mismatch: two parallel passives of a kind take their cards by the order of their
paths and the cards', which says nothing of which card is whose; the cards'
places do, step 6 of proposals/done/names_and_terminals.md), and a passive
written as cards in series (it would need a mapping of its ends; the extraction
writes a card a unit); a meter's own walk (two walks of one path would drift,
and the break's already resolves a terminal through an extracted block's
schematic); a copy for each instance whatever its edit (two instances of one
module metered alike would be two modules of one content, which the copy's name,
its content's, can't tell apart).

**A voltage at a device's terminal or an instance's port is a reading of
weighted nodes, which the compile contract carries in a list of its own and the
compile program resolves by a walk of its own to the nodes that it saves and
binds, each with its weight; before layout the net that it is on, after layout
the mean over the terminal's units' occurrences or over the pin's points
(proposals/done/names_and_terminals.md, step 5, "A voltage is read where it is
named").** A simulation names each reading by its path, as a probe is written,
`DUT/MNAP1.g` or `DUT/X1.out` (`Simulation.readings`, compile.proto), apart from
its probes and a look's saves, which hold nets by the names that the circuit
has, dotted or not, so that the probes that Ledare's own planners make of nets'
names read what they read.

- **Who reads one.** An author who writes one: a bench's `ledare.Probe` of
  `term(...)` or `port(...)`, which the runner walks by the reading's walk
  before any type runs and marks a reading in the fixture's view, and the type's
  program carries among its simulation's readings (specs.md, "A type's roles are
  the fields of its parameters message ..."); and a look's `v` of one, which a
  query that simulates reads beside its type's (specs.md, "A look's query reads
  the voltage at a device's terminal or an instance's port ..."). Every kind is
  read so at once, from one change, so that no kind is read as a terminal while
  another is read as a net.

- **The walk** (ledare/sim/compile/reading.rs, `reading_with`) follows the
  path's instances as the terminal's walk does, through an extracted block's
  source schematic (`Annotated.schematic`), and reads its leaf at its first dot
  as a part, a device or an instance of the module reached, and its terminal or
  port. A MOSFET's `d`, `g` and `s`, a PDK resistor's and capacitor's `a` and
  `b`, a PDK diode's diffusion's side, an N+ diode's cathode and a P+ diode's
  anode as its class's junction says, and each terminal of an element that no
  layout draws are read; a body, a MOSFET's `b`, a resistor's `body` and a
  diode's other side, is refused, the substrate or a well that devices share.

- **Before layout**, and of an element that no layout draws, it reads the net
  that the terminal or the port is on: a net that is a module's port is the net
  that the port joins above it, up to a module of which it is no port or the
  testbench. One node of weight 1.

- **After layout**, inside a module of cards: a MOSFET's terminal is each
  finger's pin by the break's mapping of its fingers (cut.rs,
  `reading_fingers`), a gate by its position and a drain or a source by net, and
  of a device whose drain and source share a net, both channel pins of every
  finger; a PDK passive's or diode's terminal is each card's pin of the device's
  pool (`Annotated.pools`) where the device is its key's only one, or of a
  passive's pool of several each card's that its place gives the device
  (`Pool.placed`), its cards its units, a resistor's end by its net either way
  round, both ends where they share a net, a capacitor's plate and a diode's
  side by their positions; an instance's port is each of its points' weighted
  nodes (`Annotated.pins`). A terminal's occurrences each weigh 1/n of n, and a
  point's node its weight over the number of the pin's points. Each node is
  carried up through the ports that it is of as before layout, and a node on the
  testbench's ground has none and reads 0 V with its weight, which no other node
  takes a share of. The walk refuses a device of a pool of several of which a
  card has no device by its place, naming the others and the card, a diode's
  pool of several, cards that aren't the device's units, a pin of a point that
  reads no node, naming the point, and what the break's mapping refuses.

- **The deck saves each node once** among a look's saves, sorted, where no
  vector before it saves the same node, and a net of the testbench's own, which
  every deck saves, not again; the index binds each reading to its nodes, in
  their order, each bound as a probe's is and with its weight, the ground's
  unbound (`Bindings.readings`, index.proto). A reading is resolved on the
  fixture as it is written, before a look's meters edit it, as a probe is
  walked, since a meter's edit renames the extracted block's copy and moves its
  records with it; the deck saves and the index binds each node so that a node
  that a look's meter carries up is the testbench's net that it is, the meter's
  positive side. Each of its terms says which occurrence of its terminal it
  reads, a card's pin after layout or a schematic device's terminal before it
  (`Occurrence`, reading.rs): an occurrence that a look's meter moves onto a
  node of its own, a pin of the metered terminal itself, is bound to that node,
  the meter's negative side (`Meters::own`, meters.rs), a pin that was on the
  testbench's ground too, which no vector held, and another terminal's or an
  instance's port's on the node that it was on to the positive side, as each is
  read at the node at its terminal. Through the meter's 0 V the two are one
  voltage. A simulation that breaks a loop reads none, and a reading that a
  probe or a look's save also names is refused, as one text names one place. An
  empty list changes no request. Tests: reading_test holds the walk before
  layout and after it, each kind of device and its refusals, a diode-connected
  device's gate and drain apart, a pin's points and the ground's share; cut_test
  the reading's mapping of a drain and a source on one net; compile_test's adapt
  and deck tests the contract and the saves, a deck of readings of the
  testbench's nets and its ground the deck of none; acceptance_e2e_test and
  cards_monte_carlo_e2e_test, compiled and solved on the pinned ngspice on both
  PDKs, that a reading's nodes are vectors of its plots: before layout a drain's
  node is its net's, the vector that a probe of the net names, and after layout
  the swapped inverter's NMOS's drain reads its two fingers' pins on the block's
  port, whose weighted sum is the port's voltage, and its gate its fingers'
  gates' piece of wire, at the input's voltage; and metered too, each of the
  NMOS's gate fingers bound to its own node, the meter's negative side, and the
  PMOS's gate on the same piece of wire to the testbench's net that the meter
  carries the piece up to; and a metered source that was on the ground, before
  layout one node and after it each finger's, of weight 1/2, bound at its own
  finger's meter node, as the compiled deck's card of the finger joins its
  source, at 0 V (acceptance_e2e_test, cards_monte_carlo_e2e_test). On real
  blocks' fixtures, compiled, solved and decoded before layout and after
  (framework_tests/private's `readings_test`, about 7 s, and
  ledare/tests/passives_fixture's `readings_test`, about 22 s on both PDKs,
  2026-12-12): before layout each reading is its net's vector to the bit, a
  terminal on a port's net the testbench's net and one on the ground 0 V; after
  layout the StrongARM's tail M0's gate on sky130A is the mean of its four
  fingers' gate nodes, pieces of the clock's wiring, which cross half the supply
  about 0.1 ps apart, the mean among them; MD9's drain and source, on one net,
  one reading of both channel pins of each finger; the OTA's diode-connected
  M3's gate and drain apart, 0.12 mV on gf180mcuD and 0.51 mV on sky130A; the
  passives fixture's resistor and capacitor, each alone of its key, their units'
  ends; its diode's cathode read and its anode refused; two_diodes' diode,
  pooled with the other, refused naming it; and two_rc's placed blocks' pins
  their points' weighted nodes as the extraction records them, X1's `vss`
  reaching the ground's port, 0 V with its weight, and nodes of its wiring. The
  resistor preamplifier's supply parent's `vdd`, a pin of two shapes, and its
  passed-through `ibias` read, as the compile program binds them, each point's
  nodes at its weight over the number of points that step 4 records
  (resistor_preamp_layout_test). A pin inside a placed block's own placed block,
  one left open and one of an unbound point, which no shipped fixture has, are
  held by reading_test alone. A simulation of both an invalid reading and an
  invalid meter reports the meter's refusal, in both entry points
  (`compile_simulation`, `compile_stage`). A known limit: a simulation that
  applies a threshold gradient meters nothing. Both entry points refuse each of
  its meters, naming them and the gradient (meters.rs, `gradient_refused`;
  meters_tests, deck_tests): the deck writes a shifted finger's gate through a
  source of the shift, between the meter's node and the finger's pin, where a
  reading, bound at the meter's node, and the node at the finger's gate, which
  the pool gate holds a metered gate to, would part, and no look plans a
  gradient, so the combination is refused rather than followed. Rejected for it:
  a guard of the gates alone that the writer shifts (it would have to follow the
  writer's placement lookup, a device's own module's places and an annotated
  ancestor's places qualified by the device's path, `X1/MN` (netlister.rs), and
  each of three reviews found another way in which such a guard drifted from it,
  the last a nested block's gate, `DUT/X1/MN.g`, read across a 1 mV shift's
  source). *Rejected:* binding a metered occurrence at the positive side (the
  voltage is the same through the 0 V source, but a reading binds each
  occurrence to the node at its terminal); a reading of the net's named node
  after layout (the node of the most capacitance, not the device's); the break's
  cut node (it leaves out the strap and the gate's poly between it and the
  fingers, and a device has none where its fingers reach the net by two paths;
  proposals/done/names_and_terminals.md, "A terminal of several units"); the
  mean only where an author asks for it (a bench's validity would depend on its
  layout); the terminal's walk with a reading's rules (a break's and a meter's
  refuse an instance's port, which a reading takes, and their `Terminal` and
  `Metered` carry what a reading doesn't read).

**ngspice's raw plots are read by the solver's kernel, which writes each as an
Arrow file of its session's directory, and otherwise by the tests alone, with
the crate `raw_plot` of ledare/sim; every reader of a result reads its plots'
Arrow files with `waveforms_read`, which the kernel never links.** Every solver
action's key holds the kernel's closure (`kernel_closure_test`), so a reader in
or under the kernel's package would rerun every simulation of every block at
each edit of it: the kernel links the writer, `waveforms_write`, and keeps the
checks of a plot's header that the Python kernel made, in its words
(`plot_header`, ledare/toolbox/ngspice/solver); it names each vector by its
role's table in the request, Ledare's label, kind and unit (the crate
`ngspice_convert`), and fails the session of a vector that the table doesn't
name; it links no map and no decoder ("A simulated series is an Arrow IPC file,
..."). The readers, each through `spec_decode`'s `Stages`
(ledare/spec/runner/stages.rs), which finds each simulation's session and its
plots' files through its stage's index (`Located.outputs`), copying nothing: the
runner's decoder (`decode_analysis`, which names each series by its vector's
position, found by the labels of the simulation's bindings, a label that a plot
repeats its last vector's, and reads no value) for advances, extractions and
`Show` calls, and through the extension `_decode` for the Python that simulates
in process; the verification views' curves (ledare/view/spec/curves.rs, the
vectors by their positions, the x axis the first vector of the first's label);
the operating point's reader (ledare/view/spec/op.rs, a label's first vector);
and sign-off's measurements (ledare/signoff/measure/extract.rs): the planners' a
plot read whole (`raw_plot_of`), and the readings action's an activity's plot
mapped, the period that it names of its rows read of the map, none copied
(`session_plots`, `stored_rows`; signoff.md, "A check's readings name an
activity's period in its result's own plot, ..."), which a check's report reads
of the same plot. One reader goes through no `Stages`, as it links nothing of
the runner's: a measurement type's program, of an analysis's result that names
its plot by its set's, its session's and its file's names, which it finds in the
first of its set's results' directories that holds the session
(ledare/spec/measurements/plots.rs, the crate `measurement_plots`, through the
API's extension `_plots`; specs.md, "A measurement type is a program of its own,
..."), opening the plot when the type first reads a value of the result, once
for that result, and reading the vectors by their positions, those that the type
asks for alone, each copied once into the bytes that NumPy reads; and, for the
Python that simulates in process, `_decode`, which reads the vectors that a
result that it decoded names of the very plot that its reader opened and found
their positions in (`stages::decoded_reading`), before the sessions' files are
removed, for the API's reader of memory (`_plots.MemoryPlots`) to hold. Every
result that Ledare decodes names its plot: a spec check's extractions', a
search's advances' and a spec view's show calls', their answering actions given
the results' directories that the action that wrote them read; the measurement
API's test facade's, among directories that it keeps while its process lives;
and the in-process callers', their vectors held in memory (specs.md, "A spec
check's extractions, a search's advances and a spec view's show calls name each
analysis's plot ...", and "A request of a type's calls has one form of a result,
..."). What a plot's file says wrong is the data's, in words that name the plot
and its request and no path, so that a report or a reading that records them is
the same wherever it is made; what the filesystem fails to give, a file that
won't open or map, or its metadata, is the machine's (`Unread::Io`), which fails
the action: the reader says which, `ReadError`'s `Fault`, rather than its
callers telling by its words, which the runner's decoder and the type's program
read. A plot that the reader refuses keeps the class or kind that a raw plot
that didn't parse had for each reader's callers, so that what a reading records,
what fails an action and what a report raises again stay as they were, and only
the words are the Arrow reader's: sign-off's readings record a `RawFileError`,
the runner's decoder gives `Unread::Data`, and the Python's `_decode` raises a
`ValueError`. A plot's file of no bytes holds no plot (`Opened::Empty`), as a
raw file of no bytes held none, and each reader says so in its own words as it
did: sign-off's an invalid analysis, a `ValueError`; the runner's decoder that
the result isn't one plot of its analysis; the operating point's reader "0
plots"; the curves none. Each reader opens a plot where it reaches its analysis,
as the readers of raw plots decoded the analyses in order, so that the first
fault found is the one found before; but a type's program, given a result that
names its plot, opens it where the type first reads a value of that result, and
not at all of a result whose values it never reads, so that a type is given what
it reads alone: the runner's decoder checks the result's request, its analyses
and that each output is there, then opens and decodes each plot in turn; the
curves keep the other analyses' curves of a session whose plot doesn't read; the
operating point's view reads the listing's mark of a failed capture before it
opens the plot. A name that a plan, a request or a caller gives is joined onto a
session's or a pool's directory only where it is one entry's name
(`results::component`; the compile program's markers likewise), so that no name
leads out of it. A plot is read through a map of its file, which is sound only
while nothing modifies or truncates the file, so that promise is made once,
where a session's or a pool's directories are given: `Stages::new`,
`Stages::read` and `Session::read` are `unsafe`, and so is each function of a
library that takes such directories and ends in a map, up to each program's
`main`, which says why it holds: the action's inputs, which no build changes
while it runs (or a test's own directories). A session read `copying` reads its
protobuf whole into memory, as any read does, and each plot of a private copy of
its file, made as the plot is reached by the reader's `private_copy`, which
`waveforms_dump` uses too: a file of mode 0600 in a directory of mode 0700, the
file unlinked and the directory removed before the plot is copied into it, and
refused, with words that say so, where either removal fails, so that no other
process can name what it maps. That rests on an assumption, which it states: the
copy's mode excludes other users' processes, and a process of the same user that
opened the copy while it was empty, before the unlink, could still write through
what it opened, which no file's permissions prevent; the framework trusts the
processes of its own user. It reads in `read`'s order and holds each plot to the
same checks of an Arrow file, so that a plot that a read of the map refuses for
what it holds it refuses in the same words; what the filesystem fails to give it
may fail of in other words, as it copies a file where the other maps it; and,
besides, it fails as the machine's where it can't make a plot's private copy, as
where the system's temporary directory can't be written. A Python function can't
be `unsafe`, so the bindings that take a session's or a pool's directories
(`_decode`, `_runner`) are private to the framework: `_decode` reads of copies
but where its caller says that the directory is one that the framework made and
keeps (decode.py's `_Owned`, of which sessions.py's `simulated` and `kept` read
a batch in place). The plots' extension of a type's program, `_plots`, is
private to the measurement API, which a type's code may not import or name as an
attribute (its purity test, a detector of mistakes that reflection gets past),
and reads each plot of a private copy of its file, by `measurement_plots`'s safe
`Directories::copying` and the reader's `private_copy`, but where its caller
says, by `in_place`, that no file reached through its directories, whatever
links lead to it, is modified or truncated while it reads them, as a name in a
directory may be a link to a file elsewhere, as each of a Bazel action's inputs
is in its sandbox; then it maps in place, by the unsafe `Directories::new`.
Program.py's `serve` alone says it, of the directories of the program's command
line, whose caller the program's contract holds to that promise: a Bazel
action's inputs meet it, links and all, and a caller that isn't an action meets
it with directories that it made and keeps, or copies. Their oracle is the
tests' own reader, ledare/sim/raw_testing.py, which unpacks each value from its
offset and assigns a complex value's parts as the file holds them:
`raw_plot_test` holds `raw_plot` to it bit for bit on ngspice's own plots;
solver/kernel_test.py holds each Arrow file that the kernel writes to the raw
plot that its stand-in for ngspice wrote, bit for bit, signed zeros, infinities
and NaNs with payloads among them, of real and complex plots, and of a plot that
repeats a name in capitals; and
`//ledare/spec/measurements/framework:decode_test` holds each decoded
`AnalysisResult`, read through each reader that a type reads one through, of the
files and of the vectors held in memory, and lazy `Result` to it bit for bit
across Op, Dc, Ac, Tran and Noise, of ngspice's own plots replayed through the
kernel (ledare/sim/session_testing.py, `simulated`), so that the decoder reads
the very plots that the oracle reads. `Result` converts a complex series as
rawfile.py's reader did until step 8 of proposals/done/measurement_api.md,
`real + 1j * imag`, and `decode_test` holds that conversion of signed zeros,
infinities and NaNs to the bits that rawfile.py gave on main before step 8.
_Rejected:_ the kernel's reader made public (it validates and converts, and its
crate is the kernel's); a reader in the verification view's crate (a second
reader of the format for the next tool to copy); the plots read in Python (the
view is Rust); the kernel's raw plots kept, in a protobuf, as before (each
reader copied a whole plot twice, and the kernel held each twice); an action
after the kernel's that converts a result's plots (every result on disk twice:
the proposal's Decision 6); a path in a plot's error (a report's bytes would
depend on where its action ran).

**A simulated series is an Arrow IPC file, which the crates `waveforms_write`
and `waveforms_read` of ledare/sim/waveforms write and read, and which no other
code of Ledare names an Arrow type of but a third crate of that package,
`waveforms_table`, which writes a table of strings, numbers and nulls, a look's
(proposals/done/looks.md, step 4), and the look's Python targets, which read a
look's tables with PyArrow (proposals/done/looks.md, step 5).** A plot is one
file: a float64 column for each vector, or two of a complex plot, its real part
and then its imaginary part, in the plot's order; never null, without
compression or dictionaries; its messages and buffers aligned to 64 bytes. The
schema's metadata holds `ledare.waveforms.plot`, the plot's name, its role, and
`ledare.waveforms.version`, `3`; a field's, `ledare.waveforms.name`,
`ledare.waveforms.kind` and `ledare.waveforms.unit`, its vector's label, kind
and unit as the next entry gives them, and, of a complex plot,
`ledare.waveforms.part`, `real` or `imaginary`; a field's own name is the
vector's, or `real(<name>)` and `imag(<name>)`, so that a name that a plot
repeats repeats a field's. A caller may add keys to a plot's schema's metadata
beside the format's own, each once and none of them the format's
(`waveforms_write::write_points_with`, `write_columns_with`): a look's block and
PDK in its plots' tables, and the mark of a plot of an analysis that its session
records as failed, `ledare.waveforms.failed`, `aborted` or `failed after`
(proposals/done/looks.md, step 12), which the solve program writes of each plot
of a failed analysis, of the rows that ngspice stored or none; the reader
refuses a marked plot unless its caller asks for one
(`Waveforms::open_as_stored`, `open_file_as_stored`), so that a reader that
never looked at what its session records can't measure an analysis cut short,
and a plot without keys is the bytes that the writer wrote before them.
*Rejected:* a key of a plot's own in `Plot` (every writer's literal would name
it, a kernel's and a test's); the mark left to the session's record alone (a
reader that opens a plot by its file, as a sign-off check's, would read a
cut-short one). Each version is a cutover from the one before: the reader
refuses every other version, in words that name the file's version and its own,
and no reader of Ledare's reads a former one, as a plot is a build's output that
the solve program of the same commit writes. Version 2 was a cutover from 1,
whose names and kinds were ngspice's, as step 6's gate lists the commit before
with that commit's own readers (proposals/done/pdk_packages.md, "Version 2, a
cutover"); version 3 from 2, whose labels joined a path's parts by `.` and
escaped a dot inside one (proposals/done/names_and_terminals.md, "Vector
labels"), which reran every simulation, as the kernel writes the labels. A
record batch is a range of consecutive points, every one but the last of
`max(8, (8,388,608 // (8 × C) // 8) × 8)` rows, of `C` float64 columns, a
complex vector's two among them, and the last of the rows left. The writer
states its options, `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`,
which leave no compression and the library's handling of dictionaries, which no
float64 column uses, so that no default of the library can move the bytes; the
format fixes the rows, so that two writers write the same bytes, at a multiple
of 8, so that no column's slice is padded; and `pinned_bytes_test` holds the
bytes of two small files, so that an upgrade of arrow-rs or a change of the
options that moves them is seen before it merges. The writer reads values in
ngspice's layout, a batch's points at a time, turns them into columns and writes
them, holding the batch that it reads and the batch that it writes
(`memory_test`). The reader maps the file and requires what the writer writes,
saying what is wrong where a file differs. What it checks when it opens a file,
before it decodes a batch, read.rs lists in full (`open` and what it calls);
this entry gives the outline and the reasons. It checks, among the rest: the
magic padded with zeros to 64 bytes, and the schema's message there, without a
body, which agrees with the footer's schema, both little-endian (arrow-rs's
conversion drops a schema's endianness, so that a big-endian file would read
wrong values); each field float64, never null, named as its metadata names it;
every message, body and buffer within the file, so that a file cut short is an
error and not a fault, and at a multiple of 64 bytes, which arrow-rs's
`with_require_alignment` doesn't check (it holds a buffer to its type's own 8
bytes, and refuses rather than copies); each batch's body the length that its
message and the footer both state, one node for each column, each of the batch's
rows and a null count of zero, and each column of it two buffers, its validity
and its values, whose values' buffer holds the batch's rows, in checked
arithmetic, as is the sum of the batches' rows; and each batch's buffers in
their columns' order, each beginning at or after the end of the one before, none
overlapping, as the writer lays them out, so that no two columns read the same
bytes. The batches lie one after another from the schema's message, in the
footer's order, then nothing or arrow-rs's end-of-stream marker, then the
footer, as the writer lays them out, so that no footer entry names a batch twice
or one that overlaps another, the schema's message or the footer; and each
batch's message is framed to end where the footer says that its body begins.
Each flatbuffer, the footer and every message, is verified with limits that its
own length sets: tables, a quarter of its bytes and one more (`length / 4 + 1`),
as a table takes four bytes at least, rather than the library's million, which
the schema of a plot of 300,000 vectors exceeds; and an apparent size of four
times its bytes, rather than the library's 2 GiB, as the verifier charges a
shared vtable again at every table that uses it and each offset of a vector of
tables twice, so that a schema's charge exceeds its size: 1.36 to 1.41 times for
the writer's schemas, measured on 100,000 columns, which a column's tables
account for (about 156 bytes charged about 220). Both limits keep the verifier's
work proportional to the file, however its tables share. The format states no
maximum of columns; what bounds a plot's width is FlatBuffers' own limit of 2
GiB on a buffer, which a footer's length, an i32, states, and which the writer
can't exceed. Then it decodes every batch once, every column, with arrow-rs's
own decoder and the alignment required, dropping each before the next, so that
whatever arrow-rs would refuse of a column read later (as a batch's variadic
buffer counts, which `open` accepted until a review found it) it refuses now, as
does what a later arrow-rs adds to the checks of the path that a whole decode
and a projected one share, and verifies that each non-empty column's decoded
buffer borrows directly from the byte offset in the map stated by the batch's
flatbuffer `buffers` vector: where `open` returns a file, any vector, column
slice or point of it reads without an error of the file's. Decoding reads no
value, only each batch's metadata: 0.05 s and about 1 MiB allocated for a plot
of 810 vectors and 276,600 points in 215 batches. Each opened batch retains only
its starting row, body offset, flatbuffer `buffers` vector offset, and row count
(32 bytes per batch); subsequent reads (`vector`, `column`, `column_from`,
`value`, `values`) binary-search the batch by row and index the mapped
flatbuffer `buffers` array directly in `O(1)` per batch per column, giving each
series as zero-copy `ScalarBuffer<f64>` slices of the map without re-running
`FileDecoder` (whose `RecordBatchDecoder::skip_field` walks all `C` schema
fields per batch even under a single-column projection, causing `O(C² · B)`
scaling on wide sign-off plots). *Rejected:* caching a heap table of
`(batch, column)` offsets at `open` (uses `O(B · C)` heap memory when the mapped
flatbuffer `buffers` array already supports `O(1)` random access); dropping the
one-time `arrow-rs` full-batch decode at `open` (loses defense-in-depth
validation against forged files and `arrow-rs` invariants). Its `open` and
`open_file` are unsafe, as `memmap2`'s mapping is: their caller promises that
the file is neither modified nor truncated from the call until it has returned
and everything read of it is gone, whether it returns the file or an error,
which a Bazel output meets while the build that reads it runs, and which no API
can enforce on another process; a file that another process may rewrite is read
from a private copy, which the reader makes (`private_copy`, which the runner's
`Stages::session`, a type's program's `_plots` and `waveforms_dump` use): a file
created with mode 0600 in a directory that it creates with mode 0700, both
unlinked before anything is copied into it, so that no process of another user
can reach it and, once unlinked, none can name it; a process of the same user is
outside what a file's permissions can exclude. Its errors say whose they are
(`Fault`): the machine's, a file that won't open, its metadata or a map that the
system refuses, and the data's, all else. The reader is a crate apart from the
writer, as `raw_plot` is from the kernel: the kernel is to link the writer, and
then an edit of the reader reruns no simulation, and the kernel links no map and
no decoder. The writer links `arrow-ipc`, `arrow-array`, `arrow-buffer`,
`arrow-schema` and what they need, 25 crates, the reader `memmap2` besides, from
a crate repository of their own, `@arrow_crates`, pinned exactly ("Rust crates
come from crates.io through crate_universe, ..." in
[PDKs and tools](pdks_and_tools.md)). `waveforms_test` holds both to the tests'
own reader of raw files, raw_testing.py, bit for bit on ngspice's own plots, of
every analysis, a noise analysis's spectra and totals among them, signed zeros,
infinities and NaNs among their values, real and complex, and a vector saved
twice. The figures behind the choices are the prototype's of the Arrow waveforms
proposal (proposals/done/arrow_waveforms.md, "The prototype", on a plot of 810
vectors and 276,600 points): arrow-rs's mapped reading copies nothing and its
validation reads no value; batches of 8 MiB hold the writer to about 20 MiB,
where 64 MiB took about 130, and their metadata, 48 bytes a column, to 0.48% of
the file, where 1 MiB took 3.8%; a column is 215 slices; and pyarrow, Arrow's
C++ library, read the files bit for bit. The kernel writes a session's plots so,
a batch of points at a time (ledare/toolbox/ngspice/docs/decisions.md, "A solver
action runs the kernel alone, ..."), and every reader of a result reads them
through the reader ("ngspice's raw plots are read by the solver's kernel, ..."),
a measurement type's program among them, through the API's crate
`measurement_plots`, which names no Arrow type either. The third crate,
`waveforms_table`, writes a look's tables of calls, figures and plots: utf8,
float64 and int64 columns, each nullable, with the schema's and the fields'
metadata that its caller gives, in the keys' order, in one record batch, written
with the plot's options; and its testonly `table_dump` prints one, for the tests
that read a look's tables without PyArrow. A look's table of a plot,
`plots/<n>.arrow`, is a plot, which `waveforms_write` writes, so that one reader
reads both. The table's writer is a crate of its own, as the kernel links the
plot's writer, and in the plots' package, as it is the third thing of Ledare's
that writes Arrow (proposals/done/looks.md, "How the code is laid out"). The
look's Python targets alone import PyArrow: the library
`//ledare/spec/look:tables`, which maps each of a look's files and gives it as a
`pyarrow.Table`, and what a look's `<name>_python` runs; a measurement type's
program and every other reader of a plot of Ledare's read through
`waveforms_read`, so that a type's results stay the Rust reader's, which holds a
file to what the writer writes, and an agent's script reads a look's tables with
the reader that the Arrow waveforms proposal held to them bit for bit ("PyArrow
is pinned in Ledare's universal lock, ..." in
[PDKs and tools](pdks_and_tools.md)). *Rejected:* a file of Ledare's own, an
index and raw columns (about a hundred lines, nothing in the kernel's closure,
but no other tool reads it, where an agent or a person may want to); Parquet
(its pages are encoded and compressed, so a reader decodes them into memory: a
format for storage, not for mapping); compression (a compressed buffer is
decoded into memory, and simulated doubles compress little: the prototype's plot
by 5%); one table for every result, a row for each vector and a list of its
values (a batch couldn't be a range of points, so the writer couldn't write a
plot a part at a time); the library's default options (a default that changed
would move the bytes unseen); the writer and the reader in one crate (the kernel
would link the map and the decoder, and an edit of the reader would rerun every
simulation); the table's writer in `waveforms_write` (the kernel would link it,
and an edit of it would rerun every simulation) or in `ledare/tables`
(sign-off's rendered tables, another thing); a look's tables of float64 columns
alone, as a plot's (a call's id, its status and its error are text, and a field
that its type left unset is a null).

**A vector is identified by its plot's role, its quantity and its path; its
label is its identity written with its path's parts joined by `/`, as a
reference joins them, each part escaped, and its Arrow field's name is that
label or `real(<label>)` and `imag(<label>)` for a complex plot.** Every
identity is a function of the lowered deck and the simulator's configuration
alone, never of simulation-only annotations, so simulations that lower to
identical decks share one name table (`ledare/sim/names`,
`ledare/sim/vector.proto`; proposals/done/pdk_packages.md, "Ledare's names" and
the user's decisions 24 and 26):

- **The plot's role** is `op`, `dc`, `ac`, `tran`, `noise` (spectra), `capture`
  or `noise_totals`, and becomes the plot's name (`ledare.waveforms.plot`). A
  name table belongs to a role, so a fixture net `onoise_total` (quantity
  `voltage`, path `[onoise_total]`, label `v(onoise_total)`) in `op`/`noise`/
  `capture` stays distinct from the integrated total output noise (quantity
  `output_noise_total`, empty path, label `output_noise_total`) in
  `noise_totals`.
- **The quantity** is non-empty lower-case ASCII letters, digits and `_`
  (`time`, `frequency`, `sweep`, `voltage`, `current`, `channel_current`,
  `saved_<word>`, `output_noise_spectrum`, `input_noise_spectrum`,
  `output_noise_total`, `input_noise_total`, `noise_total`,
  `thermal_noise_total`, `flicker_noise_total`, `no_operating_point`). Each kind
  (`time`, `frequency`, `voltage`, `current`, `voltage_density`, `none`) carries
  its single unit from `ledare/quantity` (`s`, `Hz`, `V`, `A`, `V/Hz^(1/2)`,
  `1`).
- **The path** is a list of components, never one joined string: instance cards
  from the deck's top level outermost first, then the net, source or device
  inside the innermost subcircuit; empty for a whole-analysis quantity. A net or
  node keeps its name whole as written, and a node inside an external or
  extracted body keeps the body's name whole as one component (`XX1.mid`, so
  `v(DUT/XX1.mid)` for both probes `DUT/X1/mid` and `DUT/XX1.mid` after layout;
  decision 26). A card drops its leading SPICE element letter if what remains is
  a strict Ledare name (`[A-Za-z_][A-Za-z0-9_]*`, no trailing newline) and no
  other card in the same subcircuit (or the top level) claims the same name,
  ASCII case-folded, by its whole name or its name without its letter; otherwise
  it keeps its whole name (`XDD1` beside `DD1` stays `XDD1` while `DD1` becomes
  `D1`, whereas `XDD1` beside `XD1` becomes `DD1`; `Ckeep` beside `Rkeep`,
  `X0`/`C0`/`R0`, and `VX0_gradient` beside `RX0_gradient` stay whole). A device
  that a PDK cell builds inside a card is the card alone when the cell builds
  one device, and `[card..., device]` when it builds several.
- **The label** is computed by one function (`sim_names::label`, decision 24):
  each `\`, `/`, `(`, `)`, `[` or `]` inside a path component is prefixed with
  `\`, components are joined with `/`, the references' "inside"
  (proposals/done/names_and_terminals.md, "Vector labels"), and the quantity
  takes one of four forms: `<quantity>` without a path, `v(<path>)` for
  `voltage`, `i(<path>)` for `current`, and `<path>[<quantity>]` for any other
  quantity with a path (`v(DUT.mid)` of a top-level net beside `v(DUT/mid)` of
  `mid` inside `DUT`, `v(DUT/X1/M1.d)`, `v(DUT/XX1.mid)`, `v(DUT/d\[3\])`,
  `DUT/M1[saved_igs]`, `METERED3[channel_current]`). A dot is a part's own, a
  net's that a pin names or an extracted block's flat net's, and isn't escaped:
  the separator is. `sim_label` states the separator rather than linking the
  references' crate (`circuit_references`), as the solver's kernel links it and
  an edit of the references' crate would then rerun every simulation;
  `names_test` holds the two equal. Because a quantity contains no escaped
  character and each form ends in its own unescaped delimiter, no two distinct
  identities share a label. The label is stored in `ledare.waveforms.name` and
  the Arrow field's name (`real(<label>)` and `imag(<label>)` for a complex
  plot's two columns); readers construct labels by this function and compare
  them whole, never parsing labels, and a vector ngspice writes twice keeps two
  columns of one label.

*Rejected:* separate metadata keys per identity part (quantity plus one key per
path component) with an unescaped visible label (two columns could show one
visible label and every reader would compare several keys; decision 24); joining
paths by `.` without escaping or components (`DUT.mid` at top level and `mid`
inside `DUT` would collide); joining them by `.` with each part's dots escaped,
SPICE's notation, which version 2 wrote (a label spelled a path otherwise than
every reference of Ledare's, `v(DUT.X1.M1\.d)` of the probe `DUT/X1/M1.d`, and a
reader that built one of a probe had to rewrite its slashes); the label applied
after the solver's action, by a step that renames a plot's vectors, so that a
change of it reruns no simulation (every result on disk twice, which "ngspice's
raw plots are read by the solver's kernel, ..." rejected); parsing an extracted
body's node name as a schematic path by splitting leading `X<instance>.`
prefixes (`v(DUT.X1.mid)` would misread a flat net named `XX1.mid` that belongs
to no instance `X1`; decision 26); one name table for a whole request rather
than per plot role (a net `onoise_total` and the noise totals' `v(onoise_total)`
would collide); putting a simulation's own names in its session's table
(simulations of one member may spell a probe differently or carry different
annotations, and splitting members would change session grouping); a custom
label form per quantity such as `noise(output)` (the four-form rule covers
future quantities with no table to keep); always dropping a card's element
letter (collides `X0`, `C0`, `R0` and `Ckeep`, `Rkeep`); dropping the letter
whenever the remainder is a name and refusing collisions (rejects existing
fixtures such as `Ckeep` beside `Rkeep`); and always keeping a card's whole
SPICE name (leaks SPICE element letters such as `XDUT` and `VVDD` and PDK MOSFET
forms `XM1`/`MM1` into every label).

**A session's deck is run by hand by a tool of its own, each ngspice PDK's
`<simulator>_session_deck`, outside every build and every solver action's key:
it finds a session's request on disk, writes its deck with the PDK's models, and
runs the bundled ngspice on the deck as edited, writing each raw file's plots as
Arrow files with ngspice's names.** Agents of a downstream project unpacked
requests by hand, again and again, to perturb a simulation: coupling capacitors
removed, `.ic` and `uic`, `reltol`, `method=gear` or SPARSE, floating nodes tied
through 1 GΩ, a transient extended, an aborted activity run again from time 0.
Each found its request by size, decoded its protobuf with a varint reader of its
own, built the PDK's models with `--remote_download_outputs=all` and ran ngspice
outside its environment. The tool (ledare/toolbox/ngspice/session_deck,
docs/simulations.md, "Running a session's deck by hand") does that once: `list`
walks a directory for pools' directories of requests,
`<pool>/<set>_requests_<stage>/<digest>.binpb`, which every kind of pool shares
(ledare/spec/simulation.bzl, `_compiled_stage`), and reads each pool's indexes
and simulations for what each session holds; `deck` fills the placeholders as
the kernel does; `run` gives ngspice the kernel's environment, in a process
group of its own that a deadline kills whole, and converts what the run wrote of
each raw file of the directory, whatever its name, through the writer that the
kernel uses (`waveforms_write`). A raw file's version is its contents' SHA-256,
before the run and after it, never its metadata, which a copy can keep while the
contents change: a new or rewritten file, or one whose `write` ngspice states,
is converted whole, a file that grew after its earlier contents, as
`appendwrite` writes, from its first new plot, and any other not at all. The
program writes into the directory's `out/`, which it owns, and removes only the
plain file names that its record there gives, each where it still holds the
contents that the record hashes, refusing a link, a foreign file or a changed
one; so an agent's files, an earlier run's kept to compare or one of its own
under a tool output's name, are never removed or converted as the new run's.
Each file is recorded pending before it is created and hashed once whole, and a
pending file is removed whatever it holds, and the record is written to a
temporary file that is renamed over it, never torn, so that a run that an
agent's loop kills leaves nothing that blocks the next. SIGINT, SIGTERM and
SIGHUP, as Ctrl-C and a shell's timeout send, kill ngspice's group before the
program ends; SIGKILL can't be caught, and leaves ngspice to finish its deck,
though the next run still proceeds. It refuses an unpadded plot, whose values no
header ties to their vectors, rather than put a value in another vector's
column. The program is built per PDK by `ngspice_simulator`
(ledare/toolbox/ngspice/defs.bzl), with the runfiles paths of the bundled
ngspice and the PDK's sets of models, so that building it brings the models to
disk however a cache answered the pools; a pool's requests, indexes and
simulations that a cache left off disk come to disk by the pool's build with
`--remote_download_regex`, which the tool prints when requests, indexes or
simulations are missing. It links the kernel's crates of protobufs, words and
writing as they are and changes none, so no solver action's key holds it
(//ledare/toolbox/ngspice:kernel_closure_test), and nothing reads or caches what
it writes: its results find a cause and are no evidence for a spec or sign-off.
*Rejected:* loosening the kernel to run an edited deck (the kernel is in every
solver action's key, and its strictness, the compiler's commands alone, each
plot held to its request's table, each statement bound to the request's
analyses, is what makes a pool's results trustworthy); Ledare's names and units
in the tool's Arrow files (an edited deck's saves are in no request's table, so
they have none, and one rule for every vector reads more plainly than names that
change with the edit); one program for every PDK given the models' directory
(the models of a cached pool aren't on disk, which was the downstream agents'
second step by hand); and a proposal (the tool changes nothing that a build
reads, and its design fits in this entry).

## Running bench measurements in Bazel

Decisions on the toolbox's ngspice compile program (`ngspice_compile`, on the
deck compiler, `sim_compile`, and the merging of `preparation_merge`) and its
solve program (`solver_kernel`) live in
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#compile-program-and-solve-program).

**Bench measurements declare solver work before checks run.** A test names each
measurement that it reads in its `measures`, its bench's instances, and reads
its result by that name; a sign-off check's own measurement is its planner's, of
every sign-off check a Rust `Measurement` of the stages that every sign-off pool
shares (ledare/signoff/measure/prepared.rs), the symmetry test's calibration
among them; of a bench of data, each measurement type's program plans its
instances' simulations as data and extracts their results, and the runner
gathers those plans into the pool's rounds, each stage a file of simulations in
Ledare's format, which the PDK's compile program compiles into its sessions'
requests (`LedareCompile`; specs.md, "The runner's pool is the Python pool's
rounds, ..."). Population declarations own Monte Carlo and gradient cases.
Undeclared calls fail instead of executing a solver. Adaptive measurements use
explicit protobuf state and bounded Step/Done transitions, each invoked once
after its preceding results. The public immediate simulator and condition
sampling APIs are removed. Sweeps execute the same declared protocol.

Bazel plans requests before sharding checks and gives each distinct complete
solver session one action, the solver target's, which every pool, stage and
block that asks for it shares ("A solver session is keyed by its request, ...");
a block/PDK/netlist pool is one name, a target of each round. Canonical protobuf
requests and a small circuit-independent kernel isolate solver cache keys from
the framework, the bench and the spec, and from the runner and the measurement
types. Ordered analyses and seeded session grouping retain their existing
numerical semantics. Raw numeric payloads are persisted with volatile headers
removed. Model files and initialization remain explicit solver inputs;
post-layout planning still requires verified extraction. A fixed BUILD stage
capacity bounds adaptive action expansion; request counts use map_directory. The
shared pool means a cold method-specific test builds the pool's simulations.
*Rejected:* replaying specs to discover requests (can repeat expensive arbitrary
computation); method names as orchestration strings (poor navigation and
typing); serializing arbitrary domain objects (unnecessary restrictions on bench
results); independent request pools per shard (duplicates solver work);
including full framework runfiles in solver actions (defeats caching); splitting
seeded sessions or merging approximately similar analyses (can change numerical
semantics; requests that differ only in their sources' values share a session
exactly, ledare/toolbox/ngspice/docs/decisions.md, "Requests that differ only in
their testbenches' own sources' DC values ...").

**A solver session is keyed by its request: every pool's stage's sessions are
solved by one target, //ledare/sim/sessions:solve, in a configuration that a
label flag, `which`, sets to the stage's round, under paths that name no pool
and no stage, whose solver actions support path mapping, which this repository's
.bazelrc and the project template's turn on for them alone.** A pool is a target
of each planning round, `<pool>_plan_<n>`, the last the pool's own, and of each
stage's results, `<pool>_results_<n>`, which enters the solver target with
`which` set to the round (`to_round`, ledare/sim/sessions/sessions.bzl); each
round is entered with `which` reset (`sessions_reset`), so that it, and what it
reads, is analysed and built once in the build's configuration, whichever asks
for it. The solver target links the round's requests of each set of the PDK's
simulator's models under its own `<set>_requests` and solves them into
`<set>_results`, one `LedareSimulate` a session, each session's result a
directory of its name, the SHA-256 of its request's bytes, its protobuf,
`<session>/session.binpb`, and each plot's Arrow file, `<session>/<file>.arrow`,
which the template declares one by one, as Bazel 9.3.3's template has no
`declare_subdirectory`, from the markers of the plots that the stage's compile
program writes (`plots_<n>`, `<session>/<file>.arrow`, linked as the solver
target's `plots`), in their names' order, a spawn's inputs its request and the
models alone (proposals/done/arrow_waveforms.md, "Results"), each path a File of
the action's arguments, so that with `--experimental_output_paths=strip` every
pool's and stage's spawn for a request has the same paths,
`bazel-out/cfg/bin/ledare/sim/sessions/solve/...`, and the same key: the
request's bytes, the copy of the models that it simulates with, the kernel's
closure, the action's environment and command line, and the execution platform;
not the pool, its stage, its block, its package or the configuration that names
the stage. A session that one pool simulated is then a disk or remote cache hit,
or deduplicated in flight, for every pool, stage, block and branch that asks for
it (the lead's decision 6 of proposals/done/bazel_sweeps.md, its Decision 1,
option B). The PDK's solve program (`PdkInfo.simulator.solve`) and its sets of
models (`PdkInfo.simulator.model_sets`, each by its name: the ngspice
simulator's `ordinary` and `mismatch`, whose names the simulator states and
Ledare checks at analysis) reach the solver target from the round, which its
pool's rule reads from `PdkInfo.simulator` (`_SessionsInfo`), in the round's
`sessions_reset` build configuration, so that no round's setting reaches the
exec configuration that builds the solve program, which a Starlark flag
otherwise does, and the solve program, the models and the solver target's other
inputs are built once (the lead's decision 7, the effect of the forwarding rules
that it chose, without a target of their own). The pool's later rounds, its
readers and its reports read each stage's results where the solver target wrote
them, in the configuration of the stage's round, through `<pool>_results_<n>`,
which also removes their stale results ("Stale results are removed ..."); the
pool keeps its name and every other path, so its first round's actions kept
their keys when the solver moved. An aspect that follows every attribute visits
the solver target in each round's configuration, so what such an aspect depends
on itself is entered with `which` reset: the inventory of judging libraries,
which `no_judging_test`'s aspect reads, configured the judging libraries'
dependencies again in each round's configuration, 179,273 targets for the
inverter's package where main configured 69,977, and the whole repository's
analysis ran out of a 15.5 GB heap, where with it the repository analyses with
710 MB retained, 69 MB more than before. The two lines are the template's
default, and a project's to remove (proposals/done/looks.md, step 2): a pool of
a look's own then shares a check's sessions, and their cost is stated beside
them in project_template/.bazelrc, that they act on the project's own actions
that opt into path mapping too, change the keys of every Rust, C++ autoconf and
Clippy action once, and fail the solver's actions under
`--spawn_strategy=local`. Without them a session is keyed by its round's
configuration, correct, and simulated again in each pool and stage that asks for
it. A project made from the template before they were set keeps its own
.bazelrc, and sets them itself. Path mapping needs a sandboxed or remote spawn
(`--spawn_strategy=local` fails a `LedareSimulate`), and the flag is
experimental: //ledare/sim/sessions/sharing_test, in `bazel test //...`, holds
that two pools' sessions of one request, at stage 0 and at stage 1, have one key
where the build maps paths, by a stand-in for the kernel that writes its command
line, environment and inputs, that two requests that differ by a byte don't, and
that without path mapping each round's has its own; so an upgrade of Bazel that
changes path mapping fails it. //ledare/sim/sessions/stage_edit_test's
`check.sh`, run on demand, holds the same of a pool of two given stages that
gf180mcuD's compile and solve programs compile and solve (`compiled_pool`): an
edit of stage 0's simulation reruns stage 1's `LedareCompile`, which reads stage
0's state, and stage 1's solves, whose requests keep their bytes, are hits of
the disk cache, as Bazel's execution log of the build after the edit says.
*Rejected:* remote cache key scrubbing (an output's path stays in the key, and
scrubbed actions never execute remotely); one store of every pool's stage `n`
(every pool's stage waits for every other's stage before it, and a block's build
analyses every block's); a store of sessions outside Bazel (Ledare's own cache
beside Bazel's); iterated builds (a sweep's alone, as a block's build is one
graph); the stage's number in the solver target's directories (a request at two
stages was two keys); forwarding rules on the kernel and each PDK's copies of
the models in the solver's package (the round, entered in the build's
configuration, has them already, as its pool's attributes, and a target per PDK
in the solver's package would name each PDK there);
`--incompatible_exclude_starlark_flags_from_exec_config` (a line that every
adopting project's .bazelrc would need); the solver target's results linked back
under the pool's paths, `<pool>/results_<n>`, so that its readers' keys would
have stayed (a `map_directory` that expands to no action, as a stage's empty
`mismatch_results`, leaves no directory on disk, so the link dangles and its
action fails, and Bazel 9.3.3's template context can't link a file); a copy of
the round's requests into the solver target (a link gives the same paths and
contents, which are what the key holds, without an action);
`--experimental_output_paths=strip` alone (it changes the bytes of every Rust
binary once, for no sharing that sessions need); a rule that refuses a build
without path mapping (no rule can read the option, and sessions without it are
correct); the lines commented out in the template (a pool of a look's own, or a
sweep's variant, would simulate again every session that its block's check
simulated, for want of two lines that most projects can have).

**A pool's stages are declared by the number that its block or its variant
states: a block's `simulation_stages`, and a variant's, which states its block's
where it isn't Ledare's default, 1, and whose `name` fails to analyse where the
number differs from its block's provider; a pool of a look's own, by the number
that the look's target states, its `simulation_stages`, and not its block's.**
As each stage's sessions are solved by the solver target in the configuration of
the stage's round ("A solver session is keyed by its request, ..."), each round
and each stage's results is a target, which the macro declares when BUILD files
load, where a variant's BUILD file can't read its block's schedule; so the
variant states the count, `simulation_stages = 4` of a variant of the
StrongARM's, and its `_block` checks it against its base's LedareBlockInfo,
failing with the block's count and what to state (`_stated_stages`): "... states
no schedule, so its pools have Ledare's default, 1 stage, but its block, ...,
has 5 stages: state `simulation_stages = 5`, as no variant's BUILD file can read
its block's". Every round of a variant's pools reads the variant's `name`, so
none is built past the check, and each holds the count that it was declared by
to the schedule that it plans in (`_round_of`). A variant of a variant states
its block's, its block's block's; a sweep states the swept block's for each
variant that it makes, and its children's, and the error names the sweep and its
argument. So a variant can no longer schedule its pools otherwise than its
block, which none of this repository's did, and adding a stage to a block breaks
each variant of it in every package until it says so, as removing a layout does.
The sign-off pools' counts are their checks' own, constants (`SYMMETRY_STAGES`,
the electromigration check's two). Because a block's BUILD file cannot read
`PdkInfo.pools` at loading time (and what a PDK lists decides no target,
blocks.md), the toolbox's layout pool (`electromigration_simulations`, together
with `_pool_readings` and the `"pool"` `_planned_answers`) is declared for every
PDK and inspects `PdkInfo.pools` at analysis time: where a PDK lists no pool of
a given kind, those rounds, `//ledare/sim/sessions:solve`, `_stage_results`,
`_pool_readings`, and (when the PDK lists no layout pool) `"pool"`
`_planned_answers` declare no actions and return empty providers, the pool's own
last round with `SimulationsInfo(listed = False)` (so
`//ledare/spec/gate:pool_gate` skips the pool via
`//ledare/spec/gate:unlisted.bzl%unlisted_pool` while still refusing any active
pool with a missing stage plan), leaving the listed path (`sessions_reset`,
`_solve`, `requests_<n>`, and every listed action's key) untouched. Where the
`electromigration` pool is listed, `_pool_readings` declares outputs for the
PDK's listed tools that read it (including `hot_carriers`, whose channel
currents are saved in the same electromigration activity transients).
//ledare/tests/scheduling_test's five-stage block, a variant of it and a variant
of that variant each plan six rounds and solve five stages, and variants that
state four and none fail to analyse, saying so (the lead's decision 5 of
proposals/done/bazel_sweeps.md). A pool of a look's own, which the spec pool's
rule plans given the look (specs.md, "A query of a look's that simulates is
planned in a pool of the look's own, ..."), is declared by its look's target's
`simulation_stages`, 1 unless a measure's type searches, by which `ledare_look`
declares its rounds when BUILD files load, as a look's BUILD file can't read its
block's schedule either; its rounds are held to that count (`_round_of`, the
look's file named as its schedule's owner), and its first round gives the runner
that count, which refuses a search whose type needs more stages than it, as it
refuses a check's. So a look's count is what the searches that it plans need,
the most of their types' `max_stages`, and none of its block's: a look of the
StrongARM's `decisions`, a transient, plans in one stage where the block's pools
plan in four, and one of its `threshold`, whose type needs three, in three. A
search that a look's `seeds` leave no sample of plans no call and needs no stage
(proposals/done/looks.md, step 8). A check's pool is held to its block's
schedule as before, and its planning's arguments are as they were. *Rejected:*
the stages walked at analysis through the block's provider (it needs Bazel's
dormant dependencies, `--experimental_dormant_deps`, a flag that every adopting
project would set, and an experimental API may change in any release); a
variant's stages padded to the most that any block declares (a block may declare
more); the count read at analysis by one rule that declares every stage's
actions, as before (the solver target in a round's configuration is a target,
which must exist when BUILD files load); omitting layout pool targets at loading
time by requiring blocks to declare which layout pools each PDK lists (leaks PDK
check-list internals into every block's BUILD file); a pool of a look's own held
to its block's count, as a variant's is (every look of a block whose schedule
searches would state a count that its own searches may not need, and plan rounds
that copy, for a measure that doesn't search).

**A stage of a pool plans in one action: a planning action's time is almost all
its start.** `simulation_stages` states a pool's number of stages alone; each
planning round is one `LedarePlan` action, which plans every entry of the
catalog (the sign-off planners' in ledare/signoff/measure/prepared.rs, every
stored entry of a pool of a check of a layout, signoff.md's "A sign-off pool of
a check of a layout plans, simulates and reads one stored entry ...", and the
spec runner's), and the stage's `LedareCompile` action compiles its file of
simulations (ledare/toolbox/ngspice/docs/decisions.md, "The compile program
compiles a stage's file of simulations, ..."). The StrongARM and the double tail
planned in 16 batches a stage, and each batch took about as long as a round that
only copied finished work, as long as their variant's one action a round that
planned all of it: the batches bought no time, and cost 75 actions a pool (the
merge request that made the change measured them). A stage's plan didn't depend
on how it was dealt, as the merge that followed the batches then sorted the
invocations by id and keyed requests and sessions by digest, so the change reran
no simulation. *Rejected:* the batches kept, as a knob set to 1 (a number that
nothing needs, and that nothing measures before someone tunes it); batches for a
large catalog (no pool's planning takes long; one whose preparation did would
split that, not the start that every action repeats).

**A spec pool's first planning round prints what its first stage plans, by what
costs, so that a run's size is seen from its start (decided by the user,
2026-12-23).** A downstream charge pump's post-layout check of 1,128 sessions
took about 4 hours at 3 jobs, and was first estimated at 25 from its first four
sessions, which were its slow ones: nothing said how many sessions there were,
or of what. The runner's `gather` of stage 0 (main.rs, `planned_words`) writes
one line to its action's stderr: how many distinct simulations the stage plans,
each once however many calls plan it, as two that are one request are one
session, by the simulation that each call plans without its call's names and its
condition's labels (the block's own axes and the supply, whose values its
fixture holds), so that a few that it plans apart may still compile to one
request, which only the compile program knows; how many are transients, DC
sweeps and noise analyses, a simulation of several analyses counted by its
costliest, and how many of operating points and AC analyses alone; and how many
are Monte Carlo samples. It claims no sessions, which the PDK's simulator makes:
a Monte Carlo chunk's samples share one, whatever their analyses, and operating
points and AC analyses share one where only their sources' DC values differ
(ledare/toolbox/ngspice/docs/decisions.md, "Requests that differ only in their
testbenches' own sources' DC values ..."). Bazel shows an action's output where
it runs the action or fetches it from a cache, so the line comes before any of
the pool's sessions solves, and a round that is up to date says nothing. It is
the runner's, which knows each simulation's analyses whatever the PDK's
simulator, in its binary alone, so that no sign-off program that links its
library reruns. *Rejected:* a running mean of the sessions' times (Bazel times
them; a tool that reads its build events would give it, left until it costs
again); the compile program's count of sessions (a PDK simulator's program,
which each simulator would repeat); "each a session of its own" of the
transients and DC sweeps that the stage plans, as the first version said (calls
of one request, and a chunk's samples, share one: the inverter's 10 transients
were 5 sessions, the double tail's 314 after layout 160); a line of each stage
(a search's later stages are small, and the first gives the run's size); the
sign-off checks' pools (spec checks are what a reading runs again and again).

**A planning round whose previous plan has every invocation complete is copied
by a Rust program, which writes the bytes that the planner would write, and runs
the planner in every other round.** A pool's `LedarePlan` action runs
`preparation_plan` (ledare/spec/merge, plan.rs and copy.rs), with the round's
planner, the check's own program, and its arguments: where
`--simulation-previous` names a plan whose every invocation is complete, the
round would plan nothing, and the tool writes the plan that the planner writes
then (`copy::copied`: the plan's identity and its invocations by their ids, each
with its history, which the planners write them by, so that the copy needn't
know the catalog's order) and an empty file of simulations, of which the stage's
compile program writes an empty index; otherwise it replaces itself with the
planner (`exec`), with the same arguments and environment, so that the planner
is the process that Bazel started. The planner is a tool of the action, whose
runfiles the sandbox stages. Such a round started Python and imported the
block's code to copy, and such rounds are about a third of a full run's planning
actions; the copy takes milliseconds (the merge request that made the change
measured both). It skips the planner's checks that the previous plan is its
catalog's (prepared.rs's `validate`), which Bazel's graph makes redundant, as a
round's previous plan is the plan of the round before, which the same planner
planned with the same arguments in the same build, and that the catalog's
measurements fit the stages, which the first round checked. In the last round
(`--simulation-final`) its plan passes the planner's check, as every invocation
is complete and it plans no simulation. An invocation that ended failed, its
last stage's simulation failed as its session records it, is complete too, and
marked `failed` (proposals/done/looks.md, step 11): the planner that would have
advanced it marks it so and keeps its history (the runner's `rounds::gathered`,
a sign-off planner's prepared.rs `plan_stage`), so that a round after it is
copied, the mark with it, and the pool's last round accepts it, as it still
refuses an invocation that isn't finished. It is the framework's, a crate of its
own (`preparation_copy`, copy.rs), which decodes and encodes the plan with the
framework's prost bindings (`//ledare/spec/merge:preparation_rust_proto`), held
to the bytes that the planners' encoding writes, so that one generated crate
keeps it in step with preparation.proto, and the planning tool, which every
pool's round runs whatever its PDK's simulator, links nothing of the
simulator's; copy_tests.rs holds `copied` to the planners' bytes, in the last
round too. A change to what a planner copies of a complete plan changes `copied`
with it. A copied round carries what the pool's first round published of its
entries, the electromigration check's pool's `<pool>/entries.binpb`, as every
later round does: the first round's planning action writes it, and each round's
provider carries the file on to the pool's `SimulationsInfo.entries`, so no
later round writes it, and the copy needn't know it (proposals/done/looks.md,
step 7; signoff.md, "A sign-off pool of a check of a layout plans, simulates and
reads one stored entry ..."); a planner given where to publish at a later stage
refuses (layout_pool.rs's `planned`), and spec_check_test.bzl's
`spec_simulations_test` holds that the first round alone declares it and that
the pool's provider carries it. *Rejected:* a thin Python entry that copies
before it imports the block (the interpreter still starts, and the sandbox still
links its runfiles); the previous plan's bytes copied as they are (decoding them
holds the copy to what the planner writes); fewer rounds in Starlark (how many
stages a measurement takes is known only as it plans); the planner as a tool
found in the copy's runfiles (each kind of pool has its own planner, which its
rule knows, not the tool); the copy in a crate of the simulator's (the
framework's planning tool would link the simulator, and the dependency test
would refuse it).

**A simulation pool's actions and a spec check's report actions have no deadline
of their own.** Planning, compile, solver and report actions run until they
finish, and a command's outer timeout (AGENTS.md, "Bazel") stops one that hangs,
which Bazel's progress lines list among the longest-running actions; what
finished stays cached. Bazel bounds no build action (it drops `timeout` from
Starlark's `execution_requirements`, and `--modify_execution_info` sets no
value), so the deadline was the kernel's and a launcher's; on a loaded machine a
session that took about 200 s on a quiet one exceeded its 300 s, and its spec's
test failed to build with the cause only in the build's output. In-process
simulation keeps its deadline: `kernel.execute` takes one from each caller, a
call answered alone (data_run.py, and measured.py's for the tests), and gives it
to the solve program (`--timeout-s`), which a solver action's command line, and
so its key, has none of (ledare/toolbox/ngspice/docs/decisions.md, "A solver
action runs the kernel alone, ..."). The report actions of a layout's checks
have none either (signoff.md, "A report action has no deadline of its own,
..."). *Rejected:* deadlines measured per block (the deadline is in every
action's key, so changing it reruns the block's simulations, and a heavier load
still exceeds it); one generous fixed deadline (in every action's key too, and
the outer timeout already stops a hang); reporting a timed-out simulation as a
timeout (a build action that fails fails its test to build, whatever ends it);
writing a result that says so, for the test to report (it would cache the
failure).

**A solve program records in its session's result only a failure of the solve at
a condition, which the circuit's at that condition is, and fails its action on
any other: of the ngspice simulator's, an analysis that ngspice aborted of a
singular matrix, an iteration limit or a time step too small, by the error that
ngspice states it failed of, never by where its words fall in its log.** A
recorded failure is cached as any result is, and the call that reads it fails at
its condition while the pool's other calls go on (proposals/done/looks.md, step
12); so it must be the circuit's at that condition, the same of any build, and
nothing that a request, a model or a machine got wrong. The ngspice simulator's
kernel records an abort of E_SINGULAR (102), as of a node that no device gives
an entry in its row or column; E_ITERLIM (103), as of an operating point that
ngspice doesn't find after its gmin and source stepping, alone, a merged
session's member's after layout, or at the start or a point of an AC, noise, DC
or transient analysis; and E_TIMESTEP (106), a transient whose step falls too
small. An abort of any other error fails the session, ngspice's own line first:
a device's model parameter that its setup refuses (E_BADPARM, as a BSIM4
device's effective channel length that isn't positive), a saved vector that the
circuit hasn't (E_NOTFOUND, "analysis not run"), or an error that ngspice states
none of (ledare/toolbox/ngspice/docs/decisions.md, "A session records an
analysis that ngspice aborted of a failure of the solve ..."). The set grows
only where a test shows that ngspice's error is the circuit's at its condition
(proposals/done/looks.md, open question 1). *Rejected:* every abort recorded,
and every line that ngspice printed between an aborted analysis's start and the
end of its output commands taken for the abort's own (the first version of step
12: it recorded and cached a BSIM4 device's setup error and a save that the
circuit hadn't as the circuit's, its words leading with ngspice's generic
`doAnalyses: ...` and dropping the `Fatal error` line that said what failed);
the abort's cause read of ngspice's words (a model or a deck can print words,
and ngspice words one error otherwise where an analysis sets its own message).

**In-process callers drive a PDK's two programs through a driver in Rust,
`sim_driver`, which the framework's decode extension binds for kernel.py.** A
call answered alone (data_run.py), measured.py, the testing facade and Ledare's
tests simulate in their own process through `kernel.execute`, `compile_batch`
and `solve` (proposals/done/pdk_packages.md, "In-process callers"), whose work
is the driver's (ledare/sim/driver.rs, `//ledare/sim:driver`): it writes the
batch's file of simulations, runs the compile program once on it as a pool's
first stage, lists each set's sessions of the requests and plots' markers that
it wrote, and runs the solve program on each, each a process, waiting on them
without the GIL, into the directory that the caller gives, which holds what the
Python adapter of step 6.6 left there to the byte: `simulations.binpb`,
`compiled.binpb`, `_state.binpb`, `_requests/<set>/`, `_plots/` and
`<set>/<session>/`; of each session that it solves itself, it reads the
session's protobuf and has kernel.py decode it before the next, so that one
missing or that doesn't decode raises `FileNotFoundError` or `DecodeError`, as
`kernel.solve` raises them. A session whose result records an analysis that
failed, which the solve program writes whole and exits 0 of
(proposals/done/looks.md, step 12), it raises as it raises a session that fails,
`SimulationError`, in the first record's words, its plots, ngspice's words of
the abort and the tail of the log (`sim_driver::recorded`), so that an
in-process caller measures no failed analysis; a result that is missing or
doesn't decode it leaves to its reader, which refuses it. It runs each program
as Python's `subprocess.run` ran the adapter's, with `close_fds` and
`restore_signals`: the caller's standard input and environment, every other
descriptor marked to close at the exec (`close_range`'s `CLOSE_RANGE_CLOEXEC`,
or, where the kernel lacks it, each up to the highest that the process holds,
listed before the fork, and its limit), so that the pipe by which Rust's
`Command` hears of an exec that fails stays open until the exec, and SIGPIPE and
SIGXFSZ, which Python ignores, at their defaults, in the child before its exec
(`pre_exec`). It asks its caller whether to stop before each program starts, by
a deadline at least every 50 ms as it runs (`ASK_EVERY`), whatever comes on its
pipes, and once it has exited, which runs Python's signal handlers: one that
raises, as SIGINT's, stops the batch before its next program, a program that
runs killed and reaped, and its exception raised, as `subprocess.run` raised it,
though only the caller was sent the signal, and a program that ends before an
ask doesn't put it off. Each program is a process group of its own, which a
cancellation kills whole, so that ngspice goes with the solve program that
started it, with no change to the solve program; and a terminal's interrupt,
which its foreground group gets, reaches the caller alone, whose handler stops
the program. A program then outlives a caller killed outright, which takes no
handler, as a kill of the caller's group no longer reaches it; under Bazel's
sandbox the test's own PID namespace ends it with the test. A request of
`solve`'s bytes is written in a directory of its own in Python's
`tempfile.gettempdir()`, which kernel.py gives the driver, a caller's
`tempfile.tempdir` among it. It maps each exit to its class in the programs'
words (`classified`): a program's 1 `SimulationError`, the solve program's 3
`SimulationTimeout`, a 2 `ValueError`, and a 4, a signal by its name as Python's
`signal.Signals` names it, or a status that the program doesn't define, the
compile program's 3 among them, `OSError`; a program that can't start, or a file
of the batch that can't be written, raises the `OSError` of its errno and its
path, as Python's `subprocess` and its own I/O raised them. The deadline is the
caller's alone, which it gives the solve program (`--timeout-s`), as above.
kernel.py keeps every name that its callers import, each a binding of the
driver's through `_decode`: the two classes stay kernel.py's, which each call
gives the driver, as no exception that the extension defined could reach `ty`
through its stubs; a `Solve` that a caller gives `execute`, as session_cache's,
a stress test's model root of its own or a test's stand-in, the driver calls for
each session in its place, holding the GIL, with the very objects that `execute`
was given and the session's directory in its set's, where `kernel.solve` itself
is solved in Rust; and `compile_batch`, which `compile_responses` and
`measured.alone` call, is the driver's `compile`. The driver knows the programs
by what the PDK's manifest names and by their interfaces (the compile program's
batch interface and the solver's contract), links no simulator's format and
reaches nothing of the toolbox, so the decode extension, which isn't `testonly`,
keeps the toolbox's rule (pdks_and_tools.md, "Ledare's non-test code names no
PDK or PDK package, ..."); no action's program links it
(`//ledare/spec/measurements:programs_link_test`), and Bazel's pools run the two
programs themselves, so changing it reruns no `LedarePlan`, `LedareCompile`,
`LedareSimulate` or report action. It holds no lock and no global: a child
forked of its caller while another thread is in it, waiting on a program or in a
caller's `Solve`, drives the programs as its parent does (kernel_test.py,
`ForkTest`), as session_cache and decode's `Kept` serve forked callers. It
differs from the Python adapter in one way, outside the programs' contracts:
`execute` hands the solve program each session's request by its file in the
batch, `_requests/<set>/<session>.binpb`, where the adapter copied its bytes to
a temporary file first (`solve` of a request's bytes still does). *Rejected:*
keeping the adapter in Python (the batch's driver, its exit classes and its
words in a language that Ledare is moving away from, beside the reader of the
same batch in Rust); an extension of its own (a new module, where the decode
extension already makes the batch, `batch` and `alone`, and reads its results,
`simulation_results`, so that the directories that it reads in place are ones
that the same extension's driver wrote); the runner's extension, `_runner` (it
plans a spec's first round for data_run.py alone, and neither sessions.py nor
compile_rust.py loads it); a driver in the toolbox (the driver reads no
simulator's format, and the framework's own extension may link nothing of the
toolbox); the classes defined in Rust (`create_exception!` gives the stub
generator nothing to describe, so the module's stub turns incomplete and `ty`
can't check the classes' uses); a Rust callback for a `Solve` given (the
callers' `Solve`s are Python, and wrap `kernel.solve` or share its results
across a test's threads); a program spawned as Rust's `Command` spawns it by
default, through `posix_spawn` (it passes every descriptor that the caller holds
without close-on-exec, as a Python test's inheritable pipe, whose reader then
waits on the program, and SIGXFSZ ignored, so that a write past `RLIMIT_FSIZE`
fails where Python's program died of the signal); descriptors closed in the
child rather than marked (it would close the pipe by which `Command` hears of an
exec that fails); waiting on the program without asking the caller (a signal
that only the caller is sent, as a test's timeout or a raising SIGTERM handler,
waited for the program's end, which a hung program, without a deadline, never
reaches); asking the caller only as a program runs, once per `ASK_EVERY` (a
session that ended sooner went unasked, and a batch of short sessions ran to its
end past the caller's signal); a thread of the driver's own to read the
program's pipes (`poll` waits on both, and on the caller's asks, in the caller's
thread); the descriptors marked one by one up to the process's limit alone (one
held above a lowered soft limit stayed the program's); the solve program killing
ngspice of a signal of its own (a change of the solve program, which is in every
solver action's key, reruns every simulation); the order of Python's
`gettempdir` made again in Rust (it missed a caller's `tempfile.tempdir`).

**A spec check is a build action per shard, which writes its report, and its
test only reads the reports.** Each schematic or post-layout circuit has one
check, `<check>_report` (ledare/spec/report.bzl), whose methods at their
conditions are dealt to `shard_count` actions (default one), each on one CPU,
round-robin in name order; solver sessions run in actions of their own, so the
shards concern result processing alone. Each action writes a SpecReport
textproto, the runner's, whether or not the block meets its spec, with what
fails the same in every run: an expectation that fails, and a test that can't be
evaluated at a condition or makes no expectation there. What keeps the check
from running at all fails the action, and so the test fails to build: arguments
or files that it can't read or that don't check, a plan that isn't the spec's, a
layout that fails LVS (signoff.md, "A generated layout that fails LVS fails the
build"), a layout whose drawn fingers the extracted transistors don't match
(ledare/spec/dut/block_under_test.rs), a block that can't be built, a spec
without tests. So does an `OSError` or a `MemoryError` in the block under test's
program (`TRANSIENT`, block.py), or a result that the filesystem fails to give
the runner (`Unread::Io`): too many open files or a full memory says something
of the machine, which a rerun may not repeat, and Bazel caches no failed action.
The test, `<check>`, small, reads the shards' reports (ledare/spec/reading.py)
and fails on any failure, printing the worst of each expectation, then each
failed measurement with its condition, value and limit, and each error; its
`--test` selects the methods that it judges, from reports that hold all of them,
and judges the check's own errors (`reports.CHECKS`) whichever it selects. A
report has no timestamps, and the errors that the block under test's program
records name files by paths that don't say where the action ran and no object by
its address (`portable`, block.py): it is the same wherever it is made, and what
reads it is cached. So the check runs once for its test, the block's
qualification table and anything else that reads its report (specs.md,
"Qualification tables"). The cost is that a check has a test's timeout and
retries no more: one that hangs is stopped by the command's outer timeout ("A
simulation pool's actions and a spec check's report actions have no deadline of
their own"), and `bazel build` of a test runs its check. Simulation stages
belong to `simulation_stages`. *Rejected:* the check in the test, which wrote
its report to the test's undeclared outputs (another target can't read a test's
outputs, so a table could be checked only by hand, from `bazel-testlogs`, which
keeps the last report that passed after a check fails to build); a check that
raises failing its action, whatever it raised (one broken measurement would fail
the build of the block's reports and table, and lose its other results), and one
that records whatever it raised (a failure of the machine's, such as too many
open files, would be cached as the block's in the action and disk caches,
failing its test until an input changed, as a timed-out simulation's result
would, "... have no deadline of their own"); per-method targets without a
measured processing need (repeat startup and planning); removing sharding
(prevents parallel reductions).

**A spec check's simulations and reports are rules that read the block's
LedareBlockInfo, and one shared Rust program builds every ordinary check's block
under test.** A spec check of a block on a process, before layout or after it,
is three core targets (plus the reports' text test and the test's arguments),
which `_spec_check` in ledare.bzl makes. `<check>_simulations`
(`spec_simulations` in ledare/spec/simulation.bzl, the last of its rounds, which
`spec_pool` declares) plans and simulates from the block's `name`: its circuit
(`<name>_<pdk>_schematic_circuit`), spec, label, parameter and requirement files
on the process, compiled gradients data (`process`), and `simulations` schedule,
which each round holds to the number of stages that the macro declared them by,
all from the provider; and after layout, of a block with a layout, from the
cells that its layout action drew, `name_<pdk>_layout`'s LedareLayoutInfo
(`spec_cells`; specs.md, "Area, power and delay"). Before layout it reads none
of the layout, and the runner leaves the tests that need it to the check after
layout (`--defer-layout`, which the rule gives where the check reads no cells,
and which of a target without a layout leaves them Unchecked; specs.md, "A spec
check before layout reads none of the block's layout, ..."). `<check>_report`
(`spec_report` in ledare/spec/report.bzl) checks the spec from the same provider
and the pool, which says how many stages it has, whether it left those tests
out, and gives its block under test and extractions, in its shards' actions. The
test, a py_test of ledare/spec/reading.py, gets the reports' paths in the
runfiles, `$(rlocationpaths)` of `<check>_report`, as their number, the shards',
is chosen when BUILD files load. The runner, Rust, plans and reports (specs.md,
"The runner"), each type's program answers its calls with its plans
(`LedareMeasurementCalls`), which the runner writes into each stage's file of
simulations, of round 0's `CompileInputs` (the fixtures, each call's condition
and the block's choices of the simulator's estimates), and the PDK's compile
program compiles each stage (`LedareCompile`) of the PDK's descriptor and its
own files (`PdkInfo.simulator.compile_files`: the ngspice simulator's
configuration, its cells' devices, the facts and its estimates); the block under
test (`LedareBlockUnderTest`) is written by one shared Rust program,
`//ledare/spec/dut:block_under_test` (specs.md, "A shared Rust program builds a
spec check's block under test, ..."), with no per-check `py_binary` (the three
test-only custom `dut_module` checks wrap `//ledare/spec/dut:block_under_test`
via subprocess from runfiles; step 3 of
`docs/proposals/done/block_under_test_in_rust.md`). It carries no scipy: the
expectation core holds the quantiles that bound a Monte Carlo statistic,
scipy's, compiled in (specs.md, "The quantiles that bound a statistic are
scipy's, ..."), so that no action of a spec check loads scipy or holds it
(`//ledare/spec:spec_scipy_imports_test` holds that the spec library carries
none, and each block's `name_planner_imports_test` that
`//ledare/spec/dut:block_under_test` does). It carries neither the PDK's files
nor Ledare's copies of its models, each over 850 files on sky130A: a request
names the copy that it simulates with by the solve program's placeholder, which
the compile program writes in its deck (deck.rs, `lowered`), and which the solve
program puts the copy of its set in the place of. So what is chosen when BUILD
files load stays there (each check's name, its shards and tags, the PDK's
models, and the number of its stages, which a variant states: "A pool's stages
are declared by the number that its block or its variant states, ..."), and a
check made in another package depends on the block's targets, never its sources,
as a variant's do (blocks.md, "A variant is made from its block's target, ...").
The symmetry test's pool, `symmetry_simulations`, plans its calibration alike,
with a schedule of its own and its planner, one Rust program for every block and
PDK, which the rule gives the PDK's descriptor and estimates and the spec's
hooks' file (signoff.md, "The symmetry, matching and electromigration checks'
simulations, reports and arguments are rules ..."). *Rejected:* the planners in
the provider (a cycle, testonly, and their PDKs in the closure of everything
that depends on a block: blocks.md, "A block's name is a rule that forwards its
code and returns LedareBlockInfo"); one such program per block there, as it
needs only the PDK's descriptor (a cycle and testonly still, to save a binary
beside a check that the macro makes per process anyway); the check's program
with the PDK and Ledare's copies of its models, as the Python check's planner
had them (both were in every planning and report action's runfiles, where
planning looked the copy up only to replace its path by the placeholder);
scipy's quantiles in the Python check's reports' program, imported in `sigma`
and `mean`, as they were (scipy was in every report action's sandbox, and its
import took about 0.5 s of each, where the core's table of them is a lookup; and
a dependency for type checking alone, `pyi_deps`, put its sources in every
planner's runfiles, as rules_python's binaries carry those of every dependency's
PyInfo); the reports written by the pool, three targets per check rather than
four (the sign-off checks' pools share `_pool` with the symmetry test's, which
has no report).

**Stale results are removed from a pool's results' directories by a workaround
of its own, ledare/spec/stale_results, until Bazel removes them
([bazelbuild/bazel#33084](https://github.com/bazelbuild/bazel/issues/33084)).**
Bazel deletes only a `map_directory` action's own outputs before it runs it, so
when a pool's requests change, the results of the old ones stay on disk until
`bazel clean` (one downstream output base reached 186 GB in a day); sandboxed
readers never see them. The directories are the solver target's, in the
configuration of each pool's stage's round ("A solver session is keyed by its
request, ..."), and the removal an action of the stage's results' target,
`<pool>_results_<n>`, in the build's configuration, so that its program is built
once. An action per results' directory, `LedareRemoveStaleResults`, runs a Rust
program that keeps the session's directory of each current request, named by its
session's name, the SHA-256 of its bytes, of the directory's own set of models,
and removes every other entry directly in it: a file or a symlink, as a result
of the format before a session's result was a directory
(proposals/done/arrow_waveforms.md, step 3), and a directory of no current
request with what it holds, following no symlink in it; never what a symlink
names, nor a name that differs from a current one only in case, nor anything of
a directory that resolves outside `bazel-out`, nor an entry whose name has the
form of the directory that a kernel writes a session in beside the session's,
`.<pid>-<n>.writing` (its `is_staging`, which `kernel_staging_test` holds to the
kernel's binary). Where solver actions run without a sandbox (path mapping off
and a local strategy, as the project template allows), a running kernel writes
that directory in the very directory that the removal reads, and the two may run
at once; one that a killed kernel left stays until the output tree is cleaned.
No reader takes it for a session: the readers open a session's directory by its
session's name, which such a name never is, and list no results' directory
(`Stages`), and the pool gate reads a stage's results from Bazel's record of
their declared outputs, which holds no such entry, and refuses any entry there
that is no current request's session. In this repository the solver's paths are
mapped, so that the directory is written in a sandbox and never reaches the
results' directories. It reads the solver target's links to the requests
(`solve/<set>_requests`), the same artifacts that the solver's template reads,
rather than the pool's own `<set>_requests_<n>` directories directly, so that
the two read one declared artifact. A transient `Permission denied` remote cache
error, in a fresh output base with Build without the Bytes, was put down to the
two reading one directory under two names; that cause is unconfirmed, as Bazel
9.3.3 expands the template from the tree's metadata and keys its downloads by
the resolved path, so that the two names may fetch each file once, and the error
didn't reproduce on main. It reads not the results, so it waits for no solver
action, runs where one fails and changes no solver action's key, so that no
simulation of an unchanged request runs again. Its stamp is an input of every
action of the pool that reads the stage's results or plans after them, which
doesn't read it, so that what it writes is as it was where it runs in a sandbox,
so that no reader outside a sandbox finds a result that it is removing, and so
that whatever reads the results, through the last round's plan, removes the
stale ones. It runs where Bazel's action cache doesn't hold its stamp, as where
a stage's requests change: stale results that a build which never reached it
left stay until they next change, and the directories of stages that a pool no
longer has stay. It runs locally and outside the sandbox, in an execution group
of this machine's platform, so that its program is built for this machine where
the pool's other actions run on remote workers of another (a group names its
platform by the host's operating system and CPU alone, which a registered
platform of remote workers of this machine's kind shares, whatever constraints
of its own it has besides, so that a build that registers it first needs a
toolchain for it whose programs run on this machine too: stale_results.bzl says
more); a build whose strategies allow neither needs
`--strategy=LedareRemoveStaleResults=local`; what it can't remove it leaves, and
says so. Going back to an earlier set of requests fetches their results from the
disk cache, or simulates them again without one, where Bazel would have found
them in place. The package holds all of it and simulation.bzl names it in its
lines, so that removing it is deleting both (stale_results.bzl says how).
*Rejected:* the stamp in the `_validation` output group (a target that reads
only a pool's first round, as framework_tests' `viewed_first_*` do, would
simulate every stage but the last, as a later stage's removal needs its requests
planned); the stamp in the last round alone (an earlier reader outside a
sandbox, as the runner's advance, found a stale copy of a result in an earlier
stage's directory as it was removed); the results as the action's input (it
would wait for every solver action, not run where one fails, and fetch every
result that Build without the Bytes left in the cache); a shell script (`ls`
split a name with a newline into names to remove, and `cd` followed a symlink
out of the directory); removing relative to directories opened without following
symlinks, with `openat` and `unlinkat` (unsafe calls of `libc` against a race
that nothing in a build makes, a directory of `bazel-out` replaced while the
action runs); a command run with `bazel run` (only those who know of it would
run it, and only the build knows each directory's current entries); failing the
build where an entry can't be removed (a failure that no change to a block
fixes); reading the pool's `<set>_requests_<n>` directly (the removal and the
solver's template read one directory as two artifacts, to which the transient
remote cache error above was put down, unconfirmed); the code spread through
simulation.bzl (a workaround that is hard to find is hard to remove).

## In-process worker budgets

**Every Bazel action and test uses one CPU unless it declares more.** Bazel
counts an action or test as one CPU, so a tool that spreads over the machine in
each of its concurrent actions oversubscribes it. Ledare's own tests get
`LEDARE_WORKERS=1` and one BLAS/OpenMP thread (`OMP_NUM_THREADS`,
`OPENBLAS_NUM_THREADS`, `MKL_NUM_THREADS`, `VECLIB_MAXIMUM_THREADS`) from
.bazelrc; simulation, planning and report actions reserve `cpu: 1` with the same
environment. Serial Starlark actions, macro-generated Python tests
(`_check_test`, `layout_golden_test`, `ledare_measurement`'s purity test,
`parallel_py_test` and `rendered_table_test`) and profiling binaries share
`SINGLE_CPU_ENV` from single_cpu.bzl, including the solver actions, so a
backend's cap cannot drift between callers and adopting projects do not need
global `test --test_env=...` lines in `project_template/.bazelrc`. The test
settings in .bazelrc and runtime `threads.CAPS` repeat the caps because neither
can load Starlark. `VECLIB_MAXIMUM_THREADS` holds Accelerate's BLAS, which
SciPy's macOS 14+ wheels use. ty runs with `TY_MAX_PARALLELISM=1`, the Ruff
launchers set `RAYON_NUM_THREADS=1`, rustc gets `codegen_units=1`, LLD
`--threads=1` in the target and exec configurations, and the Rust tests,
including the compile program's and the solver kernel's, `--test-threads=1`. A
new action, test or tool is capped alike, and a test that needs more declares it
with `parallel_py_test` (next entry). The in-process sweep's program, which ran
outside Bazel's scheduler with the environment that `bazel run` gave it, held
BLAS and OpenMP to one thread itself, its main module setting their variables
before it imported the sweep (`threads.run`), as the libraries read them when
they load; without, a folded cascode sweep's workers took 47 to 78 threads each
in numpy's and scipy's libraries, at a load of 62 to 68 on a shared machine
(2026-10-31). So do the binaries of a block's checks whose programs numpy or
scipy reaches at run time, which an agent runs by hand with `bazel run`, where
one took up to 31 threads (commit 7a7faac7a): the matching check's, those of the
checks that read the electromigration check's pool, and the children test's; the
symmetry check's are Rust (proposals/done/measurement_api.md, step 7). Each
one's main module is its program's `<program>_run`, which ledare/threads.bzl's
`threads_main` writes from one template, and a new such binary is made so; the
program keeps its name in its usage and errors. A test that calls a program's
`main` in its own process, as the programs' own tests in ledare do, is held by
.bazelrc under `bazel test` alone. *Rejected:* tools' default thread counts
(each would claim the whole machine); larger test sizes or timeouts to absorb
oversubscription (they don't fix the accounting); the variables in a binary's
`env` (they hold `bazel run` alone, not the binary run from `bazel-bin`); set in
the program's `main` (numpy has loaded by then, with its threads); a
hand-written main module for each check's program, as the sweep's (the same
lines a dozen times).

**In-process worker pools share a bounded CPU budget.**
`parallel_py_test(workers=N)` sets both `LEDARE_WORKERS=N` and the shard's CPU
reservation. Nested `map_conditions` calls reuse the caller's worker; a
single-item outer call leaves its inner work able to use the pool. Each call
isolates its recording context, including serial calls. CPU tags describe the
actual bound; they do not impose an OS quota or compensate for scheduler
heuristics. Standalone sweeps choose their own job and worker limits outside
Bazel's scheduler. *Rejected:* unbounded nested pools (multiply concurrency);
inflated CPU tags (misstate the work and couple it to one scheduler).

**Historical simulation byte hashes apply on the CPU family that recorded them;
live comparisons run on every supported CPU.** The Python migration's output
hashes were recorded on x86. ngspice's last digits, and the sign bits of
arithmetic NaNs, can differ on ARM64. The capture test still compares the same
host's decks with and without capture byte for byte, and the sign-off baseline
tests compare the in-process readings with the Bazel actions' files on every
host, streaming their hashes. The ideal RC test checks its analytic response
everywhere, and the decoder checks the legacy conversion against an independent
reader on the current host. Keep the historical hashes unchanged and check them
on x86 as well. Replacing them with new outputs would lose the migration's
reference; applying them across CPUs would reject valid numerical differences.
The existing parsed sign-off recordings hold their figures within their stated
tolerance off x86. A change that means to change what a simulation computes
can't keep the hashes of the files that it reaches. The first was the metered
transient's solver (ledare/toolbox/ngspice/docs/decisions.md, "An activity's
metered transient solves on SPARSE ..."), which moved the readings of an
activity's period: by the solvers' last digits in the fixtures' recordings, at
most 2e-13 of a series' largest figure, and by more in the double-tail
comparator's, up to 1.2e-6 of a series' largest figure on sky130A, on x86, where
a current of 13 µA moved by 28 pA, 2.1e-6 of itself, at the time that its latch
decides. That is read as the latch amplifying the solvers' last-digit
difference, which no measurement here shows directly: the two solvers' times are
the same, both balance that transient's currents to their rounding (on arm64),
and the move is a thousandth of the transient's tolerance, 1e-3. The second was
DC KLU residual refinement and nonlinear KCL checking
(ledare/toolbox/ngspice/docs/decisions.md, "Every deck enables DC KLU residual
refinement ..."), which moved only KLU DC-state outputs (leaving SPARSE activity
periods, `double_tail`, `voltage_divider`, and `cdac` baselines unchanged): OTA
baseline voltages by up to 1.56 µV on sky130A and 41.8 nV on gf180mcuD, sign-off
fixture recordings by up to 1.96e-11 relative (`voltages` pool golden by up to
3.17e-12 V), and `captured_test` rawfiles by up to 4.92e-10. The third was the
double tail's DAC switches in place of its 100 MΩ resistors
([fixture_switches.md](../../proposals/done/fixture_switches.md), step 4), which
moved its activities' readings, the series within 2.4e-6 of their largest on
gf180mcuD and 2.0e-5 on sky130A, where a current of the metered transient moved
by 3.3 nA at most, and no other byte. The fourth was Magic's reader's half
milliohm (third_party/magic/efread_resistance_offset.patch; signoff.md,
"Extracted resistors are written at Magic's figures, without its reader's half
milliohm"), which lowered the extracted resistors written in the symmetry
readings of the OTA, the voltage divider, the CDAC and the double tail on both
PDKs by 0.5 mΩ where six digits show it, a supply mesh's 2.5 mΩ segment by a
fifth, and no other byte. The fifth was extraction fill-in pruning at 0.1 % and
SKY130 well-tap collapse at 0 mΩ/sq (`extresist prune 1e-3` in
`ledare/toolbox/extraction/extract.rs` and
`third_party/pdk/sky130_magic_extraction.patch`;
[frame_fill.md](../../proposals/done/frame_fill.md), step 16; signoff.md,
"Extraction prunes weak parallel fill-in paths at 0.1 % ..."), which shrank the
extracted netlists embedded in the `sky130A` symmetry readings of the OTA
(`1,014` to `351` resistors), the voltage divider (`15` to `14` resistors), and
the double tail (`475` to `244` resistors), leaving `cdac`, all `gf180mcuD`
symmetry readings, all schematic calibration fields, and all electromigration
pool readings unchanged. The sixth was native access lanes taking
`terminal.layer`'s drawn space and layerless-object orders taking their own
layers' space rather than the graph's widest segment's
([frame_fill.md](../../proposals/done/frame_fill.md), step 14;
[routing.md](routing.md#the-lowering)), which moved `ota`'s and `double_tail`'s
layouts and therefore their extracted `symmetry` readings on both PDKs (leaving
all schematic electromigration readings and the unchanged voltage divider and
CDAC baselines untouched). The seventh was every transient's `option trtol=1` in
place of ngspice's 7
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
"A transient's step control holds its estimate ..."), which moved the
activities' periods, each at new times and most at a few more of them, leaving
every DC state's figures unchanged: the double tail's gf180mcuD activity
readings (`diode_bias`, `voltages`, `electromigration`, `resistor_currents`,
`hot_carriers`), each of its 450 periods at new times, 390 of them at 420 to 424
points in place of 419, each series' mean over its period moved by about 1.5e-4
of its old peak and its peak by about 0.19, a gate's switching spike sampled at
new times; the fixtures' recordings that hold an activity (the inverter's
`diode_both` pool's seven activity checks, and the `voltages`, `diode_bias`,
`high_voltage_wells` and `hot_carriers` packages' activity cases), 414 points
becoming 416 to 419, or 414 at new times on sky130A, means moving by at most
1.33e-4 of a series' old peak and peaks by at most 0.123; and `captured_test`'s
sky130A transient from other values, 68 points becoming 69, its means moving by
about 4.6e-5 of a series' peak. It left the double tail's sky130A readings, the
OTA's, the voltage divider's and the CDAC's baselines, every symmetry reading,
the fixtures' DC-only recordings and every other `captured_test` output
unchanged. The eighth was ideal global p-substrate extraction
(`extresist idealsub on` in `ledare/toolbox/extraction/extract.rs` and
`third_party/magic/extresist_idealsub.patch`; signoff.md, "Extraction omits
lateral resistance through the global p-substrate, attaching each body to its
nearest reachable tap"), which shrank the extracted `vss` substrate resistors
embedded in the `symmetry` readings of the OTA (`122` to `105` resistors on
`gf180mcuD`, `351` to `316` on `sky130A`), the voltage divider (`9` to `7` on
`gf180mcuD`, `14` to `9` on `sky130A`), and the double tail (`142` to `127` on
`gf180mcuD`, `246` to `215` on `sky130A`), removing only `vss.*` substrate nodes
while leaving all capacitor counts, non-extracted protobuf fields, `cdac`, all
electromigration pool readings, `fixture_pools_test`, and `captured_test`
unchanged (with the three `gf180mcuD` hashes also picking up PR #501's raw GDS
SHA-256 header comment update). The ninth was the CDAC's bottom plate ports
forming an ordered port group (PR #546; schematics.md, "Ordered port groups live
on `Port.group` ..."), which added the group's name to each of its six ports in
the pool readings that hold its circuit, and gave its module another name there
and in its symmetry readings, and its layout another GDS SHA-256 (the CDAC's
`gf180mcuD` symmetry hash also takes in PR #501's header comment update, which
had moved it before then and hadn't been recorded). The tenth was each port
rectangle's attachment at its centre (PR #563;
`third_party/magic/extresist_port_center.patch`; signoff.md, "Each pin rectangle
attaches to its net's resistor network at one point: ..."), which moved the
extracted resistors in the `symmetry` readings of all four blocks on both PDKs,
the OTA's from `105` to `101` on `gf180mcuD` and from `316` to `286` on
`sky130A`, each pair of nets keeping its capacitance and every field outside the
netlist unchanged. The eleventh was the OTA's and the double tail's layouts
taking checked physical interfaces (PR #582), which changed the GDS SHA-256 and
the order of the ports in their `symmetry` readings and no resistor or
capacitor. The tests compare these bytes on x86 alone, so runs on other machines
passed over the last three, whose hashes were recorded again together. The
twelfth was sign-off simulating the extraction in place of the schematic (PR
#680; signoff.md, "Sign-off simulates the netlist that a target's spec check
simulates after layout ..."), which moved all 44 files of the electromigration
pools of the OTA, the voltage divider and the double tail, and none of the
CDAC's, whose pools simulate nothing. Such files' hashes are recorded again, on
x86, of what the programs then write, and each says so beside it, with the
change that moved it (python_baselines.proto's `Readings.rerecorded`, the
comment of fixture_pools_test.py's `_DIODE_BOTH`, and the comment of
captured_test.py's `_RECORDED`); the files that the change doesn't reach keep
the Python's hashes, and the parsed recordings that it reaches are recorded
again by their packages' recorders, on x86 too. *Rejected:* dropping the moved
files from the tests (nothing would then hold them on x86, where a change of a
byte that nothing meant shows); a tolerance on x86 in place of the bytes (the
bytes are what the hashes hold).

## Test sizes

**A test's size is the least whose timeout holds four times its time at a low
load: the longest that it, or its longest shard, took at its current code in
runs of many tests at once, as a full `bazel test //...` is, that started at a
1-minute load below 12 on 32 cores; the tests that one loop makes, one per PDK,
share the size that the slowest needs.** Other Bazel servers on the machine load
it beyond what one server counts: in a full `bazel test //...` that started at a
load average of 30, about 39 over its run, beside other builds, the 110 tests of
5 s or more that low-load runs had timed took a median 1.24 times their time at
a low load, at the 90th percentile 3.2 times and at most 4.8 times, and those of
20 s or more at most 4.3 times; ten timed out, whose timeouts held 1.3 to 3.3
times that time (2026-11-01, commit 6c8604292). Four times holds the slowdown of
all but two of the 110 (4.3 times, `rows_check_test_sky130A` at 22 s, and 4.8
times, the electromigration `check_test` at 5.5 s), and Bazel's sizes, 1, 5, 15
and 60 minutes, leave most tests more room than that. A run of the test alone,
or beside a few, doesn't stand for its time: it takes a half to two thirds of it
(the current DAC's test 86 s beside nine others and 142 s in a full run). A
comment beside each size gives the test's own figures. This doesn't take up the
larger sizes that "Every Bazel action and test uses one CPU unless it declares
more" rejects: those would absorb a server's oversubscription of its own
accounting, which its caps fix; these absorb the load of other servers, which no
server's accounting sees. *Rejected:* three times (the current DAC's size
variants, at most 92 s at a low load, would stay medium, though they timed out
at 300 s in that run, as would the resistor preamplifier's layout test and the
mirror bank's picture test, at most 89 s and 99 s, which took 296 s and 292 s
there); 3.5 times (six of the 110 slowed more, and on the full runs' times
alone, at most 85 s, it keeps the current DAC's size variants medium, as 3.5 ×
85 s is 298 s); five times (beside the 27 tests that four times moves a size up,
it would move 11 more a size up and three of the 27 two sizes, three tests to
enormous, for the two slowdowns that four times doesn't hold); a test's time
alone or beside a few (as much less room as it is less than its time in a full
run); the load over a run rather than at its start (Bazel's summary records
none, and a start's is what one can wait for).

**Gradient case order is shared by planning and reduction.**
`gradient_cases.bzl` defines the cases and writes them, in their stable order,
as the Rust constant that the expectation core compiles in, in whose order the
runner plans a `gradients(...)` population and gives the core each measurement's
values to reduce (gradients.rs); the Python spec read them until it went (no
Starlark reads them since BUILD files stopped batching gradient cases). Declared
gradient populations and their reducers use the complete set; scheduling cannot
change a population, seed or statistical reduction. *Rejected:* a case count or
order of planning's or reduction's own (can drift from the other); the Python's
order passed to the crate with each reduction (the runner of specs as data,
which reduces through the crate, would give it again).

## Deferred

- **Simulating a parent with some blocks' extracted netlists** in place of their
  schematics, which `Block.instance` and modules of cards allow.
