# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A watched source inventory across BUILD package boundaries."""

_SUFFIXES = [".schi", ".stk", ".spec", ".bench", ".look", ".star", ".py", ".bzl", ".md", ".bazel"]
_NAMES = ["BUILD", "WORKSPACE"]

def _project_sources_impl(ctx):
    root = ctx.path(ctx.attr.root).dirname
    directories = [root]
    paths = ["."]
    for _ in range(100):
        children = []
        for directory in directories:
            for path in directory.readdir(watch = "yes"):
                relative = str(path).removeprefix(str(root) + "/")
                if (path.basename in [".git", "__pycache__", ".ruff_cache"] or
                    (directory == root and path.basename.startswith("bazel-")) or
                    any([relative == item or relative.startswith(item + "/") for item in ctx.attr.exclude])):
                    continue
                paths.append(relative)
                if path.is_dir:
                    # A directory symlink may lead into Bazel outputs or back
                    # into the source tree. Its name remains a valid link target.
                    if path.realpath == path:
                        children.append(path)
                elif path.basename in _NAMES or any([path.basename.endswith(suffix) for suffix in _SUFFIXES]):
                    # BUILD files must not create packages in the source view.
                    ctx.symlink(path, relative + ".source")
        directories = children
        if not directories:
            break
    if directories:
        fail("source tree is more than 100 directories deep")
    ctx.file("paths.bzl", "PATHS = %s\n" % repr(sorted(paths)))
    ctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(["**/*.source"]),
    visibility = ["//visibility:public"],
)
""")

project_sources = repository_rule(
    implementation = _project_sources_impl,
    doc = "Expose block source files and path names for hermetic lint, including files with no target.",
    attrs = {
        "exclude": attr.string_list(doc = "Project-relative files or directory prefixes to omit."),
        "root": attr.label(mandatory = True, allow_single_file = True),
    },
    local = True,
)
