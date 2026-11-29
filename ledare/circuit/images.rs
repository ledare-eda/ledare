// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The images of a module's nets under its schematic's pairs, which the
//! finish writes beside a block's circuit for Stick's checks:
//! `ledare/circuit/net_images.py`'s `images`.

use std::fmt;

use circuit_rust_proto::ledare::Package;
use net_images_rust_proto::ledare::{NetImage, NetImages};

use crate::modules::Modules;
use crate::symmetry;
use crate::{Missing, Unsupported};

/// How [`images`] fails: as the symmetry fails but for its
/// `SymmetryError`, which the images say, as the Python catches it alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A module, a part or a terminal that the package lacks.
    Missing(Missing),
    /// An input that no caller gives ([`symmetry::Failure::Unsupported`]).
    Unsupported(Unsupported),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Missing(missing) => write!(f, "{missing}"),
            Failure::Unsupported(unsupported) => write!(f, "{unsupported}"),
        }
    }
}

impl std::error::Error for Failure {}

/// The images of the nets of `package`'s module `name` under its
/// schematic's pairs, as [`symmetry::partial`] gives them and
/// `Layout.state` reads them: each net whose image is another net, sorted
/// by net, or none, with why, where the pairs are no symmetry
/// (`no_symmetry`, the `SymmetryError`'s words).
pub fn images(package: &Package, name: &str) -> Result<NetImages, Failure> {
    let modules = Modules::of(package);
    let found = match symmetry::partial(&modules, name) {
        Ok(found) => found,
        Err(symmetry::Failure::Symmetry(words)) => {
            return Ok(NetImages {
                no_symmetry: words,
                ..Default::default()
            });
        }
        Err(symmetry::Failure::Missing(missing)) => return Err(Failure::Missing(missing)),
        Err(symmetry::Failure::Unsupported(unsupported)) => {
            return Err(Failure::Unsupported(unsupported));
        }
    };
    Ok(NetImages {
        images: found
            .into_iter()
            .filter(|(net, image)| image != net)
            .map(|(net, image)| NetImage {
                net,
                image,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
