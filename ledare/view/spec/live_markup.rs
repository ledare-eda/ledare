// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the view's component markup (`bench_view::live::live`) to
//! `--output=`, and its shadow root's style (`bench_view::html::shadow_style`)
//! to `--style=`, which the script's tests put in the views that they write
//! by hand (testing.mjs).

use std::process::ExitCode;

fn main() -> ExitCode {
    let flag = |name: &str| {
        std::env::args()
            .skip(1)
            .find_map(|a| a.strip_prefix(name).map(str::to_owned))
    };
    let (Some(output), Some(style)) = (flag("--output="), flag("--style=")) else {
        eprintln!("live_markup: --output and --style are required");
        return ExitCode::FAILURE;
    };
    for (path, text) in [
        (&output, bench_view::live::live().into_string()),
        (&style, bench_view::html::shadow_style_for(true)),
    ] {
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("live_markup: {path}: {error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
