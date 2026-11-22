//! Geometry, symbols, picture checks, style notes and scene construction for
//! drawn schematics and bench fixtures (`schematic_geometry`;
//! proposals/schematic_geometry.md, step 1).
//!
//! This crate depends on neither schematic file format nor Starlark. Front
//! ends (`.schi`, schematic scripts' symbols, and `.bench` fixtures) pass
//! caller-independent [`SceneInput`] / [`OutlineSpec`] values in and receive
//! resolved connectivity, [`symbol_proto::Symbol`] values, and a
//! [`scene_proto::Scene`] proto out.

#![deny(missing_docs)]

mod check;
mod coords;
mod input;
mod notes;
mod outline;
mod scene;
mod svg;
mod symbols;
mod wire;

pub use scene_rust_proto::ledare::schematic as scene_proto;
pub use symbol_rust_proto::ledare::schematic as symbol_proto;

pub use coords::{Direction, FloatBox, GridBox, GridPoint, Point, TextAnchor, Transform, Turn};
pub use input::{
    Connectivity, ConnectivityInput, ConnectivityPart, ConnectivityPort, DeviceKind, EntryKind,
    GeometryError, LabelAt, LabelInput, PairInput, PairKind, PartInput, PartKind, PartPlace,
    PinPlace, PinRef, PortAt, PortDirection, PortInput, PortRole, SceneInput, SourceSpan, Track,
    WireInput, WirePlace, WireStep, part_places, resolve_wire_places,
};
pub use notes::{
    CHAR_WIDTH_GRID, SHORT_SIGNAL_LABEL_DISTANCE, TEXT_LINE_HEIGHT_GRID, label_text_bounds,
    part_text_bounds, part_text_line_bounds, part_text_lines,
};
pub use outline::{OutlineKind, OutlineSpec, PortSpec, build_outline, default_box};
pub use scene::{Resolved, resolve, resolve_connectivity};
pub use svg::{ALLOWED_CLASSES, ArtError, ParsedArt, parse_art};
pub use symbols::{
    DEVICE_TEXT_ROOM_WIDTH, INSTANCE_TEXT_ROOM_HEIGHT, SymbolError, SymbolPinSpec,
    capacitor_symbol, device_symbol, device_symbol_id, diode_symbol, drawn, drawn_with_text_room,
    flag_symbol, flag_symbol_id, nmos_symbol, pmos_symbol, resistor_symbol, validate_symbol,
};

#[cfg(test)]
#[path = "check_tests.rs"]
mod check_tests;

#[cfg(test)]
#[path = "circuits_tests.rs"]
mod circuits_tests;
