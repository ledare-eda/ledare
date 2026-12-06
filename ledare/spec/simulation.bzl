# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shared solver sessions with dynamic request counts and bounded stage depth.

A spec check's pool is planned by the runner (ledare/spec/runner), on the
block under test that its `dut` program writes, under the check's name,
`<check>_simulations`; a sign-off check's, by its own Rust planner, on the
stages that every sign-off pool shares (ledare/signoff/measure/prepared.rs);
each with one layout of directories (decisions/specs.md, "The runner's pool
is the Python pool's rounds, ..."). A pool is a target of each planning
round, `<pool>_plan_<stage>`, the last its own, `<pool>`, as many as its
schedule's stages, which the macro declares by the number that its block
or variant states (`_pool_targets`); each stage's sessions are solved by one
target, //ledare/sim/sessions:solve, in a configuration that names the
round, which the pool's `<pool>_results_<stage>` enters, so that with path
mapping a session is keyed by its request, which every pool, stage, block
and branch that asks for it shares
(decisions/netlists_and_simulation.md, "A solver session is keyed by its
request, ...").
"""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")
load("//ledare/layout:layout.bzl", "LedareCircuitInfo", "LedareExtractionInfo", "LedareLayoutInfo", "extraction_result", "layout_process")
load("//ledare/sim/sessions:sessions.bzl", "sessions_reset", "to_round")
load("//ledare/spec/stale_results:stale_results.bzl", "STALE_RESULTS_ATTR", "STALE_RESULTS_EXEC_GROUPS", "stale_results_removed")

visibility(INTERNAL)

SimulationsInfo = provider(
    doc = """A pool's simulations, as the test that reads them names them,
from its own target, its last round.""",
    fields = {
        "listed": """Whether the pool is active for its PDK: True for spec,
symmetry, and listed layout pools; False for a layout pool that the PDK does
not list (which declares zero actions and produces no stage manifests).""",
        "manifest": """The File of the last planning round's merged plan,
which binds every result to its measurement (the runner's
`--simulation-manifest`), or None for a layout pool that the PDK does not list.""",
        "mismatch_results": """The directories of the results of each
stage's sessions that simulate with the models that deal mismatch by device,
a list of Files in the order of the stages (the runner's
`--simulation-mismatch-results`), or empty for an unlisted layout pool.""",
        "results": """The directories of the results of each stage's other
sessions, a list of Files in the order of the stages (the runner's
`--simulation-results`): of a session that simulates several requests
(the ngspice simulator's merge, ledare/toolbox/ngspice/merge/lib.rs), the
session's, which the plans name; empty for an unlisted layout pool.""",
    },
)

RunnerPoolInfo = provider(
    doc = """What a spec check of data's pool gives its reports, beside its
SimulationsInfo: what the block's Python wrote of it and each call's
extraction.""",
    fields = {
        "advances": """Each later round's advances of a search's last stage,
a dict of each type's File of binary `Requests` by its name, in the rounds'
order, from round 1, whose results name their plots in the pool's results
(`framework_tests/private`'s requests' test reads them).""",
        "block_under_test": """The File of what the block's Python wrote of
it, a binary `BlockUnderTest` (ledare/spec/dut).""",
        "defers_layout": """Whether the pool left the tests that need the
block's drawn layout to the check after layout, which its reports leave too
(the runner's `--defer-layout`, `defers_layout`).""",
        "extracted": """The File of every call's extraction, a binary
`Responses`, by its id.""",
        "extractions": """Each type's File of its calls' extractions, binary
`Requests` by its name, whose results name their plots in the pool's
results.""",
        "first": """The first round's calls, each type's File of binary
`Requests` by its name, which a spec view's show calls read
(ledare/view/spec/figure_requests.rs).""",
        "first_inputs": """The first round's compile inputs, each type's File of
binary `CompileInputs` by its name, holding the PDK, full fixtures and per-call
conditions, which the deck compiler, decoder and spec view read.""",
        "plans": """Each simulated stage's plan files (list of lists of Files,
indexed by 0-based stage), which a spec view's show calls read for each
simulation's probes when decoding results.""",
        "tests": """The tests that the pool planned alone, each as a report
names it, `test_<name>`, which its reports report alone (the runner's
`--test`), or none of a pool of every test.""",
    },
)

SignoffFixtureInfo = provider(
    doc = """A sign-off check's test fixture, which the sign-off pools' rules
plan and simulate in a block's place (`fixture`): a circuit that a test's
Python builds, not a block, with its spec of data's hooks, its parameters and
its use's requirements on a process, as a block's actions are given them
(`signoff_block_files`), and, of the symmetry check's, its extraction's typed
result and what it takes of Ledare's estimates of a mismatch
(ledare/signoff/fixture_pools.bzl).""",
    fields = {
        "block": """The target that the programs name it by (`--block`), a
string, as a block's label names it.""",
        "circuit": "The File of its circuit, a binary `Package`.",
        "extraction": """The File of its extraction's typed result, a binary
`ledare.Extraction`, or None of a fixture of no symmetry check.""",
        "parameters": "The File of its parameters on the process.",
        "pdk": "Its process's name.",
        "pdk_info": "The `PdkInfo` provider of its process.",
        "requirements": "The File of its use's requirements on the process.",
        "spec": "The File of its spec of data's hooks, a binary `DataSpec`.",
        "taken_estimates": """The File of what it takes of Ledare's estimates
of a mismatch (ledare/taken_estimates.py), or None of a fixture of no
symmetry check.""",
    },
)

def signoff_fixture_files(fixture):
    """The files that the sign-off pools' programs are given of a fixture.

    Args:
      fixture: The fixture's SignoffFixtureInfo.

    Returns:
      A list of (flag, File) pairs, as of a block (`signoff_block_files`).
    """
    return [
        ("--circuit", fixture.circuit),
        ("--parameters-file", fixture.parameters),
        ("--spec-file", fixture.spec),
        ("--requirements-file", fixture.requirements),
    ]

def drawn_or_circuit(label, info, layout, circuit):
    """A block's layout, or of a sweep that draws none its circuit, and its process.

    A rule that reads the circuit that a block's layout drew reads, of a
    sweep's variant that draws no layout (`ledare_sweep`'s `layout = False`),
    the circuit from its schematic alone in its place
    (`LedareCircuitInfo`), whose `block`, `pdk` and `circuit` are the
    layout's fields of the same names. It fails, naming the rule's target
    `label`, unless exactly one of them is given, or if it is another
    block's.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      layout: The target of the block's `name_<pdk>_layout`, or None.
      circuit: The target of the block's `name_<pdk>_schematic_circuit`,
        or None.

    Returns:
      A struct of `drawn`, the LedareLayoutInfo or the LedareCircuitInfo,
      `cells`, the File of the layout's cells, None of a circuit, and
      `pdk`, its process.
    """
    if bool(layout) == bool(circuit):
        fail("%s: give the block's `layout`, or of a sweep that draws none its `circuit`, one of them" % label)
    drawn = layout[LedareLayoutInfo] if layout else circuit[LedareCircuitInfo]
    return struct(
        drawn = drawn,
        cells = drawn.cells if layout else None,
        pdk = layout_process(label, info, drawn),
    )

def _planned_of(ctx):
    """What a sign-off pool's rule plans, its block's or its fixture's.

    Exactly one of `block` with `layout`, a block's, `block` with
    `circuit`, where the rule has one, a block's circuit of a sweep that
    draws no layout, and `fixture`, a test's fixture's
    (`SignoffFixtureInfo`), is given; `max_conditions`, a fixture's alone.

    Args:
      ctx: The rule's context, with `block`, `layout`, `fixture` and
        `max_conditions`, and maybe `circuit`.

    Returns:
      A struct of `block`, the target that the programs name, `pdk`, its
      process, `files`, the (flag, File) pairs of what they are given of it
      (`signoff_block_files`), `args`, the planner's arguments that bound
      it, `--max-conditions` of a fixture that sets it, and, of a block,
      `info` and `layout`, its LedareBlockInfo and LedareLayoutInfo, or its
      LedareCircuitInfo, None of a fixture.
    """
    circuit = getattr(ctx.attr, "circuit", None)
    if ctx.attr.fixture:
        if ctx.attr.block or ctx.attr.layout or circuit:
            fail("%s: give a block's `block` and `layout`, or a fixture's `fixture`, not both" % ctx.label)
        if ctx.attr.max_conditions < 0:
            fail("%s: max_conditions must be positive, or 0 for every condition" % ctx.label)
        found = ctx.attr.fixture[SignoffFixtureInfo]
        return struct(
            block = found.block,
            pdk = found.pdk,
            pdk_info = found.pdk_info,
            files = signoff_fixture_files(found),
            args = ["--max-conditions=%d" % ctx.attr.max_conditions] if ctx.attr.max_conditions else [],
            info = None,
            layout = None,
            fixture = found,
        )
    if not (ctx.attr.block and (ctx.attr.layout or circuit)):
        fail("%s: give a block's `block` and `layout`, or a fixture's `fixture`" % ctx.label)
    if ctx.attr.max_conditions:
        fail("%s: max_conditions is a fixture's alone, as a block's readings read every condition" % ctx.label)
    info = ctx.attr.block[LedareBlockInfo]
    found = drawn_or_circuit(ctx.label, info, ctx.attr.layout, circuit)
    return struct(
        block = info.block,
        pdk = found.pdk,
        pdk_info = info.pdks[found.pdk],
        files = signoff_block_files(info, found.drawn, found.pdk),
        args = [],
        info = info,
        layout = found.drawn,
        fixture = None,
    )

# What a sign-off pool's rule plans, a block's (`block`, `layout`) or a
# test's fixture's (`fixture`), and how many of its use's conditions
# (`_planned_of`).
_PLANNED_ATTRS = {
    # The block's `name` (`name_library` for an unfinished block, or for one
    # without a spec), whose LedareBlockInfo says what to plan; none of a
    # fixture.
    "block": attr.label(providers = [LedareBlockInfo]),
    # A sign-off check's test fixture, planned in a block's place
    # (ledare/signoff/fixture_pools.bzl); none of a block.
    "fixture": attr.label(providers = [SignoffFixtureInfo]),
    # The block's `name_<pdk>_layout`; none of a fixture.
    "layout": attr.label(providers = [LedareLayoutInfo]),
    # The planner's `--max-conditions`, a fixture's alone: the first that
    # many of its use's conditions, every one where 0, as its readings
    # are given it too.
    "max_conditions": attr.int(default = 0),
}

# The number of stages of Ledare's default schedule, `simulation_schedule()`'s,
# which a block that states none has, and a variant of it states none of.
DEFAULT_STAGES = 1

def simulation_schedule(stages = DEFAULT_STAGES):
    """Allocate workflow depth; each stage plans in one action, and each solve uses one CPU.

    Args:
      stages: Maximum number of result-dependent simulation stages.

    Returns:
      Scheduling options for ledare_block's shared simulation pools.
    """
    if type(stages) != "int" or stages < 1:
        fail("simulation_schedule.stages must be a positive integer")
    return struct(stages = stages)

def spec_cells(label, info, pdk, layout, extraction = None):
    """The cells that a spec check of a block on `pdk` reads, or None.

    A block with a layout generator has a layout action on each process,
    `name_<pdk>_layout`, whose cells its spec check after layout reads (the
    runner's `--cells`), for the layout's area and its extracted fingers'
    places, rather than drawing the layout again. Its check before layout
    reads none of them, so that a layout that can't be drawn, or that takes
    minutes to, keeps none of its schematic's checks from building: it
    leaves the tests that need the drawn layout to the check after layout
    (the runner's `--defer-layout`; decisions/specs.md, "A spec check
    before layout reads none of the block's layout, ..."). It fails, naming
    the rule's target `label`, if the check is after layout (`extraction`)
    of a block with a layout generator and `layout` is None, or if `layout`
    is another block's or on another process. Only a test's own check
    before layout, of a block under test of its own whose places it reads
    (`rules_for_tests.spec_check_report`), gives `layout` without
    `extraction`.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      pdk: The process.
      layout: The target of the block's `name_<pdk>_layout`, which returns
        its LedareLayoutInfo, or None.
      extraction: The layout's `name_<pdk>_extraction` of a check after
        layout, or None of one before it.

    Returns:
      The File of the layout's cells, or None.
    """
    if not layout:
        if extraction and info.layout:
            fail("%s: %s has a layout generator, so its spec check after layout reads the cells that its layout action draws, `layout`" % (label, info.block))
        return None
    drawn = layout[LedareLayoutInfo]
    process = layout_process(label, info, drawn)
    if process != pdk:
        fail("%s: the layout is %s's on %s, not on %s" % (label, info.block, process, pdk))
    return drawn.cells

def defers_layout(info, cells):
    """Whether a spec check leaves the tests that need the drawn layout to the check after layout.

    It does where the block has a layout generator and the check reads none
    of its cells (`spec_cells`): a check before layout, whose planning and
    reports the runner gives `--defer-layout`. A block without a layout has
    no check after layout, so its check judges every test, and a test that
    needs the layout is an error in its report.

    Args:
      info: The block's LedareBlockInfo.
      cells: What `spec_cells` gave.

    Returns:
      Whether it does.
    """
    return bool(info.layout) and not cells

def file_arguments(pairs, path = None):
    """The arguments of `pairs`, and their Files.

    Args:
      pairs: (flag, File) pairs, in order.
      path: The function that gives a File's path as the program finds it,
        or None for its path in the execution root, as an action's.

    Returns:
      A struct of `args`, `<flag>=<path>` of each pair in order, and
      `files`, their Files.
    """
    return struct(
        args = [flag + "=" + (path(found) if path else found.path) for flag, found in pairs],
        files = [found for _, found in pairs],
    )

def signoff_block_files(info, layout, pdk, spec_file = None):
    """The block's files that every planner and reader of its sign-off pools takes.

    Sign-off's programs build no block: they read the circuit that its layout
    drew (`--circuit`), its parameters on the process (`--parameters-file`)
    and, of a block with a spec, its spec (`--spec-file`), whose hooks they
    build with the runner's crate `spec_fixtures`, and its use's
    requirements (`--requirements-file`), each a file of the block's
    LedareBlockInfo or its layout's LedareLayoutInfo, by which they bind the
    pools that they plan and read (identity.proto's `PoolIdentity`).

    Args:
      info: The block's LedareBlockInfo.
      layout: The layout's LedareLayoutInfo, or of a sweep that draws no
        layout the LedareCircuitInfo of its circuit (`drawn_or_circuit`).
      pdk: The process.
      spec_file: The File of the spec that the programs take, the block's
        spec of data's hooks' bundle (`info.spec_file`) where None, as the
        pools' actions take it.

    Returns:
      A list of (flag, File) pairs, in that order.
    """
    found = [("--circuit", layout.circuit), ("--parameters-file", info.parameters_files[pdk])]
    if info.spec:
        found += [
            ("--spec-file", spec_file or info.spec_file),
            ("--requirements-file", info.requirements_files[pdk]),
        ]
    return found

def signoff_pdk_files(pdk_info):
    """The PDK's files that a sign-off program is given, from `PdkInfo`.

    Args:
      pdk_info: The process's `PdkInfo` provider.

    Returns:
      A list of (flag, File) pairs: its descriptor (`--descriptor`), its
      simulator's configuration (`--simulation`, `PdkInfo.simulator.config`),
      by which the programs compile their decks and read an extracted
      netlist's cards, where the PDK names a simulator, then each of its
      stress coefficients (`--stress-coefficients`), sorted by estimate name.
    """
    simulation = [("--simulation", pdk_info.simulator.config)] if pdk_info.simulator else []
    return [("--descriptor", pdk_info.descriptor)] + simulation + [
        ("--stress-coefficients", pdk_info.stress_coefficients[name])
        for name in sorted(pdk_info.stress_coefficients)
    ]

def pool_reading_files(found, kind = "simulation", mismatch = True):
    """What a reader of a sign-off pool is given of it, and the Files.

    Args:
      found: The pool's SimulationsInfo.
      kind: The flags' kind, `simulation` of the pool that a reader reads
        first, `channel` of the hot carrier check's pool of channels.
      mismatch: Whether to give the results of the sessions with the models
        that deal mismatch too, which a pool of channels has none of.

    Returns:
      A struct of `args` and `files` (`file_arguments`): its last stage's
      merged plan (`--<kind>-manifest`), each stage's results
      (`--<kind>-results`) and, with `mismatch`, its sessions' with the
      models that deal mismatch (`--<kind>-mismatch-results`).
    """
    return file_arguments(
        [("--%s-manifest" % kind, found.manifest)] +
        [("--%s-results" % kind, result) for result in found.results] +
        ([("--%s-mismatch-results" % kind, result) for result in found.mismatch_results] if mismatch else []),
    )

def resolved_readings_action(ctx, resolver, stored, resolved, simulations, channels = None, hot_carriers = False):
    """An action that writes a check's readings with its periods held whole.

    The program `//ledare/signoff:resolved_readings` writes `stored`, a
    check's file of its readings as the readings action wrote it, with each
    period that names its plot's rows (readings.proto's `Stored`) held whole
    in its place, as the action would have written it before periods named
    their rows, into `resolved`, of the results directories that the
    readings action took, in its order (`pool_reading_files`), for the
    Python that reads a file's readings: the fixtures' recordings and the
    tests that read their pools, and the framework's baselines.

    Args:
      ctx: The rule context.
      resolver: The program's FilesToRunProvider.
      stored: The File of the readings as the readings action wrote them.
      resolved: The File that it writes.
      simulations: The electromigration check's pool's SimulationsInfo.
      channels: The hot carrier check's pool of channels' SimulationsInfo,
        or None.
      hot_carriers: Whether the file is the hot carrier check's.
    """
    named = [("--simulation-results", found) for found in simulations.results]
    named += [("--simulation-mismatch-results", found) for found in simulations.mismatch_results]
    if channels:
        named += [("--channel-results", found) for found in channels.results]
    single_cpu_action(
        ctx,
        runner = resolver,
        args = [
            "--readings=" + stored.path,
            "--resolved=" + resolved.path,
        ] + (["--hot-carriers"] if hot_carriers else []) + ["%s=%s" % (flag, found.path) for flag, found in named],
        inputs = [stored] + [found for _, found in named],
        outputs = [resolved],
        mnemonic = "LedareResolvedReadings",
        progress_message = "Holding the periods of %{label} whole",
    )

def pool_readings_arguments(block, pdk, files, simulations, readings, channels = None, extra = None):
    """The arguments and inputs of a pool's readings' action.

    What the readings' program (//ledare/toolbox/signoff:pool_readings) is
    given, of a block's pools (`_pool_readings` in ledare/ledare.bzl) and of
    a test's fixture's (ledare/signoff/fixture_pools.bzl) alike, so that the
    two can't drift apart.

    Args:
      block: The target that the program names, `--block`.
      pdk: The process, `--pdk`.
      files: (flag, File) pairs of what the pools were planned of, by which
        the program binds them (`PoolIdentity`): the PDK's files, the
        block's or the fixture's, a parent's declarations, the pool's
        answers.
      simulations: The electromigration check's pool's SimulationsInfo.
      readings: The File of each check's readings, by check, in order.
      channels: The hot carrier check's pool of channels' SimulationsInfo,
        or None.
      extra: A struct of further `args` and their `files`, after `files`':
        a parent's children (`--child`), or a fixture's
        `--max-conditions`; or None.

    Returns:
      A struct of `args`, the program's arguments, and `inputs`, its Files.
    """
    given = file_arguments(files)
    pools = [pool_reading_files(simulations)]
    if channels:
        pools.append(pool_reading_files(channels, "channel", mismatch = False))
    extra_args = extra.args if extra else []
    extra_files = extra.files if extra else []
    return struct(
        args = [
            "--block=" + block,
            "--pdk=" + pdk,
        ] + given.args + extra_args + [arg for pool in pools for arg in pool.args] + [
            "--readings=%s=%s" % (check, found.path)
            for check, found in readings.items()
        ],
        inputs = given.files + extra_files + [found for pool in pools for found in pool.files],
    )

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

# Every pool's sessions are solved by one target, //ledare/sim/sessions:solve,
# in a configuration that names the pool's round (`which`), so that no path
# of a solver action names a pool or a stage: with path mapping
# (`--experimental_output_paths=strip`), every pool's and every stage's
# spawn for a request has the same paths, so the same key, its request's
# bytes, the models, the kernel and its environment, and a session that one
# pool simulated is a cache hit for every other that asks for it; without,
# a session is keyed by its round's configuration, as by its pool's paths
# before (decisions/netlists_and_simulation.md, "A solver session is keyed
# by its request, ..."). A round is entered with `which` reset
# (`sessions_reset`), and the solver target with it set (`to_round`).

_SessionsInfo = provider(
    doc = """A round's sessions, which the solver target solves in the
configuration that names the round, and what solves them, which the round
was given in the build's configuration: every input of a solver action.
All artifact fields are None for a layout pool that the PDK does not list.""",
    fields = {
        "kernel": """The kernel's FilesToRunProvider (the PDK simulator's
solve program, ledare/toolbox/ngspice/solver), of the build's exec
configuration, or None for an unlisted layout pool.""",
        "label": "The pool and the stage, as the solver's progress names them, or empty string for an unlisted layout pool.",
        "mismatch_models": """The File of Ledare's copy of the PDK's models
that deals mismatch by device, which `mismatch_requests` simulate with, or None.""",
        "mismatch_requests": """The directory of the requests of the
sessions that simulate with `mismatch_models`, or None for an unlisted layout pool.""",
        "models": """The File of Ledare's copy of the PDK's models, which
`requests` simulate with, or None.""",
        "plots": """The directory of the markers of every session's plots,
`<digest>/<output's name>`, of either models, which the merge writes
(`PdkInfo.simulator.merge`), and by which the solver's template declares each
plot's file, or None for an unlisted layout pool.""",
        "requests": "The directory of the requests of the other sessions, or None for an unlisted layout pool.",
    },
)

# Exposed for analysis tests in `//ledare/tests/...` to inspect a pool round's
# solve executable and model sets without exposing `_SessionsInfo` publicly.
sessions_info_for_tests = _SessionsInfo

_SolvedInfo = provider(
    doc = "The solver target's linked requests and results of a round's sessions, or all None for an unlisted layout pool.",
    fields = {
        "mismatch_requests": """The solver target's link to
`mismatch_requests`, which its template and the removal of stale results
both read, or None for an unlisted layout pool.""",
        "mismatch_results": "The directory of `mismatch_requests`' results, or None for an unlisted layout pool.",
        "requests": """The solver target's link to `requests`, which its
template and the removal of stale results both read, or None for an unlisted layout pool.""",
        "results": "The directory of `requests`' results, or None for an unlisted layout pool.",
    },
)

# A solver action runs the kernel alone, a Rust program
# (ledare/toolbox/ngspice/solver): a change to anything in its key (the
# kernel's closure, which //ledare/toolbox/ngspice:kernel_closure_test pins)
# reruns every simulation. It gives the kernel no deadline. A session's
# result is a directory of its own, named by its request's digest, of files
# that the template declares one by one, as Bazel 9.3.3's template has no
# `declare_subdirectory` (proposals/done/arrow_waveforms.md, "Results"): its
# protobuf, `<digest>/session.binpb`, and of each plot that the merge marked
# (`plots/<digest>/<name>.raw`, the request's outputs that aren't text) its
# Arrow file, `<digest>/<name>.arrow`, in the markers' names' order. Each
# path is a File of its arguments, which path mapping maps; a spawn's
# inputs are its request and the models alone, not the markers, so that a
# request that changes reruns its own action alone.
def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    models = additional_inputs["models"]
    results = output_directories["results"]
    plots = {}
    for marker in input_directories["plots"].children:
        # <plots>/<digest>/<name>: the session is the marker's directory.
        plots.setdefault(marker.dirname.rpartition("/")[2], []).append(marker.basename)
    for request in input_directories["requests"].children:
        digest = request.basename.removesuffix(".binpb")
        session = template_ctx.declare_file(digest + "/session.binpb", directory = results)
        files = []
        for name in sorted(plots.get(digest, [])):
            if not name.endswith(".raw"):
                fail("%s: the plot %s of session %s isn't named <name>.raw" % (additional_params["round"], name, digest))
            files.append(template_ctx.declare_file("%s/%s.arrow" % (digest, name.removesuffix(".raw")), directory = results))
        args = template_ctx.args()
        args.add(request, format = "--request=%s")
        args.add(session, format = "--output=%s")
        args.add_all(files, format_each = "--plot=%s")
        args.add_all([models], expand_directories = False, format_each = "--model-root=%s")
        template_ctx.run(
            executable = tools["kernel"],
            inputs = [request, models],
            outputs = [session] + files,
            arguments = [args],
            progress_message = "Simulating %s: %s" % (additional_params["round"], request.basename),
        )

def _sessions_solve_impl(ctx):
    if _SessionsInfo not in ctx.attr.round:
        fail("%s solves a pool's round in the configuration that names it (`which`), which the pool's `<pool>_results_<stage>` enters: build a pool, not this target" % ctx.label)
    sessions = ctx.attr.round[_SessionsInfo]
    if sessions.requests == None:
        return [
            DefaultInfo(files = depset()),
            _SolvedInfo(
                requests = None,
                mismatch_requests = None,
                results = None,
                mismatch_results = None,
            ),
        ]

    # The markers of the round's sessions' plots, of either models, linked
    # as the requests are, a directory that the merge always writes.
    plots = ctx.actions.declare_directory(ctx.label.name + "/plots")
    ctx.actions.symlink(output = plots, target_file = sessions.plots)
    linked_requests = []
    solved = []
    for kind, requests, models in (
        ("", sessions.requests, sessions.models),
        ("mismatch_", sessions.mismatch_requests, sessions.mismatch_models),
    ):
        # The round's requests under the solver target's own path, which
        # names no pool and no stage: a link, not a copy, as an action's
        # key holds its inputs' paths and contents, not where they came
        # from.
        linked = ctx.actions.declare_directory(ctx.label.name + "/" + kind + "requests")
        ctx.actions.symlink(output = linked, target_file = requests)
        result = ctx.actions.declare_directory(ctx.label.name + "/" + kind + "results")
        ctx.actions.map_directory(
            input_directories = {"plots": plots, "requests": linked},
            output_directories = {"results": result},
            tools = {"kernel": sessions.kernel},
            additional_inputs = {"models": models},
            additional_params = {"round": sessions.label},
            env = SINGLE_CPU_ENV,
            resource_set = _resources,
            # Path mapping, where the build turns it on, for the solver
            # alone (project_template/.bazelrc).
            execution_requirements = {"supports-path-mapping": "1"},
            mnemonic = "LedareSimulate",
            implementation = _solve,
        )
        linked_requests.append(linked)
        solved.append(result)
    return [
        DefaultInfo(files = depset(solved)),
        _SolvedInfo(
            requests = linked_requests[0],
            mismatch_requests = linked_requests[1],
            results = solved[0],
            mismatch_results = solved[1],
        ),
    ]

# The solver target, //ledare/sim/sessions:solve: the sessions of the round
# that its configuration names (`round`, the label flag `which`), one solver
# action a session (`LedareSimulate`), the kernel with the round's copy of
# the models, under paths that name no pool and no stage, `requests` and
# `results`, and `mismatch_requests` and `mismatch_results` of the sessions
# that deal mismatch by device, each session's result a directory of its
# files (`_solve`), which the markers in `plots` name.
sessions_solve = rule(
    implementation = _sessions_solve_impl,
    attrs = {
        # The label flag `which`, the round that the configuration names.
        "round": attr.label(),
    },
)

_StageResultsInfo = provider(
    doc = """A pool's stage's results, which its later rounds and its readers
read: the solver target's, in the configuration that names the stage's
round, or None / empty for a layout pool that the PDK does not list.""",
    fields = {
        "mismatch_results": """The directory of the results of the stage's
sessions that deal mismatch by device, or None for an unlisted layout pool.""",
        "results": "The directory of the results of its other sessions, or None for an unlisted layout pool.",
        "stale": """The stamps of the removal of their stale results
(ledare/spec/stale_results), `<pool>/results_<stage>.stale_removed` and
`<pool>/mismatch_results_<stage>.stale_removed`, or empty for an unlisted
layout pool.""",
    },
)

def _stage_results_impl(ctx):
    (solver,) = ctx.attr._solve
    solved = solver[_SolvedInfo]
    if solved.results == None:
        return [
            DefaultInfo(files = depset()),
            _StageResultsInfo(results = None, mismatch_results = None, stale = []),
        ]
    results = [solved.results, solved.mismatch_results]

    # Read the solver target's links to the round's requests, the same
    # artifacts that its template reads, so that the two read one declared
    # artifact (stale_results.bzl says why).
    stale = stale_results_removed(
        ctx,
        [solved.requests, solved.mismatch_requests],
        results,
        ["%s/%s_%d.stale_removed" % (ctx.attr.pool, kind, ctx.attr.stage) for kind in ("results", "mismatch_results")],
    )
    return [
        DefaultInfo(files = depset(results)),
        _StageResultsInfo(results = solved.results, mismatch_results = solved.mismatch_results, stale = stale),
    ]

# A pool's stage's results, `<pool>_results_<stage>`: the solver target's,
# in the configuration that names the stage's round, and the removal of
# their stale results, an action of the pool's, in the build's
# configuration, so that its program is built once.
_stage_results = rule(
    implementation = _stage_results_impl,
    exec_groups = STALE_RESULTS_EXEC_GROUPS,
    attrs = {
        "pool": attr.string(mandatory = True),
        # The stage's round, `<pool>_plan_<stage>`.
        "round": attr.label(mandatory = True, providers = [_SessionsInfo]),
        "stage": attr.int(mandatory = True),
        "_solve": attr.label(default = "//ledare/sim/sessions:solve", cfg = to_round),
        "_stale_results": STALE_RESULTS_ATTR,
    },
)

_RoundInfo = provider(
    doc = """A pool's planning round, and what the pool planned and solved
before it, which its next round and its final target read.""",
    fields = {
        "manifests": "Each round's merged plan, to this one's (empty for an unlisted layout pool).",
        "merged": "The File of this round's merged plan, or None for an unlisted layout pool.",
        "mismatch_request_dirs": """Each round's directory of the requests
that deal mismatch by device, to this one's (empty for an unlisted layout
pool).""",
        "mismatch_results": """Each earlier stage's directory of the results
of the sessions that deal mismatch by device (empty for an unlisted layout
pool).""",
        "request_dirs": "Each round's directory of the other requests, to this one's (empty for an unlisted layout pool).",
        "results": "Each earlier stage's directory of the other results (empty for an unlisted layout pool).",
        "runner": """Of a spec check's pool, what its later rounds read of
its first and its plans (`_runner_round`); None of a sign-off pool.""",
        "stage": "The round's stage, from 0.",
        "stale": "The stamps of each earlier stage's removal of stale results (empty for an unlisted layout pool).",
    },
)

# What each of a pool's targets that plans a round has: each round but the
# last, `<pool>_plan_<stage>`, and the pool's own target, whose round is the
# last, the final one (`_pool_targets`).
_ROUND_ATTRS = {
    # The round before, `<pool>_plan_<stage - 1>`; none of the first.
    "previous": attr.label(providers = [_RoundInfo]),
    # The results of the round before's sessions,
    # `<pool>_results_<stage - 1>`; none of the first.
    "solved": attr.label(providers = [_StageResultsInfo]),
    # The pool's number of solve stages, by which the macro declared its
    # rounds, which the schedule that it plans in must have.
    "stages": attr.int(mandatory = True),
}

# A round but the last: the pool's name, which its outputs' paths take, as
# the pool's own target's take its own, and its stage.
_PLANNING_ATTRS = dict(_ROUND_ATTRS, **{
    "pool": attr.string(mandatory = True),
    "stage": attr.int(mandatory = True),
})

def _round_of(ctx, schedule, of):
    """The round that a round's or a pool's target plans, and what before it.

    Args:
      ctx: The target's context, with `_ROUND_ATTRS`, and of a round but
        the last `_PLANNING_ATTRS`.
      schedule: The schedule that the pool plans in, a
        `simulation_schedule(...)` struct.
      of: Whose schedule it is, for the error where it isn't the declared.

    Returns:
      A struct of `name`, the pool's, which its outputs' paths take,
      `label`, the pool's, `stage` and `stages`, `previous`, the round
      before's merged plan or None, and the `_RoundInfo` fields of what the
      pool planned and solved before it.
    """
    stages = ctx.attr.stages
    if stages != schedule.stages:
        fail("%s: its pool's rounds are declared for %d stages, but %s has %d" % (ctx.label, stages, of, schedule.stages))
    stage = getattr(ctx.attr, "stage", stages)
    name = getattr(ctx.attr, "pool", ctx.label.name)
    if stage < 0 or stage > stages:
        fail("%s: stage %d of a pool of %d stages" % (ctx.label, stage, stages))
    if (not ctx.attr.previous) != (stage == 0) or (not ctx.attr.solved) != (stage == 0):
        fail("%s: a pool's first round has no `previous` and no `solved`, and each later one both" % ctx.label)
    found = dict(
        name = name,
        label = ctx.label.same_package_label(name),
        stage = stage,
        stages = stages,
    )
    if not ctx.attr.previous:
        return struct(
            previous = None,
            manifests = [],
            request_dirs = [],
            mismatch_request_dirs = [],
            results = [],
            mismatch_results = [],
            stale = [],
            runner = None,
            **found
        )
    before = ctx.attr.previous[_RoundInfo]
    if before.stage != stage - 1:
        fail("%s: its round before, %s, is of stage %d, not %d" % (ctx.label, ctx.attr.previous.label, before.stage, stage - 1))
    solved = ctx.attr.solved[_StageResultsInfo]
    return struct(
        previous = before.merged,
        manifests = before.manifests,
        request_dirs = before.request_dirs,
        mismatch_request_dirs = before.mismatch_request_dirs,
        results = before.results + [solved.results],
        mismatch_results = before.mismatch_results + [solved.mismatch_results],
        stale = before.stale + solved.stale,
        runner = before.runner,
        **found
    )

def _require_simulator(ctx, pdk_info):
    if pdk_info.simulator == None:
        fail("%s: PDK %s (%s) names no simulator; set `simulator` on `ledare_pdk`" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
        ))
    return pdk_info.simulator

