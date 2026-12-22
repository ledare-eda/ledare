# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A preset's `without` that leaves out each of its geometric intents."""

ports([inout("a"), inout("b")])

capacitor("C1", "mim", a = net("a"), b = net("b"), w = 6000, l = 6000)
capacitor("C2", "mim", a = net("a"), b = net("b"), w = 6000, l = 6000)

intents([
    minimal_match(
        [part("C1"), part("C2")],
        without = ["unit_devices", "gate_direction", "proximity", "same_well", "same_contact_positions"],
    ),
])
