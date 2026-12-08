// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn pattern(left: &[&str], right: Option<&[&str]>, marks: &[&str]) -> Pattern {
    Pattern {
        left: strs(left),
        right: right.map(strs),
        marks: strs(marks),
    }
}

fn transistors(left: &[&str], right: Option<&[&str]>) -> Transistors {
    Transistors {
        name: String::new(),
        left: strs(left),
        right: right.map(strs),
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: None,
    }
}

#[test]
fn a_pattern_splits_at_whitespace_including_information_separators() {
    // The separators U+001C to U+001F are Python's whitespace, not Rust's;
    // a zero-width space is neither's.
    assert_eq!(
        parse_row("M1\u{1c}M2\u{3000}|\u{85}M3\tM4").unwrap(),
        pattern(&["M1", "M2"], Some(&["M3", "M4"]), &[])
    );
    assert_eq!(
        parse_row("M1\u{200b}M2").unwrap(),
        pattern(&["M1\u{200b}M2"], None, &[])
    );
}

#[test]
fn marks_stand_between_a_halfs_neighbours() {
    assert_eq!(
        parse_row("A ~ B C / D").unwrap(),
        pattern(&["A", "B", "C", "D"], None, &["~", "", "/"])
    );
    assert_eq!(
        parse_row("A / B ~ C | D ~ E / F").unwrap(),
        pattern(&["A", "B", "C"], Some(&["D", "E", "F"]), &["/", "~"])
    );
    // No mark anywhere is none.
    assert_eq!(parse_row("A B | B A").unwrap().marks, Vec::<String>::new());
}

#[test]
fn a_dot_keeps_a_regions_contact_as_a_mark_of_its_own() {
    // A diagram's `row("MNA . MNB", ...)` and a script's `row("nmos", "MNA
    // . MNB", ...)` read their strings alike (`row`).
    assert_eq!(
        parse_row("MNA . MNB / MNC").unwrap(),
        pattern(&["MNA", "MNB", "MNC"], None, &[".", "/"])
    );
    assert_eq!(
        row(
            "MCL . MIL | MIR . MCR",
            &Value::from("down"),
            &Value::Int(0),
            &Value::Bool(false)
        )
        .unwrap(),
        pattern(&["MCL", "MIL"], Some(&["MIR", "MCR"]), &["."])
    );
    let refused = |text: &str| parse_row(text).unwrap_err().0;
    // A mirrored row's right half holds the left's marks' images, as of
    // every mark.
    assert!(
        refused("MCL . MIL | MIR MCR")
            .starts_with("its right half's marks aren't the mirror images of its left half's")
    );
    assert!(refused("MCL . MIL | MIR ~ MCR").starts_with("its right half's marks aren't"));
    // It stands apart from the names, between two of them.
    assert_eq!(
        refused("MNA. MNB"),
        "\"MNA.\" isn't a device's name; \".\", a mark, stands apart from the names, as in \
         \"M1 . M2\""
    );
    assert_eq!(refused(". MNA MNB"), misplaced(".").0);
    assert_eq!(refused("MNA . | MNA"), misplaced(".").0);
    assert_eq!(refused("MNA . ~ MNB"), misplaced("~").0);
}

#[test]
fn what_a_pattern_refuses_first() {
    let refused = |text: &str| parse_row(text).unwrap_err().0;
    // A line break before a comment, a comment before a tap, a tap before a
    // glyph against a name, and that before the axes.
    assert!(refused("M1|M2 #\nx").starts_with("a row string is one row"));
    assert!(refused("tap # x").starts_with("a row string names devices; write a comment"));
    assert_eq!(
        refused("tap \"v\""),
        "a row string names devices; write a tap row as tap('\"v\"')"
    );
    assert_eq!(
        refused("tap vss vdd"),
        "a row string names devices; write a tap row as tap(net)"
    );
    // The axis is found against a name before a mark is.
    assert!(refused("a~|b").starts_with("\"a~|b\" isn't a device's name; \"|\", the axis,"));
    assert!(refused("A | B | C ~").starts_with("it has 2 axes"));
    // The left half's misplaced mark before the right's.
    assert_eq!(refused("~ A | / B"), misplaced("~").0);
    assert_eq!(refused("| ~"), misplaced("~").0);
    assert_eq!(refused("|"), "it names no devices; a row names one or more");
}

