# Ledare design decisions

Each entry states a decision, why it was made, and what was rejected. Open
questions are at the end.

## Language and formats

**Python for block code.** Generators, benches, specs and (later) layout
generators are Python. Layout generators need a mature geometry and PDK
primitive library, and the only ones covering both SKY130 and GF180MCU are
Python (glayout, on gdsfactory). With layout in Python, writing the other block
parts in a second language would give every block two mental models. Python
also brings numpy and scipy for benches.
*Rejected:* Starlark with a Rust host (purity by construction, but we would have
to build the numerics and the layout library ourselves); Rust for block code
(strong typing, but no layout ecosystem and heavy for circuit authoring).

**Strict scope, enforced by the build.** Block code may compute anything but
has no side effects. This is enforced with an import allowlist, banned calls,
a dependency firewall, determinism tests, and ty type checking in strict mode.
*Rejected:* relying on convention.

**Protobuf for every file format.** Textproto where humans read or write it,
binary otherwise. Typed schemas catch mistakes at the boundaries between
components and allow components in different languages.
*Rejected:* JSON and YAML.

**Block parameters use protobuf editions, not proto3.** Editions let a
parameter declare that it is required (`LEGACY_REQUIRED`, checked when a
parameter file is loaded) or has a default (`[default = 1]`). In proto3 an
unset number reads as 0, which forced `p.fingers or 1` in generators and
silently turned an explicit 0 into 1. Required fields make evolving a message
harder, but parameter files are written for one version of a block. The
framework's internal protos stay proto3.

**Rust for the ASCII schematic parser.** It is a self-contained, compiler-like
component that will grow, which is where strong typing pays off most. Python
calls it as a subprocess with protos in and out; the parse result depends only
on the drawing, so it is cached per drawing.
*Rejected:* a Python port (weaker typing for the most algorithmic code); keeping
retone's C++ (depends on retone's `common/` and Abseil); a PyO3 extension (more
build complexity, and ty would need hand-written stubs).

## Schematics and circuits

**ASCII drawings for hand-designed cells, code for generated structure.** Both
produce the same circuit representation. Drawings are readable for humans in
a way connection lists are not; generated structure (arrays, binary weighting)
is clearer as code.
*Rejected:* code only (hard for humans to follow even for small cells).

**Our own circuit schema, modeled on VLSIR.** VLSIR's structure is right: a
package of modules referenced by name, ports in order, connections by port
name. But its devices are untyped key-value parameters with string
expressions. We keep the structure and type the devices.

**Fully elaborated circuits.** No parameters or expressions in the circuit;
generators do the computation. This keeps hashing exact, netlisting trivial and
LVS straightforward. Sweeps and Monte Carlo belong to simulation requests.

**Geometry in integer nanometers.** Avoids floating-point noise in netlists
and hashes, and makes off-grid sizes detectable before DRC.

**MOSFET width is stored per finger.** The circuit's `finger_width_nm` is the
width of one finger, which is what layout draws and keeps every finger on the
grid. In SPICE netlists for both SKY130 and GF180MCU, `w` is the *total* width:
netgen matches two extracted 2 µm fingers against `w=4 nf=2`, and reports
property errors for `w=2 nf=2`. The netlister writes `w = finger width × nf`.

**SKY130 fingers are simulated as parallel devices.** With `nf > 1`, ngspice
picks a SKY130 model bin by total width but evaluates it per finger: `w=8 nf=2`
gave 16 times the current of `w=4 nf=1`, and other sizes fail the model check.
For SKY130 the netlister writes `w = finger width, m = fingers × multiplier`
(`fingers_as_devices` in the PDK descriptor). GF180MCU handles `nf` correctly
and keeps it. LVS is unaffected, since netgen merges parallel devices.

**Parallel MOSFETs tell the mismatch model their number.** The instance
multiplier `m` multiplies one device, random draw and all, so `m=4` gets the
mismatch of a single device: on SKY130, four parallel 2 µm devices had 2.4
times the current spread of one 8 µm device. The netlister also writes the
PDK's parallel-count parameter (`mult` on SKY130, `par` on GF180MCU), after
which the two agree. Found in review.

**Typed device terminals.** A MOSFET has `d`, `g`, `s`, `b` fields rather than
a generic terminal list.

**Scalar nets only (for now).** SPICE and LVS are scalar. Buses can be added as
authoring syntax that expands to scalar names.