def _merged_stage(ctx, round, manifest, requests, pdk_info):
    """A pool's stage's merge (`PdkInfo.simulator.merge`, `LedareMerge`).

    Args:
      ctx: The round's rule's context.
      round: The round (`_round_of`).
      manifest: The File of the stage's plan.
      requests: The directory of the stage's requests.
      pdk_info: The process's `PdkInfo` provider, whose `simulator.merge`
        runs the merge.

    Returns:
      The merged plan, `<pool>/stage_<stage>.binpb`, and the directories of
      the requests of its sessions, `<pool>/requests_<stage>`, and of those
      that simulate with the copy of the models that deals mismatch by
      device, `<pool>/mismatch_requests_<stage>`, which the plans name
      (`PreparedSession.mismatch_models`), so that the other requests'
      solver actions don't depend on it; and of the markers of each
      session's plots, of either models, `<pool>/plots_<stage>`, which the
      merge always writes, though it be empty.
    """
    simulator = _require_simulator(ctx, pdk_info)
    merged = ctx.actions.declare_file(round.name + "/stage_%d.binpb" % round.stage)
    unique = ctx.actions.declare_directory(round.name + "/requests_%d" % round.stage)
    dealt = ctx.actions.declare_directory(round.name + "/mismatch_requests_%d" % round.stage)
    plots = ctx.actions.declare_directory(round.name + "/plots_%d" % round.stage)
    single_cpu_action(
        ctx,
        runner = simulator.merge,
        args = ["--manifest=" + manifest.path, "--requests=" + requests.path, "--output=" + merged.path, "--requests-output=" + unique.path, "--mismatch-requests-output=" + dealt.path, "--plots-output=" + plots.path],
        inputs = [manifest, requests],
        outputs = [merged, unique, dealt, plots],
        mnemonic = "LedareMerge",
    )
    return merged, unique, dealt, plots

