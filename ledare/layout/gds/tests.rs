//! The crate on testdata/cells.gds, which write_cells.py wrote with gdstk,
//! and on files that the tests write record by record: read into values
//! that hold what was written, written from them as the same bytes, each
//! of the library header's optional records, an exact real and a layer
//! past 32,767 among them; files that break one rule of the grammar each,
//! refused with that rule's words; and the check, which passes cells.gds,
//! on files that each break one of its rules, and on one that breaks
//! several.

use crate::{
    Array, Boundary, BoxElement, Element, ElementKind, ElementProblem, FileProblem, Horizontal,
    Library, Node, Path, Point, Property, Real, Record, Reference, Units, Vertical, check,
    check_file, read,
};

const CELLS: &[u8] = include_bytes!("testdata/cells.gds");

// ---------------------------------------------------------------------------
// Files written record by record, without the crate.

/// A record: its length, which counts its four-byte header, its type, its
/// data type and its payload.
fn record(record_type: u8, data_type: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 4).expect("a record's length");
    let mut bytes = length.to_be_bytes().to_vec();
    bytes.extend_from_slice(&[record_type, data_type]);
    bytes.extend_from_slice(payload);
    bytes
}

fn int16s(values: &[i16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn int32s(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

/// A string padded with a NUL to an even length.
fn text(value: &str) -> Vec<u8> {
    let mut bytes = value.as_bytes().to_vec();
    if !bytes.len().is_multiple_of(2) {
        bytes.push(0);
    }
    bytes
}

/// Names padded with NULs to fields of 44 bytes each, as REFLIBS and FONTS
/// hold them.
fn fields(names: &[&str]) -> Vec<u8> {
    names
        .iter()
        .flat_map(|name| {
            let mut field = name.as_bytes().to_vec();
            field.resize(44, 0);
            field
        })
        .collect()
}

const DATES: [i16; 12] = [126, 11, 24, 12, 0, 0, 126, 11, 24, 12, 0, 0];
/// 0.001 µm and 1e-9 m per database unit, as gdstk writes them.
const UNITS_1NM: [u8; 16] = [
    0x3E, 0x41, 0x89, 0x37, 0x4B, 0xC6, 0xA7, 0xF0, 0x39, 0x44, 0xB8, 0x2F, 0xA0, 0x9B, 0x5A, 0x54,
];

fn none(record_type: u8) -> Vec<u8> {
    record(record_type, 0, &[])
}

/// A library: `before` and `after` LIBNAME, its UNITS' payload, then a
/// structure `top` of `body`, and `end`, its last records.
fn file_with(before: &[u8], after: &[u8], units: &[u8], body: &[u8], end: &[u8]) -> Vec<u8> {
    [
        record(0x00, 2, &int16s(&[600])),
        record(0x01, 2, &int16s(&DATES)),
        before.to_vec(),
        record(0x02, 6, &text("lib")),
        after.to_vec(),
        record(0x03, 5, units),
        record(0x05, 2, &int16s(&DATES)),
        record(0x06, 6, &text("top")),
        body.to_vec(),
        none(0x07),
        end.to_vec(),
    ]
    .concat()
}

fn file(body: &[u8]) -> Vec<u8> {
    file_with(&[], &[], &UNITS_1NM, body, &none(0x04))
}

/// A boundary on `layer` and `datatype`, as their two bytes hold them, of
/// `points`.
fn boundary(layer: i16, datatype: i16, points: &[i32]) -> Vec<u8> {
    [
        none(0x08),
        record(0x0D, 2, &int16s(&[layer])),
        record(0x0E, 2, &int16s(&[datatype])),
        record(0x10, 3, &int32s(points)),
        none(0x11),
    ]
    .concat()
}

const SQUARE: [i32; 10] = [0, 0, 10, 0, 10, 10, 0, 10, 0, 0];

fn square() -> Vec<u8> {
    boundary(1, 0, &SQUARE)
}

/// A file that reads, and is written again as the same bytes.
fn assert_round_trip(bytes: &[u8]) -> Library {
    let library = read(bytes).expect("the file reads");
    assert_eq!(
        library.write().expect("it writes"),
        bytes,
        "written as it was read"
    );
    assert_eq!(check_file(bytes), [], "and is valid");
    library
}

/// The one problem of a file that reading refuses, which must hold
/// `words`.
fn assert_unreadable(bytes: &[u8], words: &str) {
    match check_file(bytes).as_slice() {
        [FileProblem::Unreadable(message)] => {
            assert!(message.starts_with("not a GDS file: "), "{message}");
            assert!(message.contains(words), "{message:?} doesn't say {words:?}");
        }
        other => panic!("{other:?} where reading refuses the file for {words:?}"),
    }
}

// ---------------------------------------------------------------------------
// cells.gds, as gdstk wrote it.

fn cells() -> Library {
    read(CELLS).expect("cells.gds reads")
}

fn structure<'a>(library: &'a Library, name: &str) -> &'a crate::Structure {
    library
        .structures
        .iter()
        .find(|structure| structure.name == name)
        .expect(name)
}

fn kinds<'a>(library: &'a Library, name: &str) -> Vec<&'a ElementKind> {
    structure(library, name)
        .elements
        .iter()
        .map(|element| &element.kind)
        .collect()
}

