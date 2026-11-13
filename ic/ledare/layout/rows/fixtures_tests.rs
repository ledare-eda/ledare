//! What the rows' Rust tests share: each PDK's descriptor, which the build
//! compiled, its rules, and rows made for a test.

use buffa::Message;
use devices::mos;
use devices::{Rect, Shape};
use pdk_rust_proto::ledare::Pdk;
use tech::Tech;

/// A PDK's descriptor, by its name.
pub fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// A PDK's rules, by its name, changed by `change`.
pub fn varied(name: &str, change: impl FnOnce(&mut Pdk)) -> Tech {
    let mut pdk = descriptor(name);
    change(&mut pdk);
    Tech::new(pdk).expect("the descriptor has layout rules")
}

pub fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A row of `kind` made for a test: its diffusion at `active`, and
/// `shapes`; its extent as far as they reach.
pub fn row(kind: &str, active: Rect, shapes: Vec<Shape>) -> mos::Row {
    let bottom = shapes.iter().map(|s| s.rect.y0).fold(active.y0, i64::min);
    let top = shapes.iter().map(|s| s.rect.y1).fold(active.y1, i64::max);
    mos::Row {
        shapes,
        terminals: Vec::new(),
        bottom,
        top,
        active,
        kind: kind.to_string(),
        net: String::new(),
        rail: None,
        contact_rows: 1,
        fingers: Vec::new(),
        dummies: Vec::new(),
        end: 0,
        butts: Vec::new(),
    }
}
