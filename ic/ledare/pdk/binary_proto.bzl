"""A PDK's textproto compiled to its binary serialization, which programs
load (binary_proto.py)."""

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
        mnemonic = "LedareBinaryProto",
        progress_message = "Compiling %{input}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# `src`, a textproto of `message`, as `out`, its binary serialization,
# written deterministically by `compiler`, a binary of binary_proto.py that
# depends on the message's py_proto_library and what it imports, so that
# an edit of signoff.proto reruns no descriptor's compile. An edit of `src`
# that changes no answer, as a comment's, writes the same `out`, so that no
# action that reads it runs again; one that doesn't parse fails here,
# naming `src` and the line, as does a hazard in the wrong file.
binary_proto = rule(
    implementation = _binary_proto_impl,
    attrs = {
        "compiler": attr.label(mandatory = True, executable = True, cfg = "exec"),
        "message": attr.string(mandatory = True),
        "out": attr.string(mandatory = True),
        "src": attr.label(allow_single_file = [".textproto"], mandatory = True),
    },
)