def _planned(ctx, round, manifest, requests, pdk_info, runner = None):
    """A round's merge, and its providers.

    Args:
      ctx: The round's rule's context, with `POOL_ATTRS`.
      round: The round (`_round_of`).
      manifest: The File of its plan.
      requests: The directory of its requests.
      pdk_info: The process's `PdkInfo` provider.
      runner: Of a spec check's pool, what its later rounds read of its
        first and its plans; None of a sign-off pool.

    Returns:
      A struct of `merged`, the round's merged plan, and `providers`: of a
      round but the last, its `_RoundInfo` and the `_SessionsInfo` of its
      sessions, which the solver target solves; of the last, the pool's
      SimulationsInfo, of every stage's results, and its default outputs,
      as the pool's readers read them, and its `gate_artifacts`
      (docs/internal/simulations.md, "Comparing pools across commits").
    """
    simulator = _require_simulator(ctx, pdk_info)
    merged, unique, dealt, plots = _merged_stage(ctx, round, manifest, requests, pdk_info)
    manifests = round.manifests + [merged]
    request_dirs = round.request_dirs + [unique]
    mismatch_request_dirs = round.mismatch_request_dirs + [dealt]
    if round.stage == round.stages:
        return struct(merged = merged, providers = [
            DefaultInfo(files = depset([merged] + round.results + round.mismatch_results)),
            OutputGroupInfo(gate_artifacts = depset(manifests + request_dirs + mismatch_request_dirs)),
            SimulationsInfo(
                listed = True,
                manifest = merged,
                results = round.results,
                mismatch_results = round.mismatch_results,
            ),
        ])
    return struct(merged = merged, providers = [
        DefaultInfo(files = depset([merged])),
        _RoundInfo(
            stage = round.stage,
            merged = merged,
            manifests = manifests,
            request_dirs = request_dirs,
            mismatch_request_dirs = mismatch_request_dirs,
            results = round.results,
            mismatch_results = round.mismatch_results,
            stale = round.stale,
            runner = runner,
        ),
        _SessionsInfo(
            kernel = simulator.solve,
            label = "%s, stage %d" % (round.label, round.stage),
            models = simulator.models,
            mismatch_models = simulator.mismatch_models,
            plots = plots,
            requests = unique,
            mismatch_requests = dealt,
        ),
    ])

