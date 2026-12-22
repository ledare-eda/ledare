// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The kind that a model's [`Reference`] says it is of, as the crate
//! `reference_kinds` names it: the model holds a `ReferenceKind` of
//! format.proto's, which every reader, checker and printer of a file reads
//! through [`kind`].

use buffa::EnumValue;
use reference_kinds::{Given, Kind, Reach, Reference as Named, Wanted};

use crate::model::{Reference, ReferenceKind};
use crate::roles::{Binds, Role};

/// The kind that `reference` says it is of, none of a name that says none.
pub fn kind(reference: &Reference) -> Option<Kind> {
    match reference.kind.as_known()? {
        ReferenceKind::REFERENCE_KIND_UNSPECIFIED => None,
        ReferenceKind::NET => Some(Kind::Net),
        ReferenceKind::PIN => Some(Kind::Pin),
        ReferenceKind::PART => Some(Kind::Part),
        ReferenceKind::PORT => Some(Kind::Port),
        ReferenceKind::PORT_GROUP => Some(Kind::PortGroup),
        ReferenceKind::DUT_PORT_GROUP => Some(Kind::DutPortGroup),
        ReferenceKind::SOURCE => Some(Kind::Source),
        ReferenceKind::EXTRACTED_NET => Some(Kind::ExtractedNet),
    }
}

/// `kind` as the model holds it.
pub fn held(kind: Kind) -> EnumValue<ReferenceKind> {
    EnumValue::from(match kind {
        Kind::Net => ReferenceKind::NET,
        Kind::Pin => ReferenceKind::PIN,
        Kind::Part => ReferenceKind::PART,
        Kind::Port => ReferenceKind::PORT,
        Kind::PortGroup => ReferenceKind::PORT_GROUP,
        Kind::DutPortGroup => ReferenceKind::DUT_PORT_GROUP,
        Kind::Source => ReferenceKind::SOURCE,
        Kind::ExtractedNet => ReferenceKind::EXTRACTED_NET,
    })
}

/// `reference` as its author writes it, `net("out")`, or its name in quotes
/// where it says no kind.
pub fn written(reference: &Reference) -> String {
    match kind(reference) {
        Some(kind) => kind.written(&reference.name),
        None => crate::print::quote(&reference.name),
    }
}

/// Holds `reference`, which binds `role` as `field`, to the role's kinds: a
/// reference of one of them. A string, or another kind, is refused with what
/// to write.
pub(crate) fn bound_by(role: &Role, field: &str, reference: &Reference) -> Result<(), String> {
    let wanted = Wanted {
        what: field,
        kinds: role.kinds(),
        reach: match role.binds {
            Binds::Net | Binds::Element(_) => Reach::Local,
            Binds::Probe | Binds::Terminal => Reach::Inside,
        },
    };
    held_to(&wanted, reference)
}

/// Holds `reference` to what `wanted` takes, as the reader holds a file's.
pub(crate) fn held_to(wanted: &Wanted, reference: &Reference) -> Result<(), String> {
    match kind(reference) {
        None => Err(wanted.refusal(Given::Str(&reference.name))),
        Some(kind) => wanted.check(&Named {
            kind,
            name: reference.name.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_holds_every_kind() {
        for each in Kind::ALL {
            let reference = Reference {
                name: "x".to_string(),
                kind: held(each),
                ..Default::default()
            };
            assert_eq!(kind(&reference), Some(each));
            assert_eq!(written(&reference), format!("{}(\"x\")", each.word()));
        }
        assert_eq!(kind(&Reference::default()), None);
    }
}
