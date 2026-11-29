# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""What the blocks' specs assume about the process beyond what its PDK
publishes. Every spec reads it here, so that the blocks on one die don't
each assume a process of their own."""

from __future__ import annotations

# The gradients across the die that every spec assumes, per PDK, which
# neither PDK publishes: of threshold voltage, in V/m (10 is 10 mV/mm), and
# of current factor, in %/mm, each polarity a gradient of its own, in any
# direction. 10 mV/mm is ten times the threshold gradient that the double
# tail's README calls large, so that a picture that cancels gradients only
# by a small one's grace doesn't pass. Nor does either PDK give a gradient
# of current factor. A spec bounds what its measurement changes per unit
# of gradient by the share of its budget that it gives each gradient, over
# the gradient assumed here (see blocks/README.md, "Gradients").
THRESHOLD_GRADIENT_V_PER_M = {"sky130A": 10.0, "gf180mcuD": 10.0}
CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM = {"sky130A": 1.0, "gf180mcuD": 1.0}
