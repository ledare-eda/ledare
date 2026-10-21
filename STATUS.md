# Status (temporary)

Notes on the first implementation of Ledare, written overnight 2026-10-13/14.
Delete this file once you've read it.

## Summary

* All nine planned steps are done, including the stretch goal (a StrongARM
  comparator). Everything is on `main` and pushed.
* `bazel test //...` runs 38 tests, all passing; `--config=lint` and
  `//:format.check` are clean.
* Five example blocks pass their specs on **both** sky130A and gf180mcuD:
  inverter, current mirror, RC low-pass, voltage divider and StrongARM
  comparator.
* An independent review agent then read the code and found real bugs,
  including two serious ones (a parser bug with `x` in pin labels, and
  overstated mismatch for parallel devices); all of its findings are fixed,
  with tests.
* Writing the blocks surfaced a series of real PDK/simulator pitfalls,
  listed under "Findings" below. The most important: sky130 gives wrong
  results with `nf > 1` in ngspice, GF180 MOSFETs must be instantiated as
  subcircuits to get mismatch, and ngspice's Monte Carlo is not reproducible
  unless seeded with `setseed` per sample.
* Not done: layout, DRC/LVS of generated layout, the optimizer. A first
  datasheet tool renders spec reports as Markdown (see below).

## Where to start

* `ic/ledare/docs/concepts.md`, then `writing_a_block.md`, then
  `decisions.md` (the essential design decisions; `decisions/` has the
  rest).
* `ic/blocks/README.md` lists the blocks and what each demonstrates.
* `bazel test //ic/blocks/strongarm:all`, then look at the summary in
  `bazel-testlogs/ic/blocks/strongarm/strongarm_sky130A/test.log` and the
  full report in `.../test.outputs/spec_report.textproto`.
* A datasheet of a block on both PDKs, from its spec reports:

  ```sh
  bazel run //ic/ledare/spec:datasheet -- \
      bazel-testlogs/ic/blocks/strongarm/strongarm_{sky130A,gf180mcuD}/test.outputs/spec_report.textproto
  ```

## What was built

| Layer | Where | Notes |
|---|---|---|
| Tooling | `tools/`, `MODULE.bazel` | From finesse: rules_python + uv lock, upb protobuf, ty aspect, Ruff/Buildifier/Clippy/rustfmt, LLVM toolchain, ngspice 47 from source. KLayout 0.30.12 from source (no Qt, with Ruby) runs the GF180 DRC deck in the layout tests. Conda now only provides Magic and netgen. gf180mcuD added via ciel. |
| Protos | next to their code | `circuit/circuit.proto`, `units.proto`, `parameters.proto`, `pdk/pdk.proto`, `schematic/parser/drawing.proto`, `spec/spec_report.proto` |
| Circuits | `ic/ledare/circuit/` | Canonical form, content hashes, validation |
| ASCII parser | `ic/ledare/schematic/parser/` | Rust port of retone's parser with all 118 tests ported plus new ones; run as a subprocess |
| Schematic API | `ic/ledare/schematic/` | `@schematic` (drawing), `@generator` (code), `Netlist`, `Block`, `testbench()`, ideal parts |
| PDKs | `ic/ledare/pdk/` | Descriptors for sky130A and gf180mcuD, tested against the PDK files; device/resistor/capacitor classes enforce minimum sizes and the grid |
| Simulation | `ic/ledare/sim/` | Hierarchical SPICE netlister, raw file reader, `Simulator` with caching and Monte Carlo sessions |
| Specs | `ic/ledare/spec/` | Conditions algebra, recording `expect`, runner writing `SpecReport`, determinism check, `evaluate()` for Monte Carlo statistics |
| Enforcement | `ic/ledare/lint/`, `ledare.bzl` | Purity lint (import allowlist, banned calls) as a test per block |

## Findings

Ordered by how much they would have hurt if missed. Each is handled in the
code, documented in `decisions.md`, `decisions/` or the PDK descriptors, and
most are covered by tests.

1. **sky130 + ngspice is wrong with `nf > 1`.** Model bins are selected by
   total width but evaluated per finger: `w=8 nf=2` gave 16 times the current
   of `w=4 nf=1`, and some sizes fail the model check. The netlister writes
   sky130 fingers as parallel devices (`fingers_as_devices`). LVS is
   unaffected. Possibly worth reporting upstream.
