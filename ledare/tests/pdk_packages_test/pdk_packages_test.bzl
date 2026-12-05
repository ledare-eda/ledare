# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests for `ledare_pdk` validation wiring and `PdkInfo` propagation."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:block_info.bzl", "LedareBlockInfo")
load("//ledare:listing.bzl", "CHECKS")
load("//ledare:pdk.bzl", "PdkInfo", "PdkSimulatorInfo")
load("//ledare:pdk_checks.bzl", "PdkCheckProgramInfo", "PdkPoolProgramInfo")
load("//ledare:signoff_reports.bzl", "LedareReadingsInfo")
load("//ledare/spec:simulation.bzl", "SimulationsInfo", "sessions_info_for_tests")
load("//ledare/spec/gate:unlisted.bzl", "unlisted_pool")
load("//third_party/drc:defs.bzl", "DrcConfigInfo")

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

def _pdk_estimate_files_validated_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    validations = {f.path: True for f in target[OutputGroupInfo]._validation.to_list()}
    actions = [
        a
        for a in target.actions
        if any([out.path in validations for out in a.outputs.to_list()])
    ]
    asserts.true(
        env,
        len(actions) > 0,
        "%s should have at least one _validation action" % target.label,
    )
    validated_inputs = {
        f.path: True
        for a in actions
        for f in a.inputs.to_list()
    }
    asserts.true(
        env,
        len(info.estimates) > 0,
        "%s should declare at least one estimate" % target.label,
    )
    for est in info.estimates:
        asserts.true(
            env,
            est.file.path in validated_inputs,
            "%s _validation actions must depend on estimate file %s" % (target.label, est.file.path),
        )
        if est.coefficients != None:
            asserts.true(
                env,
                est.coefficients.path in validated_inputs,
                "%s _validation actions must depend on stress coefficients %s" % (
                    target.label,
                    est.coefficients.path,
                ),
            )
    return analysistest.end(env)

pdk_estimate_files_validated_test = analysistest.make(_pdk_estimate_files_validated_impl)

_DutActionsInfo = provider(
    doc = "Collects `LedareBlockUnderTest` actions along a spec pool's `previous` round chain.",
    fields = ["actions"],
)

def _collect_dut_actions_aspect_impl(target, ctx):
    found = [a for a in target.actions if a.mnemonic == "LedareBlockUnderTest"]
    prev = getattr(ctx.rule.attr, "previous", None)
    if prev != None and _DutActionsInfo in prev:
        found = prev[_DutActionsInfo].actions + found
    return [_DutActionsInfo(actions = found)]

_collect_dut_actions_aspect = aspect(
    implementation = _collect_dut_actions_aspect_impl,
    attr_aspects = ["previous"],
)

def _dut_action_excludes_pdk_list_impl(ctx):
    env = analysistest.begin(ctx)
    pdk_info = ctx.attr.pdk[PdkInfo]
    actions = ctx.attr.pool[_DutActionsInfo].actions
    asserts.equals(
        env,
        1,
        len(actions),
        "%s should declare one LedareBlockUnderTest action" % ctx.attr.pool.label,
    )
    action = actions[0]
    inputs = {f.path: True for f in action.inputs.to_list()}
    asserts.false(
        env,
        pdk_info.list.path in inputs,
        "LedareBlockUnderTest must not depend on PdkInfo.list (%s)" % pdk_info.list.path,
    )
    for arg in action.argv:
        asserts.false(
            env,
            arg.startswith("--pdk-list="),
            "LedareBlockUnderTest must not take --pdk-list: %s" % arg,
        )
    for expected in ctx.attr.expected_args:
        asserts.true(
            env,
            expected in action.argv,
            "LedareBlockUnderTest argv %s should contain %s" % (action.argv, expected),
        )
    return analysistest.end(env)

