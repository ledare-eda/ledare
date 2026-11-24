//! The GDS view (docs/proposals/layout_in_rust.md, "The GDS view"): a GDS
//! file, read through ledare/layout/gds and nothing of Ledare's cells, written
//! as one HTML page that shows it, or as a fragment of one view for another
//! page to embed. The page holds its style, its data and its script inline
//! and loads nothing, so that it opens from `bazel-bin` in a browser and
//! shows inline in a T3 Code reply.
//!
//! [`data`] decides what the page shows, [`json`] writes it as the script
//! reads it, and [`html`] writes the fragment and the page; the script,
//! gds_view.js, draws what the data says.

pub mod data;
pub mod html;
pub mod json;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

/// What `gds_view` is asked: the GDS file to read, the file to write, and
/// how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    pub input: PathBuf,
    pub output: PathBuf,
    /// Whether to write the view alone, without a page around it.
    pub fragment: bool,
    pub options: html::Options,
}

/// The usage that `gds_view` prints where its arguments don't read.
pub const USAGE: &str = "usage: gds_view <file.gds> --output=<page.html> \
     [--fragment] [--id=<id>] [--height=<px>] [--style=klayout]";

/// The height of a view in CSS pixels where `--height` doesn't give one.
pub const DEFAULT_HEIGHT: u32 = 600;

/// Reads `gds_view`'s arguments, the program's name left out.
///
/// # Errors
///
/// Where an argument doesn't read: an unknown option, a second input, no
/// input or output, an id that a CSS selector can't name, a height that
/// isn't a positive whole number, or a style that the script hasn't.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut fragment = false;
    let mut id = None;
    let mut height = DEFAULT_HEIGHT;
    let mut style = html::STYLES[0].to_owned();
    for argument in arguments {
        if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(PathBuf::from(value));
        } else if argument == "--fragment" {
            fragment = true;
        } else if let Some(value) = argument.strip_prefix("--id=") {
            if !html::valid_id(value) {
                return Err(format!(
                    "--id={value}: an id is a letter, then letters, digits, - and _"
                ));
            }
            id = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--height=") {
            height = value
                .parse()
                .ok()
                .filter(|&height| height > 0)
                .ok_or_else(|| {
                    format!("--height={value}: a height is a positive whole number of pixels")
                })?;
        } else if let Some(value) = argument.strip_prefix("--style=") {
            if !html::STYLES.contains(&value) {
                return Err(format!(
                    "--style={value}: the styles are {}",
                    html::STYLES.join(", ")
                ));
            }
            value.clone_into(&mut style);
        } else if argument.starts_with("--") || input.is_some() {
            return Err(format!("{argument}: not an argument of gds_view"));
        } else {
            input = Some(PathBuf::from(argument));
        }
    }
    let input = input.ok_or("no GDS file named")?;
    let output = output.ok_or("no --output")?;
    Ok(Arguments {
        input,
        output,
        fragment,
        options: html::Options { id, height, style },
    })
}

/// The view of the GDS file that `bytes` hold, named `path`: a page, or with
/// `fragment` the view alone.
///
/// # Errors
///
/// Where the bytes aren't a GDS file, or its hierarchy can't be drawn
/// through ([`data::data`]).
pub fn view(
    bytes: &[u8],
    path: &Path,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    let library = gds::read(bytes).map_err(|error| error.to_string())?;
    let data = data::data(&library).map_err(|error| error.to_string())?;
    let id = options.id.clone().unwrap_or_else(|| {
        let height = options.height.to_le_bytes();
        html::default_id(
            path,
            &html::digest(&[bytes, &height, options.style.as_bytes()]),
        )
    });
    let view = html::fragment(&json::json(&data, &options.style), &id, options);
    if fragment {
        return Ok(view);
    }
    let title = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(html::page(&title, &view))
}
