# Ledare concepts

Ledare (Swedish for "conductor") is a library and workflow for designing analog
integrated circuit blocks the way software is developed: as reviewed code, with
automated tests, continuous integration and reusable building blocks. It targets
open source PDKs (currently SKY130 and GF180MCU) and an entirely open source,
hermetic toolchain driven by Bazel.

This page explains the ideas behind the design. [decisions.md](decisions.md)
records the individual choices and why they were made, and
[writing_a_block.md](writing_a_block.md) walks through a block's files.

## Goals

* **Every claim about a circuit is a test.** "The comparator offset is below
  5 mV at 3σ over all corners" is checked by `bazel test`, not by someone
  looking at a waveform once.
* **Blocks are reusable and reviewable.** A block is a directory of text files
  that can be diffed, reviewed and depended on by other blocks.
* **The same specification checks the schematic and the layout.** Specs are
  written once and run against both the pre-layout schematic and the
  post-layout extracted netlist. (Planned: layout, DRC, LVS and extraction
  are not implemented yet; the circuit representation is ready for them.)
* **The system is not tied to one PDK.** Individual blocks may support only one
  PDK, but the framework never assumes one.
* **Everything is hermetic and reproducible.** Bazel fetches pinned versions of
  every tool and PDK. No host-installed EDA tools are used.
* **It works well for coding agents as well as humans.** Everything is text,
  every check is automated, and feedback is precise.

## Blocks

The unit of design is the *block*: an op amp, a bandgap, a comparator, a SAR
ADC. Each block lives in its own directory and is split into parts with fixed
responsibilities:

| Part | What it is | What it may do |
|---|---|---|
| Schematic generator | A function from parameters and a PDK to a circuit | Pure computation only |
| Parameters | One textproto per supported PDK, typed by a per-block proto message | Data only |
| Bench | Methods that measure properties of a circuit by simulating it | Computation, and simulation through the framework |
| Spec | Test cases that state what the block must achieve | Call benches and record expectations |
| Layout generator (later) | A function from parameters and a PDK to a layout | Pure computation only |

The split matters because each part has different consumers. Generators are
used by benches, layout, LVS and other blocks. Benches are used by specs,
datasheets and the optimizer. Specs are used by CI, datasheets and the
optimizer.

Blocks build on each other: a generator can instantiate other blocks' generators,
and a bench can reuse another block's bench.

### What block code may not do

Block code is deliberately restricted. It may compute whatever it needs, but it
may not have side effects: no file or network I/O, no running tools directly,
no reading environment variables, no unseeded randomness. The only way to
simulate is through the simulator handle the framework passes in.

This makes every generator a pure function, so its output can be hashed and
cached, and every simulation can be memoized and parallelized by the framework.
It also keeps the mental model of a block small. Work that is genuinely
open-ended (sizing optimizers, device characterization, datasheet rendering,
exploration) belongs in tools that read and write protos, not in blocks.

The restrictions are enforced by lints and tests in the build, not by
convention.

## Schematics

Schematics come in two forms, which produce the same circuit representation:

* **ASCII drawings** for hand-designed cells that people read and review:
  amplifiers, comparator cores, bias circuits. A drawing shows topology in a
  way a list of connections cannot, and it diffs well.
* **Code** for structure that follows from parameters: capacitor arrays,
  binary-weighted banks, repeated slices.

Sizes are never in the drawing. A generator maps element names in the drawing
to devices sized from the block's parameters.

## The circuit representation

Everything downstream of a generator (netlisting, simulation, LVS, layout,
caching, lints) consumes one representation, defined in
`ic/ledare/circuit/circuit.proto`. It is a package of fully elaborated modules:
generators do all the computation, so the circuit has no parameters or
expressions, only concrete devices and connections. Devices are typed, geometry
is in integer nanometers, and the encoding is canonical so that a circuit has a
stable content hash.

Ideal elements (sources, ideal resistors) exist only in testbench modules. A
manufacturable module cannot contain them, even indirectly.

## Specs

A spec is written like a unit test, in Arrange-Act-Assert style:

```python
class InverterSpec(Spec):
    @spec(corners() * temperatures(-40, 125) * supplies(0.9, 1.1))
    def test_static_levels(self, condition: Condition) -> None:
        curve = InverterBench(self.dut, condition).transfer_curve()
        expect(curve.high, "output_high", "V").at_least(0.95 * condition.vdd)
        expect(curve.low, "output_low", "V").at_most(0.05 * condition.vdd)
```

Two things make it more than a unit test:

* **Conditions are declared, not looped over.** The framework runs each test
  once per condition (corner, temperature, supply, and block-specific
  dimensions), in parallel, and knows the space of conditions.
* **Expectations record instead of aborting.** Every `expect` records its value,
  limit and margin. The test still fails if any expectation fails, but the
  result is a structured report: for each expectation, the worst margin and the
  condition where it occurred.

Monte Carlo variation works the same way. `monte_carlo(100)` as conditions
makes every sample a condition that must pass, which is a yield check. For
statistics such as a 3σ offset, a test measures many samples itself:

```python
def offset(sample: Condition) -> float:
    return ComparatorBench(self.dut, sample).offset()

offsets = evaluate(offset, condition.monte_carlo(100))
expect(3 * np.std(offsets), "offset_3sigma", "V").at_most(5e-3)
```

Sample k always gets the same random values, so Monte Carlo results are
reproducible and cacheable like everything else.

The report (`SpecReport`, a proto) is what makes specs useful beyond pass/fail:
it drives datasheets, tracks margins over time, and gives an optimizer a signal
to work with.

## PDKs

Blocks never name PDK devices directly. They ask the PDK for a *device class*
(for example `core`, which is 1.8 V on SKY130 and 3.3 V on GF180MCU) and for
devices of that class. The PDK layer also owns design rules, supply ranges,
corner names, Monte Carlo setup and the files for DRC and LVS. Most of it is
data: a textproto descriptor per PDK.

A block declares which PDKs it supports by providing a parameter file for each.
Sizes don't carry over between nodes, so each PDK has its own parameters.

## Simulation

The framework turns circuits into hierarchical SPICE netlists, runs ngspice,
and parses the results into typed waveform objects. Simulations are memoized by
the content hash of the netlist and the analysis, so many expectations can share
one expensive transient run.

## Tooling

Bazel builds and tests everything. Tools come from pinned sources: ngspice is
built from source, Magic and netgen come from pinned conda packages, and PDKs
come from pinned ciel releases. Python code is type checked with ty and linted
with Ruff as part of the build.
