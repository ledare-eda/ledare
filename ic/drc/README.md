# Geometric DRC for SKY130 and GF180MCU

This package runs the pinned PDKs' decks on a GDS with one top cell. It
supports `sky130A` and `gf180mcuD`, using Magic and KLayout built by
Bazel. It writes a binary protobuf report even when the layout breaks
rules. A tool failure fails the run and produces no report.

Run it from the repository root:

```sh
timeout -k 60 -s INT 3600 bazel run //ic/drc:check -- \
  --pdk=sky130A --gds=/path/to/layout.gds --top=my_cell \
  --report=/path/to/report.binpb --files=/path/to/native_reports
```

`--files` is optional. It keeps each KLayout deck's native `.lyrdb`
report, named by the deck's configuration ID. Paths on the command line
are relative to the calling directory. A completed check exits with 0,
including on violations; a tool or input failure exits with 2. Read
`Report.violations` to judge the layout. The CLI prints that count too.

Tools, PDK files and configurations reach the program through Bazel's
data and runfiles. No host installation or host PDK path is needed.

## What runs

`sky130A/decks.txtpb` selects Magic's `drc(full)` with the PDK's magicrc,
the RPM mask hint and Euclidean measurements; `sky130A_mr.drc` with
`feol`, `beol` and `offgrid` true, `seal` false and `thr=1`; and Magic's
antenna check with extraction style `ngspice()`; and `sky130A/own.drc`,
the package's KLayout gap checks.

`gf180mcuD/decks.txtpb` selects `gf180mcu.drc` with `variant=D` and
`decks=all,-density`, then `gf180mcuD/own.drc`. KLayout runs on one
thread. The own deck reports selected missed cases under GF rule IDs;
[its rule notes](gf180mcuD/own_rules.md) give the coding boundary,
fixtures and physical-library findings.

The package adds no patch of its own. It runs the decks and tools as
the repository pins them, including these existing patches:

- `tools/pdk/gf180mcu_klayout_drc.patch` guards the GF180MCU version
  query for KLayout without Qt. It changes no rule.
- `tools/magic/mask_hints_of_the_top_cell.patch` preserves the top
  cell's mask hints when its paint is copied for hierarchical checks.
- `tools/magic/antenna_from_each_gate.patch` checks each connected
  piece of a gate's node at each plane, including stacked contacts.

The deck-file hashes in `upstream_bugs.txtpb` identify files as pinned,
with the repository's patch applied where there is one. Manual defects
cite the manual's repository, commit and file instead of a deck file.

The own SKY130 deck adds 46 gap checks: licon.9, licon.2c, npc.5,
poly.9, capm.10, capm.6, m1.3a, m2.3a, m3.3c, m4.5a, n/psd.7,
n/psd.8, rpm.6, x.5, x.10, capm.3, n/psd.10a, n/psd.10b,
n/psd.11, licon.1b, licon.1c, licon.4, licon.15, licon.18,
npc.4, poly.12, difftap.8, licon.16, licon.2b, licon.2d,
x.1b, x.3, x.3a, rpm.1b, rpm.1g, rpm.3, rpm.4, rpm.5,
n/psd.5a, n/psd.5b, n/psd.9, difftap.4, difftap.5, difftap.6
and m2.3c, plus a partial poly.X.1 model-bin check.
[Its rule notes](sky130A/own_rules.md) describe their
scope, figures, per-rule fixtures and physical-library findings. Own
outputs name the PDK rule and say they are the package's coding.
The ledger records source readings. Both PDKs' pinned design-manual
tables and rule-bearing prose have been inventoried.
Passing these decks does not establish that every published PDK rule
has been checked. The findings in `upstream_bugs.txtpb` include known
gaps, source readings that need confirmation, and harmless message bugs.

Density is disabled on GF180MCU. No LVS, simulation, current-density
check or per-net voltage annotation is provided. The package does not
decide whether another check or an exception completes a user's coverage.

## Rule ledger and coverage

`rules.proto` defines `RuleLedger`. Each PDK's `rules.txtpb` records the
manual's words, ID, source place, figure, unit and flags; coverage by
the configured decks together and by each deck; exact output names and
source lines; named unchecked cases with reasons; and the relevant PDK
layers with GDS pairs, areas and device classes. It also records reading
confidence, follow-up, upstream findings and future fixture references.
Repeated table IDs keep separate source-place keys. A prose rule can
use its source and place without an invented table ID.

Read [sky130A coverage](sky130A/coverage.md) and
[gf180mcuD coverage](gf180mcuD/coverage.md). Regenerate both with:

```sh
timeout -k 60 -s INT 3600 bazel run //ic/drc:coverage
```

Use `-- --pdk=sky130A` to write one. `--output-dir` selects a directory
containing the PDK subdirectories; the default is this package in the
Bazel workspace. Each PDK's `rules_test` checks the generated document
against the checked-in file.

