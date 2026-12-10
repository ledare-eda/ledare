<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: measuring a loop closed inside a block

Status: proposed on 2026-12-10. Nothing is built. It comes from the item that
[frame_fill.md](frame_fill.md) left open, "A loop closed inside a block", and
records the user's decisions of that day: the method, Tian's; the break, a
device's terminal; and a proposal of its own. One choice is the user's to make,
[A or B](#the-open-choice-a-or-b): before layout first, or before and after
layout from the start.

Ledare's LoopGain reads a fixture's net and source. It drives a follower in
unity feedback and makes the loop gain T / (1 − T) of the closed loop's response
T ([measurement_types.md](../measurement_types.md#ledares-library)). A loop that
closes inside the block under test passes through no net of the fixture, so
LoopGain can't measure it. This proposal adds a measurement that breaks such a
loop at a terminal of one of the block's devices and reads the loop gain there
from two AC analyses.

## What goes wrong today

fd_ota's common-mode feedback (CMFB) loop runs from `cm`, the outputs' mean that
RCa and RCb sense, to M11's gate. From M11's drain on `cmfb` it runs through
M13's diode to M16's gate, and from M16's drain on `tail` through both stages to
the outputs and back through RCa and RCb to `cm`
([fd_ota's circuit](../../blocks/fd_ota/README.md#the-circuit)). No net of the
fixture is on it.

- **Driving `vcm` misreads it.** It's the nearest a fixture gets: `vcm` is M12's
  gate, the CMFB pair's other input. Driving it moves M12's gate directly and
  M11's through the loop, and the pair's response to that comes out as loop
  gain. It also leaves out the sense's own pole, RCa and RCb into M11's gate.
  Read as T / (1 − T), it gives 43.6 dB at DC on gf180mcuD where the loop has
  78.6 dB ([below](#what-it-reads-of-fd_ota)).
- **So fd_ota's spec uses a stand-in.** Its `common_mode_loop` test kicks both
  outputs the same way and holds the common mode's settling to half an LSB
  ([fd_ota's spec](../../blocks/fd_ota/README.md#spec)). The README gives the
  loop's phase margin by hand, by Middlebrook's voltage injection at M11's gate.
  The section below shows that the injection reads it 6° high on gf180mcuD and
  17° high on sky130A. The README's sky130A row also predates #370, which
  resized sky130A's nulling resistors and split its loads' fingers on
  2026-12-10.

## The user's decisions

On 2026-12-10:

1. **Tian's method.** The measurement breaks the loop at one point and runs two
   AC analyses there, one with a series voltage injection and one with a shunt
   current injection, and combines them into the loop gain at the break. The
   result holds for any impedances on either side of the break and counts
   transmission through the break in both directions
   ([below](#the-loop-gain-at-a-break)).
   - *Rejected:* Middlebrook's single voltage injection. At M11's gate the
     gate's capacitance draws current at crossover from `cm`, which RCa and RCb,
     about 51 kΩ each, feed, so the injection isn't exact there.
   - *Rejected:* keeping only the transient stand-in.
2. **The break is a device's terminal,** as M11's gate. The measurement moves
   that terminal off its net onto a node of its own, with the injection between
   the two.
   - *Rejected:* a net and the terminals on its load side, more general but more
     to write.
   - *Rejected:* a break element drawn in the schematic. It would change the
     circuit's source and has no counterpart in the layout.
3. **A proposal of its own,** not a step of frame fill.

## The loop gain at a break

The derivation below is this proposal's own, from the break's two-port; no
external code is used. It follows the method of Tian, Visvanathan, Hantgan and
Kundert, "Striving for small-signal stability", IEEE Circuits and Devices
Magazine 17(1), 2001. The paper wasn't read for this proposal, so step 3
compares this formula with the paper's before the type lands
([open question 6](#open-questions)).

**The probe.** The device's terminal moves onto a node of its own, x, the
device's side of the break. The net it was on, y, is the net's side. A voltage
source V from y to x (x positive) carries a current i from x through it to y,
which is ngspice's `i(V)`. A current source I drives current into x. At the
operating point both are 0, so the operating point is the circuit's own.

**The rest of the circuit,** linear about its operating point, takes from the
probe the currents j into x and y:

```text
j_x = y11 v_x + y12 v_y          j_x = I − i
j_y = y21 v_x + y22 v_y          j_y = i            v_x − v_y = V
```

**Two runs** measure v_x and i, the voltage run with V = 1 and I = 0, and the
current run with V = 0 and I = 1:

```text
v_V = (y12 + y22) / Δ            i_V = (y12 y21 − y11 y22) / Δ
v_I = 1 / Δ                      i_I = (y21 + y22) / Δ
                                 Δ   = y11 + y12 + y21 + y22
```

**The loop gain** is

```text
S = v_V + i_I + 2 (i_V v_I − v_V i_I) = (y12 + y21) / Δ
T = S / (1 − S)                       = (y12 + y21) / (y11 + y22)
```

T is the transmission through the rest of the circuit from one side of the break
to the other, both ways round, over the admittances that the two sides present
to it:

- **1 + T = Δ / (y11 + y22),** which is 0 exactly where the closed loop's
  determinant is: the closed loop's poles are where T = −1, whatever the
  impedances.
- **It has no direction.** Swapping the sides swaps y11 with y22 and y12 with
  y21, which leaves T as it is. A drain, where the signal leaves the device,
  breaks as a gate does, where it enters.
- **At a terminal that draws no current,** y11 = y12 = 0, and T = y21 / y22 =
  −v_y / v_x of the voltage run alone, Middlebrook's single injection. At a
  gate, the two agree at DC and part as the gate's admittance y11 grows against
  y22. On fd_ota at crossover |y11 / y22| is 0.12 on gf180mcuD and 0.35 on
  sky130A, and Middlebrook's T is 0.9 dB and 2.4 dB low there, its phase 4.8°
  and 10.0° ahead.
- **Reverse transmission counts as loop transmission.** Middlebrook's double
  injection, 1 / (1 + T) = 1 / (1 + T_v) + 1 / (1 + T_i), gives (y21 − y12) /
  (y11 + y22 + 2 y12) instead. It subtracts y12 as reciprocal coupling, which
  gives it a direction. At fd_ota's gates |y12 / y21| ≤ 4.4e-5 at crossover and
  the two agree to 0.01°. At a drain, where the forward transmission is y12,
  double injection reads −6 dB.

The arithmetic is short. A test can solve the four admittances from the two runs
and hold S's formula to (y12 + y21) / (y11 + y22): in the probes below the two
agree to every digit printed.

### What it reads of fd_ota

Measured by hand in scratch with the repository's ngspice, on main at 6ee5699d2,
on the decks that Ledare compiles for fd_ota's `open_loop` measurement: the
follower, its outputs where they idle, at tt (gf180mcuD's `typical`, with
`res_typical` and `mimcap_typical`), 27 °C and the nominal supply. Each value is
the DC loop gain, the crossover and the phase margin, read as LoopGain reads
them (`gain.py`'s `figures`).

| Before layout | gf180mcuD | sky130A |
| -- | -- | -- |
| Through `vcm`, T / (1 − T) of the outputs' mean | 43.6 dB, 46.7 MHz, 65.6° | 32.7 dB, 42.0 MHz, 48.9° |
| Middlebrook's voltage injection at M11's gate | 78.6 dB, 40.4 MHz, 70.7° | 75.2 dB, 31.5 MHz, 66.4° |
| Tian's method at M11's gate | 78.6 dB, 43.9 MHz, 64.2° | 75.2 dB, 37.2 MHz, 49.1° |
| Middlebrook's voltage injection at M16's gate | 78.6 dB, 36.1 MHz, 78.2° | 75.2 dB, 34.0 MHz, 57.6° |
| Tian's method at M16's gate, M11's drain and M16's drain, each | 78.6 dB, 40.4 MHz, 69.2° | 75.2 dB, 37.2 MHz, 49.9° |

- **Middlebrook's error at crossover.** At M11's gate it reads the crossover 8 %
  low and the phase margin 6.5° high on gf180mcuD, and 15 % low and 17.3° high
  on sky130A. At M16's gate it reads 9.0° and 7.7° high. At a drain it reads
  nothing: −138 dB at M11's and −120 dB at M16's at DC on gf180mcuD.
- **Tian's method at a second break.** Three breaks agree to every digit
  printed. M11's gate reads 5.0° lower on gf180mcuD and 0.8° lower on sky130A.
  That difference is a second loop through M11's gate and not through the
  others: from M11's source, the CMFB tail `ct`, through M15's capacitance to
  its gate on `nbias`, the bias of the first stage's loads, and so back to the
  outputs. M15 is the only device between `ct` and `nbias`. Held still at AC by
  a 1 F capacitor to `vss`, which leaves the operating point as it is, `nbias`
  takes that loop away. Then M11's gate and M16's gate agree to 0.01° (57.9° and
  48.4°). With `ibias` held too, all four breaks agree to 0.01° (63.6° and
  48.6°), where Middlebrook's still reads 70.7° and 73.7° at the two gates on
  gf180mcuD.

So the method is exact at its break, and a break is a choice. T at a break is
the loop gain through that terminal with every other loop closed. A circuit of
one loop reads the same at every break. A circuit of several reads each break's
own, and every break's 1 + T has the same zeros.

| After layout, gf180mcuD | DC, crossover, phase margin |
| -- | -- |
| Through `vcm`, T / (1 − T) of the outputs' mean | 41.9 dB, 47.3 MHz, 49.5° |
| Middlebrook's voltage injection at M11's gate, fingers collapsed | 78.8 dB, 38.7 MHz, 55.3° |
| Tian's method at M11's gate, fingers collapsed | 78.8 dB, 40.8 MHz, 50.02° |
| Tian's method at M11's gate, mesh cut | 78.8 dB, 40.8 MHz, 50.00° |
| Tian's method at M16's gate, fingers collapsed | 76.0 dB, 37.4 MHz, 56.30° |
| Tian's method at M16's gate, mesh cut | 76.0 dB, 37.4 MHz, 56.19° |
| Tian's method at M11's drain, fingers collapsed | −520 at 1 Hz; 37.8 MHz, 56.2° |
| Tian's method at M16's drain, fingers collapsed | −340 at 1 Hz; 37.6 MHz, 56.0° |

The post-layout deck's M11 is two extracted cards, `X7` and `X102`, whose gates
sit on two nodes of `cm`'s wiring, `cm.t3` and `cm.t2`, 78 Ω apart and 185 Ω and
124 Ω from `cm`'s own node. M16 is eight cards, whose gates sit on eight nodes
of `cmfb`'s wiring, 72 Ω to 707 Ω apart. "Collapsed" moves every finger's
terminal onto the break's node, the net's side at the net's own node, the one
that a probe of the net reads. "Mesh cut" leaves the fingers where they are and
moves the net's own node's end of the resistors into the fingers' part of the
wiring onto the break's node, which keeps every parasitic
([below](#after-layout)).

- **What collapsing costs.** 0.02° at M11's gate and 0.11° at M16's.
- **The loop loses 14° after layout** at M11's gate, 64.2° to 50.0°, which the
  `common_mode_loop` test's kick passes. Middlebrook's injection reads 55.3° on
  the same deck.
- **Layout adds a loop.** After layout the breaks no longer agree at DC, and
  M11's and M16's drains read T negative at 1 Hz, positive feedback, their phase
  starting at −180°. A direct run, M11's drains held still, confirmed what the
  two runs' admittances gave: −0.86 mS on `cmfb`'s side at 1 Hz. Shorting the
  resistance of `vdd`'s wiring alone (1 mΩ in place of each of its 232
  resistors) takes it away. Then M16's gate, M11's drain and M16's drain agree
  again (79.5 dB, 55.9° to 56.0°), and M11's gate reads 49.8°, as the pattern
  before layout. So the supply's wiring closes a loop that the schematic doesn't
  have. Which devices close it wasn't traced.

**Not measured:** any corner but tt, 27 °C and the nominal supply; sky130A after
layout; a Monte Carlo sample; and the formula against the paper's.

**To repeat them:**

1. **Get the decks.** Build `//blocks/fd_ota:fd_ota_<pdk>_simulations_plan_0`,
   and `..._postlayout_simulations_plan_0`, with
   `--remote_download_outputs=all`, as the session requests are no top-level
   output. Take the request whose deck includes the `typical` sections and
   `.temp 27.0`. Set the sources' DC values to its nominal point's `alter`
   lines, and `VVAC`'s AC to 0.
2. **Break the loop.** Move the terminal to a node `bx` of its own, and bring
   the net out of the subcircuit as a port. Add `VINJ bx by DC 0 AC 1` and
   `IINJ 0 bx DC 0 AC 0`, then swap the two AC values.
3. **Run and combine.** Run `ac dec 40 1 10G` once with each AC setting, and
   combine `v(bx)` and `i(VINJ)` by the formula above.

## The type

**A new type, BrokenLoopGain, beside LoopGain, which stays as it is.** It
follows the user's decision of 2026-11-19 at LoopGain's split: a configuration
of the fixture that changes what is computed is another type, not a flag
([decisions/specs.md](../internal/decisions/specs.md#measurement-types), "A
measurement type measures one thing of one kind of fixture; ..."). LoopGain's
fixture is a follower whose response is T. BrokenLoopGain's is any fixture that
holds the block at an operating point where a loop passes through the named
terminal. A `broken_at` field on LoopGain would make one type compute T / (1 −
T) of a response, or Tian's T of a break, by whether a field is set.

```python
"cmfb_loop": broken_loop_gain(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    broken_at = "DUT.M11.g",
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
    doc = """
        The CMFB loop, broken at the CMFB pair's gate on cm: from the sense through the CMFB
        amplifier, M16 and both stages back to the sense, with the outputs where they idle.
    """,
),
```

- **The role, `ledare.Terminal`:** a terminal of a device inside the block under
  test, by its path, its instance's name, its device's and its terminal's,
  `DUT.M11.g`, a new message of roles.proto. A new kind of role is a new
  message, by the decision on roles (decisions/specs.md, "A type's roles are the
  fields of its parameters message whose types are ..."). The checker holds its
  first part to the fixture's block under test, as it holds a probe's. The
  runner's planning resolves the rest against the block, as it resolves a probe
  (ledare/sim/compile/probed.rs). It refuses, before any type runs, a device
  that the block lacks, a device that isn't a MOSFET, and a terminal other than
  `d`, `g` or `s`.

  - **A MOSFET's alone,** as no use needs another: a CMFB pair's, an error
    amplifier's or a mirror's gate. After layout a body is a well that many
    devices share, and a resistor's or a capacitor's extracted card has no place
    of its own ([below](#after-layout)).
  - **A device of a child block** is `DUT.X1.M3.g`, as a probe's path walks.

- **What it plans:** two simulations, each the AC analysis that its parameters
  state with a break at the terminal: one with a volt of AC in series, one with
  an ampere into the device's side. A break is a field of a simulation beside
  its drives, `Simulation.broken` in compile.proto, one at most.

- **What it reads:** of each analysis, the device's side's voltage and the
  current through the series source, the result's `AnalysisResult.broken` in
  protocol.proto. It makes T by the formula above.

- **What it reports:** `GainFigures` (gain.proto), as LoopGain does:

  - `dc_gain`, T's magnitude at the analysis's lowest frequency;
  - `unity_gain_frequency`, where it falls to 1;
  - `phase_margin`, 180° plus its phase there, unwrapped from the lowest
    frequency.

  A T whose real part at the lowest frequency is negative is positive feedback
  at DC, as M11's drain reads after layout. Its phase starts at ±180° and gives
  no margin. The call fails with an error that names the break and its T, rather
  than reporting a phase margin of a reference it doesn't have.

- **What it shows:** LoopGain's Bode figure (`gain.py`'s `_bode`), its caption
  naming the break.

**The name.** BrokenLoopGain, `broken_at`: the loop gain with the loop broken at
a terminal, a phrase designers use. Its words are open
([question 2](#open-questions)).

**In Rust.** Measurement types are Python today (`ledare_measurement` builds a
Python program), and the user's preference is Rust for new production code. The
protocol needs no Python: a type is a program that reads `Requests` and writes
`Responses` (protocol.proto), and the runner checks every result it reads
(decisions/specs.md, "A measurement type is a program of its own, ..."). The
Rust pieces it needs exist: the protocol's and the figure's protos
(`//ledare/spec/runner:protocol_rust_proto`, `:figure_rust_proto`) and the
reader of a result's plots (`waveforms_read`,
ledare/spec/measurements/plots.rs). What's missing is a Rust counterpart of
`program.serve`:

- the plan, extract and show calls, and `--describe`'s `Description`;
- the result's check against its fields' dimensions;
- a form of `ledare_measurement` that builds it, with an equivalent of the
  purity test, a Rust crate's dependencies held to an allowlist, as a
  measurement module's imports are;
- `gain.py`'s figures ported, the crossing of 0 dB interpolated in dB against
  the frequency's logarithm and the unwrapped phase, held to Python's on the
  same arrays.

The type itself is small: the formula, the figures, the plan. Whether the
harness comes first is [open question 3](#open-questions).

## Before layout

The same in A and B.

**The compile program edits the fixture,** as it edits it for a simulation's
drives (ledare/toolbox/ngspice/compile/adapt.rs, `driven`):
`broken(fixture, break)` beside it, on the same copy, renamed by its hash. Of a
schematic module, an instance's netlist:

- the device's terminal moves to a new net, named so that no net of the circuit
  can take its name;
- the module gains two ports, the net and the new one. Where the net is a port
  already, the instance's own connection serves. Each module on the path is
  copied and renamed, so that no other instance of a child shares the edit;
- the testbench gains the probe between the two: a voltage source and a current
  source, each 0 at DC, the run's one at 1 in AC. Ideal elements stay in the
  testbench, as circuit.proto holds them, and a deck saves the testbench's own
  nets and sources (ngspice decisions, "Simulations save only the testbench's
  nets and sources at the points of their analyses.");
- the bindings name the two nets and the source's current as the break's, never
  as the fixture's, and the runner decodes them into `AnalysisResult.broken`.

**One device, one node.** A schematic device is one card, its fingers `nf` and
its units `m`. The break takes all of them behind its node: on gf180mcuD M16's
four copies are one card of `m=4`, and on sky130A, whose fingers the netlister
writes as parallel devices, so are M11's four fingers. A break of one finger or
one unit isn't expressible, and no use needs it.

**Two runs, two decks.** The two simulations are of one structure. Today they
are two sessions: the solver shares a session between requests that differ only
in their testbench's sources' DC values, set by `alter`, and these differ in AC
values (ngspice decisions, "Requests that differ only in their testbenches' own
sources' DC values simulate in one solver session, ..."). A second session costs
a model load, about 1 s on sky130A. Extending the sharing to the probe's AC
magnitudes, 0 and 1, which `alter` writes exactly, would put both in one session
with one operating point. That's an optimisation for later. Both runs solve the
same netlist at 0 V and 0 A, so their operating points are the same.

## After layout

**What Ledare keeps today is enough for a MOSFET.** The extracted block's
fixture carries, by module (`Annotated` of compile.proto):

- its fingers' places (`Places`), each extracted card's name (`Place.instance`,
  `X7`) with the schematic MOSFET it is a finger of (`Place.device`, `M11`).
  `places::extracted` (ledare/spec/dut/places/places.rs) finds them from the
  channel's point that the extraction writes of each card, and checks each card
  against the drawn finger's device on its nets (decisions/signoff.md, "An
  extracted netlist says where each transistor is.");
- its source schematic (`Annotated.schematic`), whose nets name each terminal's
  net;
- and node names that say their net: `net_names::net` reads `cmfb` of `cmfb.t1`.

The extraction needs to keep nothing more. Every post-layout spec check finds
the places already, in its `Places` case.

**The edit on cards.** Of a module of cards, the compile program takes the cards
whose place is the named device, dummies not among them, and moves each one's
terminal onto the break's node:

- **a gate** is the card's gate;
- **a drain or a source** is the card's terminal on the schematic terminal's
  net, as extraction may swap a finger's drain and source. M11's `X102` has
  `cmfb` on its source;
- **the net's side** is the net's own node, `cm`, the node that a probe of the
  net reads.

This is the collapse of the table above. It drops the wiring between the
fingers' terminals, which on fd_ota is 0.02° and 0.11°. The cut keeps every
parasitic: it moves the net's own node's end of each resistor into a part of the
wiring that holds the device's terminals and no other device's. It needs a node
that separates them from the rest. The net's own node does at fd_ota's two
gates. None does at M11's drain, whose diffusion two off dummies share on the
same nodes. Which one B builds is [open question 4](#open-questions).

**What can fail.** A device that the schematic lacks is refused at planning,
before and after layout alike. After layout every schematic MOSFET has its
fingers, or the check's `Places` case records the extraction's error and the
break's call fails with it. A card of a passive has no place, so a break at one
is refused, before layout too, as one rule.

## The open choice: A or B

### A: before layout first, after layout later

**The API** is the one above. Before layout it works, in a spec's check before
layout and in a sweep. After layout, the compile program refuses a break of a
module of cards, naming the step that lifts it. So the check after layout of a
test that measures a BrokenLoopGain fails. A block with a layout can't hold one
in its spec until B, and fd_ota's spec stays as it is. A sweep, which checks
before layout, can measure the loop for fd_ota's sizing.

A variant, A′, would have the check after layout leave such a test out,
Unchecked, as the check before layout leaves an area test. That is a new state:
it runs through the planning, the report, the sign-off and qualification tables
and the views. It also needs a rule on whether it leaves the block finished.
`unsimulated` marks a block unfinished
([decisions/specs.md](../internal/decisions/specs.md#simulations-that-a-target-leaves-out)),
and finished blocks are checked by the same spec before and after layout. A′
would build that machinery for one step.

**What a block writer sees.**

- **What they name:** the terminal, `DUT.M11.g`.
- **Before layout:** the spec report's figures, the verification view's Bode
  figure, and the Spec line of the sign-off and qualification tables, as for any
  test.
- **After layout:** under A, the check's error, so in practice no such test in a
  finished block's spec. Under A′, the test Unchecked, with its reason.

**Pros.**

- A smaller first change. The role, the plan and result fields, the schematic
  edit and the type land and are used before the cards edit is settled.
- The before-layout measurement comes earlier, for sizing fd_ota and for the
  first LDO or bandgap.

**Cons.**

- fd_ota, which is finished, can't adopt it until B, or under A′ only with a
  check that skips its loop after layout. That is where the loop lost 14° on
  gf180mcuD.
- The API is shaped without the extracted case. Its per-finger drain and source,
  its dummies and its added loops are where B could still move it.
- Two rounds of docs and decisions. A′'s state is thrown away at B.

### B: before and after layout from the start

**The API** is the one above, alike before and after layout. A test that
measures a BrokenLoopGain is checked by both, and `after_layout(...)` narrows
its conditions or its samples as for any AC test. The same spec checks the
schematic and the extracted circuit, as decisions.md's "What a use requires of a
block is data, ..." holds.

**What a block writer sees.**

- **What they name:** the terminal alone. The multi-finger, multi-unit and
  extracted cases are the type's.
- **Before and after layout:** the figures in both reports, and the verification
  view's figure of each.
- **What can differ after layout:** a break that layout's wiring sends through
  another loop reads it. As above, fd_ota's drains turn to positive feedback
  after layout, which the type refuses. Its gates still read negative feedback.

**Pros.**

- One step to a measurement that a finished block's spec can hold.
- The check after layout reads the loop where it changes most, as fd_ota's 14°
  shows.
- The correspondence it needs exists.

**Cons.**

- A larger first change. The cards edit, its tests on an extracted fixture, and
  the collapse or the cut to settle first.
- A drain's or a source's break after layout depends on extraction's swaps and
  dummies, and a gate is the robust choice. The docs say so, and they say that a
  break is a choice.

## fd_ota's spec

In either option, once a break of an extracted block is supported:

- **The bench** gains the instance above, at M11's gate. It is the lowest phase
  margin of the breaks measured on both PDKs before layout, and on gf180mcuD
  after it, and it is where the sense enters the CMFB amplifier.
- **The spec** gains a test, `common_mode_loop_gain`, at the conditions of
  `frequency_response`, `pvt * passive_corners()`. It runs two AC analyses a
  condition where that test runs one, and that test runs all 225 conditions
  after layout on both PDKs. It holds `phase_margin` at least a requirement of
  fd_ota's own, `min_common_mode_phase_margin`.
  - **Not the stage's `min_phase_margin`** of 60°, which is the differential
    loop's, from the SAR ADC. At 60°, sky130A fails at tt before layout (49.1°)
    and gf180mcuD after layout (50.0°).
  - **The value is the user's,** or a resize ([question 5](#open-questions)).
- **The kick test stays,** as the requirement it is: the common mode within half
  an LSB of where it stood from the settling time on, after the DAC's kick. A
  phase margin doesn't bound a large-signal settling, nor M16's current when it
  slews. Its doc stops calling it a stand-in for the loop's stability.
- **The README** replaces its hand estimates with the test's, and drops the
  sky130A row that #370 outdated.

## Other blocks

- **The resistor-load preamplifier's replica bias.** M6 and M7, copies of the
  input pair, close a common-mode bias loop through `ibias` and M5's gate
  ([its README](../../blocks/resistor_preamp/README.md)). Nothing measures its
  stability today.
- **Blocks to come:**
  - an LDO's regulation loop, at its error amplifier's input gate;
  - a bandgap's amplifier loop, and its start-up's;
  - any fully differential amplifier's CMFB, as fd_ota's.
- **The OTA's `loop`,** a LoopGain of the follower, could break at M2's gate
  instead. It reads the same loop, and nothing needs it changed, so it isn't
  proposed.

## Where the code stands

Read on main at 6ee5699d2.

- **LoopGain and OpenLoopResponse** share library/gain.py's analysis, response
  and figures, and result in `GainFigures` (gain.proto). Each is a Python
  program that `ledare_measurement` builds (ledare/spec/measurements/library).
- **A simulation's plan** is analyses, probes, drives and kept quantities
  (`Simulation`, ledare/sim/compile/compile.proto). A type sees the testbench's
  own nets, sources and resolved probes (`FixtureView`, protocol.proto), and
  nothing of the block's devices.
- **Probes** resolve by one walk, before layout and after it
  (ledare/sim/compile/probed.rs; decisions/netlists_and_simulation.md, "Probes
  walk the circuit."). The runner's planning refuses a bad one before any type
  runs.
- **The compile program** applies drives on a copy of the fixture
  (ledare/toolbox/ngspice/compile/adapt.rs, `driven`, called by batch.rs and
  deck.rs), and binds the vectors that it saves (bindings.rs).
- **An extracted block's fixture** carries its places, its units, its scale of
  stress and its source schematic (`Annotated`). Its module's body is its cards
  (circuit.proto's `Cards`), each named as Magic numbered it.

## Steps

The work lands as changes for review in an order that keeps every test passing.

1. **The role and the break before layout.**
   - `ledare.Terminal` in roles.proto; the checker's recognition of it; the
     runner's resolution and refusals, a walk beside the probe's
     (ledare/sim/compile/terminal.rs).
   - `Simulation.broken` and `AnalysisResult.broken`.
   - The compile program's edit of a schematic module, its saves and bindings,
     and the runner's decoding.
   - Its tests are an ideal testbench of one loop, a transconductor into an RC
     with a capacitive gate and a coupling capacitor across the break, where T
     is known in closed form and the same at three breaks; and the refusals.
   - Under A, the compile program refuses a module of cards here.
2. **The Rust harness,** if the type is Rust ([question 3](#open-questions)).
   The program's calls, `--describe`, the result check, the Bazel form and its
   dependency allowlist, and `gain.py`'s figures ported and held to Python's.
3. **BrokenLoopGain.**
   - Its plan, extraction and show; the refusal of positive feedback at DC.
   - Its row in measurement_types.md's library and its role in bench_format.md.
   - A test on fd_ota's follower before layout that holds M11's gate, M16's gate
     and the drains to the table above.
   - The formula compared with the paper's.
4. **After layout** (B, or A's second stage).
   - The edit on cards through the places: per finger, a drain's or source's
     terminal found by its net; passives and bodies refused.
   - Its tests on an extracted fixture: fd_ota's gf180mcuD, whose collapse holds
     within 0.1° of the cut, and a refusal of a device without places.
5. **fd_ota.** The bench's instance, the test, the requirement, the kick test's
   doc and the README ([above](#fd_otas-spec)). Under A, after step 4.

## What it changes of the decisions

In [decisions/specs.md](../internal/decisions/specs.md), each by its first
words:

- "A type's roles are the fields of its parameters message whose types are ...":
  a fourth role, `ledare.Terminal` (1).
- "`MeasurementType` is an interface: ...": a plan's simulations break a
  terminal too (1).
- "A measurement type measures one thing of one kind of fixture; ...":
  BrokenLoopGain beside LoopGain, by the same rule (3).
- "A measurement type is a program of its own, ..." and "A type's modules are
  block code, which its purity test holds, ...": a type in Rust, and what holds
  its purity (2, if Rust).
- A new entry for BrokenLoopGain: Tian's method, the formula, the refusal, the
  break's choice, and the rejected alternatives under
  [Not proposed](#not-proposed) (3).

In
[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
a new entry beside "Probes walk the circuit.": a break moves a device's terminal
onto a node of its own, with the probe in the testbench (1), and, of an
extracted block, every finger that its places name (4).

In [the ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md):

- "Simulations save only the testbench's nets and sources at the points of their
  analyses.": a break's nets and source too (1);
- "Requests that differ only in their testbenches' own sources' DC values ...":
  unchanged, the two runs two sessions, until the sharing takes AC magnitudes.

In [decisions/signoff.md](../internal/decisions/signoff.md), "An extracted
netlist says where each transistor is.": the compile program reads the places
for a break too (4).

## Open questions

1. **A or B.** The user's, [above](#the-open-choice-a-or-b).

2. **The words.** BrokenLoopGain and `broken_at` say what is done. Two
   alternatives:

   - `LoopGainAt` with `terminal`, which reads oddly beside an instance's
     `at = pvt(...)`;
   - `InternalLoopGain`, which names where the break is, not the loop.

   ReturnRatio is avoided: Bode's return ratio is of a controlled source, the
   device-based quantity, and this is the loop-based one.

3. **The type's language.**

   - **Rust,** with the harness first (step 2): the user's preference for new
     production code, and a harness that a later port of LoopGain and
     OpenLoopResponse reuses.
   - **Python now,** about 60 lines on gain.py and the existing API, ported
     later with the two.

   The circuit edit is Rust either way, in the compile program.

4. **After layout: collapse or cut** (B, or A's step 4).

   - **The collapse** always applies and drops the wiring between the device's
     terminals: 0.02° and 0.11° on fd_ota.
   - **The cut** keeps every parasitic and applies where a node separates the
     device's terminals from the others. It doesn't apply at a drain that
     dummies share.

   The collapse is simpler and is what step 4 builds unless the user picks the
   cut, with or without the collapse where no cut exists.

5. **fd_ota's common-mode phase margin:** its value, or a resize to meet the
   stage's 60°.

6. **The formula against Tian's paper.** This proposal derives its formula and
   checks it numerically: the same T at four breaks of one loop, and the same as
   the two-port's (y12 + y21) / (y11 + y22). It didn't read the paper. Step 3
   compares them. Should they differ, the user's decision is the paper's method,
   and this section changes.

## Not proposed

- **LoopGain with `broken_at`:** [above](#the-type).
- **Middlebrook's double injection.** It uses the same two runs, gives the break
  a direction, and reads −6 dB at a drain. At a gate it agrees with Tian's.
- **The loop gain as an analysis of the simulator,** as a stability analysis of
  a commercial simulator does, the solver combining the two runs. That moves a
  measurement's arithmetic out of its type, where Ledare keeps it, into the
  simulator, and a plot holds the simulator's vectors, not a type's figures.
- **The probe inside the block's subcircuit.** Ideal elements stay in the
  testbench, and a source's current inside an instance is no vector that a deck
  saves today.
- **A probe a finger after layout,** each with its own injection. That is
  several breaks at once, for which one T isn't defined.
- **Bode's return ratio of M11's transconductance,** the device-based method. It
  needs the model's internals, and differs from the loop-based value where the
  device has several controlled sources, as a MOSFET has.
- **Breaking passives' terminals or bodies:** [above](#the-type).
