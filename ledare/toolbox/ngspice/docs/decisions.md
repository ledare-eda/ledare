<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# ngspice simulator design decisions

How the toolbox's ngspice simulator (`ledare/toolbox/ngspice`) writes decks and
netlists, copies and rewrites PDK models, extracts model bins, deals mismatch,
compiles each stage's simulations into its sessions' requests, and solves them.
Framework-level simulation decisions (external SPICE and extraction netlists,
probes, Arrow waveforms, Bazel pool wiring, worker budgets, and test sizes) live
in
[netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md).

[Before changing Ledare](../../../../AGENTS.md#before-changing-ledare) explains
how to select entries and follow references.

## Netlists

**The netlister writes MOSFET width as total width, `w = finger width × nf`.**
The circuit stores MOSFET width per finger (`finger_width_nm`;
[schematics.md](../../../../docs/internal/decisions/schematics.md#circuits-and-drawings),
"MOSFET width is stored per finger."). In SPICE netlists for both SKY130 and
GF180MCU, `w` is the *total* width: netgen matches two extracted 2 µm fingers
against `w=4 nf=2`, and reports property errors for `w=2 nf=2`. The netlister
writes `w = finger width × nf` (but see the next entry for SKY130's fingers).

**SKY130 fingers are simulated as parallel devices.** With `nf > 1`, ngspice
picks a SKY130 model bin by total width but evaluates it per finger: `w=8 nf=2`
gave 16 times the current of `w=4 nf=1`, and other sizes fail the model check.
For SKY130 the netlister writes `w = finger width, m = fingers × multiplier`
(`fingers_as_devices` in the PDK's simulator's configuration). GF180MCU handles
`nf` correctly and keeps it. LVS is unaffected, since netgen merges parallel
devices.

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
the copies' matching of the text give early errors.** The PDK's simulator's
configuration names the section that wraps each MOSFET model in the subcircuit
that the netlists call (`Simulation.stress_subcircuits`), GF's `fets_mm`, which
every MOSFET corner's section and `statistical` load, whose model's instance
shifts its threshold by `delvto` and its mobility by `mulu0` for its mismatch.
Both copies of the models, the one that Monte Carlo samples simulate with too,
add the estimate's rise of Vth0 to that `delvto` and multiply its mobility's
factor into that `mulu0`, in BSIM4's form (pdks_and_tools.md, "gf180mcuD's
diffusion's stress is Ledare's rough estimate, ..."), as expressions of the
subcircuit's `w`, `l`, `sa`, `sb` and `nf` and of `ledare_stress`, the scale of
the coefficients, with no shift where `sa` or `sb` is 0 or `nf` isn't 1, as
BSIM4 takes the stress (ledare/sim/stress.py,
ledare/toolbox/ngspice/models/stress_models.py); its default, 0, serves a
schematic's instances alone, whose `sa` and `sb` are 0. ngspice adds `delvto` to
a card's Vth0 of either polarity as BSIM4 adds its stress's, and multiplies
`mulu0` into the mobility alone (third_party/ngspice/README.md, "Patches"), so a
finger's charges and noise are those of the device so moved; the estimate leaves
out KVSAT's own factor on the saturation velocity, as neither gives it. The copy
matches the PDK's cards strictly, as ngspice reads them (the entry "Ledare reads
the PDKs' model text with ngspice's own reader, ..."), and fails the build on
any difference, a section, a subcircuit or its model's instance not found or
found twice, a parameter that the expressions read not passed on as it is,
`delvto` or `mulu0` not as the configuration states them, or a `.subckt` card or
a model's instance continued, across comment lines of any form and blank lines,
or with an end-of-line comment, so that a change of the PDK's models stops the
build rather than simulating the estimate otherwise. The configuration names the
section in the file that the corners' sections load it from, so that each deck
loads the edited subcircuits, which a test holds of every deck that the
configuration makes in either copy (ledare/pdk/stress_subcircuits_test.py). The
copies read the estimate's coefficients alone
(`<pdk>_<name>_coefficients.binpb`), so an edit of its words reruns no
simulation, and an edit of a coefficient reruns every simulation of the PDK,
those before layout too, whose results it leaves as they were. The netlister
writes `ledare_stress=<scale>` on each instance of a cell of the PDK's MOSFET
classes in an extracted module whose block has a scale (`Block.stress_scale`),
which the spec checks and the sweeps give the extracted block from the record of
the block's choice that its report keeps, 1 the estimate's own, 0 a decline's,
or the block's own scale (`with_stress` and `chosen_stress`,
ledare/spec/dut/block.py), from which its Spec line says it, so that the two
can't disagree; a tool that simulates a checked netlist again, as a block's
characterisation, takes the choice that the check's or the sweep's report
records (`with_recorded_stress`), and `extracted.diagnostic` keeps it. On a PDK
whose subcircuits take the scale, the netlister refuses, naming the module and
the line, an extracted MOSFET's instance without one, as the subcircuits would
take 0 for it, the PDK's models without the estimate, whatever the block chose,
and a module whose subcircuit is named as a class's cell
(ledare/toolbox/ngspice/compile/stress.rs); the grammar that it parses a
module's text by refuses an M device of a class's models, which would bypass the
subcircuit, a scale on a card, which only the netlister writes, and any
parameter that would override what the subcircuit computes of the estimate
(`ledare_stress_on`), as it refuses every parameter but a cell's own
(netlists_and_simulation.md, "Ledare writes the SPICE that ngspice reads of an
extracted block from the block's typed cards, ..."). Where it writes each
session's netlist, it records the scale on each of the modules' MOSFETs'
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
`set show_exact` (third_party/ngspice/README.md, "Patches"; the solve program's
reading of it, `ngspice_convert`'s `convert_read_backs`), so that the list is
ngspice's, not Ledare's reading of the text, and of a Monte Carlo sample that
deals mismatch, then its circuit with every dealt value negated (`ledare_sign`,
the entry "Mismatch is dealt by device: ..."), as the subcircuits add each
finger's mismatch to the same delvto and mulu0, so that the mean of the two is
the stress alone, to rounding, by no mapping of names to fingers and no
coefficient of the PDK's. The solve program holds each instance to the
estimate's shift for its own w, l, sa and sb, of the coefficients that the
request carries (`ReadBack.cells`), at the scales that its netlist carries
(`ReadBack.scales`), and records what it found of the whole netlist and of each
seed (`SessionResult.records`), which the index names of each member
(`Member.whole` and `records`): the shift, (0, 1) where sa or sb isn't above 0
or nf isn't 1, as the subcircuit takes it, it holds each to within 1e-14 of the
size of the terms that give it, as ngspice passes each `.param` on as 16 digits
of text, which put the buck stage's 256 extracted fingers within 2.2e-16 of it;
it refuses an instance that isn't BSIM4's or of a MOSFET class's cell's model,
by the model's name without ngspice's bin suffix, and a session whose netlist
carries several scales; it holds ngspice's count of BSIM4 instances, and of
those that the stress applies to by their sa, sb and nf as ngspice has them, to
the MOSFET instances and the fingers that the netlister wrote, each module's
times the times that the deck places it (`spice_writer.Mosfets`, the request's
`ReadBack.mosfets` and `fingers`), so that a finger whose sa and sb didn't reach
ngspice, of which ngspice's own geometry takes no stress, fails; it refuses a
value, a mean or a bound that isn't finite, as two near the largest double's
overflow their mean and its bound, and inf > inf would pass them; and it records
the scale that ngspice's delvto shows, in full: the session's where each
finger's delvto is the estimate's at it, and none of a finger whose shift at
scale 1 is within the bound of 0, which every scale gives, as at SA and SB of
the reference's distance, or of other SA and SB whose OD is the reference's. A
deck on such a PDK without a source of ngspice's instances is an error, and so
is a sample that draws its mismatch by the models' own `agauss` rather than
dealing it, which no read-back can tell from the stress. Planning, as it
advances an adaptive measurement, and a measurement's reading fail a session
whose records hold a problem, or that its solve program couldn't read
(`spec_decode::stages`' `read_back`, of a pool and of a call simulated in
process alike), and the report records what every stage's sessions read back
(`ChosenStress.read_back_*`, `record_read_back`), which the spec test after
layout holds to the choice: a session that read nothing back, a problem, and a
scale that ngspice's values show other than the choice's are refused, whatever
the netlister wrote. sky130A's models take BSIM4's own stress in their cards and
no scale, so its decks read nothing back. The scale is no part of the circuit,
but a plan's identity takes the scales that a spec's block and its benches'
blocks carry, so that a plan prepared at one scale is refused at another (the
runner's round's identity, of its compile inputs, which carry each block's
`stress_scale`: ledare/spec/runner/rounds.rs). A schematic's netlist gets none,
as it gets no sa or sb (above). The symmetry check simulates the schematic's
operating point on both PDKs (ledare/signoff/measure/symmetry_plan.rs), so it
takes neither PDK's stress. *Rejected:* the extracted module's text rewritten,
each finger's gate through a source in series and its instance multiplier times
the mobility's factor, as a gradient shifts a finger (the multiplier scaled the
finger's charges and noise with its current, and each source added a node); the
cards' own KVTH0, KU0 and KVSAT (pdks_and_tools.md, the same entry); `delvto` on
the subcircuit's instance (GF's subcircuits declare none, so ngspice ignores it,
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
stress copy's edit
(ledare/toolbox/ngspice/models/stress_models_ngspice_test.py). A card's words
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

**A switch is a behavioural current source of its law, never ngspice's `S`,
which reads its control from a node of its own that a voltage-controlled current
source holds at v(cp, cn) through a noiseless 1 Ω, the two written before every
other card of their module: its threshold in two numbers, its place taken from
its band's centre and its logarithms numbers of their own; its current is the
law's at a control and a voltage within four last places of theirs, within 1e-8,
and the deck compilation refuses a band too narrow to hold four last places of
its control within the tolerance of the deck's operating points.** The netlister
(spice_writer.rs, `switch_cards`) writes circuit.proto's `Switch`, whose law and
bounds are the circuit's
([netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md),
"A switch's law and its values' bounds are the circuit's, ..."), as three cards:

```text
R<name>#control <name>#control 0 1.0 noisy=0
G<name>#control 0 <name>#control cp cn 1.0
B<name> a b I = v(a,b) * exp(-ln(off) + (ln(off) - ln(on)) * s * s * (3 - 2 * s))
```

where `s` is `min(max(0.5 + (v(<name>#control) - high - low) / width, 0), 1)`
and each of `-ln(off)`, `ln(off)`, `ln(on)`, `high`, `low` and `width` is a
number. Its module (`module_lines`) writes every switch's `R` card right after
its first line, its `* testbench` comment or its `.subckt` card, then every
switch's `G` card, in the switches' order, then its instances and devices, each
switch's `B` card in the switch's place among them. A switch `S1` of 1 kΩ and 1
TΩ, its band 0.1 V at 0.5 V, on `a`, `b`, `c` and `d`, is
`RS1#control S1#control 0 1.0 noisy=0`, `GS1#control 0 S1#control c d 1.0` and
`BS1 a b I = v(a,b) * exp(-27.631021116 + (27.631021116 - 6.907755279) * s * s * (3 - 2 * s))`,
`s` being `min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1)`. Each sign after
an operator is folded into it (`v(S1#control) + 999999.1234 + 5.6789e-05`), and
a threshold of 0 is no term. The measurements behind each choice are of
[fixture_switches.md](../../../../docs/proposals/done/fixture_switches.md) ("The
simulator") and of this change's regression:

- **A `B` card, not ngspice's `S`.** `S`'s device, `Switch`, is outside the 14
  device types of the DC refinement, so one `S` turns the refinement off for the
  whole deck ("Every deck enables DC KLU residual refinement ..."): a floating
  chain of five 1 mΩ wires behind 500 GΩ, whose exact voltage is 3.3 V, gave
  3.302639726738357 V with an `S` elsewhere in the deck, and `S` found no
  operating point in any of 70 cases whose point is in its band. A current
  source's `B` card is `ASRC`, and its control's resistor and source `Resistor`
  and `VCCS`, all of the 14: the chain is 3.3 V to the bit with the switch
  beside it, and ngspice's debug line reports the refinement active in that deck
  and in a Monte Carlo deck of it across `mc_source` (decks_ngspice_test.py).
- **The control from a node of its own.** A `B` card that reads v(cp, cn) itself
  is linearised by ngspice with the control's transconductance on each pin, so
  that the solve's right-hand side holds that transconductance times each pin's
  voltage, which cancel to the pins' level's last places; it is rounded in
  doubles, which the refinement leaves ("Every deck enables DC KLU residual
  refinement ...", *Limits*). Its card's own value was the law's, but the
  current through the switch was no value of the law: of 1 µΩ and 1e15 Ω in a
  band of 1.1 nV at 0 V, its pins at -999,999.9999999995 V and -1 MV, 1.17 MA,
  above `on`'s 1 MA and 1.3 times the accuracy's allowance, where the law is 445
  kA; in a band of 1 nV, its pins at 1,000,000.0000000002 V and 1 MV, -1.23 kA
  where the law is +201 A (the change's review). A voltage-controlled current
  source of 1 S into a resistor of 1 Ω, linear cards of no right-hand side, hold
  the node at v(cp, cn), whose voltage is the control's, not the pins' level,
  and the switch reads it alone: the two cases give 445,228.3644 A and 201.3960
  A, the law's within 4e-11, and of 1,224 cases of narrow bands whose pins stand
  at ±800 kV and ±1 MV (`common_mode`), the current through the switch is its
  card's own within 2.6e-15 and the law's within 1.8e-8 of its allowance. The
  node's equation, 1 S times v(node) - v(cp) + v(cn) = 0, has the coefficients
  of the branch equation of the step-2 card's VCVS, which held the node before
  (below), and each of these figures, and the accuracy's table, are those that
  the VCVS gave, but the drawn cases' at 1e-6 with one last place of the voltage
  (68 outside, where 67 were).
- **The control's resistor and source first in their module,** a measured
  mitigation of KLU's choice of the pivots that a transient keeps throughout,
  which the switch's control otherwise drew into the circuit's own, not a
  guarantee. Its first card, the step-2 card's VCVS
  `E<name>#control <name>#control 0 cp cn 1.0` in the switch's place, aborted
  many of the double tail comparator's transients after layout, its two input
  resistors replaced by switches, with "Timestep too small" at their start or at
  a clock edge, on sky130A and gf180mcuD (switch_ngspice_transient_test.py holds
  the gf180mcuD scan's). Where it aborts moves with a machine's arithmetic, the
  typical corner's scan at 49 ns on Linux x86-64 and at 4.1 ns on an arm64 Mac,
  whose compiler fuses multiplies and adds, and at Monte Carlo seed 12 it
  completed on Linux, with 8 % more time points, and aborted on the Mac; so the
  test holds the compiled deck to complete each scan with as many time points as
  the same deck, on the same machine, whose switches read their control's pins
  themselves, and the old cards only as worse: the step-2 card aborts the
  typical corner's scans, and at seed 12 each old card aborts or takes more than
  5 % more time points than the compiled deck (17 % for the first fix on Linux,
  12.8 % on the Mac), each rewritten deck checked to hold its cards. The cause
  is ngspice's own, of KLU, unpatched: the refinement solves DC alone
  (`should_activate`), and a transient solves on ngspice's own path.
  - *The mechanism, measured with an instrumented copy of the pinned ngspice,
    not kept.* ngspice factors a transient's matrix with KLU once, at its first
    iteration, and then refactors it at every iteration with that factor's
    pivots (klusmp.c, `SMPluFac`, `klu_refactor`), choosing them again only
    where one is exactly 0 (niiter.c). KLU picks a column's pivot by partial
    pivoting that prefers, where it is at least 1e-3 of the column's largest,
    the entry that its maximum matching (btf_maxtrans.c) put on the diagonal;
    the matching takes the columns in the order of ngspice's equations, which is
    the order in which the deck's cards first name the nodes, each taking the
    first row of its own that no column took, else searching its rows, in order,
    for a path to a free row. A node that an element computes from cp and cn is
    a column with rows at the switch's `a` and `b`, the card's derivative, and a
    row in cp's and cn's columns, and the search can run through it into the
    circuit, matching the circuit's own columns to other rows: in the gf180mcuD
    deck, `xdut.tail2.t5`'s column to the row of transistor X2's internal source
    node. That entry was large where KLU chose its pivots and became one; at
    4.03 ns, X2 conducting less, it had fallen, after elimination, to 1e-9 of
    its row, the refactorizations kept it, and their reciprocal pivot growth
    (`klu_rgrowth`) was 1e-6 to 1e-8 typically and 1e-37 at worst, against 1.0
    at every refactorization of the same deck whose control a 0 V source holds.
    Of the scan's first 30 ns on KLU without the refinement, the voltage
    sources' currents moved by 1e-10 A between Newton's iterations, against an
    `abstol` of 1e-12 A, 1,693 attempts at a time point ran to the iteration
    limit, and the deck took 7,079 time points where the 0 V source's took
    2,510; with KLU re-pivoting at every iteration, it took 2,510 too. On
    SPARSE, which orders otherwise, the VCVS's and the 0 V source's decks took
    the same time points in each of the three reproductions.

  - *The cards first.* ngspice numbers a node where a card first names it, so
    every control's node comes before every other node that its module names
    first (a subcircuit's ports come from its instance's card), and its column,
    which holds its resistor in its own row, is matched first and takes that
    row; the `G` cards then name `cp` and `cn`, whose columns take their own
    rows, or their sources' branches, before the circuit's columns, as the rows
    that the control puts in them are already taken. That is why it was tried,
    and it is no proof: KLU's search for a path to a free row can revisit
    earlier columns' rows, so a later column's search may still run through a
    switch, and a parent's cards can name a nested switch's control's pins
    before its subcircuit's cards do. Other topologies may still draw a poor
    pivot from the circuit, as a circuit with no switch may; the measured scope
    is the 182 decks below, of which each took the time points of the same deck
    with a plain resistor in the switch's place, as did the double tail's with
    both switches inside a subcircuit and with 64 sources beside them (the
    change's review).

  - *Measured* with the switches' cards before each of the testbench's cards in
    turn (the control's cards before all of them where they come first), of the
    gf180mcuD scan's first 30 ns and of sky130A's four cycles, against 2,510 and
    1,674 time points, a plain resistor's at every place: a place is clean where
    the deck takes those, and the others took more or aborted. Each cell gives
    the clean places of gf180mcuD's deck and of sky130A's, of the fourth and
    fifth rows gf180mcuD's at 0 V and 1 V, then sky130A's.

    | The control's low pin | The cards' places | Step-2 VCVS | 0 V source | VCCS in place | Reading cp itself | Resistor first | Resistor and VCCS first |
    | -- | -- | -- | -- | -- | -- | -- | -- |
    | ground | 13 and 13 | 0 and 3 | 10 and 11 | 0 and 3 | 12 and 13 | 13 and 13 | 13 and 13 |
    | ground, `track`'s source written first | 12 and 12 | 0 and 3 |  |  | 0 and 1 | 12 and 12 | 12 and 12 |
    | a net of its own source at 0 V | 14 and 14 | 0 and 3 |  |  | 13 and 14 | 14 and 14 | 14 and 14 |
    | the net that `track`'s source stands on, at 0 V and at 1 V | 4 × 14 | 0, 0, 2 and 2 |  | 0, 0, 1 and 1 | 8, 8, 9 and 9 | 11 of each | 14 of each |
    | the same, its sources written first | 4 × 12 |  |  |  |  |  | 12 of each |

    Reading v(cp, cn) itself, where `cn` is no ground, is the card that the
    review refused (above), here for its orders alone. In all, 182 decks of the
    cards as written now took a plain resistor's time points, and the
    reproductions' full sessions as written now did too: sky130A's four cycles
    1,674, gf180mcuD's scan 25,082, and its Monte Carlo seed 12 25,082, with
    `cn` grounded, on a net held at 0 V, and on `track`'s source's at 1 V, as
    the switches reading their control themselves, where the step-2 card aborted
    each but seed 12, which took 69,441. Of 24 Monte Carlo seeds of that scan,
    each MOSFET a unit of its own (the block's layout, which gives its units, is
    no input of a framework test), the cards as written now took 25,082 time
    points at each, the step-2 card 25,809 to 28,381 at 15 seeds and ran past 90
    s at 9, and the first fix 27,917 to 34,279.

  - *Later note (`klu_refactor_rgrowth.patch`, entry below):* once ngspice's KLU
    interface gained `klu_rgrowth` checking and fresh-pivot re-factorization
    (`third_party/ngspice/klu_refactor_rgrowth.patch`), that patch removed the
    stock-KLU reason that forced the `R`+`G` control-first placement over the
    step-2 VCVS form: both the `vcvs` form (typical corner grounded and at 1 V,
    and seed 12) and the `conductance` form (seed 12) now complete the double
    tail comparator's scans cleanly in the same 25,082 time points as the
    compiled deck and the direct reading on Linux x86-64
    (`switch_ngspice_transient_test.py` holds the compiled deck to match the
    direct reading exactly and holds `vcvs` and `conductance` to complete within
    5 % of that count across platforms). The deck compiler keeps the `R`+`G`
    control-first form unchanged so existing compiled decks do not churn.

  - *Later note (`klu_btf_mna_matching.patch`, entry "KLU's block triangular
    form matches a circuit matrix's columns as an MNA preorder does, ..."
    below):* the placement mitigates KLU's maximum matching taking the columns
    in card order (*The mechanism*, above), whose augmenting paths ran from the
    control into the circuit. Step 23 of
    [frame_fill.md](../../../../docs/proposals/done/frame_fill.md#left-for-later)
    matches a source's branch with its terminal, and every other column that has
    a diagonal with its diagonal, before it searches any augmenting path, which
    removes that cause. So the placement could be simplified later, and the
    control's cards perhaps returned to the step-2 card's VCVS, once measured on
    more than Linux x86-64, as the original failures moved with the machine's
    arithmetic (the arm64 Mac's fused multiplies and adds, above). The user
    decided on 2026-12-10 to record this and change no card now.
- **The control's node, resistor and source named with a `#`,**
  `<name>#control`, `R<name>#control` and `G<name>#control` (`switch_control`),
  which no net or device of a circuit holds (`names::is_net_name`, `is_name`),
  so that none is ever one of the module's, and ngspice names its own nodes
  inside a device so (`q1#base`). A deck whose every net is its ground saves no
  vector of its own, so that ngspice saves every vector (an empty `save`;
  `save none` runs no analysis), the switch's control's node among them: the
  spec view's reader of the operating point took the node, and the step-2 card's
  VCVS's current, for a net and a source of the fixture's (the change's second
  review), and now leaves out every name of a `#`, which ngspice's own internal
  nodes are too (ledare/view/spec/op.rs, `snapshot`). The resistor and the
  source have no branch, so no current of theirs is saved but where a deck saves
  every device's currents (`savecurrents_bsim4`), whose tables name the
  resistor's and the source's by their cards, of a `#`, which no reader asks for
  (deck_tables.rs). ngspice's `write <file> all` of a plot of one vector, as
  such a deck's of the control's node alone, writes it again as `v(all)`, the
  value of `all`, which a net may be named, and which neither the spec view's
  reader nor the gate's resolver can tell from a net's: so a deck that holds a
  switch writes each plot, an analysis's, a noise analysis's totals and the
  operating point's capture, with `set plainwrite` before the write and
  `unset plainwrite` after it (deck.rs, `plotted`), which writes the plot's
  vectors as they are: the one vector alone, and nets named `all` and `out` at
  one voltage both (a deck refuses a top-level net named `all` since, as
  `save v(all)` saves every vector: "A deck saves no net of a name that
  ngspice's `save` reads as a word of its own, ..."). The batch compile program
  reads which writes are plain and takes such a plot of one vector ("The batch
  compile program refuses bare `save` lines ..."). Of a plot of more than one
  vector, its file is the same to the bit (the double tail's capture with and
  without), and no deck of no switch writes the lines, as a deck's text is its
  simulation's input, which every pool would simulate again for. The other
  readers of a deck's vectors read the fixture's by name (the runner's results,
  the gate's resolver, the metered copies' channels), which no name of a `#` is.
  A node of `#` takes ngspice's `v()`, its subcircuits' renaming two levels
  deep, its `show` and its saves.
- **The threshold in two numbers.** ngspice writes each number of a `B` card
  again as `%18.10e` before it parses the card (inpcom.c, `inp_modify_exp`),
  eleven significant digits. So the threshold is its literal's first ten
  significant digits and the rest, each of which ngspice keeps whole
  (`split_threshold`), the rest left out where it is 0: a threshold of π V in
  one number, with a band of 3.2 nV, gave 0.906 of the law's current at the
  band's middle.
- **The place from the band's centre,** `0.5 + (v - threshold) / width`, never
  from its low end, `(v - threshold + width / 2) / width`, whose sum a narrow
  band's threshold absorbs: a band of 1e-17 V at 1 V, its place from its low
  end, gave 0.00003 of the law's current at its middle.
- **The logarithms as numbers of their own,** `ln(off)` and `ln(on)`, which Rust
  computes and rounds to the eleven digits that ngspice keeps (`kept`), so that
  the card states what ngspice holds and a machine's last bit of libm doesn't
  change a deck, as a Monte Carlo sample's values are written to 12 digits
  ("Mismatch is dealt by device: ..."). Their difference keeps its digits as
  `off` is at least twice `on`: an `off` ten last places above an `on` of 1 kΩ
  gave 1.56 times the law's transconductance. The width is its literal, of which
  ngspice keeps eleven digits too.
- **No mismatch.** A switch has no units, as no ideal element has, so a Monte
  Carlo deck's cards are the nominal deck's.

**The accuracy.** A switch's current, from `a` through it to `b`, at an
operating point, and its control's transconductance in an AC analysis, are the
law's of the voltages that the circuit holds within the sum of two allowances,
kept apart:

1. 1e-8 of the law's figure; of the transconductance, of
   `|v(a, b)| G ln(off / on) / width`, where `G` is the law's conductance at
   that control, so that it is defined where the law's slope is 0: the card's
   arithmetic, its numbers' eleven digits among it (the logarithms' cost at most
   5e-10 of the conductance, the width's at most 1.8e-9);
2. the law's greatest excursion from its figure where v(cp, cn) moves by up to
   four last places of the greatest of |v(cp)|, |v(cn)| and |threshold|, and
   v(a, b) by up to four of the greater of |v(a)| and |v(b)|, either way, an
   extremum inside the interval included (the law's conductance rises with its
   control; its slope rises to a peak inside the band and falls): the last
   places that the pins' values, the control's node and the threshold's numbers
   lose, and of v(a, b) the solve's right-hand side, which cancels the switch's
   conductance times each of `a`'s and `b`'s voltages.

As the current is the law's at a control and a voltage within those places, it
has v(a, b)'s sign and is from |v(a, b)| / off to |v(a, b)| / on, within the
card's arithmetic and v(a, b)'s last places, which no allowance alone holds and
the regression holds of every case.

Measured on the pinned ngspice with the decks' options and the requests' startup
file, each case's figures held against the law computed apart from the card in
60 digits (ledare/spec/measurements/framework/switch_ngspice_test.py and
switch_law.py), the current read as the current of the source that holds `b`,
the transconductance as that source's AC current of a unit AC drive on `cp`:

| Cases | `reltol` | Outside | The worst, of its tolerance | The control's places needed | The voltage's places needed |
| -- | -- | -- | -- | -- | -- |
| 15,300 at the bounds' corners | 1e-6 | 0 | 0.49 | 2 (with 1, 63 outside) | 0 |
| 1,224 of the common mode, a review's two among them, and 225 of `a` and `b` at a level | 1e-6 | 0 | 0.47 | 0 | 2 (with 1, 20 outside) |
| 46,175 drawn within the bounds, of 60,000 of two seeds | 1e-6 | 0 | 0.75 | 3 (with 2, 17 outside by 50 %) | 2 (with 1, 68 outside) |
| 10,770 of the corners, under a gradient | 1e-9 | 0 | 0.12 | 1 (with 0, 5 outside) | 0 |
| The 1,449 of the common mode and of `a` and `b`, under a gradient | 1e-9 | 0 | 0.47 | 0 | 2 |
| 38,249 of the drawn, under a gradient | 1e-9 | 0 | 0.75 | 3 (with 2, 6 outside) | 2 (with 1, 52 outside) |

The corners are five pairs of resistances (1 µΩ and 1e15 Ω, 1 kΩ and 1 TΩ, and
three a factor of 2 apart, at the bounds' two ends and between), sixteen bands
from 1 nV to 1 MV and each threshold's least that a deck takes, nine thresholds
(0, ±3.3 V, π V, 1/3 V, -13.123567987675 V, ±1 MV and -999,999.123456789 V) and
ten places of the control (two outside the band, its two ends, two a
five-hundredth inside them and four more inside), the control's low pin
grounded, at 3.3 V and at -1 MV, of every band that a deck takes, of each
tolerance. The common mode's are the 1,224 above. `a` and `b` stand at 0, 3.3 V,
1 kV and ±1 MV with 1 V, 1 mV and 1 µV across. The drawn cases have resistances
and their ratio log-uniform, thresholds of many digits at every magnitude,
widths log-uniform from the least legal or within twice it, both control pins at
a level in two of three, and `a` and `b` in one of three, of which those that a
deck takes. On the plateaus, with 1 V across, the current is within the first
allowance alone. Every current has v(a, b)'s sign and lies between `off`'s and
`on`'s, and of a threshold of 0, with 1 V across, it is the card's own within
1e-12 whatever the pins' level, where a threshold's control's node may hold a
last place of its own. The regular tests hold 10,535 of them, the corners at
eight of the bands and those of 2,000 drawn that a deck takes, and the 7,756 of
those that a gradient's deck takes under one; `switch_ngspice_sweep_test` and
`switch_ngspice_gradient_sweep_test`, by hand, all 62,926 and 50,470.

A comparator's band of 20 µV at 3.3 V takes 9e-11 of its width from four last
places of 3.3 V; a band of nanovolts at a level, or a switch whose pins stand at
many times the voltage across it, takes what the second allowance gives. It is a
bound measured where sources hold every pin, not proven: a control that a
circuit makes is solved to Newton's tolerances, which can be further out.

**What is refused.** Where a switch's values are outside the bounds, by the
validators' own check and in their words (ledare/circuit/validate.rs,
`switch_problems`), naming it, as the deck compilation validates no circuit
else; such values would write a card of the logarithm of 0 or of a negative
number, or of the cases outside the bounds that went wrong without a word. And,
within the bounds, a band too narrow for the tolerance of the deck's operating
points, naming the switch, that tolerance and the band that it needs
(`switch_least_width`, `switch_bands`, which `emit_deck` calls with
`least_reltol`). `switch_bands` checks a switch's values first, as the band that
it needs is no figure of values outside the bounds: an `on` of 0 would make it
NaN, and the refusal would name the band rather than the resistance.

The control's node holds a value near the threshold, whose last place it may
hold or not from one Newton iteration to the next where the refinement corrects
the solution, and ngspice's convergence test of the switch (`ASRCconvTest`)
passes only where its current moves between two iterations by at most `reltol`
of itself. Of its band, the node holds at most |threshold| + width/2, a last
place of which is at most 2^-52 of it, and ln G rises across the band by
ln(off/on) times 3 s^2 - 2 s^3, whose slope is at most 1.5: four last places,
the accuracy's, move ln G by at most 6 ln(off/on) 2^-52 (|threshold| + width/2)
/ width, which is at most `reltol` where

```text
width >= 6 ln(off/on) 2^-52 |threshold| / (reltol - 3 ln(off/on) 2^-52)
```

of the switch's own ln(off/on), as the test is of its own current; a band of the
widest switch's would refuse a switch of a factor of 2 at 70 times the width
that it needs. `reltol` is the least of the deck's analyses' (`Op` and `Dc`
1e-6; under a gradient 1e-9; `Ac`, `Tran` and `Noise` 1e-3) and of its
capture's, the last analysis's. A band of the widest switch then needs 6.4e-8 of
its threshold's magnitude at an operating point, 6.4e-5 under a gradient, and at
1e-3 none that the bounds take is narrower than its need. Measured:

- With the circuit's bounds alone, 5 of 77 decks of 1,000 cases of the corners
  and the drawn ones had no operating point at 1e-6 (101 iterations, the
  control's node moving by 1.8e-15 V), which no case does alone; the review's
  eight switches, which solve at 1e-6, had none at a gradient's 1e-9, its 960th
  switch, of 0.39 µV at 3.3 V, its node moving by 4.4e-16 V.
- With the rule, none of the decks fails: at 1e-6, 15,300 corners, 46,175 of
  60,000 drawn cases and 1,449 of the common mode and of `a` and `b` at a level,
  in 65 decks; under a gradient, at 1e-9, 10,770, 38,249 and 1,449, in 52; each
  within the accuracy, the worst at 0.75 of its tolerance. The rule refuses four
  of the review's eight at 1e-9, its 910th, 914th, 960th and 961st, and widened
  to their least widths the eight solve beside the review's gf180mcuD inverter
  and are the law's.
- Measured with a flat 1e-7 and 1e-8 of the threshold's magnitude at 1e-6, no
  deck failed either.

So a band within the circuit's bounds is a circuit that another simulator may
take and ngspice's deck refuses, as the circuit's decision allows. The
regression compiles every corner that the rule takes, which a refusal would
fail, and holds the rule's boundary, a part in 1e9 either side of the least
width, of `Op` and `Dc` alone and under a gradient, and that `Ac`, `Tran` and
`Noise` take a band at the circuit's least. The operating point's listing gives
the switch's line as `ASRC`, `b<name>`, its `i` the current from `a` through it
to `b`, which the spec view reads as a current of the fixture's
(ledare/view/spec/op.rs, `switch_current`), and its control's source as `VCCS`,
`g<name>#control`, which no view shows.

*Rejected:* ngspice's `S` (above); a `B` card that reads v(cp, cn) itself
(above); a supported range of the control's pins' levels in its place, as of
their magnitude at most 1e9 times the width, refused where a deck knows the
levels and stated for the rest (the levels are a deck's sources' or its solve's,
which a compiler mostly doesn't know, so that a fixture outside the range would
still be simulated and its current be no value of the law without a word, where
the node gives the law's at every level measured); the threshold in one number,
and the place from the band's low end (above); the logarithms written whole, of
their shortest digits (libm's last bit would change a deck, and ngspice reads
eleven of them), or computed by ngspice from `on` and `off` in the card (its
platform's `ln`, of `on` and `off` themselves rounded to eleven digits); a
logarithm of Ledare's own, the same on every machine (code for digits that no
simulation reads); the width in two numbers too (its eleven digits cost at most
1.8e-9 of the conductance, within the first allowance); an accuracy of the
control's last places of the greater of its own and the threshold's magnitudes
alone, as the proposal's grounded measurements had it (both pins at a level, and
`a` and `b` at a level, fall outside it); no refusal within the bounds (decks of
narrow bands at a threshold had no operating point); a flat least band of 1e-7
of the threshold's magnitude, this change's first rule (it holds an operating
point's 1e-6 alone, of the widest switch's ratio, and a gradient's 1e-9 left the
review's deck with no operating point); the control's node and source named of
the module's allocator, with a suffix where a net or card of the module took a
name (a reader of a deck's vectors couldn't tell them from the fixture's, where
an empty `save` saves them); the spec view's reader leaving out a `v(all)` of
the value of its plot's one other vector (it left out a net named `all` at
another net's voltage, the change's review), or `plainwrite` in every deck's
writes (every deck's text would change); the spec view's reader filtering the
plot by the fixture's authored nets and sources (its fill holds the bench view's
fixtures, but the runner may add nets of its own, which it would drop, where a
`#` is no net's by the circuit's rule). Of the control's node and where its
cards stand (above, "The control's resistor and source first ..."): the step-2
card, a VCVS of gain 1 that holds the node, in the switch's place (it aborted
and slowed the double tail's transients); that VCVS with a conductance from the
node to ground, 1 TΩ or 1 kΩ, the first fix (each of 19 sessions that failed
without it completed, in more time points than a plain resistor's, 28,850
against 25,082, and Monte Carlo seed 12 of the gf180mcuD scan aborted at 162.5
ns: it moved which decks abort); a `B` card that reads v(cp) itself where `cn`
is the ground, with no node, which needs no node where only one pin stands at a
level (its derivative's rows are the switch's `a` and `b` in cp's column, so
that with the control's source written before the switch's nets every place of
the gf180mcuD scan took more time points, 5,411 against 2,510 in 30 ns, and 11
of 12 of sky130A's aborted); a 0 V source from cp that holds the node where `cn`
is the ground (good or not by where its card stands, as the VCVS); the VCCS and
the resistor in the switch's place (as the VCVS); a `B` voltage source holding
the node (as the VCVS); the resistors first and the VCCSs in the switch's place
(with `cn` on a net that the control's own source stands on, the places after
that source's took 38,863 time points or aborted); and ngspice re-pivoting where
a refactorization's pivots grow (rejected then because no measured simulation
needed it, and later adopted in `third_party/ngspice/klu_refactor_rgrowth.patch`
below once `fd_ota` hit KLU pivot growth, removing the stock-KLU reason for
avoiding the VCVS form above), or every transient on SPARSE (a change of
ngspice's code or of every deck's solver, which simulates every pool again, for
a fault that no simulation measured had: on 2026-12-06 the 9,090 requests that
main `9397f0566`'s planning gave, those whose earlier stages it could plan
without simulating, before the double tail took its switches, ran on an ngspice
that logged KLU's reciprocal pivot growth (`klu_rgrowth`) after each
factorization and changed no value, byte for byte the pinned one's on 91 of
them. During transient time stepping it never fell below 1.9e-6. In operating
points, DC sweeps and one OTA's AC sweeps it fell lower: below 1e-9 in 723 of
7,680 sessions on KLU, the least 4e-28, each converging. Across the 61 sessions
compared with and without fresh pivots, no output moved by more than 8.5e-5 of
its range, and no transient's time points changed).

## The simulator

**A deck includes each library section that its corners name from a file of its
own, in Ledare's copy of the PDK's models.** With \`.lib "<file>"

<section>`, ngspice reads the whole library, and every file that any of its
sections includes, before it keeps the one section, and each of SKY130's 51
sections includes one corner's models. So Ledare's copies of the models
(`<pdk>_models`, and `<pdk>_mismatch_models` for Monte Carlo samples:
ledare/toolbox/ngspice/models/models.py) hold each section in a file of its
own beside its library, each `.lib` reference an `.include` of one
(sections.py, which lists what a copy refuses rather than load a whole
library), and solver actions take a copy as their models. A deck includes the
files of the sections that the simulator's configuration gives every corner, its MOSFET corner, and
then that corner's passive corner (pdks_and_tools.md, "Corners vary MOSFETs
only; ..."). A sky130A session's loading fell from 6.6 s of CPU to 1.0 s,
with results the same to the bit, which a conformance case checks at every
MOSFET corner with every passive corner (commit 69ae9a662). *Rejected:* writing a
section's lines into the deck (GF180MCU's corners hold their models in the
sections that they refer to, 168 kB in each of its requests, which would
then differ between the two copies); a library of each corner's sections
alone, which a build action extracts (a section's includes are relative to
its library, so only a directory that holds the models can hold it, and a
configuration that a tool changes, as the Miller OTA's passive sweep did,
would name sections that it lacks); keeping `.lib` for a library whose
sections include no files, GF180MCU's (a rule per library, under which one
that came to include them would load slowly without a word); patching
ngspice to read a library's includes for the section that it keeps alone
(ngspice's reading of libraries, forked, across its upgrades).

**A circuit without the PDK's resistors or capacitors substitutes the typical
passive corner's sections for each absent passive kind, whichever its condition
names.** Its deck inspects which PDK passive kinds the package places
(`pdk_passive_kinds` in `ledare/circuit/devices.rs`, re-exported from
`ledare/toolbox/ngspice/compile/deck.rs`): `resistors` for any `pdk_resistor`,
`capacitors` for any `pdk_capacitor`, and both for any module of SPICE text, as
an extracted netlist, whose devices nothing here parses; ideal elements don't
count. When neither kind is present (`!pdk_passives`), the deck takes all of the
typical passive corner's (`tt`) sections, so all five passive corners compile to
one request. When only resistors or only capacitors are present, any
`PassiveCorner.libs` section tagged with `LibSection.only_for` for the absent
kind (`PASSIVE_KIND_CAPACITOR` or `PASSIVE_KIND_RESISTOR` in
`ledare/toolbox/ngspice/simulation.proto`, resolved via
`simulator_facts::effective_passive_libs`) is replaced in place by the typical
passive corner's matching section(s). On GF180MCU, where `res_*` and `mimcap_*`
are separate sections (and `always` loads `cap_mim`, so `mimcap_typical` stays
loaded rather than dropped), resistor-only circuits collapse `hh`/`hl` and
`lh`/`ll` (5 to 3 passive corners) and capacitor-only circuits collapse
`hh`/`lh` and `hl`/`ll` (5 to 3 passive corners), for every caller alike: specs,
sweeps, symmetry, and electromigration pools. On SKY130, whose `r+c/` sections
set resistors, capacitors, and metal/poly resistances together, `only_for` is
left unset (`PASSIVE_KIND_UNSPECIFIED`), so all five passive corners remain
distinct whenever any PDK passive is present. It holds as no MOSFET's model
reads a passive corner's parameters, and on GF180MCU `res_*` and `mimcap_*`
parameterize resistors and MIM capacitors independently: of SKY130's, the 23
that its r+c/ files set apart and that the files of its MOSFET corners read are
read by its resistors' and capacitors' models alone (the MIM and VPP capacitors,
the varactors, the high and xhigh poly resistors and `res_iso_pw`), and
GF180MCU's passive sections set `rsh_*`, `mim_corner_*` and `mc_c_cox_*`, which
only its resistors' and MIM capacitors' sections read (its MOSFETs read
`rsh_*_m`). Two conformance cases on each PDK guard it:
`test_passive_corners_leave_the_mosfets_as_they_are` checks passive-free MOSFET
circuits across all passive corners to the bit, and
`test_passive_corners_by_kind_match_full_sections` checks resistor-only and
capacitor-only circuits with every MOSFET and passive class against the
un-substituted raw sections to the bit, so any PDK whose models cross-read
tagged sections fails there; a device kind that the circuit format gains whose
model reads them, as a varactor's, joins `pdk_passive_kinds`.
`ngspice_simulator_facts` exports the resulting equivalence classes
(`resistor_only_groups`, `capacitor_only_groups`) in `SimulatorFacts.Corner`,
and a sign-off pool of a check of a layout goes on to plan and read one stored
entry per equivalence group (signoff.md, "A sign-off pool of a check of a layout
plans, simulates and reads one stored entry ..."). *Rejected:* dropping
absent-kind sections outright instead of substituting `typical` (on GF180MCU,
`always` loads `cap_mim`, which depends on parameters defined by `mimcap_*`); a
circuit without a cell that a passive corner's sections define (SKY130's
sections of a MOSFET corner with a passive corner define every cell); the
electromigration check's planner deciding passive equivalence for the simulator
(specs, sweeps and symmetry would miss the deduplication, and the simulator's
`SimulatorFacts` is the single source of truth); simulating every passive corner
and solving the repeated currents once, as the check also does (it saves the
solve, not the simulations); a statement of the block's or its spec's that it
has no passives (one that could go stale, where the netlist says it).

**Simulations save only the testbench's nets and sources at the points of their
analyses.** ngspice saves every node by default, and an extracted netlist has a
node per piece of wire: one StrongARM variant on SKY130, with 30 Monte Carlo
samples of 60 clock cycles, took 10.9 GB, in ngspice and in the results Python
kept. The deck saves the testbench's nets and its voltage sources' currents,
nets inside instances only when named (`probes`), and the four noise vectors
(`onoise_spectrum`, `inoise_spectrum`, `onoise_total`, `inoise_total`) only in
decks that run a `Noise` analysis; that variant then took 1.8 GB. A look's saves
(`Simulation.saves`; proposals/done/looks.md, step 9) follow the probes on the
list, each resolved as a probe is, their vectors sorted, each once and only
where no vector before them saves the node, so that a deck of none is the deck
that it was and their order, which is the order of a look's columns, changes no
request; the probes keep their order, which is their type's. The nodes that a
simulation's readings of a voltage at a terminal or a port read
(`Simulation.readings`; proposals/done/names_and_terminals.md, step 5) are saved
among a look's saves, each once, so that a deck of no readings is the deck that
it was, and a reading of a testbench's net or its ground saves nothing more. The
save list is repeated after each `mc_source`, which re-reads the circuit and
resets it (a test checks this). Results are cached by deck, keeping the 64 most
recent, so a long-running process doesn't keep them all. ngspice's `save` takes
at most 1,000 names (`LOTS` in its `cpdefs.h`) and refuses a longer line whole
("save: too many args."), so that a lifetime check's testbench that meters every
device of a large block saved none of its nets' voltages: the deck keeps the
list on one line while it holds 1,000 names or fewer, and otherwise splits it
into lines of 40, as the capture's (`analysis_saves` in
ledare/toolbox/ngspice/compile/deck.rs;
ledare/spec/measurements/framework/decks_ngspice_test.py simulates a list of
1,201). A simulation that breaks a loop saves the same: its probe is the
testbench's, the node of the device's side brought up to it by ports and the
series source between that node and the net, so that the testbench's nets and
voltage sources that every deck saves hold each run's voltage of the node and
current of the source, which the index binds as the break's, never as the
fixture's (`Bindings.broken`; netlists_and_simulation.md, "A break moves a
device's terminal onto a node of its own, ..."). *Rejected:* lines of 40 for
every list (would change the bytes, and rerun the simulations, of every deck
whose analyses save 41 to 1,000 vectors, which ngspice already took on one
line). What a deck keeps of the rest of the circuit is its operating point, once
(next entry).

**A simulation may omit named non-ground top-level nets from its automatic saves
and `Bindings.nets` through `Simulation.unsaved_nets`.** Metered activity
testbenches insert a 0 V source per terminal with a private device-side net
`metered<k>_<terminal>` whose voltage duplicates the terminal's circuit net;
omitting those nets avoids saving 4N duplicate float64 waveforms while leaving
every non-metered deck unchanged. Each name in `unsaved_nets` must be non-empty,
unique, present in the top module, non-ground, disjoint from look meter-added
nets and top-level `Simulation.readings`, and `unsaved_nets` is refused on
loop-breaking simulations (`adapt.rs`, `readings.rs`, `deck.rs`, `bindings.rs`).
*Rejected:* implicitly dropping the negative side of every 0 V source in the
deck compiler (would break user testbenches that inspect a deliberate 0 V
ammeter's negative node).

**A deck saves no net of a name that ngspice's `save` reads as a word of its
own, `all`, `allv`, `alli`, `nosub` or `nointernals` in any case: the deck
compilation refuses a deck that would save a node whose whole spelling is one,
naming the net and the testbench.** ngspice's `save` strips a word's `v(...)`
(breakp2.c, `copynode`), so that `save v(all)` is `save all`, and the plot's
saves compare each name with these in any case (outitf.c, `beginPlot`, `cieq`).
On the pinned ngspice, a deck of a net of each name and a switch, saving that
net's voltage alone, wrote of its operating point: `all`, `ALL` and `allv` every
vector, the switch's control's node `v(s#control)` and `i(v1)` among them;
`nosub` every vector of the top level, the control's node among them;
`nointernals` every vector but the control's node; and `alli`, which requests
the terminal currents that ngspice derives from the internal nodes of the
devices it recognises, not every device's (of `save v(in) v(alli)` a diode's
current was left out, where `@d1[id]` saved it), and not the net's voltage, no
plot of its own, its constants' in its place, where it was the deck's only save
(of `save v(in) v(alli)`, `v(in)` was kept). The strict batch converter refuses
each vector that a table doesn't map (ledare/toolbox/ngspice/convert/plots.rs),
so such a deck failed after its simulation, as it did on main before the
switches; the circuit's names allow each (`names::is_net_name`), and the circuit
stays the simulators' alike.

So the deck compilation refuses each voltage that the deck saves whose node, as
the `save` line spells it, is one of them (spice_writer.rs, `UNSAVED_NETS`,
`saved_nets`, which `emit_deck` calls on the analyses' saves, the noise totals
and the capture's inner nets, beside `check_vectors`). The deck saves a node by
its path from the testbench's top, through its instances' flattened names, so
that only a net of the top module can be such a spelling: an instance's own net
`all`, of a module of nets or of an extracted block's cards, is saved as
`v(xdut.all)` or `v(xDUT.XX1.all)`, which ngspice reads as a node's and the
pinned ngspice saved (`save v(in) v(x1.all)` wrote both); and a node is compared
whole (`v(ally)` is a net's). A net of the top module that a deck doesn't save,
such as its ground, isn't refused. The netlister's own checks (`check_nets`,
body.rs's `check_node`) also write the reference netlist that LVS compares,
which saves nothing, so the refusal is the deck's. `ngspice_compile` and the
compile protocol refuse such a simulation, naming it. No deck changes, as no
block holds such a net.

The other words of ngspice's source that read a node's name are kept as they
were: `none` is a keyword of `save` only in the shared library
(`SHARED_MODULE`), which the pinned binary isn't, and `ally` and `alle` are
keywords of a vector's lookup (vectors.c, `findvec`), which no deck's `save`
reaches (the pinned ngspice saved each as a net). `time` and `frequency` are a
plot's scales: ngspice writes a top-level net of either name without its `v()`,
which the tables map (deck_tables.rs, `ngspice_voltage_vector_name`), and a
transient or an AC or noise analysis takes the net's save for its scale, which
the tables refuse as a collision. `speedcheck` and `deltacheck` are of `save`
only where `ngdebug` is set, which no deck's startup lines may
(`deck_words::is_startup`), but ngspice writes a top-level net of either name
without its `v()` too (`guess_type`), which the tables don't map, so such a deck
fails at its conversion, as before.

*Rejected:* renaming such a net in the deck (its name would have to agree across
the saves, the probes, the capture's inner nets and an extracted block's cards,
and the tables and the runner's results, for a name that no block uses); a patch
of ngspice's `save` (a change of the pinned ngspice re-simulates every pool);
refusing the names in the circuit's rules (the circuit is the simulators' alike,
and another may save such a net); refusing them in the netlister's checks (the
LVS reference netlist, which saves nothing, would refuse them too); refusing
each such net of every module, this change's first rule (an instance's own net
of that name is saved by its path, which ngspice saves, so it refused circuits
that the deck simulates, the change's review).

**Every simulation keeps an operating point once a request and seed, after the
seed's analyses: the DC solution of the circuit with every source at its DC
value, with the voltage of every schematic net inside the testbench's instances,
every device's quantities as ngspice lists them, and of a noise analysis each
device's contribution to its totals, of the devices that aren't an extraction's
parasitics; a capture that fails fails no session, and says so in its outputs.**
The owner decided it (2026-11-26) so that a view of the results can show the
operating point on the block's schematic and on the bench's fixture at every
simulated condition, before and after layout, from the simulations that the
checks ran. A look's tables read it too, with `keep_bias_point = True`, each
term by the stage's index's bindings, a row for each simulation and seed and
`devices.arrow` of its listing, each quantity in the unit that
`sim_capture::LISTED` states (proposals/done/looks.md, step 6; specs.md, "A
look's query of the bias point, ..."). After each seed's analyses, in the
request's own lines, the deck writes `<seed>_op.raw`, `<seed>_devices.show` and,
after each `Noise` analysis, `<seed>_<index>_noise.raw`, which
[simulations.md](../../../../docs/simulations.md), "What every simulation keeps
of its operating point", describes to the byte (`captured` in
ledare/toolbox/ngspice/compile/deck.rs): `destroy all`; a `save` of the inner
nets, which adds to the deck's list; an `op` at the last analysis's tolerance
and on its matrix solver, as that analysis solved its own operating point, so
that it is as likely to converge (`reltol=1e-6`, or a gradient's tolerances,
after an `Op` or a `Dc`; `reltol=1e-3` after the others; SPARSE after a `Noise`
and after a transient that names it, an activity's metered one), whose messages
go to a file of the session's (`op >& <file>`); where ngspice's `sim_status`
says that it converged, its `write` and a `show` by device letters, and where
not, the marker of none, `no_operating_point` written as the failed solve's
plot's one vector and the listing's one line "no operating point"; then
`sim_status` as the analyses left it, by which ngspice exits, the options as
they were, and `delete all` and the deck's own `save` lines, which put the list
back. Each output's path is named once, in a variable, as the compile program
counts the paths that a request's lines write. The solve program writes the
capture's plot and each noise analysis's totals as Arrow files of the roles
`capture` and `noise_totals`, their vectors by Ledare's labels of the request's
tables, and reads the listing into the result's devices
(`SessionResult.devices`, each by its card's path and piece), which a
simulation's index names (`Outputs.capture`, `Outputs.devices` and
`Outputs.noise_totals`). So a capture that fails, as where no Newton iteration
from the circuit's DC values converges though a sweep of one of them did (a
source of 1e300 V, ledare/spec/measurements/framework/captured_test.py), keeps
every analysis's output to the byte and fails no session: the kernel fails one
on any line of ngspice's log that begins as an error, or a missing output, and a
failed `op` writes "Error: The operating point could not be simulated
successfully" and leaves `sim_status` 1, by which ngspice exits 1. One failure
it doesn't catch: a solve that converges and whose load of the circuit after it
fails writes `error: circuit reload failed.` to the process's own error stream
(dcop.c), past the redirection, and fails the session; no circuit is known to do
it. A capture after an analysis that ngspice aborted in its reading of the
circuit is recorded as having followed it, and its plot marked, whatever it
found (step 12 of proposals/done/looks.md; "A session records an analysis that
ngspice aborted of a failure of the solve ..."): nothing shows that what ngspice
computes after an abort is sound. It is what it is for every kind of analysis:
the circuit at its sources' DC values, the netlist's or what an `alter` last set
(a shared deck's sources, an `Op(sources=...)`'s, which persist), not the
transient's start where a source's waveform starts elsewhere, and after a DC
sweep at the swept source's own value; its own `op`, as `show` after a DC sweep
gives its last point. The nets are the schematic's at every level, but each
module's ports, and of an extracted block its schematic's (`Block.schematic`,
which a measurement type's fixture carries too, a copy of the request's,
`Annotated.schematic` in ledare/sim/compile/compile.proto) by the nodes that the
extraction keeps their names on (signoff.md, "Net names"), never the pieces of
wire between them. The listing names device kinds, `m`, `d`, `b`, `v`, `i`, `e`,
`g` and `l`, none of which an extraction makes, and never `r` or `c`, which
would list every piece of its wiring, so it needs no names; a PDK resistor's
current is its body's, a behavioural source on both PDKs. The noise totals need
names, as ngspice saves by exact name only (its `show` and `save` match no
pattern): the netlister names each device line that it writes
(`netlister.circuit`, `devices`), and of each instance of a PDK's subcircuit the
devices that ngspice builds of its cell, which a file of the PDK's own lists
(pdks_and_tools.md, "The devices that ngspice builds of each subcircuit cell are
a file of their own per PDK, ..."); a module of cards' R and C cards, its
extraction's parasitics, are by its grammar the only cards that it leaves out,
so the rule rests on no name's form. Only a deck of a `Noise` analysis names
them. Its `save` lines hold 40 names each, as ngspice refuses a `save` of more
than 1,000 (previous entry), which made it save every vector of a noise
analysis, and no name longer than 500 characters, as ngspice aborts on saving
one of 515 or more, its frontend's buffers being 512 (`BSIZE_SP`): a net or a
device of a longer name is left out of the capture, and the analyses run as
without it. Each Monte Carlo seed captures its own, each device's threshold the
sample's; in a session of several requests, each request its own, as their
sources' values, and so their operating points, differ. On a PDK whose
subcircuits take Ledare's estimate of each finger's stress, the capture comes
before the seed's read-back of it, which reads what it left as it was, as it
alters no instance ("Ledare's estimate of a PDK's diffusion's stress is written
into ..."). ledare/spec/measurements/framework/captured_test.py holds every
analysis's plot and every read-back to the deck without the capture, to the
byte, on both PDKs, of the sessions that it simulates: operating points with AC
analyses, alone and driven, a DC sweep, transients of sources at and off their
DC values, a noise analysis and Monte Carlo samples that deal mismatch; and the
merge request that made the change found the OTA's spec reports and extracted
figures, before and after layout on both PDKs, the same to the byte as before
it, the configurations that it built. The experiment that preceded it measured
0.5 to 4 ms and 2 to 11 kB a simulation (the OTA's and the StrongARM's on
sky130A), and the 1,014 parasitic resistors of the OTA's extraction at 0.36 % of
its noise power, which would have cost 50 kB and 85 ms a noise analysis; in the
OTA's pools a capture is some 3 kB before layout and 11 to 13 kB after it. A
change to the capture changes every deck and reruns every simulation of every
block (about 28 CPU-hours), so its set is generous: a MOSFET's id, vgs, vds,
vbs, vth, vdsat, gm, gds, gmbs, cgg, cgs and cgd, a diode's id, vd, gd and cd.
*Rejected:* saving the inner nets at every point of every analysis (the
StrongARM's variant would roughly double from its 1.8 GB); views that run their
own simulations (slow to open, and not what the checks simulated); saved
`@device[param]` vectors (every device named, and one vector for each quantity
of each); a capture at every point of a sweep or a transient (the cost of the
inner nets again); the transient's true initial state (a deck would have to
solve each source at its waveform's start, a second definition per kind of
analysis); `show` and `save` of every device, the parasitics read out after (the
cost above, for a figure that no designer reads); one capture shared by the
requests of a session (they differ in their sources, and the compile program
would have to tell them apart); the capture at an `Op`'s tolerance after every
analysis (tighter than a transient's or an AC analysis's own operating point, so
more likely to fail where it converged); outputs that the solve program lets be
missing (a change of the request's format and the solve program, where the deck
alone can say what failed); a long `save` line (above).

**Monte Carlo sample k has seed k, set with `setseed` before `mc_source`.**
ngspice seeds its random numbers from its process ID at startup (in the Wallace
generator's initialization, after its own fixed seed), so `set rndseed` has no
effect on `agauss` in the netlist, and results differ from run to run.
`.option seed` works but is re-applied by every `mc_source`, so all samples of a
session would be identical. Running `setseed k` and `mc_source` for every sample
gives reproducible values that do not depend on which session a sample runs in;
sessions of several samples (`monte_carlo_session` in the PDK's simulator's
configuration, eight on both PDKs) then only save time, loading the models and
starting a solver action, which on gf180mcuD is most of a sample's. The seed
still draws process variation, which is the die's; mismatch Ledare deals itself
(next entry).

**Mismatch is dealt by device: a device's random values in sample k depend on k
and its identity alone.** ngspice draws the models' `agauss` from one sequence
in the order in which it expands the netlist, and an extracted netlist lists its
fingers in Magic's order, so a layout change that kept every device redealt the
whole sample, and its statistics moved by their sampling error. So each PDK's
simulator's configuration lists the cells that vary and their random parameters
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
layout does. A module placed at several paths — whether a netlist or a module of
cards (`per_instance`, looking up its `units` and `places` by origin and moving
its `stress_scale` to its copies;
[netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md#netlists),
"Under Monte Carlo, a module of cards placed more than once is cloned once per
instance path, ...") — is written once per path; a dummy, no unit, takes the
models' nominal values. A sample's condition can leave devices out of the
dealing, each that it keeps dealt as here (the entry "A Monte Carlo sample's
mask deals mismatch to the devices that it selects alone, ..."). Monte Carlo
samples simulate in solver actions of their own, which depend on the copy, so
that the others don't. Their members name the models, the set that their
sessions simulate with (`Member.set`), not their requests: the solve program
reads requests, and only the compile program and readers need the set. So a
result is named by its session's name and its set, and a request that sessions
simulate with both is simulated with each. Values are written to 12 significant
digits, so that a machine's last bit of libm doesn't change a request. A
sample's values are held to this definition, not to CPython's bits: the inverse
normal is written from AS 241's published method and the sum from Shewchuk's,
neither a translation of CPython's, which would carry its notice
(../decisions.md, "Code that translates another project's code keeps its
notice"), and a sample whose dealt values a change moves simulates again rather
than a quirk being kept (the lead's words: "accept resimulation rather than
keeping weirdness"; proposals/done/measurement_api.md, Decided 4). None moved:
Rust's values matched Python's across all 12,642 spec-pool Monte Carlo
simulations, with zero changed requests, when `LedareMeasurementCompile`
switched to `:compile_rust`, and across every draw of the symmetry calibration.
A deck spells a float in Ledare's format, the spelling of Python's `repr`, as
another spelling would simulate every pool again (layout_library.md, "Ledare
writes floats and names as literals of its own, ..."). Each PDK's conformance
test checks that a sample doesn't depend on ngspice's seed for any class's cell,
that the copy spreads NMOS and PMOS pairs, a resistor of each class and a
capacitor as the PDK's models do (a capacitor whose mismatch it adds by its
coefficient, a resistor whose mismatch Ledare estimates by the estimate's, and
one whose mismatch it puts back by the PDK's own; the next two entries), and
that a device of several fingers moves with its fingers written one at a time.
*Rejected:* sorting the extracted netlist into a canonical order (a finger
gained or lost moves every later device's draws); `alter` of each instance's
`delvto` and `mulu0` with the switch off (SKY130's mismatch is in its model
cards' vth0, toxe and voff, which no instance parameter reaches, and it names
the PDKs' inner instances); a mismatch model of Ledare's from Pelgrom
coefficients, at the gate and in `m`, for cells that the models vary (it would
replace the PDKs' models, which sign off the spread; for one that they don't,
see the next entry); copies of the models by hand (they drift from the pinned
PDK, which the generated copy follows or fails on); one value for all of a
device's fingers (each finger would vary as the whole device, not as its own
area); the schematic's devices written a finger at a time in every sample, to
share each finger's values exactly (the netlist would no longer be the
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
The simulator's configuration states a Pelgrom coefficient A with its source
(`MismatchCell.added`), and the copy of the models multiplies the cell's value
by 1 + A / sqrt(area n) times `mm_<parameter>`, in its definitions and in those
of the cell that Magic extracts it as; n, the units that an instance is, is the
definition's unused `par`, which only a Monte Carlo sample's netlist writes, as
LVS reports it as a property error. The copy fails to build if a definition
assigns the value otherwise than once, as one expression, or uses `par`, and if
the models come to draw a mismatch of the cell that the configuration doesn't
list, so that the two don't add up unnoticed. GF's electrical specification
gives only that adjacent 1 pF capacitors match to at most 1 %; Ledare reads that
as 3 sigma of their difference, A = 5.27 % µm, a 5 µm unit's 1.05 %. That
reading stays the PDK's answer, in the simulator's configuration (the
descriptor's until step 4.3b of proposals/done/pdk_packages.md), as the user
decided on 2026-10-31 ("the most conservative reading results in a matching
figure that's much worse than other examples we found, so it makes sense to keep
the actual number"), and the results that rest on it name it, "the mismatch that
Ledare reads from the PDK's documented matching" (specs.md, "A spec check's
report names the mismatches of Ledare's choosing ..."). GF's models draw no
mismatch of its 1 kOhm a square poly resistor, ppolyf_u_1k, either, and GF
documents none (its model document marks its local statistical model N, table
1.4.4), so a statistic of resistors alone was refused and one of MOSFETs and
resistors under-reported its spread (commit 22a235d3c): Ledare estimates it
(pdks_and_tools.md, "Estimates"), 3.47 % µm a device, of the body alone,
SKY130's res_high_po's and res_xhigh_po's, as the user decided
(proposals/done/estimates.md, decision 9). The estimate's form, which parameter
varies over which area, is the estimate's, as it is Ledare's choice
(`MismatchEstimate`, decision 7): for ppolyf_u_1k, `r_rsh0`, its body's sheet
resistance, over `r_l` times `r_w`, the effective area that GF's Xyce models
vary their other poly resistors' bodies over; its heads are elements of a model
card of their own, which the copy can't multiply. The copy multiplies the value
by 1 + `mm_<parameter>` / sqrt(area n), and a sample's netlist writes
`mm_<parameter>` as A, in the netlists' unit of length, times the unit's value
("{3.47e-08\*ledare_mm_7}"), so that the coefficient reaches only the requests
of circuits that have the cell, where `added`'s is in the copy, on which every
Monte Carlo solver action of the PDK depends. Where the block gives its own
figure in the estimate's place, the netlist writes that figure, and where it
declines the estimate, nothing, the cell's units at their nominal values, as a
dummy's, so that the netlist is the one without the estimate (blocks.md, "A
block declines one of Ledare's estimates ..."). The netlist's dealer keeps which
of the two kinds the circuit has units of, dealt or, declined, not
(`note_declined`), which the index records of each simulation
(`Located.estimates` and `added`). A unit's index after layout is its rank among
its device's, as for the cells that the configuration lists (`places.units`,
given the estimates' cells). The conformance test holds an estimated resistor's
spread to the estimate's coefficient, its body's share of the resistance alone,
as it holds the MIM's to the configuration's. *Rejected:* reading GF's MIM
figure as one sigma (A = 16 % µm, for a figure in a column of maxima; the CDAC's
units would need about nine times the area for the same DNL); for the MIM, a
coefficient from other processes' MIM capacitors (not this PDK's, which
publishes a figure; for a cell of which the PDK publishes none, it is an
estimate's basis); the instance's width scaled by its value (it would scale the
sidewall's capacitance and the leakage too, and an extracted netlist's widths
are Magic's); a capacitor beside each instance (a device that neither the
schematic nor the extracted netlist has); the estimate's form in the
configuration's `mismatch_cells` (the PDK's files would say how to vary a cell
that its PDK doesn't vary, decision 7); the estimate's coefficient in the copy,
as `added`'s (an edit of it would rerun every Monte Carlo solver action of the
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
simulator's configuration states the form and GF's figure
(`MismatchCell.restored`: the parameter, its area's parameters, the count of
units and the pair's coefficient as GF gives it), and the copy replaces the
definition's `mis_r=0` with the Xyce models' expression times `mm_mis_r`,
`0.7071*0.021*1e-06/sqrt(par*(r_l)*(r_w))*mm_mis_r` for ppolyf_u, gf180mcuD's
`poly_p`: what the copy makes of an `agauss(0, var_r, 1)`. A sample's netlist
deals `mm_mis_r` as a MOSFET's, a standard normal value per unit, and writes
`par`, as for `added`. The copy fails to build if a definition sets the
parameter other than once, or to other than 0, uses it nowhere, doesn't assign
its area or declare its count of units, uses that count, or comes to draw the
parameter, so that the PDK's two forms never add up unnoticed. The figure is the
PDK's, so the results that rest on it don't name it, as they name no model's own
mismatch, and it stays in the copy, as an `agauss`'s coefficient does: it
changes only with the PDK. The PDK's test holds the figure and the form to the
Xyce models' line (`pdk_test`), so that a release that changes either shows; the
conformance test holds how far each sample moves `poly_p`, alone and four in
parallel, against the value that it dealt the resistor's units, to its body's
share times a unit's coefficient over the square root of its area, and half that
for the four. Only a cell that a class names is listed: nplus_u, pplus_u and
npolyf_u keep their 0 until a class names one. *Rejected:* GF's figure as an
`added` mismatch, 0.7071 `par_r` on `r_rsh0` (ppolyf_u assigns its parameters on
its .subckt line, which `added` doesn't multiply, and the definition's own
`mis_r` would stay beside a second form of the same mismatch, which a later
release of the models could set); its coefficient in a sample's netlist, as an
estimate's (the figure changes only with the PDK, as the copy does, and a block
declines or overrides an estimate, not a PDK's figure); an estimate that rests
on the Xyce figure, the same PDK's figure (decision 1's (b), which the user
didn't take).

**A Monte Carlo sample's mask deals mismatch to the devices that it selects
alone, each its own draws, and changes nothing else of the sample's deck**
(`Condition.mismatch_mask`, whose contract every compile program holds:
[netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md#the-simulator),
"A Monte Carlo sample's condition can say which devices draw mismatch, ...").
The netlister's dealer (`Mismatch`, netlister.rs) asks the mask of each device
by the path from the testbench that its units' identities begin with
(`DUT/X1/M1`; after layout, a unit's device under its module's placement),
before it deals. A device that the mask selects draws as the sample without a
mask deals it: each unit's normal value is of the seed and the same identity, so
that its values are the unmasked deck's at every seed to the bit, though its
deck parameter (`ledare_mm_<n>`) is numbered among the draws that the mask
deals. A device that it leaves out takes no draw and writes no `mm_<param>`,
which the copy of the models takes as 0, its nominal values on the mismatch
models; and everything else of the sample stays: a passive's `par`, its count of
units, which the copy's added, estimated or restored mismatch takes in its
denominator as `sqrt(area * par)`, so that its card is the unmasked one's but
for its draw; each extracted card's unit, cell and varying-or-declined check;
the copies of a module placed more than once (`per_instance`), with their stress
scales and origins, even where a mask deals one copy alone;
`.param ledare_sign=1` and its `alterparam` at each seed, of no draw under
`none`; and the read-back of the stress in both of its passes, in which a device
left out has no draw to negate and one selected negates as it does without a
mask, so that it holds of both alike. The estimates and added mismatches that
the index records of a simulation (`Located.estimates` and `added`) are those of
the devices that the mask selects: a declined estimate's by the paths of the
schematic devices of its cell, which `note_declined` walks by placement under a
mask, and by module without one, as before. `only` that selects no device that
varies is refused there, its deck dealing no draw; `without` that leaves none
writes `none`'s deck, to the byte. So masks that deal alike write one deck, one
request that a stage's members share by its digest; masks that deal differently
bind different draws in an operating point's or an AC analysis's shared lines,
which `preparation_merge` never merges; a mask that selects every device writes
the deck of no mask; and no mask writes what it wrote before, request, digest
and index (deck_tests.rs, batch_tests.rs and cards_monte_carlo_e2e_test.rs on
both PDKs, and the pool gate's listing at step 1 of
proposals/done/mismatch_budget.md). *Rejected:* each left-out device's draws
dealt and set to 0 at each seed (every masked deck as long as the unmasked
one's, setting each left-out draw again at each seed, and `none` no longer the
deck of no draw); `mm_<param>=0` written on a left-out device (the copy's
default, in more text); the ordinary models for `none` (their small differences
from the mismatch models would enter a budget's residual, which the matched
baseline is subtracted from); a left-out passive's `par` dropped (its card would
differ from the unmasked one's beyond its draw).

**A wiring ablation edits the fixture before all else, and gives its instance a
copy of the extracted module** (`Condition.wiring_ablation`, whose contract
every compile program holds:
[netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md#the-simulator),
"A simulation's condition can leave out part of one extracted block's wiring,
..."). `ablated` (ablation.rs) makes the fixture that both entries,
`compile_simulation` and the batch's `compile_stage`, then lower as they lower
any, so the request and the bindings are those of a circuit whose cards never
had that wiring (batch_tests.rs), and one without an ablation is what it was.
The copy is named by its content and carries the module's places, units, stress
scale, schematic, pools and pins, as a break's and a meter's copies do
(adapt.rs, `copied_with` and `edited`), its placed blocks' pins read at the
nodes that it has. A net is made one node by the reducer that `pex` uses
(`rc_reduction::reduce`), told to keep apart every node of every other net, at
any resistance; it adds up the capacitors that this makes parallel. The wiring's
effect on real blocks, held to cards edited by the nodes' names, is
`//framework_tests/private:wiring_ablation_test`'s. *Rejected:* an edit of the
deck's text (its saves and its bindings were made for the nodes of the circuit
as extracted); an edit after the meters' or the break's (each has by then moved
a terminal of a wire that goes); the reducer's `Source::capacitance`, which
joins every net but those told (it gives the whole extraction back where a net
would lose its last card); a join of its own (a second one to keep right).

**Every deck selects the KLU solver, and each analysis its tolerance, which an
`Op`'s and a `Dc`'s under a gradient tighten further.** ngspice is built with
KLU (see
[pdks_and_tools.md](../../../../docs/internal/decisions/pdks_and_tools.md)), but
SPARSE is still its default, and on SKY130's extracted netlists KLU takes a
third of SPARSE's time or less (commit 4420cf9f5). At ngspice's default relative
tolerance, `reltol=1e-3`, KLU gives SPARSE's transients and AC responses, but
its operating points stop short of SPARSE's accuracy where a figure is a
difference of microvolts: `ota_gradient_test`'s plain pair's offset per
current-factor gradient doubled on sky130A, and the quads', the low-offset OTA's
own, rose from 0.04 to 73 µV per %/mm. So `Op` analyses and DC sweeps run at
`reltol=1e-6`, where KLU gives SPARSE's figures in about the time that it takes
at the default, the plain pair's to three digits, and AC and transient analyses
at the default, their own operating points included. Under a gradient, `Op` and
`Dc` run at `reltol=1e-9` and `vntol=1e-12`, by the user's decision of
2026-11-23: at `reltol=1e-6` and ngspice's default `vntol`, 1 µV, KLU's
operating points still stop up to a microvolt short, and a gradient's figure is
the difference of two cases' operating points, which the quads cancel to tens of
nanovolts, so that the quads' figures were that error, which the last bits of
ngspice's arithmetic draw. From decks the same to the bit, sky130A's
current-factor figure before layout was 0.72 µV per %/mm on macOS (arm64, whose
compiler fuses multiplies and adds) and 0.037 on Linux, and one ulp of the input
moved the Mac's to 0.57: `ota_gradient_test`'s ceiling, 0.5, failed on one
machine and not the other. Tightening either tolerance alone leaves the error;
with both, KLU's figures are SPARSE's within 0.0002 µV per %/mm, and the two
machines' within 0.0003 (0.0375 on macOS, 0.0372 on Linux), at no cost that a
session shows: the low-offset OTA's and the current DAC's gradient sessions
after layout took 2.3 to 5.6 s on sky130A, and 0.06 s on gf180mcuD, at either
tolerance. Each such `Op` and `Dc` restores the default `vntol` after itself, as
ngspice keeps it across analyses and across the requests that a session
simulates: a gradient that shifts no finger, a current factor's along x with
every finger at x=0, leaves the netlist as it is without one, so its deck shares
its lines with decks without a gradient, which a session may simulate after it
(decks_ngspice_test.py, of ledare/spec/measurements/framework, simulates such a
session). Every other analysis is as it was. No check that holds a value within
its analysis's tolerance (signoff/holding.rs) simulates under a gradient. The
deck says `.options klu klu_refine=apply klu_refine_kcl=on` after its title
(next entry), which `mc_source` reads again with the circuit; each analysis's
command says `option reltol=...` first, as ngspice keeps it across analyses, as
a transient says its method (next entry). A `Noise` analysis runs on SPARSE and
restores KLU (`option sparse` before the analysis and `option klu` after it), as
ngspice 47 refuses noise simulation with KLU (entry below), and so does an
activity's metered transient, whose currents KLU leaves out of balance (the
entry "An activity's metered transient solves on SPARSE ..."). A test checks
that ngspice reports KLU as its solver, as it ignores an option that it doesn't
know, and SPARSE for `Noise` followed by KLU for an analysis after it.
*Rejected:* KLU at the default tolerance throughout (above); the gradient's
tolerances for every `Op` and `Dc` (every static solver action would rerun, the
sign-off checks' tolerances, which read the `Op`'s, would move, and its cost on
extracted netlists, as the low-offset OTA's DC sweeps of over 900 s, is
unmeasured); SPARSE under a gradient (KLU's speed on extracted netlists, above);
restoring `vntol` before each other analysis of a deck under a gradient (a
request without a gradient that a session simulates after it kept the
gradient's, which changed 73 of 201 operating points' bits, found in review); a
higher ceiling in `ota_gradient_test` (the error reaches the plain pair's own
figures, so that no ceiling would tell them apart); ngspice the same to the bit
on every machine (fused multiply-adds turned off left the Mac's figures apart
from Linux's, its libm being Apple's, and any change of a deck would draw
another error); `reltol=1e-6` throughout (it bounds a transient's error per step
too, and moved transients' figures well beyond the solvers' difference, the same
with SPARSE: the mirror bank's settling after layout to 1 % from 53 to 71 ns on
gf180mcuD, failing its test that a finer step changes it by under 0.5 %);
selecting KLU in the PDKs' `.spiceinit` (the matrix solver is no PDK's choice,
and every deck, with a PDK or without, is simulated alike).

**A transient's step control holds its estimate of each step's local truncation
error to the tolerance itself, `trtol=1`, in place of ngspice's 7, by the user's
decision of 2026-12-11.** ngspice's step control
(src/spicelib/analysis/cktterr.c, `CKTterr`) estimates each capacitance's local
truncation error from the divided differences of its charge and suggests the
step that holds that estimate within `trtol` times a tolerance, the larger of
`abstol` plus `reltol` of its current and `reltol` of its charge (or of
`chgtol`, where that is the larger) over the step; its default, 7, lets the
estimate reach seven times the tolerance. It is a criterion, not a bound: the
transient (dctran.c) checks no truncation error at its first time point, and
keeps a step whose suggested successor is more than 0.9 of it, so a kept step's
estimate may exceed the tolerance a little. A transient's command says
`option trtol=1` after its `option reltol=...` and before its method, which
nothing but a transient reads, so that no other analysis restores it. On every
regular block and framework test, run at `trtol` 7, 1 and 0.1 (the last as the
reference) on arm64 on 2026-12-11, about 7,600 transient sessions, no test's
verdict changed. The transients took 15,106 s at 7, 14,203 s at 1 and 16,204 s
at 0.1, within the noise of the actions' times under load, as almost all of them
are bounded by their `max_step`, not by the step control. The exception is the
buck stage's, of a coarse bound over its periods, at 1.35 times its time at
`trtol=1` and 1.83 at 0.1. Where the step control does bound the step, `trtol=1`
is the nearer to the reference: the buck stage's overshoot of `lx` above the
supply within 0.04 mV of it at the median, 0.9 mV at worst, against 8.3 and 61
mV at 7, and its currents within about a thirtieth of 7's error; the current
DAC's code transitions' settling, residual charge and reference excursion within
a half to a quarter of 7's error. The comparators', switched-capacitor stages',
delays' and energies' figures, bounded by `max_step`, moved by no more than the
solvers' noise. The step bound remains what a measurement type states of a
transient's accuracy (the measurement type API's `Tran`): `trtol=1` makes the
step control shorten the step to its estimate's tolerance where the bound is
coarser than the circuit needs, but a bound that skips a fast event, which the
estimate doesn't see, still skips it. Where the step control bounds a step, a
transient's times follow its solution's last digits, so that an RC's transient
on SPARSE and on KLU agree in their times within 1e-12 of them, not to the bit
(decks_ngspice_test.py), and Apple silicon's sign-off recordings' activities
differ from x86's by up to 4.40e-12 of a field's largest figure, which
recordings_held.py's `RTOL` holds at 1e-10 in place of 1e-12. *Rejected:*
ngspice's 7 (above); `trtol=0.1` (it bought the buck stage nothing that a figure
needs beyond 1's, at 1.83 times its time); a transient's tolerances as a
measurement type's parameters, `Tran(..., trtol=...)` (one setting for every
transient is simpler to state and to review, and no figure here needs another; a
downstream 12-bit converter's codes wrong at a coarse bound, which asked for it,
is not yet simulated at `trtol=1`); `trtol` on the method's line,
`option method=trap trtol=1` (each option the compiler sets is a line of its
own).

**Every deck enables DC KLU residual refinement and nonlinear KCL checking
(`klu_refine=apply klu_refine_kcl=on`), by a patch of ngspice that is adopted to
make switched-capacitor circuits simulable now and is to be revisited before a
tapeout, by the user's decision of 2026-12-05.** On a net with no DC path,
ngspice adds the conductance of a wire, or of a transistor's or a diode's series
resistance, and the `gmin`-sized conductance that holds the net into one double,
where the smaller is rounded away: the net's voltage comes out wrong, or
Newton's iteration does not converge. With ngspice's transient operating point
gone (next entry), 119 of the 2,154 extracted decks of a downstream 12-bit SAR
ADC failed their operating points on `main`, and 3 reported a node above 32 V
without an error. `klu_refine.patch` (third_party/ngspice/README.md) sums every
matrix write of a DC-type load under KLU exactly, in two doubles, factors the
rounded sum, and corrects KLU's solution against the unrounded equations where
it is outside tolerance; `klu_refine_kcl=on` has `NIconvTest` also require each
row's residual within tolerance (a voltage row's is
`abstol + reltol * I_ohm + 64 eps M`, about 1 pA on a row with no linear branch,
and a current row's `vntol + reltol * |b| + 64 eps M`; a row that a `.nodeset`
or an `.ic` overrides is left out), which is what refuses the 32 V state. With
both, none of the 2,154 decks fails and none exceeds 10 V, and of this
repository's tests only the decks' text and digests and the recordings that are
exact to the bit moved (the entry on recording again, below): no block's spec,
limit or sign-off check failed. Its cost is simulation time, 1.15 times `main`'s
over the repository's requests and about twice on a long DC sweep, and a patch
of 3,586 lines over 24 of ngspice's files, the BSIM4 loaders among them, to
carry across each release of ngspice (README, the upgrade's steps): the patched
binary is no longer the ngspice that a foundry's qualification of ngspice would
cover. The design, the reviews and the measurements are in
[klu_floating_net_refinement.md](../../../../docs/proposals/done/klu_floating_net_refinement.md).

The correction applies to a circuit whose every device is one of the 14 types
whose loaders the patch converts (`Vsource` other than an RF port, `Isource`,
`Resistor`, `Capacitor`, `Inductor`, `Mutual`, `VCVS`, `VCCS`, `CCVS`, `CCCS`,
`ASRC`, `Diode`, `BSIM4v5`, `BSIM4v6`); any other circuit, and every transient
step, AC, noise and SPARSE solve, is solved by ngspice's own code, unchanged. A
fixture's switch is written as an `ASRC`, a `VCCS` and a `Resistor`, never
ngspice's `S`, so that it keeps its deck in scope ("A switch is a behavioural
current source of its law, ..."). An AC analysis's and a transient's results
still move where their operating point, a DC solve under KLU, is corrected; the
operating points of a `Noise` analysis and of an activity's metered transient
are solved on SPARSE and are not corrected. The deck's line survives
`option sparse` and `option klu`, which set the solver alone, and `mc_source`
reads it again with the circuit. `decks_ngspice_test.py` (of
ledare/spec/measurements/framework) asserts on ngspice's own debug line that
both options took effect, on decks of ideal parts, of each PDK, after a `Noise`,
after a transient on SPARSE and under `mc_source`, as ngspice ignores an
option's name that it doesn't know and goes on past a value that it doesn't
know. Three tests guard the patch's scope: `klu_refine_sources_test` fails if
the text that a DC load of an in-scope device can reach names a matrix pointer
outside the patch's macros (it reads text, so it does not prove that no write is
left), `klu_refine_pdk_cards_test` if a pinned model card uses a model version
or a resistance mode that the patch doesn't cover, and
`//ledare/pdk:klu_refine_lowering_test` if ngspice lowers a drawable cell to a
device outside the 14.

*Limits:* what a loader computes before it writes, and the right-hand side, are
still rounded in doubles, so that the correction is not "never worse than
`main`": a deck of behavioural and controlled sources, with currents of amperes
cancelling at a node held by 1 pS, has `main` exact and the correction 11 % off
(klu_refine_test.py pins it). A sum beyond 106 bits loses its low bits. When KLU
cannot factor the rounded sum, or the solution is not finite, the iteration is
repeated on ngspice's own path without restoring the devices' limiting state,
which no multistable circuit has tried; rounding can make that sum singular
where the exact one is not, and the correction then does nothing (a 1 mΩ wire
with 7 TΩ across it and 7 TΩ to ground gives 0.625 V for 1 V on `main` and with
the correction alike, which klu_refine_test.py pins too). Nothing was run on
macOS.

*Rejected:* leaving it off (the 119 decks and the 32 V state, above); the
correction without the KCL check (4 decks kept the 32 V state); writing each
extracted wire as a branch equation in the netlist, a 0 V source and a
current-controlled voltage source, which leaves ngspice as it is (exact on a
linear reproducer with unpatched ngspice, but 21 of the first 23 of the failing
decks still failed on it, and with the solve's correction alone 329 of 1,965
decks failed in their transients, the time step too small on the wires'
currents, at 2.1 times `main`'s time); writing the transistors' series
resistance as resistors outside the model, so that the patch need not edit BSIM4
(all 2,154 decks solved, within 2e-14 A of the patch, but it instantiates the
foundry's model otherwise than its cards say, and the patch edits those loaders
for their other writes anyway); another simulator, VACASK 0.3.4 (its matrix is
the same doubles: 3.3026 V for 3.3 V on the linear reproducer, as ngspice's with
KLU; it is closer than ngspice on a nonlinear one, 1.65024 V for 1.65 V where
ngspice gives 1.7485 V, but stops converging with milliohm wires at a current
tolerance of 1e-13 A, and it runs BSIM4 4.8 in Verilog-A, not the 4.5 and 4.6
code that these PDKs' cards run on); an option that a block sets (every deck is
simulated alike, entry above, and a block that set it would make each block that
contains it need it); waiting for ngspice (its head of 2026-12-02 gives 3.055 V
on its default solver and 3.3026 V on KLU for the reproducer's 3.3 V, and a
patch of this size, for 14 device types and KLU alone, is unlikely to be taken).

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

**ngspice's front end keeps a real written as a whole number outside int's range
a real on every platform (`third_party/ngspice/numparse_int_range.patch`).**
`ft_numparse` (`src/frontend/parser/numparse.c`) tells an integer by
`(double) (int) val == val`, and `cp_setparse` (`src/frontend/variable.c`)
stores a number that passes as an int. C leaves `(int)` of a value undefined
where its truncation is outside int's range. Clang on arm64 folds the test to
"`val` is integral" and the conversion saturates, so on a Mac
`.options rshunt=1e12`, `option rshunt=1T` and `set foo=1e12` gave 2147483647:
`rshunt` shunted every node by 2.1 GΩ, not 1 TΩ, with no message. On x86-64 the
conversion gives INT_MIN, the test fails and the value stays a real, by
accident: an x86-64 build with SSE4.1 (`-march=x86-64-v2`) folds the test as
arm64 does. The patch tests the range before converting and changes nothing
else, so `ft_numparse` gives every input the answer that baseline x86-64 gave
it: x86-64's results are unchanged, and arm64 tells an integer as x86-64 does.
Ledare's own decks set no such value; a deck or bench command written by hand
can. `numparse_int_range_test` fails without the patch on arm64. *Limits:* the
patch makes arm64 do with a whole number outside int's range what baseline
x86-64 always did, and that is not always right, since such a number now reaches
as a real every reader that on arm64 got the int 2147483647. A flag option takes
no real, so `option klu=3e9`, which chose KLU on arm64, is refused there too
("bad type given for option klu") and leaves SPARSE. A reader that asks for a
string gets the real printed by an unbounded `sprintf("%f")` (`cp_getvar`),
which a real of some 1e22 or more writes past the 30 bytes that SVG's colour
reader gives it (`set color0=1e30` before an SVG `hardcopy`). A list's reader
that takes its elements for ints (`svg_intopts`, XSPICE's auto-bridge limit)
misreads or ignores one. No such value is a setting that means anything, these
are upstream's on x86-64 today, and a patch that kept arm64's saturated int for
them would have to keep it for `rshunt` as well, since `ft_numparse` does not
know its reader. Besides, a real that is read where an int is wanted is
converted unchecked as before, and outside int's range the two platforms still
differ, baseline x86-64 giving INT_MIN and arm64 the nearest end of the range.
That is so of an integer option of the simulator given a real (`if_option` in
`src/frontend/spiceif.c` and `INPgetValue`, both `(int) floor(x + 0.5)`, so from
2147483647.5 up: `.options itl1=1e12` is INT_MIN on one and 2147483647 on the
other), of a variable that its reader asks for as an int (`cp_getvar`'s
coercion, as XSPICE's `xtrtol`, and `set history`, in `variable.c`), and of the
precisions that format output (`numdgt`, `measureprec` and `rawfileprec` in
`options.c`). No such value is a setting that means anything, so they are left
to upstream. *Rejected:* changing `klu_refine_test`'s `rshunt` to a value below
2^31 (it would hide a wrong simulation that users can write); building ngspice
with `-ffp-contract=off` (contraction is not the cause here, and the
no-contraction build still read `rshunt=1e12` as 2147483647); giving those other
conversions INT_MIN on every platform, as x86-64 gives (a first form of the
patch did so for `cp_getvar` and `set history`: it took nothing from x86-64, but
on arm64 `set xtrtol=3e9`, which had run with 2147483647, then stopped a
transient analysis at a negative timestep); saturating them on every platform
(it would change what x86-64 does with them, for no setting that is meant).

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
`Noise` analysis simulates in its own session without changing the merging.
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
where the metered copy is made (em_plan.rs's `metered_transient`, which plans
the electromigration pool for both electromigration and hot carriers): an
activity's period holds its timing and no transient (`Period`), so no request
for a metered transient names another solver, and none is changed after it is
made. SPARSE is selected whenever at least one 0 V meter source was inserted
(`has_meters`); when no 0 V meter source was inserted — notably a layout-less
target's circuit-only pool (`--circuit-only`, `Metering::ResistorsOnly`;
signoff.md, "A layout-less target's circuit-only electromigration pool meters
only PDK resistors ...") with no PDK resistors — `Tran.solver` stays at the
deck's default, KLU. The compiler selects SPARSE after the transient's other
options and restores KLU after the transient (`option sparse`, `tran ...`,
`option klu`), as it does of a `Noise`, and the operating point kept after a
request's last analysis solves on that analysis's solver (the entry "Every
simulation keeps an operating point ..."), so on SPARSE after such a transient,
restoring KLU after itself. The deck still says `.options klu`, and a transient
that names no solver has the lines that it had: the measurement API's `Tran` has
no such field, so no spec pool's request changes, and every electromigration and
hot carrier pool's activities simulate again.

A look's metered transient solves on SPARSE too (proposals/done/looks.md, step
15; netlists_and_simulation.md, "A look's meter of a device's terminal is a 0 V
source ..."): the compile program sets `Tran.solver` of each transient of a
simulation that meters a look's terminals (`Simulation.meters`; adapt.rs,
`simulation_of`), as the measurement API's `Tran` names no solver, and the
operating point kept after it follows the rule above; a metered simulation's
operating points, DC sweeps, AC and noise analyses keep their solvers. A net
whose every terminal is metered joins meters alone, and a look's meters cover
every pin of a net of few terminals, as the NAND's `mid`, between its two NMOS
in series, which a look of their drain and source meters alone: its meters'
currents summed to exactly 0 there on SPARSE (ledare/tests/look_test,
`metered_test`), and a MOSFET's, a PDK resistor's and a PDK capacitor's
terminals' to within 1.4e-16 A of currents up to 7.6e-4 A in a transient, an AC
and a DC analysis on both PDKs (acceptance_e2e_test.rs). A look meters an
extracted netlist, where SPARSE is the dearer: the resistor preamplifier's
extracted `recovery` transient on sky130A, metered at its tail source's 16
fingers, took 2.13 s on SPARSE where the same transient unmetered took 1.72 s on
KLU, each the kernel's alone, the least of three (2026-12-11). Whether KLU, with
the refactorization's growth patched below, would do for a look's metered
transient is a question for later, should that time call for it. *Rejected:* KLU
for a look's metered transient (the metered nets that KLU's pivoting left up to
59 nA from zero below are what a look's meters make; a look's figures of a
metered transient are its type's, which read the plot); SPARSE for every
analysis of a metered deck (an operating point, a DC sweep and an AC analysis
solve no transient's refactorization, and the meters' sums held on KLU in them,
to within 4.4e-18 A in the DC sweeps and 3.3e-19 A in the AC analyses of
acceptance_e2e_test.rs).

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
V. Of a block with a layout, a metered testbench holds its extraction's wiring
since 2026-12 (signoff.md, "Sign-off simulates the netlist that a target's spec
check simulates after layout ..."). An ordinary transient of an extraction can
take SPARSE twice KLU's time or more (below), but of the metered extractions
that were compared KLU gave the same results in no reliably shorter time, so
they stay on SPARSE. ngspice gives KLU its `pivrel`, 1e-3, as its pivot
tolerance (klusmp.c's `SMPreorder`), by which KLU keeps a diagonal entry as its
pivot where it is a thousandth of its column's largest, and it factors again on
that order through the transient (`klu_refactor`, which chooses no pivot);
beside a terminal's node's own conductance its column holds the source's 1. With
`pivrel` at 0.1 or at 1 KLU left under 2e-14 A and under 2e-17 A at those nets,
so the pivots that the tolerance admits are what leaves the currents.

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
pivots grow (`klu_rgrowth`; rejected then because no other deck had shown the
defect, and adopted on 2026-12-08 below once `fd_ota`'s extracted transients
showed it — metered transients stay on SPARSE, which also solves their operating
points without gmin stepping); a wider `KCL_TOLERANCE`, or an exception that
states the imbalance (the balance found the simulator's error, of 1 % of a net's
current, which either would pass on to every figure read of the transient); a
period that holds its transient, whose solver `metered_transient` sets on its
copy (the period's request names no solver and its simulation's names SPARSE,
which the function's comment said and the request that a reader of the period
has didn't); a refusal of a metered transient that doesn't name SPARSE, by the
deck compiler (its fixture is one like any other, whose netlist sign-off has
joined the sources into already: their names are generated, but nothing of the
request states that its testbench is a metered copy; and KLU fails some such
transients and not others, so the compiler has none to refuse as one that can't
hold: at 5 of the block's 15 conditions what KLU left was within the check's
balance) or by `metered_transient` (`period` alone makes what it would refuse,
so it would guard a state that the period's type leaves out).

**KLU's block triangular form matches a circuit matrix's columns as an MNA
preorder does, by a structural heuristic, before it searches any augmenting
path, so that on the decks measured the order of a netlist's cards moves KLU's
ordering no more than AMD's own tie-breaking does
(`third_party/ngspice/klu_btf_mna_matching.patch`), by the user's decision of
2026-12-10 (frame fill proposal, step 23).** KLU orders a matrix by a block
triangular form (BTF) and AMD. BTF's maximum transversal matched columns in
equation order, each to the first free row of its column, and searched an
augmenting path depth first for a column that found none. A voltage source's
branch equation, a controlled voltage source's, and a node that only sources and
inductors touch have no diagonal entry: on `fd_ota`'s switched-capacitor bench,
five such nodes (`cm`, `diff`, `half`, `kickin`, `step`) took other sources'
branch rows, and those sources' branch columns found augmenting paths of 55 to
576 equations through the extracted supply and signal meshes, which matched 663
sky130A columns to a neighbour's row instead of their own diagonals. KLU then
pivoted on off-diagonal conductances (`klu_rgrowth` about `1e-6`) and the next
entry's patch factored anew at `Common->tol = 0.5`, three to four times the
non-zeros that AMD's ordering estimated. The paths follow the equations'
numbering, which follows the cards' order, so the non-zeros were a lottery:
shuffling the cards alone swung them 1.48–1.50 times on `gf180mcuD` and
1.40–1.67 times on `sky130A` across 7 orderings, and one layout's 1.72× slowdown
in step 21 was mostly that.

The patch matches first, in `btf_maxtrans`, as SPARSE's `spMNA_Preorder` does
for its own pivoting, by a heuristic that reads the pattern alone: each
zero-diagonal column with a free twin, a row `t` with entries at both `(t, c)`
and `(c, t)`, as a 2-cycle (usually a source's branch and its terminal, through
their ±1 incidences), the columns with exactly one free twin first, cascading
from a grounded source to a floating one stacked on it; then each other free
column with a diagonal entry with its diagonal; and only then augmenting paths,
for the columns still free, which may move a column matched so far to another
row (a current-feedback circuit needs it to), so the matching stays maximum when
the search runs to completion. It takes time and memory linear in the matrix's
entries. The entries that it examines for twins count toward BTF's work, and so
toward a caller's `maxwork`, while its diagonal matches, like BTF's own cheap
matches, don't; a pre-match that spends the limit stops pairing twins and
reports it as BTF's search does (KLU's default sets no limit). It doesn't know
which equations are branches, so a reverse entry can make other pairs look like
twins (a CCCS feeding a VCVS's current into the VCVS's control pin, or a
lossless transmission line's two branch equations, which it pairs with each
other), and where a column has more than one free twin, which it takes can still
follow the card order: its stability under card order is what was measured on
the decks below, not a property of every circuit. It adds and changes no matrix
entry, so every equation is the one that ngspice solved, `gshunt`, gmin
stepping, `.nodeset` and `.ic` act as in stock KLU, and only the matching can
move, and with it the order of independent blocks, the matching within each
block (AMD orders the block's permuted pattern plus its transpose), the pivots
and their rounding. Which equations form a block can move only where the matrix
is structurally singular: every maximum matching of a structurally nonsingular
matrix gives the same blocks (Dulmage–Mendelsohn). Under `set ngdebug`,
`SMPpreOrder` states how many columns the transversal put off their diagonal,
how many of those are outside a swap, which the test holds at 0, and BTF's work,
or, where the matching is incomplete, only the structural rank and the work.

- *`fd_ota`* (main of 2026-12-09 with PR #370's left-to-right layout; child CPU,
  one process, the unpatched binary interleaved in both orders): on `gf180mcuD`,
  7 orderings of 2 decks hold 14.3k–14.5k non-zeros (1.018×) against
  25.7k–38.7k, none escalating where all did, and 4 full 225 ns transients take
  8.6 s against 13.3 s (0.64×); on `sky130A`, 7 orderings of 2 decks hold
  77.5k–79.4k (1.019×) against 229k–382k, none escalating where all did, and 4
  full transients take 53.2 s against 248.9 s (0.21×; factor time 21 s against
  206 s). SPARSE held 9.4k and 49.4k on step 21's decks. Results move by up to
  `5.7e-9 V`, 0.001 of ngspice's tolerance (`reltol = 1e-3`, `vntol = 1 µV`).
- *Other decks*: of 102 sampled post-layout decks of every block (1–4 a pool),
  94 are bit-identical, and the 8 that move are `fd_ota`'s. Of the step 15 and
  step 20 pivot-growth decks, all 10 `strongarm_four_tracks` `sky130A`
  post-layout decks are bit-identical, and 12 pre-layout `fd_ota`
  `switched_capacitor_step` decks move by up to `6.1e-10 V`, two `sky130A`
  escalations to `0.5` gone. Across the 102 decks, pivot-growth trips fall from
  11 decks (8 escalating, all `fd_ota`) to 3 (none escalating). Of every block's
  121 spec reports, before and after layout, 115 are byte-identical, and the 6
  that move (`fd_ota` before layout, and `ota_low_offset`'s four gradient
  reports) move by at most 3e-8 of a limit, no pass or fail changed. Healthy
  decks keep their non-zeros in every card ordering (0.8–3.2 % apart across 7,
  AMD's own tie-breaking) and their CPU within noise.
- *Its test*, `//third_party/ngspice:klu_btf_mna_matching_test`, fails without
  the patch: it requires every transient to complete and holds the transversal's
  columns outside swaps at 0. On an irregular RC mesh with `fd_ota`'s
  source-only nodes, in its own and eight shuffled card orders, 20 columns are
  off their diagonal (its ten sources' swaps) and KLU's non-zeros stay within 2
  % (1,041–1,045; without the patch 17 to 57 columns outside swaps and
  1,220–1,679 non-zeros, six orderings escalating). On a floating VCVS stacked
  on a grounded source, whose control pin a 20 by 20 mesh reaches from its other
  terminal, numbering either terminal first gives the same non-zeros across
  shuffles (without the patch, numbering `a` first took 8,183–21,044 against
  7,244–7,926, and 384 columns outside swaps). A `.nodeset` and `gshunt` on a
  node that only a source touches act as in stock KLU. A reference source in
  parallel with a VCVS whose current a CCCS feeds back solves, which it can only
  where augmenting paths move columns that the pre-match matched (with the
  pre-match's columns locked it is singular). A rank-deficient deck states its
  structural rank. Eight times an array of floating current probes, each a
  branch with two twins, takes at most 10 times BTF's work, a count of the
  entries examined that other processes' load doesn't move, where the analysis
  time it first measured did: 8.0 times with the patch; the patch's first,
  quadratic pre-match, which rescanned every remaining candidate for each pair
  it accepted, counted alike, took 63.9 times, and 1.12 s of user CPU on a
  20,000-cell array against 0.19 s without the patch, where the patch now takes
  0.20 s. And `btf_maxtrans` at work limits that no deck can set
  (`klu_btf_mna_matching_unit_test.c`) reports a limit that the pre-match spent
  (the pre-match's previous version, which matched on past the limit, failed
  it).

*Rejected:* giving every node equation a diagonal entry in `CKTsetup` (PR #390's
first version: it fixed `fd_ota`, bit-identically to this patch on its 20 decks,
but it rested on the claim that a transversal of a matrix whose nodes all have
diagonals only swaps sources with their terminals, which the floating VCVS above
disproves, as every node of it already has a diagonal and the search still ran
through the mesh; and it mutated the matrix, so that `gshunt` and the diagonal
gmin of gmin stepping reached nodes that only sources touch, a `.nodeset` or
`.ic` on such a node took effect where KLU refused it, and at DC an inductor's
terminal and branch matched their zero diagonals rather than their ±1 twins); a
0 F capacitor that Ledare's netlister writes on each node without a diagonal
(the same matrix as that version, with the same flaw, and Ledare would encode
which of ngspice's elements stamp a diagonal); KLU without BTF
(`Common->btf = 0`, a one-line patch with the same `fd_ota` gains, 14.5k–14.8k
and 77.8k–79.7k non-zeros at 0.64× and 0.22× the CPU, and no trips on the step
15 and step 20 decks, but every KLU deck moves, 3 of the 102 bit-identical, up
to `8.5e-6 V`, with up to 30 % more non-zeros on small healthy decks); a
canonical or fill-friendly card order that Ledare writes (stable by
construction, but the transversal's paths stayed a draw: a sorted order happened
to keep them short, and reverse Cuthill–McKee lengthened one to 1,402 equations,
47.7k and 284k–299k non-zeros, every ordering escalating); COLAMD (205k–238k
non-zeros on a `sky130A` `fd_ota` matrix against AMD's 75k); analysing twice and
keeping the smaller estimate (the defect is numeric: BTF's estimate of 103k hid
a 391k factor); AMD's dense-row and aggressive-absorption settings (not tried:
AMD's own spread across orderings is 1–3 %, and the transversal is the cause);
and tightening step 21's coupling-centre tie tolerance (frame fill, PR #383,
which moves capacitance's placement and leaves the lottery). *Limits:* it is a
heuristic on the pattern, so twins can be pairs other than a source's branch and
its terminal, and card order can still choose among a column's twins; a
zero-diagonal column left without a free twin still gets an augmenting path,
which the statement under `ngdebug` counts; where a caller sets `maxwork`, the
pre-match's work can use up the limit and leave columns that `maxtrans` alone
would have matched, though BTF then reports the limit reached; SPARSE is
unchanged, and CIDER isn't built; not reported upstream.

**ngspice's KLU interface checks reciprocal pivot growth after each
refactorization outside an active `klu_refine` DC solve and factors anew with
fresh pivoting where pivots grow
(`third_party/ngspice/klu_refactor_rgrowth.patch`).** The metered-transient
entry ("An activity's metered transient solves on SPARSE, ...") kept this patch
open should an ordinary compiled deck show KLU pivot growth. On 2026-12-08
`blocks/fd_ota`'s left-to-right post-layout specs
(`//blocks/fd_ota:fd_ota_{gf180mcuD,sky130A}_postlayout` on WIP branch
`origin/t3/fd-ota-left-to-right` at `4601befdd`, 900 compiled transients per PDK
with `tran 5e-11 2.25e-07 0 5e-11` and
`.options klu klu_refine=apply klu_refine_kcl=on`) showed it on both PDKs, and
the user chose to carry the patch (frame fill proposal, step 15):

- *`gf180mcuD`* (800 equations; 719 extracted R from 0.153 Ω to 493 kΩ; 526 C;
  138 X): on unpatched KLU, 2 ns took 24.27 s (102,839 iterations, 2,759
  timepoints, 688 rejected) and the full 225 ns about 1,527–1,774 s across all 6
  decks tested, against 3.15 s on SPARSE. Calling `klu_factor` anew at stock
  `pivrel = 1e-3` still kept the bad diagonal pivots (`klu_rgrowth = 1.1e-6`),
  while escalating `Common->tol` to `0.1` restored `klu_rgrowth ≈ 0.06`
  (`max_lunz = 24,158`). With the patch, 6 corners (`sf 27 °C 3.3 V`,
  `ff 27 °C 3.63 V`, `typical 125 °C 3.63 V`, `fs 125 °C 3.63 V`,
  `ss 27 °C 3.63 V`, `ss -40 °C 3.63 V`) solve the full 225 ns in 2.97–3.30 s
  (SPARSE 3.21–3.35 s), taking 1 trip per deck (at `tol = 0.1`, never `0.5` or
  `1.0`) and agreeing with SPARSE within `6.20e-8 V` and `4.11e-11 A`.

- *`sky130A`* (6,625 equations; 15,046 extracted R from 0.002 Ω to 220 GΩ; 2,986
  C; 335 X): on unpatched KLU, all 6 corners tested aborted at
  `t ≈ 3e-19–2.3e-17 s` (`Timestep too small`, `klu_rgrowth` falling to
  `2.6e-43–1.2e-86`; still aborting without `klu_refine`). Fresh `klu_factor` at
  `1e-3` gave `rgrowth ≈ 3.4e-6–4.1e-6` and at `0.1` gave `5.05e-3` (still
  stalling at `7.4 ps`), while `0.5` raised `rgrowth` to `0.365`
  (`max_lunz ≈ 1.11 M`). Even after that first `0.5` factor, ramping `dt` toward
  `5e-11` dropped `rgrowth` 283× from `0.365` to `1.29e-3` (still above `1e-4`),
  which stalled the `tt -40 °C` and `ss` corners under an absolute `1e-4` floor
  alone; the 100× relative drop check triggers a second fresh factor back to
  `0.365`. With the patch, 6/6 corners (`sf_ll 27 °C 1.8 V`,
  `ff_lh 27 °C 1.62 V`, `tt -40 °C 1.8 V`, `ss 27 °C 1.95 V`,
  `fs_hh -40 °C 1.8 V`, `sf_hl 27 °C 1.62 V`) solve 2 ns cleanly in 13.02–17.90
  s wall (3.88–4.39 s transient, 49 timepoints, 98–99 iterations, 2 trips each
  at `tol = 0.5`) against SPARSE's 8.39–10.05 s wall (0.61–0.80 s transient, 96
  iterations), agreeing with SPARSE within `1.33e-6 V` and `4.98e-11 A`. On the
  full 225 ns transient (`sf_ll 27 °C 1.8 V`), the patched KLU finishes in
  424.60 s wall (409.92 s transient, 4,520 timepoints, 9,101 iterations, 2 trips
  over 9,099 checked refactorizations, `max_lunz = 1,105,505`), agreeing with
  SPARSE (79.87 s wall / 69.72 s transient, 4,520 timepoints, 9,081 iterations)
  within `1.23e-6 V` (`v(diff)`) and `4.80e-11 A`. Without `klu_refine`, the
  same deck's 2 ns run finishes in 37.71 s (52 trips). On `fd_ota` AC decks
  (`gf180mcuD` 3.34 s vs 2.31 s, `sky130A` 55.67 s vs 88.08 s), the patch takes
  0 trips and matches SPARSE within `3.70e-6` and `8.46e-5`.

- *`sky130A` smaller extracted netlists and `gf180mcuD` fill-in trade-off (step
  16 / step 20):* under Magic's `extresist prune 1e-3` with tap resistance 0
  (`3,669` equations, resistors from `0.002 Ω` to `788 kΩ`) and `prune 1e-4`
  with tap resistance 0 (`3,701` equations), the dense `ibias` and `vdd` meshes
  fail `rgrowth` at `tol = 1e-3` (`1.5e-6`–`1.7e-4`) and previously stopped at
  `tol = 0.1` by marginally clearing `1e-2` (`rgrowth = 1.5e-2`–`3.8e-2`).
  Because `klu_rgrowth` bounds growth in `U` while `tol = 0.1` still permits `L`
  multipliers up to `1/tol = 10` (5× looser than `0.5`), the marginally accurate
  solves drove Newton to 2–6.6× SPARSE's iteration count (`16,955`–`60,022`
  iterations, up to `356` rejected timepoints) and timed out
  `fs_hl -40 °C 1.62 V` (`prune1e-3_tap0`) past 900 s. Dropping `0.1` so the
  ladder steps straight to `{0.5, 1.0}` raises `rgrowth` to `0.32`–`0.61` in 4
  `klu_factor` evaluations per deck — against 5 on step 15's original ladder
  (measured on `sky130A` `tt` `prune1e-3_tap0`, where `SMPreorder` stopped at
  `0.1` and `SMPluFac` escalated `1e-3 -> 0.1 -> 0.5`) and against 7 under
  alternatives (b) and (c1) (which reject `0.1` on all three trips). Across all
  four corners (`fs_hl -40 °C 1.62 V`, `sf_ll 27 °C 1.8 V`,
  `ss_ll 125 °C 1.62 V`, `tt 27 °C 1.8 V`) full 225 ns `prune1e-3_tap0` solves
  in 45.4–49.1 s (faster than SPARSE's 49.3–95.8 s) with exact SPARSE iteration
  counts (`9,045`–`9,087`, 0 rejected) and `<= 4.98e-8 V` / `<= 1.72e-12 A`
  difference against SPARSE, and `prune1e-4_tap0` solves in 68.6–80.0 s (down
  from 86.3–486.0 s) with exact SPARSE iterations (0 rejected) and
  `<= 5.22e-8 V` against SPARSE. The trade-off is higher LU fill-in on some
  extracted decks that previously completed at `tol = 0.1`, offset by fewer
  Newton iterations: across six cached extracted `gf180mcuD` `fd_ota` decks (800
  equations) that complete with both ladders, factors at `0.5` hold 22–27 % more
  non-zeros than at `0.1` (in a replay of the `ff` deck, total non-zeros rose
  from `24,158` to `29,909` while Newton iterations fell from `10,768` to
  `9,038` and total analysis time stayed ~`4.72 s`); on `sky130A` `ss_ll`
  `prune1e-3_tap0`, total non-zeros rose from `194,012` to `239,736` while
  iterations fell from `16,955` to `9,065` and wall time dropped from `130.7 s`
  to `46.3 s`; on `sf_ll` `prune1e-3_tap0` (`284,721` to `237,814`) and `fs_hl`
  `prune1e-4_tap0` (`330,020` to `314,464`) total non-zeros dropped; and on `tt`
  `prune1e-3_tap0` (`235,486`) and pre-layout `fd_ota`, fill-in stayed
  unchanged.

*Mechanism and chosen thresholds (`src/include/ngspice/klu.h`,
`src/include/ngspice/smpdefs.h`, `src/maths/KLU/klusmp.c`,
`src/maths/sparse/spsmp.c`, `src/maths/ni/niiter.c`,
`src/spicelib/analysis/tfanal.c`):* outside an active `klu_refine` real DC solve
(`KLUskipRgrowth == 0`, set from `CKTkluRefineActive` in `niiter.c`),
`SMPreorder` initializes `KLUrgrowthFloor` to `max(1e-4, 1e-2 * rg_initial)`
(escalating immediately if `rg_initial < 1e-4` or the diagnostic fails; `1e-4`
when skipped), and `SMPluFac` checks `klu_rgrowth` against `KLUrgrowthFloor`
after each successful `klu_refactor`. Diagnostic failures and non-finite or
non-positive `rgrowth` values are kept distinct from positive measured growth
and never lower `KLUrgrowthFloor` to `0.0`. When `rgrowth` falls below
`KLUrgrowthFloor` (or the diagnostic fails), `klu_escalate_factor` allocates
each candidate `klu_factor` before freeing the previous `KLUmatrixNumeric` so an
allocation failure (`KLU_OUT_OF_MEMORY` -> `E_NOMEM`) or singular replacement
(`KLU_SINGULAR` -> `E_SINGULAR`) never leaves `KLUmatrixNumeric` null (and
`NIiter` sets `NISHOULDREORDER` on KLU `SMPluFac` errors), retains the highest
measured `rgrowth` across `saved_tol` and `{0.5, 1.0}` (skipping rungs
`<= saved_tol`) until `rgrowth >= 1e-2` or the ladder is exhausted, and always
restores `Common->tol` (including on error paths). If no valid positive
`rgrowth` is obtained, `SMPluFac`/`SMPreorder` returns `E_BADMATRIX`. If the
ladder is exhausted with severe growth still present (`0 < rg_post < 1e-4`),
`KLUrgrowthFloor` is lowered to `max(DBL_MIN, 1e-2 * rg_post)` (preventing
per-iteration thrashing while staying strictly positive) and
`KLUrgrowthCheckResidual` arms a power-of-two row-normalized componentwise
residual check in `SMPsolve` (`|Ax - b|_i <= 1e-6 * (|A||x| + |b|)_i`, overflow-
and underflow-safe even where `long double` is binary64 as on Apple arm64, kept
armed on later refactors whose `rgrowth` remains `< 1e-4`). `SMPsolve` returns
its status (`0`, `E_SINGULAR`, `E_NOMEM`, or `E_BADMATRIX`) before modifying
`RHS` for any rejected non-empty KLU solve or failed residual check (preserving
empty-matrix and pure-digital XSPICE empty-circuit success, and leaving global
`errMsg` untouched) to every real-solve caller compiled under KLU (`NIiter` and
both `SMPsolve` call sites in `TFanal`, plus `TFanal`'s `CKTop`). ngspice's
`CKTop` and `DCtran` retry/fallback drivers and SPARSE's failure handling are
left unchanged; preserving the underlying KLU failure cause through
`CKTop`/`DCtran` retry exhaustion is left for a separate future patch. The
`1e-4` absolute floor sits well below the minimum transient `klu_rgrowth`
observed across the 9 existing post-layout blocks checked (`>= 1.24e-3`, 0
trips; even if a rare corner dips toward the `1.9e-6` transient floor seen in
the 2026-12-06 9,090-request survey above, re-pivoting once is safe and catches
pivot collapse before stalling); the 100× relative drop (`1e-2 * rg`) catches
`sky130A`'s mid-ramp collapse (`0.365` to `1.29e-3`); the `{0.5, 1.0}` ladder
targeting `1e-2` preserves fresh pivoting at stock `saved_tol = 1e-3` where that
reaches `>= 1e-2`, skips the marginal `0.1` rung straight to `0.5` where stock
tolerance fails (avoiding marginal `tol = 0.1` Newton stalls and wasted
`klu_factor(0.1)` evaluations on trips that need `0.5`), and falls back to
strict partial pivoting (`1.0`) if needed; and skipping while
`CKTkluRefineActive == 1` preserves bit-identity during DC dynamic gmin stepping
(where the 2026-12-06 survey logged `rgrowth < 1e-9` in 723 of 7,680 sessions,
including `miller_ota` at `1e-9` and `folded_cascode` at `2.2e-13`; the bypass
relies on `klu_refine`'s best-effort double-double GMRES and `klu_refine_kcl=on`
in Ledare's decks to catch unconverged nonlinear residuals rather than
guaranteeing accuracy for every bare `klu_refine=apply` solve) and keeps
`fd_ota` `sky130A`'s `tranop` and trailing `op` fast (~3.4 s instead of ~38 s),
while still protecting unrefined DC solves.

*Effect on existing blocks and tests:* across 60 extracted post-layout decks
from 9 existing blocks (13 block–PDK pairs: `miller_ota`, `mirror_bank`,
`buck_stage`, `folded_cascode`, `strongarm`, `ota`, `ota_low_offset`,
`double_tail`, `current_dac`; 327,429 checked `klu_refactor` calls), the
threshold tripped 0 times and every `.raw` output was bit-identical to unpatched
ngspice. Re-running the full Bazel post-layout specs
`//blocks/miller_ota:miller_ota_sky130A_postlayout`,
`//blocks/miller_ota:miller_ota_gf180mcuD_postlayout`, and
`//blocks/mirror_bank:mirror_bank_sky130A_postlayout` (749 re-executed
simulation actions) produced byte-for-byte identical
`*_postlayout_report_0.txtpb` reports (and cache-hit downstream report actions,
confirming bit-identical waveforms and sessions across all 749 runs). On the
full repository merge-train run (9,465 re-executed simulations across all
blocks), every simulation pool stayed bit-identical except three transient pools
where the threshold tripped benignly (zero residual checks or rejections, zero
pass/fail changes, same timepoints as stock KLU and SPARSE): pre-layout `fd_ota`
`switched_capacitor_step` transients on `gf180mcuD` (tripped at
`rgrowth = 1.1e-5`–`4.0e-5 < 1e-4`, restored to `4.3e-2`–`6.0e-2` at stock
`tol = 1e-3`; report deltas `<= 1.7e-10` relative across 288 measurements, 0
changes in `operating_point`/`amplifier_offset`/`open_loop_response`) and
`sky130A` (tripped at `rgrowth = 3.3e-5`–`1.0e-4`, restored to `1.0` at
`tol = 0.1`; report deltas `<= 3.2e-9` relative across 570 measurements), and
`strongarm_four_tracks` `sky130A` post-layout transients (93/160 requests
tripped on the 100× relative floor below `1e-2` down to `4.7e-4`, restored to
`1.0` at stock `tol = 1e-3`; `test_systematic_offset`/`decision_threshold`
stayed bit-identical and `test_decisions`/`comparator_cycles` moved by
`<= 9.9e-9` relative across 52 measurements). In
`//ledare/spec/measurements/framework:switch_ngspice_transient_test`, the patch
also fixed the stock-KLU VCVS and conductance switch transient failures (all
forms now complete in 25,082 time points). Alternating user+sys CPU overhead on
healthy extracted transients measured +3.44 % on `miller_ota` `sky130A` (4
decks: 15.57 s to 16.10 s) and +2.35 % on `folded_cascode` `gf180mcuD` (4 decks:
11.12 s to 11.38 s). `//third_party/ngspice:klu_refactor_rgrowth_test` (with
direct SMP/KLU unit tests in
`third_party/ngspice/klu_refactor_rgrowth_unit_test.c` in both native and
`-mlong-double-64` binary64 variants, and the standalone reproducer
`third_party/ngspice/klu_refactor_rgrowth_repro.cir`) regresses exact ladder
rung traces and immediate `Common->tol` restoration, `KLU_OUT_OF_MEMORY` fault
injection preserving `KLUmatrixNumeric` and returning `E_NOMEM`, singular
replacement factorization inside `klu_refactor_check_rgrowth`, false/`NaN`
`klu_rgrowth` diagnostic fault injection vs zero-growth floor invariants,
`6e307`/`1e-305` row-normalized residual scaling, global `errMsg` non-mutation
across calls, rejected non-empty `klu_solve` error returns before touching `RHS`
vs empty-matrix and pure-digital XSPICE success, equal-pivot exhausted-ladder OP
and transient rejection (`N = 56, eps = 1.0` vs `N = 26, eps = 1.0`), `.tf`
rejection across `CKTop` and both `SMPsolve` sites, the standalone reproducer
against SPARSE, decaying-diagonal recovery at stock `pivrel`, static and
step-jump Wilkinson escalations across `{0.5, 1.0}` (including skipping `0.1`
and explicit `pivrel`), unrefined DC protection and `klu_refine` DC isolation,
and healthy RC parity. Under step 20's `{0.5, 1.0}` ladder relative to step 15's
`{0.1, 0.5, 1.0}` ladder: the 60-deck non-tripping post-layout sample stays
60/60 bit-identical; `strongarm_four_tracks` `sky130A` post-layout stays 160/160
bit-identical (`//blocks/strongarm:strongarm_four_tracks_sky130A_postlayout`
cache-hit against step 15, since all 93 trips stop at `tol = 1e-3` with
`rgrowth >= 0.9991`, `lunz = 7,615`–`7,921` unchanged);
`klu_refactor_rgrowth_repro.cir` stays digit-for-digit identical (`62` rows,
`lunz = 59` unchanged, 4 `klu_factor` evaluations instead of 5); and on
pre-layout `fd_ota` (both `//blocks/fd_ota:fd_ota_gf180mcuD` and
`//blocks/fd_ota:fd_ota_sky130A` passing with zero pass/fail changes), only the
subset of `switched_capacitor_step` transients that previously stopped at
`tol = 0.1` moves to `0.5` (3/40 in the first-40 `gf180mcuD` sample with
`max|ΔV| = 7.56e-13 V` and `lunz = 174`–`177` unchanged; 8/40 in the first-40
`sky130A` sample with `max|ΔV| = 2.58e-11 V` and `lunz = 414`–`419` unchanged).

*Limits:* changing the simulator binary reruns every simulation on the merge
train. On `fd_ota` `sky130A`, `tol = 0.5` expanded LU fill-in to ~1.1 M
non-zeros and a full 225 ns transient took ~425 s (~5.3× SPARSE's 80 s, ~106
CPU-hours across 900 decks) on the unpruned extraction, a performance concern
that steps 16, 18, 20 and 23 of the frame fill proposal met: extraction's
pruning (signoff.md, "Extraction prunes weak parallel fill-in paths at 0.1 %
..."), a post-layout subset of `fd_ota`'s transients on `sky130A` (specs.md, "A
test may narrow its post-layout conditions or Monte Carlo sample count ..."),
the ladder without `0.1` (above), and the matching of the entry before this one,
after which four full `sky130A` transients took 53.2 s where they had taken
248.9 s. `klu_rgrowth` skips 1×1 singleton blocks (already caught by
`op_soundness.patch`'s non-finite check in `NIconvTest`), and complex
`SMPcLUfac` (AC/noise) is not checked.

*Rejected:* re-factoring at stock `pivrel = 1e-3` alone (keeps the bad diagonal
pivots on both `fd_ota` PDKs); keeping `0.1` in `{0.1, 0.5, 1.0}` with
`target = 1e-2` (traps `fd_ota` `sky130A` `prune1e-3_tap0` and `prune1e-4_tap0`
at marginal `rgrowth = 1.5e-2`–`3.8e-2`, stalling Newton 2–6.6× and timing out
`fs_hl` past 900 s; while `0.1` gives 22–27 % fewer non-zeros on extracted
`gf180mcuD` `fd_ota`, the higher Newton iteration count leaves total analysis
time about the same at ~`4.72 s`); raising `KLU_RGROWTH_FACTOR_TARGET` to `0.1`
across all trials including `saved_tol` (forces unnecessary escalation on decks
where fresh pivoting at stock `tol = 1e-3` recovers `0.01 <= rgrowth < 0.1` —
moving 12/15 tripping `fd_ota` `gf180mcuD` and 4/14 tripping `fd_ota` `sky130A`
pre-layout decks and inflating factor evaluations `18 -> 30` and `24 -> 28` —
while evaluating `klu_factor` 7 times vs 4 per `fd_ota` `sky130A` extracted deck
and still escalating extracted `gf180mcuD` `fd_ota` decks at `rgrowth ≈ 0.06` to
`0.5`); a two-tier target (`1e-2` on `saved_tol`, `0.1` on escalated rungs
`{0.1, 0.5, 1.0}`, which adds an asymmetric second target threshold, still
evaluates `klu_factor` 7 times vs 4 per `fd_ota` `sky130A` extracted deck, also
escalates extracted `gf180mcuD` `fd_ota` decks (`rgrowth ≈ 0.06 < 0.1`) to `0.5`
with the same fill-in, and leaves `tol = 0.1` with `|L_ij| <= 10` in the ladder
as a trap for a future mesh landing slightly above `rgrowth = 0.1`);
convergence-based escalation on rejected timepoints or Newton iteration counts
(`sf_ll` and `ss_ll` `prune1e-3_tap0` took `16,955`–`20,010` iterations with
zero rejected timepoints so a rejection trigger misses them, while a low
per-step iteration trigger would false-trigger on healthy switching transients
and couple `NIiter`/`DCtran` into `klusmp.c`); an absolute `1e-4` floor without
the 100× relative drop check (stalls `fd_ota` `sky130A` `tt -40 °C` and `ss`
when `rgrowth` drops 283× from `0.365` to `1.29e-3`); `klu_rcond`
(`min|diag(U)|/max|diag(U)|`, which reflects circuit impedance range rather than
pivot growth and trips on healthy wide-dynamic-range circuits); raising `pivrel`
globally (penalizes every healthy extracted block's fill-in and runtime, as the
Miller OTA figures in the entry above show); checking `klu_rgrowth` while
`klu_refine` is active on DC solves (trips during dynamic gmin stepping,
breaking bit-identity on `miller_ota` and `folded_cascode` and slowing `fd_ota`
`sky130A` operating points ~10×).

**ngspice defers B-source parse-tree arithmetic range errors (`E_PARMVAL`)
during retryable Newton solves, discarding them on convergence and flushing them
on failure (`third_party/ngspice/ifeval_discarded_errors.patch`).** Ledare's
solver kernel rejects any session whose combined ngspice output holds an
`Error:` line (`reported_error` in `ledare/toolbox/ngspice/solver/lib.rs`). On
`sky130A`, the PDK's `res_high_po` behavioral body expression
`rbody * (1 + |V| vc1 + |V|^2 vc2 + |V|^3 vc3)` is unclamped; when plain Newton
takes a runaway first iterate from 0 V (as on `fd_ota`'s extracted `sky130A`
post-layout decks, where 50 of the first 71 decks failed in the solver kernel,
e.g. `04b52f10…` and `fd6c050f…` each printing 16
`Error: ... out of range for ^` / `pow` +
`in line b.xdut.x{53,282}.brhrpoly_0p35` lines), `PTeval`
(`src/spicelib/parser/ifeval.c`) and `ASRCload`
(`src/spicelib/devices/asrc/asrcload.c`) wrote `Error:` directly to `stderr`
even though `ASRCload` and `ASRCconvTest` return `E_BADPARM` (preventing
`NIiter` from ever accepting that iterate — `CKTload` aborts `NIiter`, and
`NIconvTest` forces `CKTnoncon != 0`) and ngspice then discarded the iterate,
converged via dynamic gmin stepping to the exact same operating point (within
`7e-10 V` of error-free solves), completed every analysis, and exited 0. Because
`PTeval` writes to `stderr` rather than `cp_err`, those lines even leaked out of
redirected capture solves (`op >& ledare_capture.log`).

The patch adds a tiny scoped deferral stack (`IFeval_defer_begin`,
`IFeval_defer_end`, `IFeval_defer_flush`, `IFeval_defer_reset`,
`IFeval_report_line`) backed by a fixed 2048-byte file-local static buffer in
`src/spicelib/parser/ifeval.c` (declared in `src/include/ngspice/inpptree.h`).
Retryable Newton solves bracket their retry loops — `NIiter` (`niiter.c`),
`CKTop` (`cktop.c`), `DCtran`'s per-timepoint retry loop (`dctran.c`),
`DCtrCurv`'s continuation `NIiter` + fallback `CKTop`/`EVTop` (`dctrcurv.c`),
and `EVTop`'s continuation `NIiter` + fallback `CKTop` (`evtop.c`) — discarding
buffered `E_PARMVAL` diagnostics whenever any deferred scope ends successfully
(`!failed`, at any nesting depth) and flushing any remaining error to `stderr`
(and honoring `ft_stricterror`) when failure reaches depth `0` (`CKTop` also
flushes explicitly via `IFeval_defer_end(1); IFeval_defer_flush();` before
`Error: The operating point could not be simulated successfully.` so nested
callers preserve stock message order without double-printing). Discarding on
inner-scope success ensures that an overflow from a recovered attempt — such as
`DCtran` overflowing on attempt 1, converging in `NIiter` after `dt /= 8`, and
later failing `CKTtrunc` LTE with `E_TIMESTEP`, or `DCtrCurv` + XSPICE `EVTop`
solving `CKTop` cleanly and later failing `max_op_alternations` — is dropped
rather than flushed alongside an unrelated later failure. The trade-off (chosen
explicitly) is that inside `CKTop`, if plain Newton overflows a B-source and one
gmin step then converges, that plain-Newton error is gone even if a later step
fails with `E_ITERLIM`. `CKTdoJob` (`cktdojob.c`) and `ft_sigintr_cleanup`
(`signal_handler.c`) call `IFeval_defer_reset()` so no signal `longjmp` can
leave deferral active across jobs. Non-iterative `MODETRANOP && MODEUIC` loads
(explicit `.ic` in `tran ... uic`), post-convergence `MODEINITSMSIG` `CKTload`
calls, `ASRCpzLoad`, `inp_evaluate_temper`, and internal parse-tree errors
(`E_PANIC`) are never deferred and print immediately as in stock. No numerical
computation, iteration sequence, or convergence decision changes (except that
`set strict_errorhandling` no longer aborts on a discarded iterate before
retries run).

*Measured (ngspice 47, Linux x86_64):*

- All `287 / 287` compiled `fd_ota_sky130A_postlayout` requests (`175` ordinary
  - `112` mismatch) pass Ledare's `solver/kernel` with `0` failures.
- Both named `fd_ota` decks (`04b52f10…` and `fd6c050f…`) drop from `16`
  `Error:` lines (failing `solver/kernel`) to `0` `Error:` lines (passing
  `solver/kernel` with `18/18` Arrow plots), with `9/9` `.show` files
  bit-identical as written and `18/18` `.raw` files byte-identical after
  stripping the run timestamp in their `Date:` header.
- Healthy extracted post-layout sample: `45 / 45` decks across `12` pools / `8`
  blocks on both PDKs (`voltage_divider`, `resistor_preamp`, `rc_lowpass`,
  `miller_ota`, `current_dac`, `folded_cascode`, `strongarm`, `buck_stage`,
  including all four `sky130A` `res_high_po` blocks) produce bit-identical
  `session.binpb`, `.arrow`, and `.show` files, byte-identical `.raw` files
  after stripping the run timestamp in their `Date:` header, byte-identical
  `stderr`, and identical non-progress `stdout`; all four full post-layout Bazel
  specs (`voltage_divider` on both PDKs, `rc_lowpass` and `resistor_preamp` on
  `sky130A`) cache-hit downstream against `main`.
- `//third_party/ngspice:ifeval_discarded_errors_test` (with standalone
  reproducer `third_party/ngspice/ifeval_discarded_errors_repro.cir`) regresses
  discarded-iterate suppression across `CKTop` (KLU and SPARSE 1.3, `pow`, `^`,
  unary `log`), `DCtran` timestep cutback, `DCtran` recovered overflow discarded
  before an unrelated `CKTtrunc` LTE `Timestep too small` failure, `DCtrCurv`
  fallback, XSPICE `EVTop` continuation, `op >& cap.log`, and
  `strict_errorhandling`, alongside preserved reporting on unrecoverable OP,
  stepping-disabled OP, transient, DC sweep, `tran ... uic` `.ic`, and job-time
  `inp_evaluate_temper` failures, long instance-name truncation marking
  (`... [truncated]`), and multi-analysis deferral balance.

*Limits:* changing the simulator binary reruns every simulation. The fixed
2048-byte buffer keeps only the latest `E_PARMVAL` message within a retry scope
(rather than replaying dozens of duplicate stepping retries on failure), clears
on any successful inner scope (so in `CKTop`, a plain-Newton B-source overflow
followed by a converging gmin step is discarded even if a later step fails with
`E_ITERLIM`), cuts any deferred diagnostic exceeding 2047 bytes cleanly with
`... [truncated]\n`, and uses file-local static state like `PTfudge_factor` and
`asrc_vals`, matching ngspice's single-threaded `ASRC` evaluator (`USE_OMP` is
off in this build).

*Rejected:* adding an exception in `solver/lib.rs`'s `reported_error` for
`out of range for pow` / `^` inside a completed analysis (weakens Ledare's rule
that every `Error:` line fails a session and could mask a real overflow in a
non-deferred evaluation such as `inp_evaluate_temper` where ngspice still
completes the analysis and exits 0); clamping SKY130's `res_high_po` polynomial
in Ledare's copy of the PDK models (modifies PDK device equations, risking
divergence from signoff models at large swings and fixing only one PDK's
resistor cell rather than ngspice's general discarded-iterate diagnostic bug).

**ngspice defines `HUGE` as `HUGE_VAL` (`+inf`) unconditionally on every
platform (`third_party/ngspice/huge_val.patch`).**
`src/include/ngspice/ngspice.h` includes `<math.h>` before
`#ifndef HUGE / #define HUGE HUGE_VAL`. On Linux (glibc with `-std=gnu11`),
`<math.h>` leaves `HUGE` undefined so `HUGE` becomes `HUGE_VAL` (`+inf`),
whereas on macOS `<math.h>` defines `#define HUGE MAXFLOAT` (`3.40282347e+38F`),
skipping the fallback. Because `PTeval` (`src/spicelib/parser/ifeval.c`) checks
`if (*res == HUGE)` while `<math.h>` functions (`pow`, `sinh`, `cosh`) return
`HUGE_VAL` on overflow, macOS builds silently failed to catch `pow`/`^`/`sinh`
overflows as `E_PARMVAL` (failing 13 of 16 subtests in
`//third_party/ngspice:ifeval_discarded_errors_test` on macOS) and falsely
rejected any finite B-source subexpression equal to `MAXFLOAT`. Every file in
ngspice that uses `HUGE` includes `ngspice/ngspice.h` before any use of `HUGE`,
so `#undef HUGE` before `#define HUGE HUGE_VAL` preserves Linux behavior and
makes macOS match Linux across all `HUGE` callers. Regressed by
`//third_party/ngspice:huge_val_test` and
`//third_party/ngspice:ifeval_discarded_errors_test`. *Rejected:* patching only
`ifeval.c` (leaves `ptfuncs.c`, `ckttrunc.c`, `cmath1.c`, and plotting sentinels
using `MAXFLOAT` on macOS instead of Linux's `HUGE_VAL`); passing
`-DHUGE=HUGE_VAL` in `COPTS` (overridden when macOS `<math.h>` defines `HUGE`
unconditionally).

## Compile program and solve program

**The deck compiler is the crate `sim_compile`, the ngspice simulator's, in the
toolbox (`ledare/toolbox/ngspice/compile`), and depends on nothing of
ledare/spec; the messages that it compiles, a plan's, a fixture's and a
condition's (compile.proto, package `ledare.sim`), and the probe walk (`probed`)
stay the framework's, in `ledare/sim/compile`; the measurement protocol's
envelope is ledare/spec/measurements'.** What to simulate, a fixture, a
condition and a plan, goes in, and a lowered request comes out, which the
compile program, its one user beside the toolbox's own tests, merges into the
stage's sessions ("The compile program compiles a stage's file of simulations,
..."); until step 6 the spec checks' deck compiler (`compile_rust`, the
extension `_compile`) and sign-off's Rust planners linked it, and no planner,
reader or Python of the framework does since. The messages moved with the crate
at step 4 (proposals/done/measurement_api.md, Decided 6), which changed no byte
on the wire, as protobuf's encoding holds field numbers, not packages, so no
request and no pool's identity. The crate is apart from the solver's kernel
(ledare/toolbox/ngspice/solver, session.proto), so that an edit of it reruns the
deck compilations and the planners, and no solver action unless a request
changes ("A solver action runs the kernel alone, ..."). Step 4.3a of
proposals/done/pdk_packages.md moved the crate from ledare/sim, with the compile
tool, its extensions (`_compile`, `_subcircuits` and the tests' `_netlister`)
and its tests, into the toolbox, as the ngspice simulator's compile program
(`PdkInfo.simulator.compile`; pdks_and_tools.md, "A PDK names its simulator:
..."). It kept compile.proto, cell_devices.proto and model_bins.proto, formats
that the framework reads, and the probe walk, which the runner, the views and
the symmetry calibration link and step 6 keeps Ledare's, in the framework. The
move reran every deck compilation, planner, merge, block under test, readings
action and reference netlist once, each to the bytes that it wrote, and no
simulation. The framework's symmetry calibration linked the crate through
`//ledare/signoff/measure:prepared_rust`, the dependency test's one exception,
until step 6, when the planners came to write simulations, which the compile
program compiles (pdks_and_tools.md, "Ledare's non-test code names no PDK or PDK
package, ..."); LVS's reference netlist links its writer of cards alone
(`//ledare/toolbox/ngspice/compile/writer`, the crate `spice_cards`), one
toolbox package depending on another, which takes a PDK's descriptor and cards'
facts and nothing of the simulator's configuration but whether it gives the
stress estimate's subcircuits, a flag that the deck compiler states, so that an
edit of the configuration reruns no LVS (`reference_netlist_closure_test` holds
the reference netlist's dependencies to that). *Rejected:* the messages kept in
protocol.proto (the compiler, and through it sign-off's planners, would depend
on the measurement protocol); the messages moved before the crate's place was
decided (two renames had it lived elsewhere); compile.proto and the probe walk
moved with the crate (the runner, the views and the conditions, framework code,
would each depend on the toolbox).

**The work that writes a session's deck from a plan is the deck compilation: its
program the deck compiler, its verb "compile", and what is new of it named so,
never "lowering".** The lowering is the layout's (docs/lowering.md; routing.md,
"The lowering"), the older and the documented meaning, so the simulation's step
takes another word, in the deck compiler's crate, programs, messages, rules and
actions' mnemonics (`sim_compile`, `ngspice_compile`, compile.proto,
`LedareCompile`), and an entry that says "lowered" in the simulation's sense
says "compiled" when it is next edited (the lead's words: "Would it be possible
to not call it 'lowering'? That is overloaded with the layout concept";
proposals/done/measurement_api.md, Decided 9). *Rejected:* keeping the word (two
meanings in one repository); renaming the Python's names at once (churn in code
that step 8 deleted).

**A solver action runs the kernel alone, a Rust program, which `kernel.execute`
runs too.** Every solver action runs the PDK simulator's solve program
(`PdkInfo.simulator.solve`, by default `//ledare/toolbox/ngspice:kernel`, an
alias of the toolbox's `//ledare/toolbox/ngspice/solver:kernel`;
pdks_and_tools.md, "A PDK names its simulator: ..."). Every solver action's key
holds the kernel's closure, and since sessions are keyed by their requests no
pool's or stage's path ("A solver session is keyed by its request, ..."), so a
change to any of it reruns every simulation of every block (about 28 CPU-hours
at commit 22a235d3c): the kernel's binary (ledare/toolbox/ngspice/solver,
`kernel`), by its path too, which links the code that buffa generates from
session.proto and from the simulator's request.proto, buffa, sha2, the
conversions of a plot's vectors, a listing and a read-back to Ledare's names
(`ngspice_convert`, which links `sim_label`), the writer of plots' Arrow files
(`waveforms_write`, ledare/sim/waveforms) and the 25 crates of `@arrow_crates`
that it links, and rules_rust's runfiles library, so that an edit of its Rust,
of the conversions, of the writer or of session.proto or request.proto, or an
upgrade of rustc, rules_rust, buffa, sha2 or arrow-rs, changes its bytes; and
ngspice, its launcher and its init file.
`//ledare/toolbox/ngspice:kernel_closure_test` pins the kernel's files and its
runfiles', by their paths, those of ngspice's repository each by name, so that
another of its files, as the card reader (`@ngspice//:cards`), fails it where it
enters the kernel's runfiles (what the binary links is in its bytes, not its
runfiles, so no test can list it). The kernel moved there from ledare/sim/solver
at proposals/done/pdk_packages.md's step 4.2, which reran every solver action
once, as its path and its runfiles' are in every key; a session's results are
the solver target's outputs (//ledare/sim/sessions:solve), which didn't move, so
they kept their paths, and their bytes: each of the 10,850 distinct sessions of
`//...` that the kernel solves ran again (37 minutes at 8 CPUs, on the x86
machine whose builds filled the cache, at commit bc0555843), and the 222,406
files under the solver target's outputs, 111,203 of them results, were byte for
byte those of the parent's build, while no reader of a result ran again. No
Python is in it, so that an upgrade of Python, rules_python, the protobuf wheel
or Python's runfiles library reruns no simulation, and a solver action neither
links an interpreter's runfiles nor starts one. A session's result is a
directory of its own (proposals/done/arrow_waveforms.md, "Results"): its
protobuf, `session.binpb`, the request's digest, its listings' devices and its
read-backs' records, which buffa encodes deterministically; and each plot's
Arrow file, its output's result's name, which the kernel writes a batch of
points at a time from ngspice's raw plot, holding the batch that it reads and
the batch that it writes, about two batches of 8 MiB of values and never a whole
plot. It writes a session's files, each under its final name, in a directory of
its own beside the session's, `.<pid>-<n>.writing`, which names no output and
whose mode is its own, and which, once made and before anything is written into
it, it checks by identity (device and inode) not to be the session's directory,
which it is where a filesystem folds case and the session's directory is named
`.<pid>-0.WRITING`: one that is it removes, as the empty directory that it made,
failing as the machine's (exit 4) where it can't, and takes the next number. A
name that is taken it passes over too, taking the next number, and leaves what
holds it as it is: where path mapping is off, a stopped run's directory, which
the removal of stale results spares, stays, and the system may give its
process's number to a later kernel, which would otherwise fail a valid build;
the kernel never removes nor writes into a directory that it didn't make. After
four tries it fails as the machine's (exit 4), in words that say whether every
name was taken, every one the session's directory, or some of each. Once every
file is written it renames that directory to the session's, by the one rename
that is atomic: onto a session's directory that is absent or an empty directory,
as Bazel makes the parent of an action's outputs. A session's directory that is
anything else, a directory with entries or a file, it refuses as its caller's
mistake before ngspice runs (exit 2, a `ValueError` of `kernel.solve`), and
touches nothing; it never replaces one, and each in-process caller gives it a
fresh directory of each session (`kernel.execute`'s, in the directory that
decode.py's `_owned` gives sessions.py's `simulated`, which data_run.py,
measured.py and testing.py call; and a test's own). So a session's directory,
where the kernel writes it, is absent, empty, or one run's whole outputs. A run
stopped before its rename leaves the directory that it wrote beside the
session's: a solver action's paths are mapped, which Bazel runs only in a
sandbox or remotely, so that it is the sandbox's, which Bazel discards, and an
action that fails leaves none of its outputs, their parent as Bazel made it,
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
path, one separator and its output's result's name, a basename ending with
`.arrow`, each once, and no other. Any other spelling, a trailing or doubled
separator, a `.` component, another directory or name, is a wrong command line
(exit 2), refused before ngspice runs, writing nothing, as are two of the
session's names equal ignoring ASCII case, for an early message. What holds
whatever names a filesystem takes for one is that it creates each file of the
session exclusively in the directory that it writes, which is new and its own: a
name found taken is one that the filesystem equates with another of the
session's, and the session fails as the machine's (exit 4, an `OSError` of
`kernel.execute`, which no cache keeps as the session's failure, as it is the
filesystem's where the kernel runs and not the request's), naming both,
publishing nothing. A flag given more than once is a wrong command line too
(exit 2), where the kernel took the last, except `--plot`, whose repeats are
checked as above, and `--env`, of which each name is given once. The kernel's
command line is an internal interface of two callers, the solver's action
(`_solve`) and the in-process callers' driver (ledare/sim/driver.rs), and what
the kernel promises of any command line is what it checks itself before it exits
0, not what follows from reasoning about every filesystem: a session's directory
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
inverter's two, and failed alike on six broken ones. `kernel.solve`, for
in-process callers (a call answered alone, data_run.py, the PDKs' conformance
and the tests, through `kernel.execute`, which compiles their batch with the
PDK's compile program first, each program run by the driver of the two,
ledare/sim/driver.rs), runs the same binary, the PDK's solve program that its
manifest names, and gives it its ngspice and environment and its deadline
(`--ngspice`, `--env`, `--timeout-s`), which a solver action's command line has
none of, and the files of a directory that its caller gives, which nothing else
writes and which the caller keeps as it is until it has decoded the session, as
the reader's map requires; past the deadline the kernel kills ngspice, which it
doesn't exec, as it validates and converts its plots after it, and returns at
the deadline, as Python's `subprocess.run` did, waiting for no process that
ngspice started (a deck's `shell` command) and that holds its pipes; and it
exits with a status of its own, which `solve` raises as `SimulationTimeout`,
which session_cache doesn't keep. Where the kernel's own I/O fails rather than
the session (a full disk, too many open files, no temporary directory), it exits
with another status of its own, which `solve` raises as `OSError`, as the Python
kernel raised it, which session_cache doesn't keep either, so that it isn't
raised to the run's other askers of the session as a failure of ngspice's is.
Beside the plots, it reads a text output, which a command's output sent there
writes, where it is UTF-8: a listing (`Output.LISTING`) into the result's
devices, by the request's devices, and a read-back (`Output.READ_BACK`) into its
records, held to what the request states (`ReadBack`, the crate
`ngspice_convert`); it writes the session's directory in the deck as `.`, where
ngspice runs, as ngspice lower-cases the path to which a command's output is
sent, so that under a temporary directory whose path had a capital letter the
file was lost without a word; and it fails a session whose ngspice printed,
outside what an analysis that it aborted and that the kernel records said from
its start to its outcome, and that analysis's `write`'s words that it found
nothing to write (next entry), a line that begins as ngspice 47's messages of an
error do: "error", in any case, then a colon and a space or the line's end, a
comma and a space, a spaced dash, a space and a parenthesis, a bracketed or
parenthesized name and a colon, or one or two spaces and a word (lib.rs,
`error_message`), or that ends with "no such command available in ngspice",
though ngspice exited 0 and wrote its outputs, as it does after most errors in a
`.control` script and for a deck that a `.title *ng_script` line makes a script,
which runs its `.control` lines on another circuit; a warning fails nothing, as
every session of GF180MCU's models prints one, nor a line of its tables of
nodes, as the initial transient solution's, which begins with a node's name,
"error" or "error_amp" as any other. Before the change none printed one: of the
pools' 11,226 requests, every distinct circuit of gf180mcuD's, 2,229, and 640 of
sky130A's 2,151 loaded, and the smallest request of each stage's directory, 444,
simulated whole. Before ngspice's exit status and its errors, it checks whether
ngspice didn't complete an analysis, which fails the session too (next entry).
Its build is reproducible, so that every machine's solver actions have one key:
its bytes name no path of the build's. What the rest of Ledare needs to know
about a session and the solver doesn't, such as its models, travels in its plan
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
proposals/done/pdk_packages.md, step 4 and its Acceptance).

**A session records an analysis that ngspice aborted of a failure of the solve
at its condition, a singular matrix (E_SINGULAR), an iteration limit (E_ITERLIM)
or a time step too small (E_TIMESTEP), and each that followed it in the same
reading of the circuit, in its result, by its plots and in ngspice's words, and
exits 0; it fails where ngspice aborted an analysis of any other error, didn't
start one, stated a start and no outcome, interrupted one or resumed one,
whatever ngspice exits with, and where ngspice's statements don't agree with its
request's sequence of analyses, as the pinned ngspice states them on its error
stream where the kernel asks it to; and the kernel runs no deck of a command
that Ledare's deck compiler doesn't write.** ngspice 47 runs each analysis of a
`.control` script and, where the analysis doesn't complete, prints its reason,
`doAnalyses: TRAN:  Timestep too small; time = 1.625e-07, ...`, and then
`tran simulation(s) aborted` (or `... simulation interrupted`, or
`... not started`), and goes on to the script's next line: its `write` writes
the plot of what the analysis simulated, cut short, and ngspice exits by
`sim_status`, which the next analysis sets to its own, so that it says nothing
of any analysis but the last (src/frontend/runcoms.c, `dosim`, and src/main.c).
So where a seed of a Monte Carlo session aborted and a later seed completed,
ngspice exited 0, and the kernel kept the seed's plot as a sample: session
`5997f0bf0878...` of the double tail's gf180mcuD pool, on a branch whose fixture
switch made one seed's transient abort, held seed 12's transient to 162.5 ns of
its 300 ns, which only the comparator's own check of a transient's span found. A
failed operating point says so on a line that begins "Error" ("Error: The
operating point could not be simulated successfully."), which the kernel already
took for an error, whether the analysis was an `op`, a point of a DC sweep or
the start of an AC, noise or transient analysis; an analysis cut short after it
started, as a transient whose step fell too small, prints none. The same gap
held for any deck of several analyses, a request's own or those of requests that
share a session, but the last; and for an analysis that a breakpoint or an
interrupt interrupted (`stop when ...`), which leaves `sim_status` 0 even alone.
Sessions of several samples only save time ("Monte Carlo sample k has seed k,
..."), so a seed's analysis that doesn't complete is what it is in a session of
that seed alone, whose ngspice exits by that analysis's status: until step 12 of
proposals/done/looks.md, the session's failure; since, the record below. The
kernel goes by what the pinned ngspice states where its environment sets
LEDARE_STATUS, which the kernel sets
(//third_party/ngspice:analysis_status.patch): on its error stream, each on a
line of its own, that each command that runs an analysis, and each `resume`,
started, `ledare-status: tran started`, as the command's first statement, before
any check that may return; how each analysis ended,
`ledare-status: tran completed`, of `completed`, `interrupted`, `aborted`, which
states the error by which it failed (`ledare-status: tran aborted 106`, next
entry), and `not-started`; how each `resume` ended where it ends as ngspice
expects, `not-started` where it has no interrupted analysis to go on with and
runs the circuit's analyses instead (`Note: run starting`); each file that
`write` wrote a plot to, `ledare-status: write ./12_0.raw`; and, where the deck
runs `ledare_end`, the end of an analysis's output commands,
`ledare-status: end`. The kernel reads ngspice's output and its error streams
apart, as it always had, and takes a statement only where it is a whole line of
the error stream (solver/lib.rs, `stated`). A deck's title, `echo` and `print`
go to the output stream, and ngspice's own messages on the error stream each
begin with words of their own, so that no deck that Ledare's compiler writes,
nor any of the pinned models, makes one. The kernel holds that rather than
assumes it: before ngspice runs, it refuses a request of any line that runs a
command, or makes ngspice run one, that the compiler doesn't write as it writes
it, naming the line and where it is (solver/commands.rs, `refused`). It reads a
deck as ngspice collects its commands (src/frontend/inp.c, `inp_spsource`). A
deck whose title begins `*ng_script`, which ngspice runs as a script, is
refused. Outside the control section, a line that begins, past its indentation
and in any case, with `.control` must be `.control` itself, whole; one that
begins with `.endc` or `.title`, or with `*#`, which ngspice runs as a command
(and a `*#pre_` command before it parses the circuit), is refused; and one that
begins with `.include`, `.inc` or `.lib` must be the compiler's include of a
pinned model's file, `.include "@LEDARE_MODELS@/<path>"`, its path relative, of
no `..`, `.` or empty name, and of no `"` nor a control character, spaces and
all. Within the section, a line that begins with `.endc` must be `.endc` itself,
and each other line must be blank or one that the compiler writes, whole, with
no other whitespace: each line that it writes as it is (its setup, a seed's
`mc_source`, `save ` of no vector, `destroy all`, `delete all`, `op`, a noise
analysis's `unset sqrnoise`, `setplot previous` and `setplot next`, the options
that it sets, `klu`, `sparse`, `method=trap`, `method=gear`, `reltol=1e-3`,
`1e-6` and `1e-9`, `trtol=1`, and `vntol=1e-6` and `1e-12`, `set show_exact` and
`unset show_exact`, `set plainwrite` and `unset plainwrite`, and the capture's
lines); `setseed <n>`; `alterparam ledare_sign=1` or `=-1` and
`alterparam ledare_mm_<i>=<value>`; `alter <source> dc = <value>`; a `save` of
vectors, each a node's voltage, a source's current, a noise analysis's own or a
device's noise total; the analyses of their own arguments,
`dc <source> <start> <stop> <step>`, its source a device of the top module's
(`VVIN`) or one inside instances by ngspice's flat name of it without its letter
(`V.xdut.vvin`), in the case in which the fixture gives it, as ngspice folds the
case of a name (`V.XDUT.VVIN`), `ac dec <points> <start> <stop>`,
`tran <step> <stop>` and `tran <step> <stop> <from> <greatest step>`, and
`noise v(<node>) <source> dec <points> <start> <stop> 1`, its source a voltage
source of the top module's; a `write` of a plot, `<seed>_<index>.raw` or
`<seed>_<index>_noise.raw`, to the session's directory; the capture's
`ledare_point` and `ledare_listed`, `<seed>_op.raw` and `<seed>_devices.show`;
and the read-back of each finger's stress,
`show m : w l sa sb nf delvto mulu0 > <file>`, to `stress_<seed>.show` or
`stress_<seed>n.show`, each file of a merged session's member's prefix,
`m<position>_`, or of none; each value a number as the compiler writes one. A
node, whose voltage a deck saves and which a noise analysis measures, is a net's
name, or the path to a net inside instances, `x<instance>.<net>`, an instance in
ngspice's case of its card or, inside a module of cards, as the netlister writes
its card (`XX1.mid`, `instance_card`), of a net's name's form too
(`is_net_name`: a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`, as
`signal[3]`); a source is `V` or `I` and a device's name (`is_name`); and a
device's noise total names its flat name, lower-case, of a name's characters and
of `#`, by which Ledare names a card that it writes inside a device (a switch's
control, `rs1#control`), each instance's card and its own after the device's
letter inside instances (`r.xdut.xcore.rs1#control`). Each of these lines and
operands is a formatter of a crate that the compiler and the kernel share
(ledare/toolbox/ngspice/words, `deck_words`), beside its recognizer and of the
same pieces (its prefixes, separators, affixes and the rule by which ngspice
flattens a device's name inside instances, `flat`): a number, a count, a node, a
node's voltage, a source, its current, a flat name, a swept source, a device's
noise totals, the model files' include, each file that a deck writes, each
control line, and each startup line. The compiler writes each line of its
control section, and each operand of one, through its formatter, and refuses a
deck of a vector, a model's path or a swept source outside them, naming it
(compile/deck.rs, `check_vectors` and `model_include`; compile/adapt.rs,
`analysis_of`); the kernel's grammar (solver/commands.rs) spells no line or
operand of its own, and holds only where ngspice reads commands and the
capture's order. So whatever the compiler writes, the kernel runs, and a name
that the circuit takes is never refused. The names are the circuit's, a crate of
their own (ledare/circuit/names.rs, `circuit_names`, which the circuit's crate
gives as its `names`); the path to a node and its voltage are the framework's
(ledare/sim/compile/vectors.rs, `sim_vectors`), whose probe walk names a probed
node by them, as no target of `ledare` outside the toolbox may depend on it, and
`deck_words` gives them as its own. The kernel links these crates and Ledare's
literals alone, so that an edit of the rest of the circuit's crate reruns no
simulation. A source inside instances is a deck's in a sweep alone: the compiler
refuses one as a noise analysis's source or a drive's, and saves the currents of
the top module's sources alone, so that the noise analysis's source has a pair
of its own (`noise_source`), which a source inside instances isn't. Each
recognizer takes each case of a name in which the compiler writes it: the
circuit's names in any, a swept source inside instances in any of its ASCII
letters, as ngspice folds their case and no other's, as the compiler folds each
name that it matches as ngspice would, a PDK's cells' among them (the circuit's
names are ASCII, so that a Kelvin sign, which Unicode folds to `k`, is none), by
its lower case's flat form, as ngspice folds case, and the compiler's own words
and the flat names of noise totals, which it writes lower-case, in theirs. The
capture's `op >& ledare_capture.log` must be followed, past its options, by
`if $sim_status = 0`, as the compiler writes it. `set plainwrite` and
`unset plainwrite` are the lines between which a deck that holds a switch writes
each of its plots. Each startup line must be `set ngbehavior=<word>`, its word
of lower-case letters and digits, or `set sqrnoise`, which each noise analysis
unsets ("A `Noise` analysis's output is its spectra plot, ..."), the forms of a
PDK's `.spiceinit` that Ledare supports, each of horizontal whitespace or none
around its `=`, after `set` and at its edges (`set ngbehavior = hsa`), as
ngspice reads one assignment: the compiler writes a PDK's line as the PDK gives
it, to the byte, as main wrote it, and refuses a PDK of any other line, naming
it (compile/stored.rs, `startup_line`; compile/deck.rs, `startup`), and the
compiler and the kernel hold it to one parser (`deck_words::is_startup`), so
that what the compiler writes the kernel runs; a transient under a line of
whitespace around `=`, or under `set sqrnoise`, is stored whole, as under any
line but `set ngbehavior=<word>`'s, as main stored it. *Rejected:* writing a
PDK's line canonically, `set ngbehavior=hsa` of `set ngbehavior = hsa`, which
changed the bytes of a request of such a PDK from main's. A test that runs a
deck of its own through the kernel writes the compiler's forms:
spec/measurements/framework/captured_test.py's deck without the capture keeps
its noise analysis's points per summary, and decks_ngspice_test.py's session of
a gradient's requests names each member's files as the merge does. So no deck
that the kernel runs pauses or resumes an analysis, sends one's messages, and
ngspice's statements of it, to a file but the capture's, writes to the error
stream itself (`echo ... > /dev/stderr`, `shell`), runs another script
(`source`) or its netlist's cards (`run`), or includes a file but a pinned
model's. An allowlist, as no list of what to refuse holds what ngspice's command
language may gain; the compiler's forms are few, and a change to them changes
this list with them, which compile_test holds: each deck that it compiles of
each analysis, of every analysis together on gf180mcuD with its startup line, of
a Monte Carlo seed, of a gradient, of a read-back, of a drive and of a switch is
one that the kernel runs; so is a deck of a bus's net, saved and a noise
analysis's output, and of a model's file with a space in its path, whose path
outside the root, absolute, of `..` or of a quote the compiler refuses; and so
is every deck of names drawn at random of the circuit's forms, of nets of dots
and brackets, saved, swept through, probed inside an instance and a noise
analysis's output, and of devices' and instances' names; and so is a deck of a
source, a switch and a net two instances deep, swept, probed and named by their
noise totals. words_test holds each formatter's words, over a range of values,
of nested instances, brackets and dots, to its recognizer, and adapt_tests.rs a
swept source's to the compiler's refusal of any other. body_tests.rs holds that
every node of a module of cards, and the path to it, is a node of `deck_words`.
A source's name is held to the circuit's rules for names (`circuit_names`),
which main didn't check of a DC sweep's: the compiler refuses one that they
don't take, as a name of a trailing space (`ViN `), naming it and saying why,
where main wrote a deck of it. *Rejected:* a grammar of lines, names and paths
of the kernel's own, kept in step with the compiler's by hand, which reviews
found narrower than what the compiler writes, one form at a time: it refused a
bus's net, `v(signal[3])`, a model's path with a space, and a sweep of a source
inside an instance, `dc V.xdut.vvin ...`, each of which ngspice ran. The kernel
doesn't read the pinned models' files that a deck includes, nor what they
include: Ledare pins them, and to read them it would resolve each include and
`.lib` section under the model root and parse ngspice's cards as ngspice does,
which is neither cheap nor certain. A model whose warning, printed as it is,
holds a line of its own (an OSDI model's) could still make one. Every request
that the review collected passed the check, refusing none: 11,998 requests,
10,368 distinct, of the pools that the change re-simulated, on both PDKs, before
and after layout and of sign-off's checks, Monte Carlo and merged sessions among
them. It records an analysis that ngspice aborted (proposals/done/looks.md, step
12; "What the solve program writes"). The compile program states, in each
request, the sequence of its deck's analyses as the deck runs them
(request.proto, `SessionRequest.analyses`; compile/sequence.rs, of the session's
own deck): each one's command, its member, its seed, its reading of the circuit,
counted from ngspice's own and again at each `mc_source`, and the plots that are
its own, a noise analysis's spectrum and totals and each run of a break its own;
and each capture, with its place among the analyses (`captures`), which isn't in
the sequence, as its statements go to its log. It ends each analysis's output
commands with `ledare_end`, a command of the pinned ngspice's own that states
their end, `ledare-status: end` (`deck_words::ENDED`;
//third_party/ngspice:analysis_status.patch). The kernel binds ngspice's
statements to that sequence (solver/record.rs, `bind`): each analysis starts in
the sequence's order and of its command, ends `completed` or `aborted`, writes
its own plots alone and ends; between two analyses, ngspice writes a capture's
plot alone. Where they don't agree the session fails, in words that say where,
or, where ngspice also exited otherwise than its last analysis gives, as where
it didn't load the deck, as ngspice's failure. Which abort is recorded is
decided by what ngspice says failed, not by where a line falls: the pinned
ngspice states an abort with the error by which `doAnalyses` failed,
`ledare-status: tran aborted 106` (`ledare_error`, which `if_run` sets,
spiceif.c; 0 where the command failed before it ran the analysis), and the
kernel records an abort of the errors that are a failure of the solve at its
condition alone (`record::RECORDABLE`): E_SINGULAR (102), E_ITERLIM (103) and
E_TIMESTEP (106), as the step's fixtures found them with the pinned ngspice. An
abort of any other error, or of none that it states, fails the session, in
ngspice's words, its specific line first, then which analysis and which error
(`record::unrecorded`): a BSIM4 device whose effective channel length isn't
positive, which its model's setup refuses ("Fatal error: BSIM4v5: mosfet nm,
model m1: Effective channel length \<= 0", then "doAnalyses: no such parameter
on this device or parameter is missing"), aborts the `op` of E_BADPARM (7); a
deck that saves a vector that the circuit hasn't ("Error: no data saved for D.C.
Operating point analysis; analysis not run", "doAnalyses: not found") of
E_NOTFOUND (14). Of a recorded abort, what ngspice said from its start to its
outcome is its own, its diagnostics, which fail no session, and so are its words
of a write that found nothing to write, within its output commands, alone; any
other error line, in its output commands too, the capture's, a read-back's or
the next seed's setup's, fails it as before, as does one in a completed
analysis's bounds, and one on the output stream, which has no order with the
error stream's statements (the aborts that the step's fixtures ran printed none
there). A model's error that ngspice prints within an analysis that then aborts
of one of the three is its own so, and fails no session, its call failing at its
condition: the first abort of a reading of the circuit keeps it in its words,
and a later analysis of that reading, recorded as having followed the first
(`record::recorded`), carries the first's words and the log's tail, where it may
be cut off. A resistor's temperature expression that found no vector at 100 °C
("Error: no such vector inf"), beside an unrelated node that a current source
charges alone (`op aborted 103`), was recorded so, the error in the first
abort's words, in the step's second review, where the expression alone failed
the session of an `op` that completed. ngspice states no model's error apart
from the analysis's outcome; a patch that did would reach each device's setup
and evaluation, for a case of two faults at one condition. A record's words, and
a failure's, lead with ngspice's specific lines, each by which it reported an
error, a fatal one too ("Fatal error: ..."), then its warnings, its reason
(`doAnalyses: ...`) and its words that it didn't complete the analysis
(`Ran::words`). ngspice exits by its last analysis's `sim_status`: where that
one aborted, 1, after its words of a batch that ran nothing ("Error: incomplete
or empty netlist ... no simulations run!", src/main.c,
`record::UNFINISHED_EXIT`), which are the abort's; any other exit that isn't 0,
and 0 where the last aborted, fail it. Every analysis after the first that
ngspice aborted in a reading of the circuit is recorded as having followed it,
in its words, whatever ngspice states of it, and so is each capture after it in
that reading (`record::recorded`); a later seed's `mc_source` reads the circuit
again, so its analyses stand. Each plot of the request is written: a completed
analysis's as ever; a failed analysis's or capture's with the rows that ngspice
wrote and the mark of what became of it (`waveforms_write::FAILED_KEY`,
`aborted` or `failed after`), its file's structure and payload checked first
(`Header::stored`), so that a file cut short fails whatever its header names,
and held to its table as any plot is where it is of the analysis's kind; and,
where it counts as not written, its table exactly, its sweep first, of no rows,
marked: ngspice opened no file of it and said, within its bounds, that its write
found nothing to write, as of an operating point that it didn't find, or the
file's header names another kind of plot, the constants that a `write` writes
where no analysis's plot exists, as of a noise analysis whose operating point
failed, after a `setplot` that found no plot, or holds no points, as a plain
write of a transient whose operating point failed. A plot that is missing
otherwise fails the session, as a `write` that couldn't open its file. The
session's result records each failed analysis and capture, in the deck's order
(session.proto, `SessionResult.failed`): its plots, by their files' names as the
index gives them, whether it aborted or followed an abort, and then the abort's
plots, ngspice's words of the abort, of its start to its outcome, each once, and
the tail of the log. The step's fixtures, with the pinned ngspice: a transient
whose step falls too small writes the points that it stored
(`tran aborted 106`); an operating point that isn't found, alone or a merged
session's member, as after layout, writes nothing and says "Error during
'write': no writable vector found." (`op aborted 103`); a DC sweep whose point
doesn't converge writes the points before it (`dc aborted 103`); an AC or noise
analysis whose operating point fails writes the constants' plot
(`ac aborted 103`, `noise aborted 103`); a transient whose operating point fails
writes nothing (`tran aborted 103`); a transient stored from a later time that
aborts before it writes nothing (`tran aborted 106`); and an entry-less node
aborts the `op` with "Error: circuit node ... has no matrix entry"
(`op aborted 102`). A record is the request's and the simulator's alone, so it
is cached as any result is, and the call that reads it fails ("What reads it");
what fails the session isn't cached. It fails a session in which ngspice didn't
start an analysis, or stated that it started one and no outcome of it, as where
the command returned before it ran it, which open question 1 of
proposals/done/looks.md leaves to a test of what ngspice does; one in which it
interrupted one, whatever follows; and one in which any `resume` started, by
that first statement alone, whatever the `resume` went on with, whether it went
on with an interrupted analysis, ran the circuit's analyses where there was
none, or returned before it said how it ended (`incomplete`): Ledare's decks
never pause an analysis (`stop`) nor resume one, which the kernel refuses a deck
of, so that an interrupt, which pauses an analysis too, is what ngspice may
still state so of, an interrupt that pauses one is no run of a deck's, and what
a deck writes of an analysis while it stands interrupted is cut short though a
`resume` completes it after, so that the kernel follows no interrupted analysis
to its `resume` and says, of one, that Ledare's decks don't pause or resume
analyses. A `resume` after an interruption that ngspice stated, before another
analysis, adds to that analysis what ngspice said of it, each line once, as a
breakpoint left set interrupts each `resume` again with the same words; one
after none that it stated, as where the analysis's messages went to a file,
fails the session itself. It names each by the plots that ngspice wrote last
before it and next after it: a deck writes each seed's analyses,
`<seed>_<index>.raw`, after each, so that "ngspice didn't complete an analysis
that it ran after writing 11_op.raw and before writing 12_0.raw" names the seed
and the analysis, and "ngspice interrupted an analysis that it ran before
writing one.raw; Ledare's decks don't pause or resume analyses" one that it
interrupted; and it quotes, of each, what ngspice said of it on its error stream
since its statement before, each line by which it reported an error or warned,
its reason and its words that it didn't complete it, each once, as ngspice
repeats a warning at each step of its search for an operating point; then the
end of ngspice's log, as for every failure. It checks this before ngspice's exit
status and its errors, so that a session of the seed alone fails in the same
words, which its log's last 40 lines may not hold (on gf180mcuD the seed's
read-back of its stress, after it, prints dozens of lines). ngspice prints its
statements through `cp_err`, with a command's other messages, so that the
operating point that each seed captures after its analyses, whose messages go to
a file of the session's (`op >& <file>`, "Every simulation keeps an operating
point ..."), sends its own there, and its failure, which fails no session, says
nothing to the kernel; a deck that sends an analysis's messages to a file so has
the kernel read nothing of it, which the compiler's decks do of the capture
alone. solver/kernel_test.py simulates, with the pinned ngspice, a session of
three seeds whose second's transient aborts, and that seed's alone, each failing
in those words; the same session complete, its plots ngspice's bit for bit; a
title and an `echo` of ngspice's words, which fail no session; and a transient
that a breakpoint interrupts, ngspice exiting 0 without an error, whose plot is
written and which an operating point then abandons, which a `resume` completes,
its plot written after, or which a `resume` completes after the deck writes an
operating point's plot, and a run of a deck's `.tran` and `.noise` cards that
ngspice interrupts, which completes the noise analyses before ngspice says so,
each of which fails; and a `resume` of nothing, which runs the deck's `.tran`
card to its end, a `resume` that can't open the file of a paused `run <file>`,
whose messages went to a file, and returns before it says how it ended, and two
`resume`s that a breakpoint interrupts again, which fail too;
solver/kernel_test.py also refuses, before ngspice runs, the review's `resume`
and interrupted transient whose messages go to a file, of each of which ngspice
alone exits 0 with its plot written, and the other hand-written decks that the
earlier versions of this change ran (a `resume` of nothing, a `run` of a deck's
cards, an `echo`, a `shell` command, a transient operating point, an `op` whose
messages go to a file of its own, a pause in a session's startup lines) and a
`*#` card, an include of a file but a pinned model's, and a startup line of
other words; tests.rs holds that a deck of each of the compiler's forms runs, a
deck of a switch's writes among them, that each other command and form, of other
arguments, options, operands, files or whitespace, the capture without what
follows it, a control section's delimiters of more, the cards outside it that
run a command or include another file, each other startup line and a script are
refused, naming the line, and that a refused deck is refused before ngspice
runs, publishing nothing; it holds the words, each outcome, the interrupted and
resumed analyses' cases, the lines that are no statement and the failure
whatever ngspice exits with; //third_party/ngspice:analysis_status_test holds
the statements and fails without the patch. It is the kernel's, the one program
that reads ngspice's log, which no result keeps, and through which every result
passes, a solver action's and an in-process caller's, before any reader reads
it; a check after it would read the analysis's plot, and would need to know
where each analysis ends, which a request's plan holds and the kernel doesn't.
Both the kernel and ngspice are in every solver action's key ("A solver action
runs the kernel alone, ..."), so the change reran every simulation of every
block, about 6,600 `LedareSimulate` actions, which the owner approved for it;
the patch, in the same key, reran none more. *Rejected:* statements that a deck
can't send elsewhere, written past a command's redirection to ngspice's own
error stream or to a file descriptor of their own (a deck could still send text
like them, or a command's own, wherever a command can, and the capture's
statements must go with its messages to its file; the compiler writes none of
the commands that would, so that refusing them holds the boundary whole, where
each further statement closed one more path: the fifth review found a
`resume >& <file>` and an interrupted transient whose messages went to a file);
a list of the commands to refuse, `stop`, `resume` and the redirections
(`source`, `step`, `run` and a script each passed one, and a later ngspice may
add more); ngspice's own words taken for its statement, read on its output and
its error streams as one pipe, which a patch had ngspice write a line at a time
so that a plot's `binary raw file` line came in order (the first version of this
change: a title, an `echo` or a warning that held the words failed a session
that completed, and a `resume` that completed an interrupted analysis says
nothing, so that it failed too; on one pipe no line's stream is known); a check
in the readers of a plot that its last point reaches its analysis's end (a
transient's stop time, a sweep's last value, a frequency's, each to a tolerance
of its own, and the runner's decoder, sign-off's measurements, the views' curves
and the operating point's reader would each make it, so that one that didn't
would read the plot); the deck testing `sim_status` after each analysis and
failing ngspice (every request's bytes would change, rerunning every plan and
simulation as well, a deck that the compiler didn't write would still pass, and
`sim_status` says nothing of a `resume`); the sample marked failed in the
session's result for its readers to handle (session.proto and every reader would
change, a reader that didn't check would read it, and a result that says so is
cached, as "A simulation pool's actions ... have no deadline of their own"
rejected); statements on a file descriptor of their own (the kernel would pass
one to the process that it starts, which Rust's `Command` doesn't, and the error
stream is ngspice's already); ngspice's `-o`, which writes both streams to one
file in order (it also makes ngspice exit where it fails to source a deck and
drops its progress lines, which would change which sessions fail and what their
logs say); the statements always printed (every other run of ngspice, a test's
or a person's, would print them); the failure of a `resume` left to the
statements of how it ended, at each of its exits (the fourth version of this
change: `com_resume` returns at three more exits where it can't open a paused
`run <file>`'s file, stating nothing, and ngspice exited 0; a statement at its
entry, before any check, needs no list of exits); an interrupted analysis
followed until a `resume` completes it, which fails the session only where a
later analysis abandons it or its own plot is written while it stands
interrupted (the second and third versions of this change: Ledare's compiler
never pauses or resumes an analysis, so that the rule served hand-written decks
alone, and each review found a hole in it, the third a run of a deck's `.tran`
and `.noise` cards, whose interruption ngspice states after the noise analyses'
plots, so that the kernel took the last for the interrupted analysis's own,
passed a transient written cut short and failed a noise analysis written whole);
of step 12's record: an abort failing its session as before (a failure of the
circuit's would stop every other call of its pool and never be cached, and a
look would have nothing to show); every abort recorded, what ngspice said from
its start to the end of its output commands taken for its own, as the first
version of this change did (the review found a BSIM4 device's setup error and a
save that the circuit hadn't, each a request's or a model's mistake, recorded
and cached as the circuit's, the record's words dropping ngspice's `Fatal error`
line: where a line falls says nothing of what failed); the abort's reason read
of ngspice's words, `doAnalyses: iteration limit reached` (a message that a
model or a deck's `echo` could print, and one that ngspice words otherwise where
an analysis sets its own, as a transient's time step); an analysis's place taken
from which plot ngspice wrote next, as the failure's words were (an analysis
that aborts may write none); the end of an analysis's output commands taken from
the next analysis's start or a `destroy all` (the capture's, the next member's
`alter`s and a read-back would fall within the bounds, and a `write` that opens
no file states nothing); a marker `echo`ed to the output stream (it has no order
with the error stream's statements); the kernel reading the sequence of the deck
itself (it would parse the deck's structure, the compile program's, beside the
grammar that holds its lines); the capture in the sequence (its statements go to
its own log); a later abort in the same reading recorded as aborted in its own
words (nothing shows that it is sound after the first; the proposal records
every analysis after a failed one as having followed it).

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
there, whose length the deck compiler records of its lowered request
(`LoweredRequest.shared`), and a Monte Carlo sample's shares its lines again
between each two seeds' own, the seed's read-back and the next seed's start,
which it records too (`seams`), written so by the simulator rather than found in
the text. The compile program simulates a stage's requests that share their
lines in one session, with each set of models apart: those lines, and between
them each request's own, which writes its outputs under names of its own
(`combined_request` in ledare/toolbox/ngspice/merge/lib.rs, whose `key` and
`sessions` say which requests share one). So every request's analyses of a Monte
Carlo seed run on one reading of the circuit, and on a PDK whose subcircuits
take Ledare's estimate of each finger's stress, the seed's read-back of it,
which reads the circuit again with every dealt value negated, runs once after
them, whose records are every member's. The stage's index places each simulation
at its member of the session (`Member`, `Located`), by which planning and
readers read a simulation's result from its session's ("A stage's index is how
every reader finds a simulation's results, ..."). A request's results are those
of its request simulated alone, to the bit, as ngspice carries nothing from one
request's analyses to the next's that moves them (combined_test.py, on both
PDKs, with Monte Carlo seeds and without). So a measurement of each figure under
Monte Carlo costs no session more, two measurements' analyses of a chunk taking
28 to 51 % less time together than apart (the OTAs' chunks of 8 seeds, an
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
low-offset OTA's extracted DC sweeps, 51 s each on sky130A when measured, and
about twice that since decks enable DC refinement) would hold up the others. The
trade: a session is cached for its group, so that a change to one request
simulates its group's others again, and a group's membership is the stage's, not
the request's (proposals/done/electromigration.md, step 9, gives the gain). A
group has no bound: each operating point adds 12 to 44 ms to its session (the
current DAC's after layout on sky130A, 0.1 to 0.35 s a transfer of eight), so a
group of thousands, as a DAC of 256 codes at a corner's supplies and outputs
would make, would be a session of minutes that holds up its pool and simulates
whole again on any change; no pool has one, the largest the current DAC's 120,
its codes at 15 conditions, and a cap, chunking a group's requests in their
order or bucketing them by their digests, is how to lift it. Later changes keep
the rule that makes a request's results its own: an operating point's or AC
analysis's deck's own lines set every piece of the solver's state that they
touch, its sources and each analysis's options, and only its testbench's own
independent sources' DC values, and a break's probe's AC magnitudes, which each
of its runs sets ("A simulation that breaks a loop runs its AC analysis twice in
its deck, ..."), leave its netlist; a value or an option that they leave set, or
a netlist that differs in anything else, would make a request's figures depend
on what shares its session. *Rejected:* a corner's supplies alone (the
conditions would have to reach the merging, and the current DAC's codes at a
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

**The compile program compiles a stage's file of simulations, in one process,
into its sessions' requests, the stage's index and its state, and merges the
stage's requests that share their lines into one session as the merge program
did; its exit status says whose a failure is.** A stage's `LedareCompile` action
runs the PDK's simulator's compile program (`PdkInfo.simulator.compile`, the
ngspice simulator's `ngspice_compile`, batch_main.rs on the crate
`batch_compile`) with the files that the simulator names for it
(`PdkInfo.simulator.compile_files`: its configuration, its cells' devices, the
facts that planning reads too and its estimates' coefficients, each a `File`
input, so that a remote worker has each file that it reads), the stage's
simulations and number and, of each stage after the first, the state that the
stage before's action wrote (proposals/done/pdk_packages.md, "The compile
program's batch interface"). It writes the stage's index, its next state, each
session's request in the directory of its set of models, `<session>.binpb`,
named by the SHA-256 of the request's bytes in lower-case hex, and an empty
marker of each plot's Arrow file, `<plots>/<session>/<file>.arrow`, by which the
solver's template declares the session's outputs; and nothing else. It exits 1
of a simulation that doesn't compile, printing every such simulation's
invocation, position and the compiler's words; 2 of a command line, a file or a
set that isn't the interface's; and 4 of a file that it can't read or write, so
that a caller outside Bazel, `kernel.execute`, keeps its classes of failure
(netlists_and_simulation.md, "A simulation pool's actions and a spec check's
report actions have no deadline of their own"). It lowers each simulation with
the deck compiler (`sim_compile`), keys each by the digest of its lowered
request, the encoding that the merge read (`LoweredRequest`, lowered.proto), and
groups a set's fresh members into sessions with the merge's library
(`preparation_merge`'s `key`, `sessions` and `combined_request`), so that a
member's key is the digest of the request that the merge was given and a
session's deck is the merge's to the byte: step 6's deck firewall held every
stage-0 session of every pool to the merge's deck, its `.spiceinit`, its outputs
and its members, in order, before any simulation ran
(proposals/done/pdk_packages.md, "Step 6's gate"). Its encoding is buffa's,
deterministic, of a request in the simulator's own format (request.proto), which
Ledare doesn't decode; what it writes is in every solver action's key, so a
change of a byte reruns every simulation of every block. It holds each
simulation's lowered request, its deck at its length, until the stage's sessions
are merged, each distinct simulation's bindings once, and no parsed deck or
table of every request: a parsed deck of an extracted block and its tables of
every vector that it saves are many times its text, and a session's are made
again of its own deck. So the current DAC's stage after layout on sky130A, 3,448
operating points of its extraction, compiles in 2 minutes and 1.9 GB at most
(2026-12-06), where a cache of every request's parsed deck and tables took more
than 15 GB and the system killed the action. batch_tests.rs holds its requests
to the gate's resolver of the members' decks and each refusal to its words, and
the pool gate compares a stage's sessions across the cutover by their members'
keys. *Rejected:* the deck compiler per call and the merge per stage, as before
step 6 (two programs, the requests that the merge rewrote between them, and the
framework's deck compiler an exception of the dependency test); a compile action
per call (thousands of actions more, and a merge still); the framework compiling
Ledare's simulations (the simulator's deck in Ledare's code); one batch of every
stage (a later stage's simulations come of the earlier stages' results).

**A simulation that breaks a loop runs its AC analysis twice in its deck, each
run setting its probe's AC magnitudes by `alter` before it: first the series
voltage injection, then the shunt current injection.** A break's simulation is
one simulation, one deck and one session member
(proposals/done/loops_inside_blocks.md, the user's decision 8 of 2026-12-10),
whose fixture the deck compiler has broken at its terminal, its probe in the
testbench and every other source's AC value 0 (adapt.rs, `broken`;
netlists_and_simulation.md, "A break moves a device's terminal onto a node of
its own, ..."). The netlist writes the probe's series source at 1 V AC and its
shunt source at none; before the first run the deck sets the series source's AC
magnitude to 1 and the shunt source's to 0, and before the second the series
source's to 0 and the shunt source's to 1 A, each
`alter <source> acmag = <value>` (`deck_words::alter_ac`, deck.rs's `runs`), so
that each run reads the same whatever ran before it in its session: requests of
one structure share a session, and a break's member, whose netlist holds its
probe, shares one with other breaks of the same structure alone, each setting
both magnitudes itself. Both runs solve one netlist at 0 V and 0 A in one
session, so their operating points are the same, the circuit's own. The first
run writes `<seed>_<index>.raw`, which the index names as the analysis's plot,
and the second `<seed>_<index>_shunt.raw` (`deck_words::shunt_plot`), which the
index names as its `Outputs.shunt`; a Monte Carlo sample's seeds each run both.
The runner's decoder reads both and computes the loop gain there
(ledare/sim/compile/broken.rs). That ngspice 47's `alter` of an AC magnitude
within one deck reads as the netlist's was measured before the change: the
bilateral loop of the proposal, its two runs in one deck by `alter`, gave the
two decks' runs of the proposal's hand runs to every one of the 16 digits that
ngspice writes; `alter` sets the magnitude of a source written with no AC value
too; and a third run, the first's magnitudes set again after the second, read as
the first to the digit; and broken_e2e_test holds the deck that the compiler
writes, on the pinned ngspice, to the loop's nodal matrix to 6.2e-15 relative
(2026-12-10). The kernel runs the line, a recognizer of the deck's words beside
its formatter, so that adding it reran every solver action once, as the kernel's
closure is in every solver action's key; no deck that an earlier simulation
compiled changed. *Rejected:* two decks, one a run, as the proposal's hand runs
used (two members, whose results the runner would pair, and two loadings of the
models); the magnitudes as parameters set by `alterparam` and `mc_source` (it
reads the circuit again, and a deck's parameters are the dealt mismatch's);
`alter` of the run's own source alone, leaving the other as the run before left
it (a run would read what ran before it in its session); the two runs combined
in the deck's control language (the arithmetic would be ngspice script, tested
through a deck).

**A stage's index is how every reader finds a simulation's results: its member
in a session, its seed, its files and Ledare's labels of what its readers bind;
the compile state is the compile program's own record between a pool's stages,
which no reader reads.** The index (`ledare.sim.Compiled`,
ledare/sim/index.proto) lists the stage's members, each its key, its set, its
stage, its session's name, its seeds and what its read-backs record (`Member`);
each simulation of the stage's file, at its position, located at its member, of
its seed, with its analyses' plots' files, its capture's and its listing's
names, its noise totals', and the estimates that it deals and the cells whose
mismatch the copy of the models adds (`Located`); and each simulation's
bindings, the labels of its testbench's nets and sources, its probes, a look's
saves apart from them, the nets and parts inside the block under test and its
kept devices' vectors (`Bindings`). Every reader opens a simulation's results
through its stage's index (`spec_decode::stages`, the runner's, sign-off's, the
views' and the gate's), never by a session's name that it computes or a file's
name that it knows, so that a simulator names its sessions and files as it will
(proposals/done/pdk_packages.md, "The index"). A planner's plan holds each
invocation's history, the stage and the positions of its simulations in each
stage's file (`PreparedInvocation.history`), and no session, digest or deck. The
state (`CompileState`, this package's state.proto) records each member that the
pool's stages so far located, by its set and key, with its stage and session, so
that a later stage's simulation of a request that an earlier stage simulated is
located at that session and not simulated again, as the plans' seen digests did.
*Rejected:* the plans' sessions, seen digests and sessions of several, as before
step 6 (the planner's format held the simulator's sessions, and every reader
read a request's result by its digest); the state in the index (every reader's
input would change with what only the compile program reads); a reader's own
lookup of a simulation's session (each reader would know the simulator's names).

**A PDK's sets of models are the ones its simulator lists, each a name and a
directory of models, in the simulator's order: the ngspice simulator's
`ordinary` and `mismatch`.** `PdkInfo.simulator.model_sets` replaced the two
fixed roles, `models` and `mismatch_models`, at step 6, through every place that
named them: the compile program's `--requests=<set>=<directory>`, a round's
`<pool>/<set>_requests_<n>`, the solver target's `solve/<set>_requests` and
`solve/<set>_results`, the removal's stamps and every reader's
`--results=<set>=<directory>` (proposals/done/pdk_packages.md, "The map of model
sets"). A reader's list of a pool's results directories is the sets' in the
simulator's order, each set's in its stages' order, the order before step 6, so
that a `Stored` reading's position names the directory that it named; every set
has its pair at every stage, whether or not its sessions use it; and
`ledare_pdk` refuses at analysis a set whose name isn't lower-case letters and
digits, beginning with a letter, or that two sets share, as every rule and
program that takes one holds it to the same before it makes a path or splits an
argument of it. A sign-off reader that reads a `Stored` reading by its position
alone, each report and `resolved_readings`, is also given the simulator's sets
(`--model-set`, `declared_sets` in ledare/spec/simulation.bzl) and refuses a
directory of a set that the simulator doesn't declare; a reader of an index
finds a session's directory by the set that the index names, so it never reads
another set's. A set that a simulator adds is added after its others; one that
reorders its sets changes what readings mean. *Rejected:* the two roles kept
(the framework would name the ngspice simulator's sets); a map of sets in no
order (a reading's position names a directory).

**A PDK's solve program solves one session's request into the directory that its
caller gives, as the solver's contract states of any simulator; Ledare checks
each request and marker that a compile program names before any solve program
runs.** The solver's template runs the solve program (`PdkInfo.simulator.solve`)
on `--request`, `--output`, each `--plot` that the markers declare and
`--model-root`, its set's models, as the ngspice simulator's kernel took them
(proposals/done/pdk_packages.md, "The solver's contract"): it writes the
session's directory whole or not at all, its result (`ledare.sim.SessionResult`:
the request's digest, each listing's devices and each read-back's record) and
each plot's Arrow file of Ledare's names, version 3; it exits 1 where the
session fails, 2 of its caller's mistake, 3 past a deadline that an in-process
caller gives, which a solver action never does, and 4 of the machine's. A
simulator's failure that is the circuit's, as an analysis that ngspice aborted,
it may record in the session's result instead (`SessionResult.failed`, each
failed analysis by its plots, proposals/done/looks.md, step 12), writing every
plot of the request, a failed analysis's with the rows that it stored, or none,
and marked (`ledare.waveforms.failed`), and exit 0, so that the record is cached
as any result is; a failure that isn't shown to be the circuit's, a deadline or
the machine's still fails it. One artifact of a round's requests: each set's
link, `solve/<set>_requests`, is what the template and the removal of stale
results both read. The removal's stamps order whatever reads a stage's results,
and no solver action or compile action takes one. The template refuses, naming
the round and the entry, an entry of a set's requests that isn't a file directly
in its directory named by the SHA-256 form, and a marker that isn't an empty
file of a session's directory named as a plot's file, before it makes a path of
a name. *Rejected:* each PDK's own solver wiring (the sharing of sessions across
pools, and its sharing test, would be each PDK's); the framework reading a
request (the simulator's format would be Ledare's).

**Top-level `onoise*` and `inoise*` nets take ngspice-47's bare spelling before
`deck.rs`'s `noise` analysis and its wrapped `v(...)` spelling afterward; any
role spanning both, or any other `noise` command form, is refused.** Pinned
`//third_party/ngspice` (ngspice-47) changes how it names a top-level net whose
folded name starts with `onoise` or `inoise` (for example `onoise_total`) once a
`noise` analysis runs its integrated-noise phase: in plots executed before that
phase, ngspice writes the vector bare (`onoise_total`, type `notype`); in plots
executed after it (such as the post-analysis `capture` operating point, or a
later `op`, even after `destroy all`), ngspice writes the same top-level net
wrapped as `v(onoise_total)` (type `voltage`). Merely opening `noise1` is not
sufficient: a single-point `noise v(onoise_total) Vin lin 1 1k 1k 1` opens
`noise1` yet leaves a later `op`'s `onoise_total` bare. Subcircuit nodes
(`xdut.onoise_total`) are always written wrapped. Both the batch compile
program's table builder (`ledare/toolbox/ngspice/compile/deck_tables.rs`) and
the pool gate's independent resolver (`ledare/spec/gate/resolve.rs`) therefore
scope the bare-before / wrapped-after rule strictly to the `noise` form that
`deck.rs` emits (`noise v(<out>) V<src> dec <ppd> <start> <stop> 1` with
positive finite span `0 < start < stop`, `ppd >= 1`, and prior `save` lines
including all four of `onoise_spectrum`, `inoise_spectrum`, `onoise_total`, and
`inoise_total`): bare is accepted only before that `noise` command, wrapped
`v(...)` only afterward, a role spanning both is refused (because a single
bijective role `Table` cannot map two ngspice vector names to one Ledare vector
identity), and any deck whose `.control` runs a `noise` command outside
`deck.rs`'s form refuses top-level `onoise*`/`inoise*` nets rather than
guessing. *Rejected:* modeling arbitrary SPICE `noise` forms from `save` filters
alone (falsified by `noise v(onoise_total) Vin lin 1 1k 1k 1`, which opens
`noise1` without flipping `onoise_total` to `v(onoise_total)`); always mapping
`v(onoise_total)` (fails on real ngspice-47 plots written before `noise`, which
emit bare `onoise_total`); accepting both bare and wrapped spellings
unconditionally in `resolve.rs` (would let a wrong spelling slip past Step 6's
independent gate); relaxing `Table` bijectivity so two ngspice names map to one
Ledare identity (breaks the strict bijection contract held by
`ngspice_convert::CompiledTable::from_proto` and
[netlists_and_simulation.md](../../../../docs/internal/decisions/netlists_and_simulation.md));
emitting a separate `Table` per analysis output rather than per plot role
(bloats multi-analysis sessions for a rare net-name clash); forbidding
`onoise*`/`inoise*` net names in Ledare circuits (leaks an ngspice naming quirk
into simulator-independent schematics).

**Each listed device's `device_class` follows the card's element letter for
primitives and the PDK descriptor's class for every piece of a subcircuit
cell.** For `ledare.toolbox.ngspice.ListedDevice` and `ledare.sim.Device`
(`ledare/sim/result.proto`), primitive cards map `M` to `mosfet`, `R` to
`resistor`, `C` to `capacitor`, `D` to `diode`, `V` and `I` to `source`, and any
other element letter (`E`, `G`, `B`, `L`, ...) to `other`. Every flattened
device piece inside an `X` instance of a PDK cell takes the class that the PDK
descriptor gives that cell (`device_classes` -> `mosfet`, `resistor_classes` ->
`resistor`, `capacitor_classes` (`cell` and `extracted_cell`) -> `capacitor`,
`diode_classes` -> `diode`), or `other` if the descriptor names none: for
example, a behavioral `b` piece inside a PDK poly resistor cell is classed
`resistor`, matching its parent card. Both `deck_tables.rs` and the pool gate's
resolver (`ledare/spec/gate/resolve.rs`) pin this mapping; `savecurrents_bsim4`
still requires both `device_class == "mosfet"` and element letter `m` to name
`channel_current`, so any non-`m` piece inside a MOSFET cell stays `saved_id`.
*Rejected:* classing each piece inside a PDK cell by its internal SPICE element
letter alone (a PDK resistor cell's behavioral `b` element would become `other`
instead of `resistor` in operating-point views); adding finer classes such as
`inductor`, `vcvs`, `vccs`, or `behavioral` (adds vocabulary beyond
`result.proto`'s six words that no view or sign-off check distinguishes);
folding `V` and `I` into `other` (views group independent sources separately
from controlled and behavioral elements).

**The batch compile program refuses bare `save` lines (no saved vectors) and
single-vector operating-point plots that it writes ordinarily rather than
modeling ngspice's default save or `v(all)`; a plot that it writes plainly it
refuses of no vector alone.** When `deck.rs::analysis_saves(&[])` emits a bare
`save ` line (a ground-only testbench with no non-ground nets, voltage sources,
or probes) or a deck runs analyses without a `save` filter, pinned
`//third_party/ngspice` (ngspice-47) falls back to its default save, which
cannot be modeled cleanly from the deck text alone: (1) ngspice writes internal
node voltages inside external `.include`'d PDK subcircuit cells (such as
`v(xrp.mid)` for a grounded PDK resistor), which Ledare cannot name without
reading model text; (2) under `.options savecurrents_bsim4` ngspice drops
default node/branch saves while keeping only device currents; (3) in a merged
session where one ground-only member saves inner capture nets and another does
not, the uncaptured member still emits ngspice's default save; and (4) whenever
an operating-point (`op` or `capture`) plot saves only a single vector (whether
from a single explicit `save` or a bare analysis `save` followed by a single
inner capture net), ngspice-47's `write ... all` appends an unmapped `v(all)`
vector. Across every active simulation pool in `//...` at `aaaa2a7d9` (1,469
pool targets, 391 active pools with requests, 1,464 stage plans, 13,055 compiled
request decks), 0 requests contain a bare `save ` line or omit `save`, and every
analysis and capture saves at least 2 vectors (`min_analysis_saves = 2`,
`min_capture_saves = 2`). `deck_tables.rs` therefore refuses bare `save` lines,
unfiltered analyses, and single-vector `op`/`capture` tables cleanly (exit 1 in
`ngspice_compile`, naming the offending simulation), keeping `deck.rs`'s bytes
unchanged. *Rejected:* modeling ngspice's default save from deck-defined scopes
alone (misses internal nodes of external `.include`'d PDK cells, disagrees with
`savecurrents_bsim4`, breaks on mixed merged captures, and still fails on
`v(all)`); adding droppable-vector wildcards and per-member capture tables to
`SessionRequest` (adds converter complexity and weakens unmapped-vector checking
for a degenerate ground-only fixture shape no real pool emits); rewriting bare
`save ` lines in `deck.rs` (breaks byte-identity with today's compiled decks).

A deck that holds a switch writes each plot between `set plainwrite` and
`unset plainwrite` ("A switch is a behavioural current source of its law, ...",
the control's node), and ngspice's plain `write <file> all` writes the plot's
vectors as they are, one vector alone with no `v(all)`; so a switch fixture
whose saves are `v(out)` alone, which the refusal took for a plot of `v(all)`
beside `v(out)`, compiles. `DeckModel::parse` records, of each role, whether
every `write <file> all` of it stands between the two lines (deck_tables.rs,
`parse_control`: a write is the plot of the analysis before it, an `op` under
the capture's status the capture's, and a noise analysis's after `setplot next`
its totals'), and `table_for` refuses an `op` or `capture` plot of one vector
where any write of its role is ordinary, as before, and of none where every
write is plain: of a plot of no vector, ngspice's plain write finds no `all` in
it and writes the constants' plot (`yes`, `false`, `true`, `boltz`, ...) in its
place, as the pinned ngspice did of `save v(nonexistent)`. The pinned ngspice
and the kernel each wrote the compiled deck of such a switch fixture's operating
point with `v(out)` alone in both plots, and batch_tests.rs runs one through
ngspice and the converter. No deck changes: the tables are the compile
program's, which reads a deck's text. *Rejected:* refusing a switch's plot of
one vector too (a fixture that saves one net is a fixture that ngspice simulates
and writes exactly); reading `plainwrite` from the fixture's switches rather
than the deck's lines (the tables are a function of the deck's text, of which
the lines are the record).

**A session's plot is its request's table exactly, in both directions, a marked
plot of a failed analysis's too, with fewer rows or none.** The solve program
renames each plot's vectors by its role's table (`CompiledTable::rename_plot`),
and fails the session where the plot has a vector that the table doesn't name,
or where the table names a vector that the plot doesn't hold, a vector that
ngspice writes twice kept twice: so that a reader never finds a vector that it
asks for missing only when it reads it, where the compile program named more
than ngspice saved. A plot of an analysis that its session records as failed is
held to its table alike where ngspice wrote a plot of the analysis's kind, of
the rows that it stored, and where its plot counts as not written, of another
kind or of no points, or none at all, it is the table's vectors exactly, its
sweep first, of no rows (step 12 of proposals/done/looks.md; "A session records
an analysis that ngspice aborted of a failure of the solve ..."). A capture's
plot is its table without the mark of no operating point (`no_operating_point`),
or that mark alone, which the deck writes where the operating point fails. A
session of several members shares each role's table, as its members' decks share
every line but their sources' values and their analyses, the analyses' saves
among the shared; but a member's capture saves its own nets inside instances
(`deck::captured`) and deletes them after, so where the members' captures save
different nets, each member's capture plot names a capture table of its own, its
saves beside the shared ones (batch.rs, `member_capture_tables`), and where they
save the same, the session keeps its one capture table, so that no session of
today's changes. A noise analysis's totals' table names no total of a resistor
written `noisy=0`, a switch's control's, which the deck saves as it saves every
resistor's but of which ngspice writes none (deck_tables.rs,
`DeckCard.noiseless`). The compile program reads `noisy=0` of the deck's own
cards alone: a PDK cell's pieces are of the cell's text, which it doesn't read
(`cell_devices` names a piece, not how the cell writes it), so it holds each
noisy, and a cell that writes a piece `noisy=0` gets a table that names a total
ngspice doesn't write. Neither PDK's ngspice models write one today (gf180mcuD's
and sky130A's `libs.tech/ngspice`); where one does, the solve program fails the
session, rather than a reader later, in words that name the plot's role and the
missing total, whose name holds its device's (`CompiledTable::rename_plot`:
`plot "..." (noise_totals): the request's table's vector "v(onoise_total.r.xdut.xr1.r0)" is not in the plot`).
Words that also named the cause would change the solve program, which reruns
every simulation, so they wait for its next change. A PDK whose cell writes one
would need the cell's noiseless pieces in its cards' facts. *Rejected:* a table
that may name more than its plot holds (the session would pass, and a reader of
a vector that ngspice didn't write would fail later, in another program's
words); one capture table of every member's saves (a member's plot lacks another
member's nets, and the session fails); a session of members whose captures
differ refused or split (the merge's key would change, and a member's session
with it).
