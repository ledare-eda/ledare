# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""How a sweep of Bazel targets splits each variant's fields and clears into
the block's own and its children's (`ledare_sweep`'s `children`), which
ledare.bzl's `ledare_sweep` and `sweep_problem` call, and sweep_bzl_test.bzl
holds. In a file of its own, which only Ledare's packages load, so that it is
no API of Ledare's."""

visibility(["//ledare/..."])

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
