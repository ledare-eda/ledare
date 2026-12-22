// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What follows a script's run: each declaration is held to its single use and
//! the returned interface to the block's ports and policies, and the interface
//! is written as `Expanded.authored_interface` and `Expanded.bound_lines`.

use buffa::MessageField;
use expansion_rust_proto::ledare::stick::{AuthoredInterface, AuthoredLandmark};
use procedural_host::Diagnostic;

use super::declared::{RecordedInterface, TrackedDecl, TrackedDeclKind};
use super::guarantees::author_guarantees;
use super::lines::{LineAt, author_line_at, check_landmark_cycles, resolve_script_line};
use super::ports::{PortEntry, author_connects, author_ports, check_ports, port_entries};
use super::{Scope, Written, bound_u32, line_number};
use crate::host::Inputs;
use crate::recorder::Recorder;

/// Validates single-use declaration tracking, static port policies, landmark
/// acyclicity, and emits `recorder.authored_interface`, `recorder.bound_lines`,
/// `recorder.routing.graph.exports`, and `recorder.abut`.
pub(crate) fn finalize(inputs: &Inputs, recorder: &mut Recorder) -> Vec<Diagnostic> {
    match recorder.returned_interface {
        None => finalize_without_interface(inputs, recorder),
        Some(returned_id) => finalize_returned(inputs, recorder, returned_id),
    }
}

/// `finalize` where the script returned no `interface(...)`, permitted only in
/// partial unit fixtures with `check_ports_pinned == false`.
fn finalize_without_interface(inputs: &Inputs, recorder: &mut Recorder) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    // 1. Any `interface(...)` constructed and discarded is an error.
    for iface in &recorder.interfaces {
        errors.push(Diagnostic::at(
            &iface.place,
            "`interface(...)` was constructed but never returned from `layout()`",
        ));
    }
    // 2. Flag any unused interface declarations (including standalone
    //    `abut(...)` outside a returned `interface(guarantees = [...])`).
    for decl in &recorder.interface_decls {
        check_use_without_interface(inputs, decl, &mut errors);
    }
    if !errors.is_empty() {
        return errors;
    }
    // Emit standalone `statement(line_at(...))` checks if any were stated.
    if !recorder.local_line_statements.is_empty() {
        let run_members = crate::landings::straight_run_members(inputs, recorder);
        let scope = Scope {
            inputs,
            run_members: &run_members,
            landmarks: &[],
        };
        let mut written = Written::default();
        author_local_lines(scope, recorder, &mut written, &mut errors);
        if !written.authored.line_positions.is_empty() {
            recorder.authored_interface = Some(written.authored);
            recorder.bound_lines.extend(written.bound_lines);
        }
    }
    errors
}

/// Refuses `decl` where nothing took it, or where it is a `line_at` that two
/// calls took, in a script that returned no interface.
fn check_use_without_interface(inputs: &Inputs, decl: &TrackedDecl, errors: &mut Vec<Diagnostic>) {
    match &decl.kind {
        TrackedDeclKind::Abut { .. } => {
            if decl.consumers.is_empty() {
                errors.push(Diagnostic::at(
                    &decl.place,
                    "unused `abut` declaration: pass it into a returned \
                     `interface(guarantees = [...])` or remove it",
                ));
            }
        }
        TrackedDeclKind::Port { .. }
        | TrackedDeclKind::Forward { .. }
        | TrackedDeclKind::ForwardGroup { .. }
        | TrackedDeclKind::Connect { .. }
        | TrackedDeclKind::Continuable { .. }
        | TrackedDeclKind::Reaches { .. }
        | TrackedDeclKind::ReachesGroup { .. } => {
            if decl.consumers.is_empty() {
                errors.push(Diagnostic::at(
                    &decl.place,
                    format!(
                        "unused `{}` declaration: pass it into a returned `interface(...)` or \
                         remove it",
                        decl.word()
                    ),
                ));
            }
        }
        TrackedDeclKind::LineAt { .. } => {
            if decl.consumers.is_empty() {
                errors.push(Diagnostic::at(
                    &decl.place,
                    "unused `line_at` declaration: pass it to `statement(...)` or a returned \
                     `interface(guarantees = [...])`",
                ));
            } else if decl.consumers.len() > 1 {
                let first = line_number(inputs, &decl.consumers[0]);
                let second = line_number(inputs, &decl.consumers[1]);
                errors.push(Diagnostic::at(
                    &decl.consumers[1],
                    format!(
                        "duplicate use of `line_at` declaration (constructed at line {}, already \
                         consumed at line {first}, used again at line {second})",
                        line_number(inputs, &decl.place)
                    ),
                ));
            }
        }
    }
}

