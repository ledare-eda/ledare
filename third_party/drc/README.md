<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-FileCopyrightText: 2020 SkyWater PDK Authors
SPDX-License-Identifier: Apache-2.0

Quotes the SKY130 periphery flag key from
google/skywater-pdk@7198cf647113f56041e02abf3eb623692820c5e1.
-->

# Geometric DRC for SKY130 and GF180MCU

## Overview

This package runs a PDK's configured DRC decks on a GDS with one top cell, using
Magic and KLayout built by Bazel. The runner itself names no PDK; this package
also ships deck configurations, own decks and rule ledgers for `sky130A` and
`gf180mcuD` in their subpackages. It writes a binary protobuf report even when
the layout breaks rules. A tool failure fails the run and produces no report.

## Running a check

Build a PDK's `drc_config` (for example
`bazel build //third_party/drc/sky130A:drc_config`, or pass your own files) and
run `:check` from the repository root:

```sh
timeout -k 60 -s INT 3600 bazel run //third_party/drc:check -- \
  --config=bazel-bin/third_party/drc/sky130A/decks.binpb \
  --output-kinds=bazel-bin/third_party/drc/sky130A/output_kinds.binpb \
  --pdk-root=/path/to/pdk_root \
  --package-root=third_party/drc \
  --gds=/path/to/layout.gds --top=my_cell \
  --report=/path/to/report.binpb --files=/path/to/native_reports
```

`--config` is the compiled `drc.Decks` binary proto. `--output-kinds` is
optional and supplies the compiled `drc.OutputKinds` classification table.
`--pdk-root` is the directory that PDK deck paths (`deck` and Magic setup) are
resolved against (required when any selected deck reads from the PDK; no
default). `--package-root` is the directory that `package_deck` paths are
resolved against (required when any selected deck uses `package_deck`; no
default; `third_party/drc` from the repository root). `--top` is optional:
without it, the program checks the GDS's one top cell, and refuses a GDS of none
or of several, exiting with 2 before any deck runs. The decks check a GDS of one
top cell, whichever `--top` names. `--files` is optional. It keeps each KLayout
deck's native `.lyrdb` report, named by the deck's configuration ID. Before it
runs, the program removes `--report` and the `.lyrdb` files in `--files`, so
that a failed run leaves no earlier report looking current. It refuses either
output where it is the GDS, `--config` or `--output-kinds`; keep both apart from
the decks and the files they read. Paths on the command line are relative to the
calling directory. A completed check exits with 0, including on violations; a
tool or input failure exits with 2. Read each reported output's kind and
purposes to distinguish mandatory-rule findings from guidelines. The CLI prints
rule violations and guideline findings as separate totals.

On either PDK, `--decks=rules` runs the pinned PDK decks and the package's
rule-gap deck, while `--decks=guidelines` runs only the package's guideline
deck. The default `--decks=all` runs all configured decks. Guidelines are
advice; whether one gates a particular sign-off is the user's choice.

Tools reach the program through `//third_party/drc:resources` (KLayout and Magic
alone). Each PDK subpackage exposes a `drc_config` target
(`//third_party/drc/<pdk>:drc_config`) that bundles its compiled decks, output
kinds, own decks, PDK root marker and only the PDK files those decks read—its
KLayout DRC decks. No host installation or host PDK path is needed. Tests that
run the decks over a PDK's device libraries depend on
`//third_party/drc/<pdk>:device_libraries`, which adds that PDK's libraries'
GDS.

## What runs

`sky130A/decks.txtpb` selects `sky130A_mr.drc` with `feol`, `beol` and `offgrid`
true, `seal` false and `thr=1`; `sky130A/own.drc`, the package's KLayout rule
checks including Table Ig antennas; and `sky130A/guidelines.drc`, its separate
guideline checks. Magic's `drc(full)` and antenna check are no longer
configured. The runner still supports a Magic DRC deck when a configuration
wants one, and its protocol and real-tool tests remain.

