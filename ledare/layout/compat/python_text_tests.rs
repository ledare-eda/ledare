use super::*;

#[test]
fn bytes_of_no_utf8_are_printed_and_quoted_as_python_writes_their_surrogates() {
    // os.fsdecode(b"a\xe2\x82b\xff") is 'a\udce2\udc82b\udcff'.
    assert_eq!(printed(b"a\xe2\x82b\xff"), "a\\udce2\\udc82b\\udcff");
    assert_eq!(printed("é\n".as_bytes()), "é\n");
    assert_eq!(repr(b"a\xe2\x82b\xff"), "'a\\udce2\\udc82b\\udcff'");
    assert_eq!(repr(b"it's"), "\"it's\"");
    assert_eq!(repr(b"it's \xff"), "\"it's \\udcff\"");
    // A single quote of one run and a double of another: single quotes,
    // the single quote escaped.
    assert_eq!(repr(b"it's\xff\""), "'it\\'s\\udcff\"'");
    assert_eq!(repr(b"\xff\x00\n"), "'\\udcff\\x00\\n'");
    assert_eq!(repr(b""), "''");
}

#[test]
fn ints_read_as_pythons_int_reads_them() {
    // Each as the hermetic interpreter's int() read it.
    for read in [
        "1",
        " 1 ",
        "+1",
        "-1",
        "1_000",
        "0001",
        "\x0b1",
        "\u{a0}1",
        "1\u{2003}",
        "\u{663}",
        "-\u{663}",
        "\u{661}_\u{662}",
        "1_\u{663}",
        "\u{1d7ce}",
        "\u{85}1",
    ] {
        assert!(int_literal(read.as_bytes()), "{read:?}");
    }
    for refused in [
        "_1", "1_", "1__0", "- 1", "\x1c1", "1\x1c", "\u{b2}", "1\x7f", "", " ", "+", "1 2", "--1",
        "1.0", "0x10",
    ] {
        assert!(!int_literal(refused.as_bytes()), "{refused:?}");
    }
    assert!(!int_literal(b"1\xff"));
    assert!(int_literal("1".repeat(4300).as_bytes()));
    assert!(!int_literal("1".repeat(4301).as_bytes()));
    // The limit counts digits, not underscores.
    assert!(!int_literal(format!("{}1", "1_".repeat(4300)).as_bytes()));
    assert!(int_literal(format!("{}1", "1_".repeat(4299)).as_bytes()));
}

#[test]
fn the_decimal_digits_are_unicodes_680() {
    let digits: Vec<char> = (0..=0x10ffff)
        .filter_map(char::from_u32)
        .filter(|&c| decimal(c).is_some())
        .collect();
    assert_eq!(digits.len(), 680);
    assert_eq!(decimal('7'), Some(7));
    assert_eq!(decimal('\u{669}'), Some(9));
    assert_eq!(decimal('\u{1fbf9}'), Some(9));
    assert_eq!(decimal('\u{1fbfa}'), None);
    assert_eq!(decimal('\u{b2}'), None);
    assert_eq!(decimal('/'), None);
}

#[test]
fn negative_numbers_are_argparses() {
    for (text, found) in [
        ("-1\n", true),
        ("-1\n\n", false),
        ("-\u{663}", true),
        ("-.5", true),
        ("-1.", false),
        ("-1.5\n", true),
        ("-\u{b2}", false),
        ("-", false),
        ("1", false),
        ("-1.2.3", false),
        ("-a", false),
    ] {
        assert_eq!(negative_number(text.as_bytes()), found, "{text:?}");
    }
}

#[test]
fn decoding_errors_are_in_the_codecs_words() {
    // Each as the hermetic interpreter's bytes.decode("utf-8") wrote it.
    for (bytes, words) in [
        (
            &b"\xff"[..],
            "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte",
        ),
        (
            b"a\xe2\x82",
            "'utf-8' codec can't decode bytes in position 1-2: unexpected end of data",
        ),
        (
            b"\xe2A",
            "'utf-8' codec can't decode byte 0xe2 in position 0: invalid continuation byte",
        ),
        (
            b"\xe2\x82A",
            "'utf-8' codec can't decode bytes in position 0-1: invalid continuation byte",
        ),
        (
            b"\xf0\x9f\x98",
            "'utf-8' codec can't decode bytes in position 0-2: unexpected end of data",
        ),
        (
            b"\xed\xa0\x80",
            "'utf-8' codec can't decode byte 0xed in position 0: invalid continuation byte",
        ),
        (
            b"\xe0\x80",
            "'utf-8' codec can't decode byte 0xe0 in position 0: invalid continuation byte",
        ),
        (
            b"\xc0\xaf",
            "'utf-8' codec can't decode byte 0xc0 in position 0: invalid start byte",
        ),
        (
            b"\xf4\x90\x80\x80",
            "'utf-8' codec can't decode byte 0xf4 in position 0: invalid continuation byte",
        ),
        (
            b"ok\xf0\x9f",
            "'utf-8' codec can't decode bytes in position 2-3: unexpected end of data",
        ),
    ] {
        assert_eq!(decode_error(bytes).as_deref(), Some(words), "{bytes:?}");
    }
    assert_eq!(decode_error("é".as_bytes()), None);
}

#[test]
fn paths_are_pathlibs() {
    for (given, held, last) in [
        ("", ".", ""),
        (".", ".", ""),
        ("a//b/./c/", "a/b/c", "c"),
        ("/", "/", ""),
        ("//", "//", ""),
        ("///a", "/a", "a"),
        ("//a/b", "//a/b", "b"),
        ("./x", "x", "x"),
        ("a/..", "a/..", ".."),
    ] {
        assert_eq!(path(OsStr::new(given)), OsStr::new(held), "{given:?}");
        assert_eq!(name(OsStr::new(given)), OsStr::new(last), "{given:?}");
    }
}

