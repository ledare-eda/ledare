# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests for `ledare_pdk` validation wiring and `PdkInfo` propagation."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:listing.bzl", "CHECKS", "ESTIMATES")
load("//ledare:pdk.bzl", "PdkInfo")

def _pdk_validation_wired_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    has_path = bool(ctx.attr.expected_validation)
    has_target = ctx.attr.expected_validation_from != None
    asserts.true(
        env,
        has_path != has_target,
        "set exactly one of expected_validation or expected_validation_from",
    )
    if has_target:
        expected = [f.path for f in ctx.attr.expected_validation_from[OutputGroupInfo]._validation.to_list()]
        actual = [f.path for f in target[OutputGroupInfo]._validation.to_list()]
        asserts.true(
            env,
            len(expected) > 0,
            "%s should have _validation outputs" % ctx.attr.expected_validation_from.label,
        )
        for path in expected:
            asserts.true(
                env,
                path in actual,
                "%s _validation (%s) should contain %s" % (target.label, actual, path),
            )
    elif has_path:
        validations = [f.short_path for f in target[OutputGroupInfo]._validation.to_list()]
        asserts.true(
            env,
            ctx.attr.expected_validation in validations,
            "%s _validation (%s) should contain %s" % (
                target.label,
                validations,
                ctx.attr.expected_validation,
            ),
        )
    if ctx.attr.expected_arg:
        actions = [a for a in target.actions if a.mnemonic == "LedareValidatePdkName"]
        asserts.equals(env, 1, len(actions), "expected one LedareValidatePdkName action")
        asserts.true(
            env,
            ctx.attr.expected_arg in actions[0].argv,
            "LedareValidatePdkName argv %s should contain %s" % (
                actions[0].argv,
                ctx.attr.expected_arg,
            ),
        )
    return analysistest.end(env)

pdk_validation_wired_test = analysistest.make(
    _pdk_validation_wired_impl,
    attrs = {
        "expected_arg": attr.string(),
        "expected_validation": attr.string(),
        "expected_validation_from": attr.label(),
    },
)

def _pdk_default_runfiles_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    default_files = [f.short_path for f in target[DefaultInfo].files.to_list()]
    runfiles = [f.short_path for f in target[DefaultInfo].default_runfiles.files.to_list()]
    asserts.equals(
        env,
        [info.descriptor.short_path],
        default_files,
        "ledare_pdk DefaultInfo.files should contain only the descriptor",
    )
    asserts.equals(
        env,
        [info.descriptor.short_path],
        runfiles,
        "ledare_pdk DefaultInfo.default_runfiles should contain only the descriptor (never installed trees or models)",
    )
    return analysistest.end(env)

pdk_default_runfiles_test = analysistest.make(_pdk_default_runfiles_impl)

def _pdk_render_runfiles_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = ctx.attr.pdk[PdkInfo]
    runfiles = {f.short_path: True for f in target[DefaultInfo].default_runfiles.files.to_list()}
    for required in [info.runfiles_manifest, info.descriptor, info.layer_properties_file]:
        if required != None:
            asserts.true(
                env,
                required.short_path in runfiles,
                "ledare_pdk_render runfiles should contain %s" % required.short_path,
            )
    forbidden = []
    for f in [
        info.signoff,
        info.cell_devices,
        info.model_bins,
        info.root,
        info.models,
        info.mismatch_models,
    ]:
        if f != None:
            forbidden.append(f)
    for entries in (info.estimate_read_files, info.stress_coefficients):
        for _, f in sorted(entries.items()):
            forbidden.append(f)
    for group in info.installed:
        for f in group.files.to_list():
            forbidden.append(f)
    for f in forbidden:
        asserts.false(
            env,
            f.short_path in runfiles,
            "ledare_pdk_render runfiles must not carry %s" % f.short_path,
        )
    return analysistest.end(env)

pdk_render_runfiles_test = analysistest.make(
    _pdk_render_runfiles_impl,
    attrs = {
        "pdk": attr.label(
            mandatory = True,
            providers = [PdkInfo],
        ),
    },
)

def _pdk_list_provider_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    actual_checks = [c.key for c in info.checks]
    actual_pools = [p.kind for p in info.pools]
    asserts.equals(
        env,
        ctx.attr.expected_checks,
        actual_checks,
        "PdkInfo.checks keys should preserve declaration order",
    )
    asserts.equals(
        env,
        ctx.attr.expected_pools,
        actual_pools,
        "PdkInfo.pools kinds should preserve declaration order",
    )
    list_outputs = target[OutputGroupInfo].list.to_list()
    asserts.equals(
        env,
        [info.list.short_path],
        [f.short_path for f in list_outputs],
        "OutputGroupInfo.list should expose PdkInfo.list",
    )
    asserts.equals(
        env,
        [info.descriptor.short_path],
        [f.short_path for f in target[DefaultInfo].files.to_list()],
        "DefaultInfo.files should remain descriptor-only when checks and pools are set",
    )
    return analysistest.end(env)