def _pool(ctx, *, runner, args, files, schedule, of, pdk_info):
    """Plans a sign-off pool's round; returns its providers (`_planned`).

    Args:
      ctx: The rule's context, with `POOL_ATTRS` and `_ROUND_ATTRS`.
      runner: The planner's FilesToRunProvider.
      args: The planner's first arguments, which say what it plans.
      files: A list of (flag, File) pairs, the planner's inputs, each passed
        as `<flag>=<path>`, in order: the PDK's and the block's
        (`signoff_pdk_files`, `signoff_block_files`) and the check's own.
      schedule: A `simulation_schedule(...)` struct.
      of: Whose schedule it is (`_round_of`).
      pdk_info: The process's `PdkInfo` provider.
    """
    _require_simulator(ctx, pdk_info)
    round = _round_of(ctx, schedule, of)

    # One planning action a stage, whose time is almost all its start
    # (decisions/netlists_and_simulation.md, "A stage of a pool plans in
    # one action: ..."). The last planning round consumes final results and
    # requires Done; it may not create a fifth simulation in a four-stage
    # pool.
    prefix = round.name + "/stage_%d_plan" % round.stage
    manifest = ctx.actions.declare_file(prefix + ".binpb")
    request_dir = ctx.actions.declare_directory(prefix + "_requests")
    planning = list(args) + [
        "--simulation-plan-out=" + manifest.path,
        "--simulation-requests-out=" + request_dir.path,
        "--simulation-stages=" + str(round.stages),
    ] + [
        flag + "=" + file.path
        for flag, file in files
    ]
    inputs = [file for _, file in files] + round.results + round.mismatch_results
    inputs.extend(round.stale)
    if round.previous:
        planning.append("--simulation-previous=" + round.previous.path)
        inputs.append(round.previous)
    planning += ["--simulation-results=" + result.path for result in round.results]
    planning += ["--simulation-mismatch-results=" + result.path for result in round.mismatch_results]
    if round.stage == round.stages:
        planning.append("--simulation-final")

    # The planning tool, which copies a round whose previous plan has
    # every invocation complete and runs the planner, a tool of the
    # action, in every other (decisions/netlists_and_simulation.md, "A
    # planning round whose previous plan has every invocation complete
    # is copied by a Rust program, ...").
    single_cpu_action(
        ctx,
        runner = ctx.attr._plan[DefaultInfo].files_to_run,
        args = [runner.executable.path] + planning,
        inputs = inputs,
        outputs = [manifest, request_dir],
        tools = [runner],
        mnemonic = "LedarePlan",
    )
    return _planned(ctx, round, manifest, request_dir, pdk_info).providers

def _round_name(pool, stage):
    return "%s_plan_%d" % (pool, stage)

def _results_name(pool, stage):
    return "%s_results_%d" % (pool, stage)

def pool_target_names(pool, stages):
    """The names of the targets that a pool of `stages` stages declares beside its own.

    Args:
      pool: The pool's name.
      stages: Its number of stages.

    Returns:
      Its rounds but the last, `<pool>_plan_<stage>`, and its stages'
      results, `<pool>_results_<stage>` (`_pool_targets`).
    """
    return [_round_name(pool, stage) for stage in range(stages)] + [_results_name(pool, stage) for stage in range(stages)]

def _pool_targets(name, stages, planning, final, testonly, tags, visibility, **kwargs):
    """A pool's targets: a round of each stage, its results, and the pool.

    The pool's stages are declared when BUILD files load, by the number of
    its schedule's stages, which its block states, or a variant of a block
    whose schedule isn't Ledare's default, and which each round's analysis
    holds to the schedule that it plans in (`_round_of`; decisions/
    netlists_and_simulation.md, "A pool's stages are declared by the number
    that its block or its variant states, ...").

    Args:
      name: The pool's name, which every target's name and every output's
        path starts with.
      stages: The number of its solve stages.
      planning: The rule of its rounds but the last.
      final: The rule of its own target, whose round is the last.
      testonly: Its targets' `testonly`.
      tags: The pool's own target's tags; the others are manual.
      visibility: The pool's own target's visibility; the others are its
        package's.
      **kwargs: What each round plans, as `final` takes it.
    """
    if type(stages) != "int" or stages < 1:
        fail("%s: a pool has a positive number of stages, not %r" % (name, stages))
    for stage in range(stages):
        round = _round_name(name, stage)
        planning(
            name = round,
            pool = name,
            stage = stage,
            stages = stages,
            previous = ":" + _round_name(name, stage - 1) if stage else None,
            solved = ":" + _results_name(name, stage - 1) if stage else None,
            testonly = testonly,
            tags = ["manual"],
            **kwargs
        )
        _stage_results(
            name = _results_name(name, stage),
            pool = name,
            stage = stage,
            round = ":" + round,
            testonly = testonly,
            tags = ["manual"],
        )
    final(
        name = name,
        stages = stages,
        previous = ":" + _round_name(name, stages - 1),
        solved = ":" + _results_name(name, stages - 1),
        testonly = testonly,
        tags = tags,
        visibility = visibility,
        **kwargs
    )

# What every pool's round carries as a framework tool: the planning tool, which
# copies a round whose previous plan is complete and runs the planner only
# where a round has work to plan. The merge, deck compiler and solve programs,
# and the ordinary and mismatch model sets, come from the PDK's `PdkInfo.simulator`
# (`ledare/pdk_simulator.bzl`).
POOL_ATTRS = {
    "_plan": attr.label(default = "//ledare/spec/merge:preparation_plan", executable = True, cfg = "exec"),
}