`gf180mcuD/decks.txtpb` selects `gf180mcu.drc` with `variant=D` and
`decks=all,-density`, then `gf180mcuD/own.drc` and the separate
`gf180mcuD/guidelines.drc`. KLayout runs on one thread. The own deck reports
selected missed cases under GF rule IDs;
[its rule notes](gf180mcuD/own_rules.md) give the coding boundary, fixtures and
physical-library findings. [Guideline notes](gf180mcuD/guideline_rules.md) state
the package's readings and fixtures; the separate
[block findings](gf180mcuD/block_findings.md) count their markers.

The package adds no patch of its own, but for one that fixes a reproduced bug in
an LVS deck's comparison, or in a DRC deck's check whose right answer the PDK's
own sources establish: its finding records the patch as the workaround, a
fixture shows the patched deck right where the pinned one is wrong, and the
patch is dropped when upstream fixes the bug. It runs the decks and tools as the
repository pins them, including these patches:

- `third_party/pdk/gf180mcu_klayout_drc.patch` guards the GF180MCU version query
  for KLayout without Qt. It changes no rule.
- `third_party/pdk/gf180mcu_klayout_lvs.patch` takes the GF180MCU LVS deck's
  logged memory figure from KLayout, as its DRC deck does, not from the host's
  `pmap`. It changes only a log line; the package runs no LVS.
- `third_party/pdk/gf180mcu_klayout_lvs_resistor_m.patch` makes the GF180MCU LVS
  deck's schematic reader take a resistor's M as that many parallel devices, as
  the deck extracts a layout's strips (`gf180-lvs-resistor-m`).
- `third_party/pdk/sky130_klayout_lvs_top_pins.patch` makes the SKY130 LVS deck
  compare the top cell's pins after the netlists, as the GF180MCU deck does
  (`sky130-lvs-top-pins`).
- Four patches of the GF180MCU antenna deck, `antenna.rb`, applied in order,
  each a finding's fix:
  `third_party/pdk/gf180mcu_klayout_antenna_equality.patch` lets a ratio at its
  limit pass (`gf180-antenna-equality`);
  `gf180mcu_klayout_antenna_well_credit.patch` credits the COMP that a node's
  contacts land on, whatever its implant, and not an Nwell's area
  (`gf180-antenna-well-credit`); `gf180mcu_klayout_antenna_mimb_stack.patch`
  joins FuseTop to Via3 on four metals alone (`gf180-antenna-mimb-stack`); and
  `gf180mcu_klayout_antenna_mimb_plate_short.patch` splits Via4 by FuseTop on
  five metals, as the LVS deck does, so that the MIM's plates are separate nodes
  (`gf180-antenna-mimb-plate-short`).
- `third_party/pdk/gf180mcu_klayout_de3_equality.patch` lets an NDMY of exactly
  DE.3's 15000 um2 maximum pass (`gf180-de3-equality`).
- `third_party/magic/mask_hints_of_the_top_cell.patch` preserves the top cell's
  mask hints when its paint is copied for hierarchical checks.

The deck-file hashes in `upstream_bugs.txtpb` identify files as pinned, with the
repository's patch applied where there is one. Manual defects cite the manual's
repository, commit and file instead of a deck file.

The own SKY130 deck checks gaps and drawn-layer cases transferred from Magic.
[Its rule notes](sky130A/own_rules.md) describe their scope, figures, fixtures
and physical-library findings. Own outputs name the PDK rule and say they are
the package's coding. The [guideline notes](sky130A/guideline_rules.md) explain
SKY130's separate recommendation checks and their interpretations;
[block findings](sky130A/block_findings.md) count their markers. The
[retirement inventory](sky130A/magic_retirement.md) lists the prior
Magic-dependent readings and the cases still not coded. The ledger records
source readings. Both PDKs' pinned design-manual tables and rule-bearing prose
have been inventoried. Passing these decks does not establish that every
published PDK rule has been checked. The findings in `upstream_bugs.txtpb`
include known gaps, source readings that need confirmation, and harmless message
bugs.

