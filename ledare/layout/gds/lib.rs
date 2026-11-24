//! GDS files: read and written on a crate from crates.io, so that the
//! format's subtleties, the reals' encoding, the records' lengths and
//! padding and the polygons past one record, are that crate's
//! (docs/proposals/layout_in_rust.md, Decided 10). This crate knows nothing
//! of Ledare's cells.
//!
//! One module, `stream`, names the crate, gdsii
//! (decisions/layout_library.md, "GDS is read and written by the gdsii
//! crate, ..."), so that another can take its place by a change to that
//! module alone. What a file holds is a [`Gds`], its records as parsed,
//! which, for now, can only be written again: the records from its HEADER
//! to its ENDLIB, each as gdsii encodes it. That is not the file's bytes in
//! general: what follows the ENDLIB is dropped, and a record that its
//! writer encoded otherwise than gdsii does is written in gdsii's form. On
//! every block's GDS, as drawn and as filled, it is the same bytes, which
//! framework_tests' round trip holds.

mod stream;

#[cfg(test)]
mod tests;

use std::fmt;

/// A GDS file as read: its records, from its HEADER to its ENDLIB, which
/// borrow the bytes that they were read from.
pub struct Gds<'data> {
    records: stream::Records<'data>,
}

/// Why a file can't be read, or a [`Gds`] written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl Error {
    fn new(message: String) -> Self {
        Self { message }
    }
}

/// Reads the GDS file that `bytes` hold, from its HEADER to its ENDLIB.
/// Anything after the ENDLIB, such as the zeros that pad some writers'
/// files to a block, is no record and isn't kept.
///
/// # Errors
///
/// Where the bytes aren't a GDS file: a record cut short, a record out of
/// its place, or a file that ends before its ENDLIB.
pub fn read(bytes: &[u8]) -> Result<Gds<'_>, Error> {
    Ok(Gds {
        records: stream::read(bytes)?,
    })
}

impl Gds<'_> {
    /// The records written again in their order, from the HEADER to the
    /// ENDLIB, each as gdsii encodes it (see the crate's documentation for
    /// when that isn't the bytes that were read).
    ///
    /// # Errors
    ///
    /// Where a record's value has no encoding in GDS, as a magnification
    /// past what an 8-byte real holds; a file that was read has none.
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        stream::write(&self.records)
    }
}