/// The types of the file's records in their order, from their headers.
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

#[test]
fn a_file_read_and_written_is_the_same_bytes() {
    assert_eq!(cells().write().expect("cells.gds writes"), CELLS);
}

#[test]
fn the_testdata_holds_a_polygon_past_one_record() {
    // So that the round trip above writes the XY records of one polygon
    // that gdstk split, as it writes one of more than 8,190 points.
    let types = record_types(CELLS);
    assert!(
        types.windows(2).any(|pair| pair == [0x10, 0x10]),
        "no element of cells.gds has two XY records"
    );
    assert_eq!(types.last(), Some(&0x04));
}

#[test]
fn the_library_holds_its_units_and_structures() {
    let library = cells();
    assert_eq!(library.name, "cells");
    assert_eq!(library.units.user_units_per_database_unit.to_f64(), 1e-3);
    assert_eq!(library.units.metres_per_database_unit.to_f64(), 1e-9);
    assert_eq!(library.options, []);
    let names: Vec<&str> = library
        .structures
        .iter()
        .map(|structure| structure.name.as_str())
        .collect();
    assert_eq!(names, ["leaf", "top"]);
    assert_eq!(library.indices()["top"], 1);
    let tops: Vec<&str> = library
        .tops()
        .iter()
        .map(|structure| structure.name.as_str())
        .collect();
    assert_eq!(tops, ["top"]);
    // gdstk writes a year as its count from 1900.
    assert_eq!(library.dates, [100, 1, 1, 0, 0, 0, 100, 1, 1, 0, 0, 0]);
}

#[test]
fn a_leaf_holds_its_shapes_in_database_units() {
    let library = cells();
    let leaf = kinds(&library, "leaf");
    let ElementKind::Boundary(rectangle) = leaf[0] else {
        panic!("{:?}", leaf[0])
    };
    assert_eq!((rectangle.layer, rectangle.datatype), (68, 20));
    for (x, y) in [(0, 0), (1500, 0), (1500, 500), (0, 500)] {
        assert!(
            rectangle.points.contains(&Point { x, y }),
            "{:?}",
            rectangle.points
        );
    }
    assert_eq!(rectangle.points.first(), rectangle.points.last());
    let ElementKind::Path(path) = leaf[4] else {
        panic!("{:?}", leaf[4])
    };
    assert_eq!((path.layer, path.datatype, path.width), (67, 20, Some(200)));
    assert_eq!(
        path.points,
        [
            Point { x: 0, y: 3000 },
            Point { x: 2000, y: 3000 },
            Point { x: 2000, y: 4000 }
        ]
    );
    let ElementKind::Boundary(circle) = leaf[2] else {
        panic!("{:?}", leaf[2])
    };
    assert_eq!(circle.points.len(), 8201, "8,200 points, closed");
    let marked = &structure(&library, "leaf").elements[3];
    assert_eq!(marked.kind.layer(), Some((81, 4)));
    assert_eq!(
        marked.properties,
        [Property {
            attribute: 1,
            value: "vdd".to_owned()
        }]
    );
    let ElementKind::Text(out) = leaf[6] else {
        panic!("{:?}", leaf[6])
    };
    assert_eq!(
        (out.string.as_str(), out.layer, out.text_type),
        ("out", 68, 16)
    );
    assert_eq!(out.position, Point { x: 1000, y: 1000 });
    assert_eq!(
        (out.vertical(), out.horizontal(), out.font()),
        (Vertical::Bottom, Horizontal::Left, 0)
    );
    let transform = out.transform.expect("a turned label has a transform");
    assert!(transform.reflected());
    assert_eq!(transform.magnification.map(Real::to_f64), Some(2.0));
    assert_eq!(transform.angle.map(Real::to_f64), Some(90.0));
}

#[test]
fn a_reference_holds_its_transform_and_an_array_its_grid() {
    let library = cells();
    let top = kinds(&library, "top");
    let ElementKind::Reference(turned) = top[1] else {
        panic!("{:?}", top[1])
    };
    assert_eq!(
        (turned.structure.as_str(), turned.origin, turned.array),
        ("leaf", Point { x: 10000, y: 0 }, None)
    );
    let transform = turned
        .transform
        .expect("a turned reference has a transform");
    assert!(
        transform.reflected() && !transform.absolute_magnification() && !transform.absolute_angle()
    );
    assert_eq!(transform.magnification.map(Real::to_f64), Some(2.0));
    assert_eq!(transform.angle.map(Real::to_f64), Some(90.0));
    assert_eq!(top[1].record_name(), "SREF");
    let ElementKind::Reference(array) = top[2] else {
        panic!("{:?}", top[2])
    };
    assert_eq!(top[2].record_name(), "AREF");
    assert_eq!(array.origin, Point { x: 20000, y: 0 });
    assert_eq!(
        array.array,
        Some(Array {
            columns: 3,
            rows: 2,
            columns_end: Point { x: 44000, y: 0 },
            rows_end: Point { x: 20000, y: 18000 }
        })
    );
    assert_eq!(array.pitches(), Some(((8000.0, 0.0), (0.0, 9000.0))));
}

