<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a block's exceptions in a file of their own

Status: built, steps 1 to 6; every block, variant, fixture and framework test
that lists exceptions reads them from a textproto file (targets with no
exceptions omit the file), legacy BUILD attributes and entry-generating helpers
are removed, and the sign-off table rates guideline findings Not followed.

1. **The format**: `ledare/exceptions.proto` (`ledare.Exceptions`,
   `CheckExceptions`, `GuidelineDeclines`), `ledare/exceptions.py` validator
   with line-numbered errors and item-form validators ported from `listing.bzl`
   (held in parity with `CHECKS`), and `ledare/exceptions_extract.py` (later
   ported to Rust in `ledare/exceptions/`).
2. **The build**: `exceptions` and `unfinished` on `ledare_block` and
   `ledare_variant`, the `name_exceptions` extraction action writing one binary
   per process and check (plus deck guidelines and children's
   `electromigration_opt_out`), `listing.py` reading extracted files, and the
   StrongARM and its variant ported as the proof of concept.
3. **The blocks**: all remaining blocks and variants ported with rendered
   sign-off and qualification tables byte-identical to before step 2.
4. **Fixtures and framework tests**: all `ledare/tests/` fixtures and
   `framework_tests/` ported.
5. **Deletions and documents**: `known_violations`, `guideline_declines`,
   `unchecked`, legacy `--known`/`--unchecked`/`--guideline-decline` flags,
   Starlark listing validators and their tests, and `blocks/hot_carriers.bzl`,
   `butted_taps.bzl`, `source_taps.bzl` and `voltages.bzl`'s `excursions`
   removed; guides and decisions updated.
6. **Not followed**: `table.py` rates every Guidelines-part finding (declined
   and undeclined) `Not followed` and counts it in Guidelines headings while
   preserving `(N against Ledare's estimate(s))`, keeping `Not OK` for Rules
   alone; guides and decisions updated.

Open questions took the proposal's defaults: undeclined guideline findings are
rated `Not followed` so `Not OK` counts broken rules alone; the names are
`<block>_exceptions.txtpb`, `ledare.Exceptions` and `exceptions =`; shared
reasons are written out in each block's file; `at_most` is kept for
`redundant_cuts` and `u_shaped_diffusion` counts; and extraction writes one
small binary per process and check.

## Why

- **Half of the blocks' BUILD files is exceptions.** What a block lists for its
  checks, `known_violations`, `guideline_declines` and `unchecked`, with the
  constants that feed them, is about 2,760 of the 7,700 lines of the 18 blocks'
  `BUILD.bazel` files, and half of their bytes (a script's count of 2026-11-22,
  which follows the constants that the attributes read). The StrongARM's is 525
  of 1,050 lines, the DAC and comparator's 330 of 384. A BUILD file says which
  targets a block has; someone new to Ledare opens one to find that, and reads
  paragraphs about single cuts.
- **The reasons are far from what they excuse, or repeated.** A dict goes from
  an item to its reason, so one reason that covers six items is written six
  times, or is a constant a hundred lines above its use. The StrongARM's
  redundant cuts on gf180mcuD are 19 items with 6 reasons; its BUILD file writes
  one of them, 417 characters, twelve times, for six items of each of its two
  targets.
- **The BUILD files compute.** A block's entries pass through
  `far_sources(unbutted(with_least_lengths(...)))`, dict comprehensions by PDK,
  and a split of one table into rules and guidelines by an item's suffix. Each
  is small, and together they are a program that a reader runs in their head to
  learn what a target lists.
- **A parent copies its children's reasons.** The DAC and comparator's BUILD
  file repeats the StrongARM's reasons under `XC/`, character for character.
  This proposal doesn't remove that ([Left for later](#left-for-later)), but a
  file of data is where a later step could.

## The aim

A block's exceptions are a textproto file beside its other files, which its
BUILD file names in one line:

```starlark
ledare_block(
    name = "strongarm",
    exceptions = "strongarm_exceptions.txtpb",
    ...
)
```