#[test]
fn a_rows_code_reads_back_where_it_can() {
    let mut row = transistors(&["M1"], Some(&["M2"]));
    row.dummies = Value::Int(1);
    row.butted = Value::Bool(true);
    row.name = "pair".to_string();
    assert_eq!(
        transistors_repr(&row),
        "row(\"M1 | M2\", sd=\"up\", dummies=1, butted=True, name=\"pair\")"
    );
    // A name with a space doesn't read back; nor do marks that are no
    // side's, nor explicit empty marks.
    let mut spaced = transistors(&["M 1"], None);
    assert_eq!(
        transistors_repr(&spaced),
        "Transistors((\"M 1\",), sd=\"up\")"
    );
    spaced.left = strs(&["A", "B"]);
    spaced.marks = strs(&["", ""]);
    assert_eq!(
        transistors_repr(&spaced),
        "Transistors((\"A\", \"B\"), sd=\"up\", marks=(\"\", \"\"))"
    );
    spaced.marks = strs(&[""]);
    assert_eq!(
        transistors_repr(&spaced),
        "Transistors((\"A\", \"B\"), sd=\"up\", marks=(\"\",))"
    );
    // A turning of no str and dummies equal to 0 that aren't an int, as
    // Python's repr writes them, and a name with a quote, quoted in
    // Ledare's words.
    let mut odd = transistors(&["A"], None);
    odd.sd = Value::Tuple(vec![Value::from("up")]);
    odd.dummies = Value::Other {
        repr: "0.0".to_string(),
        truthy: false,
        zero: true,
        one: false,
        int: None,
    };
    odd.name = "it's".to_string();
    assert_eq!(
        transistors_repr(&odd),
        "Transistors((\"A\",), sd=('up',), name='it\\'s')"
    );
    // No turning reads back as a row without one.
    let mut unturned = transistors(&["A"], None);
    unturned.sd = Value::None;
    assert_eq!(transistors_repr(&unturned), "row(\"A\")");
}

#[test]
fn a_taps_code_leaves_out_its_defaults() {
    let mut taps = Taps::on("vss");
    assert_eq!(taps_repr(&taps), "tap(\"vss\")");
    // True equals 1, as Python's == says, so it is left out as 1 is.
    taps.contact_rows = Value::Bool(true);
    taps.rail_width = Value::Bool(false);
    taps.ring = "g".to_string();
    assert_eq!(
        taps_repr(&taps),
        "tap(\"vss\", rail_width=False, ring=\"g\")"
    );
    assert_eq!(tap_item("v\"dd"), "tap('v\"dd')");
}

#[test]
fn a_taps_checks_in_order() {
    let mut taps = Taps::on("vss");
    taps.rail_width = Value::Int(0);
    taps.contact_rows = Value::Int(0);
    assert!(
        check_taps(&taps)
            .unwrap_err()
            .0
            .starts_with("rail_width is 0;")
    );
    taps.rail_width = Value::None;
    assert!(
        check_taps(&taps)
            .unwrap_err()
            .0
            .starts_with("contact_rows is 0;")
    );
    taps.contact_rows = Value::Int(2);
    taps.width = Value::Int(500);
    assert!(check_taps(&taps).unwrap_err().0.ends_with("not both"));
    taps.contact_rows = Value::Int(1);
    assert_eq!(check_taps(&taps), Ok(()));
}

#[test]
fn a_rows_options_after_its_pattern() {
    let up = Value::from("up");
    let no = Value::Bool(false);
    assert!(
        row("A ~", &Value::None, &Value::Int(-1), &no)
            .unwrap_err()
            .0
            .contains("stands")
    );
    assert_eq!(
        row("A", &Value::None, &Value::Int(-1), &no).unwrap_err().0,
        "sd is None; a row's sources and drains are \"up\" or \"down\""
    );
    assert!(
        row("A", &up, &Value::Int(-1), &Value::None)
            .unwrap_err()
            .0
            .starts_with("dummies is -1")
    );
    assert_eq!(
        row("A", &up, &Value::Int(0), &Value::Int(1)).unwrap_err().0,
        "butted is 1; whether a row's ends are butted to taps is True or False"
    );
    assert_eq!(
        row_call("A", &up, &Value::Int(0), &Value::Int(0)),
        "row(\"A\", sd=\"up\")"
    );
}

