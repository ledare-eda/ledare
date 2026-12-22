# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two NMOS transistors M1 and M2 without a top-level `symmetric` intent, used
by the `edge_only` and `about_track` drawn fixtures in `mirror_y_columns_test`,
which intentionally exercise asymmetric track spacing or edge routing while
verifying exact geometric coordinates."""

ports([
    inp("inp"),
    inp("inn"),
    out("outp"),
    out("outn"),
    ground("vss"),
])

nmos("M1", "core", d = net("outp"), g = net("inp"), s = net("vss"), b = net("vss"), w = 80 * p().l, l = 4 * p().l, fingers = 8)
nmos("M2", "core", d = net("outn"), g = net("inn"), s = net("vss"), b = net("vss"), w = 80 * p().l, l = 4 * p().l, fingers = 8)
