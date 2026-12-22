<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare

Ledare (Swedish for *conductor*) is an open-source, integrated EDA environment
for analog integrated circuit design. Rather than a single point tool like a
schematic editor or layout viewer, it aims for the end-to-end scope of an
integrated suite such as Virtuoso—reimagined from the ground up around software
engineering workflows, reproducible builds, and coding agents.

Everything is built on open-source PDKs (SKY130 and GF180MCU) and open-source
engines (ngspice, Magic, KLayout, Netgen, and OR-Tools), fetched and run
hermetically by Bazel with no host-installed EDA tools. Works on Linux x86-64
and Apple Silicon running macOS 15 or newer.

> Ledare is alpha-quality software that evolves quickly and has frequent
> breaking API changes. It is not recommended for tape-out without independent
> verification and sign-off.

## Design workflow

You define the circuit, its layout, and the tests it must pass in text files
under version control. A single build command generates the physical layout and
checks the circuit against your requirements before and after layout. You can
review changes as diffs and inspect the circuit, layout, and simulation results
in interactive HTML viewers.

You can ask a coding agent to explore alternative designs or investigate
problems. For example:

- “Would a folded-cascode amplifier meet these requirements at lower power?
  Implement one and compare it with the existing design.”
- “This amplifier meets its settling-time requirement before layout but fails
  after layout. Find out why and propose a fix.”

The agent can work across schematics, layouts and simulations, while you review
the design decisions and their consequences.

## Getting started

The [quick-start guide](project_template/README.md) shows how to set up a
project and use a single prompt to ask Claude Code to design, lay out, and
verify an amplifier.

## Architecture: the Block

The atomic unit of Ledare is the **block**—an amplifier, comparator, current
mirror, capacitor array, or a larger circuit composed from qualified child
blocks. Every part of a block is plain text under version control, with a clear
separation of responsibilities:

| Part | Format | Responsibility |
| -- | -- | -- |
| **Schematic** | [Drawn schematic](docs/schematic_format.md) or [procedural script](docs/schematic_scripts.md) | Circuit topology, parameterized sizing formulas, and explicit [design intent](docs/intents.md) (symmetry, matching, coupling, aging) |
| **Parameters & requirements** | [Protobuf text](docs/writing_a_block.md#parameters) (per PDK) | Parameterize a block like a PCell (device sizes, finger counts) separately from the fixed requirements and operating conditions that judge it |
| **Verification** | [Bench and spec data](docs/bench_format.md) | A reusable test bench and spec pair: benches define how to measure circuit behavior in SPICE (gain, bandwidth, settling, offset), and specs check those measurements against the block's requirements, both before and after layout |
| **Layout** | [Stick diagram](docs/stick_format.md) or [procedural layout](docs/procedural_layouts.md) | Device rows, matching structure, and relative routing constraints, compiled into PDK-legal GDS |

Because every part is declarative, pure, and version-controlled, a single Bazel
command builds the circuit, compiles its layout, extracts parasitics, and runs
verification and sign-off—producing diffs you can review and cached results you
can reproduce across machines.

<img src="docs/images/miller_ota_schematic.webp" alt="Interactive schematic and intent view of miller_ota on sky130A" width="728">

*Interactive HTML schematic view of [`blocks/miller_ota`](blocks/miller_ota) on
`sky130A`, inspecting a declared
[`precise_match([part("M1"), part("M2")])`](docs/intents.md#matching-helpers-and-overrides)
intent alongside its rationale.*

## Layouts as constrained stick diagrams

Manually drawing raw GDS polygons is painful for both engineers and agents
because dozens of implicit design tradeoffs are baked into every coordinate.
Ledare instead expresses layouts at a higher level—either as a plain
[stick diagram](docs/stick_format.md) (`.stk`), suited to most blocks, that
states device rows, interdigitation and common-centroid patterns, column and
track ordering, wire widths, and layout techniques, or as a
[procedural layout](docs/procedural_layouts.md) (`.stk.star`) that generates the
same underlying placement and routing constraints programmatically for
parameterized structures like arrays. A constraint solver compiles that
representation into PDK-legal mask geometry.

| Logical stick diagram | Compiled physical mask |
| -- | -- |
| ![Logical stick-diagram layout of miller_ota on sky130A](docs/images/miller_ota_layout_logical.webp) | ![Compiled physical mask layout of miller_ota on sky130A](docs/images/miller_ota_layout_mask.webp) |

*The same `miller_ota` layout shown in Ledare's HTML viewer: logical topology
and constraints on the left, solver-generated `sky130A` mask geometry on the
right.*

## Verification, sweeps, and sign-off

Once a block is declared in this form, Ledare runs its verification and sign-off
loop automatically—and lets you sweep parameter variants against the same fixed
requirements:

- **Pre- and post-layout verification:** runs the block's test benches and
  checks their measurements against its spec across PVT corners, Monte Carlo
  mismatch with statistical confidence bounds, and cross-die gradients—both
  before and after parasitic extraction.
- **Parameter sweeps:** separate [sweep targets](docs/sweeps.md#quick-start)
  (`ledare_sweep`) evaluate grids or lists of parameter variants against the
  same fixed requirements—optionally all the way through layout, extraction,
  verification, and sign-off—while reusing cached simulations across variants.
- **Physical and electrical sign-off:** DRC, LVS, opens/shorts/dangling metal,
  electromigration, hot-carrier checks, and independent checks that the drawn
  layout actually honors the schematic's declared symmetry and matching intent
  (passing simulation never waives a matching requirement).
- **Explicit exceptions:** accepted shortfalls must be recorded with reasons
  rather than silently ignored, and unfinished blocks cannot be composed into
  parent blocks.

| Verification view | Sign-off view |
| -- | -- |
| ![Post-layout verification and Monte Carlo view of miller_ota on sky130A](docs/images/miller_ota_spec.webp) | ![Sign-off view of miller_ota on sky130A](docs/images/miller_ota_signoff.webp) |

*Verification view of `miller_ota` on `sky130A` (left, comparing pre- and
post-layout margins across PVT conditions with the Monte Carlo offset
distribution expanded) alongside its sign-off view (right, summarizing physical,
electrical, and intent checks).*

## Engineers and coding agents

Ledare is intended for engineers designing real analog circuits with the help of
coding agents. Explicit specs, declared intents, and reproducible verification
and sign-off give agents an objective score to iterate against, while engineers
set requirements, review diffs, and inspect results. Together, this makes
non-trivial iterations fast—it becomes practical to explore topology variations
and take them all the way through layout, extraction, and sign-off in a tight
loop.

Today Ledare is code-first. Editing rich layout constraint files by hand is
tedious for humans, while coding agents reason well about this logical topology,
so in practice agents currently do most of the block authoring and editing.
Ledare's interactive HTML viewers (schematic, logical and mask layout,
parameters, verification, and sign-off) make those designs easy for humans to
inspect and review; a dedicated GUI IDE for interactive human editing is a
long-term goal.

## Exploring this repository

- [`ledare/`](ledare) — the reusable framework, rules, solver, checkers, and
  viewers (consumed as a Bazel module).
- [`blocks/`](blocks/README.md) — example analog blocks on SKY130 and GF180MCU,
  including five-transistor, folded-cascode, and Miller OTAs, StrongARM and
  double-tail comparators, capacitor and current-steering DACs, and a buck power
  stage.
- [`docs/concepts.md`](docs/concepts.md) — deeper overview of Ledare's design
  model, intents, PDKs, and sign-off rules.
- [`docs/agents.md`](docs/agents.md) — task-oriented reading map of all user
  guides for both humans and coding agents.
