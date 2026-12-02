<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: waveforms in Arrow files, from the solver to the checks

Status: proposed on 2026-12-02, from a downstream project's bug report: the
readings action of one bit slice of a SAR ADC's logic took 52 GB and ran a 48 GB
machine out of memory twice. Nothing is built and nothing was prototyped. The
code was read at main `2be2942d7`. What is marked *reported* is that project's
own run. What is marked *measured* was measured on that project's machine on
2026-12-02, at its pinned Ledare `80355afd2`, whose read path is the same as
main's. What is marked *documented* is from Bazel's and arrow-rs's
documentation, not tried. Every other figure is arithmetic from those.

A separate change, in review on 2026-12-03, makes the readings action write its
readings through spool files so that its memory no longer grows with the pool.
It keeps every file format. This proposal is about the formats, and about what a
pool plans. The lead decided its first six decisions on 2026-12-02 and
2026-12-03 ([Decisions for the lead](#decisions-for-the-lead)).

## What

Waveforms leave protobuf. A simulated plot and a check's readings of an
activity's period become
[Arrow IPC files](https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format):
one column for each vector, float64, uncompressed, written a range of points at
a time and read through a memory map. Protobuf keeps everything else, and names
the waveforms it goes with.

- **Pools.** A pool plans one entry for the conditions that its bench's deck
  can't tell apart, and the entry says which conditions it stands for. This
  needs no new format.
- **Readings.** A check's `*_readings.binpb` keeps what the spec declares, the
  use, the block under test, the DC states' values and the errors. An activity's
  reading names a range of rows: first in a waveform file that the pool's checks
  share, one for each kind (currents, voltages, channels), and, once results are
  Arrow files, in the result itself, so that the readings hold no waveform.
- **Results.** A solver action's result becomes a directory: a small protobuf
  with the request's digest and the text outputs, and one Arrow file for each
  plot. The kernel writes a plot a range of points at a time and never holds a
  whole one.

```text
bit_gf180mcuD_electromigration_simulations/results_0/<digest>/
    session.binpb        the digest, the text outputs
    7_0.arrow            the transient: time, v(...), i(...), a column each

bit_gf180mcuD_electromigration_readings.binpb     small: 15 entries, each a row range
bit_gf180mcuD_currents.arrow                      15 periods, one table; these three
bit_gf180mcuD_voltages.arrow                      go once a reading names the
bit_gf180mcuD_channels.arrow                      result's own rows
```

## Why

- **The readings hold the same waveform many times.** The slice's use has 75
  conditions: 5 corners, 5 passive corners, 3 supplies. A testbench without a
  PDK passive compiles to the same deck at every passive corner, so its pool has
  75 entries and 15 results (*measured*, for both of its pools). The readings
  action reads each result five times and writes each period five times. Each
  kind's readings then go to three checks' files. So one simulated period is on
  disk fifteen times.
- **The memory followed from that.** With the transient's greatest step at 5 ps,
  one result was 1.79 GB: 810 vectors at 276,600 times (*reported*). The
  readings action keeps every entry's encoded reading until it has read every
  pool, about 76 GB for this slice, and the process was killed at 52 GB
  (*reported*). On a smaller pool of the same shape, 75 entries over 15 results,
  the retained readings were predicted at 37.4 MB and the files' distinct
  sequences are 37.6 MB (*measured*). The readings on disk would have been about
  188 GB, from 27 GB of results.
- **Every reader of a result decodes all of it.** A result is a protobuf whose
  fields are ngspice's raw plots. A reader reads the file, decodes it, which
  copies each plot, and parses the plot, which copies it again. The same kill
  report had a measurement runner at 4.8 GB and each of two ngspice processes at
  10.5 GB (*reported*). ngspice's plot holds every vector's value at one time
  together, so reading one vector touches the whole plot.
- **The kernel holds each plot twice.** It reads ngspice's file whole, copies it
  without two header lines (`normalize_raw`), and encodes the result into one
  buffer before it writes it (`ledare/sim/solver`).
- **The parent block can't be checked.** Twelve slices and the control logic
  would have needed several hundred gigabytes at the same rate (*reported*).

## Scope

In: which conditions a sign-off pool plans an entry for; the solver kernel's
output, its readers (the runner's decoder, the spec views, sign-off's planners
and readings, the operating point reader), the readings of the checks that read
the electromigration check's pool, and the check reports that read them.

Out: what ngspice itself holds while it simulates; the memory that Bazel is told
an action takes; which vectors a deck saves and over what span, which
[the measured period's decision](../internal/decisions/netlists_and_simulation.md)
already narrowed; the symmetry calibration's readings, which are reduced before
they are written; every other protobuf of Ledare.

## Where the code stands

### A result

`ledare/sim/session.proto`'s `SessionResult` is the request's digest and a list
of named byte strings: each plot as ngspice wrote it, with its date and command
removed, and each text output. A solver action writes one,
`results_<stage>/<digest>.binpb`, declared by `_solve` in
`ledare/spec/simulation.bzl` as one file for each request of a `map_directory`
template.

The kernel's closure is in every solver action's key
(`//ledare/sim:kernel_closure_test`): it links prost, sha2 and the code
generated from session.proto. A change to any of it reruns every simulation of
every block.

A session that the merge tool made of several requests names each member's
outputs `m<position>_<name>`, and `member_result` in
`ledare/spec/runner/results.rs` copies a member's plots out of it.

### Its readers

| Reader | Where | What it does with a plot |
| -- | -- | -- |
| The runner's decoder | `ledare/spec/runner/results.rs`, `spec_decode` | decodes each analysis's plot for advances, extractions and `Show` |
| The spec views | `ledare/view/spec/curves.rs`, `figure_requests.rs` | reads the curves that a view shows |
| Sign-off's planners and readings | `ledare/signoff/measure/extract.rs`, `prepared.rs` | reads a session's analyses, held to its read-back first |
| The operating point reader | `ledare/sim/op_point.rs` | reads an operating point's values |
| In-process callers | `ledare/sim/kernel.py`, `session_cache.py`, `ledare/spec/stages.py`, `measurements/framework/sessions.py`, `decode.py` | pass a result's bytes between the kernel's binary and the Rust decoder |

All of them read plots with the crate `raw_plot`, which
[a decision](../internal/decisions/netlists_and_simulation.md) keeps out of the
kernel's package so that an edit of the reader reruns no simulation.

The in-process callers are Python that [the sweeps proposal](bazel_sweeps.md) is
removing: its steps 3 and 4 delete the in-process sweep, `stages.py` and
`local_pool.py`.

### The readings

`ledare/signoff/readings.proto`'s `PoolReadings` holds, for each entry of the
pool, a `Reading`: a DC state's values (`Held`), or an activity's period
(`Cycled`: the times, and each terminal's value at each time, as packed
doubles). `ledare/signoff/measure/pool_readings.rs` writes nine files, one for
each check of `READERS`. Three hold the activities' currents, three their
voltages, and the hot carrier check's holds its channels.

Bazel keys each check's report on its readings' bytes, so that an edit that
leaves a check's readings the same reruns nothing of that check
([the sign-off decisions](../internal/decisions/signoff.md)). The reports are
Rust programs that decode the whole file (`ledare/signoff/readings.rs`).

### What the pool's entries are

`catalog` in `ledare/signoff/measure/em_plan.rs` makes one entry for each
activity at each condition. The merge tool keeps one request for each distinct
digest, and each entry's plan names its session by its digest. Nothing in the
plan or the readings says that two entries read the same result.

The deck compiler is why the slice's five passive corners give one deck: for a
testbench that places no PDK passive (`pdk_passives`),
`ledare/sim/compile/deck.rs` takes the typical passive corner's sections of the
models, whatever the condition's passive corner.

Sign-off reads a reading's condition in about ten files, a few lines in each: as
the key by which a report finds a condition's supply or its limits, and as the
words of a finding, "`<state>` at `<condition>`". That is a count from a search,
not a reading of each.

## The design

### A pool's entries

A pool makes one entry for the conditions that its bench's deck can't tell
apart. The deck compiler gains a function that says, of a bench, which parts of
a condition its deck reads, by the rule that it compiles with today. The
catalogs (`catalog` in `em_plan.rs` and in `channels_plan.rs`) keep, of the
conditions that differ only in what the deck doesn't read, the first in the
use's order, and give its entry the others as the conditions that it stands for.

- **`Reading` gains `stands_for`,** the descriptions of the other conditions. A
  check's readings still hold every condition of the use (`Use.conditions`).
- **A report computes an entry once and reports it at each condition that it
  stands for,** in the use's order, so that its words and its tables are the
  same bytes as before.
- **The check that nothing is at one condition twice** counts the conditions
  that an entry stands for.
- **Every pool is planned again,** as the pools' identities change. The requests
  of the entries that stay are the same bytes, so no simulation reruns.
- **The conditions are grouped by the compiler's rule, not by comparing compiled
  decks' digests.** A DC state has two stages, and two entries whose first decks
  agree aren't shown by that to agree in their second.

For the slice: 15 entries in each pool, not 75. In today's formats that alone
makes its readings a fifth, about 38 GB where they would have been about 188 GB,
and the readings action reads each result once.

### The file

An Arrow IPC file, as arrow-rs's `arrow-ipc` writes it, with these limits, so
that the part of Arrow that Ledare depends on is small:

- Every column is float64 and holds no nulls.
- No compression and no dictionaries.
- Buffers are aligned to 64 bytes, stated in the writer's options and not left
  to the library's default.
- A column's name is the vector's, in lower case as ngspice writes it, and its
  field's metadata holds its kind (`voltage`, `current`, `time`). The schema's
  metadata holds the plot's name and the format's version.
- A complex plot (an AC analysis) has two columns for each vector, its real and
  its imaginary parts. [Decision 3](#decisions-for-the-lead).
- A record batch is a range of consecutive points. Every batch but the last has
  the same number of rows, chosen so that a batch is a fixed number of bytes
  whatever the number of columns. Step 0 measures what that number should be.

One crate, `waveforms` in `ledare/sim`, holds the writer and the reader, and no
other code names an Arrow type. The writer takes rows and writes batches. The
reader maps the file and gives a column as its batches' slices, or copied into
one vector where a caller wants that. A single vector copied is small; the cost
today is every vector at once.

arrow-rs reads a mapped file without copying through its `FileDecoder`, with
`memmap2` and `bytes` (*documented*: the crate's `zero_copy_ipc` example, at
arrow-ipc 60.2.0). `arrow-ipc` depends on `arrow-array`, `arrow-buffer`,
`arrow-data`, `arrow-schema`, `arrow-select` and `flatbuffers`, and has no
default features (*documented*).

### Readings

A check's readings file stays a `PoolReadings`. `Reading.measured` gains a third
case beside `Held` and `Cycled`:

```proto
// An activity's period, in the pool's waveform file of the field's kind:
// `rows` rows from `first_row`, the column `time` and a column for each
// terminal of each device.
message Stored {
  uint64 first_row = 1;
  uint64 rows = 2;
}
```

The pool's readings action writes three more files, `<prefix>_currents.arrow`,
`<prefix>_voltages.arrow` and `<prefix>_channels.arrow`. Each is one table: the
periods one after another, a column `time` and a column for each terminal of
each device, whose field's metadata names the device and the terminal. All
periods of a pool have the same columns, as they are of the same block.

- **A period is written once,** as a pool has one entry for each simulation
  ([A pool's entries](#a-pools-entries)).
- **A report takes the files that it reads.** `_POOL_CHECKS` says which: the
  electromigration and the resistor checks the currents, the voltage, diode bias
  and high-voltage well checks the voltages, the hot carrier check the channels,
  the poly checks none. A check's key then holds its small file and the one
  waveform file of its kind.
- **The readings copy the period out of the result, until results are Arrow
  files.** Step 3 then needs nothing of the results' format, so it reruns no
  simulation.
  [Readings that name a result's rows](#readings-that-name-a-results-rows) is
  what follows.
- **Where a sequence fails, its file is written empty,** and the readings record
  the error as today.

For the slice at 5 ps, by the arithmetic of [Why](#why): the three waveform
files are about 15 GB together, where the nine readings files would have been
about 188 GB, and about 38 GB with the pool's entries alone. The readings action
holds one period at a time.

### Results

A solver action's output is a directory, `results_<stage>/<digest>/`, declared
by `template_ctx.declare_subdirectory` (*documented* at Bazel 9; not tried):

- `session.binpb`: the request's digest and the text outputs, as `SessionResult`
  holds them today, without the plots.
- `<name>.arrow` for each plot, named as the request's output without `.raw`.

The kernel reads ngspice's plot as it does now, checks its header as
`normalize_raw` does, and then reads its points a batch at a time, turns each
batch from points to columns, and writes it. It holds two batches, not two
plots. The file has neither ngspice's date nor its command, so nothing is left
to normalize.

- **A member of a merged session is a set of files,** those named
  `m<position>_...`, and the session's shared outputs. `member_result` names
  them and copies nothing.
- **`Results` gives a reader a session's directory,** and a reader opens the
  plot that it reads. Its cache of decoded results goes: a mapped file read
  twice is read from the page cache.
- **The kernel gains a writer and no reader.** The decision that keeps plot
  reading out of the kernel's package holds: `waveforms`' reader is a crate
  apart from its writer, so that an edit of the reader reruns no simulation. The
  kernel's closure gains the Arrow crates above.
- **`raw_plot` stays for the tests.** `raw_testing.py` reads ngspice's own
  plots, and the tests hold the Arrow files to it value for value, bit for bit.

### Readings that name a result's rows

Once a result's plots are Arrow files, a reading names the result's own rows,
and the pool's three waveform files go. `Stored` then holds, beside the rows:

- the session's digest and its plot's name;
- the column of each terminal of each device, as the bench's placement gives
  them, as a report holds no bench;
- the period's first point, each terminal's value interpolated at the period's
  start, which no row of the result holds.

A report takes the directories of the pool's results as inputs, the
electromigration check's pool's or the hot carrier check's, and maps the plots
that its readings name. The readings action still binds each entry and holds its
session to its read-back before it names its rows, so a report reads no result
that wasn't held to it; it copies no waveform.

- **The readings hold no waveform.** Once a transient stores only its period, a
  copied period is nearly as large as its result, so this is about half of the
  waveforms on disk.
- **A report's key holds every vector that the pool's decks saved.** That reruns
  a report where a deck changes and the terminals' values don't, as when a bench
  saves one more vector.

## Steps

Each step lands by itself and leaves every test passing.

0. **Prototype, in `scratch/`.** The Arrow crates in the crate universe. A
   writer and a mapped reader of a synthetic plot of 810 columns and 276,600
   rows. Measured: the writer's and the reader's peak memory and time; the
   file's size against the raw plot's; that two runs write the same bytes; that
   a column read touches only its own pages. A `map_directory` template that
   declares a subdirectory for each input and a consumer that reads it. The list
   of what the kernel's closure would gain. This step decides whether arrow-rs
   serves, or which format of [Decision 1](#decisions-for-the-lead)'s order
   does, and the batch size.
1. **A pool's entries.** In today's formats, with nothing of Arrow, so it can
   land while step 0 runs. Plans every pool again and reruns every pool's
   readings and reports; reruns no simulation.
2. **The `waveforms` crate:** writer, reader, the limits above checked on
   reading, tests against `raw_testing.py`'s oracle, and a test that holds the
   bytes of a small file, so that an upgrade that moves them is seen. Nothing
   uses it yet.
3. **Readings.** `Stored`, the three waveform files, the reports reading through
   the map. A report reads a `Stored` and a `Cycled` alike. Reruns every pool's
   readings and the reports of the checks that read activities; reruns no
   simulation.
4. **Results.** The kernel writes the directory; every reader of
   [Its readers](#its-readers) reads it, in the same change. It reruns every
   simulation of every block, so it lands with a change that reruns them anyway
   ([Decision 6](#decisions-for-the-lead)).
5. **Readings name a result's rows.** `Stored` names the result; the reports
   take the results; the pool's three waveform files and their writer go. Reruns
   every pool's readings and the reports of the checks that read activities.
6. **Cleanup.** The spool files of the readings action go, as nothing writes
   them; `Results`' cache goes; the decisions are revised
   ([below](#what-it-changes-of-the-decisions)). `Cycled` stays where a
   fixture's recorded readings (`ledare/signoff/recordings.py`) hold a period in
   the recording itself, so that a fixture's inputs are the same bytes on every
   CPU.

Step 4 waits for the sweeps proposal's steps 3 and 4, so that the in-process
Python that carries a result's bytes isn't ported first and deleted after. Steps
1 and 3 wait for whatever of that Python builds or reads readings in process;
which files those are is for each step's own reading to establish.

## Acceptance

- **Step 1.** Every check's report and sign-off table is the same bytes as
  before, on every block of this repository, and no simulation reruns. A fixture
  pool of a bench without a PDK passive, at a use with several passive corners,
  has one entry for them, and a bench with one has an entry for each.
- **Step 3.** Every check's report and sign-off table is the same bytes as
  before. The readings action's peak memory is the same with one condition as
  with all of them, and a report's doesn't grow with the periods that it doesn't
  read, both measured and recorded beside the rules' declared memory.
- **Step 4.** Every measurement's value, every reading and every report is the
  same bytes as before. The Arrow files hold ngspice's values bit for bit, for
  Op, Dc, Ac, Tran and Noise, signed zeros, infinities and NaNs among them. The
  kernel's peak memory on a plot of the prototype's size is within a stated
  bound of its memory on a small one, measured and recorded.
- **Step 5.** Every check's report and sign-off table is the same bytes as
  before, and a pool's readings hold no waveform.
- **Steps 2 to 5.** `kernel_closure_test` lists what entered, and the
  pinned-bytes test of step 2 passes.

## What it changes of the decisions

- [Protobuf for Ledare's own data formats](../internal/decisions.md): a series
  of numbers that a program reads a part of is an Arrow file, named `.arrow`,
  which a protobuf names; why, and that nothing else is.
- [ngspice's raw plots are read by `raw_plot`, never by the kernel](../internal/decisions/netlists_and_simulation.md):
  the kernel writes plots as Arrow files; the reader stays out of its package;
  `raw_plot` reads ngspice's own files for the tests.
- [The readings decisions](../internal/decisions/signoff.md): a pool has one
  entry for the conditions that its bench's deck can't tell apart; a check's key
  is its readings file and the waveform file of its kind, and from step 5 its
  readings file and the pool's results.
- `session.proto`'s and `kernel_closure_test`'s accounts of what the kernel
  holds.

## Risks

- **An Arrow upgrade reruns every simulation,** as a prost upgrade does today,
  and can move the readings' bytes, which reruns every report once. The crates
  are pinned, so it happens when someone chooses to upgrade. The pinned-bytes
  test shows it before it merges.
- **arrow-rs's mapped reading is its lower-level interface.** If it copies, or
  validates by reading every value, the reader gains nothing. Step 0 measures
  it. The fallback is the next of [Decision 1](#decisions-for-the-lead)'s order.
- **`declare_subdirectory` is not tried.** If a template can't declare a
  directory for each request, or a consumer can't read one, a result is one file
  that holds its plots one after another with an index, which standard tools
  then can't open directly.
- **A reader of many columns reads many batches.** A column is as many slices as
  the plot has batches. Readers that want one slice copy the column. Step 0
  measures what the batch size costs each way.
- **A finding's words could name another condition.** Where several conditions
  give the same finding, a report names one. If the one that it names today
  isn't the first in the use's order, step 1 has to keep its choice to keep its
  words. Step 1 establishes which it is.
- **Step 5 replaces what step 3 writes.** The reports' reading through the map
  stays; the readings action's writer and the rule's three outputs are built and
  then removed. [Decision 7](#decisions-for-the-lead).
- **A mapped file that is cut short faults the process.** Bazel's outputs don't
  change once written; the reader checks the footer and the file's length before
  it reads a batch.

## Decisions for the lead

1. **Arrow, or a file of Ledare's own.** A file of Ledare's own (an index and
   raw little-endian float64 columns) is about a hundred lines, adds nothing to
   the kernel's closure, and its bytes can't move. Arrow adds a library to the
   closure and gives a format that pyarrow, polars and DuckDB open. *Decided on
   2026-12-02:* a format that other tools read, as an agent or a person may want
   to read these files one day. Arrow with arrow-rs, if step 0 shows that the
   mapped reader copies nothing and the closure is the six crates and what they
   need. If arrow-rs doesn't serve, another implementation of Arrow's file
   format, and then another standard format, as NumPy's `.npy` (a header and the
   raw values, one array to a file, which maps as well), before a file of
   Ledare's own.
2. **Readings before results, or results first.** Readings first reruns no
   simulation, removes the 188 GB that the bug report's block would still write
   after the spooling fix, and proves the crate before the change that reruns
   everything. Results first settles the format where it is hardest to change.
   *Decided on 2026-12-03:* readings first; step 0 covers the kernel's
   constraints.
3. **A complex value as two columns, or as one column of pairs.** Two columns
   keep every column float64. A column of pairs (a fixed-size list of two) keeps
   ngspice's layout and reads as a complex array. *Decided on 2026-12-03:* two
   columns, for the smaller subset of Arrow.
4. **Readings copy a period, or name the result's rows.** Naming them, a reading
   holds the result's digest, its plot, a range of rows, the column of each
   terminal, and the period's first point. The readings then hold no waveform,
   which is about half of the waveforms on disk once a transient stores only its
   period, and the readings action copies nothing. It costs three things. Every
   report takes the pool's results directories as inputs. A report's key holds
   every vector that the deck saved, which matters only where a deck changes and
   the terminals' values don't, as when a bench saves one more vector. And the
   readings' step would wait for the results' step and its rerun. *Decided on
   2026-12-03:* both, in turn. The readings copy at step 3, and name the
   result's rows at step 5, a step of this proposal. Half of the waveforms on
   disk is not a small thing: Bazel's caches for Ledare work already take
   several hundred gigabytes on each of the lead's two machines, which many
   users won't have to spare.
5. **Entries that share a simulation: in the readings, or in the pool's plan.**
   In the readings, the reader still binds each of the slice's 75 entries and
   holds each to its read-back, and writes 15 periods; planning still compiles
   75 decks to find 15; and a report still reads 75 entries, though it can
   compute once for each distinct `Stored`. In the plan, a pool has one entry
   for each distinct deck, with the conditions that it stands for. That saves
   the others' planning, binding, read-back and report work, and what a
   simulation raises is said once. It changes what an entry is: the pools'
   catalogs and identities, so that every pool is planned again, though no
   simulation reruns, as the decks are the same; `Reading.condition`; every
   report's reading of a condition; the check that no entry is at one condition
   twice; and the fixtures' recordings. *Decided on 2026-12-03:* in the plan, as
   step 1 ([A pool's entries](#a-pools-entries)). It needs no new format and no
   simulation, gives the fifth in today's formats, and leaves the readings
   nothing to find: with it, the readings action needs no key by which two
   entries share a period.
6. **Whether another change to the kernel should land with step 4,** so that one
   rerun of every simulation pays for both. *Decided on 2026-12-02:* a rerun of
   every simulation for this alone is to be avoided where it can be; a target,
   not a requirement. So step 4 lands with a change that reruns every simulation
   anyway, as an upgrade of rustc, prost or ngspice does
   (`kernel_closure_test`'s account), and until then the results stay as they
   are. Not proposed: an action after the kernel's that writes a result's Arrow
   files from its protobuf, which reruns no simulation and holds every result on
   disk twice.
7. **Whether step 3 is built, as step 5 replaces what it writes.** Without it,
   the order is the pool's entries, the results, and then readings that name the
   results' rows, and nothing is built to be removed. With it, the readings stop
   repeating a period in three checks' files, and a report stops decoding every
   period into memory, before the results' step, whose date is another change's.
   The slice's readings at 5 ps would be about 38 GB in the meantime without it
   and about 15 GB with it, and a report of it would decode about 5.6 GB.
   *Proposed:* build it; what step 5 removes of it is the smaller part.

## Not chosen

- **One table for every result, a row for each vector** (the vector's name, its
  plot, and a list of its values). Every result would have one schema and one
  file. A batch could then not be a range of points, so the kernel could not
  write a plot a part at a time with the library's writer, and a table of lists
  is less direct to plot.
- **Parquet.** Its pages are encoded and compressed, so a reader decodes them
  into memory; it is for storage smaller than the data, not for mapping.
- **Compression.** A compressed buffer is decoded into memory, and simulated
  waveforms of doubles compress little.
- **Keeping protobuf and mapping it.** A reader can map a `SessionResult` and
  find a plot's bytes without decoding the message, and ngspice's plot can be
  read in place. That fixes the readers' copies and neither the plot's layout by
  points nor the kernel's memory, and the readings would still repeat.
- **Reading each result once inside the readings action, with the formats
  kept,** and **entries that share a period found by a key in the readings
  action**: the sessions' digests, the period's start and stop, the devices'
  placement. Both leave the pool planning, binding and reporting every entry,
  and the key has to hold everything that a reading is computed from. Step 1
  removes the need for either.

## Left for later

- **ngspice's own memory.** It held 10.5 GB for a 1.79 GB plot (*reported*).
  Whether it can write a plot as it simulates, within a session that a script
  drives, is not looked into.
- **The memory that Bazel is told.** The solver and the readings actions state
  512 MB whatever they read. Once both are bounded by a batch and not by a plot,
  the stated figure can be a measured one.
- **Stale results.** A stage's results directory kept the results of the
  requests of an earlier build (*reported*), which no reader reads and the disk
  holds.
- **Other pools.** Whether the spec's pools and the symmetry calibration plan
  conditions that their decks can't tell apart is not looked into.
