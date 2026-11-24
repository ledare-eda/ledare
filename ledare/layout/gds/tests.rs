//! The crate on testdata/cells.gds, which write_cells.py wrote with gdstk:
//! read and written back, it is the same bytes; a file cut short, or no
//! GDS at all, is refused.

use crate::read;

const CELLS: &[u8] = include_bytes!("testdata/cells.gds");

/// The types of the file's records in their order, read from the records'
/// headers alone, without the crate: each record is its length in two
/// bytes, which counts its header, then its type and its data's type.
fn record_types(bytes: &[u8]) -> Vec<u8> {
    let mut types = Vec::new();
    let mut at = 0;
    while at + 4 <= bytes.len() {
        let length = usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]));
        if length < 4 {
            break;
        }
        types.push(bytes[at + 2]);
        at += length;
    }
    types
}

const XY: u8 = 0x10;
const ENDLIB: u8 = 0x04;

#[test]
fn a_file_read_and_written_is_the_same_bytes() {
    let gds = read(CELLS).expect("cells.gds reads");
    assert_eq!(gds.write().expect("cells.gds writes"), CELLS);
}

#[test]
fn the_testdata_holds_a_polygon_past_one_record() {
    // So that the round trip above writes the XY records of one polygon
    // that gdstk split, as it writes one of more than 8,190 points.
    let types = record_types(CELLS);
    assert!(
        types.windows(2).any(|pair| pair == [XY, XY]),
        "no element of cells.gds has two XY records"
    );
    assert_eq!(types.last(), Some(&ENDLIB));
}

#[test]
fn what_follows_the_endlib_is_not_kept() {
    let mut padded = CELLS.to_vec();
    padded.extend_from_slice(&[0; 2048]);
    assert_eq!(
        read(&padded)
            .expect("a padded file reads")
            .write()
            .expect("it writes"),
        CELLS
    );
}

#[test]
fn a_file_cut_short_is_refused() {
    // Before its ENDLIB, which is its last four bytes.
    let cut = &CELLS[..CELLS.len() - 4];
    let error = read(cut)
        .err()
        .expect("a file without its ENDLIB is refused");
    assert!(error.to_string().starts_with("not a GDS file: "), "{error}");
    // Within a record.
    assert!(read(&CELLS[..CELLS.len() / 2 + 1]).is_err());
}

#[test]
fn bytes_that_are_no_gds_are_refused() {
    assert!(read(b"not a GDS file").is_err());
    assert!(read(b"").is_err());
}
