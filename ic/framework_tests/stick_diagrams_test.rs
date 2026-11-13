//! Reads each of the stick diagrams in stick/ with its block's schema, and
//! holds that it prints back to itself byte for byte.
//!
//! Each argument is `diagram:descriptors:message:pdk,pdk`: the diagram's and
//! the descriptor set's rlocation paths, the full name of the block's
//! parameters message, and its PDKs.

use std::process::ExitCode;

use stick::{DescriptorPool, Pdk, Schema, print, read};

fn check(runfiles: &runfiles::Runfiles, arg: &str) -> Result<(), String> {
    let [diagram, descriptors, message, pdks] = arg.split(':').collect::<Vec<_>>()[..] else {
        return Err(format!("{arg}: not diagram:descriptors:message:pdks"));
    };
    let path = |rlocation: &str| {
        runfiles
            .rlocation(rlocation)
            .ok_or_else(|| format!("{rlocation} is not in the runfiles"))
    };
    let bytes = std::fs::read(path(descriptors)?).map_err(|e| format!("{descriptors}: {e}"))?;
    let pool = DescriptorPool::decode(&bytes).map_err(|e| format!("{descriptors}: {e}"))?;
    let pdks: Vec<Pdk> = pdks.split(',').map(Pdk::new).collect();
    let name = diagram.rsplit('/').next().unwrap_or(diagram);
    let render = |text: &str, diagnostics: Vec<stick::Diagnostic>| {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(name, text))
            .collect::<String>()
    };
    let schema = Schema::new(&pool, message, &pdks).map_err(|d| render("", d))?;
    let text = std::fs::read_to_string(path(diagram)?).map_err(|e| format!("{diagram}: {e}"))?;
    let document = read(&text, &schema).map_err(|d| render(&text, d))?;
    let printed = print(&document);
    if printed != text {
        let line = text
            .lines()
            .zip(printed.lines())
            .position(|(a, b)| a != b)
            .map_or(text.lines().count().min(printed.lines().count()), |i| i)
            + 1;
        return Err(format!(
            "{name} reads, but doesn't print back to itself: first at its line {line}\n{printed}"
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let mut failed = false;
    for arg in std::env::args().skip(1) {
        match check(&runfiles, &arg) {
            Ok(()) => println!(
                "{}: reads, and prints back to itself",
                arg.split(':').next().unwrap_or("")
            ),
            Err(error) => {
                println!("{error}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
