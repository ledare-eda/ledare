<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Coding agent instructions

This file covers working inside the Ledare repository itself. For designing,
simulating, laying out and verifying blocks with Ledare (the shared rules for
all Ledare users, including block work in this repository), also read
[docs/agents.md](docs/agents.md).

## Documentation split

- `docs/` (excluding `docs/internal/` and `docs/proposals/`) holds public-facing
  documentation for people and agents *using* Ledare, exported via
  `@ledare//docs:public_docs` and `@ledare//docs:agents_md`. Public docs must
  not link to `docs/internal/`, `docs/proposals/`, this `AGENTS.md`,
  `framework_tests/`, or `tools/` (enforced by `//tools/lint:markdown_links`).
- `docs/internal/` and `docs/proposals/` hold internal documentation (design
  decisions, internals, and proposals) for working on Ledare itself.

## Licensing

Do not copy, adapt, transcribe, or otherwise incorporate external code anywhere
outside `third_party/`. Preserve upstream attribution and license terms when
adding code there. See [Licensing](LICENSING.md) and prefer non-code formats
that support SPDX headers per the [SPDX policy](tools/lint/spdx_policy.bzl).
Before incorporating external code, read the
[decision on third-party translations](docs/internal/decisions.md#third-party-translations).

## Before changing Ledare

For edits to Ledare's implementation, blocks, or the docs that define their
behavior, read [Start here](docs/concepts.md#start-here) and
[Required decisions](docs/internal/decisions.md#required-decisions).

Use
[What to read for a change](docs/internal/decisions.md#what-to-read-for-a-change)
to find and read the relevant guide sections. Use the
[area index](docs/internal/decisions.md#decision-areas) for work beyond the task
map. Scan the cross-area decision titles in `docs/internal/decisions.md`. In
each applicable area file, read the opening and scan the titles under the
relevant topics. For a block change, scan both
[All blocks](docs/internal/decisions/blocks.md#all-blocks) and the block's own
section if it has one.

`rg -n '^(## |\*\*)' <file>` lists topic headings and the first line of each
decision title. Read the entries that govern your edit and follow the decisions
they cite when those also constrain it. Entries can cite other decisions by
title. The reading is complete once you have covered each affected area.

For docs-only edits that leave stated behavior and requirements unchanged, read
the affected sections and use the documentation checks below.

## Before changing the DRC package

For decks, runners, reports or configuration in `third_party/drc/`, read the
[package overview](third_party/drc/README.md#overview) and the
[package independence decision](third_party/drc/docs/decisions.md#package-independence).
Read the README sections and decisions for the parts you touch. Changes to
Ledare's use of the package follow the Ledare reading above.

## Recording decisions

Record durable design choices in the relevant file in
[`docs/internal/decisions/`](docs/internal/decisions/). Start each entry with a
bold sentence that tells readers what the rule governs. Give its reason and
rejected alternatives. Edit a decision when it changes. Summarize rules that
govern multiple areas in the relevant reference section of
[decisions.md](docs/internal/decisions.md#language-and-formats). Reserve
[Required decisions](docs/internal/decisions.md#required-decisions) for rules
nearly every Ledare edit needs.

Record test sizes and timeouts next to their BUILD targets. Keep adoption
status, qualification results and sweep results with the block or proposal and
reference them from a decision if needed. Keep status out of the concepts guide.

## Bazel

- Use Bazelisk with the version in `.bazelversion`. Bound builds and tests with
  a finite SIGINT timeout, for example
  `timeout -k 60 -s INT 3600 bazel test ...`. An interrupted action starts over.
  Choose a limit that accommodates the longest action. The low-offset OTA's
  extracted DC sweeps can take more than 900 seconds. Resume with the same
  command and keep test caching enabled. See
  [Simulation caching and budgets](docs/simulations.md#bazel-ownership-and-caching).
- Run the affected tests and any suites required for the change. Include
  dependent tests when changing shared code. If you cannot confidently bound the
  impact, run `bazel test //...`, which builds, type checks and runs the full
  regular test suite. Name relevant manual targets explicitly.
- Bazel actions and tests use one CPU unless they declare more. Cap new tools
  accordingly. See
  [Worker budgets](docs/internal/decisions/netlists_and_simulation.md#in-process-worker-budgets).
- Keep source inputs stable during running measurements, probes and sweeps.
  Runfiles can point to the working tree. Use a
  [sweep](docs/sweeps.md#quick-start) of the block, `ledare_sweep`, to explore
  sizes against its spec.

## Where a test goes

Block tests belong in the block's package. Framework tests belong in `ledare/`
with its own fixtures, or in `framework_tests/private/` when they need a real
block as a specimen. `framework_tests/public_api/` exercises Ledare from the
public API. Dependencies run from framework tests to blocks to Ledare.

After a Ledare change or a block diagram edit, also run
`bazel test //framework_tests/...` when your test invocation would omit it. See
[Framework tests](framework_tests/README.md).

## Layout and reports

For layout changes, fix opens and shorts reported by `finish` before DRC and
LVS, and inspect the rendered layout. See
[Layout failures](docs/layout.md#when-a-layout-fails),
[Looking at a layout](docs/writing_a_block.md#looking-at-a-layout), and
[Layout internals](docs/internal/layout.md) for profiling and internal golden
suites.

Build the requested inspection artifact when needed. The guides show the
[schematic view](docs/schematic_format.md#the-interactive-view),
[parameters view](docs/writing_a_block.md#looking-at-parameters-and-requirements)
and [sign-off view](docs/writing_a_block.md#sign-off-tables). Render sign-off,
qualification and measured-area tables from build outputs when useful for
review. See
[Rendering the tables](docs/writing_a_block.md#rendering-the-tables).

## Scratch code

Use the ignored root `scratch/` for probes and one-off experiments. Tag scratch
targets `manual` and `no-typecheck`. Use `//blocks/<block>` for finished blocks
and `//blocks/<block>:<block>_library` for unfinished blocks. Use `bazel run` or
build with `--build_runfile_links` before running directly from `bazel-bin`.

## Linting and formatting

Use `bazel run //:format.check -- <paths>` to check formatting and
`bazel run //:format -- <paths>` to fix it. For Markdown changes, also run
`bazel build //tools/lint:markdown_links`. The full lint build is
`bazel build --config=lint //...`. See the format-specific checks for
[stick diagrams](docs/stick_format.md#reading-and-checking) and
[benches and specs](docs/bench_format.md#formatting). See
[Commands](docs/internal/commands.md) for the repository's build, lint,
formatting and dependency-locking commands.

## Conventions

- Annotate every Python function. ty treats warnings as errors.
- Use protobuf for Ledare data formats, with `.txtpb` for human-authored and
  human-readable files and `.binpb` for binary data. Put each proto in the
  package that owns the format. Use the dedicated authored formats for
  schematics, layouts, benches and specs. Keep JSON and YAML out of Ledare's own
  file formats.
- Block code has no side effects, including file or network I/O, subprocesses,
  reads of environment variables, or unseeded randomness. Declare simulations
  through the framework.