/// `finalize` where the script returned the interface `returned_id`.
fn finalize_returned(
    inputs: &Inputs,
    recorder: &mut Recorder,
    returned_id: usize,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let iface = recorder.interfaces[returned_id].clone();

    // 1. Reject any other constructed `interface(...)` that wasn't returned.
    for (id, other) in recorder.interfaces.iter().enumerate() {
        if id != returned_id {
            errors.push(Diagnostic::at(
                &other.place,
                "unused `interface(...)` declaration: only one interface may be returned from \
                 `layout()`",
            ));
        }
    }
    // 2. Enforce exact single-use on EVERY evaluated declaration.
    for decl in &recorder.interface_decls {
        check_single_use(inputs, decl, &mut errors);
    }
    if !errors.is_empty() {
        return errors;
    }

    // 3. Validate ports (including `forward` / `forward_group`) against
    //    module/subcell ports, static policies, private subcell rules and
    //    landmark cycles.
    let entries = port_entries(inputs, recorder, &iface, &mut errors);
    check_ports(inputs, recorder, &iface, &entries, &mut errors);
    check_landmark_cycles(&iface.landmarks, &mut errors);
    if !errors.is_empty() {
        return errors;
    }

    // 4. Build `AuthoredInterface`, `Expanded.bound_lines`, and `Graph.exports`.
    author_interface(inputs, recorder, &iface, &entries, &mut errors);
    errors
}

/// Refuses `decl` where nothing took it or two calls did, in a script that
/// returned an interface.
fn check_single_use(inputs: &Inputs, decl: &TrackedDecl, errors: &mut Vec<Diagnostic>) {
    if decl.consumers.is_empty() {
        let hint = match &decl.kind {
            TrackedDeclKind::Abut { .. } => {
                "include it in the returned `interface(guarantees = [...])` instead of calling it \
                 as a standalone statement"
            }
            TrackedDeclKind::LineAt { .. } => {
                "pass it to `statement(...)` or `interface(guarantees = [...])`"
            }
            _ => "include it in the returned `interface(...)`",
        };
        errors.push(Diagnostic::at(
            &decl.place,
            format!(
                "unused `{}` declaration (constructed at line {}): {hint}",
                decl.word(),
                line_number(inputs, &decl.place)
            ),
        ));
    } else if decl.consumers.len() > 1 {
        let first = line_number(inputs, &decl.consumers[0]);
        let second = line_number(inputs, &decl.consumers[1]);
        errors.push(Diagnostic::at(
            &decl.consumers[1],
            format!(
                "duplicate use of `{}` declaration (constructed at line {}, first consumed at \
                 line {first}, consumed again at line {second}): each declaration must be \
                 consumed exactly once",
                decl.word(),
                line_number(inputs, &decl.place)
            ),
        ));
    }
}

/// Resolves the checked interface and gives it to the recorder, with the bound
/// lines, the exports and the edges that abut.
fn author_interface(
    inputs: &Inputs,
    recorder: &mut Recorder,
    iface: &RecordedInterface,
    entries: &[PortEntry],
    errors: &mut Vec<Diagnostic>,
) {
    let run_members = crate::landings::straight_run_members(inputs, recorder);
    let scope = Scope {
        inputs,
        run_members: &run_members,
        landmarks: &iface.landmarks,
    };
    let mut written = Written {
        authored: AuthoredInterface {
            explicit_interface: true,
            start: bound_u32(iface.place.call.start),
            end: bound_u32(iface.place.call.end),
            ..Default::default()
        },
        bound_lines: Vec::new(),
    };
    author_ports(scope, recorder, entries, &mut written.authored, errors);
    for (name, line, place) in &iface.landmarks {
        if let Some((al, _)) = resolve_script_line(scope, recorder, line, false, errors) {
            written.authored.landmarks.push(AuthoredLandmark {
                name: name.clone(),
                line: MessageField::some(al),
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                ..Default::default()
            });
        }
    }
    author_guarantees(scope, recorder, &iface.guarantees, &mut written, errors);
    author_local_lines(scope, recorder, &mut written, errors);
    author_connects(recorder, iface, &mut written.authored);
    recorder.authored_interface = Some(written.authored);
    recorder.bound_lines.extend(written.bound_lines);
}

/// Writes the local `statement(line_at(...))` calls, in their order.
fn author_local_lines(
    scope: Scope<'_>,
    recorder: &Recorder,
    written: &mut Written,
    errors: &mut Vec<Diagnostic>,
) {
    for (decl_id, _) in &recorder.local_line_statements {
        if let Some(at) = LineAt::of(&recorder.interface_decls[*decl_id]) {
            author_line_at(scope, recorder, &at, None, written, errors);
        }
    }
}

#[cfg(test)]
#[path = "finalize_tests.rs"]
mod tests;
