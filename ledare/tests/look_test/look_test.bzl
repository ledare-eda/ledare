# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of a look's check (ledare/look.bzl): that a look in a
package of its own reaches a block's pool that is private to the block's
package, through the label that `ledare_look`, defined in //ledare, derives;
that its action reads the block under test before its children's forms are
spliced into it; that no file that it reads, at any depth, is made by a
layout's, its extraction's, its LVS's or a splice's action; and that its
action selects the spec's tests as the runner of the pool that its queries
of tests read selects them; and that a look's plan reads the pools of its
netlist."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:layout_actions_test.bzl", "LAYOUT_MNEMONICS")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

visibility(INTERNAL)

_PoolsInfo = provider(
    doc = "The pools that a look's check names, as an aspect reads them.",
    fields = {"pools": "Each pool's label, by its attribute's name."},
)

def _pools_aspect_impl(_target, ctx):
    pools = {}
    for attribute in ["spec_pool", "postlayout_pool", "electromigration_pool"]:
        found = getattr(ctx.rule.attr, attribute, None)
        if found:
            pools[attribute] = found.label
    return [_PoolsInfo(pools = pools)]

_pools_aspect = aspect(implementation = _pools_aspect_impl)

def _reaches_impl(ctx):
    env = analysistest.begin(ctx)
    pools = ctx.attr.checked[_PoolsInfo].pools
    asserts.equals(
        env,
        {name: Label(label) for name, label in ctx.attr.pools.items()},
        pools,
        "%s names the block's pools" % ctx.attr.checked.label,
    )
    return analysistest.end(env)

# Tests that `checked`, a look's `<name>_check`, analyses, its block's pools
# `pools` among its dependencies, by their attributes' names, though they are
# private to the block's package.
look_reaches_test = analysistest.make(
    _reaches_impl,
    attrs = {
        "checked": attr.label(aspects = [_pools_aspect], mandatory = True),
        "pools": attr.string_dict(mandatory = True),
    },
)

_ProducersInfo = provider(
    doc = """Of each action of a target and of every target that it depends on,
through any attribute, its outputs, its mnemonic and its inputs.""",
    fields = {"actions": "A depset of \"<outputs>\\n<mnemonic>\\n<inputs>\", each list's paths joined by \\t."},
)

def _producers_aspect_impl(target, ctx):
    found = [
        "\n".join([
            "\t".join([output.path for output in action.outputs.to_list()]),
            action.mnemonic,
            "\t".join([given.path for given in action.inputs.to_list()]),
        ])
        for action in target.actions
    ]
    transitive = []
    for name in dir(ctx.rule.attr):
        value = getattr(ctx.rule.attr, name)
        for dependency in (value if type(value) == "list" else list(value.keys()) + list(value.values()) if type(value) == "dict" else [value]):
            if type(dependency) == "Target" and _ProducersInfo in dependency:
                transitive.append(dependency[_ProducersInfo].actions)
    return [_ProducersInfo(actions = depset(found, transitive = transitive))]

_producers_aspect = aspect(
    implementation = _producers_aspect_impl,
    attr_aspects = ["*"],
)

def _draws_nothing_impl(ctx):
    env = analysistest.begin(ctx)
    producers = {}
    check = None
    for entry in ctx.attr.checked[_ProducersInfo].actions.to_list():
        outputs, mnemonic, inputs = entry.split("\n")
        made = struct(mnemonic = mnemonic, inputs = inputs.split("\t") if inputs else [])
        if mnemonic == "LedareLookCheck":
            check = made
        for output in outputs.split("\t"):
            producers[output] = made
    asserts.true(env, check != None, "%s has the look's check's action" % ctx.attr.checked.label)
    if not check:
        return analysistest.end(env)

    # Each file that the check's action reads, and each that what makes it
    # reads, at any depth, by what makes it.
    seen = {}
    pending = list(check.inputs)
    mnemonics = {}
    drawn = []
    for _ in range(1000000):
        if not pending:
            break
        path = pending.pop()
        if path in seen:
            continue
        seen[path] = True
        made = producers.get(path)
        if not made:
            continue
        mnemonics[made.mnemonic] = True
        if made.mnemonic in LAYOUT_MNEMONICS or made.mnemonic == "LedareSplice":
            drawn.append("%s, by %s" % (path, made.mnemonic))
        pending.extend(made.inputs)
    asserts.equals(env, [], sorted(drawn), "the files that the check reads made by a layout's, its checks' or a splice's action, at any depth")
    for mnemonic in ctx.attr.expected:
        asserts.true(env, mnemonic in mnemonics, "what the check reads is made by %s, among %s" % (mnemonic, sorted(mnemonics.keys())))
    return analysistest.end(env)

