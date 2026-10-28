# Ledare design decisions: netlists and simulation

Netlisting, the simulator, how Monte Carlo samples deal each device's
mismatch, and how bench measurements, Monte Carlo populations and gradient
cases run in Bazel. The entries under
"Superseded" describe how measurements were scheduled before bench
measurements declared their solver work; each note says what is gone.
How a spec uses gradients is in [specs.md](specs.md).

The decisions that every change must respect are in
[../decisions.md](../decisions.md); this file has the rest for its area,
and the full entries that some of those summarise. Entries refer to each
other by title; a title that isn't in this file is in another file of
this directory or in ../decisions.md. A new entry records a choice that
later changes must respect, with the reason and the rejected
alternatives; see "Recording decisions" in AGENTS.md.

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
mismatch of a single device: on SKY130, four parallel 2 µm devices had 2.4
times the current spread of one 8 µm device. The netlister also writes the
PDK's parallel-count parameter (`mult` on SKY130, `par` on GF180MCU), after
which the two agree. Found in review.

**Resistors and capacitors are netlisted as the PDKs' schematic symbols
write them.** Ledare wrote them with every geometry parameter and the PDKs'
multiplier parameters, which broke simulation and LVS: `par`, `mult` and
`mf` put nothing in parallel (two `ppolyf_u_1k` with `par=2` had the
resistance of one, in ngspice and in netgen), Magic extracts SKY130's
`res_high_po_0p35` without a `w` (netgen reported a property error), and
GF180MCU's netgen setup knows its MIM capacitor only as `cap_mim_2f0fF`,
with a case-sensitive Tcl search (Ledare's `cap_mim_2f0ff` was a device
mismatch). The PDKs' xschem symbols write what LVS expects: parallel devices
as `m`, alongside the parameter the mismatch model counts them with (`mult`
and `mf` on SKY130), and no `w` for SKY130's fixed-width resistor. The
descriptor's `SpiceGeometry` says which, and spells the MIM capacitor as
the setup does; ngspice ignores case. A conformance test checks that a
multiplier of 2 halves a resistance and doubles a capacitance. *Rejected:* a
Ledare netgen setup that sources the PDK's and adds the missing `equate` and
property deletions (it works, but changes the PDK's signoff LVS to match a
spelling, and multipliers would still need `m`).

**Every instance parameter that the netlister writes is one that its
subcircuit declares.** ngspice ignores an unknown parameter on a
subcircuit's instance without a word (`delvto`, proposals/done/gradient.md), so
a descriptor that named one wrongly would simulate the device without it.
`instance_parameters_test` netlists a device of each of a PDK's classes and
checks each parameter of its line against those that the cell's
`.subckt` line, or the `.param` lines straight after it, declare; `m`,
ngspice's multiplier of any instance, excepted, and the mismatch
parameters, declared only in the copy of the models that deals them,
checked by `mismatch_models`. *Rejected:* checking while netlisting (it
would read the models on every netlist, and the parameters come from the
descriptor and the netlister alone, which the test covers whole).