pdk_list_provider_test = analysistest.make(
    _pdk_list_provider_impl,
    attrs = {
        "expected_checks": attr.string_list(mandatory = True),
        "expected_pools": attr.string_list(mandatory = True),
    },
)

# Transitional metadata writer for `pdk_lists_agreement_test` (deleted in step
# 2.18 when `CHECKS` and the catalogue go).
def _checks_metadata_file_impl(ctx):
    lines = []
    for key, spec in sorted(CHECKS.items()):
        lines.append("check|%s|%d|%d|%d|%s|%d|%d|%d" % (
            key,
            1 if spec.figure else 0,
            1 if spec.layout else 0,
            1 if spec.opt_out else 0,
            spec.opt_out_follows,
            1 if spec.deck else 0,
            1 if spec.spec else 0,
            1 if spec.unfinished else 0,
        ))
    for name, spec in sorted(ESTIMATES.items()):
        if spec.plans:
            lines.append("planned_estimate|" + name)
    for pdk_name, target in sorted(ctx.attr.pdks.items()):
        info = target[PdkInfo]
        lines.append("pdk_estimates|%s|%s" % (pdk_name, ",".join(info.estimates)))
        lines.append("pdk_guideline_checks|%s|%s" % (pdk_name, ",".join(info.guideline_checks)))
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "\n".join(lines) + "\n")
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

checks_metadata_file = rule(
    implementation = _checks_metadata_file_impl,
    attrs = {
        "pdks": attr.string_keyed_label_dict(
            mandatory = True,
            providers = [PdkInfo],
        ),
    },
)

