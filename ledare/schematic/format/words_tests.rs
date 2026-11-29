// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that the reader reads are the vocabulary's, every one and no
//! other, but the format's own (proposals/done/schematic_format.md, "The words,
//! shared").

use std::collections::BTreeSet;

use super::*;

#[test]
fn every_word_of_the_tables_is_a_word_of_the_format_and_means_its_entry() {
    for port in schematic_words::PORT_WORDS.iter() {
        assert_eq!(Word::named(port.word), Some(Word::Port(port)));
    }
    for device in schematic_words::DEVICE_WORDS.iter() {
        assert_eq!(Word::named(device.word), Some(Word::Device(device)));
    }
    for size in schematic_words::SIZE_WORDS.iter() {
        assert_eq!(Word::named(size.word), Some(Word::Size(size)));
    }
    for intent in schematic_words::INTENT_WORDS.iter() {
        let Some(Word::Intent(word)) = Word::named(intent.word) else {
            panic!("`{}` is an intent's word", intent.word);
        };
        assert_eq!(word.table(), intent);
    }
    for group in schematic_words::GROUP_WORDS.iter() {
        assert_eq!(Word::named(group.word), Some(Word::Group(group)));
    }
}

#[test]
fn the_format_reads_the_tables_words_and_its_own_and_no_other() {
    let read: BTreeSet<&str> = every().collect();
    let tables: BTreeSet<&str> = schematic_words::words().collect();
    let own: BTreeSet<&str> = OWN.iter().copied().collect();
    assert!(tables.is_disjoint(&own), "a word of its own is no table's");
    assert_eq!(read, tables.union(&own).copied().collect());
    for word in &read {
        let named = Word::named(word).unwrap_or_else(|| panic!("`{word}` is a word"));
        assert_eq!(named.name(), *word);
    }
    // Neither the host's own words nor Python's nor removed ASCII words are
    // the format's, nor its keywords.
    for other in [
        "ports",
        "intents",
        "no_connect",
        "value_in",
        "pdk",
        "when",
        "print",
        "sheet",
        "drawing",
    ] {
        assert_eq!(Word::named(other), None, "{other}");
    }
}
