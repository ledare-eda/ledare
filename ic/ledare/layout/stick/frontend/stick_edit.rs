//! Makes a track edit on a stick diagram (stick_format.md, "Editing tracks"):
//! a track moved within its list, two neighbouring tracks merged, or one
//! split. It reads the file's shape alone, as `stick_fmt` does, and makes the
//! checks that the text alone shows ([`stick_frontend::edit_text`]); it knows
//! no block, so what an edit needs a variant for, a merge's wires as each
//! variant stands them and `resolve` of the result, is `stick_frontend::edit`'s,
//! which a search runs, and `stick_check`'s. Writes the canonical text to
//! stdout, or in place with `--in-place`; prints why the edit is refused, or
//! why the file's shape doesn't read, and exits 1; exits 2 where its
//! arguments don't read or its file can't be read.
//!
//! ```text
//! stick_edit [--in-place] FILE move TRACK --above=OTHER | --below=OTHER
//! stick_edit [--in-place] FILE merge UPPER LOWER --order=upper,lower,...
//! stick_edit [--in-place] FILE split TRACK NEW --above | --below --wires=N,...
//! ```
//!
//! Under `bazel run`, a relative `FILE` is of the directory that it runs
//! from.

use std::path::PathBuf;
use std::process::ExitCode;

use stick_frontend::{Edit, edit_text};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let in_place = args.iter().any(|a| a == "--in-place");
    let words: Vec<&str> = args
        .iter()
        .filter(|a| *a != "--in-place")
        .map(String::as_str)
        .collect();
    let Some((file, words)) = words.split_first() else {
        eprintln!("usage: stick_edit [--in-place] FILE EDIT...");
        return ExitCode::from(2);
    };
    let edit = match Edit::parse(words) {
        Ok(edit) => edit,
        Err(error) => {
            eprintln!("stick_edit: {error}");
            return ExitCode::from(2);
        }
    };
    let mut path = PathBuf::from(file);
    if path.is_relative()
        && let Ok(directory) = std::env::var("BUILD_WORKING_DIRECTORY")
    {
        path = PathBuf::from(directory).join(path);
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("stick_edit: {file}: {error}");
            return ExitCode::from(2);
        }
    };
    match edit_text(&text, &edit) {
        Ok(edited) if in_place => match std::fs::write(&path, edited) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("stick_edit: {file}: {error}");
                ExitCode::from(2)
            }
        },
        Ok(edited) => {
            print!("{edited}");
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(file, &text));
            }
            ExitCode::FAILURE
        }
    }
}