# Expected toolbox tool traits matching `ledare/layout/layout.bzl` and
# `_POOL_CHECKS` / `_CIRCUIT_POOL_CHECKS` in `ledare/ledare.bzl`.
_EXPECTED_POOL_TOOL_TRAITS = {
    "diode_bias": struct(
        answers_set = "voltages",
        circuit_mode = True,
        memory_mb = 512,
        mnemonic = "LedareDiodeBiasReport",
        plans_pool = "",
        program_name = "diode_bias_report",
        progress_message = "Holding the diodes of %{label} reverse-biased",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = True,
    ),
    "electromigration": struct(
        answers_set = "electromigration",
        circuit_mode = False,
        memory_mb = 1024,
        mnemonic = "LedareElectromigrationReport",
        plans_pool = "electromigration",
        program_name = "electromigration_report",
        progress_message = "Measuring the current in the wires of %{label}",
        reads_cells = True,
        reads_children = True,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "high_voltage_wells": struct(
        answers_set = "",
        circuit_mode = False,
        memory_mb = 512,
        mnemonic = "LedareHighVoltageWellsReport",
        plans_pool = "",
        program_name = "high_voltage_wells_report",
        progress_message = "Measuring the voltages of the wells of %{label}",
        reads_cells = True,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = True,
    ),
    "hot_carriers": struct(
        answers_set = "hot_carriers",
        circuit_mode = True,
        memory_mb = 512,
        mnemonic = "LedareHotCarriersReport",
        plans_pool = "",
        program_name = "hot_carriers_report",
        progress_message = "Holding the least-length MOSFETs of %{label} to hot carriers' figures",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = False,
        reads_pools = ["electromigration", "channel"],
        reads_signoff = False,
    ),
    "narrow_poly": struct(
        answers_set = "narrow_poly",
        circuit_mode = False,
        memory_mb = 1024,
        mnemonic = "LedareNarrowPolyReport",
        plans_pool = "",
        program_name = "narrow_poly_report",
        progress_message = "Measuring the width and the DC drop of the poly of %{label}",
        reads_cells = True,
        reads_children = False,
        reads_circuit = True,
        reads_periods = False,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "poly_currents": struct(
        answers_set = "poly_currents",
        circuit_mode = False,
        memory_mb = 1024,
        mnemonic = "LedarePolyCurrentsReport",
        plans_pool = "",
        program_name = "poly_currents_report",
        progress_message = "Measuring the current in the poly of %{label}",
        reads_cells = True,
        reads_children = False,
        reads_circuit = True,
        reads_periods = False,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "preferred_resistor_currents": struct(
        answers_set = "",
        circuit_mode = True,
        memory_mb = 512,
        mnemonic = "LedarePreferredResistorCurrentsReport",
        plans_pool = "",
        program_name = "preferred_resistor_currents_report",
        progress_message = "Holding the resistors of %{label} to the current that the PDK prefers",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = True,
    ),
    "resistor_currents": struct(
        answers_set = "",
        circuit_mode = True,
        memory_mb = 512,
        mnemonic = "LedareResistorCurrentsReport",
        plans_pool = "",
        program_name = "resistor_currents_report",
        progress_message = "Measuring the current in the resistors of %{label}",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = True,
    ),
    "voltages": struct(
        answers_set = "voltages",
        circuit_mode = True,
        memory_mb = 512,
        mnemonic = "LedareVoltagesReport",
        plans_pool = "",
        program_name = "voltages_report",
        progress_message = "Measuring the voltages across the devices of %{label}",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
}

def _pdk_tools_agreement_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]

    planned_estimates = sorted([e for e in info.estimates if ESTIMATES[e].plans])
    asserts.equals(env, ["electromigration", "channel"], [p.kind for p in info.pools])

    em_pool = info.pools[0]
    asserts.equals(env, "electromigration", em_pool.opt_out_key)
    asserts.equals(env, planned_estimates, em_pool.estimates)
    asserts.equals(env, [info.answers["pool"].short_path], [f.short_path for f in em_pool.figures.to_list()])
    asserts.true(env, em_pool.planner != None, "electromigration pool must set planner")
    asserts.equals(env, "plan_rust", em_pool.planner.executable.basename)
    asserts.true(env, em_pool.readings_program != None, "electromigration pool must set readings_program")
    asserts.equals(env, "pool_readings_rust", em_pool.readings_program.executable.basename)

    ch_pool = info.pools[1]
    asserts.equals(env, "", ch_pool.opt_out_key)
    asserts.equals(env, planned_estimates, ch_pool.estimates)
    asserts.equals(env, [info.answers["pool"].short_path], [f.short_path for f in ch_pool.figures.to_list()])
    asserts.true(env, ch_pool.planner != None, "channel pool must set planner")
    asserts.equals(env, "plan_rust", ch_pool.planner.executable.basename)
    asserts.equals(env, None, ch_pool.readings_program)

    for check in info.checks:
        if check.kind != "tool":
            continue
        tool = check.tool
        if tool.shape == "drc":
            asserts.equals(env, "LedareDrc", tool.mnemonic)
            asserts.equals(env, "Checking the layout of %{label} by its PDK's DRC decks", tool.progress_message)
            asserts.equals(env, "LedareDrcAdapt", tool.adapter_mnemonic)
            asserts.equals(env, "Adapting the DRC report of %{label}", tool.adapter_progress_message)
            asserts.equals(env, "check", tool.program.executable.basename)
            asserts.true(env, tool.adapter != None, "drc tool must set adapter")
            asserts.equals(env, "drc_adapt", tool.adapter.executable.basename)
            asserts.equals(env, True, tool.reads_cells)
            asserts.equals(env, False, tool.reads_circuit)
            asserts.equals(env, False, tool.circuit_mode)
            asserts.equals(env, [info.signoff.short_path], [f.short_path for f in tool.config.to_list()])
        elif tool.shape == "signoff":
            asserts.equals(env, "LedareSignoff", tool.mnemonic)
            asserts.equals(env, "Checking the cells of %{label} for what sign-off checks", tool.progress_message)
            asserts.equals(env, True, tool.circuit_mode)
            asserts.equals(env, "LedareCircuitSignoff", tool.circuit_mnemonic)
            asserts.equals(env, "Checking the circuit of %{label} for what sign-off checks without a layout", tool.circuit_progress_message)
            asserts.equals(env, "signoff", tool.program.executable.basename)
            asserts.equals(env, True, tool.reads_cells)
            asserts.equals(env, True, tool.reads_circuit)
            asserts.equals(env, [info.answers["signoff"].short_path], [f.short_path for f in tool.config.to_list()])
        elif tool.shape == "pool_check":
            asserts.true(
                env,
                check.key in _EXPECTED_POOL_TOOL_TRAITS,
                "unexpected pool_check key %r" % check.key,
            )
            exp = _EXPECTED_POOL_TOOL_TRAITS[check.key]
            asserts.equals(env, exp.program_name, tool.program.executable.basename)
            asserts.equals(env, exp.mnemonic, tool.mnemonic)
            asserts.equals(env, exp.progress_message, tool.progress_message)
            asserts.equals(env, exp.memory_mb, tool.memory_mb)
            asserts.equals(env, exp.reads_pools, tool.reads_pools)
            asserts.equals(env, exp.plans_pool, tool.plans_pool)
            asserts.equals(env, exp.reads_cells, tool.reads_cells)
            asserts.equals(env, exp.reads_children, tool.reads_children)
            asserts.equals(env, exp.reads_circuit, tool.reads_circuit)
            asserts.equals(env, exp.reads_periods, tool.reads_periods)
            asserts.equals(env, exp.reads_signoff, tool.reads_signoff)
            asserts.equals(env, exp.answers_set, tool.answers_set)
            asserts.equals(env, exp.circuit_mode, tool.circuit_mode)
            expected_config = []
            if exp.reads_signoff:
                expected_config.append(info.signoff.short_path)
            if exp.answers_set:
                expected_config.append(info.answers[exp.answers_set].short_path)
            asserts.equals(
                env,
                sorted(expected_config),
                sorted([f.short_path for f in tool.config.to_list()]),
            )

    return analysistest.end(env)

pdk_tools_agreement_test = analysistest.make(_pdk_tools_agreement_impl)