dut_action_excludes_pdk_list_test = analysistest.make(
    _dut_action_excludes_pdk_list_impl,
    attrs = {
        "expected_args": attr.string_list(),
        "pdk": attr.label(
            mandatory = True,
            providers = [PdkInfo],
        ),
        "pool": attr.label(
            aspects = [_collect_dut_actions_aspect],
            mandatory = True,
        ),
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
    planned = {}
    for pdk_name, target in sorted(ctx.attr.pdks.items()):
        info = target[PdkInfo]
        for est in info.estimates:
            if est.plans:
                planned[est.name] = True
        lines.append("pdk_estimates|%s|%s" % (pdk_name, ",".join(sorted([e.name for e in info.estimates]))))
        lines.append("pdk_guideline_matching_rules|%s|%s" % (pdk_name, ",".join(info.guideline_matching_rules)))
    for name in sorted(planned):
        lines.append("planned_estimate|" + name)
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

# Expected toolbox tool traits: those of the actions that the per-check report
# targets declared before the sign-off reports ran the tools
# (`ledare/signoff_reports.bzl`), whose command lines they keep.
_EXPECTED_POOL_TOOL_TRAITS = {
    "diode_bias": struct(
        answers_set = "",
        circuit_mode = True,
        config_attr = "expected_diode_bias_config",
        memory_mb = 512,
        mnemonic = "LedareDiodeBiasReport",
        plans_pool = "",
        program_attr = "_expected_diode_bias_report",
        progress_message = "Holding the diodes of %{label} reverse-biased",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "electromigration": struct(
        answers_set = "",
        circuit_mode = False,
        config_attr = "expected_electromigration_config",
        estimates_attr = "expected_electromigration_estimates",
        memory_mb = 1024,
        mnemonic = "LedareElectromigrationReport",
        plans_pool = "electromigration",
        program_attr = "_expected_electromigration_report",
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
        config_attr = "expected_high_voltage_wells_config",
        memory_mb = 512,
        mnemonic = "LedareHighVoltageWellsReport",
        plans_pool = "",
        program_attr = "_expected_high_voltage_wells_report",
        progress_message = "Measuring the voltages of the wells of %{label}",
        reads_cells = True,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "hot_carriers": struct(
        answers_set = "",
        circuit_mode = True,
        config_attr = "expected_hot_carriers_config",
        memory_mb = 512,
        mnemonic = "LedareHotCarriersReport",
        plans_pool = "",
        program_attr = "_expected_hot_carriers_report",
        progress_message = "Holding the least-length MOSFETs of %{label} to hot carriers' figures",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = False,
        reads_pools = ["electromigration", "channel"],
        reads_signoff = False,
    ),
    "narrow_poly": struct(
        answers_set = "",
        circuit_mode = False,
        config_attr = "expected_narrow_poly_config",
        memory_mb = 1024,
        mnemonic = "LedareNarrowPolyReport",
        plans_pool = "",
        program_attr = "_expected_narrow_poly_report",
        progress_message = "Measuring the width and the DC drop of the poly of %{label}",
        reads_cells = True,
        reads_children = False,
        reads_circuit = True,
        reads_periods = False,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "poly_currents": struct(
        answers_set = "",
        circuit_mode = False,
        config_attr = "expected_poly_currents_config",
        memory_mb = 1024,
        mnemonic = "LedarePolyCurrentsReport",
        plans_pool = "",
        program_attr = "_expected_poly_currents_report",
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
        config_attr = "expected_preferred_resistor_currents_config",
        memory_mb = 512,
        mnemonic = "LedarePreferredResistorCurrentsReport",
        plans_pool = "",
        program_attr = "_expected_preferred_resistor_currents_report",
        progress_message = "Holding the resistors of %{label} to the current that the PDK prefers",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "resistor_currents": struct(
        answers_set = "",
        circuit_mode = True,
        config_attr = "expected_resistor_currents_config",
        memory_mb = 512,
        mnemonic = "LedareResistorCurrentsReport",
        plans_pool = "",
        program_attr = "_expected_resistor_currents_report",
        progress_message = "Measuring the current in the resistors of %{label}",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
    "voltages": struct(
        answers_set = "",
        circuit_mode = True,
        config_attr = "expected_voltages_config",
        memory_mb = 512,
        mnemonic = "LedareVoltagesReport",
        plans_pool = "",
        program_attr = "_expected_voltages_report",
        progress_message = "Measuring the voltages across the devices of %{label}",
        reads_cells = False,
        reads_children = False,
        reads_circuit = True,
        reads_periods = True,
        reads_pools = ["electromigration"],
        reads_signoff = False,
    ),
}

_TOOLS_AGREEMENT_ATTRS = {
    "expected_diode_bias_config": attr.label_list(allow_files = True),
    "expected_drc_config": attr.label_list(allow_files = True),
    "expected_drc_decks": attr.label(providers = [DrcConfigInfo]),
    "expected_electromigration_config": attr.label_list(allow_files = True),
    "expected_electromigration_estimates": attr.string_list(),
    "expected_high_voltage_wells_config": attr.label_list(allow_files = True),
    "expected_hot_carriers_config": attr.label_list(allow_files = True),
    "expected_narrow_poly_config": attr.label_list(allow_files = True),
    "expected_poly_currents_config": attr.label_list(allow_files = True),
    "expected_preferred_resistor_currents_config": attr.label_list(allow_files = True),
    "expected_resistor_currents_config": attr.label_list(allow_files = True),
    "expected_voltages_config": attr.label_list(allow_files = True),
    "_expected_channel_planner": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:channel_planner",
        executable = True,
    ),
    "_expected_diode_bias_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:diode_bias_report",
        executable = True,
    ),
    "_expected_drc_adapt": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/drc:drc_adapt",
        executable = True,
    ),
    "_expected_drc_check": attr.label(
        cfg = "exec",
        default = "//third_party/drc:check",
        executable = True,
    ),
    "_expected_electromigration_planner": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:electromigration_planner",
        executable = True,
    ),
    "_expected_electromigration_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:electromigration_report",
        executable = True,
    ),
    "_expected_high_voltage_wells_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:high_voltage_wells_report",
        executable = True,
    ),
    "_expected_hot_carriers_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:hot_carriers_report",
        executable = True,
    ),
    "_expected_narrow_poly_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:narrow_poly_report",
        executable = True,
    ),
    "_expected_poly_currents_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:poly_currents_report",
        executable = True,
    ),
    "_expected_pool_readings": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:pool_readings",
        executable = True,
    ),
    "_expected_preferred_resistor_currents_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:preferred_resistor_currents_report",
        executable = True,
    ),
    "_expected_resistor_currents_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:resistor_currents_report",
        executable = True,
    ),
    "_expected_signoff_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:signoff_report",
        executable = True,
    ),
    "_expected_voltages_report": attr.label(
        cfg = "exec",
        default = "//ledare/toolbox/signoff:voltages_report",
        executable = True,
    ),
}

def _check_eq(errors, what, expected, actual):
    if actual != expected:
        errors.append("%s mismatch: got %r, expected %r" % (what, actual, expected))

def _check_executable(errors, what, files_to_run, expected_file):
    if files_to_run == None or files_to_run.executable == None:
        errors.append("%s must set executable (expected %s)" % (what, expected_file.owner))
        return
    actual = files_to_run.executable
    if actual.owner != expected_file.owner or actual.short_path != expected_file.short_path:
        errors.append(
            "%s executable mismatch: got %s (%s), expected %s (%s)" % (
                what,
                actual.owner,
                actual.short_path,
                expected_file.owner,
                expected_file.short_path,
            ),
        )

