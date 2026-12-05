// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
    let found = key(&shared, 3, &[]).unwrap().unwrap();
    let mut expected = Sha256::new();
    expected.update("µΩ\n".as_bytes());
    assert_eq!(found, hex(&expected.finalize()));
    assert_eq!(key(&shared, 0, &[]), Ok(None));
    for wrong in [2, 4, 5, deck.chars().count() as u32] {
        assert_eq!(
            key(&shared, wrong, &[]),
            error(format!("a deck can't share its first {wrong} characters"))
        );
    }
}

#[test]
fn a_key_holds_the_spiceinit() {
    let deck = "* a\nop\n.endc\n.end\n";
    let one = key(&request(deck, &["set a", "set b"], &[]), 4, &[]).unwrap();
    let other = key(&request(deck, &["set a\0set b"], &[]), 4, &[]).unwrap();
    let joined = key(&request(deck, &["set aset b"], &[]), 4, &[]).unwrap();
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
    let session = combined_request(&[(first, 4, vec![]), (second, 4, vec![])])
        .unwrap()
        .0;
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
    // member's own lines write one (ledare/sim/readback.py).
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
    let session = combined_request(&[(member.clone(), 4, vec![]), (member, 4, vec![])])
        .unwrap()
        .0;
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

/// `combined_request` of requests without seams, the session alone.
fn classic(members: &[(SessionRequest, u32)]) -> Result<SessionRequest, Error> {
    let members: Vec<Member> = members
        .iter()
        .map(|(request, shared)| (request.clone(), *shared, Vec::new()))
        .collect();
    combined_request(&members).map(|(session, _)| session)
}

#[test]
fn a_session_refuses_what_isnt_a_deck_of_shared_lines() {
    let good = request("* a\nop\n.endc\n.end\n", &[], &[]);
    let unended = request("* a\nop\n", &[], &[]);
    assert_eq!(
        classic(&[(good.clone(), 4), (unended, 4)]),
        error("a deck that shares 4 characters isn't one")
    );
    assert_eq!(
        classic(&[(good.clone(), 3), (good.clone(), 3)]),
        error("a deck's shared lines end at the end of a line")
    );
    let other = request("* b\nop\n.endc\n.end\n", &[], &[]);
    assert_eq!(
        classic(&[(good.clone(), 4), (other, 4)]),
        error("requests of a session share different lines")
    );
    let unwritten = request("* a\nop\n.endc\n.end\n", &[], &["0.raw"]);
    assert_eq!(
        classic(&[(good, 4), (unwritten, 4)]),
        error("a deck writes 0 outputs where its request names 1")
    );
}

/// A Monte Carlo chunk's request of seeds 1 and 2 at `value`, as the
/// simulator writes one that shares its lines: its first lines, up to the
/// first seed's save; each seed's own lines, which set its source and run
/// its operating point; and between them and after the last, the seed's
/// read-back and the next seed's start; with its length of shared lines and
/// its seams, in characters.
fn chunk(value: &str) -> (SessionRequest, u32, Vec<u32>) {
    let first = "* µ\nsetseed 1\nmc_source\nsave v(x)\n";
    let own =
        |seed: u32| format!("alter v dc = {value}\nop\nwrite @LEDARE_OUTPUT@/{seed}_0.raw all\n");
    let read = |seed: u32| format!("show m > @LEDARE_OUTPUT@/stress_{seed}.show\n");
    let between = format!("{}setseed 2\nmc_source\nsave v(x)\n", read(1));
    let last = read(2);
    let deck = format!("{first}{}{between}{}{last}{END}", own(1), own(2));
    let counted = |text: &str| text.chars().count() as u32;
    let shared = counted(first);
    let seams = vec![
        shared + counted(&own(1)),
        shared + counted(&own(1)) + counted(&between),
        shared + counted(&own(1)) + counted(&between) + counted(&own(2)),
    ];
    let mut made = request(&deck, &["set x"], &["1_0.raw", "2_0.raw"]);
    for seed in [1, 2] {
        made.outputs.push(Output {
            name: format!("stress_{seed}.show"),
            plot_prefix: String::new(),
            text: true,
        });
    }
    (made, shared, seams)
}

#[test]
fn a_monte_carlo_session_runs_each_seeds_own_lines_of_every_request_in_turn() {
    let members = [chunk("1"), chunk("2 Ω")];
    let (session, shared) = combined_request(&members).unwrap();
    assert_eq!(
        session.deck,
        "* µ\nsetseed 1\nmc_source\nsave v(x)\n\
         alter v dc = 1\nop\nwrite @LEDARE_OUTPUT@/m0_1_0.raw all\n\
         alter v dc = 2 Ω\nop\nwrite @LEDARE_OUTPUT@/m1_1_0.raw all\n\
         show m > @LEDARE_OUTPUT@/stress_1.show\nsetseed 2\nmc_source\nsave v(x)\n\
         alter v dc = 1\nop\nwrite @LEDARE_OUTPUT@/m0_2_0.raw all\n\
         alter v dc = 2 Ω\nop\nwrite @LEDARE_OUTPUT@/m1_2_0.raw all\n\
         show m > @LEDARE_OUTPUT@/stress_2.show\n.endc\n.end\n"
    );
    let outputs: Vec<_> = session
        .outputs
        .iter()
        .map(|o| (o.name.as_str(), o.text))
        .collect();
    assert_eq!(
        outputs,
        [
            ("m0_1_0.raw", false),
            ("m0_2_0.raw", false),
            ("m1_1_0.raw", false),
            ("m1_2_0.raw", false),
            ("stress_1.show", true),
            ("stress_2.show", true),
        ]
    );
    assert_eq!(shared, ["stress_1.show", "stress_2.show"]);
    // A key of every shared part, which one alone doesn't make.
    let (one, length, seams) = &members[0];
    let (other, _, others) = &members[1];
    assert_ne!(seams, others);
    assert_eq!(key(one, *length, seams), key(other, *length, others));
    assert_ne!(key(one, *length, seams), key(one, *length, &[]));
}

#[test]
fn a_monte_carlo_session_refuses_seams_that_arent_its_lines() {
    let (one, length, seams) = chunk("1");
    let (other, _, _) = chunk("2");
    // Another seed's start between the seeds.
    let moved = SessionRequest {
        deck: other.deck.replace("setseed 2", "setseed 3"),
        ..other.clone()
    };
    assert_eq!(
        combined_request(&[
            (one.clone(), length, seams.clone()),
            (moved, length, seams.clone())
        ]),
        error("requests of a session share different lines")
    );
    for wrong in [
        vec![seams[0] + 1, seams[1], seams[2]],
        vec![seams[1], seams[0], seams[2]],
        vec![seams[0], seams[1], one.deck.chars().count() as u32],
    ] {
        assert_eq!(
            key(&one, length, &wrong),
            error(format!("a deck's seams {wrong:?} aren't between its lines"))
        );
    }
    // A read-back that its request doesn't name, in place of one that it
    // does: as many outputs, another name.
    let mut unnamed = one.clone();
    unnamed.outputs[3].name = "stress_3.show".to_string();
    assert_eq!(
        combined_request(&[
            (unnamed.clone(), length, seams.clone()),
            (unnamed, length, seams.clone())
        ]),
        error("a deck's shared lines write an output that its request doesn't name")
    );
    assert_eq!(
        key(&one, length, &seams[..2]),
        error(format!(
            "a deck's seams {:?} don't end its own lines",
            &seams[..2]
        ))
    );
}
