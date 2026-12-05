<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: netlists and simulation

Netlisting, the simulator, how Monte Carlo samples deal each device's mismatch,
and how bench measurements, Monte Carlo populations and gradient cases run in
Bazel. How a spec uses gradients is in [specs.md](specs.md).

[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Netlists

**MOSFET width is stored per finger.** The circuit's `finger_width_nm` is the
width of one finger, which is what layout draws and keeps every finger on the
grid. In SPICE netlists for both SKY130 and GF180MCU, `w` is the *total* width:
netgen matches two extracted 2 µm fingers against `w=4 nf=2`, and reports
property errors for `w=2 nf=2`. The netlister writes `w = finger width × nf`
(but see the next entry for SKY130's fingers).

**SKY130 fingers are simulated as parallel devices.** With `nf > 1`, ngspice
picks a SKY130 model bin by total width but evaluates it per finger: `w=8 nf=2`
gave 16 times the current of `w=4 nf=1`, and other sizes fail the model check.
For SKY130 the netlister writes `w = finger width, m = fingers × multiplier`
(`fingers_as_devices` in the PDK descriptor). GF180MCU handles `nf` correctly
and keeps it. LVS is unaffected, since netgen merges parallel devices.

**Parallel MOSFETs tell the mismatch model their number.** The instance
multiplier `m` multiplies one device, random draw and all, so `m=4` gets the
mismatch of a single device: on SKY130, four parallel 2 µm devices had 2.4 times
the current spread of one 8 µm device. The netlister also writes the PDK's
parallel-count parameter (`mult` on SKY130, `par` on GF180MCU), after which the
two agree. Found in review.

**Resistors and capacitors are netlisted as the PDKs' schematic symbols write
them.** Ledare wrote them with every geometry parameter and the PDKs' multiplier
parameters, which broke simulation and LVS: `par`, `mult` and `mf` put nothing
in parallel (two `ppolyf_u_1k` with `par=2` had the resistance of one, in
ngspice and in netgen), Magic extracts SKY130's `res_high_po_0p35` without a `w`
(netgen reported a property error), and GF180MCU's netgen setup knows its MIM
capacitor only as `cap_mim_2f0fF`, with a case-sensitive Tcl search (Ledare's
`cap_mim_2f0ff` was a device mismatch). The PDKs' xschem symbols write what LVS
expects: parallel devices as `m`, alongside the parameter the mismatch model
counts them with (`mult` and `mf` on SKY130), and no `w` for SKY130's
fixed-width resistor. The descriptor's `SpiceGeometry` says which, and spells
the MIM capacitor as the setup does; ngspice ignores case. A conformance test
checks that a multiplier of 2 halves a resistance and doubles a capacitance.
*Rejected:* a Ledare netgen setup that sources the PDK's and adds the missing
`equate` and property deletions (it works, but changes the PDK's signoff LVS to
match a spelling, and multipliers would still need `m`). A diode is written so
too, anode first, a D device of GF180MCU's model or an X device of SKY130's
subcircuit, its area and perimeter by the names that the symbols give
(`DiodeSpice`), in the units that its models take (pdks_and_tools.md, "A PDK's
junction diodes are device classes ..."). GF180MCU's diodes simulate at their
models' typical corner, "diode_typical", at every corner, as GF gives them
corners of their own that pair with none of its MOSFET or passive corners; its
section is in a deck whose circuit has a diode alone (`Simulation.diodes`), so
that every other deck is as it was. SKY130's vary with its MOSFET corners, whose
sections hold them.

**Every instance parameter that the netlister writes is one that its subcircuit
declares.** ngspice ignores an unknown parameter on a subcircuit's instance
without a word (`delvto`, proposals/done/gradient.md), so a descriptor that
named one wrongly would simulate the device without it.
`instance_parameters_test` netlists a device of each of a PDK's classes and
checks each parameter of its line against those that the cell's `.subckt` line,
or the `.param` lines straight after it, declare; `m`, ngspice's multiplier of
any instance, excepted, the mismatch parameters, declared only in the copy of
the models that deals them, checked by `mismatch_models`, and the scale of
Ledare's estimate of the stress, `ledare_stress`, which only an extracted
module's instances carry, declared only in Ledare's copies, whose every deck
`stress_subcircuits_test` checks. *Rejected:* checking while netlisting (it
would read the models on every netlist, and the parameters come from the
descriptor and the netlister alone, which the test covers whole).

**Netlists give MOSFETs their layout's source and drain geometry.** Without
`ad`, `as`, `pd` and `ps`, the models leave out junction capacitance, which made
schematics optimistic: for the StrongARM on SKY130, about 25 % of the gap
between schematic and post-layout decision times (measured when the extraction
overstated the outputs' capacitance, which widened the gap). The netlister
computes them from the diffusion lengths that Ledare's rows draw
(`mos.dimensions`), which the PDK descriptor records (`SourceDrain`): all of a
device's gates, of its fingers and multipliers alike, share one row of diffusion
regions, alternately source and drain, with the source at both ends when there
is an even number of gates. A test checks the descriptors' lengths against the
rows', and a layout test extracts transistors of several sizes and checks that
every net gets the same area and perimeter as in the netlist. A device that
shares diffusion with its neighbours in a row, or that a layout splits, gets the
junctions of a device alone in a row. *Rejected:* the formulas of xschem's
symbols, which assume one diffusion length; multipliers as separate rows, each
with two ends, as glayout drew them (a transistor of one finger and two
multipliers then had more than twice the drain area in its netlist that it has
in its layout: 2.40 against 1.04 um^2 on GF180MCU).

**A schematic's netlist gives its MOSFETs no sa or sb: their models' reference
lengths, as the PDKs' subcircuits default to them.** The stress from the
diffusion's length that SKY130's models read is of where a device's fingers
stand in the diffusion that a layout shares between devices: the current
mirror's ratio moves after layout because its output's fingers are at the row's
ends and its input's in the middle, which no schematic states. The PDKs'
subcircuits default sa and sb to 0, which leaves BSIM4's stress model off, the
device as characterised at `saref` and `sbref`. Each finger's lengths come with
its extraction (signoff.md, "Each finger's sa and sb are ..."), so the same
requirements judge them after layout, as they judge the wiring. The spec's
sign-off line says so before layout on a PDK whose models have the stress, or
where Ledare estimates it (signoff.md, "The spec's line names what its results
rest on ..."). *Rejected:* the lengths of a device alone in a row, as its
junctions are estimated above (alone, each of the mirror's devices has fingers
at both ends, so its ratio would move otherwise than its layout moves it, and
SKY130's netlists write a device's fingers as parallel devices of one finger,
"SKY130 fingers are simulated as parallel devices", alike); the drawn cell's
fingers' lengths before layout, as a gradient's places are (each device would be
written a finger at a time, and the schematic's results would be the layout's
without its wiring, a third circuit that no requirement judges).

**Ledare's estimate of a PDK's diffusion's stress is written into the PDK's
MOSFET subcircuits in Ledare's copies of its models, and each extracted finger
takes it at the scale that the netlister writes on its instance from the block's
choice, after layout alone; what holds it is what ngspice simulated, read back
from ngspice's state after each seed's analyses, and the netlister's guard and
the copies' matching of the text give early errors.** The descriptor names the
section that wraps each MOSFET model in the subcircuit that the netlists call
(`Simulation.stress_subcircuits`), GF's `fets_mm`, which every MOSFET corner's
section and `statistical` load, whose model's instance shifts its threshold by
`delvto` and its mobility by `mulu0` for its mismatch. Both copies of the
models, the one that Monte Carlo samples simulate with too, add the estimate's
rise of Vth0 to that `delvto` and multiply its mobility's factor into that
`mulu0`, in BSIM4's form (pdks_and_tools.md, "gf180mcuD's diffusion's stress is
Ledare's rough estimate, ..."), as expressions of the subcircuit's `w`, `l`,
`sa`, `sb` and `nf` and of `ledare_stress`, the scale of the coefficients, with
no shift where `sa` or `sb` is 0 or `nf` isn't 1, as BSIM4 takes the stress
(ledare/sim/stress.py, ledare/toolbox/ngspice/models/stress_models.py); its
default, 0, serves a schematic's instances alone, whose `sa` and `sb` are 0.
ngspice adds `delvto` to a card's Vth0 of either polarity as BSIM4 adds its
stress's, and multiplies `mulu0` into the mobility alone
(third_party/ngspice/README.md, "Patches"), so a finger's charges and noise are
those of the device so moved; the estimate leaves out KVSAT's own factor on the
saturation velocity, as neither gives it. The copy matches the PDK's cards
strictly, as ngspice reads them (the entry "Ledare reads the PDKs' model text
with ngspice's own reader, ..."), and fails the build on any difference, a
section, a subcircuit or its model's instance not found or found twice, a
parameter that the expressions read not passed on as it is, `delvto` or `mulu0`
not as the descriptor states them, or a `.subckt` card or a model's instance
continued, across comment lines of any form and blank lines, or with an
end-of-line comment, so that a change of the PDK's models stops the build rather
than simulating the estimate otherwise. The descriptor names the section in the
file that the corners' sections load it from, so that each deck loads the edited
subcircuits, which a test holds of every deck that the descriptor makes in
either copy (ledare/pdk/stress_subcircuits_test.py). The copies read the
estimate's coefficients alone (`<pdk>_<name>_coefficients.binpb`), so an edit of
its words reruns no simulation, and an edit of a coefficient reruns every
simulation of the PDK, those before layout too, whose results it leaves as they
were. The netlister writes `ledare_stress=<scale>` on each instance of a cell of
the PDK's MOSFET classes in an extracted module whose block has a scale
(`Block.stress_scale`), which the spec checks and the sweeps give the extracted
block from the record of the block's choice that its report keeps, 1 the
estimate's own, 0 a decline's, or the block's own scale (`with_stress` and
`chosen_stress`, ledare/spec/dut/block.py), from which its Spec line says it, so
that the two can't disagree; a tool that simulates a checked netlist again, as a
block's characterisation, takes the choice that the check's or the sweep's
report records (`with_recorded_stress`), and `extracted.diagnostic` keeps it. On
a PDK whose subcircuits take the scale, the netlister refuses, naming the module
and the line, an extracted MOSFET's instance without one, as the subcircuits
would take 0 for it, the PDK's models without the estimate, whatever the block
chose, and a module whose subcircuit is named as a class's cell
(ledare/toolbox/ngspice/compile/stress.rs); the grammar that it parses a
module's text by refuses an M device of a class's models, which would bypass the
subcircuit, a scale on a card, which only the netlister writes, and any
parameter that would override what the subcircuit computes of the estimate
(`ledare_stress_on`), as it refuses every parameter but a cell's own (the entry
"Ledare writes the external SPICE that ngspice reads, ..."). Where it writes
each session's netlist, it records the scale on each of the modules' MOSFETs'
instances, which the plan carries for every stage of an invocation, which an
adaptive measurement's later stages don't replace
(`PreparedInvocation.stressed`), and the report keeps (`ChosenStress.scales`,
`record_netlisted_stress`), and each block's spec test after layout holds it to
the choice (`reading.estimate_problems`), so that the report says what the
sessions simulated, at every stage, not what a reconstruction of them would.
Those checks of the text give early, clear errors; what holds the estimate is
what ngspice simulated, which each deck of a PDK whose subcircuits take the
scale reads back from ngspice's state after each seed's analyses, after any
command that could alter it, and after the seed's capture of its operating
point, which alters no instance: every BSIM4 instance that ngspice built, by its
flattened name, with its model and its w, l, sa, sb, nf, delvto and mulu0 as
ngspice has them, by ngspice's own listing of them, `show m`, which a patch of
ngspice's makes print each name whole and each value exactly after
`set show_exact` (third_party/ngspice/README.md, "Patches";
ledare/sim/readback.py, and the runner's readback.rs, `shown`), so that the list
is ngspice's, not Ledare's reading of the text, and of a Monte Carlo sample that
deals mismatch, then its circuit with every dealt value negated (`ledare_sign`,
the entry "Mismatch is dealt by device: ..."), as the subcircuits add each
finger's mismatch to the same delvto and mulu0, so that the mean of the two is
the stress alone, to rounding, by no mapping of names to fingers and no
coefficient of the PDK's. A reader holds each instance to `stress.shift` for its
own w, l, sa and sb at the scale that its session's netlist carries, (0, 1)
where sa or sb isn't above 0 or nf isn't 1, as the subcircuit takes it, within
1e-14 of the size of the terms that give it, as ngspice passes each `.param` on
as 16 digits of text, which put the buck stage's 256 extracted fingers within
2.2e-16 of it; it refuses an instance that isn't BSIM4's or of a MOSFET class's
cell's model, by the model's name without ngspice's bin suffix, and a session
whose netlist carries several scales; it holds ngspice's count of BSIM4
instances, and of those that the stress applies to by their sa, sb and nf as
ngspice has them, to the MOSFET instances and the fingers that the netlister
wrote, each module's times the times that the deck places it
(`spice_writer.Mosfets`, `PreparedSession.mosfets` and `fingers`), so that a
finger whose sa and sb didn't reach ngspice, of which ngspice's own geometry
takes no stress, fails; it refuses a value, a mean or a bound that isn't finite,
as two near the largest double's overflow their mean and its bound, and inf >
inf would pass them; and it records the scale that ngspice's delvto shows, in
full: the session's where each finger's delvto is the estimate's at it, and none
of a finger whose shift at scale 1 is within the bound of 0, which every scale
gives, as at SA and SB of the reference's distance, or of other SA and SB whose
OD is the reference's. A deck on such a PDK without a source of ngspice's
instances is an error, and so is a sample that draws its mismatch by the models'
own `agauss` rather than dealing it, which no read-back can tell from the
stress. Planning, as it advances an adaptive measurement, and a measurement's
reading fail a session that ngspice simulated otherwise (the runner's
readback.rs, and `preparation.check_read_back` of a call alone and of the tests
that simulate in process), and the report records what every stage's sessions
read back (`ChosenStress.read_back_*`, `record_read_back`), which the spec test
after layout holds to the choice: a session that read nothing back, a problem,
and a scale that ngspice's values show other than the choice's are refused,
whatever the netlister wrote. sky130A's models take BSIM4's own stress in their
cards and no scale, so its decks read nothing back. The scale is no part of the
circuit, but a plan's identity takes the scales that a spec's block and its
benches' blocks carry, so that a plan prepared at one scale is refused at
another (the runner's round's identity, of its compile inputs, which carry each
block's `stress_scale`: ledare/spec/runner/rounds.rs). A schematic's netlist
gets none, as it gets no sa or sb (above). The symmetry check simulates the
schematic's operating point on both PDKs
(ledare/signoff/measure/symmetry_plan.rs), so it takes neither PDK's stress.
*Rejected:* the extracted module's text rewritten, each finger's gate through a
source in series and its instance multiplier times the mobility's factor, as a
gradient shifts a finger (the multiplier scaled the finger's charges and noise
with its current, and each source added a node); the cards' own KVTH0, KU0 and
KVSAT (pdks_and_tools.md, the same entry); `delvto` on the subcircuit's instance
(GF's subcircuits declare none, so ngspice ignores it,
ledare/pdk/conformance_test.py); a default scale for an extracted instance that
no choice reaches, 1 or 0 (it would take an estimate that its block declines, or
simulate GF's models without the estimate, whatever the block chose, without a
word); the report's record of the scale from the extracted block and the
benches' attributes (a bench that rebuilt the block from its package would lose
its scale, where the record still passed); the stress before layout from the
drawn cell's fingers, where a gradient's places are found (each device would be
written a finger at a time, a third circuit that no requirement judges, as
above); the checks of the text as the guarantee (five review rounds each found
text that ngspice simulated otherwise than they read it, and no check of text
sees which models a session loaded: ngspice ignores an unknown parameter on a
subcircuit's instance, so a session with GF's unmodified models would simulate
no stress without a word); a sample read back with the mismatch switch off, or
once at every dealt value 0 (its own circuit unread), or as s + A·z from reads
at 0 and 1 (each instance mapped to its dealt values in the plan); the instances
named by the netlister and read by `@`, their number held to `inventory`'s (no
C, but the list would be Ledare's, a read-back of the buck stage's 256 fingers
37 kB of deck and 7 % of its time, and a Monte Carlo session's 83 %, where
`show` takes one line and 1 % and 26 %); ngspice's `listing` (ngspice's deck,
not its state, which a command comment's `alter` changes, and values in 16
digits); `show` unpatched (names cut to 21 characters, values to 6 digits).

**Ledare writes the external SPICE that ngspice reads, from a strict grammar
whose vocabulary is its producers', rather than passing a module's text
through.** A module of SPICE text (`ExternalSpice`), an extracted layout's from
Magic's ext2spice, as the extraction names its nets and gives its transistors
their diffusion, or a tool's copy of one, is parsed by
ledare/circuit/external_spice.py, which refuses anything else, naming the module
and the line; the deck compiler writes an extracted block's cards of the
extraction's typed result, which the module's text is the card writer's text of
(next entry). Its form: comment lines, which begin with `*`; one `.subckt` with
its pins, continued only by `+` lines right after it, and its `.ends`; and R, C,
X and D cards of words separated by one blank, with an end comment, ` ;` and
anything after it. Its vocabulary is an allowlist of what the producers write,
by card, by parameter and by value:

- An R or a C card has two nodes and a value, and no parameter: ngspice takes a
  capacitor's `m=` and a resistor's `m=`, `r=` and `scale=` as changing it.
- An X card's cell is one of the descriptor's classes' cells, and its parameters
  are that cell's alone, which the descriptor states where it states the class
  (`vocabulary`): a MOSFET's, `Simulation.mosfet_parameters` (w, l, ad, as, pd,
  ps, nrd, nrs, sa and sb, both PDKs'); a resistor's and a capacitor's, its
  `SpiceGeometry`'s width and length, a capacitor's extracted cell's too; a
  diode's of a subcircuit, its `DiodeSpice`'s area and perimeter. A D card's
  model is a diode's of a model, GF180MCU's, with its area and its perimeter
  (`area`, `pj`). No parameter's name begins with `ledare_stress`, which only
  the netlister writes. ngspice takes an instance's parameter in place of any of
  the subcircuit's own of its name, as it moves every `.param` of a subcircuit's
  body onto its `.subckt` card (inpcom.c, `inp_add_params_to_subckt`), so that
  `ledare_stress_on=0` turned the estimate of the stress off;
  ledare/pdk/vocabulary_test.py holds each allowed parameter to its cell's
  interface in both of Ledare's copies of the models, never one that its body
  computes.
- A node or a pin is names of letters, digits and `_`, the first beginning with
  a letter or `_`, joined by `.`; in Magic's own text, before the extraction
  names its nets, a name that Magic made up ends in `#`. It isn't `gnd` or `0`,
  nor `temper`, in any case, on which ngspice 47 crashes, nor a node whose first
  name is an X card's, in any case, which ngspice would join to the node of that
  name inside the instance (`x0.11` to node 11 of a GF180MCU poly resistor).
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
  `k` and `G`, which values of 1000 and more take, are refused, as no size, area
  or capacitance of a layout reaches them. The grammar took `u` and `p` alone
  until a downstream block of 0.36 µm transistors sharing their diffusion failed
  extraction on its `as`. An R card's is at least 1 mΩ, Magic's least as the
  extraction sets it, as ngspice raises a resistance below 1e-12 Ω to it.
  Ledare's own reduction of an extraction's floating nodes omits a new
  capacitance under 1e-21 F when both nodes already appear on other cards and
  otherwise writes it as 0, as Ledare's patch of Magic's writer writes one, so
  that it writes within the grammar that Magic's text keeps to (signoff.md, "A
  block's fill is extracted as floating metal, ...").

The netlister refuses alike every subcircuit that it writes of those names, a
netlist module's or a module of SPICE text's, naming the module
(`_check_subckt`), and, naming the module and the net, in each module that it
writes from a netlist, a schematic's or a bench's (`_check_nets`): a net named
`temper`, in any case, and a net of a `.` whose name before it is, in any case,
that of a subcircuit's instance that the module writes, a module's (`Xdut`) or a
device's (`XR1`), as a bench's `xdut.n` joins the node `n` inside the instance,
and a module's `XR1.11` node 11 of GF180MCU's poly resistor. A probe of the
written forms found that those, and only those, join or crash, but for a name
under an instance that the instance has no node of yet, which is the same form.

The extraction parses Magic's text by the grammar before anything reads it;
every reader of an extracted netlist reads its cards: those of the extraction's
typed result where it is given one (next entry), else those parsed of its text
(the extraction's own steps, `floating.eliminate`, `names`, `places`,
`parasitics`, dut's `coupling`, `extracted.block` and `diagnostic`,
`stress.fingers` and the tools that derive a copy, which read the text, the
block under test's or the extraction's), and reads Ledare's marks from the
message's fields or the text's comment lines; and the netlister writes those
cards, one per line, the `.subckt` card on one, with its rewrites done on them
(the scale of the estimate of the stress, a gradient's shift, a Monte Carlo
sample's units), never a comment or the text as it is. ngspice reads a number
two ways: an R or a C card's value and a D card's parameter as the integer of
its digits times pow(10, n) (inpeval.c, `INPevaluate`), and an X card's
parameter as Python's float of its digits and its exponent times its suffix's
scale (numparam's `fetchnumber`), which a device of the subcircuit takes through
16 digits. Ledare's readers read every number the second way
(`external_spice.number`), which is ngspice's reading of a parameter to the bit.
The two readings differ in the last bits of a double, for about half of the
producers' values, by at most 4.3e-16 relative over the 10,193 distinct values
of the 59 extracted netlists and 6.5e-16 over a million spellings within the
grammar's bounds, so no one reading is ngspice's in every position. Nothing that
the guard or the stress decides rests on those bits: the grammar takes or
refuses a text by its spelling, but for an R card's least value, 1 mΩ, nine
orders of magnitude above the 1e-12 Ω to which ngspice raises a resistance; the
netlister writes the scale of the estimate as Python's `repr`, which ngspice
reads back as a parameter to the bit; and `stress.fingers` counts a finger by
its sa and sb above 0, which both readings give alike, while ngspice computes
the finger's shift from them itself. ledare/sim/external_spice_ngspice_test.py
holds what the netlister writes to ngspice, for every character of a name and a
node, for numbers of each form in each position and at the grammar's bounds
(each reading to the bit, a card's value within 2e-15 of Ledare's, and past the
bounds, where ngspice's readings part: `0e309` is a NaN in a C card's value and
0 in a parameter), for each cell and parameter of both PDKs' vocabularies, and
for the refusals of what ngspice would read otherwise than Ledare's readers, as
it would read it: a parameter that overrides one that the subcircuit computes, a
node joined to one inside an instance, an R or a C card's `m=`, `r=` or
`scale=`, `temper`, and an exponent of three digits. It covers those, not every
text that the grammar accepts or refuses; ledare/circuit/external_spice_test.py
holds each refusal, and ledare/toolbox/ngspice/compile/spice_writer_tests.rs the
netlister's. *Why:* imitating ngspice's reader kept leaving holes, as each
review found another place where ngspice gives a meaning to text that the reader
took as inert (continuations across comment lines, blanks around `=`, an include
folded into a card that ngspice drops, a NUL, a comment that ngspice runs as a
command, a title that makes the deck a script); a grammar that accepted more
than its producers write left the same class open, as ngspice gave the rest a
meaning that Ledare's readers didn't (an overridden `.param`, a joined node, a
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
of one keeps the text that the card writer writes of it, which names its
module.** The extraction writes a typed result (signoff.md, "The extraction
writes a typed result, ..."), and its readers read it
(proposals/pdk_packages.md, step 3):

- The block under test (ledare/spec/dut/dut.py, `--extraction`) is made of the
  message (ledare/layout/extracted.py, `of_extraction`): it holds the message's
  GDS hash to the LVS report and refuses its names check's words (signoff.md,
  "Post-layout results need a layout that passes LVS"), and writes the module's
  text from the message by the card writer (ledare/circuit/extraction_cards.rs,
  through the PyO3 module `ledare.circuit._extraction_cards`), renamed to the
  module and in the schematic's order of its ports, as it renamed the
  extraction's text before, and parsed by the grammar with the PDK's vocabulary,
  which refuses what it refused. It carries the message beside the module, in
  its fixture (`compile.Annotated.extraction`). It reads its fingers' places and
  units, the fingers that Ledare's estimate of a finger's stress shifts, its
  wiring's coupling and what its netlist rests on of the message
  (`extracted.Extracted`; ledare/spec/dut/block.py and dut.py): of its cards,
  those that the grammar parses of the card writer's text, renamed to the
  module, and of its fields, the devices' points, the estimated squares and the
  own fill, in place of the module's text and its marks. A block made of text, a
  script's, a test's or a fixture's (`extracted.block`), is read of its text.
- The deck compiler takes an extracted module's cards of the message, the card
  writer's netlist of it renamed alike
  (ledare/toolbox/ngspice/compile/extracted.rs). It refuses a fixture whose
  extraction's pins aren't the module's ports, before it renames them
  (`extraction_ports`), and one whose module's text isn't the text of those
  cards. Its cache parses the module's text with the PDK's vocabulary, as
  before, and gives every reader the message's cards where they are the cards
  that it parsed, refusing them where they aren't (`SpiceCache::extracted`,
  `get_or_parse`): the netlister, the stress, a gradient's shift, a sample's
  units, the probes, the diodes and the noise's resistors. Then stress.rs,
  probed.rs and net_names read what they read before. The text alone doesn't pin
  the cards: a comment line of a card's words writes as the card's line, so a
  deck of the message would leave out a capacitor that the text, which the
  pool's identity binds, holds (the review of the change that made this).
- The runner's probe walk takes an extracted module's nodes of the message's
  cards, refusing an extraction whose pins aren't the module's ports or whose
  cards aren't those that the grammar parses of the module's text, so that no
  probe resolves to a node that the deck hasn't (ledare/spec/runner/lookup.rs,
  probed.rs's `extraction_nodes`).
- The symmetry check's planner and readings take a block's message
  (`--extraction`; signoff/symmetry/calibration_files.rs): the pool's identity
  binds the card writer's text of it, the bytes of the SPICE text that the
  extraction writes, and its naming is the message's field. Before anything is
  planned or read, the calibration holds the message as the deck compiler does:
  its ports and pins to the schematic's ports, and its cards to those that the
  grammar parses of its text with the PDK's vocabulary
  (signoff/measure/symmetry_plan.rs, `validated_cards`), and the readings record
  those cards. A test's fixture's netlist stays text (`--extracted`) until the
  fixtures are typed.
- Each reader holds the message to its pins and its text by the same functions
  (ledare/sim/compile/probed.rs: `extraction_ports`, `extracted_cards`,
  `same_cards`), so that no reader takes a card or a pin that the text, which
  names the module and binds a pool's identity, doesn't hold. The block under
  test takes no card of the message but those that the grammar parses of the
  card writer's text of it, held to the schematic's ports.
- A runner pool's identity hashes its first round's compile inputs without the
  messages (ledare/spec/runner/rounds.rs, `without_extractions`), which the
  modules' texts bind already: the compiler compiles a message's cards only
  where they are those that the grammar parses of its module's text, and the
  module's ports, so that equal texts are equal decks.

The module keeps its text because the text names it: every testbench's name is
its circuit's content hash, the extracted module's body included
(ledare/spec/runner/testbench.rs, the compiler's `driven` and `structure`), so a
module without its text would rename every testbench of an extracted block,
change every deck of one and simulate every post-layout session again. A step
that simulates everything again anyway, as the proposal's step 6 does, can name
the module by its typed result. The message is beside the module, in the compile
protocol, not a body of the circuit's `Module`: the circuit's format is linked
by the extraction's program, LVS's and every sign-off report's, and imported by
every Python program of a circuit, which a new body would run again for the same
outputs, where the compile protocol's readers, the compiler, the runner, the
planners and the views, run again anyway. Measured in the change that made it:
the requests, compiled decks, plans and merges of every pool are the bytes that
they were, and no simulation, merge, extraction or report ran again. *Rejected:*
the message as the circuit `Module`'s body, the proposal's first plan (above);
the module without its text (above); a pool's identity of the message too (every
post-layout pool's plans would change, in their identity alone, and every merge
would run again, for the same decks); the message held to the module's text by
the text that it writes alone (a card and a comment line of its words write the
same line); the compiler writing the module's text of the message and parsing it
back, in place of its cards (the text would stay the compiler's source of the
cards); a card writer of the block under test's own, in Python (two writers,
which agree only by a test, where one agrees by construction); the SPICE text in
the block under test until step 6, which would spare its compilations' and
plannings' run (the proposal's step 6, already its riskiest, would then carry
the extraction's format too).

**Ledare reads the PDKs' model text with ngspice's own reader, a program built
from ngspice's source, and refuses what it doesn't expect as a card that it
refuses, not by a model of ngspice's reading.** The copies of the models'
sections, their edits of the stress and of the mismatch, and the model bins'
extraction read their cards from the card reader, `@ngspice//:cards`
(third_party/ngspice/README.md, "The card reader";
ledare/toolbox/ngspice/models/model_cards.py): `inp_read`, called as ngspice
reads a file that a deck includes, at a call depth of 1, and its syntax checks,
which stop before `inp_readall`'s rewrites, keep every card, and leave each
`.lib` reference a card; with each card's lines, each with its file and its
number, which a patch compiled into the reader alone keeps
(third_party/ngspice/keep_lines.patch). It reads at depth 1, rather than as a
deck, so that the references that the copy rewrites stay cards: of the 857 model
files of the pinned PDKs without `.lib` lines, its cards were ngspice's deck
reading's, and of the 171 sections of their 7 libraries, ngspice's `.lib`
loading's (2026-11-10). Ledare finds what ngspice kept of each line in the file,
case aside, from the line's first character after blanks, so that an edit lands
where ngspice reads it: of the PDKs' 1.78 million lines of cards, each was there
(868 up to an end-of-line comment). It refuses, as cards: a second character
"#", which ngspice runs as a command where the first is "\*", or a later step
that comments the card out would; `.control`, `*ng_script`, `.macro`; a
continuation of nothing; a card of lines of two files; a line of a card that
ngspice reads otherwise than as it stands (two backslashes, a carriage return
within it, `.incpslt`'s rewrites) or that holds a control character; and, where
a caller must know every card of a part of a file, a card of another file there,
or a comment that ngspice made of another line, as of an include's. The include
forms' test holds the cards to what ngspice simulates
(third_party/ngspice/cards_ngspice_test.py), and the stress forms' test the
stress copy's edit (ledare/pdk/stress_models_ngspice_test.py). A card's words
are Ledare's own reading (`model_cards.element`), which ngspice splits in a
later step, bounded by its refusals and by the read-back of what ngspice
simulated of the stress copy's edit. *Rejected:* a port of ngspice's reading
rules (ledare/sim/spice_cards.py, until 2026-11): every commit af2db936c found
another place where ngspice gives a meaning to text that the port took as inert
(continuations across comments, an include folded into a dropped card, command
comments, `.title *ng_script`, includes in ";" lines), so that it refused each
case that was known and still rested on an imitation; ngspice's `listing`, which
gives no card its file, numbers lines across the deck, shows ngspice's later
rewrites and drops what no circuit uses; `inp_readall` with `comfile`, which
reads a deck as commands, an end-of-line "$" a comment only before a blank, and
expands no `.lib` reference; reading as a deck, which expands the `.lib`
references and adds `.global gnd`; a second ngspice repository that the patch
applies to, which would compile ngspice twice; and keeping the lines as
ngspice's own cards, which took the reader of SKY130's library 1.76 GB.

## The simulator

**A deck includes each library section that its corners name from a file of its
own, in Ledare's copy of the PDK's models.** With \`.lib "<file>"

<section>`, ngspice reads the whole library, and every file that any of its
sections includes, before it keeps the one section, and each of SKY130's 51
sections includes one corner's models. So Ledare's copies of the models
(`<pdk>_models`, and `<pdk>_mismatch_models` for Monte Carlo samples:
ledare/toolbox/ngspice/models/models.py) hold each section in a file of its own beside its
library, each `.lib` reference an `.include` of one (sections.py, which
lists what a copy refuses rather than load a whole library), and solver
actions take a copy as their models. A deck includes the files of the
sections that the descriptor gives every corner, its MOSFET corner, and
then that corner's passive corner (pdks_and_tools.md, "Corners vary MOSFETs
only; ..."). A sky130A session's loading fell from 6.6 s of CPU to 1.0 s,
with results the same to the bit, which a conformance case checks at every
MOSFET corner with every passive corner (commit 69ae9a662). *Rejected:* writing a
section's lines into the deck (GF180MCU's corners hold their models in the
sections that they refer to, 168 kB in each of its requests, which would
then differ between the two copies); a library of each corner's sections
alone, which a build action extracts (a section's includes are relative to
its library, so only a directory that holds the models can hold it, and a
descriptor that a tool changes, as the Miller OTA's passive sweep did,
would name sections that it lacks); keeping `.lib` for a library whose
sections include no files, GF180MCU's (a rule per library, under which one
that came to include them would load slowly without a word); patching
ngspice to read a library's includes for the section that it keeps alone
(ngspice's reading of libraries, forked, across its upgrades).

**A circuit without the PDK's resistors and capacitors simulates at the typical
passive corner, whichever its condition names.** Its deck takes the typical
passive corner's sections where its package, the bench's modules and every
module that they place, has no PDK resistor, no PDK capacitor and no module of
SPICE text, as an extracted netlist, whose devices nothing here reads
(`pdk_passives` in ledare/toolbox/ngspice/compile/deck.rs); ideal elements don't
count. So its five passive corners' requests are one, which a pool simulates
once, as it simulates each distinct request once, for every caller alike: specs,
sweeps, the symmetry test and the electromigration check, whose sessions at its
25 corner pairs fell from 5,550 to 1,950 (proposals/done/electromigration.md,
step 8). It holds as no MOSFET's model reads a passive corner's parameters: of
SKY130's, the 23 that its r+c/ files set apart and that the files of its MOSFET
corners read are read by its resistors' and capacitors' models alone (the MIM
and VPP capacitors, the varactors, the high and xhigh poly resistors and
`res_iso_pw`), and GF180MCU's passive sections set `rsh_*`, `mim_corner_*` and
`mc_c_cox_*`, which only its resistors' and MIM capacitors' sections read (its
MOSFETs read `rsh_*_m`). A conformance case on each PDK guards it, simulating a
circuit of its MOSFETs with an ideal resistor and capacitor with each passive
corner's sections in place of the typical one's, the same to the bit, so that a
PDK whose MOSFETs read them fails there; a device kind that the circuit format
gains whose model reads them, as a varactor's, joins `pdk_passives`. A sign-off
pool of a check of a layout goes on to plan and read one stored entry for such
conditions, by this test of each package that it submits (signoff.md, "A
sign-off pool of a check of a layout plans, simulates and reads one stored entry
..."). *Rejected:* a circuit without a cell that a passive corner's sections
define (SKY130's sections of a MOSFET corner with a passive corner define every
cell); the electromigration check's planner simulating only the typical passive
corner for such a block (the specs, the sweeps and the symmetry test would
simulate five alike, and the check would decide for the simulator, where the
pool's groups are this test's); simulating every passive corner and solving the
repeated currents once, as the check also does (it saves the solve, not the
3,600 sessions); a statement of the block's or its spec's that it has no
passives (one that could go stale, where the netlist says it).

**Simulations save only the testbench's nets and sources at the points of their
analyses.** ngspice saves every node by default, and an extracted netlist has a
node per piece of wire: one StrongARM variant on SKY130, with 30 Monte Carlo
samples of 60 clock cycles, took 10.9 GB, in ngspice and in the results Python
kept. The deck saves the testbench's nets and its voltage sources' currents,
nets inside instances only when named (`probes`), and the four noise vectors
(`onoise_spectrum`, `inoise_spectrum`, `onoise_total`, `inoise_total`) only in
decks that run a `Noise` analysis; that variant then took 1.8 GB. The save list
is repeated after each `mc_source`, which re-reads the circuit and resets it (a
test checks this). Results are cached by deck, keeping the 64 most recent, so a
long-running process doesn't keep them all. ngspice's `save` takes at most 1,000
names (`LOTS` in its `cpdefs.h`) and refuses a longer line whole ("save: too
many args."), so that a lifetime check's testbench that meters every device of a
large block saved none of its nets' voltages: the deck keeps the list on one
line while it holds 1,000 names or fewer, and otherwise splits it into lines of
40, as the capture's (`analysis_saves` in
ledare/toolbox/ngspice/compile/deck.rs;
ledare/spec/measurements/framework/decks_ngspice_test.py simulates a list of
1,201). *Rejected:* lines of 40 for every list (would change the bytes, and
rerun the simulations, of every deck whose analyses save 41 to 1,000 vectors,
which ngspice already took on one line). What a deck keeps of the rest of the
circuit is its operating point, once (next entry).

**Every simulation keeps an operating point once a request and seed, after the
seed's analyses: the DC solution of the circuit with every source at its DC
value, with the voltage of every schematic net inside the testbench's instances,
every device's quantities as ngspice lists them, and of a noise analysis each
device's contribution to its totals, of the devices that aren't an extraction's
parasitics; a capture that fails fails no session, and says so in its outputs.**
The owner decided it (2026-11-26) so that a view of the results can show the
operating point on the block's schematic and on the bench's fixture at every
simulated condition, before and after layout, from the simulations that the
checks ran. After each seed's analyses, in the request's own lines, the deck
writes `<seed>_op.raw`, `<seed>_devices.show` and, after each `Noise` analysis,
`<seed>_<index>_noise.raw`, which [simulations.md](../../simulations.md), "What
every simulation keeps of its operating point", describes to the byte
(`captured` in ledare/toolbox/ngspice/compile/deck.rs): `destroy all`; a `save`
of the inner nets, which adds to the deck's list; an `op` at the last analysis's
tolerance and on its matrix solver, as that analysis solved its own operating
point, so that it is as likely to converge (`reltol=1e-6`, or a gradient's
tolerances, after an `Op` or a `Dc`; `reltol=1e-3` after the others; SPARSE
after a `Noise` and after a transient that names it, an activity's metered one),
whose messages go to a file of the session's (`op >& <file>`); where ngspice's
`sim_status` says that it converged, its `write` and a `show` by device letters,
and where not, the marker of none, `no_operating_point` written as the failed
solve's plot's one vector and the listing's one line "no operating point"; then
`sim_status` as the analyses left it, by which ngspice exits, the options as
they were, and `delete all` and the deck's own `save` lines, which put the list
back. Each output's path is named once, in a variable, as the merge tool counts
the paths that a request's lines write. So a capture that fails, as where no
Newton iteration from the circuit's DC values converges though a sweep of one of
them did (a source of 1e300 V,
ledare/spec/measurements/framework/captured_test.py), keeps every analysis's
output to the byte and fails no session: the kernel fails one on any line of
ngspice's log that begins as an error, or a missing output, and a failed `op`
writes "Error: The operating point could not be simulated successfully" and
leaves `sim_status` 1, by which ngspice exits 1. One failure it doesn't catch: a
solve that converges and whose load of the circuit after it fails writes
`error: circuit reload failed.` to the process's own error stream (dcop.c), past
the redirection, and fails the session; no circuit is known to do it. It is what
it is for every kind of analysis: the circuit at its sources' DC values, the
netlist's or what an `alter` last set (a shared deck's sources, an
`Op(sources=...)`'s, which persist), not the transient's start where a source's
waveform starts elsewhere, and after a DC sweep at the swept source's own value;
its own `op`, as `show` after a DC sweep gives its last point. The nets are the
schematic's at every level, but each module's ports, and of an extracted block
its schematic's (`Block.schematic`, which a measurement type's fixture carries
too, a copy of the request's, `Annotated.schematic` in
ledare/sim/compile/compile.proto) by the nodes that the extraction keeps their
names on (signoff.md, "Net names"), never the pieces of wire between them. The
listing names device kinds, `m`, `d`, `b`, `v`, `i`, `e`, `g` and `l`, none of
which an extraction makes, and never `r` or `c`, which would list every piece of
its wiring, so it needs no names; a PDK resistor's current is its body's, a
behavioural source on both PDKs. The noise totals need names, as ngspice saves
by exact name only (its `show` and `save` match no pattern): the netlister names
each device line that it writes (`netlister.circuit`, `devices`), and of each
instance of a PDK's subcircuit the devices that ngspice builds of its cell,
which a file of the PDK's own lists (pdks_and_tools.md, "The devices that
ngspice builds of each subcircuit cell are a file of their own per PDK, ..."); a
module of SPICE text's R and C cards, its extraction's parasitics, are by its
grammar the only cards that it leaves out, so the rule rests on no name's form.
Only a deck of a `Noise` analysis names them. Its `save` lines hold 40 names
each, as ngspice refuses a `save` of more than 1,000 (previous entry), which
made it save every vector of a noise analysis, and no name longer than 500
characters, as ngspice aborts on saving one of 515 or more, its frontend's
buffers being 512 (`BSIZE_SP`): a net or a device of a longer name is left out
of the capture, and the analyses run as without it. Each Monte Carlo seed
captures its own, each device's threshold the sample's; in a session of several
requests, each request its own, as their sources' values, and so their operating
points, differ. On a PDK whose subcircuits take Ledare's estimate of each
finger's stress, the capture comes before the seed's read-back of it, which
reads what it left as it was, as it alters no instance ("Ledare's estimate of a
PDK's diffusion's stress is written into ...").
ledare/spec/measurements/framework/captured_test.py holds every analysis's plot
and every read-back to the deck without the capture, to the byte, on both PDKs,
of the sessions that it simulates: operating points with AC analyses, alone and
driven, a DC sweep, transients of sources at and off their DC values, a noise
analysis and Monte Carlo samples that deal mismatch; and the merge request that
made the change found the OTA's spec reports and extracted figures, before and
after layout on both PDKs, the same to the byte as before it, the configurations
that it built. The experiment that preceded it measured 0.5 to 4 ms and 2 to 11
kB a simulation (the OTA's and the StrongARM's on sky130A), and the 1,014
parasitic resistors of the OTA's extraction at 0.36 % of its noise power, which
would have cost 50 kB and 85 ms a noise analysis; in the OTA's pools a capture
is some 3 kB before layout and 11 to 13 kB after it. A change to the capture
changes every deck and reruns every simulation of every block (about 28
CPU-hours), so its set is generous: a MOSFET's id, vgs, vds, vbs, vth, vdsat,
gm, gds, gmbs, cgg, cgs and cgd, a diode's id, vd, gd and cd. *Rejected:* saving
the inner nets at every point of every analysis (the StrongARM's variant would
roughly double from its 1.8 GB); views that run their own simulations (slow to
open, and not what the checks simulated); saved `@device[param]` vectors (every
device named, and one vector for each quantity of each); a capture at every
point of a sweep or a transient (the cost of the inner nets again); the
transient's true initial state (a deck would have to solve each source at its
waveform's start, a second definition per kind of analysis); `show` and `save`
of every device, the parasitics read out after (the cost above, for a figure
that no designer reads); one capture shared by the requests of a session (they
differ in their sources, and the merge tool would have to tell them apart); the
capture at an `Op`'s tolerance after every analysis (tighter than a transient's
or an AC analysis's own operating point, so more likely to fail where it
converged); outputs that the kernel lets be missing (a change of session.proto
and the kernel, where the deck alone can say what failed); a long `save` line
(above).

**Monte Carlo sample k has seed k, set with `setseed` before `mc_source`.**
ngspice seeds its random numbers from its process ID at startup (in the Wallace
generator's initialization, after its own fixed seed), so `set rndseed` has no
effect on `agauss` in the netlist, and results differ from run to run.
`.option seed` works but is re-applied by every `mc_source`, so all samples of a
session would be identical. Running `setseed k` and `mc_source` for every sample
gives reproducible values that do not depend on which session a sample runs in;
sessions of several samples (`monte_carlo_session` in the PDK descriptor, eight
on both PDKs) then only save time, loading the models and starting a solver
action, which on gf180mcuD is most of a sample's. The seed still draws process
variation, which is the die's; mismatch Ledare deals itself (next entry).

**Mismatch is dealt by device: a device's random values in sample k depend on k
and its identity alone.** ngspice draws the models' `agauss` from one sequence
in the order in which it expands the netlist, and an extracted netlist lists its
fingers in Magic's order, so a layout change that kept every device redealt the
whole sample, and its statistics moved by their sampling error. So each
descriptor lists the cells that vary and their random parameters
(`Simulation.mismatch_cells`), and a copy of the pinned models
(`<pdk>_mismatch_models`, ledare/toolbox/ngspice/models/mismatch_models.py)
takes each as an instance parameter, `mm_<parameter>`: `agauss(mu, alpha, n)`
becomes `mu + alpha / n` times it. The copy fails to build if a listed cell
draws otherwise (another parameter, another random function, two draws in one
assignment), if a listed cell is defined nowhere or a listed parameter drawn
nowhere, or if a cell that a class names, `extracted_cell` included, draws but
isn't listed, so that a new PDK can't fall back to the netlist's order
unnoticed. A sample's netlist gives each unit, a MOSFET's finger or one of a
resistor's or capacitor's multiplier, a standard normal value from a hash of k
and its identity: its device's path of instances from the testbench, its index
and the parameter (`DUT/X1/M1#3:vth0`; BLAKE2b-64 uniform extraction, pure-Rust
AS 241 inverse normal and Shewchuk exact sum in
`ledare/toolbox/ngspice/compile/mismatch.rs`, the deck compiler's, for every
caller), set by each seed of a session with `alterparam` before `mc_source`,
each written times `ledare_sign`, which each seed sets to 1, which changes no
double, and which the read-back of what ngspice simulated of the stress sets to
-1, to read a sample's circuit with every dealt value negated in one line rather
than one a value: on the folded cascode's samples, 7 kB of deck rather than 116
kB, with the samples' results the same to the bit. After layout a finger's index
is its rank among its device's fingers by where it is, y then x, as a gradient's
netlist writes them, and a resistor's or a capacitor's unit is dealt from its
pool in the netlist's order, as the netlist gives no place of them
(`Block.units`, places.py): schematic passives of a varying cell that an
extracted card can't be told apart among are pooled in the flat netlist — a
capacitor by its cell, its top and bottom plates' nets in order, and its width
and length in whole nm; a resistor by its cell, its two ends either way round,
its body net, and its width and length in whole nm (using a class's fixed width
where it states no width parameter, read as LVS reads sizes) — and each pool's
cards are dealt in netlist order to its schematic devices sorted by path, each
as many as its multiplier; a unit carries its schematic device's cell, and each
extracted passive of a varying cell must have a width and length equal to its
schematic device's in whole nm (rounded half to even, as LVS's `nm` reads
capacitor sizes), even for resistors where LVS allows a size tolerance: a card
missing a size, of no candidate's plate order or size, or a pool whose count
differs from its multipliers' sum is refused. A device alone on its key is a
pool of one, and every schematic unit index is dealt to one card, so what
dealing keeps is the pool's set of draws: its units are alike and in parallel,
so their order matters to their own values only, not to the pool's response to
first order (moving only by what the extracted wiring between them does). A
schematic device is one instance, whose value is its units' sum over the square
root of their number, which moves it as its units move its fingers, to first
order, so that the same sample before and after layout differs by what the
layout does. A module placed at several paths is written once per path; a dummy,
no unit, takes the models' nominal values. Monte Carlo samples simulate in
solver actions of their own, which depend on the copy, so that the others don't.
Their sessions' plans name the models (`PreparedSession.mismatch_models`), not
their requests: the kernel reads requests, and only planning, merging and
readers need the models. So a result is named by its request's digest and its
models, and a request that sessions simulate with both is simulated with each.
Values are written to 12 significant digits, so that a machine's last bit of
libm doesn't change a request. A sample's values are held to this definition,
not to CPython's bits: the inverse normal is written from AS 241's published
method and the sum from Shewchuk's, neither a translation of CPython's, which
would carry its notice (../decisions.md, "Code that translates another project's
code keeps its notice"), and a sample whose dealt values a change moves
simulates again rather than a quirk being kept (the lead's words: "accept
resimulation rather than keeping weirdness"; proposals/done/measurement_api.md,
Decided 4). None moved: Rust's values matched Python's across all 12,642
spec-pool Monte Carlo simulations, with zero changed requests, when
`LedareMeasurementCompile` switched to `:compile_rust`, and across every draw of
the symmetry calibration. A deck spells a float in Ledare's format, the spelling
of Python's `repr`, as another spelling would simulate every pool again
(layout_library.md, "Ledare writes floats and names as literals of its own,
..."). Each PDK's conformance test checks that a sample doesn't depend on
ngspice's seed for any class's cell, that the copy spreads NMOS and PMOS pairs,
a resistor of each class and a capacitor as the PDK's models do (a capacitor
whose mismatch it adds by its coefficient, a resistor whose mismatch Ledare
estimates by the estimate's, and one whose mismatch it puts back by the PDK's
own; the next two entries), and that a device of several fingers moves with its
fingers written one at a time. *Rejected:* sorting the extracted netlist into a
canonical order (a finger gained or lost moves every later device's draws);
`alter` of each instance's `delvto` and `mulu0` with the switch off (SKY130's
mismatch is in its model cards' vth0, toxe and voff, which no instance parameter
reaches, and it names the PDKs' inner instances); a mismatch model of Ledare's
from Pelgrom coefficients, at the gate and in `m`, for cells that the models
vary (it would replace the PDKs' models, which sign off the spread; for one that
they don't, see the next entry); copies of the models by hand (they drift from
the pinned PDK, which the generated copy follows or fails on); one value for all
of a device's fingers (each finger would vary as the whole device, not as its
own area); the schematic's devices written a finger at a time in every sample,
to share each finger's values exactly (the netlist would no longer be the
schematic's, for a residual of 4 to 6 % of the spread, rms: the second order of
SKY130's voff in each finger's own mismatch, and GF180MCU's models, which widen
each instance by 0.1 µm, giving a device of several fingers a few percent more
mismatch than its fingers apart); ranking a resistor's or capacitor's units by
place (the extraction would need their points, and every extracted netlist would
change); dealing extracted passives by cell and unordered nets alone (wrong for
two sizes on one pair of nets, and for two capacitors back to back); the copy
for every request (every simulation would run again); a line of a Monte Carlo
sample's deck that marks its models (what only planning reads, in what the
solver reads, in a format that one function knows); a field of `SessionRequest`
for them (a change to session.proto reruns every simulation: "A solver action
runs the kernel alone, ..."); a translation of CPython's `NormalDist.inv_cdf` (a
quirk kept, under its licence's notice, to spare a re-simulation); the port held
to the Python's `alterparam` text, translated only where it differs (the same
quirk, kept by a test). The conformance tests' own copy of the dealing
(`_dealt`, ledare/pdk's conformance_test.py) is an oracle that they hold the
deck compiler to, not a second implementation.

**A cell whose models draw no mismatch gets one from the PDK's documented
matching, or, where it documents none, from Ledare's estimate, whose coefficient
a sample's netlist writes.** Where the PDK's other models draw it, the copy puts
theirs back (next entry). GF180MCU's models vary its MIM capacitor with the die
alone (`mc_c_cox_2p0ff`), which moves a DAC's gain and not its steps, so the
CDAC's 3-sigma DNL and INL on gf180mcuD were 0 and passed, measuring nothing.
The descriptor states a Pelgrom coefficient A with its source
(`MismatchCell.added`), and the copy of the models multiplies the cell's value
by 1 + A / sqrt(area n) times `mm_<parameter>`, in its definitions and in those
of the cell that Magic extracts it as; n, the units that an instance is, is the
definition's unused `par`, which only a Monte Carlo sample's netlist writes, as
LVS reports it as a property error. The copy fails to build if a definition
assigns the value otherwise than once, as one expression, or uses `par`, and if
the models come to draw a mismatch of the cell that the descriptor doesn't list,
so that the two don't add up unnoticed. GF's electrical specification gives only
that adjacent 1 pF capacitors match to at most 1 %; Ledare reads that as 3 sigma
of their difference, A = 5.27 % µm, a 5 µm unit's 1.05 %. That reading stays the
PDK's answer, in the descriptor, as the user decided on 2026-10-31 ("the most
conservative reading results in a matching figure that's much worse than other
examples we found, so it makes sense to keep the actual number"), and the
results that rest on it name it, "the mismatch that Ledare reads from the PDK's
documented matching" (specs.md, "A spec check's report names the mismatches of
Ledare's choosing ..."). GF's models draw no mismatch of its 1 kOhm a square
poly resistor, ppolyf_u_1k, either, and GF documents none (its model document
marks its local statistical model N, table 1.4.4), so a statistic of resistors
alone was refused and one of MOSFETs and resistors under-reported its spread
(commit 22a235d3c): Ledare estimates it (pdks_and_tools.md, "Estimates"), 3.47 %
µm a device, of the body alone, SKY130's res_high_po's and res_xhigh_po's, as
the user decided (proposals/done/estimates.md, decision 9). The estimate's form,
which parameter varies over which area, is the estimate's, as it is Ledare's
choice (`MismatchEstimate`, decision 7): for ppolyf_u_1k, `r_rsh0`, its body's
sheet resistance, over `r_l` times `r_w`, the effective area that GF's Xyce
models vary their other poly resistors' bodies over; its heads are elements of a
model card of their own, which the copy can't multiply. The copy multiplies the
value by 1 + `mm_<parameter>` / sqrt(area n), and a sample's netlist writes
`mm_<parameter>` as A, in the netlists' unit of length, times the unit's value
("{3.47e-08\*ledare_mm_7}"), so that the coefficient reaches only the requests
of circuits that have the cell, where `added`'s is in the copy, on which every
Monte Carlo solver action of the PDK depends. Where the block gives its own
figure in the estimate's place, the netlist writes that figure, and where it
declines the estimate, nothing, the cell's units at their nominal values, as a
dummy's, so that the netlist is the one without the estimate (blocks.md, "A
block declines one of Ledare's estimates ..."). The netlist's dealer keeps which
of the two kinds the circuit has units of, dealt or, declined, not
(`note_declined`), which the plan records of each session
(`PreparedSession.estimates` and `added`). A unit's index after layout is its
rank among its device's, as for the cells that the descriptor lists
(`places.units`, given the estimates' cells). The conformance test holds an
estimated resistor's spread to the estimate's coefficient, its body's share of
the resistance alone, as it holds the MIM's to the descriptor's. *Rejected:*
reading GF's MIM figure as one sigma (A = 16 % µm, for a figure in a column of
maxima; the CDAC's units would need about nine times the area for the same DNL);
for the MIM, a coefficient from other processes' MIM capacitors (not this PDK's,
which publishes a figure; for a cell of which the PDK publishes none, it is an
estimate's basis); the instance's width scaled by its value (it would scale the
sidewall's capacitance and the leakage too, and an extracted netlist's widths
are Magic's); a capacitor beside each instance (a device that neither the
schematic nor the extracted netlist has); the estimate's form in the
descriptor's `mismatch_cells` (the descriptor would say how to vary a cell that
its PDK doesn't vary, decision 7); the estimate's coefficient in the copy, as
`added`'s (an edit of it would rerun every Monte Carlo solver action of the
PDK).

**A cell whose models set to 0 a mismatch that the PDK's other models draw gets
theirs back, by their own expression and the PDK's figure, which the copy deals
as it deals an `agauss` (decided by the user, 2026-10-31:
proposals/done/estimates.md, decision 1).** Such a figure is the PDK's
(pdks_and_tools.md, "A figure that a PDK's own other models and its model
document give is the PDK's, ...", which gives GF180MCU's facts): its Xyce models
draw ppolyf_u's body as
`mis_r = agauss(0, 0.7071*par_r*1e-06/sqrt(par*(r_l)*(r_w)), 1)`, the body's
resistance times 1 + `mis_r`, where its ngspice models declare `mis_r=0`. The
descriptor states the form and GF's figure (`MismatchCell.restored`: the
parameter, its area's parameters, the count of units and the pair's coefficient
as GF gives it), and the copy replaces the definition's `mis_r=0` with the Xyce
models' expression times `mm_mis_r`,
`0.7071*0.021*1e-06/sqrt(par*(r_l)*(r_w))*mm_mis_r` for ppolyf_u, gf180mcuD's
`poly_p`: what the copy makes of an `agauss(0, var_r, 1)`. A sample's netlist
deals `mm_mis_r` as a MOSFET's, a standard normal value per unit, and writes
`par`, as for `added`. The copy fails to build if a definition sets the
parameter other than once, or to other than 0, uses it nowhere, doesn't assign
its area or declare its count of units, uses that count, or comes to draw the
parameter, so that the PDK's two forms never add up unnoticed. The figure is the
PDK's, so the results that rest on it don't name it, as they name no model's own
mismatch, and it stays in the copy, as an `agauss`'s coefficient does: it
changes only with the PDK. The descriptor's test holds the figure and the form
to the Xyce models' line (`pdk_test`), so that a release that changes either
shows; the conformance test holds how far each sample moves `poly_p`, alone and
four in parallel, against the value that it dealt the resistor's units, to its
body's share times a unit's coefficient over the square root of its area, and
half that for the four. Only a cell that a class names is listed: nplus_u,
pplus_u and npolyf_u keep their 0 until a class names one. *Rejected:* GF's
figure as an `added` mismatch, 0.7071 `par_r` on `r_rsh0` (ppolyf_u assigns its
parameters on its .subckt line, which `added` doesn't multiply, and the
definition's own `mis_r` would stay beside a second form of the same mismatch,
which a later release of the models could set); its coefficient in a sample's
netlist, as an estimate's (the figure changes only with the PDK, as the copy
does, and a block declines or overrides an estimate, not a PDK's figure); an
estimate that rests on the Xyce figure, the same PDK's figure (decision 1's (b),
which the user didn't take).

**Every deck selects the KLU solver, and each analysis its tolerance, which an
`Op`'s and a `Dc`'s under a gradient tighten further.** ngspice is built with
KLU (see [pdks_and_tools.md](pdks_and_tools.md)), but SPARSE is still its
default, and on SKY130's extracted netlists KLU takes a third of SPARSE's time
or less (commit 4420cf9f5). At ngspice's default relative tolerance,
`reltol=1e-3`, KLU gives SPARSE's transients and AC responses, but its operating
points stop short of SPARSE's accuracy where a figure is a difference of
microvolts: `ota_gradient_test`'s plain pair's offset per current-factor
gradient doubled on sky130A, and the quads', the low-offset OTA's own, rose from
0.04 to 73 µV per %/mm. So `Op` analyses and DC sweeps run at `reltol=1e-6`,
where KLU gives SPARSE's figures in about the time that it takes at the default,
the plain pair's to three digits, and AC and transient analyses at the default,
their own operating points included. Under a gradient, `Op` and `Dc` run at
`reltol=1e-9` and `vntol=1e-12`, by the user's decision of 2026-11-23: at
`reltol=1e-6` and ngspice's default `vntol`, 1 µV, KLU's operating points still
stop up to a microvolt short, and a gradient's figure is the difference of two
cases' operating points, which the quads cancel to tens of nanovolts, so that
the quads' figures were that error, which the last bits of ngspice's arithmetic
draw. From decks the same to the bit, sky130A's current-factor figure before
layout was 0.72 µV per %/mm on macOS (arm64, whose compiler fuses multiplies and
adds) and 0.037 on Linux, and one ulp of the input moved the Mac's to 0.57:
`ota_gradient_test`'s ceiling, 0.5, failed on one machine and not the other.
Tightening either tolerance alone leaves the error; with both, KLU's figures are
SPARSE's within 0.0002 µV per %/mm, and the two machines' within 0.0003 (0.0375
on macOS, 0.0372 on Linux), at no cost that a session shows: the low-offset
OTA's and the current DAC's gradient sessions after layout took 2.3 to 5.6 s on
sky130A, and 0.06 s on gf180mcuD, at either tolerance. Each such `Op` and `Dc`
restores the default `vntol` after itself, as ngspice keeps it across analyses
and across the requests that a session simulates: a gradient that shifts no
finger, a current factor's along x with every finger at x=0, leaves the netlist
as it is without one, so its deck shares its lines with decks without a
gradient, which a session may simulate after it (decks_ngspice_test.py, of
ledare/spec/measurements/framework, simulates such a session). Every other
analysis is as it was. No check that holds a value within its analysis's
tolerance (signoff/holding.rs) simulates under a gradient. The deck says
`.options klu klu_refine=apply klu_refine_kcl=on` after its title (next entry),
which `mc_source` reads again with the circuit; each analysis's command says
`option reltol=...` first, as ngspice keeps it across analyses, as a transient
says its method (next entry). A `Noise` analysis runs on SPARSE and restores KLU
(`option sparse` before the analysis and `option klu` after it), as ngspice 47
refuses noise simulation with KLU (entry below), and so does an activity's
metered transient, whose currents KLU leaves out of balance (the entry "An
activity's metered transient solves on SPARSE ..."). A test checks that ngspice
reports KLU as its solver, as it ignores an option that it doesn't know, and
SPARSE for `Noise` followed by KLU for an analysis after it. *Rejected:* KLU at
the default tolerance throughout (above); the gradient's tolerances for every
`Op` and `Dc` (every static solver action would rerun, the sign-off checks'
tolerances, which read the `Op`'s, would move, and its cost on extracted
netlists, as the low-offset OTA's DC sweeps of over 900 s, is unmeasured);
SPARSE under a gradient (KLU's speed on extracted netlists, above); restoring
`vntol` before each other analysis of a deck under a gradient (a request without
a gradient that a session simulates after it kept the gradient's, which changed
73 of 201 operating points' bits, found in review); a higher ceiling in
`ota_gradient_test` (the error reaches the plain pair's own figures, so that no
ceiling would tell them apart); ngspice the same to the bit on every machine
(fused multiply-adds turned off left the Mac's figures apart from Linux's, its
libm being Apple's, and any change of a deck would draw another error);
`reltol=1e-6` throughout (it bounds a transient's error per step too, and moved
transients' figures well beyond the solvers' difference, the same with SPARSE:
the mirror bank's settling after layout to 1 % from 53 to 71 ns on gf180mcuD,
failing its test that a finer step changes it by under 0.5 %); selecting KLU in
the PDKs' `.spiceinit` (the matrix solver is no PDK's choice, and every deck,
with a PDK or without, is simulated alike).

**Every deck enables DC KLU residual refinement and nonlinear KCL checking
(`klu_refine=apply klu_refine_kcl=on`).** When an extracted circuit places
low-resistance wire branches, controlled conductances, or MOSFET/diode internal
series/body resistances `G` alongside tiny off-device conductances `g`
(typically `gmin = 1e-12` S), forming `G + g` in one binary64 matrix entry
discards `g`'s low bits; inside Newton iteration that rounding flips from step
to step and prevents convergence or shifts weakly held nets. After PR #91
removed ngspice's transient operating-point fallback, `119 / 2,154` extracted
decks (`156` aborted analyses) of a downstream 12-bit SAR ADC failed
operating-point convergence on `main`, and `3` (`4` under `klu_refine=apply`
with `klu_refine_kcl=off`) silently accepted a `+32.265 V` BSIM4v5 non-root
breakdown state. Across Ledare's own `6,553`-request post-layout and sign-off
corpus, milliohm-rail cancellation shifted `ota_low_offset` (`gf180mcuD`) by
`1.271 mV` and `buck_stage` (`sky130A`) `i(vvdd)` by `56.5 pA`, while `tranop`
without the KCL guard left `t=0+` capacitive startup glitches on `power_switch`,
`inverter_x3`, and `current_dac`.

Every compiled deck (`ledare/sim/compile/deck.rs`) emits
`.options klu klu_refine=apply klu_refine_kcl=on` on line 2 after its title,
which `mc_source` re-reads on every Monte Carlo seed and which survives
`option sparse` / `option klu` toggles (those touch only `TSKkluMODE`, so SPARSE
analyses ignore refinement and subsequent KLU DC solves resume it).
`decks_ngspice_test.py` (in `ledare/spec/measurements/framework`) runs ngspice
on compiled decks (ideal-parts, `gf180mcuD`, `sky130A`, `Noise` followed by
`Op`, SPARSE `Tran` followed by `Op`, and 2-seed `mc_source`) and asserts on
ngspice's own debug line (`mode=op status=ok kcl=on`) that both options took
effect, since ngspice ignores unknown option names and continues past unknown
values.

The solver mechanism lives in `third_party/ngspice/klu_refine.patch` (off by
default in ngspice itself, enabled only by decks) and runs on KLU DC solves
(`MODEDC`) only when every instantiated device is in the 14-device allowlist
(`Vsource`, `Isource`, `Resistor`, `Capacitor`, `Inductor`, `VCVS`, `VCCS`,
`CCVS`, `CCCS`, `ASRC`, `Diode`, `BSIM4v5`, `BSIM4v6`, `Mutual`) without
`RFSPICE` `VSRCisPort` and without `USE_OMP` (failing closed with `scope=off`).
Every non-OMP DC matrix write in all 12 non-empty in-scope loaders routes
through `CKTkluRefineAddEntry` (Knuth `TwoSum` into `comp`, compiled with FP
contraction disabled and zero FMA instructions verified in disassembly) or
unconditional deferral of handled linear/device ohmic conductances (`RES`,
`VCCS`, `rshunt`, `CKTdiagGmin`, `BSIM4v5`/`BSIM4v6` `gdpr`/`gspr` and
`rbodyMod`, and `Diode` `gspr`), enforced statically by
`//third_party/ngspice:klu_refine_sources_test`, against pinned PDK model cards
by `//third_party/ngspice:klu_refine_pdk_cards_test`, and against live drawable
cell lowering by `//ledare/pdk:klu_refine_lowering_test`. Each DC Newton step
refines KLU's solve by restarted GMRES with double-double branch-wise residual
evaluation and a strict Pareto acceptance guard; `klu_refine_kcl=on` rejects
nonlinear KCL residuals on nodes touching deferred branches above the `1 pA`
floor (falling back to stock `NIconvTest` on non-finite residual or tolerance).
On `fb_sing` or `fb_nonfin`, `NIiter` keeps `CKTrhsOld`, `CKTmode`, `iterno`,
and `ipass` unchanged for a same-mode redo without `CKTload` replay and runs the
remainder of that `NIiter` call on stock KLU. Transient time steps, `ac`,
`noise`, and SPARSE solves bypass refinement completely.

With both options enabled, all `119 / 2,154` downstream OP failures (`156 -> 0`
aborts) and all `4` `+32.265 V` traps disappear (`0` `> 10 V` excursions across
all `2,154` downstream requests), with `0` `scope_off`, `0` fallbacks, and
`0 / 51,604` single-point plots over per-analysis tolerance across all `8,675`
downstream and repository requests. Quiet interleaved corpus wall time vs `main`
is `1.019×` on downstream `both_ok` (`1.097×` all `2,154`, including `main`'s
`119` early aborts now running to completion) and `1.150×` across the
`6,521`-request repository corpus (`+0.72%` for `kcl=on` over `kcl=off`;
transient-heavy blocks stay near `1.01×–1.05×`, DC-sweep-heavy blocks reach
`1.35×–1.95×`). Across the full repository test suite (`6,216` tests), `0` block
spec, limit, layout, DRC/LVS, or sign-off checks failed; only
deck-text/digest/manifest tests and x86 exact-recording goldens moved (refreshed
in the adoption commit). Full design and measurements are in
[klu_floating_net_refinement.md](../../proposals/klu_floating_net_refinement.md).

*Limits:* Refinement does not remove binary64 rounding inside device loader
expressions *before* a matrix write, binary64 accumulation into RHS `b`
(`CKTrhs`), matrix entry sums spanning more than ~106 bits (`dd-range.cir`),
unrestored `CKTstate0` limiting state on `fb_sing`/`fb_nonfin` redo outside
`MODEINITJCT`, or severely corrupted preconditioners; it applies only to KLU DC
solves on the 14-device allowlist without `USE_OMP`.

*Rejected:* Leaving refinement off (leaves `119 / 2,154` downstream extracted
decks failing OP convergence after PR #91, `3` silent `+32.265 V` non-root
captures, milliohm-rail errors on `ota_low_offset` and `buck_stage`, and `t=0+`
capacitive startup glitches; enabling `klu_refine=apply` with
`klu_refine_kcl=off` still leaves `4` silent `+32.265 V` traps and the `t=0+`
glitches for only `0.72%` corpus savings); branch-equation wires replacing low-R
parasitic resistors (adds branch unknowns and rows for every extracted wire
resistor and still misses MOSFET/diode internal `gdpr`/`gspr`/`rbodyMod`
branches — ablation showed `wires-only` still fails `9 / 2,154` downstream
decks, `18–19` aborts); externalizing transistor series resistances out of PDK
models (rewrites PDK models and extracted netlists, breaks PDK fidelity and
LVS/extraction correspondence, and still needs wire-resistor refinement
afterward); switching to VACASK 0.3.4 (a separate simulator ecosystem lacking
Ledare's pinned PDK qualification, `show_exact` readback, mismatch/stress
plumbing, and sign-off infrastructure); a per-block opt-in (forces every new
extracted block or downstream design to hit OP failures or silent `+32 V` traps
first, splits solver behavior across blocks, and misses milliohm-rail and
`tranop` fixes on blocks that do not abort); waiting on upstream ngspice
(`klu_refine.patch` is not yet upstreamed, and waiting would leave downstream
extracted blocks unable to simulate after PR #91 — keeping the patch isolated
and opt-in in `third_party/ngspice/klu_refine.patch`, guarded by
`klu_refine_sources_test`, `klu_refine_pdk_cards_test`, and
`klu_refine_lowering_test`, keeps ngspice upgrades mechanical and leaves a clean
upstreaming path).

**The pinned ngspice binary has no transient operating point by construction,
rejects entry-less circuit equations at setup, rejects non-finite iterates, and
does not leak a diagonal `gmin` shunt after source stepping; every compiled deck
also emits `optran 1 1 1 0 0 0`.** Stock ngspice 47 enables
`optran 1 1 1 100n 10u 0` by default (`src/frontend/init.c`), so when `CKTop`
fails direct Newton iteration, gmin stepping and source stepping, it silently
runs a 10 µs transient (`OPtran`) and publishes the final time point as the
operating point, printing only `Note: Transient op started` and
`Note: Transient op finished successfully` on stderr. Every caller of `CKTop` is
affected (`op`, `tran`, `ac`, `noise`, and each point of a `dc` sweep under
`ngbehavior=hsa`). In addition, three simulator bugs undermine operating-point
soundness: (1) a circuit equation with no matrix entry in its row or column
(such as a dangling current source `I1 0 n 1m`, or two current sources in
series) is silently ignored by SPARSE (`TRANSLATE=YES`) and hits KLU's
`NodeCollapsing` compaction (`src/maths/KLU/klusmp.c`, added in upstream
`b08eb2266` for VBIC's 5th netlist terminal `dt` in `examples/vbic/self-heat.sp`
when `RTH = 0`), whose 0-based/1-based indexing bug on
`KLUmatrixNodeCollapsingNewToOld` shifts the solution mapping and corrupts
healthy nodes when an empty node precedes another node; (2) `NIconvTest`
(`src/maths/ni/niconv.c`) checked only `isnan(new)`, letting `±inf` pass because
`fabs(inf - old) > inf` is false — including when `KLU_refactor` accepts a zero
pivot in a 1×1 block (such as a single floating node driven by a current source
with a capacitor to ground) and `KLU_solve` divides by zero to produce `±inf` or
`NaN`; and (3) `gillespie_src` in `src/spicelib/analysis/cktop.c` ended with
`ckt->CKTdiagGmin = ckt->CKTgmin = gminstart;`, clobbering `CKTdiagGmin` with
`gminstart` (`1e-12` S) and leaking a `1e-12` S shunt to ground on the matrix
diagonals that exist for the rest of that job (a transient after its own
source-stepped operating point or later `dc` points) and later analyses in the
session until a gmin-stepping run reset it. A downstream extracted block
reported 70 nA where the circuit carried 12 pA and a transient that started 1.87
V from its DC state because of these behaviours.

Because every log-scanning guard against `OPtran` has holes (`set printinfo`
suppresses `ERR_INFO` notes, `op >& file` redirects output, and `.spiceinit` can
re-enable `optran`) and nothing in Ledare needs transient operating points, the
pinned build removes `OPtran` by construction
(`third_party/ngspice/op_soundness.patch`): `cp_init` (`src/frontend/init.c`) no
longer invokes `com_optran` (leaving stock stepping defaults — direct solve on,
1 gmin step, 1 source step — with zero startup output), `CKTop`
(`src/spicelib/analysis/cktop.c`) never calls `OPtran`, `OPtran()` returns
`oldconverged` immediately, and `com_optran` (`src/spicelib/analysis/optran.c`)
restores stock storage semantics (so `.control` stepping settings do not leak
into unrelated sourced circuits or `mc_source` reloads while `.spiceinit`
settings with step size `0` still persist across loads), rejects any non-zero
step size with a clear `Error:` on stderr without mutating stepping settings,
and keeps step size `0` valid with stock output. Every compiled deck still emits
`optran 1 1 1 0 0 0` in `.control` right after `set filetype=binary` and before
its first analysis so that `optran` turns off stock ngspice's transient fallback
when a deck is run by hand on an unpatched build (the pinned build differs from
stock ngspice in the other safeguards below as well). The solver kernel
(`ledare/toolbox/ngspice/solver/lib.rs`) needs no change: it has no log-text
check for `Note: Transient op started`, because the note can no longer fire, and
fails these sessions through its existing `reported_error` path.

`op_soundness.patch` also: (a) checks after `DEVsetup` and `rshunt` allocation
in `src/spicelib/analysis/cktsetup.c` (before `SMPconvertCOOtoCSC`) that every
non-ground equation in `ckt->CKTnodes` — voltage or current, netlist-named or
device-internal, with no name-based or origin-based exemption — has at least one
allocated matrix entry in both its row and its column under both KLU and SPARSE,
failing with `E_SINGULAR` and `Error:` lines naming the first ten missing nodes
and counting any remaining ones before any solve or KLU node collapsing
(exempting `#` names can be bypassed by user nodes such as `bad#foo`; no
built-in device in this build produces a legitimately entry-less internal node —
VBIC's `dt` in `examples/vbic/self-heat.sp` is an explicit 5th netlist terminal,
and the only built-in `CKTmkVolt` node that can end up entry-less,
`BSIM3SOI-FD`'s `m1#Body`, is an upstream missing-`B3SOIFDBbPtr` bug — and
exempting any entry-less internal node still triggers KLU's `NodeCollapsing` bug
and corrupts healthy nodes); (b) makes `NIconvTest` reject
`!isfinite(new) || !isfinite(old)` (which also rejects KLU's unpatched 1×1
zero-pivot divide during refactorisation, since `KLU_solve` divides by zero and
writes `±inf` or `NaN`); and (c) guards `gillespie_src`'s exit assignment on
`ckt->CKTgshunt > 0`: when `gshunt` is positive, it runs stock's statement
(`ckt->CKTdiagGmin = ckt->CKTgmin = gminstart;`) unchanged, so that from the
same incoming state the routine does what stock does; otherwise (including the
default `gshunt = 0`), it restores `CKTgmin` to `gminstart` and sets
`CKTdiagGmin` to `0`, removing the `1e-12` S leak. A session that source-steps
at `gshunt = 0` and then sets a positive `gshunt` still differs from stock,
which carries the earlier `1e-12` S into the later analysis.

This is a soundness rule, not a convergence aid: circuits that previously
appeared to converge only through the transient fallback, a leaked shunt, an
entry-less equation or an unchecked `±inf` now fail honestly, and captures that
took the fallback now take the existing `no_operating_point` path. *Limits:* a
device model's own internal `gmin` conductance can still carry an entire bias
current (for example, a reverse-biased diode with `IS=1p` fed by a 1 mA current
source solves to `1e9 V` under both SPARSE and KLU, in stock ngspice and in this
build alike), which is ngspice's device model rather than the leaked diagonal
shunt fixed here; a matrix entry that overflows during assembly (for example,
two behavioural sources each stamping `1e308 * v(a)` with a 1 A source into `a`)
gives SPARSE a finite iterate (`v(a) = 0`) that leaves the current unbalanced,
on `main` and on this build alike, because `NIconvTest` checks the solution
rather than the matrix; and this build does not change how an explicit positive
`gshunt` behaves — stock ngspice applies an explicit `gshunt` inconsistently
(the first direct solve ignores it, after any gmin stepping it applies, on
`gillespie_src`'s zero-source-ladder path a transient following a shunted
operating point runs without it, and when both the zero-source solve and its
inner gmin ladder fail, neither build reaches `gillespie_src`'s exit line and
both leave `CKTdiagGmin = CKTgshunt`, so a 1 mS shunt can survive
`option gshunt=0`), and Ledare's decks never set `gshunt`. All three are outside
this rule. *Rejected:* leaving the transient fallback on and flagging it (a
transient-settled endpoint is not a DC solution and still lets fabricated
currents, voltages and transient initial states through unless every consumer
inspects warnings); keeping an opt-in `optran` guarded by kernel log scanning
(`set printinfo`, `op >& file`, and `.spiceinit` bypassed log-text checks, and
saving `.control` stepping flags in `com_optran`'s statics leaked one circuit's
stepping flags into unrelated sourced circuits); assigning
`CKTdiagGmin = CKTgshunt` on exit from `gillespie_src` (when
`.options gshunt=0.001` is set and the source-stepped operating point solves
with `CKTdiagGmin = 0`, turning `CKTdiagGmin` on at exit shifts the next
transient point and later `op`s from 0.5 V to 0.333 V even after
`option gshunt=0`); leaving `CKTdiagGmin` untouched on exit from `gillespie_src`
(when `.options gshunt=0.001` triggers the inner zero-source gmin ladder, the
ladder leaves `CKTdiagGmin = 0.001` for source stepping, and leaving it
untouched on exit keeps that 1 mS shunt in a later `op` even after
`option gshunt=0`, holding `v(m)` at 0.333 V where stock gives 0.49999999975 V);
setting `CKTdiagGmin = 0` unconditionally on exit from `gillespie_src` (with
`.options gshunt=0.001`, failed true gmin stepping sets `gminstart = CKTgshunt`,
so stock leaves 1 mS on the diagonals whereas `= 0` removes it, and a later
direct solve can depend on stock's `1e-12` S diagonal shunt to avoid falling
back to gmin stepping and applying the 1 mS shunt); initializing `CKTdiagGmin`
from `TSKgshunt` in `CKTdoJob` (`CKTdoJob` already copies `TSKgshunt` into
`CKTgshunt`, leaving `CKTdiagGmin` at `0` on the initial direct solve; copying
`TSKgshunt` into `CKTdiagGmin` there added a diagonal shunt to the first direct
solve, changing a 1 mA / 1 kΩ circuit with `.options gshunt=0.001` from 1 V to
0.5 V); patching KLU's `klu_refactor.c` to reject 1×1 zero pivots
(`NIconvTest`'s non-finite check already rejects the resulting `±inf`/`NaN`
solution, and patching SuiteSparse KLU adds an `LGPL-2.1-or-later` patch that
would need re-deriving across upstream SuiteSparse bumps); a DC re-solve after
the transient fallback (the final Newton solve fails the same way when the
circuit has no DC solution or is singular; the second `op` in the motivating
report only appeared to converge because the leaked `1e-12` S diagonal shunt
remained on existing matrix diagonals); setting `optran` in `spinit` or a PDK's
`.spiceinit` (a compiled deck run by hand on stock ngspice should still turn off
stock's transient fallback, and refusing transient fallback is no PDK's choice;
compare the KLU decision above); `optran 0 0 0 0 0 0` (also disables direct
Newton iteration, gmin stepping and source stepping instead of removing only the
transient fallback).

**A `Noise` analysis's output is its spectra plot, which readers integrate over
the band that they state; its totals plot, of each device's contribution, is the
capture's, a second output; it saves the four noise vectors only in decks that
run it, and simulates alone.**
`Noise(output, source, start_hz, stop_hz, points_per_decade)` runs ngspice's
small-signal noise analysis (`noise v(<output>) V<source> dec ... 1`) at the
testbench's DC operating point at `reltol=1e-3`, unsetting `sqrnoise` so the
spectra are always amplitude densities in V/√Hz, switching to SPARSE and
restoring KLU (`unset sqrnoise`, `option sparse`, `noise ...`, `option klu`,
`setplot previous`). ngspice creates two plots, the spectra and then the totals,
when `stop_hz` is strictly above `start_hz` (enforced conservatively to a
relative span of at least `1e-12`, within `[1e-100, 1e100]` Hz so ngspice's
decimal parsing and decade stepping neither collapse the band nor overflow), so
`setplot previous` selects the spectra plot for the deck's `write`, the
analysis's one output (`<seed>_<index>.raw`), which the unchanged solver kernel
validates by its plot prefix (`noise spectral density curves`); `Result.onoise`
and `Result.inoise` expose the spectra as read-only arrays in V/√Hz, and callers
integrate them over the band they state. The last argument, 1 point a summary,
makes ngspice give the totals each device's contribution, of which the deck
saves those of the devices that aren't an extraction's parasitics, each MOSFET's
with its channel's thermal and its flicker noise, and then writes the totals as
the capture's output, `<seed>_<index>_noise.raw` (`setplot next`; the entry
"Every simulation keeps an operating point ..."); the spectra stay the same to
the byte in the decks that ledare/spec/measurements/framework/captured_test.py
simulates. Only a deck with a `Noise` analysis appends `onoise_spectrum`,
`inoise_spectrum`, `onoise_total` and `inoise_total` to its `save` line (all
four are needed, or ngspice prints an error that fails the session), and the
devices' totals on lines of their own, leaving every other deck's `save` lines
as they were. The deck compiler's `shares` admits `Op` and `Ac` alone, so a
`Noise` analysis simulates in its own session without changing the merge tool.
*Rejected:* readers of ngspice's totals for a figure (its totals cover only the
analysis's whole band, where a spec states its own); running the whole deck on
SPARSE (changes other analyses in the same deck); adding the four noise vectors
to every deck's `save` line (changes every existing request's bytes and reruns
every simulation); upgrading ngspice for noise on KLU (reruns every simulation
without a measured runtime need).

**Transient integration is selected per analysis.** The measurement API's
`Tran(..., method="trapezoidal")` is the default, and `method="gear"` chooses
Gear, a keyword-only option. The DAC uses Gear through this option, with its
refined comparison explicitly choosing trapezoidal integration, instead of a
private analysis subclass. Every transient's commands, as the deck compiler
writes them, select its method, including the default: ngspice keeps this option
across analyses, and a preceding Gear analysis must not change a later default
analysis or the next Monte Carlo seed's sequence. `Tran` refuses another method
when it is made, before anything simulates it. A real RC regression
(decks_ngspice_test.py, of ledare/spec/measurements/framework) compares both
methods with the analytic response and checks mixed analyses and two seed
reloads against standalone baselines. *Rejected:* changing the global default to
Gear (changes other benches); putting the choice on the simulation (mixed
analyses need independent choices); writing only nondefault options (lets Gear
leak into later defaults); keeping the DAC's private subclass or accepting
arbitrary SPICE option strings (hides a reusable choice and bypasses typed
validation).

**An activity's transient is stored from two of its greatest steps before its
period, its solution the whole transient's, or whole where that isn't sure.**
Sign-off's planners say where an activity's readers start, the period's start,
in the deck compiler's `Tran.read_from` (compile.proto), and the compiler, which
knows the session's startup lines, decides what ngspice stores (stored.rs's
`stored`): `tran`'s tstart and its greatest step, or the line that it wrote
before. ngspice simulates from 0 but stores only each accepted point at or after
tstart (dctran.c), so the readers, which keep the period that the transient ends
with, interpolated at its start (extract.rs's `period`), read what they read
before, to the bit: no step exceeds the greatest, so a point falls before the
period. That holds of ngspice's readings of the numbers, which aren't correctly
rounded (inpeval.c, a mantissa times `pow(10, e)`): within 1e-250 to 1e250 s
they are within far less than 1e-12 of what is written, and outside it, where
the power of ten or the number is subnormal, they can be off by orders or 0, so
the compiler stores from a later time only where every number is within that
range and the margin holds by more than 1e-12 of each; the second step is that
margin. ngspice's default greatest step is the step, or a fiftieth of the stored
span where that is less (traninit.c), so a transient stored from a later time
states its greatest step: where the activity states none, the step, where the
whole transient's default is the step by more than 1e-12, which ngspice reads as
it reads the step, to the bit. ngspice's variables can change what it stores of
such a transient: `interp` writes it at multiples of its step from tstart
(outitf.c), `nostepsizelimit` makes the default a fiftieth of the stored span,
and `autostop` with a measurement can end it before it stores a point; and
ngspice reads a variable's name through escapes (`nostep\sizelimit`). So what
may set one is held to what Ledare knows to change neither the steps nor what is
stored, rather than refused by name: a transient is stored from a later time
only where every startup line is `set ngbehavior=<word>`, as the pinned PDKs'
are, and Ledare's copy of a PDK's models refuses an option card but of `scale`,
the pinned PDKs' one option, `wnflag`, BSIM4's binning by a finger's width, and
`tnom`, the models' reference temperature, each set to a number apart by blanks
(after a value's operator ngspice reads another option,
`scale=1u>nostepsizelimit`), and a measurement
(ledare/toolbox/ngspice/models/models.py), as the compiler sees the startup
lines alone. Otherwise the transient is stored whole too, its line as before:
where the default may be the fiftieth, which ngspice computes of its reading of
the stop and which no written number is sure in general to read back as, where
the margin reaches 0, where a stated greatest step isn't above 0, or where a
number is outside the range. The stored part before the period was never read
(every reader of an activity's results reads its period alone), and it was most
of a result: a downstream block of 94 MOSFETs stored 1.67 GB a run, 8 of 18
periods read, and the buck stage's pools on gf180mcuD, of 12 periods, stored a
tenth after the change (6.1 MB to 0.59 MB of electromigration's, 11.8 MB to 1.1
MB of the hot carrier check's), their readings the same bytes. The measurement
API's `Tran` has no such field, so no spec pool's request changes. A decks test
(decks_ngspice_test.py, `StoredFromTest`) holds the stored rows to the whole
transient's tail, bit for bit, and a planner's test
(`physics_a_stored_transient_reads_as_the_whole`, em_plan_tests.rs) holds the
readers' periods and channels of the planned transient to the whole one's, where
the stored span's own default greatest step would differ. *Rejected:* refusing
the variables that change what is stored by name (ngspice reads names through
escapes, and a third, `autostop`, came to light after two); the planner deciding
tstart and the greatest step (it doesn't see the startup lines, and a whole
transient that it had given the step as its greatest step would differ from the
one that it was under `nostepsizelimit`); storing from the period's start (the
first stored point falls after it, which the readers refuse); one greatest step
of margin (exact but for the rounding of ngspice's reading); a reader that takes
the stored points as they come (the interpolation at the start then reads other
points); thinning, resampling, ngspice's `interp` or single precision (each
changes the readings); writing ngspice's default greatest step of a fiftieth as
a number (it may read back other than ngspice computes it); the field on the
measurement API's `Tran` (a spec's readers read whole transients, and every spec
pool's requests would be open to change).

**An activity's metered transient solves on SPARSE, and so does the operating
point kept after it.** Sign-off's planners name a transient's solver in the deck
compiler's `Tran.solver` (compile.proto): SPARSE of the one transient that they
plan, an activity's of its metered testbench, which they build with its solver
where the metered copy is made (em_plan.rs's `metered_transient`, which the
electromigration check's pool and the hot carrier check's both plan through): an
activity's period holds its timing and no transient (`Period`), so no request
for a metered transient names another solver, and none is changed after it is
made. The compiler selects it after the transient's other options and restores
KLU after the transient (`option sparse`, `tran ...`, `option klu`), as it does
of a `Noise`, and the operating point kept after a request's last analysis
solves on that analysis's solver (the entry "Every simulation keeps an operating
point ..."), so on SPARSE after such a transient, restoring KLU after itself.
The deck still says `.options klu`, and a transient that names no solver has the
lines that it had: the measurement API's `Tran` has no such field, so no spec
pool's request changes, and every electromigration and hot carrier pool's
activities simulate again.

A metered testbench joins each terminal of the block's devices to its net
through a 0 V source (signoff.md, "A switching block's wires are held over the
period ..."), so a net inside the block joins sources alone, and its row of the
simulator's matrix is the sum of their currents: a solution holds it to the
rounding of that sum, whatever the tolerances. KLU's didn't. A downstream
block's control logic, 466 MOSFETs through 1,864 sources at 15 conditions on
gf180mcuD, was left up to 59 nA at a net whose largest current was 6.6 µA then,
at 10 of the conditions more than the electromigration check's balance takes
(`KCL_TOLERANCE` of the currents' sizes, and 1 pA), which failed its test with
every wire within its limits. At the worst condition and time of that net, where
the two solvers' stored times are within 2e-15 s of each other, its voltage was
0.16 mV from SPARSE's and a terminal's current 48 nA of 2.3 µA. KLU's transients
took other steps than SPARSE's at every condition, so over the conditions the
two are compared at the times that both store to the bit, a third to a half of
each transient's: there they differ by up to 62 µV and 9.4 nA at the 12
conditions where both take as many steps, and by up to 2.5 mV and 82 µA at the 3
where KLU takes more. At a step of 10 ps ngspice aborted one condition's
transient on KLU, its timestep too small. On SPARSE the same decks leave under
2e-17 A at each of the 202 such nets at every condition, take the same time, 4
to 5 s each, and solve their operating points without the gmin stepping that 12
of the 15 took on KLU (2026-12-04, ngspice 47). Neither of the two ordinary
transients that were compared shows the defect: the same block's spec's
transient before layout, of 41,927 points, is SPARSE's within 7e-14 V on KLU in
the same 18 s, and the Miller OTA's extracted transient on sky130A within 8e-10
V. A metered testbench holds no extraction's wiring, where SPARSE takes twice
KLU's time or more (below): the pools meter the block's schematic's devices in
its activity's testbench. Nothing enforces that, as `metered` copies the
testbench's other instances as they are, so a pool that came to meter an
extracted netlist would pay SPARSE's time on it. ngspice gives KLU its `pivrel`,
1e-3, as its pivot tolerance (klusmp.c's `SMPreorder`), by which KLU keeps a
diagonal entry as its pivot where it is a thousandth of its column's largest,
and it factors again on that order through the transient (`klu_refactor`, which
chooses no pivot); beside a terminal's node's own conductance its column holds
the source's 1. With `pivrel` at 0.1 or at 1 KLU left under 2e-14 A and under
2e-17 A at those nets, so the pivots that the tolerance admits are what leaves
the currents.

A planner's test simulates an activity's transient as planned, of a shift
register of 10 flip-flops, 200 MOSFETs, and holds each net inside it to 1e-14 A
at every stored time
(`physics_a_metered_transients_currents_balance_at_each_net_inside`,
em_plan_tests.rs): on KLU ngspice left 1.2 nA there and aborted that transient
at 2.5 ns, on an arm64 Mac, though what KLU leaves varies with the order of a
deck's lines, and of the same register at 8 flip-flops it left nothing. The deck
compiler's tests hold the lines (deck_tests.rs), and decks_ngspice_test.py's
`SolverTest` that ngspice reports SPARSE for such a transient and for the point
kept after it and KLU for an analysis after it, and that of an RC, which either
solver solves, the transient and the analyses after it are the same as with the
transient on KLU. *Rejected:* a greater `pivrel` in every deck (KLU's time on
extracted netlists is why the decks select it, and the Miller OTA's extracted
transient on sky130A took 3.3 s, 4.8 s at `pivrel=0.1` and 23 s at 1, against
SPARSE's 6.6 s; every simulation of every block would run again); a greater
`pivrel` for the metered transient alone (at 0.1 KLU left a thousand times what
SPARSE does, 0.01 aborted one of the block's transients that 1e-3 hadn't, and
KLU's operating points took gmin stepping at any); SPARSE for every deck (the
same block's transient after layout took 227 s on KLU and hadn't ended on SPARSE
after 540 s); SPARSE as the metered deck's own solver line (the solver is an
analysis's, as a `Noise`'s is, which a request's other analyses don't share); a
patch of ngspice's KLU interface that factors anew where a refactorization's
pivots grow (`klu_rgrowth`; it changes the simulator of every deck, for a defect
that no other deck has shown, and stays open should one show it); a wider
`KCL_TOLERANCE`, or an exception that states the imbalance (the balance found
the simulator's error, of 1 % of a net's current, which either would pass on to
every figure read of the transient); a period that holds its transient, whose
solver `metered_transient` sets on its copy (the period's request names no
solver and its simulation's names SPARSE, which the function's comment said and
the request that a reader of the period has didn't); a refusal of a metered
transient that doesn't name SPARSE, by the deck compiler (its fixture is one
like any other, whose netlist sign-off has joined the sources into already:
their names are generated, but nothing of the request states that its testbench
is a metered copy; and KLU fails some such transients and not others, so the
compiler has none to refuse as one that can't hold: at 5 of the block's 15
conditions what KLU left was within the check's balance) or by
`metered_transient` (`period` alone makes what it would refuse, so it would
guard a state that the period's type leaves out).

**Probes walk the circuit.** A probe is the path to a net, `DUT.X1.mid`. It used
to be split at dots, so a net named after a terminal (`DUT.M1.d`) became
instance M1's net `d`. The walk, `probed` (ledare/sim/compile/probed.rs, which
`spec_decode::lookup` re-exports), takes the rest of the path as a net if the
module has a net of that name, and otherwise follows the next instance; in a
module of SPICE text, such as an extracted layout, the rest names a node of its
flat netlist. A probe of a net that doesn't exist is an error, not a missing
vector later, and so is a probe of a port inside an instance (`DUT.y`): ngspice
has no node of that name, as the port's node is the parent's net. It is the one
walk: the deck compiler saves a probe's node by it, the runner decodes results
and builds each fixture's view (`FixtureView`) by it, and `spec_runner plan`
resolves each call's bound `ledare.Probe` roles through it and refuses invalid
probes in its words before any measurement type runs. decode_test holds it to
the answers of the Python walk that it replaced, recorded before step 8 of
proposals/done/measurement_api.md deleted it, on schematic, nested, dotted,
extracted and wrapped probes and each refusal, and
`//framework_tests/private:pool_views_test` on real blocks' fixtures, their
pools' first-round views and dac_comparator's generated extractions, direct and
wrapped. *Rejected:* forbidding dots in net names (the drawing parser names
unlabelled nets after a terminal, `M1.d`).

**ngspice's raw plots are read by the solver's kernel, which writes each as an
Arrow file of its session's directory, and otherwise by the tests alone, with
the crate `raw_plot` of ledare/sim; every reader of a result reads its plots'
Arrow files with `waveforms_read`, which the kernel never links.** Every solver
action's key holds the kernel's closure (`kernel_closure_test`), so a reader in
or under the kernel's package would rerun every simulation of every block at
each edit of it: the kernel links the writer, `waveforms_write`, and keeps the
checks of a plot's header that the Python kernel made, in its words
(`plot_header`, ledare/toolbox/ngspice/solver), naming each vector in lower
case, its kind its line's third word, as `raw_plot` and the tests' reader do; it
links no map and no decoder ("A simulated series is an Arrow IPC file, ...").
The readers, each through `spec_decode`'s `SessionFiles`
(ledare/spec/runner/results.rs), which gives a session's files, of a member of a
session of several its own outputs without their prefix and the shared ones,
copying nothing: the runner's decoder (`decode_analysis`, which reads the
vectors that it decodes alone, a name that a plot repeats its last vector's) for
advances, extractions and `Show` calls, and through the extension `_decode` for
the Python that simulates in process; the verification views' curves
(ledare/view/spec/curves.rs, the vectors by their positions, the x axis the
first vector of the first's name); the operating point's reader
(ledare/sim/op_point.rs, a name's first vector); and sign-off's measurements
(ledare/signoff/measure/extract.rs): the planners' a plot read whole
(`raw_plot_of`), and the readings action's an activity's plot mapped, the period
that it names of its rows read of the map, none copied (`session_plots`,
`stored_rows`; signoff.md, "A check's readings name an activity's period in its
result's own plot, ..."), which a check's report reads of the same plot. What a
plot's file says wrong is the data's, in words that name the plot and its
request and no path, so that a report or a reading that records them is the same
wherever it is made; what the filesystem fails to give, a file that won't open
or map, is the machine's (`Unread::Io`), which fails the action. A plot that the
reader refuses keeps the class or kind that a raw plot that didn't parse had for
each reader's callers, so that what a reading records, what fails an action and
what a report raises again stay as they were, and only the words are the Arrow
reader's: sign-off's readings record a `RawFileError`, the runner's decoder
gives `Unread::Data`, and the Python's `_decode` raises a `ValueError`. A plot's
file of no bytes holds no plot (`Opened::Empty`), as a raw file of no bytes held
none, and each reader says so in its own words as it did: sign-off's an invalid
analysis, a `ValueError`; the runner's decoder that the result isn't one plot of
its analysis; the operating point's reader "0 plots"; the curves none. Each
reader opens a plot where it reaches its analysis, as the readers of raw plots
decoded the analyses in order, so that the first fault found is the one found
before: the runner's decoder checks the result's request, its analyses and that
each output is there, then opens and decodes each plot in turn; the curves keep
the other analyses' curves of a session whose plot doesn't read; the operating
point's view reads the listing's mark of a failed capture before it opens the
plot. A name that a plan, a request or a caller gives is joined onto a session's
or a pool's directory only where it is one entry's name (`results::component`;
the merge tool's markers likewise), so that no name leads out of it. A plot is
read through a map of its file, which is sound only while nothing modifies or
truncates the file, so that promise is made once, where a session's or a pool's
directories are given: `SessionFiles::open`, `SessionFiles::read` and
`Results::new` are `unsafe`, and so is each function of a library that takes
such directories and ends in a map, up to each program's `main`, which says why
it holds: the action's inputs, which no build changes while it runs (or a test's
own directories). `SessionFiles::copying` is safe: it reads the protobuf whole
into memory, as `read` does, through a loader of both that maps nothing and so
needs no promise, and each plot of a private copy of its file, made as the plot
is reached, as `waveforms_dump` makes one: a file of mode 0600 in a directory of
mode 0700, the file unlinked and the directory removed before the plot is copied
into it, and refused, with words that say so, where either removal fails, so
that no other process can name what it maps. That rests on an assumption, which
it states: the copy's mode excludes other users' processes, and a process of the
same user that opened the copy while it was empty, before the unlink, could
still write through what it opened, which no file's permissions prevent; the
framework trusts the processes of its own user. It reads in `read`'s order and
holds each plot to the same checks of an Arrow file, so that a plot that `read`
refuses for what it holds it refuses in the same words; what the filesystem
fails to give it may fail of in other words, as it copies a file where `read`
maps it; and, besides, it fails as the machine's where it can't make a plot's
private copy, as where the system's temporary directory can't be written, of a
plot that `read` would read. A Python function can't be `unsafe`, so the
bindings that take a session's or a pool's directories (`_decode`, `_runner`)
are private to the framework: `_decode` reads of copies but where decode.py says
that the directory is one that the framework made and keeps (its `_Owned`), and
the function that the framework offers its callers, decode.py's
`simulation_result`, says so of an `_Owned` directory alone. Their oracle is the
tests' own reader, ledare/sim/raw_testing.py, which unpacks each value from its
offset and assigns a complex value's parts as the file holds them:
`raw_plot_test` holds `raw_plot` to it bit for bit on ngspice's own plots;
solver/kernel_test.py holds each Arrow file that the kernel writes to the raw
plot that its stand-in for ngspice wrote, bit for bit, signed zeros, infinities
and NaNs with payloads among them, of real and complex plots, and of a plot that
repeats a name in capitals; and
`//ledare/spec/measurements/framework:decode_test` holds the decoded
`AnalysisResult` and lazy `Result` to it bit for bit across Op, Dc, Ac, Tran and
Noise, of ngspice's own plots replayed through the kernel
(ledare/sim/session_testing.py, `simulated`), so that the decoder reads the very
plots that the oracle reads. `Result` converts a complex series as rawfile.py's
reader did until step 8 of proposals/done/measurement_api.md,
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
code of Ledare names an Arrow type of.** A plot is one file: a float64 column
for each vector, or two of a complex plot, its real part and then its imaginary
part, in the plot's order; never null, without compression or dictionaries; its
messages and buffers aligned to 64 bytes. The schema's metadata holds
`ledare.waveforms.plot`, the plot's name, and `ledare.waveforms.version`, `1`; a
field's, `ledare.waveforms.name` and `ledare.waveforms.kind`, as ngspice wrote
them, and, of a complex plot, `ledare.waveforms.part`, `real` or `imaginary`; a
field's own name is the vector's, or `real(<name>)` and `imag(<name>)`, so that
a name that a plot repeats repeats a field's. A record batch is a range of
consecutive points, every one but the last of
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
and a projected one share: where `open` returns a file, any vector of it, in any
projection, reads without an error of the file's, but for a check that a later
release made of a projection alone, which its upgrade's tests would show.
Decoding reads no value, only each batch's metadata: 0.05 s and about 1 MiB
allocated for a plot of 810 vectors and 276,600 points in 215 batches. It
decodes the columns asked for alone, giving each as its batches' slices of the
map. Its `open` and `open_file` are unsafe, as `memmap2`'s mapping is: their
caller promises that the file is neither modified nor truncated from the call
until it has returned and everything read of it is gone, whether it returns the
file or an error, which a Bazel output meets while the build that reads it runs,
and which no API can enforce on another process; a file that another process may
rewrite is read from a private copy, as `waveforms_dump` reads one: a file
created with mode 0600 in a directory that it creates with mode 0700, both
unlinked once the file is open, so that no process of another user can reach it
and, once unlinked, none can name it; a process of the same user is outside what
a file's permissions can exclude. The reader is a crate apart from the writer,
as `raw_plot` is from the kernel: the kernel is to link the writer, and then an
edit of the reader reruns no simulation, and the kernel links no map and no
decoder. The writer links `arrow-ipc`, `arrow-array`, `arrow-buffer`,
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
a batch of points at a time ("A solver action runs the kernel alone, ..."), and
every reader of a result reads them through the reader ("ngspice's raw plots are
read by the solver's kernel, ..."). *Rejected:* a file of Ledare's own, an index
and raw columns (about a hundred lines, nothing in the kernel's closure, but no
other tool reads it, where an agent or a person may want to); Parquet (its pages
are encoded and compressed, so a reader decodes them into memory: a format for
storage, not for mapping); compression (a compressed buffer is decoded into
memory, and simulated doubles compress little: the prototype's plot by 5%); one
table for every result, a row for each vector and a list of its values (a batch
couldn't be a range of points, so the writer couldn't write a plot a part at a
time); the library's default options (a default that changed would move the
bytes unseen); the writer and the reader in one crate (the kernel would link the
map and the decoder, and an edit of the reader would rerun every simulation).

## Running bench measurements in Bazel

**Bench measurements declare solver work before checks run.** A test names each
measurement that it reads in its `measures`, its bench's instances, and reads
its result by that name; a sign-off check's own measurement is its planner's, of
every sign-off check a Rust `Measurement` of the stages that every sign-off pool
shares (ledare/signoff/measure/prepared.rs), the symmetry test's calibration
among them; of a bench of data, each measurement type's program plans its
instances' simulations as data and extracts their results, the framework's Rust
deck compiler (`//ledare/toolbox/ngspice/compile:compile_rust`,
`LedareMeasurementCompile`) compiles those plans into solver requests, and the
runner gathers them into the pool's rounds (specs.md, "The runner's pool is the
Python pool's rounds, ..."). Population declarations own Monte Carlo and
gradient cases. Undeclared calls fail instead of executing a solver. Adaptive
measurements use explicit protobuf state and bounded Step/Done transitions, each
invoked once after its preceding results. The public immediate simulator and
condition sampling APIs are removed. Sweeps execute the same declared protocol.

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
exactly, "Requests that differ only in their testbenches' own sources' DC values
...").

**The deck compiler is the crate `sim_compile`, the ngspice simulator's, in the
toolbox (`ledare/toolbox/ngspice/compile`), and depends on nothing of
ledare/spec; the messages that it compiles, a plan's, a fixture's and a
condition's (compile.proto, package `ledare.sim`), and the probe walk (`probed`)
stay the framework's, in `ledare/sim/compile`; the measurement protocol's
envelope is ledare/spec/measurements'.** What to simulate, a fixture, a
condition and a plan, goes in, and a request with its session's plan comes out,
so that the spec checks' deck compiler (`compile_rust`, the extension
`_compile`, on the protocol's adapter to the crate, `compile_protocol` and
`prepared_session`, which are of the crate's package) and sign-off's Rust
planners link one compiler. The messages moved with the crate at step 4
(proposals/done/measurement_api.md, Decided 6), which changed no byte on the
wire, as protobuf's encoding holds field numbers, not packages, so no request
and no pool's identity. The crate is apart from the solver's kernel
(ledare/toolbox/ngspice/solver, session.proto), so that an edit of it reruns the
deck compilations and the planners, and no solver action unless a request
changes ("A solver action runs the kernel alone, ..."). Step 4.3a of
proposals/pdk_packages.md moved the crate from ledare/sim, with the compile
tool, its extensions (`_compile`, `_subcircuits` and the tests' `_netlister`)
and its tests, into the toolbox, as the ngspice simulator's compile program
(`PdkInfo.simulator.compile`; pdks_and_tools.md, "A PDK names its simulator:
..."). It kept compile.proto, cell_devices.proto and model_bins.proto, formats
that the framework reads, and the probe walk, which the runner, the views and
the symmetry calibration link and step 6 keeps Ledare's, in the framework. The
move reran every deck compilation, planner, merge, block under test, readings
action and reference netlist once, each to the bytes that it wrote, and no
simulation. The framework's symmetry calibration links the crate through
`//ledare/signoff/measure:prepared_rust`, the dependency test's one exception
until step 6 (pdks_and_tools.md, "Ledare's non-test code names no PDK or PDK
package, ..."); the toolbox's layout pools' planners and LVS's reference netlist
link it too, one toolbox package depending on another. *Rejected:* the messages
kept in protocol.proto (the compiler, and through it sign-off's planners, would
depend on the measurement protocol); the messages moved before the crate's place
was decided (two renames had it lived elsewhere); compile.proto and the probe
walk moved with the crate (the runner, the views and the conditions, framework
code, would each depend on the toolbox).

**The work that writes a session's deck from a plan is the deck compilation: its
program the deck compiler, its verb "compile", and what is new of it named so,
never "lowering".** The lowering is the layout's (docs/lowering.md; routing.md,
"The lowering"), the older and the documented meaning, so the simulation's step
takes another word, in the deck compiler's crate, programs, messages, rules and
actions' mnemonics (`sim_compile`, `compile_rust`, compile.proto,
`LedareMeasurementCompile`), and an entry that says "lowered" in the
simulation's sense says "compiled" when it is next edited (the lead's words:
"Would it be possible to not call it 'lowering'? That is overloaded with the
layout concept"; proposals/done/measurement_api.md, Decided 9). *Rejected:*
keeping the word (two meanings in one repository); renaming the Python's names
at once (churn in code that step 8 deleted).

**A solver action runs the kernel alone, a Rust program, which `kernel.execute`
runs too.** Every solver action runs the PDK simulator's solve program
(`PdkInfo.simulator.solve`, by default `//ledare/toolbox/ngspice:kernel`, an
alias of the toolbox's `//ledare/toolbox/ngspice/solver:kernel`;
pdks_and_tools.md, "A PDK names its simulator: ..."). Every solver action's key
holds the kernel's closure, and since sessions are keyed by their requests no
pool's or stage's path ("A solver session is keyed by its request, ..."), so a
change to any of it reruns every simulation of every block (about 28 CPU-hours
at commit 22a235d3c): the kernel's binary (ledare/toolbox/ngspice/solver,
`kernel`), by its path too, which links the code that prost generates from
session.proto, prost, sha2, the writer of plots' Arrow files (`waveforms_write`,
ledare/sim/waveforms) and the 25 crates of `@arrow_crates` that it links, and
rules_rust's runfiles library, so that an edit of its Rust, of the writer or of
session.proto (even of a comment, which prost writes into its code), or an
upgrade of rustc, rules_rust, rules_rust_prost's prost, sha2 or arrow-rs,
changes its bytes; and ngspice, its launcher and its init file.
`//ledare/toolbox/ngspice:kernel_closure_test` pins the kernel's files and its
runfiles', by their paths, those of ngspice's repository each by name, so that
another of its files, as the card reader (`@ngspice//:cards`), fails it where it
enters the kernel's runfiles (what the binary links is in its bytes, not its
runfiles, so no test can list it). The kernel moved there from ledare/sim/solver
at proposals/pdk_packages.md's step 4.2, which reran every solver action once,
as its path and its runfiles' are in every key; a session's results are the
solver target's outputs (//ledare/sim/sessions:solve), which didn't move, so
they kept their paths, and their bytes: each of the 10,850 distinct sessions of
`//...` that the kernel solves ran again (37 minutes at 8 CPUs, on the x86
machine whose builds filled the cache, at commit bc0555843), and the 222,406
files under the solver target's outputs, 111,203 of them results, were byte for
byte those of the parent's build, while no reader of a result ran again. No
Python is in it, so that an upgrade of Python, rules_python, the protobuf wheel
or Python's runfiles library reruns no simulation, and a solver action neither
links an interpreter's runfiles nor starts one. A session's result is a
directory of its own (proposals/done/arrow_waveforms.md, "Results"): its
protobuf, `session.binpb`, the request's digest and its text outputs, whose
encoding is prost's, protobuf's deterministic one for these messages, as the
merge tool's is ("Merging is a Rust program, ..."); and each plot's Arrow file,
its output's name with `.raw` replaced by `.arrow`, which the kernel writes a
batch of points at a time from ngspice's raw plot, holding the batch that it
reads and the batch that it writes, about two batches of 8 MiB of values and
never a whole plot. It writes a session's files, each under its final name, in a
directory of its own beside the session's, `.<pid>-<n>.writing`, which names no
output and whose mode is its own, and which, once made and before anything is
written into it, it checks by identity (device and inode) not to be the
session's directory, which it is where a filesystem folds case and the session's
directory is named `.<pid>-0.WRITING`: one that is it removes, as the empty
directory that it made, failing as the machine's (exit 4) where it can't, and
takes the next number. A name that is taken it passes over too, taking the next
number, and leaves what holds it as it is: where path mapping is off, a stopped
run's directory, which the removal of stale results spares, stays, and the
system may give its process's number to a later kernel, which would otherwise
fail a valid build; the kernel never removes nor writes into a directory that it
didn't make. After four tries it fails as the machine's (exit 4), in words that
say whether every name was taken, every one the session's directory, or some of
each. Once every file is written it renames that directory to the session's, by
the one rename that is atomic: onto a session's directory that is absent or an
empty directory, as Bazel makes the parent of an action's outputs. A session's
directory that is anything else, a directory with entries or a file, it refuses
as its caller's mistake before ngspice runs (exit 2, a `ValueError` of
`kernel.execute`), and touches nothing; it never replaces one, and each
in-process caller gives it a fresh directory of each execution (decode.py's
`_owned`, of each simulation of sessions.py's `simulated`, which data_run.py and
measured.py call, and of testing.py's; and a test's own). So a session's
directory, where the kernel writes it, is absent, empty, or one run's whole
outputs. A run stopped before its rename leaves the directory that it wrote
beside the session's: a solver action's paths are mapped, which Bazel runs only
in a sandbox or remotely, so that it is the sandbox's, which Bazel discards, and
an action that fails leaves none of its outputs, their parent as Bazel made it,
empty (seen of a scratch rule that runs the kernel so, of a plot that passes and
one that fails); where a kernel runs without one (path mapping off and a local
strategy, as the project template allows), it is an entry that no template
declares, so that no build reports it, which the removal of stale results never
removes, as a running kernel may be writing it: one that a killed kernel left
stays until the output tree is cleaned, and no reader takes it for a session
("Stale results are removed ..."). Under Bazel the single rename makes the
session's directory whole in the sandbox; Bazel then moves the declared files
out of it one by one, of a kernel stopped just after its rename too, so that a
failure of that export can leave part of a session in the output tree, which the
next attempt, in a fresh or cleaned sandbox, overwrites. What a reader may
assume is that a session that an action completed is whole. It reads a plot's
header a byte at a time and retains only what it uses of it (`Header`): the
plot's name, whether its flags say complex, its two counts as numbers, each of
the last line that gives it, and each variable's name and kind, of as many as
the header declares and the file's length can hold; of a variable's line it
reads past the words after its kind, and of any other line, the title, the date,
the command, a blank one or anything else, it retains nothing, however long the
line. So what it holds of a header is the declared variables' names and kinds
and the plot's name, which the plot's file holds anyway; a count declared and
then lowered can make it hold the larger number's before it refuses, and no
length of a line or of a header that ngspice writes is refused. A count's value
it reads as Python's `int` reads it, saturating past i128, as before. It refuses
a plot written as text at its `Values:` line and any other file without
`Binary:` at its end, in the Python kernel's words, having retained nothing of
them. Of headers that ngspice never writes, three are refused otherwise than the
kernel on main took them, each in words that the kernel has and as a session
that fails (exit 1), and each held by a test: a variable's line of an index
alone, "raw plot has an invalid variable line", which the kernel on main passed
on for its reader to refuse; variables listed before their count is declared, or
a count raised after them, "raw plot has an invalid variable count", as it keeps
no variable past the count declared so far; and a line `Values:` before a
`Binary:` line, "ngspice did not write a binary raw plot", as it ends its
reading there. Its caller gives it each file to write as the solver's template
declares them, and it derives each path that it expects and requires the
arguments to be exactly those, byte for byte: the protobuf's (`--output`), the
session's directory's path, one separator and `session.binpb`, which the readers
look for, the directory's path spelled once (not empty, of names, none `.` or
`..`, one separator between them); and each plot's (`--plot`), the directory's
path, one separator and its output's name with `.raw` replaced by `.arrow`, each
once, and no other. Any other spelling, a trailing or doubled separator, a `.`
component, another directory or name, is a wrong command line (exit 2), refused
before ngspice runs, writing nothing, as are two of the session's names equal
ignoring ASCII case, for an early message. What holds whatever names a
filesystem takes for one is that it creates each file of the session exclusively
in the directory that it writes, which is new and its own: a name found taken is
one that the filesystem equates with another of the session's, and the session
fails as the machine's (exit 4, an `OSError` of `kernel.execute`, which no cache
keeps as the session's failure, as it is the filesystem's where the kernel runs
and not the request's), naming both, publishing nothing. A flag given more than
once is a wrong command line too (exit 2), where the kernel took the last,
except `--plot`, whose repeats are checked as above, and `--env`, of which each
name is given once. The kernel's command line is an internal interface of two
callers, the solver's action (`_solve`) and kernel.py, and what the kernel
promises of any command line is what it checks itself before it exits 0, not
what follows from reasoning about every filesystem: a session's directory
appears whole by one rename, whatever its destination, as the directory that it
writes is checked, by identity, not to be the session's directory; and after the
rename each file that it was asked for, the protobuf and every plot, opens at
exactly the path that it was given. That check is the kernel's last act before
it succeeds: all of its cleanup comes before it, the removal of the directory
where ngspice ran among it, and nothing that touches the filesystem after, so
that it checks what the caller will find (a session's directory given within the
one where ngspice ran goes with it, and so fails the check). One that doesn't,
as a path too long to open whose directory was short enough to rename, fails the
session as the machine's (exit 4), in words that name the path and the error,
and the kernel removes nothing of what it published: where the session's
directory still exists it is whole, and it may already be gone, where it was
given within a directory that the kernel's cleanup removes. Removing it could
fail as the open did, and the caller, told of the failure, reads none of it. It
fails where the Python kernel failed, with its messages, reading a plot's header
with Python's semantics (`int`, `repr`, `splitlines`), and a variable's line of
no name besides, which no plot of ngspice's has; its plots hold ngspice's values
bit for bit: solver/kernel_test.py holds both, for sessions that take every
branch, where it pinned the bytes that the Python wrote until the kernel came to
write Arrow files. The merge request that made the change measured what a solver
action's sandbox links (11 runfiles, where the Python's were 1,928) and the
kernel's time a request (3 ms with a stand-in for ngspice, where the Python took
160 ms), and found that both kernels wrote the bytes that the pools' cached
results held, for 594 requests of eight pools on both PDKs and the 50 of the
inverter's two, and failed alike on six broken ones. `kernel.execute`, for
in-process callers (a call answered alone, data_run.py, the PDKs' conformance
and the tests), runs the same binary, found in its runfiles, and gives it its
ngspice and environment and its deadline (`--ngspice`, `--env`, `--timeout-s`),
which a solver action's command line has none of, and the files of a directory
that its caller gives, which nothing else writes and which the caller keeps as
it is until it has decoded the session, as the reader's map requires; past the
deadline the kernel kills ngspice, which it doesn't exec, as it validates and
converts its plots after it, and returns at the deadline, as Python's
`subprocess.run` did, waiting for no process that ngspice started (a deck's
`shell` command) and that holds its pipes; and it exits with a status of its
own, which `execute` raises as `SimulationTimeout`, which session_cache doesn't
keep. Where the kernel's own I/O fails rather than the session (a full disk, too
many open files, no temporary directory), it exits with another status of its
own, which `execute` raises as `OSError`, as the Python kernel raised it, which
session_cache doesn't keep either, so that it isn't raised to the run's other
askers of the session as a failure of ngspice's is. Beside the plots, it keeps a
text output, which a command's output sent there writes (`Output.text`), in the
session's protobuf as it is, where it is UTF-8, as what ngspice reads back of
its instances; it writes the session's directory in the deck as `.`, where
ngspice runs, as ngspice lower-cases the path to which a command's output is
sent, so that under a temporary directory whose path had a capital letter the
file was lost without a word; and it fails a session whose ngspice printed a
line that begins as ngspice 47's messages of an error do: "error", in any case,
then a colon and a space or the line's end, a comma and a space, a spaced dash,
a space and a parenthesis, a bracketed or parenthesized name and a colon, or one
or two spaces and a word (lib.rs, `error_message`), or that ends with "no such
command available in ngspice", though ngspice exited 0 and wrote its outputs, as
it does after most errors in a `.control` script and for a deck that a
`.title *ng_script` line makes a script, which runs its `.control` lines on
another circuit; a warning fails nothing, as every session of GF180MCU's models
prints one, nor a line of its tables of nodes, as the initial transient
solution's, which begins with a node's name, "error" or "error_amp" as any
other. Before the change none printed one: of the pools' 11,226 requests, every
distinct circuit of gf180mcuD's, 2,229, and 640 of sky130A's 2,151 loaded, and
the smallest request of each stage's directory, 444, simulated whole. Its build
is reproducible, so that every machine's solver actions have one key: its bytes
name no path of the build's. What the rest of Ledare needs to know about a
session and the solver doesn't, such as its models, travels in its plan
(`PreparedSession`, preparation.proto), which merging and readers read and no
solver action does, so it changes no solver action's key; session.proto holds
what the kernel reads and writes, and says how. *Rejected:* the Python kernel
(Python's closure, 1,928 files, in every key, so that an upgrade of Python or of
the protobuf wheel reran every simulation, and its start in every action); a
launcher around the kernel (a second program in every key: f484c67b changed the
one that planning had to report other actions' phases, and so reran every
simulation); a protobuf codec of the kernel's own, decoding and encoding
session.proto's messages by hand so that neither prost nor the generated code is
in the closure (a second reader of one schema to keep in step; prost's code is
generated from session.proto, as the Python's was, so it is the schema's own
codec, and rules_rust_prost pins prost, so that its upgrade is as rare as the
protobuf wheel's was, and would rerun the merging too); the Python kernel kept
for in-process callers (two implementations of one byte format, whose drift
would make what a block's bench test or script simulates in process differ from
the pool's); the kernel exec'ing ngspice, so that a deadline kills the process
that the caller started (the kernel works after ngspice ends); a `genquery` of
the kernel's `deps()` as the pin (it doesn't follow toolchains, and it holds
rules that never reach the key); any line that begins with "error" as ngspice's
error (a valid transient of a node "error" failed, by the initial solution's
line of it); the kernel kept in ledare/sim/solver behind the toolbox's alias
until step 6, which reruns every simulation anyway (a difference that step 6's
gate found could then be the move's as well as step 6's own;
proposals/pdk_packages.md, step 4 and its Acceptance).

**A solver session is keyed by its request: every pool's stage's sessions are
solved by one target, //ledare/sim/sessions:solve, in a configuration that a
label flag, `which`, sets to the stage's round, under paths that name no pool
and no stage, whose solver actions support path mapping, which this repository's
.bazelrc turns on for them alone.** A pool is a target of each planning round,
`<pool>_plan_<n>`, the last the pool's own, and of each stage's results,
`<pool>_results_<n>`, which enters the solver target with `which` set to the
round (`to_round`, ledare/sim/sessions/sessions.bzl); each round is entered with
`which` reset (`sessions_reset`), so that it, and what it reads, is analysed and
built once in the build's configuration, whichever asks for it. The solver
target links the round's requests under its own `requests` and
`mismatch_requests` and solves them into `results` and `mismatch_results`, one
`LedareSimulate` a session, each session's result a directory of its digest, its
protobuf, `<digest>/session.binpb`, and each plot's Arrow file,
`<digest>/<name>.arrow`, which the template declares one by one, as Bazel
9.3.3's template has no `declare_subdirectory`, from the markers of the plots
that the merge writes (`plots_<n>`, `<digest>/<name>.raw`, linked as the solver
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
option B). The PDK's solve program (`PdkInfo.simulator.solve`) and its two model
sets (`PdkInfo.simulator.models` and `mismatch_models`, keeping the ordinary and
mismatch roles separate) reach the solver target from the round, which its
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
710 MB retained, 69 MB more than before. The two lines are a project's choice
(project_template/.bazelrc carries them commented out, as they act on the
project's own actions that opt into path mapping too): without them a session is
keyed by its round's configuration, correct, and simulated again in each pool
and stage that asks for it. Path mapping needs a sandboxed or remote spawn
(`--spawn_strategy=local` fails a `LedareSimulate`), and the flag is
experimental: //ledare/sim/sessions/sharing_test, in `bazel test //...`, holds
that two pools' sessions of one request, at stage 0 and at stage 1, have one key
where the build maps paths, by a stand-in for the kernel that writes its command
line, environment and inputs, that two requests that differ by a byte don't, and
that without path mapping each round's has its own; so an upgrade of Bazel that
changes path mapping fails it. *Rejected:* remote cache key scrubbing (an
output's path stays in the key, and scrubbed actions never execute remotely);
one store of every pool's stage `n` (every pool's stage waits for every other's
stage before it, and a block's build analyses every block's); a store of
sessions outside Bazel (Ledare's own cache beside Bazel's); iterated builds (a
sweep's alone, as a block's build is one graph); the stage's number in the
solver target's directories (a request at two stages was two keys); forwarding
rules on the kernel and each PDK's copies of the models in the solver's package
(the round, entered in the build's configuration, has them already, as its
pool's attributes, and a target per PDK in the solver's package would name each
PDK there); `--incompatible_exclude_starlark_flags_from_exec_config` (a line
that every adopting project's .bazelrc would need); the solver target's results
linked back under the pool's paths, `<pool>/results_<n>`, so that its readers'
keys would have stayed (a `map_directory` that expands to no action, as a
stage's empty `mismatch_results`, leaves no directory on disk, so the link
dangles and its action fails, and Bazel 9.3.3's template context can't link a
file); a copy of the round's requests into the solver target (a link gives the
same paths and contents, which are what the key holds, without an action);
`--experimental_output_paths=strip` alone (it changes the bytes of every Rust
binary once, for no sharing that sessions need); a rule that refuses a build
without path mapping (no rule can read the option, and sessions without it are
correct).

**A pool's stages are declared by the number that its block or its variant
states: a block's `simulation_stages`, and a variant's, which states its block's
where it isn't Ledare's default, 1, as it states `has_layout`, and whose `name`
fails to analyse where the number differs from its block's provider.** As each
stage's sessions are solved by the solver target in the configuration of the
stage's round ("A solver session is keyed by its request, ..."), each round and
each stage's results is a target, which the macro declares when BUILD files
load, where a variant's BUILD file can't read its block's schedule; so the
variant states the count, `simulation_stages = 4` of a variant of the
StrongARM's, and its `_block` checks it against its base's LedareBlockInfo,
failing with the block's count and what to state (`_stated_stages`): "... states
no schedule, so its pools have Ledare's default, 1 stage, but its block, ...,
has 5 stages: state `simulation_stages = 5`, as a variant states `has_layout`".
Every round of a variant's pools reads the variant's `name`, so none is built
past the check, and each holds the count that it was declared by to the schedule
that it plans in (`_round_of`). A variant of a variant states its block's, its
block's block's; a sweep states the swept block's for each variant that it
makes, and its children's, and the error names the sweep and its argument. So a
variant can no longer schedule its pools otherwise than its block, which none of
this repository's did, and adding a stage to a block breaks each variant of it
in every package until it says so, as adding a layout does. The sign-off pools'
counts are their checks' own, constants (`SYMMETRY_STAGES`, the electromigration
check's two, the hot carrier check's one). Because a block's BUILD file cannot
read `PdkInfo.pools` at loading time (and what a PDK lists decides no target,
blocks.md), the toolbox's layout pools (`electromigration_simulations` and
`hot_carriers_simulations`, together with `_pool_readings` and the `"pool"`
`_planned_answers`) are declared for every PDK and inspect `PdkInfo.pools` at
analysis time: where a PDK lists no pool of a given kind, those rounds,
`//ledare/sim/sessions:solve`, `_stage_results`, `_pool_readings`, and (when the
PDK lists no layout pool) `"pool"` `_planned_answers` declare no actions and
return empty providers, the pool's own last round with
`SimulationsInfo(listed = False)` (so `//ledare/spec/gate:pool_gate` skips the
pool via `//ledare/spec/gate:unlisted.bzl%unlisted_pool` while still refusing
any active pool with a missing stage plan), leaving the listed path
(`sessions_reset`, `_solve`, `requests_<n>`, and every listed action's key)
untouched. Where the `electromigration` pool is listed, `_pool_readings`
declares outputs for the PDK's listed tools that read it and, transitionally,
any unimplemented pool-check entries whose required pools are listed (keeping
today's readings action keys and baselines on the bundled PDKs; step 2.13
narrows `_pool_readings` to listed tools alone when it reruns every readings
action anyway), reading `hot_carriers_simulations` only when a covered check
reads the `channel` pool. //ledare/tests/scheduling_test's five-stage block, a
variant of it and a variant of that variant each plan six rounds and solve five
stages, and variants that state four and none fail to analyse, saying so (the
lead's decision 5 of proposals/done/bazel_sweeps.md). *Rejected:* the stages
walked at analysis through the block's provider (it needs Bazel's dormant
dependencies, `--experimental_dormant_deps`, a flag that every adopting project
would set, and an experimental API may change in any release); a variant's
stages padded to the most that any block declares (a block may declare more);
the count read at analysis by one rule that declares every stage's actions, as
before (the solver target in a round's configuration is a target, which must
exist when BUILD files load); omitting layout pool targets at loading time by
requiring blocks to declare which layout pools each PDK lists (leaks PDK
check-list internals into every block's BUILD file).

**Requests that differ only in their testbenches' own sources' DC values
simulate in one solver session, Monte Carlo samples' seed by seed, and every
deck that may share one sets those values by `alter`, alone or not.** A sky130A
session is almost all loading the models, about 1 s of CPU and 0.33 s more of
Bazel's an action, where an operating point takes milliseconds; a corner's
supplies, a test's DC inputs at them and a DAC's codes are testbenches alike but
for those values. So a deck of operating points and AC analyses alone, with
Monte Carlo seeds or without (the deck compiler's `shares`, which takes no other
analysis), writes its testbench's own independent sources at 0, its top module
named by that structure (`_structure`), and sets each source's value by `alter`
after what each seed saves: the decks of one structure share every line up to
there, whose length its plan records (`PreparedSession.shared`), and a Monte
Carlo sample's shares its lines again between each two seeds' own, the seed's
read-back and the next seed's start, which its plan records too
(`PreparedSession.seams`), written so by the simulator rather than found in the
text. Merging simulates a stage's requests that share their lines in one
session, with either models apart: those lines, and between them each request's
own, which writes its outputs under names of its own (`combined_request` in
ledare/toolbox/ngspice/merge/lib.rs, whose `key` and `sessions` say which
requests share one). So every request's analyses of a Monte Carlo seed run on
one reading of the circuit, and on a PDK whose subcircuits take Ledare's
estimate of each finger's stress, the seed's read-back of it, which reads the
circuit again with every dealt value negated, runs once after them, whose
outputs are every member's (`CombinedSession.shared_outputs`). The plans name
the session with its requests, each stage's with the earlier stages'
(`Preparation.combined`), by which planning and readers read a request's result
from its session's ("Merging is a Rust program, ..."). A request's results are
those of its request simulated alone, to the bit, as ngspice carries nothing
from one request's analyses to the next's that moves them (combined_test.py, on
both PDKs, with Monte Carlo seeds and without). So a measurement of each figure
under Monte Carlo costs no session more, two measurements' analyses of a chunk
taking 28 to 51 % less time together than apart (the OTAs' chunks of 8 seeds, an
operating point and an AC analysis a seed, which the merge request that made the
change timed), and the points of a transfer that differ in their sources'
values, as a DAC's codes, are each its own testbench, which share a session at
each condition and each chunk of seeds: the current DAC's codes give, to the bit
on sky130A, the currents of one testbench whose controls `Op(sources=...)` set
between them. Moving Monte Carlo samples' sources to `alter` left every report
on sky130A as it was, to the bit, and moved gf180mcuD's Monte Carlo figures by
up to 8e-6 of a value, most below 1e-8, by the reading of `alter`'s number below
(the merge request that made the change measured them). Transients and DC sweeps
simulate alone: their pulses scale with the supply, and a long sweep (the
low-offset OTA's extracted DC sweeps, 51 s each on sky130A) would hold up the
others. The trade: a session is cached for its group, so that a change to one
request simulates its group's others again, and a group's membership is the
stage's, not the request's (proposals/done/electromigration.md, step 9, gives
the gain). A group has no bound: each operating point adds 12 to 44 ms to its
session (the current DAC's after layout on sky130A, 0.1 to 0.35 s a transfer of
eight), so a group of thousands, as a DAC of 256 codes at a corner's supplies
and outputs would make, would be a session of minutes that holds up its pool and
simulates whole again on any change; no pool has one, the largest the current
DAC's 120, its codes at 15 conditions, and a cap, chunking a group's requests in
their order or bucketing them by their digests, is how to lift it. Later changes
keep the rule that makes a request's results its own: an operating point's or AC
analysis's deck's own lines set every piece of the solver's state that they
touch, its sources and each analysis's options, and only its testbench's own
independent sources' DC values leave its netlist; a value or an option that they
leave set, or a netlist that differs in anything else, would make a request's
figures depend on what shares its session. *Rejected:* a corner's supplies alone
(the conditions would have to reach merging, and the current DAC's codes at a
corner, most of the gain, would simulate apart); operating points alone (the
folded cascode's operating points and AC analyses, 135 sessions in 15, would
simulate apart); Monte Carlo samples apart (a measurement of each figure would
load the models and read the circuit again for each, and a transfer's points
would have to share one testbench, whose controls `Op(sources=...)` set between
them, to share a session); Monte Carlo requests of one netlist alone, their
analyses one after another (no deck would move, where sharing by sources' values
simulated 738 sessions again once and moved gf180mcuD's figures by noise, but a
transfer's points would still have to set their sources by `Op(sources=...)` on
one testbench to share a session); a seed's read-back in each request's own
lines (its negated circuit would move the next request's analyses of the seed,
unless each read the circuit again); a cap on a group's size now (no pool needs
one, and it would be a number to tune); `alter` in a session of several alone
(ngspice reads an `alter`'s number otherwise than the netlist's, in the last bit
of some values, so a request's figures would depend on what shares its session,
by as much as its analyses' tolerance, which moving to `alter` moved the OTA's
DC gain on gf180mcuD by 0.01 dB, its AC analysis's operating point at reltol
1e-3: a sweep with `--tests` and the pool could disagree, and flip a pass at a
limit); grouping by the netlist's text, recognising its sources' lines (a second
reader of the netlister's output, where the simulator knows the structure); the
values as parameters, set by `alterparam` and `mc_source`, which reads the
circuit again (it moved the held devices' currents by up to 2e-5 of their
values); an action a stage that splits each session's result into its requests',
under their own digests (363 actions more for the blocks' pools, about 1 s each,
which the plans' sessions spare); a session a request (the cost above).

**A stage of a pool plans in one action: a planning action's time is almost all
its start.** `simulation_stages` states a pool's number of stages alone; each
planning round is one `LedarePlan` action, which plans every entry of the
catalog (the sign-off planners' in ledare/signoff/measure/prepared.rs, every
stored entry of a pool of a check of a layout, signoff.md's "A sign-off pool of
a check of a layout plans, simulates and reads one stored entry ...", and the
spec runner's), and the stage's `LedareMerge` action merges its plan ("Merging
is a Rust program, ..."). The StrongARM and the double tail planned in 16
batches a stage, and each batch took about as long as a round that only copied
finished work, as long as their variant's one action a round that planned all of
it: the batches bought no time, and cost 75 actions a pool (the merge request
that made the change measured them). A stage's merged plan doesn't depend on how
it is dealt, as the merge sorts the invocations by id and keys requests and
sessions by digest, so the change reran no simulation. *Rejected:* the batches
kept, as a knob set to 1 (a number that nothing needs, and that nothing measures
before someone tunes it); batches for a large catalog (no pool's planning takes
long; one whose preparation did would split that, not the start that every
action repeats).

**A planning round whose previous plan has every invocation complete is copied
by a Rust program, which writes the bytes that the planner would write, and runs
the planner in every other round.** A pool's `LedarePlan` action runs
`preparation_plan` (ledare/spec/merge, plan.rs and copy.rs), with the round's
planner, the check's own program, and its arguments: where
`--simulation-previous` names a plan whose every invocation is complete, the
round would plan nothing, and the tool writes the plan that the planner writes
then (`copy::copied`: the plan's identity, its seen digests sorted, each once,
its sessions of several and its invocations by their ids, which the planners
write them by, as merging does, so that the copy needn't know the catalog's
order) and an empty directory of requests; otherwise it replaces itself with the
planner (`exec`), with the same arguments and environment, so that the planner
is the process that Bazel started. The planner is a tool of the action, whose
runfiles the sandbox stages. Such a round started Python and imported the
block's code to copy, and such rounds are about a third of a full run's planning
actions; the copy takes milliseconds (the merge request that made the change
measured both). It skips the planner's checks that the previous plan is its
catalog's (prepared.rs's `validate`), which Bazel's graph makes redundant, as a
round's previous plan is the merge of the round before, which the same planner
planned with the same arguments in the same build, and that the catalog's
measurements fit the stages, which the first round checked. In the last round
(`--simulation-final`) its plan passes the planner's check, as every invocation
is complete and it writes no request. It is the framework's, a crate of its own
(`preparation_copy`, copy.rs), apart from the merge, the ngspice simulator's
since step 4.3a of proposals/pdk_packages.md (`preparation_merge`,
ledare/toolbox/ngspice/merge): both decode and encode these messages with the
same prost bindings (`//ledare/spec/merge:preparation_rust_proto`), which are
held to the bytes that Python writes ("Merging is a Rust program, ..."), so that
one generated crate keeps them in step with preparation.proto, and the planning
tool, which every pool's round runs whatever its PDK's simulator, links nothing
of the simulator's; copy_test.py holds it to the bytes that the Python catalog's
`plan_stage` wrote after a pool's merged plans, recorded before step 8 of
proposals/done/measurement_api.md deleted it (testdata/copy.txtpb), in the last
round too, and to running the planner otherwise. A change to what a planner
copies of a complete plan changes `copied` with it. *Rejected:* a thin Python
entry that copies before it imports the block (the interpreter still starts, and
the sandbox still links its runfiles); the previous plan's bytes copied as they
are (they are the planner's only while merging sorts and dedups as the planner
does, where decoding them holds the copy to what the planner writes); fewer
rounds in Starlark (how many stages a measurement takes is known only as it
plans); the planner as a tool found in the copy's runfiles (each kind of pool
has its own planner, which its rule knows, not the tool); the copy kept in the
merge's crate once the merge moved to the toolbox (the framework's planning tool
would link the simulator's merge, and the dependency test would refuse it).

**Merging is a Rust program, the one implementation, which writes the bytes that
the Python merging that it replaced wrote, but where requests with the models
that deal mismatch share a session, which the Python never merged.** A stage's
`LedareMerge` action runs the PDK's simulator's merge program
(`PdkInfo.simulator.merge`), the ngspice simulator's `preparation_merge`
(ledare/toolbox/ngspice/merge, in the toolbox since step 4.3a of
proposals/pdk_packages.md), which reads its plan and requests and writes the
merged plan and the stage's sessions. It is bookkeeping over protobufs, which
the Python spent most of each action on, besides the sandbox's linking of its
runfiles, most of them the hermetic interpreter's standard library, at some 600
actions of a sign-off rebuild; compiled, it takes milliseconds on most stages
(the merge request that made the change measured both). The tests that exercise
merging (`combined_test.py`, ledare/spec/merge/copy_test.py and
ledare/toolbox/ngspice/merge/merge_test.py) run the same binary directly. What
it writes is in every solver action's key, so a change of a byte reruns every
simulation of every block: its encoding is prost's, which is protobuf's
deterministic one for these messages (no maps; prost writes a message's fields
in the order of their numbers, and packs repeated numbers, as proto3 does, which
copy_test.py holds to Python's, as recorded), a deck's shared length counts
characters, as Python's `str` did, and merge_test.py pins the digests of what it
writes for a stage that takes every branch that the Python had, which the Python
wrote (and the pools of the voltage divider, the current DAC, the folded cascode
and the OTA, before and after layout, merged again to the same bytes, when it
replaced the Python), but the session of its requests with the models that deal
mismatch, which the Python wrote alone; tests.rs pins a Monte Carlo session's
deck, and copy_test.py the encoding of its plan's seams and sessions. A change
that means to write other bytes updates those digests, and reruns the
simulations. *Rejected:* the Python, made faster (imports trimmed or a zipapp
still start the interpreter and link its standard library in every action's
sandbox); a persistent worker (a protocol and a process to keep for a tool that,
compiled, takes milliseconds); the Rust tool for the pool and Python for the
stages in process (two implementations of one byte format to keep in step, whose
drift would make the in-process sweep's sessions and results, as they were,
differ from the pool's); merging in the planner's last batch, when stages
planned in several (merging read every batch, which planned in parallel).

**A simulation pool's actions and a spec check's report actions have no deadline
of their own.** Planning, merging, solver and report actions run until they
finish, and a command's outer timeout (AGENTS.md, "Bazel") stops one that hangs,
which Bazel's progress lines list among the longest-running actions; what
finished stays cached. Bazel bounds no build action (it drops `timeout` from
Starlark's `execution_requirements`, and `--modify_execution_info` sets no
value), so the deadline was the kernel's and a launcher's; on a loaded machine a
session that took about 200 s on a quiet one exceeded its 300 s, and its spec's
test failed to build with the cause only in the build's output. In-process
simulation keeps its deadline: `kernel.execute` takes one from each caller, a
call answered alone (data_run.py, and measured.py's for the tests), and gives it
to the kernel (`--timeout-s`), which a solver action's command line, and so its
key, has none of ("A solver action runs the kernel alone, ..."). The report
actions of a layout's checks have none either (signoff.md, "A report action has
no deadline of its own, ..."). *Rejected:* deadlines measured per block (the
deadline is in every action's key, so changing it reruns the block's
simulations, and a heavier load still exceeds it); one generous fixed deadline
(in every action's key too, and the outer timeout already stops a hang);
reporting a timed-out simulation as a timeout (a build action that fails fails
its test to build, whatever ends it); writing a result that says so, for the
test to report (it would cache the failure).

**A spec check is a build action per shard, which writes its report, and its
test only reads the reports.** Each schematic or post-layout circuit has one
check, `<check>_report` (ledare/spec/report.bzl), whose methods at their
conditions are dealt to `shard_count` actions (default one), each on one CPU,
round-robin in name order; solver sessions run in actions of their own, so the
shards concern result processing alone. Each action writes a SpecReport
textproto, the runner's, whether or not the block meets its spec, with what
fails the same in every run: an expectation that fails, a test that can't be
evaluated at a condition or makes no expectation there, a generator that gives
another circuit when the block under test's program builds the block again, and
a layout whose fingers a gradient can't place (the cases that it records,
ledare/spec/dut/block.py). What keeps the check from running at all fails the
action, and so the test fails to build: arguments or files that it can't read or
that don't check, a plan that isn't the spec's, a layout that fails LVS
(signoff.md, "A generated layout that fails LVS fails the build"), a block that
can't be built, a spec without tests. So does an `OSError` or a `MemoryError` in
the block under test's program (`TRANSIENT`, block.py), or a result that the
filesystem fails to give the runner (`Unread::Io`): too many open files or a
full memory says something of the machine, which a rerun may not repeat, and
Bazel caches no failed action. The test, `<check>`, small, reads the shards'
reports (ledare/spec/reading.py) and fails on any failure, printing the worst of
each expectation, then each failed measurement with its condition, value and
limit, and each error; its `--test` selects the methods that it judges, from
reports that hold all of them, and judges the check's own errors
(`reports.CHECKS`) whichever it selects. A report has no timestamps, and the
errors that the block under test's program records name files by paths that
don't say where the action ran and no object by its address (`portable`,
block.py): it is the same wherever it is made, and what reads it is cached. So
the check runs once for its test, the block's qualification table and anything
else that reads its report (specs.md, "Qualification tables"). The cost is that
a check has a test's timeout and retries no more: one that hangs is stopped by
the command's outer timeout ("A simulation pool's actions and a spec check's
report actions have no deadline of their own"), and `bazel build` of a test runs
its check. Simulation stages belong to `simulation_stages`. *Rejected:* the
check in the test, which wrote its report to the test's undeclared outputs
(another target can't read a test's outputs, so a table could be checked only by
hand, from `bazel-testlogs`, which keeps the last report that passed after a
check fails to build); a check that raises failing its action, whatever it
raised (one broken measurement would fail the build of the block's reports and
table, and lose its other results), and one that records whatever it raised (a
failure of the machine's, such as too many open files, would be cached as the
block's in the action and disk caches, failing its test until an input changed,
as a timed-out simulation's result would, "... have no deadline of their own");
per-method targets without a measured processing need (repeat startup and
planning); removing sharding (prevents parallel reductions).

**A spec check's simulations and reports are rules that read the block's
LedareBlockInfo, and what only Python builds of its block is the check's own
program.** A spec check of a block on a process, before layout or after it, is
four targets, which `_spec_check` in ledare.bzl makes. `<check>_simulations`
(`spec_simulations` in ledare/spec/simulation.bzl, the last of its rounds, which
`spec_pool` declares) plans and simulates from the block's `name`: its
generator, spec, label, parameter and requirement files on the process, and
`simulations` schedule, which each round holds to the number of stages that the
macro declared them by, all from the provider; and for a block with a layout,
before layout too, from the cells that its layout action drew,
`name_<pdk>_layout`'s LedareLayoutInfo (`spec_cells`; specs.md, "Area, power and
delay"). `<check>_report` (`spec_report` in ledare/spec/report.bzl) checks the
spec from the same provider and the pool, which says how many stages it has and
gives its block under test and extractions, in its shards' actions. The test, a
py_test of ledare/spec/reading.py, gets the reports' paths in the runfiles,
`$(rlocationpaths)` of `<check>_report`, as their number, the shards', is chosen
when BUILD files load. The runner, Rust, plans and reports (specs.md, "The
runner"), each type's program answers its calls with its plans
(`LedareMeasurementCalls`), and the pool's Rust deck compiler action
(`LedareMeasurementCompile`, `//ledare/toolbox/ngspice/compile:compile_rust`,
per type and round) compiles those plans (`--plans`) against round 0's
`CompileInputs` (`--inputs`, holding the PDK, full fixtures and per-call
conditions) into solver requests from the PDK's compiled `cell_devices`
(`<pdk>_cell_devices_binpb`) and `--read-back=show`; what only Python builds of
the block, `<check>_block_under_test` (ledare/spec/dut), is a binary that
depends on the block's code without its layout's (`name_schematic`; blocks.md,
"A block's layout code is apart from its other code, ..."), its PDK's descriptor
and Ledare's estimates on it, which the macro makes beside the check and the
pool takes as its `dut`. It carries no scipy: the expectation core holds the
quantiles that bound a Monte Carlo statistic, scipy's, compiled in (specs.md,
"The quantiles that bound a statistic are scipy's, ..."), so that no action of a
spec check loads scipy or holds it (`//ledare/spec:spec_scipy_imports_test`
holds that the spec library and that program carry none, and each block's
`name_planner_imports_test` that its spec checks' do). It carries neither the
PDK's files nor Ledare's copies of its models, each over 850 files on sky130A: a
request names the copy that it simulates with by the kernel's placeholder, which
the deck compiler writes in its deck (deck.rs, `lowered`), and which the kernel,
or `session_cache` in a process that simulates, puts the copy in the place of.
So what is chosen when BUILD files load stays there (each check's name, its
shards and tags, the PDK's models, and the number of its stages, which a variant
states: "A pool's stages are declared by the number that its block or its
variant states, ..."), and a check made in another package depends on the
block's targets, never its sources, as a variant's do (blocks.md, "A variant is
made from its block's target, ..."). The symmetry test's pool,
`symmetry_simulations`, plans its calibration alike, with a schedule of its own
and its planner, one Rust program for every block and PDK, which the rule gives
the PDK's descriptor and estimates and the spec's hooks' file (signoff.md, "The
symmetry, matching and electromigration checks' simulations, reports and
arguments are rules ..."). *Rejected:* the planners in the provider (a cycle,
testonly, and their PDKs in the closure of everything that depends on a block:
blocks.md, "A block's name is a rule that forwards its code and returns
LedareBlockInfo"); one such program per block there, as it needs only the PDK's
descriptor (a cycle and testonly still, to save a binary beside a check that the
macro makes per process anyway); the check's program with the PDK and Ledare's
copies of its models, as the Python check's planner had them (both were in every
planning and report action's runfiles, where planning looked the copy up only to
replace its path by the placeholder); scipy's quantiles in the Python check's
reports' program, imported in `sigma` and `mean`, as they were (scipy was in
every report action's sandbox, and its import took about 0.5 s of each, where
the core's table of them is a lookup; and a dependency for type checking alone,
`pyi_deps`, put its sources in every planner's runfiles, as rules_python's
binaries carry those of every dependency's PyInfo); the reports written by the
pool, three targets per check rather than four (the sign-off checks' pools share
`_pool` with the symmetry test's, which has no report).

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
digest, of the directory's own models, and removes every other entry directly in
it: a file or a symlink, as a result of the format before a session's result was
a directory (proposals/done/arrow_waveforms.md, step 3), and a directory of no
current request with what it holds, following no symlink in it; never what a
symlink names, nor a name that differs from a current one only in case, nor
anything of a directory that resolves outside `bazel-out`, nor an entry whose
name has the form of the directory that a kernel writes a session in beside the
session's, `.<pid>-<n>.writing` (its `is_staging`, which `kernel_staging_test`
holds to the kernel's binary). Where solver actions run without a sandbox (path
mapping off and a local strategy, as the project template allows), a running
kernel writes that directory in the very directory that the removal reads, and
the two may run at once; one that a killed kernel left stays until the output
tree is cleaned. No reader takes it for a session: the readers open a session's
directory by its request's digest, which such a name never is, and list no
results' directory (`Results`, `SessionFiles`), and the pool gate reads a
stage's results from Bazel's record of their declared outputs, which holds no
such entry, and refuses any entry there that is no current request's session. In
this repository the solver's paths are mapped, so that the directory is written
in a sandbox and never reaches the results' directories. It reads the solver
target's links to the requests (`solve/requests` and `solve/mismatch_requests`),
the same artifacts that the solver's template reads, rather than the pool's own
`requests_<n>` and `mismatch_requests_<n>` directories directly, so that the two
read one declared artifact. A transient `Permission denied` remote cache error,
in a fresh output base with Build without the Bytes, was put down to the two
reading one directory under two names; that cause is unconfirmed, as Bazel 9.3.3
expands the template from the tree's metadata and keys its downloads by the
resolved path, so that the two names may fetch each file once, and the error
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
fixes); reading the pool's `requests_<n>` and `mismatch_requests_<n>` directly
(the removal and the solver's template read one directory as two artifacts, to
which the transient remote cache error above was put down, unconfirmed); the
code spread through simulation.bzl (a workaround that is hard to find is hard to
remove).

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
including the merge tool's and the solver kernel's, `--test-threads=1`. A new
action, test or tool is capped alike, and a test that needs more declares it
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
transient's solver (the entry "An activity's metered transient solves on SPARSE
..."), which moved the readings of an activity's period: by the solvers' last
digits in the fixtures' recordings, at most 2e-13 of a series' largest figure,
and by more in the double-tail comparator's, up to 1.2e-6 of a series' largest
figure on sky130A, on x86, where a current of 13 µA moved by 28 pA, 2.1e-6 of
itself, at the time that its latch decides. That is read as the latch amplifying
the solvers' last-digit difference, which no measurement here shows directly:
the two solvers' times are the same, both balance that transient's currents to
their rounding (on arm64), and the move is a thousandth of the transient's
tolerance, 1e-3. The second was DC KLU residual refinement and nonlinear KCL
checking (the entry "Every deck enables DC KLU residual refinement ..."), which
moved only KLU DC-state outputs (leaving SPARSE activity periods, `double_tail`,
`voltage_divider`, and `cdac` baselines unchanged): OTA baseline voltages by up
to 1.56 µV on sky130A and 41.8 nV on gf180mcuD, sign-off fixture recordings by
up to 1.96e-11 relative (`voltages` pool golden by up to 3.17e-12 V), and
`captured_test` rawfiles by up to 4.92e-10. Such files' hashes are recorded
again, on x86, of what the programs then write, and each says so beside it, with
the change that moved it (python_baselines.proto's `Readings.rerecorded`, the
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
  schematics, which `Block.instance` and `ExternalSpice` modules allow.
