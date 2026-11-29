// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The one module that names the GDS crate, gdsii: the framing of a file's
//! records, which its record iterator reads, and the conversion of an
//! 8-byte real to and from an `f64`. Another crate takes gdsii's place by a
//! change to this module alone.
//!
//! gdsii's iterator reads each record's header and checks that its payload
//! fits its data type, but stops without an error at a record type that it
//! doesn't know, such as LIBDIRSIZE, SRFNAME or LIBSECUR, and gives a
//! string without the NULs that pad it. So the framing keeps each record's
//! offset and its payload's bytes as the file has them, and past a record
//! that gdsii doesn't know reads its header itself and starts gdsii again
//! after it; the grammar (`records`) then judges every record.

use gdsii::reader::{RecordBody, RecordIter};
use gdsii::{DataType, GdsEightByteReal};

use crate::{Error, Real};

/// The most points that one XY record holds, as gdsii counts them.
pub(crate) const MAX_XY_POINTS: usize = gdsii::MAX_XY_POINTS_PER_RECORD;

/// A record as the file frames it: where it starts, its type, its data type
/// and its payload's bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Framed<'a> {
    pub(crate) offset: usize,
    pub(crate) record_type: u8,
    pub(crate) data_type: u8,
    pub(crate) payload: &'a [u8],
}

fn unreadable(offset: usize, message: impl std::fmt::Display) -> Error {
    Error::new(format!("not a GDS file: {message}, at byte {offset}"))
}

/// The file's records, from its first to its ENDLIB, and the offset after
/// the last one read. What follows the ENDLIB isn't read.
pub(crate) fn frame(bytes: &[u8]) -> Result<(Vec<Framed<'_>>, usize), Error> {
    let mut records = Vec::new();
    let mut offset = 0;
    loop {
        for record in RecordIter::new(&bytes[offset..]) {
            let record = record.map_err(|error| unreadable(offset, error))?;
            let length = usize::from(record.header.length().get());
            let record_type = record.header.record_type() as u8;
            records.push(Framed {
                offset,
                record_type,
                data_type: record.header.data_type() as u8,
                payload: &bytes[offset + 4..offset + length],
            });
            offset += length;
            if record_type == crate::records::ENDLIB {
                return Ok((records, offset));
            }
        }
        // gdsii stopped: the file ends, or a record's type or data type is
        // one that gdsii doesn't know, which the grammar judges.
        let rest = &bytes[offset..];
        if rest.len() < 4 {
            return Err(unreadable(offset, "the file ends before its ENDLIB"));
        }
        let length = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
        if length < 4 || length > rest.len() {
            return Err(unreadable(
                offset,
                format!("a record of {length} bytes where {} remain", rest.len()),
            ));
        }
        records.push(Framed {
            offset,
            record_type: rest[2],
            data_type: rest[3],
            payload: &rest[4..length],
        });
        offset += length;
    }
}

impl Real {
    /// The real's value, the nearest `f64` where it has more digits than an
    /// `f64` holds.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        let bytes = self.bytes();
        // Eight bytes are always one 8-byte real.
        match RecordBody::try_from((DataType::EightByteReal, &bytes[..])) {
            Ok(RecordBody::EightByteReal([real])) => f64::from(*real),
            _ => f64::NAN,
        }
    }

    /// The real that holds `value`: exactly, where it is zero or its
    /// magnitude is within the reals' range, base-16 exponents of -64 to 63,
    /// about 5.4e-79 to 7.2e75, as an `f64`'s 53-bit fraction fits a real's
    /// 56 bits.
    ///
    /// # Errors
    ///
    /// Where `value` isn't finite, or is outside that range, as `f64::MAX`
    /// and `1e-300` are: no real holds them.
    pub fn from_f64(value: f64) -> Result<Self, Error> {
        GdsEightByteReal::try_from(value)
            .map(|real| Self::from_bytes(real.raw()))
            .map_err(|_| Error::new(format!("{value} has no GDS real")))
    }
}