**Ideal elements only in testbench modules.** Validation rejects them in
manufacturable modules, including through instances.

**Post-layout netlists stay as SPICE files.** A module can refer to an external
SPICE subcircuit, so pre- and post-layout spec runs differ only in which module
the testbench instantiates.

**Source locations are excluded from the content hash.** Editing whitespace in
a drawing shouldn't invalidate cached simulations.

## Specs

**Arrange-Act-Assert specs with recording expectations.** Specs look like unit
tests, but conditions are declared on the test and `expect` records value,
limit and margin rather than aborting. The output is a `SpecReport` proto.
*Rejected:* plain asserts (pass/fail only, no margins); specs as a list of
data-only objects (too weak for conditions, statistics and functional checks).

**Optimizers live outside generators.** Sizing is an external optimization over
the parameters a block declares, using spec margins. Generators never simulate.
*Rejected:* BAG-style design scripts encoding a designer's procedure.

## PDKs and tools

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...) instead of naming cells. Escape hatch: a block may use a
PDK-specific cell by name, and then declares that it only supports that PDK.

**Corners vary MOSFETs only.** The standard corners ("tt", "ff", "ss", "fs",
"sf") mean the same on every PDK: MOSFET process corners, with resistors and
capacitors typical. This is how SKY130's corner sections work; GF180MCU's
descriptor follows it. Resistor and capacitor corners will be a separate
dimension of conditions.
*Rejected:* tying passive corners to MOSFET corners (GF180MCU's "ff" would then
mean something different from SKY130's).

**Monte Carlo sample k has seed k, set with `setseed` before `mc_source`.**
ngspice seeds its random numbers from its process ID at startup (in the
Wallace generator's initialization, after its own fixed seed), so `set
rndseed` has no effect on `agauss` in the netlist, and results differ from run
to run. `.option seed` works but is re-applied by every `mc_source`, so all
samples of a session would be identical. Running `setseed k` and `mc_source`
for every sample gives reproducible values that do not depend on which
session a sample runs in; sessions of several samples (`monte_carlo_session`
in the PDK descriptor) then only save model loading time.

**Mixed corners are named NMOS first.** "fs" is a fast NMOS with a slow PMOS
on every PDK. SKY130 names its corner sections the other way around, so its
descriptor maps "fs" to its "sf" section and vice versa.

**Every PDK passes a conformance suite.** The PDK and simulator pitfalls
recorded here are fixed in descriptors and the netlister, where blocks can't
hit them. `ic/ledare/pdk/conformance_test.py` guards against them coming back
(or appearing in a new PDK) by checking physical invariants through the whole
stack: fingers match parallel devices, mismatch scales with parallel devices,
mismatch is present and reproducible, corners order NMOS and PMOS currents as
named, and resistors and capacitors are typical at every corner and match the
descriptor's estimates. Its first run found SKY130's reversed corner names.

**PDK selection per target, not a global flag.** One `bazel test //...` covers
all PDKs, and each PDK's results are cached independently.

**SKY130 and GF180MCU from the start.** Two PDKs keep the framework honest.
GF180MCU uses the same tools but differs in voltages, metal stacks and model
library structure, which exposes hidden assumptions.

**PDKs from ciel releases.** Pinned by open_pdks commit; the same files are used
by the simulator, DRC and LVS.
*Rejected:* gdsfactory's PDK pip packages (`sky130` depends on the proprietary
`gdsfactoryplus`; they would also be a second, separately versioned source of
PDK data).

**ngspice built from source by Bazel.** Hermetic, relocatable, and usable with
remote execution. Includes KLU and OSDI.

**Magic and netgen from pinned conda packages.** Fetched by Bazel, installed
offline by a pinned micromamba. No container runtime needed.
*Rejected:* Docker or rootless runc (needs user namespaces, large images);
building Magic and netgen from source (large Tcl/Tk dependency tree).

**Linux only (for now).** Magic and netgen have no native macOS arm64 builds.

## Deferred

* **Layout.** Planned on glayout's `MappedPDK`, in a separate Python
  environment (glayout pins numpy ≤ 1.24 and gdsfactory ≤ 7.7).
* **Optimizer and gm/Id characterization.**
* **Remote execution for Magic and netgen.** See
  [`TODO_RELOCATABLE_ENV.md`](../../../TODO_RELOCATABLE_ENV.md).

## Open questions

None currently.
