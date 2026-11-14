//! The pads' sides, in Rust (proposals/lowering_in_rust.md, steps 6 and
//! 7): of sides.py, a pad that some of the ways of its via's cuts bring near
//! another shape (`NearPair`), which the choices of the vias' cuts state as
//! rows of the solve (via_rows' `choose_cuts`); step 7 brings the rest.

use std::collections::BTreeSet;

use placing::{Footprint, Wide};
use results::Way;
use shapes::Shape;

/// A pad of `via`'s that some of the ways of its cuts make larger than its
/// one cut's, near a shape of another net's, or of its own that the proof
/// doesn't take as one conductor with it, which no relation proves it apart
/// from (`NearPair`): `ways`, those that bring it within the space of the
/// shape where the single-cut pass placed the two; `sides`, the four sides
/// of the shape that it may stand on, as differences; why; and the pad's
/// layer, the shape that it comes near, and the shape drawn before the
/// routing that that stands for, where it does, by which the choice of its
/// side is keyed.
#[derive(Clone, Debug, PartialEq)]
pub struct NearPair {
    pub via: String,
    pub ways: BTreeSet<Way>,
    pub sides: Vec<Wide>,
    pub why: String,
    pub layer: String,
    pub other: Option<Footprint>,
    pub base: Option<Shape>,
}
