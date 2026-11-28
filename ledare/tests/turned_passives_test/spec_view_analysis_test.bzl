"""Analysis tests of `_bench_view` and `_spec_view`: output groups and actions.

Verifies that:
- Default outputs of a spec or bench view are only `<name>.html` (not the
  fragment or saved-curves page);
- `fragment` is exposed via a separate `LedareBenchViewFragment` action with
  `--fragment` and without `--saved-curves`;
- On `_spec_view` targets (including a layout-less block's `_spec_view` alias),
  `saved_curves` is exposed via a separate `LedareBenchViewSavedCurves` action
  with `--saved-curves` and without `--fragment`, leaving `LedareBenchView`
  unchanged;
- On `_bench_view` targets (which hold no simulation results), no
  `saved_curves` output group or `LedareBenchViewSavedCurves` action is
  registered.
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
        "--fragment" in page_actions[0].argv,
        "default page action must not pass --fragment",
    )

    frag_outputs = [f.basename for f in frag_actions[0].outputs.to_list()]
    asserts.equals(env, [stem + "_fragment.html"], frag_outputs)
    asserts.true(env, "--fragment" in frag_actions[0].argv)
    asserts.false(env, "--saved-curves" in frag_actions[0].argv)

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
        asserts.false(env, "--fragment" in sc_actions[0].argv)
    else:
        asserts.false(
            env,
            hasattr(target[OutputGroupInfo], "saved_curves"),
            "bench view must not expose saved_curves output group",
        )
        asserts.equals(env, 0, len(sc_actions), "bench view registers no LedareBenchViewSavedCurves action")

    return analysistest.end(env)

spec_view_actions_test = analysistest.make(
    _spec_view_actions_impl,
    attrs = {
        "expect_saved_curves": attr.bool(default = True),
        "expected_stem": attr.string(default = ""),
    },
)
