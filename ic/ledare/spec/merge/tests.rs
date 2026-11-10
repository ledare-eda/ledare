//! The parts of merging whose Python semantics Rust's strings don't share:
//! a deck's shared length in characters, not bytes, and the digests'
//! encoding. merge_test.py holds the whole tool to the bytes that the
//! Python merging wrote.

use super::*;

fn request(deck: &str, spiceinit: &[&str], outputs: &[&str]) -> SessionRequest {
    SessionRequest {
        deck: deck.to_string(),
        spiceinit: spiceinit.iter().map(|line| line.to_string()).collect(),
        outputs: outputs
            .iter()
            .map(|name| Output {
                name: name.to_string(),
                plot_prefix: "op".to_string(),
                text: false,
            })
            .collect(),
    }
}

#[test]
fn digests_are_sha256_in_lowercase_hex() {
    // SHA-256 of the empty string: an empty request encodes as no bytes.
    assert_eq!(
        digest(&SessionRequest::default()),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn offsets_count_characters() {
    let text = "µΩ\nä";
    assert_eq!(offset(text, 0), Some(0));
    assert_eq!(offset(text, 2), Some(4));
    assert_eq!(offset(text, 3), Some(5));
    assert_eq!(offset(text, 4), Some(text.len()));
    assert_eq!(offset(text, 5), None);
    assert_eq!(prefix(text, 9), text);
}

#[test]
fn a_key_is_of_whole_lines_counted_in_characters() {
    // Three characters, five bytes, end the shared line.
    let deck = "µΩ\nop\n.endc\n.end\n";
    let shared = request(deck, &[], &[]);
    let found = key(&shared, 3).unwrap().unwrap();
    let mut expected = Sha256::new();
    expected.update("µΩ\n".as_bytes());
    assert_eq!(found, hex(&expected.finalize()));
    assert_eq!(key(&shared, 0), Ok(None));
    for wrong in [2, 4, 5, deck.chars().count() as u32] {
        assert_eq!(
            key(&shared, wrong),
            error(format!("a deck can't share its first {wrong} characters"))
        );
    }
}

#[test]
fn a_key_holds_the_spiceinit() {
    let deck = "* a\nop\n.endc\n.end\n";
    let one = key(&request(deck, &["set a", "set b"], &[]), 4).unwrap();
    let other = key(&request(deck, &["set a\0set b"], &[]), 4).unwrap();
    let joined = key(&request(deck, &["set aset b"], &[]), 4).unwrap();
    assert_eq!(one, other);
    assert_ne!(one, joined);
}

#[test]
fn sessions_are_in_the_order_of_their_first_requests() {
    let keys: BTreeMap<String, Option<String>> = [
        ("d", Some("x")),
        ("a", None),
        ("b", Some("x")),
        ("c", Some("y")),
        ("e", None),
    ]
    .into_iter()
    .map(|(digest, key)| (digest.to_string(), key.map(str::to_string)))
    .collect();
    assert_eq!(
        sessions(&keys),
        vec![
            vec!["a".to_string()],
            vec!["b".to_string(), "d".to_string()],
            vec!["c".to_string()],
            vec!["e".to_string()],
        ]
    );
}

#[test]
fn a_session_holds_each_requests_own_lines_after_the_shared_ones() {
    let first = request(
        "* µ\nalter v 1\nwrite @LEDARE_OUTPUT@/0.raw\n.endc\n.end\n",
        &["set x"],
        &["0.raw"],
    );
    let second = request(
        "* µ\nalter v 2 Ω\nwrite @LEDARE_OUTPUT@/0.raw\n.endc\n.end\n",
        &["set x"],
        &["0.raw"],
    );
    let session = combined_request(&[(first, 4), (second, 4)]).unwrap();
    assert_eq!(
        session.deck,
        "* µ\nalter v 1\nwrite @LEDARE_OUTPUT@/m0_0.raw\nalter v 2 Ω\n\
         write @LEDARE_OUTPUT@/m1_0.raw\n.endc\n.end\n"
    );
    assert_eq!(session.spiceinit, vec!["set x".to_string()]);
    let names: Vec<_> = session.outputs.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["m0_0.raw", "m1_0.raw"]);
}

#[test]
fn a_members_text_output_keeps_its_kind_under_its_members_name() {
    // A read-back, which a command's output sent there writes, as each
    // member's own lines write one (ic/ledare/sim/readback.py).
    let mut member = request(
        "* a\nalter v 1\nwrite @LEDARE_OUTPUT@/0.raw\nshow m > @LEDARE_OUTPUT@/stress_0.show\n.endc\n.end\n",
        &[],
        &["0.raw"],
    );
    member.outputs.push(Output {
        name: "stress_0.show".to_string(),
        plot_prefix: String::new(),
        text: true,
    });
    let session = combined_request(&[(member.clone(), 4), (member, 4)]).unwrap();
    assert!(
        session
            .deck
            .contains("show m > @LEDARE_OUTPUT@/m1_stress_0.show\n")
    );
    let outputs: Vec<_> = session
        .outputs
        .iter()
        .map(|o| (o.name.as_str(), o.text))
        .collect();
    assert_eq!(
        outputs,
        [
            ("m0_0.raw", false),
            ("m0_stress_0.show", true),
            ("m1_0.raw", false),
            ("m1_stress_0.show", true)
        ]
    );
}

#[test]
fn a_session_refuses_what_isnt_a_deck_of_shared_lines() {
    let good = request("* a\nop\n.endc\n.end\n", &[], &[]);
    let unended = request("* a\nop\n", &[], &[]);
    assert_eq!(
        combined_request(&[(good.clone(), 4), (unended, 4)]),
        error("a deck that shares 4 characters isn't one")
    );
    assert_eq!(
        combined_request(&[(good.clone(), 3), (good.clone(), 3)]),
        error("a deck's shared lines end at the end of a line")
    );
    let other = request("* b\nop\n.endc\n.end\n", &[], &[]);
    assert_eq!(
        combined_request(&[(good.clone(), 4), (other, 4)]),
        error("requests of a session share different lines")
    );
    let unwritten = request("* a\nop\n.endc\n.end\n", &[], &["0.raw"]);
    assert_eq!(
        combined_request(&[(good, 4), (unwritten, 4)]),
        error("a deck writes 0 outputs where its request names 1")
    );
}
