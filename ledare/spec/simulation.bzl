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

load("//ledare:block_info.bzl", "LedareBlockInfo", "LedareBlockUnderTestFilesInfo", "check_process", "effective_child_block_under_test_files", "hierarchy", "splices")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:pdk.bzl", "PdkInfo")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")
load("//ledare/layout:layout.bzl", "LedareCircuitInfo", "LedareExtractionInfo", "LedareLayoutInfo", "extraction_result", "layout_process")
load("//ledare/sim/sessions:sessions.bzl", "sessions_reset", "to_round")
load("//ledare/spec/stale_results:stale_results.bzl", "STALE_RESULTS_ATTR", "STALE_RESULTS_EXEC_GROUPS", "stale_results_removed")

visibility(INTERNAL)

SimulationsInfo = provider(
    doc = """A pool's simulations, as the test that reads them names them,
from its own target, its last round.""",
    fields = {
        "compiled": """Each stage's index, what the PDK's compile program
made of the stage's simulations (`ledare.sim.Compiled`), a list of Files in
the order of the stages, by which a reader finds each simulation's member,
its session and the files that it reads (`--<kind>-compiled`); empty for an
unlisted layout pool.""",
        "entries": """Of the electromigration check's pool, the File that
its first round published of its activities' entries, `<pool>/entries.binpb`
(`ledare.ElectromigrationEntries`, ledare/signoff/electromigration/
entries.proto): which conditions each stored entry stands for, and each
path's vector, which every later round carries, a copied one too, so that a
reader finds a row's plot and its columns without the planner's code
(proposals/done/looks.md, step 7); None of every other pool, and of one that its
PDK does not list.""",
        "listed": """Whether the pool is active for its PDK: True for spec,
symmetry, and listed layout pools; False for a layout pool that the PDK does
not list (which declares zero actions and produces no stage manifests).""",
        "manifest": """The File of the last planning round's plan, which
binds every result to its measurement and names each invocation's stages'
simulations (`PreparedInvocation.history`; the readers'
`--<kind>-manifest`), or None for a layout pool that the PDK does not list.""",
        "results": """The directories of the results of each stage's
sessions, by set: a list of `struct(set, directories)`, the sets in the
simulator's order, each set's directories in the order of the stages (the
readers' `--<kind>-results=<set>=<directory>`), each session's directory
named by its request's digest, as the index names it; empty for an unlisted
layout pool.""",
        "simulations": """Each stage's simulations, the file that its
planning wrote (`ledare.sim.StageSimulations`), a list of Files in the order
of the stages, of which a reader takes each simulation's fixture, condition
and analyses (`--<kind>-simulations`); empty for an unlisted layout pool.""",
    },
)

def result_directories(results):
    """The directories of `results` as a reader is given them, in order.

    Args:
      results: A pool's results by set (`SimulationsInfo.results`).

    Returns:
      A list of (set, File) pairs: each set's directories in the order of the
      stages, the sets in the simulator's order, which is the order of the
      positions that a reading's `Stored` entry names (readings.proto).
    """
    return [(found.set, directory) for found in results for directory in found.directories]

def declared_sets(*results):
    """The sets that the simulator declares, as a reader is given them.

    Args:
      *results: Pools' results by set (`SimulationsInfo.results`), each
        every set's in the simulator's order.

    Returns:
      The readers' `--model-set=<set>` of each set, once, in the simulator's
      order, by which a reader refuses a directory of a set that the
      simulator doesn't declare.
    """
    names = []
    for found in [found for given in results for found in given]:
        if found.set not in names:
            names.append(found.set)
    return ["--model-set=" + name for name in names]

RunnerPoolInfo = provider(
    doc = """What a spec check of data's pool gives its reports, beside its
SimulationsInfo: its block under test and each call's extraction.""",
    fields = {
        "advances": """Each later round's advances of a search's last stage,
a dict of each type's File of binary `Requests` by its name, in the rounds'
order, from round 1, whose results name their plots in the pool's results
(`framework_tests/private`'s requests' test reads them).""",
        "block_under_test": """The File of the block under test, a binary
`BlockUnderTest` (ledare/spec/dut), written by
`//ledare/spec/dut:block_under_test` (or a custom `dut` program).""",
        "declarations": """The File of the declarations of the parts of the
block's schematic (`LedareCircuitInfo.declarations`), or None.""",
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
binary `CompileInputs` by its name, holding the full fixtures, per-call
conditions and the block's choices of its simulator's estimates, which the
runner's planning, its decoder and the spec view read.""",
        "plans": """Each simulated stage's plan files (list of lists of Files,
indexed by 0-based stage), the types' programs' plans, which a spec view's
show calls read.""",
        "tests": """The tests that the pool planned alone, each as a report
names it, `test_<name>`, which its reports report alone (the runner's
`--test`), or none of a pool of every test.""",
        "unspliced_block_under_test": """The File of the block under test
as its parents take it (`_block_under_test_files` in ledare/ledare.bzl), before
its own `pex` or `pex_overrides` change it: of a check after layout, of the full
extraction, and of one before it, of its schematic alone, which reads no
extraction of a block below it and so draws none; `block_under_test` where
neither changes it.
A look's check reads it (ledare/look.bzl), so that it draws nothing.""",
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
    """A block's layout, or of a target without one its circuit, and its process.

    A rule that reads the circuit that a block's layout drew reads, of a
    target without a layout (a block without one, or a variant or a sweep's
    variant with `layout = False`),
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
        fail("%s: give the block's `layout`, or of a target without one its `circuit`, one of them" % label)
    drawn = layout[LedareLayoutInfo] if layout else circuit[LedareCircuitInfo]
    return struct(
        drawn = drawn,
        cells = drawn.cells if layout else None,
        pdk = layout_process(label, info, drawn),
    )

def _planned_of(ctx):
    """What a sign-off pool's rule plans, its block's or its fixture's.

    Exactly one of `block` with `layout`, a block's, `block` with
    `circuit`, where the rule has one, the circuit of a target without a
    layout, and `fixture`, a test's fixture's
    (`SignoffFixtureInfo`), is given; `max_conditions`, a fixture's alone.

    Args:
      ctx: The rule's context, with `block`, `layout`, `fixture` and
        `max_conditions`, and maybe `circuit`.

    Returns:
      A struct of `block`, the target that the programs name, `pdk`, its
      process, `files`, the (flag, File) pairs of what they are given of it
      (`signoff_block_files`), `args`, the planner's arguments that bound
      it (`--max-conditions` of a fixture that sets it, or `--circuit-only`
      of a target without a layout planned from `circuit`), and, of a block,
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
        args = ["--circuit-only"] if circuit else [],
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

def defers_layout(cells):
    """Whether a spec check leaves out the tests that need the drawn layout.

    It does where the check reads no layout's cells (`spec_cells`): a check
    before layout, whose planning and reports the runner gives
    `--defer-layout`, which leaves those tests Unchecked, for the check
    after layout to judge where the target has a layout, and of a target
    without one, a block without a layout or a variant with
    `layout = False`, unchecked, as no check of it draws a layout; the
    readers that know the target's checks say which.

    Args:
      cells: What `spec_cells` gave.

    Returns:
      Whether it does.
    """
    return not cells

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
      layout: The layout's LedareLayoutInfo, or of a target without a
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
      A list of (flag, File) pairs: its descriptor (`--descriptor`) and what
      Ledare's planning reads of its simulator (`--facts`,
      `PdkInfo.simulator.facts`), where the PDK names a simulator. The
      coefficients of its estimates of each finger's stress go to its compile
      program alone (`_compiled_stage`), whose sessions' records hold what
      their read-backs found.
    """
    facts = [("--facts", pdk_info.simulator.facts)] if pdk_info.simulator else []
    return [("--descriptor", pdk_info.descriptor)] + facts

def pool_reading_files(found, kind = "simulation"):
    """What a reader of a sign-off pool is given of it, and the Files.

    Every reader is given every set's directories
    (proposals/done/pdk_packages.md, "The map of model sets").

    Args:
      found: The pool's SimulationsInfo.
      kind: The flags' kind, `simulation` by default.

    Returns:
      A struct of `args` and `files` (`file_arguments`), in order: its last
      stage's plan (`--<kind>-manifest`); each stage's index
      (`--<kind>-compiled`) and simulations (`--<kind>-simulations`), in the
      stages' order; and each set's results directories
      (`--<kind>-results=<set>=<directory>`, `result_directories`).
    """
    given = file_arguments(
        [("--%s-manifest" % kind, found.manifest)] +
        [("--%s-compiled" % kind, index) for index in found.compiled] +
        [("--%s-simulations" % kind, simulations) for simulations in found.simulations],
    )
    named = result_directories(found.results)
    return struct(
        args = given.args + ["--%s-results=%s=%s" % (kind, name, directory.path) for name, directory in named],
        files = given.files + [directory for _, directory in named],
    )

def pool_files(found):
    """What the runner's reader of a pool's last plan is given of it.

    Args:
      found: The pool's SimulationsInfo.

    Returns:
      A struct of `args` and `files`, in order: each stage's index
      (`--compiled`) and simulations (`--simulations`), in the stages' order,
      and each set's results directories (`--results=<set>=<directory>`,
      `result_directories`); the plan is the reader's own flag. And
      `results`, the directories as (set, directory) pairs in that order,
      which the programs that answer the reader's calls read
      (`answered_calls`).
    """
    named = result_directories(found.results)
    return struct(
        args = ["--compiled=" + index.path for index in found.compiled] +
               ["--simulations=" + simulations.path for simulations in found.simulations] +
               ["--results=%s=%s" % (name, directory.path) for name, directory in named],
        files = found.compiled + found.simulations + [directory for _, directory in named],
        results = named,
    )

def resolved_readings_action(ctx, resolver, stored, resolved, simulations, hot_carriers = False):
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
      hot_carriers: Whether the file is the hot carrier check's.
    """
    named = [("--simulation-results", name, found) for name, found in result_directories(simulations.results)]
    single_cpu_action(
        ctx,
        runner = resolver,
        args = [
                   "--readings=" + stored.path,
                   "--resolved=" + resolved.path,
               ] + (["--hot-carriers"] if hot_carriers else []) + ["%s=%s=%s" % (flag, name, found.path) for flag, name, found in named] +
               declared_sets(simulations.results),
        inputs = [stored] + [found for _, _, found in named],
        outputs = [resolved],
        mnemonic = "LedareResolvedReadings",
        progress_message = "Holding the periods of %{label} whole",
    )

