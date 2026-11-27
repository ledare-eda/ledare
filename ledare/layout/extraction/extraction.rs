//! The extraction of a layout with its parasitics, in Rust, beside
//! extraction.py, which it replaces step by step
//! (proposals/layout_in_rust.md, step 11c): so far the flattening of the
//! layout's GDS that Magic reads (`flat`), the same bytes as extraction.py's
//! `_flat` wrote.

pub mod flat;

#[cfg(test)]
mod flat_tests;
