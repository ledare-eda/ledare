// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK's `<simulator>_session_deck` (ledare/toolbox/ngspice/defs.bzl): the
//! crate `session_deck` with the runfiles paths of ngspice and of the PDK's
//! sets of models that it was built with.

use std::process::ExitCode;

use session_deck::Bundle;

fn main() -> ExitCode {
    let bundle = Bundle {
        ngspice: env!("NGSPICE_RLOCATION"),
        model_sets: env!("LEDARE_MODEL_SETS"),
        simulator: env!("LEDARE_SIMULATOR"),
    };
    session_deck::main(&bundle, std::env::args_os().skip(1))
}
