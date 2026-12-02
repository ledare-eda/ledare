# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ledare_values`: a block's or a variant's values written to a file on each
process, from a dict that a BUILD file composes, where values are shared or
computed from a `.bzl` file's constants (decisions/blocks.md, "A .bzl file
of blocks' values holds data and simple composition, ...")."""

load("//ledare/pdk:pdks.bzl", "PDKS")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load(":block_info.bzl", "LedareBlockInfo")
load(":proto_sets.bzl", "ProtoSetsInfo", "proto_sets")

visibility("public")

LedareValuesInfo = provider(
    doc = """Where a file that `ledare_values` wrote is from: its own file and
its dict, which the parameters view tells a value's origin by, as it tells
a block's file from a dict that the BUILD file states.""",
    fields = {
        "file": "The compiled `.binpb` of its file on the process, or None.",
        "file_path": "The short path of its file, as written, or None.",
        "label": "Its label, as a string.",
        "values": "Its dict on the process, as `json.encode` gave it, or \"\".",
    },
)

_KINDS = ["parameters", "requirements"]

def _values_impl(ctx):
    pdk = ctx.attr.pdk
    stem = ctx.label.name.removesuffix("_" + pdk)
    source = "//%s:%s on %s" % (ctx.label.package, stem, pdk)
    kind = ctx.attr.kind
    variant = []
    if ctx.attr.block:
        # A variant's: the message and its descriptors are its block's, of
        # which `kind` chooses; what it may set is checked here, on what it
        # states, from the block's provider and this target's own package.
        info = ctx.attr.block[LedareBlockInfo]

        # Of no variant that a sweep made, which no variant is a variant of
        # (ledare.bzl, `_swept_base`).
        if info.sweep:
            fail("%s: its block, %s, is a variant that the sweep %s made, which no variant can be a variant of: a sweep's variant is for exploring, and one to keep is a ledare_variant of the block that the sweep sweeps, at its parameters" % (ctx.label, info.block, info.sweep))
        if kind == "parameters":
            message = info.script.parameters_message
            descriptor_sets = [info.script.descriptors]
        else:
            if not info.spec_data:
                fail("%s: %s has no spec, so it has no requirements message, which a variant's requirements would be of" % (ctx.label, info.block))
            message = info.spec_data.requirements_message
            descriptor_sets = [info.spec_data.descriptors]
        variant.append("--variant-of=" + info.block)
        if kind == "parameters":
            owner = Label(info.owner)
            if (owner.repo_name, owner.package) != (ctx.label.repo_name, ctx.label.package):
                variant.append("--exposed-by=" + info.owner)
            variant += [
                "--child=%s|%s" % (field, child.info.block)
                for field, child in sorted(info.children.items())
            ]
    else:
        message = ctx.attr.message
        descriptor_sets = depset(transitive = [dep[ProtoSetsInfo].sets for dep in ctx.attr.deps]).to_list()
        if not descriptor_sets:
            fail("%s: deps holds no proto, whose descriptor %s would be read by" % (ctx.label, message))

    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    arguments = ctx.actions.args()
    arguments.add_all(descriptor_sets, format_each = "--descriptor-set=%s")
    arguments.add("--message=" + message)
    arguments.add("--source=" + source)
    if kind:
        arguments.add("--kind=" + kind)
    inputs = list(descriptor_sets)
    compiled = None
    file_path = None
    if ctx.file.file:
        src = ctx.file.file
        file_path = src.short_path
        if src.extension == "binpb":
            compiled = src
        else:
            # Its file in binary, alone, as a block's file is (Stage 1), so
            # that an edit of a comment reruns this compile and no more.
            compiled = ctx.actions.declare_file(ctx.label.name + "_file.binpb")
            binary_proto_action(
                ctx,
                src = src,
                out = compiled,
                message = message,
                descriptor_sets = depset(descriptor_sets),
                allow_partial = True,
                allow_extensions = True,
            )
        arguments.add("--file-binpb=" + compiled.path)
        arguments.add("--file-path=" + file_path)
        inputs.append(compiled)
    if ctx.attr.values:
        arguments.add("--values=" + ctx.attr.values)
    arguments.add_all(variant)
    arguments.add("--out-binpb=" + out.path)
    ctx.actions.run(
        executable = ctx.executable._write_values,
        arguments = [arguments],
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareValues",
        progress_message = "Writing the values of %{label}",
    )

    # The file written, and its own file in binary, in the runfiles of what
    # has it in its `data`, as a test that reads both.
    return [
        DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out] + ([compiled] if compiled else []))),
        LedareValuesInfo(
            file = compiled,
            file_path = file_path,
            label = str(ctx.label),
            values = ctx.attr.values,
        ),
    ]

# One process's file of a `ledare_values`, `<name>_<pdk>.binpb`, which
# `//ledare/params:write_values` writes: its dict merged over its file, by
# the message's descriptor, a block's whole file, or a variant's overlay.
_values = rule(
    implementation = _values_impl,
    attrs = {
        # A variant's block, whose LedareBlockInfo gives the message, its
        # descriptors, its owner and its children.
        "block": attr.label(providers = [LedareBlockInfo]),
        # A block's: the protos of `message`, as libraries that hold them.
        "deps": attr.label_list(aspects = [proto_sets]),
        "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
        "kind": attr.string(values = [""] + _KINDS),
        "message": attr.string(),
        "pdk": attr.string(mandatory = True),
        # The dict on the process, as `json.encode` gives it, or "" for none.
        "values": attr.string(),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_write_values": attr.label(
            default = Label("//ledare/params:write_values"),
            executable = True,
            cfg = "exec",
        ),
    },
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

    # A misspelled PDK would be a process of its own.
    processes = list(files) + [pdk for pdk in values if pdk not in files]
    if not processes:
        fail("%s names no process: give `files` or `values`, each keyed by a PDK" % name)
    for pdk in processes:
        if pdk not in PDKS:
            fail("%s names %s, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % (name, pdk, ", ".join(PDKS)))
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
