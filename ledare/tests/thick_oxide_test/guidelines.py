# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guidelines deck's outputs that gf180mcuD's thick-oxide fixtures may
report, as its core layouts report them, and no other.

They are the package's cut-enclosure guidelines (third_party/drc/gf180mcuD/
rules.txtpb): CO.6iii, "Metal1 enclosure of contacts on all sides", Vn.3iii
and Vn.4iii, the metals' enclosure of each via on all sides, and DMF.5,
"Route end pads", each of a cut and the conductor that it lands on. Ledare's
routing draws a cut's metal at the least enclosure on two sides where the
guideline's all-around enclosure doesn't fit, and G13's sign-off check
judges each such finding (decisions/signoff.md, "G13's check reads the
finished cell apart from the width pass, ..."); every gf180mcuD layout of
Ledare's reports some, a frame of core devices beside another
(`two_core`) among them. A 6 V figure's guideline or Dualgate's is none of
them, so a thick-oxide frame that broke one is caught."""

from __future__ import annotations

CUT_ENCLOSURE_GUIDELINES: frozenset[str] = frozenset(
    {
        "CO.6iii",
        "V1.3iii",
        "V1.4iii",
        "V2.3iii",
        "V2.4iii",
        "V3.3iii",
        "V3.4iii",
        "V4.3iii",
        "V4.4iii",
        "DMF.5_Contact_Poly2",
        "DMF.5_Via1_Metal1",
        "DMF.5_Via1_Metal2",
        "DMF.5_Via2_Metal2",
        "DMF.5_Via2_Metal3",
        "DMF.5_Via3_Metal3",
        "DMF.5_Via3_Metal4",
        "DMF.5_Via4_Metal4",
        "DMF.5_Via4_Metal5",
    }
)
