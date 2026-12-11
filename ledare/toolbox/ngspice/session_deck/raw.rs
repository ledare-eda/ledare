// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! ngspice's raw files, of any name and any number of plots, binary or
//! text, each plot written as an Arrow file through the writer that the
//! solver's kernel uses (`waveforms_write`), its vectors named as ngspice
//! names them. A file that ends within a plot, as one that ngspice was
//! killed while it wrote, gives the points that it holds whole.
//!
//! A plot that ngspice wrote unpadded (`Flags: ... unpadded`, as where its
//! vectors are of different lengths and padding is off) is refused: each
//! point holds a value of only those vectors that reach it, and the header
//! states no vector's length, so no value's vector can be told for sure,
//! and a value must never land in another vector's column. The plots before
//! a plot that can't be read are kept.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::Path;

use waveforms_write::{Plot, Vector, write_points_with};

/// The schema's metadata key that names the raw file and the plot that an
/// Arrow file was written of, `out.raw, plot 0`: so that no reader takes it
/// for a pool's, whose vectors Ledare names.
pub const SOURCE_KEY: &str = "ledare.session_deck.source";

/// A plot of a raw file, read: its header's name, flags and vectors, the
/// points that its header declares, the points that the file holds whole,
/// and its values, laid out as a binary raw file lays them out, a point's
/// values one after another, each a little-endian float64, two of a
/// complex plot's vector.
#[derive(Clone, Debug, PartialEq)]
pub struct RawPlot {
    pub name: String,
    pub complex: bool,
    /// Each vector's name and its type, as the header gives them.
    pub vectors: Vec<(String, String)>,
    pub declared: usize,
    pub points: usize,
    pub values: Vec<u8>,
}

impl RawPlot {
    /// The bytes of a point's values.
    fn row(&self) -> usize {
        self.vectors.len() * if self.complex { 16 } else { 8 }
    }
}

/// What a header holds before its values.
struct Header {
    name: String,
    complex: bool,
    vectors: Vec<(String, String)>,
    points: usize,
    binary: bool,
    /// Where its values begin.
    start: usize,
}

/// The header that begins at `offset` of `data`, read line by line to its
/// line `Binary:` or `Values:`.
fn header(data: &[u8], mut offset: usize) -> Result<Header, String> {
    let mut name = String::new();
    let mut complex = false;
    let mut unpadded = false;
    let mut declared: Option<usize> = None;
    let mut points: Option<usize> = None;
    let mut vectors = Vec::new();
    let mut listing = false;
    loop {
        let Some(end) = data[offset..].iter().position(|&byte| byte == b'\n') else {
            return Err("its header ends before its line Binary: or Values:".to_string());
        };
        let line = String::from_utf8_lossy(&data[offset..offset + end]);
        let line = line.trim_end_matches('\r');
        offset += end + 1;
        if listing && line.starts_with([' ', '\t']) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                [_, vector, kind, ..] => vectors.push((vector.to_string(), kind.to_string())),
                [_, vector] => vectors.push((vector.to_string(), String::new())),
                _ => return Err(format!("its variable line {line:?} names no vector")),
            }
            continue;
        }
        listing = false;
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.trim();
        match key.trim() {
            "Plotname" => name = value.to_string(),
            "Flags" => {
                complex = value.split_whitespace().any(|flag| flag == "complex");
                unpadded = value.split_whitespace().any(|flag| flag == "unpadded");
            }
            "No. Variables" => declared = value.parse().ok(),
            "No. Points" => points = value.parse().ok(),
            "Variables" => listing = true,
            "Binary" | "Values" => {
                let binary = key.trim() == "Binary";
                if unpadded {
                    return Err(format!(
                        "{name:?} is unpadded (Flags: {}): its vectors are of different \
                         lengths, which the file doesn't state, so its values can't be told \
                         apart; write vectors of one length to a file, a scalar to a file of \
                         its own",
                        if complex {
                            "complex unpadded"
                        } else {
                            "real unpadded"
                        }
                    ));
                }
                let (Some(declared), Some(points)) = (declared, points) else {
                    return Err("its header gives no number of variables or of points".to_string());
                };
                if declared != vectors.len() {
                    return Err(format!(
                        "its header declares {declared} variables and lists {}",
                        vectors.len()
                    ));
                }
                return Ok(Header {
                    name,
                    complex,
                    vectors,
                    points,
                    binary,
                    start: offset,
                });
            }
            _ => {}
        }
    }
}