#[test]
fn word_characters_are_pythons_137936() {
    let words = (0..=0x10ffff)
        .filter_map(char::from_u32)
        .filter(|&c| is_word(c))
        .count();
    assert_eq!(words, 137_936);
    for c in ['a', 'Z', '0', '_', 'é', 'ß', '\u{663}', '\u{b2}'] {
        assert!(is_word(c), "{c:?}");
    }
    for c in ['.', '-', '+', '$', ' ', '\'', '"', '\u{301}'] {
        assert!(!is_word(c), "{c:?}");
    }
}

/// Python's limit of an int's digits read as CPython reads
/// PYTHONINTMAXSTRDIGITS when it starts: 0 or at least 640, a C int of
/// `strtol`'s, after spaces and of a sign; of anything else, Python's
/// refusal to start.
#[test]
fn the_int_digits_limit_is_read_as_python_reads_it() {
    let read = |given: Option<&str>| int_max_str_digits_of(given.map(str::as_bytes));
    for (given, limit) in [
        (None, 4300),
        (Some(""), 4300),
        (Some("0"), 0),
        (Some("-0"), 0),
        (Some("640"), 640),
        (Some("+700"), 700),
        (Some(" \t\n\x0b\x0c\r5000"), 5000),
        (Some("0000000000000000000000000640"), 640),
        (Some("2147483647"), 2_147_483_647),
    ] {
        assert_eq!(read(given), Some(limit), "{given:?}");
    }
    for given in [
        "639",
        "1",
        "-1",
        "-640",
        "640 ",
        " ",
        "+",
        "-",
        "6_40",
        "0x280",
        "640.0",
        "2147483648",
        "99999999999999999999999",
        "\u{a0}640",
        "٦٤٠",
    ] {
        assert_eq!(read(Some(given)), None, "{given:?}");
    }
    assert!(int_max_str_digits_of(Some(b"64\xff")).is_none());
}

/// What CPython 3.12 refuses to start of, in its words: a PYTHONUTF8 but
/// empty, 0 or 1, then a PYTHONINTMAXSTRDIGITS that it doesn't read as a
/// limit; else nothing.
#[test]
fn an_environment_that_python_refuses_to_start_of_is_its_words() {
    let of = |utf8: Option<&str>, digits: Option<&str>| {
        startup_refusal(&|name: &str| match name {
            "PYTHONUTF8" => utf8.map(|v| v.as_bytes().to_vec()),
            "PYTHONINTMAXSTRDIGITS" => digits.map(|v| v.as_bytes().to_vec()),
            _ => None,
        })
    };
    assert_eq!(of(None, None), None);
    assert_eq!(of(Some("1"), Some("640")), None);
    assert_eq!(of(Some(""), Some("0")), None);
    assert_eq!(of(Some("2"), Some("1")), Some(UTF8_MODE_REFUSED));
    assert_eq!(of(None, Some("639")), Some(DIGITS_REFUSED));
}

/// A codec's name is UTF-8's as CPython 3.12's `codecs.lookup` finds it,
/// each name's verdict the build's interpreter's: `utf_8`, or an alias of
/// it, that name or with its `.`s made `_`, of the name with each run of
/// characters but ASCII letters, digits and `.` one `_`, none at its ends,
/// lower-cased.
#[test]
fn a_codecs_name_is_utf8s_as_pythons_codecs_look_it_up() {
    for name in [
        "utf-8",
        "UTF8",
        "UTF_8",
        "U8",
        "utf",
        " utf-8 ",
        "utf--8",
        "utf 8",
        "utf8_",
        "_utf8",
        "utf8.ucs2",
        "utf8-ucs4",
        "cp65001",
        "utf\u{e9}8",
    ] {
        assert!(is_utf8(name.as_bytes()), "{name:?}");
    }
    for name in [
        "",
        "ascii",
        "latin-1",
        "utf-8-sig",
        "utf_8_sig",
        "utf.8",
        "Utf.8",
        "utf-8.",
        "x-utf-8",
        "u.8",
        "utf8.ucs.2",
    ] {
        assert!(!is_utf8(name.as_bytes()), "{name:?}");
    }
}

/// An int of more digits than a limit, past 640, refused, as Python's
/// int() refuses it under a smaller `sys.set_int_max_str_digits`; 0 for
/// none.
#[test]
fn an_int_past_a_limit_of_its_digits_is_refused() {
    let digits = "1".repeat(641);
    assert!(!int_literal_within(digits.as_bytes(), 640));
    assert!(int_literal_within(digits.as_bytes(), 641));
    assert!(int_literal_within("1".repeat(5000).as_bytes(), 0));
    assert!(int_literal_within(
        format!("-{}", "1_".repeat(639) + "1").as_bytes(),
        640
    ));
}

/// A str's code points as Python decodes its bytes with "surrogateescape":
/// each byte of no UTF-8 its lone surrogate, U+DC80 to U+DCFF, so that
/// `sorted` orders them after `é`.
#[test]
fn code_points_are_the_strs_of_surrogateescape() {
    assert_eq!(code_points("é".as_bytes()), vec![0xe9]);
    assert_eq!(code_points(b"a\x80"), vec![0x61, 0xdc80]);
    assert!(code_points(b"\x80") > code_points("é".as_bytes()));
}
