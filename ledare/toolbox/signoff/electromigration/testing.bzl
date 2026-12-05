# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's electromigration configuration filled as a block that takes every
planned estimate has it, for the toolbox's tests."""

load("//ledare:pdk.bzl", "PdkInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")

visibility(["//ledare/toolbox/signoff/..."])

def _pdk_electromigration_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    entries = [entry for entry in pdk_info.checks if entry.key == "electromigration"]
    if not entries or entries[0].tool == None or entries[0].tool.block_filler == None:
        fail("%s: %s lists no electromigration check whose tool fills its configuration for each block" % (ctx.label, pdk_info.name))
    tool = entries[0].tool
    pools = [pool for pool in pdk_info.pools if pool.kind == tool.plans_pool]
    names = {name: True for pool in pools[:1] for name in pool.estimates}
    planned = [
        est.file
        for est in sorted(pdk_info.estimates, key = lambda est: est.name)
        if est.name in names
    ]
    estimates = [est.file for est in tool.estimates]
    config = tool.config.to_list()
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = tool.block_filler,
        args = ["--pdk=" + pdk_info.name] +
               ["--config=" + f.path for f in config] +
               ["--planned=" + f.path for f in planned] +
               ["--estimate=" + f.path for f in estimates] +
               ["--out=" + out.path],
        inputs = config + planned + estimates,
        outputs = [out],
        mnemonic = "LedareElectromigrationConfig",
        progress_message = "Filling the electromigration check's configuration of %{label} as every planned estimate taken",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# `pdk`'s electromigration tool's configuration filled by its `block_filler`
# as a block that takes every estimate that the pool's planning reads has
# it, with no file of what it takes, as a block's sign-off reports run it
# (`_block_config` in ledare/signoff_reports.bzl): `<name>.binpb`.
pdk_electromigration_config = rule(
    implementation = _pdk_electromigration_config_impl,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
)
