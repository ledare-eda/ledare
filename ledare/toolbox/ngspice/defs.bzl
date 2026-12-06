# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured ngspice simulator macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_simulator")
load("//ledare/toolbox/ngspice/facts:facts.bzl", "ngspice_simulator_facts")

visibility("public")

def ngspice_simulator(
        name,
        models,
        mismatch_models,
        cell_devices,
        config,
        spice_cards = None,
        estimates = [],
        compile = Label("//ledare/toolbox/ngspice:compile"),
        merge = Label("//ledare/toolbox/ngspice:merge"),
        solve = Label("//ledare/toolbox/ngspice:kernel"),
        **kwargs):
    """Declares the toolbox ngspice simulator (`kind = "ngspice"`).

    Beside it, `<name>_facts`, what Ledare's planning reads of the
    simulator (`ledare.SimulatorFacts`, ledare/pdk/simulator_facts.proto),
    which an action writes of `config`, so that each fact is stated once,
    in the configuration, and which the simulator takes as its `facts`; it
    holds `config`, where `ngspice_config` (config/config.bzl) filled it,
    to have been filled from `spice_cards`.

    Args:
      name: The simulator's target name.
      models: Directory target of Ledare's ordinary copy of the PDK's models.
      mismatch_models: Directory target of Ledare's mismatch copy of the PDK's
        models.
      cell_devices: Compiled `ledare.CellDevices` `.binpb` (or `.txtpb`) file
        for the PDK's subcircuit cell devices.
      config: The simulator's compiled configuration (`ledare.Simulation`,
        ledare/pdk/simulation.proto), the PDK's `<pdk>_simulation.txtpb`
        filled from its cards' facts by `ngspice_config`, or a configuration
        that states them itself, `.txtpb` or `.binpb`.
      spice_cards: The PDK's compiled cards' facts
        (`<pdk>_spice_cards.binpb`, `ledare.toolbox.spice.SpiceCards`), which
        the PDK's extraction and LVS tools take too, and `config` was filled
        from; None of a configuration that states them itself.
      estimates: The PDK's mismatch and stress `ledare_estimate` targets.
      compile: The deck compiler executable.
      merge: The stage merge executable.
      solve: The solver kernel executable.
      **kwargs: Passed to `ledare_simulator`; its `visibility`, `testonly`
        and `tags` to `<name>_facts` too.
    """
    ngspice_simulator_facts(
        name = name + "_facts",
        config = config,
        spice_cards = spice_cards,
        tags = kwargs.get("tags"),
        testonly = kwargs.get("testonly"),
        visibility = kwargs.get("visibility"),
    )
    ledare_simulator(
        name = name,
        kind = "ngspice",
        compile = compile,
        merge = merge,
        solve = solve,
        models = models,
        mismatch_models = mismatch_models,
        cell_devices = cell_devices,
        config = config,
        spice_cards = spice_cards,
        facts = ":" + name + "_facts",
        estimates = estimates,
        **kwargs
    )