def answered_calls(
        ctx,
        found,
        requests,
        path,
        results = [],
        mismatch_results = [],
        stale = [],
        mnemonic = "LedareMeasurementCalls",
        progress_message = None):
    """A type's program's responses to a file of its calls.

    The answering tool writes them without starting the program where the
    file of calls is empty, as of a round or a view of a type that has no
    calls.

    A search's advances, the extractions and a spec view's show calls name
    each analysis's plot in the pool's results rather than hold its values
    (results.rs, `Form`), so their program reads the plots of the results'
    directories that the action that wrote them read, in the same order, as
    the program finds a session as the runner does: in the first of its
    models' directories that holds it. They are the action's inputs, which
    no build changes while it runs, the promise that the program maps its
    plots on (program.py, `serve`), and the pool's actions are ordered
    after the removal of their stale results (`stale`), as the view's
    actions are through the pool's last plan (`simulations.manifest`). The
    first round's plans read no results and are given none, so that their
    keys are as they were.

    Args:
      ctx: The rule's context, with `_answer`.
      found: The type's LedareMeasurementInfo.
      requests: The File of its calls.
      path: The responses' path in the rule's outputs.
      results: The directories of the results of the sessions with the
        PDK's models that the calls' writer read, in its order.
      mismatch_results: Those of the sessions with the models that deal
        mismatch, in its order.
      stale: The stamps of the removal of their stale results, for the
        pool's own actions.
      mnemonic: The action's mnemonic (`LedareMeasurementCalls` for the
        pool's plans, advances and extractions; `LedareMeasurementShow`
        for a spec view's show calls).
      progress_message: The action's progress message, or None for
        `"Calling <type> for %{label}"`.

    Returns:
      The File of the responses.
    """
    answered = ctx.actions.declare_file(path)
    single_cpu_action(
        ctx,
        runner = ctx.attr._answer[DefaultInfo].files_to_run,
        args = [
            found.program.executable.path,
            "--requests=" + requests.path,
            "--responses=" + answered.path,
        ] + read_results_args(results, mismatch_results),
        inputs = [requests] + results + mismatch_results + stale,
        outputs = [answered],
        tools = [found.program],
        mnemonic = mnemonic,
        progress_message = progress_message or ("Calling %s for %%{label}" % found.name),
    )
    return answered

def _compiled(ctx, found, compile_inputs, plans, path, pdk_info, subset = False):
    """The deck compiler's responses to a type's round's plans.

    Compiles each planned simulation in `plans` from `compile_inputs`'s
    fixtures, PDK and per-call conditions into a `PlannedSimulation`, passing
    `done` and `error` responses through. The answering tool writes an empty
    responses file without starting the deck compiler where `plans` is empty.

    Args:
      ctx: The pool's rule's context, with `_answer`.
      found: The type's LedareMeasurementInfo.
      compile_inputs: The File of the type's first round's `CompileInputs`.
      plans: The File of the type's program's plan responses for this round.
      path: The compiled responses' path in the rule's outputs.
      pdk_info: The process's `PdkInfo` provider, whose `simulator.compile`,
        `simulator.cell_devices` and `simulator.config` (the simulator's
        configuration, which the compiler takes as an input of its own,
        `--simulation`, not through the compile inputs) compile the decks.
      subset: Whether `plans` may hold a subset of `compile_inputs`'s calls
        (True for advance rounds after round 0; False for round 0's 1:1 join).

    Returns:
      The File of the compiled responses.
    """
    simulator = _require_simulator(ctx, pdk_info)
    compiled = ctx.actions.declare_file(path)
    compiler = simulator.compile
    cell_devices = simulator.cell_devices
    simulation = simulator.config
    single_cpu_action(
        ctx,
        runner = ctx.attr._answer[DefaultInfo].files_to_run,
        args = [
            compiler.executable.path,
            "--inputs=" + compile_inputs.path,
            "--plans=" + plans.path,
            "--responses=" + compiled.path,
            "--read-back=show",
            "--cell-devices=" + cell_devices.path,
            "--simulation=" + simulation.path,
        ] + (["--subset"] if subset else []),
        inputs = [compile_inputs, plans, cell_devices, simulation],
        outputs = [compiled],
        tools = [compiler],
        mnemonic = "LedareMeasurementCompile",
        progress_message = "Compiling %s decks for %%{label}" % found.name,
    )
    return compiled

def read_results_args(results, mismatch_results):
    """The runner's and answering actions' arguments that name a pool's results."""
    return ["--results=" + found.path for found in results] + [
        "--mismatch-results=" + found.path
        for found in mismatch_results
    ]

def runner_files(data):
    """The runner's arguments that name a spec of data's files, and them.

    Args:
      data: The block's LedareSpecDataInfo.

    Returns:
      A struct of `args`, the runner's arguments, and `inputs`, the Files.
    """
    return struct(
        args = [
            "--bench=" + data.bench.path,
            "--spec=" + data.spec.path,
            "--descriptors=" + data.descriptors.path,
            "--parameters-type=" + data.parameters_message,
            "--requirements-type=" + data.requirements_message,
        ],
        inputs = [data.bench, data.spec, data.descriptors] + [found.description for found in data.types],
    )

def spec_data_of(info):
    """The spec of data that a spec check's rule checks its block against.

    Args:
      info: The block's LedareBlockInfo.

    Returns:
      A struct of `data`, the LedareSpecDataInfo, and `process`, the module
      of the gradients that it assumes or None; or None where the block has
      no spec.
    """
    if info.spec_data:
        return struct(data = info.spec_data, process = info.process)
    return None

def _runner_first(ctx, info, of_data, pdk, cells, name):
    """A spec check of data's pool's first round's calls, which every round reads.

    What only Python builds of the block, written by the check's `dut`
    program, with what it takes of Ledare's estimates; and each type's
    calls of the first round, `spec_runner plan`'s, and its compile inputs.

    Args:
      ctx: The round's rule's context, with `dut` and `_runner`.
      info: The block's LedareBlockInfo.
      of_data: The spec of data that it checks the block against, and the
        module of its gradients (`spec_data_of`).
      pdk: The process.
      cells: The File of the layout's cells, or None.
      name: The pool's name, which the outputs' paths take.

    Returns:
      A struct of `block`, the block under test's File, `requests` and
      `compile_inputs`, each type's File by its name, and `checked`, the
      mark of a spec that measures nothing, or None.
    """
    data = of_data.data
    runner = ctx.attr._runner[DefaultInfo].files_to_run

    # After layout, the extraction's typed result, of the layout whose cells
    # the planner reads, which the block under test is made of.
    extraction = None
    if ctx.attr.extraction:
        found = ctx.attr.extraction[LedareExtractionInfo]
        extraction = extraction_result(ctx.label, ctx.attr.layout[LedareLayoutInfo], found) if ctx.attr.layout else found.extraction
    files = [
        (flag, file)
        for flag, file in (("--cells", cells), ("--extraction", extraction), ("--lvs", ctx.file.lvs))
        if file
    ]
    parameters_file = info.parameters_files[pdk]
    requirements_file = info.requirements_files[pdk]

    # What the block takes of Ledare's estimates of a mismatch, which its
    # samples deal, and of a finger's stress, which its extracted fingers
    # take: its extraction's files of them, the names and the figures alone,
    # which every block has, empty where it takes none.
    taken = [info.estimates[pdk][kind] for kind in ("mismatch", "stress")]
    pdk_info = info.pdks[pdk]
    mismatch_names = sorted([e.name for e in pdk_info.estimates if e.fills == "mismatch"])
    stress_names = sorted([e.name for e in pdk_info.estimates if e.fills == "stress"])

    # The manifest names the simulator's configuration and what Ledare's
    # planning reads of the simulator, which the block under test copies
    # beside the descriptor (`BlockUnderTest.simulation` and `facts`), and
    # whose cells with modelled mismatch its places read.
    pdk_inputs = (
        [pdk_info.manifest, pdk_info.descriptor, pdk_info.simulator.config, pdk_info.simulator.facts] +
        [
            e.file
            for e in sorted(pdk_info.estimates, key = lambda e: e.name)
            if e.fills in ("mismatch", "stress")
        ] +
        [
            file
            for _, file in sorted(pdk_info.stress_coefficients.items())
        ]
    )
    block = ctx.actions.declare_file(name + "/block_under_test.binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.dut[DefaultInfo].files_to_run,
        args = [
            "--generator=" + info.generator.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--block=" + info.block,
            "--parameters-file=" + parameters_file.path,
            "--requirements-file=" + requirements_file.path,
            "--requirements-type=" + data.requirements_message,
            "--descriptors=" + data.descriptors.path,
        ] + [
            "--mismatch-estimate=" + est_name
            for est_name in mismatch_names
        ] + [
            "--stress-estimate=" + est_name
            for est_name in stress_names
        ] + [flag + "=" + file.path for flag, file in files] + [
            "--taken-estimates=" + found.path
            for found in taken
        ] + (["--process=" + of_data.process] if of_data.process else []) + ["--out=" + block.path],
        inputs = [info.generator, parameters_file, requirements_file, data.descriptors] + pdk_inputs + [file for _, file in files] + taken,
        outputs = [block],
        mnemonic = "LedareBlockUnderTest",
        progress_message = "Building the block under test of %{label}",
    )
    types = data.types
    named = runner_files(data)
    requests = {
        found.name: ctx.actions.declare_file("%s/first/%s_requests.binpb" % (name, found.name))
        for found in types
    }
    compile_inputs = {
        found.name: ctx.actions.declare_file("%s/first/%s_compile_inputs.binpb" % (name, found.name))
        for found in types
    }

    # A spec that measures nothing, whose bench instantiates no type, plans
    # no call: its planning checks its files and writes a mark, which the
    # rounds take as their first round's, so that the check plans it.
    checked = None if types else ctx.actions.declare_file("%s/first/checked" % name)
    single_cpu_action(
        ctx,
        runner = runner,
        args = ["plan"] + named.args + [
            "--block=" + block.path,
            "--stages=%d" % info.simulations.stages,
        ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + (
            ["--defer-layout"] if defers_layout(info, cells) else []
        ) + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in types
        ] + [
            "--requests=%s=%s" % (found.name, requests[found.name].path)
            for found in types
        ] + [
            "--inputs=%s=%s" % (found.name, compile_inputs[found.name].path)
            for found in types
        ] + (["--checked=" + checked.path] if checked else []) + _tests_args(ctx),
        inputs = named.inputs + [block],
        outputs = requests.values() + compile_inputs.values() + ([checked] if checked else []),
        mnemonic = "LedareRunnerPlan",
        progress_message = "Planning %{label}",
    )
    return struct(block = block, requests = requests, compile_inputs = compile_inputs, checked = checked)

def _tests_args(ctx):
    """The runner's `--test` of each test that the check plans alone.

    Each as a report names it, `test_<name>`, in the order given, or none of
    a check of every test: of a sweep's variant whose sweep states its
    `tests`, which its reports report alone too.

    Args:
      ctx: The round's rule's context, with `tests`.

    Returns:
      The arguments.
    """
    return ["--test=" + test for test in ctx.attr.tests]

