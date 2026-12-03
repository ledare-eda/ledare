// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reads ngspice's binary raw files into their plots' named vectors: each
//! plot an ASCII header that names its
//! variables, then for every point one little-endian float64 per variable,
//! or two, its real and imaginary parts, where the plot is complex.
//!
//! The crate `raw_plot`, for the tools that show what a simulation saved
//! (the spec views' curves, ledare/view/spec); the solver's kernel, which
//! checks a plot's header as it normalizes it (ledare/sim/solver), never
//! depends on it, so that an edit here reruns no simulation
//! (decisions/netlists_and_simulation.md, "ngspice's raw plots are read for
//! the tools by the crate `raw_plot` of ledare/sim, ...").

use std::fmt;

/// Why a raw file can't be read, in the words of a `RawFileError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawError(pub String);

impl fmt::Display for RawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RawError {}

/// A variable of a plot: its name in lower case, as ngspice writes it,
/// `v(out)`, `i(vvdd)`, `frequency`, and its type, `voltage`, `current`,
/// `frequency`, `time`, as the header gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub kind: String,
}

/// One plot of a raw file: its name, "AC Analysis", its variables in the
/// file's order, the first the independent one where it has one, and its
/// points' values.
#[derive(Clone, Debug, PartialEq)]
pub struct Plot {
    pub name: String,
    pub complex: bool,
    pub variables: Vec<Variable>,
    pub points: usize,
    values: Vec<f64>,
}

/// A vector's values: real, or of a complex plot, each its real and
/// imaginary parts.
#[derive(Clone, Debug, PartialEq)]
pub enum Vector {
    Real(Vec<f64>),
    Complex(Vec<(f64, f64)>),
}

impl Plot {
    /// The index of the variable `name`, in lower case.
    pub fn index(&self, name: &str) -> Option<usize> {
        let name = name.to_ascii_lowercase();
        self.variables.iter().position(|v| v.name == name)
    }

    /// The values of the variable at `index`.
    pub fn vector(&self, index: usize) -> Vector {
        let width = self.variables.len() * if self.complex { 2 } else { 1 };
        if self.complex {
            Vector::Complex(
                (0..self.points)
                    .map(|p| {
                        let at = p * width + 2 * index;
                        (self.values[at], self.values[at + 1])
                    })
                    .collect(),
            )
        } else {
            Vector::Real(
                (0..self.points)
                    .map(|p| self.values[p * width + index])
                    .collect(),
            )
        }
    }

    /// The real values of the variable `name`: of a complex plot, their real
    /// parts, as the independent variable's are.
    pub fn real(&self, name: &str) -> Option<Vec<f64>> {
        let index = self.index(name)?;
        Some(match self.vector(index) {
            Vector::Real(values) => values,
            Vector::Complex(values) => values.into_iter().map(|(re, _)| re).collect(),
        })
    }
}

/// A header's fields in their order, its variables, and where its data
/// begins.
type Header = (Vec<(String, String)>, Vec<Variable>, usize);

/// The header's fields and variables, and where its data begins.
fn header(data: &[u8], mut offset: usize) -> Result<Header, RawError> {
    let mut fields = Vec::new();
    let mut variables = Vec::new();
    let mut in_variables = false;
    loop {
        let Some(end) = data[offset..].iter().position(|&b| b == b'\n') else {
            return Err(RawError("unterminated header".to_string()));
        };
        let line = String::from_utf8_lossy(&data[offset..offset + end]).into_owned();
        offset += end + 1;
        if line.starts_with("Binary:") {
            return Ok((fields, variables, offset));
        }
        if line.starts_with("Values:") {
            return Err(RawError("ASCII raw files are not supported".to_string()));
        }
        if in_variables && (line.starts_with('\t') || line.starts_with(' ')) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                return Err(RawError(format!("bad variable line {line:?}")));
            }
            variables.push(Variable {
                name: parts[1].to_ascii_lowercase(),
                kind: parts.get(2).copied().unwrap_or("").to_string(),
            });
            continue;
        }
        in_variables = false;
        let (key, value) = line.split_once(':').unwrap_or((&line, ""));
        let key = key.trim().to_string();
        if key == "Variables" {
            in_variables = true;
        }
        fields.push((key, value.trim().to_string()));
    }
}

/// Header metadata of one plot in a binary raw file, read without decoding
/// its sample values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlotHeader {
    pub name: String,
    pub variables: usize,
    pub points: usize,
}

