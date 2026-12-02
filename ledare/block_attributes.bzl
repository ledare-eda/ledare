# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The checks of a block's and a variant's attributes that `ledare_block`
and `ledare_variant` make when their BUILD file loads: the attributes that
name processes, from which they take the target's processes, a parent's
`children`, and `layout_golden` / `golden_spdx`. Each returns its problem,
and the macro fails with it (ledare/ledare.bzl), so that
block_attributes_bzl_test.bzl can call it, as a BUILD file that fails to
load can't be a test's target. Each gives the first problem that it finds,
as a later one may read a value of the wrong type.
"""

load("//ledare/pdk:pdks.bzl", "PDKS")

visibility(["//ledare/..."])

def processes_of(name, attributes, variant = False):
    """The processes of a block or a variant, from its attributes.

    It checks the attributes that name processes first. `attributes` is a
    dict from each attribute's name to its value: `parameters_files`, whose
    keys are a block's processes, `requirements_files`, and `processes`,
    the processes on which the target states no file. A block's processes
    are the keys of `parameters_files` and then `processes`; a variant's
    the keys of `parameters_files`, `requirements_files` and then
    `processes`. Each must be a PDK of Ledare's, and `processes` names
    each once and none that a file names.

    Args:
      name: The block's or the variant's name.
      attributes: Dict from each attribute's name to its value.
      variant: Whether it is a variant's.

    Returns:
      A struct of `processes`, a list, and `problem`, a sentence that
      names the attribute and the target, or None; where `problem` is
      set, `processes` is empty.
    """
    stated = attributes.get("processes", [])
    if type(stated) != "list":
        return _refused("processes: %s's processes is a %s, not a list of PDK names" % (name, type(stated)))

    # A misspelled PDK would be a process of its own, and the one meant
    # would keep its file's values.
    for attribute in ("parameters_files", "requirements_files", "processes"):
        for pdk in attributes.get(attribute, {}):
            if pdk not in PDKS:
                return _refused("%s: %s names %s, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % (attribute, name, pdk, ", ".join(PDKS)))

    # `processes` names those on which the target states no file: a
    # block's parameters, a variant's either.
    named = ["parameters_files", "requirements_files"] if variant else ["parameters_files"]
    for index, pdk in enumerate(stated):
        if pdk in stated[:index]:
            return _refused("processes: %s names %s twice" % (name, pdk))
        for attribute in named:
            if pdk in attributes.get(attribute, {}):
                return _refused("processes: %s names %s, which its %s names: `processes` names the processes on which it states no file" % (name, pdk, attribute))

    # A variant's are the keys of its files and its `processes`, each one
    # of its block's, which its rules check.
    if variant:
        processes = []
        for attribute in ("parameters_files", "requirements_files", "processes"):
            processes += [pdk for pdk in attributes.get(attribute, {}) if pdk not in processes]
        if not processes:
            return _refused("%s names no process: a variant's processes are the keys of its parameters_files and requirements_files, and its processes, on which it keeps its block's as they are" % name)
        return struct(processes = processes, problem = None)

    # The PDKs, which the parameters and requirements name, in the order of
    # `parameters_files`.
    processes = list(attributes.get("parameters_files", {})) + stated
    if not processes:
        return _refused("%s has no parameters on any PDK: parameters_files and processes are empty" % name)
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

def layout_golden_problem(name, has_layout, layout_golden, golden_spdx, variant = False):
    """What is wrong with a target's `layout_golden` and `golden_spdx`.

    A block or variant pins a layout golden only when it sets `layout_golden`
    to the golden file's path within its package. Leaving it unset (`None`)
    omits `:<name>_layout_golden`. `golden_spdx` applies only when
    `layout_golden` is set.

    Args:
      name: The block's or variant's name.
      has_layout: Whether the target has a layout.
      layout_golden: Its `layout_golden`, or None.
      golden_spdx: Its `golden_spdx`, or None.
      variant: Whether it is a variant's.

    Returns:
      The problem, a sentence that names the attribute and the target, or
      None where the attributes are well formed.
    """
    if layout_golden != None:
        if type(layout_golden) != "string" or not layout_golden:
            return "layout_golden: %s's layout_golden is %r, not a relative golden file path within its package (e.g. \"%s_layout_golden.txtpb\")" % (name, layout_golden, name)
        parts = layout_golden.split("/")
        if (
            ":" in layout_golden or
            "*" in layout_golden or
            "?" in layout_golden or
            "[" in layout_golden or
            "" in parts or
            "." in parts or
            ".." in parts
        ):
            return "layout_golden: %s's layout_golden is %r, not a relative golden file path within its package (e.g. \"%s_layout_golden.txtpb\")" % (name, layout_golden, name)
        if not has_layout:
            if variant:
                return "layout_golden: %s states has_layout = False, so it has no layout, whose layout_golden this would be" % name
            return "layout_golden: %s has no layout, whose golden this would be" % name
    if golden_spdx != None:
        if not has_layout:
            return "golden_spdx: %s has no layout golden to write a notice into" % name
        if layout_golden == None:
            return "golden_spdx: %s sets golden_spdx without layout_golden; set `layout_golden = \"%s_layout_golden.txtpb\"` to pin a layout golden, or omit golden_spdx" % (name, name)
    return None
