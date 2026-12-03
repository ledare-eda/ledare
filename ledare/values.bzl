# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ledare_values`: a block's or a variant's values written to a file on each
process, from a dict that a BUILD file composes, where values are shared or
computed from a `.bzl` file's constants (decisions/blocks.md, "A .bzl file
of blocks' values holds data and simple composition, ...")."""

load(":block_info.bzl", "LedareBlockInfo")
load(":values_rule.bzl", "VALUES_ATTRS", "VALUES_KINDS", "values_impl", _LedareValuesInfo = "LedareValuesInfo")

visibility("public")

# Where a file that `ledare_values` wrote is from (values_rule.bzl).
LedareValuesInfo = _LedareValuesInfo

_KINDS = VALUES_KINDS

# One process's file of a `ledare_values`, `<name>_<pdk>.binpb`, which
# `//ledare/params:write_values` writes: its dict merged over its file, by
# the message's descriptor, a block's whole file, or a variant's overlay
# (values_rule.bzl).
_values = rule(
    implementation = values_impl,
    attrs = VALUES_ATTRS,
)

def _ledare_values_impl(name, visibility, message, deps, block, kind, files, values, **kwargs):
    if bool(message) == bool(block):
        fail("%s: give `message` and `deps`, for a block's values, or `block` and `kind`, for a variant's" % name)
    if block and deps:
        fail("%s: a variant's values take their message and its protos from its block, so `deps` is for a block's, with `message`" % name)
    if message and not deps:
        fail("%s: `deps` names the protos of %s, by which the dict is read" % (name, message))
    if block and kind not in _KINDS:
        fail("%s: a variant's values state their `kind`, %s, which chooses the message of its block's" % (name, " or ".join([json.encode(found) for found in _KINDS])))
    if kind and kind not in _KINDS:
        fail("%s: kind = %s, not %s" % (name, json.encode(kind), " or ".join([json.encode(found) for found in _KINDS])))

    # Process membership against a PDK table is checked at analysis: a variant's
    # `ledare_values` holds each key to its block's `LedareBlockInfo.pdks`, and
    # a block holds each `LedareValuesInfo.pdk` that it names to its key.
    processes = list(files) + [pdk for pdk in values if pdk not in files]
    if not processes:
        fail("%s names no process: give `files` or `values`, each keyed by a PDK" % name)
    for pdk in processes:
        if not pdk or pdk != pdk.strip():
            fail("%s has a blank or untrimmed PDK name %r" % (name, pdk))
    for pdk, encoded in values.items():
        if type(json.decode(encoded, default = None)) != "dict":
            fail("%s: its values on %s are %s, not a dict as `json.encode` gives it" % (name, pdk, encoded))
    for pdk in processes:
        _values(
            name = "%s_%s" % (name, pdk),
            pdk = pdk,
            block = block,
            deps = deps,
            file = files.get(pdk),
            kind = kind or "",
            message = message or "",
            values = values.get(pdk, ""),
            visibility = visibility,
            **kwargs
        )

ledare_values = macro(
    doc = """A block's or a variant's values on each process, written to a file
from a dict that the BUILD file composes, merged over a file where one is given,
for its `parameters_files` or `requirements_files`, as values that several
targets share, or that a `.bzl` file's constants give, reach a block:

```python
ledare_values(
    name = "values_strongarm_requirements",
    message = "blocks.strongarm.StrongArmRequirements",
    deps = [":strongarm_proto"],
    files = {
        "gf180mcuD": "requirements/gf180mcuD.txtpb",
        "sky130A": "requirements/sky130A.txtpb",
    },
    values = {
        process: json.encode({
            "clock_period": SAR_ADC[process]["comparator_clock_period"],
            "load": SAR_ADC[process]["comparator_load"],
        })
        for process in _PROCESSES
    },
)

ledare_block(
    name = "strongarm",
    requirements_files = {
        process: ":values_strongarm_requirements_" + process
        for process in _PROCESSES
    },
    ...
)
```

`<name>_<pdk>` is its file on each process, `<name>_<pdk>.binpb`, which
`//ledare/params:write_values` writes from the dict and the file, by the
message's descriptor: a key replaces the file's value, a list too, and an empty
list or map empties it; a dict for a message merges field by field, but for a
quantity, which is set whole; and a string names an enum's value. A misspelled
or ill-typed key fails that build, naming the target, the process and the
field's path. Its processes are the keys of `files` and `values`.

For a block it writes the block's whole file, which the block's own merge reads
as it reads a file, filling in its children and checking its required fields.
For a variant, given `block` and `kind`, it writes an overlay, the fields that
the dict and the file set, which the variant's merge applies over its block's
as it applies a file; and it checks what the variant states, each field that
its file sets and each key of its dict, before it joins them: in another
package than the block whose parameters message it is, parameters may set only
the fields that the block exposes, `[(ledare.variant) = true]`; no parameter
may be a field that one of the block's children fills in; and requirements may
set any. So a key that leaves nothing behind, as `[]` does, is checked as one
that does. An overlay can't empty what the block sets, as a file can't, nor
set a field of implicit presence to its default, which isn't written, so a
variant's dict that would is refused, naming the field's path.

Name it `values_<target>...`: a block's macro's names begin with its own.""",
    implementation = _ledare_values_impl,
    inherit_attrs = "common",
    attrs = {
        "block": attr.label(
            doc = "For a variant's values: the variant's block, its `name`, whose LedareBlockInfo gives the message and its descriptors.",
            providers = [LedareBlockInfo],
            configurable = False,
        ),
        "deps": attr.label_list(
            doc = "For a block's values: the protos of `message`, as `proto_library` or `py_proto_library` targets, or libraries that depend on them.",
            configurable = False,
        ),
        "files": attr.string_keyed_label_dict(
            doc = "Dict from a PDK's name to a file of values, a `.txtpb` of the message, which the dict on that PDK merges over.",
            allow_files = [".txtpb", ".binpb"],
            configurable = False,
        ),
        "kind": attr.string(
            doc = "Of the variant's block's messages, which the values are of, `\"parameters\"` or `\"requirements\"`; for a block's, optional, what errors call them.",
            configurable = False,
        ),
        "message": attr.string(
            doc = "For a block's values: the full name of the message, as `ledare_block`'s `parameters_message`, or its spec's requirements message.",
            configurable = False,
        ),
        "values": attr.string_dict(
            doc = "Dict from a PDK's name to its values there, a dict as `json.encode` gives it, as no attribute holds a nested dict: `{process: json.encode({...}) for process in ...}`.",
            configurable = False,
        ),
    },
)
