// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The intents' words but the group properties': what each takes, the
//! intent that each states, and the word of each intent that the
//! declarations hold. Each is a declaration of ledare/schematic/intents.py
//! by its class's name in snake case, taking what the class takes, and the
//! three presets by their helpers' names; each case of declarations.proto's
//! `DeclaredIntent` is named as its word.

use std::fmt;

use declarations_rust_proto::ledare::procedural::{self as proto, declared_intent::Intent};

use crate::keywords::{DefaultValue, Keyword};

/// An intent's word: what it takes by position, and by keyword, each with
/// what a call that leaves it out gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntentWord {
    /// The word, `symmetric`.
    pub word: &'static str,
    /// What it takes by position, in their order.
    pub positional: &'static [&'static str],
    /// What it takes by keyword, in their order.
    pub keywords: &'static [Keyword],
}

/// A preset's keywords: `electrical`, its electrical intents, its own where
/// a call leaves it out, and `without`, the geometric intents that it
/// leaves out of its own.
const PRESET_KEYWORDS: &[Keyword] = &[
    Keyword::optional("electrical", DefaultValue::Unset),
    Keyword::optional("without", DefaultValue::Empty),
];

/// The precise matching preset over its members.
pub const PRECISE_MATCH: IntentWord = IntentWord {
    word: "precise_match",
    positional: &["members"],
    keywords: PRESET_KEYWORDS,
};

/// The moderate matching preset over its members.
pub const MODERATE_MATCH: IntentWord = IntentWord {
    word: "moderate_match",
    positional: &["members"],
    keywords: PRESET_KEYWORDS,
};

/// The minimal matching preset over its members.
pub const MINIMAL_MATCH: IntentWord = IntentWord {
    word: "minimal_match",
    positional: &["members"],
    keywords: PRESET_KEYWORDS,
};

/// Two parts related by a symmetry of the circuit.
pub const SYMMETRIC: IntentWord = IntentWord {
    word: "symmetric",
    positional: &["a", "b"],
    keywords: &[],
};

/// The parasitics of the module's mirror images held equal.
pub const PARASITIC_SYMMETRY: IntentWord = IntentWord {
    word: "parasitic_symmetry",
    positional: &[],
    keywords: &[
        Keyword::optional("nets", DefaultValue::Empty),
        Keyword::optional("capacitance", DefaultValue::Bool(true)),
        Keyword::optional("resistance", DefaultValue::Bool(true)),
        Keyword::optional("exclude_capacitances", DefaultValue::Empty),
    ],
};

/// A MOSFET whose parameters its use ages.
pub const AGING_CRITICAL: IntentWord = IntentWord {
    word: "aging_critical",
    positional: &["device"],
    keywords: &[],
};

/// A net that is a victim of capacitive coupling.
pub const SENSITIVE: IntentWord = IntentWord {
    word: "sensitive",
    positional: &["net"],
    keywords: &[],
};

/// A net that swings and can disturb a sensitive one.
pub const AGGRESSOR: IntentWord = IntentWord {
    word: "aggressor",
    positional: &["net"],
    keywords: &[],
};

/// A net whose edges the block's use needs fast.
pub const SPEED_CRITICAL: IntentWord = IntentWord {
    word: "speed_critical",
    positional: &["net"],
    keywords: &[],
};

/// A net whose cuts' resistance the block's use needs to vary little.
pub const RESISTANCE_CRITICAL: IntentWord = IntentWord {
    word: "resistance_critical",
    positional: &["net"],
    keywords: &[],
};

/// A MOSFET's junction with its body, at its drain or its source, `"d"` or
/// `"s"`, that the circuit may forward-bias, and why.
pub const FORWARD_BIASED: IntentWord = IntentWord {
    word: "forward_biased",
    positional: &["device", "terminal"],
    keywords: &[Keyword::required("why")],
};