def _runner_round(ctx, info, of_data, pdk, cells):
    """A spec check of data's pool's round, the runner's.

    Its first round reads what only Python builds of the block, written by
    the check's `dut` program, and each type's calls of the first round,
    `spec_runner plan`'s (`_runner_first`); each round's calls are
    answered by each type's program with its plans and compiled by the
    PDK simulator's deck compiler (`PdkInfo.simulator.compile`,
    `LedareMeasurementCompile`), then gathered into the round's plan and
    requests by the runner through the planning tool, which copies a round
    whose previous plan is complete, merged and simulated as a sign-off
    check's pool's, under the same paths, and a search's advances between;
    and after the last round, each call's extraction from its last stage's
    results.

    Args:
      ctx: The rule's context, with `dut`, `_runner`, `_answer` and
        `_ROUND_ATTRS`.
      info: The block's LedareBlockInfo.
      of_data: The spec of data that it checks the block against, and the
        module of its gradients (`spec_data_of`).
      pdk: The process.
      cells: The File of the layout's cells, or None.

    Returns:
      The round's providers (`_planned`), and of the last the pool's
      RunnerPoolInfo for its reports.
    """
    pdk_info = info.pdks[pdk]
    _require_simulator(ctx, pdk_info)
    round = _round_of(ctx, info.simulations, info.block)
    name = round.name
    stage = round.stage
    stages = round.stages
    data = of_data.data
    runner = ctx.attr._runner[DefaultInfo].files_to_run
    types = data.types
    if stage == 0:
        first = _runner_first(ctx, info, of_data, pdk, cells, name)
        stage_plans = []
        advanced = []
    else:
        first = round.runner
        stage_plans = round.runner.plans
        advanced = round.runner.advances
    block = first.block
    requests = first.requests
    compile_inputs = first.compile_inputs
    checked = first.checked
    first_files = (
        [requests[found.name] for found in types] +
        [compile_inputs[found.name] for found in types] +
        ([checked] if checked else [])
    )
    first_args = [
        "--first=%s=%s" % (found.name, requests[found.name].path)
        for found in types
    ] + [
        "--first-inputs=%s=%s" % (found.name, compile_inputs[found.name].path)
        for found in types
    ]
    results = round.results
    mismatch_results = round.mismatch_results
    previous = round.previous
    if stage == 0:
        calls = requests
    else:
        # A search's advances of its last stage, of no type where the spec
        # measures nothing.
        calls = {
            found.name: ctx.actions.declare_file("%s/round_%d/%s_requests.binpb" % (name, stage, found.name))
            for found in types
        }
    if stage > 0 and calls:
        prev_plans = stage_plans[stage - 1]
        single_cpu_action(
            ctx,
            runner = runner,
            args = [
                "advance",
                "--previous=" + previous.path,
                "--block=" + block.path,
            ] + first_args + [
                "--plans=%d=%s" % (stage, file.path)
                for file in prev_plans
            ] + read_results_args(results, mismatch_results) + [
                "--requests=%s=%s" % (found_name, file.path)
                for found_name, file in calls.items()
            ],
            inputs = [previous, block] + first_files + prev_plans + results + mismatch_results + round.stale,
            outputs = calls.values(),
            mnemonic = "LedareRunnerAdvance",
            progress_message = "Advancing round %d of %%{label}" % stage,
        )
        advanced = advanced + [calls]

    # The first round's plans read no results; a later round's advances read
    # those that their advance read.
    plans = {
        found.name: answered_calls(
            ctx,
            found,
            calls[found.name],
            "%s/round_%d/%s_plans.binpb" % (name, stage, found.name),
            results = results,
            mismatch_results = mismatch_results,
            stale = round.stale,
        )
        for found in types
    }
    if stage < stages:
        stage_plans = stage_plans + [plans.values()]
    responses = {
        found.name: _compiled(
            ctx,
            found,
            compile_inputs[found.name],
            plans[found.name],
            "%s/round_%d/%s_responses.binpb" % (name, stage, found.name),
            pdk_info,
            subset = stage > 0,
        )
        for found in types
    }

    # The round's plan and requests, as a sign-off check's pool's
    # planning writes them, through the planning tool, which copies a round whose
    # previous plan is complete without starting the runner.
    prefix = name + "/stage_%d_plan" % stage
    manifest = ctx.actions.declare_file(prefix + ".binpb")
    request_dir = ctx.actions.declare_directory(prefix + "_requests")
    gathering = ["gather"] + first_args + [
        "--type=%s=%s" % (found.name, found.description.path)
        for found in types
    ] + [
        "--responses=%s=%s" % (found_name, file.path)
        for found_name, file in responses.items()
    ] + [
        "--simulation-plan-out=" + manifest.path,
        "--simulation-requests-out=" + request_dir.path,
    ]
    inputs = first_files + [found.description for found in types] + responses.values()
    if previous:
        gathering.append("--simulation-previous=" + previous.path)
        inputs.append(previous)
    if stage == stages:
        gathering.append("--simulation-final")
    inputs.extend(round.stale)
    single_cpu_action(
        ctx,
        runner = ctx.attr._plan[DefaultInfo].files_to_run,
        args = [runner.executable.path] + gathering,
        inputs = inputs,
        outputs = [manifest, request_dir],
        tools = [runner],
        mnemonic = "LedarePlan",
    )
    planned = _planned(
        ctx,
        round,
        manifest,
        request_dir,
        pdk_info,
        runner = struct(
            block = block,
            requests = requests,
            compile_inputs = compile_inputs,
            checked = checked,
            plans = stage_plans,
            advances = advanced,
        ),
    )
    if stage < stages:
        return planned.providers

    # Each call's extraction from its last stage's results.
    last = planned.merged
    extraction = {
        found.name: ctx.actions.declare_file("%s/extract/%s_requests.binpb" % (name, found.name))
        for found in types
    }
    refused = ctx.actions.declare_file(name + "/extract/refused.binpb")
    plan_args = [
        "--plans=%d=%s" % (s + 1, file.path)
        for s, files in enumerate(stage_plans)
        for file in files
    ]
    plan_files = [file for files in stage_plans for file in files]
    single_cpu_action(
        ctx,
        runner = runner,
        args = [
            "extract",
            "--plan=" + last.path,
            "--block=" + block.path,
            "--refused=" + refused.path,
        ] + first_args + plan_args + read_results_args(results, mismatch_results) + [
            "--requests=%s=%s" % (found_name, file.path)
            for found_name, file in extraction.items()
        ],
        inputs = [last, block] + first_files + plan_files + results + mismatch_results,
        outputs = extraction.values() + [refused],
        mnemonic = "LedareRunnerExtract",
        progress_message = "Extracting %{label}",
    )

    # The extractions' programs read the results that the extraction read,
    # after the removal of their stale results, which the extraction is
    # after through the last round's plan.
    answered = [
        answered_calls(
            ctx,
            found,
            extraction[found.name],
            "%s/extract/%s_responses.binpb" % (name, found.name),
            results = results,
            mismatch_results = mismatch_results,
            stale = round.stale,
        )
        for found in types
    ]
    extracted = ctx.actions.declare_file(name + "/extracted.binpb")
    single_cpu_action(
        ctx,
        runner = runner,
        args = ["collect", "--out=" + extracted.path] + [
            "--responses=" + found.path
            for found in answered + [refused]
        ],
        inputs = answered + [refused],
        outputs = [extracted],
        mnemonic = "LedareRunnerCollect",
        progress_message = "Collecting the extractions of %{label}",
    )
    return planned.providers + [
        RunnerPoolInfo(
            advances = advanced,
            block_under_test = block,
            extracted = extracted,
            extractions = extraction,
            first = requests,
            first_inputs = compile_inputs,
            plans = stage_plans,
            tests = ctx.attr.tests,
            defers_layout = defers_layout(info, cells),
        ),
    ]

def _spec_simulations_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    cells = spec_cells(ctx.label, info, pdk, ctx.attr.layout, ctx.attr.extraction)
    of_data = spec_data_of(info)
    if not of_data:
        fail("%s: %s has no spec, so it has no spec check" % (ctx.label, info.block))
    return _runner_round(ctx, info, of_data, pdk, cells)

# What a spec check's pool's rounds take: from the block's LedareBlockInfo,
# its parameters and requirements on the process and its schedule, and after
# layout, of a block with a layout, the cells that its layout action drew,
# from the layout's LedareLayoutInfo.
_SPEC_POOL_ATTRS = dict(POOL_ATTRS, **{
    # The block's `name` (`name_library` for an unfinished
    # block, or for one without a spec), whose LedareBlockInfo
    # says what to plan.
    "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    # The program that writes what only Python builds of the block
    # (ledare/spec/dut/dut.py), which imports the block's code without
    # its layout's and the PDK's descriptor and Ledare's estimates on
    # it, which the macro makes beside the check. It isn't the
    # provider's: with it, every such program would enter the closure
    # of everything that depends on a block.
    "dut": attr.label(executable = True, cfg = "exec", mandatory = True),
    # The layout's `name_<pdk>_extraction`, whose LedareExtractionInfo
    # gives the extraction's typed result, and the LVS report of its
    # layout, for a check after layout.
    "extraction": attr.label(providers = [LedareExtractionInfo]),
    # The block's `name_<pdk>_layout`, of a check after layout of a block
    # with a layout, whose cells the planner reads for the layout's area
    # and its extracted fingers' places; none of a check before layout,
    # which leaves the tests that need them to the check after layout
    # (`spec_cells`), but a test's own check of a block under test of its
    # own.
    "layout": attr.label(providers = [LedareLayoutInfo]),
    "lvs": attr.label(allow_single_file = True),
    "pdk": attr.string(mandatory = True),
    # The tests that it plans alone, each as a report names it,
    # `test_<name>` (the runner's `--test`), or none of a check of every
    # test: a sweep's variant's, whose sweep states its `tests`; its
    # reports report them alone.
    "tests": attr.string_list(),
    "_answer": attr.label(
        default = "//ledare/spec/runner:answer",
        executable = True,
        cfg = "exec",
    ),
    "_runner": attr.label(
        default = "//ledare/spec/runner:spec_runner",
        executable = True,
        cfg = "exec",
    ),
})

# A round of a spec check's pool but the last, `<pool>_plan_<stage>`.
_spec_round = rule(
    implementation = _spec_simulations_impl,
    cfg = sessions_reset,
    attrs = dict(_SPEC_POOL_ATTRS, **_PLANNING_ATTRS),
)

# The simulations of a spec check of `block` on `pdk`, before layout or,
# with `extraction` and `lvs`, after it, from the block's parameters and
# requirements on the process, with the block's schedule, all of which it
# reads from the block's LedareBlockInfo, and after layout, of a block with a
# layout, from the cells that its layout action drew, which it reads from
# the layout's LedareLayoutInfo: planned by the runner, on the block under test
# that `dut` writes, each type's calls answered by its program, in a round
# of each stage (`_runner_round`). The pool's own target is its last
# round, after its rounds of each stage, which `spec_pool` declares.
spec_simulations = rule(
    implementation = _spec_simulations_impl,
    attrs = dict(_SPEC_POOL_ATTRS, **_ROUND_ATTRS),
)