/// One plot's parsed header, dimensions, data start offset and byte length.
type PlotMeta = (String, bool, Vec<Variable>, usize, usize, usize);

fn plot_meta(data: &[u8], offset: usize) -> Result<PlotMeta, RawError> {
    let (fields, variables, start) = header(data, offset)?;
    // A later field replaces an earlier one of its name.
    let field = |key: &str| {
        fields
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let count = field("No. Variables").and_then(|v| v.parse::<usize>().ok());
    let points = field("No. Points").and_then(|v| v.parse::<usize>().ok());
    let (Some(count), Some(points)) = (count, points) else {
        return Err(RawError(format!("bad header: {fields:?}")));
    };
    if variables.len() != count {
        return Err(RawError(format!(
            "expected {count} variables, found {}",
            variables.len()
        )));
    }
    let complex = field("Flags").is_some_and(|flags| flags.contains("complex"));
    let width = count * if complex { 2 } else { 1 };
    let size = points
        .checked_mul(width)
        .and_then(|n| n.checked_mul(8))
        .ok_or_else(|| RawError("a plot too large to read".to_string()))?;
    if start + size > data.len() {
        return Err(RawError("truncated data".to_string()));
    }
    Ok((
        field("Plotname").unwrap_or("").to_string(),
        complex,
        variables,
        points,
        start,
        size,
    ))
}

/// The headers of every plot in a binary raw file, validating each plot's
/// header and byte length without decoding its float64 samples.
pub fn headers(data: &[u8]) -> Result<Vec<PlotHeader>, RawError> {
    let mut out = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        if data[offset..].iter().all(u8::is_ascii_whitespace) {
            break;
        }
        let (name, _, variables, points, start, size) = plot_meta(data, offset)?;
        offset = start + size;
        out.push(PlotHeader {
            name,
            variables: variables.len(),
            points,
        });
    }
    Ok(out)
}

/// Where one plot of a binary raw file lies, read from its header without
/// decoding its values: its name, whether it is complex, its variables, its
/// points, and its values' bytes, `data[start..start + length]`, for every
/// point one little-endian float64 per variable, or two of a complex plot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlotLayout {
    pub name: String,
    pub complex: bool,
    pub variables: Vec<Variable>,
    pub points: usize,
    pub start: usize,
    pub length: usize,
}

/// Where every plot of a binary raw file lies, validating each plot's header
/// and byte length without decoding its float64 samples.
pub fn layouts(data: &[u8]) -> Result<Vec<PlotLayout>, RawError> {
    let mut out = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        if data[offset..].iter().all(u8::is_ascii_whitespace) {
            break;
        }
        let (name, complex, variables, points, start, length) = plot_meta(data, offset)?;
        offset = start + length;
        out.push(PlotLayout {
            name,
            complex,
            variables,
            points,
            start,
            length,
        });
    }
    Ok(out)
}

/// The plots of a binary raw file's contents.
pub fn read(data: &[u8]) -> Result<Vec<Plot>, RawError> {
    let mut plots = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        if data[offset..].iter().all(u8::is_ascii_whitespace) {
            break;
        }
        let (name, complex, variables, points, start, size) = plot_meta(data, offset)?;
        let values = data[start..start + size]
            .chunks_exact(8)
            .map(|bytes| f64::from_le_bytes(bytes.try_into().unwrap_or([0; 8])))
            .collect();
        offset = start + size;
        plots.push(Plot {
            name,
            complex,
            variables,
            points,
            values,
        });
    }
    Ok(plots)
}

#[cfg(test)]
mod tests {
    use super::{RawError, Vector, read};