#[test]
fn the_testdata_is_valid() {
    assert_eq!(check_file(CELLS), []);
}

// ---------------------------------------------------------------------------
// What the values keep, each written back as the same bytes.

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
fn the_library_headers_optional_records_are_kept_as_their_bytes() {
    let before = [
        record(0x39, 2, &int16s(&[10])),
        record(0x3A, 6, &text("srf")),
        record(0x3B, 2, &int16s(&[1, 2, 3])),
    ]
    .concat();
    let after = [
        record(0x1F, 6, &fields(&["ref0", ""])),
        record(0x20, 6, &fields(&["font0", "font1", "", ""])),
        record(0x23, 6, &text("attributes")),
        record(0x22, 2, &int16s(&[3])),
        record(0x36, 2, &int16s(&[1])),
        record(0x37, 6, &text("1 2")),
        record(0x37, 6, &text("3")),
        none(0x38),
    ]
    .concat();
    let library = assert_round_trip(&file_with(
        &before,
        &after,
        &UNITS_1NM,
        &square(),
        &none(0x04),
    ));
    let names: Vec<String> = library.options.iter().map(Record::name).collect();
    assert_eq!(
        names,
        [
            "LIBDIRSIZE",
            "SRFNAME",
            "LIBSECUR",
            "REFLIBS",
            "FONTS",
            "ATTRTABLE",
            "GENERATIONS",
            "FORMAT",
            "MASK",
            "MASK",
            "ENDMASKS"
        ]
    );
    assert_eq!(
        library.options[4].payload.len(),
        176,
        "FONTS's four fields of 44 bytes"
    );
}

#[test]
fn a_structures_class_is_kept() {
    let mut bytes = file(&square());
    // STRCLASS after `top`'s STRNAME.
    let at = bytes
        .windows(4)
        .position(|window| window == b"top\0")
        .expect("STRNAME")
        + 4;
    bytes.splice(at..at, record(0x34, 1, &[0x00, 0x02]));
    let library = assert_round_trip(&bytes);
    assert_eq!(library.structures[0].class, Some(2));
}

#[test]
fn a_real_is_kept_exactly() {
    // The largest normalized real, more than an f64's digits, and one whose
    // last bit an f64 would lose.
    for user in [
        [0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        [0x3E, 0x41, 0x89, 0x37, 0x4B, 0xC6, 0xA7, 0xF1],
    ] {
        let units = [user, [0x39, 0x44, 0xB8, 0x2F, 0xA0, 0x9B, 0x5A, 0x54]].concat();
        let library = assert_round_trip(&file_with(&[], &[], &units, &square(), &none(0x04)));
        assert_eq!(library.units.user_units_per_database_unit.bytes(), user);
        assert!(library.units.user_units_per_database_unit.to_f64() > 0.0);
    }
    let thousandth = Real::from_f64(1e-3).expect("a finite f64");
    assert_eq!(thousandth.bytes()[..], UNITS_1NM[..8]);
    assert_eq!(thousandth.to_f64(), 1e-3);
    assert!(Real::from_f64(f64::INFINITY).is_err());
}

#[test]
fn a_layer_past_32767_reads_as_its_unsigned_number() {
    // As gdstk 0.9.62 writes a rectangle on 40000/50000, which KLayout
    // reads so: the two bytes of -25536 and -15536.
    let library = assert_round_trip(&file(&boundary(-25536, -15536, &SQUARE)));
    assert_eq!(
        library.structures[0].elements[0].kind.layer(),
        Some((40000, 50000))
    );
}

#[test]
fn a_transforms_bits_are_kept() {
    let sref = [
        none(0x0A),
        record(0x12, 6, &text("top")),
        record(0x1A, 1, &[0x80, 0x06]),
        record(0x10, 3, &int32s(&[0, 0])),
        none(0x11),
    ]
    .concat();
    // A second structure that the first places, so that nothing recurses.
    let mut bytes = file(&square());
    let end = bytes.len() - 4;
    let leaf = [
        record(0x05, 2, &int16s(&DATES)),
        record(0x06, 6, &text("up")),
        sref,
        none(0x07),
    ]
    .concat();
    bytes.splice(end..end, leaf);
    let library = assert_round_trip(&bytes);
    let ElementKind::Reference(reference) = &library.structures[1].elements[0].kind else {
        panic!()
    };
    let transform = reference.transform.expect("a transform");
    assert!(
        transform.reflected() && transform.absolute_magnification() && transform.absolute_angle()
    );
    assert_eq!((transform.magnification, transform.angle), (None, None));
}

// ---------------------------------------------------------------------------
// The grammar: a file that breaks one rule, refused in that rule's words.

#[test]
fn a_record_of_a_type_that_the_format_hasnt_is_refused() {
    assert_unreadable(
        &file(&[square(), none(0x45)].concat()),
        "record type 0x45 isn't a record that the format has",
    );
}

#[test]
fn a_record_of_another_data_type_is_refused() {
    let end = record(0x04, 2, &int16s(&[0]));
    assert_unreadable(
        &file_with(&[], &[], &UNITS_1NM, &square(), &end),
        "ENDLIB has data type 2 where it has 0",
    );
}

#[test]
fn a_record_of_another_length_is_refused() {
    let layer = [
        none(0x08),
        record(0x0D, 2, &int16s(&[1, 2])),
        record(0x0E, 2, &int16s(&[0])),
        record(0x10, 3, &int32s(&SQUARE)),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&layer),
        "LAYER has a payload of 4 bytes where it has 2",
    );
}

