# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of `_bench_view` and `_verification_view`: output groups and actions.

Verifies that:
- Default outputs of a verification or bench view are only `<name>.html` (not the
  fragment, saved-curves, or all-curves page);
- `fragment` is exposed via a separate `LedareBenchViewFragment` action with
  `--fragment` and without `--saved-curves` or `--all-curves`;
- On `_verification_view` targets (including a layout-less block's `_verification_view` alias),
  `saved_curves` is exposed via a separate `LedareBenchViewSavedCurves` action
  with `--saved-curves` and without `--fragment` or `--all-curves`, and
  `all_curves` is exposed via a separate `LedareBenchViewAllCurves` action with
  `--all-curves` and without `--fragment` or `--saved-curves`, leaving
  `LedareBenchView` unchanged;
- On `_bench_view` targets (which hold no simulation results), neither
  `saved_curves` nor `all_curves` (nor their actions) is registered;
- On `_verification_view` targets without measurement types (`expect_figures = False`),
  no `LedareFigureRequests` or `LedareMeasurementShow` action is registered and
  no `--figures=` flag is passed;
- On `_verification_view` targets with measurement types (`expect_figures = True`),
  each `LedareFigureRequests` and `LedareMeasurementShow` action passes the
  exact `--results=<set>=` directories of the check pool's `SimulationsInfo`,
  each set's in its stages' order and the sets in the simulator's, and the
  solver targets' results
  directories among its inputs (those under `/sessions/solve/`) are that exact
  set: no stage is missing and no other solver target's results are given
  unflagged. It doesn't look at a directory of another kind among the inputs,
  as a tool's;
- `LedareBenchView`, `LedareBenchViewFragment`, `LedareBenchViewSavedCurves`,
  and `LedareBenchViewAllCurves` receive `--unsimulated=<kind>|<why>` flags in
  sorted kind order matching `expected_unsimulated_kinds` (and none when empty),
  while non-view actions (`LedareFigureRequests`, `LedareMeasurementShow`)
  receive no `--unsimulated=`.
"""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")

_ViewPoolsInfo = provider(
    doc = "Each check pool's SimulationsInfo, keyed by its manifest path.",
    fields = {"by_manifest": "Dict from manifest path to struct(args, dirs)."},
)

def _view_pools_impl(_target, ctx):
    by_manifest = {}
    for attr_name in ("schematic_simulations", "postlayout_simulations"):
        pool = getattr(ctx.rule.attr, attr_name, None)
        if pool and SimulationsInfo in pool:
            sims = pool[SimulationsInfo]
            if sims.manifest:
                by_manifest[sims.manifest.path] = struct(
                    args = [
                        "--results=%s=%s" % (found.set, f.path)
                        for found in sims.results
                        for f in found.directories
                    ],
                    dirs = sorted([f.path for found in sims.results for f in found.directories]),
                )
    return [_ViewPoolsInfo(by_manifest = by_manifest)]

_view_pools = aspect(implementation = _view_pools_impl)

def _results_flags(action):
    return [
        arg
        for arg in action.argv
        if arg.startswith("--results=")
    ]

def _results_inputs(action):
    return sorted([
        f.path
        for f in action.inputs.to_list()
        if f.is_directory and "/sessions/solve/" in f.path
    ])

def _spec_view_actions_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    stem = ctx.attr.expected_stem or target.label.name
    actions = analysistest.target_actions(env)

    default_files = [f.basename for f in target[DefaultInfo].files.to_list()]
    asserts.equals(
        env,
        [stem + ".html"],
        default_files,
        "default outputs hold only the default page",
    )

    fragment_files = [f.basename for f in target[OutputGroupInfo].fragment.to_list()]
    asserts.equals(
        env,
        [stem + "_fragment.html"],
        fragment_files,
        "fragment output group holds the fragment",
    )

    page_actions = [a for a in actions if a.mnemonic == "LedareBenchView"]
    frag_actions = [a for a in actions if a.mnemonic == "LedareBenchViewFragment"]
    sc_actions = [a for a in actions if a.mnemonic == "LedareBenchViewSavedCurves"]
    ac_actions = [a for a in actions if a.mnemonic == "LedareBenchViewAllCurves"]

    asserts.equals(env, 1, len(page_actions), "one LedareBenchView action")
    asserts.equals(env, 1, len(frag_actions), "one LedareBenchViewFragment action")

    page_outputs = sorted([f.basename for f in page_actions[0].outputs.to_list()])
    asserts.equals(
        env,
        sorted([stem + ".html", stem + "_summary.txt", stem + ".binpb"]),
        page_outputs,
        "LedareBenchView writes only html, summary and data",
    )
    asserts.false(
        env,
        "--saved-curves" in page_actions[0].argv,
        "default page action must not pass --saved-curves",
    )
    asserts.false(
        env,
        "--all-curves" in page_actions[0].argv,
        "default page action must not pass --all-curves",
    )
    asserts.false(
        env,
        "--fragment" in page_actions[0].argv,
        "default page action must not pass --fragment",
    )

    frag_outputs = [f.basename for f in frag_actions[0].outputs.to_list()]
    asserts.equals(env, [stem + "_fragment.html"], frag_outputs)
    asserts.true(env, "--fragment" in frag_actions[0].argv)
    asserts.false(env, "--saved-curves" in frag_actions[0].argv)
    asserts.false(env, "--all-curves" in frag_actions[0].argv)

    if ctx.attr.expect_saved_curves:
        asserts.true(
            env,
            hasattr(target[OutputGroupInfo], "saved_curves"),
            "spec view must expose saved_curves output group",
        )
        sc_files = [f.basename for f in target[OutputGroupInfo].saved_curves.to_list()]
        asserts.equals(
            env,
            [stem + "_saved_curves.html"],
            sc_files,
            "saved_curves output group holds the saved-curves page",
        )
        asserts.equals(env, 1, len(sc_actions), "one LedareBenchViewSavedCurves action")
        sc_outputs = [f.basename for f in sc_actions[0].outputs.to_list()]
        asserts.equals(env, [stem + "_saved_curves.html"], sc_outputs)
        asserts.true(env, "--saved-curves" in sc_actions[0].argv)
        asserts.false(env, "--all-curves" in sc_actions[0].argv)
        asserts.false(env, "--fragment" in sc_actions[0].argv)

        asserts.true(
            env,
            hasattr(target[OutputGroupInfo], "all_curves"),
            "spec view must expose all_curves output group",
        )
        ac_files = [f.basename for f in target[OutputGroupInfo].all_curves.to_list()]
        asserts.equals(
            env,
            [stem + "_all_curves.html"],
            ac_files,
            "all_curves output group holds the all-curves page",
        )
        asserts.equals(env, 1, len(ac_actions), "one LedareBenchViewAllCurves action")
        ac_outputs = [f.basename for f in ac_actions[0].outputs.to_list()]
        asserts.equals(env, [stem + "_all_curves.html"], ac_outputs)
        asserts.true(env, "--all-curves" in ac_actions[0].argv)
        asserts.false(env, "--saved-curves" in ac_actions[0].argv)
        asserts.false(env, "--fragment" in ac_actions[0].argv)
    else:
        asserts.false(
            env,
            hasattr(target[OutputGroupInfo], "saved_curves"),
            "bench view must not expose saved_curves output group",
        )
        asserts.equals(env, 0, len(sc_actions), "bench view registers no LedareBenchViewSavedCurves action")
        asserts.false(
            env,
            hasattr(target[OutputGroupInfo], "all_curves"),
            "bench view must not expose all_curves output group",
        )
        asserts.equals(env, 0, len(ac_actions), "bench view registers no LedareBenchViewAllCurves action")

    fig_req_actions = [a for a in actions if a.mnemonic == "LedareFigureRequests"]
    fig_show_actions = [a for a in actions if a.mnemonic == "LedareMeasurementShow"]
    pools_by_manifest = target[_ViewPoolsInfo].by_manifest
    if ctx.attr.expect_saved_curves and ctx.attr.expect_figures:
        asserts.equals(
            env,
            len(pools_by_manifest),
            len(fig_req_actions),
            "one LedareFigureRequests action per check pool",
        )
        asserts.true(env, len(fig_show_actions) >= 1, "spec view with types registers LedareMeasurementShow")
        asserts.true(
            env,
            hasattr(target[OutputGroupInfo], "show_requests"),
            "spec view must expose show_requests output group",
        )
        pool_by_output = {}
        seen_manifests = []
        for action in fig_req_actions:
            plan_flags = [arg for arg in action.argv if arg.startswith("--plan=")]
            asserts.equals(env, 1, len(plan_flags), "LedareFigureRequests passes one --plan= flag")
            manifest_path = plan_flags[0][len("--plan="):]
            asserts.true(
                env,
                manifest_path in pools_by_manifest,
                "LedareFigureRequests --plan= names a check pool's manifest: " + manifest_path,
            )
            seen_manifests.append(manifest_path)
            expected = pools_by_manifest[manifest_path]
            asserts.true(
                env,
                len(expected.args) >= 1,
                "check pool has results directories",
            )
            asserts.equals(
                env,
                expected.args,
                _results_flags(action),
                "LedareFigureRequests passes every stage's pool results directories in order",
            )
            asserts.equals(
                env,
                expected.dirs,
                _results_inputs(action),
                "LedareFigureRequests declares the exact set of pool results directories as inputs",
            )
            for out in action.outputs.to_list():
                pool_by_output[out.path] = expected
        asserts.equals(
            env,
            sorted(pools_by_manifest.keys()),
            sorted(seen_manifests),
            "every check pool has a LedareFigureRequests action",
        )
        show_request_paths = sorted([f.path for f in target[OutputGroupInfo].show_requests.to_list()])
        asserts.equals(
            env,
            sorted(pool_by_output.keys()),
            show_request_paths,
            "show_requests output group matches LedareFigureRequests outputs",
        )
        for action in fig_show_actions:
            req_flags = [arg for arg in action.argv if arg.startswith("--requests=")]
            asserts.equals(env, 1, len(req_flags), "LedareMeasurementShow passes one --requests= flag")
            req_path = req_flags[0][len("--requests="):]
            asserts.true(
                env,
                req_path in pool_by_output,
                "LedareMeasurementShow reads an output of LedareFigureRequests: " + req_path,
            )
            expected = pool_by_output[req_path]
            asserts.equals(
                env,
                expected.args,
                _results_flags(action),
                "LedareMeasurementShow passes every stage's pool results directories in order",
            )
            asserts.equals(
                env,
                expected.dirs,
                _results_inputs(action),
                "LedareMeasurementShow declares the exact set of pool results directories as inputs",
            )
    else:
        asserts.equals(env, 0, len(fig_req_actions), "no LedareFigureRequests action")
        asserts.equals(env, 0, len(fig_show_actions), "no LedareMeasurementShow action")
        if ctx.attr.expect_saved_curves:
            asserts.true(
                env,
                hasattr(target[OutputGroupInfo], "show_requests"),
                "spec view without types still exposes empty show_requests output group",
            )
            asserts.equals(
                env,
                [],
                target[OutputGroupInfo].show_requests.to_list(),
                "spec view without types has empty show_requests",
            )
        else:
            asserts.false(
                env,
                hasattr(target[OutputGroupInfo], "show_requests"),
                "bench view must not expose show_requests output group",
            )
        for action in page_actions + frag_actions + sc_actions + ac_actions:
            fig_flags = [arg for arg in action.argv if arg.startswith("--figures=")]
            asserts.equals(env, [], fig_flags, "%s passes no --figures=" % action.mnemonic)

    for action in page_actions + frag_actions + sc_actions + ac_actions:
        us_flags = [arg for arg in action.argv if arg.startswith("--unsimulated=")]
        us_kinds = []
        for flag in us_flags:
            value = flag[len("--unsimulated="):]
            kind, sep, why = value.partition("|")
            asserts.equals(env, "|", sep, "%s passes well-formed --unsimulated=<kind>|<why>: %s" % (action.mnemonic, flag))
            asserts.true(env, bool(why.strip()), "%s passes non-blank reason in %s" % (action.mnemonic, flag))
            us_kinds.append(kind)
        asserts.equals(
            env,
            ctx.attr.expected_unsimulated_kinds,
            us_kinds,
            "%s --unsimulated= kinds" % action.mnemonic,
        )

    for action in fig_req_actions + fig_show_actions:
        us_flags = [arg for arg in action.argv if arg.startswith("--unsimulated=")]
        asserts.equals(env, [], us_flags, "%s passes no --unsimulated=" % action.mnemonic)

    return analysistest.end(env)

spec_view_actions_test = analysistest.make(
    _spec_view_actions_impl,
    extra_target_under_test_aspects = [_view_pools],
    attrs = {
        "expect_figures": attr.bool(default = True),
        "expect_saved_curves": attr.bool(default = True),
        "expected_stem": attr.string(default = ""),
        "expected_unsimulated_kinds": attr.string_list(default = []),
    },
)