**Netlists give MOSFETs their layout's source and drain geometry.** Without
`ad`, `as`, `pd` and `ps`, the models leave out junction capacitance, which
made schematics optimistic: for the StrongARM on SKY130, about 25 % of the
gap between schematic and post-layout decision times (measured when the
extraction overstated the outputs' capacitance, which widened the gap). The
netlister computes them from the diffusion lengths that Ledare's rows draw
(`mos.dimensions`), which the PDK descriptor records (`SourceDrain`): all of
a device's gates, of its fingers and multipliers alike, share one row of
diffusion regions, alternately source and drain, with the source at both
ends when there is an even number of gates. A
test checks the descriptors' lengths against the rows', and a layout test
extracts transistors of several sizes and checks that every net gets the
same area and perimeter as in the netlist. A device that shares diffusion
with its neighbours in a row, or that a picture splits, gets the junctions
of a device alone in a row. *Rejected:* the formulas of xschem's symbols,
which assume one diffusion length; multipliers as separate rows, each with
two ends, as glayout drew them (a transistor of one finger and two
multipliers then had more than twice the drain area in its netlist that it
has in its layout: 2.40 against 1.04 um^2 on GF180MCU).

## The simulator

**Simulations save only the testbench's nets and sources.** ngspice saves
every node by default, and an extracted netlist has a node per piece of
wire: one StrongARM variant on SKY130, with 30 Monte Carlo samples of 60
clock cycles, took 10.9 GB, in ngspice and in the results Python kept. The
deck saves the testbench's nets and its voltage sources' currents, and nets
inside instances only when named (`probes`); that variant then took 1.8 GB.
The save list is repeated after each `mc_source`, which re-reads the circuit
and resets it (a test checks this). Results are cached by deck, keeping the
64 most recent, so a long-running process doesn't keep them all.

**Monte Carlo sample k has seed k, set with `setseed` before `mc_source`.**
ngspice seeds its random numbers from its process ID at startup (in the
Wallace generator's initialization, after its own fixed seed), so `set
rndseed` has no effect on `agauss` in the netlist, and results differ from run
to run. `.option seed` works but is re-applied by every `mc_source`, so all
samples of a session would be identical. Running `setseed k` and `mc_source`
for every sample gives reproducible values that do not depend on which
session a sample runs in; sessions of several samples (`monte_carlo_session`
in the PDK descriptor) then only save model loading time. The seed still
draws process variation, which is the die's; mismatch Ledare deals itself
(next entry).

**Mismatch is dealt by device: a device's random values in sample k depend
on k and its identity alone.** ngspice draws the models' `agauss` from one
sequence in the order in which it expands the netlist, and an extracted
netlist lists its fingers in Magic's order, so a layout change that kept
every device redealt the whole sample, and its statistics moved by their
sampling error. So each descriptor lists the cells that vary and their
random parameters (`Simulation.mismatch_cells`), and a copy of the pinned
models (`<pdk>_mismatch_models`, ic/ledare/pdk/mismatch_models.py) takes
each as an instance parameter, `mm_<parameter>`: `agauss(mu, alpha, n)`
becomes `mu + alpha / n` times it. The copy fails to build if a listed cell
draws otherwise (another parameter, another random function, two draws in
one assignment), if a listed cell is defined nowhere or a listed parameter
drawn nowhere, or if a cell that a class names, `extracted_cell` included,
draws but isn't listed,
so that a new PDK can't fall back to the netlist's order unnoticed. A
sample's netlist gives each unit, a MOSFET's finger or one of a resistor's
or capacitor's multiplier, a standard normal value from a hash of k and its
identity: its device's path of instances from the testbench, its index and
the parameter (`DUT/X1/M1#3:vth0`, ic/ledare/sim/mismatch.py), set by each
seed of a session with `alterparam` before `mc_source`. After layout a
finger's index is its rank among its device's fingers by where it is, y
then x, as a gradient's netlist writes them, and a resistor's or a
capacitor's its rank in the netlist, as the netlist gives no place of them
(`Block.units`, places.py); a unit carries its schematic device's cell. A
device's units are alike and in parallel, so their order matters to their
own values only, not to the device's to first order. A schematic device is
one instance, whose value is its units' sum over the square root of their
number, which moves it as its units move its fingers, to first order, so
that the same sample before and after layout differs by what the layout
does. A module placed at several paths is written once per path; a dummy,
no unit, takes the models' nominal values. Monte Carlo samples simulate
in solver actions of their own, which depend on the copy, so that the
others don't. Their sessions' plans name the models
(`PreparedSession.mismatch_models`), not their requests: the kernel reads
requests, and only planning, merging and readers need the models. So a
result is named by its request's digest and its models, and a request that
sessions simulate with both is simulated with each.
Values are written to 12 significant digits, so that
a machine's last bit of libm doesn't change a request. Each PDK's
conformance test checks that a sample doesn't depend on ngspice's seed for
any class's cell, that the copy spreads NMOS and PMOS pairs, a resistor
and a capacitor as the PDK's models do (a capacitor whose mismatch it adds,
next entry, by its coefficient), and that a device of several fingers
moves with its fingers written one at a time.
*Rejected:* sorting the extracted netlist into a canonical order (a finger
gained or lost moves every later device's draws); `alter` of each
instance's `delvto` and `mulu0` with the switch off (SKY130's mismatch is
in its model cards' vth0, toxe and voff, which no instance parameter
reaches, and it names the PDKs' inner instances); a mismatch model of
Ledare's from Pelgrom coefficients, at the gate and in `m`, for cells that
the models vary (it would replace the PDKs' models, which sign off the
spread; for one that they don't, see the next entry); copies of the models
by hand (they drift from the pinned PDK, which the generated copy follows
or fails on); one value for all of a device's fingers (each finger would
vary as the whole device, not as its own area); the schematic's devices
written a finger at a time in every sample, to share each finger's values
exactly (the netlist would no longer be the schematic's, for a residual of
4 to 6 % of the spread, rms: the second order of SKY130's voff in each
finger's own mismatch, and GF180MCU's models, which widen each instance by
0.1 µm, giving a device of several fingers a few percent more mismatch
than its fingers apart); ranking a resistor's or capacitor's units by place (the
extraction would need their points, and every extracted netlist would
change); the copy for every request (every simulation would run again); a
line of a Monte Carlo sample's deck that marks its models (what only
planning reads, in what the solver reads, in a format that one function
knows); a field of `SessionRequest` for them (a change to session.proto
reruns every simulation: "A solver action runs the kernel alone").

**A cell whose models draw no mismatch gets one from the PDK's documented
matching.** GF180MCU's models vary its MIM capacitor with the die alone
(`mc_c_cox_2p0ff`), which moves a DAC's gain and not its steps, so the
CDAC's 3-sigma DNL and INL on gf180mcuD were 0 and passed, measuring
nothing. The descriptor states a Pelgrom coefficient A with its source
(`MismatchCell.added`), and the copy of the models multiplies the cell's
value by 1 + A / sqrt(area n) times `mm_<parameter>`, in its definitions
and in those of the cell that Magic extracts it as; n, the units that an
instance is, is the definition's unused `par`, which only a Monte Carlo
sample's netlist writes, as LVS reports it as a property error. The copy
fails to build if a definition assigns the value otherwise than once, as
one expression, or uses `par`, and if the models come to draw a mismatch
of the cell that the descriptor doesn't list, so that the two don't add up
unnoticed. GF's
electrical specification gives only that adjacent 1 pF capacitors match
to at most 1 %; Ledare reads that as 3 sigma of their difference, A =
5.27 % µm, a 5 µm unit's 1.05 %. *Rejected:* reading it as one sigma (A =
16 % µm, for a figure in a column of maxima; the CDAC's units would need
about nine times the area for the same DNL); a coefficient from other
processes' MIM capacitors (not this PDK's); the instance's width scaled by
its value (it would scale the sidewall's capacitance and the leakage too,
and an extracted netlist's widths are Magic's); a capacitor beside each
instance (a device that neither the schematic nor the extracted netlist
has).