Density is disabled on GF180MCU. No LVS, simulation, current-density check or
per-net voltage annotation is provided. The package does not decide whether
another check or an exception completes a user's coverage.

## Updating GF180MCU primitive sources

`MODULE.bazel` pins
[`fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pr`](https://github.com/fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pr)
independently of the Ciel build, with `gf180mcu_fd_pr_commit` and
`gf180mcu_fd_pr_sha256` on `ciel_pdk`. The current pin is
`5e4be8726e2ae8be099c4131f697a353d6457874`, upstream `main` checked on
2026-11-12. `gf180mcu_fd_pr_repository` can select a GitHub fork while testing a
proposed fix; its default is the repository above.

The primitive archive supplies the models, fixed GDS, KLayout PCells, fill
scripts, macros and technology files, and Xschem symbols and tests. They are
installed in the same places as open_pdks installs them, before local patches
are applied. Ciel still supplies open_pdks' generated Magic libraries, Magic and
netgen setup and the compiled Xschem configuration. The verification repository
has its own pin below. Changing the primitive pin does not update those sources.
The imported `nodeinfo.json` records the selected primitive commit in
`primitive`; its `reference` and `build` retain the Ciel build's provenance.

To test another primitive revision, change its full commit SHA and the SHA-256
of `https://github.com/<repository>/archive/<commit>.tar.gz`. Check each local
patch against that revision. Drop a patch once upstream includes its fix, and
update the finding's workaround, evidence and status. Refresh affected file
hashes in `upstream_bugs.txtpb` only after checking the finding against the new
source, then run:

```sh
timeout -k 60 -s INT 3600 bazel test //third_party/drc/... //third_party/pdk/... \
  //tools/eda/tests:ngspice_gf180_inverter_test
```

At this pin, the four primitive fill-script workarounds remain necessary:
`gf180-fill-threads`, `gf180-fill-unused-cells`, `gf180-fill-metal-blockage` and
`gf180-fill-feol-blockage`. From the Ciel primitive revision `e11a8c98`,
upstream changed Xschem symbols and reduced the fill script's pad clearance from
7 to 5 um, describing DCF.9 as RF guidance. That changes `fill_comp.rb`'s
recorded hash; the models, fixed GDS, diode PCells and other files cited by
primitive findings are unchanged.

### Verification sources

`gf180mcu_fd_pv_commit` and `gf180mcu_fd_pv_sha256` independently pin
[`fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pv`](https://github.com/fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pv),
currently `6290c6342fdbf2849179bda6d345c72ed15b285b`, upstream `main` checked on
2026-11-12. `gf180mcu_fd_pv_repository` can name a fork. Its `drc`, `lvs` and
`d25` directories replace Ciel's copies before local patches; `nodeinfo.json`
records the revision in `verification`, retaining Ciel's original `reference`.

From the Ciel verification revision `035e6d1f`, the upstream changes fix DF.11's
shared-edge measurement, CO.5a/b's implant enclosure, selected MV checks around
LDMOS marking, asymmetric LDMOS LVS extraction, and CLI output paths. All eight
local verification patches still apply unchanged. The DF.11 fix supersedes
`gf180-gap-df11`: its own check and active finding are removed, and its
jogged-edge fixtures now check the upstream output alone.

Upstream also moved DCF.1a from `dummy_comp.rb` to `density.rb`. With the
configured `decks=all,-density`, its former partial coverage is now none. The
ledger records that loss; the separate own checks of intervening dummy rows
remain. PL.4 and PL.5a/b also lose ordinary-region end-cap and spacing checks on
LV/MV Poly2 or COMP touching OTP/YMTP markers: upstream now drops each
interacting polygon whole. DF.6_MV makes the same change for OTP/YMTP/SRAM.
Boundary fixtures reproduce missed 215 nm caps, 95/295 nm spacing and 395 nm MV
S/D margins on Poly2 touching a remote marker. Exact 220, 100/300 and 400 nm
controls pass; removing the marker restores the native findings. The own deck
fills none of these losses. The ledger and `gf180-mv-exclusions` distinguish
these reproduced Poly2 cases from the COMP-marker paths and other boundary
interpretations still needing fixtures. When moving either source pin, use the
checks above and test the foundry LVS deck on its callers' fixtures. Reconcile
the ledger's outputs, source locations and hashes as well as the active
findings.

## Rule ledger and coverage

`rules.proto` defines `RuleLedger`. Each PDK's `rules.txtpb` records the
manual's words, ID, source place, figure, unit and flags; coverage by the
configured decks together and by each deck; exact output names and source lines;
named unchecked cases with reasons; and the relevant PDK layers with GDS pairs,
areas and device classes. It also records reading confidence, follow-up,
upstream findings and future fixture references. Every entry also states whether
it is a rule or guideline. Guidelines name one or more purposes and quote the
manual's purpose words, or say that the entry states none. Each purpose is
tagged as stated with its exact manual phrase, or as a package reading with a
reason; the coverage document shows the difference. A rule with soft wording
about another subclause or a mixed required and recommended scope gives an
explicit reason for its classification. The guideline deck's reading of an entry
gives its outputs a title, a short name of their check, and each output its
published guideline ID, which its layer outputs share; both are the same in
every entry that cites an output. For SKY130, the manual's RR and NC flags make
entries guidelines; RC stays a rule because it is required at IP level. NC means
the manual says the entry should be used as a guideline only, even when the
row's sentence uses mandatory wording.

The runner doesn't read the ledger. `//third_party/drc/<pdk>:output_kinds`
compiles it to `output_kinds.binpb`, which holds each mapped output's kind,
purposes, title and guideline ID and which `//third_party/drc/<pdk>:drc_config`
carries. An edit of the ledger that changes none of them reruns no check.

Repeated table IDs keep separate source-place keys. A prose rule can use its
source and place without an invented table ID.

Read [sky130A coverage](sky130A/coverage.md) and
[gf180mcuD coverage](gf180mcuD/coverage.md). Regenerate both with:

```sh
timeout -k 60 -s INT 3600 bazel run //third_party/drc/tests:coverage
```

Use `-- --pdk=sky130A` to write one. `--output-dir` selects a directory
containing the PDK subdirectories; the default is this package in the Bazel
workspace. Each PDK's `rules_test` checks the generated document against the
checked-in file.

The SKY130 inventory includes periphery-table records, names from `errors.csv`,
and criteria, device-range and prose requirements. The GF inventory includes
manual CSV tables and rule-bearing prose. The current entry counts and coverage
verdicts are in the two coverage documents linked above. Both unread lists are
empty. An unread entry would have no coverage and be listed explicitly in
`not_yet_read.txtpb`. That file is a temporary test allowance, not an exception
for any user.

The GF reading resolved the thirteen previously unconfirmed voltage-column cases
and followed up the other pending entries. Its remaining partial cases name the
exact unchecked geometry, process scope or required annotations. Geometry checks
read selected GDS purposes; their cases name omitted layers and datatypes.

All 1,364 SKY130 and 1,175 GF readings are marked followed up. This distinction
is independent of coverage. The own-deck SKY130 rules have breaking, meeting and
context fixtures. Other verdicts remain source interpretations, including full
ones. An output name resolving in a running deck proves no more than that the
output exists. KLayout DBU, for example, declares its category only on a GDS
with the wrong database unit, which the inventory test also runs.

Each PDK's test checks required fields, named cases and reasons, the unread
list, configured switches, SHA-256 of the exact decks and Ruby helpers read and
KLayout categories from running the configured decks. The Magic DRC runner's
synthetic configuration still tests its active messages. Every read entry must
name layers, areas or device classes in its needs, or explicitly explain why it
has no particular feature prerequisite. The GF test pins the published-ID and
source-row counts of each rule-bearing table from the pinned manual. SKY's
additional-source inventory test checks names already in the ledger, so it
cannot detect drift in the manual. Neither test fetches and compares the manuals
as Bazel inputs. Checking the entries against the pinned CSV and prose sources
comes later, with those sources pinned as Bazel repositories.

An entry's needs state the minimal feature prerequisites for violating its rule.
All listed layers, areas and device classes are required together; each any-of
group requires one option. A case can state needs of its own, which it requires
beyond its entry's; the coverage documents show them with the case. Exemption
contexts are recorded separately from needs. The quoted rule supplies the
precise geometry and conditions within those prerequisites. Each PDK's
`needs_names_test` holds needs, an entry's and a case's, to the pinned sources:
a needed layer's GDS pair must be in the manual's layer table, KLayout's layer
properties or Magic's technology, under the need's name or that name less its
purpose or note; a device class written as an identifier must be a word of the
pinned manual or of the PDK's models, Magic technology or netgen setup. A class
written as a phrase, such as "OTP cell", is not checked. Only a rule no GDS of
this PDK variant can break is `not_applicable`; a rule needing another device or
area is still read on its own terms. Unchecked cases each have one reason:
`not_geometric`, `needs_annotations`, `whole_chip`, `flagged`, `other_check`,
`no_figure`, `not_coded`, `published_layout_rule` or `explicit_exemption`. A
rule with cases of several reasons appears under each reason in the coverage
document. Users record exceptions by rule in their own data and decide whether
their checks complete their coverage. The package presents evidence and supplies
no completeness policy.

## Reports and library

`report.proto` defines `Report`: the PDK, top cell, GDS SHA-256, total mandatory
rule violations, total guideline findings, and each deck's configuration and
results. A deck's rules include passing rules. KLayout names them by category
path; Magic uses the description alone. The inventory records active
declarations; it does not prove that the deck implements each declaration
correctly. Each rule result carries the kind and purposes assigned by the
ledger's deck-output mapping, and a guideline output its title and guideline ID,
so a report can present guideline findings separately, grouped and named. The
`violations` totals count only mandatory-rule markers; `guideline_findings`
counts advice separately. Neither total imposes a pass, fail or gating decision.

Guideline categories that check several layers use a suffix for the checked
layer, or for both a cut and its conductor. Several such outputs map to the same
ledger entry. A consumer of the report can read the checked layer from the
category name even when stacked cuts have identical marker geometry. One place
can have findings under several layer outputs, so category counts can exceed the
number of distinct places. See
[GF guideline notes](gf180mcuD/guideline_rules.md),
[SKY130 guideline notes](sky130A/guideline_rules.md), and the
[layer survey](docs/guideline_layer_survey.md) for the outputs.

A KLayout report's tags, and each item's tagged values after its untagged ones,
are written and read in their names' order, so that a deck run twice writes the
same bytes wherever its tags and values are whole elements as KLayout indents
them. A KLayout waiver database made against a report from before this order may
need making again. Each violation keeps its places in their reported cell.
Magic's error rectangles are in integer nm. KLayout's complete typed marker
strings retain their native um values; parsed geometric markers also have an
outward-rounded `bounds_nm` box in integer nm. The strings preserve each edge
pair or polygon's precision and shape. Magic counts its listed error areas.

A KLayout place's `cell` is the GDS cell in whose frame its marker is. A deep
run, after an operation that splits cells (an edge filter by angle, anisotropic
sizing, snapping), can report a marker in a variant of a cell, as both PDK decks
do on a cell placed at two orientations: the place then also says the variant as
KLayout's report writes it (`variant`, "r90", "m45" or a number of KLayout's
own, "1"), and the one placement of it that the report lists
(`first_placement`), not its others, which the report doesn't list. The reader
finds an item's cell among the report's listed cells by the name that KLayout
gives each, "CHILD:r90", never by splitting at a colon, and refuses an item in a
cell that isn't listed. A violation counts once per KLayout item: in a deep run,
once per variant of its cell, not per placement, and a marker that the parent's
shapes cause near a child can be written both in the top and in the child's
variant, so counted twice, as GF180MCU's deck writes its spacing marker in the
runner's test. A reader that shows such a marker on the layout can show it at
the listed placement and say that the variant may be placed elsewhere too. The
package has no flat mode (see [decisions](docs/decisions.md)).

The optional Magic antenna runner still parses its instance, plane, ratio and
geometry when another configuration selects it. SKY130's configured antenna
findings are KLayout categories under Table Ig IDs.

Use `//third_party/drc:runner` for
`runner.check(config, gds, cell, work, resources)`. Load a compiled
configuration with `resources.load_configuration(path)` and construct pinned
tool inputs with
`Resources.pinned(pdk_root=..., package_root=..., output_kinds=...)` (each PDK
subpackage's test-only `pdk_resources` helper provides `configuration()` and
`pinned_resources()` for its own fixtures). The call returns a `Report`; native
files and logs stay below `work`. A caller supplies a fresh work directory or
keeps it free of concurrent runs. `runner.top_cells(gds)` lists a GDS's top
cells, as KLayout reads its cells and references without their shapes; the
runner imports no gdstk. `runner.layout_metadata(gds)` reads its database unit
in um and top-cell names together. A scan of an unchanged GDS can pass that unit
as `_klayout`'s `dbu_um` argument, so report parsing need not read the GDS after
every deck.

Tests can use the test-only `//third_party/drc:isolated_klayout` helper to share
KLayout startup. It forks serial deck jobs from an initialized parent that runs
no deck: every job keeps its original GDS, top, variables and independent
engine, working directory and report. It requires Unix process forking and one
resource context per batch. [Its regressions](isolated_klayout_test.py) hold
cell-name selection and Ruby, source, deep and connection state to isolated
executions. Its default input guard requires a single top. A physical-library
scan explicitly constructs a one-use `LibraryInput`, reads its complete top
inventory before sharding, and keeps that GDS immutable until the batch
finishes. Only that file's actual tops may be selected. Metadata is read once
for the batch; no native layout or metadata cache survives into another run. The
shared scans retain
[real-library equivalence checks](sky130A/library_execution_test.py) against the
ordinary production runner for both complete decks.

`decks.proto` defines the configuration messages. `upstream_bugs.proto` defines
source findings, their confidence, status, optional reproducer and workaround,
and the exact deck files read, with their SHA-256. No finding has been sent
upstream by this package.

The build compiles each `decks.txtpb` to a deterministic `decks.binpb`; programs
carry and read only the binary. Editing a comment therefore reruns the compile
without rerunning DRC checks. Tests that run decks also read compiled ledgers,
findings and retirement records, keeping comment edits from rerunning
physical-library scans.

Load `drc_config` and `drc_check` from `//third_party/drc:defs.bzl` to bundle a
PDK's deck configuration and make a report as a build action. `drc_check`'s
attributes are `gds`, `config` (a `drc_config` target such as
`//third_party/drc/sky130A:drc_config`) and `top`, which is optional, as the
program's `--top` is. The default output is `<name>.binpb`; the `native_reports`
output group holds KLayout reports. The action succeeds on violations so a
separate test can judge them.

Run the package's tests with:

```sh
timeout -k 60 -s INT 3600 bazel test //third_party/drc/...
```

Small GDS fixtures are drawn by hand with gdstk in the tests. They check each
runner on passing and failing inputs, report contents, configuration parsing and
bug-file hashes. These include per-rule fixtures of all own checks; the PDK
decks do not yet have fixtures of every rule. Fake tools check failure paths,
configured commands and the isolated run environment. Real Magic checks the
declaration list's area and fractional-distance message expansions through that
synthetic configuration.

The ledger tests also reproduce selected scope gaps: GF's dummy and slotted
metal purposes escape grid and angle checks, SKY's capm purpose escapes grid
checks, and SKY's nwell angle check selects sharp corners rather than every
non-45-degree edge. These cases test specific limits; they do not confirm the
whole verdict of the affected rules.
