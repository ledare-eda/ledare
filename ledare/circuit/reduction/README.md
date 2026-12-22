<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# Symmetry-aware PEX reduction

Parasitic extraction (PEX) can turn a single schematic wire into hundreds of
resistors and capacitors. The [wiring reducer](wiring.rs) replaces parts of that
network with smaller passive circuits so the simulator has fewer node voltages
to solve for at every time step. It works on a copy, keeping the extracted
devices, down to individual transistor fingers and capacitor units.

The aim is to minimize mismatch introduced by reduction while retaining the
mismatch in the layout. For example, two current mirror outputs can each be
accurate to within a fraction of a percent yet have the wrong **difference** in
current. Schematic matching and symmetry intents tell the reducer which contacts
matter together, even when the two routes look different. It can keep the
contacts on both sides and use each side's own extracted values. Averaging the
two sides would hide real imbalance.

The result is an approximation. An exact symmetry of the extraction stays exact,
but nothing bounds the error of a mismatch that the layout has. A wire or the
whole circuit can stay intact when a smaller model is unsuitable. The
[experiments](../../../docs/internal/rc_reduction.md) compare simulation time
and electrical errors against full extraction of the same layout.