# Tests that `checked`, a look's `<name>_check`, reads no file that an action
# of a layout, of its checks or of a splice of a child's extracted netlist
# makes, at any depth: of each file that its action reads, what makes it, and
# of each file that that reads, what makes that, and so on; and that each of
# `expected`'s mnemonics makes one of them, so that the walk reaches the
# block under test. A target's attributes reach more than its files do, as a
# parent's provider names its children's cells, which no action of its
# reads, so this walks the files.
look_draws_nothing_test = analysistest.make(
    _draws_nothing_impl,
    attrs = {
        "checked": attr.label(aspects = [_producers_aspect], mandatory = True),
        "expected": attr.string_list(mandatory = True),
    },
)

# The actions that make a block under test, its own and its children's forms
# spliced into it, as `_runner_first` declares them (ledare/spec/simulation.bzl).
_BLOCK_MNEMONICS = ["LedareBlockUnderTest", "LedareSplice"]

_BlocksInfo = provider(
    doc = """What a look's check reads of its block, as an aspect reads it
through the check's spec pool and each of the pool's rounds.""",
    fields = {
        "actions": """Each action of the pool's that makes a block under test, a
struct of its mnemonic, its outputs' paths and its inputs' owners' labels.""",
        "check": "The paths of the inputs of the check's action, of the check's target alone.",
        "spliced": "The path of the pool's block under test, of the check's target alone.",
        "unspliced": "The path of the pool's block under test before its children's forms are spliced into it.",
    },
)

def _blocks_aspect_impl(target, ctx):
    actions = [
        struct(
            mnemonic = action.mnemonic,
            outputs = [found.path for found in action.outputs.to_list()],
            owners = [str(found.owner) for found in action.inputs.to_list() if found.owner],
        )
        for action in target.actions
        if action.mnemonic in _BLOCK_MNEMONICS
    ]
    for attribute in ["spec_pool", "previous"]:
        found = getattr(ctx.rule.attr, attribute, None)
        if found and _BlocksInfo in found:
            actions.extend(found[_BlocksInfo].actions)
    check = [
        found.path
        for action in target.actions
        if action.mnemonic == "LedareLookCheck"
        for found in action.inputs.to_list()
    ]
    pool = getattr(ctx.rule.attr, "spec_pool", None)
    return [_BlocksInfo(
        actions = actions,
        check = check,
        spliced = pool[RunnerPoolInfo].block_under_test.path if pool else None,
        unspliced = pool[RunnerPoolInfo].unspliced_block_under_test.path if pool else None,
    )]

_blocks_aspect = aspect(
    implementation = _blocks_aspect_impl,
    attr_aspects = ["spec_pool", "previous"],
)

# What a target of a layout, of its checks or after it is named after its block
# and its process, as layout_actions_test.bzl's `_LAYOUT_SUFFIXES` names them,
# and a child's block under test, which only its pool after layout makes.
_DRAWN = ["_layout", "_gds", "_lvs_report", "_extraction", "_postlayout_simulations", "_block_under_test_files"]

def _drawn(owner):
    """Whether `owner`, a label's text, is of a target after a layout.

    Args:
      owner: A label's text.

    Returns:
      Whether its name ends with one of `_DRAWN`, or with a round of a pool
      after layout, `_postlayout_simulations_plan_<stage>`.
    """
    name = Label(owner).name
    return [suffix for suffix in _DRAWN if name.endswith(suffix) or (suffix + "_plan_") in name] != []