def pool_readings_arguments(block, pdk, files, simulations, readings, extra = None):
    """The arguments and inputs of a pool's readings' action.

    What the readings' program (//ledare/toolbox/signoff:pool_readings) is
    given, of a block's pool (`_pool_readings` in ledare/ledare.bzl) and of
    a test's fixture's (ledare/signoff/fixture_pools.bzl) alike, so that the
    two can't drift apart.

    Args:
      block: The target that the program names, `--block`.
      pdk: The process, `--pdk`.
      files: (flag, File) pairs of what the pool was planned of, by which
        the program binds it (`PoolIdentity`): the PDK's files, the
        block's or the fixture's, a parent's declarations, the pool's
        answers.
      simulations: The electromigration check's pool's SimulationsInfo.
      readings: The File of each check's readings, by check, in order.
      extra: A struct of further `args` and their `files`, after `files`':
        a parent's children (`--child`), or a fixture's
        `--max-conditions`; or None.

    Returns:
      A struct of `args`, the program's arguments, and `inputs`, its Files.
    """
    given = file_arguments(files)
    pool = pool_reading_files(simulations)
    extra_args = extra.args if extra else []
    extra_files = extra.files if extra else []
    return struct(
        args = [
            "--block=" + block,
            "--pdk=" + pdk,
        ] + given.args + extra_args + pool.args + [
            "--readings=%s=%s" % (check, found.path)
            for check, found in readings.items()
        ],
        inputs = given.files + extra_files + pool.files,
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
All artifact fields are None or empty for a layout pool that the PDK does not
list.""",
    fields = {
        "label": "The pool and the stage, as the solver's progress names them, or empty string for an unlisted layout pool.",
        "plots": """The directory of the markers of every session's plots,
`<session>/<file>.arrow`, of every set, which the PDK's compile program
writes (`LedareCompile`), and by which the solver's template declares each
plot's file, or None for an unlisted layout pool.""",
        "sets": """The round's requests by the simulator's sets of models, a
list of `struct(name, models, requests)`, in the simulator's order: the set's
name, the File of its models, and the directory of the requests of the
sessions that simulate with them (`<pool>/<set>_requests_<stage>`); empty for
an unlisted layout pool.""",
        "solve": """The solve program's FilesToRunProvider (the PDK
simulator's, `PdkInfo.simulator.solve`), of the build's exec configuration,
or None for an unlisted layout pool.""",
    },
)

# Exposed for analysis tests in `//ledare/tests/...` to inspect a pool round's
# solve executable and model sets without exposing `_SessionsInfo` publicly.
sessions_info_for_tests = _SessionsInfo

_SolvedInfo = provider(
    doc = "The solver target's linked requests and results of a round's sessions, by set, or empty for an unlisted layout pool.",
    fields = {
        "sets": """A list of `struct(set, requests, results)`, in the
simulator's order: the set's name; the solver target's link to its requests'
directory, `solve/<set>_requests`, which its template and the removal of
stale results both read; and the directory of their results,
`solve/<set>_results`.""",
    },
)

# What the PDK's compile program names a session's request and a plot's
# marker by, which the template holds before it makes a path of either: a
# request `<64 lower-case hexadecimal digits>.binpb`, directly in its set's
# directory; a marker `<session>/<name>.arrow`, `<name>` one component, the
# session's own directory directly in the markers' (proposals/done/pdk_packages.md,
# "The solver's contract").
_HEX = "0123456789abcdef"

def _request_session(round, name):
    """The session that a request names, and the problem of a name of another form.

    Args:
      round: The pool and the stage, as the solver names them.
      name: The request's name in its set's directory.

    Returns:
      A pair: the session, or None; and the problem, or None.
    """
    session = name.removesuffix(".binpb")
    if session == name or len(session) != 64 or [c for c in session.elems() if c not in _HEX]:
        return None, "%s: the request %s isn't named <64 lower-case hexadecimal digits>.binpb, directly in its set's directory" % (round, name)
    return session, None

def round_sessions(round, requests, markers):
    """The round's sessions by set and each session's plots, all checked.

    They are checked across every set before the template declares any solve.

    Args:
      round: The pool and the stage, as the solver names them.
      requests: A list of `(set, names)`, in the simulator's order: each set's
        requests' names in its directory.
      markers: The compile program's markers' names in the markers'
        directory, `<session>/<name>.arrow`.

    Returns:
      `struct(problem, sessions, plots)`: the first problem, or None; a list
      of `(set, [(index, session)])`, each request's position in `names` and
      its session; and each session's plots' files, sorted, by session. A
      request isn't `<64 lower-case hexadecimal digits>.binpb`, a marker isn't
      `<session>/<name>.arrow` with `<name>` one component, two of a session's
      differ only in the case of ASCII letters, or a marker names a session
      that no set's requests hold (proposals/done/pdk_packages.md, "The solver's
      contract").
    """
    sessions = []
    held = {}
    for set, names in requests:
        found = []
        for index, name in enumerate(names):
            session, problem = _request_session(round, name)
            if problem != None:
                return struct(problem = problem, sessions = [], plots = {})
            found.append((index, session))
            held[session] = True
        sessions.append((set, found))
    plots = {}
    for name in markers:
        parts = name.split("/")
        if len(parts) != 2 or not parts[0] or not parts[1].endswith(".arrow") or parts[1] == ".arrow" or parts[1] in (".", ".."):
            return struct(problem = "%s: the plot's marker %s isn't <session>/<name>.arrow" % (round, name), sessions = [], plots = {})
        if parts[0] not in held:
            return struct(problem = "%s: the plot's marker %s names a session that no set's requests hold" % (round, name), sessions = [], plots = {})
        plots.setdefault(parts[0], []).append(parts[1])
    for session, files in plots.items():
        folded = {}
        for file in files:
            other = folded.get(file.lower())
            if other != None:
                return struct(problem = "%s: the plots %s and %s of session %s differ only in case" % (round, other, file, session), sessions = [], plots = {})
            folded[file.lower()] = file
    return struct(problem = None, sessions = sessions, plots = {session: sorted(files) for session, files in plots.items()})