#[test]
fn an_xy_of_an_odd_count_of_coordinates_is_refused() {
    assert_unreadable(
        &file(&boundary(1, 0, &[0, 0, 10])),
        "XY has a payload of 12 bytes where it has a positive multiple of 8",
    );
}

#[test]
fn fonts_not_of_four_fields_are_refused() {
    // One field of 44 bytes, where FONTS has four, and a payload that is no
    // count of fields.
    for (payload, words) in [
        (
            fields(&["font0"]),
            "FONTS has a payload of 44 bytes where it has 176",
        ),
        (
            vec![b'a'; 46],
            "FONTS has a payload of 46 bytes where it has 176",
        ),
    ] {
        let fonts = record(0x20, 6, &payload);
        assert_unreadable(
            &file_with(&[], &fonts, &UNITS_1NM, &square(), &none(0x04)),
            words,
        );
    }
}

#[test]
fn an_archives_masks_are_refused() {
    let masks = [
        record(0x36, 2, &int16s(&[0])),
        record(0x37, 6, &text("1")),
        none(0x38),
    ]
    .concat();
    assert_unreadable(
        &file_with(&[], &masks, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, MASK after FORMAT 0, an archive, which holds every layer: only a filtered file has MASKs",
    );
}

#[test]
fn a_filtered_file_without_masks_is_refused() {
    let format = record(0x36, 2, &int16s(&[1]));
    assert_unreadable(
        &file_with(&[], &format, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, FORMAT 1, a filtered file, without the MASK records that name its layers",
    );
}

#[test]
fn a_format_neither_archive_nor_filtered_is_refused() {
    let format = record(0x36, 2, &int16s(&[2]));
    assert_unreadable(
        &file_with(&[], &format, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, FORMAT 2 is neither 0, an archive, nor 1, a filtered file",
    );
}

#[test]
fn an_archives_format_alone_is_kept() {
    let format = record(0x36, 2, &int16s(&[0]));
    assert_round_trip(&file_with(&[], &format, &UNITS_1NM, &square(), &none(0x04)));
}

#[test]
fn a_header_record_twice_is_refused() {
    let twice = [
        record(0x22, 2, &int16s(&[3])),
        record(0x22, 2, &int16s(&[3])),
    ]
    .concat();
    assert_unreadable(
        &file_with(&[], &twice, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, GENERATIONS follows GENERATIONS, out of the format's order",
    );
}

#[test]
fn header_records_out_of_their_order_are_refused() {
    let swapped = [
        record(0x22, 2, &int16s(&[3])),
        record(0x1F, 6, &fields(&["ref0", ""])),
    ]
    .concat();
    assert_unreadable(
        &file_with(&[], &swapped, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, REFLIBS follows GENERATIONS, out of the format's order",
    );
}

#[test]
fn a_mask_without_its_format_is_refused() {
    let masks = [record(0x37, 6, &text("1")), none(0x38)].concat();
    assert_unreadable(
        &file_with(&[], &masks, &UNITS_1NM, &square(), &none(0x04)),
        "in the library's header, MASK without a FORMAT before it",
    );
}

#[test]
fn records_out_of_their_order_are_refused() {
    // An ENDSTR outside a structure, before the ENDLIB.
    let end = [none(0x07), none(0x04)].concat();
    assert_unreadable(
        &file_with(&[], &[], &UNITS_1NM, &square(), &end),
        "ENDSTR where the library, after its structures, has ENDLIB",
    );
}

#[test]
fn a_file_cut_short_is_refused() {
    let bytes = file(&square());
    assert_unreadable(&bytes[..bytes.len() - 4], "the file ends before its ENDLIB");
    assert!(
        read(&CELLS[..CELLS.len() / 2 + 1]).is_err(),
        "cut within a record"
    );
    assert!(read(b"").is_err());
}

fn sref(points: &[i32]) -> Vec<u8> {
    [
        none(0x0A),
        record(0x12, 6, &text("top")),
        record(0x10, 3, &int32s(points)),
        none(0x11),
    ]
    .concat()
}

#[test]
fn a_label_of_two_points_is_refused() {
    let label = [
        none(0x0C),
        record(0x0D, 2, &int16s(&[1])),
        record(0x16, 2, &int16s(&[0])),
        record(0x10, 3, &int32s(&[0, 0, 1, 1])),
        record(0x19, 6, &text("a")),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&label),
        "TEXT in structure `top` has 2 points in its XY where it has 1",
    );
}

#[test]
fn an_sref_of_two_points_is_refused() {
    assert_unreadable(
        &file(&sref(&[0, 0, 1, 1])),
        "SREF in structure `top` has 2 points in its XY where it has 1",
    );
}

#[test]
fn an_sref_of_two_xy_records_is_refused() {
    let twice = [
        none(0x0A),
        record(0x12, 6, &text("top")),
        record(0x10, 3, &int32s(&[0, 0])),
        record(0x10, 3, &int32s(&[1, 1])),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&twice),
        "a second XY in SREF in structure `top`, which has one",
    );
}

#[test]
fn an_aref_of_two_points_is_refused() {
    let aref = [
        none(0x0B),
        record(0x12, 6, &text("top")),
        record(0x13, 2, &int16s(&[2, 2])),
        record(0x10, 3, &int32s(&[0, 0, 10, 0])),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&aref),
        "AREF in structure `top` has 2 points in its XY where it has 3",
    );
}

// ---------------------------------------------------------------------------
// The check: a file that breaks one of its rules, written from cells.gds's
// values with that rule broken.

/// The problems of cells.gds with `edit` made to its values, written and
/// read again, as `gds_check` would find them in the file.
fn problems(edit: impl FnOnce(&mut Library)) -> Vec<FileProblem> {
    let mut library = cells();
    edit(&mut library);
    let bytes = library.write().expect("the broken library writes");
    let problems = check_file(&bytes);
    assert_eq!(
        problems,
        check(&library),
        "the check of the file is its values'"
    );
    problems
}

fn element_problem(
    structure: &str,
    element: usize,
    record: &'static str,
    problem: ElementProblem,
) -> FileProblem {
    FileProblem::Element {
        structure: structure.to_owned(),
        element,
        record,
        problem,
    }
}

fn leaf_element(library: &mut Library, index: usize) -> &mut Element {
    &mut library.structures[0].elements[index]
}

fn top_reference(library: &mut Library, index: usize) -> &mut Reference {
    match &mut library.structures[1].elements[index].kind {
        ElementKind::Reference(reference) => reference,
        other => panic!("{other:?}"),
    }
}

fn path_with(path_type: Option<i16>, points: Vec<Point>) -> ElementKind {
    ElementKind::Path(Path {
        layer: 67,
        datatype: 20,
        path_type,
        width: Some(200),
        begin_extension: None,
        end_extension: None,
        points,
    })
}

#[test]
fn a_boundary_not_closed_is_refused() {
    let found = problems(|library| {
        let ElementKind::Boundary(boundary) = &mut leaf_element(library, 1).kind else {
            panic!()
        };
        boundary.points.pop();
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            1,
            "BOUNDARY",
            ElementProblem::NotClosed
        )]
    );
    assert_eq!(
        found[0].to_string(),
        "structure `leaf`, element 1 (BOUNDARY): its last point isn't its first"
    );
}

#[test]
fn a_boundary_of_three_points_is_refused() {
    let found = problems(|library| {
        leaf_element(library, 1).kind = ElementKind::Boundary(Boundary {
            layer: 66,
            datatype: 20,
            points: vec![
                Point { x: 0, y: 0 },
                Point { x: 1, y: 1 },
                Point { x: 0, y: 0 },
            ],
        });
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            1,
            "BOUNDARY",
            ElementProblem::Points {
                count: 3,
                allowed: "at least four"
            }
        )]
    );
    assert_eq!(
        found[0].to_string(),
        "structure `leaf`, element 1 (BOUNDARY): has 3 points, where it has at least four"
    );
}

