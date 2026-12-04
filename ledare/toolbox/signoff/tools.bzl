# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured sign-off check tool and simulation pool macros for PDK packages.

Each macro wraps `ledare_check_tool` or `ledare_pool` (`//ledare:pdk.bzl`) with
the toolbox program and action traits that `ledare/layout/layout.bzl`,
`ledare/ledare.bzl` and `ledare/spec/simulation.bzl` declare today, so a PDK
package passes only its configuration files and declared estimates.
"""

load("//ledare:pdk.bzl", "ledare_check_tool", "ledare_pool")

visibility("public")

def drc_tool(name, config = [], **kwargs):
    """Declares the toolbox DRC tool (`shape = "drc"`)."""
    ledare_check_tool(
        name = name,
        shape = "drc",
        program = Label("//third_party/drc:check"),
        mnemonic = "LedareDrc",
        progress_message = "Checking the layout of %{label} by its PDK's DRC decks",
        adapter = Label("//ledare/signoff/drc:drc_adapt"),
        adapter_mnemonic = "LedareDrcAdapt",
        adapter_progress_message = "Adapting the DRC report of %{label}",
        reads_cells = True,
        config = config,
        **kwargs
    )

def signoff_tool(name, config = [], **kwargs):
    """Declares the toolbox geometric/circuit sign-off program (`shape = "signoff"`)."""
    ledare_check_tool(
        name = name,
        shape = "signoff",
        program = Label("//ledare/signoff:report"),
        mnemonic = "LedareSignoff",
        progress_message = "Checking the cells of %{label} for what sign-off checks",
        circuit_mode = True,
        circuit_mnemonic = "LedareCircuitSignoff",
        circuit_progress_message = "Checking the circuit of %{label} for what sign-off checks without a layout",
        reads_cells = True,
        reads_circuit = True,
        config = config,
        **kwargs
    )

def electromigration_tool(name, config = [], **kwargs):
    """Declares the toolbox electromigration check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/electromigration:electromigration_report"),
        mnemonic = "LedareElectromigrationReport",
        progress_message = "Measuring the current in the wires of %{label}",
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        plans_pool = "electromigration",
        reads_cells = True,
        reads_circuit = True,
        reads_children = True,
        reads_periods = True,
        answers_set = "electromigration",
        config = config,
        **kwargs
    )

def voltages_tool(name, config = [], **kwargs):
    """Declares the toolbox device voltages check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/voltages:voltages_report"),
        mnemonic = "LedareVoltagesReport",
        progress_message = "Measuring the voltages across the devices of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        answers_set = "voltages",
        circuit_mode = True,
        config = config,
        **kwargs
    )

def resistor_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox resistor currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/resistor_currents:resistor_currents_report"),
        mnemonic = "LedareResistorCurrentsReport",
        progress_message = "Measuring the current in the resistors of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        reads_signoff = True,
        circuit_mode = True,
        config = config,
        **kwargs
    )

def preferred_resistor_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox preferred resistor currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/resistor_currents:preferred_resistor_currents_report"),
        mnemonic = "LedarePreferredResistorCurrentsReport",
        progress_message = "Holding the resistors of %{label} to the current that the PDK prefers",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        reads_signoff = True,
        circuit_mode = True,
        config = config,
        **kwargs
    )

def high_voltage_wells_tool(name, config = [], **kwargs):
    """Declares the toolbox high-voltage wells check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/high_voltage_wells:high_voltage_wells_report"),
        mnemonic = "LedareHighVoltageWellsReport",
        progress_message = "Measuring the voltages of the wells of %{label}",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        reads_periods = True,
        reads_signoff = True,
        config = config,
        **kwargs
    )

def poly_currents_tool(name, config = [], **kwargs):
    """Declares the toolbox poly currents check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/poly_currents:poly_currents_report"),
        mnemonic = "LedarePolyCurrentsReport",
        progress_message = "Measuring the current in the poly of %{label}",
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        answers_set = "poly_currents",
        config = config,
        **kwargs
    )

def narrow_poly_tool(name, config = [], **kwargs):
    """Declares the toolbox narrow poly check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/poly_currents:narrow_poly_report"),
        mnemonic = "LedareNarrowPolyReport",
        progress_message = "Measuring the width and the DC drop of the poly of %{label}",
        memory_mb = 1024,
        reads_pools = ["electromigration"],
        reads_cells = True,
        reads_circuit = True,
        answers_set = "narrow_poly",
        config = config,
        **kwargs
    )

def hot_carriers_tool(name, config = [], **kwargs):
    """Declares the toolbox hot carriers check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/hot_carriers:hot_carriers_report"),
        mnemonic = "LedareHotCarriersReport",
        progress_message = "Holding the least-length MOSFETs of %{label} to hot carriers' figures",
        memory_mb = 512,
        reads_pools = ["electromigration", "channel"],
        reads_circuit = True,
        answers_set = "hot_carriers",
        circuit_mode = True,
        config = config,
        **kwargs
    )

def diode_bias_tool(name, config = [], **kwargs):
    """Declares the toolbox diode bias check tool (`shape = "pool_check"`)."""
    ledare_check_tool(
        name = name,
        shape = "pool_check",
        program = Label("//ledare/signoff/diode_bias:diode_bias_report"),
        mnemonic = "LedareDiodeBiasReport",
        progress_message = "Holding the diodes of %{label} reverse-biased",
        memory_mb = 512,
        reads_pools = ["electromigration"],
        reads_circuit = True,
        reads_periods = True,
        reads_signoff = True,
        answers_set = "voltages",
        circuit_mode = True,
        config = config,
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
        planner = Label("//ledare/signoff/electromigration:plan_rust"),
        readings_program = Label("//ledare/signoff:pool_readings_rust"),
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
        planner = Label("//ledare/signoff/hot_carriers:plan_rust"),
        **kwargs
    )
