<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Simulation pool internals

Internal reference for Ledare's sign-off planners, deck compilation, pool
merging, profiling, and `pool_gate`. User-facing simulation concepts and
`simulation_stages` are in [simulations.md](../simulations.md).

## A check's own measurements

A sign-off check that simulates, as the symmetry test's calibration and the
electromigration pool (which also keeps MOSFET channel currents for hot
carriers), states what it simulates in the program that plans its pool, never as
a measurement type. The electromigration pool's and the symmetry test's planners
are Rust programs, one for every block and PDK (the toolbox's
`ledare/toolbox/signoff/pools/em_plan.rs`, which a PDK's pool entry names,
`//ledare/toolbox/signoff:electromigration_planner`; and
`ledare/signoff/measure/symmetry_plan.rs`, `//ledare/signoff/symmetry:plan`),
whose measurements are each a `Measurement` of the stages that every sign-off
pool shares (the crate `signoff_prepared`,
`ledare/signoff/measure/prepared.rs`): an entry's first stage, `Start::Once` of
simulations complete once simulated or `Start::Step` with its state, and each
later stage's `advance`, of that state and the stage's sessions' analyses,
`Next::Step` or `Next::Done`. Each `Simulation` is a fixture, its condition and
what it simulates, its analyses, probes and kept devices (`kept`), which the
planner writes into the stage's file of simulations (`StageSimulations`,
ledare/sim/simulations.proto); the PDK's compile program, which the pool's round
runs once a stage (`LedareCompile`), makes the stage's requests of them, and the
stage's index places each simulation in its session
([The simulations' format](../proposals/done/pdk_packages.md#the-simulations-format)).
An activity's metered transient is complete at once (`em_plan.rs`):

```rust
Measure::Period(name) => {
    let found = period(hooks, name, &entry.condition)?;
    Ok(Start::Once(vec![metered_transient(
        &found,
        dut,
        &entry.condition,
    )?]))
}
```

`period` gives the activity's testbench and timing, and `metered_transient`
builds the transient of them, the one place that makes it. Where the period's
start is above 0 it gives the transient the time from which its readers read it,
that start, in the deck compiler's `Tran.read_from`, which only sign-off's
planners set, and none where the period starts with its transient, which is then
read whole; the compiler has ngspice store it from two greatest steps before
that time, or whole (`ledare/toolbox/ngspice/compile/stored.rs`;
[decision](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator), "An
activity's transient is stored from ..."). When at least one 0 V meter source
was inserted, it names SPARSE in the compiler's `Tran.solver`, which too only
sign-off's planners set, and the compiler selects it for the transient and for
the operating point kept after it, restoring KLU after each (the same section,
"An activity's metered transient solves on SPARSE ..."); when no 0 V meter is
inserted (as in a layout-less target's circuit-only pool without PDK resistors),
`Tran.solver` stays at the deck's default, KLU.

Their hooks are the block's spec of data's, built from its hooks' file by the
runner's crate `spec_fixtures` (`ledare/signoff/measure/hooks.rs`), and the
readings of the checks that read the pools are the readings' programs', the
toolbox's `//ledare/toolbox/signoff:pool_readings`, which the PDK's
electromigration pool entry names, and, of the symmetry test's calibration,
`//ledare/signoff/symmetry:read`, from the pools' results.

### Adaptive sign-off planners

The symmetry test's calibration is an adaptive search in Rust, in the stages
that every sign-off planner in Rust shares (`signoff_prepared::Measurement`,
[ledare/signoff/measure/prepared.rs](../../ledare/signoff/measure/prepared.rs)).
Where a group asks for the drops and the spec declares a typical DC state, it
simulates that state, then the devices held at its currents, then each matched
unit's Monte Carlo samples; where the comparison asks only for the units of
groups of resistors or capacitors, as of the CDAC's capacitors, it simulates
their samples at once, in its first stage; and where it asks for neither, it
plans nothing. Each sample is in the complete session of its `session_seeds`,
and then it is done
([ledare/signoff/measure/symmetry_plan.rs](../../ledare/signoff/measure/symmetry_plan.rs)).
Its pool's planner, `//ledare/signoff/symmetry:plan`, plans each stage from the
stage before, and its readings' program, `//ledare/signoff/symmetry:read`,
reduces the samples of the last:

```rust
impl Measurement for Calibration {
    fn max_stages(&self, _: &str) -> u32 {
        MAX_STAGES
    }

    fn advance(
        &self,
        _: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        let state = calibration_state(state)?;
        match state.phase {
            0 => {
                let bench = self.bench()?;
                let held = held_devices(&bench.testbench, &self.package, first(&sessions)?)
                    .map_err(Fault::Raised)?;
                Ok(Next::Step {
                    simulations: vec![Simulation {
                        fixture: compile::Fixture {
                            testbench: MessageField::some(held),
                            ..Default::default()
                        },
                        condition: nominal(),
                        plan: analysed(vec![op()], Vec::new()),
                    }],
                    state: state_bytes(&CalibrationState {
                        phase: 1,
                        ..Default::default()
                    }),
                })
            }
            ...
        }
    }
    ...
}
```

The state message belongs to the check's package. It carries everything needed
between stages; a field set on `self` carries no workflow state.
`data.state_as(MessageClass)` checks the state's type. A step contains at least
one simulation. An early `Done` makes no later solver requests, and requesting
more than `max_stages` is an error. A Rust planner's measurement steps alike,
through `Measurement::max_stages` and `advance`: the electromigration test's DC
state simulates its operating point, then each device held at its terminals'
voltages, then is `Done`, its state, `DcTerminalsState`, holding each terminal's
current and voltage (`em_plan.rs`).

## Measuring a pool

Build one pool at a time with Bazel's execution log and per-mnemonic CPU
metrics. For example:

```sh
timeout -k 60 -s INT 3600 bazel build \
  //blocks/double_tail:double_tail_gf180mcuD_simulations \
  --execution_log_json_file=/tmp/double-tail-execution.json \
  --build_event_json_file=/tmp/double-tail-events.json \
  --experimental_record_metrics_for_all_mnemonics
```

The execution log gives each `LedareSimulate` action's wall time and cache
status; the build events give CPU time aggregated by mnemonic. Cached actions
measure cache access, not solver work, so keep those apart when comparing runs.
Actions satisfied by the local action cache are absent from the execution log:
it describes this invocation, not everything a cold build would execute.
Ordinary builds should reuse the cache.

To inspect cached request files, add `--remote_download_outputs=all`, or limit
downloads with `--remote_download_outputs=minimal` and
`--remote_download_regex='.*/(stage_[0-9]+_plan\.binpb|compiled_[0-9]+\.binpb|[a-z0-9]+_requests_[0-9]+(/.*)?)$'`.
Read the sessions that each stage's index, `compiled_<n>.binpb`, names; a
directory in `bazel-bin` can retain files from an earlier build that this index
doesn't name. A stage's requests are the pool's, `<pool>/<set>_requests_<n>` of
each of the simulator's sets; its results are the solver target's,
simulation.bzl's `solve/<set>_results`, in the configuration of the stage's
round, under `bazel-out/<cfg>-ST-<hash>/bin/`, which the stage's target,
`<pool>_results_<n>`, gives (`bazel cquery --output=files`). With path mapping,
the execution log names every solver action's paths
`bazel-out/cfg/bin/ledare/sim/sessions/solve/...`, whichever pool and stage
asked for its session, and its target `//ledare/sim/sessions:solve`; a session
that another pool or stage simulated is a cache hit. There is no tool yet that
times a pool's requests separately.

### Comparing pools across commits

To check that a change leaves simulation pools' plans and their compile actions'
files unchanged (for instance, across changes to planning or to the compile
program), use the manual tool `//ledare/spec/gate:pool_gate`, which is
`testonly`, as it links the ngspice simulator's merge library, and which
`bazel run` runs. Building a multi-stage pool's later plans needs its earlier
stages' simulations, so `list` can execute `LedareSimulate` actions on a cache
miss.

To check both the plans/requests and that no solver action's key changed at the
changed commit (see
[measurement_api.md, The steps](../proposals/done/measurement_api.md#the-steps)),
run both `list` invocations in **one checkout, one Bazel output base, and with
the same Bazel flags** (including `--remote_download_outputs=minimal`, which
`list` sets):

1. At the base commit, build all pools with `pool_gate list`. The shared disk
   cache (`~/.cache/bazel-disk`) satisfies already-built layouts, extractions
   and simulations as cache hits and populates this output base's local action
   cache without a multi-hour cold rebuild.
2. At the changed commit, in the same output base and with the same flags, run
   `pool_gate list` with `--execution_log_json_file`. An action whose key is
   unchanged is satisfied by the local action cache and is **absent** from the
   execution log ([Measuring a pool](#measuring-a-pool)); any `LedareSimulate`
   entry in the log — whether executed or a disk-cache hit — means a solver
   action's key changed (or the download flags differed between the two runs).

```sh
# At the base commit, populating this output base's local action cache:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --timeout=7000 --output=/tmp/gate-before.txtpb

# At the changed commit, in the same checkout, output base and flags:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --timeout=7000 --output=/tmp/gate-after.txtpb \
  -- --execution_log_json_file=/tmp/gate-exec.json

# Compare the two listings:
timeout -k 60 -s INT 3600 bazel run //ledare/spec/gate:pool_gate -- \
  compare /tmp/gate-before.txtpb /tmp/gate-after.txtpb
```

Where a comparison must also run without relying on the local action cache (for
example, on a narrow subset of pools in a fresh output base), a dedicated empty
`--disk_cache=<dir>` works as well; in that case `--execution_log_json_file`
records `LedareSimulate` disk-cache hits too, so verify that every
`LedareSimulate` entry in the log is a cache hit rather than executed.

`list` finds every `spec_simulations`, `symmetry_simulations`,
`electromigration_simulations` and `channel_simulations` target by rule kind
across `//blocks/...`, `//ledare/...` and `//framework_tests/...`, excluding
negative `fails_to_build_test` fixtures and test fixtures under
`//ledare/tests/` tagged `no-pool-gate` — wiring-only analysis-test fixtures and
the drawn-layout pools (`postlayout`, `symmetry`, `electromigration` and
`hot_carriers`) of a `rules_for_tests.sweep` variant with `undrawable = True`,
whose layout cannot be drawn by design, while keeping its spec pool before
layout listed (real pools are all tagged `manual`, so `manual` is never
excluded). Elsewhere the tag excludes nothing: the pool stays listed and the
gate's aspect refuses the tag, so the tag can't hide a block's pool. Pass target
patterns before `--` to narrow or exclude pools (for example `//blocks/ota/...`
or `-//ledare/...`), and pass Bazel build flags after `--`. `list` enforces its
own finite deadline (`--timeout=<seconds>`, default `3600`), stopping its Bazel
child with `SIGINT` and escalating to `SIGKILL` after 60 s; wrap the outer
`bazel run` in `timeout -k 60 -s INT <s>` as well. It builds with
`--remote_download_outputs=minimal`, a `--remote_download_regex` that downloads
only each stage's plan and its compile action's files (skipping results), and
the aspect `//ledare/spec/gate:unlisted.bzl%unlisted_pool` with
`--output_groups=+pool_gate_unlisted`. Layout pools on PDKs that do not list
their pool kind declare zero actions and set `SimulationsInfo.listed = False`,
which that aspect surfaces in `pool_gate_unlisted`; `list` skips those pools,
reports each skipped pool on stdout, and still refuses any active pool that
emits no `stage_<N>_plan.binpb`, any pool marked unlisted that nonetheless emits
any output, and a scope with no active pool (writing no listing).

For each pool, `list` records its rule kind, decodes every stage's plan,
`stage_<n>_plan.binpb` (`ledare.spec.Preparation`), writes
`Preparation.identity` on its own line apart from the SHA-256 of the decoded
plan with `identity` cleared, writes the SHA-256 of the plan without what else
binds it to its identity (`unbound_plan_sha256`: a symmetry pool's
`ledare.CalibrationState` carries a digest of the PDK, the circuit and the
extracted netlist, and its batch a digest of that plan), and of each stage's
compile action the SHA-256 of its file of simulations, and of that file decoded
with every simulation's name cleared (`unnamed_simulations_sha256`), its index
and its state, of every request of each of the simulator's sets,
`<set>_requests_<n>`, and of each plot's marker, as Bazel's record of the
action's declared outputs gives them, without scanning directories in
`bazel-bin`. The output is a deterministic, sorted
`ledare.spec.gate.PoolListing` textproto
([gate.proto](../../ledare/spec/gate/gate.proto)).

`compare` refuses empty listings, pools with no stages, and any pool whose
stages disagree on `Preparation.identity` (a pool's identity must match across
all of its stages). It reports every request whose bytes differ, every stage
plan that differs apart from `Preparation.identity`, and each pool's pool-wide
identity change on its own line. A stage plan that differs only where it binds
its pool's identity (both listings record `unbound_plan_sha256`, and the two
agree) it reports apart, as
`plan changed only where it binds its pool's identity`. A file of simulations
that differs only in its simulations' names, the names that a type gives the
simulations it plans, which no compile program reads (both listings record
`unnamed_simulations_sha256`, and the two agree), it reports apart, as
`simulations changed only in their names (allowed)`, and passes; any other
difference of a compile action's file, its file of simulations among them,
fails. It exits 0 only when the listings match, or differ only in their files'
simulations' names, or when only pool-wide identity changes, and plans that
differ only where they bind the changed identity, occurred in pool kinds
explicitly permitted by `--allow-identity-changes=<scope>`; a plan that binds
another identity while its pool's identity stays fails.

A listing that a tool before `unnamed_simulations_sha256` wrote, as a base
listed in a checkout of an older commit, has no such digest. Where one of the
two listings lacks it, `compare` passes a file of simulations as changed only in
its names where that listing's own digest of the file is the other's digest with
names cleared, so a base of no names, listed by the older tool, and a branch
that names its simulations pass; where neither has it, any difference of the
file fails. The older tool's `compare` refuses a listing that holds the new
field, so compare with this tool, or a later one, any two listings of which
either was written by it.

The scopes of `--allow-identity-changes`:

- `--allow-identity-changes=spec` permits `spec_simulations` pools (step 3 of
  [measurement_api.md](../proposals/done/measurement_api.md#the-steps), where
  spec pools' first-round inputs change);
- `--allow-identity-changes=signoff` permits `symmetry_simulations`,
  `electromigration_simulations` and `channel_simulations` pools (step 7 of
  [measurement_api.md](../proposals/done/measurement_api.md#the-steps), where
  sign-off pools' Rust planners hash their own input);
- individual rule names may also be given, comma-separated or repeated.

For the no-solver-rerun check in one output base, verify that
`--execution_log_json_file` holds **no `LedareSimulate` entry at all** (neither
executed nor a disk-cache hit). When comparing across separate output bases with
a dedicated empty `--disk_cache`, `--execution_log_json_file` records disk-cache
hits as well as executed actions, so verify instead that every `LedareSimulate`
record is a cache hit.

The pairing mode of the merged plans' dealt Monte Carlo members
(`list --pairing`, `compare --allow-dealt-mismatch`), which measurement_api.md's
Decided 4 used, went with the merged plans at step 6 of
[pdk_packages.md](../proposals/done/pdk_packages.md#step-6s-gate): a change of
the dealt values is now one of the requests that a stage's compile action
writes, which `list` reports by its digest and `compare-held` by what its
session holds.

#### The held-equal listing

Step 6 of [pdk_packages.md](../proposals/done/pdk_packages.md#step-6s-gate)
changes the format of every result, so its gate holds equal what the format
leaves alone rather than bytes. `pool_gate held` lists it, and
`pool_gate compare-held` compares two listings by place: two of step 6's format,
or one that the lister before step 6 wrote at its commit (format 1, of the
merged plans, their requests and results) with one of step 6's (format 2); a
listing of format 2 before one of format 1 is refused. Across the formats, what
only one of them writes is set aside: ngspice's names and its plots' names,
which format 2 doesn't keep, and what the lister of format 1 read of a
read-back's text, whose records the solve program writes in format 2.

```sh
# At each commit, in one output base, which nothing else builds in meanwhile:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  held --timeout=7000 --output=/tmp/held-before.binpb \
  -- --execution_log_json_file=/tmp/held-exec.json

# Compare the two listings:
timeout -k 60 -s INT 3600 bazel run //ledare/spec/gate:pool_gate -- \
  compare-held /tmp/held-before.binpb /tmp/held-after.binpb

# Where the change renames sessions' members (step 6's PR 6.3), pair
# sessions by their simulations' places instead of their members' keys:
timeout -k 60 -s INT 3600 bazel run //ledare/spec/gate:pool_gate -- \
  compare-held --pair-sessions-by-place /tmp/held-before.binpb /tmp/held-after.binpb
```

`held` queries the pools as `list` does, takes its target patterns and its Bazel
flags after `--`, and builds them with a `--remote_download_regex` that
downloads every session's result too, under the solver target's `<set>_results`
(about 9 GB of all pools). It finds each pool's plans, indexes and requests by
its `stage_<n>_plan.binpb` and its compile actions' outputs, and its sessions'
results in its `default` output group, which holds every stage's. The listing is
a binary `ledare.spec.gate.HeldListing`
([held.proto](../../ledare/spec/gate/held.proto)), written a pool at a time,
which holds of each pool:

- **Simulations by their places**: of each stage, each simulation by its
  invocation and its position among the invocation's simulations of the stage,
  with its set (`ordinary` or `mismatch`), its member's key (today the request's
  digest), its seed, its estimates and added cells, where its member's session
  is (its stage, its position there and the member's rank), what its netlist
  holds of the stress, each file that it reads, by its place: an analysis's plot
  or noise totals, the capture, its listing and its read-backs, of its member's
  own or of the lines that the session's members share, its seed and its
  analysis; and of step 6's format the SHA-256 of its bindings.
- **Members and sessions**: each session that a stage simulated, of each set in
  turn and in the order of its first member's key, as the merge orders them: its
  members' keys in order, each member's seeds, its deck's and `.spiceinit`'s
  SHA-256 (its `.spiceinit`'s lines each after a NUL byte, as the merge's key
  reads them) and its outputs' names. No session is named by its request's
  digest, so that words that name a session hold its members' keys.
- **Every file of every session**, every seed's among them: of a plot, its role
  and its table, the identity, kind, unit and part of each column, and its name
  and kind as the file writes them, each distinct table once of the pool, and
  the SHA-256 of each column's values; of a listing, each device's card, piece,
  class and words, once of the pool, and the SHA-256 of its values; of a
  read-back, its instances, those of BSIM4 and the fingers that the stress
  applies to, and the SHA-256 of its instances, or the words of the runner's
  `shown` where its text doesn't read.
- **Records of the read-backs**: of each session that reads back, its whole
  netlist's record, what concerns the netlist apart from any seed (its several
  scales of the stress, which no read-back tells apart), and each seed's record,
  of both of its read-backs where it reads its circuit with every dealt value
  negated too, each of its member's own or shared: its counts, `fingers` and
  `instances`, its scales and its problems, as the runner's `check` holds the
  read-backs to the netlist at its one scale by the PDK's stress coefficients,
  or `shown`'s words where a read-back doesn't read. A seed's record holds
  nothing where the whole netlist's record holds a problem, as `check` visits no
  seed then. The gate computes them itself, so that step 6's comparison holds a
  solve program's records, and the compile program's coefficients that they rest
  on, to them.

A listed device's class is its card's, by the card's element letter: `mosfet`,
`resistor`, `capacitor` and `diode` of `M`, `R`, `C` and `D`, `source` of `V`
and `I`, and `other` of any other letter, `E`, `G`, `B` and `L` among them. Of
an instance of a PDK's cell, every piece takes the class that the cell's
descriptor gives the cell (`other` where it gives none).

What step 6's format holds is read thus: a stage's simulations are its plan's
invocations' history, each by its position in the stage's file of simulations;
the stage's index places each in its member and each member in its session, of
its set, and gives each file that it reads, by the index's names
(`Located.outputs`); a plot's columns are named by Ledare's labels, whose
identities and kinds the request's table gives; a listing's devices and a
read-back's records are the session's result's (`SessionResult.devices` and
`records`), as the solve program wrote them. The lister takes what the index
points at, not what it would find of its own: each simulation's member's session
where the member's `stage` and `session` say; each file that it reads where its
`Located.outputs` say, each listed as the read of the place that the simulation
reads it as (its analysis's plot or noise totals, its capture or its listing, of
its seed and its member's rank), which a plot of its analysis's role and a
listing must be, and which `compare-held` refuses where the file's own place in
its session, of its name, differs; and its bindings where its `Located.bindings`
says, each probe's, net's and part's path held to a node or a card of the
session's deck as the gate's resolver reads it, and each kept vector to the
request's tables. So a pointer at another file, at bindings that aren't its own,
or at another stage or session fails the gate (held_tests.rs,
`a_reference_that_an_index_points_wrong_fails_the_gate`).

The lister also holds what each binding means, as it lists the pool, so that no
comparison sees a binding to another node or card of the deck than its name's:
the cross-format comparison sets the bindings' digests aside, as the format
before had none (`held::meant_bindings`). Each binding's path is the identity
that the resolver gives, of the session's deck, the vector that the runner
before step 6 read by that name: of the testbench's net `N`, `v(N)`; of its
voltage source `S`, `i(vS)`; of a probe, its node by the fixture's walk
(`sim_names::probed`, as the runner walked it), `v(x<instance>.….<node>)`; of a
net inside instances, `v(x<instance>.….<net>)`. A part's path is the card of its
names, or one of its fingers' cards where a gradient splits a MOSFET, or after
layout an extracted block's card whose place, or else unit, names its schematic
device; a kept device's vectors are its card's, or its card's pieces', of its
quantity, each named by the table of every analysis's plot that the simulation
reads, not only by some table of its request's. And a simulation that reads back
reads the records that its own member's index entry names, of whatever stage,
each one of the producing session's records, of the whole netlist's place and of
its seed's (`held::read_records`), as the runner follows its member's entry; so
a member that a later stage reuses, whose entry names a record that the
session's result hasn't, or another seed's, fails the gate (held_tests.rs,
`a_binding_that_its_name_doesnt_mean_fails_the_gate`,
`a_reused_members_record_that_isnt_its_sessions_fails_the_gate`). What the
format before held was read thus, by the lister of that commit:

- **The merged plans.** A stage's merged plan holds its planner's plan whole,
  its invocations sorted by their ids, so the lister reads it and not
  `stage_<n>_plan.binpb`. An invocation planned a stage where its `stages` is
  the stage's number and one. A stage's sessions are those of the requests that
  it saw first, each set's apart, several sharing one where `combined` says so.
  Each stage's merged plan is held to its embedded calibration batches as `list`
  holds it, before anything else of it is read, and its batches counted.
- **Places of files.** A session's member's own outputs carry `m<rank>_`, and
  those that its members share are `combined`'s `shared_outputs`. An output's
  name gives its place: `<seed>_<k>.raw`, `<seed>_<k>_noise.raw`,
  `<seed>_op.raw`, `<seed>_devices.show`, `stress_<seed>.show` and
  `stress_<seed>n.show`. A simulation reads its member's files of its seed, held
  to its plan's analyses, noise analyses and read-back.
- **Identities.** The gate's own resolver
  ([resolve.rs](../../ledare/spec/gate/resolve.rs)) gives each of ngspice's
  names its identity from the session's deck, the plot's role and the PDKs'
  cells alone. It is a crate of the standard library alone,
  `//ledare/spec/gate:resolve`, so that Bazel holds that it shares no code with
  the deck compiler, the probe walk or Ledare's names crate, which the compile
  program's tables come of. It folds names in ASCII, as ngspice does. A plot's
  role is its name's, the capture's and a noise analysis's totals' by their
  outputs. A node's path is found by the deck's instances from its top level, a
  node of a scope whole, as an extracted block's `XX1.mid` is one component; a
  subcircuit's ports and ground are no nodes of its own, as ngspice names a
  port's node as the subcircuit's parent does. A card is named by the card rule
  with its neighbours' letters. `v(onoise_total)` is the total output noise in a
  noise analysis's totals and a net's voltage elsewhere. A device's flat name
  gives its card, and the PDK's cell's device, its piece, where the cell builds
  several, as the cell devices spell it. The currents that `savecurrents_bsim4`
  saves, `i(@<device>[<word>])`, are a MOSFET's channel current of `id`, of a
  device whose own letter is `m`, and `saved_<word>` of any other, a rule of
  their form that the resolver's tests hold to every vector that the pinned
  ngspice saves of a synthetic deck. A name that it can't give an identity, two
  names of one identity in a plot, or a device that the deck doesn't hold fails
  the listing.
- **Records.** A member's netlist's stress is its plan's: its read-back source,
  MOSFETs and fingers of its `PreparedSession`, and the scales of its
  invocation's `stressed` entries, as `check_read_back` gathers them, each
  distinct one once, as `check` reads them (an invocation keeps an entry of each
  of its simulations); members that state their netlists apart, or a read-back
  of a seed that lacks its other, fail the listing. The coefficients are the
  PDK's stress estimate's, as `estimates::stress_cells` reads them of its
  descriptor.

`compare-held` reads one pool of each listing at a time and validates it whole
before it compares anything of it, refusing a listing that is malformed or
ambiguous rather than comparing it: its format first and once, each pool no
longer than what is left of the file, labelled, in their labels' order, and
without an unknown field in any message, each varint within 64 bits; a pool's
kind resolves and its stages are numbered from 0, each once, in order; every
simulation, session, file, record and read is unique by its key and has a place
of a known kind, of a member's rank or shared by a session of several; every
member has a key, which one session of the pool alone simulates of its set,
once; a session's files are its outputs, in their order; every table, device and
session that an entry names is there; a plot's values are its table's columns,
of its role, as a listing's values are its devices; and a simulation's session
is of its set, holds its key at its rank, and holds each file that it reads at
the read's place. A comparison counts each file and record once, of its session.

It pairs pools by label, stages by number, simulations by place and sessions by
their sets and their members' keys. Of each pair of simulations it compares the
fields above, its key and rank among them, and the contents of each file that
they read and each record that they rest on, by its place, a member's own by its
rank or shared, and by the file's name; of each pair of sessions their decks,
`.spiceinit`, outputs, members' seeds and every file and record, by its place,
its table's columns resolved of each listing's pool. It reports each difference,
the first 200 in words with the count of the rest, and exits 0 only where there
is none.

With `--pair-sessions-by-place`, which step 6's PR 6.3 takes as it renames
post-layout testbenches, and so their members' keys, it pairs a session instead
with the other side's whose ranks name the same simulations' places, maps each
rank by them, and compares every file and record of it, those of seeds that no
simulation reads among them, by its mapped place. A simulation's key and rank, a
session's deck, outputs' names and members' keys, and files' names may differ;
every other field is held as above, and each member whose key the pairing finds
changed is reported apart, as no difference. It is never the default, so that
step 6's switch holds keys and ranks strictly.

### Checking the cache of a block's estimates

What a block takes of the PDK package's estimates reaches its simulations
through its exceptions' extraction's files, one of each kind per process, which
hold the names and figures alone
([symbolic_block_macros.md, Acceptance](../proposals/done/symbolic_block_macros.md#acceptance)).
The manual tool `//tools/estimates_cache:estimates_cache_check` repeats the
check that the change recorded: it builds a block's own pools, readings,
reports, blocks under test and compiled answers, edits its exceptions file and
the line of its call in the BUILD file that names it a step at a time, and fails
where a rebuild reran an action that no value that it reads changed, or reran
none after a value that it reads did. An action reruns where its action cache
entry no longer holds, whether it runs or takes its outputs from the disk cache,
which an edit that a former run made again finds. It restores both files at the
end. Each kind's steps run where its flag names an estimate, so that a block on
a process without a mismatch's or a stress's estimate, as `estimates_test`'s
`transistor` on sky130A, takes `--planned` and `--unread` alone. On
`rc_lowpass`, which has both PDKs, a layout and a spec:

```sh
timeout -k 60 -s INT 7200 bazel run //tools/estimates_cache:estimates_cache_check -- \
  --package=blocks/rc_lowpass --block=rc_lowpass \
  --mismatch='gf180mcuD|estimated_resistor_mismatch' \
  --stress='gf180mcuD|estimated_diffusion_stress' \
  --planned='sky130A|estimated_electromigration_at_125c' \
  --unread='sky130A|estimated_well_bias' \
  --bazel-flag=--local_resources=cpu=12
```

The first build reruns what changed since the output base last built the block;
the edits' builds then run the extraction alone, or the value's process's
actions of its kind. Run nothing else in the output base meanwhile, as the
tool's builds read the files that it edits.

## Standalone execution internals

A test or script in this repository that measures a block's bench beyond its
spec, at a finer step or with its edges skewed, runs the bench's instances one
call at a time, as the spec's tests call them, under its explicit worker budget
and through the same protocol as a check, with no testbench of its own.
`//ledare/spec:data_run`, which other repositories can't depend on, makes and
answers the calls:

- `data_run.calls(found, block, ["test_<name>"])` gives each type's
  `PlannedCalls(requests, compile_inputs)` of the test: each instance at each of
  its conditions, with the fixtures that place the block. The caller picks one
  by its condition and may change its parameters.
- `data_run.answered_alone(made, planned, pdk)` plans each call, compiles it
  through `compile_responses`, and simulates and extracts it alone through the
  type's class, a search's through its advances.
- `data_run.call` picks a test's one call at a condition, and
  `data_run.measured` gives its result.

The current DAC's bench tests and characterization
(blocks/current_dac/bench_calls.py) and the mirror bank's bench test
(blocks/mirror_bank/mirror_bank_bench_test.py) work so. The public guides send a
project of its own to a look instead
([measurement_types.md](../measurement_types.md#testing-a-type)). A sweep's
variants are checked by their own targets ([sweeps.md](../sweeps.md)).

A script gets a post-layout block from `verified.extract_verified`, which runs
LVS and extraction within the shared worker budget; `extracted.block` refuses a
netlist without a passing LVS report of the same GDS. A netlist that a script
changes is an unverified diagnostic copy, even when it starts from a verified
extraction. First bind the untouched baseline to its actual GDS and passing LVS
report. Give the copy a new module and subcircuit name, and remove all
`* ledare:` extraction provenance, including its GDS fingerprint and finger
positions, as those claims no longer describe the changed circuit. Record
exactly which elements changed, their count and original total, and check that
other elements stayed unchanged. The DAC's
[characterization tool](../../blocks/current_dac/characterize.py) and
[tests](../../blocks/current_dac/characterize_test.py) show this for six removed
control-to-bias capacitors and a reduced return resistance.

Each solver session run so has a finite 3600-second deadline by default (which
allows the existing slow extracted DC sweeps, overridden with `timeout=...`),
whereas the actions of Bazel's pools and spec checks' reports have none
([decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md),
"A simulation pool's actions and a spec check's report actions have no deadline
of their own"). A test that simulates a testbench of its own, as the PDKs'
conformance tests do, compiles it with the PDK's compile program at a condition
and simulates it with its solve program in process, each a process that the
driver of the two programs runs (`ledare/sim/driver.rs`, through
`ledare/sim/kernel.py`; `ledare/spec/measurements/framework/measured.py`:
`compiled`, `simulated` and `analysed`), each session alone, held to its
read-back of every seed that it simulated, as a script's call is
(`sessions.simulated`, beside it); where its Monte Carlo samples share sessions,
it shares their results (`ledare/sim/session_cache.py`), so that each session
simulates once. Each finds ngspice in its runfiles with `kernel.ngspice`.

## The sign-off checks' fixtures' pools

A sign-off check's test fixture is a circuit that a test's Python builds, not a
block. Its pools are the pool rules' targets all the same
(`ledare/signoff/fixture_pools.bzl`): a test-only generator, an action that runs
`ledare/signoff/pool_inputs.py` on a case of its package's module (`POOLS`),
writes the fixture's circuit, parameters and requirements, and of a symmetry
fixture its extracted netlist; the fixture spec's hooks target is its spec. The
electromigration, channel and symmetry rules of `ledare/spec/simulation.bzl`
take the fixture in a block's place (`fixture`), with the planners'
`--max-conditions` (`max_conditions`), so its stages are the actions that a
block's are, cached alike. Its readings, `<name>/<check>.binpb` of each check
that the BUILD file names, or `<name>.binpb` of a calibration, are what the
fixture's tests read (`ledare/signoff/fixture_pools.py`) and what a package's
recorder and recordings test read in place of simulating
(`signoff_fixture_recordings`):

```sh
# A fixture's pools and readings, and the tests that read them:
bazel build //ledare/toolbox/signoff/voltages:simulated_gf180mcuD_pool
bazel test //ledare/toolbox/signoff/voltages:voltages_recordings_test
# Its recordings written again from its pools' readings, on x86:
bazel run //ledare/toolbox/signoff/voltages:record_readings -- "$PWD"
```

## Measurement API boundary tests

Three tests in `ledare/spec/measurements/BUILD.bazel` hold the measurement API's
boundary at analysis time:

- `api_allowlist_test` (`allowed_dependencies_test` in
  `ledare/dependency_test.bzl`, with its `expected = True` self-test
  `api_allowlist_found_test` asserting exact `expected_disallowed` reporting)
  holds that every main-repository target in the transitive closure of
  `:measurements`, `:analysis` and `:harness_library` is a `proto_library` or
  `py_proto_library`, in the exact packages `ledare/spec/measurements` or
  `ledare/quantity` (never a subpackage), or one of the explicitly listed
  targets: build tooling (`//tools/buffa:codegen`, `//tools/proto:binary_proto`)
  and the crates that the plots' extension `_plots` links
  (`//ledare/sim/waveforms:reader`, `:writer`, `//ledare:literals_rust`).
- `programs_spec_test` holds that `:measurements` and Ledare's 16 library
  programs carry no files owned by `//ledare/spec`, `//ledare/spec:conditions`,
  `//ledare/pdk`, `//ledare/circuit`, `//ledare/schematic`,
  `//ledare/schematic:parts` or two named simulator targets
  (`//ledare/sim:kernel_lib`, `//ledare/sim:rawfile`), nor files under
  `ledare/schematic/` or `ledare/spec/measurements/framework/`.
- `programs_link_test` (`no_target_test`) holds that they and `:plots_extension`
  link, through any attribute, no target of
  `ledare/spec/measurements/framework`, `ledare/spec/runner` or
  `ledare/toolbox`, nor the decoder's crate (`//ledare/spec/runner:decode`),
  `//ledare/sim:raw_plot`, the deck compiler's crate
  (`//ledare/toolbox/ngspice/compile:compile`), `//ledare/sim:kernel_lib` or the
  solver's crate (`//ledare/toolbox/ngspice/solver:solver`): the plots' reader
  links `waveforms_read` and nothing of the kernel, the runner, the framework's
  decoder or the deck compiler. Its `expected = True` self-tests,
  `programs_link_found_decoder_test`, `_deck_compiler_test` and `_kernel_test`,
  each hold one fixture of the framework's to reach each of those labels, the
  first two through an extension that links the crate.