fn four_point_box() -> ElementKind {
    let points = vec![
        Point { x: 0, y: 0 },
        Point { x: 1, y: 0 },
        Point { x: 1, y: 1 },
        Point { x: 0, y: 0 },
    ];
    ElementKind::Box(BoxElement {
        layer: 68,
        box_type: 0,
        points,
    })
}

fn fifty_one_point_node() -> ElementKind {
    let points = (0..51).map(|x| Point { x, y: 0 }).collect();
    ElementKind::Node(Node {
        layer: 68,
        node_type: 0,
        points,
    })
}

#[test]
fn a_box_of_four_points_is_refused() {
    // Reading refuses it in a file, and the check in values, which writing
    // refuses to write.
    let points = [0, 0, 1, 0, 1, 1, 0, 0];
    let box_element = [
        none(0x2D),
        record(0x0D, 2, &int16s(&[68])),
        record(0x2E, 2, &int16s(&[0])),
        record(0x10, 3, &int32s(&points)),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&box_element),
        "BOX in structure `top` has 4 points in its XY where it has 5",
    );
    let mut library = cells();
    leaf_element(&mut library, 0).kind = four_point_box();
    assert_eq!(
        check(&library),
        [element_problem(
            "leaf",
            0,
            "BOX",
            ElementProblem::Points {
                count: 4,
                allowed: "five"
            }
        )]
    );
}