- **An entry is a reason and the items that it covers.** It opens with its
  check, its PDK and, where only some targets have it, its targets; then the
  reason; then each item with its `at_most`. A reason is written once.
- **Nothing in the file is computed.** It has no names, no conditions and no
  formulas: what a target lists on a PDK is the entries whose `pdk` and `target`
  name it, or name none.
- **What a check accepts doesn't change.** A port lists, for every target on
  every PDK, the items, the limits and the reasons that it lists today, so every
  test's verdict and every rendered table is the same.
- **An edit of a reason reruns what it reruns today:** the tests that read that
  check, and the tables.

## Scope

- **The format:** the file, its message and what is refused of it.
- **The build:** the `exceptions` attribute of `ledare_block` and
  `ledare_variant`, the step that checks the file and extracts each check's
  part, and the tests and tables that read it.
- **The port:** the blocks' 27 declarations of a block or a variant, the
  fixtures of 13 packages of `ledare/tests`, and `framework_tests`.
- **What is deleted:** the three attributes, the lines of arguments that carry
  them, the checks of them that run when a BUILD file loads, and the blocks'
  `.bzl` files that only make entries.

It doesn't move `unsimulated`, `declined_estimates`, `estimate_overrides` or
`transient_figures` ([What stays in BUILD](#what-stays-in-build)), nor the `why`
of a statement in a stick diagram or a drawn schematic, or of a parameter such
as `no_matched_enclosures`: those say what is drawn or what the circuit is, and
the reason belongs beside the statement.

## What the code has today

- **Three attributes** of `ledare_block` and `ledare_variant`, each the target's
  own: `known_violations`, by PDK, check and item, an entry of `why` and, where
  the check holds a figure, `at_most`; `guideline_declines`, the same for the
  items whose basis is a guideline, and, by a package deck's guideline ID, its
  outputs with their exact counts
  (`{"DFM.2": {"outputs": {"DFM.2_Metal3": 2}, "why": ...}}`, which the folded
  cascode alone has today); and `unchecked`, by check, the same on every PDK
  ([decisions/verification.md](../../internal/decisions/verification.md#reports-and-their-tests),
  "A check's accepted shortfalls are entries of `known_violations`, ...").
- **`at_most` means two things.** Of a check that holds a PDK's figure it is the
  worst ratio that the block accepts, above 1; of `redundant_cuts` and
  `u_shaped_diffusion` it is the exact count of what the item names (`_COUNTED`
  in [listing.bzl](../../../ledare/listing.bzl)).
- **Rules and guidelines are kept apart by the author.** `is_guideline_item`
  says which an item is, from `GUIDELINE_CHECKS` and `GUIDELINE_MATCHING_RULES`,
  and loading fails on an item in the wrong attribute. The matching check has
  both kinds, so a block splits its matching table in two.
- **When a BUILD file loads,** the macros check the attributes' form
  (`check_listing`, `check_guideline_listings`: 29 checks in `CHECKS`, each with
  a function for its items' form) and compute what marks the target unfinished
  (`unfinished`), which decides whether `name` is the block or a target that
  fails to build, and the library's visibility (`_library` in
  [ledare.bzl](../../../ledare/ledare.bzl)). Nothing else reads them then.
- **At analysis,** eight rules write the entries into their tests' files of
  arguments, each test getting the lines of the checks that it reads:
  `--known=<check>|<item>|<at_most>|<why>`, `--unchecked=<check>|<why>`,
  `--known-child=<target>|...` for a parent's children's, and
  `--guideline-decline=<ID>|<output=count,...>|<why>`. The rules are DRC's, the
  symmetry's, the matching's, each pool check's, the sign-off checks', the spec
  check's after layout, the children's and the sign-off table's. No rule
  branches on an entry, and no action reads one: only tests and the tables do.
- **listing.py**, the crate [listing.rs](../../../ledare/listing.rs) since
  layout_in_rust.md's step 16i-15k, parses those lines into
  `Entry(why, at_most)` by check and item, for the tests' judges.
- **Four `.bzl` files in `blocks`** make entries from a block's shorter tables:
  `hot_carriers.bzl` (a standard reason for each item without one of its own),
  `butted_taps.bzl` and `source_taps.bzl` (which add a check's entries on
  gf180mcuD, the second appending a sentence to each reason), and
  `voltages.bzl`'s `excursions` (a reason by PDK and cause, with the stimulus's,
  for the five switching blocks). `voltages.bzl` also holds
  `LOGIC_TRANSIENT_FIGURES`, which isn't an exception.
- **A sweep reads none of it** ([sweeps.md](../../sweeps.md)).

## The file

A file is for the targets that it names, a block and its variants in one
package, or one target:

```textproto
# proto-file: ledare/exceptions.proto
# proto-message: ledare.Exceptions

target: "strongarm"
target: "strongarm_four_tracks"

guideline_decline {
  check: "redundant_cuts"
  pdk: "gf180mcuD"
  why:
    "second cuts on the outputs' vias, measured on the stick diagram's "
    "cells, make the cell 335.4 um^2 rather than 314.0 um^2, and the four "
    "tracks' 345.75 um^2, past the 345 um^2 that the use allows"
  item { name: "outn: contact" at_most: 4 }
  item { name: "outn: via1" at_most: 6 }
  item { name: "outn: via2" at_most: 6 target: "strongarm" }
  item { name: "outn: via2" at_most: 8 target: "strongarm_four_tracks" }
  item { name: "outp: contact" at_most: 4 }
  item { name: "outp: via1" at_most: 6 }
  item { name: "outp: via2" at_most: 6 target: "strongarm" }
  item { name: "outp: via2" at_most: 8 target: "strongarm_four_tracks" }
}

known_violation {
  check: "matching"
  why: "a single finger each side of the axis can't be interdigitated"
  item { name: "M3/M4: interdigitation" }
  item { name: "M5/M6: interdigitation" }
}

guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why:
    "ibias's two m3 columns either side of the axis, one net's, stand at "
    "the least space, their neighbours at the relaxed space leaving no room "
    "to widen either"
  output { name: "DFM.2_Metal3" count: 2 }
}

unchecked {
  check: "drops"
  why:
    "a clocked comparator has no DC operating point, so its spec refuses DC "
    "states (the symmetry test's pairs still compare the members' "
    "resistances as mirror images)"
}
```

(The third entry is the folded cascode's, shown here for its form.)

- **`target`, at the top,** names each target that reads the file. A target that
  names the file must be among them, and so must every `target` of an entry or
  an item, so that a misspelt one is refused, never an entry that nothing reads.
- **`known_violation`** is a rule's shortfall that the block accepts, and
  **`guideline_decline`** a guideline's finding, as the two attributes are
  today: the two stay apart, as a reviewer must see which a Not OK is
  ([decisions/verification.md](../../internal/decisions/verification.md#the-sign-off-table),
  whose entry rejects "one mixed list"). An item in the wrong one is refused, as
  today, so the author still says which; what goes is the splitting of a table
  in Starlark.
- **`check`** is a key of `CHECKS`. A `guideline_decline` may name a package
  deck's `guideline` by its ID in place of a check, and then states `output`s,
  each with its exact `count`, in place of items.
- **`pdk`,** repeated, is the processes that the entry is for; none means each
  of the target's. `unchecked` takes none, as it is the same on every PDK.
- **`target`,** repeated, on an entry or an item, is the targets that it is for;
  none means each that the file names. An item's narrows its entry's.
- **`why`** is the reason, once. It may hold any character: the bans on `|` in
  an item and on a line break in a reason go, as nothing is a line of arguments
  any more.
- **`item`** is a shortfall as its check's failure names it, which an author
  copies from the failure, with `at_most` exactly where the check takes one, the
  ratio or the count as today.
- **Order is the author's.** The file isn't sorted: entries stand where a reader
  looks for them, by check, with comments between them.

What a target lists on a PDK is every item of the entries that are for both.
Listing an item twice for one target, PDK and check is refused, as is an entry
that is for no target or no PDK of its targets. The checks stay strict both
ways: a shortfall that isn't listed, a listed one beyond its `at_most` or that
no longer falls short, and an entry that names nothing measured each fail the
check's test, on every PDK that the entry is for.

## The build

- **`exceptions`,** on `ledare_block` and `ledare_variant`, is the label of the
  target's file. A variant states its own, as it states its own attributes
  today; where it is its block's file, the file names both. A target that lists
  nothing names no file.
- **One action a target checks the file and extracts each check's part,**
  `name_exceptions`, as a PDK's estimates are extracted
  ([decisions/pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md), "A
  program reads the part of a PDK's file that it needs, ..."). It writes, for
  each of the target's processes and each check of `CHECKS`, a binary file of
  that check's entries there, an item's name, its `at_most` and its reason, and
  whether the target states it unchecked, and one more for a process's deck
  guidelines. So an edit of a matching reason changes the matching's file alone,
  and reruns the matching test and the tables, as an edit of the attribute does
  today.
- **The action refuses what loading refuses today:** a check that `CHECKS`
  doesn't have, an item out of its check's form, an entry without a reason,
  `at_most` where its check takes none or its absence where it does, a check of
  a layout in a block without one, a check both listed and unchecked, a rule's
  item among the guidelines or a guideline's among the rules. It names the
  file's line. Its program contains no test's judging code and no check's
  measuring code, and no other action's program contains it.
- **`CHECKS` stays in listing.bzl,** each check's key and flags, as the rules
  read them to make the tests; so do `GUIDELINE_CHECKS` and
  `GUIDELINE_MATCHING_RULES`. The action gets them as arguments. The functions
  for the items' forms move to Python with their tests, and a test holds that
  Python has a form for each key of `CHECKS` and no other.
- **A test gets its checks' files** in its arguments, `--listed=<check>|<file>`,
  and a parent's pool tests their children's, `--listed-child=<target>|...`, in
  place of the lines. `listing.py` reads the files into the `Entry` that the
  judges take today, so no judge changes.
- **LedareBlockInfo** carries the files, by process and check, in place of the
  three dicts, and a child's struct in its parent's carries the child's.

## What stays in BUILD

- **`unfinished`, a new attribute: the processes on which the target lists what
  a foundry or its use rejects.** Whether `name` is the block or a target that
  fails to build, and who may see its library, is decided when the BUILD file
  loads, from the entries of the checks whose `unfinished` is set (`drc`,
  `antenna`, `tap_distance`, `device_sizes`, `postlayout`). Starlark can't read
  a file then. So the BUILD file says it, `unfinished = ["gf180mcuD"]`, and the
  action that checks the file fails unless those are exactly the processes where
  the file lists such a check. It is a fact of the build's graph, as `spec` and
  `unsimulated`, the two other things that mark a target unfinished, are stated
  there already. The folded cascode is the one block that needs it today. The
  message with which `name` fails names the file in place of the entries.
- **`unsimulated`, `declined_estimates`, `estimate_overrides` and
  `transient_figures`.** They aren't a check's listing: what they say reaches
  the spec checks' planning and actions, without their reasons, so that an edit
  of a reason reruns no action ([decisions.md](../../internal/decisions.md), "A
  check's reports are build outputs, ..."). They are short, about 18 lines over
  all the blocks. They could follow, with an extraction that leaves the reasons
  out ([Left for later](#left-for-later)).

## The ratings' words

The sign-off table rates a line OK, Not OK, Unchecked or Unsupported, in two
parts, Rules and Guidelines, each with its heading's counts. Not OK is today
both a broken rule and a guideline's finding that the block declines with a
reason, so "2 Not OK" under a block's guidelines reads as hard as it does under
its rules. The user's decision 4 keeps Not OK for a broken rule and rates a
guideline's finding Not followed: "gf180mcuD guidelines: 12 OK, 3 Not followed".

It is in this proposal because the file's two kinds of entry are the same two
things, and their names should agree with the table's words: a Not followed line
is a `guideline_decline`, the block declining to follow it, and a Not OK one
that the block accepts a `known_violation`. It is a step of its own, the last,
because the port is checked by the tables staying the same, which a new word in
them would end:

- **In the Guidelines part,** a line whose check found something is Not
  followed, and the part's heading counts it so. Nothing else of a line changes:
  its result still says what the block accepts and why.
- **A finding that the block hasn't declined is Not followed too,** although its
  test fails, so that Not OK counts rules alone; its result says that nothing
  declines it. This was the proposal's default, adopted as built
  ([Open questions](#open-questions)).
- **In the Rules part,** nothing changes: Not OK is a rule that the block's
  check found broken, whether the block lists it or not.
- **table.py** (ledare/signoff/table.py, since replaced by the crate
  [signoff_table](../../../ledare/signoff/table/lib.rs)) states each rating's
  word once (`NOT_OK`); it gains one, and a line takes it by the part that it is
  in, which the table knows already.

## Porting

A port changes no entry, and a tool makes it:

- **The files are generated from what the build writes today.** Each target's
  sign-off table's file of arguments holds every entry that the target lists on
  each PDK as it reaches the tests, after the helpers and the comprehensions
  have run. A script in `scratch/` reads them and writes the file: one entry for
  each check and reason, its PDKs and targets where they share the items, a
  `target` on the items whose `at_most` differs, and rules apart from guidelines
  by `is_guideline_item`.
- **The author then orders it,** and moves the comments that say something from
  the BUILD file's constants to the entries.
- **The check is the tables.** `bazel run //blocks:tables` before and after
  renders every block's and variant's sign-off table; a port leaves them
  byte-identical, and every test's verdict as it was.
- **The shared reasons are written out.** What `excursions` composes, a cause's
  reason and its stimulus's, about 700 to 900 characters, becomes each switching
  block's own text, as does the hot carriers' standard reason and the sentence
  that `source_taps.bzl` appends. They may drift between blocks afterwards
  ([Open questions](#open-questions)).

## Steps

1. **The format.** `exceptions.proto`; the Python that reads a file and says
   what is wrong with it, with the items' forms ported from listing.bzl and its
   tests ported with them; the extraction's program. Done when a fixture of
   Ledare's own, with each kind of entry, extracts, and each refusal of
   `listing_problems` and `check_guideline_listings` has its case.

2. **The build.** `exceptions` and `unfinished` on both macros, beside the three
   attributes, never both on one target; `name_exceptions`; the eight rules and
   `listing.py` reading files where the target names one; LedareBlockInfo and
   the children's structs. Done when one block, the StrongARM with its variant,
   builds from its file with its tables unchanged.

3. **The blocks,** by the porting tool, a few packages a merge request. Done
   when no BUILD file under `blocks` states one of the three attributes and the
   tables of every block and variant are as they were at the commit before step
   2\.

4. **Ledare's fixtures and `framework_tests`.** Done when no BUILD file states
   one of the three attributes.

5. **The deletions and the documents.** The three attributes, the lines of
   arguments, `check_listing` and `check_guideline_listings` and their Starlark
   tests, `blocks/hot_carriers.bzl`, `butted_taps.bzl`, `source_taps.bzl` and
   `voltages.bzl`'s `excursions` with its test; the guides and the decisions
   ([below](#what-it-changes-of-the-decisions)).

6. **Not followed.** The table rates a guideline's finding Not followed, its
   headings count it, and the guides and the decisions say it. Done when every
   block's and variant's table differs from step 5's in that word and its counts
   alone.

Steps 3 and 4 don't depend on each other. Step 6 depends on none of the others'
code, only on the file's names agreeing with its word, which step 1 settles; it
is last so that steps 2 to 5 are checked against unchanged tables.

## Acceptance

- Through step 5, every block's and variant's rendered sign-off table is
  byte-identical to its table at the commit before step 2, and its qualification
  table too. Step 6 changes Not OK to Not followed in their Guidelines parts,
  with the headings' counts, and nothing else.
- No BUILD file states `known_violations`, `guideline_declines` or `unchecked`,
  and no `.bzl` file under `blocks` makes entries.
- An edit of one entry's reason reruns that target's extraction, the tests that
  read that check and the tables, and no check's action: an execution log of
  such an edit shows it.
- A malformed file fails its target's tests' build with the file's line.

## What it changes of the decisions

- **[decisions.md](../../internal/decisions.md), "A check's accepted shortfalls
  are entries of `known_violations`, ...",** and its full entry in
  [verification.md](../../internal/decisions/verification.md#reports-and-their-tests):
  the entries are a file's, and what loading refused the action refuses. One
  mechanism for every check, the item as the failure names it, strictness both
  ways and `CHECKS` stay. This was the user's decision 1 of
  [signoff.md](signoff.md), which their decision of 2026-11-22 replaces.
- **decisions.md, "The hooks that a check reads are declared, ...":** "A block
  opts out of a check by naming it, with a reason, in its BUILD.bazel" becomes
  "in its exceptions file".
- **verification.md, "A block that lists what a foundry or its use rejects is
  unfinished, ...",** and
  [blocks.md](../../internal/decisions/blocks.md#all-blocks), "`ledare_block`
  states a block's loading-time facts, ...": the BUILD file states `unfinished`,
  which the file is held to.
- **blocks.md, "A .bzl file of blocks' values holds data and simple composition,
  ...":** its sentence on a file of reasons that several blocks share goes, with
  those files.
- **verification.md, "A switching block lists each node that its activities kick
  past a rail, ...",** and the hot carrier check's, the butted taps' and the
  source's distance's entries: each block writes its reasons, where a `.bzl`
  file gave them.
- **verification.md, "A line of the sign-off table is rated OK, Not OK,
  Unchecked or Unsupported, ...":** a guideline's finding that the block
  declines is Not followed (step 6), and the headings count it.
- **verification.md, the sign-off table's entries:** they name
  `guideline_declines` as a BUILD attribute; the two kinds stay apart, in the
  file.
- **The guides:** [writing_a_block.md](../../writing_a_block.md), "BUILD", and
  what [layout.md](../../layout.md), [stick_format.md](../../stick_format.md),
  [lowering.md](../../lowering.md),
  [procedural_layouts.md](../../procedural_layouts.md) and
  [sweeps.md](../../sweeps.md) say of the attributes. AGENTS.md's "Scratch code"
  names `known_postlayout_failures`, an attribute that is gone already; it
  should name `unfinished`.

## Risks

- **A wrong file fails later than a wrong BUILD file.** Loading fails before
  anything builds; an action fails when something that needs it is built. Every
  test of a check reads the action's output, so `bazel test` of the target fails
  alike, but a `bazel query` of the package succeeds.
- **`unfinished` is said twice,** in the BUILD file and by the file's entries.
  The action holds them equal, both ways.
- **Long reasons in textproto are quoted fragments,** broken by hand at 80
  columns. The repository's formatter for `.txtpb` is clang-format; whether it
  breaks a long string itself, and keeps a `why:` with its first fragment as the
  example above writes it, is to be tried in step 1. If it reflows badly, the
  example's form changes, not the model.
- **Step 2 carries two forms,** the attributes and the file, until step 5. No
  target may state both, and the steps between are mechanical.
- **Many small outputs.** A target's action writes a file for each process and
  check, about 60, most of them empty. They are a few bytes each, and their
  count is known when the BUILD file loads.

## Open questions

When proposed, the first three were left for the user to decide; as built, all
five took the proposal's defaults (summarized in the status block above).

- **What a guideline's finding that the block hasn't declined is rated.** Its
  test fails. The proposal rates it Not followed, as a declined one, so that Not
  OK counts rules alone; the other way is Not OK, as the build is red.

- **The names.** "Exceptions" is the user's word, and [signoff.md](signoff.md)'s
  ("Exceptions and opt-outs"); the code's is "listing". The proposal writes
  `<block>_exceptions.txtpb`, `ledare.Exceptions` and `exceptions =`.

- **Whether the shared reasons may be copies.** The proposal writes each
  switching block's voltage reasons out, so that the port changes no table. The
  other way is to keep one text for all blocks, which needs something that this
  format hasn't: a reason by reference, or the standard part of the reason given
  by the check's report and only the block's own part, its stimulus, by the
  file.

- **`at_most` for an exact count.** `redundant_cuts` and `u_shaped_diffusion`
  pin a count under a name that says a bound. A field of its own, `count`, as a
  deck guideline's outputs have, would say it; the port keeps `at_most`, as the
  tests' failures print it.

- **A file for each check's part, or for each test's.** Each check's is simpler
  to state and makes more files; each test's makes about a dozen a process.

## Not chosen

- **A `.bzl` file a block, loaded by its BUILD file,** with helpers for a reason
  and its items (`because`, `listed`) and the attributes spread into the macro's
  call. It needs no change to Ledare and keeps the loading-time checks. The user
  judged it a creative way of writing a BUILD file that someone else wouldn't
  pick up, and its file hard to read (2026-11-22).
- **A Starlark script that a host evaluates,** as a schematic's or a layout's.
  Those are programs because their content is one; a list of reasons isn't, and
  the comprehensions and helpers that make the `.bzl` file hard to read would
  come with it.
- **A file in Python's syntax, as a stick diagram or a spec,** with a word for
  each check, `when =` and reasons in triple quotes. Long reasons read better in
  it, and an entry could take the diagram's own conditions. It needs a reader, a
  printer, a formatter and checks of its own, about thirty words to learn, and a
  reader has to evaluate `8 if four_tracks else 6` to know what a target lists.
  The user compared mocks of both and didn't find it easier to read
  (2026-11-22). It can come later over the same message, as the format of specs
  is a syntax over format.proto.
- **One list of rules and guidelines, which Ledare sorts,** as it knows which an
  item is. verification.md rejected it for the attributes, and its reason holds
  for a file: a reviewer reads which a Not OK is where it is written.
- **A file for each target.** A variant shares most of its block's entries; the
  StrongARM's four tracks differ in four limits and four items.
- **Entries by a parameter's value** (`output_crossing`) in place of a target. A
  target is what a check judges and what the tables are of.
- **The whole compiled file to every test.** An edit of any reason would rerun
  every test of the target that reads an exception, about ten a process, where
  it reruns one or two today.
- **`unfinished` found by an action,** so that the BUILD file needn't say it.
  The target's name and its library's visibility are fixed when the BUILD file
  loads.

## Left for later

- **A parent's copies of its children's reasons,** as the DAC and comparator's
  of the StrongARM's. A parent's file could say that it accepts what a child's
  file accepts there, by the child's instance.
- **The four attributes that stay,** in the same file, with an extraction that
  gives the planning their names and values without their reasons.
- **Reasons beside drawing statements** that a check's entry repeats: a
  diagram's `single_cuts` states the nets, and the file's `redundant_cuts`
  entries the reasons and counts.
- **A nicer syntax or an editor** over the same message.

## The user's decisions

Of 2026-11-22, in the discussion that this proposal is written from:

1. A block's exceptions leave its BUILD file for a place of their own: the
   volume of them in files that are about something else is unpleasant for
   someone new to the framework.
2. Not a `.bzl` file that the BUILD file loads: moving them there helps, but
   "this is a very creative way of writing a BUILD.bazel file that I do not
   think someone else would pick up naturally", and the file was hard to read.
3. Textproto, not a syntax of the stick diagrams' family: shown mocks of the
   same entries in both, "I'm actually not sure I think the custom syntax is
   easier to read even".
4. The sign-off table's Not OK is for a broken rule; a guideline's finding gets
   a different, softer word, so that it is clear what the Not OK number counts.
   The change is folded into this proposal. It replaces, for the guidelines,
   their decision 9 of [signoff.md](signoff.md), of 2026-10-30.
5. The word is "Not followed". "Violations" was their first thought, which they
   weren't sure of: a violation is the usual word for a broken DRC rule, so it
   reads harder than Not OK, and `known_violations` is the rules' name already.
   "Declined" is wrong of a finding that the block hasn't declined, and
   "Deviation" vaguer.

Everything else here is the proposal's, and theirs to change.