/// The plots of a raw file's contents, in order, and of a file that ends
/// within a plot, that plot's whole points, as the last; and why the plot
/// after the last that it gives can't be read, where one can't, which ends
/// the file's reading, as where the next plot begins is then unknown.
pub fn read(data: &[u8]) -> (Vec<RawPlot>, Option<String>) {
    let mut plots = Vec::new();
    let mut offset = 0;
    while offset < data.len() && !data[offset..].iter().all(u8::is_ascii_whitespace) {
        let index = plots.len();
        let found = match header(data, offset) {
            Ok(found) => found,
            Err(error) => return (plots, Some(format!("plot {index}: {error}"))),
        };
        let (plot, next) = if found.binary {
            binary(data, found)
        } else {
            match text(data, found) {
                Ok(read) => read,
                Err(error) => return (plots, Some(format!("plot {index}: {error}"))),
            }
        };
        let cut = plot.points < plot.declared;
        plots.push(plot);
        if cut {
            break;
        }
        offset = next;
    }
    (plots, None)
}

/// A binary plot's whole points, and where the next plot begins.
fn binary(data: &[u8], found: Header) -> (RawPlot, usize) {
    let mut plot = RawPlot {
        name: found.name,
        complex: found.complex,
        vectors: found.vectors,
        declared: found.points,
        points: 0,
        values: Vec::new(),
    };
    let row = plot.row();
    let available = data.len() - found.start;
    // A plot of no vectors has no values, whatever its points.
    plot.points = available
        .checked_div(row)
        .map_or(found.points, |whole| found.points.min(whole));
    let end = found.start + plot.points * row;
    plot.values = data[found.start..end].to_vec();
    (plot, end)
}

/// A text plot's whole points, and where the next plot begins: each point
/// its index and then a value of each vector, `re,im` of a complex plot's,
/// on lines that begin with whitespace, and an empty line.
fn text(data: &[u8], found: Header) -> Result<(RawPlot, usize), String> {
    let mut plot = RawPlot {
        name: found.name,
        complex: found.complex,
        vectors: found.vectors,
        declared: found.points,
        points: 0,
        values: Vec::new(),
    };
    let width = plot.vectors.len();
    let mut offset = found.start;
    let mut words: Vec<String> = Vec::new();
    while offset < data.len() && plot.points < plot.declared {
        let end = data[offset..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(data.len(), |at| offset + at + 1);
        let line = String::from_utf8_lossy(&data[offset..end]);
        // ngspice ends each point with an empty line; the next plot's
        // header begins with a word.
        if !(line.starts_with([' ', '\t']) || line.trim().is_empty()) {
            break;
        }
        offset = end;
        // A line cut short by the file's end holds no whole value.
        if !line.ends_with('\n') {
            break;
        }
        words.extend(line.split_whitespace().map(str::to_string));
        while words.len() > width && plot.points < plot.declared {
            for word in &words[1..=width] {
                push(&mut plot.values, word, plot.complex)?;
            }
            words.drain(..=width);
            plot.points += 1;
        }
    }
    Ok((plot, offset))
}

/// Appends `word`'s value, or of a complex plot its two parts, as a binary
/// raw file holds them.
fn push(values: &mut Vec<u8>, word: &str, complex: bool) -> Result<(), String> {
    let number = |text: &str| {
        text.parse::<f64>()
            .map_err(|_| format!("{word:?} isn't a value"))
    };
    if complex {
        let (real, imaginary) = word
            .split_once(',')
            .ok_or_else(|| format!("{word:?} isn't a complex value, re,im"))?;
        values.extend_from_slice(&number(real)?.to_le_bytes());
        values.extend_from_slice(&number(imaginary)?.to_le_bytes());
    } else {
        values.extend_from_slice(&number(word)?.to_le_bytes());
    }
    Ok(())
}

/// An Arrow file written of a raw file's plot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    /// The raw file's name in the run's directory, and the Arrow file's in
    /// its output's.
    pub raw: String,
    pub arrow: String,
    pub plot: String,
    pub complex: bool,
    pub vectors: usize,
    pub points: usize,
    pub declared: usize,
}