def _pdk_tools_agreement_errors(ctx, info):
    errors = []
    planned_estimates = sorted([e.name for e in info.estimates if e.plans])
    _check_eq(errors, "pool kinds", ["electromigration", "channel"], [p.kind for p in info.pools])
    if len(info.pools) == 2:
        em_pool = info.pools[0]
        _check_eq(errors, "electromigration pool opt_out_key", "electromigration", em_pool.opt_out_key)
        _check_eq(errors, "electromigration pool estimates", planned_estimates, em_pool.estimates)
        _check_eq(
            errors,
            "electromigration pool figures",
            [info.answers["pool"].short_path],
            [f.short_path for f in em_pool.figures.to_list()],
        )
        _check_executable(
            errors,
            "electromigration pool planner",
            em_pool.planner,
            ctx.executable._expected_electromigration_planner,
        )
        _check_executable(
            errors,
            "electromigration pool readings_program",
            em_pool.readings_program,
            ctx.executable._expected_pool_readings,
        )

        ch_pool = info.pools[1]
        _check_eq(errors, "channel pool opt_out_key", "", ch_pool.opt_out_key)
        _check_eq(errors, "channel pool estimates", planned_estimates, ch_pool.estimates)
        _check_eq(
            errors,
            "channel pool figures",
            [info.answers["pool"].short_path],
            [f.short_path for f in ch_pool.figures.to_list()],
        )
        _check_executable(
            errors,
            "channel pool planner",
            ch_pool.planner,
            ctx.executable._expected_channel_planner,
        )
        _check_eq(errors, "channel pool readings_program", None, ch_pool.readings_program)

    for check in info.checks:
        if check.kind != "tool":
            continue
        tool = check.tool
        if tool.shape == "drc":
            _check_eq(errors, "%s mnemonic" % check.key, "LedareDrc", tool.mnemonic)
            _check_eq(
                errors,
                "%s progress_message" % check.key,
                "Checking the layout of %{label} by its PDK's DRC decks",
                tool.progress_message,
            )
            _check_eq(errors, "%s adapter_mnemonic" % check.key, "LedareDrcAdapt", tool.adapter_mnemonic)
            _check_eq(
                errors,
                "%s adapter_progress_message" % check.key,
                "Adapting the DRC report of %{label}",
                tool.adapter_progress_message,
            )
            _check_executable(
                errors,
                "%s program" % check.key,
                tool.program,
                ctx.executable._expected_drc_check,
            )
            _check_executable(
                errors,
                "%s adapter" % check.key,
                tool.adapter,
                ctx.executable._expected_drc_adapt,
            )
            _check_eq(errors, "%s reads_cells" % check.key, True, tool.reads_cells)
            _check_eq(errors, "%s reads_circuit" % check.key, False, tool.reads_circuit)
            _check_eq(errors, "%s circuit_mode" % check.key, False, tool.circuit_mode)
            _check_eq(
                errors,
                "%s config" % check.key,
                sorted([f.short_path for f in ctx.files.expected_drc_config]),
                sorted([f.short_path for f in tool.config.to_list()]),
            )
            if ctx.attr.expected_drc_decks != None:
                exp_decks = ctx.attr.expected_drc_decks[DrcConfigInfo]
                _check_eq(errors, "%s decks.decks" % check.key, exp_decks.decks.short_path, tool.decks.decks.short_path)
                _check_eq(
                    errors,
                    "%s decks.output_kinds" % check.key,
                    exp_decks.output_kinds.short_path if exp_decks.output_kinds != None else None,
                    tool.decks.output_kinds.short_path if tool.decks.output_kinds != None else None,
                )
                _check_eq(errors, "%s decks.pdk_root" % check.key, exp_decks.pdk_root, tool.decks.pdk_root)
                _check_eq(errors, "%s decks.package_root" % check.key, exp_decks.package_root, tool.decks.package_root)
        elif tool.shape == "signoff":
            _check_eq(errors, "%s mnemonic" % check.key, "LedareSignoff", tool.mnemonic)
            _check_eq(
                errors,
                "%s progress_message" % check.key,
                "Checking the cells of %{label} for what sign-off checks",
                tool.progress_message,
            )
            _check_eq(errors, "%s circuit_mode" % check.key, True, tool.circuit_mode)
            _check_eq(errors, "%s circuit_mnemonic" % check.key, "LedareCircuitSignoff", tool.circuit_mnemonic)
            _check_eq(
                errors,
                "%s circuit_progress_message" % check.key,
                "Checking the circuit of %{label} for what sign-off checks without a layout",
                tool.circuit_progress_message,
            )
            expected_signoff_prog = ctx.attr._expected_signoff_report
            expected_signoff_exe = (
                expected_signoff_prog[PdkCheckProgramInfo].runner.executable if PdkCheckProgramInfo in expected_signoff_prog and expected_signoff_prog[PdkCheckProgramInfo].runner != None else ctx.executable._expected_signoff_report
            )
            _check_executable(
                errors,
                "%s program" % check.key,
                tool.program,
                expected_signoff_exe,
            )
            _check_eq(errors, "%s reads_cells" % check.key, True, tool.reads_cells)
            _check_eq(errors, "%s reads_circuit" % check.key, True, tool.reads_circuit)

            # The tool's configuration, filled from the PDK package's
            # estimates by `signoff_tool`'s `<name>_config`
            # (ledare/toolbox/signoff/tools.bzl).
            _check_eq(
                errors,
                "%s config" % check.key,
                ["%s/%s_config.binpb" % (tool.label.package, tool.label.name)],
                [f.short_path for f in tool.config.to_list()],
            )
        elif tool.shape == "pool_check":
            if check.key not in _EXPECTED_POOL_TOOL_TRAITS:
                errors.append("unexpected pool_check key %r" % check.key)
                continue
            exp = _EXPECTED_POOL_TOOL_TRAITS[check.key]
            _check_executable(
                errors,
                "%s program" % check.key,
                tool.program,
                getattr(ctx.executable, exp.program_attr),
            )
            _check_eq(errors, "%s mnemonic" % check.key, exp.mnemonic, tool.mnemonic)
            _check_eq(errors, "%s progress_message" % check.key, exp.progress_message, tool.progress_message)
            _check_eq(errors, "%s memory_mb" % check.key, exp.memory_mb, tool.memory_mb)
            _check_eq(errors, "%s reads_pools" % check.key, exp.reads_pools, tool.reads_pools)
            _check_eq(errors, "%s plans_pool" % check.key, exp.plans_pool, tool.plans_pool)
            _check_eq(errors, "%s reads_cells" % check.key, exp.reads_cells, tool.reads_cells)
            _check_eq(errors, "%s reads_children" % check.key, exp.reads_children, tool.reads_children)
            _check_eq(errors, "%s reads_circuit" % check.key, exp.reads_circuit, tool.reads_circuit)
            _check_eq(errors, "%s reads_periods" % check.key, exp.reads_periods, tool.reads_periods)
            _check_eq(errors, "%s reads_signoff" % check.key, exp.reads_signoff, tool.reads_signoff)
            _check_eq(errors, "%s answers_set" % check.key, exp.answers_set, tool.answers_set)
            _check_eq(errors, "%s circuit_mode" % check.key, exp.circuit_mode, tool.circuit_mode)

            # Each real PDK's pool tools read the readings of their entry's key.
            _check_eq(errors, "%s readings" % check.key, check.key, tool.readings)

            # A tool that fills its configuration for each block, with its
            # own estimates after the planned ones (2.16).
            estimates_attr = getattr(exp, "estimates_attr", None)
            _check_eq(
                errors,
                "%s block_filler" % check.key,
                estimates_attr != None,
                tool.block_filler != None,
            )
            _check_eq(
                errors,
                "%s estimates" % check.key,
                getattr(ctx.attr, estimates_attr) if estimates_attr else [],
                [est.name for est in tool.estimates],
            )
            config_attr = getattr(exp, "config_attr", None)
            if config_attr:
                _check_eq(
                    errors,
                    "%s config" % check.key,
                    [f.short_path for f in getattr(ctx.files, config_attr)],
                    [f.short_path for f in tool.config.to_list()],
                )
            else:
                expected_config = []
                if exp.reads_signoff:
                    expected_config.append(info.signoff.short_path)
                if exp.answers_set:
                    expected_config.append(info.answers[exp.answers_set].short_path)
                _check_eq(
                    errors,
                    "%s config" % check.key,
                    sorted(expected_config),
                    sorted([f.short_path for f in tool.config.to_list()]),
                )

    return errors

def _pdk_tools_agreement_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    asserts.true(env, len(info.checks) > 0, "expected at least one declared check")
    errors = _pdk_tools_agreement_errors(ctx, info)
    asserts.equals(env, [], errors, "tool/pool agreement errors:\n" + "\n".join(errors))
    return analysistest.end(env)

pdk_tools_agreement_test = analysistest.make(
    _pdk_tools_agreement_impl,
    attrs = _TOOLS_AGREEMENT_ATTRS,
)

def _in_package(target, files):
    """The paths of `files` in `target`'s package."""
    return sorted([f.short_path.removeprefix(target.label.package + "/") for f in files])