2. **Parallel MOSFETs had too much mismatch** (found in review). The instance
   multiplier `m` multiplies one device, random draw and all: four parallel
   sky130 devices had 2.4 times the spread of one device of the same area.
   The netlister now also writes the PDK's parallel-count parameter (`mult`,
   `par`). The sky130 mirror and comparator had been upsized to meet their
   mismatch specs under the inflated numbers; with the fix, the original
   sizes pass and are back.
3. **GF180 MOSFETs must be `X` instances.** The `fets_mm` section wraps each
   model in a same-named subcircuit that adds mismatch; `M` instances simulate
   fine but silently have no mismatch.
4. **ngspice Monte Carlo was not reproducible.** ngspice reseeds its random
   numbers from the process ID at startup, so `set rndseed` has no effect on
   `agauss`. Found by a test that resimulates a sample in a fresh session.
   Each sample now runs `setseed k` + `mc_source`, which is reproducible and
   fast (see 7). Some of my earlier sizing iterations on statistical specs
   were partly reacting to this noise; all current results are deterministic.
5. **GF180 resistors break if the `res` library section is loaded twice**
   (the corner sections already load it from `sm141064.spice`). Both PDKs also
   want `set ngbehavior=hsa`, now written to a per-run `.spiceinit`.
6. **Corners mean MOSFET corners only**, on both PDKs. sky130's corner
   sections keep resistors and capacitors typical; my first GF180 descriptor
   tied them together, so "ff" meant different things on the two PDKs.
   Passive corners are a separate, not yet implemented dimension.
7. **Model loading dominates sky130 simulation time** (about 6 s per ngspice
   session on an idle machine; GF180 takes 0.1 s). Monte Carlo on sky130 runs
   8 samples per session (`mc_source` takes milliseconds), which halved the
   Monte Carlo specs' run time.
8. **MOSFET width:** SPICE `w` is the total width on both PDKs (checked with
   netgen); the circuit format stores the per-finger width.
9. **Descriptor values for passives were calibrated against the models.** My
   initial sky130 poly sheet resistance was 20 % low; resistors also have
   significant end resistance (now a descriptor field).
10. **Parser rule change from retone:** letters only connect horizontally.
   Otherwise pin labels that touch diagonally in a compact MOSFET symbol
   (`s` above `b` in `gMPb`) silently short the pins. Pin labels must touch
   the element name (`gMPb`, not `gMP b`), and net labels must not touch each
   other (`[a] [b]`, not `[a][b]`). Also from review: an `x` inside a word
   (`xin`, `aux`) is now a letter, not a wire crossing; a pin label that
   touches no wire is an error.
11. **SKY130 names mixed corners PMOS first** (its `fs` has a slow NMOS),
    the opposite of GF180. Found by the PDK conformance suite
    (`ic/ledare/pdk/conformance_test.py`), which now checks every PDK for the
    invariants behind all of these findings.
12. **Writing ASCII drawings by hand is error-prone for me.** The parser
    caught every mistake with a precise position, and the reliable method was
    generating drawings from coordinates with a small throwaway script. A
    small "drawing builder" tool may be worth adding.

## Not done, and next steps

* **Layout**, DRC, LVS and extraction (planned on glayout in a separate Python
  environment), and running specs post-layout.
* **Junction capacitances:** pre-layout MOSFETs have no `ad/as/pd/ps`, so
  delays are optimistic. Needs per-PDK diffusion geometry in the descriptor.
* **Passive corners** (resistor/capacitor low/high) as a condition dimension.
* **Optimizer** and gm/Id characterization. Datasheets beyond the Markdown
  table (plots, conditions).
* **Remote execution** is not set up. All tools, Magic and netgen included,
  are relocatable Bazel inputs, but no remote endpoint has been tried.
* Other review fixes: nets named `gnd` inside subcircuits are rejected
  (ngspice makes them global ground), numpy numbers in analysis commands,
  NaN measurements count as the worst case, more purity-lint loopholes closed
  (module-level mutable state and per-process nondeterminism remain
  undetected).

## Questions for you

* Is the spec style (unittest-like methods with `@spec(conditions)` and
  recording `expect`) what you had in mind, now that there are real examples?
* The latch in the StrongARM drawing is cross-coupled through net labels rather
  than crossing wires. Readable enough, or should drawings show such
  connections as wires?
* Rust protos use rules_rust_prost's internal crate repository
  (`@rrprd//:prost`) to avoid a crate_universe setup for one crate. Fine for
  now, or set up crate_universe?