/// The name of the Arrow file of plot `index` of the raw file whose name
/// without `.raw` is `stem`: `<stem>.arrow` of a file of one plot, read
/// whole, `<stem>.<index>.arrow` of each plot of any other.
pub fn arrow_name(stem: &str, index: usize, numbered: bool) -> String {
    if numbered {
        format!("{stem}.{index}.arrow")
    } else {
        format!("{stem}.arrow")
    }
}

/// Writes each plot of the raw file `name`, whose contents are `data`, from
/// its plot `from` on, the plots before it an earlier run's, that reads as
/// an Arrow file in `output` ([`arrow_name`]), none of a name that `written`
/// holds, which it adds each that it writes to, telling `note` of each
/// before it creates the file (`false`) and after it wrote it whole
/// (`true`); and
/// says why a plot wasn't written, the file not read whole, or no plot read
/// at all, where one wasn't.
pub fn convert(
    name: &str,
    data: &[u8],
    from: usize,
    output: &Path,
    written: &mut HashSet<String>,
    note: &mut dyn FnMut(&str, bool) -> Result<(), String>,
) -> (Vec<Converted>, Option<String>) {
    let (plots, unread) = read(data);
    let numbered = plots.len() != 1 || unread.is_some() || from > 0;
    let stem = name.strip_suffix(".raw").unwrap_or(name);
    let mut converted = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    if plots.len() <= from && unread.is_none() {
        problems.push(if from == 0 {
            "it holds no plot".to_string()
        } else {
            format!("it holds no plot after the {from} of an earlier run")
        });
    }
    problems.extend(unread);
    for (index, found) in plots.iter().enumerate().skip(from) {
        let arrow = arrow_name(stem, index, numbered);
        if written.contains(&arrow) {
            problems.push(format!(
                "plot {index}'s file {arrow} is another raw file's too; rename one"
            ));
            continue;
        }
        let path = output.join(&arrow);
        let wrote = note(&arrow, false)
            .and_then(|()| write(found, &format!("{name}, plot {index}"), &path))
            .and_then(|()| note(&arrow, true));
        match wrote {
            Ok(()) => {
                written.insert(arrow.clone());
                converted.push(Converted {
                    raw: name.to_string(),
                    arrow,
                    plot: found.name.clone(),
                    complex: found.complex,
                    vectors: found.vectors.len(),
                    points: found.points,
                    declared: found.declared,
                });
            }
            Err(error) => problems.push(format!("plot {index}: {error}")),
        }
    }
    let problem = (!problems.is_empty()).then(|| format!("{name}: {}", problems.join("; ")));
    (converted, problem)
}

/// The number of plots that `data` holds whole, where it reads whole, every
/// plot of every point that its header declares; else none.
pub fn whole_plots(data: &[u8]) -> Option<usize> {
    let (plots, unread) = read(data);
    (unread.is_none() && plots.iter().all(|plot| plot.points == plot.declared))
        .then_some(plots.len())
}

/// Writes `found` as an Arrow file at `path`, its source `source`.
fn write(found: &RawPlot, source: &str, path: &Path) -> Result<(), String> {
    let plot = Plot {
        name: found.name.clone(),
        complex: found.complex,
        vectors: found
            .vectors
            .iter()
            .map(|(vector, kind)| Vector {
                name: vector.clone(),
                kind: kind.clone(),
                unit: String::new(),
            })
            .collect(),
    };
    let file = File::create(path).map_err(|error| error.to_string())?;
    let wrote = write_points_with(
        &plot,
        &[(SOURCE_KEY, source)],
        found.points,
        found.values.as_slice(),
        file,
    )
    .map_err(|error| error.0)
    .and_then(|file| file.sync_all().map_err(|error| error.to_string()));
    // No file is left of a plot that wasn't written whole.
    if wrote.is_err() {
        let _ = fs::remove_file(path);
    }
    wrote
}
