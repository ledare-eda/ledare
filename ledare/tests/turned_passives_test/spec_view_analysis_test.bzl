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
- `LedareBenchView`, `LedareBenchViewFragment`, `LedareBenchViewSavedCurves`,
  and `LedareBenchViewAllCurves` receive `--unsimulated=<kind>|<why>` flags in
  sorted kind order matching `expected_unsimulated_kinds` (and none when empty),
  while non-view actions (`LedareFigureRequests`, `LedareMeasurementShow`)
  receive no `--unsimulated=`.
"""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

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
    if ctx.attr.expect_saved_curves and ctx.attr.expect_figures:
        asserts.true(env, len(fig_req_actions) >= 1, "spec view with types registers LedareFigureRequests")
        asserts.true(env, len(fig_show_actions) >= 1, "spec view with types registers LedareMeasurementShow")
    else:
        asserts.equals(env, 0, len(fig_req_actions), "no LedareFigureRequests action")
        asserts.equals(env, 0, len(fig_show_actions), "no LedareMeasurementShow action")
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
    attrs = {
        "expect_figures": attr.bool(default = True),
        "expect_saved_curves": attr.bool(default = True),
        "expected_stem": attr.string(default = ""),
        "expected_unsimulated_kinds": attr.string_list(default = []),
    },
)