**Every deck selects the KLU solver, and each analysis its tolerance.** ngspice
is built with KLU (see [pdks_and_tools.md](pdks_and_tools.md)), but SPARSE is
still its default, and on SKY130's extracted netlists KLU takes a third of
SPARSE's time or less (!231). At ngspice's default relative tolerance,
`reltol=1e-3`, KLU gives SPARSE's transients and AC responses, but its
operating points stop short of SPARSE's accuracy where a figure is a difference
of microvolts: `ota_gradient_test`'s plain pair's offset per current-factor
gradient doubled on sky130A, and the quads', the low-offset OTA's own, rose
from 0.04 to 73 µV per %/mm. So `Op` analyses and DC sweeps run at
`reltol=1e-6`, where KLU gives SPARSE's figures in about the time that it takes
at the default, the plain pair's to three digits, and AC and transient analyses
at the default, their own operating points included. The quads' figures, a
thousandth of the plain pair's and less, are at the solvers' numerical noise,
and differ between them at any tolerance. The deck says `.options klu` after
its title, which `mc_source` reads again with the circuit; each analysis's
command says `option reltol=...` first, as ngspice keeps it across analyses, as
a transient says its method (next entry). A test checks that ngspice reports
KLU as its solver, as it ignores an option that it doesn't know.
*Rejected:* KLU at the default tolerance throughout (above); `reltol=1e-6`
throughout (it bounds a transient's error per step too, and moved transients'
figures well beyond the solvers' difference, the same with SPARSE: the mirror
bank's settling after layout to 1 % from 53 to 71 ns on gf180mcuD, failing its
test that a finer step changes it by under 0.5 %); selecting KLU in the PDKs'
`.spiceinit` (the matrix solver is no PDK's choice, and every deck, with a PDK
or without, is simulated alike).

**Transient integration is selected per analysis.** `Tran(...,
method="trapezoidal")` is the default, and `method="gear"` chooses Gear;
`Simulator.tran` exposes the same keyword-only option. Existing positional
arguments keep their meaning. The DAC uses Gear through this option, with
its refined comparison explicitly choosing trapezoidal integration, instead
of a private analysis subclass. Every transient writes its method, including
the default: ngspice keeps this option across analyses, and a preceding Gear
analysis must not change a later default analysis or the next Monte Carlo
seed's sequence. Runtime validation rejects unknown methods before starting
the simulator. A real RC regression compares both methods with the analytic
response and checks mixed analyses and two seed reloads against standalone
baselines.
*Rejected:* changing the global default to Gear (changes other benches);
putting the choice on `Simulator` (mixed analyses need independent choices);
writing only nondefault options (lets Gear leak into later defaults);
keeping the DAC's private subclass or accepting arbitrary SPICE option
strings (hides a reusable choice and bypasses typed validation).