def _reads_unspliced_impl(ctx):
    env = analysistest.begin(ctx)
    found = ctx.attr.checked[_BlocksInfo]
    producers = {}
    for action in found.actions:
        for output in action.outputs:
            producers[output] = action
    asserts.true(
        env,
        found.spliced != found.unspliced,
        "the pool of %s splices its children's forms into its block under test" % ctx.attr.checked.label,
    )
    asserts.true(env, found.unspliced in found.check, "the check reads the block under test before the splice, %s" % found.unspliced)
    asserts.false(env, found.spliced in found.check, "the check reads no spliced block under test, %s" % found.spliced)
    unspliced = producers.get(found.unspliced)
    asserts.equals(env, "LedareBlockUnderTest", unspliced.mnemonic if unspliced else None, "what makes the block under test that the check reads")
    if unspliced:
        drawn = [owner for owner in unspliced.owners if _drawn(owner)]
        asserts.equals(env, [], drawn, "what the block under test that the check reads is made of after a layout")
        for owner in [str(Label(given)) for given in ctx.attr.made_of]:
            asserts.true(env, owner in unspliced.owners, "the block under test that the check reads is made of %s, of its owners %s" % (owner, sorted({found: None for found in unspliced.owners}.keys())))
    spliced = producers.get(found.spliced)
    asserts.equals(env, "LedareSplice", spliced.mnemonic if spliced else None, "what makes the spliced block under test")
    if spliced:
        asserts.true(
            env,
            [owner for owner in spliced.owners if _drawn(owner)] != [],
            "the spliced block under test, which the check doesn't read, is made of a child's after its layout",
        )
    return analysistest.end(env)

# Tests that `checked`, a look's `<name>_check` of a variant that carries
# `child_forms`, reads its spec pool's block under test before the splice,
# made by the action of the block under test alone, of no target after a
# layout and of each of `made_of`'s targets, which a test of no layout's
# actions holds to reach none at any depth, and not the spliced one, which a
# child's extracted netlist makes.
look_reads_unspliced_test = analysistest.make(
    _reads_unspliced_impl,
    attrs = {
        "checked": attr.label(aspects = [_blocks_aspect], mandatory = True),
        "made_of": attr.string_list(),
    },
)

# The look's program's arguments that select the spec's tests that the pool
# that a look's queries of tests read runs, as its runner's do, and the one
# that says that the block has a layout (ledare/spec/look/main.rs).
_SELECTION = ["--test=", "--unsimulated=", "--defer-layout", "--layout"]

def _selects_tests_impl(ctx):
    env = analysistest.begin(ctx)
    checks = [action for action in analysistest.target_actions(env) if action.mnemonic == "LedareLookCheck"]
    asserts.equals(env, 1, len(checks), "the look's check's actions")
    if checks:
        selection = [
            argument
            for argument in checks[0].argv
            if [prefix for prefix in _SELECTION if argument == prefix or (prefix.endswith("=") and argument.startswith(prefix))]
        ]
        asserts.equals(env, ctx.attr.selection, selection, "the arguments of the check's action that select the spec's tests")
    return analysistest.end(env)

# Tests that a look's `<name>_check`, the target under test, gives its
# program `selection`, in order, of the arguments that select the spec's
# tests: the `--test` of each that the pool that its queries of tests read
# plans alone, a sweep's variant's, `--unsimulated` of each simulation that
# the block's checks leave out, `--defer-layout` of a pool before layout,
# whose runner leaves out the tests that need the drawn layout, and
# `--layout` of a block with a layout, whose check after layout runs them.
look_selects_tests_test = analysistest.make(
    _selects_tests_impl,
    attrs = {"selection": attr.string_list()},
)

# The arguments of a check's planning that select the spec's tests, which a
# pool of a look's own takes none of.
_FILTERS = ["--test=", "--unsimulated=", "--defer-layout"]

# The actions of a pool's rounds that plan its first and splice its block
# under test.
_OWN_MNEMONICS = ["LedareRunnerPlan", "LedareSplice"]

_OwnActionsInfo = provider(
    doc = """The actions of a look's own pool's rounds that plan its first
and splice its block under test, as an aspect reads them through the
look's check's `own_pool` and each round's `previous`.""",
    fields = {"actions": "Each a struct of its mnemonic, its arguments and its inputs' owners' labels."},
)

def _own_actions_aspect_impl(target, ctx):
    actions = [
        struct(
            mnemonic = action.mnemonic,
            argv = action.argv,
            owners = [str(found.owner) for found in action.inputs.to_list() if found.owner],
        )
        for action in target.actions
        if action.mnemonic in _OWN_MNEMONICS
    ]
    for attribute in ["own_pool", "previous"]:
        found = getattr(ctx.rule.attr, attribute, None)
        if found and _OwnActionsInfo in found:
            actions.extend(found[_OwnActionsInfo].actions)
    return [_OwnActionsInfo(actions = actions)]

