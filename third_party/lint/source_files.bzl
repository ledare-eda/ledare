# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Expose the repository's files of one kind, by their suffix, across package
boundaries, including unreferenced files: its textprotos for their headers'
check, its protos for their quantities' dimensions', and its Markdown for its
links' check, with an optional inventory of all source paths."""

def _source_files_impl(rctx):
    root = rctx.path(rctx.attr.root).dirname
    directories = [root]
    paths = ["."]

    # Watch directory listings, not file contents: the symlinked sources are
    # ordinary action inputs. Do not follow Bazel's output symlinks.
    for _ in range(100):
        children = []
        for directory in directories:
            for path in directory.readdir(watch = "yes"):
                if (path.basename in [".git", "__pycache__", ".ruff_cache"] or
                    (directory == root and (path.basename == "scratch" or path.basename.startswith("bazel-")))):
                    continue
                paths.append(str(path).removeprefix(str(root) + "/"))
                if path.is_dir:
                    children.append(path)
                elif path.basename.endswith(rctx.attr.suffix):
                    rctx.symlink(path, str(path).removeprefix(str(root) + "/"))
        directories = children
        if not directories:
            break
    if directories:
        fail("source tree is more than 100 directories deep")
    if rctx.attr.inventory:
        # Only names enter the action key; checking a link to Python needn't
        # read that Python, or rerun when its contents change.
        rctx.file("paths.bzl", "PATHS = %s\n" % repr(sorted(paths)))
    rctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(["**/*%s"]),
    visibility = ["//visibility:public"],
)
""" % rctx.attr.suffix)

source_files = repository_rule(
    implementation = _source_files_impl,
    attrs = {
        "inventory": attr.bool(default = False),
        "root": attr.label(mandatory = True, allow_single_file = True),
        # The files' suffix, ".txtpb".
        "suffix": attr.string(mandatory = True),
    },
    local = True,
)
