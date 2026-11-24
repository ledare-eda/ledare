"""What a test of another package that draws Stick's diagrams in its process
is given, as this package's own tests are (BUILD.bazel's `_STICK_ARGS` and
`_STICK_DATA`): its diagrams, the cases' descriptor set and Stick's programs,
each by its rlocation path, which fixture_goldens.configured reads."""

_PROGRAM_ARGS = [
    "--descriptors=$(rlocationpath //ledare/layout/stick/cases:cases_descriptors)",
    "--stick-declarations=$(rlocationpath //ledare/layout/stick:stick_declarations)",
    "--stick-expand=$(rlocationpath //ledare/layout/stick:stick_expand)",
    "--stick-check=$(rlocationpath //ledare/layout/stick/frontend:stick_check)",
    "--pdk-descriptors=$(rlocationpath //ledare/layout/stick/frontend:pdk_descriptors)",
]

_PROGRAM_DATA = [
    "//ledare/layout/stick/cases:cases_descriptors",
    "//ledare/layout/stick:stick_declarations",
    "//ledare/layout/stick:stick_expand",
    "//ledare/layout/stick/frontend:pdk_descriptors",
    "//ledare/layout/stick/frontend:stick_check",
]

def stick_args(diagrams):
    """The test's arguments for its diagrams and Stick's programs.

    Args:
      diagrams: Labels of the `.stk` files that the test draws.

    Returns:
      Each diagram's argument, then the programs' and the descriptor set's.
    """
    return ["--diagram=$(rlocationpath %s)" % d for d in diagrams] + _PROGRAM_ARGS

def stick_data(diagrams):
    """The test's data for its diagrams and Stick's programs.

    Args:
      diagrams: Labels of the `.stk` files that the test draws.

    Returns:
      The diagrams, the programs and the descriptor set.
    """
    return list(diagrams) + _PROGRAM_DATA