#[test]
fn a_node_of_fifty_one_points_is_refused() {
    let points: Vec<i32> = (0..51).flat_map(|x| [x, 0]).collect();
    let node = [
        none(0x15),
        record(0x0D, 2, &int16s(&[68])),
        record(0x2A, 2, &int16s(&[0])),
        record(0x10, 3, &int32s(&points)),
        none(0x11),
    ]
    .concat();
    assert_unreadable(
        &file(&node),
        "NODE in structure `top` has 51 points in its XY where it has 1 to 50",
    );
    let mut library = cells();
    leaf_element(&mut library, 0).kind = fifty_one_point_node();
    assert_eq!(
        check(&library),
        [element_problem(
            "leaf",
            0,
            "NODE",
            ElementProblem::Points {
                count: 51,
                allowed: "one to fifty"
            }
        )]
    );
}

#[test]
fn a_box_not_closed_is_refused() {
    let found = problems(|library| {
        let points = vec![
            Point { x: 0, y: 0 },
            Point { x: 1, y: 0 },
            Point { x: 1, y: 1 },
            Point { x: 0, y: 1 },
            Point { x: 0, y: 2 },
        ];
        leaf_element(library, 0).kind = ElementKind::Box(BoxElement {
            layer: 68,
            box_type: 0,
            points,
        });
    });
    assert_eq!(
        found,
        [element_problem("leaf", 0, "BOX", ElementProblem::NotClosed)]
    );
}

#[test]
fn a_path_of_one_point_is_refused() {
    let found = problems(|library| {
        leaf_element(library, 4).kind = path_with(None, vec![Point { x: 0, y: 0 }])
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            4,
            "PATH",
            ElementProblem::Points {
                count: 1,
                allowed: "at least two"
            }
        )]
    );
}

#[test]
fn a_path_type_that_the_format_hasnt_is_refused() {
    let points = vec![Point { x: 0, y: 0 }, Point { x: 10, y: 0 }];
    let found = problems(|library| leaf_element(library, 4).kind = path_with(Some(3), points));
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            4,
            "PATH",
            ElementProblem::PathType { path_type: 3 }
        )]
    );
    assert_eq!(
        found[0].to_string(),
        "structure `leaf`, element 4 (PATH): its path type 3 isn't one that the format has"
    );
}

#[test]
fn a_labels_path_type_4_is_refused() {
    let found = problems(|library| {
        let ElementKind::Text(text) = &mut leaf_element(library, 5).kind else {
            panic!()
        };
        text.path_type = Some(4);
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            5,
            "TEXT",
            ElementProblem::PathType { path_type: 4 }
        )]
    );
}

#[test]
fn a_reference_to_a_missing_structure_is_refused() {
    let found = problems(|library| top_reference(library, 1).structure = "nowhere".to_owned());
    assert_eq!(
        found,
        [element_problem(
            "top",
            1,
            "SREF",
            ElementProblem::Missing {
                structure: "nowhere".to_owned()
            }
        )]
    );
}

#[test]
fn a_structure_that_places_itself_is_refused() {
    let found = problems(|library| top_reference(library, 1).structure = "top".to_owned());
    assert_eq!(
        found,
        [FileProblem::Recursive {
            structures: vec!["top".to_owned()]
        }]
    );
    assert_eq!(found[0].to_string(), "structure `top` places itself");
}

#[test]
fn structures_that_place_one_another_are_refused() {
    let found = problems(|library| {
        let mut back = library.structures[1].elements[1].clone();
        let ElementKind::Reference(reference) = &mut back.kind else {
            panic!()
        };
        reference.structure = "top".to_owned();
        library.structures[0].elements.push(back);
    });
    assert_eq!(
        found,
        [FileProblem::Recursive {
            structures: vec!["leaf".to_owned(), "top".to_owned()]
        }]
    );
}

#[test]
fn two_structures_of_one_name_are_refused() {
    let found = problems(|library| library.structures[1].name = "leaf".to_owned());
    // Both of top's references now place the first `leaf`, which places
    // nothing: no cycle.
    assert_eq!(
        found,
        [FileProblem::Duplicate {
            name: "leaf".to_owned(),
            count: 2
        }]
    );
}

#[test]
fn a_structure_without_a_name_is_refused() {
    let found = problems(|library| {
        let mut unnamed = library.structures[0].clone();
        unnamed.name = String::new();
        library.structures.push(unnamed);
    });
    assert_eq!(found, [FileProblem::Unnamed { index: 2 }]);
}

#[test]
fn units_that_are_not_positive_are_refused() {
    let zero = Real::from_bytes([0; 8]);
    let found = problems(|library| library.units.metres_per_database_unit = zero);
    let units = Units {
        user_units_per_database_unit: Real::from_f64(1e-3).expect("finite"),
        metres_per_database_unit: zero,
    };
    assert_eq!(found, [FileProblem::Units(units)]);
}

#[test]
fn a_magnification_that_is_not_positive_is_refused() {
    let found = problems(|library| {
        top_reference(library, 1)
            .transform
            .as_mut()
            .expect("a transform")
            .magnification = Some(Real::from_bytes([0; 8]));
    });
    assert_eq!(
        found,
        [element_problem(
            "top",
            1,
            "SREF",
            ElementProblem::Magnification { magnification: 0.0 }
        )]
    );
}

