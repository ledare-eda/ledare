//! The one module that names the GDS crate, gdsii: a file's records as its
//! parser's events, and its writer, which writes them back. Another crate
//! takes gdsii's place by a change to this module alone.

use crate::Error;

/// A file's records, as gdsii's parser reads them: one event for the
/// library's header, each structure's beginning and end, each element with
/// its records, each property and the ENDLIB.
pub(crate) struct Records<'data> {
    events: Vec<gdsii::parser::GdsEvent<'data>>,
}

pub(crate) fn read(bytes: &[u8]) -> Result<Records<'_>, Error> {
    let events = gdsii::parser::GdsParser::new(bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| Error::new(format!("not a GDS file: {error}")))?;
    Ok(Records { events })
}

pub(crate) fn write(records: &Records<'_>) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    // A polygon of more than 8,190 points spans several XY records, as
    // gdstk and KLayout write it; without this, gdsii refuses to write one.
    let mut writer = gdsii::writer::GdsWriter::new(&mut bytes).with_multi_xy(true);
    for event in &records.events {
        writer
            .write_event(event)
            .map_err(|error| Error::new(format!("can't write the GDS: {error}")))?;
    }
    Ok(bytes)
}
