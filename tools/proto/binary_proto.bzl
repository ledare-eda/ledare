"""Compile a textproto to deterministic binary bytes before expensive actions."""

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

# The compiler is a binary of binary_proto.py with the message's
# py_proto_library in its deps, or a compatible compiler that validates
# more. Comment-only edits produce identical bytes and rerun no reader.
binary_proto = rule(
    implementation = _binary_proto_impl,
    attrs = {
        "compiler": attr.label(mandatory = True, executable = True, cfg = "exec"),
        "message": attr.string(mandatory = True),
        "out": attr.string(mandatory = True),
        "src": attr.label(allow_single_file = [".txtpb"], mandatory = True),
    },
)