#[test]
fn an_array_without_columns_is_refused() {
    let found = problems(|library| {
        top_reference(library, 2)
            .array
            .as_mut()
            .expect("an array")
            .columns = 0
    });
    assert_eq!(
        found,
        [element_problem(
            "top",
            2,
            "AREF",
            ElementProblem::ArrayCount {
                columns: 0,
                rows: 2
            }
        )]
    );
}

#[test]
fn a_property_attribute_past_127_is_refused() {
    let found = problems(|library| leaf_element(library, 3).properties[0].attribute = 128);
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            3,
            "BOUNDARY",
            ElementProblem::PropertyAttribute { attribute: 128 }
        )]
    );
}

#[test]
fn a_property_value_past_126_characters_is_refused() {
    let found = problems(|library| leaf_element(library, 3).properties[0].value = "v".repeat(127));
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            3,
            "BOUNDARY",
            ElementProblem::LongPropertyValue {
                attribute: 1,
                length: 127
            }
        )]
    );
}

#[test]
fn two_properties_of_one_attribute_are_refused() {
    let found = problems(|library| {
        let element = leaf_element(library, 3);
        element.properties.push(Property {
            attribute: 1,
            value: "vss".to_owned(),
        });
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            3,
            "BOUNDARY",
            ElementProblem::RepeatedAttribute { attribute: 1 }
        )]
    );
}

#[test]
fn a_label_longer_than_512_characters_is_refused() {
    let found = problems(|library| {
        let ElementKind::Text(text) = &mut leaf_element(library, 5).kind else {
            panic!()
        };
        text.string = "a".repeat(513);
    });
    assert_eq!(
        found,
        [element_problem(
            "leaf",
            5,
            "TEXT",
            ElementProblem::LongString { length: 513 }
        )]
    );
}

#[test]
fn header_records_that_values_hold_out_of_order_are_refused() {
    let mut library = cells();
    library.options = vec![
        Record {
            record_type: 0x22,
            data_type: 2,
            payload: vec![0, 3],
        },
        Record {
            record_type: 0x1F,
            data_type: 6,
            payload: fields(&["a", ""]),
        },
    ];
    assert_eq!(
        check(&library),
        [FileProblem::HeaderRecords(
            "REFLIBS follows GENERATIONS, out of the format's order".to_owned()
        )]
    );
    assert!(library.write().is_err(), "which no file can hold");
}

#[test]
fn every_problem_of_a_file_is_reported_in_its_order() {
    let found = problems(|library| {
        library.units.user_units_per_database_unit = Real::from_bytes([0; 8]);
        let ElementKind::Boundary(boundary) = &mut leaf_element(library, 1).kind else {
            panic!()
        };
        boundary.points.pop();
        leaf_element(library, 3).properties[0].attribute = 0;
        top_reference(library, 1).structure = "nowhere".to_owned();
        top_reference(library, 2).structure = "top".to_owned();
    });
    let descriptions: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(
        descriptions,
        [
            "its units, 0 user units and 0.000000001 m per database unit, aren't both positive",
            "structure `leaf`, element 1 (BOUNDARY): its last point isn't its first",
            "structure `leaf`, element 3 (BOUNDARY): its property's attribute 0 isn't 1 to 127",
            "structure `top`, element 1 (SREF): places `nowhere`, which the file hasn't",
            "structure `top` places itself",
        ]
    );
}

// ---------------------------------------------------------------------------
// Writing refuses a value that it would write as what reading refuses. A
// label's and an SREF's one point and an AREF's three are the values' own
// shape, which no value can break.

fn write_error(edit: impl FnOnce(&mut Library)) -> String {
    let mut library = cells();
    edit(&mut library);
    library
        .write()
        .expect_err("writing refuses the value")
        .to_string()
}

#[test]
fn writing_refuses_a_header_record_of_another_length() {
    let error = write_error(|library| {
        library.options = vec![Record {
            record_type: 0x39,
            data_type: 2,
            payload: vec![10],
        }]
    });
    assert_eq!(
        error,
        "can't write the GDS: in the library's header, LIBDIRSIZE has a payload of 1 bytes where it has 2"
    );
}

#[test]
fn writing_refuses_a_filtered_format_without_masks() {
    let error = write_error(|library| {
        library.options = vec![Record {
            record_type: 0x36,
            data_type: 2,
            payload: vec![0, 1],
        }]
    });
    assert_eq!(
        error,
        "can't write the GDS: in the library's header, FORMAT 1, a filtered file, without the MASK records that name its layers"
    );
}

#[test]
fn writing_refuses_an_element_of_no_points() {
    let error = write_error(|library| {
        let ElementKind::Boundary(boundary) = &mut leaf_element(library, 0).kind else {
            panic!()
        };
        boundary.points.clear();
    });
    assert_eq!(
        error,
        "can't write the GDS: a BOUNDARY of no points, which an XY record can't hold"
    );
    let error = write_error(|library| leaf_element(library, 4).kind = path_with(None, Vec::new()));
    assert_eq!(
        error,
        "can't write the GDS: a PATH of no points, which an XY record can't hold"
    );
}