**Operating points may update independent DC sources.** `Op(sources={...})`
updates top-level testbench voltage and current sources immediately before
its operating point. `Simulator.op` accepts the same keyword-only mapping;
existing positional probes keep their meaning. Keys are exact schematic
device names, resolved through the circuit's typed devices and the
netlister, rather than SPICE element names. Values are finite SI DC values.
The analysis copies and normalizes the mapping, exposes an immutable view
and renders it in name order, so caller mutation and insertion order cannot
change an analysis or its cache identity. Unknown sources and devices of
another kind are rejected before simulation. AC and transient source
descriptions remain unchanged.

Updates persist through later analyses in the same seed until overwritten.
Each Monte Carlo reload restores the schematic source values, then replays
the analysis sequence; separate runs start from the schematic too. The DAC
writes all six controls at every code, including zero, in one replayed
sequence per seed in a shared simulator session. This retains one physical
array realization and the measured benefit
of sharing model loading across all eight operating points.
*Rejected:* a private `Op.command` subclass (the bench must know backend
syntax); arbitrary public commands (untyped changes beyond source values);
mutating the source proto (changes circuit identity); resetting every source
before every point (loses useful partial-update semantics); separate model
loads per code (repeats startup work), or independent mismatch samples per
code (changes the transfer statistic).

**Probes walk the circuit.** A probe is the path to a net, `DUT.X1.mid`. It
used to be split at dots, so a net named after a terminal (`DUT.M1.d`) became
instance M1's net `d`. `simulator.probe_vector` takes the rest of the path as
a net if the module has a net of that name, and otherwise follows the next
instance; in a module of SPICE text, such as an extracted layout, the rest
names a node of its flat netlist. A probe of a net that doesn't exist is an
error, not a missing vector later, and so is a probe of a port inside an
instance (`DUT.y`): ngspice has no node of that name, as the port's node is
the parent's net. *Rejected:* forbidding dots in net names
(the drawing parser names unlabelled nets after a terminal, `M1.d`).

## Running bench measurements in Bazel

**Bench measurements declare solver work before checks run.** Specs name bench
factories and typed measurement calls in `@spec(benches=...)`. Factories configure
benches; preparation functions produce simulation requests, and readers consume
completed, read-only waveform data. Population declarations own Monte Carlo and
gradient cases. Undeclared calls fail instead of executing a solver. Adaptive
measurements use explicit protobuf state and bounded Step/Done transitions, each
invoked once after its preceding results. The public immediate simulator and
condition sampling APIs are removed. Sweeps execute the same declared protocol.

Bazel plans requests before sharding checks and gives each distinct complete
solver session one action in a block/PDK/netlist pool. Canonical protobuf requests
and a small circuit-independent kernel isolate solver cache keys from framework,
bench and spec Python. Ordered analyses and seeded session grouping retain their
existing numerical semantics. Raw numeric payloads are persisted with volatile
headers removed. Model files and initialization remain explicit solver inputs;
post-layout planning still requires verified extraction. A fixed BUILD stage
capacity bounds adaptive action expansion; request counts use map_directory.
The shared pool means a cold method-specific test builds the pool's simulations.
This supersedes the earlier scalar measurement batching and inline scheduling
choices under "Superseded" below.
*Rejected:* replaying specs to discover requests (can repeat expensive arbitrary
computation); method names as orchestration strings (poor navigation and typing);
serializing arbitrary domain objects (unnecessary restrictions on bench results);
independent request pools per shard (duplicates solver work); including full
framework runfiles in solver actions (defeats caching); splitting seeded sessions
or merging approximately similar analyses (can change numerical semantics).

**A solver action runs the kernel alone.** Every solver action's key holds
the kernel's closure (kernel.py, the code generated from session.proto, the
protobuf and runfiles libraries that it imports, Python and ngspice), so a
change to any of it reruns every simulation of every block (about 28
CPU-hours at !191). `//ic/ledare/sim:kernel_closure_test` pins the kernel's
files and its runfiles' repositories, whose names change with an upgrade of
Python or of the protobuf wheel. What the rest of Ledare needs to know
about a session and the solver doesn't, such as its models, travels in its
plan (`PreparedSession`, preparation.proto), which merging and readers read
and no solver action does, so it changes no solver action's key;
session.proto holds what the kernel reads and writes, and says how.
*Rejected:* a launcher around the kernel (a second program in every key:
f484c67b changed the one that planning had to report other actions'
phases, and so reran every simulation); a protobuf codec of the kernel's
own, so that neither session.proto nor protobuf is in the closure (a second
reader of one schema to keep in step; with session.proto holding only the
kernel's protocol, it would save a rerun only at a protobuf upgrade); a
`genquery` of the kernel's `deps()` as the pin (it doesn't follow
toolchains, which bring Python and the protobuf runtime, and it holds rules
that never reach the key). The pinned names carry the exec platform's, so
the test runs on Linux x86-64 alone.

