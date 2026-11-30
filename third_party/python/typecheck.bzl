# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Repository-wide Python type-checking aspect."""

load("@rules_python//python:py_info.bzl", "PyInfo")

_RULE_KINDS = ["py_binary", "py_library", "py_test"]

_DistributionsInfo = provider(
    doc = "The packages of the third-party distributions that a target depends on, which ty reads through their search paths.",
    fields = {
        "files": "Depset of each distribution's packages, its library's `data`: a directory or a file each, as a distribution has no sources (third_party/python/rules_python_precompiled_directories.patch).",
    },
)

def _ty_binary(ctx):
    for file in ctx.attr._ty[DefaultInfo].default_runfiles.files.to_list():
        if file.path.endswith("/bin/ty"):
            return file
    fail("the ty wheel does not provide bin/ty")

def _ty_impl(target, ctx):
    deps = getattr(ctx.rule.attr, "deps", [])
    checked = [
        dep[OutputGroupInfo].ty
        for dep in deps
        if OutputGroupInfo in dep and hasattr(dep[OutputGroupInfo], "ty")
    ]
    distributions = _DistributionsInfo(files = depset(
        ctx.rule.files.data if ctx.rule.kind == "py_library" and target.label.workspace_root else [],
        transitive = [dep[_DistributionsInfo].files for dep in deps if _DistributionsInfo in dep],
    ))
    srcs = []

    # Targets tagged "no-typecheck" (throwaway code, see AGENTS.md) skip their
    # own sources; their dependencies are still checked.
    if (ctx.rule.kind in _RULE_KINDS and not target.label.workspace_root and
        "no-typecheck" not in ctx.rule.attr.tags):
        srcs = [
            src
            for src in ctx.rule.files.srcs
            if src.extension in ("py", "pyi") and not src.owner.workspace_root
        ]
    if not srcs:
        return [OutputGroupInfo(ty = depset(transitive = checked)), distributions]

    # Generated modules, such as protobuf's, share the source tree's packages
    # from the output root; third-party distributions each bring their own.
    search_paths = ctx.actions.args()
    search_paths.add(ctx.bin_dir.path)
    search_paths.add_all(target[PyInfo].imports, format_each = "external/%s")
    search_paths.set_param_file_format("multiline")
    search_paths.use_param_file("%s", use_always = True)

    ty = _ty_binary(ctx)
    output = ctx.actions.declare_file(ctx.rule.attr.name + ".ty_stdout")
    args = ctx.actions.args()
    args.add("--config-file", ctx.file._config)
    args.add_all(srcs)
    ctx.actions.run_shell(
        outputs = [output],
        inputs = depset(
            srcs + [ctx.file._config],
            # py_proto_library names the protobuf runtime among its imports
            # but carries the runtime's sources only as runfiles.
            transitive = [
                info.transitive_sources
                for info in (target[PyInfo], ctx.attr._protobuf[PyInfo])
            ] + [
                info.transitive_pyi_files
                for info in (target[PyInfo], ctx.attr._protobuf[PyInfo])
            ] + [
                distributions.files,
                ctx.attr._protobuf[DefaultInfo].default_runfiles.files,
            ],
        ),
        tools = [ty],
        env = {"TY_MAX_PARALLELISM": "1"},
        # A distribution without Python sources or stubs, such as one of only
        # native libraries, stages no directory, and ty rejects a missing path.
        command = """\
output="$1"
ty="$2"
search_paths="$3"
shift 3
while IFS= read -r path; do
    if [ -d "$path" ]; then
        set -- --extra-search-path "$path" "$@"
    fi
done < "$search_paths"
"$ty" check --no-progress "$@" > "$output" 2>&1 || {
    status=$?
    cat "$output" >&2
    exit "$status"
}
""",
        arguments = [output.path, ty.path, search_paths, args],
        mnemonic = "Ty",
        progress_message = "Type checking %{label}",
    )
    return [OutputGroupInfo(ty = depset([output], transitive = checked)), distributions]

ty_aspect = aspect(
    implementation = _ty_impl,
    attr_aspects = ["deps"],
    attrs = {
        "_config": attr.label(
            default = "//:ty.toml",
            allow_single_file = True,
        ),
        # Resolved for the exec platform, like ty itself: the aspect also visits
        # firmware targets, whose platform has no wheels.
        "_protobuf": attr.label(
            default = "//third_party/python:protobuf",
            cfg = "exec",
            providers = [PyInfo],
        ),
        "_ty": attr.label(
            default = "@pypi//ty",
            cfg = "exec",
        ),
    },
)
