# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of `no_judging_test`'s `exempt` attribute
(ledare/dependency_test.bzl): a judge reachable only through an exempt
executable program is dropped, a judge reachable outside `exempt` (including
beside an exempt path or via a judging library's source file in either
dependency order) still fails, an exempt program that contains no judge or is
reached by no checked target fails so exemptions can't go stale, and a target
tagged `judges` or not executable is refused in `exempt`."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load(":dependency_test.bzl", "dependency_verdict_for_tests")

visibility(["//ledare/..."])

_dummy = rule(
    implementation = lambda _ctx: [],
    attrs = {"deps": attr.label_list(allow_files = True)},
)

def _dummy_program_impl(ctx):
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(script, "#!/bin/sh\n", is_executable = True)
    return [DefaultInfo(executable = script)]

_dummy_program = rule(
    implementation = _dummy_program_impl,
    attrs = {"deps": attr.label_list(allow_files = True)},
    executable = True,
)

def _verdict_test_impl(ctx):
    env = analysistest.begin(ctx)
    writes = [action for action in analysistest.target_actions(env) if action.mnemonic == "FileWrite"]
    asserts.equals(env, 1, len(writes), "one FileWrite action for verdict script")
    content = writes[0].content
    expected_exit = "exit %d\n" % ctx.attr.exit_code
    asserts.true(
        env,
        content.endswith(expected_exit),
        "expected script to end with %r, got:\n%s" % (expected_exit, content),
    )
    for snippet in ctx.attr.contains:
        asserts.true(
            env,
            snippet in content,
            "expected %r in script:\n%s" % (snippet, content),
        )
    for snippet in ctx.attr.not_contains:
        asserts.false(
            env,
            snippet in content,
            "did not expect %r in script:\n%s" % (snippet, content),
        )
    return analysistest.end(env)

_verdict_test = analysistest.make(
    _verdict_test_impl,
    attrs = {
        "contains": attr.string_list(),
        "exit_code": attr.int(mandatory = True),
        "not_contains": attr.string_list(),
    },
)

def _failure_test_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, ctx.attr.message)
    return analysistest.end(env)

_failure_test = analysistest.make(
    _failure_test_impl,
    expect_failure = True,
    attrs = {
        "message": attr.string(mandatory = True),
    },
)

