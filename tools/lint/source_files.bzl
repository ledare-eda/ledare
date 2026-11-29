"""Expose sources across package boundaries, including unreferenced files."""

load(":spdx_policy.bzl", "SPDX_DIRECTORIES", "SPDX_STYLES")

def _expose_sources(rctx, directories, suffixes, staged_suffix = ""):
    root = rctx.path(rctx.attr.root).dirname
    directories = [root.get_child(directory) for directory in directories] or [root]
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
                elif any([path.basename.endswith(suffix) for suffix in suffixes]):
                    rctx.symlink(path, str(path).removeprefix(str(root) + "/") + staged_suffix)
        directories = children
        if not directories:
            break
    if directories:
        fail("source tree is more than 100 directories deep")
    if getattr(rctx.attr, "inventory", False):
        # Only names enter the action key; checking a link to Python needn't
        # read that Python, or rerun when its contents change.
        rctx.file("paths.bzl", "PATHS = %s\n" % repr(sorted(paths)))
    rctx.file("BUILD.bazel", """filegroup(
    name = "files",
    srcs = glob(%s, allow_empty = %s),
    visibility = ["//visibility:public"],
)
""" % (repr(["**/*" + suffix + staged_suffix for suffix in suffixes]), repr(bool(staged_suffix))))

def _source_files_impl(rctx):
    _expose_sources(rctx, [], [rctx.attr.suffix])

def _spdx_sources_impl(rctx):
    # Give every input a trailing suffix so BUILD.bazel does not create a
    # subpackage in this repository. The checker restores the source names.
    _expose_sources(
        rctx,
        SPDX_DIRECTORIES.keys(),
        ["." + extension for extensions in SPDX_STYLES.values() for extension in extensions],
        staged_suffix = ".source",
    )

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

spdx_sources = repository_rule(
    implementation = _spdx_sources_impl,
    attrs = {"root": attr.label(mandatory = True, allow_single_file = True)},
    local = True,
)