# The prefixes of the solver template's directories and models of each set,
# `<prefix><set>`.
_REQUESTS = "requests_"
_RESULTS = "results_"
_MODELS = "models_"

# A solver action runs the PDK's solve program alone
# (ledare/toolbox/ngspice/docs/decisions.md, "A solver action runs the
# kernel alone, ..."): a change to anything in its key (the program's
# closure, which //ledare/toolbox/ngspice:kernel_closure_test pins) reruns
# every simulation. It gives the program no deadline. A session's result is a
# directory of its own, named by its request's name, of files that the
# template declares one by one, as Bazel 9.3.3's template has no
# `declare_subdirectory` (proposals/done/arrow_waveforms.md, "Results"): its
# protobuf, `<session>/session.binpb`, and of each plot that the compile
# program marked (`plots/<session>/<file>.arrow`) its Arrow file,
# `<session>/<file>.arrow`, in the markers' names' order. Each path is a File
# of its arguments, which path mapping maps; a spawn's inputs are its request
# and its set's models alone, not the markers or the other requests, so that
# a request that changes reruns its own action alone. One template expands
# every set's sessions, and checks every set's requests' and every marker's
# name before it declares any solve or makes a path of one
# (`round_sessions`), so that a malformed request of one set solves no
# session of another.
def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    round = additional_params["round"]
    names = sorted([key.removeprefix(_REQUESTS) for key in input_directories if key.startswith(_REQUESTS)])
    children = {name: input_directories[_REQUESTS + name].children for name in names}
    checked = round_sessions(
        round,
        [(name, [request.tree_relative_path for request in children[name]]) for name in names],
        [marker.tree_relative_path for marker in input_directories["plots"].children],
    )
    if checked.problem != None:
        fail(checked.problem)
    for name, sessions in checked.sessions:
        results = output_directories[_RESULTS + name]
        models = additional_inputs[_MODELS + name]
        for index, session in sessions:
            request = children[name][index]
            output = template_ctx.declare_file(session + "/session.binpb", directory = results)
            files = [
                template_ctx.declare_file("%s/%s" % (session, file), directory = results)
                for file in checked.plots.get(session, [])
            ]
            args = template_ctx.args()
            args.add(request, format = "--request=%s")
            args.add(output, format = "--output=%s")
            args.add_all(files, format_each = "--plot=%s")
            args.add_all([models], expand_directories = False, format_each = "--model-root=%s")
            template_ctx.run(
                executable = tools["solve"],
                inputs = [request, models],
                outputs = [output] + files,
                arguments = [args],
                progress_message = "Simulating %s: %s" % (round, request.basename),
            )

def _sessions_solve_impl(ctx):
    if _SessionsInfo not in ctx.attr.round:
        fail("%s solves a pool's round in the configuration that names it (`which`), which the pool's `<pool>_results_<stage>` enters: build a pool, not this target" % ctx.label)
    sessions = ctx.attr.round[_SessionsInfo]
    if sessions.solve == None:
        return [
            DefaultInfo(files = depset()),
            _SolvedInfo(sets = []),
        ]

    # The markers of the round's sessions' plots, of every set, linked as
    # the requests are, a directory that the compile program always writes.
    plots = ctx.actions.declare_directory(ctx.label.name + "/plots")
    ctx.actions.symlink(output = plots, target_file = sessions.plots)
    solved = []
    requests = {}
    results = {}
    models = {}
    for found in sessions.sets:
        # The round's requests under the solver target's own path, which
        # names no pool and no stage: a link, not a copy, as an action's
        # key holds its inputs' paths and contents, not where they came
        # from.
        linked = ctx.actions.declare_directory("%s/%s_requests" % (ctx.label.name, found.name))
        ctx.actions.symlink(output = linked, target_file = found.requests)
        result = ctx.actions.declare_directory("%s/%s_results" % (ctx.label.name, found.name))
        requests[_REQUESTS + found.name] = linked
        results[_RESULTS + found.name] = result
        models[_MODELS + found.name] = found.models
        solved.append(struct(set = found.name, requests = linked, results = result))
    inputs = {"plots": plots}
    inputs.update(requests)
    ctx.actions.map_directory(
        input_directories = inputs,
        output_directories = results,
        tools = {"solve": sessions.solve},
        additional_inputs = models,
        additional_params = {"round": sessions.label},
        env = SINGLE_CPU_ENV,
        resource_set = _resources,
        # Path mapping, where the build turns it on, for the solver
        # alone (project_template/.bazelrc).
        execution_requirements = {"supports-path-mapping": "1"},
        mnemonic = "LedareSimulate",
        implementation = _solve,
    )
    return [
        DefaultInfo(files = depset([found.results for found in solved])),
        _SolvedInfo(sets = solved),
    ]

# The solver target, //ledare/sim/sessions:solve: the sessions of the round
# that its configuration names (`round`, the label flag `which`), one solver
# action a session (`LedareSimulate`), the PDK's solve program with the
# round's copy of each set's models, under paths that name no pool and no
# stage, `<set>_requests` and `<set>_results` of each set, each session's
# result a directory of its files (`_solve`), which the markers in `plots`
# name.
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
round, or empty for a layout pool that the PDK does not list.""",
    fields = {
        "results": """The directories of the results of the stage's
sessions, by set: a list of `struct(set, directory)`, in the simulator's
order; empty for an unlisted layout pool.""",
        "stale": """The stamps of the removal of their stale results
(ledare/spec/stale_results), `<pool>/<set>_results_<stage>.stale_removed` of
each set, or empty for an unlisted layout pool.""",
    },
)

def _stage_results_impl(ctx):
    (solver,) = ctx.attr._solve
    solved = solver[_SolvedInfo]
    if not solved.sets:
        return [
            DefaultInfo(files = depset()),
            _StageResultsInfo(results = [], stale = []),
        ]

    # Read the solver target's links to the round's requests, the same
    # artifacts that its template reads, so that the two read one declared
    # artifact (stale_results.bzl says why).
    stale = stale_results_removed(
        ctx,
        [found.requests for found in solved.sets],
        [found.results for found in solved.sets],
        ["%s/%s_results_%d.stale_removed" % (ctx.attr.pool, found.set, ctx.attr.stage) for found in solved.sets],
    )
    return [
        DefaultInfo(files = depset([found.results for found in solved.sets])),
        _StageResultsInfo(
            results = [struct(set = found.set, directory = found.results) for found in solved.sets],
            stale = stale,
        ),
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
        "compiled": "Each round's index, to this one's (empty for an unlisted layout pool).",
        "entries": """The File that the pool's first round published of its
entries (`SimulationsInfo.entries`), or None.""",
        "markers": """Each round's directory of its sessions' plots' markers, to this
