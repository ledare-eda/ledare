# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The checks of a block's and a variant's attributes that `ledare_block`
and `ledare_variant` make when their BUILD file loads, beyond the types that
Bazel checks of a symbolic macro's attributes: its name, which doesn't end
in `_library`; the attributes that name processes, from which they take the
target's processes; and `layout_golden` / `golden_spdx`; and how a label is written in the messages. Each returns its
problem, and the macro fails with it (ledare/ledare.bzl), so that
block_attributes_bzl_test.bzl can call it, as a BUILD file that fails to
load can't be a test's target. Each gives the first problem that it finds.
"""

visibility(["//ledare/..."])

def written(label, here, file = True):
    """`label` as the BUILD file of `here`'s package would write it.

    A symbolic macro's label attribute reaches its implementation as a
    `Label`, which the messages name as a BUILD file names it: a file of the
    package by its name (`inverter.stk`, `golden/ota.txtpb`), a target of
    the package as `:name`, and another package's by its label.

    Args:
      label: The Label.
      here: A Label of the calling package, as the target's own.
      file: Whether a label of the package is a file's, written without
        `:`.

    Returns:
      The label's text.
    """
    if label.repo_name == here.repo_name and label.package == here.package:
        return label.name if file else ":" + label.name
    if not label.repo_name:
        return "//%s:%s" % (label.package, label.name)
    return str(label)

def in_package(label, here):
    """Whether `label` is of the package of `here`, a Label of the calling package."""
    return label.repo_name == here.repo_name and label.package == here.package

def library_name_problem(name):
    """Why `name` can't name a block or a variant, or None.

    An unfinished block or variant, or one without a spec, is
    `<name>_library`, and its checks, pools and layout are declared under
    `<name>` (`_library` in ledare/ledare.bzl). A look of a target whose
    name ends in `_library` finds them under the name without the suffix
    (`block_name` in ledare/block_targets.bzl). A block or variant named so
    would have its own declared under its whole name, and a look of it
    would read another target's, so no name ends in `_library`.

    Args:
      name: The name of a block, a variant or a sweep's variant.

    Returns:
      The problem, which names the target, or None.
    """
    if name.endswith("_library"):
        return "%s: a block's or a variant's name doesn't end in `_library`, which names the library of an unfinished target, whose checks are under its name without the suffix, `%s`: name it otherwise" % (name, name.removesuffix("_library"))
    return None

def processes_of(name, attributes, pdks = None, variant = False):
    """The processes of a block or a variant, from its attributes.

    It checks the attributes that name processes first. `attributes` is a
    dict from each attribute's name to its value: `parameters_files`, whose
    keys are a block's processes, `requirements_files`, and `processes`,
    the processes on which the target states no file. A block's processes
    are the keys of `parameters_files` and then `processes`; a variant's
    the keys of `parameters_files`, `requirements_files` and then
    `processes`. For a block, each must be a key of its `pdks` table; for a
    variant, analysis holds each to its base block's processes. `processes`
    names each once and none that a file names.

    Args:
      name: The block's or the variant's name.
      attributes: Dict from each attribute's name to its value.
      pdks: For a block (`variant = False`), the block's `pdks` table (dict
        or list of short names). Unused for a variant.
      variant: Whether it is a variant's.

    Returns:
      A struct of `processes`, a list, and `problem`, a sentence that
      names the attribute and the target, or None; where `problem` is
      set, `processes` is empty.
    """
    stated = attributes.get("processes", [])

    if not variant:
        if not pdks:
            return _refused("pdks: %s has no PDKs: pass `pdks = PDKS`, mapping each PDK's short name to its `ledare_pdk` target" % name)
        known = sorted(pdks)
        for pdk in known:
            if not pdk or pdk != pdk.strip():
                return _refused("pdks: %s has a blank or untrimmed PDK name %r" % (name, pdk))

        # A misspelled PDK would be a process of its own, and the one meant
        # would keep its file's values.
        for attribute in ("parameters_files", "requirements_files", "processes"):
            for pdk in attributes.get(attribute, {}):
                if pdk not in pdks:
                    return _refused("%s: %s names %s, which isn't a key of its pdks (%s)" % (attribute, name, pdk, ", ".join(known)))
    else:
        for attribute in ("parameters_files", "requirements_files", "processes"):
            for pdk in attributes.get(attribute, {}):
                if not pdk or pdk != pdk.strip():
                    return _refused("%s: %s has a blank or untrimmed PDK name %r" % (attribute, name, pdk))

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

def layout_golden_problem(name, has_layout, layout_golden, golden_spdx, here, variant = False):
    """What is wrong with a target's `layout_golden` and `golden_spdx`.

    A block or variant pins a layout golden only when it sets `layout_golden`
    to the golden file, a file of its package whose name has none of a
    glob's `*`, `?` and `[`. Leaving it unset (`None`)
    omits `:<name>_layout_golden`. `golden_spdx` applies only when
    `layout_golden` is set.

    Args:
      name: The block's or variant's name.
      has_layout: Whether the target has a layout.
      layout_golden: Its `layout_golden`, a Label, or None.
      golden_spdx: Its `golden_spdx`, a Label, or None.
      here: A Label of the calling package, as the target's own.
      variant: Whether it is a variant's.

    Returns:
      The problem, a sentence that names the attribute and the target, or
      None where the attributes are well formed.
    """
    if layout_golden != None:
        if not in_package(layout_golden, here):
            return "layout_golden: %s's layout_golden is %r, not a golden file of its package (e.g. \"%s_layout_golden.txtpb\"), which `--update` writes" % (name, written(layout_golden, here), name)

        # A name that a glob would read as a pattern, as the goldens' tools
        # and a reader may: one file's name, which `--update` writes.
        wild = [character for character in ("*", "?", "[") if character in layout_golden.name]
        if wild:
            return "layout_golden: %s's layout_golden is %r, whose name has %s, which a glob reads as a pattern: name its golden file plainly (e.g. \"%s_layout_golden.txtpb\")" % (name, written(layout_golden, here), " and ".join(["`%s`" % character for character in wild]), name)
        if not has_layout:
            if variant:
                return "layout_golden: %s states layout = False, so it has no layout, whose layout_golden this would be" % name
            return "layout_golden: %s has no layout, whose golden this would be" % name
    if golden_spdx != None:
        if not has_layout:
            return "golden_spdx: %s has no layout golden to write a notice into" % name
        if layout_golden == None:
            return "golden_spdx: %s sets golden_spdx without layout_golden; set `layout_golden = \"%s_layout_golden.txtpb\"` to pin a layout golden, or omit golden_spdx" % (name, name)
    return None

# How much of its extracted wiring a target's simulations after layout have, its
# `pex` (decisions/specs.md, "`pex` states how much ...").
PEX_LEVELS = ("full", "reduced", "aggressively_reduced", "none")

def pex_problem(name, has_layout, pex):
    """What is wrong with a target's `pex` when its BUILD file loads.

    Args:
      name: The block's, the variant's or the sweep's name.
      has_layout: Whether it has a layout.
      pex: Its `pex`, empty or None where it states none.

    Returns:
      The problem, a sentence that names the attribute and the target, or
      None where it states none or a level that it can have.
    """
    if not pex:
        return None
    if pex not in PEX_LEVELS:
        return "pex: %s states %r, which isn't one of %s" % (name, pex, ", ".join(["%r" % level for level in PEX_LEVELS]))
    if not has_layout and pex != "none":
        return "pex: %s states %r, but it has no layout to extract: without one, its simulations have no extracted wiring, `pex = \"none\"`, the default" % (name, pex)
    if has_layout and pex == "none":
        return "pex: %s has a layout, whose check after layout simulates its extraction: state %r, %r or %r, or give it no layout, a block by leaving `layout` out and a variant by `layout = False`" % ((name,) + PEX_LEVELS[:3])
    return None

def pex_of(has_layout, pex):
    """How much of the extracted wiring a target's simulations have.

    Args:
      has_layout: Whether it has a layout.
      pex: Its `pex`, which `pex_problem` accepts.

    Returns:
      One of `PEX_LEVELS`: what it states, or by default the whole of it of
      a target with a layout, and none of one without.
    """
    return pex or ("full" if has_layout else "none")

CHILD_FORMS = ("extracted", "reduced", "schematic")

def child_forms_problem(name, has_layout, child_forms):
    """What is wrong with a variant's `child_forms` when its BUILD file loads.

    Args:
      name: The variant's name.
      has_layout: Whether the variant has a layout (`layout = True`).
      child_forms: Its `child_forms` dict, or None when omitted.

    Returns:
      The problem, a sentence that names the attribute and the target, or None
      where the attribute is well formed.
    """
    if child_forms == None:
        return None
    if has_layout:
        return "child_forms: %s has a layout (`layout = True`), so it cannot state child_forms: state `layout = False` on a variant that simulates children in stated forms" % name
    for field in sorted(child_forms):
        form = child_forms[field]
        if not field or field != field.strip():
            return "child_forms: %s has a blank or untrimmed child field %r" % (name, field)
        if form not in CHILD_FORMS:
            return "child_forms: %s states form %r for child `%s`, which isn't one of %s" % (
                name,
                form,
                field,
                ", ".join(["%r" % each for each in CHILD_FORMS]),
            )
        if form == "reduced":
            return "child_forms: %s states form \"reduced\" for child `%s`, which isn't implemented yet" % (
                name,
                field,
            )
    return None
