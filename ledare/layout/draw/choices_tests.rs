// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// An origin of `text` at `written`, its first occurrence.
fn origin(text: &str, written: &str) -> Origin {
    let start = text.find(written).expect("written in text") as u32;
    Origin {
        start,
        end: start + written.len() as u32,
        ..Default::default()
    }
}

#[test]
fn a_call_is_written_on_one_line_as_diagram_choices_py_writes_it() {
    assert_eq!(
        one_line("contacts(\n    m1,\n    \"d\",\n)"),
        "contacts(m1, \"d\")"
    );
    assert_eq!(one_line("via( [a,  b ] )"), "via([a, b])");
    assert_eq!(one_line("gate(m1,\t\"g\")"), "gate(m1, \"g\")");
}

#[test]
fn a_join_is_written_with_its_cuts_or_not_at_all() {
    let cuts = "cuts = \"two_x\"";
    let text =
        "d_col := column(\"d\")\nhead := contacts(m1, \"d\")\ngate(m1, \"g\", cuts = \"one\")\n";
    // A column's label, in a via of its own.
    assert_eq!(
        join(text.as_bytes(), Some(&origin(text, "d_col")), cuts).expect("decodes"),
        "via(d_col, cuts = \"two_x\")"
    );
    // A labelled call, the keyword after its arguments.
    assert_eq!(
        join(
            text.as_bytes(),
            Some(&origin(text, "head := contacts(m1, \"d\")")),
            cuts
        )
        .expect("decodes"),
        "head := contacts(m1, \"d\", cuts = \"two_x\")"
    );
    // A call that writes its cuts already, and no origin.
    assert_eq!(
        join(
            text.as_bytes(),
            Some(&origin(text, "gate(m1, \"g\", cuts = \"one\")")),
            cuts
        )
        .expect("decodes"),
        ""
    );
    assert_eq!(join(text.as_bytes(), None, cuts), Ok(String::new()));
}

#[test]
fn a_label_is_read_by_pythons_classes_of_characters() {
    // Python's `\w` and `\d`, not Rust's: a numeral that is no decimal
    // digit starts a label, and a combining mark ends a word, so that a
    // `Ⅻ` (Nl, alphanumeric, not ASCII digit, valid XID_Start) and `कि`
    // (Devanagari combining vowel sign, alphanumeric and XID_Continue) both
    // match as labelled joins; `²` is not an identifier; `cuts` written within
    // a word isn't the keyword.
    let cuts = "cuts = \"two_x\"";
    let joined = |written: &str| {
        join(written.as_bytes(), Some(&origin(written, written)), cuts).expect("decodes")
    };
    assert_eq!(joined("Ⅻx := via(a)"), "Ⅻx := via(a, cuts = \"two_x\")");
    assert_eq!(joined("कि := via(a)"), "कि := via(a, cuts = \"two_x\")");
    assert_eq!(joined("²x := via(a)"), "");
    assert_eq!(
        joined("via(a, xcuts = 1)"),
        "via(a, xcuts = 1, cuts = \"two_x\")"
    );
}

#[test]
fn a_place_is_its_line_and_its_column_in_characters() {
    let text = "ab\nçd e".as_bytes();
    // The byte offset of `e`, after `ç`'s two bytes.
    assert_eq!(line_column(text, 7), Ok((2, 4)));
    assert_eq!(line_column(text, 0), Ok((1, 1)));
}

#[test]
fn a_place_within_a_character_is_refused_with_rust_utf8_error() {
    // `Ᲊ`'s three bytes from byte 5, a place after the first: the line's
    // text before it ends the character unfinished, and a join's text that
    // starts within it starts with no character, each refused in Rust's
    // `Utf8Error` wording.
    let text = "x := \u{1c89}\n".as_bytes();
    assert_eq!(
        line_column(text, 6),
        Err(Undecoded(
            "incomplete utf-8 byte sequence from index 5".into()
        ))
    );
    let within = Origin {
        start: 6,
        end: 8,
        ..Default::default()
    };
    assert_eq!(
        join(text, Some(&within), "cuts = \"one\""),
        Err(Undecoded(
            "invalid utf-8 sequence of 1 bytes from index 0".into()
        ))
    );
}