_own_actions_aspect = aspect(
    implementation = _own_actions_aspect_impl,
    attr_aspects = ["own_pool", "previous"],
)

def _own_pool_impl(ctx):
    env = analysistest.begin(ctx)
    by_mnemonic = {}
    for action in ctx.attr.checked[_OwnActionsInfo].actions:
        by_mnemonic.setdefault(action.mnemonic, []).append(action)
    plans = by_mnemonic.get("LedareRunnerPlan", [])
    asserts.equals(env, 1, len(plans), "the first round's planning actions")
    if plans:
        argv = plans[0].argv
        asserts.equals(
            env,
            [ctx.attr.look],
            [argument.removeprefix("--look=").rpartition("/")[2] for argument in argv if argument.startswith("--look=")],
            "the look that the round plans",
        )
        asserts.equals(
            env,
            ["--stages=%d" % ctx.attr.stages],
            [argument for argument in argv if argument.startswith("--stages=")],
            "the stages that it plans in, the look's target's",
        )
        asserts.equals(
            env,
            [],
            [argument for argument in argv if [prefix for prefix in _FILTERS if argument.startswith(prefix)]],
            "a check's filters, which it takes none of",
        )
    splices = by_mnemonic.get("LedareSplice", [])
    asserts.equals(env, 1 if ctx.attr.spliced_from else 0, len(splices), "the round's splices of its children's forms")
    if splices and ctx.attr.spliced_from:
        owners = splices[0].owners
        for given in ctx.attr.spliced_from:
            asserts.true(env, str(Label(given)) in owners, "the splice reads %s's block under test, of its owners %s" % (given, sorted({found: None for found in owners}.keys())))
    return analysistest.end(env)

# Tests that the first round of the pool of a look's own that `checked`, the
# look's `<name>_check`, names (proposals/done/looks.md, step 8) plans the look
# `look`, its file's basename, in `stages`, the stages that the look's
# target states, with none of a check's filters; and, of a variant that
# carries child forms, splices into its block under test each of
# `spliced_from`'s files, which reach it through the variant's
# `<name>_block_under_test_files`. A pool's rounds are visible to //ledare
# alone, so the test reaches them through the check.
look_own_pool_test = analysistest.make(
    _own_pool_impl,
    attrs = {
        "checked": attr.label(aspects = [_own_actions_aspect], mandatory = True),
        "look": attr.string(mandatory = True),
        "spliced_from": attr.string_list(),
        "stages": attr.int(mandatory = True),
    },
)

# The arguments of a look's `<name>_plan`'s action that name the files of the
# pools that it reads (ledare/look.bzl, `_look_plan_impl`).
_PLAN_INPUTS = [
    "--block",
    "--first-simulations",
    "--own-first-simulations",
    "--own-first-compiled",
    "--check-first-compiled",
]

def _plan_inputs_impl(ctx):
    env = analysistest.begin(ctx)
    plans = [action for action in analysistest.target_actions(env) if action.mnemonic == "LedareLookPlan"]
    asserts.equals(env, 1, len(plans), "the plan's actions")
    if plans:
        owners = {found.path: str(found.owner) for found in plans[0].inputs.to_list()}
        named = {}
        for argument in plans[0].argv:
            flag, _, path = argument.partition("=")
            if flag in _PLAN_INPUTS:
                named[flag] = owners.get(path, "not an input: " + path)
        asserts.equals(
            env,
            {flag: str(Label(owner)) for flag, owner in ctx.attr.owners.items()},
            named,
            "the targets that make the files that the plan's arguments name",
        )
    return analysistest.end(env)

# Tests that a look's `<name>_plan`, the target under test, names in its
# action's arguments of the pools that it reads, `--block`, the first
# round's `--first-simulations` and the look's own pool's and the block's
# check's, files made by `owners`, by argument: before layout, the pools of
# the schematic netlist, and after layout, of the extracted one. The
# program prints which netlist a pool is of from `--postlayout` alone, so
# its listing can't tell them apart.
look_plan_inputs_test = analysistest.make(
    _plan_inputs_impl,
    attrs = {"owners": attr.string_dict(mandatory = True)},
)