def spec_pool(name, stages, testonly = True, tags = [], visibility = None, **kwargs):
    """A spec check's pool, `name`, in `stages` solve stages, and its rounds.

    Args:
      name: The pool's name.
      stages: Its block's schedule's number of stages, which its block or
        its variant states (`simulation_stages`).
      testonly: Its targets' `testonly`.
      tags: The pool's own target's tags.
      visibility: The pool's own target's visibility.
      **kwargs: The attributes of `spec_simulations`.
    """
    _pool_targets(name, stages, _spec_round, spec_simulations, testonly, tags, visibility, **kwargs)

# What the symmetry check's pool and readings take (`symmetry_inputs`): a
# block's, or a test's fixture's (`_PLANNED_ATTRS`).
SYMMETRY_ATTRS = dict(_PLANNED_ATTRS, **{
    # The layout's `name_<pdk>_extraction`, whose LedareExtractionInfo gives
    # the extraction's typed result; none of a fixture, which gives its own
    # netlist's text.
    "extraction": attr.label(providers = [LedareExtractionInfo]),
})

# The symmetry check's calibration's stages, of a fixture
# (ledare/signoff/measure/symmetry_plan.rs); a block's are its provider's
# (`symmetry_simulations`, ledare.bzl's `_SYMMETRY_STAGES`).
_CALIBRATION_SCHEDULE = simulation_schedule(stages = 3)

def symmetry_inputs(ctx):
    """What the symmetry check's planner and readings' program are given.

    The layout must be the block's, and the extraction the layout's; a
    fixture (`fixture`) gives its own netlist and what it takes of the
    estimates, and takes no `extraction` nor `max_conditions`.

    Args:
      ctx: The rule's context, with `SYMMETRY_ATTRS`.

    Returns:
      A struct of `args`, the arguments that name what the programs plan and
      read: the block and the layout's process; `files`, a list of (flag,
      File) pairs: the PDK's files (`signoff_pdk_files`), the netlist
      extracted from the layout, the extraction's typed result
      (`--extraction`), a block's or a fixture's, the block's files
      (`signoff_block_files`), the estimates (`--estimate`) and the
      block's extraction's file of what it takes of them there
      (`--taken-estimates`), the names and the figures alone, which its
      groups of resistors and capacitors' units deal; `schedule`, the
      symmetry test's; and `pdk_info`, the process's `PdkInfo`.
    """
    planned = _planned_of(ctx)
    fixture = planned.fixture
    if fixture:
        if ctx.attr.extraction:
            fail("%s: a fixture gives its own extracted netlist, not `extraction`" % ctx.label)
        if planned.args:
            fail("%s: the symmetry check's planner plans every condition, so max_conditions is none of its" % ctx.label)
        if not (fixture.extraction and fixture.taken_estimates):
            fail("%s: %s is a fixture of no symmetry check, without an extraction" % (ctx.label, ctx.attr.fixture.label))
        extracted = ("--extraction", fixture.extraction)
        taken = fixture.taken_estimates
        schedule = _CALIBRATION_SCHEDULE
    else:
        if not ctx.attr.extraction:
            fail("%s: a block's symmetry check reads its layout's `extraction`" % ctx.label)
        extracted = ("--extraction", extraction_result(ctx.label, planned.layout, ctx.attr.extraction[LedareExtractionInfo]))
        taken = planned.info.estimates[planned.pdk]["mismatch"]
        schedule = planned.info.symmetry_simulations
    pdk_info = planned.pdk_info
    mismatch_estimates = [
        e.file
        for e in sorted(pdk_info.estimates, key = lambda e: e.name)
        if e.fills == "mismatch"
    ]
    return struct(
        args = [
            "--block=" + planned.block,
            "--pdk=" + planned.pdk,
        ],
        files = signoff_pdk_files(pdk_info) + [extracted] +
                planned.files + [
            ("--estimate", found)
            for found in mismatch_estimates
        ] + [("--taken-estimates", taken)],
        pdk_info = pdk_info,
        schedule = schedule,
    )

def _symmetry_simulations_impl(ctx):
    given = symmetry_inputs(ctx)
    return _pool(
        ctx,
        runner = ctx.attr._planner[DefaultInfo].files_to_run,
        args = given.args,
        files = given.files,
        schedule = given.schedule,
        of = "the symmetry test",
        pdk_info = given.pdk_info,
    )

# What the symmetry check's pool's rounds take.
_SYMMETRY_POOL_ATTRS = dict(POOL_ATTRS, **dict(SYMMETRY_ATTRS, **{
    # The planner: the symmetry test's, a program apart from its
    # report's, ledare/signoff/symmetry/plan_rust.rs.
    "_planner": attr.label(
        default = "//ledare/signoff/symmetry:plan_rust",
        executable = True,
        cfg = "exec",
    ),
}))

# A round of the symmetry test's pool but the last.
_symmetry_round = rule(
    implementation = _symmetry_simulations_impl,
    cfg = sessions_reset,
    attrs = dict(_SYMMETRY_POOL_ATTRS, **_PLANNING_ATTRS),
)

# The simulations of the symmetry test of `block`'s `layout`: the
# calibration of the drops at the typical DC state that the block's spec
# declares, and of the passive units of its groups of resistors and
# capacitors, planned on the layout's process from the block's parameters,
# its spec of data's hooks and its requirements there, with the symmetry
# test's schedule, all of which it reads from the block's LedareBlockInfo,
# and from the layout's circuit, which it reads from the layout's
# LedareLayoutInfo, and its extraction's netlist, from the extraction's
# LedareExtractionInfo, which must be of the layout. Its planner is one
# program for every block and PDK, which the action gives the PDK's
# descriptor, its estimates of a mismatch and the coefficients of its
# estimates of each finger's stress, so that it carries none of the
# block's code (proposals/done/measurement_api.md, step 7). The pool's own
# target is its last round, after a round of each stage (`symmetry_pool`).
symmetry_simulations = rule(
    implementation = _symmetry_simulations_impl,
    attrs = dict(_SYMMETRY_POOL_ATTRS, **_ROUND_ATTRS),
)

# The symmetry test's calibration's number of stages, of a block's and of a
# fixture's alike (ledare/signoff/measure/symmetry_plan.rs).
SYMMETRY_STAGES = _CALIBRATION_SCHEDULE.stages

def symmetry_pool(name, testonly = True, tags = [], visibility = None, **kwargs):
    """The symmetry test's pool, `name`, and its rounds.

    Args:
      name: The pool's name.
      testonly: Its targets' `testonly`.
      tags: The pool's own target's tags.
      visibility: The pool's own target's visibility.
      **kwargs: The attributes of `symmetry_simulations`.
    """
    _pool_targets(name, SYMMETRY_STAGES, _symmetry_round, symmetry_simulations, testonly, tags, visibility, **kwargs)

def listed_pool(pdk_info, kind):
    """The `PdkPoolInfo` of the layout pool of `kind` that `pdk_info` lists, or None.

    Its entry names what the pool's rounds run and read: its planner, the
    readings' program of the electromigration pool, and its figures
    (`ledare_pool` in ledare/pdk_checks.bzl), the toolbox's, which no
    framework default replaces (proposals/pdk_packages.md, "Step 2's toolbox
    split", 2.13).

    Args:
      pdk_info: The process's `PdkInfo` provider.
      kind: The toolbox pool kind, `"electromigration"` or `"channel"`.

    Returns:
      The pool's `PdkPoolInfo`, or None where the PDK lists no pool of `kind`.
    """
    for pool in pdk_info.pools:
        if pool.kind == kind:
            return pool
    return None

def pool_figures(label, pool):
    """The one answers file that `pool`'s entry gives as its `figures`.

    What the toolbox's planners and the readings' program read as the PDK's
    answers file of the pools' programs where no block compiles its own (a
    test's fixture).

    Args:
      label: The label of the rule's target, which the error names.
      pool: The `PdkPoolInfo` of the pool's entry.

    Returns:
      The File; fails where the entry gives other than one `.binpb` file.
    """
    found = pool.figures.to_list()
    if len(found) != 1 or not found[0].basename.endswith(".binpb"):
        fail("%s: the %s pool's entry %s gives %d figures (%s), but its programs read one answers file, a .binpb" % (
            label,
            pool.kind,
            pool.label,
            len(found),
            ", ".join([f.short_path for f in found]),
        ))
    return found[0]

def _unlisted_layout_pool(ctx, schedule, of):
    """Empty providers with no actions for a layout pool that the PDK does not list.

    Keeps the same stage-count and predecessor checks as `_round_of` while
    declaring no actions and returning empty providers so downstream targets
    (`_stage_results`, `sessions_solve`, later rounds, and `_pool_readings`)
    analyse cleanly and create zero actions.
    """
    stages = ctx.attr.stages
    if stages != schedule.stages:
        fail("%s: its pool's rounds are declared for %d stages, but %s has %d" % (ctx.label, stages, of, schedule.stages))
    stage = getattr(ctx.attr, "stage", stages)
    if stage < 0 or stage > stages:
        fail("%s: stage %d of a pool of %d stages" % (ctx.label, stage, stages))
    if (not ctx.attr.previous) != (stage == 0) or (not ctx.attr.solved) != (stage == 0):
        fail("%s: a pool's first round has no `previous` and no `solved`, and each later one both" % ctx.label)
    if ctx.attr.previous:
        before = ctx.attr.previous[_RoundInfo]
        if before.stage != stage - 1:
            fail("%s: its round before, %s, is of stage %d, not %d" % (ctx.label, ctx.attr.previous.label, before.stage, stage - 1))
    if stage == stages:
        return [
            DefaultInfo(files = depset()),
            OutputGroupInfo(gate_artifacts = depset()),
            SimulationsInfo(
                listed = False,
                manifest = None,
                results = [],
                mismatch_results = [],
            ),
        ]
    return [
        DefaultInfo(files = depset()),
        _RoundInfo(
            stage = stage,
            merged = None,
            manifests = [],
            request_dirs = [],
            mismatch_request_dirs = [],
            results = [],
            mismatch_results = [],
            stale = [],
            runner = None,
        ),
        _SessionsInfo(
            kernel = None,
            label = "",
            models = None,
            mismatch_models = None,
            plots = None,
            requests = None,
            mismatch_requests = None,
        ),
    ]

# The electromigration check's stages: at a DC state, the operating point,
# then each device held at its terminals' voltages; over an activity's
# period, its transient alone, in the first (`Measure::max_stages` in
# ledare/toolbox/signoff/pools/layout_pool.rs).
_ELECTROMIGRATION_SCHEDULE = simulation_schedule(stages = 2)

def _electromigration_simulations_impl(ctx):
    return _layout_pool(ctx, _ELECTROMIGRATION_SCHEDULE, "--answers", "the electromigration check", "electromigration")