fn tap_item_of(net: &str, ring: &str, around: &str) -> Item {
    let mut taps = Taps::on(net);
    taps.ring = ring.to_string();
    taps.around = around.to_string();
    Item::Row(CellRow::Taps(taps))
}

fn row_item() -> Item {
    Item::Row(CellRow::Transistors(transistors(&["M1"], None)))
}

#[test]
fn a_ring_around_rows_or_a_ring() {
    let guard = Value::from("guard");
    let rows = [
        tap_item_of("vss", "", ""),
        row_item(),
        tap_item_of("vss", "", ""),
    ];
    assert_eq!(ring(&rows, &guard), Ok(String::new()));
    let around = [
        tap_item_of("vdd", "", ""),
        tap_item_of("vss", "inner", ""),
        row_item(),
        tap_item_of("vss", "inner", ""),
        tap_item_of("vdd", "", ""),
    ];
    assert_eq!(ring(&around, &guard), Ok("inner".to_string()));
    // Its name is ASCII's letters, digits and _ alone.
    let wrong = ring(&rows, &Value::from("ü")).unwrap_err().0;
    assert_eq!(
        wrong,
        "name is \"ü\"; a ring's name is letters, digits or '_'"
    );
    let other = [
        tap_item_of("vss", "", ""),
        Item::Other(Value::Int(3)),
        row_item(),
    ];
    assert!(
        ring(&other, &guard)
            .unwrap_err()
            .0
            .starts_with("a ring is its top tap")
    );
    assert_eq!(
        ring_call(&other, &guard),
        "ring(tap(\"vss\"), 3, row(\"M1\", sd=\"up\"), name=\"guard\")"
    );
    let twice = [
        tap_item_of("vdd", "", ""),
        tap_item_of("vdd", "inner", ""),
        row_item(),
        tap_item_of("vdd", "inner", ""),
        tap_item_of("vdd", "", ""),
    ];
    assert!(ring(&twice, &guard).unwrap_err().0.contains("its own net"));
}