#[test]
fn a_join_uses_unicode_identifiers() {
    // `file_format::is_identifier` uses `unicode_ident`'s Unicode tables, so
    // `Ᲊ` (U+1C89, `XID_Start`) is accepted as an identifier.
    let cuts = "cuts = \"two_x\"";
    let joined = |written: &str| {
        join(written.as_bytes(), Some(&origin(written, written)), cuts).expect("decodes")
    };
    assert_eq!(joined("d_col"), "via(d_col, cuts = \"two_x\")");
    assert_eq!(joined("ström"), "via(ström, cuts = \"two_x\")");
    assert_eq!(joined("\u{1c89}"), "via(\u{1c89}, cuts = \"two_x\")");
    assert_eq!(
        joined("\u{1c89} := via(a)"),
        "\u{1c89} := via(a, cuts = \"two_x\")"
    );
    assert_eq!(joined("2d"), "");
}

#[test]
fn the_choices_are_written_after_their_header() {
    let found = DiagramChoices {
        source: "block.stk".into(),
        ..Default::default()
    };
    assert_eq!(
        text_of(&found),
        "# proto-file: ledare/layout/stick/choices.proto\n\
         # proto-message: ledare.stick.DiagramChoices\n\
         source: \"block.stk\"\n"
    );
}

fn origin_pin(text: &str, written: &str, name: &str, pin: &str) -> Origin {
    let base = origin(text, written);
    Origin {
        name: name.into(),
        pin: pin.into(),
        ..base
    }
}

fn room_taken(
    way: cut_choice::Way,
    vias: &[&str],
) -> lowering_rust_proto::ledare::lowering::RoomTaken {
    use lowering_rust_proto::ledare::lowering::{RoomTaken, RoomVia};
    RoomTaken {
        choice: vias[0].into(),
        way: buffa::EnumValue::from(way),
        vias: vias
            .iter()
            .map(|v| RoomVia {
                via: (*v).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn split_contacts_join_narrows_choices_with_only() {
    // Downstream demo case: one `contacts(cells, "fb")` join whose X1.d via
    // chose `two_y` and whose X3.y via chose `one`.
    let text = "wire(\"fb\", contacts(cells, \"fb\"), layer = \"m4\")\n";
    let expanded = Expanded {
        provenance: vec![
            origin_pin(
                text,
                "contacts(cells, \"fb\")",
                "t_fb.fb/cells.X1.d.via",
                "X1.d",
            ),
            origin_pin(
                text,
                "contacts(cells, \"fb\")",
                "t_fb.fb/cells.X3.y.via",
                "X3.y",
            ),
        ],
        ..Default::default()
    };
    let choices = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["t_fb.fb/cells.X1.d.via"]),
            room_taken(cut_choice::Way::ONE_CUT, &["t_fb.fb/cells.X3.y.via"]),
        ],
        ..Default::default()
    };
    let found = reported(&choices, &expanded, "demo.stk", text.as_bytes(), "").expect("reported");
    assert_eq!(
        found.rooms[0].vias[0].join,
        "contacts(cells, \"fb\", only = [\"X1.d\"], cuts = \"two_y\")"
    );
    assert_eq!(
        found.rooms[1].vias[0].join,
        "contacts(cells, \"fb\", only = [\"X3.y\"], cuts = \"one\")"
    );

    // When all rooms sharing the span choose the same way, keep the unsplit
    // `contacts(...)` suggestion without `only`.
    let same_way = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["t_fb.fb/cells.X1.d.via"]),
            room_taken(cut_choice::Way::Y, &["t_fb.fb/cells.X3.y.via"]),
        ],
        ..Default::default()
    };
    let unsplit =
        reported(&same_way, &expanded, "demo.stk", text.as_bytes(), "").expect("reported");
    assert_eq!(
        unsplit.rooms[0].vias[0].join,
        "contacts(cells, \"fb\", cuts = \"two_y\")"
    );
    assert_eq!(
        unsplit.rooms[1].vias[0].join,
        "contacts(cells, \"fb\", cuts = \"two_y\")"
    );
}

