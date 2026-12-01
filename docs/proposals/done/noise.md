<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: small-signal noise, measured and held by a spec

Status: built, steps 1 to 3: step 1, the `Noise` analysis and protocol support
(commit fe545c53b); step 2, `OutputNoise`, the PDK resistor noise declarations
and refusal, and the MOSFET and resistor conformance tests (commit 54ed697cf);
and step 3, the OTA's bench, spec, requirements and README across both PDKs
before and after layout (commit 714db7ecf). Each decision is recorded in
[decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
[decisions/specs.md](../../internal/decisions/specs.md) and
[decisions/pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md). A
scratch spike before step 1 ran ngspice's noise analysis through Ledare's decks
and the unchanged solver kernel, on both PDKs, before and after layout; the
[appendix](#appendix-the-spike) describes it (measured on `main` at 894bdc88, of
2026-11-22).

## Summary

Ledare simulates operating points, DC sweeps, AC responses and transients
([simulations.md](../../simulations.md)). No spec holds a block's noise: the
requirements reason about it by hand, as ota_fast's load, "a sampling capacitor
with 0.2 mV rms of kT/C noise", and the SAR ADC's preamplifier gain, which
"divides the comparator's offset and noise".

This proposal adds:

1. **A `Noise` analysis**, beside `Op`, `Dc`, `Ac` and `Tran`: ngspice's
   small-signal noise analysis of a testbench at its DC operating point, whose
   result is the spectrum of the noise at one net, and of the same referred to
   one source.
2. **A measurement type, OutputNoise**, which reports the rms noise over a band
   and the density at stated frequencies, at the output and referred to the
   source.
3. **The OTA's spec holding its noise**, the base OTA and ota_fast, on both
   PDKs, before and after layout, as the first use end to end.

The solver kernel, the session's messages, the merge tool and the runner don't
change, so no existing simulation runs again. What it costs a pool is one
session a condition, which takes what the same fixture's AC analysis takes
([Run time](#run-time)).

It measures noise about a DC operating point. It doesn't give a clocked
comparator's noise, nor that of a circuit whose devices' bias moves with a
clock; see [What it can't capture](#what-it-cant-capture).

## What the spike found

### ngspice's analysis, in Ledare's deck

The pinned ngspice 47 runs `noise v(<net>) <source> dec <n> <start> <stop>` in a
deck's control section, as Ledare's decks run every analysis. Four things about
it shape the design:

- **KLU can't run it.** Every deck selects KLU
  ([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "Every deck selects the KLU solver, and each analysis its tolerance."), and
  ngspice then refuses: "Noise simulation is not (yet) supported with 'option
  KLU'". `option sparse` before the analysis and `option klu` after it switch
  the solver within a session, and an AC analysis after them reports KLU again.
- **The save list must name the noise's vectors.** With Ledare's `save` line as
  it is, ngspice says "no data saved for Noise analysis; analysis not run"
  (`src/frontend/outitf.c`). The line must name `onoise_spectrum`,
  `inoise_spectrum`, `onoise_total` and `inoise_total`: with the two spectra
  alone, the analysis runs and writes them, and ngspice prints the same error
  for the totals' plot, which fails the session (`reported_error`).
- **It makes two plots**, "Noise Spectral Density Curves", the two spectra
  against frequency, and "Integrated Noise", their totals, a point; every other
  analysis makes one. The totals' plot is the current one after the analysis,
  and `setplot previous` selects the spectra's.
- **The unchanged kernel takes the spectra's plot**: it validates and normalizes
  it as it does an AC analysis's, real rather than complex, and a deck of
  gf180mcuD's, which reads back each finger's stress after its analyses, returns
  its read-back beside it.

An ideal resistor of 1 kΩ gives 4.071 nV/√Hz, which is √(4kTR) at 27 °C.
Integrating the output's spectrum in Python by the trapezoid rule, at ten points
a decade, gives ngspice's own total within 0.02 % on gf180mcuD (0.47073 against
0.47062 mV) and 0.1 % on sky130A (1.8688 against 1.8670 mV), of a common-source
NMOS with a 20 kΩ load.

### The PDKs' MOSFETs

Both PDKs' core NMOS give a 1/f region and a thermal floor through their
subcircuits, gf180mcuD's mismatch wrapper included. The OTA's figures below show
both: a flicker corner of 70 to 350 kHz, 10 kHz in the low-offset OTA, whose
devices are far larger, and a floor of 19 to 37 nV/√Hz.

### The PDKs' resistors

The PDKs' resistor models give too little noise, or none. Of each class, a
resistor 20 µm long at its least width, at 27 °C:

| PDK | Class (cell) | Resistance | Density below its corner | √(4kTR) | Ratio |
| -- | -- | -- | -- | -- | -- |
| gf180mcuD | `poly_high` (`ppolyf_u_1k`) | 20.74 kΩ | 1.70 nV/√Hz | 18.54 nV/√Hz | 0.09 |
| gf180mcuD | `poly_p` (`ppolyf_u`) | 9.50 kΩ | 1.63 nV/√Hz | 12.55 nV/√Hz | 0.13 |
| sky130A | `poly_high` (`res_high_po_0p35`) | 22.85 kΩ | 0 | 19.46 nV/√Hz | 0 |

gf180mcuD's two give what about 170 Ω would, whatever their resistance, and
neither has a 1/f region. The spike didn't establish the cause in either PDK's
models. So a noise figure of a block with a PDK resistor in its signal's path,
as the resistor preamplifier, the RC low-pass, the Miller OTA and the voltage
divider have, would be too low, without a word. Step 2 refuses such a
measurement; an estimate that makes it right is [later work](#later-work).

An extracted netlist's wiring resistors are plain `R` cards, which are noisy as
the ideal resistor is.

### The OTA

The follower in use ([ota.bench](../../../blocks/ota/ota.bench)'s `in_use`), its
noise at `out` referred to `VIN`, from 1 Hz to 10 GHz at 20 points a decade, at
the nominal condition:

| Block | PDK | Load | √(kT/C) | Output, before layout | After | Referred to the input at 1 kHz | At 1 MHz |
| -- | -- | -- | -- | -- | -- | -- | -- |
| ota | gf180mcuD | 1 pF | 64.4 µV | 103.4 µV | 104.9 µV | 176 nV/√Hz | 19.9 nV/√Hz |
| ota | sky130A | 1 pF | 64.4 µV | 157.6 µV | 156.9 µV | 272 nV/√Hz | 28.5 nV/√Hz |
| ota_fast | gf180mcuD | 100 fF | 203.6 µV | 274.1 µV | 273.8 µV | 419 nV/√Hz | 18.8 nV/√Hz |
| ota_fast | sky130A | 100 fF | 203.6 µV | 402.5 µV | 399.8 µV | 616 nV/√Hz | 36.7 nV/√Hz |
| ota_low_offset | sky130A | 10 pF | 20.4 µV | not measured | 51.1 µV | 66 nV/√Hz (after) | 22.5 nV/√Hz (after) |

The densities are before layout but the low-offset OTA's. The spike gave
gf180mcuD's extracted blocks Ledare's estimate of each finger's stress in full
(`stress_scale` 1.0), which a spec check gives as the block chose it.

The figures say something that the requirements' prose doesn't: ota_fast's own
noise on its sampling capacitor, 274 µV rms on gf180mcuD and 403 µV on sky130A,
is more than the capacitor's 0.2 mV of kT/C. Most of it is thermal: at most 2 %
of the power is below 1 kHz, and in ota_fast 72 to 74 % is above 100 MHz.

### Run time

A session's wall time through the kernel, the best of three, loading the models
included:

| Block, PDK | Deck | AC on KLU | AC on SPARSE | Noise on SPARSE |
| -- | -- | -- | -- | -- |
| ota, sky130A, before layout | 35 lines | 0.99 s | 1.02 s | 1.01 s |
| ota, sky130A, after | 1283 lines | 1.26 s | 1.26 s | 1.28 s |
| ota_fast, sky130A, after | 873 lines | 1.21 s | 1.23 s | 1.22 s |
| ota_low_offset, sky130A, after | 6735 lines | 2.34 s | 2.40 s | 2.47 s |
| ota and ota_fast, gf180mcuD, before and after | 42 to 327 lines | 0.02 to 0.04 s | 0.02 to 0.04 s | 0.02 to 0.04 s |

SPARSE costs a small-signal analysis nothing that shows here: what KLU saves is
in sweeps and transients. The spike measured no netlist larger than the
low-offset OTA's.

## How it becomes part of Ledare

### The analysis

`Noise` joins the analyses of ledare/sim/simulator.py (which step 8 of
[the measurement API](measurement_api.md) deleted, its deck the deck
compiler's):

```python
@dataclass(frozen=True)
class Noise:
    """Small-signal noise at `output`, a net of the testbench's own, and
    the same referred to `source`, a voltage source of its own, at the
    testbench's DC operating point, logarithmic in frequency."""

    output: str
    source: str
    start_hz: float
    stop_hz: float
    points_per_decade: int = 20

    plot_prefix = "noise spectral density curves"
```

- **Its command selects its solver and restores the deck's**, as each analysis
  selects its tolerance and a transient its method: `option reltol=1e-3`,
  `option sparse`, the `noise` line, `option klu`, then `setplot previous`,
  after which the deck's `write` writes the spectra. The spike restored KLU
  after the `write` rather than before it; step 1's tests hold the order that it
  writes. The kernel fails a session whose plot isn't of the analysis's prefix,
  so a deck that wrote the totals instead would fail rather than be read.
- **A deck with a `Noise` analysis saves the four noise vectors too**, and no
  other deck does: adding them to every `save` line would change every request's
  bytes, and so run every simulation again.
- **One analysis, one output**, as today. The totals aren't written: a reader
  integrates the spectrum over the band that it states (below).
- **It simulates alone.** `_Simulator.shares` admits `Op` and `Ac` by their
  classes exactly, so a deck with a `Noise` analysis shares no session, and the
  merge tool doesn't change.
- `Result.x` is the frequency; `Result.onoise` and `Result.inoise` give the two
  spectra, in V/√Hz.

`_rebuilt` in
[ledare/spec/measurements/protocol.py](../../../ledare/spec/measurements/protocol.py)
admits the four analyses by their classes; it admits the fifth. A sign-off
check's own measurements (`ledare.spec.bench.Simulation`) take it with no change
of their own.

Tests, in step 1: the deck's text; that ngspice reports SPARSE for the analysis
and KLU for an analysis after it, as a test holds KLU today; that an `Ac` after
a `Noise` in one session gives the bytes of the `Ac` alone; that a Monte Carlo
sample's deck, which `mc_source` reads again, runs it at each seed; and the
ideal resistor's density against √(4kTR).

### The measurement type

OutputNoise, in `ledare/spec/measurements`, measures one thing of one kind of
fixture: the noise at an output of a fixture at its DC operating point, which
one voltage source drives.

```proto
message OutputNoiseParameters {
  // The net whose noise it measures, and the source that it refers it to.
  ledare.Net output = 1;
  ledare.Source source = 2;
  // The band: the analysis's range, and what the rms figures integrate.
  ledare.Quantity start = 3 [(ledare.dimension) = "Hz"];
  ledare.Quantity stop = 4 [(ledare.dimension) = "Hz"];
  int32 per_decade = 5;
  // The frequencies, within the band, whose densities it gives.
  repeated ledare.Quantity spot = 6 [(ledare.dimension) = "Hz"];
}

message OutputNoiseResult {
  // The rms noise over the band, at the output and referred to the source.
  ledare.Quantity output_noise = 1 [(ledare.dimension) = "V"];
  ledare.Quantity input_noise = 2 [(ledare.dimension) = "V"];
  // The densities at each of `spot`, in its order.
  repeated ledare.Quantity output_density = 3 [(ledare.dimension) = "V/Hz^(1/2)"];
  repeated ledare.Quantity input_density = 4 [(ledare.dimension) = "V/Hz^(1/2)"];
}
```

- **The band is the analysis's range.** A use that states another band states
  another instance.
- **It integrates each spectrum as a power law between its points**, a straight
  line of the density's logarithm against the frequency's, which is exact where
  the noise is white or 1/f, and reads a spot's density from the same lines. The
  library's test holds it to a fixture whose answer its circuit gives, an ideal
  resistor and a capacitor: √(4kTR) below the corner, and √(kT/C) over a band
  that reaches far past it.
- **The unit of a density, `V/Hz^(1/2)`,** is one that the quantities' grammar
  reads already (`ledare/quantity/quantity.rs`).
- **It refuses a spot outside its band**, as EnergyPerCycle refuses a window
  past its transient.

A fixture read differentially, as the preamplifiers', is another type, as
DifferentialLowPassResponse is beside LowPassResponse; see
[later work](#later-work).

### The PDKs

Two conformance cases on each PDK
([ledare/pdk/conformance_test.py](../../../ledare/pdk/conformance_test.py)):

- **A MOSFET is noisy**, through the PDK's subcircuit and Ledare's copies of its
  models: its density at 1 Hz is far above its floor, and its floor is within
  physical bounds of √(4kT/g<sub>m</sub>), its transconductance read from an AC
  analysis of the same bench. It checks that the noise is there and of the right
  order, not that the foundry fitted it well.
- **Each resistor class's density is held to √(4kTR)**, where the PDK's
  descriptor says that its models give it, and to less than that where it says
  that they don't, so that a release whose models change fails until the
  descriptor follows.

The descriptor states of each resistor class whether its models give its thermal
noise, with what the spike measured as its source. Planning a `Noise` analysis
of a circuit that holds a device of a class that doesn't is an error that names
the device and the class, in a module of SPICE text too, whose cards the
netlister's grammar parses, as `pdk_diodes` reads a diode's. On both PDKs that
is every resistor class today.

## The OTA, end to end

The OTA is the first use: its `in_use` fixture holds no resistor, of the PDK's
or ideal, and ota_fast's requirements already reason about noise on its load.

**The figure.** A follower that drives a sampling capacitor leaves on it, at the
sampling instant, a sample of its output's noise, whose rms is the output's
noise over all frequencies: the spectrum integrated over a band that reaches
well past the loop's bandwidth. So the spec holds `output_noise` of the follower
in use, driving the load. The sampling switch's own noise, the capacitor's kT/C,
is the use's, not the OTA's.

**The bench**, [ota.bench](../../../blocks/ota/ota.bench), gains an instance:

```python
"noise": output_noise(
    in_use,
    output = "out",
    source = "VIN",
    start = q("1 Hz"),
    stop = q("10 GHz"),
    per_decade = 20,
    spot = [q("1 kHz")],
    doc = """
        The noise of the follower in use at its output, driving the load: its rms from 1 Hz to
        10 GHz, well past the loop's unity-gain frequency, which is what a sampling capacitor
        keeps of it, and its density at 1 kHz, in the 1/f region.
    """,
),
```

**The requirements.** `OtaRequirements` gains `max_output_noise`, in V, which
the four requirement files of the base OTA and ota_fast state, each with why.
ota_fast's use is the sampling capacitor, but no file states how much the
follower may add to its kT/C, and the base OTA's README describes no use. So
each limit follows the rule that ota_fast's unity-gain frequency does: the
figure that the sizes reach after layout at the worst condition when it is set,
with 5 % of room, so that a change of the sizes or the layout that costs more
noise than that fails. Thermal noise grows with temperature, so the worst
condition will be at 125 °C; the spike measured the nominal one alone.

**The spec**, [ota.spec](../../../blocks/ota/ota.spec), gains a test:

```python
"noise": test(
    conditions = pvt,
    measures = {"noise": bench().noise},
    expect = [
        at_most(noise.output_noise, r().max_output_noise, label = "output_noise"),
    ],
    doc = "The rms noise that the follower in use leaves on its load.",
),
```

**The BUILD** names the type among the bench's
(`//ledare/spec/measurements:output_noise`), and the format test its
description. `simulations` stays at one stage.

**What it costs the OTA's pools.** Fifteen conditions, each a session of its
own, in each of the schematic and the post-layout check of each variant: 1.0 to
1.3 s each on sky130A and under 0.1 s on gf180mcuD, beside extracted DC sweeps
of minutes.

**What step 3 reports**, in its merge request and the OTA's README: the figure
at every condition, before and after layout, on both PDKs; that a decade more of
band moves it by under 1 %; and what the sizes trade for it, from a sweep of the
pair's and the load's sizes with the requirement in place
([sweeps.md](../../sweeps.md)).

The low-offset OTA shares the bench and has a spec and a requirements message of
its own, so it gains the instance and no test. As an ADC's reference buffer, the
figure that its use would hold is the low-frequency noise, the density at a
spot; it adopts it when its requirements can state it.

## What it can't capture

- **A circuit whose bias moves with a clock.** The analysis linearizes about one
  DC operating point. A clocked comparator's devices go from off through
  integration into regeneration, and each instant's noise counts by how much the
  latch still listens. ngspice has no periodic noise analysis, and its transient
  noise (`trnoise`) is of independent sources alone: no device model adds its
  noise to a transient. The StrongARM and the double tail need another proposal.
- **Aliasing in a sampled circuit.** It gives the noise of each phase held
  still, as the follower's above, not a switched-capacitor stage's noise over
  its phases together.
- **What the fixture leaves out.** An ideal bias current and an ideal supply add
  no noise; a real reference's reaches the block through `ibias`.
- **The models' accuracy.** The figures are the PDKs' models', whose noise the
  conformance cases hold to be present, not to be right.
- **Which device adds what.** ngspice gives each device's share where the save
  list asks for it. A block's README would use it; an extracted netlist has a
  vector for every wiring resistor, so it is [later work](#later-work).

## Steps

Each is a merge request, reviewed and merged before the next.

1. **The analysis.** `Noise` in the simulator, the protocol's fifth analysis,
   the tests above, the guides (simulations.md, measurement_types.md), and the
   decisions: the KLU entry amended to say that a noise analysis runs on SPARSE
   and restores KLU, and an entry for the analysis and its one output. No
   block's requests change, which the pools' cache hits show.
2. **The type and the PDKs.** OutputNoise with its library test; the conformance
   cases; the descriptors' statement of each resistor class's noise, and the
   refusal. Decisions in specs.md, "Measurement types", and pdks_and_tools.md.
3. **The OTA.** The bench's instance, the requirement and its four files, the
   spec's test, the BUILD, the README, on both PDKs before and after layout.

Step 3 is the gate on the design: if holding the OTA's noise needs something of
the type or the analysis that steps 1 and 2 didn't give, they change before
another block adopts them.

## Later work

Each waits for a block that needs it.

- **The PDK resistors' thermal noise**, as an estimate of Ledare's, √(4kTR) of
  each resistor's own resistance, which every result that rests on it names, as
  the mismatch estimates are named. How a deck adds it isn't designed: see
  [Open questions](#open-questions). The resistor preamplifier, the RC low-pass,
  the Miller OTA and the voltage divider wait for it.
- **A fixture's noiseless resistor.** An ideal resistor is noisy, so one that
  stands for a bias or a feedback path that the use provides, as the double
  tail's 100 MΩ and the folded cascode's `RF`, would add noise that the block
  doesn't have: `resistor(..., noiseless = True)`, written as ngspice's
  `noisy=0`, the default unchanged, so that no existing deck changes.
- **A differential type**, for the preamplifiers, which reads `v(outp, outn)`.
- **Each device's share**, for the nets or devices that an instance names.
- **Sharing a session**, as operating points and AC analyses share one, which
  would save sky130A a second a condition, once a test shows that results after
  the solver's switch are the same to the bit.
- **A current's noise**, as a mirror's output's: ngspice's analysis reads a
  voltage.

## Rejected

- **Both plots written, the totals read from ngspice.** One analysis would have
  two outputs, where the plans, the runner's results and the readers pair each
  analysis with one (`<seed>_<index>.raw`). The spectrum gives the totals within
  0.1 % by the crudest rule, and any band's, where ngspice's total is of the
  analysis's whole range alone.
- **The whole deck on SPARSE where it has a noise analysis.** Its other analyses
  would then differ from the same analyses alone, and an operating point at
  `reltol=1e-6` was chosen with KLU.
- **A later ngspice, for noise on KLU.** Whether one supports it isn't known,
  and a new pin runs every simulation again for nothing that the measurements
  above show a need of.
- **The noise vectors in every deck's `save` line.** Every request's bytes would
  change, and every simulation run again.
- **A flag of the AC types, or an `Ac` that also gives noise.** A type measures
  one thing of one kind of fixture, and a test of Monte Carlo samples simulates
  only what it reads.
- **A sign-off check.** How much noise a block may have is its use's to say, as
  its gain is, so it is a requirement that the spec holds, and a sweep ranks by.
- **Running it with the PDKs' resistors as they are, with a warning.** A figure
  that is known to be low, in a report that a search reads, is worse than none.

## Open questions

1. **How Ledare adds a resistor's thermal noise.** The copies of the models that
   deal mismatch rewrite each cell's subcircuit; a noisy element of the
   resistor's value in the noise analysis alone isn't something that the spike
   found a way to write. It needs a spike of its own, and the cause of the
   models' missing noise first.
2. **Whether a use's band is requirement data.** The OTA's is fixed in its bench
   because the figure is the whole spectrum's. A block whose use states a signal
   band would read it from its requirements, `stop = r().signal_bandwidth`,
   which the format allows today.
3. **How far to trust the PDKs' flicker noise.** Neither PDK's documentation was
   read for what its noise parameters were fitted to. A limit on a density in
   the 1/f region rests on them more than a limit on the rms does.

## Appendix: the spike

Three scratch programs, not kept, each built on the conformance test's
dependencies:

- **A common-source NMOS** of each PDK's core class with an ideal 20 kΩ load,
  lowered by the nominal condition's simulator (`_Simulator.lowered`) with an
  `Ac` analysis. The deck's text was then changed as step 1 would write it, the
  `save` line extended and the `ac` command replaced by

  ```text
  option reltol=1e-3
  option sparse
  noise v(out) VVG dec 10 1.0 1e9
  ```

  with both plots written, and the request simulated through `kernel.execute`,
  the unchanged kernel.

- **The OTA's follower**, `in_use` built by hand from the block's parameters and
  requirements, of the schematic and of the extracted block that
  `ledare.layout.extracted.block` makes of the build's extracted netlist and its
  LVS report; the spectra's plot alone written, and each session timed three
  times beside the fixture's AC analysis on each solver.

- **Each resistor class**, a resistor from an AC source to a 1 pF capacitor, its
  resistance from an operating point of a second copy across 0.1 V.

Before these, three decks run by hand through `//third_party/ngspice` showed
KLU's refusal, the save list's, the two plots and their names, and the solver
switched within a session.