def _signoff_runs_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = analysistest.target_actions(env)
    for mnemonic, count in ctx.attr.counts.items():
        found = [action for action in actions if action.mnemonic == mnemonic]
        asserts.equals(env, int(count), len(found), "%s declares %s %s actions" % (target.label, count, mnemonic))
    for run in ctx.attr.runs:
        # "<mnemonic>|<an input's path in the package, or empty>|<an output's path in the package>"
        mnemonic, read, written = run.split("|")
        found = [
            action
            for action in actions
            if action.mnemonic == mnemonic and
               written in _in_package(target, action.outputs.to_list()) and
               (not read or [f for f in action.inputs.to_list() if f.basename == read])
        ]
        asserts.equals(env, 1, len(found), "%s declares one %s action writing %s%s" % (target.label, mnemonic, written, " and reading " + read if read else ""))
    groups = target[OutputGroupInfo]
    for group, paths in ctx.attr.groups.items():
        found = getattr(groups, group, None)
        asserts.true(env, found != None, "%s has the output group %s" % (target.label, group))
        if found != None:
            asserts.equals(env, sorted(paths), _in_package(target, found.to_list()), "%s's output group %s" % (target.label, group))
    for action in [action for action in actions if action.mnemonic == "LedareSignoffFault"]:
        asserts.true(env, ctx.attr.fault_words in action.argv[-1], "a failing action of %s says %r, not %r" % (target.label, ctx.attr.fault_words, action.argv[-1]))
    return analysistest.end(env)

# Tests a block's sign-off reports (`target_under_test`): that it declares
# `counts[mnemonic]` actions of each mnemonic; for each of `runs`,
# "<mnemonic>|<input basename or empty>|<output path in the package>", one
# action of the mnemonic that writes the output and reads the input; that
# each output group of `groups` holds exactly its paths in the package; and
# that every failing action (`LedareSignoffFault`) says `fault_words`.
signoff_runs_test = analysistest.make(
    _signoff_runs_impl,
    attrs = {
        "counts": attr.string_dict(),
        "fault_words": attr.string(),
        "groups": attr.string_list_dict(),
        "runs": attr.string_list(),
    },
)

def _sweep_key_entry_projection_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    if ctx.attr.files:
        asserts.equals(env, sorted(ctx.attr.files), _in_package(target, target[DefaultInfo].files.to_list()), "%s's default outputs" % target.label)
    written = [
        action
        for action in analysistest.target_actions(env)
        if action.mnemonic == "FileWrite" and [f for f in action.outputs.to_list() if f.extension == "txtpb"]
    ]
    asserts.equals(env, 1, len(written), "%s writes its own file once" % target.label)
    if written:
        for line in ctx.attr.said:
            asserts.true(env, line in written[0].content, "%s's own file says %r:\n%s" % (target.label, line, written[0].content))
        for line in ctx.attr.unsaid:
            asserts.false(env, line in written[0].content, "%s's own file doesn't say %r:\n%s" % (target.label, line, written[0].content))
    return analysistest.end(env)

# Tests a sweep's entry (`rules_for_tests.sweep_key_entry`, `sweep_runs_entry`
# or `sweep_pdk_entry`): that its default outputs are exactly `files`, where
# given, its own file and the reports that it projects, by their paths in the
# package; and that its own file says each of `said` and none of `unsaid`.
sweep_key_entry_projection_test = analysistest.make(
    _sweep_key_entry_projection_impl,
    attrs = {
        "files": attr.string_list(),
        "said": attr.string_list(),
        "unsaid": attr.string_list(),
    },
)

def _block_with_pdk_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk[PdkInfo]
    if pdk.name not in info.pdks:
        fail("%s: %s has no process %s" % (ctx.label, info.block, pdk.name))
    fields = {field: getattr(info, field) for field in dir(info) if field not in ("to_json", "to_proto")}
    fields["pdks"] = dict(info.pdks, **{pdk.name: pdk})
    return [LedareBlockInfo(**fields)]

# `block`'s LedareBlockInfo with `pdk`'s `PdkInfo` in its `pdks` in the place
# of its process's of that name: what the rules that read a block's PDK's
# list read of a block on a fixture PDK, with the block's own layout, pools
# and readings, for analysis tests that build none of them.
block_with_pdk = rule(
    implementation = _block_with_pdk_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
)

def _check_exec_executable(errors, what, files_to_run, expected_file):
    if files_to_run == None or files_to_run.executable == None:
        errors.append("%s must set executable (expected %s)" % (what, expected_file.owner))
        return
    actual = files_to_run.executable
    if (
        actual.owner != expected_file.owner or
        actual.short_path != expected_file.short_path or
        actual.path != expected_file.path
    ):
        errors.append(
            "%s executable mismatch: got %s (%s), expected %s (%s)" % (
                what,
                actual.owner,
                actual.path,
                expected_file.owner,
                expected_file.path,
            ),
        )

def _check_simulation(errors, what, tool, info, expected):
    """Holds `tool`'s `ledare.Simulation` to the simulator's, `expected`.

    The file is the one that the PDK's simulator takes as its configuration,
    so that the extraction and LVS read the cells and the unit of length that
    the simulator reads."""
    _check_eq(errors, what + ".simulation", expected.short_path, tool.simulation.short_path if tool.simulation != None else None)
    if info.simulator == None:
        errors.append("PdkInfo.simulator must be set")
    elif tool.simulation != info.simulator.config:
        errors.append("%s.simulation is not the simulator's config (%s)" % (what, info.simulator.config.short_path))

