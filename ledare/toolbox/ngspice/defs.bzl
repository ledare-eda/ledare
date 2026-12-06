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
        spice_card_format = None,
        estimates = [],
        compile = Label("//ledare/toolbox/ngspice:compile"),
        solve = Label("//ledare/toolbox/ngspice:kernel"),
        **kwargs):
    """Declares the toolbox ngspice simulator (`kind = "ngspice"`).

    Beside it, `<name>_facts`, what Ledare's planning reads of the
    simulator (`ledare.SimulatorFacts`, ledare/pdk/simulator_facts.proto),
    which an action writes of `config`, so that each fact is stated once,
    in the configuration, and which the simulator takes as its `facts`; and
    `<name>_spice_card_format`, the simulator's cards' facts, which it takes as its
    `spice_card_format`: those that `ngspice_config` (config/config.bzl) filled
    `config` from, or none of a configuration that states them itself
    (`ledare_pdk` refuses such a simulator beside layout tools that take a
    file of them).

    Its sets of models are `ordinary`, `models`, and `mismatch`,
    `mismatch_models`, in that order (proposals/pdk_packages.md, "The map of
    model sets"): its compile program puts each session's request in the
    directory of the set that it simulates with, by the condition's
    mismatch.

    Args:
      name: The simulator's target name.
      models: Directory target of Ledare's ordinary copy of the PDK's models,
        its set `ordinary`.
      mismatch_models: Directory target of Ledare's mismatch copy of the PDK's
        models, its set `mismatch`.
      cell_devices: Compiled `ledare.CellDevices` `.binpb` (or `.txtpb`) file
        for the PDK's subcircuit cell devices.
      config: The simulator's compiled configuration (`ledare.Simulation`,
        ledare/pdk/simulation.proto), the PDK's `<pdk>_simulation.txtpb`
        filled from its cards' facts by `ngspice_config`, or a configuration
        that states them itself, `.txtpb` or `.binpb`.
      spice_card_format: The PDK's compiled cards' facts
        (`<pdk>_spice_card_format.binpb`, `ledare.toolbox.spice.CardFormat`), which
        the PDK's extraction and LVS tools take too. Optional: a configuration
        that `ngspice_config` filled gives the file that it was filled from,
        which this must be where it is given; a configuration that states the
        facts itself may not be given one.
      estimates: The PDK's mismatch and stress `ledare_estimate` targets.
      compile: The compile program, which a pool's round runs once a stage
        (`LedareCompile`): the batch compile program,
        //ledare/toolbox/ngspice/compile:ngspice_compile.
      solve: The solve program, the solver kernel.
      **kwargs: Passed to `ledare_simulator`; its `visibility`, `testonly`
        and `tags` to `<name>_facts` too.
    """
    ngspice_simulator_facts(
        name = name + "_facts",
        config = config,
        spice_card_format = spice_card_format,
        tags = kwargs.get("tags"),
        testonly = kwargs.get("testonly"),
        visibility = kwargs.get("visibility"),
    )

    # The simulator's cards' facts, as `<name>_facts` derives them of
    # `config`: none of a configuration that states them itself.
    native.filegroup(
        name = name + "_spice_card_format",
        srcs = [":" + name + "_facts"],
        output_group = "spice_card_format",
        tags = kwargs.get("tags"),
        testonly = kwargs.get("testonly"),
        visibility = kwargs.get("visibility"),
    )
    ledare_simulator(
        name = name,
        kind = "ngspice",
        compile = compile,
        solve = solve,
        # The simulator's order, which a reader's list of a pool's results
        # follows: not the names' order.
        # buildifier: disable=unsorted-dict-items
        sets = {
            "ordinary": models,
            "mismatch": mismatch_models,
        },
        cell_devices = cell_devices,
        config = config,
        spice_card_format = ":" + name + "_spice_card_format",
        facts = ":" + name + "_facts",
        estimates = estimates,
        **kwargs
    )