one's (empty for an unlisted layout pool).""",
        "plan": "The File of this round's plan, or None for an unlisted layout pool.",
        "plans": "Each round's plan, to this one's (empty for an unlisted layout pool).",
        "request_dirs": """Each round's directories of requests, to this one's,
each a list of `struct(set, directory)` (empty for an unlisted layout
pool).""",
        "results": """Each earlier stage's directories of results, each a
list of `struct(set, directory)` (empty for an unlisted layout pool).""",
        "runner": """Of a spec check's pool, what its later rounds read of
its first and its plans (`_runner_round`); None of a sign-off pool.""",
        "simulations": "Each round's simulations, to this one's (empty for an unlisted layout pool).",
        "stage": "The round's stage, from 0.",
        "stale": "The stamps of each earlier stage's removal of stale results (empty for an unlisted layout pool).",
        "state": """The File of the compile program's state after this round's
stage, which the next round's compile action reads (`--state`), or None for
an unlisted layout pool.""",
        "states": "Each round's compile program's state, to this one's (empty for an unlisted layout pool).",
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
      before's plan or None, `state`, the compile program's state after the
      round before's stage or None, `entries`, what the first round
      published of its entries or None, and the `_RoundInfo` fields of what
      the pool planned and solved before it.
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
            state = None,
            entries = None,
            plans = [],
            simulations = [],
            compiled = [],
            states = [],
            markers = [],
            request_dirs = [],
            results = [],
            stale = [],
            runner = None,
            **found
        )
    before = ctx.attr.previous[_RoundInfo]
    if before.stage != stage - 1:
        fail("%s: its round before, %s, is of stage %d, not %d" % (ctx.label, ctx.attr.previous.label, before.stage, stage - 1))
    solved = ctx.attr.solved[_StageResultsInfo]
    return struct(
        previous = before.plan,
        state = before.state,
        entries = before.entries,
        plans = before.plans,
        simulations = before.simulations,
        compiled = before.compiled,
        states = before.states,
        markers = before.markers,
        request_dirs = before.request_dirs,
        results = before.results + [solved.results],
        stale = before.stale + solved.stale,
        runner = before.runner,
        **found
    )

def by_set(stages):
    """A pool's results by set, of each stage's results by set.

    Args:
      stages: Each stage's directories of results, in order, each a list of
        `struct(set, directory)` in the simulator's order.

    Returns:
      A list of `struct(set, directories)`, in the simulator's order, each
      set's directories in the order of the stages (`SimulationsInfo.results`).
    """
    names = [found.set for found in stages[0]] if stages else []
    for stage in stages:
        if [found.set for found in stage] != names:
            fail("a pool's stages give its sets %s and %s" % (names, [found.set for found in stage]))
    return [
        struct(set = name, directories = [stage[k].directory for stage in stages])
        for k, name in enumerate(names)
    ]

def reading_arguments(results, compiled, simulations, prefix = ""):
    """A reader's arguments of a pool's results, indexes and simulations.

    Args:
      results: Each earlier stage's directories of results (`_RoundInfo.results`).
      compiled: Each stage's index, in order.
      simulations: Each stage's simulations, in order.
      prefix: The flags' prefix: "" of the runner's, `simulation-` of a
        sign-off planner's.

    Returns:
      A struct of `args`, each stage's index (`--<prefix>compiled`) and
      simulations (`--<prefix>simulations`), then each set's results
      directories (`--<prefix>results=<set>=<directory>`), the sets in the
      simulator's order and each set's in the stages'; `files`, them; and
      `results`, the directories as (set, directory) pairs in that order,
      which the programs that answer the reader's calls read
      (`answered_calls`).
    """
    named = result_directories(by_set(results))
    return struct(
        args = ["--%scompiled=%s" % (prefix, found.path) for found in compiled] +
               ["--%ssimulations=%s" % (prefix, found.path) for found in simulations] +
               ["--%sresults=%s=%s" % (prefix, name, directory.path) for name, directory in named],
        files = compiled + simulations + [directory for _, directory in named],
        results = named,
    )

def _require_simulator(ctx, pdk_info):
    if pdk_info.simulator == None:
        fail("%s: PDK %s (%s) names no simulator; set `simulator` on `ledare_pdk`" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
        ))
    return pdk_info.simulator

def _compiled_stage(ctx, round, simulations, pdk_info):
    """A pool's stage's compile action (`PdkInfo.simulator.compile`, `LedareCompile`).

    The PDK's compile program reads the stage's simulations and, of each
    stage after the first, the state that the stage before's compile action
    wrote, with the PDK's descriptor and its own files
    (`PdkInfo.simulator.compile_files`), each an input of the action, and
    writes the stage's index, its next state, each set's requests and each
    session's plots' markers (proposals/done/pdk_packages.md, "The compile
    program's batch interface"). One action a pool's round, so that a
    simulation that doesn't compile fails that round, its pool's later
    rounds and what reads the pool, and no other. No `supports-path-mapping`:
    its paths name its pool and its stage, and no other pool asks for them.

    Args:
      ctx: The round's rule's context.
      round: The round (`_round_of`).
      simulations: The File of the stage's simulations.
      pdk_info: The process's `PdkInfo` provider.

    Returns:
      A struct of `compiled`, the stage's index, `<pool>/compiled_<stage>.binpb`;
      `state`, the compile program's state, `<pool>/compile_state_<stage>.binpb`;
      `requests`, each set's directory of requests,
      `<pool>/<set>_requests_<stage>`, a list of `struct(set, directory)` in
      the simulator's order, every set's whether or not its sessions use it;
      and `plots`, the markers of each session's plots, of every set,
      `<pool>/plots_<stage>`, which it always writes, though it be empty.
    """
    simulator = _require_simulator(ctx, pdk_info)
    compiled = ctx.actions.declare_file(round.name + "/compiled_%d.binpb" % round.stage)
    state = ctx.actions.declare_file(round.name + "/compile_state_%d.binpb" % round.stage)
    requests = [
        struct(set = found.name, directory = ctx.actions.declare_directory("%s/%s_requests_%d" % (round.name, found.name, round.stage)))
        for found in simulator.model_sets
    ]
    plots = ctx.actions.declare_directory(round.name + "/plots_%d" % round.stage)
    given = file_arguments([("--descriptor", pdk_info.descriptor)] + simulator.compile_files)
    single_cpu_action(
        ctx,
        runner = simulator.compile,
        args = given.args + [
            "--simulations=" + simulations.path,
            "--stage=%d" % round.stage,
        ] + (["--state=" + round.state.path] if round.state else []) + [
            "--compiled=" + compiled.path,
            "--next-state=" + state.path,
        ] + ["--requests=%s=%s" % (found.set, found.directory.path) for found in requests] + [
            "--plots=" + plots.path,
        ],
        inputs = given.files + [simulations] + ([round.state] if round.state else []),
        outputs = [compiled, state, plots] + [found.directory for found in requests],
        mnemonic = "LedareCompile",
        progress_message = "Compiling the simulations of %%{label}, stage %d" % round.stage,
    )
    return struct(compiled = compiled, state = state, requests = requests, plots = plots)

def _planned(ctx, round, plan, simulations, pdk_info, runner = None, entries = None):
    """A round's compile action, and its providers.

    Every round but the last compiles its stage's simulations
    (`_compiled_stage`); the last, which reads the pool's last results and
    plans nothing, runs no compile action, as Bazel declares no solver for it.

    Args:
      ctx: The round's rule's context, with `POOL_ATTRS`.
      round: The round (`_round_of`).
      plan: The File of its plan.
      simulations: The File of its simulations.
      pdk_info: The process's `PdkInfo` provider.
      runner: Of a spec check's pool, what its later rounds read of its
        first and its plans; None of a sign-off pool.
      entries: Of the electromigration check's pool's first round, the File
        of what it published of its entries, which every later round
        carries (`SimulationsInfo.entries`); None of every other round.

    Returns:
      A struct of `plan`, the round's plan, and `providers`: of a round but
      the last, its `_RoundInfo` and the `_SessionsInfo` of its sessions,
      which the solver target solves; of the last, the pool's
      SimulationsInfo, of every stage's results, indexes and simulations, and
      its default outputs, as the pool's readers read them, and its
      `gate_artifacts` (docs/internal/simulations.md, "Comparing pools across
      commits").
    """
    simulator = _require_simulator(ctx, pdk_info)
    plans = round.plans + [plan]
    if entries and round.stage != 0:
        fail("%s: only a pool's first round publishes its entries" % ctx.label)
    entries = entries or round.entries
    if round.stage == round.stages:
        results = by_set(round.results)
        return struct(plan = plan, providers = [
            DefaultInfo(files = depset([plan] + ([entries] if entries else []) + [directory for found in results for directory in found.directories])),
            OutputGroupInfo(
                gate_artifacts = depset(
                    plans + round.simulations + round.compiled + round.states + round.markers +
                    [found.directory for stage in round.request_dirs for found in stage],
                ),
            ),
            SimulationsInfo(
                entries = entries,
                listed = True,
                manifest = plan,
                results = results,
                compiled = round.compiled,
                simulations = round.simulations,
            ),
        ])
    stage = _compiled_stage(ctx, round, simulations, pdk_info)
    return struct(plan = plan, providers = [
        DefaultInfo(files = depset([plan, stage.compiled])),
        _RoundInfo(
            stage = round.stage,
            plan = plan,
            entries = entries,
            plans = plans,
            simulations = round.simulations + [simulations],
            compiled = round.compiled + [stage.compiled],
            states = round.states + [stage.state],
            markers = round.markers + [stage.plots],
            state = stage.state,
            request_dirs = round.request_dirs + [stage.requests],
            results = round.results,
            stale = round.stale,
            runner = runner,
        ),
        _SessionsInfo(
            solve = simulator.solve,
            label = "%s, stage %d" % (round.label, round.stage),
            plots = stage.plots,
            sets = [
                struct(name = found.name, models = found.models, requests = requests.directory)
                for found, requests in zip(simulator.model_sets, stage.requests)
            ],
        ),
    ])