def _pdk_layout_tools_agreement_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    errors = []

    expected_extraction_files = sorted({f.short_path: True for f in ctx.files.expected_extraction_files}.keys())
    expected_lvs_files = sorted({f.short_path: True for f in ctx.files.expected_lvs_files}.keys())
    expected_fill_files = sorted({f.short_path: True for f in ctx.files.expected_fill_files}.keys())

    # Forbidden PDK files (whole installed tree and model copies, excluding
    # the files explicitly allowed for these layout tools), mirroring
    # `//ledare/layout:physical_verification_pdk_files_test`.
    allowed_paths = {
        path: True
        for path in expected_extraction_files + expected_lvs_files + expected_fill_files
    }
    forbidden_paths = {}
    for group in info.installed:
        for f in group.files.to_list():
            if f.short_path not in allowed_paths:
                forbidden_paths[f.short_path] = group.label

    if info.extraction == None:
        errors.append("PdkInfo.extraction must be set")
    else:
        ext = info.extraction
        _check_eq(errors, "extraction.kind", "extraction", ext.kind)
        _check_eq(errors, "extraction.mnemonic", "LedareExtract", ext.mnemonic)
        _check_eq(errors, "extraction.progress_message", "Extracting the layout of %{label}", ext.progress_message)
        _check_eq(errors, "extraction.mirrored_program", None, ext.mirrored_program)
        _check_eq(errors, "extraction.mirrored_mnemonic", "", ext.mirrored_mnemonic)
        _check_eq(errors, "extraction.mirrored_progress_message", "", ext.mirrored_progress_message)
        _check_eq(errors, "extraction.reference_netlist_program", None, ext.reference_netlist_program)
        _check_eq(errors, "extraction.reference_netlist_mnemonic", "", ext.reference_netlist_mnemonic)
        _check_eq(errors, "extraction.reference_netlist_progress_message", "", ext.reference_netlist_progress_message)
        _check_exec_executable(errors, "extraction.program", ext.program, ctx.executable._expected_extract)
        _check_eq(errors, "extraction.tools keys", ["magic"], sorted(ext.tools.keys()))
        if "magic" in ext.tools:
            _check_exec_executable(errors, "extraction.tools[magic]", ext.tools["magic"], ctx.executable._expected_magic)
        ext_files = sorted({f.short_path: True for f in ext.files.to_list()}.keys())
        _check_eq(errors, "extraction.files", expected_extraction_files, ext_files)
        _check_eq(
            errors,
            "extraction.config",
            [ctx.file.expected_extraction_config.short_path],
            [f.short_path for f in ext.config.to_list()],
        )
        for path in ext_files:
            if path in forbidden_paths:
                errors.append("extraction.files carries forbidden %s (%s)" % (forbidden_paths[path], path))
        _check_simulation(errors, "extraction", ext, info, ctx.file.expected_simulation)

    if info.lvs == None:
        errors.append("PdkInfo.lvs must be set")
    else:
        lvs = info.lvs
        _check_eq(errors, "lvs.kind", "lvs", lvs.kind)
        _check_eq(errors, "lvs.mnemonic", "LedareLvs", lvs.mnemonic)
        _check_eq(errors, "lvs.progress_message", "Comparing the layout of %{label} with its schematic", lvs.progress_message)
        _check_eq(errors, "lvs.mirrored_program", None, lvs.mirrored_program)
        _check_eq(errors, "lvs.mirrored_mnemonic", "", lvs.mirrored_mnemonic)
        _check_eq(errors, "lvs.mirrored_progress_message", "", lvs.mirrored_progress_message)
        _check_eq(errors, "lvs.reference_netlist_mnemonic", "LedareReferenceNetlist", lvs.reference_netlist_mnemonic)
        _check_eq(errors, "lvs.reference_netlist_progress_message", "Writing the netlist that LVS compares the layout of %{label} with", lvs.reference_netlist_progress_message)
        _check_exec_executable(errors, "lvs.program", lvs.program, ctx.executable._expected_lvs)
        _check_exec_executable(errors, "lvs.reference_netlist_program", lvs.reference_netlist_program, ctx.executable._expected_reference_netlist)
        _check_eq(errors, "lvs.tools keys", ["magic", "netgen"], sorted(lvs.tools.keys()))
        if "magic" in lvs.tools:
            _check_exec_executable(errors, "lvs.tools[magic]", lvs.tools["magic"], ctx.executable._expected_magic)
        if "netgen" in lvs.tools:
            _check_exec_executable(errors, "lvs.tools[netgen]", lvs.tools["netgen"], ctx.executable._expected_netgen)
        lvs_files = sorted({f.short_path: True for f in lvs.files.to_list()}.keys())
        _check_eq(errors, "lvs.files", expected_lvs_files, lvs_files)
        _check_eq(
            errors,
            "lvs.config",
            [ctx.file.expected_lvs_config.short_path],
            [f.short_path for f in lvs.config.to_list()],
        )
        for path in lvs_files:
            if path in forbidden_paths:
                errors.append("lvs.files carries forbidden %s (%s)" % (forbidden_paths[path], path))
        _check_simulation(errors, "lvs", lvs, info, ctx.file.expected_simulation)

    if info.fill == None:
        errors.append("PdkInfo.fill must be set")
    else:
        fill = info.fill
        _check_eq(errors, "fill.simulation", None, fill.simulation)
        _check_eq(errors, "fill.kind", "fill", fill.kind)
        _check_eq(errors, "fill.mnemonic", "LedareFill", fill.mnemonic)
        _check_eq(errors, "fill.progress_message", "Filling the layout of %{label} with its PDK's fill", fill.progress_message)
        _check_eq(errors, "fill.mirrored_mnemonic", "LedareFillMirrored", fill.mirrored_mnemonic)
        _check_eq(errors, "fill.mirrored_progress_message", "Counting mirrored-across-middle fill of %{label}", fill.mirrored_progress_message)
        _check_eq(errors, "fill.reference_netlist_program", None, fill.reference_netlist_program)
        _check_eq(errors, "fill.reference_netlist_mnemonic", "", fill.reference_netlist_mnemonic)
        _check_eq(errors, "fill.reference_netlist_progress_message", "", fill.reference_netlist_progress_message)
        _check_exec_executable(errors, "fill.program", fill.program, ctx.executable._expected_fill)
        _check_exec_executable(errors, "fill.mirrored_program", fill.mirrored_program, ctx.executable._expected_fill_mirrored)
        _check_eq(errors, "fill.tools keys", ["klayout", "magic"], sorted(fill.tools.keys()))
        if "klayout" in fill.tools:
            _check_exec_executable(errors, "fill.tools[klayout]", fill.tools["klayout"], ctx.executable._expected_klayout)
        if "magic" in fill.tools:
            _check_exec_executable(errors, "fill.tools[magic]", fill.tools["magic"], ctx.executable._expected_magic)
        fill_files = sorted({f.short_path: True for f in fill.files.to_list()}.keys())
        _check_eq(errors, "fill.files", expected_fill_files, fill_files)
        _check_eq(
            errors,
            "fill.config",
            [ctx.file.expected_fill_config.short_path],
            [f.short_path for f in fill.config.to_list()],
        )
        for path in fill_files:
            if path in forbidden_paths:
                errors.append("fill.files carries forbidden %s (%s)" % (forbidden_paths[path], path))

    asserts.equals(env, [], errors, "layout tools agreement errors:\n" + "\n".join(errors))
    return analysistest.end(env)

pdk_layout_tools_agreement_test = analysistest.make(
    _pdk_layout_tools_agreement_impl,
    attrs = {
        # The extraction tool's configuration, its one `config` file.
        "expected_extraction_config": attr.label(allow_single_file = True, mandatory = True),
        "expected_extraction_files": attr.label_list(allow_files = True, mandatory = True),
        # The fill tool's configuration, its one `config` file.
        "expected_fill_config": attr.label(allow_single_file = True, mandatory = True),
        "expected_fill_files": attr.label_list(allow_files = True, mandatory = True),
        # The LVS tool's configuration, its one `config` file.
        "expected_lvs_config": attr.label(allow_single_file = True, mandatory = True),
        "expected_lvs_files": attr.label_list(allow_files = True, mandatory = True),
        # The PDK's `ledare.Simulation`, which its simulator and its
        # extraction and LVS tools take, the one file.
        "expected_simulation": attr.label(allow_single_file = True, mandatory = True),
        "_expected_extract": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/extraction:extract_program",
            executable = True,
        ),
        "_expected_fill": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/fill:fill_program",
            executable = True,
        ),
        "_expected_fill_mirrored": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/fill:fill_mirrored_program",
            executable = True,
        ),
        "_expected_klayout": attr.label(
            cfg = "exec",
            default = "//third_party/klayout:strmrun",
            executable = True,
        ),
        "_expected_lvs": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/lvs:lvs_program",
            executable = True,
        ),
        "_expected_magic": attr.label(
            cfg = "exec",
            default = "//third_party/magic",
            executable = True,
        ),
        "_expected_netgen": attr.label(
            cfg = "exec",
            default = "//tools/netgen",
            executable = True,
        ),
        "_expected_reference_netlist": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/lvs:reference_netlist",
            executable = True,
        ),
    },
)