def _layout_pool(ctx, schedule, answers_flag, of, kind):
    """A round of a pool that a check of a layout plans, from its circuit.

    Reads `PdkInfo.pools`; where the PDK lists no pool of `kind`, declares no
    actions and returns empty providers (`_unlisted_layout_pool`).

    Args:
      ctx: The rule's context, with `_LAYOUT_POOL_ATTRS`. The planner is the
        PDK's pool entry's (`PdkPoolInfo.planner`), the toolbox's, one for
        every block and PDK.
      schedule: A `simulation_schedule(...)` struct.
      answers_flag: The planner's flag of `answers`.
      of: Whose schedule it is (`_round_of`).
      kind: Toolbox pool kind in `PdkInfo.pools` (`"electromigration"` or
        `"channel"`).

    Returns:
      The round's providers.
    """
    planned = _planned_of(ctx)
    pool = listed_pool(planned.pdk_info, kind)
    if not pool:
        return _unlisted_layout_pool(ctx, schedule, of)

    # A block without a spec declares no DC state or activity and has no
    # requirements: its pool plans nothing. A spec of data's hooks' file is
    # an input of each planning action, whose hooks the planner builds with
    # the runner's crate `spec_fixtures` (ledare/signoff/measure/hooks.rs).
    if ctx.attr.answers:
        answers_files = ctx.attr.answers[DefaultInfo].files.to_list()
        if len(answers_files) != 1:
            fail("%s: `answers` must produce one .binpb file, got %d" % (ctx.label, len(answers_files)))
        if not answers_files[0].basename.endswith(".binpb"):
            fail("%s: `answers` must produce a .binpb file, got %s" % (ctx.label, answers_files[0].basename))
        answers_file = answers_files[0]
    else:
        answers_file = pool_figures(ctx.label, pool)
    return _pool(
        ctx,
        runner = pool.planner,
        args = [
            "--pdk=" + planned.pdk,
            "--block=" + planned.block,
        ] + planned.args,
        # The PDK's files and the block's, and the PDK's electromigration
        # limits filled from Ledare's estimates, as the block takes those
        # that the planning reads, a column of the limits above the PDK's
        # hottest, which changes which temperatures they cover
        # (ledare/pool_answers.bzl).
        files = signoff_pdk_files(planned.pdk_info) + planned.files + [
            (answers_flag, answers_file),
        ],
        schedule = schedule,
        of = of,
        pdk_info = planned.pdk_info,
    )

# What both pools that a check of a layout plans have (`_layout_pool`): a
# block's, or a test's fixture's (`_PLANNED_ATTRS`). The planner is the PDK's
# pool entry's (`listed_pool`).
_LAYOUT_POOL_ATTRS = dict(POOL_ATTRS, **dict(_PLANNED_ATTRS, **{
    # The PDK's answers file of the pool's programs, the block's own,
    # compiled from what it takes of the estimates that the planning reads
    # (`_planned_answers` in ledare/ledare.bzl); when omitted (as for a
    # fixture), the pool entry's figures (`pool_figures`). Uses
    # `allow_files = True` so both a direct source `.binpb` file and an empty
    # `_planned_answers` target (when no layout pool is listed) analyse
    # cleanly; the listed path enforces exactly one `.binpb` file.
    "answers": attr.label(allow_files = True),
    # The block's `name_<pdk>_schematic_circuit`, in the place of `layout`,
    # of a sweep's variant that draws no layout (`ledare_sweep`'s
    # `layout = False`): the pool is planned from the circuit, which is
    # the schematic's either way (`drawn_or_circuit`).
    "circuit": attr.label(providers = [LedareCircuitInfo]),
}))

# A round of the electromigration test's pool but the last.
_electromigration_round = rule(
    implementation = _electromigration_simulations_impl,
    cfg = sessions_reset,
    attrs = dict(_LAYOUT_POOL_ATTRS, **_PLANNING_ATTRS),
)

# The simulations of the electromigration test of `block`'s `layout`: the
# devices' currents at each DC state and over each activity's period that
# the block's spec declares, at the junction temperature and each supply
# that its use states and every MOSFET corner with every passive corner, a
# bench of each a condition, planned by the check's planner on the layout's
# process from the block's parameters and requirements there, which it
# reads from the block's LedareBlockInfo, and from the layout's circuit,
# which it reads from the layout's LedareLayoutInfo: the currents are the
# circuit's and the use's, not the drawn cells', so a layout that draws the
# same circuit otherwise simulates nothing again. It plans none where the
# check simulates nothing (a block whose spec declares no DC state and no
# activity) or fails before simulating (a PDK without limits, a use that
# states no lifetime). The pool's own target is its last round
# (`electromigration_pool`).
electromigration_simulations = rule(
    implementation = _electromigration_simulations_impl,
    attrs = dict(_LAYOUT_POOL_ATTRS, **_ROUND_ATTRS),
)

# The number of the electromigration check's pool's stages.
ELECTROMIGRATION_STAGES = _ELECTROMIGRATION_SCHEDULE.stages

def electromigration_pool(name, testonly = True, tags = [], visibility = None, **kwargs):
    """The electromigration test's pool, `name`, and its rounds.

    Args:
      name: The pool's name.
      testonly: Its targets' `testonly`.
      tags: The pool's own target's tags.
      visibility: The pool's own target's visibility.
      **kwargs: The attributes of `electromigration_simulations`.
    """
    _pool_targets(name, _ELECTROMIGRATION_SCHEDULE.stages, _electromigration_round, electromigration_simulations, testonly, tags, visibility, **kwargs)

# The hot carrier check's stage: over an activity's period, its transient
# alone (`Measure::Channels` in ledare/toolbox/signoff/pools/layout_pool.rs).
_CHANNEL_SCHEDULE = simulation_schedule(stages = 1)

def _channel_simulations_impl(ctx):
    return _layout_pool(ctx, _CHANNEL_SCHEDULE, "--pool-answers", "the hot carrier check", "channel")

# A round of the hot carrier test's pool but the last.
_channel_round = rule(
    implementation = _channel_simulations_impl,
    cfg = sessions_reset,
    attrs = dict(_LAYOUT_POOL_ATTRS, **_PLANNING_ATTRS),
)

# The simulations of the hot carrier test of `block`'s `layout`: each
# MOSFET's channel current over each activity's period, at every condition
# of the electromigration check's pool, a transient that saves every
# device's currents too, so that no request of that pool changes, planned
# by the check's planner as `electromigration_simulations` plans its own.
# The pool's own target is its last round (`channel_pool`).
channel_simulations = rule(
    implementation = _channel_simulations_impl,
    attrs = dict(_LAYOUT_POOL_ATTRS, **_ROUND_ATTRS),
)

# The number of the hot carrier check's pool's stages.
CHANNEL_STAGES = _CHANNEL_SCHEDULE.stages

def channel_pool(name, testonly = True, tags = [], visibility = None, **kwargs):
    """The hot carrier test's pool, `name`, and its rounds.

    Args:
      name: The pool's name.
      testonly: Its targets' `testonly`.
      tags: The pool's own target's tags.
      visibility: The pool's own target's visibility.
      **kwargs: The attributes of `channel_simulations`.
    """
    _pool_targets(name, _CHANNEL_SCHEDULE.stages, _channel_round, channel_simulations, testonly, tags, visibility, **kwargs)

def _sharing_round_impl(ctx):
    requests = ctx.actions.declare_directory("%s/requests_%d" % (ctx.attr.pool, ctx.attr.stage))
    dealt = ctx.actions.declare_directory("%s/mismatch_requests_%d" % (ctx.attr.pool, ctx.attr.stage))
    plots = ctx.actions.declare_directory("%s/plots_%d" % (ctx.attr.pool, ctx.attr.stage))
    args = ctx.actions.args()
    args.add("--write-requests")
    args.add_all([requests, dealt, plots], expand_directories = False)
    args.add_all(ctx.attr.contents)

    # Each request, named by its digest, and one plot of each, marked as
    # the merge marks a session's plots.
    ctx.actions.run(
        executable = ctx.executable.kernel,
        arguments = [args],
        inputs = ctx.files.after,
        outputs = [requests, dealt, plots],
        mnemonic = "LedareSharingRound",
        progress_message = "Planning %{label}",
    )
    return [
        DefaultInfo(files = depset([requests])),
        _SessionsInfo(
            kernel = ctx.attr.kernel[DefaultInfo].files_to_run,
            label = "%s, stage %d" % (ctx.label.same_package_label(ctx.attr.pool), ctx.attr.stage),
            models = ctx.file.models,
            mismatch_models = ctx.file.models,
            plots = plots,
            requests = requests,
            mismatch_requests = dealt,
        ),
    ]

# A round of a pool of the solver target's sharing test (`sharing_pool`):
# its requests, each content of `contents` in a file named by its SHA-256,
# planned after `after`, the stages before's results, solved by
# `kernel` with `models`.
_sharing_round = rule(
    implementation = _sharing_round_impl,
    cfg = sessions_reset,
    attrs = {
        "after": attr.label_list(),
        "contents": attr.string_list(),
        "kernel": attr.label(mandatory = True, executable = True, cfg = "exec", allow_single_file = True),
        "models": attr.label(mandatory = True, allow_single_file = True),
        "pool": attr.string(mandatory = True),
        "stage": attr.int(mandatory = True),
    },
)

def sharing_pool(name, contents, kernel, models):
    """A pool of the solver target's sharing test, of a stage a list of `contents`.

    Each stage's round, `<name>_plan_<stage>`, writes its list's contents as
    requests, after the stage before's results, and its results,
    `<name>_results_<stage>`, are the solver target's, as a pool's, in the
    configuration that names the round, solved by `kernel`, a stand-in for
    the kernel, with `models` (ledare/sim/sessions/sharing_test).

    Args:
      name: The pool's name.
      contents: Each stage's requests' contents, a list of strings.
      kernel: The stand-in for the kernel, an executable file.
      models: A file that stands for the models.
    """
    for stage, given in enumerate(contents):
        _sharing_round(
            name = "%s_plan_%d" % (name, stage),
            after = [":%s_results_%d" % (name, stage - 1)] if stage else [],
            contents = given,
            kernel = kernel,
            models = models,
            pool = name,
            stage = stage,
            testonly = True,
            tags = ["manual"],
        )
        _stage_results(
            name = "%s_results_%d" % (name, stage),
            pool = name,
            round = ":%s_plan_%d" % (name, stage),
            stage = stage,
            testonly = True,
            tags = ["manual"],
        )

def _sharing_results_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    args = ctx.actions.args()
    args.add(out)
    results = []
    for name, target in ctx.attr.results.items():
        found = target[_StageResultsInfo].results
        args.add(name)
        args.add_all([found], expand_directories = False)
        results.append(found)
    ctx.actions.run_shell(
        command = 'out=$1; shift; : > "$out"; while [ $# -gt 0 ]; do for f in "$2"/*/*; do [ -e "$f" ] || continue; printf "== %s %s\\n" "$1" "${f#"$2"/}" >> "$out"; cat "$f" >> "$out"; done; shift 2; done',
        arguments = [args],
        inputs = results,
        outputs = [out],
        mnemonic = "LedareSharingResults",
        progress_message = "Listing %{label}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# Every file of every session of each stage's results of `results`, {name:
# a pool's `<pool>_results_<stage>`}, after a line `== <name>
# <digest>/<file>`, in one file:
# a test can't take them as runfiles, as each stage's directory has the
# same path in the configuration that names its round.
sharing_results = rule(
    implementation = _sharing_results_impl,
    attrs = {"results": attr.string_keyed_label_dict(providers = [_StageResultsInfo])},
)