#[test]
fn resistors_and_capacitors() {
    let down = Value::from("down");
    let up = Value::from("up");
    assert_eq!(
        resistors("R1 R2 | R3 R4", None, &down),
        Ok((strs(&["R1", "R2"]), Some(strs(&["R3", "R4"]))))
    );
    assert_eq!(
        resistors("R1 R2", None, &up),
        Ok((strs(&["R1", "R2"]), None))
    );
    assert_eq!(
        resistors("R1", Some("R1"), &down).unwrap_err().0,
        "flipped is 'R1'; it names resistors, as flipped=('R1',)"
    );
    assert_eq!(
        resistors("R1|R2 | R3 | R4", None, &down).unwrap_err().0,
        "\"|\", the axis, stands apart from the names"
    );
    assert_eq!(
        resistors("R1", None, &Value::from("left")).unwrap_err().0,
        "tap is 'left'; its substrate tap stands \"down\" (below the resistors) or \"up\" (above \
         them)"
    );
    assert_eq!(
        resistors("R1", None, &Value::None).unwrap_err().0,
        "tap is None; its substrate tap stands \"down\" (below the resistors) or \"up\" (above \
         them)"
    );
    assert_eq!(
        resistor_sides(&strs(&["R2", "R1", "R2", "R1"]), None)
            .unwrap_err()
            .0,
        "names R1, R2 more than once; a resistor row draws each resistor once, each multiplier a \
         strip of its own"
    );
    assert_eq!(
        resistors_flipped(&strs(&["R1"]), &strs(&["R9", "R3", "R9"]))
            .unwrap_err()
            .0,
        "flips R3, R9, which it doesn't name"
    );
    let turns = |pairs: &[(&str, i64)]| -> Vec<(String, i64)> {
        pairs.iter().map(|(n, a)| (n.to_string(), *a)).collect()
    };
    assert_eq!(
        resistors_turns(&turns(&[("R2", 180), ("R1", 180)])),
        Ok(ResistorTurns {
            flipped: strs(&["R2", "R1"]),
            turned: Vec::new()
        })
    );
    // Half turns are its `flipped`, quarter turns its `turned`, each in
    // the order written.
    assert_eq!(
        resistors_turns(&turns(&[("R3", 270), ("R1", 180), ("R2", 90)])),
        Ok(ResistorTurns {
            flipped: strs(&["R1"]),
            turned: turns(&[("R3", 270), ("R2", 90)])
        })
    );
    for twice in [
        turns(&[("R2", 180), ("R1", 180), ("R2", 180)]),
        turns(&[("R2", 90), ("R2", 180)]),
        turns(&[("R2", 90), ("R2", 270)]),
    ] {
        assert_eq!(
            resistors_turns(&twice).unwrap_err().0,
            "turns R2 twice; name each unit once"
        );
    }
    assert_eq!(
        resistors_turns(&turns(&[("R1", 45)])).unwrap_err().0,
        "turns R1 45 degrees; a turn is counterclockwise, 90, 180 or 270"
    );
    assert_eq!(check_turn("X1", 270), Ok(()));
    assert_eq!(
        check_turn("X1", 360).unwrap_err().0,
        "turns X1 360 degrees; a turn is counterclockwise, 90, 180 or 270"
    );
    let row = Resistors {
        left: strs(&["R1", "R2"]),
        right: Some(strs(&["R3", "R4"])),
        name: Value::from("loads"),
        tap: Value::from("down"),
        flipped: Value::List(vec![Value::from("R1")]),
        flipped_names: strs(&["R1"]),
        turned: Vec::new(),
        source: Some("a.py:3".into()),
    };
    assert_eq!(
        resistors_repr(&row),
        "resistors('R1 R2 | R3 R4', name='loads', tap='down', flipped=['R1'])"
    );
    assert_eq!(
        check_resistors(&Resistors {
            tap: Value::from("left"),
            ..row.clone()
        })
        .unwrap_err()
        .0,
        "tap is 'left'; its substrate tap stands \"down\" (below the resistors) or \"up\" (above \
         them)"
    );
    // From the axis out, each pair's left one first.
    assert_eq!(
        resistor_images(&row),
        vec![
            ("R1".to_string(), "R4".to_string()),
            ("R4".to_string(), "R1".to_string()),
            ("R2".to_string(), "R3".to_string()),
            ("R3".to_string(), "R2".to_string()),
        ]
    );
    assert_eq!(
        capacitors("C1", &Value::from("up")).unwrap_err().0,
        "contacts is 'up'; its bottom plate's cuts stand \"left\" or \"right\" of its top plates"
    );
    assert!(
        capacitors("C1|", &Value::from("up"))
            .unwrap_err()
            .0
            .contains("no axis")
    );
    assert_eq!(
        one_capacitor(&strs(&["C1", "C2"])).unwrap_err().0,
        "it names 2 capacitors; a row draws one capacitor: put each in a row of its own"
    );
}

#[test]
fn a_row_of_a_diode_names_one_diode_with_no_axis_or_marks() {
    assert_eq!(diodes(" D1 "), Ok(strs(&["D1"])));
    assert_eq!(
        diodes("D1 | D2").unwrap_err().0,
        "its pattern holds '|'; a row draws one diode, so it has no axis or marks"
    );
    assert_eq!(
        diodes("D1 ~ D2").unwrap_err().0,
        "its pattern holds '~'; a row draws one diode, so it has no axis or marks"
    );
    assert_eq!(
        diodes("").unwrap_err().0,
        "it names no diode; a row names one"
    );
    assert_eq!(
        diodes("D1 D2").unwrap_err().0,
        "it names 2 diodes; a row draws one diode, with its own tap: put each in a row of its \
         own"
    );
    let row = Diodes {
        names: strs(&["D1"]),
        name: Value::from("guard"),
        source: Some("a.stk:3".into()),
    };
    assert_eq!(check_diodes(&row), Ok(()));
    assert_eq!(diodes_repr(&row), "diodes('D1', name='guard')");
    assert_eq!(
        diodes_call("D1 D2", &Value::from("guard")),
        "diodes('D1 D2', name='guard')"
    );
    let two = Diodes {
        names: strs(&["D1", "D2"]),
        ..row
    };
    assert!(check_diodes(&two).unwrap_err().0.contains("names 2 diodes"));
}

