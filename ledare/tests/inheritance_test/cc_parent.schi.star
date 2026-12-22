# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent for contact_coverage inheritance:
- `d_only` connects solely to X2 (`cc_leaf`) -> wholly inherited `d_only: diff`;
- `d_shared` connects to mirrored X1 (`cc_leaf`, wide gap) AND parent's own
  `M_OWN` (narrower gap) -> mixed `d_shared: diff` where parent pins only its
  own smaller residual ratio."""

ports([ground("vss"), inout("d_shared"), inout("d_only"), inp("g")])

instance("X1", child("leaf"), vss = net("vss"), d = net("d_shared"), g = net("g"))
instance("X2", child("leaf"), vss = net("vss"), d = net("d_only"), g = net("g"))
nmos("M_OWN", "core", d = net("d_shared"), g = net("g"), s = net("vss"), b = net("vss"), w = p().w, l = p().l, fingers = 1)
