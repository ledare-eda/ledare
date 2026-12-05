# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured sign-off check tool and simulation pool macros for PDK packages.

Each macro wraps `ledare_check_tool` or `ledare_pool` (`//ledare:pdk.bzl`) with
the toolbox program and its action's traits, which a block's sign-off reports
run (`ledare/signoff_reports.bzl`) and `ledare/spec/simulation.bzl`'s pools
plan, so a PDK package passes only its configuration files and declared
estimates.

A pool check's `memory_mb` is what its action reserves: the peaks in Bazel's
execution log over the repository's reports on 2026-12-03, each reading its
activities' periods of their plots, were the electromigration check's
2,327 MB, above the 1,024 MB that it reserves, and the hot carrier check's
152 MB (beside their macros), the poly checks' 828 MB each, the voltage
check's 87 MB, the high-voltage wells' 39 MB, the resistor currents' and
their guideline's 24 MB and the diode bias's 5 MB.
"""

load("//ledare:pdk.bzl", "ledare_check_tool", "ledare_pool")
load("//ledare/toolbox/signoff/electromigration:config.bzl", _electromigration_config = "electromigration_config")
load("//ledare/toolbox/signoff/hot_carriers:config.bzl", _hot_carriers_config = "hot_carriers_config")
load("//ledare/toolbox/signoff/poly_currents:config.bzl", _poly_currents_config = "poly_currents_config")
load("//ledare/toolbox/signoff/program:config.bzl", "SIGNOFF_TOOL_HAZARDS", "signoff_tool_config")
load("//ledare/toolbox/signoff/resistor_currents:config.bzl", _resistor_currents_config = "resistor_currents_config")
load("//ledare/toolbox/signoff/voltages:config.bzl", _voltages_config = "voltages_config")

visibility("public")

poly_currents_config = _poly_currents_config
electromigration_config = _electromigration_config
hot_carriers_config = _hot_carriers_config
resistor_currents_config = _resistor_currents_config
voltages_config = _voltages_config

def signoff_tool(name, config, descriptor, estimates = [], **kwargs):
    """Declares the toolbox geometric/circuit sign-off program (`shape = "signoff"`).

    The program reads the tool's configuration, of the fourteen hazards that
    it checks: `config`, the PDK's own `SignoffToolConfig`
    (ledare/pdk/signoff_tool.proto), its textproto or a compiled `.binpb`,
    which `<name>_config` compiles and fills from those of `estimates`, the
    PDK package's `ledare_estimate` targets, that filled the catalogue's
    `signoff` set, `descriptor`'s PDK's, into the tool's `config`
    (proposals/pdk_packages.md, "Step 2's toolbox split", 2.17). The output
    group `own` of `<name>_config` holds the PDK's own file compiled.

    Args:
      name: The tool's target name.
      config: The PDK's own `SignoffToolConfig`, a `.txtpb` or a `.binpb`.
      descriptor: The PDK's compiled descriptor `.binpb`.
      estimates: The PDK package's `ledare_estimate` targets.
      **kwargs: `ledare_check_tool`'s common attributes; `testonly` and
        `visibility` also apply to the filled configuration.
    """
    signoff_tool_config(
        name = name + "_config",
        config = config,
        descriptor = descriptor,
        estimates = estimates,
        testonly = kwargs.get("testonly", False),
        visibility = kwargs.get("visibility"),
    )
    ledare_check_tool(
        name = name,
        shape = "signoff",
        program = Label("//ledare/toolbox/signoff:signoff_report"),
        mnemonic = "LedareSignoff",
        progress_message = "Checking the cells of %{label} for what sign-off checks",
        circuit_mode = True,
        circuit_mnemonic = "LedareCircuitSignoff",
        circuit_progress_message = "Checking the circuit of %{label} for what sign-off checks without a layout",
        reads_cells = True,
        reads_circuit = True,
        config = [":" + name + "_config"],
        hazards = SIGNOFF_TOOL_HAZARDS,
        **kwargs
    )

def electromigration_tool(name, config = [], estimates = [], **kwargs):
    """Declares the toolbox electromigration check tool (`shape = "pool_check"`).

    Its `config` is the PDK's limits, `electromigration_config`'s compiled
    `ledare.Electromigration`, which the tool's filler fills for each block
    (`block_filler`, `fill_electromigration`): from the estimates that the
    electromigration pool's planning reads, as the block takes them, then
    from `estimates`, the PDK package's `ledare_estimate` targets of what the
    limits leave out that no pool's planning reads (proposals/pdk_packages.md,
    "Step 2's toolbox split", 2.16).

    Args:
      name: The tool's target name.
      config: The PDK's compiled `ledare.Electromigration`, one file.
      estimates: The PDK package's `ledare_estimate` targets that fill the
        limits after the planned ones.
      **kwargs: `ledare_check_tool`'s common attributes.
    """
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:electromigration_report"),
        readings = "electromigration",
        mnemonic = "LedareElectromigrationReport",
        progress_message = "Measuring the current in the wires of %{label}",
        # Too low: the action's peak in Bazel's execution log, at most
        # 2,327 MB over the 256 reports (the buck stage's on sky130A,
        # 2026-12-03; 2,355 MB before the network's solver changed in #78),
        # is above the 1,024 MB that it reserves. It is the meshing's, as
        # much before its activities' periods named their plots' rows as
        # after (of its readings held whole the same report peaked at
        # 2,355 MB); raising it is a change of its own. Of its periods,
        # named in their plots' rows, what it allocates of their waveforms
        # doesn't grow with them: it reduces one period at a time, holding
        # series of that period's length and none of another period's, as
        # many for each region that it measures of it as its code makes and
        # no more for more periods: among them what enters each region
        # (three sums), a terminal's whole series, its copy scaled by its
        # part and the sum being replaced as it adds them, and what it
        # copies of the sums and of the period's times as it lays them out,
        # carries and integrates them (electromigration/check.rs's
        # `StoredEntering::regions`, measuring.rs's `wave`, `carried_over`
        # and `figures_over`). What it keeps of each period does grow, each
        # plot's metadata, which it keeps mapped, and the period's
        # reductions (check_memory_test: 5.06 MB at most of one period,
        # 5.63 MB of 24, about 25 KB a period more, where held whole they
        # took 5.60 and 24.31 MB).
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        plans_pool = "electromigration",
        reads_cells = True,
        reads_circuit = True,
        reads_children = True,
        reads_periods = True,
        block_filler = Label("//ledare/toolbox/signoff/electromigration:fill_electromigration"),
        config = config,
        estimates = estimates,
        hazards = ["electromigration"],
        **kwargs
    )

def voltages_tool(name, config = [], **kwargs):
    """Declares the toolbox device voltages check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:voltages_report"),
        readings = "voltages",
        mnemonic = "LedareVoltagesReport",
        progress_message = "Measuring the voltages across the devices of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        circuit_mode = True,
        config = config,
        hazards = ["voltages"],
        **kwargs
    )

