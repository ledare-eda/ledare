# Status (temporary)

Working notes for the first implementation of Ledare. Delete when the first
version is done.

## Plan

1. [x] Concept and decision docs (`ic/ledare/docs/`)
2. [x] Tooling: Python, protobuf, ty, Ruff, Rust, formatting; ngspice from source; gf180mcu via ciel
3. [x] Protos and units
4. [x] ASCII schematic parser in Rust (tests ported from retone first)
5. [x] PDK descriptors for sky130A and gf180mcuD
6. [x] Netlister, ngspice runner, raw file parser
7. [ ] Spec framework and `ledare_block`; example blocks
8. [x] Corners and Monte Carlo
9. [x] StrongARM comparator (stretch)

## Done

* Tooling copied from finesse: rules_python (3.12, uv lock), protobuf 33.4 with
  the upb runtime, ty as a build aspect, Ruff/Buildifier/Clippy/rustfmt lint
  config, `//:format`, the sharded unittest runner, LLVM toolchain.
* ngspice 47 built from source (finesse's build); conda now only provides Magic
  and netgen.
* gf180mcuD added via ciel (KLayout files excluded from the filegroup; they are
  170 MB). A gf180 inverter simulation test passes.
* `circuit.proto` and `units.proto`; Python canonical form, content hashing and
  validation of circuits (`ic/ledare/circuit/`), with a golden inverter package.
* MOSFET width convention settled by netgen experiments on both PDKs (SPICE `w`
  is total width); recorded in decisions.md.
* ASCII parser ported to Rust (`ic/ledare/schematic/parser`), with all of
  retone's tests ported (118 tests) plus new ones; Python wrapper
  `ic/ledare/schematic/drawing.py`; syntax reference in docs.
* `pdk.proto` and descriptors for sky130A and gf180mcuD, tested against the
  PDKs' files (library sections and cells exist). Python `Pdk` with device,
  resistor and capacitor classes that enforce minimum sizes and the grid.
* Schematic authoring API (`ic/ledare/schematic/schematic.py`): `@schematic`
  (drawing + parts), `@generator` (code), `Netlist`, `Block` (hierarchy),
  `testbench()`; ideal parts for testbenches in `parts.py`. Modules are named
  `<generator>_<content hash>`.
* Simulation (`ic/ledare/sim/`): hierarchical SPICE netlister (golden-file
  tested), binary raw-file reader, and `Simulator` (PDK, corner, temperature)
  running op/dc/ac/tran in one ngspice session per call, cached by deck text.
  Tested against analytic RC results and inverters on both PDKs.
* Spec framework (`ic/ledare/spec/`): conditions algebra (corners,
  temperatures, supplies, sweeps), recording `expect`, runner writing a
  SpecReport textproto, determinism check; `ledare_block` macro; purity lint.
* Blocks: inverter, current mirror, RC low-pass (drawing, PDK poly resistor and
  MIM capacitor) and voltage divider (code generator, unit resistors), all
  passing their specs on both PDKs.
* Monte Carlo: `monte_carlo(n)` conditions (yield checks) and
  `condition.monte_carlo(n)` + `evaluate()` for statistics in a test; the
  simulator seeds ngspice per sample and turns on the PDK's mismatch/process
  switches. The current mirror's mismatch spec failed on sky130 with 4x1 um
  devices (3-sigma 18 % vs 15 %); its sky130 parameters now use 4x the area.
* StrongARM comparator (`ic/blocks/strongarm`): 11 transistors drawn as ASCII
  with the latch cross-coupling via labels; bench runs cycle sequences in one
  transient and finds the offset by stepping the input; spec covers decisions,
  decision time and reset over corners/temperatures/common mode, and the
  3-sigma offset over 30 Monte Carlo samples. Passes on both PDKs; sky130
  needed a wider input pair for the offset spec.
* Descriptor values for resistors and MIM capacitors calibrated against the
  models (sheet and end resistance, capacitance density).

## In progress

## Open questions and surprises

* GF180MCU MOSFETs are binned `.model`s (SPICE `M` devices); SKY130's are
  subcircuits (`X` devices). The PDK descriptor needs to say which.
* Changed one parser rule from retone's C++: letters only connect horizontally.
  Otherwise pin labels touching diagonally in a compact MOSFET symbol (`s`
  above `b` in `gMPb`) silently short the pins.
* Pin labels must touch the element name, e.g. `gMPb`, not `gMP b`.
* Rust protos use rules_rust_prost's internal crate repo (`@rrprd//:prost`) for
  the prost runtime, to avoid a crate_universe setup for one crate.
* sky130's model library uses `.option scale=1e-6` (lengths in um without a
  suffix); gf180's uses meters. Another PDK descriptor field.
* sky130 model loading takes ~11 s per ngspice run (parsing its binned models;
  `ng_nomodcheck` doesn't help); gf180 takes ~0.1 s. Plan: run Monte Carlo
  iterations in one ngspice session, and batch analyses per session.
* SKY130 + ngspice gives wrong results with nf > 1 (binning by total width,
  evaluation per finger): `w=8 nf=2` gave 16x the current of `w=4 nf=1`. The
  netlister writes SKY130 fingers as parallel devices (`fingers_as_devices`).
  Worth reporting upstream.
* GF180MCU's resistor definitions break if the "res" section of
  sm141064.ngspice is loaded next to the corner sections (which already load
  the one from sm141064.spice). The PDKs also need `set ngbehavior=hsa`
  (now written to a per-run .spiceinit).
* GF180MCU MOSFETs must be X instances: the "fets_mm" section wraps each model
  in a subcircuit of the same name that adds mismatch. M instances simulated
  fine but silently had no mismatch.
* sky130 model loading is ~6 s on an idle machine (the earlier 11 s figure was
  under heavy load from another agent). Monte Carlo on sky130 now simulates 8
  samples per ngspice session with `mc_source` (milliseconds per sample
  instead of seconds); `evaluate` schedules distinct sessions first. sky130
  Monte Carlo specs got about twice as fast; GF180 keeps one sample per
  session since its models load in 0.1 s.
* Monte Carlo was not reproducible at first: ngspice reseeds from its process
  ID at startup, so `set rndseed` did nothing for `agauss`. Found by a test
  that resimulates a sample in a fresh session. Now each sample's seed is set
  with `setseed` before `mc_source` (see decisions.md). Earlier sizing
  iterations on statistical specs partly reacted to this noise; with
  deterministic samples, the GF180 comparator needed a wider input pair too.
* Resistor/capacitor corners (low/high) are not modeled yet; standard corners
  vary MOSFETs only.
* Pre-layout MOSFETs have no drain/source area or perimeter (ad/as/pd/ps), so
  junction capacitances are missing. Needs per-PDK diffusion geometry.
* The conda lockfile must stay JSON (repository rules can only parse JSON); it
  is now the JSON encoding of `tools/conda/conda_lock.proto`, checked by a test.