def dependency_test_bzl_test_suite(name):
    """Analysis tests of `no_judging_test`'s `exempt` semantics.

    Args:
      name: Base name prefix for the generated analysis test targets.
    """
    prefix = "_" + name
    common = dict(
        testonly = True,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )

    # Synthetic targets exercising the judging aspect on a real `//ledare:judges`
    # entry of this package (`:listing_rust`, the crate `listing`, and its
    # source `listing.rs`) and clean code (`:importing`). The crate stays as
    # long as the tests' programs link it; listing.py, the entry until 16i-15k,
    # went with its binding. Not a fixture-only judge added to the inventory,
    # which would put a test's scaffolding among the libraries that hold
    # judging code; nor a judge of another package, such as
    # //ledare/spec:reading, whose source these targets would name across
    # packages.
    _dummy_program(name = prefix + "_clean_program", deps = [":importing"], **common)
    _dummy(name = prefix + "_clean_action", deps = [":" + prefix + "_clean_program"], **common)
    _dummy_program(name = prefix + "_exempt_program", deps = [":listing_rust"], **common)
    _dummy_program(name = prefix + "_unused_exempt_program", deps = [":listing_rust"], **common)
    _dummy_program(
        name = prefix + "_prog_names_source",
        deps = [":listing_rust", "listing.rs"],
        **common
    )
    _dummy_program(
        name = prefix + "_tagged_judge_program",
        deps = [":listing_rust"],
        testonly = True,
        tags = ["manual", "judges"],
        visibility = ["//visibility:private"],
    )
    _dummy(name = prefix + "_non_exec_library", deps = [":listing_rust"], **common)
    _dummy_program(name = prefix + "_leaky_tool", deps = [":listing_rust"], **common)
    _dummy(name = prefix + "_exempt_only_action", deps = [":" + prefix + "_exempt_program"], **common)
    _dummy(
        name = prefix + "_dual_exempt_first",
        deps = [":" + prefix + "_exempt_program", ":" + prefix + "_leaky_tool"],
        **common
    )
    _dummy(
        name = prefix + "_dual_leaky_first",
        deps = [":" + prefix + "_leaky_tool", ":" + prefix + "_exempt_program"],
        **common
    )
    _dummy(
        name = prefix + "_source_leak_action",
        deps = [":" + prefix + "_exempt_program", "listing.rs"],
        **common
    )
    _dummy(
        name = prefix + "_source_shared_exempt_first",
        deps = [":" + prefix + "_prog_names_source", "listing.rs"],
        **common
    )
    _dummy(
        name = prefix + "_source_shared_source_first",
        deps = ["listing.rs", ":" + prefix + "_prog_names_source"],
        **common
    )

    cases = [
        (
            "clean_passes",
            dict(actions = [":" + prefix + "_clean_action"]),
            dict(exit_code = 0),
        ),
        (
            "unexempt_fails",
            dict(actions = [":" + prefix + "_exempt_only_action"]),
            dict(
                exit_code = 1,
                contains = ["//ledare:listing_rust"],
            ),
        ),
        (
            "exempt_only_passes",
            dict(
                actions = [":" + prefix + "_exempt_only_action"],
                exempt = [":" + prefix + "_exempt_program"],
            ),
            dict(exit_code = 0),
        ),
        (
            "stale_exemption_fails",
            dict(
                actions = [":" + prefix + "_clean_action"],
                exempt = [":" + prefix + "_clean_program"],
            ),
            dict(
                exit_code = 1,
                contains = [
                    prefix + "_clean_program is exempt, but contains no library tagged judges",
                ],
            ),
        ),
        (
            "unused_exemption_fails",
            dict(
                actions = [":" + prefix + "_exempt_only_action"],
                exempt = [
                    ":" + prefix + "_exempt_program",
                    ":" + prefix + "_unused_exempt_program",
                ],
            ),
            dict(
                exit_code = 1,
                contains = [
                    prefix + "_unused_exempt_program is exempt, but isn'\\''t reached by any target of `actions`",
                ],
                not_contains = [prefix + "_exempt_program is exempt"],
            ),
        ),
        (
            "dual_path_fails_both_orders",
            dict(
                actions = [
                    ":" + prefix + "_dual_exempt_first",
                    ":" + prefix + "_dual_leaky_first",
                ],
                exempt = [":" + prefix + "_exempt_program"],
            ),
            dict(
                exit_code = 1,
                contains = [
                    prefix + "_dual_exempt_first -> //ledare:" + prefix + "_leaky_tool -> //ledare:listing_rust",
                    prefix + "_dual_leaky_first -> //ledare:" + prefix + "_leaky_tool -> //ledare:listing_rust",
                ],
                not_contains = [prefix + "_exempt_program"],
            ),
        ),
        (
            "source_leak_beside_exempt_fails",
            dict(
                actions = [":" + prefix + "_source_leak_action"],
                exempt = [":" + prefix + "_exempt_program"],
            ),
            dict(
                exit_code = 1,
                contains = ["//ledare:listing_rust'\\''s source //ledare:listing.rs"],
                not_contains = [prefix + "_exempt_program"],
            ),
        ),
        (
            "source_leak_both_orders_fails",
            dict(
                actions = [
                    ":" + prefix + "_source_shared_exempt_first",
                    ":" + prefix + "_source_shared_source_first",
                ],
                exempt = [":" + prefix + "_prog_names_source"],
            ),
            dict(
                exit_code = 1,
                contains = [
                    prefix + "_source_shared_exempt_first -> //ledare:listing.rs",
                    prefix + "_source_shared_source_first -> //ledare:listing.rs",
                ],
                not_contains = [prefix + "_prog_names_source"],
            ),
        ),
    ]

    tests = []
    for case, rule_kwargs, test_kwargs in cases:
        verdict = "%s_%s_verdict" % (prefix, case)
        dependency_verdict_for_tests(
            name = verdict,
            **dict(common, **rule_kwargs)
        )
        test_name = "%s_%s" % (name, case)
        _verdict_test(
            name = test_name,
            target_under_test = ":" + verdict,
            **test_kwargs
        )
        tests.append(":" + test_name)

    failure_cases = [
        (
            "exempt_judge_library_refused",
            dict(
                actions = [":" + prefix + "_exempt_only_action"],
                exempt = [":listing_rust"],
            ),
            "//ledare:listing_rust is tagged judges and cannot be exempt",
        ),
        (
            "exempt_judge_executable_refused",
            dict(
                actions = [":" + prefix + "_exempt_only_action"],
                exempt = [":" + prefix + "_tagged_judge_program"],
            ),
            prefix + "_tagged_judge_program is tagged judges and cannot be exempt",
        ),
        (
            "exempt_non_executable_refused",
            dict(
                actions = [":" + prefix + "_exempt_only_action"],
                exempt = [":" + prefix + "_non_exec_library"],
            ),
            prefix + "_non_exec_library isn't executable and cannot be exempt",
        ),
    ]

    for case, rule_kwargs, message in failure_cases:
        verdict = "%s_%s_verdict" % (prefix, case)
        dependency_verdict_for_tests(
            name = verdict,
            **dict(common, **rule_kwargs)
        )
        test_name = "%s_%s" % (name, case)
        _failure_test(
            name = test_name,
            target_under_test = ":" + verdict,
            message = message,
        )
        tests.append(":" + test_name)

    native.test_suite(
        name = name,
        tests = tests,
    )
