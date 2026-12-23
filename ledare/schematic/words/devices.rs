// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The device words: each device's kind, its connections and its sizes; a
//! device made from its sizes as a call gives them; and a `ledare.MosfetSize`
//! as the four sizes of a MOSFET.

use std::fmt;

use declarations_rust_proto::ledare::procedural::{self as proto, device};

use crate::keywords::{DefaultValue, Keyword};

/// A device's size, by its keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// `w`, a width in nm: a MOSFET's total width, which the PDK splits
    /// into its fingers.
    Width,
    /// `l`, a length in nm.
    Length,
    /// `fingers`, a count.
    Fingers,
    /// `multiplier`, a count of devices in parallel.
    Multiplier,
}

impl Size {
    /// The four sizes, in the order of a MOSFET's keywords and of a
    /// `ledare.MosfetSize`'s fields.
    pub const ALL: [Size; 4] = [Size::Width, Size::Length, Size::Fingers, Size::Multiplier];

    /// Its keyword, which is a `ledare.MosfetSize`'s field's name too.
    pub fn keyword(self) -> &'static str {
        match self {
            Size::Width => "w",
            Size::Length => "l",
            Size::Fingers => "fingers",
            Size::Multiplier => "multiplier",
        }
    }

    /// Whether it is a width or a length in nm, rather than a count.
    pub fn is_length(self) -> bool {
        match self {
            Size::Width | Size::Length => true,
            Size::Fingers | Size::Multiplier => false,
        }
    }

    /// The bits that the declarations hold it in: 64 for a width or a
    /// length, 32 for a count.
    pub fn bits(self) -> u32 {
        if self.is_length() { 64 } else { 32 }
    }
}

/// What a device's size is where a call leaves its keyword out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeDefault {
    /// Nothing: a call gives it.
    Required,
    /// `None`, its class's own, which a call may give as `None` too: a
    /// resistor's width.
    ClassOwn,
    /// `1`.
    One,
}

/// A size that a device's word takes by keyword, and its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeKeyword {
    /// The size.
    pub size: Size,
    /// What a call that leaves it out gives.
    pub default: SizeDefault,
}

const fn size(size: Size, default: SizeDefault) -> SizeKeyword {
    SizeKeyword { size, default }
}

/// A device's word: its kind, its connections and its sizes, in their order.
/// Each takes the device's class by position, the PDK's by the name that its
/// descriptor gives it, after the part's name where a call names its part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceWord {
    /// The word, `nmos`.
    pub word: &'static str,
    /// The device's kind, which the word states.
    pub kind: device::Kind,
    /// Its terminals, in the order that the declarations hold them.
    pub terminals: &'static [&'static str],
    /// Its sizes by keyword, in their order.
    pub sizes: &'static [SizeKeyword],
    /// The keywords that state its sizes as one, in place of `sizes`: a
    /// MOSFET's `size`, a `ledare.MosfetSize` or a dummy switch's size
    /// (`dummy_switch_size`), and `copies` beside it. None for the other
    /// kinds.
    pub by_size: &'static [Keyword],
}

/// The keyword `size`, a `ledare.MosfetSize` in place of a MOSFET's four
/// sizes.
pub const SIZE: Keyword = Keyword::required("size");

/// The keyword `copies`, beside `size` alone: that many of the size in
/// parallel ([`MosfetSize::copies`]). Where a part takes its four sizes by
/// keyword, `multiplier` says it; a dummy switch's size takes none.
pub const COPIES: Keyword = Keyword::optional("copies", DefaultValue::Int(1));

const MOSFET_TERMINALS: &[&str] = &["d", "g", "s", "b"];

const MOSFET_SIZES: &[SizeKeyword] = &[
    size(Size::Width, SizeDefault::Required),
    size(Size::Length, SizeDefault::Required),
    size(Size::Fingers, SizeDefault::One),
    size(Size::Multiplier, SizeDefault::One),
];

/// An NMOS.
pub const NMOS: DeviceWord = DeviceWord {
    word: "nmos",
    kind: device::Kind::NMOS,
    terminals: MOSFET_TERMINALS,
    sizes: MOSFET_SIZES,
    by_size: &[SIZE, COPIES],
};

/// A PMOS.
pub const PMOS: DeviceWord = DeviceWord {
    word: "pmos",
    kind: device::Kind::PMOS,
    terminals: MOSFET_TERMINALS,
    sizes: MOSFET_SIZES,
    by_size: &[SIZE, COPIES],
};

/// A resistor, whose width is its class's own where a call leaves it out.
pub const RESISTOR: DeviceWord = DeviceWord {
    word: "resistor",
    kind: device::Kind::RESISTOR,
    terminals: &["a", "b", "body"],
    sizes: &[
        size(Size::Length, SizeDefault::Required),
        size(Size::Width, SizeDefault::ClassOwn),
        size(Size::Multiplier, SizeDefault::One),
    ],
    by_size: &[],
};