def _layout_tool_action_impl(ctx):
    env = analysistest.begin(ctx)
    actions = analysistest.target_actions(env)
    matched = [a for a in actions if a.mnemonic == ctx.attr.mnemonic]
    asserts.equals(
        env,
        1,
        len(matched),
        "expected one %s action, got %d (%s)" % (
            ctx.attr.mnemonic,
            len(matched),
            [a.mnemonic for a in actions],
        ),
    )
    if len(matched) == 1:
        action = matched[0]
        asserts.equals(
            env,
            ctx.executable.expected_program.path,
            action.argv[0],
            "%s should execute %s" % (ctx.attr.mnemonic, ctx.executable.expected_program.path),
        )
        for flag, tool_target in sorted(ctx.attr.expected_tool_flags.items()):
            expected_arg = flag + "=" + tool_target[DefaultInfo].files_to_run.executable.path
            asserts.true(
                env,
                expected_arg in action.argv,
                "%s argv %s should contain %s" % (ctx.attr.mnemonic, action.argv, expected_arg),
            )
        for flag, file_target in sorted(ctx.attr.expected_file_flags.items()):
            for f in file_target.files.to_list():
                expected_arg = flag + "=" + f.path
                asserts.true(
                    env,
                    expected_arg in action.argv,
                    "%s argv %s should contain %s" % (ctx.attr.mnemonic, action.argv, expected_arg),
                )
        inputs = {f.short_path: True for f in action.inputs.to_list()}
        for f in ctx.files.expected_inputs:
            asserts.true(
                env,
                f.short_path in inputs,
                "%s inputs should contain %s" % (ctx.attr.mnemonic, f.short_path),
            )
        for f in ctx.files.forbidden_inputs:
            asserts.false(
                env,
                f.short_path in inputs,
                "%s inputs must not contain %s" % (ctx.attr.mnemonic, f.short_path),
            )
    return analysistest.end(env)

layout_tool_action_test = analysistest.make(
    _layout_tool_action_impl,
    attrs = {
        # Flags whose value is a file's path, each the file of its target:
        # extraction's, LVS's, and fill's `--config`.
        "expected_file_flags": attr.string_keyed_label_dict(allow_files = True),
        "expected_inputs": attr.label_list(allow_files = True),
        "expected_program": attr.label(cfg = "exec", executable = True, mandatory = True),
        "expected_tool_flags": attr.string_keyed_label_dict(cfg = "exec"),
        "forbidden_inputs": attr.label_list(allow_files = True),
        "mnemonic": attr.string(mandatory = True),
    },
)

def _unlisted_pool_target_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = analysistest.target_actions(env)
    asserts.equals(
        env,
        0,
        len(actions),
        "%s must declare zero actions when its pool is unlisted, got %r" % (
            target.label,
            [a.mnemonic for a in actions],
        ),
    )
    asserts.equals(
        env,
        [],
        target[DefaultInfo].files.to_list(),
        "%s DefaultInfo.files must be empty" % target.label,
    )
    if SimulationsInfo in target:
        sim = target[SimulationsInfo]
        asserts.equals(env, False, sim.listed, "%s SimulationsInfo.listed must be False" % target.label)
        asserts.equals(env, None, sim.manifest, "%s SimulationsInfo.manifest must be None" % target.label)
        asserts.equals(env, [], sim.results, "%s SimulationsInfo.results must be empty" % target.label)
        asserts.equals(env, [], sim.mismatch_results, "%s SimulationsInfo.mismatch_results must be empty" % target.label)
        gate = getattr(target[OutputGroupInfo], "gate_artifacts", None)
        asserts.true(env, gate != None, "%s must provide gate_artifacts output group" % target.label)
        if gate != None:
            asserts.equals(env, [], gate.to_list(), "%s gate_artifacts must be empty" % target.label)
    if LedareReadingsInfo in target:
        readings = target[LedareReadingsInfo]
        asserts.equals(env, {}, readings.files, "%s LedareReadingsInfo.files must be empty" % target.label)
        asserts.equals(env, [], readings.results.pool, "%s LedareReadingsInfo.results.pool must be empty" % target.label)
        asserts.equals(env, [], readings.results.mismatch, "%s LedareReadingsInfo.results.mismatch must be empty" % target.label)
        asserts.equals(env, [], readings.results.channels, "%s LedareReadingsInfo.results.channels must be empty" % target.label)
    return analysistest.end(env)

# Tests that a layout pool round, stage results, final pool, pool readings,
# resolved readings, or pool answers target declares zero actions and returns
# empty providers when the PDK does not list that pool.
unlisted_pool_target_test = analysistest.make(
    _unlisted_pool_target_impl,
)

def _pool_readings_outputs_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    readings = target[LedareReadingsInfo]
    expected = sorted(ctx.attr.expected_checks)
    asserts.equals(
        env,
        expected,
        sorted(readings.files.keys()),
        "%s LedareReadingsInfo.files keys" % target.label,
    )
    actions = analysistest.target_actions(env)
    pool_actions = [a for a in actions if a.mnemonic == "LedarePoolReadings"]
    asserts.equals(env, 1, len(pool_actions), "%s declares one LedarePoolReadings action" % target.label)
    if pool_actions:
        argv = pool_actions[0].argv
        reading_checks = sorted([
            arg.removeprefix("--readings=").partition("=")[0]
            for arg in argv
            if arg.startswith("--readings=")
        ])
        asserts.equals(env, expected, reading_checks, "%s --readings checks" % target.label)
        has_channel_manifest = any([arg.startswith("--channel-manifest=") for arg in argv])
        has_channel_results = any([arg.startswith("--channel-results=") for arg in argv])
        asserts.equals(env, ctx.attr.expect_channels, has_channel_manifest, "%s --channel-manifest presence" % target.label)
        asserts.equals(env, ctx.attr.expect_channels, has_channel_results, "%s --channel-results presence" % target.label)
    asserts.equals(
        env,
        ctx.attr.expect_channels,
        bool(readings.results.channels),
        "%s LedareReadingsInfo.results.channels presence" % target.label,
    )
    return analysistest.end(env)

# Tests that a `_pool_readings` target emits outputs only for `expected_checks`
# and passes `--channel-manifest`/`--channel-results` iff `expect_channels`.
pool_readings_outputs_test = analysistest.make(
    _pool_readings_outputs_impl,
    attrs = {
        "expect_channels": attr.bool(mandatory = True),
        "expected_checks": attr.string_list(mandatory = True),
    },
)

def _direct_answers_action_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [a for a in analysistest.target_actions(env) if a.mnemonic == ctx.attr.mnemonic]
    asserts.equals(
        env,
        1,
        len(actions),
        "%s declares one %s action" % (target.label, ctx.attr.mnemonic),
    )
    if actions:
        matching = [
            arg
            for arg in actions[0].argv
            if arg.startswith(ctx.attr.flag + "=") and arg.endswith("/" + ctx.attr.basename)
        ]
        asserts.equals(
            env,
            1,
            len(matching),
            "%s %s action passes %s=.../%s, got argv=%r" % (
                target.label,
                ctx.attr.mnemonic,
                ctx.attr.flag,
                ctx.attr.basename,
                actions[0].argv,
            ),
        )
    return analysistest.end(env)

