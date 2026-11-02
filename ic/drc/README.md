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
antenna check with extraction style `ngspice()`.

`gf180mcuD/decks.txtpb` selects `gf180mcu.drc` with `variant=D` and
`decks=all,-density`. KLayout runs on one thread.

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

This is a skeleton. The package's own decks and their rule fixtures,
the complete rule ledger and the per-PDK coverage documents come later.
Passing these decks does not establish that every published PDK rule
has been checked. The findings in `upstream_bugs.txtpb` include known
gaps, source readings that need confirmation, and harmless message bugs.

Density is disabled on GF180MCU. No LVS, simulation, current-density
check or per-net voltage annotation is provided. The package does not
decide whether another check or an exception completes a user's coverage.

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
parsing and bug-file hashes. These tests cover the skeleton's runners;
they are not yet fixtures of every rule. Fake tools check failure paths,
configured commands and the isolated run environment. Real Magic checks
the declaration list's area and fractional-distance message expansions.