#[test]
fn split_contacts_handles_mirrored_rooms_labels_existing_filters_and_edge_cases() {
    // 1. Mirrored whole-row join: each room's pins are sorted lexicographically
    //    and kept together; join label is dropped when split so two rooms don't
    //    duplicate it.
    let text = "vss_j := contacts(pair, \"vss\")\ncol\n";
    let expanded = Expanded {
        provenance: vec![
            origin_pin(text, "vss_j := contacts(pair, \"vss\")", "v_x2", "X2.vss"),
            origin_pin(text, "vss_j := contacts(pair, \"vss\")", "v_x1", "X1.vss"),
            origin_pin(text, "vss_j := contacts(pair, \"vss\")", "v_xp", "XP.vss"),
            origin_pin(text, "vss_j := contacts(pair, \"vss\")", "v_xn", "XN.vss"),
            origin_pin(text, "col", "v_col", ""),
        ],
        ..Default::default()
    };
    let choices = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["v_x2", "v_x1"]),
            // Also include a column via (`pin == ""`) in Room 2 to verify it
            // does not poison the contacts span's `only` suggestion.
            room_taken(cut_choice::Way::ONE_CUT, &["v_xp", "v_xn", "v_col"]),
        ],
        ..Default::default()
    };
    let found = reported(&choices, &expanded, "m.stk", text.as_bytes(), "").expect("reported");
    assert_eq!(
        found.rooms[0].vias[0].join,
        "contacts(pair, \"vss\", only = [\"X1.vss\", \"X2.vss\"], cuts = \"two_y\")"
    );
    assert_eq!(
        found.rooms[0].vias[1].join,
        "contacts(pair, \"vss\", only = [\"X1.vss\", \"X2.vss\"], cuts = \"two_y\")"
    );
    assert_eq!(
        found.rooms[1].vias[0].join,
        "contacts(pair, \"vss\", only = [\"XN.vss\", \"XP.vss\"], cuts = \"one\")"
    );
    assert_eq!(found.rooms[1].vias[2].join, "via(col, cuts = \"one\")");

    // 2. Existing `without = [...]` join: unsplit keeps `without`; split
    //    replaces `without` with the room's `only = [...]`.
    let filtered = "contacts(left(cells), \"fb\", without = [\"X3.y\"])\n";
    let filtered_exp = Expanded {
        provenance: vec![
            origin_pin(filtered, filtered.trim(), "v1", "X1.d"),
            origin_pin(filtered, filtered.trim(), "v2", "X2.d"),
        ],
        ..Default::default()
    };
    let unsplit_f = reported(
        &Choices {
            rooms: vec![room_taken(cut_choice::Way::Y, &["v1", "v2"])],
            ..Default::default()
        },
        &filtered_exp,
        "f.stk",
        filtered.as_bytes(),
        "",
    )
    .expect("reported");
    assert_eq!(
        unsplit_f.rooms[0].vias[0].join,
        "contacts(left(cells), \"fb\", without = [\"X3.y\"], cuts = \"two_y\")"
    );
    let split_f = reported(
        &Choices {
            rooms: vec![
                room_taken(cut_choice::Way::Y, &["v1"]),
                room_taken(cut_choice::Way::ONE_CUT, &["v2"]),
            ],
            ..Default::default()
        },
        &filtered_exp,
        "f.stk",
        filtered.as_bytes(),
        "",
    )
    .expect("reported");
    assert_eq!(
        split_f.rooms[0].vias[0].join,
        "contacts(left(cells), \"fb\", only = [\"X1.d\"], cuts = \"two_y\")"
    );
    assert_eq!(
        split_f.rooms[1].vias[0].join,
        "contacts(left(cells), \"fb\", only = [\"X2.d\"], cuts = \"one\")"
    );

    // 3. Multi-shape port whose own contacts split across two ways: `only`
    //    cannot separate them, so fall back to unnarrowed `contacts(...)`.
    let multi = "contacts(cells, \"fb\")\n";
    let multi_exp = Expanded {
        provenance: vec![
            origin_pin(multi, multi.trim(), "v_s0", "X4.a"),
            origin_pin(multi, multi.trim(), "v_s1", "X4.a"),
        ],
        ..Default::default()
    };
    let multi_found = reported(
        &Choices {
            rooms: vec![
                room_taken(cut_choice::Way::Y, &["v_s0"]),
                room_taken(cut_choice::Way::ONE_CUT, &["v_s1"]),
            ],
            ..Default::default()
        },
        &multi_exp,
        "m.stk",
        multi.as_bytes(),
        "",
    )
    .expect("reported");
    assert_eq!(
        multi_found.rooms[0].vias[0].join,
        "contacts(cells, \"fb\", cuts = \"two_y\")"
    );
    assert_eq!(
        multi_found.rooms[1].vias[0].join,
        "contacts(cells, \"fb\", cuts = \"one\")"
    );

    // 4. Non-filterable row (`Origin.pin == ""`) falls back to unnarrowed
    //    `contacts(...)` when split across ways.
    let mos = "contacts(pair, \"tail\")\n";
    let mos_exp = Expanded {
        provenance: vec![
            origin_pin(mos, mos.trim(), "v_m1", ""),
            origin_pin(mos, mos.trim(), "v_m2", ""),
        ],
        ..Default::default()
    };
    let mos_found = reported(
        &Choices {
            rooms: vec![
                room_taken(cut_choice::Way::X, &["v_m1"]),
                room_taken(cut_choice::Way::Y, &["v_m2"]),
            ],
            ..Default::default()
        },
        &mos_exp,
        "mos.stk",
        mos.as_bytes(),
        "",
    )
    .expect("reported");
    assert_eq!(
        mos_found.rooms[0].vias[0].join,
        "contacts(pair, \"tail\", cuts = \"two_x\")"
    );
    assert_eq!(
        mos_found.rooms[1].vias[0].join,
        "contacts(pair, \"tail\", cuts = \"two_y\")"
    );

    // 5. `strip_filter_args` preserves quoted strings containing `only =` and
    //    nested calls.
    assert_eq!(
        strip_filter_args("left(cells), \"only = 1\", only = [\"X1.d\", \"X2.d\"]"),
        "left(cells), \"only = 1\""
    );
    assert_eq!(
        strip_filter_args("without = [\"X1.d\"], of = cells, net = \"fb\""),
        "of = cells, net = \"fb\""
    );
    assert_eq!(
        strip_filter_args("cells, \"vdd\", only_sites = [\"left\", \"right\"]"),
        "cells, \"vdd\""
    );
    assert_eq!(
        strip_filter_args("cells, \"vdd\", without_sites = [\"mid\"]"),
        "cells, \"vdd\""
    );
}