/// Two alike parts that the layout mirrors, in a circuit without that
/// symmetry.
pub const MIRRORED: IntentWord = IntentWord {
    word: "mirrored",
    positional: &["a", "b"],
    keywords: &[],
};

/// A dummy switch of a clocked switch, on one of its nodes, `ratio` as wide
/// as it.
pub const DUMMY_SWITCH: IntentWord = IntentWord {
    word: "dummy_switch",
    positional: &["dummy"],
    keywords: &[
        Keyword::required("switch"),
        Keyword::required("node"),
        Keyword::required("ratio"),
    ],
};

/// Two source-coupled MOSFETs that form a differential pair, without
/// requiring identical sizes or mirror symmetry.
pub const DIFFERENTIAL_PAIR: IntentWord = IntentWord {
    word: "differential_pair",
    positional: &["a", "b"],
    keywords: &[],
};

/// The intents' words but the group properties' ([`GROUP_WORDS`]), in the
/// order of declarations.proto's cases.
///
/// [`GROUP_WORDS`]: crate::GROUP_WORDS
pub const INTENT_WORDS: [IntentWord; 14] = [
    PRECISE_MATCH,
    MODERATE_MATCH,
    MINIMAL_MATCH,
    SYMMETRIC,
    PARASITIC_SYMMETRY,
    AGING_CRITICAL,
    SENSITIVE,
    AGGRESSOR,
    SPEED_CRITICAL,
    RESISTANCE_CRITICAL,
    FORWARD_BIASED,
    MIRRORED,
    DUMMY_SWITCH,
    DIFFERENTIAL_PAIR,
];

impl IntentWord {
    /// The intent's word `word`, if it is one but a group property's.
    pub fn named(word: &str) -> Option<&'static IntentWord> {
        INTENT_WORDS.iter().find(|intent| intent.word == word)
    }
}

/// The matching presets' words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetWord {
    /// `precise_match`.
    PreciseMatch,
    /// `moderate_match`.
    ModerateMatch,
    /// `minimal_match`.
    MinimalMatch,
}

impl PresetWord {
    /// The three, in their table's order.
    pub const ALL: [PresetWord; 3] = [
        PresetWord::PreciseMatch,
        PresetWord::ModerateMatch,
        PresetWord::MinimalMatch,
    ];

    /// Its word.
    pub fn word(self) -> &'static IntentWord {
        match self {
            PresetWord::PreciseMatch => &PRECISE_MATCH,
            PresetWord::ModerateMatch => &MODERATE_MATCH,
            PresetWord::MinimalMatch => &MINIMAL_MATCH,
        }
    }

    /// The preset over `members`, unexpanded: with `electrical`, its
    /// electrical intents by their words, its own where a call leaves it
    /// out, `None`, and none where it is empty; and without `without`, its
    /// geometric intents by their words, none where a call leaves it out.
    pub fn intent(
        self,
        members: Vec<String>,
        electrical: Option<Vec<String>>,
        without: Option<Vec<String>>,
    ) -> Intent {
        let electrical = match electrical {
            None => buffa::MessageField::none(),
            Some(names) => buffa::MessageField::some(proto::Names {
                names,
                ..Default::default()
            }),
        };
        let preset = Box::new(proto::Preset {
            members,
            electrical,
            without: without.unwrap_or_default(),
            ..Default::default()
        });
        match self {
            PresetWord::PreciseMatch => Intent::PreciseMatch(preset),
            PresetWord::ModerateMatch => Intent::ModerateMatch(preset),
            PresetWord::MinimalMatch => Intent::MinimalMatch(preset),
        }
    }
}

/// The words of a pair of parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairWord {
    /// `symmetric`.
    Symmetric,
    /// `mirrored`.
    Mirrored,
    /// `differential_pair`.
    DifferentialPair,
}

impl PairWord {
    /// The three, in their table's order.
    pub const ALL: [PairWord; 3] = [
        PairWord::Symmetric,
        PairWord::Mirrored,
        PairWord::DifferentialPair,
    ];

