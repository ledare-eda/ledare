// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a diagnostic points: the source locations that declare and use a
//! port, a site, an instance, a via or a terminal's owner.

use std::collections::HashMap;

use physical_interface_rust_proto::ledare::{DrawingBindings, SourceLocation};

use crate::choices::{InternalChoice, PublicChoice};

/// Lookup table resolving declaring and using [`SourceLocation`]s for
/// external-wiring diagnostics from private `DrawingBindings` provenance.
pub(super) struct LocationLookup<'a> {
    by_scope_kind_handle: HashMap<(&'a str, &'a str, &'a str), &'a SourceLocation>,
    by_kind_handle: HashMap<(&'a str, &'a str), &'a SourceLocation>,
    by_scope_handle: HashMap<(&'a str, &'a str), &'a SourceLocation>,
    by_handle: HashMap<&'a str, &'a SourceLocation>,
    child_target_by_inst: HashMap<&'a str, &'a str>,
}

impl<'a> LocationLookup<'a> {
    pub(super) fn new(bindings: &'a DrawingBindings) -> Self {
        let mut by_scope_kind_handle = HashMap::new();
        let mut by_kind_handle = HashMap::new();
        let mut by_scope_handle = HashMap::new();
        let mut by_handle = HashMap::new();
        for sh in &bindings.source_handles {
            let Some(loc) = sh.location.as_option() else {
                continue;
            };
            if loc.file.is_empty() && loc.line == 0 {
                continue;
            }
            by_scope_kind_handle
                .entry((sh.scope.as_str(), sh.kind.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_kind_handle
                .entry((sh.kind.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_scope_handle
                .entry((sh.scope.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_handle.entry(sh.handle.as_str()).or_insert(loc);
        }
        let mut child_target_by_inst = HashMap::new();
        for inst in &bindings.instances {
            if !inst.instance.is_empty() && !inst.child_target_label.is_empty() {
                child_target_by_inst
                    .entry(inst.instance.as_str())
                    .or_insert(inst.child_target_label.as_str());
            }
        }
        Self {
            by_scope_kind_handle,
            by_kind_handle,
            by_scope_handle,
            by_handle,
            child_target_by_inst,
        }
    }

    fn root(&self, kind: &str, handle: &str) -> Option<SourceLocation> {
        self.by_scope_kind_handle
            .get(&("", kind, handle))
            .copied()
            .cloned()
    }

    pub(super) fn interface_loc(&self) -> Option<SourceLocation> {
        self.root("interface", "interface")
    }

    fn port_decl(&self, port: &str) -> Option<SourceLocation> {
        self.root("port", port)
            .or_else(|| self.root("forward", port))
            .or_else(|| self.interface_loc())
    }

    pub(super) fn connect_decl_for(
        &self,
        port: &str,
        ic: &InternalChoice,
        public_choices: &[PublicChoice],
    ) -> Option<SourceLocation> {
        for pc in public_choices {
            if !pc.components.is_disjoint(&ic.components)
                && let Some(handle) = pc.source_handle.as_deref()
                && let Some(loc) = self.root("connect", handle)
            {
                return Some(loc);
            }
        }
        for pc in public_choices {
            if let Some(handle) = pc.source_handle.as_deref()
                && let Some(loc) = self.root("connect", handle)
            {
                return Some(loc);
            }
        }
        self.root("connect", port)
            .or_else(|| self.root("forward", port))
            .or_else(|| self.root("port", port))
            .or_else(|| self.interface_loc())
    }

    pub(super) fn site_decl(&self, port: &str, site_key: &str) -> Option<SourceLocation> {
        let key = if site_key.is_empty() {
            port.to_string()
        } else {
            format!("{port}:{site_key}")
        };
        self.root("site", &key)
            .or_else(|| self.port_decl(port))
            .or_else(|| self.interface_loc())
    }

    pub(super) fn scoped_site_decl(
        &self,
        scope: &str,
        port: &str,
        site_key: &str,
    ) -> Option<SourceLocation> {
        let key = if site_key.is_empty() {
            port.to_string()
        } else {
            format!("{port}:{site_key}")
        };
        self.by_scope_kind_handle
            .get(&(scope, "site", key.as_str()))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "port", port)))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "forward", port)))
            .or_else(|| {
                self.by_scope_kind_handle
                    .get(&(scope, "interface", "interface"))
            })
            .copied()
            .cloned()
            .or_else(|| self.site_decl(port, site_key))
    }

    pub(super) fn instance_use(&self, inst: &str) -> Option<SourceLocation> {
        if inst.is_empty() {
            return None;
        }
        self.root("instance", inst)
            .or_else(|| {
                self.by_kind_handle
                    .get(&("instance", inst))
                    .copied()
                    .cloned()
            })
            .or_else(|| self.by_handle.get(inst).copied().cloned())
    }

