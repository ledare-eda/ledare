# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetry check's parasitic rules of matched groups: what its program
(mirror.py, through check.py) and its test's verdict (signoff/reading.py)
share, in a library of their own, so that the test, and the other tests of
a layout's checks, which share its program, load none of what measures, nor
numpy and scipy, which the check's measuring uses (decisions/signoff.md, "No
action's program contains a test's judging code";
signoff/matching/matching_rules.py holds the matching check's alike, and
names a group, `group_name`)."""

from __future__ import annotations

from ledare.circuit import circuit_pb2

# The parasitic rules of matched groups, by the name that reports give
# them, their intents' words (ledare/circuit/match_properties.rs), with the
# explicit proto intents that ask for them. A target lists the coupling's
# shortfalls under `symmetry` in its `known_violations`,
# "M1+M2: equal_coupling_per_unit", and the drops', a check of their own,
# under `drops`, by group, "M1+M2".
DROPS = "wiring_drop_match"
COUPLING = "equal_coupling_per_unit"
RULES = {
    DROPS: circuit_pb2.MatchGroup.WIRING_DROP_MATCH,
    COUPLING: circuit_pb2.MatchGroup.EQUAL_COUPLING_PER_UNIT,
}
