<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Routing integration status

The supported direction is Python that records a chosen physical construction:
named native terminals, straight wires, vias, paths, collectors, transformed
groups and local spatial orders. Expansion and metric lowering implement those
choices; expensive topology exploration belongs above them. Body structures,
including guard rings, remain device/placement work.

The original experiments and integration plan are preserved at `b5873ab`
(`t3/routing-research-checkpoint`), under
`docs/proposals/layout_structure/integration.md`. Resume supported work from
this page and [routing.md](../../lowering.md), not the archived private
adapters.

| Slice | Status and supported boundary |
| -- | -- |
| 1. Routing core (commit 4a3e4feb5) | Typed constructions, graph expansion, explicit orders/transforms and metric lowering on placed terminals; physical regression fixtures on both PDKs |
| 2. Native placement (commit 53f7c1561) | `Layout.place_rows` shares rows-owned device/body primitives and supplies named bindings with explicit orientation and minimum gaps |
| 3. First block (commit bc55e9fe5) | Current mirror uses authored routing, with [discrete qualification points](../../../blocks/current_mirror/qualification/README.md) |
| 4. Optional assistance and inspection (commit 1782b8eea) | Validated net queries, actual row declarations, pure union-based geometric reports and a complete native-row example; no block default changes |
| 5. Mirror bank | Complete block-owned authored routing and public native placement; balanced crossing and surrounding collectors, now drawn from its picture, with [full-spec qualification](../../../blocks/mirror_bank/qualification/README.md) |
| 6. Double-tail adoption | Complete block-owned plain-pair construction on both PDKs, with full-spec qualification; now drawn from its [picture](../../../blocks/double_tail/README.md#layout), the authored construction kept beside it as the example of routes that depend on the parameters, and the rows-engine layout and the other crossings removed |
| OTA construction and adoption | The [routing picture](../../../blocks/ota/README.md#layout), its M3 trunk the output, on public native rows is the layout of `ota` and `ota_fast` after their unchanged specs, DRC, LVS, symmetry and matching on both PDKs; the rows-engine layout and the branch outputs were removed |
| Voltage divider | Authored M1 joints between placed resistor terminals, the first block without transistor rows, with native M1 pins; now drawn from its [pictures](../../../blocks/voltage_divider/README.md#layout) on a row of resistors, one for each chain that its targets declare ([composition.md](composition.md), step 3), with M3 pins that a parent's `connect` joins, the authored construction kept beside them with its M1 pins as the small example of authored routing on passive terminals; the M3-column construction was removed; [qualification](../../../blocks/voltage_divider/qualification/README.md) |
| StrongARM adoption | The [routing picture](../../../blocks/strongarm/README.md#the-pictures-layout) is the default on both PDKs after the unchanged spec, DRC, LVS, symmetry and matching, and stands on a SAR ADC's DAC; the rows-engine layout was removed, and the four tracks' picture is the one alternative |
| Power switch | A new block whose [routing picture](../../../blocks/power_switch/README.md#widths) states its supplies' wire widths and native placement its rail's, on both PDKs, with its spec after layout, DRC and LVS: the first block that sizes its wires |
| Preamplifier adoption | The [routing picture](../../../blocks/preamp/README.md#layout) is the layout on gf180mcuD, its one PDK, after the unchanged spec, DRC, LVS, symmetry and matching; the rows-engine layout was removed |

The
[double-tail comparator](../../../blocks/double_tail/qualification/README.md) is
drawn from its pictures on public native placement, after full pre/post-layout
qualification on both PDKs, including Monte Carlo, gradients and delayed clocks;
SKY130's 7/28 um PMOS sizing resolved the old timing failure without changing
the spec. Its authored construction stays beside the pictures, with DRC, LVS,
symmetry and matching checks and a geometry golden.

The archived comparator's selected measurements were not full qualification; the
block's current qualification documents the new evidence.

Baseline generation and a persistent routing schema can follow a concrete
consumer. Python source remains the author-facing artifact; inspection reports
and retained objects are useful without recovering arbitrary source structure.
