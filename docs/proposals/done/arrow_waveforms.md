<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: waveforms in Arrow files, from the solver to the checks

Status: implemented on 2026-12-03, step 4 the last ([Steps](#steps)); proposed
on 2026-12-02, from a downstream project's bug report: the readings action of
one bit slice of a SAR ADC's logic took 52 GB and ran a 48 GB machine out of
memory twice. Step 0's prototype ([The prototype](#the-prototype)) found that
arrow-rs serves, at batches of 8 MiB of values, and that a session's results can
be a directory of files that the pinned Bazel's template declares one by one.
The code was read at main `2be2942d7` and, in review, at `0ba872e07`;
[Where the code stands](#where-the-code-stands) is of that code, before any
step. Each figure says what it is:

- *reported*: that project's own run, at its pinned Ledare `80355afd2`. Its
  readings action is main's. Its transients stored from time 0, as main's no
  longer do where the deck compiler can store the measured period alone, from
  two of its greatest steps before the period
  ([the decision](../../internal/decisions/netlists_and_simulation.md)).
- *measured*: measured on that project's machine on 2026-12-02, at the same pin.
- *prototyped*: measured or shown by step 0's prototype on 2026-12-03, on a
  32-core Linux machine that other builds were using, so that its times are
  indicative ([The prototype](#the-prototype)).
- *documented*: from Bazel's or arrow-rs's documentation or source, not tried.
- *calculated*: arithmetic from the figures that [Why](#why) states, in
  gigabytes of 10^9 bytes.
- *landed*: measured by a step's pull request on this repository's own blocks,
  and repeated on a sample by its review.

A separate change, which landed on 2026-12-03, makes the readings action write
its readings through spool files (`ledare/signoff/measure/spool.rs`), so that
the encoded records of the three sequences that carry waveforms no longer gather
in its memory; what it keeps of each entry, the plans and the sequences of the
DC states alone still grow with the pool. Its peak resident memory on the
largest pool of this repository went from 261 MB to 13 MB (*landed*). It keeps
every file format. This proposal is about the formats, and about what a pool
plans. The lead decided its seven decisions on 2026-12-02 and 2026-12-03
([Decisions for the lead](#decisions-for-the-lead)), and Sol reviewed it on
2026-12-03, after which the pool's entries, the results' layout and what a
reading names were restated.

## What

Waveforms leave protobuf. A simulated plot becomes an
[Arrow IPC file](https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format):
one column for each vector, float64, uncompressed, written a range of points at
a time and read through a memory map. A check's readings of an activity's period
name the plot's rows and hold no waveform. Protobuf keeps everything else.

- **Pools.** A pool plans, simulates and writes one entry for the conditions
  that differ only in their passive corner, where its bench places no PDK
  passive. Its readings still hold a reading for every condition; those of a
  group name the one that holds the values. This needs no new format, only a
  field more in the readings' protobuf.
- **Readings.** A check's `*_readings.binpb` keeps what the spec declares, the
  use, the block under test, the DC states' values and the errors. An activity's
  reading names rows of its result's plot, which the check's report maps.
- **Results.** A solver action's result becomes a small protobuf, with the
  request's digest and the text outputs, and an Arrow file for each plot. The
  kernel writes a plot a range of points at a time and never holds a whole one.
  Under the pinned Bazel a session's files are a directory of its own, each file
  declared by the solver's template ([Results](#results)).

## Why

The figures of the slice, from which the rest is calculated:

|  |  |
| -- | -- |
| Conditions of its use | 75: 5 corners, 5 passive corners, 3 supplies (*measured*) |
| Results of each of its two pools | 15 (*measured*) |
| One result of the electromigration check's pool | 810 vectors at 276,600 times, 1.79 GB (*reported*) |
| MOSFETs | 94 (*reported*) |
| The activity's period | 8 of the transient's 18 clock periods (*reported*) |

- **The readings hold the same waveform many times.** A testbench without a PDK
  passive compiles to the same deck at every passive corner, so the slice's pool
  has 75 entries and 15 results. The readings action reads each result five
  times and writes each period five times. Each period's currents then go to
  three checks' files, and so do its voltages. So a simulated period's currents,
  and its voltages, are on disk fifteen times, and its channels five times.
- **The memory followed from that.** The readings action kept every entry's
  encoded reading until it had read every pool. If the solver's steps were even,
  a period is 276,600 × 8/18, about 122,900 times. An entry's readings are a
  time and four values a MOSFET for its currents, the same for its voltages, and
  a time and three values a MOSFET for its channels: 377, 377 and 283 series.
  Over 75 entries that is 76.5 GB (*calculated*). The process was killed at 52
  GB (*reported*), before it had read both pools. A smaller pool of the same
  shape, 75 entries of 10 devices and about 552 times a period, has 41, 41 and
  31 series, which gives 37.4 MB by the same sum (*calculated*), and its files'
  distinct sequences are 37.6 MB (*measured*).
- **The disk would have followed.** Three files hold the currents, three the
  voltages and one the channels: 187.7 GB of readings (*calculated*), from 26.9
  GB of results in the electromigration check's pool (15 of 1.79 GB,
  *calculated*). The hot carrier check's pool saves other vectors, and its
  results' size at that step was not measured.
- **Every reader of a result decodes all of it.** A result is a protobuf whose
  fields are ngspice's raw plots. A reader reads the file, decodes it, which
  copies each plot, and, where it reads values, parses the plot, which copies it
  again. The same kill report had a measurement runner at 4.8 GB and each of two
  ngspice processes at 10.5 GB (*reported*). ngspice's plot holds every vector's
  value at one time together, so reading one vector touches the whole plot.
- **The kernel holds each plot twice.** It reads ngspice's file whole and copies
  it without two header lines (`normalize_raw`); then it holds every normalized
  plot while it encodes the result into one buffer (`ledare/sim/solver`).
- **The parent block can't be checked.** Twelve slices and the control logic
  would have needed several hundred gigabytes at the same rate (*reported*).

## Scope

In: which conditions a sign-off pool stores an entry for; the solver kernel's
output and its readers; the readings of the checks that read the
electromigration check's pool, and the check reports that read them.

Out: what ngspice itself holds while it simulates; the memory that Bazel is told
an action takes; which vectors a deck saves and over what span; the symmetry
calibration's readings, which are reduced before they are written; every other
protobuf of Ledare.

## Where the code stands

### A result

`ledare/sim/session.proto`'s `SessionResult` is the request's digest and a list
of named byte strings: each plot as ngspice wrote it, with its date and command
removed, and each text output. A solver action writes one,
`results_<stage>/<digest>.binpb`, declared by `_solve` in
`ledare/spec/simulation.bzl` as one file for each request of a `map_directory`
template. The template's function sees each request's file name and nothing of
its content.

The kernel's closure is in every solver action's key
(`//ledare/sim:kernel_closure_test`): it links prost, sha2, rules_rust's
runfiles library and the code generated from session.proto. A change to any of
it reruns every simulation of every block.

A session that the merge tool made of several requests names each member's
outputs `m<position>_<name>`, and `member_result` in
`ledare/spec/runner/results.rs` copies a member's plots out of it. `Results`
finds a member's session through the merged plan.

A stage's results directory keeps the results of the requests of an earlier
build. `ledare/spec/stale_results` removes them, a workaround that
[a decision](../../internal/decisions/netlists_and_simulation.md) records: it
removes files directly in the directory and leaves subdirectories.

### Its readers

| Reader | Where | What it does with a plot |
| -- | -- | -- |
| The runner's decoder | `ledare/spec/runner/results.rs`, `spec_decode` | decodes each analysis's plot for advances, extractions and `Show`; a name that a plot repeats is its last vector's |
| The spec views | `ledare/view/spec/curves.rs`, `figure_requests.rs`, `op.rs` | read the curves that a view shows; the operating point view reads a result directly, its noise totals and the mark of a capture that failed among them |
| Sign-off's planners and readings | `ledare/signoff/measure/extract.rs`, `prepared.rs` | read a session's analyses, held to its read-back first |
| The operating point reader | `ledare/sim/op_point.rs` | reads an operating point's values |
| Python that stays | `ledare/sim/kernel.py`, `ledare/spec/measurements/framework/sessions.py`, `decode.py` | pass a result's bytes between the kernel's binary and the Rust decoder, for bench tests, characterization scripts and conformance tests |
| Python that goes | `ledare/sim/session_cache.py`, `ledare/spec/stages.py` | the same, for the in-process sweep and its pools |

All of the Rust read plots with the crate `raw_plot`, which
[a decision](../../internal/decisions/netlists_and_simulation.md) keeps out of
the kernel's package so that an edit of the reader reruns no simulation.

[The sweeps proposal](bazel_sweeps.md) deletes `stages.py`,
`ledare/signoff/local_pool.py` and what `stages.py` calls of `session_cache.py`
at its step 4b, and keeps `kernel.py`, `sessions.py` and `decode.py` (its "Where
the code stands", and its thread's account on 2026-12-03). Its step 2, sessions
keyed by content, rewrites `_solve`, `solved` and the pool rules, and reruns
every solver session once.

### The readings

`ledare/signoff/readings.proto`'s `PoolReadings` holds, for each entry of the
pool, a `Reading`: a DC state's values (`Held`), or an activity's period
(`Cycled`: the times, and each terminal's value at each time, as packed
doubles). `ledare/signoff/measure/pool_readings.rs` writes nine files, one for
each check of `READERS`. Three hold the activities' currents, three their
voltages, and the hot carrier check's holds its channels, in a
`HotCarriersReadings` that has a decoder of its own
(`ledare/signoff/hot_carriers/channels.rs`).

What an activity's reading is computed from
(`ledare/signoff/measure/extract.rs`):

- **Currents and voltages** are vectors of the plot as they are: each terminal's
  metering source's current, and its net's voltage.
- **A channel's current is derived:** the device's static drain current, a
  magnitude, signed at each time by its drain's voltage less its source's.
- **A period** (`period`) checks that its stop is within the transient, and
  keeps the value interpolated at its start and every time after its start, to
  the transient's end.

Bazel keys each check's report on its readings' bytes, so that an edit that
leaves a check's readings the same reruns nothing of that check
([the sign-off decisions](../../internal/decisions/signoff.md)). The reports are
Rust programs that decode the whole file (`ledare/signoff/readings.rs`). Python
still reads and builds readings in process (`ledare/signoff/readings.py`,
`pool_readings.py`, the fixtures' generators), and the fixtures' recordings
(`recordings.py`, `record_readings.py`) hold readings in text.

### What the pool's entries are

`catalog` in `ledare/signoff/measure/em_plan.rs`, and the hot carrier check's in
`channels_plan.rs`, make one entry for each bench at each condition, named by
its position, `bench/<n>`. A use's conditions are listed with the passive corner
outside the supply (`ledare/signoff/measure/hooks.rs`), so the conditions that
differ only in their passive corner aren't next to each other. The pool's
identity is a hash of the files that it is planned of, and a plan is held to it
and to the set of its entries' names (`validate` in `prepared.rs`). The merge
tool keeps one request for each distinct digest, and may make one session of
several requests. Nothing in the plan or the readings says that two entries read
the same result.

What the readings action decides in the pool's order, as it reads
(`pool_readings.rs`): a sequence keeps the first reading that failed and no
other; the check that nothing is at one condition twice is made before a failed
reading is reported, and of the pool of channels as each entry comes; and the
checks that read the DC states alone take an activity's failure as theirs.

The deck compiler is why the slice's five passive corners give one deck. It
first finds the condition's own corner and passive corner in the PDK, and
refuses one that the PDK lacks. Then, for a package that places no PDK passive
(`pdk_passives`, which takes external SPICE as one that may),
`ledare/sim/compile/deck.rs` takes the typical passive corner's sections of the
models. It decides that of the package that it is given: an activity's metered
copy of the testbench; and, of a DC state, first the testbench and then a
package built of the block's devices at the voltages that the first stage found.

What else of a condition a deck leaves unread doesn't make two conditions alike
for a check. A bench whose sources are fixed gives one deck at two supplies, but
the voltage check holds each condition to its own supply, and the high-voltage
well check chooses conditions by their supply. And a period's start and stop are
the spec's hooks', which read the condition's supply and can give two periods of
one deck.

Sign-off reads a reading's condition in about ten files, a few lines in each: as
the key by which a report finds a condition's supply or its limits, and as the
words of a finding, "`<state>` at `<condition>`". That is a count from a search,
not a reading of each.

## The design

### A pool's entries

A pool keeps its entries, one for each bench at each condition of the use, in
today's order: its *logical* entries. What changes is that the logical entries
of a group share one *stored* entry, which alone is planned, simulated and
written. A group is the conditions that differ only in their passive corner,
where the passive corner changes nothing. Within a group the corner, the
temperature and the supply are the same; nothing else of a condition is grouped
by this step.

What makes the passive corner change nothing, each stated in the code and held
by a test:

- **The decks.** Every package that the entry's stages submit passes the
  compiler's own test of placing no PDK passive: an activity's metered
  testbench, with the hot carrier pool's saves; a DC state's testbench, and its
  second stage's package of the block's devices. Every condition of the group is
  still held to the PDK as the compiler holds it, so a passive corner that the
  PDK lacks is refused as today. As landed, DC states are grouped too. The first
  stage's package is tested as the group is formed. The second stage's package
  is the block under test's devices alone, copied from the first stage's bench,
  their terminals held by ideal voltage sources; the bench may place other
  devices beside the block, which the second stage doesn't, so a second stage
  places a PDK passive only where its first does. And a stage that would submit
  a package with a PDK passive for a grouped entry is refused as it is planned.
- **The hooks.** What a spec's hooks read of a condition has no passive corner
  (`ledare/spec/runner/scope.rs`), so a bench, its transient, its period's start
  and stop and its steered inputs are the same across a group.
- **The checks.** None of the nine checks that read the pool has a limit, a
  supply or a choice of conditions that depends on the passive corner: the
  current limits are chosen by the temperature, the voltage check's by the
  supply, the well check's conditions by the supply's scale.
- **The reading.** The devices' placement in the bench and what a session is to
  read back of its stress are the same across a group.

How the two kinds of entry are kept apart:

- **Grouping reports nothing.** A group forms only of two or more conditions,
  each first held to the PDK, where the first stage of the first of them in the
  use's order then builds and places no PDK passive. Where any of that fails,
  the entries stay apart, and the planner and the binding meet the fault in
  their own order and words, as before.

- **The planners plan the stored entries.** A group's stored entry is that of
  its first condition in the use's order. Stored entries are named by their
  position among the stored ones.

- **The plan is bound to the catalog that made it.** The pool's identity gains
  the grouping's version and covers the ordered logical catalog, each logical
  entry's condition and its stored entry's position, and the fixtures'
  `--max-conditions`, which counts the use's conditions before they are grouped.
  A plan of entries made the old way, or of another catalog, is refused and not
  bound.

- **The readings action walks the logical entries, in today's order.** It reads
  a stored entry's result where the walk first reaches one of its logical
  entries, which is the stored entry's own, and gives the group's later ones the
  same reading. What it decides in the pool's order it decides of the logical
  entries: which reading failed first, that nothing is at one condition twice,
  in both pools, and an activity's failure that the checks of the DC states
  alone take. Where a failure's words name an entry, the planner's and the
  binding's alike, they name the logical one, as today. To form the groups it
  builds each group's first stage as the planner does.

- **A check's file holds the readings that it holds today, in today's order.**
  Step 1 adds one case to the existing `Reading`'s `measured`, beside `Held` and
  `Cycled`: `same_as`, the position of an earlier `Reading` of the same repeated
  field of the file as it is written, which holds the values. As a case it can't
  stand beside values, and position 0 isn't an unset field. The `Reading` keeps
  its own state and condition. The reference is always backward, as a group's
  first logical entry is its stored entry's own. Which readings a file holds
  doesn't change: the checks that read the DC states alone hold no activity's,
  though the walk counts the activities for them; the voltages hold the DC
  states' before the activities'; a sequence that fails holds none, and its
  error or failure as today; and the channels are a field and a failure of their
  own, in the hot carrier check's file, with their own catalog's groups. A
  check's readings still hold every condition of the use (`Use.conditions`), to
  which each check holds its own (`held_conditions`).

- **A report sees what it sees today.** The readings' decoders
  (`ledare/signoff/readings.rs`, the channels' in `hot_carriers/channels.rs`,
  and the Python's while it stays) give a report every logical entry, those of a
  group sharing the stored one's values. No report's code changes, so its order,
  its ties, its counts and which error it reports first are today's, the hot
  carrier check's frontier and the condition that it names among them, and its
  words and its tables are the same bytes. A report still computes at every
  condition; computing once for a group is a later change, a check at a time.

- **A parent's children and the recordings** keep what they hold: which child a
  finding is in; and a recording is compared with the readings as the decoders
  give them, every logical entry, exactly on x86 and within its tolerance
  elsewhere, as today.

- **No simulation reruns.** The requests that the merge tool writes, of every
  stage and with either models, the requests of sessions of several among them,
  are the same bytes at the same paths as before. With the solver's wiring, the
  kernel, the models and the execution's configuration unchanged, as step 1
  leaves them, that is every solver action's key. Step 1's gate holds it on
  every pool of the repository, and that a rebuild after it runs no
  `LedareSimulate` action. Every pool is planned again.

For the slice: 15 stored entries in each pool, of 75 logical ones. With the
readings' protobuf extended by `same_as`, that alone makes its readings a fifth,
37.5 GB where they would have been 187.7 GB (*calculated*), and the readings
action reads each result once.

On this repository's blocks (*landed*): of 253 electromigration pools 59 have
groups, and their 8,710 entries are 2,669 stored; of 241 pools of channels 26,
and 5,002 entries are 1,122 stored. The readings files are 1.27 GB where they
were 5.79 GB. Every report and every sign-off table's data is the same bytes,
every reading as the decoders give it is the same, and no simulation reran.

### The file

An Arrow IPC file, as arrow-rs's `arrow-ipc` writes it, with these limits, so
that the part of Arrow that Ledare depends on is small:

- Every column is float64 and holds no nulls.

- No compression and no dictionaries.

- **Every buffer and message is at a multiple of 64 bytes of the file.** The
  writer's options are
  `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`: the alignment, the
  current framing and not the legacy one, the metadata's version, and no
  compression. They leave the handling of dictionaries at the library's default,
  which no float64 column uses. The reader checks the 64 bytes itself, as it
  opens a file and from the file's metadata, whatever columns it is then asked
  for: of where each record batch's framed message starts, which is its
  continuation marker, eight bytes before its metadata; of where the message's
  body starts; and of every buffer in the body. arrow-rs doesn't: its
  `with_require_alignment(true)` holds a buffer of an array that it builds to
  its type's alignment, 8 bytes of a float64, refusing where it would otherwise
  copy, and a projection skips the other columns. The reader sets it too, so
  that nothing is copied.

- **A plot's vectors are its columns, each of them, in its order,** a complex
  vector's real part and then its imaginary part. A field is float64 and never
  null. Its metadata holds the vector's name (`ledare.waveforms.name`) and its
  kind (`ledare.waveforms.kind`), as the writer is given them, and, of a complex
  plot, its part (`ledare.waveforms.part`: `real` or `imaginary`). Its own name
  is the vector's, or of a complex plot `real(<name>)` and `imag(<name>)`, for
  the tools that show a file; a plot that repeats a name repeats a field's. A
  reader finds a vector by its position, or by what the metadata holds, never by
  the field's own name: by its name, the first of that name or the last, as each
  reader does today; or by its name and its kind, the first of both. The
  schema's metadata holds the plot's name (`ledare.waveforms.plot`) and the
  format's version (`ledare.waveforms.version`, `1`).

- A complex plot (an AC analysis) has two columns for each vector.
  [Decision 3](#decisions-for-the-lead).

- **A record batch is a range of consecutive points.** Of a plot of `C` columns,
  a complex vector's two among them, every batch but the last has
  `max(8, (8,388,608 // (8 × C) // 8) × 8)` rows, `//` dividing whole numbers:
  as many rows as 8 MiB of values hold, rounded down to a multiple of 8, and at
  least 8. The last batch has the rows that are left, and a plot of no points
  has no batch. A plot has at least one column. A multiple of 8 rows makes every
  column's slice a multiple of 64 bytes, so that no value buffer of a batch but
  the last is padded; Arrow may still pad a batch's message metadata. A plot of
  810 columns has 1,288 rows a batch, so one of 1,290 rows is two batches,
  though its values are under 8 MiB.

- **The bytes are the writer's.** The schema above, the rows of a batch and the
  writer's options and version fix the bytes that the writer writes, so that two
  writers of one plot write the same file ([The prototype](#the-prototype)).
  Step 2's test holds the bytes of two small files, a transient's and an AC
  plot's.

- **The reader holds a file to the format's structure, not to the writer's
  bytes.** The list of what it refuses is `ledare/sim/waveforms/read.rs`'s, of
  which this is an outline; the reasons are the decision's
  ([netlists and simulation](../../internal/decisions/netlists_and_simulation.md),
  "A simulated series is an Arrow IPC file, ..."). As it opens a file, and
  before it returns, it checks, with words that say what is wrong:

  - **the file's frame:** Arrow's magic at both ends, the first padded with
    zeros to 64 bytes, and the footer's length; the schema message at byte 64,
    framed as a message of its kind, with no body, and agreeing with the
    footer's schema; little-endian; the format's version and Arrow's metadata
    version; no dictionary; the plot's name in the schema's metadata;
  - **the schema:** a column at least; every field float64, never null, with its
    metadata, and its own name what its metadata gives; a complex vector's two
    parts next to each other, of one name and kind;
  - **the batches' layout:** one after another from the schema message's end, in
    the footer's order, and then nothing but Arrow's 8-byte end marker, or none,
    and the footer; each message and each body at a multiple of 64 bytes and
    within the file; each message ending where the footer says its body begins,
    and its body's length the same in the message and the footer;
  - **each batch:** uncompressed; no declared count of nulls but zero; no list
    of variadic buffers' counts but an empty one or none; a node for each
    column, of the batch's rows; each column's two buffers, validity and values,
    in the columns' order, each at or after the end of the one before, at a
    multiple of 64 bytes and within the body; a values buffer of the rows times
    8 bytes at least; rows that aren't negative, with their products and their
    sum checked.

  What it accepts beyond what the writer writes: batches of any numbers of rows;
  a file without the end marker; room between a batch's buffers; a values buffer
  longer than its rows need; an empty list of variadic buffers' counts, where
  the writer writes none. Each flatbuffer is verified within limits set by its
  own length, a quarter of its bytes and one in tables and four times its bytes
  of apparent size, with the library's limit of depth, so that the verifier's
  work is in proportion to the file. The format has no greatest number of
  columns: FlatBuffers' own limit of 2 GiB on a buffer bounds a plot's width,
  which the writer can't pass.

- **A file that opens reads.** Having checked that, the reader decodes every
  batch once, every column, with arrow-rs's decoder, dropping each before the
  next: about 0.05 s and 1 MiB allocated for the prototype's plot (*landed*). So
  any vector of a file that it has opened reads, in any projection, without an
  error of the file's contents, as far as the checks go that the pinned decoder
  makes of a whole batch and of a projection alike.

- **Opening a file is `unsafe`.** `open` and `open_file` map the file, so the
  caller answers for it: the file isn't modified or truncated from the call
  until it has returned and everything read through it is gone, whether it
  returns the file or an error. A Bazel output meets that while the build that
  reads it runs. A file that another process may rewrite is read from a private
  copy.

Two crates in `ledare/sim/waveforms`, `waveforms_write` and `waveforms_read`,
hold the writer and the reader, and no other code names an Arrow type. The
kernel links the writer alone, at step 3. The writer takes rows and writes
batches. The reader maps the file, decodes only the columns that it is asked
for, and gives a column as its batches' slices, or copied into one vector where
a caller wants that. A single vector copied is small; the cost today is every
vector at once.

arrow-rs's decoded arrays borrow a mapped file's bytes, through its
`FileDecoder` and `memmap2`, the map owning the buffer
(`Buffer::from_custom_allocation`), with the alignment required; validation
reads no value; and the writer writes a batch's buffers to the file without
copying them, so that it holds two batches (*prototyped*). `arrow-ipc` depends
on `arrow-array`, `arrow-buffer`, `arrow-data`, `arrow-schema`, `arrow-select`
and `flatbuffers`, and has no default features; at 60.2.0 `arrow-select` brings
`arrow-cmp` too, and the prototype's writer links 25 crates in all: `arrow-ipc`,
those six, `arrow-cmp` and 17 that they need ([The prototype](#the-prototype)).

### Results

This is the design as proposed. [Results, as landed](#results-as-landed) says
what step 3 made of it, and is the one to read for the markers' directories, the
header's reading, a member of a merged session and the Python that stayed.

A solver action writes, for its session, a small protobuf, the request's digest
and the text outputs as `SessionResult` holds them today, and an Arrow file for
each plot.

**A session's files are a directory of its own, each file declared by the
template:** `results/<digest>/session.binpb` and
`results/<digest>/<name>.arrow`, and the same under `mismatch_results` for the
models that deal mismatch, in the directories that the sweeps proposal's step 2
gives the results, which name no stage. The pinned Bazel, 9.3.3, has no
`template_ctx.declare_subdirectory`, but its `declare_file` takes a relative
path within the output directory, so the template declares each file of the
session's directory (*prototyped*). Of the three layouts in order of preference,
step 0 found:

1. **Each plot a file that the template declares: serves.** The template learns
   the plots' names from a second input directory of the `map_directory`, which
   the merge tool writes beside the requests: for each plot an empty file named
   as the plot's output is, `plots/<digest>/m0_7_0.raw` for the plot that the
   kernel writes as `<digest>/m0_7_0.arrow`. A request's file name could carry
   the names too, but a name is at most 255 bytes, which a merged session of
   many members can pass. The sweeps proposal's step 2 rewrites this wiring, and
   step 3 lands on it.
2. **One file for a session,** which holds its plots' Arrow files one after
   another, each aligned, and an index: serves too, and stays the fallback. Both
   the mapped reader and pyarrow read a plot at its offset without copying, but
   a standard tool opens it only by that offset.
3. **A newer Bazel: doesn't serve as it stands.** `declare_subdirectory` is
   first in Bazel 10.0.0's release candidates, behind an allowlist that Bazel
   leaves empty (*documented*: its source).

What the merge tool, the template, the kernel and the readers agree on, stated
once and held by a test of each:

- **The plots of a session are its final request's outputs that aren't text**
  (`Output.text` false), as the merge tool writes the request: a member's, under
  its `m<position>_` name, and the plots that the members share, under their
  own. Text outputs, a member's prefixed ones among them, stay in the session's
  protobuf.
- **A plot's file is its output's name with `.raw` replaced by `.arrow`:**
  `m0_7_0.raw` is `<digest>/m0_7_0.arrow`. The prototype's toy named its plots
  without `.raw`, which the requests' outputs have.
- **The template declares each plot before the kernel runs, and the kernel
  writes every file declared.** Every declared output reaches the kernel as a
  `File` argument, and the results stay in the directories that the sweeps
  proposal's step 2 gives them, `results` and `mismatch_results`, which don't
  name a stage.
- **That step's test that a session is a cache hit across pools and stages** is
  kept for the new outputs. The toy showed a second build of one target and a
  restored request to be hits, not that.

`ledare/spec/stale_results` keeps today the entries of a results directory whose
names are the current requests', `<digest>.binpb`, and removes the other files
directly in it; it leaves subdirectories. In the same change it comes to keep a
session's directory by a current request's digest, of the directory's own
models, and to remove the directories of no current request, without following a
symlink. What it is given, the requests alone, and that a reader's stamp follows
it, stay as they are. The toy didn't run it.

The kernel reads ngspice's plot as it does now, checks its header as
`normalize_raw` does, and then reads its points a batch at a time, turns each
batch from points to columns, and writes it. It holds two batches and the
footer's record of each batch, not two plots: the prototype's writer, about 20
MiB at its peak for a plot of 810 vectors (*prototyped*). The file has neither
ngspice's date nor its command, so nothing is left to normalize.

- **A member of a merged session is the outputs named `m<position>_...`,** its
  plots and its text outputs alike, and the session's shared outputs under their
  own names. `member_result` gives a member's without their prefix, as today,
  and copies nothing.
- **`Results` gives a reader a session's files,** and a reader opens the plot
  that it reads. Its cache of decoded results goes: a mapped file read twice is
  read from the page cache.
- **Every reader reads what it read.** The vectors' order and their kinds are
  today's. A name that a plot repeats is its last vector's to the runner's
  decoder and to sign-off, and its first's to `raw_plot`'s `real`, by which the
  operating point reader finds a noise total and the curves their x axis; the
  curves take the other vectors by their position. Each keeps its own, and a
  test holds both. The operating point view's direct reading and its mark of a
  failed capture are among the readers that change.
- **The Python that stays carries a result's place, not its bytes.**
  `kernel.py`'s `execute` removes its session's directory as it returns today.
  It comes to write a result where its caller says, which the caller keeps until
  it has decoded it. `sessions.py` and `decode.py` are ported to that.
  `stages.py` and `session_cache.py` get the least that keeps them working until
  the sweeps proposal deletes them.
- **The kernel gains a writer and no reader.** The decision that keeps plot
  reading out of the kernel's package holds: `waveforms`' reader is a crate
  apart from its writer, so that an edit of the reader reruns no simulation. The
  kernel's closure gains the Arrow crates above.
- **`raw_plot` stays for the tests.** `raw_testing.py` reads ngspice's own
  plots, and the tests hold the Arrow files to it value for value, bit for bit.

### Results, as landed

Step 3 landed as the design above has it, with these things settled or changed
on the way (#74). The decision entries of
[netlists and simulation](../../internal/decisions/netlists_and_simulation.md)
are the account to rely on; this is their outline.

- **The kernel's command line** is `--output=<directory>/session.binpb` and a
  `--plot=<directory>/<name>.arrow` for each plot. It is an internal interface
  of two callers, the solver's action and `kernel.py`, and what the kernel
  promises of any command line is what it checks itself before it exits 0. The
  caller names the session's directory through `--output`; the kernel derives
  each plot's path from that directory and the request's outputs' names, and
  holds the paths that it is given to those, byte for byte. A flag that takes
  one value is given at most once.
- **A session's directory appears whole.** The kernel writes every file, each
  created exclusively, into a directory beside the session's,
  `.<pid>-<n>.writing`, and publishes it by one rename, into a destination that
  is absent or an empty directory; any other destination is refused before
  ngspice runs. It writes in the first directory that it creates and that isn't
  the session's own: a staging name spelled as the destination it doesn't try;
  one that is taken it leaves; and one that it has created and that proves, by
  identity and not by spelling, to be the session's own directory it removes,
  empty as it is. After each of these it goes on to the next number, of four at
  most. Its last act before success, after every cleanup, is to open each file
  that it was asked for at the path that it was given.
- **A raw plot's header is read as a stream.** The kernel keeps the plot's name,
  whether it is complex, its two counts and each declared variable's name and
  kind, and reads past every other line, however long. On three headers that
  ngspice never writes it differs from what it did, each documented and held by
  a test: a variable's line with an index alone, variables listed before their
  count or a count raised after them, and a `Values:` line before the binary
  marker.
- **The markers are a directory a stage,** `plots_<n>`, which the merge tool
  always writes, with an empty file `<digest>/<output name>` for each plot, and
  which the solver's target reaches as `solve/plots`. A solver action's inputs
  are still its request and the models. The merge tool refuses an output's name
  that isn't one component of a path.
- **The stale-results cleanup** keeps the current requests' sessions'
  directories, and an entry whose name differs from a current one's only in the
  case of ASCII letters, and removes the other entries directly in a results
  directory under `bazel-out`, a file or a directory of no current request,
  following no symlink, and saying so of one that it can't remove. It never
  removes an entry named as the kernel's staging directory: where path mapping
  is off and the solver runs outside a sandbox, a kernel that was killed can
  leave one, which stays until the output tree is cleaned, and no reader takes
  it for a session. The pool gate lists a session by its `session.binpb`.
- **`SessionFiles`** in `ledare/spec/runner/results.rs` is what the Rust readers
  share to decode a session's result, and its `member` gives a merged session's
  member, in place of `member_result`; the Python wrapper of the kernel reads
  the protobuf itself, and the runner's extension can list a session's plots'
  paths without mapping them. A name from a plan or a request is one component
  of a path. The promise that a mapped file doesn't change is made where it can
  be kept: the constructors that map are `unsafe`, up to each program's `main`,
  whose paths are its action's inputs, which no build changes while the action
  runs; the Python decoder maps in place a directory that the framework made and
  keeps, and of any other path a private copy.
- **What a reader says of a plot that it can't read** keeps its class. A file of
  no bytes is no plot, in the words that it had. A file whose content the reader
  refuses is, in sign-off, a `RawFileError` still, in the reader's words, which
  name the plot and its session and no path. A file that can't be opened, mapped
  or copied is the machine's, as before, and its words may name a path. The
  kernel writes plots that aren't empty and that the reader takes; the fixtures
  of malformed plots have the new words.
- **Sign-off still reads a plot whole,** and the readings action still copies
  each period into its readings, until step 4.
- **The Python that calls the kernel in process** gives it a new directory for
  each run and keeps it until the result is decoded (`kernel.py`, `sessions.py`,
  `decode.py`, `testing.py`, `measured.py`); `session_cache.py`, which only
  tests use now, copies a session into its caller's directory. `stages.py`,
  `local_pool.py` and the in-process sweep were deleted by the sweeps proposal
  before this step landed, so nothing of them was ported.
- **A recorded fixture of three stages was recorded again** where it holds
  results: the second and third stages' lists of the results handed to them,
  their paths and hashes. Its three plans and their hashes are as they were.

What it measured (*landed*):

- **The kernel's memory,** of the optimized kernel with a stand-in for ngspice
  that hands it a plot. At its peak about 20 MB for a plot of 810 vectors at
  276,600 points, 1.79 GB, and about 2.6 MB for a small one; no more for a plot
  written as text, which it refuses, or for one behind 64 MiB of blank lines.
  Converting the large plot took 2 to 3 s. The kernel's binary is 2.16 MB where
  it was 0.71 MB.
- **The rerun.** Every session was rerun, 10,825 executed and the rest shared,
  in 15 minutes at 20 jobs, and once more, in 23 minutes, after a change to how
  the kernel takes its staging directory's name; the second kernel's 110,794
  result files are the first's, byte for byte. No plan, request, reading,
  report, view or table differs from before, of 167,545 files compared; each of
  2,176 stages holds exactly its requests' sessions, 12,999 in all.
- **The disk.** This repository's results are 8.44 GB where they were 7.35 GB,
  15% more, in 110,794 files where there were 12,999: its plots are small, and
  each Arrow file has a schema and a footer of its own. A large transient grows
  by about half a percent. Step 1 had taken this repository's readings from 5.79
  GB to 1.27 GB.

### Readings

A check's readings file stays a `PoolReadings`. An activity's reading names its
result's own rows and holds no waveform: `Reading.measured` gains a case beside
`Held` and `Cycled`, `Stored`, which holds

- **the plot,** as the readings action found it after it bound the entry and
  held its session to its read-back: which of the pool's results directories,
  the session's file, which is a session of several's where the merge made one,
  and the plot in it;
- **the rows.** The time is the column that `Analysis::x` gives today: the
  plot's first vector's name, and of the vectors of that name the last. A period
  is the value at its start and every row whose time is after its start, once
  its stop is found within the transient by today's tolerance. Where those rows
  are exactly the rows from one row to the plot's end, `Stored` holds that row;
  they may be none, as where the start is at the last time;
- **each series,** in today's order of devices and terminals, as a recipe over
  the plot's columns: a current or a voltage is a column; a channel's current is
  its drain current's column, a magnitude, signed at each row by its drain's
  column less its source's;
- **the first point:** the period's start, and each series' value there, as
  `period` computes it today: interpolated of the series as the recipe gives it,
  over the plot's whole time column, whatever its order. A `Stored` and a
  `Cycled` take it by the same calculation.

Where the rows after the start aren't such a range, as where a time decreases or
isn't a number, the reading is today's: the readings action writes the period as
a `Cycled`, chosen row by row as `period` chooses. So nothing that reads today
is refused. What this section says of memory is of a `Stored`; a `Cycled` is
read and held as today.

A report's reading goes through the paths that it uses today, which give it a
series of a `Stored` or of a `Cycled` alike: the devices' currents and voltages
of `ledare/signoff/readings.rs`, and the channels of `hot_carriers/channels.rs`.
`Cycled` stays too for the fixtures' recordings, which hold a period in the
recording itself, so that a fixture's inputs are the same bytes on every CPU.
The recorder writes a `Cycled` of what a `Stored` names, and it and the test
that holds the recordings are given the results that the readings name.

- **The readings action copies no waveform of a `Stored`.** Its spool stays, for
  the periods that it still writes whole. It still finds what reading a period
  finds today, a vector that the plot lacks or a period outside its transient,
  from the plot's columns and its times, and records it as today, for the checks
  that read the DC states alone too.
- **A report opens only the plots that its readings name,** so it reads no
  result that wasn't held to its read-back.
- **A report's action takes whole directories of results.** Bazel gives an
  action its inputs before any readings exist, so a report can't be given the
  plots that its readings will name. It takes the results directories of the
  stages that its readings can name: the electromigration, the resistor, the
  voltage, the diode bias and the high-voltage well checks the electromigration
  check's pool's; the hot carrier check its own pool's; the poly checks, which
  read the DC states alone, none. Its key then holds every session, plot and
  text output in them, and it reruns when any of them changes, whether or not
  its readings name it.
- **A report borrows a `Stored`'s series from the map.** It reads a series a
  batch at a time, and allocates one only where it computes one, as a channel's
  current. Two checks hold more today, and changing how they fetch a series
  isn't enough for them. The electromigration check fetches every device's
  waveforms of every period and keeps arrays that it derives of each. The hot
  carrier check holds every period's times, current and voltages of a device
  before it finds its frontier. Both come to borrow, and to keep of a period
  what they reduce it to, so that what they allocate of waveforms doesn't grow
  with the periods. The points that qualify for the hot carrier check's
  frontier, which it gathers and sorts, stay the check's own.
- **Where a reading fails,** the readings record the error as today and name no
  plot.

For the slice at the step it was simulated at, the readings hold no waveform,
where the nine readings files would have been 187.7 GB (*calculated*). How large
the waveforms on disk then are is the two pools' results, of which the hot
carrier check's were not measured.

### Readings, as landed

Step 4 landed as the design above has it, with these things settled or changed
on the way (#79). The decision entry of
[sign-off](../../internal/decisions/signoff.md), "A check's readings name an
activity's period in its result's own plot, ...", and `readings.proto`'s account
of `Stored` are what to rely on; this is their outline.

- **A `Stored` names its results directory by position** in the list of the
  pool's results directories, which the readings action and the report are given
  in one order: the stages' directories with the PDK's models, then those with
  the models that deal mismatch; of the hot carrier check's channels, its pool
  of channels'. A set of models more would add its directories after them. Then
  the session's directory, a merged session's where the request is a member of
  one, and the plot's file in it.
- **A recipe names a plot's columns by position,** as the readings action found
  them by their vectors' names: a series is a column, and a channel's current a
  column signed at each row by its drain's column less its source's (`Signed`).
  A report refuses a plot of fewer columns than a recipe names, of the series
  that it reads.
- **The rows' rule is a partition of the plot.** A `Stored` is written where the
  plot's rows at or before the period's start are a prefix of the plot, the rows
  after it a suffix, and every row between the two, if any, has a time that
  isn't a number; any other period is a `Cycled`, as before. That is stricter
  than the design's range to the plot's end by the plots in which a time that
  isn't a number comes before a row at or before the start, of which this
  repository has none. With it, the row that the first point is interpolated at
  is the same however it is searched for, so a scan finds it, and the readings
  action, the reports and the resolver share the scan and the interpolation
  (`rows_of` and `first_point` in `ledare/signoff/plots.rs`).
- **A report holds each plot to what the readings action saw of it,** before it
  uses a period of it. A `Stored` holds the plot's shape (`StoredShape`): its
  file's length, its points, its columns and the SHA-256 of its footer, which is
  the file's schema and its batches' places. The report compares the shape and
  finds the period's first row again, once for a plot, a time column and a
  start, and of each series that it reads it computes the value at the start
  again and compares it with the first point that the readings hold: the same
  bits, or both NaN. What that gives is this and no more. Bazel gives a report
  the very results that its readings were read of. The check refuses a plot
  whose shape, whose first row after the start, or whose values at the start of
  a series that the report reads differ from what the readings action saw, and
  one whose times no longer qualify at that start; a plot that agrees in all of
  those and differs elsewhere isn't detected, as at a later sample. A digest of
  the plot's values wasn't chosen, as a report would then read every plot whole.
- **The hot carrier report takes its pool of channels' results alone.** Its
  readings of the electromigration check's pool hold DC states alone, so that
  pool's directories would only add to its key.
- **Python reads readings that a Rust program resolved,** in place of a recorder
  that is given the results. `//ledare/signoff:resolved_readings`, run as an
  action, writes a readings file with each `Stored` replaced by the `Cycled`
  that it names: it encodes that reading and the lengths around it again, passes
  every other reading through as its bytes, and holds each plot to its readings
  as a report does. The fixtures' tests and recordings and the framework tests'
  baselines read those files. On every readings file of this repository they are
  the bytes that the readings action wrote before this step (below); a first
  point that is a NaN that arithmetic made could differ from them in its bits,
  and this repository's readings hold none. `shared_readings.holding` refuses a
  `Stored` that wasn't resolved.
- **The reports and the resolver decode readings by one policy,**
  `signoff_readings::decode_options()`, which sets no budget of the elements'
  memory, as protobuf's Python had none.
- **What the two checks that held most hold now, of a `Stored`.** The
  electromigration check reads such a period's rows where it measures the
  period, and keeps what it reduces the period to; while it reduces one it holds
  series of that period's length and none of another such period's, a terminal's
  whole series and what enters each region that it measures among them, and no
  more for more periods. The hot carrier check reads such a channel's rows a
  record batch at a time and keeps its frontier's candidates. Of a `Cycled` both
  are as they were: the electromigration check keeps the periods held whole and
  integrates them together, in a report that reads periods of both kinds too,
  and the hot carrier check holds a channel's whole series. The readings action
  copies no waveform of a `Stored`; where it falls back to a `Cycled` it reads
  the plot whole and copies the period, as before.
- **`Plots` keeps every plot that it opens mapped,** with its metadata, its
  shape and the first row of each start, and opens only the paths that the
  readings name; it lists no directory.
- **The reader gained calls** (`waveforms_read`): a column from a row on, one
  value, several columns' values at a few rows, each batch that holds them
  decoded once, and the file's length and footer.

What it measured (*landed*):

- **The readings.** The 2,376 readings files of this repository's blocks and
  sweeps are 20.3 MB where they were 1,296 MB. They and the fixtures' 47 hold
  8,373 `Stored`, 50,881 `same_as` and 15,183 DC states, and no `Cycled`. Every
  one resolves to the bytes that it was before.

- **What stayed the same.** All 3,416 reports and all 344 files of sign-off
  tables' data are the same bytes as before. In an output base that held
  nothing, built from the shared cache, none of 13,029 solver actions and 3,606
  merges ran.

- **What each allocates of waveforms, of periods that are `Stored`,** counted by
  an allocator in a test of each: the peak of what it has allocated on the heap,
  beyond what it held before it began. The last column is the size of the
  waveforms themselves for the readings action and the hot carrier frontier, and
  the measured peak, of the same test with its periods held whole, for the
  electromigration check:

  | Measured | One period or condition | Many | Held whole |
  | -- | -- | -- | -- |
  | The readings action, plots of 40,000 times | 64 KB | 108 KB at 25 | 6.1 MB, one plot's values |
  | The electromigration check, 4,000 times a period | 5.06 MB | 5.63 MB at 24 | 5.60 MB, and 24.3 MB at 24 |
  | The hot carrier frontier, 20,000 times a period | 167 KB | 293 KB at 24 | 640 KB, a period's channel |

  What grows with the periods is each plot's metadata and what a check reduces a
  period to, about 25 KB a period in the electromigration check's test and 5.5
  KB in the frontier's.

- **Resident memory,** which counts the pages that a report maps. The readings
  action peaked at 12.0 MB over this repository's 282 pools. The hot carrier
  report peaked at 152 MB, where the same report of readings held whole peaked
  at 106 MB. The electromigration report peaked at about 2.3 GiB either way
  ([What the steps' briefs carry](#what-the-steps-briefs-carry)).

- **What holding a plot to its readings costs a report,** with the plot in the
  page cache: the scan of the time column, once for a plot, a time column and a
  start, 1.8 ms of 2,000,000 points and 0.06 ms of this repository's largest
  plot, of 25,076; the footer's SHA-256, 0.28 ms of 4,096 columns and
  microseconds of a few; a first point, 0.6 µs a series, and 13 µs of a plot
  4,096 columns wide.

## The prototype

Step 0, built on 2026-12-03, uncommitted, in this repository's `scratch/`. Its
figures are *prototyped*: on one machine, 32 cores and 64 GB, which other builds
were using (load averages of about 12 to 48), so that times are indicative and
were repeated where they varied. Sizes are in MiB, of 2^20 bytes, where a
program reported them so.

What the reader's figures are: it samples its own `/proc/self/status` and
`/proc/self/io`. "Anonymous" below is its resident memory that no file backs,
which stands for what it allocated; no allocator was counted. "Read from the
disk" is the bytes that the kernel read for it. A run "after requesting
eviction" asks the kernel to drop the file from the page cache first
(`POSIX_FADV_DONTNEED`) and checks only that the call succeeded, not what the
cache then held. Dropping a column's pages (`MADV_DONTNEED`) drops them from
this process's mapping, not from the cache. Step 4's acceptance counts
allocations, which this doesn't replace.

**What was built:**

- **The crates.** `arrow-ipc`, `arrow-array`, `arrow-buffer` and `arrow-schema`,
  pinned at 60.2.0 and without default features, and `memmap2` 0.9.12 and
  `bytes` 1.12.2, in a crate repository of their own, `@arrow_crates`, an
  isolated usage of `crate` as `@sim_crates` is. The change to MODULE.bazel and
  the two lockfiles is kept as a patch for step 2.
- **A plot** (`gen_raw`), laid out as ngspice's binary raw plot: its header,
  then for every point one little-endian float64 for each variable. 810
  variables at 276,600 points, 1,792,368,000 bytes of values: a sine and noise
  in every bit of the mantissa, which zstd and gzip shrink by 5%.
- **The writer** (`writer`), linking `arrow-ipc`, `arrow-array`, `arrow-buffer`
  and `arrow-schema` alone, as the kernel would: it reads the header, then a
  batch's points at a time into one buffer, turns them into a vector for each
  column, which `Float64Array` takes without copying, and writes one record
  batch. A field's metadata holds the vector's kind, the schema's the plot's
  name and the format's version. `writer_none` is the same program writing the
  columns' raw bytes, without Arrow.
- **The mapped reader** (`reader`), the same crates and `memmap2`: it maps the
  file, makes the map the owner of an arrow `Buffer`
  (`Buffer::from_custom_allocation`, so it names no `bytes`), decodes the
  batches with `FileDecoder`, `with_require_alignment(true)`, and reads columns
  one after another. It counts the slices that lie outside the map or off a
  multiple of 64 bytes, and sums every value, so that it touches every page of a
  column. It can decode the columns read alone (the decoder's projection),
  request the file's eviction from the page cache first (`posix_fadvise`), turn
  readahead off (`MADV_RANDOM`) and drop each column's pages after reading it
  (`MADV_DONTNEED`).
- **The layouts** (`scratch/map_dir`): a toy of `solved`. A planner writes a
  directory of requests, each of which names its session's plots, one to three,
  `m0_7_0` among them; a `map_directory` template, with `solved`'s resource set
  and an environment of one thread, declares each session's outputs and runs a
  tool that writes them; a consumer action takes the results directory and reads
  every file in it.

### Does arrow-rs read a mapped file without copying?

Yes. Of every slice of every column read, of the plot written at three batch
sizes, none lay outside the map and none off a multiple of 64 bytes; requiring
the alignment refused no batch; and the values were the plot's (below,
[pyarrow](#can-another-implementation-read-the-file)).

Decoding reads no value. Decoding every batch took the same time with validation
as with it skipped (`with_skip_validation`, unsafe): 0.255 and 0.237 s at 1 MiB
batches, 0.040 and 0.041 s at 8 MiB, 0.012 s at 64 MiB. After requesting
eviction, with readahead off, it read from the disk the batches' metadata and no
more: 71, 8 and 1 MiB. A column's read touches its own pages: with readahead
off, the first column read 8, 3 and 2 MiB more from the disk, its own pages'
size, and each next one about 2 MiB, as neighbours share their edges' pages.

What is resident is another matter. Linux maps, on a fault in a file, up to 64
KiB of the pages around it that the page cache holds, so a column read maps
pages of its neighbours where a batch's slice of it is small. These are the page
cache's pages, not allocations, but resident memory counts them: a reader of
every column has the whole file resident.

### What does writing and reading cost, by batch size?

The plot written at bodies of 1, 8 and 64 MiB, rows rounded down to a multiple
of 8; the 4 columns read are columns 100 to 103, the 752 columns 1 to 752. A
range is of two or three runs.

| Batch body | 1 MiB | 8 MiB | 64 MiB |
| -- | -- | -- | -- |
| Rows a batch, batches | 160, 1,729 | 1,288, 215 | 10,352, 27 |
| File's size, beyond the values' 1,792,368,000 bytes | 1,859,955,090, +3.8% | 1,800,909,090, +0.48% | 1,793,577,090, +0.07% |
| The writer's peak resident memory | 5.5 to 5.8 MiB | 19.3 to 19.8 MiB | 131 to 132 MiB |
| The writer's CPU time (user and system), wall time | 2.0 to 2.8 s, 2.1 to 3.1 s | 1.8 to 2.1 s, 2.1 to 3.6 s | 1.8 to 2.4 s, 2.5 to 5.3 s |
| Decoding every batch's every column: time, anonymous | 0.24 to 0.42 s, 193 MiB | 0.04 to 0.05 s, 24 MiB | 0.01 s, 3 MiB |
| Decoding the 4 columns alone (`reader <file> 100 4 project`, which `read_all.sh` doesn't run): time, anonymous | 0.017 s, 2 MiB | 0.004 s, under 1 MiB | 0.001 s, under 1 MiB |
| A column's own pages, of 2.1 MiB of values | about 8.8 MiB | about 2.9 MiB | about 2.2 MiB |
| Resident growth of the first column read, page cache warm; of each next | 110 MiB; 2 MiB | 16 MiB; 2 MiB | 3 MiB; 2 to 2.5 MiB |
| 4 columns, after requesting eviction: read from the disk, wall time | 432 MiB, 1.9 s | 107 MiB, 0.26 s | 23 MiB, 0.29 s |
| The same, readahead off | 86 MiB, 4.8 s | 18 MiB, 0.70 s | 9 MiB, 1.2 s |
| 752 columns one after another: time, peak resident (anonymous) | 1.5 s, 1,957 MiB (193) | 1.0 s, 1,637 MiB (24) | 1.4 s, 1,596 MiB (3) |
| The same, each column's pages dropped after it | 1,857 MiB | 1,455 MiB | 597 MiB |

- **A batch costs about 40 KB of metadata at 810 columns,** 48 bytes a column: a
  field node and two buffers' records, the validity's empty. Rows that aren't a
  multiple of 8 pad every column's slice to 64 bytes besides: the first files,
  with 161 rows a batch at 1 MiB, were 8.1% larger than the values, where 160
  rows give 3.8%.
- **The writer holds two batches:** the points read and the columns made, and no
  copy of either, as `arrow-ipc` 60.2.0 writes an uncompressed batch's buffers
  straight to the file. Its wall time follows the disk's write-back, not the
  batch: run in the opposite order, 64 MiB took 2.5 s and 1 MiB 3.1 s. Its CPU
  time is about the same at every size.
- **A reader decodes the columns that it reads,** with the decoder's projection:
  decoding all of them takes about 140 bytes a column a batch, by the anonymous
  memory's growth, 193 MiB at 1 MiB batches.
- **The 752 columns' figures are the page cache's.** The machine's cache didn't
  hold the whole file while other builds ran, so those runs read 1.3 to 1.5 GiB
  from the disk. Dropping a column's pages after it bounds what is resident only
  where a batch's slice of a column is larger than the 64 KiB mapped around a
  fault, as at 64 MiB, whose slices are 81 KiB.

**What it decides: batches of 8 MiB of values.** Against 64 MiB, the kernel's
writer holds about 20 MiB where it would hold about 130, for a file 0.48% larger
rather than 0.07%, a column of 215 slices rather than 27, and a read of a few
columns after requesting eviction that reads 4.7 times as many bytes from the
disk through readahead, 107 MiB against 23. Against 1 MiB, a column is eight
times fewer slices, the file is 0.48% larger than its values rather than 3.8%,
and the first column read maps 16 MiB of pages rather than 110. A smaller plot,
or one of fewer columns, is fewer batches, and a plot of some points, and no
more rows than a batch's, is one. Each percentage is what the file has beyond
its values' bytes, over those bytes.

### Are the bytes stable?

Yes. Each batch size written three times, at different paths and in two orders,
gave the same bytes (the 8 MiB file's SHA-256 is `d6490ce0...`). The file's only
text is its vectors' names, kinds, the plot's name, the version and Arrow's
magic: nothing of a time, a host, a path or a thread, and the writer is one
thread. What the writer must pin:

- the options, `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`: the
  alignment, the current format and its metadata version, and with them no
  compression; and no dictionaries, which a float64 column hasn't;
- the rows of a batch, which the format fixes ([The file](#the-file)) and no
  writer chooses by its memory;
- the metadata's order, which arrow-schema 60.2.0's `Metadata` keeps sorted by
  key (*documented*: its source); a version that iterated a hash map would order
  two keys differently from run to run;
- arrow-rs's version, which the crate repository's configuration pins. Step 2's
  test compares two files that the writer writes, a transient's and an AC
  plot's, with copies checked in, and so shows an upgrade that moves those
  files' bytes.

### Can another implementation read the file?

Yes. pyarrow 20.0.0, Arrow's C++ library, was found in another project's conda
environment on the machine and run from there, installing nothing. It opened the
8 MiB file through its memory map: the schema's metadata as written, 215
batches, column 100 bit for bit the raw plot's column, and every batch's slice
of it inside the map. No polars and no DuckDB were found on the machine.

### What would the kernel's closure gain?

The writer links 25 crates of `@arrow_crates` (Bazel's dependencies of the
binary, by `cquery`):

| Crates | Version |
| -- | -- |
| `arrow-array`, `arrow-buffer`, `arrow-cmp`, `arrow-data`, `arrow-ipc`, `arrow-schema`, `arrow-select` | 60.2.0 |
| `ahash` | 0.8.15 |
| `bitflags` | 2.13.2 |
| `bytes` | 1.12.2 |
| `cfg-if` | 1.0.5 |
| `chrono` | 0.4.45 |
| `flatbuffers` | 25.12.19 |
| `getrandom` | 0.4.3 |
| `half` | 2.7.1 |
| `hashbrown` | 0.17.2 |
| `iana-time-zone` | 0.1.65 |
| `libc` | 0.2.191 |
| `libm` | 0.2.16 |
| `num-bigint` | 0.5.1 |
| `num-complex` | 0.4.6 |
| `num-integer` | 0.1.47 |
| `num-traits` | 0.2.19 |
| `once_cell` | 1.21.4 |
| `zerocopy` | 0.8.66 |

Building them runs, besides, seven crates' build scripts and the proc macro
`zerocopy-derive`, with `syn` 2.0.119, `quote` 1.0.47, `proc-macro2` 1.0.107,
`unicode-ident` 1.0.27, `autocfg` 1.5.1, `version_check` 0.9.5, `rustc_version`
0.4.1 and `semver` 1.0.28, which reach the binary only by what they generate.
`ahash` is built with `runtime-rng`, not with the random constants of
`compile-time-rng`.

- **Its size.** The writer is 1,876,312 bytes at `-c opt`, 1,412,952 stripped;
  the same program without Arrow, 469,648 and 362,616. Arrow adds about 1.4 MB
  to this program. The kernel is 708,144 bytes today; what it gains was not
  measured.
- **What `tool_files` lists:** the writer's binary alone, as for the program
  without Arrow. A crate is linked into the binary, so `kernel_closure_test`'s
  lists don't change; the crates enter every solver action's key through the
  kernel's bytes, as prost does.
- **The reader's crates stay out.** `memmap2` is the reader's alone: the
  reader's dependencies are the writer's and it. The decoder is in `arrow-ipc`,
  which both link, but no symbol of `FileDecoder` or `RecordBatchDecoder` is in
  the writer's binary, and 23 are in the reader's. `bytes` is in both, as
  `arrow-buffer` depends on it, and the reader doesn't need it of its own.

Not measured: whether the writer's binary is the same bytes when built twice.

### Which layout does the pinned Bazel accept?

The toy, sandboxed (`linux-sandbox`), with this repository's settings and with
the sweeps proposal's path-mapping lines (`--experimental_output_paths=strip`
and `--modify_execution_info=^(?!ToySimulate$).*$=-supports-path-mapping`). With
them, the template declares `supports-path-mapping` through `map_directory`'s
`execution_requirements` (`template_ctx.run` takes none) and passes every path
as a `File` through `template_ctx.args()`, as that proposal's step 2 does.

| Layout | How the template learns a session's plots | Bazel 9.3.3 |
| -- | -- | -- |
| `<digest>/`, by `declare_subdirectory` |  | fails as the template expands: "'template_ctx' value has no field or method 'declare_subdirectory'" |
| `<digest>/session.binpb`, `<digest>/<name>.arrow`, by `declare_file` | a second input directory: `plots/<digest>/<name>`, an empty file each | builds; the consumer reads them |
| `<digest>.binpb`, `<digest>.<name>.arrow` | the same | builds |
| the same | the request's file name, `<digest>~<name>~<name>.req` | builds |
| `<digest>.session`, one file |  | builds, as today |

For each of the four that build, with path mapping and without, a second build
ran no solver action; a request that came to name one more plot reran its own
action alone; and restored, it was a disk-cache hit. With path mapping the
spawns' paths were `bazel-out/cfg/bin/...`, the session's directory among them.
The second input directory's change reran no other action, as an action's inputs
are its request alone.

One file for a session works as well (`make_session.sh`): a file holding a small
plot and then the 8 MiB one, at offset 42,240, a multiple of 64. The mapped
reader read the second through a slice of the map, aligned and inside it, with
the checksum of its own file; pyarrow read it from a slice of its memory map,
column 100 bit for bit the raw plot's.

`declare_subdirectory` is in no 9.x release. It came in on Bazel's main branch
on 2026-02-05, is in the weekly prerelease of 2026-02-11, and of the release
candidates is first in 10.0.0rc1, of 2026-10-07, to rc4, of 2026-11-19. A change
of 2026-09-24, also in rc1, restricts it to the packages of an allowlist, which
Bazel's own tools define with no packages, "completely restricting external
usage", in its message's words (*documented*: Bazel's source and history; not
tried).

**What it decides:** the first layout, a directory for each session, its files
declared one by one, and the plots' names in a second directory that the merge
tool writes ([Results](#results)).

### Running it

```sh
bazel build -c opt //scratch/arrow_waveforms:gen_raw \
  //scratch/arrow_waveforms:writer //scratch/arrow_waveforms:writer_none \
  //scratch/arrow_waveforms:reader
B=$(bazel info -c opt bazel-bin)/scratch/arrow_waveforms
$B/gen_raw scratch/arrow_waveforms/data/plot.raw 810 276600
scratch/arrow_waveforms/write_all.sh   # three sizes, twice; compares the bytes
scratch/arrow_waveforms/read_all.sh    # the reader's runs of each size
$B/reader <file.arrow> 100 4 project   # the 4 columns, decoded alone
bazel build //scratch/arrow_waveforms:writer_closure  # what tool_files lists
bazel cquery -c opt "kind('rust_library', deps(//scratch/arrow_waveforms:writer))"
python3 -I scratch/arrow_waveforms/independent_read.py <plot.raw> <file.arrow> \
  <session file> 42240 1800909090        # with a Python that has pyarrow
bazel build //scratch/map_dir:subdir     # fails: no declare_subdirectory
scratch/map_dir/check.sh                 # each layout, cached and path-mapped
```

## Steps

Each step lands by itself, leaves every test passing, and revises the decisions
that it changes ([below](#what-it-changes-of-the-decisions)). What Sol's reviews
left to a step, the step's brief carries
([What the steps' briefs carry](#what-the-steps-briefs-carry)).

0. **Prototype, in `scratch/`. Done on 2026-12-03**
   ([The prototype](#the-prototype)): the Arrow crates in a crate repository of
   their own, a writer and a mapped reader of a synthetic plot of 810 columns
   and 276,600 rows, and a toy of the solver's template for each of
   [the results' layouts](#results). It decided that arrow-rs serves, at batches
   of 8 MiB of values, and that a session's results are a directory of files
   that the template declares one by one, the plots' names given by the merge
   tool. Its crates' change to MODULE.bazel and their lockfiles is kept as a
   patch for step 2.
1. **A pool's entries. Landed on 2026-12-03** (#65). In the formats as they
   were, the readings' protobuf with a case more, and with nothing of Arrow. It
   planned every pool again and reran every pool's readings and reports, and no
   simulation. What it changed of [A pool's entries](#a-pools-entries) as first
   written is said there: DC states are grouped too, `same_as` is a case of
   `measured`, and grouping reports nothing. `local_pool.py`, `pool_readings.py`
   and the sweep needed no change, as they pass readings' bytes on or build
   readings whole.
2. **The `waveforms` crates. Landed on 2026-12-03** (#62): `waveforms_write` and
   `waveforms_read` in `ledare/sim/waveforms`, and a crate repository of their
   own, `@arrow_crates`. What the reader requires is checked as it opens a file
   ([The file](#the-file)); the tests hold both crates to `raw_testing.py`'s
   oracle bit for bit on ngspice's own plots, and the bytes of two small files,
   a transient's and an AC plot's, so that an upgrade that moves them is seen.
   Writing a plot of 1,024 columns from its points, the writer held two batches
   of values and about 1.4 KiB a column (its test allows 2 KiB), and 24 bytes a
   batch for the footer. Nothing uses the crates yet, and the kernel's binary is
   the same bytes as before.
3. **Results. Landed on 2026-12-03** (#74). The kernel writes a session's
   protobuf and plots, and every reader of a result reads them
   ([Results, as landed](#results-as-landed)). The readings action still writes
   each period into its readings. It reran every simulation of every block,
   twice in the end ([Decision 6](#decisions-for-the-lead)). It was written on
   the sweeps proposal's step 2 and landed after that proposal had deleted the
   in-process sweep, `stages.py` and `local_pool.py`.
4. **Readings name a result's rows. Landed on 2026-12-03** (#79). `Stored`; the
   reports take the results and read through the map
   ([Readings, as landed](#readings-as-landed)). What it changed is in the keys
   of every pool's readings, the reports of every block's pools, the runner's
   spec checks and, as their programs link what changed, every sign-off plan,
   which wrote the same plans and requests; it is in the key of no simulation
   and no merge.

## What the steps' briefs carry

From Sol's third review, for the implementing steps and their own reviews:

- **Step 1.** Stored entries have dense names for the plan's lookup, and a
  failure keeps the logical `bench/<n>`: `data_of` passes the invocation's name
  into the read-back's error today, so a test fails a stored entry whose name
  differs from its logical one. The stored entries' coverage is held at each
  stage's bind and at the last, and a test binds another logical catalog of the
  same stored names. The merge orders a session's members by their digests, so
  the invocations' names needn't move the solver's requests.
- **Step 1.** `same_as` is resolved in both of the Rust decoder's paths, the
  readings' metadata and the fetch of a device's waveforms, in the channels'
  decoder and in the Python's. The fixtures' generators may keep writing
  readings whole. Fresh readings are resolved before they are recorded and
  compared, the compressed fixture goldens and the framework tests' SHA-256
  baselines among them, so that today's expected values test the resolved
  readings.
- **Step 3.** The operating point reader's values, as its noise totals, are the
  first vector's of a name. The Python that calls the kernel directly
  (`ledare/spec/measurements/testing/testing.py` among it) and what stays of the
  session cache are ported with `kernel.py`.
- **Step 1.** `same_as` is tested against the positions of each field as it is
  written, the voltages' among them, where the DC states' readings come before
  the activities'.
- **Step 4.** The local pool, whose `readings_of` returned readings after it
  removed the directory that they would name, is gone with the in-process sweep,
  so nothing is left to keep for it. The hot carrier check's file stays a
  `HotCarriersReadings` around its pool's readings.

What the reviews of the steps that landed left for later, none of it a fault in
what a pool or a file gives:

- **Of step 1.** The framework's baseline comparator raises a `BufferError`, not
  the `ValueError` meant, of a reading that names itself. The test that a
  check's verdict doesn't depend on a passive corner gives the check one
  condition at a time, so it wouldn't see a check that left out one passive
  corner only where another is present.
- **Of step 2.** `waveforms_dump` left its private directory behind where the
  copy in it couldn't be created; step 3 took that with its own changes there.
- **Of step 3.** On a filesystem that ignores case, a command line written by
  hand can name as its destination a staging name that the kernel would try, in
  another case, `.<pid>-0.WRITING`, where an empty directory of that staging
  name is left of a killed kernel. The kernel before the change to its staging
  names failed there; the kernel as landed passes over the taken name and
  publishes into the empty directory. A directory that isn't empty is refused
  before ngspice runs, as any is. Neither caller of the kernel writes such a
  name, and changing it reruns every simulation.
- **Of step 3.** In an output base that holds nothing yet, a build can fail once
  with "Permission denied" as Bazel fetches a pool's requests, which two actions
  reach under two names, and succeeds as Bazel tries again. It was so before
  this step. Mending it means one artifact that both read, a change to the
  solver's rule, or a fix in Bazel.
- **Of step 4.** The electromigration report's action states 1,024 MB and its
  resident memory peaks at about 2.3 GiB on the buck stage on sky130A, with its
  readings held whole as with them named: it is the meshing's, and was so before
  this proposal. Raising what the action states is a change of its own, as the
  rule that states it takes 512 or 1,024 MB today.
- **Of step 4.** Wording and a test. The electromigration check's bound of one
  period's waveforms is of the periods that name their rows; periods held whole,
  a `Cycled`'s, are kept and integrated together as before, which the pull
  request's account doesn't say apart. The comment on `StoredEntering::regions`
  calls every buffer of the integration the period's length, where the steps'
  have an entry for each interval. The boundary test's header doesn't say that a
  NaN agrees with any NaN, and no test holds that a report accepts either of the
  two time columns that `readings.proto` names, where the plot is of the shape
  that the readings hold, its time column qualifies at their start with its rows
  after the start beginning at their row, and each series that the report reads
  has their first point. The two take a first point of different rows, the
  sample at row 0 of one and at row 1 of the other, so their times alone don't
  make the first points agree.

## Acceptance

- **Step 1.** Every check's readings as the decoders give them, every report and
  every sign-off table are the same bytes as before, on every block of this
  repository, and so are the words of a pool that fails to bind or to read, on
  the fixtures that fail. Every pool's merged requests, of every stage and with
  either models, are the same bytes at the same paths, and a rebuild runs no
  `LedareSimulate` action. A fixture pool of a bench without a PDK passive, at a
  use with several passive corners, stores one entry for them; a bench with one,
  and conditions that differ in their supply, store an entry each; and a plan of
  another catalog is refused.
- **Step 3.** Every measurement's value, every reading and every report that the
  repository's builds give is the same bytes as before; what a reader says of a
  malformed plot, which only fixtures hold, has new words
  ([Results, as landed](#results-as-landed)). The Arrow files hold ngspice's
  values bit for bit, for Op, Dc, Ac, Tran and Noise, signed zeros, infinities
  and NaNs among them, with a plot that repeats a name, the vectors' kinds and
  order, the operating point view's noise totals and a capture that failed. The
  kernel's peak memory on a plot of the prototype's size is within a stated
  bound of its memory on a small one, measured and recorded.
- **Step 4.** Every check's report and sign-off table is the same bytes as
  before, the electromigration and the hot carrier checks' orders and ties among
  them. A pool's readings hold no waveform but a `Cycled`'s, of a plot whose
  rows after a start aren't a range. Of `Stored` readings, the readings action
  allocates no waveform, and what a report allocates of waveforms doesn't grow
  with the periods that it reads, measured by what each allocates, as resident
  memory counts the pages that it maps, and recorded beside the rules' declared
  memory.
- **Steps 2 to 4.** `kernel_closure_test` passes: it holds the kernel's files
  and its runfiles' repositories, which the Arrow crates don't change, as they
  are linked into its binary and enter a solver action's key through the
  binary's bytes. The pinned-bytes test of step 2 passes: it holds the bytes of
  the two files that the writer writes for it, a transient's and an AC plot's,
  which an upgrade can leave the same while it changes the kernel.

## What it changes of the decisions

- [Protobuf for Ledare's own data formats](../../internal/decisions.md): a
  series of numbers that a program reads a part of is an Arrow file, named
  `.arrow`, which a protobuf names; why, and that nothing else is.
- In
  [netlists and simulation](../../internal/decisions/netlists_and_simulation.md):
  "ngspice's raw plots are read ... never by the solver's kernel" (the kernel
  writes plots as Arrow files; the reader stays out of its package; `raw_plot`
  reads ngspice's own files for the tests); "A solver action runs the kernel
  alone, ..." (what the kernel links and writes); "Stale results are removed
  ..." (the results' layout).
- In [sign-off](../../internal/decisions/signoff.md): the readings' decisions (a
  pool stores one entry for the conditions that differ only in a passive corner
  that changes nothing; a check's key is its readings file and, from step 4, the
  results directories that its readings can name); the pool of channels' account
  of its entries.
- `session.proto`'s and `kernel_closure_test`'s accounts of what the kernel
  holds.

## Risks

- **An Arrow upgrade that changes the kernel's executable reruns every
  simulation,** as such an upgrade of prost does today: the executable is in
  every solver action's key. The crate repository's configuration pins Arrow's
  version, so it happens when someone chooses to upgrade. No test compares the
  kernel's executable. `kernel_closure_test` compares the exact paths of the
  kernel's files in this repository and the canonical names of the repositories
  of its other files. The pinned-bytes test compares two files that the writer
  writes with copies checked in, which shows an upgrade that moves those.
- **arrow-rs's mapped reading is its lower-level interface.** At 60.2.0 it
  copies nothing and its validation reads no value (*prototyped*). An upgrade
  could change either, so step 2's tests hold that a column's slices lie in the
  map. The fallback is the next of [Decision 1](#decisions-for-the-lead)'s
  order.
- **The results' layout depends on what the pinned Bazel declares,** and on the
  sweeps proposal's step 2, which rewrites the wiring that declares it. Step 3
  is written on that step, not beside it. The layout rests on `declare_file`
  taking a relative path, which Bazel 9.3.3 documents and step 0 tried; and on
  the plots' names being known before the kernel runs.
- **Mapped pages count as resident memory.** A reader of many columns has much
  of the file resident, which the page cache can take back, as it isn't
  allocated (*prototyped*, by the reader's anonymous memory beside its
  resident). Measured by resident memory, a report's reading looks like an
  allocation; Acceptance measures what each allocates.
- **A group could hold conditions that a check tells apart.** Step 1 groups by
  the passive corner alone, and holds by tests that no hook, check or deck of a
  group reads it. A check that came to have a limit by passive corner would have
  to say so there.
- **A report's key grows at step 4,** from its readings' bytes to its pool's
  results. A report reruns where a result changes that its readings don't name.
- **A reader of many columns reads many batches.** A column is as many slices as
  the plot has batches, 215 for the slice's plot at 8 MiB. Readers that want one
  slice copy the column. Decoding every column of every batch takes about 140
  bytes a column a batch, 24 MiB for that plot, by its anonymous memory, so a
  reader decodes the columns that it reads alone (*prototyped*).
- **A file that is cut short while it is mapped can fault the process.** Bazel's
  outputs don't change once written, which is what opening a file requires of
  its caller ([The file](#the-file)). A file that is already cut short as it is
  opened is refused.

## Decisions for the lead

1. **Arrow, or a file of Ledare's own.** A file of Ledare's own (an index and
   raw little-endian float64 columns) is about a hundred lines, adds nothing to
   the kernel's closure, and its bytes can't move. Arrow adds a library to the
   closure and gives a format that pyarrow, polars and DuckDB open. *Decided on
   2026-12-02:* a format that other tools read, as an agent or a person may want
   to read these files one day. Arrow with arrow-rs, if step 0 shows that the
   mapped reader copies nothing and the closure is the six crates and what they
   need. Step 0 showed both on 2026-12-03: the reader copies nothing, and the
   prototype's writer links `arrow-ipc`, its six, `arrow-cmp`, which
   `arrow-select` needs at 60.2.0, and 17 crates that they need, 25 in all. It
   is about 1.4 MB larger than the same program without Arrow, both unstripped;
   what the kernel itself gains is step 3's to measure
   ([The prototype](#the-prototype)). If arrow-rs doesn't serve, another
   implementation of Arrow's file format, and then another standard format, as
   NumPy's `.npy` (a header and the raw values, one array to a file, which maps
   as well), before a file of Ledare's own.
2. **Readings before results, or results first.** *Decided on 2026-12-03* for
   readings first, and overtaken the same day by Decisions 4 and 7: the readings
   name the results' rows and write no file of their own, so the results come
   first.
3. **A complex value as two columns, or as one column of pairs.** Two columns
   keep every column float64. A column of pairs (a fixed-size list of two) keeps
   ngspice's layout and reads as a complex array. *Decided on 2026-12-03:* two
   columns, for the smaller subset of Arrow.
4. **Readings copy a period, or name the result's rows.** Naming them, the
   readings hold no waveform and the readings action copies nothing. It costs
   that every report takes its pool's results directories as inputs, and so
   reruns when any result in them changes, and that the readings' step waits for
   the results'. *Decided on 2026-12-03:* the readings name the result's rows,
   as step 4. The waveforms that the readings would copy are not a small part of
   the disk: Bazel's caches for Ledare work already take several hundred
   gigabytes on each of the lead's two machines (the lead's account), which many
   users won't have to spare.
5. **Entries that share a simulation: in the readings, or in the pool's plan.**
   In the readings, the reader binds every entry and finds by a key which share
   a period. In the plan, a pool stores one entry for a group of conditions.
   *Decided on 2026-12-03:* in the plan, as step 1
   ([A pool's entries](#a-pools-entries)), which needs a field more in the
   readings' protobuf, no new format and no simulation. After Sol's review the
   groups are those of the passive corner alone, and a report still sees an
   entry for every condition.
6. **Whether step 3 waits for another change that reruns every simulation.**
   *Decided on 2026-12-02:* a rerun for this alone is to be avoided where it can
   be; a target, not a requirement. *On 2026-12-03:* step 3 may take a rerun of
   its own. The sweeps proposal's step 2 reruns every solver session and
   rewrites the same wiring, so step 3 is written on it. That step's rerun ran,
   and it landed, on 2026-12-03, before step 3 was built, so step 3 took a rerun
   of its own, and a second after its review asked for one more change to the
   kernel: 15 and 23 minutes of this machine. Not proposed: an action after the
   kernel's that writes a result's Arrow files from its protobuf, which reruns
   no simulation and holds every result on disk twice.
7. **Whether the readings get waveform files of their own before the results are
   Arrow files.** The readings action would copy each period into three files
   that the pool's checks share, 15.3 GB for the slice (*calculated*), until
   step 4 removes them. *Decided on 2026-12-03:* not built. Nothing is built in
   this proposal to be removed in it unless the proposal's work needs it, and it
   doesn't: step 0 and step 2's tests validate the Arrow writer and reader.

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
  placement. Both leave the pool planning and binding every entry, and the key
  has to hold everything that a reading is computed from. Step 1 removes the
  need where it groups. Entries that share a result for another reason, as a
  bench with fixed sources at two supplies, still each read it.
- **Groups by what a deck reads of a condition.** Two conditions of one deck can
  differ for a check: by their supply, or by the period that the hooks give.

## Left for later

- **ngspice's own memory.** It held 10.5 GB for a 1.79 GB plot (*reported*).
  Whether it can write a plot as it simulates, within a session that a script
  drives, is not looked into.
- **The memory that Bazel is told.** The solver and the readings actions state
  512 MB whatever they read. What each holds of waveforms no longer grows with a
  plot where it did: the kernel converts a plot's values a batch at a time, and
  the readings action copies no waveform of a `Stored`. The readings action
  still reads a plot whole where it falls back to a `Cycled`, and keeps the DC
  states' sequences and what it notes of each entry. It peaked at 12 MB over
  this repository's 282 pools, none of which wrote a `Cycled`
  ([Readings, as landed](#readings-as-landed)), so its stated figure can be a
  measured one for pools as these. The solver's action runs ngspice too, whose
  memory is the item above. The electromigration report states less than it
  takes ([What the steps' briefs carry](#what-the-steps-briefs-carry)).
- **Wider groups.** Conditions that differ in more than a passive corner, where
  the hooks' output, the period, the placement, the read-back and every check's
  limits are shown to be the same.
- **A report that computes once for a group,** a check at a time.
- **Other pools.** Whether the spec's pools and the symmetry calibration plan
  conditions that their decks can't tell apart is not looked into.