def _pool(ctx, *, runner, args, files, schedule, of, pdk_info, publishes_entries = False):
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
      publishes_entries: Whether the pool's first round publishes its
        entries, `<pool>/entries.binpb`, which its planner writes
        (`--simulation-entries-out`): the electromigration check's pool's
        (`SimulationsInfo.entries`). Its stage's simulations and plan are
        the same with it as without, so that no request changes.
    """
    _require_simulator(ctx, pdk_info)
    round = _round_of(ctx, schedule, of)

    # One planning action a stage, whose time is almost all its start
    # (decisions/netlists_and_simulation.md, "A stage of a pool plans in
    # one action: ..."). The last planning round consumes final results and
    # requires Done; it may not create a fifth simulation in a four-stage
    # pool.
    plan = ctx.actions.declare_file(round.name + "/stage_%d_plan.binpb" % round.stage)
    simulations = ctx.actions.declare_file(round.name + "/simulations_%d.binpb" % round.stage)
    planning = list(args) + [
        "--simulation-plan-out=" + plan.path,
        "--simulation-simulations-out=" + simulations.path,
        "--simulation-stage=%d" % round.stage,
        "--simulation-stages=" + str(round.stages),
    ] + [
        flag + "=" + file.path
        for flag, file in files
    ]
    read = reading_arguments(round.results, round.compiled, round.simulations, prefix = "simulation-")
    inputs = [file for _, file in files] + read.files
    inputs.extend(round.stale)
    if round.previous:
        planning.append("--simulation-previous=" + round.previous.path)
        inputs.append(round.previous)
    planning += read.args
    if round.stage == round.stages:
        planning.append("--simulation-final")
    outputs = [plan, simulations]
    entries = None
    if publishes_entries and round.stage == 0:
        entries = ctx.actions.declare_file(round.name + "/entries.binpb")
        planning.append("--simulation-entries-out=" + entries.path)
        outputs.append(entries)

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
        outputs = outputs,
        tools = [runner],
        mnemonic = "LedarePlan",
    )
    return _planned(ctx, round, plan, simulations, pdk_info, entries = entries).providers

def _round_name(pool, stage):
    return "%s_plan_%d" % (pool, stage)

def _results_name(pool, stage):
    return "%s_results_%d" % (pool, stage)

def first_round_name(pool):
    """The name of a pool's first round, `<pool>_plan_0`, which every pool declares.

    Its first round builds what the pool plans on, as a spec check's pool's
    builds the block under test from its parameters and netlist, plans the
    first stage and compiles it, and solves nothing (`_runner_round`).

    Args:
      pool: The pool's name.

    Returns:
      The round's name.
    """
    return _round_name(pool, 0)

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
# where a round has work to plan. The compile and solve programs, and the
# simulator's sets of models, come from the PDK's `PdkInfo.simulator`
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
    directories that the action that wrote them read, by the same
    arguments in the same order, `--results=<set>=<directory>`, as the
    program finds a session as the runner does: in the first of its set's
    directories that holds it. They are the action's inputs, which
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
      results: The results' directories that the calls' writer read, each a
        (set, directory) pair in its order (`reading_arguments`'s
        `results`).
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
        ] + ["--results=%s=%s" % (name, directory.path) for name, directory in results],
        inputs = [requests] + [directory for _, directory in results] + stale,
        outputs = [answered],
        tools = [found.program],
        mnemonic = mnemonic,
        progress_message = progress_message or ("Calling %s for %%{label}" % found.name),
    )
    return answered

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
      A struct of `data`, the LedareSpecDataInfo, and `process`, the
      compiled binary `ledare.spec.ProcessGradients` File (`.binpb`) or
      None; or None where the block has no spec.
    """
    if info.spec_data:
        return struct(data = info.spec_data, process = info.process)
    return None

def _target_words(label):
    """A block's label as its reports name it, from the text of its Label."""
    return label.removeprefix("@@") if label.startswith("@@//") else label

def _splice(ctx, info, pdk, name, schematic, declarations, out):
    """Puts the extractions of blocks below `info`'s in its schematic's place.

    Of each block that its `pex_overrides` states a level but "none" for, at
    any depth: from the bottom up, each schematic that places one, or places
    a schematic that does, gets a splice of its own.

    Args:
      ctx: The round's rule's context.
      info: The block's LedareBlockInfo.
      pdk: The process.
      name: The pool's name, which the outputs' paths take.
      schematic: The File of the block under test of its schematic alone.
      declarations: The File of its schematic's declarations.
      out: The File to write.
    """
    if not ctx.attr.splice:
        fail("%s: %s states pex_overrides, so its pool requires `splice`" % (ctx.label, info.block))
    below = effective_child_block_under_test_files(
        ctx.label,
        info,
        ctx.attr.base_block_under_test_files,
        ctx.attr.child_block_under_test_files,
    )
    extracted = {label: level != "none" for label, level in info.pex_overrides.items()}
    placed = hierarchy(below, extracted)

    # What each block takes the place of its children by, a child's field,
    # its form there and its File, by the block's place.
    given = {}
    for found in reversed(placed):
        block = found.block
        if extracted.get(str(block.label)):
            form, file = "extracted", block.extracted[pdk]
        elif found.place in given:
            if pdk not in block.schematic:
                fail("%s: pex_overrides states extractions below %s, whose schematic has no spec check on %s" % (ctx.label, block.block, pdk))
            form = "schematic"
            file = ctx.actions.declare_file("%s/spliced/%s.binpb" % (name, found.place))
            _spliced(ctx, block.block, block.schematic[pdk], block.declarations[pdk], given[found.place], file)
        else:
            continue
        given.setdefault(found.above, []).append(struct(
            field = found.field,
            file = file,
            form = form,
            target = _target_words(str(block.label)),
        ))
    _spliced(ctx, info.block, schematic, declarations, given[""], out)

def _spliced(ctx, block, schematic, declarations, children, out):
    """One splice, of `children` in `block`'s schematic (`_splice`)."""
    if not declarations:
        fail("%s: pex_overrides states extractions below %s, whose schematic has no declarations" % (ctx.label, block))
    single_cpu_action(
        ctx,
        runner = ctx.attr.splice[DefaultInfo].files_to_run,
        args = [
            "--parent=" + schematic.path,
            "--declarations=" + declarations.path,
        ] + [
            "--child=%s|%s|%s|%s" % (child.field, child.form, child.target, child.file.path)
            for child in sorted(children, key = lambda child: child.field)
        ] + ["--out=" + out.path],
        inputs = [schematic, declarations] + [child.file for child in children],
        outputs = [out],
        mnemonic = "LedareSplice",
        progress_message = "Splicing extractions into %s for %%{label}" % block,
    )

