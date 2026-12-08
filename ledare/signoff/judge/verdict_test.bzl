# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A test of the sign-off judge's verdicts on a check's fixture reports
(verdicts.rs, the crate `signoff_verdicts`): a Rust test that runs the judge
in its process, as a block's sign-off test runs it, by each PDK's real list and
its sign-off tool's filled configuration, which it names in the environment."""

load("@rules_rust//rust:defs.bzl", "rust_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "RUST_EDITION")

visibility(INTERNAL)

def signoff_verdict_test(name, size, srcs, pdks, data = [], deps = []):
    """A Rust test of the sign-off judge's verdicts on a check's fixtures.

    Args:
      name: the test's name.
      size: its size, which its BUILD target states.
      srcs: its Rust sources.
      pdks: the PDKs whose lists and sign-off tools' configurations it reads,
        named in its environment as `PDK_LIST_<pdk>` and
        `SIGNOFF_CONFIG_<pdk>`, their rlocation paths.
      data: the fixture reports that it reads.
      deps: its crates beside `signoff_verdicts`, `fixture_reading` and the
        sign-off report's.
    """
    env = {}
    pdk_files = []
    for pdk in pdks:
        listed = "//pdks/%s:list" % pdk
        config = "//pdks/%s:signoff_tool_config" % pdk
        env["PDK_LIST_" + pdk] = "$(rlocationpath %s)" % listed
        env["SIGNOFF_CONFIG_" + pdk] = "$(rlocationpath %s)" % config
        pdk_files += [listed, config]
    rust_test(
        name = name,
        size = size,
        srcs = srcs,
        # One thread, as every test uses one CPU unless it declares more
        # (decisions/netlists_and_simulation.md); the judge's runs set the
        # environment.
        args = ["--test-threads=1"],
        data = data + pdk_files,
        edition = RUST_EDITION,
        env = env,
        deps = deps + [
            "//ledare/signoff:fixture_reading_rust",
            "//ledare/signoff:report_rust_proto",
            "//ledare/signoff/judge:verdicts_rust",
        ],
    )
