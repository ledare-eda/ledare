// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The raw plots' reader on malformed and edge inputs, through its public
//! API: what it refuses and why, and what it reads of a file that is
//! whitespace, or whose header says a field twice. A crate of its own, so
//! that raw_plot.rs, which raw_plot_test runs ngspice to check, stays as it
//! is.

use raw_plot::{PlotHeader, Vector, headers, read};

/// A header of `lines`, then "Binary:" and `values`, each float64.
fn file(lines: &[&str], values: &[f64]) -> Vec<u8> {
    let mut out = lines.join("\n").into_bytes();
    out.extend_from_slice(b"\nBinary:\n");
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

const ONE: [&str; 6] = [
    "Title: * t",
    "Plotname: Operating Point",
    "Flags: real",
    "No. Variables: 1",
    "No. Points: 1",
    "Variables:",
];

fn refused(data: &[u8]) -> String {
    match read(data) {
        Err(error) => error.0,
        Ok(plots) => panic!("read {} plots", plots.len()),
    }
}

#[test]
fn a_file_of_nothing_or_whitespace_holds_no_plot() {
    assert!(read(b"").unwrap().is_empty());
    assert!(read(b" \n\t\n").unwrap().is_empty());
}

#[test]
fn a_header_without_its_end_or_of_ascii_values_is_refused() {
    assert_eq!(refused(b"Title: * t\nPlotname: x"), "unterminated header");
    let ascii = [&ONE[..], &["\t0\tv(out)\tvoltage", "Values:"]]
        .concat()
        .join("\n")
        + "\n";
    assert_eq!(
        refused(ascii.as_bytes()),
        "ASCII raw files are not supported"
    );
}

#[test]
fn a_variable_without_its_name_or_a_count_that_isnt_one_is_refused() {
    let bad = file(&[&ONE[..], &["\t0"]].concat(), &[1.0]);
    assert_eq!(refused(&bad), "bad variable line \"\\t0\"");
    let missing = file(&ONE, &[1.0]);
    assert_eq!(refused(&missing), "expected 1 variables, found 0");
    let mut no_points = ONE.to_vec();
    no_points.retain(|l| !l.starts_with("No. Points"));
    let headless = file(
        &[&no_points[..], &["\t0\tv(out)\tvoltage"]].concat(),
        &[1.0],
    );
    assert!(refused(&headless).starts_with("bad header: "));
}

#[test]
fn a_plot_whose_size_overflows_or_whose_data_is_short_is_refused() {
    let huge = file(
        &[
            "Plotname: x",
            "No. Variables: 1",
            &format!("No. Points: {}", usize::MAX / 4),
            "Variables:",
            "\t0\tv(out)\tvoltage",
        ],
        &[],
    );
    assert_eq!(refused(&huge), "a plot too large to read");
    let mut short = file(&[&ONE[..], &["\t0\tv(out)\tvoltage"]].concat(), &[1.0]);
    short.pop();
    assert_eq!(refused(&short), "truncated data");
}

#[test]
fn a_later_field_replaces_an_earlier_one_and_names_are_lower_case() {
    let data = file(
        &[
            "Plotname: First",
            "Flags: real",
            "No. Variables: 1",
            "No. Points: 2",
            "No. Points: 1",
            "Plotname: Second",
            "Variables:",
            "\t0\tV(OUT)\tvoltage",
        ],
        &[0.25],
    );
    let plots = read(&data).unwrap();
    assert_eq!(plots.len(), 1);
    assert_eq!((plots[0].name.as_str(), plots[0].points), ("Second", 1));
    assert_eq!(plots[0].variables[0].name, "v(out)");
    assert_eq!(plots[0].variables[0].kind, "voltage");
    assert_eq!(plots[0].real("v(out)"), Some(vec![0.25]));
    assert_eq!(plots[0].real("v(in)"), None);
    assert!(matches!(plots[0].vector(0), Vector::Real(v) if v == [0.25]));
}

#[test]
fn headers_match_read_without_decoding_samples() {
    let mut two = file(
        &[
            "Plotname: Operating Point",
            "Flags: real",
            "No. Variables: 1",
            "No. Points: 1",
            "Variables:",
            "\t0\tv(out)\tvoltage",
        ],
        &[0.9],
    );
    two.extend_from_slice(&file(
        &[
            "Plotname: Transient Analysis",
            "Flags: real",
            "No. Variables: 2",
            "No. Points: 3",
            "Variables:",
            "\t0\ttime\ttime",
            "\t1\tv(out)\tvoltage",
        ],
        &[0.0, 0.0, 1e-9, 0.5, 2e-9, 1.0],
    ));
    assert_eq!(
        headers(&two).unwrap(),
        vec![
            PlotHeader {
                name: "Operating Point".into(),
                variables: 1,
                points: 1,
            },
            PlotHeader {
                name: "Transient Analysis".into(),
                variables: 2,
                points: 3,
            },
        ]
    );
    let mut short = two;
    short.pop();
    assert_eq!(headers(&short).unwrap_err().0, "truncated data");
}
