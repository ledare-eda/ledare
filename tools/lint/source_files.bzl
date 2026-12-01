# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Expose source files across package boundaries, including unreferenced files.

Callers select by suffix, filename, or top-level directory. The optional
inventory includes both the selected files and all paths in the source tree.
"""

def _source_files_impl(rctx):
    root = rctx.path(rctx.attr.root).dirname
    directories = [root]
    paths = ["."]
    sources = []
    rename = rctx.attr.rename

    # Watch directory listings, not file contents: the symlinked sources are
    # ordinary action inputs. Do not follow Bazel's output symlinks.
    for _ in range(100):
        children = []
        for directory in directories:
            for path in directory.readdir(watch = "yes"):
                if (path.basename in [".git", "__pycache__", ".ruff_cache"] or
                    (directory == root and (path.basename in ["scratch", "node_modules"] or path.basename.startswith("bazel-")))):
                    continue
                relative = str(path).removeprefix(str(root) + "/")
                if any([relative == item or relative.startswith(item + "/") for item in rctx.attr.exclude]):
                    continue
                paths.append(relative)
                if path.is_dir:
                    children.append(path)
                elif ((rctx.attr.suffix and path.basename.endswith(rctx.attr.suffix)) or
                      path.basename in rctx.attr.filenames or
                      relative.split("/", 1)[0] in rctx.attr.trees):
                    sources.append(relative)
                    rctx.symlink(path, relative + rename)
        directories = children
        if not directories:
            break
    if directories:
        fail("source tree is more than 100 directories deep")
    if rctx.attr.inventory:
        # Only names enter the action key; checking a link to Python needn't
        # read that Python, or rerun when its contents change.
        rctx.file("paths.bzl", "PATHS = %s\nSOURCE_PATHS = %s\n" % (repr(sorted(paths)), repr(sorted(sources))))
    rctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(["**/*%s"]),
    visibility = ["//visibility:public"],
)
""" % (rename or rctx.attr.suffix))

source_files = repository_rule(
    implementation = _source_files_impl,
    attrs = {
        "exclude": attr.string_list(),
        "filenames": attr.string_list(),
        "inventory": attr.bool(default = False),
        # A suffix for each exposed file, to keep BUILD files from creating packages.
        "rename": attr.string(),
        "root": attr.label(mandatory = True, allow_single_file = True),
        # The files' suffix, ".txtpb".
        "suffix": attr.string(),
        "trees": attr.string_list(),
    },
    local = True,
)
