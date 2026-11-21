"""What the mismatched parent's targets state alike: the parent and its
variants in this package and in ./elsewhere."""

load("//ledare:users.bzl", "USERS")

visibility(USERS)

# Why a test block's electromigration and voltage tests check nothing: its
# spec declares no DC state and no activity (no_operating_point,
# no_activity), so each test requires its target to say so.
NOTHING_TO_READ = "a test block, which no bench biases or drives: its spec declares no DC state and no activity"

# The single cuts that the parent and its variants decline: the child's a
# and b, whose vias the lowering finds no room to double, and every port
# that the parent joins by one cut.
PARENT_SINGLE_CUTS = {
    "gf180mcuD": {"redundant_cuts": {
        "a: via1": {
            "at_most": 1,
            "why": "the lowering finds no room for a second cut at their vias",
        },
        "a: via2": {
            "at_most": 1,
            "why": "the lowering finds no room for a second cut at their vias",
        },
        "a: via3": {
            "at_most": 1,
            "why": "the parent joins the ports by one cut, as the fixture draws it",
        },
        "b: via1": {
            "at_most": 1,
            "why": "the lowering finds no room for a second cut at their vias",
        },
        "b: via2": {
            "at_most": 1,
            "why": "the lowering finds no room for a second cut at their vias",
        },
        "b: via3": {
            "at_most": 1,
            "why": "the parent joins the ports by one cut, as the fixture draws it",
        },
        "g: via3": {
            "at_most": 1,
            "why": "the parent joins the ports by one cut, as the fixture draws it",
        },
        "s: via3": {
            "at_most": 1,
            "why": "the parent joins the ports by one cut, as the fixture draws it",
        },
    }},
}
