// Tests of the crate `failure_words`: its numbers as Python writes them,
// which failure_words_test.py holds, with every text, to the Python's own.

use super::*;
use expansion_rust_proto::ledare::stick::Origin;

#[test]
fn ints_of_any_size_divide_as_python_divides_them() {
    assert_eq!(true_divide_big(&BigInt::from(1500), 1000), Some(1.5));
    // Past i128: 10^40 / 1000 is 10^37, and 2^200 / 1000 the nearest float.
    let big: BigInt = "10000000000000000000000000000000000000000"
        .parse()
        .expect("int");
    assert_eq!(true_divide_big(&big, 1000), Some(1e37));
    let power = BigInt::from(1) << 200;
    assert_eq!(true_divide_big(&power, 1000), Some(2f64.powi(200) / 1000.0));
    assert_eq!(
        true_divide_big(&-power, 1000),
        Some(-(2f64.powi(200) / 1000.0))
    );
    // Past a float's range: None, Python's OverflowError.
    assert_eq!(true_divide_big(&(BigInt::from(1) << 1100), 1000), None);
}

#[test]
fn lengths_and_figures_are_written_as_python_writes_them() {
    assert_eq!(um(280), "0.28");
    assert_eq!(um(-5), "-0.005");
    assert_eq!(um_big(&BigInt::from(4156)), "4.156");
    assert_eq!(um_big(&BigInt::from(1000)), "1");
    assert_eq!(um_big(&BigInt::from(0)), "0");
    assert_eq!(um_big(&BigInt::from(-1)), "-0.001");
    assert_eq!(positional("110.0"), "110");
    assert_eq!(positional("1e-09"), "0.000000001");
    assert_eq!(positional("1.798e+308"), format!("1798{}", "0".repeat(305)));
    assert_eq!(positional("inf"), "inf");
    assert_eq!(exact(10.0), "10");
    assert_eq!(rounded(1234.5678), "1235");
}

#[test]
fn order_counts_past_64_bits_are_written_whole() {
    // Python's ints don't wrap: two groups of i64::MAX pairs each are
    // 18446744073709551614 order choices, and five, the two past the first
    // three counted together, as many again.
    let group = |first: ItemKind, second: ItemKind| OrderKinds {
        first,
        second,
        pairs: i64::MAX,
        relations: 1,
    };
    let two = OpenChoices {
        order_kinds: vec![
            group(ItemKind::Pin, ItemKind::Via),
            group(ItemKind::Via, ItemKind::Via),
        ],
        ..Default::default()
    };
    assert!(
        left_open(&two).starts_with("the pass left open 18446744073709551614 order choices"),
        "{}",
        left_open(&two)
    );
    let five = OpenChoices {
        order_kinds: [
            ItemKind::Pin,
            ItemKind::Junction,
            ItemKind::Via,
            ItemKind::Boundary,
            ItemKind::Segment,
        ]
        .into_iter()
        .map(|kind| group(kind, kind))
        .collect(),
        ..Default::default()
    };
    let said = left_open(&five);
    assert!(
        said.contains("46116860184273879035 order choices"),
        "{said}"
    );
    assert!(
        said.contains("18446744073709551614 between other items"),
        "{said}"
    );
}

#[test]
fn a_places_line_is_found_without_reading_the_text_before_it() {
    // 16,000 names, each on a line of its own: the positions read the text
    // once to find its lines, and then each name's line up to it, where
    // reading the text before each name read it 16,000 times over.
    const N: usize = 16_000;
    let mut text = String::new();
    let mut expanded = Expanded::default();
    for at in 0..N {
        let start = text.len() as u32;
        text.push_str(&format!("  n{at}\n"));
        expanded.provenance.push(Origin {
            name: format!("n{at}"),
            start: start + 2,
            end: text.len() as u32 - 1,
            what: "a name".to_string(),
            ..Default::default()
        });
    }
    let names: Vec<String> = (0..N).map(|at| format!("n{at}.x")).collect();
    READ.with(|read| read.set(0));
    let said = located(
        &Failure::Unanchored(names),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    assert!(said.contains("n15999.x (b.stk:16000:3)"));
    let read = READ.with(|read| read.get());
    assert!(read <= 2 * text.len(), "{read} of {}", text.len());
}

#[test]
fn each_name_named_again_is_compared_once() {
    // 8,000 points, each named twice, by its x and its y: the second of
    // each compared with the first, and a few more with a name whose hash's
    // tag is the same, where a scan of the names kept compared each with
    // every one before it, 32,000,000.
    const N: usize = 8_000;
    let mut text = String::new();
    let mut expanded = Expanded::default();
    for at in 0..N {
        let start = text.len() as u32;
        text.push_str(&format!("n{at}\n"));
        expanded.provenance.push(Origin {
            name: format!("n{at}"),
            start,
            end: start + 1,
            what: "a point".to_string(),
            ..Default::default()
        });
    }
    let names: Vec<String> = (0..N)
        .flat_map(|at| [format!("n{at}.x"), format!("n{at}.y")])
        .collect();
    COMPARED.with(|compared| compared.set(0));
    located(
        &Failure::Unanchored(names),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    let compared = COMPARED.with(|compared| compared.get());
    assert!((N..=2 * N).contains(&compared), "{compared}");
}
