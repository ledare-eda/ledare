# Ledare concepts

Ledare (Swedish for "conductor") is a library and workflow for designing analog
integrated circuit blocks. It targets open source PDKs (currently SKY130 and
GF180MCU) and an entirely open source, hermetic toolchain driven by Bazel.

This page explains the ideas behind the design. [decisions.md](decisions.md)
records the individual choices and why they were made, and
[writing_a_block.md](writing_a_block.md) walks through a block's files.

## The theme: software engineering for IC design

Software engineering has a mature way of working that analog IC design mostly
lacks: everything is text under version control, every change is reviewed,
automated tests say whether it still works, builds are reproducible, CI and
remote build machines do the heavy lifting, and tools such as linters and type
checkers catch whole classes of mistakes before anyone looks. Ledare's goal is
to bring that workflow to analog design. The goals below are all parts of it:

* **Every claim about a circuit is a test.** "The comparator offset is below
  5 mV at 3σ over all corners" is checked by `bazel test`, not by someone
  looking at a waveform once. Tests also catch regressions when a block, a
  block it uses, a PDK or a tool changes.
* **Blocks are text, under version control, reviewed like code.** A block is a
  directory of text files (schematic, parameters, benches, specs) that diff
  well and can be depended on by other blocks.
* **Builds are hermetic and reproducible.** Bazel fetches pinned versions of
  every tool and PDK; no host-installed EDA tools are used. The same inputs
  give the same results, including Monte Carlo, so results can be cached.
* **The workflow scales like a software build.** Specs are ordinary Bazel tests
  that run in CI, and the design aims at running simulations on Bazel's remote
  workers with a shared cache. The tools don't depend on where they are
  installed, so their actions are cached across machines; remote execution
  is not set up yet.
* **Software tooling applies to circuits.** Linters, type checking, determinism
  checks and code review work on blocks the way they work on code, and the
  framework adds circuit-specific checks in the same style.
* **The same specification checks the schematic and the layout.** Specs are
  written once and run against both the pre-layout schematic and the
  post-layout extracted netlist.
* **The system is not tied to one PDK.** Individual blocks may support only one
  PDK, but the framework never assumes one.
* **It works well for coding agents as well as humans.** Everything is text,
  every check is automated, and feedback is precise, which is what makes the
  workflow productive for agents.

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
| Layout generator | A function from parameters and a PDK to a layout that matches the schematic | Pure computation only |

The split matters because each part has different consumers. Generators are
used by benches, layout, LVS and other blocks. Benches are used by specs,
datasheets and the optimizer. Specs are used by CI, datasheets and the
optimizer.

Blocks build on each other: a generator can instantiate other blocks' generators,
and a bench can reuse another block's bench.

### Blocks of blocks

A block made of other blocks (a buffer of two inverters, an ADC of a
comparator and a capacitor array) composes all of their parts:

* **Parameters** contain the parameters of the blocks inside, as messages of
  their types, or the generator computes them. One parameter file sizes the
  whole tree, and an optimizer sees every size.
* **Schematic**: the generator places other generators' blocks like devices.
  Each distinct block is one module of the circuit, named by its content, so
  identical instances share it.
* **Layout**: the layout generator places the layouts of the blocks inside,
  which their own layout generators make from the parameters the schematic
  gave them, and wires them through their pins. The GDS's cells are the
  circuit's modules, so LVS compares them one by one, and a cell is drawn
  once however often it is used.
* **Specs** check the block as a whole, before and after layout.

A block that is known to fail its spec post-layout can't be used by other
blocks, so that building on an unfinished block can't hide the failure.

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

## Layout

A layout generator draws the block's layout with Ledare's layout layer,
starting from the schematic: transistors in rows, from a picture of their
order and symmetry, with the schematic's sizes and routed by net; the blocks
the schematic instantiates with their own layouts; PDK resistors and MIM
capacitors at their sizes; and shapes on named layers for anything else
(see [layout.md](layout.md)). Every shape carries its net, so a layout's
connections are checked as it is made, and a layout is data (a cell per
module) that the framework writes to GDS. The build checks every layout
with DRC (the PDK's signoff deck, in KLayout or Magic)
and LVS against the schematic (Magic extraction and netgen), as tests per
PDK. It then extracts the layout with its parasitic capacitances and wire
resistance, and runs the block's spec again with the extracted netlist in
place of the schematic, if the layout passes LVS: a layout that doesn't
match its schematic gives results that look right and aren't. The layout
labels every net with its schematic name, so the extracted netlist names
nets as the schematic does, and a bench can probe an internal net before and
after layout alike. A block whose schematic declares symmetric pairs (the two
sides of a comparator) also gets a test that the layout gives the mirror
images of nets the same parasitics, and so does one whose schematic isn't
symmetric, but declares matched pairs that its layout mirrors (an OTA's
input pair and current-mirror load), for the nets that they give a mirror
image. To look at a layout, each block has a target per PDK that renders it
as an image (`:<block>_<pdk>_render`; see
[writing_a_block.md](writing_a_block.md#looking-at-a-layout)). A golden test
(`:<block>_layout_golden`) pins what the layout generator draws on every PDK,
and from variants of the block's transistor sizes, by hashes in a file
checked in beside it, so that a change to the layout code shows which
layouts it changes (see
[layout.md](layout.md#changing-what-layout-code-draws)). A datasheet
shows the spec's results before and after layout:

```sh
bazel run //ic/ledare/spec:datasheet -- \
    bazel-testlogs/ic/blocks/inverter/inverter_sky130A{,_postlayout}/test.outputs/spec_report.textproto
```

## Sweeps

To explore a block's parameters, a sweep checks many variants of them at once:
each through the spec before layout and, with layout, DRC, LVS, extraction and
the spec after layout. A sweep file lists the variants, or axes whose every
combination is a variant, as changes to the block's parameter file. See
[sweeps.md](sweeps.md).

## Simulation

The framework turns circuits into hierarchical SPICE netlists, runs ngspice,
and parses the results into typed waveform objects. Results hold the
testbench's nets and its sources' currents, and nets inside instances that a
bench asks for. Recent simulations are memoized by the content hash of the
netlist and the analysis, so many expectations can share one expensive
transient run.

## Tooling

Bazel builds and tests everything. Tools come from pinned sources: ngspice,
KLayout, and Magic and the Tcl it runs in are built from source, netgen comes
from a pinned conda package, and PDKs come from pinned ciel releases. Python
code is type checked with ty and linted with Ruff as part of the build.
