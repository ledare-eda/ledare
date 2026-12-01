# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Rules for exporting public documentation metadata to //docs:agents_md."""

def _rlocationpath(ctx, file):
    if file.short_path.startswith("../"):
        return file.short_path[len("../"):]
    return (ctx.workspace_name or "_main") + "/" + file.short_path

def _rel_to_docs(ctx, file):
    path = file.short_path
    if path.startswith("../"):
        # Strip "../<repo_name>/"
        path = path.split("/", 2)[2]
    prefix = ctx.label.package + "/"
    if not path.startswith(prefix):
        fail("Expected public doc under %r, got %r" % (prefix, path))
    return path[len(prefix):]

def _public_docs_manifest_impl(ctx):
    entries = sorted([
        (_rel_to_docs(ctx, f), _rlocationpath(ctx, f))
        for f in ctx.files.docs
    ])
    out = ctx.actions.declare_file(ctx.label.name + ".manifest")
    content = "".join(["%s\t%s\n" % (rel, rloc) for rel, rloc in entries])
    ctx.actions.write(output = out, content = content)
    return [DefaultInfo(files = depset([out]))]

public_docs_manifest = rule(
    implementation = _public_docs_manifest_impl,
    attrs = {
        "docs": attr.label_list(
            allow_files = [".md"],
            mandatory = True,
        ),
    },
)

def _agents_md_script_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.expand_template(
        template = ctx.file.template,
        output = out,
        substitutions = {
            "@@MANIFEST_RLOCATION@@": _rlocationpath(ctx, ctx.file.manifest),
        },
        is_executable = True,
    )
    return [DefaultInfo(files = depset([out]))]

agents_md_script = rule(
    implementation = _agents_md_script_impl,
    attrs = {
        "manifest": attr.label(
            allow_single_file = True,
            mandatory = True,
        ),
        "template": attr.label(
            allow_single_file = True,
            mandatory = True,
        ),
    },
)