# Tests that a pool round or `_pool_readings` target accepts a direct source
# `.binpb` answers file and passes it via `flag=.../<basename>`.
direct_answers_action_test = analysistest.make(
    _direct_answers_action_impl,
    attrs = {
        "basename": attr.string(mandatory = True),
        "flag": attr.string(mandatory = True),
        "mnemonic": attr.string(mandatory = True),
    },
)

def _fixture_pool_program_impl(ctx):
    executable = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(executable, "#!/bin/sh\nexit 1\n", is_executable = True)
    return [
        DefaultInfo(executable = executable),
        PdkPoolProgramInfo(plans = ctx.attr.plans, reads = ctx.attr.reads),
    ]

# A layout pool's program of a PDK's own, which states what it does of the
# pools as the toolbox's do (`PdkPoolProgramInfo`), for `ledare_pool`'s and
# `ledare_pdk`'s refusals; it runs nothing.
fixture_pool_program = rule(
    implementation = _fixture_pool_program_impl,
    attrs = {
        "plans": attr.string(),
        "reads": attr.string_list(),
    },
    executable = True,
)

def _fixture_check_program_impl(ctx):
    executable = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(executable, "#!/bin/sh\nexit 1\n", is_executable = True)
    return [
        DefaultInfo(executable = executable),
        PdkCheckProgramInfo(
            hazards = sorted(ctx.attr.hazards),
            program = ctx.label,
            readings = ctx.attr.readings,
            runner = None,
        ),
    ]

# A synthetic check report program stating `PdkCheckProgramInfo`, analogous to
# `fixture_pool_program`, for analysis-only `ledare_check_tool` fixtures; it
# runs nothing.
fixture_check_program = rule(
    implementation = _fixture_check_program_impl,
    attrs = {
        "hazards": attr.string_list(),
        "readings": attr.string(),
    },
    executable = True,
)

def _canonical_label_name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _pdk_simulator_agreement_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    errors = []

    if info.simulator == None:
        errors.append("PdkInfo.simulator must be set")
    else:
        sim = info.simulator
        _check_eq(errors, "simulator.kind", "ngspice", sim.kind)
        _check_exec_executable(errors, "simulator.compile", sim.compile, ctx.executable._expected_compile)
        _check_exec_executable(errors, "simulator.merge", sim.merge, ctx.executable._expected_merge)
        _check_exec_executable(errors, "simulator.solve", sim.solve, ctx.executable._expected_solve)
        _check_eq(errors, "simulator.models", ctx.file.expected_models.short_path, sim.models.short_path if sim.models else None)
        _check_eq(errors, "PdkInfo.models", sim.models, info.models)
        _check_eq(errors, "simulator.mismatch_models", ctx.file.expected_mismatch_models.short_path, sim.mismatch_models.short_path if sim.mismatch_models else None)
        _check_eq(errors, "PdkInfo.mismatch_models", sim.mismatch_models, info.mismatch_models)
        _check_eq(errors, "simulator.cell_devices", ctx.file.expected_cell_devices.short_path, sim.cell_devices.short_path if sim.cell_devices else None)
        _check_eq(errors, "PdkInfo.cell_devices", sim.cell_devices, info.cell_devices)
        _check_eq(errors, "simulator.config", ctx.file.expected_config.short_path, sim.config.short_path if sim.config else None)
        _check_eq(errors, "simulator.facts", ctx.file.expected_facts.short_path, sim.facts.short_path if sim.facts else None)
        _check_eq(errors, "simulator.estimates", sorted(ctx.attr.expected_simulator_estimates), [e.name for e in sim.estimates])
        _check_eq(errors, "PdkInfo.estimates", sorted(ctx.attr.expected_all_estimates), [e.name for e in info.estimates])
        _check_eq(errors, "PdkInfo.stress_coefficients", sorted(ctx.attr.expected_stress_estimates), sorted(info.stress_coefficients.keys()))

        installed_by_label = {entry.label: [f.short_path for f in entry.files.to_list()] for entry in info.installed}
        models_key = _canonical_label_name(ctx.attr.expected_models.label)
        mismatch_key = _canonical_label_name(ctx.attr.expected_mismatch_models.label)
        _check_eq(errors, "installed[models]", [ctx.file.expected_models.short_path], installed_by_label.get(models_key))
        _check_eq(errors, "installed[mismatch_models]", [ctx.file.expected_mismatch_models.short_path], installed_by_label.get(mismatch_key))

    asserts.equals(env, [], errors, "simulator agreement errors:\n" + "\n".join(errors))
    return analysistest.end(env)

pdk_simulator_agreement_test = analysistest.make(
    _pdk_simulator_agreement_impl,
    attrs = {
        "expected_all_estimates": attr.string_list(mandatory = True),
        "expected_cell_devices": attr.label(allow_single_file = True, mandatory = True),
        "expected_config": attr.label(allow_single_file = True, mandatory = True),
        "expected_facts": attr.label(allow_single_file = True, mandatory = True),
        "expected_mismatch_models": attr.label(allow_single_file = True, mandatory = True),
        "expected_models": attr.label(allow_single_file = True, mandatory = True),
        "expected_simulator_estimates": attr.string_list(mandatory = True),
        "expected_stress_estimates": attr.string_list(mandatory = True),
        "_expected_compile": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/ngspice:compile",
            executable = True,
        ),
        "_expected_merge": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/ngspice:merge",
            executable = True,
        ),
        "_expected_solve": attr.label(
            cfg = "exec",
            default = "//ledare/toolbox/ngspice:kernel",
            executable = True,
        ),
    },
)

