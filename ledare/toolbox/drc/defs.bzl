# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured DRC tool macro for PDK packages."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk.bzl", "ledare_check_tool")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

def _drc_judge_config_impl(ctx):
    src = ctx.file.src
    if src.extension != "txtpb":
        return [DefaultInfo(files = depset([src]), runfiles = ctx.runfiles(files = [src]))]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    binary_proto_action(
        ctx,
        src = src,
        out = out,
        message = "ledare.DrcJudgeConfig",
        descriptor_sets = ctx.attr._judge_config_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

drc_judge_config = rule(
    implementation = _drc_judge_config_impl,
    doc = """Compiles a PDK's DRC judge configuration (`ledare.DrcJudgeConfig`).

`src` is its textproto, which this compiles to `<name>.binpb`, or a compiled
`.binpb`, which it passes on: each entry beside `drc` that the PDK's list
answers by the DRC tool, with the deck and the rules of it that report the
entry (`hazards`), and the package's guideline IDs that Ledare's checks judge
(`package_guidelines`). It compiles the textproto itself, so that a PDK package
outside Ledare needs none of Ledare's internal schema targets.""",
    attrs = {
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's `ledare.DrcJudgeConfig`: its textproto, or its compiled `.binpb`.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_judge_config_proto": attr.label(
            default = Label("//ledare/signoff/drc:judge_config_proto"),
            providers = [ProtoInfo],
        ),
    },
)

def drc_tool(name, decks, judge = None, **kwargs):
    """Declares the toolbox DRC tool (`shape = "drc"`).

    Its run reads `decks` alone. What the decks' rules mean to Ledare's
    judging, `judge`, is the tool's judge-only `config`, which the sign-off
    test's judge and the sign-off table read and the DRC run doesn't, so that
    an edit of it reruns no DRC (proposals/done/pdk_packages.md, "Step 2's toolbox
    split", 2.18).

    Args:
      name: The tool's target name.
      decks: The `drc_config` target (`//third_party/drc:defs.bzl`) bundling
        the configured decks, output kinds, package-owned decks, and PDK files
        that the DRC runner reads.
      judge: The PDK's `ledare.DrcJudgeConfig`, a textproto or a compiled
        `.binpb`, which `<name>_judge` compiles (`drc_judge_config`); none
        where the list answers no entry but `drc` by the tool and the
        package names no guideline that Ledare's checks judge.
      **kwargs: Passed to `ledare_check_tool`; `testonly` and `visibility`
        also apply to the compiled judge configuration.
    """
    config = []
    if judge:
        drc_judge_config(
            name = name + "_judge",
            src = judge,
            testonly = kwargs.get("testonly", False),
            visibility = kwargs.get("visibility"),
        )
        config = [":" + name + "_judge"]
    ledare_check_tool(
        name = name,
        shape = "drc",
        program = Label("//ledare/toolbox/drc:drc_program"),
        mnemonic = "LedareDrc",
        progress_message = "Checking the layout of %{label} by its PDK's DRC decks",
        adapter = Label("//ledare/toolbox/drc:drc_adapt"),
        adapter_mnemonic = "LedareDrcAdapt",
        adapter_progress_message = "Adapting the DRC report of %{label}",
        reads_cells = True,
        decks = decks,
        config = config,
        **kwargs
    )