#[test]
fn a_row_of_units_names_a_capacitor_or_none_at_each_place() {
    assert_eq!(
        capacitor_units("C1 - C2 C1", &Value::from("down")),
        Ok((strs(&["C1", "-", "C2", "C1"]), None))
    );
    assert_eq!(
        capacitor_units("C1 | C2", &Value::from("down")),
        Ok((strs(&["C1"]), Some(strs(&["C2"]))))
    );
    assert_eq!(
        capacitor_units("CD C1 - | - C2 CD", &Value::from("up")),
        Ok((strs(&["CD", "C1", "-"]), Some(strs(&["-", "C2", "CD"]))))
    );
    assert_eq!(
        capacitor_units("C1|C2", &Value::from("down"))
            .unwrap_err()
            .0,
        "\"|\", the axis, stands apart from the names"
    );
    assert_eq!(
        capacitor_units("C1 | C2 | C3", &Value::from("down"))
            .unwrap_err()
            .0,
        "it has 2 axes; a row has at most one \"|\""
    );
    assert_eq!(
        capacitor_units("C1 C1 | C2", &Value::from("down"))
            .unwrap_err()
            .0,
        "it has 2 places left of the axis and 1 right of it; a mirrored row has as many places on \
         each side, each the mirror image of the one at the mirrored place"
    );
    assert_eq!(
        capacitor_units("C1 - | C2 C2", &Value::from("down"))
            .unwrap_err()
            .0,
        "C2 stands opposite an empty place, \"-\"; in a mirrored row of units an empty place \
         mirrors an empty place"
    );
    assert!(
        capacitor_units("C1 ~ C1", &Value::from("up"))
            .unwrap_err()
            .0
            .starts_with("its pattern holds '~'")
    );
    assert_eq!(
        capacitor_units("- -", &Value::from("up")).unwrap_err().0,
        "it names no capacitor; a row of units names a capacitor at one place at least, and \"-\" \
         at an empty one"
    );
    assert_eq!(
        capacitor_units("- | -", &Value::from("up")).unwrap_err().0,
        "it names no capacitor; a row of units names a capacitor at one place at least, and \"-\" \
         at an empty one"
    );
    assert_eq!(
        capacitor_units("C1", &Value::from("left")).unwrap_err().0,
        "legs is 'left'; its units' legs leave them \"down\" or \"up\", towards a channel"
    );
    let row = |turned: &[(&str, i64)]| CapacitorUnits {
        places: strs(&["C1", "-", "C2", "C1"]),
        right: None,
        name: Value::from("units"),
        legs: Value::from("down"),
        turned: turned.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
        source: None,
    };
    assert_eq!(row(&[]).names(), strs(&["C1", "C2"]));
    assert_eq!(
        (unit_count(&row(&[]), "C1"), unit_count(&row(&[]), "-")),
        (2, 1)
    );
    assert_eq!(unit_turn(&row(&[("C2", 270)]), "C2"), 270);
    assert_eq!(unit_turn(&row(&[("C2", 270)]), "C1"), 0);
    assert_eq!(
        capacitor_units_repr(&row(&[("C1", 90)])),
        "capacitor_units('C1 - C2 C1', name='units', legs='down', turned={'C1': 90})"
    );
    assert_eq!(
        check_capacitor_units(&row(&[("C1", 90), ("C2", 180)])),
        Ok(())
    );
    let mirrored = |turned: &[(&str, i64)]| CapacitorUnits {
        places: strs(&["CD", "C1", "-"]),
        right: Some(strs(&["-", "C2", "CD"])),
        name: Value::from("caps"),
        legs: Value::from("down"),
        turned: turned.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
        source: None,
    };
    assert_eq!(mirrored(&[]).names(), strs(&["CD", "C1", "C2"]));
    assert_eq!(
        (
            unit_count(&mirrored(&[]), "CD"),
            unit_count(&mirrored(&[]), "C1"),
            unit_count(&mirrored(&[]), "C2"),
            unit_count(&mirrored(&[]), "-"),
        ),
        (2, 1, 1, 2)
    );
    assert_eq!(
        unit_images(&mirrored(&[])),
        Ok(vec![
            ("CD".to_string(), "CD".to_string()),
            ("C1".to_string(), "C2".to_string()),
            ("C2".to_string(), "C1".to_string()),
        ])
    );
    // Conflicting images within a mirrored row (A A | B C and A B | C C)
    // are refused when the map is built, naming both candidates.
    let conflict_left = CapacitorUnits {
        places: strs(&["A", "A"]),
        right: Some(strs(&["B", "C"])),
        name: Value::from("caps"),
        legs: Value::from("down"),
        turned: Vec::new(),
        source: None,
    };
    assert_eq!(
        unit_images(&conflict_left).unwrap_err().0,
        "A is mirrored to C and to B; every unit of a capacitor must mirror onto units of one \
         capacitor"
    );
    let conflict_right = CapacitorUnits {
        places: strs(&["A", "B"]),
        right: Some(strs(&["C", "C"])),
        name: Value::from("caps"),
        legs: Value::from("down"),
        turned: Vec::new(),
        source: None,
    };
    assert_eq!(
        unit_images(&conflict_right).unwrap_err().0,
        "C is mirrored to A and to B; every unit of a capacitor must mirror onto units of one \
         capacitor"
    );
    // Legacy declaration with space-separated empty places in a single entry
    // (`("- -",)` with no right half) is still refused as naming no capacitor.
    let empty_tokens = CapacitorUnits {
        places: strs(&["- -"]),
        right: None,
        name: Value::from("caps"),
        legs: Value::from("down"),
        turned: Vec::new(),
        source: None,
    };
    assert_eq!(
        check_capacitor_units(&empty_tokens).unwrap_err().0,
        "it names no capacitor; a row of units names a capacitor at one place at least, and \"-\" \
         at an empty one"
    );
    assert_eq!(
        capacitor_units_repr(&mirrored(&[])),
        "capacitor_units('CD C1 - | - C2 CD', name='caps', legs='down')"
    );
    // Both turned a quarter, or one turned 180, passes; a quarter on one
    // side alone is refused.
    assert_eq!(
        check_capacitor_units(&mirrored(&[("C1", 90), ("C2", 270)])),
        Ok(())
    );
    assert_eq!(check_capacitor_units(&mirrored(&[("C1", 180)])), Ok(()));
    assert_eq!(
        check_capacitor_units(&mirrored(&[("C1", 90)]))
            .unwrap_err()
            .0,
        "turns C1 a quarter, but not C2, its mirror image; turn both of a pair alike"
    );
    assert_eq!(
        check_capacitor_units(&mirrored(&[("C2", 270)]))
            .unwrap_err()
            .0,
        "turns C2 a quarter, but not C1, its mirror image; turn both of a pair alike"
    );
    for (turned, words) in [
        (vec![("C3", 90)], "turns C3, which it doesn't name"),
        (vec![("-", 90)], "turns -, which it doesn't name"),
        (
            vec![("C1", 90), ("C1", 180)],
            "turns C1 twice; give each capacitor that it turns one turn",
        ),
        (
            vec![("C2", 45)],
            "turns C2 45 degrees; a turn is counterclockwise, 90, 180 or 270",
        ),
    ] {
        assert_eq!(
            check_capacitor_units(&row(&turned)).unwrap_err().0,
            words,
            "{turned:?}"
        );
    }
}

