"""A PDK's textproto compiled to its binary serialization, which programs
load (binary_proto.py)."""

load("//ledare:users.bzl", "USERS")

visibility(USERS)

def _binary_proto_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out)
    ctx.actions.run(
        executable = ctx.executable.compiler,
        arguments = [
            "--message=" + ctx.attr.message,
            "--source=" + ctx.file.src.short_path,
            ctx.file.src.path,
            out.path,
        ],
        inputs = [ctx.file.src],
        outputs = [out],
        mnemonic = "BinaryProto",
        progress_message = "Compiling %{input}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# `src`, a textproto of `message`, as `out`, its binary serialization,
# written deterministically by `compiler`, a binary of binary_proto.py that
# depends on the message's py_proto_library and what it imports, so that
# an edit of signoff.proto reruns no descriptor's compile. An edit of `src`
# that changes no answer, as a comment's, writes the same `out`, so that no
# action that reads it runs again; one that doesn't parse fails here,
# naming `src` and the line, as does a hazard in the wrong file. (The
# repository's other textprotos compile with //tools/proto:binary_proto.bzl,
# whose compiler validates nothing beyond protobuf's parser.)
binary_proto = rule(
    implementation = _binary_proto_impl,
    attrs = {
        "compiler": attr.label(mandatory = True, executable = True, cfg = "exec"),
        "message": attr.string(mandatory = True),
        "out": attr.string(mandatory = True),
        "src": attr.label(allow_single_file = [".txtpb"], mandatory = True),
    },
)

def _split_binary_proto_impl(ctx):
    checked = ctx.actions.declare_file(ctx.label.name + ".checked")
    parts = {}
    for out in ctx.outputs.outs:
        key = out.basename.removeprefix(ctx.attr.prefix).removesuffix(".binpb")
        if ctx.attr.prefix + key + ".binpb" != out.basename:
            fail("%s: %s isn't %s<key>.binpb" % (ctx.label, out.basename, ctx.attr.prefix))
        parts[key] = out
    ctx.actions.run(
        executable = ctx.executable.compiler,
        arguments = [
            "--message=" + ctx.attr.message,
            "--source=" + ctx.file.src.short_path,
            "--split=" + ctx.attr.split,
            "--parts-from=" + ctx.attr.parts_from,
        ] + ["--part=%s=%s" % (key, out.path) for key, out in parts.items()] + [
            ctx.file.src.path,
            checked.path,
        ],
        inputs = [ctx.file.src],
        outputs = ctx.outputs.outs + [checked],
        mnemonic = "LedareBinaryProto",
        progress_message = "Compiling %{input}",
    )
    return [
        DefaultInfo(files = depset(ctx.outputs.outs + [checked])),
        # Built with the target, so that a file whose keys aren't `outs`'
        # fails though it has none.
        OutputGroupInfo(_validation = depset([checked])),
    ]

# `src`, a textproto of `message`, as a binary of each message of its
# repeated field `split` ("estimates.name": its field and the key that names
# each), written deterministically by `compiler`: `outs`, each
# `<prefix><key>.binpb`, which a library of its own carries, so that an edit
# of one message reruns the readers of its binary alone, and one that
# changes none, as a comment's, this action alone. The compile fails where
# the file's keys aren't `outs`', each once, naming `parts_from`, which
# declares them; it writes `<name>.checked` too, in the validation output
# group, so that a file with no part is checked as well.
split_binary_proto = rule(
    implementation = _split_binary_proto_impl,
    attrs = {
        "compiler": attr.label(mandatory = True, executable = True, cfg = "exec"),
        "message": attr.string(mandatory = True),
        "outs": attr.output_list(),
        "parts_from": attr.string(mandatory = True),
        "prefix": attr.string(mandatory = True),
        "split": attr.string(mandatory = True),
        "src": attr.label(allow_single_file = [".txtpb"], mandatory = True),
    },
)