    /// Its word.
    pub fn word(self) -> &'static IntentWord {
        match self {
            PairWord::Symmetric => &SYMMETRIC,
            PairWord::Mirrored => &MIRRORED,
            PairWord::DifferentialPair => &DIFFERENTIAL_PAIR,
        }
    }

    /// The intent over the parts `a` and `b`.
    pub fn intent(self, a: String, b: String) -> Intent {
        let pair = Box::new(proto::Pair {
            a,
            b,
            ..Default::default()
        });
        match self {
            PairWord::Symmetric => Intent::Symmetric(pair),
            PairWord::Mirrored => Intent::Mirrored(pair),
            PairWord::DifferentialPair => Intent::DifferentialPair(pair),
        }
    }
}

/// The words of a net's classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetWord {
    /// `sensitive`.
    Sensitive,
    /// `aggressor`.
    Aggressor,
    /// `speed_critical`.
    SpeedCritical,
    /// `resistance_critical`.
    ResistanceCritical,
}

impl NetWord {
    /// The four, in their table's order.
    pub const ALL: [NetWord; 4] = [
        NetWord::Sensitive,
        NetWord::Aggressor,
        NetWord::SpeedCritical,
        NetWord::ResistanceCritical,
    ];

    /// Its word.
    pub fn word(self) -> &'static IntentWord {
        match self {
            NetWord::Sensitive => &SENSITIVE,
            NetWord::Aggressor => &AGGRESSOR,
            NetWord::SpeedCritical => &SPEED_CRITICAL,
            NetWord::ResistanceCritical => &RESISTANCE_CRITICAL,
        }
    }

    /// The intent of the net `net`.
    pub fn intent(self, net: String) -> Intent {
        let net = Box::new(proto::Net {
            net,
            ..Default::default()
        });
        match self {
            NetWord::Sensitive => Intent::Sensitive(net),
            NetWord::Aggressor => Intent::Aggressor(net),
            NetWord::SpeedCritical => Intent::SpeedCritical(net),
            NetWord::ResistanceCritical => Intent::ResistanceCritical(net),
        }
    }
}

/// `parasitic_symmetry`'s intent: the parasitics of `nets`' mirror images
/// held equal, of their capacitance where `capacitance` and their
/// resistance where `resistance`, but the capacitance between each pair of
/// `exclude_capacitances`; each of its table's default where a call leaves
/// it out, `None`.
pub fn parasitic_symmetry(
    nets: Option<Vec<String>>,
    capacitance: Option<bool>,
    resistance: Option<bool>,
    exclude_capacitances: Option<Vec<(String, String)>>,
) -> Intent {
    Intent::ParasiticSymmetry(Box::new(proto::ParasiticSymmetry {
        nets: nets.unwrap_or_default(),
        capacitance: capacitance.unwrap_or(true),
        resistance: resistance.unwrap_or(true),
        exclude_capacitances: exclude_capacitances
            .unwrap_or_default()
            .into_iter()
            .map(|(a, b)| proto::Pair {
                a,
                b,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }))
}

/// `aging_critical`'s intent, of the MOSFET `device`.
pub fn aging_critical(device: String) -> Intent {
    Intent::AgingCritical(Box::new(proto::AgingCritical {
        device,
        ..Default::default()
    }))
}

/// `forward_biased`'s intent: the junction of the MOSFET `device` with its
/// body at `terminal`, as given, which validation holds to `"d"` or `"s"`,
/// and `why`.
pub fn forward_biased(device: String, terminal: String, why: String) -> Intent {
    Intent::ForwardBiased(Box::new(proto::ForwardBiased {
        device,
        terminal,
        why,
        ..Default::default()
    }))
}

/// A dummy switch's ratio as given, an int `n` as `n / 1` and a pair `(n,
/// d)` as `n / d`, unreduced: the finish's `Fraction` reduces it, and
/// refuses it where it isn't positive, as [`dummy_switch_size`] does. Its
/// denominator isn't 0.
///
/// [`dummy_switch_size`]: crate::dummy_switch_size
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    numerator: i64,
    denominator: i64,
}

/// A `ledare.Ratio` whose denominator isn't positive, which
/// [`Ratio::read`] refuses in the words of `units.fraction`
/// (ledare/units.py): "a ratio's denominator is positive, got 1/0".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DenominatorNotPositive {
    /// Its numerator.
    pub numerator: i64,
    /// Its denominator, 0 or less.
    pub denominator: i64,
}