fn origin_site(
    text: &str,
    written: &str,
    name: &str,
    pin: &str,
    site_key: &str,
    optional_site: bool,
    pin_default_sites: u32,
) -> Origin {
    let base = origin(text, written);
    Origin {
        name: name.into(),
        pin: pin.into(),
        site_key: site_key.into(),
        optional_site,
        pin_default_sites,
        ..base
    }
}

#[test]
fn split_contacts_suggests_least_specific_exact_site_filters() {
    // 1. Two default sites of one pin split across ways -> must emit explicit
    //    `site("X1.vdd", "left")` and `site("X1.vdd", "right")` filters.
    let text = "wire(\"vdd\", contacts(cells, \"vdd\"), layer = \"m2\")\n";
    let expanded = Expanded {
        provenance: vec![
            origin_site(
                text,
                "contacts(cells, \"vdd\")",
                "v_l",
                "X1.vdd",
                "left",
                false,
                2,
            ),
            origin_site(
                text,
                "contacts(cells, \"vdd\")",
                "v_r",
                "X1.vdd",
                "right",
                false,
                2,
            ),
        ],
        ..Default::default()
    };
    let choices = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["v_l"]),
            room_taken(cut_choice::Way::ONE_CUT, &["v_r"]),
        ],
        ..Default::default()
    };
    let found = reported(&choices, &expanded, "s.stk", text.as_bytes(), "").expect("reported");
    assert_eq!(
        found.rooms[0].vias[0].join,
        "contacts(cells, \"vdd\", only = [site(\"X1.vdd\", \"left\")], cuts = \"two_y\")"
    );
    assert_eq!(
        found.rooms[1].vias[0].join,
        "contacts(cells, \"vdd\", only = [site(\"X1.vdd\", \"right\")], cuts = \"one\")"
    );

    // 2. When one room holds ALL default sites of X1.vdd (2 of 2, no optional),
    //    collapse to bare "X1.vdd", while another room holding X2.vdd's single
    //    default site (1 of 1) plus an optional site emits bare "X2.vdd" plus
    //    explicit `site("X2.vdd", "probe")`.
    let text2 =
        "contacts(cells, \"vdd\", only = [\"X1.vdd\", \"X2.vdd\", site(\"X2.vdd\", \"probe\")])\n";
    let expanded2 = Expanded {
        provenance: vec![
            origin_site(text2, text2.trim(), "x1_a", "X1.vdd", "a", false, 2),
            origin_site(text2, text2.trim(), "x1_b", "X1.vdd", "b", false, 2),
            origin_site(text2, text2.trim(), "x2_a", "X2.vdd", "a", false, 1),
            origin_site(text2, text2.trim(), "x2_p", "X2.vdd", "probe", true, 1),
        ],
        ..Default::default()
    };
    let choices2 = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["x1_a", "x1_b"]),
            room_taken(cut_choice::Way::ONE_CUT, &["x2_a", "x2_p"]),
        ],
        ..Default::default()
    };
    let found2 = reported(&choices2, &expanded2, "s2.stk", text2.as_bytes(), "").expect("reported");
    assert_eq!(
        found2.rooms[0].vias[0].join,
        "contacts(cells, \"vdd\", only = [\"X1.vdd\"], cuts = \"two_y\")"
    );
    assert_eq!(
        found2.rooms[1].vias[0].join,
        "contacts(cells, \"vdd\", only = [\"X2.vdd\", site(\"X2.vdd\", \"probe\")], cuts = \"one\")"
    );

    // 3. Original `without_sites = ["b"]` filtered out X1.vdd's "b" site (1 of 2
    //    default sites present), so the room containing only "a" must keep
    //    `site("X1.vdd", "a")` rather than widening to bare `"X1.vdd"` (which
    //    would reintroduce excluded `"b"`).
    let text3 = "contacts(cells, \"vdd\", without_sites = [\"b\"])\n";
    let expanded3 = Expanded {
        provenance: vec![
            origin_site(text3, text3.trim(), "x1_a", "X1.vdd", "a", false, 2),
            origin_site(text3, text3.trim(), "x2_a", "X2.vdd", "a", false, 2),
        ],
        ..Default::default()
    };
    let choices3 = Choices {
        rooms: vec![
            room_taken(cut_choice::Way::Y, &["x1_a"]),
            room_taken(cut_choice::Way::ONE_CUT, &["x2_a"]),
        ],
        ..Default::default()
    };
    let found3 = reported(&choices3, &expanded3, "s3.stk", text3.as_bytes(), "").expect("reported");
    assert_eq!(
        found3.rooms[0].vias[0].join,
        "contacts(cells, \"vdd\", only = [site(\"X1.vdd\", \"a\")], cuts = \"two_y\")"
    );
    assert_eq!(
        found3.rooms[1].vias[0].join,
        "contacts(cells, \"vdd\", only = [site(\"X2.vdd\", \"a\")], cuts = \"one\")"
    );
}