/// A capacitor.
pub const CAPACITOR: DeviceWord = DeviceWord {
    word: "capacitor",
    kind: device::Kind::CAPACITOR,
    terminals: &["a", "b"],
    sizes: &[
        size(Size::Width, SizeDefault::Required),
        size(Size::Length, SizeDefault::Required),
        size(Size::Multiplier, SizeDefault::One),
    ],
    by_size: &[],
};

/// A diode: `a` its anode, `c` its cathode.
pub const DIODE: DeviceWord = DeviceWord {
    word: "diode",
    kind: device::Kind::DIODE,
    terminals: &["a", "c"],
    sizes: &[
        size(Size::Width, SizeDefault::Required),
        size(Size::Length, SizeDefault::Required),
    ],
    by_size: &[],
};

/// The device words, in the order of declarations.proto's kinds.
pub const DEVICE_WORDS: [DeviceWord; 5] = [NMOS, PMOS, RESISTOR, CAPACITOR, DIODE];

/// A device's sizes as a call gives them, each `None` where it leaves its
/// keyword out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    /// `w`, in nm.
    pub width_nm: Option<i64>,
    /// `l`, in nm.
    pub length_nm: Option<i64>,
    /// `fingers`.
    pub fingers: Option<i64>,
    /// `multiplier`.
    pub multiplier: Option<i64>,
}

impl Sizes {
    /// The value given for `size`.
    pub fn get(&self, size: Size) -> Option<i64> {
        match size {
            Size::Width => self.width_nm,
            Size::Length => self.length_nm,
            Size::Fingers => self.fingers,
            Size::Multiplier => self.multiplier,
        }
    }

    /// Gives `value` for `size`.
    pub fn set(&mut self, size: Size, value: i64) {
        let field = match size {
            Size::Width => &mut self.width_nm,
            Size::Length => &mut self.length_nm,
            Size::Fingers => &mut self.fingers,
            Size::Multiplier => &mut self.multiplier,
        };
        *field = Some(value);
    }
}

/// Why a device's sizes, as a call gave them, make no device. A front end
/// that refuses a size left out and one of another type where it reads the
/// call, as the host does, meets the second alone, of a count past 32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeRefused {
    /// A size that the word requires, left out.
    LeftOut {
        /// The device's word.
        word: &'static str,
        /// The size.
        size: Size,
    },
    /// A count beyond the 32 bits that the declarations hold it in.
    Beyond {
        /// The size.
        size: Size,
        /// Its value.
        value: i64,
    },
}

impl fmt::Display for SizeRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SizeRefused::LeftOut { word, size } => write!(
                f,
                "`{word}` takes `{} = `, which is left out",
                size.keyword()
            ),
            SizeRefused::Beyond { size, value } => write!(
                f,
                "`{}` is {value}, beyond the {} bits that a circuit holds",
                size.keyword(),
                size.bits()
            ),
        }
    }
}

impl std::error::Error for SizeRefused {}

impl DeviceWord {
    /// The word of the kind `kind`; none for a kind unspecified, which no
    /// word states. An arm for each kind, so that a kind that
    /// declarations.proto gains fails to compile until it has a word.
    pub fn of(kind: device::Kind) -> Option<&'static DeviceWord> {
        match kind {
            device::Kind::NMOS => Some(&NMOS),
            device::Kind::PMOS => Some(&PMOS),
            device::Kind::RESISTOR => Some(&RESISTOR),
            device::Kind::CAPACITOR => Some(&CAPACITOR),
            device::Kind::DIODE => Some(&DIODE),
            device::Kind::KIND_UNSPECIFIED => None,
        }
    }

    /// The device word `word`, if it is one.
    pub fn named(word: &str) -> Option<&'static DeviceWord> {
        DEVICE_WORDS.iter().find(|device| device.word == word)
    }

    /// The device that it states, of the class `class`, with `connections`, each of
    /// its connections in its order, and `sizes` as the call gives them: each
    /// of its sizes that the call leaves out is its default, a resistor's width
    /// unset for its class's own, and a size that it doesn't take stays unset.
    /// Refuses a size that it requires, left out, and a count beyond 32 bits.
    pub fn device(
        &self,
        class: String,
        connections: Vec<proto::Connection>,
        sizes: Sizes,
    ) -> Result<proto::Device, SizeRefused> {
        let mut made = Sizes::default();
        for keyword in self.sizes {
            let value = match (sizes.get(keyword.size), keyword.default) {
                (Some(value), _) => value,
                (None, SizeDefault::Required) => {
                    return Err(SizeRefused::LeftOut {
                        word: self.word,
                        size: keyword.size,
                    });
                }
                (None, SizeDefault::ClassOwn) => continue,
                (None, SizeDefault::One) => 1,
            };
            made.set(keyword.size, value);
        }
        let count = |size: Size| -> Result<Option<i32>, SizeRefused> {
            made.get(size)
                .map(|value| i32::try_from(value).map_err(|_| SizeRefused::Beyond { size, value }))
                .transpose()
        };
        Ok(proto::Device {
            kind: self.kind.into(),
            device_class: class,
            connections,
            width_nm: made.width_nm,
            length_nm: made.length_nm.unwrap_or_default(),
            fingers: count(Size::Fingers)?,
            multiplier: count(Size::Multiplier)?,
            ..Default::default()
        })
    }
}

