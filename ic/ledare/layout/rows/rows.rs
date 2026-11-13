//! The crate `rows`: the rows' placement in Rust, as the rows' port moves
//! it stage by stage (proposals/rows_in_rust.md), beside the Python that it
//! replaces, which `ic.ledare.layout.rows._placement` calls
//! (placement_extension.rs). The Stick front end reads a row's pattern and
//! checks a declaration with it too.
//!
//! - [`declarations`]: the rows' declarations, their patterns, what their
//!   constructors refuse and their code (rows/declarations.py, and the
//!   passive rows' and frames' constructors of rows/native.py).
//! - [`checking`]: the rows' own rules, against the circuit's devices
//!   (rows/checking.py), and which rows are in a well (`in_well`,
//!   rows/planning.py's, which [`planning`] reads).
//! - [`mirroring`]: the devices' and the nets' mirror images
//!   (rows/mirroring.py).
//! - [`planning`]: the rows bottom up, each device's fingers split between
//!   its places, its groups turned to share diffusion and for the same
//!   current direction, and the tap rows' kinds (rows/planning.py).
//! - [`text`]: what these read of Python's text and values, so that their
//!   words are Python's.

pub mod checking;
pub mod declarations;
pub mod mirroring;
pub mod planning;
pub mod text;
