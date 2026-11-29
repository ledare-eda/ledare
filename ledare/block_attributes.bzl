# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The checks of a block's and a variant's attributes that `ledare_block`
and `ledare_variant` make when their BUILD file loads: the attributes
keyed by process, from which they take the target's processes, and a
parent's `children`. Each returns its problem, and the macro fails with it
(ledare/ledare.bzl), so that block_attributes_bzl_test.bzl can call it,
as a BUILD file that fails to load can't be a test's target. Each gives
the first problem that it finds, as a later one may read a value of the
wrong type.
"""

load("//ledare/pdk:pdks.bzl", "PDKS")

visibility(["//ledare/..."])

def processes_of(name, attributes, variant = False):
    """The processes of a block or a variant, from its attributes.

    It checks the attributes that are keyed by process first.
    `attributes` is a dict from each attribute's name to its value:
    `parameters_files` and `parameters`, whose keys are a block's
    processes, in the order of `parameters_files`, and `requirements_files`
    and `requirements`; a variant's processes are the keys of all four, in
    that order. Each key must be a PDK of Ledare's, and each value of
    `parameters` and `requirements` a dict.

    Args:
      name: The block's or the variant's name.
      attributes: Dict from each attribute's name to its value.
      variant: Whether it is a variant's.

    Returns:
      A struct of `processes`, a list, and `problem`, a sentence that
      names the attribute and the target, or None; where `problem` is
      set, `processes` is empty.
    """
    for attribute in ("parameters", "requirements"):
        inline = attributes.get(attribute, {})
        if type(inline) != "dict":
            return _refused("%s: %s's %s is a %s, not a dict from PDK name to a dict of values" % (attribute, name, attribute, type(inline)))
        for pdk, values in inline.items():
            if type(values) != "dict":
                return _refused("%s: %s's %s on %s is a %s, not a dict of values" % (attribute, name, attribute, pdk, type(values)))

    # A misspelled PDK would be a process of its own, and the one meant
    # would keep its file's values.
    for attribute, by_pdk in attributes.items():
        for pdk in by_pdk:
            if pdk not in PDKS:
                return _refused("%s: %s names %s, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % (attribute, name, pdk, ", ".join(PDKS)))

    # A variant's are the keys of its dictionaries, each one of its
    # block's, which its rules check.
    if variant:
        processes = []
        for attribute in ("parameters_files", "parameters", "requirements_files", "requirements"):
            processes += [pdk for pdk in attributes[attribute] if pdk not in processes]
        if not processes:
            return _refused("%s names no process: a variant's processes are the keys of its parameters_files, parameters, requirements_files and requirements, where {} keeps a process as its block has it" % name)
        return struct(processes = processes, problem = None)

    # The PDKs, which the parameters and requirements name, in the order of
    # `parameters_files`.
    parameters_files = attributes["parameters_files"]
    processes = list(parameters_files) + [pdk for pdk in attributes["parameters"] if pdk not in parameters_files]
    if not processes:
        return _refused("%s has no parameters on any PDK: parameters_files and parameters are empty" % name)
    return struct(processes = processes, problem = None)

def _refused(problem):
    """What `processes_of` gives for `problem`: no processes."""
    return struct(processes = [], problem = problem)

def children_problem(name, children):
    """What is wrong with a parent's `children`.

    It must map fields to targets, one target a field: a field of the
    parent's parameters, a message, is filled in by one block's target,
    its label.

    Args:
      name: The block's name.
      children: Its `children`.

    Returns:
      The problem, a sentence that names the attribute and the target, or
      None where `children` is a dict from strings to strings.
    """
    if type(children) != "dict":
        return "children: %s's children is a %s, not a dict from a field of its parameters to a block's target" % (name, type(children))
    for field, target in children.items():
        if type(field) != "string" or type(target) != "string":
            return "children: %s's children maps %r to %r: a field of its parameters, a message, is filled in by one block's target, its label" % (name, field, target)
    return None