impl fmt::Display for DenominatorNotPositive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a ratio's denominator is positive, got {}/{}",
            self.numerator, self.denominator
        )
    }
}

impl std::error::Error for DenominatorNotPositive {}

impl Ratio {
    /// `numerator / denominator` as written, an int or a pair, or none
    /// where the denominator is 0.
    pub fn new(numerator: i64, denominator: i64) -> Option<Ratio> {
        (denominator != 0).then_some(Ratio {
            numerator,
            denominator,
        })
    }

    /// A `ledare.Ratio` of the parameters, its `numerator` and its
    /// `denominator`, as `units.fraction` reads one: refused where its
    /// denominator isn't positive, as an unset one isn't, where a written
    /// ratio's may be negative.
    pub fn read(numerator: i64, denominator: i64) -> Result<Ratio, DenominatorNotPositive> {
        if denominator <= 0 {
            return Err(DenominatorNotPositive {
                numerator,
                denominator,
            });
        }
        Ok(Ratio {
            numerator,
            denominator,
        })
    }

    /// Its numerator, as given.
    pub fn numerator(self) -> i64 {
        self.numerator
    }

    /// Its denominator, as given, which isn't 0.
    pub fn denominator(self) -> i64 {
        self.denominator
    }
}

/// `dummy_switch`'s intent: `dummy`, a dummy switch of the clocked switch
/// `switch`, on its node `node`, `ratio` as wide as it.
pub fn dummy_switch(dummy: String, switch: String, node: String, ratio: Ratio) -> Intent {
    Intent::DummySwitch(Box::new(proto::DummySwitch {
        dummy,
        switch,
        node,
        numerator: ratio.numerator,
        denominator: ratio.denominator,
        ..Default::default()
    }))
}

/// The word that states `intent`: its case's, and a group's kind, which is
/// its property's word where the declarations are a front end's. An arm
/// for each case, so that a case that declarations.proto gains fails to
/// compile until it has a word.
pub fn word_of(intent: &Intent) -> &str {
    match intent {
        Intent::PreciseMatch(_) => PRECISE_MATCH.word,
        Intent::ModerateMatch(_) => MODERATE_MATCH.word,
        Intent::MinimalMatch(_) => MINIMAL_MATCH.word,
        Intent::Symmetric(_) => SYMMETRIC.word,
        Intent::ParasiticSymmetry(_) => PARASITIC_SYMMETRY.word,
        Intent::AgingCritical(_) => AGING_CRITICAL.word,
        Intent::Sensitive(_) => SENSITIVE.word,
        Intent::Aggressor(_) => AGGRESSOR.word,
        Intent::SpeedCritical(_) => SPEED_CRITICAL.word,
        Intent::ResistanceCritical(_) => RESISTANCE_CRITICAL.word,
        Intent::ForwardBiased(_) => FORWARD_BIASED.word,
        Intent::Mirrored(_) => MIRRORED.word,
        Intent::DummySwitch(_) => DUMMY_SWITCH.word,
        Intent::DifferentialPair(_) => DIFFERENTIAL_PAIR.word,
        Intent::Group(group) => &group.kind,
    }
}

#[cfg(test)]
#[path = "intents_tests.rs"]
mod tests;
