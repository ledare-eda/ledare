# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's program that runs a session's deck by hand (`ngspice_session_deck`)."""

load("@rules_rust//rust:defs.bzl", "rust_binary")
load("//ledare:language_versions.bzl", "RUST_EDITION")

visibility(["//ledare/toolbox/ngspice/..."])

def ngspice_session_deck(name, simulator, model_sets, **kwargs):
    """The program that lists a PDK's sessions on disk, writes one's deck and runs it by hand.

    The crate `session_deck` (lib.rs) built with the runfiles paths of the
    bundled ngspice and of each of the PDK's sets of models, which its
    runfiles hold, so that `bazel build` of it brings them to disk however a
    cache answered the pools that use them (docs/simulations.md, "Running a
    session's deck by hand").

    Args:
      name: The program's target name.
      simulator: The PDK's simulator's label, as its messages name it.
      model_sets: Each set's directory target of models, by the set's name.
      **kwargs: Passed to `rust_binary`.
    """
    ngspice = Label("//third_party/ngspice")
    rust_binary(
        name = name,
        srcs = [Label(":main.rs")],
        data = [ngspice] + model_sets.values(),
        edition = RUST_EDITION,
        rustc_env = {
            "LEDARE_MODEL_SETS": ";".join([
                "%s=$(rlocationpath %s)" % (set, models)
                for set, models in model_sets.items()
            ]),
            "LEDARE_SIMULATOR": simulator,
            "NGSPICE_RLOCATION": "$(rlocationpath %s)" % ngspice,
        },
        deps = [Label(":session_deck")],
        **kwargs
    )