def resistor_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox resistor currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:resistor_currents_report"),
        readings = "resistor_currents",
        mnemonic = "LedareResistorCurrentsReport",
        progress_message = "Measuring the current in the resistors of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        circuit_mode = True,
        config = config,
        hazards = ["resistor_currents"],
        **kwargs
    )

def preferred_resistor_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox preferred resistor currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:preferred_resistor_currents_report"),
        readings = "preferred_resistor_currents",
        mnemonic = "LedarePreferredResistorCurrentsReport",
        progress_message = "Holding the resistors of %{label} to the current that the PDK prefers",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        circuit_mode = True,
        config = config,
        hazards = ["preferred_resistor_currents"],
        **kwargs
    )

def high_voltage_wells_tool(name, config = [], **kwargs):
    """Declares the toolbox high-voltage wells check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:high_voltage_wells_report"),
        readings = "high_voltage_wells",
        mnemonic = "LedareHighVoltageWellsReport",
        progress_message = "Measuring the voltages of the wells of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        reads_periods = True,
        config = config,
        hazards = [],
        **kwargs
    )

def poly_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox poly currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:poly_currents_report"),
        readings = "poly_currents",
        mnemonic = "LedarePolyCurrentsReport",
        progress_message = "Measuring the current in the poly of %{label}",
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        config = config,
        hazards = ["poly_currents"],
        **kwargs
    )

def narrow_poly_tool(name, config = [], **kwargs):
    """Declares the toolbox narrow poly check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:narrow_poly_report"),
        readings = "narrow_poly",
        mnemonic = "LedareNarrowPolyReport",
        progress_message = "Measuring the width and the DC drop of the poly of %{label}",
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        config = config,
        hazards = ["narrow_poly"],
        **kwargs
    )

def hot_carriers_tool(name, config = [], **kwargs):
    """Declares the toolbox hot carriers check tool (`shape = "pool_check"`); pass the PDK's compiled `ledare.HotCarriersConfig` (`hot_carriers_config`) in `config`."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:hot_carriers_report"),
        readings = "hot_carriers",
        mnemonic = "LedareHotCarriersReport",
        progress_message = "Holding the least-length MOSFETs of %{label} to hot carriers' figures",
        # The action's peak in Bazel's execution log, at most 152 MB over
        # the 264 reports (StrongARM's four tracks on sky130A, 2026-12-03),
        # the pages of its channels' plots that it maps among it: of its
        # readings held whole the same report peaked at 106 MB. Of its
        # channels' periods, named in their plots' rows, its frontier holds
        # no period's series beyond a record batch of it; what grows with
        # the periods is each plot's metadata, which it keeps mapped, and
        # the frontier's candidates, each period's samples that conduct
        # beyond the tolerance, which it gathers and sorts as before
        # (hot_carriers_memory_test: 167 KB at most of one period, 293 KB of
        # 24).
        memory_mb = 512,
        reads_pools = ["electromigration", "channel"],
        reads_circuit = True,
        circuit_mode = True,
        config = config,
        hazards = ["hot_carriers"],
        **kwargs
    )

def diode_bias_tool(name, config = [], **kwargs):
    """Declares the toolbox diode bias check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/toolbox/signoff:diode_bias_report"),
        readings = "diode_bias",
        mnemonic = "LedareDiodeBiasReport",
        progress_message = "Holding the diodes of %{label} reverse-biased",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        circuit_mode = True,
        config = config,
        hazards = ["voltages"],
        **kwargs
    )

def electromigration_pool(name, figures = [], estimates = [], opt_out_key = "electromigration", **kwargs):
    """Declares the toolbox electromigration simulation pool (`kind = "electromigration"`)."""
    ledare_pool(
        name = name,
        kind = "electromigration",
        opt_out_key = opt_out_key,
        figures = figures,
        estimates = estimates,
        planner = Label("//ledare/toolbox/signoff:electromigration_planner"),
        readings_program = Label("//ledare/toolbox/signoff:pool_readings"),
        **kwargs
    )

def channel_pool(name, figures = [], estimates = [], opt_out_key = "", **kwargs):
    """Declares the toolbox channel-current simulation pool (`kind = "channel"`)."""
    ledare_pool(
        name = name,
        kind = "channel",
        opt_out_key = opt_out_key,
        figures = figures,
        estimates = estimates,
        planner = Label("//ledare/toolbox/signoff:channel_planner"),
        **kwargs
    )