/// A field of a `ledare.MosfetSize` that is unset, which `size` was given:
/// "`size.w` is unset".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unset(pub Size);

impl fmt::Display for Unset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`size.{}` is unset", self.0.keyword())
    }
}

impl std::error::Error for Unset {}

/// A `ledare.MosfetSize`, each of its four fields set: a MOSFET's size as
/// one value, which a MOSFET's word takes as `size` in place of its four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MosfetSize {
    /// `w`, the total width in nm.
    pub width_nm: i64,
    /// `l`, in nm.
    pub length_nm: i64,
    /// `fingers`.
    pub fingers: i64,
    /// `multiplier`.
    pub multiplier: i64,
}

impl MosfetSize {
    /// The message's full name.
    pub const FULL_NAME: &'static str = "ledare.MosfetSize";

    /// The size whose fields `field` reads, each by its size, `None` where
    /// it is unset; refuses the first that is, in the order of
    /// [`Size::ALL`].
    pub fn read(field: impl Fn(Size) -> Option<i64>) -> Result<MosfetSize, Unset> {
        let value = |size: Size| field(size).ok_or(Unset(size));
        Ok(MosfetSize {
            width_nm: value(Size::Width)?,
            length_nm: value(Size::Length)?,
            fingers: value(Size::Fingers)?,
            multiplier: value(Size::Multiplier)?,
        })
    }

    /// `copies` of it in parallel, `copies = n` beside `size`: its
    /// multiplier times `copies`, the rest its own. Refuses copies that
    /// aren't positive, and copies or a multiplier beyond the 32 bits that
    /// the declarations hold a count in.
    pub fn copies(self, copies: i64) -> Result<MosfetSize, CopiesRefused> {
        if copies <= 0 {
            return Err(CopiesRefused::NotPositive(copies));
        }
        if i32::try_from(copies).is_err() {
            return Err(CopiesRefused::Beyond(copies));
        }
        let multiplier = i128::from(self.multiplier) * i128::from(copies);
        if i32::try_from(multiplier).is_err() {
            return Err(CopiesRefused::MultiplierBeyond {
                size: self.multiplier,
                copies,
                multiplier,
            });
        }
        Ok(MosfetSize {
            multiplier: multiplier as i64,
            ..self
        })
    }

    /// Its four sizes, as a MOSFET's word would be given them by keyword.
    pub fn sizes(&self) -> Sizes {
        Sizes {
            width_nm: Some(self.width_nm),
            length_nm: Some(self.length_nm),
            fingers: Some(self.fingers),
            multiplier: Some(self.multiplier),
        }
    }
}

/// Why `copies` makes no size ([`MosfetSize::copies`]), in the words that
/// the host gives a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopiesRefused {
    /// Copies that aren't positive: "`copies` is 0: a count of copies is
    /// positive".
    NotPositive(i64),
    /// Copies beyond 32 bits: "`copies` is 2147483648, beyond the 32 bits
    /// that a circuit holds".
    Beyond(i64),
    /// A multiplier beyond 32 bits, the size's times the copies.
    MultiplierBeyond {
        /// The size's multiplier.
        size: i64,
        /// The copies.
        copies: i64,
        /// Their product.
        multiplier: i128,
    },
}

impl fmt::Display for CopiesRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CopiesRefused::NotPositive(copies) => {
                write!(f, "`copies` is {copies}: a count of copies is positive")
            }
            CopiesRefused::Beyond(copies) => write!(
                f,
                "`copies` is {copies}, beyond the 32 bits that a circuit holds"
            ),
            CopiesRefused::MultiplierBeyond {
                size,
                copies,
                multiplier,
            } => write!(
                f,
                "`copies` is {copies} of a size whose `multiplier` is {size}: the part's \
                 multiplier would be {multiplier}, beyond the 32 bits that a circuit holds"
            ),
        }
    }
}

impl std::error::Error for CopiesRefused {}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
