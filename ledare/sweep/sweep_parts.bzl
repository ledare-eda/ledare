# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""How a sweep of Bazel targets splits each variant's fields and clears into
the block's own and its children's (`ledare_sweep`'s `children`), which
ledare.bzl's `ledare_sweep` and `sweep_problem` call, and sweep_bzl_test.bzl
holds. In a file of its own, which only Ledare's packages load, so that it is
no API of Ledare's."""

load("//ledare/spec:simulation.bzl", "DEFAULT_STAGES", "ELECTROMIGRATION_STAGES", "SYMMETRY_STAGES", "pool_target_names")

visibility(["//ledare/..."])

# The targets that a variant declares, by what follows its name and `_`:
# "" for its `name` itself, and `{pdk}` its process. Every variant's
# (`_VARIANT_TARGETS`); the electromigration check's pool's, which every
# variant plans, from its layout's circuit or from its schematic's
# (`_POOL_TARGETS`); and of a variant with a layout (`_DRAWN_TARGETS`), or
# without one, of a sweep without layout (`_UNDRAWN_TARGETS`).
# `ledare_variant`'s implementation and `_block_checks` in ledare.bzl
# declare them, and `sweep_targets_test` holds these to what each of
# Ledare's sweeps declares (ledare/sweep/sweep_targets_test.bzl), so that
# an edit that adds or renames one fails there until these say it.

_VARIANT_TARGETS = [
    "",
    "bench_scenes_test",
    "block_under_test_files",
    "cells",
    "check_imports_test",
    "children_libraries",
    "circuit_parity_test",
    "description",
    "description_file",
    "exceptions_extract",
    "facts",
    "judging_imports_test",
    "measurement_types",
    "planner_imports_test",
    "qualification_arguments",
    "qualification_table",
    "schematic",
    "schematic_circuits",
    "schematic_views",
    "signoff_imports_test",
    "signoff_table",
    "signoff_table_arguments",
    "signoff_table_consistency_test",
    "spec_libraries",
    "{pdk}",
    "{pdk}_arguments",
    "{pdk}_bench_render",
    "{pdk}_bench_scenes",
    "{pdk}_bench_view",
    "{pdk}_child_baselines",
    "{pdk}_children",
    "{pdk}_children_arguments",
    "{pdk}_info_view",
    "{pdk}_matching_evidence",
    "{pdk}_matching_index",
    "{pdk}_parameters",
    "{pdk}_parameters_binary",
    "{pdk}_parameters_file_binary",
    "{pdk}_parameters_view",
    "{pdk}_pdk_descriptor",
    "{pdk}_prelayout_verification_view",
    "{pdk}_report",
    "{pdk}_report_text_test",
    "{pdk}_requirements",
    "{pdk}_requirements_binary",
    "{pdk}_schematic_circuit",
    "{pdk}_schematic_render",
    "{pdk}_schematic_view",
    "{pdk}_signoff_data",
    "{pdk}_signoff_data_arguments",
    "{pdk}_signoff_tree",
    "{pdk}_signoff_tree_arguments",
    "{pdk}_signoff_view",
    "{pdk}_simulations",
    "{pdk}_verification_view",
]

_POOL_TARGETS = [
    "{pdk}_electromigration_readings",
    "{pdk}_electromigration_simulations",
    "{pdk}_pool_answers",
]

_DRAWN_TARGETS = [
    "{pdk}_cells_files",
    "{pdk}_choices",
    "{pdk}_drawing_lines",
    "{pdk}_drawing_lines_files",
    "{pdk}_electromigration_readings_baseline",
    "{pdk}_extraction",
    "{pdk}_gds",
    "{pdk}_gds_files",
    "{pdk}_gds_view",
    "{pdk}_interface_candidate",
    "{pdk}_interface_report",
    "{pdk}_layout",
    "{pdk}_layout_reference",
    "{pdk}_layout_script",
    "{pdk}_lvs",
    "{pdk}_lvs_arguments",
    "{pdk}_lvs_report",
    "{pdk}_matching",
    "{pdk}_matching_arguments",
    "{pdk}_matching_origins",
    "{pdk}_matching_origins_tool",
    "{pdk}_matching_report",
    "{pdk}_postlayout",
    "{pdk}_postlayout_arguments",
    "{pdk}_postlayout_report",
    "{pdk}_postlayout_report_text_test",
    "{pdk}_postlayout_simulations",
    "{pdk}_render",
    "{pdk}_signoff",
    "{pdk}_signoff_arguments",
    "{pdk}_signoff_reports",
    "{pdk}_stick",
    "{pdk}_symmetry",
    "{pdk}_symmetry_arguments",
    "{pdk}_symmetry_readings",
    "{pdk}_symmetry_readings_baseline",
    "{pdk}_symmetry_report",
    "{pdk}_symmetry_simulations",
    "{pdk}_view",
]

_UNDRAWN_TARGETS = [
    "{pdk}_circuit_signoff",
    "{pdk}_circuit_signoff_arguments",
    "{pdk}_circuit_signoff_reports",
]

# The files that a variant's targets name as their outputs, which have names
# in its package as its targets do, and so may take another's name, as
# `<variant>_<pdk>_parameters.binpb`: by what follows the variant's name and
# `_`, every variant's (`_VARIANT_OUTPUTS`) and those of a layout drawn
# (`_DRAWN_OUTPUTS`). `sweep_targets_test` holds these too.
_VARIANT_OUTPUTS = [
    "{pdk}_bench_view.binpb",
    "{pdk}_bench_view.html",
    "{pdk}_bench_view_summary.txt",
    "{pdk}_bindings.binpb",
    "{pdk}_info_view.html",
    "{pdk}_net_images.binpb",
    "{pdk}_parameters.binpb",
    "{pdk}_parameters_file.binpb",
    "{pdk}_prelayout_verification_view.binpb",
    "{pdk}_prelayout_verification_view.html",
    "{pdk}_prelayout_verification_view_summary.txt",
    "{pdk}_requirements.binpb",
    "{pdk}_schematic_circuit.binpb",
    "{pdk}_signoff_data.binpb",
    "{pdk}_signoff_view.html",
]

_DRAWN_OUTPUTS = [
    "{pdk}.gds",
    "{pdk}.png",
    "{pdk}.spice",
    "{pdk}_cells.binpb",
    "{pdk}_circuit.binpb",
    "{pdk}_drawing.binpb",
    "{pdk}_extraction.binpb",
    "{pdk}_gds_view.html",
    "{pdk}_interface_identity.binpb",
    "{pdk}_lvs.report",
    "{pdk}_lvs_report.binpb",
    "{pdk}_physical_interface.binpb",
    "{pdk}_verification_view.binpb",
    "{pdk}_verification_view.html",
    "{pdk}_verification_view_summary.txt",
    "{pdk}_view.html",
    "{pdk}_view_summary.txt",
]

def sweep_entry_name(target, check, key = False):
    """The name of a sweep's variant's entry of `check`.

    `<target>_<check>_entry` of a report of Ledare's own, as the layout's or
    LVS's, and `<target>+<key>_entry` of a key of the PDK's sign-off list:
    `+`, which no variant's name holds (`_SWEEP_NAME_CHARACTERS` in
    ledare.bzl) and no key, parts the variant from the key, as a key may end
    in another after a `_` (`source_tap_distance` and `tap_distance`), so that
    the variants `x` and `x_source` would otherwise both name
    `<sweep>_x_source_tap_distance_entry`.

    Args:
      target: The variant's target, `<sweep>_<variant>`.
      check: The entry's check.
      key: Whether `check` is a key of the PDK's list.

    Returns:
      The entry's name.
    """
    return "%s%s%s_entry" % (target, "+" if key else "_", check)

def sweep_child(name, variant, field):
    """The names of the variant that a sweep makes of a child, and its values.

    `<name>_<variant>_child_<field>-` and
    `<name>_values_<variant>_child_<field>-`: the field ends with `-`, which
    no protobuf field's name holds and a target's name may, so that no
    child's names, or those of its targets, `<child>_...`, are another
    child's of a field that begins with its field, as a field `stage` and a
    field `stage_facts` would be.

    Args:
      name: The sweep's name.
      variant: The variant's name.
      field: The field of the block's children.

    Returns:
      A struct of `target`, the child variant's name, and `values`, its
      values' name.
    """
    return struct(
        target = "%s_%s_child_%s-" % (name, variant, field),
        values = "%s_values_%s_child_%s-" % (name, variant, field),
    )

def sweep_parts(name, variants, children = {}, clear = {}):
    """What each of a sweep's variants sets of the block's and its children's.

    Or why its arguments can't say. A field of `children`, which a
    variant's dict sets as a message, or a path of `clear` that begins with
    it, is the child's, of which the sweep makes a variant, its values and
    its name as `sweep_child` gives them, for the parent's variant to
    place; the rest are the block's own. A function of its arguments alone,
    which `ledare_sweep` and `sweep_problem` call, so that a test holds what
    it splits and refuses (ledare/sweep/sweep_bzl_test.bzl).

    Args:
      name: The sweep's name.
      variants: Its `variants`, each a dict as `json.encode` gives it.
      children: Its `children`, from a field of the block's children to the
        child's target, or its fields alone.
      clear: Its `clear`, from a variant's name to the paths that it clears.

    Returns:
      A struct of `variants`, a dict from each variant's name to a struct
      of `fields`, its own fields' dict as `json.encode` gives it, the
      text that `variants` gives where it sets no child's; `clear`, its own
      paths; and `children`, a dict from each field whose child it changes
      to a struct of that child's `fields`, its dict so encoded, and
      `clear`, its paths within the child; and `problem`, why not, or None.
    """
    parts = {}
    for found in clear:
        if found not in variants:
            return struct(variants = {}, problem = "%s: its `clear` names %s, which is none of its variants (%s)" % (name, json.encode(found), ", ".join(variants)))
    for variant, text in variants.items():
        fields = json.decode(text, default = None)
        if type(fields) != "dict":
            return struct(variants = {}, problem = "%s: its variant %s's fields are %s, not a dict as `json.encode` gives it: `{\"%s\": json.encode({...})}`" % (name, variant, text, variant))
        own = {}
        changed = {}
        for field, value in fields.items():
            if field not in children:
                own[field] = value
            elif type(value) != "dict":
                return struct(variants = {}, problem = "%s: its variant %s sets its child's field `%s` to %s, not a dict of the child's fields, which the sweep makes a variant of %s at" % (name, variant, field, json.encode(value), children[field]))
            else:
                changed[field] = struct(fields = json.encode(value), clear = [])
        own_clear = []
        for path in clear.get(variant, []):
            field, _, rest = path.partition(".")
            if field not in children:
                own_clear.append(path)
            elif not rest:
                return struct(variants = {}, problem = "%s: its variant %s clears its child's field `%s`, which the build fills in from the child: clear the child's fields, `%s.<field>`" % (name, variant, field, field))
            else:
                found = changed.get(field) or struct(fields = json.encode({}), clear = [])
                changed[field] = struct(fields = found.fields, clear = found.clear + [rest])
        parts[variant] = struct(
            fields = text if len(own) == len(fields) else json.encode(own),
            clear = own_clear,
            children = {field: changed[field] for field in sorted(changed)},
        )
    return struct(variants = parts, problem = None)

def variant_targets(name, pdk, layout = True, stages = DEFAULT_STAGES):
    """The names of the targets that a variant declares on its process.

    Args:
      name: The variant's name.
      pdk: Its process.
      layout: Whether it has a layout, as its sweep's `layout` says: False
        of a sweep without layout.
      stages: The number of its block's stages, which it states, by which
        its spec checks' pools' rounds and stages' results are declared, as
        each sign-off pool's by its own (`pool_target_names`).

    Returns:
      A list of the names.
    """
    suffixes = list(_VARIANT_TARGETS) + _POOL_TARGETS + (_DRAWN_TARGETS if layout else _UNDRAWN_TARGETS)
    pools = {
        "{pdk}_electromigration_simulations": ELECTROMIGRATION_STAGES,
        "{pdk}_simulations": stages,
    }
    if layout:
        pools["{pdk}_postlayout_simulations"] = stages
        pools["{pdk}_symmetry_simulations"] = SYMMETRY_STAGES
    for pool, count in pools.items():
        suffixes += pool_target_names(pool, count)
    return [name + ("_" + suffix.format(pdk = pdk) if suffix else "") for suffix in suffixes]

def variant_outputs(name, pdk, layout = True):
    """The names of the files that a variant's targets name as their outputs.

    Args:
      name: The variant's name.
      pdk: Its process.
      layout: Whether it has a layout.

    Returns:
      A list of the names.
    """
    suffixes = _VARIANT_OUTPUTS + (_DRAWN_OUTPUTS if layout else [])
    return [name + "_" + suffix.format(pdk = pdk) for suffix in suffixes]

def sweep_targets(name, variants, pdk, checks, layout = True, children = {}, exceptions = False, placements = [], stages = DEFAULT_STAGES, child_stages = {}, keys = []):
    """Every target that a sweep declares, and each file that they name as an output, by whose it is.

    The sweep's own: its suite, `name`, its check, its table, its record's
    target, its manifest, its entry of its PDK and its reader's arguments,
    and of its own exceptions file its facts, their extraction, its merge and
    its entry; each variant's, its targets (`variant_targets`) and their
    outputs (`variant_outputs`), its values on the process and its entries;
    each child variant's, the same but entries, with its values; and each
    placement's parent's, of a test's sweep (`rules_for_tests.sweep`), and
    its parameters. A name that two of them
    would have, a target's or an output's, is one that Bazel refuses when the
    BUILD file loads, which `sweep_problem` names first.

    Args:
      name: The sweep's name.
      variants: Its variants' names.
      pdk: Its process.
      checks: The checks of its entries, each a variant's, of Ledare's own
        reports.
      layout: Whether its variants, and their child variants, have a
        layout.
      children: Dict from a variant's name to the fields of the children
        whose variants it makes.
      exceptions: Whether it names an exceptions file of its own.
      placements: The parents that a test's sweep places children with.
      stages: The number of its block's stages, which it states.
      child_stages: Dict from a field of its children to the number of
        that child's stages, which it states, where it isn't Ledare's
        default.
      keys: The keys of the PDK's list that its variants' entries are of,
        and `_runs`, of the runs that no such key answers
        (`sweep_entry_name`).

    Returns:
      A struct of `names`, a dict from each name, a target's or an output's,
      to whose it is, a list of each that declares it, in the sweep's order:
      "the sweep", "the variant `<v>`", "the variant `<v>`'s child in
      `<field>`" or "the placement `<p>`"; `targets`, the targets' names; and
      `outputs`, the outputs' names.
    """
    found = {}
    targets = []
    outputs = []

    def declare(names, whose, files = False):
        for name in names:
            found.setdefault(name, []).append(whose)
        (outputs if files else targets).extend(names)

    own = ["", "all", "check", "manifest", "pdk_entry", "table", "table_arguments"]
    if exceptions:
        own += ["facts", "exceptions_extract", "estimates", "estimates_entry"]
    declare([name + ("_" + suffix if suffix else "") for suffix in own], "the sweep")
    for variant in variants:
        target = name + "_" + variant
        whose = "the variant `%s`" % variant
        declare(variant_targets(target, pdk, layout, stages), whose)
        declare(variant_outputs(target, pdk, layout), whose, files = True)
        declare(["%s_values_%s_%s" % (name, variant, pdk)], whose)
        declare([sweep_entry_name(target, check) for check in checks], whose)
        declare([sweep_entry_name(target, key, key = True) for key in keys], whose)
        for field in children.get(variant, []):
            child = sweep_child(name, variant, field)
            whose = "the variant `%s`'s child in `%s`" % (variant, field)
            declare(variant_targets(child.target, pdk, layout, child_stages.get(field, DEFAULT_STAGES)) + [child.values + "_" + pdk], whose)
            declare(variant_outputs(child.target, pdk, layout), whose, files = True)
    for parent in placements:
        declare([name + "_" + parent, "%s_%s_%s_parameters" % (name, parent, pdk)], "the placement `%s`" % parent)
    return struct(names = found, targets = targets, outputs = outputs)
