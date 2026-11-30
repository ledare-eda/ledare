# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run license checks only when the lint aspect is requested."""

load("@license_sources//:paths.bzl", "PATHS", "SOURCE_PATHS")
load("//LICENSES:lint.bzl", "LicenseLintRootInfo")
load(":spdx_policy.bzl", "SPDX_COPYRIGHT_HOLDER", "SPDX_DIRECTORIES")

_BUILDS = [path for path in SOURCE_PATHS if path.split("/")[-1] in ["BUILD", "BUILD.bazel"]]
_QUERIES = ["//%s:license_query" % "/".join(path.split("/")[:-1]) for path in _BUILDS]

def _license_lint_impl(_target, ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("--out", report)
    args.add("--build-checker", ctx.executable._build_checker)
    args.add("--license-ids", ctx.file._license_ids)
    args.add("--exception-ids", ctx.file._exception_ids)
    args.add("--copyright-holder", SPDX_COPYRIGHT_HOLDER)
    args.add_all(["=Apache-2.0"] + ["%s=%s" % (root, term) for root, term in SPDX_DIRECTORIES.items()], before_each = "--first-party")
    args.add("--source-root", ctx.files._sources[0].owner.workspace_root)
    args.add_all(PATHS, before_each = "--path")
    args.add_all(ctx.files._sources, before_each = "--source")
    args.add_all(ctx.files._queries, before_each = "--query")
    args.use_param_file("@%s", use_always = True)
    args.set_param_file_format("multiline")

    ctx.actions.run(
        executable = ctx.executable._checker,
        tools = [ctx.executable._build_checker],
        arguments = [args],
        inputs = ctx.files._sources + ctx.files._queries + [ctx.file._license_ids, ctx.file._exception_ids],
        outputs = [report],
        mnemonic = "LicenseLint",
        progress_message = "Checking repository SPDX notices and Bazel license metadata",
    )
    return [OutputGroupInfo(rules_lint_human = depset([report]))]

license_lint = aspect(
    implementation = _license_lint_impl,
    required_providers = [LicenseLintRootInfo],
    attrs = {
        "_build_checker": attr.label(
            default = "//third_party/lint:license_build_files",
            executable = True,
            cfg = "exec",
        ),
        "_checker": attr.label(
            default = "//third_party/lint:license_lint_tool",
            executable = True,
            cfg = "exec",
        ),
        "_exception_ids": attr.label(
            default = "@spdx_exception_ids//file",
            allow_single_file = True,
        ),
        "_license_ids": attr.label(
            default = "@spdx_license_ids//file",
            allow_single_file = True,
        ),
        "_queries": attr.label_list(default = _QUERIES),
        "_sources": attr.label(
            default = "@license_sources//:files",
            allow_files = True,
        ),
    },
)