**A simulation pool's actions have no deadline of their own.** Planning,
merging and solver actions run until they finish, and a command's outer
timeout (AGENTS.md, "Bazel") stops one that hangs, which Bazel's progress
lines list among the longest-running actions; what finished stays cached. Bazel bounds no build
action (it drops `timeout` from Starlark's `execution_requirements`, and
`--modify_execution_info` sets no value), so the deadline was the
kernel's and a launcher's; on a loaded machine a session that took about
200 s on a quiet one exceeded its 300 s, and its spec's test failed to
build with the cause only in the build's output. In-process simulation
keeps its deadline: `kernel.execute` takes one from each caller,
`preparation.local` (sweeps' and standalone tools' specs) and `Simulator`
(a sweep's operating points and other direct simulations).
*Rejected:* deadlines measured per block (the deadline is in every
action's key, so changing it reruns the block's simulations, and a heavier
load still exceeds it); one generous fixed deadline (in every action's key
too, and the outer timeout already stops a hang); reporting a timed-out
simulation as a timeout (a build action that fails fails its test to
build, whatever ends it); writing a result that says so, for the test to
report (it would cache the failure).

**Prepared-data spec checks share one target per circuit and PDK.** With solver
sessions in independent build actions, per-method scheduling no longer separates
expensive computation. The migrated check targets took about 1 to 4 seconds
each, while splitting methods and conditions repeated Python startup and bench
catalog construction. Remove `test_schedule` and `spec_test`: each schematic or
post-layout circuit has one check target, defaulting to one shard and small size.
Whole-target `shard_count` and `size` remain available for expensive result
processing; existing simulation-era overrides are removed. Simulation stages
and planning batches remain in `simulation_schedule`. Method selection uses the
runner's repeatable `--test` argument after the shared pool is built. This
supersedes the per-method check scheduling choices under "Superseded" below.
*Rejected:* retaining old method targets and timeouts for hypothetical future
processing costs (adds BUILD/API complexity and repeated work without a measured
need); removing whole-target sharding (unnecessarily prevents parallelizing
large waveform reductions); moving solver timeouts back onto checks (checks
cannot bound their build dependencies).

**A spec check's simulations and arguments are rules that read the block's
LedareBlockInfo, and its planner is the check's own program.** A spec check
of a block on a process, before layout or after it, is four targets, which
`_spec_check` in ledare.bzl makes. `<check>_simulations` (`spec_simulations`
in ic/ledare/spec/simulation.bzl) plans and simulates from the block's
`name`: its generator, spec, label, parameter and requirement files on the
process, and `simulations` schedule, all from the provider; and for a block
with a layout, before layout too, from the cells that its layout action
drew, `name_<pdk>_layout`'s LedareLayoutInfo (`spec_cells`; specs.md,
"Area, power and delay"). `<check>_arguments` writes the test's arguments,
one a line, from the same providers and the pool, which says how many
stages it has, and has the files that they name in its runfiles; an
argument that is empty or has a
line break, which a line can't carry (any character at which Python's
`str.splitlines()`, with which argparse reads the file, breaks a line:
`\n`, `\r`, `\v`, `\f`, `\x1c` to `\x1e`, U+0085, U+2028 and U+2029), or
that starts with `@`, which argparse would read as another file's path from
the working directory, fails the build. Each runner reads the file with
ic/ledare/arguments.py. The test, a py_test
of ic/ledare/spec/runner.py, gets `@<its path in the runfiles>`, and
`--test` after it. The planner, `<check>_simulations_plan`, is the runner
as a binary with the test's dependencies (the block's `name`, its PDK, the
runner), which the macro makes beside the test and the pool takes as its
`runner`. So what is chosen when BUILD files load stays there (each
check's name, the test's size, shards and tags, the PDK's models), the
number of stages is known only at analysis time, and a check made in
another package depends on the block's targets, never its sources, as a
variant's do (blocks.md, "A variant is made from its block's target,
..."). The symmetry test's
pool, `symmetry_simulations`, plans its calibration alike, with a planner
and a schedule of its own (verification.md, "The symmetry and matching
tests' simulations and arguments are rules ...").
*Rejected:* the planners in the provider (a cycle, testonly, and their
PDKs in the closure of everything that depends on a block: blocks.md, "A
block's name is a rule that forwards its code and returns
LedareBlockInfo"); a planner that depends only on the PDK's descriptor, so
that one per block could be there (planning lowers each request through
the simulator, which finds the PDK's root (its `PDK_ROOT`, in the PDK's
repository) to put the kernel's placeholder in its place, so every request
would be made otherwise, to save a binary beside a test that the macro
makes per process anyway, with its PDK); the arguments' file written by
the pool, three targets per check rather than four (the pool's files are
its simulations, which `bazel build` of it makes, and `$(rlocationpath)`
names a target of one file, so the file would need a target of its own
anyway, a filegroup of an output group); the test's `args` naming a target
per stage, as they did (the stages would have to be known when BUILD files
load, which another package can't know of a block); a test rule of
Ledare's that runs the runner with arguments built at analysis time
(rules_python's launcher, runfiles, sharding and coverage would be
Ledare's to keep alike).

## Deferred

* **Simulating a parent with some blocks' extracted netlists** in place
  of their schematics, which `Block.instance` and `ExternalSpice` modules
  allow.

## Superseded

> The entry below is superseded in part by "Bench measurements declare solver
> work before checks run" and "Prepared-data spec checks share one target per
> circuit and PDK": `test_schedule`, `spec_test` and the per-method spec targets are
> gone, and a spec check has one shard by default, not eight. "Gradient cases
> and symmetry calibration use single-CPU Bazel actions" removed `symmetry_workers`.
> `parallel_py_test` and `LEDARE_WORKERS` remain.

**Bazel schedules spec conditions; an action uses one CPU unless it declares
more.** A spec test has one unittest case per method and condition, spread
over eight single-CPU Bazel shards by default (`ledare_block.shard_count`).
Blocks declare expensive methods in `test_schedule`, using
`spec_test(shard_count=..., workers=..., size=...)`: each method gets its
own target, with that many condition shards, each reserving `workers`
CPUs. Other methods remain single-CPU actions. The public spec label is a
test suite containing every group, before and after layout. Explicitly
testing that label still checks every method; stale method names fail at
runtime. This lets block writers balance PVT conditions independently and
keep useful sample parallelism for Monte Carlo statistics and gradients,
without charging their CPU budget to cheap conditions. A statistic still
uses every sample, and a finite difference every paired measurement; their
seeds, limits and reductions are unchanged. Each shard writes its own
partial report, and the datasheet merges groups and shards by block, PDK,
module and netlist, keeping the worst margin and summing counts.

`parallel_py_test(workers=N)` sets `LEDARE_WORKERS=N` and `cpu:N` together;
spec groups, standalone parallel tests and `symmetry_workers` use it.
Nested evaluations share the budget: an inner evaluation runs in its
caller's worker, unless the outer evaluation has only one condition, in
which case the inner one can use the pool. Thus eight workers cannot turn
into sixty-four simulators. PDK conformance keeps twelve gradient workers,
comparator benches four bounded workers, and `check.extract_verified` runs
LVS and PEX concurrently only within the same budget (two CPUs for its
integration tests). Symmetry calibration and expensive statistics use
eight workers where declared by the blocks. The rows checks keep their
four workers and `cpu:4`, and the sweep integration test has two
single-worker variants and `cpu:2`. Increasing a test's size changes its
timeout and memory estimate, independently of its CPU reservation.
CPU reservations inform Bazel's scheduler; they are not OS CPU quotas.
The pinned Bazel resource manager deliberately allows some overallocation
(it checks that 60 % of an incoming CPU request fits, then accounts for the
full request). The action's worker bound still holds. Inflating CPU tags to
compensate would misstate the resources and couple declarations to that
scheduler heuristic, so the tags state the actual worker limit.
Standalone sweeps explicitly choose their own `--jobs` and `--workers`,
outside Bazel's action scheduler. `LEDARE_WORKERS` defaults to one in other
Bazel tests. Each evaluation inherits and isolates its context,
also when serial, so recording and the nested-worker marker stay local.
Type checking, linting, Rust code generation and linking are also capped
at one worker: `TY_MAX_PARALLELISM=1`, a Ruff launcher that sets
`RAYON_NUM_THREADS=1`, `rules_rust`'s `codegen_units=1`, and LLD's
`--threads=1` in both target and exec configurations. Rust's test harness
gets `--test-threads=1`. The BLAS/OpenMP test limits remain in place.
*Rejected:* serializing every sample (would make the large Monte Carlo and
gradient cases substantially slower); sizing every spec action for eight
CPUs (large reservations keep cheap conditions waiting); sharding whole
methods only (a PVT test's conditions would still occupy one shard);
automatically splitting arbitrary statistics across Bazel actions (Bazel
cannot infer their reduction or capture a Python callback; it would need a
new measurement and reduction protocol); changing timeout sizes to cover
oversubscription (doesn't fix resource accounting); declaring extra CPUs
without bounding nested pools (eight workers could still spawn eight each).

> The entry below is superseded by "Bench measurements declare solver work
> before checks run": `@spec(measurements=...)`, `spec_test(batches=...)` and
> `MeasuredValues` are gone. A Monte Carlo population is now declared in
> `@spec(benches=...)`, as `MonteCarlo((bench, call), n)`, and Bazel runs each
> solver session as an action.

**Monte Carlo measurements can be declared build actions, with the complete
statistic checked by a test.** `@spec(measurements=MonteCarlo("measure", n))`
names a pure measurement method and its sampling plan; the test receives
`MeasuredValues`, every sample in sample-number order. A measurement returns
a scalar or a string-keyed mapping of numbers. `spec_test(batches=N)` creates
N independent single-CPU actions with declared binary protobuf outputs,
followed by the method's one-CPU check shards. N is a BUILD choice, not a
worker limit of eight, so local scheduling and future remote execution can
distribute much larger sample populations. Each action constructs only its
own samples. Sessions, rather than individual samples, are distributed
round-robin across batches over all outer conditions: SKY130 loads its
models once per eight seeds, and splitting those seeds between actions
would repeat the whole session. Sample k still has seed k, with no change
to limits, sample counts, ddof or aggregation. The final check validates the
plan/circuit identity, batch coordinates, session ownership, and complete,
unique sample coverage before applying the original statistic. Expectations
inside measurement methods are errors: only checks record expectations.
Simulation exceptions fail their build action, allowing retries instead of
caching an error as a successful sample artifact. No action has a
deadline of its own (see "A simulation pool's actions have no deadline of
their own"). Each action reserves one CPU and an estimated 512 MB locally.
Runfiles carry the hermetic Python/simulator/PDK tools, and parameters,
extraction and LVS reports are explicit action inputs in the target
configuration. The executable uses the execution configuration. Post-layout
measurements verify LVS before simulating, as the previous runner did.

The OTA variants and mirror bank use this path first, exercising scalar
and keyed results and multiple PVT conditions. Other worker pools retain their correct CPU accounting. Gradients and
symmetry calibration move to build actions in the following decision. Sweeps evaluate the declared plan in process under their own
worker budget. The cost is that sample simulations are build dependencies:
`bazel build` of the test computes them, and test filters apply afterwards.
The method targets retain useful selection granularity. More batches can
also add startup overhead and empty actions once there are fewer sessions
than batches, so BUILD files choose the granularity.
*Rejected:* serializing all samples (loses useful parallelism); more
in-process workers as the only scaling mechanism (one action cannot span
remote workers); averaging per-batch deviations or checking batches
separately (changes the statistical claim); passing test undeclared outputs
between shards (they are not declared build dependencies); capturing arbitrary
Python callbacks (Bazel's action graph is declared before tests execute,
and callbacks do not declare their reduction); one action per sample without
respecting simulator sessions (duplicates model loading and simulations).

> The entry below is superseded in part by "Bench measurements declare solver
> work before checks run" and "Prepared-data spec checks share one target per
> circuit and PDK": `gradient_test()`, `MeasuredValues` and `symmetry_batches` are
> gone, and gradient cases are `Gradients(...)` populations
> in `@spec(benches=...)`. The symmetry calibration's planning action
> remains; `symmetry_batch_timeout` is gone (see "A simulation pool's
> actions have no deadline of their own").

**Gradient cases and symmetry calibration use single-CPU Bazel actions.**
`Gradients("measure")` declares the sixteen cases that `per_gradient` already
uses: both parameters and polarities, both axes and signs. The named method
returns a scalar or keyed values, and the check reduces all cases with
`MeasuredValues.gradient()` or `.gradients()`. These share the existing
callback path's case construction and finite-difference reduction. Case IDs
identify outputs without changing Monte Carlo seeds. The six block gradient
methods use `gradient_test()` instead of eight in-process workers;
outer conditions remain declared, budgets and reference gradients unchanged.
Adaptive simulator calls within a measurement remain sequential. Sweeps
execute the same plan under their explicit worker budget.

Symmetry requires a run-time planning phase: each group's calibration depends
on the currents at the operating point named by the block's spec. A declared
single-CPU action computes those currents and records exactly the distinct
(unit geometry, current per finger) requests that the existing group
comparison makes. It runs that comparison with a collecting sigma callback;
the provisional results are discarded. Request selection depends only on
the devices, currents and extracted connectivity, never on sigma, so this
reuses the existing rules for off and parallel-merged groups instead of
maintaining a second selector. The plan is a binary protobuf bound to the
PDK descriptor, circuit and extracted netlist. The generator/package equality
and extraction naming checks remain in force.

`symmetry_batches` (default one; sixteen for blocks previously using eight
workers) distributes complete simulator sessions across all calibrations.
Each action uses one worker and CPU.
The generic batch executable depends on the framework and PDK, not block
code; target-configuration inputs and hermetic execution tools are declared.
The final single-CPU symmetry test validates plan identity, batch ownership,
and complete unique seed coverage, computes each full 100-sample standard
deviation in seed order with ddof=1, and runs the original comparisons and
known-shortfall checks. Missing samples and simulation failures cannot produce
a passing or cached-error calibration. Blocks without an operating point or
active calibration requests have empty batches. This adds planning/startup
overhead, but allows different geometries and biases to run concurrently as
well as samples within each calibration. Samples that share a SKY130 session
stay together to avoid duplicated model loading.
*Rejected:* serializing the gradient and calibration simulations (loses useful
parallelism); retaining wide worker pools as the only scaling mechanism
(cannot distribute one action across remote workers); declaring every
possible unit/current in BUILD (currents are simulation results); a separate
group-selection implementation (can drift from the actual symmetry checks);
combining partial deviations or omitting samples (changes limits); splitting
adaptive iterations between actions (later simulations depend on earlier
results); generating Bazel targets after planning (the static batch actions
can read a dynamic manifest without changing the action graph).

> The entry below is superseded by "Prepared-data spec checks share one target
> per circuit and PDK": `gradient_test()` is gone. `gradient_cases.bzl` still
> defines the cases' order.

**Gradient scheduling defaults come from the framework's case definition.**
Blocks identify a gradient method with `"test_gradient": gradient_test()`;
they need not repeat the number of gradient cases in BUILD. The shared
`gradient_cases.bzl` defines their stable order once, exports it to the Bazel
helper, and writes the typed Python constant consumed by both declared and
callback measurements. The default is one batch per case (sixteen today),
so a nominal-only method gets one case per action. For multiple outer
conditions or different startup costs, `gradient_test(batches=N)` overrides
the grouping while preserving all required cases. The required measurement
population and the scheduling choice are separate. Symmetry calibration is
a different Monte Carlo plan and retains its own batching controls.
*Rejected:* repeating a fixed `batches=16` in every block (duplicates framework
knowledge); a second independent case count in Starlark (can drift from
Python); making all `spec_test` entries batched by default (ordinary methods
have no measurement plan); discovering Python decorators during Bazel
analysis (requires executing block code before its dependencies are built).

> The entry below is superseded by "Bench measurements declare solver work before
> checks run" and "Prepared-data spec checks share one target per circuit and
> PDK": `test_schedule`, `spec_test` and `@spec(measurements=...)` are gone.

**Declared measurements require an explicit Bazel scheduling choice.** A
method with `@spec(measurements=MonteCarlo(...))` or `Gradients(...)` must
choose `batches` or explicitly choose `workers` in `test_schedule`.
`gradient_test()` supplies the framework's default batch count. A value of
one is valid: `spec_test(batches=1)` creates one single-CPU measurement
action; `spec_test(workers=1)` deliberately evaluates measurements in the
check's process. `spec_test` distinguishes an omitted worker count from an
explicit one, while both still reserve one CPU by default. A bare
`spec_test()` or a shard-only override cannot accidentally enable inline
measurements. The macro passes inline permission only to the selected
method's runner when `workers` was explicitly set and there are no batches.

The Bazel runner validates selected methods before loading parameters,
building the circuit, or partitioning tests into shards, so an empty shard
cannot hide a missing choice. The error names the spec, its unscheduled
methods and the BUILD entries to add. Methods assigned to other targets
are excluded from this check. Sweeps and standalone `run_spec` keep their
in-process evaluation path and explicit worker budgets. Callback-based
`evaluate` and nested evaluations retain the existing default of one
worker; no new scheduling requirement applies to callbacks. This catches
forgotten BUILD declarations without forbidding deliberate serial work.
*Rejected:* silently computing declared measurements inline (a forgotten
entry can turn a distributed calculation into an unexpectedly slow test);
requiring multiple workers or batches (serial execution is a valid choice);
requiring batches alone (an explicit in-process worker budget is also a
valid choice); treating every scheduling entry as permission to run inline
(a shard or timeout override says nothing about sample execution);
enforcing the requirement in `SpecRun` or `evaluate` (would also reject
sweeps, standalone callers and legitimate serial nested evaluations).