def _runner_first(ctx, info, of_data, pdk, cells, name, stages):
    """A spec check of data's pool's first round's calls, which every round reads.

    The block under test, written by the shared Rust program
    (`//ledare/spec/dut:block_under_test`) or by a test's custom `dut`
    program on `circuit`, with what it takes of Ledare's estimates; and each
    type's calls of the first round, `spec_runner plan`'s, and its compile
    inputs: of the spec's tests that the check runs, or of a pool of a
    look's own, given `look`, of the look's queries that simulate, each
    lowered to a test with no expectations, with none of a check's filters
    (proposals/done/looks.md, step 8).

    Args:
      ctx: The round's rule's context, with `circuit`, optional `dut` and
        `look`, `_block_under_test`, and `_runner`.
      info: The block's LedareBlockInfo.
      of_data: The spec of data that it checks the block against, and its
        compiled gradients data (`spec_data_of`).
      pdk: The process.
      cells: The File of the layout's cells, or None.
      name: The pool's name, which the outputs' paths take.
      stages: The stages that the pool plans in, which a search's type
        may take no more than: its block's schedule's, or a look's own
        pool's, the look's target's `simulation_stages`.

    Returns:
      A struct of `block`, the block under test's File, `unspliced`, its
      File as its parents take it, before its `pex` or its
      `pex_overrides` change it, `block` itself where neither does, `requests` and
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

    # The manifest names what Ledare's planning reads of the simulator,
    # which the block under test copies beside the descriptor
    # (`BlockUnderTest.facts`), and whose cells with modelled mismatch its
    # places read.
    pdk_inputs = (
        [pdk_info.manifest, pdk_info.descriptor, pdk_info.simulator.facts] +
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
    circuit_info = ctx.attr.circuit[LedareCircuitInfo]
    if circuit_info.block != info.block:
        fail("%s: the circuit is %s's, not %s's" % (ctx.label, circuit_info.block, info.block))
    if circuit_info.pdk != pdk:
        fail("%s: the circuit is %s's on %s, not on %s" % (ctx.label, info.block, circuit_info.pdk, pdk))

    # The block as its parents take it, and then with the extractions that
    # its `pex_overrides` states in place of blocks below it. Either has the
    # full wiring of what is extracted, which a reduction starts from: of the
    # block itself by its `pex`, or of the blocks below it by theirs. A block
    # under test of a test's own (`dut`) is simulated as the test makes it.
    spliced = splices(info)
    reduced = [
        "--level=" + info.pex,
    ] if extraction and info.pex != "full" and not ctx.attr.dut else [
        "--below=%s=%s" % (_target_words(label), level)
        for label, level in info.pex_overrides.items()
        if level not in ("full", "none")
    ]
    if spliced and (ctx.attr.extraction or ctx.attr.layout):
        fail("%s: %s states pex_overrides, so it has no check after layout" % (ctx.label, info.block))
    full_block = ctx.actions.declare_file(name + "/block_under_test_full.binpb") if reduced else block
    raw_block = ctx.actions.declare_file(name + "/block_under_test_schematic.binpb") if spliced else full_block
    dut_runner = (ctx.attr.dut or ctx.attr._block_under_test)[DefaultInfo].files_to_run
    single_cpu_action(
        ctx,
        runner = dut_runner,
        args = [
            "--circuit=" + circuit_info.circuit.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--block=" + info.block,
            "--parameters-file=" + parameters_file.path,
            "--parameters-type=" + data.parameters_message,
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
        ] + (["--process-data=" + of_data.process.path] if of_data.process else []) + [
            "--out=" + raw_block.path,
        ],
        inputs = (
            [circuit_info.circuit, parameters_file, requirements_file, data.descriptors] +
            pdk_inputs +
            [file for _, file in files] +
            taken +
            ([of_data.process] if of_data.process else [])
        ),
        outputs = [raw_block],
        mnemonic = "LedareBlockUnderTest",
        progress_message = "Building the block under test of %{label}",
    )
    if spliced:
        _splice(ctx, info, pdk, name, raw_block, circuit_info.declarations, full_block)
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

    # What selects the spec's tests that a check runs, which a pool of a
    # look's own, which plans the look's queries, takes none of; and the
    # look that it plans in their place, with whether its queries may read a
    # net that only an extracted circuit names, which this pool's own circuit
    # doesn't say: the look's check plans a look after layout on the schematic.
    # A check's arguments are what they were before the rule took a look, in
    # the same order.
    look = ctx.file.look
    if look:
        selection = ["--look=" + look.path] + (
            ["--look-postlayout"] if ctx.attr.look_postlayout else []
        ) + (
            ["--look-spliced"] if spliced else []
        )
    else:
        selection = [
            "--unsimulated=" + kind
            for kind in sorted(info.unsimulated)
        ] + (
            ["--defer-layout"] if defers_layout(cells) else []
        )

    def planning(command, under_test):
        """The runner's `command` on the calls of the block `under_test`."""
        return [command] + named.args + [
            "--block=" + under_test.path,
            "--stages=%d" % stages,
        ] + [
            "--block-pdk=" + name
            for name in (getattr(info, "spec_pdks", None) or sorted(info.pdks))
        ] + selection + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in types
        ] + _tests_args(ctx)

    if reduced:
        # The nets that its loop breaks cut, planned on the full extraction,
        # which says where a cut is, and whose wires the reduction keeps.
        breaks = ctx.actions.declare_file(name + "/first/broken_nets.binpb")
        single_cpu_action(
            ctx,
            runner = runner,
            args = planning("breaks", full_block) + ["--out=" + breaks.path],
            inputs = named.inputs + [full_block] + ([look] if look else []),
            outputs = [breaks],
            mnemonic = "LedareRunnerBreaks",
            progress_message = "Finding the loop breaks of %{label}",
        )
        single_cpu_action(
            ctx,
            runner = ctx.attr._reduce[DefaultInfo].files_to_run,
            args = [
                "--block=" + full_block.path,
                "--breaks=" + breaks.path,
            ] + reduced + ["--out=" + block.path],
            inputs = [full_block, breaks],
            outputs = [block],
            mnemonic = "LedareReduce",
            progress_message = "Reducing the extracted wiring of %{label}",
        )
    single_cpu_action(
        ctx,
        runner = runner,
        args = planning("plan", block) + [
            "--requests=%s=%s" % (found.name, requests[found.name].path)
            for found in types
        ] + [
            "--inputs=%s=%s" % (found.name, compile_inputs[found.name].path)
            for found in types
        ] + (["--checked=" + checked.path] if checked else []),
        inputs = named.inputs + [block] + ([look] if look else []),
        outputs = requests.values() + compile_inputs.values() + ([checked] if checked else []),
        mnemonic = "LedareRunnerPlan",
        progress_message = "Planning %{label}",
    )
    return struct(block = block, unspliced = raw_block, declarations = circuit_info.declarations, requests = requests, compile_inputs = compile_inputs, checked = checked)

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

    Its first round builds the block under test with the shared Rust program
    `//ledare/spec/dut:block_under_test` (or a test's custom `dut` wrapper),
    and plans each type's calls of the first round, `spec_runner plan`'s
    (`_runner_first`); each round's calls are
    answered by each type's program with its plans, which the runner gathers
    into the round's plan and simulations through the planning tool, which
    copies a round whose previous plan is complete; the PDK's compile program
    compiles the stage (`LedareCompile`) and its sessions are simulated as a
    sign-off check's pool's, under the same paths, with a search's advances
    between; and after the last round, each call's extraction from its last
    stage's results.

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

    # A pool of a look's own plans in the stages that the look's target
    # states, `simulation_stages`, which its macro declared its rounds by,
    # and not in its block's schedule, which a check's pool is held to
    # (decisions/netlists_and_simulation.md, "A pool's stages are declared
    # by the number that its block or its variant states, ..."); and it
    # plans the look's queries, with none of a check's tests.
    look = ctx.attr.look
    if look and ctx.attr.tests:
        fail("%s: a pool of a look's own plans the look's queries that simulate, and takes none of a check's tests" % ctx.label)
    if look:
        round = _round_of(ctx, simulation_schedule(stages = ctx.attr.stages), "the look %s" % look.label)
    else:
        round = _round_of(ctx, info.simulations, info.block)
    name = round.name
    stage = round.stage
    stages = round.stages
    data = of_data.data
    runner = ctx.attr._runner[DefaultInfo].files_to_run
    types = data.types
    if stage == 0:
        first = _runner_first(ctx, info, of_data, pdk, cells, name, stages)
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

    # What the pool simulated before this round: each stage's index and
    # simulations, and its results by set.
    read = reading_arguments(round.results, round.compiled, round.simulations)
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

    # The calls whose last stage's simulation failed, which the advance
    # asks no type of and the round's plan marks failed, the other calls
    # going on (proposals/done/looks.md, step 11).
    failed = None
    if stage > 0 and calls:
        failed = ctx.actions.declare_file("%s/round_%d/failed.binpb" % (name, stage))
        single_cpu_action(
            ctx,
            runner = runner,
            args = [
                "advance",
                "--previous=" + previous.path,
            ] + first_args + read.args + [
                "--requests=%s=%s" % (found_name, file.path)
                for found_name, file in calls.items()
            ] + ["--failed=" + failed.path],
            inputs = [previous] + first_files + read.files + round.stale,
            outputs = calls.values() + [failed],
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
            results = read.results,
            stale = round.stale,
        )
        for found in types
    }
    if stage < stages:
        stage_plans = stage_plans + [plans.values()]

    # The round's plan and simulations, as a sign-off check's pool's
    # planning writes them, through the planning tool, which copies a round
    # whose previous plan is complete without starting the runner: each
    # type's plans, gathered with its first round's compile inputs.
    plan = ctx.actions.declare_file(name + "/stage_%d_plan.binpb" % stage)
    simulations = ctx.actions.declare_file(name + "/simulations_%d.binpb" % stage)
    gathering = ["gather"] + first_args + [
        "--type=%s=%s" % (found.name, found.description.path)
        for found in types
    ] + [
        "--responses=%s=%s" % (found_name, file.path)
        for found_name, file in plans.items()
    ] + [
        "--simulation-plan-out=" + plan.path,
        "--simulation-simulations-out=" + simulations.path,
        "--simulation-stage=%d" % stage,
    ]
    inputs = first_files + [found.description for found in types] + plans.values()
    if failed:
        gathering.append("--failed=" + failed.path)
        inputs.append(failed)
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
        outputs = [plan, simulations],
        tools = [runner],
        mnemonic = "LedarePlan",
    )
    planned = _planned(
        ctx,
        round,
        plan,
        simulations,
        pdk_info,
        runner = struct(
            block = block,
            unspliced = first.unspliced,
            declarations = first.declarations,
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
    last = planned.plan
    extraction = {
        found.name: ctx.actions.declare_file("%s/extract/%s_requests.binpb" % (name, found.name))
        for found in types
    }
    refused = ctx.actions.declare_file(name + "/extract/refused.binpb")
    single_cpu_action(
        ctx,
        runner = runner,
        args = [
            "extract",
            "--plan=" + last.path,
            "--refused=" + refused.path,
        ] + first_args + read.args + [
            "--requests=%s=%s" % (found_name, file.path)
            for found_name, file in extraction.items()
        ],
        inputs = [last] + first_files + read.files,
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
            results = read.results,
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
            declarations = first.declarations,
            extracted = extracted,
            extractions = extraction,
            first = requests,
            first_inputs = compile_inputs,
            plans = stage_plans,
            tests = ctx.attr.tests,
            defers_layout = not look and defers_layout(cells),
            unspliced_block_under_test = first.unspliced,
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
    # For a variant with `pex_overrides`, its base block's
    # `<base>_block_under_test_files`, used with `child_block_under_test_files`
    # to resolve each stated child's `BlockUnderTest` file without a cycle with
    # this target's own `<name>_block_under_test_files`.
    "base_block_under_test_files": attr.label(providers = [LedareBlockUnderTestFilesInfo]),
    # The block's `name` (`name_library` for an unfinished
    # block, or for one without a spec), whose LedareBlockInfo
    # says what to plan.
    "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    # For a variant with `pex_overrides`, its own declared
    # children's `<child>_block_under_test_files`, keyed by field.
    "child_block_under_test_files": attr.string_keyed_label_dict(providers = [LedareBlockUnderTestFilesInfo]),
    # The target's own `<name>_<pdk>_schematic_circuit` (LedareCircuitInfo),
    # fed to the shared Rust program `//ledare/spec/dut:block_under_test` (or
    # to a test's custom `dut` wrapper).
    "circuit": attr.label(mandatory = True, providers = [LedareCircuitInfo]),
    # A test's custom wrapper program that writes `BlockUnderTest` (for
    # `rules_for_tests.spec_check_report`'s `dut_module` checks and direct
    # `spec_pool` analysis fixtures). Takes the same flags as
    # `//ledare/spec/dut:block_under_test`; defaults to it when unset.
    "dut": attr.label(executable = True, cfg = "exec"),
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
    # Of a pool of a look's own (proposals/done/looks.md, step 8; ledare/look.bzl),
    # the look's file, `<name>.look`, whose queries that simulate the
    # runner plans in place of the spec's tests (`spec_runner plan
    # --look`), in the stages that the look's target states; none of a
    # check's pool.
    "look": attr.label(allow_single_file = [".look"]),
    # Whether the look's target reads the extracted netlist, `postlayout`, of
    # each of its pools, the one on the schematic too, whose first round the
    # look's check reads.
    "look_postlayout": attr.bool(),
    "lvs": attr.label(allow_single_file = True),
    "pdk": attr.string(mandatory = True),
    # The splice executable (`//ledare/spec/dut:splice`), set only on pools
    # whose block states `pex_overrides`, so that plain and post-layout pools carry no
    # dependency on it.
    "splice": attr.label(executable = True, cfg = "exec"),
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
    "_block_under_test": attr.label(
        default = "//ledare/spec/dut:block_under_test",
        executable = True,
        cfg = "exec",
    ),
    # Of a check after layout of a block whose `pex` states a reduction.
    "_reduce": attr.label(
        default = "//ledare/spec/dut:reduce",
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
# that `//ledare/spec/dut:block_under_test` (or a custom `dut` program) writes,
# each type's calls answered by its program, in a round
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
      (`--extraction`), a block's or a fixture's, and a block's layout's
      cells that it was extracted from (`--cells`), the block's files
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
        extracted = [("--extraction", fixture.extraction)]
        taken = fixture.taken_estimates
        schedule = _CALIBRATION_SCHEDULE
    else:
        if not ctx.attr.extraction:
            fail("%s: a block's symmetry check reads its layout's `extraction`" % ctx.label)
        extracted = [
            ("--extraction", extraction_result(ctx.label, planned.layout, ctx.attr.extraction[LedareExtractionInfo])),
            ("--cells", planned.layout.cells),
        ]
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
        files = signoff_pdk_files(pdk_info) + extracted +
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
    # report's, ledare/signoff/symmetry/plan.rs.
    "_planner": attr.label(
        default = "//ledare/signoff/symmetry:plan",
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
# and from the layout's circuit and cells, which it reads from the layout's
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
    framework default replaces (proposals/done/pdk_packages.md, "Step 2's toolbox
    split", 2.13).

    Args:
      pdk_info: The process's `PdkInfo` provider.
      kind: The toolbox pool kind (currently `"electromigration"`).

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
                entries = None,
                listed = False,
                manifest = None,
                results = [],
                compiled = [],
                simulations = [],
            ),
        ]
    return [
        DefaultInfo(files = depset()),
        _RoundInfo(
            stage = stage,
            plan = None,
            entries = None,
            plans = [],
            simulations = [],
            compiled = [],
            states = [],
            markers = [],
            state = None,
            request_dirs = [],
            results = [],
            stale = [],
            runner = None,
        ),
        _SessionsInfo(
            solve = None,
            label = "",
            plots = None,
            sets = [],
        ),
    ]

# The electromigration check's stages: at a DC state, the operating point,
# then each device held at its terminals' voltages; over an activity's
# period, its transient alone, in the first (`Measure::max_stages` in
# ledare/toolbox/signoff/pools/layout_pool.rs).
_ELECTROMIGRATION_SCHEDULE = simulation_schedule(stages = 2)

def extracted_block_files(label, postlayout, circuit):
    """The block under test that the electromigration check's pool simulates.

    Args:
      label: The target that reads it, for a failure.
      postlayout: The pool of the block's spec's check after layout, or None of
        a block without a spec or without a layout, and of a fixture.
      circuit: Whether the target is planned from a circuit alone.

    Returns:
      The planner's and the readings' program's flag and file, none where the
      schematic is simulated.
    """
    if not postlayout:
        return []
    if circuit:
        fail("%s: a target without a layout has no extraction to simulate" % label)
    return [("--block-under-test", postlayout[RunnerPoolInfo].block_under_test)]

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
      kind: Toolbox pool kind in `PdkInfo.pools` (currently
        `"electromigration"`).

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
        ] + extracted_block_files(ctx.label, ctx.attr.postlayout, ctx.attr.circuit),
        schedule = schedule,
        of = of,
        pdk_info = planned.pdk_info,
        # The electromigration check's pool publishes its activities'
        # entries, which a look reads (proposals/done/looks.md, step 7).
        publishes_entries = kind == "electromigration",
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
    # of a target without a layout (a block without one, or a variant with
    # `layout = False`): the pool is planned from the circuit, which is the
    # schematic's either way (`drawn_or_circuit`).
    "circuit": attr.label(providers = [LedareCircuitInfo]),
    # The pool of the block's spec's check after layout, whose block under test
    # this one simulates: the extraction, with the wiring that the block's
    # `pex` states. None of a target without a layout, whose schematic is
    # simulated, and of a fixture.
    "postlayout": attr.label(providers = [RunnerPoolInfo]),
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
# which it reads from the layout's LedareLayoutInfo. The devices that it
# simulates are the extraction's, of the block under test of the spec's check
# after layout (`postlayout`), so an edit of the layout that changes its
# extraction simulates it again. It plans none where the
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

def _sharing_round_impl(ctx):
    sets = ctx.attr.sets
    requests = [
        struct(name = name, directory = ctx.actions.declare_directory("%s/%s_requests_%d" % (ctx.attr.pool, name, ctx.attr.stage)))
        for name in sets
    ]
    plots = ctx.actions.declare_directory("%s/plots_%d" % (ctx.attr.pool, ctx.attr.stage))
    args = ctx.actions.args()
    args.add("--write-requests")
    args.add_all([plots], expand_directories = False)
    for found in requests:
        args.add_all([found.directory], expand_directories = False, format_each = found.name + "=%s")
    args.add("--")
    args.add_all(ctx.attr.contents)

    # Each request, named by its digest, in the directory of the set that it
    # names, and one plot of each, marked as the compile program marks a
    # session's plots.
    ctx.actions.run(
        executable = ctx.executable.kernel,
        arguments = [args],
        inputs = ctx.files.after,
        outputs = [plots] + [found.directory for found in requests],
        mnemonic = "LedareSharingRound",
        progress_message = "Planning %{label}",
    )
    models = {name: target[DefaultInfo].files.to_list()[0] for name, target in ctx.attr.models.items()}
    return [
        DefaultInfo(files = depset([found.directory for found in requests])),
        _SessionsInfo(
            solve = ctx.attr.kernel[DefaultInfo].files_to_run,
            label = "%s, stage %d" % (ctx.label.same_package_label(ctx.attr.pool), ctx.attr.stage),
            plots = plots,
            sets = [
                struct(name = found.name, models = models[found.name], requests = found.directory)
                for found in requests
            ],
        ),
    ]

# A round of a pool of the solver target's sharing test (`sharing_pool`):
# its requests, each content of `contents`, `<set>:<text>`, in a file named
# by its SHA-256 in its set's directory, planned after `after`, the stages
# before's results, solved by `kernel` with each set's `models`.
_sharing_round = rule(
    implementation = _sharing_round_impl,
    cfg = sessions_reset,
    attrs = {
        "after": attr.label_list(),
        "contents": attr.string_list(),
        "kernel": attr.label(mandatory = True, executable = True, cfg = "exec", allow_single_file = True),
        "models": attr.string_keyed_label_dict(mandatory = True, allow_files = True),
        "pool": attr.string(mandatory = True),
        "sets": attr.string_list(mandatory = True),
        "stage": attr.int(mandatory = True),
    },
)

_CompiledRoundInfo = provider(
    doc = "A round of a `compiled_pool`: the compile program's state after its stage.",
    fields = {"state": "The File of the compile program's state after its stage."},
)

def _compiled_round_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    simulator = _require_simulator(ctx, pdk_info)
    round = struct(
        name = ctx.attr.pool,
        stage = ctx.attr.stage,
        state = ctx.attr.previous[_CompiledRoundInfo].state if ctx.attr.previous else None,
    )
    stage = _compiled_stage(ctx, round, ctx.file.simulations, pdk_info)
    return [
        DefaultInfo(files = depset([stage.compiled, stage.state, stage.plots] + [found.directory for found in stage.requests])),
        _CompiledRoundInfo(state = stage.state),
        _SessionsInfo(
            solve = simulator.solve,
            label = "%s, stage %d" % (ctx.label.same_package_label(ctx.attr.pool), ctx.attr.stage),
            plots = stage.plots,
            sets = [
                struct(name = found.name, models = found.models, requests = requests.directory)
                for found, requests in zip(simulator.model_sets, stage.requests)
            ],
        ),
    ]

# A round of a pool of given stages (`compiled_pool`).
_compiled_round = rule(
    implementation = _compiled_round_impl,
    cfg = sessions_reset,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
        "pool": attr.string(mandatory = True),
        "previous": attr.label(providers = [_CompiledRoundInfo]),
        "simulations": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "stage": attr.int(mandatory = True),
    },
)

def compiled_pool(name, simulations, pdk):
    """A pool of given stages, each compiled by `pdk`'s compile program and solved by its solve program.

    Each stage's round, `<name>_plan_<stage>`, compiles its file of
    simulations, as a pool's round compiles what it planned, with the state
    of the stage before's, and its results, `<name>_results_<stage>`, are the
    solver target's, as a pool's, by set: so that a test sees which of a
    stage's actions an edit of an earlier stage runs again, and which the
    cache keeps (ledare/sim/sessions/stage_edit_test). No planner reads a
    stage's results.

    Args:
      name: The pool's name.
      simulations: Each stage's file of simulations, `StageSimulations`, a
        label of a `.binpb` file, in the stages' order.
      pdk: The process, its `ledare_pdk` target.
    """
    for stage, given in enumerate(simulations):
        _compiled_round(
            name = "%s_plan_%d" % (name, stage),
            pdk = pdk,
            pool = name,
            previous = ":%s_plan_%d" % (name, stage - 1) if stage else None,
            simulations = given,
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

def sharing_pool(name, contents, kernel, models):
    """A pool of the solver target's sharing test, of a stage a list of `contents`.

    Each stage's round, `<name>_plan_<stage>`, writes its list's contents as
    requests, each `<set>:<text>` in its set's directory, after the stage
    before's results, and its results, `<name>_results_<stage>`, are the
    solver target's, as a pool's, by set, in the configuration that names
    the round, solved by `kernel`, a stand-in for the solve program, with
    each set's `models` (ledare/sim/sessions/sharing_test).

    Args:
      name: The pool's name.
      contents: Each stage's requests' contents, a list of strings, each
        `<set>:<text>`.
      kernel: The stand-in for the solve program, an executable file.
      models: Each set's file that stands for its models, by its name, in
        the simulator's order.
    """
    for stage, given in enumerate(contents):
        _sharing_round(
            name = "%s_plan_%d" % (name, stage),
            after = [":%s_results_%d" % (name, stage - 1)] if stage else [],
            contents = given,
            kernel = kernel,
            models = models,
            pool = name,
            sets = list(models.keys()),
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
        for found in target[_StageResultsInfo].results:
            args.add("%s/%s" % (name, found.set))
            args.add_all([found.directory], expand_directories = False)
            results.append(found.directory)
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
# a pool's `<pool>_results_<stage>`}, of each set, after a line `== <name>/<set>
# <digest>/<file>`, in one file:
# a test can't take them as runfiles, as each stage's directory has the
# same path in the configuration that names its round.
sharing_results = rule(
    implementation = _sharing_results_impl,
    attrs = {"results": attr.string_keyed_label_dict(providers = [_StageResultsInfo])},
)
