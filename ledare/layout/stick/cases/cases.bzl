# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a test of another package that draws Stick's diagrams in its process
is given, as this package's own tests are (BUILD.bazel's `_STICK_ARGS` and
`_STICK_DATA`): its diagrams, the cases' descriptor set and Stick's programs,
each by its rlocation path, which fixture_goldens.configured reads, and the
drawing program, which this package's own tests take as a test-only data
dependency (`draw_for_tests`), linking nothing of ledare/layout/draw's."""

_DESCRIPTORS = "//ledare/layout/stick/cases:cases_descriptors"

_PROGRAM_ARGS = [
    "--stick-declarations=$(rlocationpath //ledare/layout/stick:stick_declarations)",
    "--stick-expand=$(rlocationpath //ledare/layout/stick:stick_expand)",
    "--stick-check=$(rlocationpath //ledare/layout/stick/frontend:stick_check)",
    "--pdk-descriptors=$(rlocationpath //ledare/layout/stick/frontend:pdk_descriptors)",
    # The drawing program, by which a drawer in the test's process draws a
    # cell, as the build's actions do.
    "--draw=$(rlocationpath //ledare/layout/draw)",
]

_PROGRAM_DATA = [
    "//ledare/layout/stick:stick_declarations",
    "//ledare/layout/stick:stick_expand",
    "//ledare/layout/stick/frontend:pdk_descriptors",
    "//ledare/layout/stick/frontend:stick_check",
    "//ledare/layout/draw",
]

def stick_args(diagrams, descriptors = _DESCRIPTORS):
    """The test's arguments for its diagrams and Stick's programs.

    Args:
      diagrams: Labels of the `.stk` files that the test draws.
      descriptors: The descriptor set that types the diagrams' formulas,
        which holds the parameters' messages of the schematics that the
        test draws from them: the cases', with `CaseParameters`,
        `units.Length` and `NoParameters`, by default.

    Returns:
      Each diagram's argument, then the descriptor set's and the programs'.
    """
    return ["--diagram=$(rlocationpath %s)" % d for d in diagrams] + [
        "--descriptors=$(rlocationpath %s)" % descriptors,
    ] + _PROGRAM_ARGS

def stick_data(diagrams, descriptors = _DESCRIPTORS):
    """The test's data for its diagrams and Stick's programs.

    Args:
      diagrams: Labels of the `.stk` files that the test draws.
      descriptors: The descriptor set that types them, as `stick_args`
        takes it.

    Returns:
      The diagrams, the descriptor set and the programs.
    """
    return list(diagrams) + [descriptors] + _PROGRAM_DATA
