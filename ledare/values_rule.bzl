# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rule that writes one process's file of a block's or a variant's values,
which `ledare_values` (values.bzl) declares, and which ledare.bzl declares
again, private, for a sweep's variants (`_sweep_values`), which may set any
field of the block's parameters (decisions/blocks.md, "A sweep's targets are
`testonly`, ..."). In a file of its own, which
only Ledare's packages load, so that no other package can declare that rule,
as values.bzl, which any package loads, can't hold what ledare.bzl reads of it
privately."""

load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load(":block_info.bzl", "LedareBlockInfo", "check_process", "exposed_by", "format_child_forms")
load(":proto_sets.bzl", "ProtoSetsInfo", "proto_sets")

# values.bzl and ledare.bzl load it.
visibility(["//ledare/..."])

LedareValuesInfo = provider(
    doc = """Where a file that `ledare_values` wrote is from: its own file,
its dict and its process, which a block holds to the key under which it names
the file and the parameters view tells a value's origin by.""",
    fields = {
        "file": "The compiled `.binpb` of its file on the process, or None.",
        "file_path": "The short path of its file, as written, or None.",
        "label": "Its label, as a string.",
        "pdk": "The process name this file was written for.",
        "values": "Its dict on the process, as `json.encode` gave it, or \"\".",
    },
)

VALUES_KINDS = ["parameters", "requirements"]

def values_impl(ctx):
    """One process's file of a block's or a variant's values.

    Of a variant's parameters outside the package of the block whose
    parameters message they are, `--exposed-by`, so that they set only what
    the block exposes, but of a sweep's variant, a rule's that has `sweep`,
    which may set any field.

    Args:
      ctx: The rule's context.

    Returns:
      Its providers.
    """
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
        if getattr(ctx.attr, "sweep", "") and getattr(info, "carries_forms", False):
            fail("%s: %s carries child_forms (%s), and ledare_sweep of a target that carries child_forms isn't supported yet" % (
                ctx.attr.sweep,
                info.block,
                format_child_forms(info.child_forms),
            ))
        check_process(info, pdk)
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
            # A sweep's variant, which only `ledare_sweep` makes, may set
            # any field (`_sweep_values` in ledare.bzl).
            exposed = exposed_by(info, ctx.label)
            if not getattr(ctx.attr, "sweep", "") and exposed:
                variant.append("--exposed-by=" + exposed)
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
            pdk = pdk,
            values = ctx.attr.values,
        ),
    ]

# The attributes of one process's file of a `ledare_values`.
VALUES_ATTRS = {
    # A variant's block, whose LedareBlockInfo gives the message, its
    # descriptors, its owner and its children.
    "block": attr.label(providers = [LedareBlockInfo]),
    # A block's: the protos of `message`, as libraries that hold them.
    "deps": attr.label_list(aspects = [proto_sets]),
    "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
    "kind": attr.string(values = [""] + VALUES_KINDS),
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
}
