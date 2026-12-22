# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The construction catalogue's finite-grid qualification of a PDK, which the
PDK's package calls (proposals/done/lowering_construction_choices.md, §5, layer 3;
construction_qualification_tests.rs)."""

load("@rules_rust//rust:defs.bzl", "rust_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "RUST_EDITION")

visibility(INTERNAL)

def _here(name):
    return Label("//ledare/layout/draw/lowering_cases:" + name)

# What the test reads: the PDKs' descriptors, the lowering's program, Stick's
# programs and descriptors, and the DRC package's program, decks and PDK
# roots, by the variables that the cases read them by.
_DATA = [
    Label("//pdks/gf180mcuD:gf180mcuD_descriptor_binpb"),
    Label("//pdks/sky130A:sky130A_descriptor_binpb"),
    Label("//ledare/layout/routing/lowering/program:lower"),
    Label("//ledare/layout/stick:stick_declarations"),
    Label("//ledare/layout/stick:stick_expand"),
    Label("//ledare/layout/stick/expansion:expansion_test_descriptors"),
    Label("//ledare/layout/stick/expansion:fixture_library"),
    Label("//ledare/layout/stick/expansion:fixtures/contacts.stk"),
    Label("//ledare/layout/stick/expansion:lowered_fixtures"),
    Label("//ledare/layout/stick/frontend:pdk_descriptors"),
    Label("//third_party/drc:check"),
    Label("//third_party/drc/gf180mcuD:decks"),
    Label("//third_party/drc/gf180mcuD:drc_config"),
    Label("//third_party/drc/gf180mcuD:output_kinds"),
    Label("//third_party/drc/gf180mcuD:own.drc"),
    Label("//third_party/drc/sky130A:decks"),
    Label("//third_party/drc/sky130A:drc_config"),
    Label("//third_party/drc/sky130A:output_kinds"),
    Label("//third_party/drc/sky130A:own.drc"),
    Label("@gf180mcu//:PDK_ROOT"),
    Label("@sky130//:PDK_ROOT"),
]

def _env():
    def path(label):
        return "$(rlocationpath %s)" % label

    return {
        "DRC_CHECK": path("//third_party/drc:check"),
        "EXPANSION_DESCRIPTORS": path("//ledare/layout/stick/expansion:expansion_test_descriptors"),
        "EXPANSION_FIXTURE_ANCHOR": path("//ledare/layout/stick/expansion:fixtures/contacts.stk"),
        "EXPANSION_LIBRARY": path("//ledare/layout/stick/expansion:fixture_library"),
        "GF180MCUD": path("//pdks/gf180mcuD:gf180mcuD_descriptor_binpb"),
        "GF180MCUD_DRC_CONFIG": path("//third_party/drc/gf180mcuD:decks"),
        "GF180MCUD_DRC_OUTPUT_KINDS": path("//third_party/drc/gf180mcuD:output_kinds"),
        "GF180MCUD_DRC_OWN": path("//third_party/drc/gf180mcuD:own.drc"),
        "GF180MCUD_PDK_ROOT": path("@gf180mcu//:PDK_ROOT"),
        "LOWER": path("//ledare/layout/routing/lowering/program:lower"),
        "PDK_DESCRIPTORS": path("//ledare/layout/stick/frontend:pdk_descriptors"),
        "SKY130A": path("//pdks/sky130A:sky130A_descriptor_binpb"),
        "SKY130A_DRC_CONFIG": path("//third_party/drc/sky130A:decks"),
        "SKY130A_DRC_OUTPUT_KINDS": path("//third_party/drc/sky130A:output_kinds"),
        "SKY130A_DRC_OWN": path("//third_party/drc/sky130A:own.drc"),
        "SKY130A_PDK_ROOT": path("@sky130//:PDK_ROOT"),
        "STICK_DECLARATIONS": path("//ledare/layout/stick:stick_declarations"),
        "STICK_EXPAND": path("//ledare/layout/stick:stick_expand"),
    }

_DEPS = [
    ":drc_cases",
    ":expansion_cases",
    ":rows_cases",
    "//ledare/layout:cell_rust_proto",
    "//ledare/layout/model:tech_rust",
]

def construction_qualification_binary(pdk):
    """The qualification's test binary of the PDK `pdk`, manual, which its package runs.

    Args:
      pdk: The PDK's name, "gf180mcuD" or "sky130A".
    """
    rust_test(
        name = "construction_qualification_" + pdk,
        srcs = ["construction_qualification_tests.rs"],
        # One thread, as every test uses one CPU unless it declares more
        # (decisions/netlists_and_simulation.md).
        args = ["--test-threads=1"],
        crate_root = "construction_qualification_tests.rs",
        data = _DATA,
        edition = RUST_EDITION,
        env = _env() | {"QUALIFICATION_PDK": pdk},
        tags = ["manual"],
        visibility = ["//pdks/%s:__pkg__" % pdk],
        deps = _DEPS,
    )

def construction_qualification_sample_test(name, pdk, **kwargs):
    """The qualification of the PDK `pdk` on a coarse grid of a part of its matrix.

    Every 500 nm of the configurations whose diagrams differ in kind: each
    family alone, each neighbour, whose refusals the test reads, and each
    pairing on tracks. It holds the harness and the refusals' words between
    runs of the whole grid, which is manual.

    Args:
      name: The test's name.
      pdk: The PDK's name, "gf180mcuD" or "sky130A".
      **kwargs: Passed to the test.
    """
    rust_test(
        name = name,
        srcs = ["construction_qualification_tests.rs"],
        args = ["--test-threads=1"],
        crate_root = "construction_qualification_tests.rs",
        data = _DATA,
        edition = RUST_EDITION,
        env = _env() | {
            "QUALIFICATION_ONLY": "|".join([
                "Direct UpperRight marked Neither cuts Free Clear Single",
                "OnTrack UpperRight marked Neither cuts Free",
                "OnTrack UpperRight marked Neither cuts Conflicting",
                "OnTrack UpperRight marked Both cuts TwoX Cramped",
            ]),
            "QUALIFICATION_PDK": pdk,
            "QUALIFICATION_STEP": "500",
        },
        deps = _DEPS,
        **kwargs
    )

def _forwarded_impl(ctx):
    built = ctx.attr.test
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = built[DefaultInfo].files_to_run.executable)
    runfiles = ctx.runfiles(files = [executable]).merge(built[DefaultInfo].default_runfiles)
    provided = [DefaultInfo(executable = executable, runfiles = runfiles)]

    # The binary's own environment (its `env`), as Bazel gives it when the
    # binary runs as a test itself.
    if RunEnvironmentInfo in built:
        provided.append(built[RunEnvironmentInfo])
    return provided

# A test that runs another package's test binary as its own, in its own
# package: a PDK's qualification, whose binary the drawing's cases build.
_forwarded_test = rule(
    implementation = _forwarded_impl,
    test = True,
    attrs = {"test": attr.label(mandatory = True, executable = True, cfg = "target")},
)

def construction_qualification_test(name, pdk, size, shard_count, **kwargs):
    """The construction catalogue's finite-grid qualification of the PDK `pdk`.

    Each configuration of the matrix placed at every 5 nm from 0 past its
    family's envelope, lowered, proved and finished, and DRC checked by the
    PDK's decks where the chosen construction changes and in each stretch
    between (construction_qualification_tests.rs). The configurations are
    dealt round the shards.

    Args:
      name: The test's name.
      pdk: The PDK's name, "gf180mcuD" or "sky130A".
      size: The test's size, by its shards' measured times.
      shard_count: The shards that the configurations are dealt round.
      **kwargs: Passed to the test.
    """
    _forwarded_test(
        name = name,
        size = size,
        shard_count = shard_count,
        test = _here("construction_qualification_" + pdk),
        **kwargs
    )
