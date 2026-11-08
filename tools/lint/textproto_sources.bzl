"""Expose textprotos across package boundaries, including unreferenced files."""

def _textproto_sources_impl(rctx):
    root = rctx.path(rctx.attr.root).dirname
    directories = [root]

    # Watch directory listings, not file contents: the symlinked sources are
    # ordinary action inputs. Do not follow Bazel's output symlinks.
    for _ in range(100):
        children = []
        for directory in directories:
            for path in directory.readdir(watch = "yes"):
                if (path.basename in [".git", "__pycache__", ".ruff_cache"] or
                    (directory == root and (path.basename == "scratch" or path.basename.startswith("bazel-")))):
                    continue
                if path.is_dir:
                    children.append(path)
                elif path.basename.endswith(".txtpb"):
                    rctx.symlink(path, str(path).removeprefix(str(root) + "/"))
        directories = children
        if not directories:
            break
    if directories:
        fail("textproto source tree is more than 100 directories deep")
    rctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(["**/*.txtpb"]),
    visibility = ["//visibility:public"],
)
""")

textproto_sources = repository_rule(
    implementation = _textproto_sources_impl,
    attrs = {"root": attr.label(mandatory = True, allow_single_file = True)},
    local = True,
)