    /// A raw plot of `variables` and their values point by point.
    fn plot(
        name: &str,
        flags: &str,
        variables: &[(&str, &str)],
        values: &[f64],
        points: usize,
    ) -> Vec<u8> {
        let mut out = format!(
            "Title: * test\nDate: now\nPlotname: {name}\nFlags: {flags}\nNo. Variables: {}\nNo. Points: {points}\nVariables:\n",
            variables.len()
        );
        for (i, (variable, kind)) in variables.iter().enumerate() {
            out.push_str(&format!("\t{i}\t{variable}\t{kind}\n"));
        }
        out.push_str("Binary:\n");
        let mut bytes = out.into_bytes();
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn a_real_plot_gives_each_vector_by_its_name() {
        let data = plot(
            "Transient Analysis",
            "real",
            &[("time", "time"), ("V(out)", "voltage")],
            &[0.0, 1.0, 1e-9, 0.5, 2e-9, 0.25],
            3,
        );
        let plots = read(&data).expect("a plot");
        assert_eq!(plots.len(), 1);
        let found = &plots[0];
        assert_eq!(found.name, "Transient Analysis");
        assert!(!found.complex);
        assert_eq!(found.variables[1].name, "v(out)");
        assert_eq!(found.variables[1].kind, "voltage");
        assert_eq!(found.real("time"), Some(vec![0.0, 1e-9, 2e-9]));
        assert_eq!(found.real("V(OUT)"), Some(vec![1.0, 0.5, 0.25]));
        assert_eq!(found.real("v(in)"), None);
    }

    #[test]
    fn a_complex_plot_interleaves_real_and_imaginary_parts() {
        let data = plot(
            "AC Analysis",
            "complex",
            &[("frequency", "frequency grid=3"), ("v(out)", "voltage")],
            &[1.0, 0.0, 10.0, -1.0, 10.0, 0.0, 3.0, 4.0],
            2,
        );
        let plots = read(&data).expect("a plot");
        let found = &plots[0];
        assert!(found.complex);
        assert_eq!(found.variables[0].kind, "frequency");
        assert_eq!(found.real("frequency"), Some(vec![1.0, 10.0]));
        assert_eq!(
            found.vector(1),
            Vector::Complex(vec![(10.0, -1.0), (3.0, 4.0)])
        );
    }

    #[test]
    fn plots_follow_one_another_in_one_file() {
        let mut data = plot(
            "Operating Point",
            "real",
            &[("v(out)", "voltage")],
            &[0.9],
            1,
        );
        data.extend(plot(
            "DC transfer characteristic",
            "real",
            &[("v-sweep", "voltage"), ("v(out)", "voltage")],
            &[0.0, 0.1, 1.0, 0.2],
            2,
        ));
        data.extend_from_slice(b"\n");
        let plots = read(&data).expect("two plots");
        assert_eq!(plots.len(), 2);
        assert_eq!(plots[1].real("v(out)"), Some(vec![0.1, 0.2]));
    }

    #[test]
    fn a_layout_places_each_plots_values_in_the_file() {
        let mut data = plot("Operating Point", "real", &[("v(a)", "voltage")], &[0.5], 1);
        let first = data.len();
        data.extend(plot(
            "AC Analysis",
            "complex",
            &[("frequency", "frequency grid=3"), ("v(a)", "voltage")],
            &[1.0, 0.0, 2.0, -1.0],
            1,
        ));
        let found = super::layouts(&data).expect("two layouts");
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].start + found[0].length), first);
        assert_eq!(found[0].length, 8);
        assert!(found[1].complex);
        assert_eq!(found[1].variables[0].kind, "frequency");
        assert_eq!(found[1].length, 32);
        assert_eq!(found[1].start + found[1].length, data.len());
    }

    #[test]
    fn a_wrong_count_or_truncated_data_is_refused() {
        let mut wrong = String::from_utf8(plot(
            "AC Analysis",
            "real",
            &[("v(out)", "voltage")],
            &[],
            0,
        ))
        .expect("text");
        wrong = wrong.replace("No. Variables: 1", "No. Variables: 2");
        assert_eq!(
            read(wrong.as_bytes()),
            Err(RawError("expected 2 variables, found 1".to_string()))
        );
        let short = plot(
            "Transient Analysis",
            "real",
            &[("time", "time"), ("v(out)", "voltage")],
            &[0.0, 1.0, 1e-9],
            2,
        );
        assert_eq!(read(&short), Err(RawError("truncated data".to_string())));
        let ascii = b"Plotname: x\nNo. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(a)\tvoltage\nValues:\n0 1\n";
        assert_eq!(
            read(ascii),
            Err(RawError("ASCII raw files are not supported".to_string()))
        );
        assert_eq!(
            read(b"Plotname: x\nNo. Variables: 1\n"),
            Err(RawError("unterminated header".to_string()))
        );
        let no_points = plot("x", "real", &[("v(a)", "voltage")], &[], 0);
        let broken = String::from_utf8(no_points)
            .expect("text")
            .replace("No. Points: 0", "No. Points: many");
        assert!(read(broken.as_bytes()).is_err_and(|e| e.0.starts_with("bad header")));
    }
}