#[test]
fn writing_refuses_a_box_or_a_node_of_another_count_of_points() {
    let error = write_error(|library| leaf_element(library, 0).kind = four_point_box());
    assert_eq!(
        error,
        "can't write the GDS: a BOX of 4 points, where it has 5"
    );
    // Past one XY record too, which reading refuses for a box.
    let error = write_error(|library| {
        let points = (0..9000).map(|x| Point { x, y: 0 }).collect();
        leaf_element(library, 0).kind = ElementKind::Box(BoxElement {
            layer: 68,
            box_type: 0,
            points,
        });
    });
    assert_eq!(
        error,
        "can't write the GDS: a BOX of 9000 points, where it has 5"
    );
    let error = write_error(|library| leaf_element(library, 0).kind = fifty_one_point_node());
    assert_eq!(
        error,
        "can't write the GDS: a NODE of 51 points, where it has 1 to 50"
    );
    let error = write_error(|library| {
        leaf_element(library, 0).kind = ElementKind::Node(Node {
            layer: 68,
            node_type: 0,
            points: Vec::new(),
        });
    });
    assert_eq!(
        error,
        "can't write the GDS: a NODE of 0 points, where it has 1 to 50"
    );
}

const NUL_INSIDE: &str =
    "a NUL inside its text, which no GDS string holds: a NUL pads a string after its text alone";

#[test]
fn a_nul_inside_a_string_is_refused() {
    // Reading refuses `A\0BC` as a structure's name, and writing refuses a
    // name with a NUL, so that no value that reading gives is one that
    // writing refuses.
    let mut bytes = file(&square());
    let at = bytes
        .windows(4)
        .position(|window| window == b"top\0")
        .expect("STRNAME");
    // Four bytes, as `top\0` is, so that the record's length stands.
    bytes.splice(at..at + 4, *b"A\0BC");
    assert_unreadable(&bytes, &format!("STRNAME has {NUL_INSIDE}"));
    // A NUL after the text pads it, and isn't part of the name.
    let padded = file(&square());
    assert_eq!(
        read(&padded).expect("a padded name reads").structures[0].name,
        "top"
    );
    let error = write_error(|library| library.structures[0].name = "le\0af".to_owned());
    assert_eq!(
        error,
        format!("can't write the GDS: a STRNAME with {NUL_INSIDE}")
    );
}

#[test]
fn writing_refuses_a_header_string_that_isnt_text() {
    // FONTS of the right length, four fields of 44 bytes, holding a byte
    // that no text has, which reading refuses.
    let mut payload = fields(&["font0", "", "", ""]);
    payload[1] = 0xFF;
    let mut library = cells();
    library.options = vec![Record {
        record_type: 0x20,
        data_type: 6,
        payload,
    }];
    let problem = "FONTS holds bytes that aren't text (ASCII or UTF-8)";
    assert_eq!(
        check(&library),
        [FileProblem::HeaderRecords(problem.to_owned())]
    );
    assert_eq!(
        library.write().expect_err("writing refuses it").to_string(),
        format!("can't write the GDS: in the library's header, {problem}")
    );
}

#[test]
fn a_real_outside_the_reals_range_is_refused() {
    for value in [f64::MAX, 1e-300, f64::NAN] {
        assert!(Real::from_f64(value).is_err(), "{value}");
    }
    assert_eq!(Real::from_f64(0.0).expect("zero").bytes(), [0; 8]);
}

#[test]
fn the_structures_span_from_the_first_bgnstr_to_the_endlib() {
    let span = crate::structures_span(CELLS).expect("framed");
    // A BGNSTR record, 28 bytes, opens the span; the ENDLIB closes it.
    assert_eq!(&CELLS[span.start + 2..span.start + 4], &[0x05, 0x02]);
    assert_eq!(&CELLS[span.end..span.end + 4], &[0x00, 0x04, 0x04, 0x00]);
    // Written again, the same structures stand at the same span.
    let written = cells().write().expect("written");
    assert_eq!(crate::structures_span(&written).expect("framed"), span);
    // A library of no structures: an empty span at its ENDLIB.
    let mut empty = cells();
    empty.structures.clear();
    let bytes = empty.write().expect("written");
    let span = crate::structures_span(&bytes).expect("framed");
    assert!(span.is_empty());
    assert_eq!(span.end, bytes.len() - 4);
    // A record after the last ENDSTR, before the ENDLIB, isn't a
    // structure's: the span ends at the ENDSTR.
    let span = crate::structures_span(CELLS).expect("framed");
    let mut trailing = CELLS[..span.end].to_vec();
    trailing.extend(record(0x3e, 0x00, &[]));
    trailing.extend_from_slice(&CELLS[span.end..]);
    assert_eq!(crate::structures_span(&trailing).expect("framed"), span);
    // Bytes that frame no records up to an ENDLIB.
    assert!(crate::structures_span(&CELLS[..span.start + 2]).is_err());
}
