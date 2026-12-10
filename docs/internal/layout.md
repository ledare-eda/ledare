<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layout internals

Internal reference for working on Ledare's layout engine, golden suites, and PDK
definitions. User-facing layout documentation is in [layout.md](../layout.md).

## Internal drawing architecture and Rust tests

The drawing program (`ledare/layout/draw/`) places rows (`ledare/layout/rows/`),
lowers the routing IR (`ledare/layout/routing/lowering/program:lower`), and runs
`finish` checks. Block code never calls these directly: block code imports no
routing package ([decisions/blocks.md](decisions/blocks.md#all-blocks)), and a
block's layout is always a stick diagram or procedural layout drawn by the
framework's build actions.

Unit and integration tests of row placement, lowering, child placement, and
`finish` checks live in `ledare/layout/draw/`. They build `Declarations`,
`Geometry`, `Placement`, `Shape`, and `Pin` records directly (`cell.proto`,
`placement.proto`) and run `draw_rows`, `draw_lowering`, and `draw_finishing`.

## Profiling a layout

A layout is drawn by the drawing program, `//ledare/layout/draw:draw`, a Rust
program, so profile it as one, with `perf record` on the drawing action's
command line, which `bazel aquery` prints. On a cached build too: the layout's
inputs fetched into the execution root, the program built optimized with its
runfiles, and the action's outputs, which are Bazel's and read-only, moved to a
directory of their own:

```sh
layout=//blocks/inverter:inverter_gf180mcuD_layout
bazel build --remote_download_outputs=all "$layout"
bazel build --build_runfile_links //ledare/layout/draw:draw
program="$(bazel info bazel-bin)/ledare/layout/draw/draw"
out="$(mktemp -d)"
bazel aquery --output=jsonproto "mnemonic(\"LedareLayout\", $layout)" | python3 -c '
import json, sys
writes = ("--gds", "--cells", "--drawing", "--drawn-circuit", "--circuit",
          "--choices", "--drawn", "--lowered-rows")
for word in json.load(sys.stdin)["actions"][0]["arguments"][1:]:
    flag, _, value = word.partition("=")
    print(f"{flag}={sys.argv[1]}/{value.rsplit(chr(47), 1)[-1]}" if flag in writes else word)
' "$out" > "$out/arguments"
cd "$(bazel info execution_root)"
xargs -d '\n' -a "$out/arguments" \
  perf record --call-graph dwarf -o "$out/perf.data" -- "$program"
perf report -i "$out/perf.data"
```

`perf` unwinds the stacks by their DWARF records (`--call-graph dwarf`), as an
optimized build may leave out the frame pointers that `-g` alone follows. It
records a user's process only where `kernel.perf_event_paranoid` is 2 or less
(`sudo sysctl kernel.perf_event_paranoid=1`). Each solve of the lowering runs in
a process of its own, the lowering's program, which `perf` follows as a child. A
subcell's drawing is an action of its level's (`LedareSubcellsLevel<k>`), whose
command line an execution log holds. The cProfile target that profiled the
Python drawing, `<name>_<pdk>_profile`, went with it
([proposals/done/layout_in_rust.md](../proposals/done/layout_in_rust.md), step
7).

## Internal golden suites and repo block updates

Layout goldens are opt-in on `ledare_block` and `ledare_variant` for downstream
projects (`layout_golden = "<path>"`). Within this repository, every layout
block and variant in the block packages under `blocks/` explicitly sets
`layout_golden` (enforced by
`//framework_tests/private:blocks_layout_goldens_test`), so framework changes
keep regression coverage over the real blocks (documented in
[layout.md, Changing what layout code draws](../layout.md#changing-what-layout-code-draws)).
In addition to each block's own golden, this repository maintains
framework-level layout baselines:

- `framework_tests/private/golden/<layout>_size_variants_golden.txtpb`, checked
  by `//framework_tests/private:<layout>_size_variants_golden`: the blocks'
  diagrams that pictures drew before them and the double tail's procedural
  layout at sizes that no block or variant declares, each `ledare.MosfetSize`
  field of the parameters with one more finger, twice the fingers, each half as
  wide, or twice the length (`layout_golden_test`'s `changes`; see
  `ledare/layout/block_golden.py`). They are Ledare's tests: what a change to
  Ledare draws at other sizes, and how far a diagram draws beyond its block's
  ([decisions/layout_library.md](decisions/layout_library.md), "The
  stick-diagram and procedural layouts' size variants are Ledare's tests, of
  three changes"). `bazel test //ledare/...` doesn't run them: after a change to
  Ledare, run `bazel test //framework_tests/...` too.
- The layout package's tests' layouts aren't pinned: those of
  `rows_check_test.py`, `hierarchy_test.py` and `check_test.py`, and the
  resistors, capacitors and via stacks of `passives_test.py`,
  `passives_check_test.py` and `primitives_test.py`. A change meant to draw the
  same compares what those draw before and after it, as well as running the
  golden tests ([decisions/layout_library.md](decisions/layout_library.md),
  "Pinning the layout test cases", under Deferred).
- The stick cases have baselines under `ledare/layout/stick/cases`, a family a
  file: capacitors, crossings, dummies, dummy switches, frames, landings,
  resistors, rings and widths. The ordinary `golden_update` command finds them
  along with the blocks and size variants.
- An expensive golden test of size variants sets `layout_golden_test`'s
  `shard_count`. Bazel distributes the ordered entries round-robin, and each
  shard draws only its own, checking them against its share of the golden file's
  entries in order. A failed shard writes its partial golden file, named with
  `.shard_<i>_of_<n>` before `.txtpb`, under
  `bazel-testlogs/<package>/<test>/shard_<i>_of_<n>/test.outputs/`.
  `bazel run <test> -- --update` and `--dump` draw every entry, and `bazel run`
  refuses a sharded test without `--test_sharding_strategy=disabled`, which
  `golden_update` passes.
- This repository configures `golden_spdx` with the shared notices in
  `//tools/lint`.
- When updating a golden in this repository's `blocks/` changes an entry's
  `bbox`, also update the size that the block's README gives and its area in the
  table of [blocks/README.md](../../blocks/README.md#area-and-power), as nothing
  checks them (the block's spec checks the cell against its area limit, which
  stays where it was set). The capacitor array's width is also the column of the
  comparators and the preamplifier above it (`column_width` of `SAR_ADC` in
  `blocks/cdac/requirements/sar_adc.bzl`, which their specs hold them to at
  most): the array's spec fails a cell narrower than that, so a change that
  makes the array narrower changes `column_width` too, and with it their room.

## Adding a PDK

1. Fill in the PDK's descriptor (`ledare/pdk/pdk.proto`) from its signoff rules,
   with the rule names in comments: the `layout` section (`LayoutRules`, with
   the `resistors` and `capacitors` layouts of its resistor and capacitor
   classes) and `source_drain`; and its answers to the hazards that the programs
   which draw or simulate read, in its `signoff` section, a `DescriptorSignoff`:
   `tap_distance`, `voltages`, `electromigration` and `matched_cuts`
   (`IN_DESCRIPTOR` in `pdk.py`). Every other answer of the PDK's is in the
   configuration of the tool that checks it, beside the descriptor: by one of
   its decks and the rules of it that report the hazard in the DRC tool's judge
   configuration, `<pdk>_drc_judge.txtpb` (SKY130's own Table Ig outputs are
   named individually), by the figures that Ledare's check reads, with their
   `source`, in its tool's, as `<pdk>_signoff_tool.txtpb`, or as unimplemented
   in the PDK's list, with the reason
   ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md), "A PDK answers
   each check that its list names, ..." and "A sign-off answer is in a file that
   only its readers load, ..."); and the matching invariant's figures in
   `<pdk>_matching.txtpb` (`ledare_matching_config`). Programs load the
   descriptor compiled, `<pdk>.binpb` (`:<pdk>_descriptor_binpb` in
   `pdks/<pdk>/`, a `ledare_pdk_descriptor`, which writes it once each of its
   quantities is of its field's kind and dimension), and each tool its
   configuration compiled, so a file that doesn't parse fails at its compile,
   naming the line. Its layout rules are whole nanometers (`*_nm`), and its
   other figures quantities in the units that its sources state them,
   `nominal_supply { value: 1.8 unit: "V" }`,
   `density { value: 2.0 unit: "fF/um^2" }`, each of the kind and dimension that
   its field states, which `//ledare/pdk:pdk_files_test` checks
   ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md), "A PDK's figures
   are quantities, ..."). A PDK that recommends wider than least metal where
   room allows, as GF180MCU's 5.3 item 2 does, gives Ledare's reading of it in
   the optional `relaxed_line_width_percent`, and the conductors that its
   end-pad guideline reads at each cut in the cut's `end_pad_layers`; G13 draws
   nothing on a PDK that leaves both out (see
   [layout.md, G13: wider lines and end pads](../layout.md#g13-wider-lines-and-end-pads)).
   Configure the DRC decks in `third_party/drc/<pdk>/decks.txtpb`; Ledare's
   `Verification` keeps only Magic's extraction setup and netgen's LVS setup.
   Its `tap_distance` gives each device class's latch-up distance, each rule a
   table of steps by the space from an n-well to n-diffusion, which the rows
   keep to and the sign-off test holds a layout to: as figures, as the rows
   refuse a descriptor that answers it by a deck or as unchecked
   ([decisions/rows.md](decisions/rows.md), "A row's taps hold it within its
   devices' tap distance ..."). Its `electromigration` gives the limits
   (`ElectromigrationRules`) from its sources' limits and its extraction's
   resistances, with each source in a comment: a column of limits for each
   temperature that a source tabulates,
   `temperature { value: 125 unit: "degC" }`, each wire's per µm of its width,
   `unidirectional { value: 0.67 unit: "mA/um" }`, and each cut's per cut,
   `{ value: 0.18 unit: "mA" }`, which `Tech` holds to its layer's kind; the
   layers that no source limits (`unlimited`); and each conductor's and cut's
   resistance, typical, high and low, `typical { value: 0.09 unit: "ohm" }`.
   `ledare/signoff`'s `judge_configs_test` names each deck answer of a judge
   configuration that the package doesn't back, and `tech_test`'s
   `DescriptorTest` requires electromigration limits, without which the
   electromigration test fails (see [layout.md, Checks](../layout.md#checks)).
   Its `simulation` section gives each MOSFET corner the sections of its models'
   own library, and with each the sections of every corner of the resistors and
   capacitors (`Corner.passive_corners`), which `pdk_test` and the conformance
   suite (`//ledare/pdk:conformance_<pdk>`) check
   ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md), "Corners vary
   MOSFETs only; ..."). A file of its own, `<pdk>_cell_devices.txtpb`, lists the
   devices that ngspice builds of each cell of its classes that is a subcircuit,
   by which every deck names their noise, which `//ledare/pdk:cell_devices_test`
   holds to ngspice ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md),
   "The devices that ngspice builds of each subcircuit cell are a file of their
   own per PDK, ..."). Its sign-off tool's configuration's `device_sizes`
   (`<pdk>_signoff_tool.txtpb`) gives each class's sizes: a MOSFET class by its
   models' bins, which `<pdk>_model_bins` extracts from the copy of its models
   that the simulations include, `<pdk>_models`, in `pdks/<pdk>/BUILD.bazel`
   (`pdk_model_bins`, from the family and the name that its `pdk_models` target
   gives); a resistor or capacitor class by each size that the PDK publishes for
   it, in its form, an area as an area, and by its Magic generator's limit for a
   size of which it publishes no figure. The extraction fails the build on what
   it can't read as ngspice would, and the conformance suite simulates at the
   widest bin's edge
   ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md), "A PDK's device
   sizes are each class's, ...").
2. Give the PDK's files to the programs that read them, and only to them
   ([decisions/pdks_and_tools.md](decisions/pdks_and_tools.md), "DRC, LVS and
   extraction depend on the PDK's files that their tools read, ..."). `ciel_pdk`
   (`third_party/pdk/ciel.bzl`) makes its repository's filegroups, of its tree
   and of each tool's files; `PDK_TARGETS` in `ledare/tests/pdks.bzl` maps its
   targets for in-repo tests. In `pdks/<pdk>/BUILD.bazel`, the `ledare_pdk`
   target exposes its compiled descriptor, models, physical verification setup,
   and installed tree via `PdkInfo`, while `testonly` libraries
   (`:<pdk>_physical_verification`, `:<pdk>_library`, `:<pdk>_model_sources`)
   bundle subsets for tests. The tests that hold programs to what they may carry
   name `forbidden_pdks` (such as `//ledare/tests:all_pdks`), `HEAVY` in
   `ledare/signoff/heavy.bzl`, and `_PHYSICAL_VERIFICATION_ALLOWED` and
   `_NOT_PHYSICAL_VERIFICATION` in `ledare/layout/BUILD.bazel`.
3. Add the PDK to the layout tests, which list the PDKs they run on: the
   `for pdk in [...]` loops in `ledare/layout/BUILD.bazel` (`check_test_<pdk>`,
   `rows_check_test_<pdk>`, `extraction_devices_test_<pdk>`,
   `corner_check_test_<pdk>`, `fill_extraction_test_<pdk>`,
   `turned_passives_test_<pdk>`), `passives_check_test_<pdk>` in
   `ledare/tests/passives_fixture/BUILD.bazel`, and `foundry_lvs_test_<pdk>` in
   `ledare/signoff/lvs/BUILD.bazel` (with the fixtures of its devices and its
   KLayout LVS deck in `<pdk>_foundry_lvs.txtpb`), the PDK tuples of
   `tech_test`, `primitives_test`, `passives_test` and `source_drain_test`, with
   its descriptor in their `deps`, and the rows' tests' `PDKS` in
   `ledare/layout/rows/testing.py`, with its descriptor in the `deps` of the
   `testing` target there. If its rules index names rules for its extraction, or
   it publishes figures that the extraction can be held to, give them fixtures'
   data, `ledare/layout/extraction_rules/<pdk>.txtpb`, and their sources in its
   documentation in `_EXTRACTION_RULE_SOURCES` there
   ([decisions/signoff.md](decisions/signoff.md), "Ledare's extraction is tested
   against a PDK's extraction rules, ..."). Where its Magic tech file
   contradicts them, a patch of the extraction's copy (`extraction_patches` of
   its `ciel_pdk`, and the copy's rc file as the `magicrc` of its extraction
   tool's configuration, `<pdk>_extraction.txtpb`, and as `extraction_magicrc`
   in its descriptor while the descriptor keeps it) may bring it to them
   ([decisions/signoff.md](decisions/signoff.md), "The parasitic extraction
   reads a copy of a PDK's Magic tech file, ...").
4. Run `//ledare/layout/...`: on the new PDK, the tests place rows of every
   kind, draw via stacks, resistors and capacitors and check them with its DRC
   decks and LVS, and check that DRC, LVS and extraction catch what they should.
   The sign-off conformance suite (`//ledare/signoff:conformance_<pdk>`, for
   every PDK of `ledare/tests/pdks.bzl`) draws a layout that breaks each hazard
   that has a fixture, a least gate on a long `m1` wire, joined on `m3` alone,
   through stacked vias, to a larger one, for the antenna, and checks that the
   descriptor's answer catches it: the deck that it names reports one of its
   rules, Ledare's check finds it, or the report lists it unchecked.

## Searching for a better track order

A frame's tracks keep their written order strictly (see
[What the order binds](../stick_format.md#what-the-order-binds)), which costs
area where another order would pack better. The search finds such orders and
proposes them as track edits (see
[Editing tracks](../stick_format.md#editing-tracks)), which the designer accepts
into the text, or doesn't. It runs only when the designer asks, never in a
build, and edits a diagram only with `--apply`:

```text
bazel run //framework_tests/private:stick_search -- --block=<block> --output=<dir>
    [--for=<pdk>] [--allow-loss=<percent>] [--singles=none] [--apply]
    [--diagram=<path>] [--jobs=<count>] [--limits=<work>,<conflicts>,<budget>]
    [--workers=<count>]
```

It takes every declared variant of the block that its diagram is of, and the
block's checked-in diagram, or any copy that `--diagram` names:

1. It draws the diagram strictly in each variant, as a build would.
2. In each variant, it frees each channel's tracks in turn, the tracks between
   two neighbouring bands of `rows`, a row's `above` with the channel above it
   and its `below` with the one below, and then every track, of their written
   order (the expansion's `--free`), at the build's limits, or at those that
   `--limits` gives: the deterministic time, in CP-SAT's units, and the
   conflicts that one solve may take, and the time that a metric's solves may
   take in all (the lowering's `--work-limit`, `--conflict-limit` and
   `--budget`). A freed lowering that meets a limit says which, at its value,
   and the pass and the solve that met it, as the lowering's failure records
   them, as "needs raised limits at work=50 (the `decide` pass's solve of the
   wire length)": at the build's it needs raised limits, at `--limits` higher
   ones still. `--workers=<count>` sets the CP-SAT worker count for the freed
   draws' branching solves (the lowering's `--workers`, at most `--jobs`); when
   left out, every-track (`*`) frees use up to 4 workers within `--jobs` and
   per-channel frees use 1, with active draws scheduled so their combined worker
   slots stay within `--jobs`. Only the freed draws take `--limits` and
   `--workers`: every strict draw below, of a candidate, a combination or the
   proposal, runs at the build's limits on 1 worker, as a build draws the text,
   so that no proposal lowers only at raised limits.
3. It writes each freed solve back as track edits: a track whose wires stand on
   both sides of another of its list split, the tracks of each list ordered by
   their heights, and neighbours at overlapping heights whose wires don't pass
   each other merged. What the solve did that edits can't express, a wire of a
   track standing above a wire of a list written above its own on their common
   layer, it reports with the area left behind, whether or not the solve wrote
   back as edits.
4. It proposes single edits besides, of each list's neighbours alone: each swap,
   each merge of two whose wires don't pass each other, and each split of a
   track whose wires stand at two heights, of the counted variants' strict
   draws, but those that a freed solve proposed in a write-back that `edit`
   accepts (a refused one proposes nothing, so its edits are tried alone); each
   with its image's edit, in one sequence, where a `mirror_y` or a `half_turn`
   gives its tracks other tracks as images. `--singles=none` leaves them out.
5. It draws each candidate, a sequence of edits that `edit` accepts in every
   variant, strictly in every variant, as one text serves them all, and judges
   it against the diagram's draws. The counted variants are every variant, or
   with `--for=<pdk>` that PDK's alone, where every other must still lower and
   pass `finish` but needn't improve:
   - **better everywhere** where every variant passes, no counted variant is
     worse and one is better;
   - a **trade-off** where some counted variant is better and another worse,
     which the report lists with each variant's change;
   - with `--allow-loss=<p>`, a candidate worse in a counted variant by at most
     `p` per cent of its strict area is admitted where it gains in total: the
     mean of the counted variants' changes, each in per cent of the variant's
     own strict area, is below zero, so that a small variant weighs as a large
     one.
6. It combines the admitted candidates, the best first by that mean: the best of
   the prefixes of that order, then, round by round, each further one whose
   edits after the combination's still apply and make that mean strictly better,
   measured against the diagram's draws. It prunes the combination: each edit
   whose removal makes no counted variant worse is dropped. It draws the
   proposal strictly in every variant.

Without `--for`, the search is a heuristic over the candidates that it tries,
not an optimum across the variants, as its report says. It never proposes an
order under `when`: a block has one diagram. It writes into `<dir>` the
proposal's text (`proposal.stk`), its unified diff against the diagram
(`proposal.diff`), its report (`report.txtpb`, search_report.proto) and a table
(`table.md`) of each variant's strict draw, each freed solve, each candidate's
verdict and changes, and the proposal, each draw with the limits that it was
lowered at; nothing else is kept. The output is the search's own: it refuses one
that holds the diagram, or anything but an earlier search's outputs, which it
replaces whole. Nothing that it writes there follows a link: each file of its
work is created anew, and each output is written whole and renamed onto its
name, so that a link there is replaced, never written through; the text report
is made only of a run that wrote its outputs, never of an earlier run's. Every
draw of the diagram is of the text read at the start, in a copy of its own.
`--apply` writes the proposal into the diagram, only where every variant's draw
of it passed and the diagram is still the text that the search read. No lockfile
records a search: the diagram's text is its only record.
