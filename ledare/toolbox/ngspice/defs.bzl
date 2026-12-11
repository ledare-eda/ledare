# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured ngspice simulator macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_simulator")
load("//ledare/toolbox/ngspice/facts:facts.bzl", "ngspice_simulator_facts")
load("//ledare/toolbox/ngspice/session_deck:defs.bzl", "ngspice_session_deck")
load("//tools/proto:binary_proto.bzl", "binary_proto")

visibility("public")

def ngspice_simulator(
        name,
        models,
        mismatch_models,
        cell_devices,
        config,
        spice_card_format,
        estimates = [],
        compile = Label("//ledare/toolbox/ngspice:compile"),
        solve = Label("//ledare/toolbox/ngspice:kernel"),
        **kwargs):
    """Declares the toolbox ngspice simulator (`kind = "ngspice"`).

    Beside it, `<name>_facts`, what Ledare's planning reads of the
    simulator (`ledare.SimulatorFacts`, ledare/pdk/simulator_facts.proto),
    which an action writes of `config`, so that each fact is stated once,
    in the configuration, and which the simulator takes as its `facts`;
    `<name>_session_deck`, the program that lists the PDK's sessions on
    disk, writes one's deck with the PDK's models and runs it by hand
    (docs/simulations.md, "Running a session's deck by hand"), whose
    runfiles hold the sets of models; and, of a configuration given as a
    textproto, `<name>_simulation_binpb`, its compiled binary.

    Its compile program's own files are its configuration (`--simulation`)
    and the PDK's cards' facts (`--spice-card-format`), the simulator's own
    formats, which no framework code reads (decisions/pdks_and_tools.md,
    "`Simulation` is the ngspice simulator's own format"). Its sets of models
    are `ordinary`, `models`, and `mismatch`, `mismatch_models`, in that
    order (proposals/done/pdk_packages.md, "The map of model sets"): its compile
    program puts each session's request in the directory of the set that it
    simulates with, by the condition's mismatch.

    Args:
      name: The simulator's target name.
      models: Directory target of Ledare's ordinary copy of the PDK's models,
        its set `ordinary`.
      mismatch_models: Directory target of Ledare's mismatch copy of the PDK's
        models, its set `mismatch`.
      cell_devices: Compiled `ledare.CellDevices` `.binpb` (or `.txtpb`) file
        for the PDK's subcircuit cell devices.
      config: The simulator's configuration
        (`ledare.toolbox.ngspice.Simulation`,
        ledare/toolbox/ngspice/simulation.proto), the PDK's
        `<pdk>_simulation.txtpb` or its compiled `.binpb`, which states none of
        the cards' facts.
      spice_card_format: The PDK's compiled cards' facts
        (`<pdk>_spice_card_format.binpb`, `ledare.toolbox.spice.CardFormat`),
        how its devices are written as SPICE cards, which the PDK's extraction
        and LVS tools take too.
      estimates: The PDK's mismatch and stress `ledare_estimate` targets.
      compile: The compile program, which a pool's round runs once a stage
        (`LedareCompile`): the batch compile program,
        //ledare/toolbox/ngspice/compile:ngspice_compile.
      solve: The solve program, the solver kernel.
      **kwargs: Passed to `ledare_simulator`; its `visibility`, `testonly`
        and `tags` to `<name>_facts`, `<name>_session_deck` and
        `<name>_simulation_binpb` too.
    """
    shared = {
        "tags": kwargs.get("tags"),
        "testonly": kwargs.get("testonly"),
        "visibility": kwargs.get("visibility"),
    }
    ngspice_simulator_facts(
        name = name + "_facts",
        config = config,
        **shared
    )

    # In the simulator's order of its sets, as `model_sets` below.
    # buildifier: disable=unsorted-dict-items
    ngspice_session_deck(
        name = name + "_session_deck",
        simulator = str(native.package_relative_label(name)),
        model_sets = {
            "ordinary": models,
            "mismatch": mismatch_models,
        },
        **shared
    )

    # The configuration as its compile program reads it, compiled where it
    # is a textproto.
    compiled = config
    if type(config) == "string" and config.endswith(".txtpb"):
        binary_proto(
            name = name + "_simulation_binpb",
            src = config,
            out = name + "_simulation.binpb",
            message = "ledare.toolbox.ngspice.Simulation",
            proto = Label("//ledare/toolbox/ngspice:simulation_proto"),
            **shared
        )
        compiled = ":" + name + "_simulation_binpb"
    ledare_simulator(
        name = name,
        kind = "ngspice",
        compile = compile,
        solve = solve,
        # The compile program's own files, in the order that it is given
        # them, after the PDK's descriptor.
        # buildifier: disable=unsorted-dict-items
        compile_files = {
            "--simulation": compiled,
            "--spice-card-format": spice_card_format,
        },
        # The simulator's order, which a reader's list of a pool's results
        # follows: not the names' order.
        # buildifier: disable=unsorted-dict-items
        model_sets = {
            "ordinary": models,
            "mismatch": mismatch_models,
        },
        cell_devices = cell_devices,
        spice_card_format = spice_card_format,
        facts = ":" + name + "_facts",
        estimates = estimates,
        **kwargs
    )