    /// The use of the first of `instances` that has one.
    pub(super) fn first_instance_use<'i>(
        &self,
        instances: impl IntoIterator<Item = &'i String>,
    ) -> Option<SourceLocation> {
        instances
            .into_iter()
            .find_map(|inst| self.instance_use(inst))
    }

    pub(super) fn child_target_decl(&self, inst: &str) -> Option<SourceLocation> {
        self.child_target_by_inst
            .get(inst)
            .map(|label| SourceLocation {
                file: (*label).to_string(),
                ..Default::default()
            })
    }

    pub(super) fn via_use(&self, scope: &str, via_name: &str) -> Option<SourceLocation> {
        let local_name = strip_scope_prefix(scope, via_name);
        self.by_scope_kind_handle
            .get(&(scope, "via", local_name))
            .or_else(|| self.by_scope_handle.get(&(scope, local_name)))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "via", via_name)))
            .or_else(|| self.by_scope_handle.get(&(scope, via_name)))
            .or_else(|| self.by_kind_handle.get(&("via", local_name)))
            .or_else(|| self.by_handle.get(local_name))
            .or_else(|| self.by_kind_handle.get(&("via", via_name)))
            .or_else(|| self.by_handle.get(via_name))
            .copied()
            .cloned()
    }

    fn row_in_scope(&self, scope: &str, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        let local_owner = strip_scope_prefix(scope, owner);
        self.by_scope_kind_handle
            .get(&(scope, "row", local_owner))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "row", owner)))
            .copied()
            .cloned()
    }

    fn device_in_scope(&self, scope: &str, device: &str) -> Option<SourceLocation> {
        if device.is_empty() {
            return None;
        }
        let local_dev = strip_scope_prefix(scope, device);
        self.by_scope_kind_handle
            .get(&(scope, "device", local_dev))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "device", device)))
            .copied()
            .cloned()
    }

    fn row_any_scope(&self, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        self.by_kind_handle.get(&("row", owner)).copied().cloned()
    }

    fn device_any_scope(&self, device: &str) -> Option<SourceLocation> {
        if device.is_empty() {
            return None;
        }
        self.by_kind_handle
            .get(&("device", device))
            .copied()
            .cloned()
    }

    fn terminal_use(&self, scope: &str, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        let local_owner = strip_scope_prefix(scope, owner);
        self.by_scope_kind_handle
            .get(&(scope, "row", local_owner))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "row", owner)))
            .or_else(|| {
                self.by_scope_kind_handle
                    .get(&(scope, "device", local_owner))
            })
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "device", owner)))
            .or_else(|| self.by_scope_handle.get(&(scope, local_owner)))
            .or_else(|| self.by_scope_handle.get(&(scope, owner)))
            .or_else(|| self.by_kind_handle.get(&("row", local_owner)))
            .or_else(|| self.by_kind_handle.get(&("row", owner)))
            .or_else(|| self.by_kind_handle.get(&("device", local_owner)))
            .or_else(|| self.by_kind_handle.get(&("device", owner)))
            .or_else(|| self.by_handle.get(local_owner))
            .or_else(|| self.by_handle.get(owner))
            .copied()
            .cloned()
    }

    /// The declaration of the child whose pin makes choice `ic`, or `None` if a
    /// parent terminal makes it.
    pub(super) fn choice_decl(&self, ic: &InternalChoice) -> Option<SourceLocation> {
        (!ic.occurrence_path.is_empty())
            .then(|| self.child_target_decl(&ic.occurrence_path))
            .flatten()
    }

    pub(super) fn choice_use(&self, ic: &InternalChoice) -> Option<SourceLocation> {
        if !ic.occurrence_path.is_empty() {
            self.instance_use(&ic.occurrence_path)
        } else {
            let explicit_row = !ic.terminal_owner.is_empty() && !ic.terminal_owner_is_fallback;
            let local_owner = strip_scope_prefix(&ic.terminal_scope, &ic.terminal_owner);
            explicit_row
                .then(|| self.row_in_scope(&ic.terminal_scope, &ic.terminal_owner))
                .flatten()
                .or_else(|| {
                    ic.terminal_devices
                        .iter()
                        .find_map(|dev| self.device_in_scope(&ic.terminal_scope, dev))
                })
                .or_else(|| {
                    explicit_row
                        .then(|| {
                            self.row_any_scope(local_owner)
                                .or_else(|| self.row_any_scope(&ic.terminal_owner))
                        })
                        .flatten()
                })
                .or_else(|| {
                    ic.terminal_devices.iter().find_map(|dev| {
                        let local_dev = strip_scope_prefix(&ic.terminal_scope, dev);
                        self.device_any_scope(local_dev)
                            .or_else(|| self.device_any_scope(dev))
                    })
                })
                .or_else(|| {
                    explicit_row
                        .then(|| self.terminal_use(&ic.terminal_scope, &ic.terminal_owner))
                        .flatten()
                })
                .or_else(|| {
                    ic.terminal_devices
                        .iter()
                        .find_map(|dev| self.terminal_use(&ic.terminal_scope, dev))
                })
        }
    }
}

/// Strips a leading `"{scope}/"` prefix from a flattened namespaced handle
/// when `scope` is non-empty, returning `name` unchanged otherwise.
pub(super) fn strip_scope_prefix<'a>(scope: &str, name: &'a str) -> &'a str {
    if scope.is_empty() {
        return name;
    }
    name.strip_prefix(scope)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(name)
}

#[cfg(test)]
#[path = "locations_tests.rs"]
mod tests;
