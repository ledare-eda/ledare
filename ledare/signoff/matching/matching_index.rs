// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program of a block's or variant's `<name>_<pdk>_matching_index`
//! action (ledare/ledare.bzl), which writes its tested index
//! (matching_index.proto, `matching_scope::index`):
//!
//!     matching_index --pdk=<pdk> --target=<label> [--cells=<path>]
//!         [--child=<label> ...] --index=<path>
//!
//! `--target` is the target's repository-qualified label; `--cells`, the
//! cells that its layout action drew on the PDK, of a target with a layout,
//! whose top it fingerprints as the matching check compares cells
//! (cell_fingerprint.rs); and each `--child`, the label of one of its
//! effective direct children. It reads nothing else, so that only an edit
//! of what the target drew or of the targets that it names reruns it.
//!
//! What it fails with it writes to stderr, `<class>: <words>`, and exits 1;
//! a command line that it doesn't read ends it with its usage and why,
//! `matching_index: error: ...`, and status 2, as the sign-off programs'
//! parser reads it (`signoff_command`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::Message;
use cell_tree::Tree;
use matching_scope::{Drawn, index};
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_pool_program::{failed, read, refused_cells, write};
use signoff_readings::{Class, Raised};

/// The program's options, of no subcommand.
const INDEX: Program = Program {
    commands: &[],
    options,
};

/// No help; each stored option once.
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// The PDK by its name and the target by its label, texts, not empty; the
/// cells of a target with a layout and where the index goes, paths; and
/// each child's label.
fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--pdk", true).nonempty(),
        Option_::stored("--target", true).nonempty(),
        Option_::stored("--cells", false).path(),
        Option_::appended("--child"),
        Option_::stored("--index", true).path(),
    ]
}

/// The command line's files and texts.
#[derive(Debug, Default, PartialEq)]
struct Arguments {
    pdk: String,
    target: String,
    cells: Option<PathBuf>,
    children: Vec<String>,
    index: PathBuf,
}

/// The options of `argv`, as the sign-off programs' parser reads them; why
/// not, its two lines.
fn arguments(argv: &[OsString]) -> Result<Arguments, Refused> {
    let given = parse_with("matching_index", INDEX, STYLE, argv)?;
    Ok(Arguments {
        pdk: given.one("--pdk").to_string(),
        target: given.one("--target").to_string(),
        cells: given.path("--cells").map(PathBuf::from),
        children: given.all("--child").into_iter().map(String::from).collect(),
        index: given.path("--index").map(PathBuf::from).unwrap_or_default(),
    })
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    if let Err(raised) = run(&given) {
        eprintln!("{}", failed(&raised));
        std::process::exit(1);
    }
}

/// The top of the cells at `path`, drawn on `pdk`, by its name and its
/// fingerprint; a ValueError of cells drawn on another PDK.
fn drawn(path: &Path, pdk: &str) -> Result<Drawn, Raised> {
    let bytes = read(path)?;
    let library = Tree::decoded(&bytes).map_err(refused_cells)?;
    if library.pdk != pdk {
        return Err(Raised::new(
            Class::ValueError,
            format!(
                "{} has the cells of {} on {}, not on {pdk}",
                path.display(),
                library.top,
                library.pdk
            ),
        ));
    }
    let tree = Tree::of(library, bytes).map_err(refused_cells)?;
    let prints = cell_fingerprint::fingerprints(&tree)
        .map_err(|error| Raised::new(Class::ValueError, error.to_string()))?;
    Ok(Drawn {
        name: tree.name(0).to_string(),
        fingerprint: prints[0].clone(),
    })
}

/// The index of `given`'s target, written where `--index` says.
fn run(given: &Arguments) -> Result<(), Raised> {
    let cell = match &given.cells {
        Some(path) => Some(drawn(path, &given.pdk)?),
        None => None,
    };
    let written = index(&given.target, &given.pdk, cell, &given.children);
    write(&given.index, &written.encode_to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn its_command_line_is_read_strictly() {
        let found = arguments(&argv(&[
            "--pdk=gf180mcuD",
            "--target=@@//b:p",
            "--cells=c.binpb",
            "--child=@@//b:h",
            "--child=@@//b:g",
            "--index=i.binpb",
        ]))
        .unwrap();
        assert_eq!(found.target, "@@//b:p");
        assert_eq!(found.cells, Some(PathBuf::from("c.binpb")));
        assert_eq!(found.children, ["@@//b:h", "@@//b:g"]);
        let layoutless =
            arguments(&argv(&["--pdk=gf180mcuD", "--target=@@//b:l", "--index=i"])).unwrap();
        assert_eq!(layoutless.cells, None);
        assert!(layoutless.children.is_empty());
        let usage = "usage: matching_index --pdk=PDK --target=TARGET [--cells=CELLS] \
                     [--child=CHILD] --index=INDEX\n";
        for (words, why) in [
            (vec!["--pdk=p"], "missing --target, --index"),
            (
                vec!["--pdk=p", "--target=", "--index=i"],
                "--target is empty: give --target=<value>",
            ),
        ] {
            assert_eq!(
                arguments(&argv(&words)).unwrap_err().printed(),
                format!("{usage}matching_index: error: {why}\n"),
                "{words:?}"
            );
        }
    }

    #[test]
    fn cells_that_aren_t_there_are_an_os_error() {
        let given = Arguments {
            pdk: "gf180mcuD".to_string(),
            target: "@@//b:p".to_string(),
            cells: Some(PathBuf::from("/nonexistent/cells.binpb")),
            children: Vec::new(),
            index: PathBuf::from("/nonexistent/index.binpb"),
        };
        let raised = run(&given).unwrap_err();
        assert_eq!(raised.class, Class::Os("FileNotFoundError"));
    }
}
