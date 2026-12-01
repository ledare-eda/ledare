# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check project template pins in the lint output group."""

def _project_template_bazelversion_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add(ctx.file.version)
    args.add(ctx.file.template_version)
    args.add(report)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = [ctx.file.version, ctx.file.template_version],
        outputs = [report],
        mnemonic = "ProjectTemplateBazelVersion",
        progress_message = "Checking the project template's Bazel version",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

project_template_bazelversion = rule(
    implementation = _project_template_bazelversion_impl,
    attrs = {
        "template_version": attr.label(allow_single_file = True, mandatory = True),
        "version": attr.label(allow_single_file = True, mandatory = True),
        "_checker": attr.label(
            default = "//tools/lint:project_template_bazelversion_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _project_template_toolchain_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [ctx.file.module.path, ctx.file.template.path, report.path],
        inputs = [ctx.file.module, ctx.file.template],
        outputs = [report],
        mnemonic = "ProjectTemplateToolchain",
        progress_message = "Checking the project template's pinned C/C++ toolchain",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

project_template_toolchain = rule(
    implementation = _project_template_toolchain_impl,
    attrs = {
        "module": attr.label(allow_single_file = True, mandatory = True),
        "template": attr.label(allow_single_file = True, mandatory = True),
        "_checker": attr.label(
            default = "//tools/lint:project_template_toolchain_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _project_template_files_impl(ctx):
    root = ctx.path(ctx.attr.root).dirname.get_child("project_template")
    for name in ["MODULE.bazel", ".bazelversion"]:
        ctx.symlink(root.get_child(name), name)
    ctx.file("BUILD.bazel", 'exports_files(["MODULE.bazel", ".bazelversion"])\n')

# Bazel ignores the nested workspace for package discovery and does not create
# its source links in the execroot. A repository view makes these declared
# inputs available to sandboxed checks without loading the template's BUILD.
project_template_files = repository_rule(
    implementation = _project_template_files_impl,
    attrs = {"root": attr.label(allow_single_file = True, mandatory = True)},
    local = True,
)
