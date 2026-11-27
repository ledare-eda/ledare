use super::*;

#[test]
fn names_sort_by_their_code_points() {
    let mut names: Vec<&[u8]> = vec![b"\x80", "\u{e9}".as_bytes(), b"b", "\u{1F600}".as_bytes()];
    names.sort_by_key(|n| code_points(n));
    assert_eq!(
        names,
        [
            &b"b"[..],
            "\u{e9}".as_bytes(),
            b"\x80",
            "\u{1F600}".as_bytes()
        ]
    );
}

#[test]
fn a_repr_is_pythons() {
    assert_eq!(repr(b"a'b"), "\"a'b\"");
    assert_eq!(repr(b"a'\"b"), "'a\\'\"b'");
    assert_eq!(repr(b"\\\n"), "'\\\\\\n'");
    // A lone surrogate, as surrogatepass writes it, and a byte of no code
    // point, read as U+DC00 plus it.
    assert_eq!(repr(b"\xed\xb2\x80"), "'\\udc80'");
    assert_eq!(repr(b"\x80"), "'\\udc80'");
    assert_eq!(text(b"\x80"), None);
    assert_eq!(text("\u{e9}".as_bytes()), Some("\u{e9}".to_string()));
}