The SKY130 inventory has 1,349 read entries: 200 full, 229 partial,
843 none and 77 not applicable. These include all 601 periphery-table
records, 266 additional exact names from `errors.csv`, and 482 criteria,
device-range and prose requirements. GF has 1,175 entries from 85 manual
CSV tables and rule-bearing prose: 321 full, 254 partial, 546 none and
54 not applicable. Both unread lists are empty. An unread entry would
have no coverage and be listed explicitly in `not_yet_read.txtpb`.
That file is a temporary test allowance, not an exception for any user.

The GF reading resolved the thirteen previously unconfirmed
voltage-column cases and followed up the other pending entries. Its
remaining partial cases name the exact unchecked geometry, process
scope or required annotations. Geometry checks read selected GDS
purposes; their cases name omitted layers and datatypes.

All 1,349 SKY130 and 1,175 GF readings are marked followed up. This
distinction is independent of coverage. The own-deck SKY130
rules have breaking, meeting and context fixtures. Other verdicts
remain source interpretations, including full ones.
An output name resolving in a running deck proves no more than that the
output exists. KLayout DBU, for example, declares its category only on
a GDS with the wrong database unit, which the inventory test also runs.

Each PDK's test checks required fields, named cases and reasons, the
unread list, configured switches, SHA-256 of the exact decks and Ruby
helpers read, active Magic messages in `drc(full)` and KLayout categories
from running the configured deck. Every read entry must name layers,
areas or device classes in its needs, or explicitly explain why it has
no particular feature prerequisite. The GF test pins the published-ID
and source-row counts of each rule-bearing table from the pinned manual.
SKY's additional-source inventory test checks names already in the
ledger, so it cannot detect drift in the manual. Neither test fetches
and compares the manuals as Bazel inputs. Checking the entries against
the pinned CSV and prose sources comes later, with those sources pinned
as Bazel repositories.

An entry's feature inventory describes scope, with the rule's words
stating alternatives and exceptions. It is not an applicability program.
Only a rule no GDS of this PDK variant can break is `not_applicable`;
a rule needing another device or area is still read on its own terms.
Unchecked cases each have one reason: `not_geometric`,
`needs_annotations`, `whole_chip`, `flagged`, `other_check`, `no_figure`
or `not_coded`. A rule with cases of several reasons appears under each
reason in the coverage document. Users record exceptions by rule in
their own data and decide whether their checks complete their coverage.
The package presents evidence and supplies no completeness policy.

## Reports and library

`report.proto` defines `Report`: the PDK, top cell, GDS SHA-256, total
violations and each deck's configuration and results. A deck's rules
include passing rules. KLayout names them by category path; Magic uses
the description alone. The inventory records active declarations; it
does not prove that the deck implements each declaration correctly.

Each violation keeps its places in their reported cell. Magic's error
rectangles are in integer nm. KLayout's complete typed marker strings
retain their native um values; parsed geometric markers also have an
outward-rounded `bounds_nm` box in integer nm. The strings preserve
each edge pair or polygon's precision and shape. A violation in a
subcell counts once, as a KLayout item does,
rather than once per instance. Magic counts its listed error areas.

Magic antenna violations also give the instance or cell, plane,
effective ratio, limit, ratio divided by limit, and gate and antenna
rectangles in top-cell coordinates. The rectangles mark one gate and
one conductor of the connected piece, rather than its entire area.

Use `//ic/drc:runner` for `runner.check(config, gds, cell, work,
resources)`. Load a configuration with `resources.configuration(pdk)`
and its pinned inputs with `Resources.for_pdk(pdk)`. The call returns a
`Report`; native files and logs stay below `work`. A caller supplies a
fresh work directory or keeps it free of concurrent runs.

`decks.proto` defines the configuration messages. `upstream_bugs.proto`
defines source findings, their confidence, status, optional reproducer
and workaround, and the exact deck files read, with their SHA-256.
No finding has been sent upstream by this package.

Load `drc_check` from `//ic/drc:defs.bzl` to make a report as a build
action. Its attributes are `gds`, `pdk` and `top`. The default output is
`<name>.binpb`; the `native_reports` output group holds KLayout reports.
The action succeeds on violations so a separate test can judge them.

Run the package's tests with:

```sh
timeout -k 60 -s INT 3600 bazel test //ic/drc/...
```

Small GDS fixtures are drawn by hand with gdstk in the tests. They check
each runner on passing and failing inputs, report contents, configuration
parsing and bug-file hashes. These include per-rule fixtures of all own
checks; the PDK decks do not yet have fixtures of every rule. Fake tools
check failure paths, configured commands and the isolated run environment.
Real Magic checks the declaration list's area and fractional-distance
message expansions.

The ledger tests also reproduce selected scope gaps: GF's dummy and
slotted metal purposes escape grid and angle checks, SKY's capm purpose
escapes grid checks, and SKY's nwell angle check selects sharp corners
rather than every non-45-degree edge. These cases test specific limits;
they do not confirm the whole verdict of the affected rules.
