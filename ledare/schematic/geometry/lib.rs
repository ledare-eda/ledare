// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Geometry, symbols, picture checks, style notes and scene construction for
//! drawn schematics and bench fixtures (`schematic_geometry`;
//! proposals/done/schematic_geometry.md, step 1).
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
    WireInput, WirePlace, WireStep, part_places, resolve_wire_places, scene_part_places,
};
pub use notes::{
    BridgeIndex, CHAR_WIDTH_GRID, LabelLayout, PART_LINE_STEP_GRID, PartPinLabel, PartTextLine,
    SHORT_SIGNAL_LABEL_DISTANCE, TEXT_LINE_HEIGHT_GRID, WIRE_BRIDGE_RADIUS_GRID,
    display_device_class, effective_label_side, label_text_bounds, layout_label, layout_part_text,
    layout_part_text_for_symbol, part_text_bounds, part_text_line_bounds, part_text_lines,
    part_text_room_for_symbol, segment_intersects_box, vertical_wire_room_entry,
};
pub use outline::{OutlineKind, OutlineSpec, PortSpec, build_outline, default_box};
pub use scene::{Resolved, resolve, resolve_connectivity};
pub use svg::{ALLOWED_CLASSES, ArtError, ParsedArt, parse_art};
pub use symbols::{
    DEVICE_TEXT_ROOM_WIDTH, IMPLICIT_BULK_TEXT_ROOM_WIDTH, INSTANCE_TEXT_ROOM_HEIGHT, SymbolError,
    SymbolPinSpec, capacitor_symbol, device_symbol, device_symbol_id, diode_symbol, drawn,
    drawn_with_text_room, flag_symbol, flag_symbol_id, ideal_resistor_symbol, implicit_bulk_symbol,
    implicit_bulk_symbol_id, inductor_symbol, isource_symbol, nmos_implicit_bulk_symbol,
    nmos_symbol, npn_symbol, passive_text_artwork_extent, pmos_implicit_bulk_symbol, pmos_symbol,
    pnp_symbol, resistor_implicit_body_symbol, resistor_symbol, switch_symbol, validate_symbol,
    vccs_symbol, vcvs_symbol, vsource_symbol,
};

#[cfg(test)]
#[path = "check_tests.rs"]
mod check_tests;

#[cfg(test)]
#[path = "circuits_tests.rs"]
mod circuits_tests;
