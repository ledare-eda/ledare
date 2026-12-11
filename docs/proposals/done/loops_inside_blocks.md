<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: measuring a loop closed inside a block

Status: done on 2026-12-11. Steps 1 to 4 are built and merged on main
([below](#steps)), and the durable decisions are recorded in
`docs/internal/decisions/` (specs.md, netlists_and_simulation.md, signoff.md and
blocks.md), in `ledare/toolbox/ngspice/docs/decisions.md`, and in
`docs/internal/decisions.md`'s summaries. The one question left open, fd_ota's
common-mode phase margin, was answered on 2026-12-11 ([below](#open-questions)):
a guard of 38° on gf180mcuD and 30° on sky130A, the stage's 60° unmet. A
redesign of fd_ota's CMFB loop to meet 60°, and a measurement of the
resistor-load preamplifier's replica bias loop, are left for later
([below](#left-for-later)). The sections below keep the proposal's text as
written before and during the work, its citations of the code as they stood
then.

Built across these pull requests, in step order:

- **#402 (`13ee610bb`):** the proposal.

- **#412 (step 1, `860475750`):** the role, `ledare.Terminal`; the break before
  layout, in one deck that runs both injections; and Tian's T, computed in the
  runner and carried in the result.

- **#414 (step 2, `b219537d1`):** the type, BrokenLoopGain, in Python. Its tests
  hold it on a loop of the measurement library's own rather than on fd_ota, as
  the user was changing fd_ota's sizes in separate work, so that no figure
  pinned to fd_ota's sizes of the day would break under them.

- **#416 (step 3, `e8d29b622`):** the break after layout, at an exact cut or
  refused. Its tests pin none of fd_ota's figures, for the same reason.

- **#436 (step 4, `a953d9039`):** fd_ota's test, `common_mode_loop_gain`, before
  and after layout, held by a guard of 38° on gf180mcuD and 30° on sky130A.
  fd_ota's own checks came with it.

The proposal came from the item that [frame_fill.md](frame_fill.md) left open,
"A loop closed inside a block", and records the user's decisions of 2026-12-10:

- the method, Tian's;
- the break, a device's terminal;
- a proposal of its own;
- before and after layout from the start;
- the type in Python;
- its name, BrokenLoopGain;
- after layout, an exact cut or a refusal;
- the framework, in Rust, does both injections and Tian's combination, and the
  type turns T into figures.

Ledare's LoopGain reads a fixture's net and source. It drives a follower in
unity feedback and makes the loop gain T / (1 − T) of the closed loop's response
T ([measurement_types.md](../../measurement_types.md#ledares-library)). A loop
that closes inside the block under test passes through no net of the fixture, so
LoopGain can't measure it. This proposal adds a measurement that breaks such a
loop at a terminal of one of the block's devices and reads the loop gain there
from two AC analyses.

## What went wrong before this proposal

This section describes fd_ota as the proposal found it, before step 4.

fd_ota's common-mode feedback (CMFB) loop runs from `cm`, the outputs' mean that
RCa and RCb sense, to M11's gate. From M11's drain on `cmfb` it runs through
M13's diode to M16's gate, and from M16's drain on `tail` through both stages to
the outputs and back through RCa and RCb to `cm`
([fd_ota's circuit](../../../blocks/fd_ota/README.md#the-circuit)). No net of
the fixture is on it.

- **Driving `vcm` misreads it.** It's the nearest a fixture gets: `vcm` is M12's
  gate, the CMFB pair's other input. Driving it moves M12's gate directly and
  M11's through the loop, and the pair's response to that comes out as loop
  gain. It also leaves out the sense's own pole, RCa and RCb into M11's gate.
  Read as T / (1 − T), it gives 43.6 dB at DC on gf180mcuD where the loop has
  78.6 dB ([below](#what-it-reads-of-fd_ota)).
- **So fd_ota's spec used a stand-in.** Its `common_mode_loop` test kicks both
  outputs the same way and holds the common mode's settling to half an LSB
  ([fd_ota's spec](../../../blocks/fd_ota/README.md#spec)). The README gave the
  loop's phase margin by hand, by Middlebrook's voltage injection at M11's gate.
  The section below shows that the injection reads it 6° high on gf180mcuD and
  17° high on sky130A. The README's sky130A row also predated #370, which
  resized sky130A's nulling resistors and split its loads' fingers on
  2026-12-10. The proposal's PR refreshed the README's table from the runs below
  and added Tian's method to it. Step 4 replaced that table with the test's
  figures.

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
4. **Before and after layout from the start.** A test that measures a
   BrokenLoopGain is checked before layout and after it, as every test of a
   finished block is. fd_ota adopts the test in its own spec.
   - *Why:*
     - the same spec checks the schematic and the extracted circuit
       (decisions.md, "What a use requires of a block is data, ...");
     - the loop changes most after layout, as fd_ota's 14° on gf180mcuD shows;
     - the correspondence that an extracted break needs exists already, in the
       extracted block's places.
   - *Rejected:* before layout first, after layout later. Until the later step,
     the check after layout would refuse the type, so neither fd_ota's spec nor
     that of any other block with a layout could hold it. Its writer's route
     would have been a target of its own without a layout: a `ledare_block` in
     fd_ota's package, `fd_ota_cmfb`, sharing fd_ota's schematic and its
     parameters and requirements files as `ota_low_offset` shares the OTA's
     schematic, with a bench and a spec of its own. fd_ota's own sweeps check by
     its spec, and `after_layout(...)` can't leave a test out after layout. That
     target would be declared now and removed later. The API would be shaped
     without the extracted case, and the docs and decisions would come in two
     rounds.
   - *Rejected:* the same with the check after layout leaving such a test out,
     Unchecked. That is a new state through the planning, the report, the tables
     and the views. It needs a rule on whether it leaves a block finished, and
     it would be thrown away later.
5. **The type in Python,** on library/gain.py and `ledare_measurement` as
   LoopGain is. The compile program's circuit edit stays Rust, and so, by
   decision 8, do the two injections and Tian's combination.
   - *Why:* measurement types are the one thing that the user plans to keep as a
     user-facing Python API. A user shouldn't need to compile code to write a
     measurement, and the user doesn't want to build a Starlark DSL or the like,
     which would have to reinvent numpy.
   - *Rejected:* Rust, with a new harness first: a Rust counterpart of
     `program.serve` and a form of the macro that builds it. The runner would
     have needed no change, as it calls any program that speaks the protocol.
6. **The name: BrokenLoopGain, with `broken_at`.** It is the loop gain with the
   loop broken at a terminal, a phrase designers use.
   - *Rejected:* `LoopGainAt` with `terminal`, which reads oddly beside an
     instance's `at = pvt(...)`.
   - *Rejected:* `InternalLoopGain`, which names where the break is, not the
     loop.
   - *Avoided:* ReturnRatio. Bode's return ratio is of a controlled source, the
     device-based quantity, and this is the loop-based one.
7. **After layout, an exact cut or a refusal.** `broken_at` breaks the extracted
   net at one node or wire that separates all of the device's fingers' terminals
   from the rest of the net, the cut nearest the terminal. It refuses where no
   such cut exists. Before layout nothing changes ([below](#the-cut)).
   - *Why:*
     - it keeps the exactness that Tian's method was chosen for;
     - its refusals fall where a break in one wire isn't well defined anyway;
     - the writer draws nothing.
   - *Rejected:* the collapse, every finger's terminal moved onto the break's
     node, reported as an approximation. It is small at a gate, 0.02° and 0.11°
     on fd_ota, but at a drain or a source it moves the operating point, 0.77 mV
     at M16's drains, an error with no bound.
   - *Rejected:* a cut drawn into the layout. The writer would mark the break
     with a small metal resistor that LVS enforces, whose terminal is the probe
     point, as the user reports Cadence's guidance does. It is exact, but it is
     a burden on the writer, and the break after layout would differ from the
     terminal before it. It stays a possible later addition, if refusals ever
     block a real block.
8. **The framework, in Rust, does both injections and Tian's combination, and
   returns T(f); the type, in Python, turns T into figures.** The type plans one
   simulation, which asks for the return ratio at the terminal. The compile
   program writes one deck that runs both AC injections at the break. The runner
   decodes both runs and computes T by the formula, beside the cut, and returns
   T(f) in the result ([below](#before-layout)).
   - *Why, in the user's words:*
     - the arithmetic that has to be exact sits next to the cut, and is tested
       once, in Rust, against a known answer;
     - one simulation instead of two, so the type doesn't coordinate two runs
       and pair their results.
   - *Not a reason:* shrinking the type's Python. The user accepts measurement
     logic in Python (decision 5), and doesn't want framework additions made
     only to shrink one measurement's code.
   - *Rejected:* the type running two simulations and combining them in Python.

## The loop gain at a break

The method is the loop-based two-port algorithm of Tian, Visvanathan, Hantgan
and Kundert, "Striving for small-signal stability", IEEE Circuits and Devices
Magazine 17(1), January 2001, pp. 31–41
(<https://kenkundert.com/docs/cd2001-01.pdf>). The derivation below is this
proposal's own, in the two-port terms that a simulator's results give, and
[below](#in-the-papers-terms) it is held to the paper's equations; no external
code is used.

**The probe.** The device's terminal moves onto a node of its own, x, the
device's side of the break. The net it was on, y, is the net's side. A voltage
source V from y to x (x positive) carries a current i from x through it to y,
which is ngspice's `i(V)`. A current source I drives current into x. Both are 0
at DC, and the edit only splits a node, before layout and by a cut after it
([below](#the-cut)), so the operating point is the circuit's own.

**The rest of the circuit,** linear about its operating point, takes from the
probe the currents j into x and y:

```text
j_x = y11 v_x + y12 v_y          j_x = I − i
j_y = y21 v_x + y22 v_y          j_y = i            v_x − v_y = V
```

**Two runs** measure v_x and i, the voltage run with V = 1 and I = 0, and the
current run with V = 0 and I = 1. In both runs every other source's AC value is
0 ([below](#before-layout)):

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
to it.

#### In the paper's terms

The paper's Fig. 7 has its v_inj in series in the wire and its i_inj from ground
into the e side. It reads v_e on that side and i_f on the other. Its e side is
x, v_e is v_x, and i_f is −i. Its two runs (Eqs. 22 and 23) give A = −i_I, B =
−i_V, C = v_I and D = v_V, and its Eq. 30,

```text
T = [2 (AD − BC) − A + D] / [2 (BC − AD) + A − D + 1],
```

is S / (1 − S) term for term. The paper calls it the true return ratio, (k1 +
k3) / (Ye + Yf) (Eq. 20). It is the sum of two parts (Eqs. 31 and 32): the
normal return ratio, y21 / (y11 + y22), the forward transmission alone, which
Middlebrook's null double injection measures; and the reverse return ratio, y12
/ (y11 + y22).

#### What T is, and what it isn't

- **Exact at its break.** It assumes three things:

  - the circuit is linear about one operating point, the same in both runs and
    the circuit's own;
  - the rest of the circuit is a well-posed two-port at the break, with y11 +
    y22 ≠ 0;
  - nothing but the probe excites it.

  Given these, it holds for any impedances on either side and counts reverse
  transmission.

- **A reduced characteristic ratio, not every pole.** 1 + T = Δ / (y11 + y22):
  the closed loop's determinant over a reference that the broken circuit gives.

  - Its zeros are closed-loop natural frequencies. But a mode that the break
    doesn't see, or one that cancels between Δ and the reference, isn't among
    them.
  - A zero of the reference, a mode of the broken circuit, is a pole of T.

  So T judges the loops through its break with every other loop closed. It
  doesn't by itself show every pole of the closed circuit.

- **The critical wire.** The paper's algorithm "applies definitely to a
  single-loop feedback network and a multiloop feedback network in which a
  critical wire can be located to break all return loops" (p. 36). Broken there,
  the rest has no feedback, so its reference has no unstable modes, and T's
  Nyquist reading judges the whole network. fd_ota has no such wire:

  - before layout, a second loop through `nbias` passes M11's gate and not M16's
    ([below](#what-it-reads-of-fd_ota));
  - after layout, the supply's wiring couples more.

  There, a break's margin is the margin of the loops through it, and the
  stability of the others is judged otherwise, as fd_ota's kick test judges the
  circuit's settling as a whole.

- **No direction.** Swapping the sides swaps y11 with y22 and y12 with y21,
  which leaves T as it is. A drain, where the signal leaves the device, breaks
  as a gate does, where it enters.

- **At a terminal that draws no current,** y11 = y12 = 0, and T = y21 / y22 =
  −v_y / v_x of the voltage run alone, Middlebrook's single injection. At a gate
  the two agree at DC, and part as the gate's admittance y11 grows against y22.
  On fd_ota at crossover |y11 / y22| is 0.12 on gf180mcuD and 0.35 on sky130A.
  Middlebrook's T is 0.9 dB and 2.4 dB low there, and its phase 4.8° and 10.0°
  ahead.

- **Reverse transmission counts.** The normal return ratio alone ignores y12,
  which gives the break a direction:

  - at fd_ota's gates |y12 / y21| ≤ 4.4e-5 at crossover, and it agrees with T to
    0.01°;
  - at a drain the forward transmission is y12, and |y21 / y12| is below 1e-7
    there, so the normal ratio reads nothing.

#### Holding the arithmetic to a known answer

**A circuit of known two-port.** An ideal loop across a break:

- a conductance and a capacitance from each side to ground, and 0.5 pF across
  the break;
- a forward path through an internal node with a pole of its own;
- a reverse transconductance of 50 µS from the net's side to the device's.

The reverse transmission is 0.35 of the forward at crossover, and up to 1.25 of
it over the sweep. Reduced to the break, the circuit's own nodal matrix gives
its four admittances. The two runs match them to 6e-16, and T to 1.3e-14,
relative: 36.42 dB, 1.156 MHz, 60.66°. The paper's Eq. 30 on its A, B, C and D
gives the same, and its Eqs. 31 and 32 sum to it. Two readings miss it: the
normal return ratio reads 80.68°, and Middlebrook's single injection 108.7°.
Step 1 made this circuit its test.

**Four breaks of one loop** are a consistency check
([below](#what-it-reads-of-fd_ota)). A circuit of one loop reads the same at
every break, which fd_ota with its bias nets held still does.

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
- **Tian's method at a second break,** a consistency check. Three breaks agree
  to every digit printed. M11's gate reads 5.0° lower on gf180mcuD and 0.8°
  lower on sky130A. That difference is a second loop through M11's gate and not
  through the others: from M11's source, the CMFB tail `ct`, through M15's
  capacitance to its gate on `nbias`, the bias of the first stage's loads, and
  so back to the outputs. M15 is the only device between `ct` and `nbias`. Held
  still at AC by a 1 F capacitor to `vss`, which leaves the operating point as
  it is, `nbias` takes that loop away. Then M11's gate and M16's gate agree to
  0.01° (57.9° and 48.4°). With `ibias` held too, all four breaks agree to 0.01°
  (63.6° and 48.6°), where Middlebrook's still reads 70.7° and 73.7° at the two
  gates on gf180mcuD.

So a break is a choice. T at a break is the loop gain through that terminal with
every other loop closed. A circuit of one loop reads the same at every break. A
circuit of several reads each break's own.

| After layout, gf180mcuD | DC, crossover, phase margin |
| -- | -- |
| Through `vcm`, T / (1 − T) of the outputs' mean | 41.9 dB, 47.3 MHz, 49.5° |
| Middlebrook's voltage injection at M11's gate, fingers collapsed | 78.8 dB, 38.7 MHz, 55.3° |
| Tian's method at M11's gate, fingers collapsed | 78.8 dB, 40.8 MHz, 50.02° |
| Tian's method at M11's gate, the cut | 78.8 dB, 40.8 MHz, 50.00° |
| Tian's method at M16's gate, fingers collapsed | 76.0 dB, 37.4 MHz, 56.30° |
| Tian's method at M16's gate, the cut | 76.0 dB, 37.4 MHz, 56.19° |
| Tian's method at M11's drain, fingers collapsed | T = −520 at 1 Hz; 37.8 MHz; no margin |
| Tian's method at M16's drain, fingers collapsed | T = −340 at 1 Hz; 37.6 MHz; no margin |

The post-layout deck's M11 is two extracted cards, `X7` and `X102`, whose gates
sit on two nodes of `cm`'s wiring, `cm.t3` and `cm.t2`, 78 Ω apart and 185 Ω and
124 Ω from `cm`'s own node. M16 is eight cards, whose gates sit on eight nodes
of `cmfb`'s wiring, 72 Ω to 707 Ω apart.

- **"The cut"** is the edit that the user chose ([below](#the-cut)). It leaves
  the fingers where they are, and moves the net's own node's end of the
  resistors into the fingers' part of the wiring onto the break's node, which
  keeps every parasitic.

- **"Collapsed"** is the rejected alternative. It moves every finger's terminal
  onto the break's node, the net's side at the net's own node, the one that a
  probe of the net reads. At the drains, where no cut exists, it is the only
  reading.

- **What collapsing would cost.** At a gate, which draws no DC current,
  collapsing leaves the operating point as it is. It moves the margin by 0.02°
  at M11's gate and 0.11° at M16's, two gates on one deck. At a drain it carries
  the fingers' DC current past their wiring: collapsing M16's drains moves
  `tail.t1`'s operating point by 0.77 mV, so a collapsed drain's T isn't the
  circuit's own. No cut exists at M11's drain ([below](#the-cut)).

- **The loop loses 14° after layout** at M11's gate, 64.2° to 50.0°, which the
  `common_mode_loop` test's kick passes. Middlebrook's injection reads 55.3° on
  the same deck.

- **A coupling through the supply's wiring.** After layout, M11's drain, its
  fingers collapsed, reads T = −520 at 1 Hz, where its gate reads +8700. Its
  phase starts at −180°.

  - A direct run, M11's drains held still, confirms the two runs' admittances:
    Re(y11 + y22) is −0.86 mS at 1 Hz.
  - With 1 F across each of the 232 resistors of `vdd`'s wiring, the operating
    point doesn't change. T then reads +9090 − 2100j, and Re(y11 + y22) is +0.21
    mS.
  - Re(y12 + y21) stays positive throughout, 0.45 S and 2.09 S.

  That points to a coupling through the supply's wiring at low frequency, which
  the schematic doesn't have. Which devices close it wasn't traced.

**Not measured:** any corner but tt, 27 °C and the nominal supply; sky130A after
layout; a Monte Carlo sample.

**To repeat them:**

1. **Get the decks.** Build `//blocks/fd_ota:fd_ota_<pdk>_simulations_plan_0`,
   and `..._postlayout_simulations_plan_0`, with
   `--remote_download_outputs=all`, as the session requests are no top-level
   output. Take the request whose deck includes the `typical` sections and
   `.temp 27.0`. Set the sources' DC values to its nominal point's `alter`
   lines, and `VVAC`'s AC to 0 in both runs.
2. **Break the loop.** Move the terminal to a node `bx` of its own, and bring
   the net out of the subcircuit as a port. Add `VINJ bx by DC 0 AC 1` and
   `IINJ 0 bx DC 0 AC 0`, then swap the two AC values.
3. **Run and combine.** Run `ac dec 40 1 10G` once with each AC setting, and
   combine `v(bx)` and `i(VINJ)` by the formula above.

## The type

**A new type, BrokenLoopGain, beside LoopGain, which stays as it is.** It
follows the user's decision of 2026-11-19 at LoopGain's split: a configuration
of the fixture that changes what is computed is another type, not a flag
([decisions/specs.md](../../internal/decisions/specs.md#measurement-types), "A
measurement type measures one thing of one kind of fixture; ..."). LoopGain's
fixture is a follower whose response is T. BrokenLoopGain's is any fixture that
holds the block at an operating point where a loop passes through the named
terminal. A `broken_at` field on LoopGain would make one type compute T / (1 −
T) of a response, or Tian's T of a break, by whether a field is set.

```python
"cmfb_loop": broken_loop_gain(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    broken_at = "DUT/M11.g",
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
  `DUT/M11.g`, a new message of roles.proto. A new kind of role is a new
  message, by the decision on roles (decisions/specs.md, "A type's roles are the
  fields of its parameters message whose types are ..."). The path is written as
  a device's terminal is in a path since probes' paths took a slash
  ([looks.md](../looks.md#a-probes-path-is-written-with-a-slash), and its
  `i("DUT/M1.d")`): the instances joined by a slash and the terminal as a pin is
  written, `DUT/X1/M3.g`. This proposal first wrote it with dots, `DUT.M11.g`,
  before that change landed.

  - **Its lookup is its own, not a probe's.** A probe's path may name a dotted
    net, as the drawing parser names an unlabelled net after a terminal, `M1.d`:
    the probe `DUT/M1.d` is that net (ledare/sim/compile/probed.rs). A
    terminal's path names no net: its walk follows the schematic's instances
    (`DUT`, then `X1`), takes the device that the last part names of that module
    and the terminal of the device, and refuses anything else, so that the
    terminal `DUT/M1.d` is M1's drain.
  - **The same identity after layout.** The walk finds a schematic identity, the
    instance path and the device, `X1/M3`. That is the flattened name of the
    device that an extracted block's places give each finger (`Place.device`),
    so the same lookup gives the fingers after layout ([below](#after-layout)).
  - **Its checks.** The checker holds its first part to the fixture's block
    under test, as it holds a probe's. The runner's planning resolves the rest
    against the block's schematic. Before any type runs, it refuses a device
    that the block lacks, a device that isn't a MOSFET, and a terminal other
    than `d`, `g` or `s`.
  - **A MOSFET's alone,** as no use needs another: a CMFB pair's, an error
    amplifier's or a mirror's gate. After layout a body is a well that many
    devices share, and a resistor's or a capacitor's extracted card has no place
    of its own ([below](#after-layout)).

- **What it plans:** one simulation, the AC analysis that its parameters state,
  which asks for the return ratio at the terminal: `Simulation.broken` in
  compile.proto, beside the simulation's drives, one at most. The framework runs
  both injections and combines them ([decision 8](#the-users-decisions);
  [below](#before-layout)).

- **What it reads:** T(f), the framework's return ratio at the break, a complex
  response over the analysis's frequencies, the result's `AnalysisResult.broken`
  in protocol.proto. It reads no per-run vector, as the result exposes none.

- **What it reports:** `GainFigures` (gain.proto), as LoopGain does:

  - `dc_gain`, T's magnitude at the analysis's lowest frequency;
  - `unity_gain_frequency`, where it falls to 1;
  - `phase_margin`, 180° plus its phase there, unwrapped from a reference that
    the sweep establishes.

  **The phase reference is established, not assumed.** The type takes T's phase
  at the sweep's lowest frequency as its reference only where T there is real
  and positive. Its tolerance for that is a constant that its docs state, 5°
  (`REFERENCE_TOLERANCE_DEGREES`), where fd_ota's T at 1 Hz is at −0.01°.
  Otherwise the margin is unavailable:

  - T negative there is positive feedback at DC, as M11's collapsed drain reads
    after layout;
  - T not yet real there is a sweep that starts above the loop's dominant pole,
    whose ordinary phase lag can also put T's real part below 0.

  An unavailable margin leaves `phase_margin` unset. An expectation that reads
  it records that as its error, as LoopGain's unset figures are recorded, and
  the type's figure says why. As built, after review:

  - the figure gives T's phase at the start and asks for a lower start, naming
    neither cause, which one point can't tell apart;
  - the sweep's start well below the dominant pole is a precondition that the
    docs state, as one point's phase can't tell 0° from −360°;
  - where |T| falls through 1 more than once, each fall has a margin of its own,
    so the margin is unset there too, and the figure names each fall.

- **What it shows:** LoopGain's Bode figure (`gain.py`'s `broken_loop_figure`,
  by the `_bode` that `loop_figure` draws), its caption naming the break and,
  where the margin is unset, why.

**The name** is BrokenLoopGain, with `broken_at`, by the user's decision
([6](#the-users-decisions)).

**In Python,** by the user's decision ([5](#the-users-decisions)):
library/broken_loop_gain.py and its proto, declared by `ledare_measurement` as
LoopGain is, held by its purity test.

- It plans one simulation and reads T. Of T it does the rest: the established
  phase reference, with the margin left unset without one; `GainFigures`, by
  gain.py's `sweep` and `figures` where they apply; and the Bode figure, by
  gain.py's `broken_loop_figure`.
- The circuit edit, the two injections and Tian's combination aren't the type's.
  They are the framework's, in Rust ([below](#before-layout)).

## Before layout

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
  source, each 0 at DC. Ideal elements stay in the testbench, as circuit.proto
  holds them, and a deck saves the testbench's own nets and sources (ngspice
  decisions, "Simulations save only the testbench's nets and sources at the
  points of their analyses.");
- the bindings name the device side's voltage and the source's current of each
  run as the break's, never as the fixture's.

**Only the probe excites the circuit.** In both runs the compile program sets
the AC value of every other independent source of the fixture to 0, keeping its
DC value and every termination, as the paper's algorithm deactivates the
network's inputs first.

- **Why it's needed.** A fixture made for other measurements drives AC that the
  break's instance doesn't know of: fd_ota's follower drives `VAC` at 1 V AC
  (fd_ota.bench). Left on in both runs, it moves the reading. After layout on
  gf180mcuD, M11's gate reads 65.2 dB at DC in place of 78.8 dB; the crossover
  and the margin are as they were. Before layout the symmetric circuit keeps the
  differential drive off `cm`, so nothing moves.
- **Its test (step 1, in Rust)** is a fixture that drives AC into the loop
  itself: the OTA's `in_use` follower (blocks/ota/ota.bench), whose `VIN` drives
  `inp` at 1 V AC, broken at M2's gate on `inn`. Its T must be the same as with
  `VIN`'s AC zeroed by hand.

**One device, one node.** A schematic device is one card, its fingers `nf` and
its units `m`. The break takes all of them behind its node: on gf180mcuD M16's
four copies are one card of `m=4`, and on sky130A, whose fingers the netlister
writes as parallel devices, so are M11's four fingers. A break of one finger or
one unit isn't expressible, and no use needs it.

**One simulation, one deck, both runs.** The compile program writes one deck
that runs the simulation's AC analysis twice at the break:

- first with the series volt, the current source's AC at 0;
- then, its sources' AC values set by `alter` or an equivalent within the deck,
  with the ampere into the device's side, the voltage source's AC at 0.

Every other source's AC is 0 in both. Both runs solve one netlist at 0 V and 0
A, in one session, so their operating points are the same. The scratch runs
above used two decks. Step 1 found that one deck's `alter` of an AC magnitude
works in the pinned ngspice: `alter <source> acmag = <value>` before each run,
both sources' magnitudes set each time, gave the bilateral circuit's two decks'
runs to every digit that ngspice writes, so the deck uses it (the ngspice
decisions, "A simulation that breaks a loop runs its AC analysis twice in its
deck, ..."). The kernel runs no line that the deck's words don't recognize, so
the new line changed the kernel, and every solver action reran once.

**The runner computes T,** in Rust, beside the cut. Its decoding reads both
runs' device-side voltage and series current, and computes T = S / (1 − S) by
the formula ([above](#the-loop-gain-at-a-break)). It returns T(f) in the result,
`AnalysisResult.broken`, a complex response over the analysis's frequencies, in
place of the raw voltage and current.

- **The formula lives once,** in a module beside the terminal's walk
  (ledare/sim/compile/broken.rs). The runner's decoding (`spec_decode`) and the
  framework's decode extension, for in-process callers, both link it, so a
  type's program and an in-process caller read one T.
- **T needs a home in the result.** A result names its analyses' plots and holds
  none of their values (decisions/specs.md, "A request of a type's calls has one
  form of a result, ..."). T is computed, not a vector of ngspice's plot. So
  either the result carries T's values, the one computed series that a result
  holds, which revises that decision; or the runner writes T into a plot of its
  own, which the result names as it names the solver's. Step 1 chose the first
  and revised the decision: T is an AC analysis's series, some 3 KB of 201
  points, which no file holds, where the decision's reasons, a request's 2 GiB
  and a second copy of a plot, are of the plots' own vectors; a plot of the
  runner's own would be one that no solver wrote, in a results directory of the
  runner's actions, which every type's program and view would be given, and a
  vector of no plot in the in-process callers' reader of memory.
- **Its tests are Rust's,** of the framework's T directly:
  - the bilateral circuit ([above](#holding-the-arithmetic-to-a-known-answer)),
    held to its nodal matrix;
  - the OTA's `in_use` follower broken at M2's gate, held to the same with
    `VIN`'s AC zeroed by hand.

## After layout

**What Ledare keeps today is enough for a MOSFET.** The extracted block's
fixture carries, by module (`Annotated` of compile.proto):

- its fingers' places (`Places`), each extracted card's name (`Place.instance`,
  `X7`) with the schematic MOSFET it is a finger of, by its flattened name
  (`Place.device`, `M11`, or `X1/M3` in a child);
- its source schematic (`Annotated.schematic`), whose nets name each terminal's
  net;
- and node names that say their net: `net_names::net` reads `cmfb` of `cmfb.t1`.

**Where the finger ownership comes from.** The places are made when the
block-under-test program prepares the extracted block
(`//ledare/spec/dut:block_under_test`). Its `places::extracted`
(ledare/spec/dut/places/places.rs) matches the channel's point that the
extraction writes of each card to a finger of the drawn cell, and checks the
card against the drawn finger's device on its nets (decisions/signoff.md, "An
extracted netlist says where each transistor is."). The extraction needs to keep
nothing more.

**The edit on cards.** The compile program takes the cards whose place is the
named device, dummies not among them. Of each it finds the terminal:

- **a gate** is the card's gate;
- **a drain or a source** is the card's terminal on the schematic terminal's
  net, as extraction may swap a finger's drain and source. M11's `X102` has
  `cmfb` on its source.

#### The cut

By the user's decision ([7](#the-users-decisions)), the edit breaks the loop at
an exact cut in the extracted net: one node or one wire of the net's wiring that
separates every one of the device's fingers' terminals from the rest of the net,
which is every other device's terminal on it and the block's port where the net
is one.

- **The edit.** At a node, the cards and the resistors on the device's side move
  that end onto the break's node. At a wire, the resistor's device-side end
  does.

- **Exact.** Each card, resistor and capacitor keeps its value and its nodes but
  the one end that the cut moved. With the probe at 0 V and 0 A, the circuit
  rejoined is the extracted circuit exactly, its operating point and its
  parasitics as they were.

- **Which cut.** The cut is chosen deterministically: the one nearest the named
  terminal, whose device side holds the fewest nodes of the wiring, a tie going
  to the node or wire first by name.

  - That is normally where the device's gate strap meets the net, so the strap's
    own resistance is on the device side, in the loop as the layout draws it.
  - It is a real effect of the layout, and the comparison before and after
    layout shows it as one.
  - Where every finger sits on one node that no other device shares, the cut
    splits that node itself.

- **When it refuses.** Where no such cut exists, the break's call fails, and the
  refusal names what to break instead: the device's other terminals that a cut
  separates, off the block's supplies, or, where none has one, a terminal of
  another device on the loop. A gate alone is no answer: in review, 20 of 105
  gates sampled of the repository's extractions had no cut, mirrors' and bias
  nets' whose fingers interleave with another device's. That happens in two
  ways:

  - the fingers reach the rest of the net by more than one path, and the refusal
    names the parallel paths;
  - another device shares the fingers' nodes, as two off dummies share M11's
    drain diffusion, and the refusal names the shared nodes and the devices.

  Those are the places where a break in one wire isn't well defined anyway: no
  single wire carries the loop there, which is Tian's critical-wire condition
  ([above](#what-t-is-and-what-it-isnt)) at the scale of one net.

- **On fd_ota,** `cm`'s own node is the cut nearest M11's gates, and `cmfb`'s
  the one nearest M16's: 50.00° and 56.19° after layout on gf180mcuD. M11's
  drain is refused.

- **Before layout nothing changes.** The break is the device's terminal, with
  all of the device's units behind it ([below](#before-layout)).

*For context:* the user's sources from Cadence's community forum acknowledge the
failure that a cut over every finger avoids. When extraction splits a
multi-finger transistor into several devices, a probe on one extracted terminal
no longer intercepts the whole feedback path:

- <https://community.cadence.com/cadence_technology_forums/f/custom-ic-design/43604/ability-to-run-stb-analysis-without-editing-schematic-to-place-iprobe/1365777>
- <https://community.cadence.com/cadence_technology_forums/f/custom-ic-design/59088/analysis-on-the-extracted-view>

This proposal didn't read them. The exact cut takes every finger of the named
device, by its places, which is why it avoids that failure.

**What can fail.**

- **A device that the schematic lacks** is refused at planning, before and after
  layout alike.
- **A missing or ambiguous finger mapping** fails the break's call. A card
  without a channel point, two cards in one channel, a card in no channel, or a
  card of other nets than its channel's device fails the `Places` case, which
  the check records already. What the places leave the break, it names: a block
  without places, a device that no place names, a place of a card that the block
  lacks or of no MOSFET's card, a card that two places name, and a finger whose
  terminal isn't on the device's net.
- **No exact cut,** as above: the refusal names the parallel paths or the shared
  nodes, and what to break instead.
- **A passive's card** has no place, so a break at one is refused, before layout
  too, as one rule.

## Before and after layout

By the user's decision ([4](#the-users-decisions)), a test that measures a
BrokenLoopGain is checked before layout and after it, alike. The existing subset
API applies: `after_layout(...)` narrows its conditions or its samples as for
any AC test.

**What a block writer sees.**

- **What they name:** the terminal alone. The multi-finger, multi-unit and
  extracted cases are the type's, and they draw nothing.
- **Before and after layout:** the figures in both reports, and the verification
  view's figure of each.
- **What can differ after layout:**
  - the gate strap's resistance, on the device's side of the cut;
  - a loop that layout's wiring couples to the break, which it reads;
  - a refusal where no exact cut exists, naming why, as at M11's drain.

**What it costs.** A larger first change than a schematic-only start: the cards
edit, the cut's search and its refusals, and their tests on an extracted
fixture. After layout a drain or a source is refused wherever a dummy shares its
diffusion. A gate is the robust choice, and the docs say so.

## fd_ota's spec

fd_ota adopted the test in its own spec, measured before and after layout, at
step 4:

- **The bench** gained the instance above, at M11's gate, `cmfb_loop`. It is the
  lowest phase margin of the breaks measured on both PDKs before layout, and on
  gf180mcuD after it, and it is where the sense enters the CMFB amplifier.
- **The spec** gained a test, `common_mode_loop_gain`, at the conditions of
  `frequency_response`, `pvt * passive_corners()`, all 225 of them before and
  after layout on both PDKs, as that test has no subset after layout. It runs
  two AC analyses a condition where that test runs one. It holds `phase_margin`
  at least a requirement of fd_ota's own, `min_common_mode_phase_margin`.
  - **Not the stage's `min_phase_margin`** of 60°, which is the differential
    loop's, from the SAR ADC.

  - **A guard against regressions, by the user's decision of 2026-12-11:** 38°
    on gf180mcuD and 30° on sky130A, in both layouts' requirement files, just
    below the worst after layout ([the open question](#open-questions)). The
    worst of the 225 conditions:

    |  | gf180mcuD | sky130A |
    | -- | -- | -- |
    | Before layout, either layout | 57.0° (ss, ll, 125 °C, 3.63 V) | 39.5° (fs, hl, 27 °C, 1.95 V) |
    | `fd_ota` after layout | 43.4° (ff, hl, −40 °C, 3.63 V) | 33.3° (fs, hl, 125 °C, 1.95 V) |
    | `fd_ota_top_to_bottom` after layout | 39.8° (ff, hl, −40 °C, 3.63 V) | 31.4° (fs, hl, 125 °C, 1.95 V) |

    So the hand figures at tt above aren't the loop's worst: the corners, a low
    capacitor corner above all, take it 7 to 10° lower before layout.
- **The kick test stayed,** as the requirement it is: the common mode within
  half an LSB of where it stood from the settling time on, after the DAC's kick.
  A phase margin doesn't bound a large-signal settling, nor M16's current when
  it slews. Its doc no longer calls it a stand-in for the loop's stability.
- **The README** replaced its hand figures with the test's, and gives why 60° is
  unmet
  ([its section](../../../blocks/fd_ota/README.md#the-cmfb-loops-phase-margin)).

## Other blocks

- **The resistor-load preamplifier's replica bias.** M6 and M7, copies of the
  input pair, close a common-mode bias loop through `ibias` and M5's gate
  ([its README](../../../blocks/resistor_preamp/README.md)). Nothing measured
  its stability when this proposal closed, which is left for later
  ([below](#left-for-later)).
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

The work landed as changes for review in an order that kept every test passing.
Step 2's public API spec, `looped_follower`, was the type's first spec, and step
4's was the first block's.

1. **The role, the break before layout, and T.** Built on 2026-12-10.
   - `ledare.Terminal` in roles.proto, and the checker's recognition of it.
   - The terminal's own walk (ledare/sim/compile/terminal.rs), the runner's
     resolution and its refusals. Its tests include a dotted net spelled as a
     terminal's path, `DUT/M1.d` beside a net named `M1.d`, which the walk reads
     as M1's drain, and a device of a nested instance, `DUT/X1/M3.g`.
   - `Simulation.broken` and `AnalysisResult.broken`, T(f), and T's home in the
     result ([above](#before-layout)).
   - The compile program's edit of a schematic module, in Rust: one deck that
     runs both injections, the other sources' AC values zeroed, the saves and
     bindings. Until step 3 it refused a module of cards, naming that step.
   - The runner's decoding of both runs, and Tian's combination in Rust
     (ledare/sim/compile/broken.rs), linked by `spec_decode` and the framework's
     decode extension.
   - Its tests, in Rust, of the framework's T:
     - the bilateral circuit [above](#holding-the-arithmetic-to-a-known-answer),
       held to its nodal matrix;
     - the OTA's `in_use` follower broken at M2's gate, held to the same with
       `VIN`'s AC zeroed by hand;
     - and the refusals.
2. **BrokenLoopGain,** in Python on gain.py and `ledare_measurement`. Built on
   2026-12-10.
   - Its plan of one simulation, its reading of T, its figures and its show. The
     measurement API gains what it needs: `Fixture.terminal`,
     `Simulation.broken` and `Result.broken`, which reads T of the result and
     compares it bit for bit.
   - Its established phase reference, and the margin unavailable without one, 5°
     either way of real and positive, or where |T| falls through 1 more than
     once.
   - Its row in measurement_types.md's library and its role in bench_format.md.
   - Its tests (library/broken_loop_gain_test.py) are on a stable specimen, a
     loop of the library's own across the gate of an NMOS of gf180mcuD's, not on
     fd_ota's follower as this step first planned. The user was resizing fd_ota
     in separate work, which would have moved figures pinned to fd_ota's sizes
     of the day.
     - An ideal source drives the gate's net, so that T at the gate and
       LoopGain's T / (1 − T) of the same fixture are one loop gain. They agree
       to 8e-14 of the DC gain, 2e-15 of the crossover and 7e-14° of the margin:
       57.0 dB, 95.4 MHz, 59.1°.
     - The type's figures are held to those found apart from gain.py of the same
       simulation's T.
     - A sweep that starts above the loop's dominant pole, and the loop with its
       feedback positive, each leave the margin unset, the figure saying why.
     - Loops of known form, given to the type's program as the framework gives
       T: two falls through 1, a margin past −180° that only an unwrapped phase
       reads, and a sweep from a tenth of a pole.
     - A spec of the same loop (framework_tests/public_api, `looped_follower`)
       runs the type through the runner's planning, the simulation and the
       report, its expectations on the crossover and the margin held to the
       loop's.
   - Run by hand on fd_ota's gf180mcuD follower, at tt, 27 °C and the nominal
     supply, on step 1's branch before it merged: 78.50 dB, 43.88 MHz, 64.13° at
     M11's gate and 78.50 dB, 40.38 MHz, 69.14° at M16's gate, at 20 points a
     decade. The table above has 78.6 dB and a margin 0.06° higher at each.
     ngspice's KLU ordering changed after its runs (#390), which wasn't traced
     as the cause. fd_ota's checks came at step 4, which holds them in its spec.
3. **After layout.** Built on 2026-12-10.
   - The edit on cards through the places, by [the cut](#the-cut): per finger, a
     drain's or source's terminal found by its net; the cut nearest the
     terminal; its refusals, each where no cut is naming what to break instead;
     passives and bodies refused, suggesting a gate. The cut is the framework's
     (ledare/sim/compile/cut.rs): the runner's planning finds it too, so that a
     refusal is the call's error before any type runs.
   - Its tests:
     - a module of cards built in the test, a small mesh whose nearest cut is
       known, and its refusals: fingers that reach the net by two paths, naming
       them, a node that a dummy shares, a finger's mapping missing or
       ambiguous, and a passive's terminal and a body;
     - fd_ota's gf180mcuD extraction: a cut at M11's and M16's gates, every
       finger's gate on its side, and M11's drain refused, naming the dummies on
       its fingers' nodes. The tests pin none of fd_ota's figures, as the user
       was resizing fd_ota apart from this proposal. Run by hand once, the cut
       read the table's: 78.79 dB, 40.76 MHz and 50.00° at M11's gate, and 76.00
       dB, 37.41 MHz and 56.19° at M16's;
     - the OTA's `in_use` follower of the extracted OTA, broken at M2's gate on
       both PDKs: rejoined at 0 V and 0 A, it is the extracted follower, of the
       same operating point and response at `out` to the solver's last bits, and
       its T is positive and real at 1 Hz.
4. **fd_ota.** Built on 2026-12-11. The bench's instance and the test in
   fd_ota's own spec, before and after layout; the requirement; the kick test's
   doc; and the README ([above](#fd_otas-spec)).
   - No size or topology changed. The test's worst over the 225 conditions is
     57.0° on gf180mcuD and 39.5° on sky130A before layout, and after layout
     43.4° and 33.3° in `fd_ota`, 39.8° and 31.4° in `fd_ota_top_to_bottom`.
   - The requirement is a guard of 38° and 30°. A resize to 60° was tried first,
     and no sizing found keeps the rest of the spec after layout: on sky130A,
     lowering the loop's transconductance, or shrinking the CMFB pair or load,
     takes each output's spread past its limit; on gf180mcuD the one sizing that
     passes before layout needs the NMOS unit drawn again, and was estimated at
     57.2° after layout; a capacitor across each sense resistor costs the
     differential loop its margin beyond at most about 50 fF; and a smaller
     sense resistance costs DC gain. The README gives the analysis and the
     sweeps; decisions/blocks.md, fd_ota's section, records the guard.

## What it changes of the decisions

In [decisions/specs.md](../../internal/decisions/specs.md), each by its first
words:

- "A type's roles are the fields of its parameters message whose types are ...":
  a fourth role, `ledare.Terminal` (1).
- "`MeasurementType` is an interface: ...": a plan's simulations break a
  terminal too (1).
- "A measurement type measures one thing of one kind of fixture; ...":
  BrokenLoopGain beside LoopGain, by the same rule (2).
- "A measurement type is a program of its own, ...": measurement types stay a
  user-facing Python API, which a user writes without compiling code, by the
  user's decision of 2026-12-10 ([5](#the-users-decisions)); a Rust harness is
  rejected (2).
- A new entry for BrokenLoopGain (2):
  - Tian's method, the framework's T, and the formula in the paper's terms;
  - what T judges and doesn't, and the phase reference;
  - the break's choice;
  - its name, by the user's decision;
  - the rejected alternatives under [Not proposed](#not-proposed).
- "A request of a type's calls has one form of a result, ...": T's home, a
  computed series in the result, `AnalysisResult.broken`, not a plot that the
  runner writes (1).

In
[decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
a new entry beside "Probes walk the circuit.": a break moves a device's terminal
onto a node of its own, with the probe in the testbench, and the framework
computes T from its two runs, in one deck (1); and, of an extracted block, every
finger that its places name, by the cut (3).

In [the ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md):

- "Simulations save only the testbench's nets and sources at the points of their
  analyses.": a break's nets and source too (1);
- a new entry, or an addition to "The compile program compiles a stage's file of
  simulations, ...": a broken simulation's deck runs its AC analysis twice, the
  probe's AC values set by `alter` or an equivalent between (1).

In [decisions/signoff.md](../../internal/decisions/signoff.md), "An extracted
netlist says where each transistor is.": the compile program reads the places
for a break too (3).

In [decisions/blocks.md](../../internal/decisions/blocks.md), fd_ota's section,
a new entry: the CMFB loop's phase margin held by a guard of 38° and 30°, not by
the stage's 60° (4).

## Open questions

1. **fd_ota's common-mode phase margin:** its value, or a resize to meet the
   stage's 60°. *Answered on 2026-12-11:* a guard of 38° on gf180mcuD and 30° on
   sky130A, just below the worst after layout, so that a regression fails the
   spec. The stage's 60° is unmet: no resize found meets it while keeping each
   output's spread, the differential loop's margin and the gain, and a redesign
   of the CMFB loop is left to separate work
   ([fd_ota's README](../../../blocks/fd_ota/README.md#the-cmfb-loops-phase-margin);
   [Left for later](#left-for-later)).

No question is open.

## Not proposed

- **LoopGain with `broken_at`:** [above](#the-type).
- **The normal return ratio alone,** the paper's Eq. 31, which Middlebrook's
  null double injection measures. It ignores reverse transmission and gives the
  break a direction. It reads nothing at a drain, and 80.7° where the bilateral
  circuit above has 60.7°. At fd_ota's gates it agrees with T.
- **The combination in ngspice,** the deck's own control language combining the
  two runs into a vector. The arithmetic that has to be exact would then be
  ngspice script, tested through a deck, not Rust beside the cut, tested once.
- **The raw per-run vectors in the result:** each run's device-side voltage and
  series current. No type needs them, and the result gives T alone. They can be
  added if a type ever needs them.
- **The probe inside the block's subcircuit.** Ideal elements stay in the
  testbench, and a source's current inside an instance is no vector that a deck
  saves today.
- **A probe a finger after layout,** each with its own injection. That is
  several breaks at once, for which one T isn't defined.
- **Bode's return ratio of M11's transconductance,** the device-based method. It
  needs the model's internals, and differs from the loop-based value where the
  device has several controlled sources, as a MOSFET has.
- **Breaking passives' terminals or bodies:** [above](#the-type).

## Left for later

Neither is started.

- **A redesign of fd_ota's CMFB loop, to meet the stage's 60°.** The loop misses
  it before layout at 43 of gf180mcuD's 225 conditions and at every one of
  sky130A's, and after layout at every condition on both. Its worst after layout
  is 39.8° on gf180mcuD and 31.4° on sky130A, in `fd_ota_top_to_bottom`. Until
  the redesign, `min_common_mode_phase_margin` holds it by a guard of 38° and
  30° against regressions (the user's decision of 2026-12-11;
  decisions/blocks.md, fd_ota's section). No resize found meets 60° at every
  condition after layout while keeping each output's spread, the differential
  loop's margin and the gain. fd_ota's README gives the analysis, what sets the
  margin, what each lever costs and the sweeps, and where a redesign starts: the
  sense's pole and M13's node, each loaded by wiring after layout
  ([The CMFB loop's phase margin](../../../blocks/fd_ota/README.md#the-cmfb-loops-phase-margin)).
- **The resistor-load preamplifier's replica bias loop** is still unmeasured
  ([Other blocks](#other-blocks)). M6 and M7 close a common-mode bias loop
  through `ibias` and M5's gate, whose stability nothing measures.