#[test]
fn a_row_of_cells_names_its_instances_and_how_each_stands() {
    assert_eq!(
        instances("X1 X2 | X3 X4"),
        Ok((strs(&["X1", "X2"]), Some(strs(&["X3", "X4"]))))
    );
    assert_eq!(
        instances("X1 | X2 | X3").unwrap_err().0,
        "it has 2 axes; a row has at most one \"|\""
    );
    let row = |left: &[&str], mirrored: &[&str], turned: &[(&str, i64)]| Instances {
        left: strs(left),
        right: None,
        name: Value::from("stages"),
        mirrored: strs(mirrored),
        turned: turned.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
        source: Some("buffer.stk:5".into()),
    };
    assert_eq!(
        check_instances(&row(&["X1", "X2"], &["X1"], &[("X2", 90), ("X1", 180)])),
        Ok(())
    );
    // In order: its sides, what it mirrors, then what it turns.
    for (found, wrong) in [
        (
            row(&[], &[], &[]),
            "it names no instances; a row names one or more",
        ),
        (
            row(&["X2", "X1", "X2"], &["X9"], &[]),
            "names X2 more than once; a row of cells places each instance once",
        ),
        (
            row(&["X1"], &["X9", "X3", "X9"], &[]),
            "mirrors X3, X9, which it doesn't name",
        ),
        (
            row(&["X1"], &["X1", "X1"], &[("X9", 90)]),
            "mirrors X1 twice; name each instance that it mirrors once",
        ),
        (
            row(&["X1"], &[], &[("X9", 90)]),
            "turns X9, which it doesn't name",
        ),
        (
            row(&["X1"], &[], &[("X1", 90), ("X1", 90)]),
            "turns X1 twice; give each instance that it turns one turn",
        ),
        (
            row(&["X1", "X2"], &[], &[("X2", 0), ("X1", 45)]),
            "turns X2 0 degrees; a turn is counterclockwise, 90, 180 or 270",
        ),
    ] {
        assert_eq!(check_instances(&found), Err(Wrong(wrong.to_string())));
    }
    assert_eq!(
        instances_repr(&row(&["X1", "X2"], &["X1"], &[("X2", 270), ("X1", 90)])),
        "instances('X1 X2', name='stages', mirrored=('X1',), turned={'X2': 270, 'X1': 90})"
    );
    let mut halves = row(&["X1"], &[], &[]);
    halves.right = Some(strs(&["X2"]));
    assert_eq!(halves.names(), strs(&["X1", "X2"]));
    assert_eq!(
        instances_repr(&halves),
        "instances('X1 | X2', name='stages')"
    );
    assert_eq!(
        instances_call("X1  X2", &Value::Int(3)),
        "instances('X1  X2', name=3)"
    );
    // The old instance_rows_test.py's
    // `DeclarationTest.test_a_row_names_instances_and_how_each_stands`, of
    // the deleted `native.instances`: a row of two, X1 mirrored and X2
    // turned a quarter, and its code; a mirrored row of one a side; and a
    // row of none, which its check refuses
    // (`test_a_row_that_isnt_one_is_refused_after_its_line`).
    assert_eq!(instances("X1 X2"), Ok((strs(&["X1", "X2"]), None)));
    let stages = row(&["X1", "X2"], &["X1"], &[("X2", 90)]);
    assert_eq!(check_instances(&stages), Ok(()));
    assert_eq!(
        instances_repr(&stages),
        "instances('X1 X2', name='stages', mirrored=('X1',), turned={'X2': 90})"
    );
    assert_eq!(
        instances("X1 | X2"),
        Ok((strs(&["X1"]), Some(strs(&["X2"]))))
    );
    assert_eq!(instances(""), Ok((Vec::new(), None)));
}

