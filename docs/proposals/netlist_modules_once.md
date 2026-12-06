<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: each netlist module stored once among a stage's solver inputs

Status: proposed and shelved on 2026-12-06, by the user's decision ("Let's
shelve it"). Nothing is built. It builds on step 6.6 of
[pdk_packages.md](pdk_packages.md#step-6-in-detail) (#241 to #245, not yet
merged), which no longer waits for it. The figures are of the shared Bazel disk
cache of the machine that wrote this, read by one-off probes on that day
([What was measured](#what-was-measured)).

**Why it is shelved.** Step 6.6 already writes each fixture once in a stage's
planning files, which removes most of the repetition that motivated this. What
is left is in the solver's requests, and they are small beside what the solver
stores: the cache held 1.1 GiB of solver requests of every format and generation
against 24.1 GiB of solver results (each session's Arrow plots and
`session.binpb`; a session's median 395 KiB, its largest 225 MiB). This would
save about 0.5 GiB of that cache of 250 GiB, against a concept that every
simulator's programs, the template, the in-process adapter, the gate and the
tests would carry for good, and a request that no longer reproduces its
simulation alone. Revisit it if a downstream project's post-layout pools turn
out to be dominated by their requests; the downstream ADC's results were not
measured, as none of its large pools had simulated.

**What a revival must address,** from a review of this text against step 6.6 at
`6cd54b3f0`:

- **Blocking: the compile program keeps its decks inline until it encodes each
  request.** It parses the inline subcircuits for each member's bindings and
  again for each session's tables of names and listed devices, so a deck with
  placeholders would lose them. Modules are to be recorded as spans when the
  deck is emitted and replaced only as the final request is encoded; each
  stage's markers follow from its fresh sessions alone.
- **Blocking: one solver template across sets.** The solver target makes one
  `map_directory` a set, so a stage-wide check that a marker names a session of
  some set would refuse another set's markers. It would take one template that
  sees every set's requests, which checks before it declares any spawn and gives
  each spawn only its own request, modules and set's models.
- **The splice, byte for byte,** with each malformed case refused by name: a
  module's span through the line end after `.ends`, a card-less module, CRLF, a
  missing final line end, an indented or embedded placeholder, one in the title
  or the control section, an empty or non-UTF-8 module, a duplicate `--shared`
  and a digest named twice. `SessionResult.request_digest` stays the hash of the
  request as written.
- **Three hashes kept apart:** `Member.key`, of the inline request's legacy
  encoding, computed after lowering; the merge's own grouping hash; and the
  session's name, of the final request with its tables and devices.
- **In-process callers:** the session cache (`session_cache.solve`) can return a
  cached result or a cached failure before the shared inputs are checked, so a
  missing or corrupt module could be masked or a failure kept; the facade must
  expand a request while its compile directory exists; and direct drivers and
  stand-ins, and an external PDK's compile program, adopt the new arguments.
- **The gate:** strict `compare-held`, not pairing by place; a lister that
  checks each request's references against its markers and each module's hash; a
  stand-in that captures the deck that ngspice is given; the shared inputs and
  markers in `gate_artifacts` and the download regex; and a remote cache with
  Build without the Bytes, hits and misses mixed.
- **Tables of names and listed devices,** about 55 MiB of the sample that would
  be about 1 MiB once, to be decided with the modules, measured as framed
  messages.

The review's sandbox probe found the selective inputs sound on Bazel 9.3.3: a
spawn given one child of a second linked tree saw no sibling, two configurations
whose unused modules differed shared one solve at one mapped path, and both were
disk cache hits in a fresh output base. Its own rewrite of the sample came to
160.25 MiB of requests and 14.91 MiB of modules, the 58% below.

A solver session's request holds its whole deck. A deck holds its circuit's
modules as SPICE text, one `.subckt` block each, and the extracted block under
test is most of it. Every session of a stage that simulates one circuit holds
its own copy of that text: a transient simulates alone, so a pool of 69
transients of one extracted circuit writes it 69 times. Step 6.6 already writes
each fixture once in a stage's planning files, where today's deck compiler
writes every deck again; what is left repeated is in the requests that the
solver reads.

This proposal writes each module's text once in a stage, as a file named by its
SHA-256, and has the request's deck name it there by a line of its own. The
ngspice solve program puts the text back in that line's place before it checks
the deck's commands and before ngspice runs, so ngspice reads the deck that it
reads at step 6.6, byte for byte. Each solver action is given its request and
the modules that its request names, so a session's cache key still covers what
it simulates and nothing else.

## Why

The disk cache's size is the cost that the user named, ahead of a spec
iteration's time, and its contents are a few netlists written many times. The
information is small: the requests of step 6.6's run hold 498 distinct
subcircuit blocks, 14.9 MiB, written 258 MiB over, of 418 MiB of requests
([What was measured](#what-was-measured)).

It grows with what downstream projects simulate. A downstream ADC's post-layout
SAR logic pool, at the Ledare commit that it pins, plans 69 transients of one
extracted netlist of 6.6 MB, 89.5% of it parasitic capacitors: 445 MiB of decks,
written at three paths today (the deck compiler's responses, the stage's
requests and the merged requests), of which the cache holds two, as a session of
one member is written at the stage's request's digest. Step 6.6 writes the
fixture once in the stage's simulations file and keeps the 445 MiB of requests;
this proposal takes them to one module of 6.6 MB beside 69 small requests. A
top-level ADC's post-layout pool, not planned there yet, would hold a larger
netlist in as many sessions as it simulates conversions.

The user chose this over compressing the files: "storing the netlist once for
both planning and the solver seems to be the right solution. I care more about
doing things the right way than a one-time resolve." Planning stores it once at
step 6.6; this is the solver's half.

## What was measured

Of `~/.cache/bazel-disk` on 2026-12-06, a cache of 250 GiB shared by every
worktree of the machine, by reading each action result's outputs and the blobs
that they name. A path's figures are of every generation of it that the cache
holds, which is what the cache stores. Step 6.6's are of its discovery run,
which had not simulated every pool; a request is taken as step 6.6's where it
has a table, a listed device or a read-back, fields that main's format lacks.
Nothing was built for it.

| What | Files | Bytes | Inside `.subckt` blocks | Distinct blocks |
| -- | -- | -- | -- | -- |
| Step 6.6's requests (`<set>_requests_<n>`) | 10,872 | 417.8 MiB | 258.3 MiB | 498, 14.9 MiB |
| Main's merged requests (`requests_<n>`, `mismatch_requests_<n>`) | 19,624 | 727 MiB | 549 MiB | 537, 15.4 MiB |

Of step 6.6's requests' fields, the deck is 351.7 MiB, the tables of names 40.0
MiB (117 distinct, 0.6 MiB), the listed devices 16.6 MiB (211 distinct, 0.4
MiB), the outputs 6.9 MiB, the read-back 1.2 MiB and the `.spiceinit` 0.2 MiB.
Of the deck's 93.3 MiB outside its blocks, `alterparam` lines, a Monte Carlo
seed's dealt values, are 26.4 MiB, whose runs of one seed are 5,186 distinct,
10.8 MiB; the rest is the testbench's cards and the control section's commands.
The deck's lines outside its blocks, `alterparam` among them, are 11.2 MiB
distinct. The pools whose requests are largest:

| Pool | Requests | Inside blocks | Distinct blocks |
| -- | -- | -- | -- |
| `current_dac_sky130A_postlayout` | 86.2 MiB | 78.7 MiB | 3.43 MiB |
| `buck_stage_sky130A_postlayout` | 27.0 MiB | 25.6 MiB | 0.73 MiB |
| `miller_ota_sky130A_postlayout` | 26.5 MiB | 22.9 MiB | 0.16 MiB |
| `resistor_preamp_sky130A_postlayout` | 25.5 MiB | 15.2 MiB | 0.64 MiB |
| `mirror_bank_sky130A_postlayout` | 20.6 MiB | 16.4 MiB | 1.20 MiB |

So with each module once, step 6.6's 417.8 MiB of requests would be about 174
MiB with 14.9 MiB of modules beside them, 58% less, the current DAC's pool's
86.2 MiB about 11 MiB.

Planning, for comparison: step 6.6's simulations files of 392 pools are 45.9
MiB, where main's deck compiler's responses of the same pools are 2,407 MiB; the
current DAC's largest pool's are 8.45 MiB against 1,266 MiB.

A request of main's holds at most three blocks: of the 19,624, 2,899 hold none,
16,041 one, 533 two and 151 three. A distinct block's median is 6,069 bytes, its
90th percentile 77,437 and its largest 766,254. Taking a request's blocks
together as one unit gives 523 distinct, 15.4 MiB, the same bytes as the blocks
one by one.

The downstream ADC's figures are of its round 0 of all 196 pools, planned at its
pinned commit `35571c24d` in a clone, with no simulation run.

## The design

### A module is the unit

**What is stored once is a module's SPICE text,** as the netlister writes it:
for each module of the circuit but the testbench, its `.subckt` line, its cards
and its `.ends`, the lines of `spice_writer::module_lines`
(`ledare/toolbox/ngspice/compile/netlister.rs`, `circuit`). A Monte Carlo
sample's per-instance copies of a module, which carry its dealt parameters, are
modules too, each its own text. The testbench's own lines, the analyses and the
control section stay in the deck.

A module is what the circuit is made of, and the extracted block under test is
one; a block whose fixtures differ around it, or two pools of one layout, share
its text. Measured, the module and a request's modules taken together come to
the same bytes, so the unit costs nothing against the coarser one, and a session
reads at most three files more than its request.

### The request

The ngspice simulator's request (`ledare/toolbox/ngspice/request.proto`) keeps
its fields. Its deck holds, in each module's place, one line,

```text
@LEDARE_SHARED@ <the SHA-256 of the module's text, in lower-case hex>
```

beside the deck's other placeholders, `@LEDARE_MODELS@` and `@LEDARE_OUTPUT@`
(`deck_words`). A module's text is the bytes that the line stands for, its lines
each ended by `\n`, so that the deck with every such line replaced by its text
is step 6.6's deck. The request names each module by its digest, so its bytes,
and so its session's name, its SHA-256, still pin everything that it simulates.

### The compile program

Its batch interface
([pdk_packages.md](pdk_packages.md#the-compile-programs-batch-interface)) gains
two directories, each a `File` output of `LedareCompile` and given though empty:

```text
    --shared=<pool>/shared_<n>    each shared input of the stage's sessions, once
    --uses=<pool>/uses_<n>        an empty marker of each that each session reads
```

- **`shared_<n>/<sha256>`:** each module's text that a session of the stage
  reads, once, named by its SHA-256 in lower-case hex, whatever set or session
  reads it.
- **`uses_<n>/<session>/<sha256>`:** an empty marker of each shared input that
  the session reads, as `plots_<n>/<session>/<file>.arrow` marks its plots.

A stage writes every module that its own new sessions read, among them one that
an earlier stage wrote too; a module of an earlier stage's session that the
stage locates and doesn't simulate again isn't the stage's. Content addressing
makes the two stages' files one blob in the cache.

What it decides stays as step 6.6 has it: members, sessions, their order, sets
and the reuse of an earlier stage's member. Each is decided on the deck with its
placeholders, which marks the same regions as the deck with its modules inline,
as a placeholder stands where its module's lines stood: the regions' lengths
(`shared` and `seams`) are counted on the deck as written.

- **A member's key stays step 6.6's:** the SHA-256 of the member's request with
  every module inline, the request as the deck compiler wrote one before step 6.
  The index's members, the state's located members across stages and the gate's
  old digest against `Member.key` keep it; agreed with the PDK packages thread.
- **A session's name is the SHA-256 of its request as written,** with its
  placeholders, as it names the file that the solver reads. Every session's name
  changes once.
- **It refuses** a module whose text holds a line that begins with
  `@LEDARE_SHARED@`, so that no deck is spliced twice (exit 1, the data's).

### The solver's contract

The contract ([pdk_packages.md](pdk_packages.md#the-solvers-contract)) gains
shared inputs, of any PDK's simulator, which one that has none leaves empty:

- **One artifact of each.** The solver target links the round's `shared_<n>` and
  `uses_<n>` under its own path, `solve/shared` and `solve/uses`, as it links
  each set's requests, so that a shared input's path names no pool and no stage,
  and path mapping keeps one key a request across pools and stages.
- **A spawn's inputs** are its request, the shared inputs that its session's
  markers name, and its set's models: no other shared input and no marker, so
  that a module that changes reruns the sessions that read it alone.
- **The template checks the markers** before it runs anything or makes a path of
  a name, as it checks the requests and the plots' markers, and fails its
  expansion naming the round and the entry: where a marker isn't
  `<session>/<64 lower-case hexadecimal digits>`; where its session has no
  request in any set; where its name has no file in `shared`; or where a file of
  `shared` isn't so named or no marker names it.
- **The solve program is given each with `--shared=<path>`,** each `File`
  mapped, in the markers' names' order.

### The solve program

The ngspice solve program (`ledare/toolbox/ngspice/solver`) reads each
`--shared` file, and refuses the session before ngspice runs, in words that name
the digest, as a request that it refuses today, where:

- a file's SHA-256 isn't its name;
- a placeholder line names a digest that no `--shared` file has, or a `--shared`
  file is named by no placeholder line;
- a module's text holds a placeholder line.

It then replaces each placeholder line with its text, and from there on does
what it does at step 6.6, on the deck that it built: the check of its commands
(`commands::refused`) reads the spliced deck, so a module can't carry a command
that the check refuses, and ngspice reads the same bytes as at step 6.6. A
request whose deck has no placeholder line is spliced to itself, so a test that
edits a deck and solves it inline keeps working.

The splicing is the solve program's, in its closure, in a crate of its own that
the toolbox's tests and the testing facade's binding (below) link too. Neither
the in-process adapter nor any other Python splices.

### In-process callers

`kernel.py`'s adapter passes the two directories to the compile program, and
each session's shared inputs to the solve program by its markers, and nothing
else; the change stays in the adapter, so that the Rust driver of the two
programs that is to replace it after step 6.6
([pdk_packages.md](pdk_packages.md#left-for-later)) takes it over as it is.

Tests that read a compiled simulation's deck, about 40 places through
`measured.alone(...).request.deck` and the like, read the deck as ngspice reads
it from the facade, spliced by a testonly binding of the solve program's
splicing crate. The facade's shape follows step 6.6's final head, where
`measured.alone` may move onto the adapter.

## What reruns, and what is held equal

**Reruns:** every compile action, every solver action, as every request's bytes
and the solve program change, and every reader of a stage, as each index names
its sessions anew. With step 6.6 on one train, that is step 6.6's rerun and no
second one. Planning keeps its outputs where its inputs keep theirs.

**Held equal**, between step 6.6's final head and this layer, and between main
and this layer through step 6.6's gate:

- **Each session's deck as ngspice reads it,** byte for byte: step 6.6's deck
  firewall, of the spliced deck, against main's requests.
- **Each stage's members and sessions,** by their keys, which this keeps; which
  members share each session and in what order; and each member's location.
- **Every decoded value, listing and record** of every session, bit for bit, and
  every report, reading and table, once each session's name is replaced by its
  members' keys, as step 6.6's gate replaces it.

**Not held:** the requests' bytes and the sessions' names, which change; and the
readings' `Stored` entries, which name sessions.

## The gate

On step 6.6's gate (`//ledare/spec/gate:pool_gate`), as its fix round leaves it:

- **The lister splices independently.** Step 6.6's new-side lister hashes each
  session's deck; this layer's hashes the spliced deck, by a splicer of the
  gate's own, standard library only, which shares no code with the solve
  program's, as the gate's resolver shares none with the compile program's
  tables. Its tests hold it to a deck of several modules and to one of none.
- **The full `held` and `compare` across both layers:** main against this layer,
  and step 6.6's final head against this layer, each with decoded values bit for
  bit.
- **The bytes of its own outputs:** two builds, each in a fresh output base with
  `LedareCompile` uncached, write every request, shared input and marker byte
  for byte.
- **Sharing (`sharing_test`):** two pools' sessions of one request at two stages
  have one key with their shared inputs where the build maps paths; a module
  that differs by a byte gives its sessions other requests and keys, and leaves
  the others' alone; a session that names a module that its spawn lacks fails in
  the sandbox.
- **The contract's refusals:** the template's, of each malformed marker and
  file; and the solve program's, of each case above, in its conformance
  ([pdk_packages.md](pdk_packages.md#conformance)) and its own tests.
- **What it saves:** each pool's requests, shared inputs and markers, at step
  6.6's final head and at this layer, from the two builds' output trees.
- **The tests:** `bazel test //...`, `bazel test //framework_tests/...`,
  `kernel_closure_test` and gate M's downstream run.

## Steps

1. **This proposal,** reviewed, and its [open questions](#open-questions)
   decided.
2. **Layer (f),** one PR stacked on step 6.6's final head (#245), which the PDK
   packages thread passes on once its fix round, rebase, gate and re-checks are
   done: the compile program, the request's placeholders, the solver's contract,
   the solve program, the adapter, the facade's spliced deck, the gate's lister,
   the tests, and the decisions and docs. Implemented once that head is final,
   so that it moves with nothing of step 6.6's.
3. **The gate,** run at the stack's final head and at layer (f).
4. **One train** of step 6.6 and layer (f), handed in together, run when the
   user says so.

## What it changes of the decisions

Edited in place, not added beside:

- **"A solver session is keyed by its request ..."**
  ([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md)):
  by its request and the shared inputs that its request names, each linked under
  the solver target's path.
- **Step 6.6's entries of the batch interface and the solver's contract,** in
  `ledare/toolbox/ngspice/docs/decisions.md` and `netlists_and_simulation.md`:
  the two directories, the markers and the template's checks.
- **The ngspice simulator's request:** its deck names its modules by their
  digests, and its solve program splices them before it checks the deck.

## Not chosen

- **Compressing the requests.** A request compresses about 4x alone (zstd), as
  its repetition is across files; storing the module once removes it. A
  compressor's output would be a solver input's bytes, so a compressor that
  changes its output reruns every simulation.
- **ngspice's `.include` of the module's file,** in place of splicing. ngspice
  would read a file that the solve program's command check doesn't see unless it
  reads it too, would read a deck other than step 6.6's, and lower-cases paths
  that a command sends output to, which shows that its handling of paths is its
  own. Splicing keeps the deck byte for byte.
- **A request's modules together as one unit.** The same bytes, measured, and
  one file a session; a module is what the netlister writes and what fixtures
  share.
- **A session's own copy of each module,** in a directory of its own, which the
  cache would store once by content. The output tree on disk would hold every
  copy.
- **The key as the SHA-256 of the request as written.** It would change every
  member's key and the index's members, and the gate could no longer hold them
  equal across the layer.
- **Separate from step 6.6, on a train of its own.** A second full rerun, for no
  gain: the two change the same requests.

## Risks

- **A module missing from a spawn's inputs,** from a marker that the compile
  program doesn't write, fails its session in the sandbox, as the file isn't
  there; the solve program refuses a placeholder without its file before ngspice
  runs.
- **A placeholder that ngspice reads** would be a deck that the solve program
  didn't splice; it refuses one that is left.
- **The gate's splicer and the solve program's could agree on a wrong rule.**
  Each is tested on its own, and the gate's deck firewall compares the spliced
  deck with main's, which neither wrote.
- **More inputs a solver action,** at most three today, and more files a stage:
  `shared_<n>` holds each module once and `uses_<n>` an empty marker a module a
  session.

## Open questions

1. **A Monte Carlo seed's dealt values as shared inputs too.** Its `alterparam`
   lines are 26.4 MiB of step 6.6's requests, 10.8 MiB distinct, written again
   at each condition that deals the same seed. The splicing is the same, but a
   session of a chunk of seeds would read one input a seed, a median of 16 and
   up to 64, and its stage write as many markers, for 16 MiB here.
   *Recommended:* not now; the mechanism takes them later, at a rerun of their
   own.
2. **The tables of names and the listed devices,** 40.0 and 16.6 MiB, 0.6 and
   0.4 MiB distinct: a third of what is left. They are fields of the request,
   not deck lines, so sharing them needs a reference of another kind, the
   request naming an encoded message by its digest, which the solve program
   reads in place of the field. *Recommended:* not now, for the same reason; the
   user may weigh it otherwise, as it is the larger of the two.
3. **Names:** `shared_<n>`, `uses_<n>`, `--shared`, `--uses` and
   `@LEDARE_SHARED@`.
