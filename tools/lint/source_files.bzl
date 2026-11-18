"""Expose the repository's files of one kind, by their suffix, across package
boundaries, including unreferenced files: its textprotos for their headers'
check, and its protos for their quantities' dimensions'."""

def _source_files_impl(rctx):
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
                elif path.basename.endswith(rctx.attr.suffix):
                    rctx.symlink(path, str(path).removeprefix(str(root) + "/"))
        directories = children
        if not directories:
            break
    if directories:
        fail("source tree is more than 100 directories deep")
    rctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(["**/*%s"]),
    visibility = ["//visibility:public"],
)
""" % rctx.attr.suffix)

source_files = repository_rule(
    implementation = _source_files_impl,
    attrs = {
        "root": attr.label(mandatory = True, allow_single_file = True),
        # The files' suffix, ".txtpb".
        "suffix": attr.string(mandatory = True),
    },
    local = True,
)
