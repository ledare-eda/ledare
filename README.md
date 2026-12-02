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
and Apple Silicon macOS.

> Ledare is alpha-quality software that evolves quickly and has frequent
> breaking API changes. It is not recommended for tape-out without independent
> verification.

## Architecture: the Block

The atomic unit of Ledare is the **block**—an amplifier, comparator, current
mirror, capacitor array, or a larger circuit composed from qualified child
blocks. Every part of a block is plain text under version control, with a clear
separation of responsibilities:

| Part | Format | Responsibility |
| -- | -- | -- |
| **Schematic** | `.schi` or `.schi.star` | Circuit topology, parameterized sizing formulas, and explicit design intent (symmetry, matching, coupling, aging) |
| **Parameters & requirements** | `.txtpb` (per PDK) | Design choices (sizes, finger counts) kept separate from fixed pass/fail requirements and operating conditions |
| **Test bench & spec** | `.bench`, `.spec` | Declared SPICE simulations and assertions with measured margins, run identically pre- and post-layout |
| **Layout** | `.stk` or `.stk.star` | Device rows, matching structure, and relative routing constraints, lowered to PDK-legal GDS |

Because every part is declarative, pure, and version-controlled, a single Bazel
command builds the circuit, lowers its layout, extracts parasitics, and verifies
every claim—producing diffs you can review and cached results you can reproduce
across machines.

![Interactive schematic and intent view of miller_ota on sky130A](docs/images/miller_ota_schematic.png)

*Interactive HTML schematic view of [`blocks/miller_ota`](blocks/miller_ota) on
`sky130A`, inspecting a declared `precise_match(["M1", "M2"])` intent alongside
its rationale.*

## Layouts as constrained stick diagrams

Manually drawing raw GDS polygons is painful for both engineers and agents
because dozens of implicit design tradeoffs are baked into every coordinate.
Ledare instead expresses layouts in a stick-diagram language (`.stk`, or
procedural Starlark `.stk.star`) that captures logical topology and relative
constraints—device rows, interdigitation and common-centroid patterns, column
and track ordering, wire widths, and layout techniques. A constraint solver
lowers that representation into PDK-legal mask geometry.

| Logical stick diagram | Lowered physical mask |
| -- | -- |
| ![Logical stick-diagram layout of miller_ota on sky130A](docs/images/miller_ota_layout_logical.png) | ![Lowered physical mask layout of miller_ota on sky130A](docs/images/miller_ota_layout_mask.png) |

*The same `miller_ota` layout shown in Ledare's HTML viewer: logical topology
and constraints on the left, solver-generated `sky130A` mask geometry on the
right.*

## Verification, sweeps, and sign-off

Once a block is declared in this form, Ledare runs an end-to-end verification
loop automatically:

- **Physical and electrical sign-off:** DRC, LVS, opens/shorts/dangling metal,
  electromigration, hot-carrier/aging checks, and independent checks that the
  drawn layout actually honors the schematic's declared symmetry and matching
  intent (passing simulation never waives a matching requirement).
- **Pre- and post-layout specs:** PVT corners, Monte Carlo mismatch with
  statistical confidence bounds, and cross-die gradients—checked against the
  same requirements before and after parasitic extraction, plus automated
  parameter sweeps against those fixed requirements.
- **Explicit exceptions:** accepted shortfalls must be recorded with reasons
  rather than silently ignored, and unfinished blocks cannot be composed into
  parent blocks.

![Post-layout specification and Monte Carlo view of miller_ota on sky130A](docs/images/miller_ota_spec.png)

*Qualification view of `miller_ota` comparing pre- and post-layout margins
across PVT conditions, with the Monte Carlo offset distribution expanded.*

<!-- Sign-off HTML view screenshot to be added once regenerated. -->

## Engineers and coding agents

Ledare is intended for engineers designing real analog circuits *with* coding
agents—not analog "vibe-coding." Explicit specs, declared intents, and
reproducible end-to-end verification give agents an objective score to iterate
against rather than guessing in the dark, while engineers set requirements,
review diffs, and inspect results.

Today Ledare is code-first. Editing rich layout constraint files by hand is
tedious for humans, while coding agents reason well about this logical topology,
so in practice agents currently do most of the block authoring and editing.
Ledare's interactive HTML viewers (schematic, logical and mask layout,
parameters, spec, and sign-off) make those designs easy for humans to inspect
and review; a dedicated GUI IDE for interactive human editing is a long-term
goal.

## Getting started

To start using Ledare in your own project, follow the quick-start guide in
[project_template/README.md](project_template/README.md).

## Exploring this repository

- [`ledare/`](ledare) — the reusable framework, rules, solver, checkers, and
  viewers (consumed as a Bazel module).
- [`blocks/`](blocks/README.md) — example analog blocks on SKY130 and GF180MCU,
  including OTAs, StrongARM and double-tail comparators, capacitor and
  current-steering DACs, folded-cascode and Miller OTAs, and a buck power stage.
- [`docs/concepts.md`](docs/concepts.md) — deeper overview of Ledare's design
  model, intents, PDKs, and verification rules.
- [`docs/agents.md`](docs/agents.md) — task-oriented reading map of all user
  guides for both humans and coding agents.