#[test]
fn a_frames_name_is_a_word() {
    assert_eq!(check_frame(&Value::from("_core2"), 1), Ok(()));
    // Subsequent characters follow Rust's `char::is_alphanumeric() || '_'`,
    // accepting letters and numbers beyond ASCII (including Unicode
    // `Alphabetic` characters such as the `So` symbol U+24B6) while refusing
    // punctuation, spaces and non-alphanumeric symbols.
    assert_eq!(check_frame(&Value::from("aµ²٣Ⅻ"), 1), Ok(()));
    assert_eq!(check_frame(&Value::from("a\u{345}"), 1), Ok(()));
    assert_eq!(check_frame(&Value::from("a\u{24b6}"), 1), Ok(()));
    assert!(check_frame(&Value::from("a-b"), 1).is_err());
    assert!(check_frame(&Value::from("a b"), 1).is_err());
    assert!(check_frame(&Value::from("a.b"), 1).is_err());
    assert!(check_frame(&Value::from("a\u{2603}"), 1).is_err());
    assert!(check_frame(&Value::from("µa"), 1).is_err());
    assert!(check_frame(&Value::Int(5), 1).is_err());
    assert_eq!(
        check_frame(&Value::from("core"), 0).unwrap_err().0,
        "a frame holds one row or more"
    );
    assert_eq!(frame_call(&Value::from("a'b")), "frame('a\\'b')");
}

#[test]
fn located_names_a_source_where_it_has_one() {
    assert_eq!(located(&Some("a.py:1".to_string()), "x"), "a.py:1: x");
    assert_eq!(located(&Some(String::new()), "x"), "x");
    assert_eq!(located(&None, "x"), "x");
}
