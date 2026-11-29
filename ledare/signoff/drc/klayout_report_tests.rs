// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! KLayout's categories as klayout_report.py reads them with ElementTree;
//! the port's probe holds them to it on every block's and fixture's report
//! (proposals/done/signoff_table_in_rust.md, MR 1).

use super::*;

fn found(text: &str) -> Vec<String> {
    categories(text).expect("read")
}

/// Every category, within another by its path, each once, sorted; the
/// descriptions and the items aren't read.
#[test]
fn each_category_by_its_path() {
    let report = r#"<?xml version="1.0" encoding="utf-8"?>
<report-database>
 <description>DRC</description>
 <categories>
  <category>
   <name>M2.1</name>
   <description>Min. width</description>
   <categories>
    <category><name>b</name></category>
    <category><name>a</name></category>
   </categories>
  </category>
  <category><name>M1.1</name><description>x</description></category>
  <category><name>M1.1</name></category>
 </categories>
 <cells/>
 <items><item><category>'M1.1'</category></item></items>
</report-database>
"#;
    assert_eq!(found(report), ["M1.1", "M2.1", "M2.1.a", "M2.1.b"]);
}

/// A category without a name is "", and its own categories ".<name>"; a
/// name's text is what precedes its first child element, comments and
/// processing instructions left out, its spaces kept.
#[test]
fn a_names_text_as_element_tree_holds_it() {
    let report = "<r><categories>\
        <category><categories><category><name>x</name></category></categories></category>\
        <category><name> a<!-- c -->b<?pi?>c<i>d</i>e</name></category>\
        <category><name><![CDATA[<cdata>]]>&amp;</name></category>\
        </categories></r>";
    assert_eq!(found(report), ["", " abc", ".x", "<cdata>&"]);
}

/// The root's first `categories` alone, a category's first `name` alone,
/// and elements of a namespace, which ElementTree's names don't match, none.
#[test]
fn only_what_element_tree_finds() {
    let report = "<r xmlns:k='urn:k'>\
        <categories><category><name>first</name><name>second</name></category>\
        <k:category><name>spaced</name></k:category></categories>\
        <categories><category><name>later</name></category></categories>\
        <deeper><categories><category><name>nested</name></category></categories></deeper>\
        </r>";
    assert_eq!(found(report), ["first"]);
    assert!(found("<r/>").is_empty());
}

/// One byte order mark is skipped, as the Python's parser skips it; a
/// second, which that parser refuses, is refused.
#[test]
fn a_byte_order_mark() {
    let report = "\u{feff}<?xml version='1.0'?>\
        <r><categories><category><name>M1.1</name></category></categories></r>";
    assert_eq!(found(report), ["M1.1"]);
    assert_eq!(
        categories("\u{feff}\u{feff}<r/>"),
        Err("it has a second byte order mark".to_string())
    );
}

/// A document type is refused, whatever it declares: the Python's parser
/// reads its default attributes and its entities' line ends otherwise than
/// this one would (a default `xmlns` takes `categories` out of the names
/// that ElementTree finds; an entity's `&#13;` stays a carriage return).
#[test]
fn a_document_type_is_refused() {
    let refused = Err("it has a document type, which isn't read".to_string());
    assert_eq!(
        categories(
            "<!DOCTYPE r [<!ENTITY m \"M\">]>\
             <r><categories><category><name>&m;1.1</name></category></categories></r>"
        ),
        refused
    );
    assert_eq!(
        categories(
            "<!DOCTYPE r [<!ATTLIST categories xmlns CDATA 'urn:x'>]>\
             <r><categories><category><name>RULE</name></category></categories></r>"
        ),
        refused
    );
    assert_eq!(
        categories(
            "<!DOCTYPE r [<!ENTITY nm \"a&#13;b\">]>\
             <r><categories><category><name>&nm;</name></category></categories></r>"
        ),
        refused
    );
}

/// What isn't XML, and XML of another encoding, are refused.
#[test]
fn what_it_refuses() {
    assert!(categories("<r><categories>").is_err());
    assert_eq!(
        categories("<?xml version='1.0' encoding='ISO-8859-1'?><r/>"),
        Err("its encoding is ISO-8859-1, and only UTF-8 is read".to_string())
    );
    assert!(categories("<?xml version=\"1.0\" encoding=\"UTF8\"?><r/>").is_ok());

    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let missing = Path::new("/nonexistent/drc.lyrdb");
    assert_eq!(
        read_categories(missing),
        Err("/nonexistent/drc.lyrdb: No such file or directory (os error 2)".to_string())
    );
    let non_utf8 = Path::new(OsStr::from_bytes(b"/nonexistent/bad-\xff.lyrdb"));
    assert_eq!(
        read_categories(non_utf8),
        Err("/nonexistent/bad-\u{fffd}.lyrdb: No such file or directory (os error 2)".to_string())
    );
}
