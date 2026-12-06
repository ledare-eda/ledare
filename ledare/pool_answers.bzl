# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layout pools' answers: a PDK's descriptor's sign-off figures filled from
the estimates that the pools' planning reads.

The pools' planners, their readings' program and the pool checks that don't
plan the pool read the PDK's descriptor's answers (`DescriptorSignoff`,
ledare/pdk/pdk.proto) filled first from the estimates that the planning reads
(`plans = True`), as a block takes them, as a `DescriptorAnswers`
(ledare/pdk/descriptor_answers.proto). answers.rs (`//ledare/pdk:answers_tool`)
writes it, its action's mnemonic `LedarePoolAnswers`: each block's own
(`_planned_answers` in ledare/ledare.bzl), compiled from what its extraction's
file says that it takes of those estimates, and the PDK's own of a block that
takes every one, which a pool's entry gives as its `figures`
(`ledare_pool_answers`). A pool's identity hashes the file's bytes
(ledare/toolbox/signoff/pools/layout_pool.rs), so its encoding, its estimates'
order and a block's declines and overrides are kept byte-identical to what
answers.py wrote.
"""

load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")

visibility("public")

POOL_ANSWERS_TOOL_ATTR = {
    "_pool_answers_tool": attr.label(default = Label("//ledare/pdk:answers_tool"), executable = True, cfg = "exec"),
}

def pool_answers_action(ctx, out, descriptor, planned, taken = None):
    """Writes `out`, the pools' answers of `descriptor`'s PDK.

    Of a rule with `POOL_ANSWERS_TOOL_ATTR`.

    Args:
      ctx: The rule's context.
      out: The File to write.
      descriptor: The PDK's compiled descriptor.
      planned: The read parts of the estimates that the pools' planning reads,
        in their names' order.
      taken: What a block takes of them, its extraction's `TakenEstimates`,
        or None of the PDK's own, which takes every one.
    """
    taken_files = [taken] if taken else []
    single_cpu_action(
        ctx,
        runner = ctx.attr._pool_answers_tool[DefaultInfo].files_to_run,
        args = ["--descriptor=" + descriptor.path] +
               ["--planned=" + f.path for f in planned] +
               ["--taken-estimates=" + f.path for f in taken_files] + ["--out=" + out.path],
        inputs = [descriptor] + planned + taken_files,
        outputs = [out],
        mnemonic = "LedarePoolAnswers",
        progress_message = "Filling the pools' answers of %{label} from the estimates that their planning reads",
    )

def planned_estimate_files(pdk_info):
    """The read parts of the estimates that `pdk_info`'s pools' planning reads.

    Of those that the PDK's pool entries list (`PdkInfo.pools`' `estimates`,
    which `ledare_pdk` holds every pool to list alike), in their names' order.

    Args:
      pdk_info: A `PdkInfo` provider that lists a layout pool.

    Returns:
      A list of Files.
    """
    names = {name: True for pool in pdk_info.pools for name in pool.estimates}
    return [
        est.file
        for est in sorted(pdk_info.estimates, key = lambda est: est.name)
        if est.name in names
    ]

def _ledare_pool_answers_impl(ctx):
    planned = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates if target[PdkEstimateInfo].plans],
        key = lambda est: est.name,
    )
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    pool_answers_action(ctx, out, ctx.file.descriptor, [est.file for est in planned])
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

ledare_pool_answers = rule(
    implementation = _ledare_pool_answers_impl,
    doc = """Writes a PDK's layout pools' answers, `<name>.binpb`, which its pool entries give as their `figures`.

The PDK's descriptor's sign-off figures (`DescriptorSignoff`) filled from those
of `estimates` that the pools' planning reads (`plans = True`), in their names'
order, of a block that takes every one, as a `ledare.DescriptorAnswers`: what
the pools' planners and readings' program read where no block compiles its
own, as of a test's fixture.""",
    attrs = dict(
        {
            "descriptor": attr.label(
                allow_single_file = [".binpb"],
                mandatory = True,
                doc = "The PDK's compiled descriptor `.binpb`.",
            ),
            "estimates": attr.label_list(
                providers = [PdkEstimateInfo],
                doc = "The PDK package's `ledare_estimate` targets; those with `plans = True` fill the answers.",
            ),
        },
        **POOL_ANSWERS_TOOL_ATTR
    ),
)