def _simulator_pool_action_impl(ctx):
    env = analysistest.begin(ctx)
    actions = analysistest.target_actions(env)
    if ctx.attr.expected_merge != None:
        merges = [a for a in actions if a.mnemonic == "LedareMerge"]
        asserts.equals(env, 1, len(merges), "expected one LedareMerge action, got %d" % len(merges))
        if merges:
            asserts.equals(
                env,
                ctx.executable.expected_merge.path,
                merges[0].argv[0],
                "LedareMerge should execute %s" % ctx.executable.expected_merge.path,
            )
    if ctx.attr.expected_compile != None:
        compiles = [a for a in actions if a.mnemonic == "LedareMeasurementCompile"]
        asserts.true(env, len(compiles) >= 1, "expected at least one LedareMeasurementCompile action")
        for action in compiles:
            asserts.equals(
                env,
                ctx.executable.expected_compile.path,
                action.argv[1],
                "LedareMeasurementCompile should invoke %s" % ctx.executable.expected_compile.path,
            )
            inputs = {f.short_path: True for f in action.inputs.to_list()}
            asserts.true(
                env,
                ctx.executable.expected_compile.short_path in inputs,
                "LedareMeasurementCompile inputs should include %s" % ctx.executable.expected_compile.short_path,
            )
            if ctx.file.expected_cell_devices != None:
                expected_flag = "--cell-devices=" + ctx.file.expected_cell_devices.path
                asserts.true(
                    env,
                    expected_flag in action.argv,
                    "LedareMeasurementCompile argv %s should contain %s" % (action.argv, expected_flag),
                )
                asserts.true(
                    env,
                    ctx.file.expected_cell_devices.short_path in inputs,
                    "LedareMeasurementCompile inputs should include %s" % ctx.file.expected_cell_devices.short_path,
                )
            if ctx.file.expected_simulation != None:
                expected_flag = "--simulation=" + ctx.file.expected_simulation.path
                asserts.true(
                    env,
                    expected_flag in action.argv,
                    "LedareMeasurementCompile argv %s should contain %s" % (action.argv, expected_flag),
                )
                asserts.true(
                    env,
                    ctx.file.expected_simulation.short_path in inputs,
                    "LedareMeasurementCompile inputs should include %s" % ctx.file.expected_simulation.short_path,
                )
    if ctx.attr.expected_dut_args:
        duts = [a for a in actions if a.mnemonic == "LedareBlockUnderTest"]
        asserts.equals(env, 1, len(duts), "expected one LedareBlockUnderTest action, got %d" % len(duts))
        if duts:
            for arg in ctx.attr.expected_dut_args:
                asserts.true(
                    env,
                    arg in duts[0].argv,
                    "LedareBlockUnderTest argv %s should contain %s" % (duts[0].argv, arg),
                )
            if ctx.file.expected_simulation != None:
                dut_inputs = {f.short_path: True for f in duts[0].inputs.to_list()}
                asserts.true(
                    env,
                    ctx.file.expected_simulation.short_path in dut_inputs,
                    "LedareBlockUnderTest inputs should include %s, which its manifest names" % ctx.file.expected_simulation.short_path,
                )
    if ctx.attr.expected_solve != None:
        target = analysistest.target_under_test(env)
        sessions = target[sessions_info_for_tests]
        errors = []
        _check_exec_executable(errors, "sessions.kernel", sessions.kernel, ctx.executable.expected_solve)
        if ctx.file.expected_models != None:
            _check_eq(errors, "sessions.models", ctx.file.expected_models.short_path, sessions.models.short_path if sessions.models else None)
        if ctx.file.expected_mismatch_models != None:
            _check_eq(errors, "sessions.mismatch_models", ctx.file.expected_mismatch_models.short_path, sessions.mismatch_models.short_path if sessions.mismatch_models else None)
        asserts.equals(env, [], errors, "sessions wiring errors:\n" + "\n".join(errors))
    return analysistest.end(env)

simulator_pool_action_test = analysistest.make(
    _simulator_pool_action_impl,
    attrs = {
        "expected_cell_devices": attr.label(allow_single_file = True),
        "expected_compile": attr.label(cfg = "exec", executable = True),
        "expected_dut_args": attr.string_list(),
        "expected_merge": attr.label(cfg = "exec", executable = True),
        "expected_mismatch_models": attr.label(allow_single_file = True),
        "expected_models": attr.label(allow_single_file = True),
        "expected_simulation": attr.label(allow_single_file = True),
        "expected_solve": attr.label(cfg = "exec", executable = True),
    },
)

def _simulator_txtpb_compiled_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    sim = target[PdkSimulatorInfo]
    asserts.true(env, sim.cell_devices != None, "cell_devices must be set")
    if sim.cell_devices != None:
        asserts.equals(env, "binpb", sim.cell_devices.extension, "txtpb cell_devices must compile to .binpb")
        writers = [a for a in analysistest.target_actions(env) if sim.cell_devices in a.outputs.to_list()]
        asserts.equals(env, 1, len(writers), "expected one action compiling cell_devices")
    asserts.true(env, sim.config != None, "config must be set")
    if sim.config != None:
        asserts.equals(env, "binpb", sim.config.extension, "txtpb config must compile to .binpb")
        writers = [a for a in analysistest.target_actions(env) if sim.config in a.outputs.to_list()]
        asserts.equals(env, 1, len(writers), "expected one action compiling config")
    asserts.true(env, sim.facts != None, "facts must be set")
    if sim.facts != None:
        asserts.equals(env, "binpb", sim.facts.extension, "txtpb facts must compile to .binpb")
        writers = [a for a in analysistest.target_actions(env) if sim.facts in a.outputs.to_list()]
        asserts.equals(env, 1, len(writers), "expected one action compiling facts")
    return analysistest.end(env)

simulator_txtpb_compiled_test = analysistest.make(_simulator_txtpb_compiled_impl)

def _pool_gate_unlisted_signal_impl(ctx):
    env = analysistest.begin(ctx)
    pool = ctx.attr.pool
    sim = pool[SimulationsInfo]
    asserts.equals(
        env,
        ctx.attr.expect_listed,
        sim.listed,
        "%s SimulationsInfo.listed" % pool.label,
    )
    unlisted_group = getattr(pool[OutputGroupInfo], "pool_gate_unlisted", None)
    unlisted_files = unlisted_group.to_list() if unlisted_group != None else []
    if ctx.attr.expect_listed:
        asserts.equals(
            env,
            [],
            unlisted_files,
            "%s active pool must not populate pool_gate_unlisted" % pool.label,
        )
    else:
        asserts.equals(
            env,
            1,
            len(unlisted_files),
            "%s unlisted pool must populate pool_gate_unlisted with one marker" % pool.label,
        )
        if unlisted_files:
            expected_suffix = "/%s/pool_gate_unlisted" % pool.label.name
            asserts.true(
                env,
                unlisted_files[0].short_path.endswith(expected_suffix),
                "%s marker %s must end with %s" % (pool.label, unlisted_files[0].short_path, expected_suffix),
            )
    return analysistest.end(env)

pool_gate_unlisted_signal_test = analysistest.make(
    _pool_gate_unlisted_signal_impl,
    attrs = {
        "expect_listed": attr.bool(mandatory = True),
        "pool": attr.label(
            aspects = [unlisted_pool],
            mandatory = True,
            providers = [SimulationsInfo],
        ),
    },
)

_TargetTagsInfo = provider(
    doc = "Carries a target's rule tags for analysis-test assertions.",
    fields = {"tags": "List of tag strings on the inspected target."},
)

def _target_tags_aspect_impl(_target, ctx):
    return [_TargetTagsInfo(tags = list(ctx.rule.attr.tags))]

_target_tags_aspect = aspect(implementation = _target_tags_aspect_impl)

def _target_has_tag_impl(ctx):
    env = analysistest.begin(ctx)
    tags = ctx.attr.checked_target[_TargetTagsInfo].tags
    asserts.true(
        env,
        ctx.attr.expected_tag in tags,
        "%s tags %r must contain %r" % (ctx.attr.checked_target.label, tags, ctx.attr.expected_tag),
    )
    return analysistest.end(env)

target_has_tag_test = analysistest.make(
    _target_has_tag_impl,
    attrs = {
        "checked_target": attr.label(
            aspects = [_target_tags_aspect],
            mandatory = True,
        ),
        "expected_tag": attr.string(mandatory = True),
    },
)
