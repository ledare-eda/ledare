// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit physical interface authoring, single-use declaration tracking,
//! placed child site handles, unions, and line operations for procedural
//! layout scripts.
//!
//! Populates the exact same `Expanded.authored_interface` and
//! `Expanded.bound_lines` protobuf messages as Stick expansion so downstream
//! lowering, region assembly, landmark evaluation, `line_at` checking, and
//! `PhysicalInterface` emission share one pipeline.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect;
use circuit_references::Leaf;
use circuit_rust_proto::ledare::module;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildLandmark, AuthoredChildSite, AuthoredConnect,
    AuthoredContinuable, AuthoredInterface, AuthoredLandmark, AuthoredLine, AuthoredLineAt,
    AuthoredLineMidpoint, AuthoredLineSource, AuthoredPort, AuthoredRail, AuthoredReaches,
    AuthoredSegments, AuthoredSite, AuthoredSiteKeys, AuthoredWholeForward, authored_access_leaf,
    authored_connect, authored_line, authored_line_source,
};
use graph_rust_proto::ledare::routing::{Export, correspondence};
use lowering_rust_proto::ledare::lowering::{
    BoundLine, LineAxis, LineMidpoint, LineTerm, MirrorAxis, MirrorSource, PlacedLine, bound_line,
    line_term, mirror_source,
};
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};
use procedural_host::{
    Call, Diagnostic, Keywords, Place, bool_of, described, known_keywords, no_keywords, str_of,
    strs,
};
use rows::declarations::{CellRow, Pins};
use rows::native::Native;
use starlark::environment::{GlobalsBuilder, MethodsBuilder};
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::list::{AllocList, ListRef};
use starlark::values::structs::AllocStruct;
use starlark::values::tuple::{TupleRef, UnpackTuple};
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::handles::{SegmentValue, TerminalValue, thing_of};
use crate::host::{Inputs, Layout};
use crate::recorder::Recorder;
use crate::rows::rect_value;
use crate::things::{Kind as ThingKind, Thing, Way};
use crate::values::{PinSetValue, RowValue, SubcellValue};
use crate::words::{int_of, layout_call};

// ---------------------------------------------------------------------------
// Starlark values for placed rows, instances, ports, sites, filters, access,
// lines, and tracked interface declarations.
// ---------------------------------------------------------------------------

/// `site("X1.vdd", "top")` reference used in `only` / `without` pin filters.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct SiteRefValue {
    pub device: String,
    pub terminal: String,
    pub site: Option<String>,
}

starlark_simple_value!(SiteRefValue);

impl fmt::Display for SiteRefValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.site {
            Some(key) => write!(f, "site(\"{}.{}\", {:?})", self.device, self.terminal, key),
            None => write!(f, "site(\"{}.{}\")", self.device, self.terminal),
        }
    }
}

#[starlark_value(type = "site_ref")]
impl<'v> StarlarkValue<'v> for SiteRefValue {}

/// Placed site handle returned by `placed.instance("X").port("p").site([key])`
/// or `.sites`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PlacedSiteValue {
    pub contact: String,
    pub row: String,
    pub instance: String,
    pub port: String,
    pub site_key: String,
    pub net: String,
    pub layer: String,
    pub rect: Rect,
    pub optional: bool,
    pub is_rectangle: bool,
    pub has_continuable: bool,
    pub site_orientation: ProtoAxis,
    pub site_designated_orientation: ProtoAxis,
    pub site_designated_rect: Option<Rect>,
}

starlark_simple_value!(PlacedSiteValue);

impl fmt::Display for PlacedSiteValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.site_key.is_empty() {
            write!(f, "<site {}.{}>", self.instance, self.port)
        } else {
            write!(
                f,
                "<site {}.{} {:?}>",
                self.instance, self.port, self.site_key
            )
        }
    }
}

#[starlark_value(type = "placed_site")]
impl<'v> StarlarkValue<'v> for PlacedSiteValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        Some(match attribute {
            "name" => heap.alloc(self.contact.as_str()),
            "instance" => heap.alloc(self.instance.as_str()),
            "port" => heap.alloc(self.port.as_str()),
            "site_key" => heap.alloc(self.site_key.as_str()),
            "net" => heap.alloc(self.net.as_str()),
            "layer" => heap.alloc(self.layer.as_str()),
            "rect" => rect_value(&self.rect, heap),
            "optional" => Value::new_bool(self.optional),
            _ => return None,
        })
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(
            attribute,
            "name" | "instance" | "port" | "site_key" | "net" | "layer" | "rect" | "optional"
        )
    }

    fn dir_attr(&self) -> Vec<String> {
        [
            "name", "instance", "port", "site_key", "net", "layer", "rect", "optional",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect()
    }
}

/// Placed port handle returned by `placed.instance("X").port("p")`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PlacedPortValue {
    pub instance: String,
    pub port: String,
    pub net: String,
    pub sites: Vec<PlacedSiteValue>,
}

starlark_simple_value!(PlacedPortValue);

impl fmt::Display for PlacedPortValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<placed port {}.{}>", self.instance, self.port)
    }
}

#[starlark_value(type = "placed_port")]
impl<'v> StarlarkValue<'v> for PlacedPortValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(PLACED_PORT_METHODS.methods())
    }
}

#[starlark_module]
fn placed_port_methods(builder: &mut MethodsBuilder) {
    #[starlark(attribute)]
    fn name(this: &PlacedPortValue) -> starlark::Result<String> {
        Ok(this.port.clone())
    }

    #[starlark(attribute)]
    fn net(this: &PlacedPortValue) -> starlark::Result<String> {
        Ok(this.net.clone())
    }

    #[starlark(attribute)]
    fn sites<'v>(this: &PlacedPortValue, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let items: Vec<Value<'v>> = this.sites.iter().cloned().map(|s| heap.alloc(s)).collect();
        Ok(heap.alloc(AllocList(items)))
    }

    /// Return the sole site (no argument) or the site named `key`.
    fn site<'v>(
        #[starlark(this)] this: &PlacedPortValue,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "site", kwargs)?;
        let avail = || -> String {
            let names: Vec<String> = this
                .sites
                .iter()
                .map(|s| {
                    if s.site_key.is_empty() {
                        "<unnamed>".to_string()
                    } else {
                        format!("{:?}", s.site_key)
                    }
                })
                .collect();
            names.join(", ")
        };
        match args.items.as_slice() {
            [] => match this.sites.as_slice() {
                [only] if only.site_key.is_empty() => Ok(eval.heap().alloc(only.clone())),
                [only] => Err(call.fail(format!(
                    "`{}.{}.site()` expects an unnamed site, but `{}.{}` has named site {:?}: \
                     write `{}.{}.site({:?})`",
                    this.instance,
                    this.port,
                    this.instance,
                    this.port,
                    only.site_key,
                    this.instance,
                    this.port,
                    only.site_key,
                ))),
                [] => Err(call.fail(format!(
                    "`{}.{}` has no placed sites",
                    this.instance, this.port
                ))),
                _ => Err(call.fail(format!(
                    "`{}.{}.site()` is ambiguous across {} sites ({}); pass a site key explicitly",
                    this.instance,
                    this.port,
                    this.sites.len(),
                    avail()
                ))),
            },
            [key_val] => {
                let key = str_of(&call, "key", *key_val, "a site name, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(call.fail(format!(
                        "`{}.{}.site({key:?})`: site key {key:?} must be a non-empty identifier; \
                         omit the argument (`.site()`) to select a single unnamed site",
                        this.instance, this.port
                    )));
                }
                match this.sites.iter().find(|s| s.site_key == key) {
                    Some(found) => Ok(eval.heap().alloc(found.clone())),
                    None => Err(call.fail(format!(
                        "`{}.{}.site({key:?})` names unknown site {key:?} (available sites: {})",
                        this.instance,
                        this.port,
                        avail()
                    ))),
                }
            }
            _ => Err(call.fail("`site` takes at most one positional argument, the site key")),
        }
    }
}

starlark::methods_static!(pub(crate) PLACED_PORT_METHODS = placed_port_methods);

/// Placed direct schematic instance handle returned by `placed.instance("X")`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PlacedInstanceValue {
    pub instance: String,
    pub ports: Vec<PlacedPortValue>,
}

starlark_simple_value!(PlacedInstanceValue);

impl fmt::Display for PlacedInstanceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<placed instance {}>", self.instance)
    }
}

#[starlark_value(type = "placed_instance")]
impl<'v> StarlarkValue<'v> for PlacedInstanceValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(PLACED_INSTANCE_METHODS.methods())
    }
}

#[starlark_module]
fn placed_instance_methods(builder: &mut MethodsBuilder) {
    #[starlark(attribute)]
    fn name(this: &PlacedInstanceValue) -> starlark::Result<String> {
        Ok(this.instance.clone())
    }

    /// Look up placed port `name` on this placed instance.
    fn port<'v>(
        #[starlark(this)] this: &PlacedInstanceValue,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port", kwargs)?;
        let port_name = str_of(&call, "name", name, "a port name, a str")?;
        if let Some(found) = this.ports.iter().find(|p| p.port == port_name) {
            return Ok(eval.heap().alloc(found.clone()));
        }
        let avail: Vec<String> = this.ports.iter().map(|p| format!("{:?}", p.port)).collect();
        Err(call.fail(format!(
            "placed instance `{}` has no port {port_name:?} (available ports: {})",
            this.instance,
            if avail.is_empty() {
                "none".to_string()
            } else {
                avail.join(", ")
            }
        )))
    }
}

starlark::methods_static!(pub(crate) PLACED_INSTANCE_METHODS = placed_instance_methods);

/// Return value of `place_rows(...)`: exposes legacy `.pins` dict and
/// `.instance(...)` for placed direct schematic instances (by str) and placed
/// private subcells (by `subcell(...)` handle or parameterless subcell
/// function).
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PlacedRowsValue {
    pub rows: Rows,
    pub direct_instances: BTreeSet<String>,
    /// `(row_name, subcell_name, owned_schematic_instances)` for each placed
    /// private subcell in this scope.
    pub subcell_rows: Vec<(String, String, Vec<String>)>,
}

starlark_simple_value!(PlacedRowsValue);

impl fmt::Display for PlacedRowsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<placed rows ({} rows)>", self.rows.rows.len())
    }
}

#[starlark_value(type = "placed_rows")]
impl<'v> StarlarkValue<'v> for PlacedRowsValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(PLACED_ROWS_METHODS.methods())
    }
}

fn site_value_from_contact(row: &Row, c: &Contact) -> PlacedSiteValue {
    let shape = c.shape.as_option().cloned().unwrap_or_default();
    let rect = shape.rect.as_option().cloned().unwrap_or_default();
    let is_rectangle = if c.checked_site {
        c.site_region
            .as_option()
            .and_then(|r| physical_interface::Region::from_proto_normalized(r).ok())
            .map(|r| r.is_rectangle())
            .unwrap_or(true)
    } else {
        true
    };
    let site_designated_orientation = c
        .site_designated_orientation
        .as_known()
        .unwrap_or(ProtoAxis::AXIS_UNSPECIFIED);
    let has_continuable = if c.checked_site {
        c.site_mating_ends.iter().any(|e| e.continuable)
    } else {
        c.kind.as_known() == Some(ContactKind::RAIL)
    };
    let site_designated_rect = c.site_designated_rect.as_option().cloned();
    let site_orientation = physical_interface::placed_site_effective_orientation(
        c.site_orientation
            .as_known()
            .unwrap_or(ProtoAxis::AXIS_UNSPECIFIED),
        site_designated_rect.is_some(),
        site_designated_orientation,
    );
    PlacedSiteValue {
        contact: c.name.clone(),
        row: row.name.clone(),
        instance: c.device.clone(),
        port: c.terminal.clone(),
        site_key: c.site_key.clone(),
        net: shape.net,
        layer: shape.layer,
        rect,
        optional: c.optional_site,
        is_rectangle,
        has_continuable,
        site_orientation,
        site_designated_orientation,
        site_designated_rect,
    }
}

fn build_placed_instance_value(
    instance_name: &str,
    row: &Row,
    pi: Option<&placed_rust_proto::ledare::rows::PlacedInstance>,
) -> PlacedInstanceValue {
    match pi {
        Some(pi) => {
            let mut ports = Vec::with_capacity(pi.ports.len());
            for p in &pi.ports {
                let sites: Vec<PlacedSiteValue> = p
                    .contacts
                    .iter()
                    .filter_map(|cname| row.contacts.iter().find(|c| c.name == *cname))
                    .map(|c| site_value_from_contact(row, c))
                    .collect();
                ports.push(PlacedPortValue {
                    instance: instance_name.to_string(),
                    port: p.name.clone(),
                    net: p.parent_net.clone(),
                    sites,
                });
            }
            PlacedInstanceValue {
                instance: instance_name.to_string(),
                ports,
            }
        }
        None => {
            // Unchecked child/subcell without `placed_instances`: group contacts by port.
            let mut by_port: BTreeMap<&str, Vec<&Contact>> = BTreeMap::new();
            for c in &row.contacts {
                if c.device == instance_name
                    && matches!(
                        c.kind.as_known(),
                        Some(ContactKind::TERMINAL | ContactKind::RAIL)
                    )
                {
                    by_port.entry(c.terminal.as_str()).or_default().push(c);
                }
            }
            let ports = by_port
                .into_iter()
                .map(|(port, cs)| {
                    let net = cs
                        .first()
                        .and_then(|c| c.shape.as_option())
                        .map(|s| s.net.clone())
                        .unwrap_or_default();
                    let sites = cs
                        .into_iter()
                        .map(|c| site_value_from_contact(row, c))
                        .collect();
                    PlacedPortValue {
                        instance: instance_name.to_string(),
                        port: port.to_string(),
                        net,
                        sites,
                    }
                })
                .collect();
            PlacedInstanceValue {
                instance: instance_name.to_string(),
                ports,
            }
        }
    }
}

fn placed_subcell_summary(rows: &Rows, row_name: &str, sub_name: &str) -> String {
    let Some(row) = rows.rows.iter().find(|r| r.name == row_name) else {
        return String::new();
    };
    let Some(pi) = row
        .placed_instances
        .iter()
        .find(|p| p.is_subcell && p.instance == sub_name)
    else {
        return String::new();
    };
    let mut parts = Vec::new();
    if !pi.ports.is_empty() {
        let port_descs: Vec<String> = pi
            .ports
            .iter()
            .map(|p| {
                let keys: Vec<String> = p
                    .contacts
                    .iter()
                    .filter_map(|cn| row.contacts.iter().find(|c| c.name == *cn))
                    .filter(|c| !c.site_key.is_empty())
                    .map(|c| format!("{:?}", c.site_key))
                    .collect();
                if keys.is_empty() {
                    format!("{:?}", p.name)
                } else {
                    format!("{:?} [{}]", p.name, keys.join(", "))
                }
            })
            .collect();
        parts.push(format!("ports/sites: {}", port_descs.join(", ")));
    }
    if !pi.landmarks.is_empty() {
        let lms: Vec<String> = pi
            .landmarks
            .iter()
            .map(|l| format!("{:?}", l.name))
            .collect();
        parts.push(format!("landmarks: {}", lms.join(", ")));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    }
}

/// If schematic instance `instance` is owned by an active private subcell row
/// in `recorder`, returns `(row_name, subcell_name)`.
pub(crate) fn intervening_subcell_for_instance(
    inputs: &Inputs,
    recorder: &Recorder,
    instance: &str,
) -> Option<(String, String)> {
    for decl in &recorder.rows {
        for called in &decl.subcells {
            if let Some(sc) = inputs.subcell(&called.name)
                && let Some(part) = sc.part.as_option()
                && part.instances.iter().any(|x| x == instance)
            {
                return Some((decl.name.clone(), called.name.clone()));
            }
        }
    }
    None
}

/// Formatted list of explicit site keys declared by private subcell `sub_name`
/// on crossing net `net`, when available.
pub(crate) fn subcell_site_keys_hint(inputs: &Inputs, sub_name: &str, net: &str) -> Option<String> {
    let iface = inputs.subcell(sub_name)?.interface.as_option()?;
    let port = iface.ports.iter().find(|p| p.name == net)?;
    if port.single_unnamed_site {
        return Some("<single unnamed site>".to_string());
    }
    let keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.key.is_empty())
        .map(|s| format!("{:?}", s.key))
        .collect();
    if keys.is_empty() {
        None
    } else {
        Some(keys.join(", "))
    }
}

/// Formatted list of landmarks declared by private subcell `sub_name`, when
/// available.
pub(crate) fn subcell_landmarks_hint(inputs: &Inputs, sub_name: &str) -> Option<String> {
    let iface = inputs.subcell(sub_name)?.interface.as_option()?;
    if iface.landmarks.is_empty() {
        return None;
    }
    Some(
        iface
            .landmarks
            .iter()
            .map(|l| format!("{:?}", l.name))
            .collect::<Vec<_>>()
            .join(", "),
    )
}

#[starlark_module]
fn placed_rows_methods(builder: &mut MethodsBuilder) {
    /// Legacy `.pins` dict: every placed pin by name with `{name, net, layer, rect}`.
    #[starlark(attribute)]
    fn pins<'v>(this: &PlacedRowsValue, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let entries = this.rows.pins.iter().map(|pin| {
            let shape = pin.shape.as_option().cloned().unwrap_or_default();
            let rect = shape.rect.as_option().cloned().unwrap_or_default();
            let value = heap.alloc(AllocStruct([
                ("name", heap.alloc(pin.name.as_str())),
                ("net", heap.alloc(shape.net.as_str())),
                ("layer", heap.alloc(shape.layer.as_str())),
                ("rect", rect_value(&rect, heap)),
            ]));
            (heap.alloc(pin.name.as_str()), value)
        });
        Ok(heap.alloc(AllocDict(entries)))
    }

    /// Look up a uniquely placed direct schematic instance (by str) or private
    /// subcell (by `subcell(...)` handle or parameterless subcell function).
    fn instance<'v>(
        #[starlark(this)] this: &PlacedRowsValue,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "instance", kwargs)?;
        if let Some(inst_name) = name.unpack_str() {
            if this.subcell_rows.iter().any(|(_, sub, _)| sub == inst_name) {
                return Err(call.fail(format!(
                    "`placed.instance({inst_name:?})`: {inst_name:?} is a private subcell, not a \
                     direct schematic instance (strings are reserved for direct schematic \
                     instances; pass the `subcell(...)` handle or parameterless subcell function)"
                )));
            }
            if !this.direct_instances.contains(inst_name) {
                return Err(call.fail(format!(
                    "`placed.instance({inst_name:?})`: {inst_name:?} is not a direct schematic \
                     instance of this block (strings are reserved for direct schematic instances)"
                )));
            }
            // Search `placed_instances` first (preserving authored port and site order),
            // distinguishing private subcells from direct schematic instances per entry
            // so a mixed row holding both subcells and direct instances does not hide
            // its direct schematic children.
            let is_subcell_entry = |row_name: &str, entry_name: &str| {
                this.subcell_rows
                    .iter()
                    .any(|(rn, sn, _)| rn == row_name && sn == entry_name)
            };
            let mut matches: Vec<(
                &Row,
                Option<&placed_rust_proto::ledare::rows::PlacedInstance>,
            )> = Vec::new();
            for row in &this.rows.rows {
                if let Some(pi) = row
                    .placed_instances
                    .iter()
                    .find(|p| !p.is_subcell && p.instance == inst_name)
                {
                    matches.push((row, Some(pi)));
                } else if !is_subcell_entry(&row.name, inst_name)
                    && !row
                        .placed_instances
                        .iter()
                        .any(|p| p.is_subcell && p.instance == inst_name)
                    && row.contacts.iter().any(|c| c.device == inst_name)
                {
                    matches.push((row, None));
                }
            }
            return match matches.as_slice() {
                [] => {
                    if let Some((row_name, sub_name, _)) = this
                        .subcell_rows
                        .iter()
                        .find(|(_, _, owned)| owned.iter().any(|x| x == inst_name))
                    {
                        let summary = placed_subcell_summary(&this.rows, row_name, sub_name);
                        return Err(call.fail(format!(
                            "`placed.instance({inst_name:?})` cannot reach through private \
                             subcell `{sub_name}` placed in row `{row_name}` to inner instance \
                             {inst_name:?}: look up the private subcell via `placed.instance(...)` \
                             with its subcell handle or function instead{summary}"
                        )));
                    }
                    Err(call.fail(format!(
                        "`placed.instance({inst_name:?})`: instance {inst_name:?} is not placed \
                         in any row"
                    )))
                }
                [(row, pi)] => Ok(eval
                    .heap()
                    .alloc(build_placed_instance_value(inst_name, row, *pi))),
                _ => Err(call.fail(format!(
                    "`placed.instance({inst_name:?})`: instance {inst_name:?} appears in more \
                     than one placed row"
                ))),
            };
        }
        let wanted = "a direct schematic instance name (str), a `subcell(...)` call, or a \
                      parameterless subcell function";
        let sub_name = crate::cells::subcell_handle_name(&call, "name", name, wanted, eval)?;
        let mut matches: Vec<(
            &Row,
            Option<&placed_rust_proto::ledare::rows::PlacedInstance>,
        )> = Vec::new();
        for row in &this.rows.rows {
            if let Some(pi) = row
                .placed_instances
                .iter()
                .find(|p| p.is_subcell && p.instance == sub_name)
            {
                matches.push((row, Some(pi)));
            } else if this
                .subcell_rows
                .iter()
                .any(|(rn, sn, _)| rn == &row.name && sn == &sub_name)
                && row.contacts.iter().any(|c| c.device == sub_name)
            {
                matches.push((row, None));
            }
        }
        match matches.as_slice() {
            [] => Err(call.fail(format!(
                "`placed.instance({sub_name})`: private subcell `{sub_name}` is not placed in any \
                 row"
            ))),
            [(row, pi)] => Ok(eval
                .heap()
                .alloc(build_placed_instance_value(&sub_name, row, *pi))),
            _ => Err(call.fail(format!(
                "`placed.instance({sub_name})`: private subcell `{sub_name}` appears in more than \
                 one placed row"
            ))),
        }
    }
}

starlark::methods_static!(pub(crate) PLACED_ROWS_METHODS = placed_rows_methods);

/// Access leaf recorded by `port(...)`, `run(...)`, or `union(...)`.
#[derive(Clone, Debug)]
pub(crate) enum ScriptAccessLeaf {
    Segment {
        thing: Arc<Thing>,
        expand_whole_run: bool,
        place: Place,
    },
    Rail {
        row: String,
        place: Place,
    },
    ChildSite {
        site: Box<PlacedSiteValue>,
        place: Place,
    },
    PinSet {
        set: Pins,
        place: Place,
    },
    PinNode {
        thing: Arc<Thing>,
        place: Place,
    },
}

/// Starlark value returned by `run(piece)`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct RunAccessValue {
    pub thing: Arc<Thing>,
    pub place: Place,
}

starlark_simple_value!(RunAccessValue);

impl fmt::Display for RunAccessValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "run({})", self.thing.name)
    }
}

#[starlark_value(type = "run_access")]
impl<'v> StarlarkValue<'v> for RunAccessValue {}

/// Starlark value returned by `union(a, b, *more)`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct UnionAccessValue {
    pub leaves: Vec<ScriptAccessLeaf>,
}

starlark_simple_value!(UnionAccessValue);

impl fmt::Display for UnionAccessValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<union of {} leaves>", self.leaves.len())
    }
}

#[starlark_value(type = "union_access")]
impl<'v> StarlarkValue<'v> for UnionAccessValue {}

/// One source of `midline(...)` in a script.
#[derive(Clone, Debug)]
pub(crate) enum ScriptMidlineSource {
    Segment {
        thing: Arc<Thing>,
        expand_whole_run: bool,
    },
    Rail {
        row: String,
    },
    ChildSite {
        site: Box<PlacedSiteValue>,
    },
    PinSet {
        set: Pins,
    },
}

/// Target of `landmark_of(target, name)` in a script.
#[derive(Clone, Debug)]
pub(crate) enum ScriptLandmarkTarget {
    Instance(String),
    Subcell(String),
}

/// Line expression value (shareable across multiple consumers).
#[derive(Clone, Debug)]
pub(crate) enum ScriptLine {
    Axis {
        correspondence: String,
        place: Place,
    },
    Midline {
        first: Box<ScriptMidlineSource>,
        second: Option<Box<ScriptMidlineSource>>,
        place: Place,
    },
    Landmark {
        name: String,
        place: Place,
    },
    LandmarkOf {
        target: ScriptLandmarkTarget,
        name: String,
        place: Place,
    },
}

/// Starlark value representing a shareable line expression.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct LineValue(pub ScriptLine);

starlark_simple_value!(LineValue);

impl fmt::Display for LineValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ScriptLine::Axis { correspondence, .. } => write!(f, "axis({correspondence:?})"),
            ScriptLine::Midline { second: None, .. } => write!(f, "midline(...)"),
            ScriptLine::Midline {
                second: Some(_), ..
            } => write!(f, "midline(..., ...)"),
            ScriptLine::Landmark { name, .. } => write!(f, "landmark({name:?})"),
            ScriptLine::LandmarkOf { target, name, .. } => match target {
                ScriptLandmarkTarget::Instance(i) => write!(f, "landmark_of({i:?}, {name:?})"),
                ScriptLandmarkTarget::Subcell(s) => write!(f, "landmark_of({s}, {name:?})"),
            },
        }
    }
}

#[starlark_value(type = "line")]
impl<'v> StarlarkValue<'v> for LineValue {}

/// Coordinate choice of `line_at(line, x = ... | y = ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptLineCoord {
    X,
    Y,
}

impl ScriptLineCoord {
    pub fn word(self) -> &'static str {
        match self {
            ScriptLineCoord::X => "x",
            ScriptLineCoord::Y => "y",
        }
    }
}

/// Tracked declaration payload stored in `Recorder.interface_decls`.
#[derive(Clone, Debug)]
pub(crate) enum TrackedDeclKind {
    Port {
        name: String,
        named_sites: bool,
        sites: Vec<(String, Vec<ScriptAccessLeaf>, Place)>,
        optional_sites: Vec<String>,
    },
    Forward {
        instance: String,
        child_port: String,
    },
    ForwardGroup {
        instance: String,
        group: String,
        without: Vec<String>,
    },
    Abut {
        edges: Vec<String>,
    },
    Connect {
        port: String,
        kind: ScriptConnectKind,
    },
    LineAt {
        line: Box<ScriptLine>,
        coord: ScriptLineCoord,
        /// `None` when the script passed `x = None` / `y = None` (inactive).
        value: Option<i64>,
        /// False when the script passed `when = False` (inactive).
        active: bool,
    },
    Continuable {
        port: String,
        site: Option<String>,
        along: Option<ScriptAccessLeaf>,
        to: Option<String>,
        active: bool,
    },
    Reaches {
        port: String,
        to: Vec<String>,
        site: Option<String>,
        along: Option<ScriptAccessLeaf>,
        active: bool,
    },
    ReachesGroup {
        group: String,
        to: Vec<String>,
        active: bool,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum ScriptConnectKind {
    AllOf(Vec<String>),
    AnyOf(Vec<String>),
    AllSites,
}

impl ScriptConnectKind {
    pub fn display_call(&self, port: &str) -> String {
        match self {
            ScriptConnectKind::AllOf(keys) => {
                let items: Vec<String> = keys.iter().map(|s| format!("{s:?}")).collect();
                format!("connect({port:?}, all_of = [{}])", items.join(", "))
            }
            ScriptConnectKind::AnyOf(keys) => {
                let items: Vec<String> = keys.iter().map(|s| format!("{s:?}")).collect();
                format!("connect({port:?}, any_of = [{}])", items.join(", "))
            }
            ScriptConnectKind::AllSites => format!("connect({port:?}, all_sites = True)"),
        }
    }
}

/// One tracked single-use declaration constructed during script execution.
#[derive(Clone, Debug)]
pub(crate) struct TrackedDecl {
    pub kind: TrackedDeclKind,
    pub place: Place,
    pub consumers: Vec<Place>,
}

impl TrackedDecl {
    pub fn word(&self) -> &'static str {
        match &self.kind {
            TrackedDeclKind::Port { .. } => "port",
            TrackedDeclKind::Forward { .. } => "forward",
            TrackedDeclKind::ForwardGroup { .. } => "forward_group",
            TrackedDeclKind::Abut { .. } => "abut",
            TrackedDeclKind::Connect { .. } => "connect",
            TrackedDeclKind::LineAt { .. } => "line_at",
            TrackedDeclKind::Continuable { .. } => "continuable",
            TrackedDeclKind::Reaches { .. } => "reaches",
            TrackedDeclKind::ReachesGroup { .. } => "reaches_group",
        }
    }

    pub fn is_inactive(&self) -> bool {
        match &self.kind {
            TrackedDeclKind::LineAt { value, active, .. } => !*active || value.is_none(),
            TrackedDeclKind::Continuable { active, .. }
            | TrackedDeclKind::Reaches { active, .. }
            | TrackedDeclKind::ReachesGroup { active, .. } => !*active,
            _ => false,
        }
    }
}

/// Starlark value representing a tracked single-use declaration (`port`,
/// `abut`, `connect`, or `line_at`).
#[derive(Clone, Copy, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct DeclValue {
    pub id: usize,
    pub word: &'static str,
}

starlark_simple_value!(DeclValue);

impl fmt::Display for DeclValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} declaration #{}>", self.word, self.id)
    }
}

#[starlark_value(type = "declaration")]
impl<'v> StarlarkValue<'v> for DeclValue {}

/// One constructed `interface(...)` recorded in `Recorder.interfaces`.
#[derive(Clone, Debug)]
pub(crate) struct RecordedInterface {
    pub ports: Vec<usize>,
    pub landmarks: Vec<(String, ScriptLine, Place)>,
    pub guarantees: Vec<usize>,
    pub requires_from_parent: Vec<usize>,
    pub place: Place,
}

/// Starlark value returned by `interface(...)`, intended to be returned from
/// `layout()` or a private subcell drawing function.
#[derive(Clone, Copy, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct InterfaceValue {
    pub id: usize,
}

starlark_simple_value!(InterfaceValue);

impl fmt::Display for InterfaceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<interface #{}>", self.id)
    }
}

#[starlark_value(type = "interface")]
impl<'v> StarlarkValue<'v> for InterfaceValue {}

// ---------------------------------------------------------------------------
// Parsing helpers for Starlark builtins
// ---------------------------------------------------------------------------

fn validate_identifier_key(
    call: &Call,
    dict_name: &str,
    key: Value<'_>,
) -> starlark::Result<String> {
    let Some(s) = key.unpack_str() else {
        return Err(call.fail(format!(
            "`{dict_name}` key is {}: expected a non-empty identifier str",
            described(key)
        )));
    };
    if s.is_empty() || !file_format::is_identifier(s) {
        return Err(call.fail(format!(
            "`{dict_name}` key {s:?} is not a valid non-empty identifier"
        )));
    }
    Ok(s.to_string())
}

fn unpack_access_leaves(
    call: &Call,
    argument: &str,
    value: Value<'_>,
    recorder: &Recorder,
    out: &mut Vec<ScriptAccessLeaf>,
) -> starlark::Result<()> {
    if let Some(u) = UnionAccessValue::from_value(value) {
        out.extend(u.leaves.iter().cloned());
        return Ok(());
    }
    if let Some(r) = RunAccessValue::from_value(value) {
        out.push(ScriptAccessLeaf::Segment {
            thing: r.thing.clone(),
            expand_whole_run: true,
            place: r.place.clone(),
        });
        return Ok(());
    }
    if let Some(seg) = SegmentValue::from_value(value) {
        out.push(ScriptAccessLeaf::Segment {
            thing: seg.0.clone(),
            expand_whole_run: false,
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(site) = PlacedSiteValue::from_value(value) {
        out.push(ScriptAccessLeaf::ChildSite {
            site: Box::new(site.clone()),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(pin_set) = PinSetValue::from_value(value) {
        out.push(ScriptAccessLeaf::PinSet {
            set: Pins {
                row: pin_set.row.clone(),
                half: pin_set.half,
                net: pin_set.net.clone(),
                filter: pin_set.filter.clone(),
            },
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(row) = RowValue::from_value(value) {
        let Some(decl) = recorder.rows.get(row.index) else {
            return Err(call.fail(format!(
                "`{argument}` references unknown row `{}`",
                row.name
            )));
        };
        if !matches!(decl.row, Native::Cell(CellRow::Taps(_))) {
            return Err(call.fail(format!(
                "`{argument}` is row `{}` ({}), not a `rail(...)`: only tap rails can be used \
                 directly as access expressions",
                row.name,
                crate::cells::row_kind(&decl.row)
            )));
        }
        out.push(ScriptAccessLeaf::Rail {
            row: row.name.clone(),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(term) = TerminalValue::from_value(value) {
        out.push(ScriptAccessLeaf::PinNode {
            thing: term.0.clone(),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(thing) = thing_of(value) {
        return Err(call.fail(format!(
            "`{argument}` is the {} `{}`: expected a segment, `run(piece)`, a `rail(...)`, a \
             placed site handle, a terminal, or `union(...)`",
            thing.word(),
            thing.name
        )));
    }
    Err(call.fail(format!(
        "`{argument}` is {}: expected a segment, `run(piece)`, a `rail(...)`, a placed site \
         handle, a terminal, or `union(...)`",
        described(value)
    )))
}

fn unpack_midline_source(
    call: &Call,
    argument: &str,
    value: Value<'_>,
    recorder: &Recorder,
) -> starlark::Result<ScriptMidlineSource> {
    if LineValue::from_value(value).is_some() {
        return Err(call.fail(format!(
            "`{argument}` is a line expression: nested `midline(...)` is not allowed"
        )));
    }
    if let Some(r) = RunAccessValue::from_value(value) {
        return Ok(ScriptMidlineSource::Segment {
            thing: r.thing.clone(),
            expand_whole_run: true,
        });
    }
    if let Some(seg) = SegmentValue::from_value(value) {
        return Ok(ScriptMidlineSource::Segment {
            thing: seg.0.clone(),
            expand_whole_run: false,
        });
    }
    if let Some(row) = RowValue::from_value(value) {
        let Some(decl) = recorder.rows.get(row.index) else {
            return Err(call.fail(format!(
                "`{argument}` references unknown row `{}`",
                row.name
            )));
        };
        if !matches!(decl.row, Native::Cell(CellRow::Taps(_))) {
            return Err(call.fail(format!(
                "`{argument}` is row `{}` ({}), not a `rail(...)`: `midline` accepts segments, \
                 rails, or directed placed sites",
                row.name,
                crate::cells::row_kind(&decl.row)
            )));
        }
        return Ok(ScriptMidlineSource::Rail {
            row: row.name.clone(),
        });
    }
    if let Some(site) = PlacedSiteValue::from_value(value) {
        let has_valid_designated = site
            .site_designated_rect
            .as_ref()
            .is_some_and(|r| r.x0 < r.x1 && r.y0 < r.y1);
        if site.site_orientation == ProtoAxis::AXIS_UNSPECIFIED
            || (!has_valid_designated && !site.is_rectangle)
        {
            return Err(call.fail(format!(
                "`midline` cannot derive a centreline from undirected or bent site {site}: \
                 publish a named landmark on the child block and reference it with \
                 `landmark_of({:?}, \"<landmark>\")`",
                site.instance
            )));
        }
        return Ok(ScriptMidlineSource::ChildSite {
            site: Box::new(site.clone()),
        });
    }
    if let Some(pin_set) = PinSetValue::from_value(value) {
        return Ok(ScriptMidlineSource::PinSet {
            set: Pins {
                row: pin_set.row.clone(),
                half: pin_set.half,
                net: pin_set.net.clone(),
                filter: pin_set.filter.clone(),
            },
        });
    }
    Err(call.fail(format!(
        "`{argument}` is {}: `midline` takes a segment, `run(piece)`, a `rail(...)`, or a \
         directed placed site",
        described(value)
    )))
}

// ---------------------------------------------------------------------------
// Starlark builtins for physical interfaces, unions, site refs, and line ops
// ---------------------------------------------------------------------------

#[starlark_module]
pub(crate) fn interface_words(builder: &mut GlobalsBuilder) {
    /// Named site reference `site("X1.vdd", "top")` for `only`/`without`
    /// pin filters on `contacts(...)` and `contact_set(...)`.
    fn site<'v>(
        #[starlark(require = pos)] pin: Value<'v>,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "site")?;
        no_keywords(&call, "site", kwargs)?;
        let pin_str = str_of(&call, "pin", pin, "a pin name \"instance.port\", a str")?;
        let Leaf::Pin(parsed) = Leaf::parse(pin_str).map_err(|_| {
            call.fail(format!(
                "`site` pin {pin_str:?} is not \"instance.port\", such as \"X1.vdd\""
            ))
        })?
        else {
            return Err(call.fail(format!(
                "`site` pin {pin_str:?} is not \"instance.port\", such as \"X1.vdd\""
            )));
        };
        let key = match args.items.as_slice() {
            [] => None,
            [k] => {
                let s = str_of(&call, "key", *k, "a non-empty site identifier, a str")?;
                if s.is_empty() || !file_format::is_identifier(s) {
                    return Err(
                        call.fail(format!("`site` key {s:?} must be a non-empty identifier"))
                    );
                }
                Some(s.to_string())
            }
            _ => {
                return Err(call.fail(
                    "`site` takes one or two positional arguments: `site(pin)` or `site(pin, key)`",
                ));
            }
        };
        Ok(eval.heap().alloc(SiteRefValue {
            device: parsed.part.to_string(),
            terminal: parsed.pin.to_string(),
            site: key,
        }))
    }

    /// Whole straight run containing segment `piece`.
    fn run<'v>(
        #[starlark(require = pos)] piece: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "run")?;
        no_keywords(&call, "run", kwargs)?;
        let Some(seg) = SegmentValue::from_value(piece) else {
            return Err(call.fail(format!(
                "`run` takes a segment handle, not {}",
                described(piece)
            )));
        };
        Ok(eval.heap().alloc(RunAccessValue {
            thing: seg.0.clone(),
            place: call.place,
        }))
    }

    /// Combine two or more access expressions into one site access region.
    fn union<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(require = pos)] second: Value<'v>,
        #[starlark(args)] more: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "union")?;
        no_keywords(&call, "union", kwargs)?;
        let layout = Layout::of(call.host);
        let recorder = layout.recorder.borrow();
        let mut leaves = Vec::new();
        unpack_access_leaves(&call, "first", first, &recorder, &mut leaves)?;
        unpack_access_leaves(&call, "second", second, &recorder, &mut leaves)?;
        for (idx, val) in more.items.iter().enumerate() {
            let arg = format!("argument {}", idx + 3);
            unpack_access_leaves(&call, &arg, *val, &recorder, &mut leaves)?;
        }
        Ok(eval.heap().alloc(UnionAccessValue { leaves }))
    }

    /// Declare one public port (`port(name, access)` or
    /// `port(name, *, sites = {...}, optional_sites = [...])`).
    fn port<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "port")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "port", &keywords, &["sites", "optional_sites"])?;
        let port_name = str_of(&call, "name", name, "a port name, a str")?.to_string();
        let layout = Layout::of(call.host);
        let sites_kw = keywords.given("sites");
        let opt_kw = keywords.given("optional_sites");

        let (named_sites, sites, optional_sites) = match (args.items.as_slice(), sites_kw) {
            ([access], None) => {
                if opt_kw.is_some() {
                    return Err(
                        call.fail("`optional_sites` requires `sites = {...}` on `port(...)`")
                    );
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "access", *access, &recorder, &mut leaves)?;
                (
                    false,
                    vec![(String::new(), leaves, call.place.clone())],
                    Vec::new(),
                )
            }
            ([], Some(sites_val)) => {
                let Some(dict) = DictRef::from_value(sites_val) else {
                    return Err(call.fail(format!(
                        "`sites` is {}: expected a non-empty dict of site name to access",
                        described(sites_val)
                    )));
                };
                if dict.is_empty() {
                    return Err(call.fail("`sites` must be a non-empty dict"));
                }
                let recorder = layout.recorder.borrow();
                let mut seen: BTreeSet<String> = BTreeSet::new();
                let mut parsed = Vec::with_capacity(dict.len());
                for (k, v) in dict.iter() {
                    let key = validate_identifier_key(&call, "sites", k)?;
                    if !seen.insert(key.clone()) {
                        return Err(
                            call.fail(format!("`sites` defines duplicate site key {key:?}"))
                        );
                    }
                    let mut leaves = Vec::new();
                    unpack_access_leaves(
                        &call,
                        &format!("sites[{key:?}]"),
                        v,
                        &recorder,
                        &mut leaves,
                    )?;
                    parsed.push((key, leaves, call.place.clone()));
                }
                let opt = match opt_kw {
                    None => Vec::new(),
                    Some(opt_val) => {
                        let list = strs(
                            &call,
                            "optional_sites",
                            opt_val,
                            "a list of site names, each a str",
                        )?;
                        let mut seen_opt = BTreeSet::new();
                        for s in &list {
                            if !seen_opt.insert(s.as_str()) {
                                return Err(call
                                    .fail(format!("`optional_sites` lists {s:?} more than once")));
                            }
                        }
                        list
                    }
                };
                (true, parsed, opt)
            }
            ([_], Some(_)) => {
                return Err(call.fail(
                    "`port` takes either a positional `access` or keyword `sites = {...}`, not both",
                ));
            }
            ([], None) => {
                return Err(call
                    .fail("`port` takes either a positional `access` or keyword `sites = {...}`"));
            }
            _ => {
                return Err(call
                    .fail("`port` takes at most two positional arguments: `port(name, access)`"));
            }
        };

        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Port {
                    name: port_name,
                    named_sites,
                    sites,
                    optional_sites,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue { id, word: "port" }))
    }

    /// Whole-pin forward (`forward("X.pin")`) of a direct schematic child's
    /// checked pin across this block or private subcell boundary.
    fn forward<'v>(
        #[starlark(require = pos)] pin: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "forward")?;
        no_keywords(&call, "forward", kwargs)?;
        let pin_str = str_of(&call, "pin", pin, "a child pin \"instance.port\", a str")?;
        let Leaf::Pin(parsed) = Leaf::parse(pin_str).map_err(|_| {
            call.fail(format!(
                "`forward` pin {pin_str:?} is not \"instance.port\", such as \"XD.vss\""
            ))
        })?
        else {
            return Err(call.fail(format!(
                "`forward` pin {pin_str:?} is not \"instance.port\", such as \"XD.vss\""
            )));
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Forward {
                    instance: parsed.part.to_string(),
                    child_port: parsed.pin.to_string(),
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "forward",
        }))
    }

    /// Whole-pin group forward (`forward_group("X", "group", without = [...])`)
    /// expanding in canonical schematic port-group order.
    fn forward_group<'v>(
        #[starlark(require = pos)] instance: Value<'v>,
        #[starlark(require = pos)] group: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "forward_group")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "forward_group", &keywords, &["without"])?;
        let instance = str_of(
            &call,
            "instance",
            instance,
            "a direct schematic instance name, a str",
        )?
        .to_string();
        if instance.is_empty() {
            return Err(call.fail("`forward_group` instance name must be non-empty"));
        }
        let group = str_of(&call, "group", group, "a child port group name, a str")?.to_string();
        if group.is_empty() {
            return Err(call.fail("`forward_group` group name must be non-empty"));
        }
        let without = match keywords.given("without") {
            None => Vec::new(),
            Some(v) => {
                let list = strs(
                    &call,
                    "without",
                    v,
                    "a list of child port names, each a str",
                )?;
                let mut seen = BTreeSet::new();
                for name in &list {
                    if name.is_empty() {
                        return Err(
                            call.fail("`forward_group` `without` port names must be non-empty")
                        );
                    }
                    if !seen.insert(name.as_str()) {
                        return Err(call.fail(format!(
                            "`forward_group` `without` lists port {name:?} more than once"
                        )));
                    }
                }
                list
            }
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::ForwardGroup {
                    instance,
                    group,
                    without,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "forward_group",
        }))
    }

    /// Cell edge abutment guarantee (`abut(edge, *more_edges)`).
    /// Also works as a legacy standalone call when `layout()` returns `None`.
    fn abut<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "abut")?;
        no_keywords(&call, "abut", kwargs)?;
        if args.items.is_empty() {
            return Err(call
                .fail("`abut` names an edge or more, \"top\", \"bottom\", \"left\" or \"right\""));
        }
        let wanted = "\"top\", \"bottom\", \"left\" or \"right\", an edge of the cell";
        let mut edges = Vec::with_capacity(args.items.len());
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("edge {}", i + 1);
            let edge = str_of(&call, &argument, *value, wanted)?;
            if !["top", "bottom", "left", "right"].contains(&edge) {
                return Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr())));
            }
            edges.push(edge.to_string());
        }
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Abut { edges },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue { id, word: "abut" }))
    }

    /// Parent connection requirement (`connect(port, *, all_of | any_of | all_sites = True)`).
    fn connect<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "connect")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "connect",
            &keywords,
            &["all_of", "any_of", "all_sites"],
        )?;
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        let all_of = keywords.given("all_of");
        let any_of = keywords.given("any_of");
        let all_sites = keywords.given("all_sites");
        let count = usize::from(all_of.is_some())
            + usize::from(any_of.is_some())
            + usize::from(all_sites.is_some());
        if count != 1 {
            return Err(call.fail(
                "`connect` requires exactly one of `all_of`, `any_of`, or `all_sites = True`",
            ));
        }
        let parse_sites = |kw: &str, v: Value<'_>| -> starlark::Result<Vec<String>> {
            let list = strs(&call, kw, v, "a non-empty list of site names, each a str")?;
            if list.is_empty() {
                return Err(call.fail(format!("`connect(..., {kw} = [...])` must not be empty")));
            }
            let mut seen = BTreeSet::new();
            for k in &list {
                if !seen.insert(k.as_str()) {
                    return Err(call.fail(format!(
                        "`connect(..., {kw} = [...])` lists site {k:?} more than once"
                    )));
                }
            }
            Ok(list)
        };
        let kind = if let Some(v) = all_of {
            ScriptConnectKind::AllOf(parse_sites("all_of", v)?)
        } else if let Some(v) = any_of {
            ScriptConnectKind::AnyOf(parse_sites("any_of", v)?)
        } else {
            let v = all_sites.expect("count == 1");
            if v.unpack_bool() != Some(true) {
                return Err(call.fail("`all_sites` must be `True`"));
            }
            ScriptConnectKind::AllSites
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Connect {
                    port: port_name,
                    kind,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "connect",
        }))
    }

    /// Checked mirror symmetry axis by correspondence name (`axis("pre_axis")`).
    fn axis<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "axis")?;
        no_keywords(&call, "axis", kwargs)?;
        let corr = str_of(
            &call,
            "name",
            name,
            "the name of a checked mirror correspondence, a str",
        )?;
        if corr.is_empty() {
            return Err(call.fail("`axis` requires a non-empty mirror correspondence name"));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::Axis {
            correspondence: corr.to_string(),
            place: call.place,
        })))
    }

    /// Centreline of one straight conductor/site or midpoint of two parallel ones.
    fn midline<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(args)] more: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "midline")?;
        no_keywords(&call, "midline", kwargs)?;
        let layout = Layout::of(call.host);
        let recorder = layout.recorder.borrow();
        let s1 = unpack_midline_source(&call, "first", first, &recorder)?;
        let s2 = match more.items.as_slice() {
            [] => None,
            [second] => Some(unpack_midline_source(&call, "second", *second, &recorder)?),
            _ => {
                return Err(call.fail("`midline` takes one or two positional arguments"));
            }
        };
        Ok(eval.heap().alloc(LineValue(ScriptLine::Midline {
            first: Box::new(s1),
            second: s2.map(Box::new),
            place: call.place,
        })))
    }

    /// Reference to a local landmark declared in the returned `interface(landmarks = {...})`.
    fn landmark<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "landmark")?;
        no_keywords(&call, "landmark", kwargs)?;
        let lm = str_of(&call, "name", name, "a local landmark name, a str")?;
        if lm.is_empty() || !file_format::is_identifier(lm) {
            return Err(call.fail(format!(
                "`landmark` name {lm:?} must be a non-empty identifier"
            )));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::Landmark {
            name: lm.to_string(),
            place: call.place,
        })))
    }

    /// Reference to a placed child block's or private subcell's published
    /// landmark (`landmark_of("XC", "signal")`, `landmark_of(sub, "mid")`,
    /// `landmark_of(sub_row, "mid")`).
    fn landmark_of<'v>(
        #[starlark(require = pos)] target: Value<'v>,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "landmark_of")?;
        no_keywords(&call, "landmark_of", kwargs)?;
        let resolved_target = if let Some(inst) = target.unpack_str() {
            if inst.is_empty() {
                return Err(call.fail("`landmark_of` instance name must be non-empty"));
            }
            ScriptLandmarkTarget::Instance(inst.to_string())
        } else if let Some(sub) = SubcellValue::from_value(target) {
            ScriptLandmarkTarget::Subcell(sub.0.name.clone())
        } else if let Some(row) = RowValue::from_value(target) {
            let layout = Layout::of(call.host);
            let recorder = layout.recorder.borrow();
            let Some(decl) = recorder.rows.get(row.index) else {
                return Err(call.fail(format!(
                    "`landmark_of` references unknown row `{}`",
                    row.name
                )));
            };
            if let Native::Instances(cells) = &decl.row {
                let names = cells.names();
                match names.as_slice() {
                    [only] => {
                        if decl.subcells.iter().any(|s| s.name == *only) {
                            ScriptLandmarkTarget::Subcell(only.clone())
                        } else {
                            ScriptLandmarkTarget::Instance(only.clone())
                        }
                    }
                    _ => {
                        return Err(call.fail(format!(
                            "`landmark_of` row `{}` holds {} cells: pass the specific instance \
                             name string or subcell handle instead",
                            row.name,
                            names.len()
                        )));
                    }
                }
            } else {
                return Err(call.fail(format!(
                    "`landmark_of` row `{}` ({}) does not place a single block instance or \
                     private subcell",
                    row.name,
                    crate::cells::row_kind(&decl.row)
                )));
            }
        } else {
            let wanted = "a direct schematic instance name (str), a `subcell(...)` call, a \
                          parameterless subcell function, or a row handle";
            let sub_name =
                crate::cells::subcell_handle_name(&call, "target", target, wanted, eval)?;
            ScriptLandmarkTarget::Subcell(sub_name)
        };
        let lm = str_of(&call, "name", name, "a child landmark name, a str")?;
        if lm.is_empty() || !file_format::is_identifier(lm) {
            return Err(call.fail(format!(
                "`landmark_of` landmark name {lm:?} must be a non-empty identifier"
            )));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::LandmarkOf {
            target: resolved_target,
            name: lm.to_string(),
            place: call.place,
        })))
    }

    /// Line position assertion/constraint (`line_at(line, *, x = ... | y = ..., when = True)`).
    fn line_at<'v>(
        #[starlark(require = pos)] line: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "line_at")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "line_at", &keywords, &["x", "y", "when"])?;
        let active = match keywords.given("when") {
            Some(v) => bool_of(&call, "when", v)?,
            None => true,
        };
        let Some(lv) = LineValue::from_value(line) else {
            let hint = if line.unpack_str().is_some() {
                " (a bare string is not a line; use `landmark(...)`, `axis(...)`, `midline(...)`, \
                 or `landmark_of(...)`)"
            } else {
                ""
            };
            return Err(call.fail(format!(
                "`line_at` line argument is {}: expected a line expression{hint}",
                described(line)
            )));
        };
        let has_x = keywords.get("x").is_some();
        let has_y = keywords.get("y").is_some();
        if has_x == has_y {
            return Err(call.fail(
                "`line_at` requires exactly one of `x = ...` or `y = ...` (even if its value is \
                 None)",
            ));
        }
        let (coord, raw) = if let Some(v) = keywords.get("x") {
            (ScriptLineCoord::X, v)
        } else {
            (ScriptLineCoord::Y, keywords.get("y").expect("checked"))
        };
        let value = if raw.is_none() {
            None
        } else {
            Some(int_of(
                &call,
                coord.word(),
                raw,
                "a coordinate in nm, an int",
            )?)
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::LineAt {
                    line: Box::new(lv.0.clone()),
                    coord,
                    value,
                    active,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "line_at",
        }))
    }

    /// Continuation offer (`continuable(port, *, site = None, along = None, to = None, when = True)`).
    fn continuable<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "continuable")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "continuable",
            &keywords,
            &["site", "along", "to", "when"],
        )?;
        let active = match keywords.given("when") {
            Some(v) => bool_of(&call, "when", v)?,
            None => true,
        };
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        if port_name.is_empty() {
            return Err(call.fail("`continuable` port name must be non-empty"));
        }
        let site = match keywords.given("site") {
            None => None,
            Some(val) => {
                let key = str_of(&call, "site", val, "a non-empty site key identifier, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(call.fail(format!(
                        "`continuable` `site` key {key:?} must be a non-empty identifier; omit \
                         `site` for a single unnamed site"
                    )));
                }
                Some(key.to_string())
            }
        };
        let to = match keywords.given("to") {
            None => None,
            Some(val) => {
                let edge = str_of(
                    &call,
                    "to",
                    val,
                    "an outline edge, \"left\", \"right\", \"top\", or \"bottom\"",
                )?;
                if !matches!(edge, "left" | "right" | "top" | "bottom") {
                    return Err(call.fail(format!(
                        "`continuable` `to` is {edge:?}: expected \"left\", \"right\", \"top\", \
                         or \"bottom\""
                    )));
                }
                Some(edge.to_string())
            }
        };
        let layout = Layout::of(call.host);
        let along = match keywords.given("along") {
            None => None,
            Some(val) => {
                if UnionAccessValue::from_value(val).is_some() {
                    return Err(call.fail(
                        "`continuable` `along` cannot be a `union(...)`: pass one straight run, \
                         straight piece, rail, or placed site",
                    ));
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "along", val, &recorder, &mut leaves)?;
                if leaves.len() != 1 {
                    return Err(call.fail(format!(
                        "`continuable` `along` must select one straight conductor or placed site \
                         (got {})",
                        leaves.len()
                    )));
                }
                Some(leaves.remove(0))
            }
        };
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Continuable {
                    port: port_name,
                    site,
                    along,
                    to,
                    active,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "continuable",
        }))
    }

    /// Mating offer (`reaches(port, *, to, site = None, along = None, when = True)`).
    fn reaches<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "reaches")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "reaches",
            &keywords,
            &["to", "site", "along", "when"],
        )?;
        let active = match keywords.given("when") {
            Some(v) => bool_of(&call, "when", v)?,
            None => true,
        };
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        if port_name.is_empty() {
            return Err(call.fail("`reaches` port name must be non-empty"));
        }
        let to_val = keywords
            .get("to")
            .ok_or_else(|| call.fail("`reaches` requires `to = ...`"))?;
        let to = unpack_to_edges(&call, "reaches", to_val)?;
        let site = match keywords.given("site") {
            None => None,
            Some(val) => {
                let key = str_of(&call, "site", val, "a non-empty site key identifier, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(call.fail(format!(
                        "`reaches` `site` key {key:?} must be a non-empty identifier; omit `site` \
                         for a single unnamed site"
                    )));
                }
                Some(key.to_string())
            }
        };
        let layout = Layout::of(call.host);
        let along = match keywords.given("along") {
            None => None,
            Some(val) => {
                if UnionAccessValue::from_value(val).is_some() {
                    return Err(call.fail(
                        "`reaches` `along` cannot be a `union(...)`: pass one straight run, \
                         straight piece, rail, or placed site",
                    ));
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "along", val, &recorder, &mut leaves)?;
                if leaves.len() != 1 {
                    return Err(call.fail(format!(
                        "`reaches` `along` must select one straight conductor or placed site \
                         (got {})",
                        leaves.len()
                    )));
                }
                Some(leaves.remove(0))
            }
        };
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Reaches {
                    port: port_name,
                    to,
                    site,
                    along,
                    active,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "reaches",
        }))
    }

    /// Group mating offer (`reaches_group(group, *, to, when = True)`).
    fn reaches_group<'v>(
        #[starlark(require = pos)] group: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "reaches_group")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "reaches_group", &keywords, &["to", "when"])?;
        let active = match keywords.given("when") {
            Some(v) => bool_of(&call, "when", v)?,
            None => true,
        };
        let group_name =
            str_of(&call, "group", group, "a local port group name, a str")?.to_string();
        if group_name.is_empty() {
            return Err(call.fail("`reaches_group` group name must be non-empty"));
        }
        let to_val = keywords
            .get("to")
            .ok_or_else(|| call.fail("`reaches_group` requires `to = ...`"))?;
        let to = unpack_to_edges(&call, "reaches_group", to_val)?;
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::ReachesGroup {
                    group: group_name,
                    to,
                    active,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "reaches_group",
        }))
    }

    /// Record a local `line_at(...)` position statement (accepts ONLY `line_at`).
    fn statement<'v>(
        #[starlark(require = pos)] position: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "statement")?;
        no_keywords(&call, "statement", kwargs)?;
        let Some(decl) = DeclValue::from_value(position) else {
            return Err(call.fail(format!(
                "`statement` accepts only a `line_at(...)` declaration, not {}",
                described(position)
            )));
        };
        if decl.word != "line_at" {
            return Err(call.fail(format!(
                "`statement` accepts only `line_at(...)`, not `{}()`: place `{}()` inside the \
                 returned `interface(...)`",
                decl.word, decl.word
            )));
        }
        let layout = Layout::of(call.host);
        {
            let mut recorder = layout.recorder.borrow_mut();
            recorder.interface_decls[decl.id]
                .consumers
                .push(call.place.clone());
            recorder.local_line_statements.push((decl.id, call.place));
        }
        Ok(Value::new_none())
    }

    /// Construct the block's physical interface to be returned from `layout()`.
    fn interface<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "interface")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "interface",
            &keywords,
            &["ports", "landmarks", "guarantees", "requires_from_parent"],
        )?;
        let ports_val = keywords
            .get("ports")
            .ok_or_else(|| call.fail("`interface` requires `ports = [...]`"))?;
        let Some(ports_list) = ListRef::from_value(ports_val) else {
            return Err(call.fail(format!(
                "`ports` is {}: expected a list of `port(...)`, `forward(...)`, or \
                 `forward_group(...)` declarations",
                described(ports_val)
            )));
        };
        let mut ports = Vec::with_capacity(ports_list.len());
        for item in ports_list.content() {
            let Some(decl) = DeclValue::from_value(*item) else {
                return Err(call.fail(format!(
                    "`ports` contains {}: expected `port(...)`, `forward(...)`, or \
                     `forward_group(...)` declarations",
                    described(*item)
                )));
            };
            if !matches!(decl.word, "port" | "forward" | "forward_group") {
                return Err(call.fail(format!(
                    "`ports` contains `{}()`: expected `port(...)`, `forward(...)`, or \
                     `forward_group(...)` declarations",
                    decl.word
                )));
            }
            ports.push(decl.id);
        }

        let mut landmarks = Vec::new();
        if let Some(lm_val) = keywords.given("landmarks") {
            let Some(dict) = DictRef::from_value(lm_val) else {
                return Err(call.fail(format!(
                    "`landmarks` is {}: expected a dict of landmark name to line expression",
                    described(lm_val)
                )));
            };
            let mut seen = BTreeSet::new();
            for (k, v) in dict.iter() {
                let key = validate_identifier_key(&call, "landmarks", k)?;
                if !seen.insert(key.clone()) {
                    return Err(call.fail(format!("`landmarks` defines duplicate key {key:?}")));
                }
                let Some(lv) = LineValue::from_value(v) else {
                    let hint = if v.unpack_str().is_some() {
                        " (a bare string is not a line; use `axis(...)`, `midline(...)`, \
                         `landmark(...)`, or `landmark_of(...)`)"
                    } else {
                        ""
                    };
                    return Err(call.fail(format!(
                        "`landmarks[{key:?}]` is {}: expected a line expression{hint}",
                        described(v)
                    )));
                };
                landmarks.push((key, lv.0.clone(), call.place.clone()));
            }
        }

        let layout = Layout::of(call.host);
        let mut guarantees = Vec::new();
        if let Some(g_val) = keywords.given("guarantees") {
            let Some(list) = ListRef::from_value(g_val) else {
                return Err(call.fail(format!(
                    "`guarantees` is {}: expected a list of `abut(...)`, `line_at(...)`, \
                     `continuable(...)`, `reaches(...)`, or `reaches_group(...)` declarations",
                    described(g_val)
                )));
            };
            let recorder = layout.recorder.borrow();
            for item in list.content() {
                let Some(decl) = DeclValue::from_value(*item) else {
                    return Err(call.fail(format!(
                        "`guarantees` contains {}: expected `abut(...)`, `line_at(...)`, \
                         `continuable(...)`, `reaches(...)`, or `reaches_group(...)`",
                        described(*item)
                    )));
                };
                if !matches!(
                    decl.word,
                    "abut" | "line_at" | "continuable" | "reaches" | "reaches_group"
                ) {
                    return Err(call.fail(format!(
                        "`guarantees` contains `{}()`: expected `abut(...)`, `line_at(...)`, \
                         `continuable(...)`, `reaches(...)`, or `reaches_group(...)`",
                        decl.word
                    )));
                }
                if let TrackedDeclKind::LineAt { line, .. } =
                    &recorder.interface_decls[decl.id].kind
                    && !matches!(line.as_ref(), ScriptLine::Landmark { .. })
                {
                    return Err(call.fail(
                        "`line_at` inside `guarantees` must reference a local `landmark(\"...\")`: \
                         publish the line in `landmarks = {\"<name>\": ...}` first and pass \
                         `landmark(\"<name>\")` to `line_at`",
                    ));
                }
                guarantees.push(decl.id);
            }
        }

        let mut requires_from_parent = Vec::new();
        if let Some(r_val) = keywords.given("requires_from_parent") {
            let Some(list) = ListRef::from_value(r_val) else {
                return Err(call.fail(format!(
                    "`requires_from_parent` is {}: expected a list of `connect(...)` declarations",
                    described(r_val)
                )));
            };
            for item in list.content() {
                let Some(decl) = DeclValue::from_value(*item) else {
                    return Err(call.fail(format!(
                        "`requires_from_parent` contains {}: expected `connect(...)` declarations",
                        described(*item)
                    )));
                };
                if decl.word != "connect" {
                    return Err(call.fail(format!(
                        "`requires_from_parent` contains `{}()`: expected `connect(...)` \
                         declarations",
                        decl.word
                    )));
                }
                requires_from_parent.push(decl.id);
            }
        }

        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            for &decl_id in ports.iter().chain(&guarantees).chain(&requires_from_parent) {
                recorder.interface_decls[decl_id]
                    .consumers
                    .push(call.place.clone());
            }
            let id = recorder.interfaces.len();
            recorder.interfaces.push(RecordedInterface {
                ports,
                landmarks,
                guarantees,
                requires_from_parent,
                place: call.place,
            });
            id
        };
        Ok(eval.heap().alloc(InterfaceValue { id }))
    }
}

// ---------------------------------------------------------------------------
// Post-run single-use verification, static checks, and Expanded emission
// ---------------------------------------------------------------------------

fn bound_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn line_number(inputs: &Inputs, place: &Place) -> u32 {
    procedural_host::line_and_column(inputs.text(), place.call.start).0
}

/// Validates single-use declaration tracking, legacy-mixing rules, static port
/// policies, landmark acyclicity, and emits `recorder.authored_interface`,
/// `recorder.bound_lines`, `recorder.routing.graph.exports`, and `recorder.abut`.
pub(crate) fn finalize(inputs: &Inputs, recorder: &mut Recorder) -> Vec<Diagnostic> {
    let mut errors = Vec::new();

    match recorder.returned_interface {
        None => {
            // Legacy `return None` execution:
            // 1. Any `interface(...)` constructed and discarded is an error.
            for iface in &recorder.interfaces {
                errors.push(Diagnostic::at(
                    &iface.place,
                    "`interface(...)` was constructed but never returned from `layout()`",
                ));
            }
            // 2. Apply standalone `abut(...)` calls as legacy `recorder.abut`,
            //    and flag any unused `port`, `connect`, or un-stated `line_at`.
            let decls = recorder.interface_decls.clone();
            for (id, decl) in decls.iter().enumerate() {
                match &decl.kind {
                    TrackedDeclKind::Abut { edges } => {
                        if !decl.consumers.is_empty() {
                            continue;
                        }
                        for edge in edges {
                            if !recorder.abut.contains(edge) {
                                recorder.abut.push(edge.clone());
                            }
                        }
                    }
                    TrackedDeclKind::Port { .. }
                    | TrackedDeclKind::Forward { .. }
                    | TrackedDeclKind::ForwardGroup { .. }
                    | TrackedDeclKind::Connect { .. }
                    | TrackedDeclKind::Continuable { .. }
                    | TrackedDeclKind::Reaches { .. }
                    | TrackedDeclKind::ReachesGroup { .. } => {
                        if !decl.is_inactive() && decl.consumers.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "unused `{}` declaration: pass it into a returned \
                                     `interface(...)` or remove it",
                                    decl.word()
                                ),
                            ));
                        }
                    }
                    TrackedDeclKind::LineAt { .. } => {
                        if !decl.is_inactive() && decl.consumers.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                "unused `line_at` declaration: pass it to `statement(...)` or \
                                 a returned `interface(guarantees = [...])`",
                            ));
                        } else if decl.consumers.len() > 1 {
                            let first = line_number(inputs, &decl.consumers[0]);
                            let second = line_number(inputs, &decl.consumers[1]);
                            errors.push(Diagnostic::at(
                                &decl.consumers[1],
                                format!(
                                    "duplicate use of `line_at` declaration (constructed at line \
                                     {}, already consumed at line {first}, used again at line \
                                     {second})",
                                    line_number(inputs, &decl.place)
                                ),
                            ));
                        }
                        let _ = id;
                    }
                }
            }
            if !errors.is_empty() {
                return errors;
            }
            // Emit standalone `statement(line_at(...))` checks if any were stated.
            if !recorder.local_line_statements.is_empty() {
                let run_members = crate::landings::straight_run_members(inputs, recorder);
                let mut authored = AuthoredInterface {
                    explicit_interface: false,
                    ..Default::default()
                };
                let mut bound_lines = Vec::new();
                let local_stmts = recorder.local_line_statements.clone();
                for (decl_id, _) in local_stmts {
                    let decl = recorder.interface_decls[decl_id].clone();
                    if let TrackedDeclKind::LineAt {
                        line,
                        coord,
                        value: Some(at_nm),
                        active: true,
                    } = decl.kind
                        && let Some((la, bl)) = resolve_line_at(
                            inputs,
                            recorder,
                            &run_members,
                            &[],
                            &line,
                            coord,
                            at_nm,
                            false,
                            String::new(),
                            &decl.place,
                            &mut errors,
                        )
                    {
                        authored.line_positions.push(la);
                        if let Some(b) = bl {
                            bound_lines.push(b);
                        }
                    }
                }
                if !authored.line_positions.is_empty() {
                    recorder.authored_interface = Some(authored);
                    recorder.bound_lines.extend(bound_lines);
                }
            }
            errors
        }
        Some(returned_id) => {
            // Returned `interface(...)` execution!
            let iface = recorder.interfaces[returned_id].clone();

            // 1. Reject mixing legacy `export(...)` / `pins_at(...)` with returned `interface(...)`.
            for (_, place) in &recorder.exports {
                errors.push(Diagnostic::at(
                    place,
                    "cannot mix legacy `export(...)` with a returned `interface(...)`: declare \
                     every port inside `interface(ports = [...])`",
                ));
            }
            for place in &recorder.pins_at_calls {
                errors.push(Diagnostic::at(
                    place,
                    "cannot mix legacy `pins_at(...)` with a returned `interface(...)`: use \
                     `line_at(...)` in `interface(guarantees = [...])` instead",
                ));
            }

            // 2. Reject any other constructed `interface(...)` that wasn't returned.
            for (id, other) in recorder.interfaces.iter().enumerate() {
                if id != returned_id {
                    errors.push(Diagnostic::at(
                        &other.place,
                        "unused `interface(...)` declaration: only one interface may be returned \
                         from `layout()`",
                    ));
                }
            }

            // 3. Enforce exact single-use on EVERY tracked declaration.
            for decl in &recorder.interface_decls {
                if decl.is_inactive() {
                    continue;
                }
                if decl.consumers.is_empty() {
                    let hint = match &decl.kind {
                        TrackedDeclKind::Abut { .. } => {
                            "include it in the returned `interface(guarantees = [...])` instead of \
                             calling it as a standalone statement"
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
                            "duplicate use of `{}` declaration (constructed at line {}, first \
                             consumed at line {first}, consumed again at line {second}): each \
                             declaration must be consumed exactly once",
                            decl.word(),
                            line_number(inputs, &decl.place)
                        ),
                    ));
                }
            }

            if !errors.is_empty() {
                return errors;
            }

            // 4. Validate ports (including `forward` / `forward_group`) against
            //    module/subcell ports, static policies, private subcell rules,
            //    landmarks (unknown/cycles), guarantees, and local `line_at`.
            let is_subcell = inputs.part().is_some();
            let active_ports: BTreeSet<&str> = match inputs.part() {
                Some(part) => part.ports.iter().map(String::as_str).collect(),
                None => inputs
                    .module()
                    .ports
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect(),
            };
            type PortSiteDecl = (String, Vec<ScriptAccessLeaf>, Place);
            enum ResolvedPortEntry {
                Explicit {
                    name: String,
                    named_sites: bool,
                    sites: Vec<PortSiteDecl>,
                    optional_sites: Vec<String>,
                    place: Place,
                },
                Forward {
                    name: String,
                    instance: String,
                    child_port: String,
                    from_group: Option<String>,
                    place: Place,
                },
            }
            impl ResolvedPortEntry {
                fn name(&self) -> &str {
                    match self {
                        ResolvedPortEntry::Explicit { name, .. }
                        | ResolvedPortEntry::Forward { name, .. } => name,
                    }
                }
                fn place(&self) -> &Place {
                    match self {
                        ResolvedPortEntry::Explicit { place, .. }
                        | ResolvedPortEntry::Forward { place, .. } => place,
                    }
                }
                fn source_desc(&self) -> String {
                    match self {
                        ResolvedPortEntry::Explicit { name, .. } => format!("port({name:?}, ...)"),
                        ResolvedPortEntry::Forward {
                            instance,
                            child_port,
                            from_group: None,
                            ..
                        } => format!("forward(\"{instance}.{child_port}\")"),
                        ResolvedPortEntry::Forward {
                            instance,
                            child_port,
                            from_group: Some(group),
                            ..
                        } => format!(
                            "`{instance}.{child_port}` from forward_group({instance:?}, {group:?})"
                        ),
                    }
                }
            }
            let direct_instances = match &inputs.module().body {
                Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
                _ => &[],
            };
            let mut port_entries: Vec<ResolvedPortEntry> = Vec::new();
            for &decl_id in &iface.ports {
                let decl = &recorder.interface_decls[decl_id];
                match &decl.kind {
                    TrackedDeclKind::Port {
                        name,
                        named_sites,
                        sites,
                        optional_sites,
                    } => {
                        port_entries.push(ResolvedPortEntry::Explicit {
                            name: name.clone(),
                            named_sites: *named_sites,
                            sites: sites.clone(),
                            optional_sites: optional_sites.clone(),
                            place: decl.place.clone(),
                        });
                    }
                    TrackedDeclKind::Forward {
                        instance,
                        child_port,
                    } => {
                        let Some(inst) = direct_instances.iter().find(|i| i.name == *instance)
                        else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")` names unknown direct \
                                     schematic instance {instance:?} of module {:?}",
                                    inputs.module().name
                                ),
                            ));
                            continue;
                        };
                        let Some(conn) = inst.connections.iter().find(|c| c.port == *child_port)
                        else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")` names unknown or \
                                     unconnected port {child_port:?} on instance {instance:?}"
                                ),
                            ));
                            continue;
                        };
                        if conn.net.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")`: `{instance}.{child_port}` \
                                     is unconnected"
                                ),
                            ));
                            continue;
                        }
                        port_entries.push(ResolvedPortEntry::Forward {
                            name: conn.net.clone(),
                            instance: instance.clone(),
                            child_port: child_port.clone(),
                            from_group: None,
                            place: decl.place.clone(),
                        });
                    }
                    TrackedDeclKind::ForwardGroup {
                        instance,
                        group,
                        without,
                    } => match circuit::port_groups::instance_port_group(
                        inputs.package(),
                        inputs.module(),
                        instance,
                        group,
                    ) {
                        Err(err) => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!("`forward_group({instance:?}, {group:?})`: {err}"),
                            ));
                        }
                        Ok(members) => {
                            let member_names: BTreeSet<&str> =
                                members.iter().map(|m| m.port.name.as_str()).collect();
                            let mut without_ok = true;
                            for excluded in without {
                                if !member_names.contains(excluded.as_str()) {
                                    let avail: Vec<String> = members
                                        .iter()
                                        .map(|m| format!("{:?}", m.port.name))
                                        .collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`forward_group({instance:?}, {group:?})` `without` \
                                             names unknown port {excluded:?} (group {group:?} \
                                             ports: {})",
                                            avail.join(", ")
                                        ),
                                    ));
                                    without_ok = false;
                                }
                            }
                            if !without_ok {
                                continue;
                            }
                            let without_set: BTreeSet<&str> =
                                without.iter().map(String::as_str).collect();
                            for member in members {
                                let port_name = member.port.name.as_str();
                                if without_set.contains(port_name) {
                                    continue;
                                }
                                let Some(net) = member.net else {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`forward_group({instance:?}, {group:?})` member \
                                             `{instance}.{port_name}` is open/unconnected; exclude \
                                             it with `without = [{port_name:?}]`"
                                        ),
                                    ));
                                    continue;
                                };
                                port_entries.push(ResolvedPortEntry::Forward {
                                    name: net.to_string(),
                                    instance: instance.clone(),
                                    child_port: port_name.to_string(),
                                    from_group: Some(group.clone()),
                                    place: decl.place.clone(),
                                });
                            }
                        }
                    },
                    _ => {}
                }
            }

            let mut seen_ports: BTreeMap<String, (String, Place, bool)> = BTreeMap::new();
            for entry in &port_entries {
                let name = entry.name();
                let desc = entry.source_desc();
                let is_forward = matches!(entry, ResolvedPortEntry::Forward { .. });
                if let Some((first_desc, first_place, _)) = seen_ports.get(name) {
                    errors.push(Diagnostic::at(
                        entry.place(),
                        format!(
                            "destination port {name:?} is declared twice in `interface`: both \
                             {first_desc} (line {}) and {desc} target {name:?}",
                            line_number(inputs, first_place)
                        ),
                    ));
                } else {
                    seen_ports.insert(
                        name.to_string(),
                        (desc.clone(), entry.place().clone(), is_forward),
                    );
                }
                if !active_ports.contains(name) {
                    let without_hint = match entry {
                        ResolvedPortEntry::Forward {
                            child_port,
                            from_group: Some(_),
                            ..
                        } => format!(" (exclude it with `without = [{child_port:?}]`)"),
                        _ => String::new(),
                    };
                    let msg = if is_subcell {
                        format!(
                            "{desc} targets net {name:?}, which does not cross this private \
                             subcell's cut{without_hint}"
                        )
                    } else {
                        format!(
                            "{desc} targets internal net {name:?}, which is not a port of module \
                             {:?}{without_hint}",
                            inputs.module().name
                        )
                    };
                    errors.push(Diagnostic::at(entry.place(), msg));
                }
            }
            if inputs.check_ports_pinned() || is_subcell {
                for &p in &active_ports {
                    if !seen_ports.contains_key(p) {
                        let msg = if is_subcell {
                            format!(
                                "crossing net {p:?} of this private subcell has no active \
                                 `port(...)` or `forward(...)` declaration in the returned \
                                 `interface`"
                            )
                        } else {
                            format!(
                                "port {p:?} of module {:?} has no `port(...)` or `forward(...)` \
                                 declaration in the returned `interface`",
                                inputs.module().name
                            )
                        };
                        errors.push(Diagnostic::at(&iface.place, msg));
                    }
                }
            }

            // Private subcells cannot author `requires_from_parent`.
            if is_subcell {
                for &decl_id in &iface.requires_from_parent {
                    let decl = &recorder.interface_decls[decl_id];
                    errors.push(Diagnostic::at(
                        &decl.place,
                        "private subcell `interface` cannot declare `requires_from_parent`: only \
                         blocks author `requires_from_parent`",
                    ));
                }
            }

            // Validate `connect(...)` policies (blocks only) and private `optional_sites`.
            let mut connects_by_port: BTreeMap<String, Vec<(ScriptConnectKind, Place)>> =
                BTreeMap::new();
            if !is_subcell {
                for &decl_id in &iface.requires_from_parent {
                    let decl = &recorder.interface_decls[decl_id];
                    let TrackedDeclKind::Connect { port, kind } = &decl.kind else {
                        continue;
                    };
                    match seen_ports.get(port) {
                        None => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`connect` names port {port:?}, which is not declared in \
                                     `interface`"
                                ),
                            ));
                            continue;
                        }
                        Some((src_desc, _, true)) => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`connect({port:?}, ...)` cannot attach a local requirement \
                                     to forwarded port {port:?} ({src_desc}): whole-pin forwards \
                                     inherit the child's connection requirements unchanged"
                                ),
                            ));
                            continue;
                        }
                        Some((_, _, false)) => {}
                    }
                    connects_by_port
                        .entry(port.clone())
                        .or_default()
                        .push((kind.clone(), decl.place.clone()));
                }
            }
            for entry in &port_entries {
                let ResolvedPortEntry::Explicit {
                    name: port_name,
                    named_sites,
                    sites,
                    optional_sites,
                    place: port_place,
                } = entry
                else {
                    continue;
                };
                let site_keys: Vec<String> = sites.iter().map(|(k, ..)| k.clone()).collect();
                if is_subcell {
                    if *named_sites {
                        for (_, msg) in physical_interface::check_private_port_optional_sites(
                            port_name,
                            0usize,
                            &site_keys,
                            optional_sites,
                        ) {
                            errors.push(Diagnostic::at(port_place, msg));
                        }
                    }
                    continue;
                }
                let connects_raw = connects_by_port.get(port_name).cloned().unwrap_or_default();
                let connects: Vec<physical_interface::AuthoredConnect<usize>> = connects_raw
                    .iter()
                    .enumerate()
                    .map(|(idx, (k, pl))| physical_interface::AuthoredConnect {
                        kind: match k {
                            ScriptConnectKind::AllOf(s) => {
                                physical_interface::AuthoredConnectKind::AllOf(s.clone())
                            }
                            ScriptConnectKind::AnyOf(s) => {
                                physical_interface::AuthoredConnectKind::AnyOf(s.clone())
                            }
                            ScriptConnectKind::AllSites => {
                                physical_interface::AuthoredConnectKind::AllSites
                            }
                        },
                        display: k.display_call(port_name),
                        location: format!("line {}", line_number(inputs, pl)),
                        source: idx + 1,
                    })
                    .collect();
                let input = physical_interface::AuthoredPortPolicyInput {
                    port: port_name,
                    port_source: 0usize,
                    named_sites: if *named_sites {
                        Some((site_keys.as_slice(), optional_sites.as_slice()))
                    } else {
                        None
                    },
                    connects: &connects,
                };
                for (src_idx, msg) in physical_interface::check_authored_port_policy(&input) {
                    let place = if src_idx == 0 {
                        port_place
                    } else {
                        &connects_raw[src_idx - 1].1
                    };
                    errors.push(Diagnostic::at(place, msg));
                }
            }

            // Validate landmark cycles.
            let lm_map: BTreeMap<&str, (&ScriptLine, &Place)> = iface
                .landmarks
                .iter()
                .map(|(n, l, p)| (n.as_str(), (l, p)))
                .collect();
            let mut visited: BTreeSet<&str> = BTreeSet::new();
            for (name, _, place) in &iface.landmarks {
                if visited.contains(name.as_str()) {
                    continue;
                }
                let mut chain: Vec<&str> = Vec::new();
                let mut cur = name.as_str();
                loop {
                    if let Some(pos) = chain.iter().position(|&c| c == cur) {
                        let mut cyc = chain[pos..].to_vec();
                        cyc.push(cur);
                        errors.push(Diagnostic::at(
                            place,
                            format!("cyclic landmark definition: {}", cyc.join(" -> ")),
                        ));
                        break;
                    }
                    if visited.contains(cur) {
                        break;
                    }
                    chain.push(cur);
                    if let Some((ScriptLine::Landmark { name: next, .. }, _)) = lm_map.get(cur) {
                        cur = next.as_str();
                        continue;
                    }
                    break;
                }
                for n in chain {
                    visited.insert(n);
                }
            }

            if !errors.is_empty() {
                return errors;
            }

            // 5. Build `AuthoredInterface`, `Expanded.bound_lines`, and `Graph.exports`.
            let run_members = crate::landings::straight_run_members(inputs, recorder);
            let mut authored = AuthoredInterface {
                explicit_interface: true,
                start: bound_u32(iface.place.call.start),
                end: bound_u32(iface.place.call.end),
                ..Default::default()
            };

            for entry in &port_entries {
                match entry {
                    ResolvedPortEntry::Explicit {
                        name: port_name,
                        named_sites,
                        sites,
                        optional_sites,
                        place: port_place,
                    } => {
                        let opt_set: BTreeSet<&str> =
                            optional_sites.iter().map(String::as_str).collect();
                        let mut tracker = PortExportTracker::default();
                        let mut authored_sites = Vec::with_capacity(sites.len());
                        for (key, leaves, site_place) in sites {
                            let mut proto_leaves = Vec::with_capacity(leaves.len());
                            for leaf in leaves {
                                if let Some(pl) = resolve_access_leaf(
                                    inputs,
                                    port_name,
                                    leaf,
                                    recorder,
                                    &run_members,
                                    &mut tracker,
                                    &mut errors,
                                ) {
                                    proto_leaves.push(pl);
                                }
                            }
                            authored_sites.push(AuthoredSite {
                                key: key.clone(),
                                optional_site: opt_set.contains(key.as_str()),
                                leaves: proto_leaves,
                                start: bound_u32(site_place.call.start),
                                end: bound_u32(site_place.call.end),
                                ..Default::default()
                            });
                        }
                        recorder
                            .exports
                            .push((port_name.clone(), port_place.clone()));
                        authored.ports.push(AuthoredPort {
                            name: port_name.clone(),
                            named_sites: *named_sites,
                            sites: authored_sites,
                            start: bound_u32(port_place.call.start),
                            end: bound_u32(port_place.call.end),
                            ..Default::default()
                        });
                    }
                    ResolvedPortEntry::Forward {
                        name: port_name,
                        instance,
                        child_port,
                        from_group,
                        place: port_place,
                    } => {
                        if let Some(ap) = resolve_whole_forward(
                            inputs,
                            recorder,
                            port_name,
                            instance,
                            child_port,
                            from_group.as_deref(),
                            &entry.source_desc(),
                            port_place,
                            &mut errors,
                        ) {
                            recorder
                                .exports
                                .push((port_name.clone(), port_place.clone()));
                            authored.ports.push(ap);
                        }
                    }
                }
            }

            for (name, line, place) in &iface.landmarks {
                if let Some((al, _)) = resolve_script_line(
                    inputs,
                    recorder,
                    &run_members,
                    &iface.landmarks,
                    line,
                    false,
                    &mut errors,
                ) {
                    authored.landmarks.push(AuthoredLandmark {
                        name: name.clone(),
                        line: MessageField::some(al),
                        start: bound_u32(place.call.start),
                        end: bound_u32(place.call.end),
                        ..Default::default()
                    });
                }
            }

            let mut bound_lines = Vec::new();
            let mut guaranteed_landmarks: BTreeMap<String, Place> = BTreeMap::new();
            let mut seen_abut: BTreeMap<String, Place> = BTreeMap::new();
            let mut seen_continuables: BTreeMap<(String, String), Place> = BTreeMap::new();
            let mut seen_reaches: BTreeMap<(String, String, String), (Place, String)> =
                BTreeMap::new();
            for &decl_id in &iface.guarantees {
                let decl = recorder.interface_decls[decl_id].clone();
                if decl.is_inactive() {
                    continue;
                }
                match decl.kind {
                    TrackedDeclKind::Abut { edges } => {
                        for edge in edges {
                            if let Some(first) = seen_abut.get(&edge) {
                                errors.push(Diagnostic::at(
                                    &decl.place,
                                    format!(
                                        "`abut` names edge {edge:?} more than once in `guarantees` \
                                         (first at line {})",
                                        line_number(inputs, first)
                                    ),
                                ));
                            } else {
                                seen_abut.insert(edge.clone(), decl.place.clone());
                                authored.abut_edges.push(edge.clone());
                                if !recorder.abut.contains(&edge) {
                                    recorder.abut.push(edge);
                                }
                            }
                        }
                    }
                    TrackedDeclKind::LineAt {
                        line,
                        coord,
                        value: Some(at_nm),
                        active: true,
                    } => {
                        let lm_name = match line.as_ref() {
                            ScriptLine::Landmark { name, .. } => name.clone(),
                            _ => String::new(),
                        };
                        if let Some(first) = guaranteed_landmarks.get(&lm_name) {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`guarantees` sets `line_at` on landmark {lm_name:?} more than \
                                     once (first at line {})",
                                    line_number(inputs, first)
                                ),
                            ));
                            continue;
                        }
                        guaranteed_landmarks.insert(lm_name.clone(), decl.place.clone());
                        if let Some((la, bl)) = resolve_line_at(
                            inputs,
                            recorder,
                            &run_members,
                            &iface.landmarks,
                            &line,
                            coord,
                            at_nm,
                            true,
                            lm_name,
                            &decl.place,
                            &mut errors,
                        ) {
                            authored.line_positions.push(la);
                            if let Some(b) = bl {
                                bound_lines.push(b);
                            }
                        }
                    }
                    TrackedDeclKind::LineAt { .. } => {}
                    TrackedDeclKind::Continuable {
                        port,
                        site,
                        along,
                        to,
                        active: true,
                    } => {
                        let Some(ap) = authored.ports.iter().find(|p| p.name == port) else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`continuable` references unknown or inactive port {port:?}"
                                ),
                            ));
                            continue;
                        };
                        let resolved_site = match &site {
                            Some(req) => {
                                if !ap.named_sites {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} specifies `site = \
                                             {req:?}`, but port {port:?} has a single unnamed \
                                             site: omit `site`"
                                        ),
                                    ));
                                    continue;
                                }
                                if !ap.sites.iter().any(|s| s.key == *req) {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} references unknown \
                                             site {req:?} (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    ));
                                    continue;
                                }
                                req.clone()
                            }
                            None => {
                                if ap.sites.len() == 1 {
                                    ap.sites[0].key.clone()
                                } else if ap.sites.is_empty() {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} has no active site \
                                             to bind"
                                        ),
                                    ));
                                    continue;
                                } else {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on multi-site port {port:?} requires \
                                             `site = ...` (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    ));
                                    continue;
                                }
                            }
                        };
                        if let Some(first) =
                            seen_continuables.get(&(port.clone(), resolved_site.clone()))
                        {
                            let site_desc = if resolved_site.is_empty() {
                                String::new()
                            } else {
                                format!(" site {resolved_site:?}")
                            };
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "duplicate active `continuable` guarantee on port \
                                     {port:?}{site_desc} (first at line {}): one site offers at \
                                     most one continuable conductor",
                                    line_number(inputs, first)
                                ),
                            ));
                            continue;
                        }
                        seen_continuables
                            .insert((port.clone(), resolved_site.clone()), decl.place.clone());
                        let along_leaf = if let Some(leaf) = along {
                            let mut noop = PortExportTracker {
                                suppress_exports: true,
                                ..Default::default()
                            };
                            let Some(resolved) = resolve_access_leaf(
                                inputs,
                                &port,
                                &leaf,
                                recorder,
                                &run_members,
                                &mut noop,
                                &mut errors,
                            ) else {
                                continue;
                            };
                            MessageField::some(resolved)
                        } else {
                            MessageField::none()
                        };
                        let label = if resolved_site.is_empty() {
                            format!("continuable({port:?})")
                        } else {
                            format!("continuable({port:?}, site = {resolved_site:?})")
                        };
                        authored.continuables.push(AuthoredContinuable {
                            port,
                            site_key: resolved_site,
                            site_explicit: site.is_some(),
                            to_edge: to.unwrap_or_default(),
                            along: along_leaf,
                            label,
                            start: bound_u32(decl.place.call.start),
                            end: bound_u32(decl.place.call.end),
                            ..Default::default()
                        });
                    }
                    TrackedDeclKind::Reaches {
                        port,
                        to,
                        site,
                        along,
                        active: true,
                    } => {
                        emit_authored_reaches(
                            inputs,
                            recorder,
                            &run_members,
                            &mut authored,
                            &mut seen_reaches,
                            port,
                            to,
                            site,
                            along,
                            None,
                            &decl.place,
                            &mut errors,
                        );
                    }
                    TrackedDeclKind::ReachesGroup {
                        group,
                        to,
                        active: true,
                    } => {
                        if is_subcell {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`reaches_group({group:?})` cannot be used in a private \
                                     subcell: private subcells have no local schematic port \
                                     groups; declare `reaches(...)` individually instead"
                                ),
                            ));
                            continue;
                        }
                        let members =
                            match circuit::port_groups::lookup(&inputs.module().ports, &group) {
                                Ok(members) => members,
                                Err(err) => {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!("`reaches_group({group:?})`: {err}"),
                                    ));
                                    continue;
                                }
                            };
                        for member in members {
                            emit_authored_reaches(
                                inputs,
                                recorder,
                                &run_members,
                                &mut authored,
                                &mut seen_reaches,
                                member.name.clone(),
                                to.clone(),
                                None,
                                None,
                                Some(group.clone()),
                                &decl.place,
                                &mut errors,
                            );
                        }
                    }
                    _ => {}
                }
            }

            let local_stmts = recorder.local_line_statements.clone();
            for (decl_id, _) in local_stmts {
                let decl = recorder.interface_decls[decl_id].clone();
                if let TrackedDeclKind::LineAt {
                    line,
                    coord,
                    value: Some(at_nm),
                    active: true,
                } = decl.kind
                    && let Some((la, bl)) = resolve_line_at(
                        inputs,
                        recorder,
                        &run_members,
                        &iface.landmarks,
                        &line,
                        coord,
                        at_nm,
                        false,
                        String::new(),
                        &decl.place,
                        &mut errors,
                    )
                {
                    authored.line_positions.push(la);
                    if let Some(b) = bl {
                        bound_lines.push(b);
                    }
                }
            }

            for &decl_id in &iface.requires_from_parent {
                let decl = &recorder.interface_decls[decl_id];
                if let TrackedDeclKind::Connect { port, kind } = &decl.kind {
                    let proto_kind = match kind {
                        ScriptConnectKind::AllOf(keys) => {
                            authored_connect::Kind::AllOf(Box::new(AuthoredSiteKeys {
                                keys: keys.clone(),
                                ..Default::default()
                            }))
                        }
                        ScriptConnectKind::AnyOf(keys) => {
                            authored_connect::Kind::AnyOf(Box::new(AuthoredSiteKeys {
                                keys: keys.clone(),
                                ..Default::default()
                            }))
                        }
                        ScriptConnectKind::AllSites => authored_connect::Kind::AllSites(true),
                    };
                    authored.connects.push(AuthoredConnect {
                        port: port.clone(),
                        kind: Some(proto_kind),
                        start: bound_u32(decl.place.call.start),
                        end: bound_u32(decl.place.call.end),
                        ..Default::default()
                    });
                }
            }

            recorder.authored_interface = Some(authored);
            recorder.bound_lines.extend(bound_lines);
            errors
        }
    }
}

fn segment_orientation(thing: &Thing) -> ProtoAxis {
    match &thing.kind {
        ThingKind::Segment(seg) => match seg.way {
            Way::Left | Way::Right => ProtoAxis::AXIS_HORIZONTAL,
            Way::Up | Way::Down => ProtoAxis::AXIS_VERTICAL,
        },
        _ => ProtoAxis::AXIS_UNSPECIFIED,
    }
}

/// Unpacks `to = ...` on `reaches(...)` or `reaches_group(...)`: accepts a
/// single outline edge string or a non-empty list/tuple of distinct outline
/// edge strings along one axis (`"left"`/`"right"` or `"top"`/`"bottom"`).
fn unpack_to_edges<'v>(
    call: &Call<'_, '_>,
    word: &str,
    val: Value<'v>,
) -> starlark::Result<Vec<String>> {
    let items: Vec<Value<'v>> = if val.unpack_str().is_some() {
        vec![val]
    } else if let Some(list) = ListRef::from_value(val) {
        list.content().to_vec()
    } else if let Some(tuple) = TupleRef::from_value(val) {
        tuple.content().to_vec()
    } else {
        return Err(call.fail(format!(
            "`{word}` `to` is {}: expected an outline edge (\"left\", \"right\", \"top\", or \
             \"bottom\") or a list/tuple of edges",
            described(val)
        )));
    };
    if items.is_empty() {
        return Err(call.fail(format!(
            "`{word}` `to` must name at least one outline edge: \"left\", \"right\", \"top\", or \
             \"bottom\""
        )));
    }
    let mut edges = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let arg_name = if items.len() == 1 {
            "to".to_string()
        } else {
            format!("to[{idx}]")
        };
        let edge = str_of(
            call,
            &arg_name,
            *item,
            "an outline edge, \"left\", \"right\", \"top\", or \"bottom\"",
        )?;
        if !matches!(edge, "left" | "right" | "top" | "bottom") {
            return Err(call.fail(format!(
                "`{word}` `{arg_name}` is {edge:?}: expected \"left\", \"right\", \"top\", or \
                 \"bottom\""
            )));
        }
        if edges.iter().any(|e: &String| e == edge) {
            return Err(call.fail(format!("`{word}` `to` names edge {edge:?} more than once")));
        }
        edges.push(edge.to_string());
    }
    let has_h = edges.iter().any(|e| matches!(e.as_str(), "left" | "right"));
    let has_v = edges.iter().any(|e| matches!(e.as_str(), "top" | "bottom"));
    if has_h && has_v {
        let listed: Vec<String> = edges.iter().map(|e| format!("{e:?}")).collect();
        return Err(call.fail(format!(
            "`{word}` `to = [{}]` mixes horizontal and vertical outline edges: one site's \
             designated strip can only run normal to opposite sides along a single axis",
            listed.join(", ")
        )));
    }
    Ok(edges)
}

#[allow(clippy::too_many_arguments)]
fn emit_authored_reaches(
    inputs: &Inputs,
    recorder: &mut Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    authored: &mut AuthoredInterface,
    seen_reaches: &mut BTreeMap<(String, String, String), (Place, String)>,
    port: String,
    to: Vec<String>,
    site: Option<String>,
    along: Option<ScriptAccessLeaf>,
    from_group: Option<String>,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) {
    let decl_label = match (from_group.as_deref(), site.as_deref()) {
        (Some(group), _) => format!("reaches_group({group:?}) (member {port:?})"),
        (None, Some(k)) => format!("reaches({port:?}, site = {k:?})"),
        (None, None) => format!("reaches({port:?})"),
    };
    let Some(ap) = authored.ports.iter().find(|p| p.name == port) else {
        errors.push(Diagnostic::at(
            place,
            format!("`{decl_label}` references unknown or inactive port {port:?}"),
        ));
        return;
    };
    let resolved_site = match &site {
        Some(req) => {
            if !ap.named_sites {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`{decl_label}` specifies `site = {req:?}`, but port {port:?} has a \
                         single unnamed site: omit `site`"
                    ),
                ));
                return;
            }
            if !ap.sites.iter().any(|s| s.key == *req) {
                let keys: Vec<String> = ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`{decl_label}` references unknown site {req:?} (available sites: {})",
                        keys.join(", ")
                    ),
                ));
                return;
            }
            req.clone()
        }
        None => {
            if ap.sites.len() == 1 {
                ap.sites[0].key.clone()
            } else if ap.sites.is_empty() {
                errors.push(Diagnostic::at(
                    place,
                    format!("`{decl_label}` on port {port:?} has no active site to bind"),
                ));
                return;
            } else {
                let keys: Vec<String> = ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                if let Some(group) = from_group.as_deref() {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`reaches_group({group:?})` member {port:?} has {} sites ({}): \
                             `reaches_group` requires exactly one site on each member port; \
                             declare individual `reaches({port:?}, site = ..., to = ...)` \
                             guarantees instead",
                            ap.sites.len(),
                            keys.join(", ")
                        ),
                    ));
                } else {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`{decl_label}` on multi-site port {port:?} requires `site = ...` \
                             (available sites: {})",
                            keys.join(", ")
                        ),
                    ));
                }
                return;
            }
        }
    };
    let label = match (from_group.as_deref(), resolved_site.is_empty()) {
        (Some(group), _) => format!("reaches_group({group:?}) (member {port:?})"),
        (None, true) => format!("reaches({port:?})"),
        (None, false) => format!("reaches({port:?}, site = {resolved_site:?})"),
    };
    let mut dup = false;
    for edge in &to {
        if let Some((first_place, first_label)) =
            seen_reaches.get(&(port.clone(), resolved_site.clone(), edge.clone()))
        {
            let site_desc = if resolved_site.is_empty() {
                String::new()
            } else {
                format!(" site {resolved_site:?}")
            };
            errors.push(Diagnostic::at(
                place,
                format!(
                    "duplicate explicit mating offer on port {port:?}{site_desc} side {edge:?}: \
                     `{label}` conflicts with earlier `{first_label}` (at line {})",
                    line_number(inputs, first_place)
                ),
            ));
            dup = true;
        } else {
            seen_reaches.insert(
                (port.clone(), resolved_site.clone(), edge.clone()),
                (place.clone(), label.clone()),
            );
        }
    }
    if dup {
        return;
    }
    let along_leaf = if let Some(leaf) = along {
        let mut noop = PortExportTracker {
            suppress_exports: true,
            ..Default::default()
        };
        let Some(resolved) = resolve_access_leaf(
            inputs,
            &port,
            &leaf,
            recorder,
            run_members,
            &mut noop,
            errors,
        ) else {
            return;
        };
        MessageField::some(resolved)
    } else {
        MessageField::none()
    };
    authored.reaches.push(AuthoredReaches {
        port,
        site_key: resolved_site,
        site_explicit: site.is_some(),
        to_edges: to,
        along: along_leaf,
        label,
        from_group: from_group.unwrap_or_default(),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    });
}

/// Tracks physical sources already exported for one port so repeated or
/// overlapping `union(...)` operands and sites are rejected instead of
/// emitting duplicate `Graph.exports` polygons.
#[derive(Default)]
struct PortExportTracker {
    segments: BTreeMap<String, String>,
    rails: BTreeMap<String, String>,
    pin_nodes: BTreeMap<String, String>,
    pin_sources: BTreeMap<String, String>,
    child_sites: BTreeMap<String, String>,
    /// When true, resolve access leaves without claiming export uniqueness or
    /// emitting `Graph.exports` / synthetic rail pins (used for `continuable`
    /// `along` references).
    suppress_exports: bool,
}

impl PortExportTracker {
    fn claim_segments(
        &mut self,
        port_name: &str,
        desc: &str,
        segs: &[String],
        place: &Place,
        errors: &mut Vec<Diagnostic>,
    ) -> bool {
        if self.suppress_exports {
            return true;
        }
        for seg in segs {
            if let Some(first) = self.segments.get(seg) {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "port {port_name:?} exports segment `{seg}` more than once ({desc} \
                         overlaps earlier {first})"
                    ),
                ));
                return false;
            }
        }
        for seg in segs {
            self.segments.insert(seg.clone(), desc.to_string());
        }
        true
    }
}

fn resolve_pin_set_single_site(
    inputs: &Inputs,
    recorder: &Recorder,
    set: &Pins,
    expected_net: Option<&str>,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<PlacedSiteValue> {
    if let Some(port_name) = expected_net
        && set.net != port_name
    {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`contact_set({:?}, {:?}, ...)` is on net {:?}, not port {port_name:?}",
                set.row, set.net, set.net
            ),
        ));
        return None;
    }
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`contact_set({:?}, {:?}, ...)` requires `place_rows` to have been called",
                set.row, set.net
            ),
        ));
        return None;
    };
    let resolved = match crate::rows::resolve_pin_set_contacts(
        &placed.rows,
        &recorder.rows,
        inputs.module(),
        set,
    ) {
        Ok(v) => v,
        Err(msg) => {
            errors.push(Diagnostic::at(place, msg));
            return None;
        }
    };
    let Some((row, contacts)) = resolved else {
        errors.push(Diagnostic::at(
            place,
            format!("`contact_set`: row {:?} was not placed", set.row),
        ));
        return None;
    };
    match contacts.as_slice() {
        [only] => Some(site_value_from_contact(row, only)),
        [] => {
            let mut avail: Vec<String> = row
                .contacts
                .iter()
                .filter(|c| c.shape.as_option().is_some_and(|s| s.net == set.net))
                .map(|c| {
                    if c.site_key.is_empty() {
                        c.name.clone()
                    } else {
                        format!("{:?}", c.site_key)
                    }
                })
                .collect();
            avail.sort();
            avail.dedup();
            let avail_hint = if avail.is_empty() {
                String::new()
            } else {
                format!(" (available sites on {:?}: {})", set.net, avail.join(", "))
            };
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`contact_set({:?}, {:?}, ...)` matched 0 sites (must select exactly one \
                     site){avail_hint}",
                    set.row, set.net
                ),
            ));
            None
        }
        many => {
            let descs: Vec<String> = many
                .iter()
                .map(|c| {
                    if c.site_key.is_empty() {
                        c.name.clone()
                    } else {
                        format!("{:?}", c.site_key)
                    }
                })
                .collect();
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`contact_set({:?}, {:?}, ...)` matched {} sites ({}): narrow it to a single \
                     site with `only_sites = [...]`, `without_sites = [...]`, or `only = [...]`",
                    set.row,
                    set.net,
                    many.len(),
                    descs.join(", ")
                ),
            ));
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_whole_forward(
    inputs: &Inputs,
    recorder: &Recorder,
    dest_net: &str,
    instance: &str,
    child_port: &str,
    from_group: Option<&str>,
    source_desc: &str,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredPort> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            format!("{source_desc} requires `place_rows` to have been called"),
        ));
        return None;
    };
    // 1. Immediate direct schematic instance placement.
    let direct_matches: Vec<(&Row, &placed_rust_proto::ledare::rows::PlacedInstance)> = placed
        .rows
        .rows
        .iter()
        .filter_map(|row| {
            row.placed_instances
                .iter()
                .find(|pi| !pi.is_subcell && pi.instance == instance)
                .map(|pi| (row, pi))
        })
        .collect();
    if direct_matches.len() > 1 {
        errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc} names instance {instance:?}, which appears in more than one placed \
                 row"
            ),
        ));
        return None;
    }
    let (placed_row, placed_inst, placed_port_name, port_meta) =
        if let [(row, pi)] = direct_matches.as_slice() {
            if !pi.checked {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{source_desc} requires a checked physical interface on child instance \
                     {instance:?}"
                    ),
                ));
                return None;
            }
            let Some(port_meta) = pi.ports.iter().find(|p| p.name == child_port) else {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{source_desc}: placed instance {instance:?} has no port {child_port:?} in \
                     its checked interface"
                    ),
                ));
                return None;
            };
            if port_meta.parent_net != dest_net {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc}: placed `{instance}.{child_port}` connects to {:?}, expected \
                     {dest_net:?}",
                    port_meta.parent_net
                ),
            ));
                return None;
            }
            (*row, pi.instance.as_str(), child_port, port_meta)
        } else if let Some((sub_row, sub_name)) =
            intervening_subcell_for_instance(inputs, recorder, instance)
        {
            // 2. Multi-level whole-forward chain across an intervening private subcell.
            let Some((row, pi)) = placed.rows.rows.iter().find_map(|row| {
                if row.name != sub_row {
                    return None;
                }
                row.placed_instances
                    .iter()
                    .find(|pi| pi.is_subcell && pi.instance == sub_name)
                    .map(|pi| (row, pi))
            }) else {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not \
                     declare an explicit `interface(...)` that whole-forwards \
                     `{instance}.{child_port}`"
                ),
            ));
                return None;
            };
            if !pi.checked {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not \
                     declare an explicit `interface(...)` that whole-forwards \
                     `{instance}.{child_port}`"
                ),
            ));
                return None;
            }
            let Some(port_meta) = pi.ports.iter().find(|p| p.name == dest_net) else {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not expose \
                     crossing net {dest_net:?}"
                ),
            ));
                return None;
            };
            match port_meta.whole_forward.as_option() {
                Some(wf) if wf.instance == instance && wf.child_port == child_port => {
                    (row, pi.instance.as_str(), dest_net, port_meta)
                }
                Some(wf) => {
                    let other = format!("`{}.{}`", wf.instance, wf.child_port);
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` \
                         whole-forwards {dest_net:?} from {other}, not `{instance}.{child_port}`"
                        ),
                    ));
                    return None;
                }
                None => {
                    let site_keys: Vec<String> = port_meta
                        .contacts
                        .iter()
                        .filter_map(|cn| row.contacts.iter().find(|c| c.name == *cn))
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| format!("{:?}", c.site_key))
                        .collect();
                    let keys_desc = if site_keys.is_empty() {
                        "<single unnamed site>".to_string()
                    } else {
                        site_keys.join(", ")
                    };
                    let suggest = if let Some(group) = from_group {
                        format!(
                            "exclude rewritten member `{instance}.{child_port}` with \
                         `forward_group({instance:?}, {group:?}, without = [{child_port:?}])` and \
                         declare `port({dest_net:?}, contact_set({sub_row:?}, {dest_net:?}, ...))`"
                        )
                    } else {
                        format!(
                            "use `port({dest_net:?}, contact_set({sub_row:?}, {dest_net:?}, ...))` \
                         (or `placed.instance(...).port({dest_net:?}).site(...)`) instead"
                        )
                    };
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` \
                         declares an explicit `port({dest_net:?}, ...)` (site keys: {keys_desc}), \
                         which breaks the whole-forward chain; {suggest}"
                        ),
                    ));
                    return None;
                }
            }
        } else {
            errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc} names instance {instance:?}, which is not placed in any active row \
                 of cells or private subcell"
            ),
        ));
            return None;
        };

    let mut authored_sites = Vec::with_capacity(port_meta.contacts.len());
    for cname in &port_meta.contacts {
        let Some(c) = placed_row.contacts.iter().find(|c| c.name == *cname) else {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc}: contact `{cname}` for `{placed_inst}.{placed_port_name}` was \
                     not found on row `{}`",
                    placed_row.name
                ),
            ));
            return None;
        };
        let key = if port_meta.single_unnamed_site {
            String::new()
        } else {
            c.site_key.clone()
        };
        authored_sites.push(AuthoredSite {
            key,
            optional_site: c.optional_site,
            leaves: vec![AuthoredAccessLeaf {
                label: source_desc.to_string(),
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: c.name.clone(),
                        row: placed_row.name.clone(),
                        instance: placed_inst.to_string(),
                        child_port: placed_port_name.to_string(),
                        child_site_key: c.site_key.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            start: bound_u32(place.call.start),
            end: bound_u32(place.call.end),
            ..Default::default()
        });
    }
    if authored_sites.is_empty() {
        errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc}: `{placed_inst}.{placed_port_name}` has no placed sites to forward"
            ),
        ));
        return None;
    }
    Some(AuthoredPort {
        name: dest_net.to_string(),
        named_sites: !port_meta.single_unnamed_site,
        sites: authored_sites,
        whole_forward: MessageField::some(AuthoredWholeForward {
            instance: instance.to_string(),
            child_port: child_port.to_string(),
            ..Default::default()
        }),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    })
}

fn resolve_access_leaf(
    inputs: &Inputs,
    port_name: &str,
    leaf: &ScriptAccessLeaf,
    recorder: &mut Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    match leaf {
        ScriptAccessLeaf::Segment {
            thing,
            expand_whole_run,
            place,
        } => {
            let orient = segment_orientation(thing);
            let label = if *expand_whole_run {
                format!("run({})", thing.name)
            } else {
                thing.name.clone()
            };
            let covered: Vec<String> = if *expand_whole_run {
                run_members
                    .get(&thing.name)
                    .cloned()
                    .unwrap_or_else(|| vec![thing.name.clone()])
            } else {
                vec![thing.name.clone()]
            };
            if !tracker.claim_segments(port_name, &label, &covered, place, errors) {
                return None;
            }
            if !tracker.suppress_exports {
                recorder.routing.graph.exports.push(Export {
                    net: port_name.to_string(),
                    segment: thing.name.clone(),
                    run: *expand_whole_run,
                    ..Default::default()
                });
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                    AuthoredSegments {
                        segments: vec![thing.name.clone()],
                        expand_whole_run: *expand_whole_run,
                        straight_orientation: EnumValue::from(orient),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::Rail { row, place } => {
            let Some(placed) = recorder.placed.as_ref() else {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` cannot be exported before `place_rows`"),
                ));
                return None;
            };
            let Some(placed_row) = placed.rows.rows.iter().find(|r| r.name == *row) else {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` was not placed"),
                ));
                return None;
            };
            let Some(rail_contact) = placed_row.rail.as_option() else {
                errors.push(Diagnostic::at(
                    place,
                    format!("row `{row}` has no placed rail contact"),
                ));
                return None;
            };
            let rail_net = rail_contact
                .shape
                .as_option()
                .map_or("", |s| s.net.as_str());
            if rail_net != port_name {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` carries net {rail_net:?}, not port {port_name:?}"),
                ));
                return None;
            }
            let desc = format!("rail `{row}`");
            let rail_pin_source = rail_contact.name.clone();
            let shape = rail_contact.shape.as_option().cloned().unwrap_or_default();
            let rect = shape.rect.as_option().cloned().unwrap_or_default();
            let rail_layer = shape.layer.clone();
            // Collect written segments continuing this rail from either legacy
            // `segment(..., continues = True)` chains or explicit
            // `terminal(..., continues = True)` requests on this rail source,
            // normalizing via/junction aliases identically to lowering.
            let extra_segments = {
                use graph_rust_proto::ledare::routing::segment::Direction;
                use graph_rust_proto::ledare::routing::{Node, node};

                let graph = &recorder.routing.graph;
                let aliases = straight_runs::node_aliases(&graph.nodes);
                let mut nodes_by_name: BTreeMap<&str, &Node> = BTreeMap::new();
                let mut rail_endpoints: BTreeSet<String> = BTreeSet::new();
                let mut explicit_rail_pins: Vec<&str> = Vec::new();
                let mut pin_layers: BTreeMap<&str, &str> = BTreeMap::new();
                for thing in &recorder.routing.things {
                    if let ThingKind::Terminal(t) = &thing.kind {
                        pin_layers.insert(thing.name.as_str(), t.layer.as_str());
                    }
                }
                for n in &graph.nodes {
                    if let Some(name) = straight_runs::node_name(n) {
                        nodes_by_name.insert(name, n);
                    }
                    if let Some(node::Kind::Pin(p)) = &n.kind
                        && p.source == rail_pin_source
                    {
                        rail_endpoints
                            .insert(straight_runs::alias_of(&aliases, &p.name).to_string());
                        if p.continues {
                            explicit_rail_pins.push(p.name.as_str());
                        }
                    }
                }
                let mut extra: Vec<String> = Vec::new();
                let mut changed = true;
                while changed {
                    changed = false;
                    for seg in &graph.segments {
                        if !seg.continues {
                            continue;
                        }
                        let start_root = straight_runs::alias_of(&aliases, &seg.start);
                        if rail_endpoints.contains(start_root) {
                            if !extra.contains(&seg.name) {
                                extra.push(seg.name.clone());
                                changed = true;
                            }
                            let end_root = straight_runs::alias_of(&aliases, &seg.end).to_string();
                            if rail_endpoints.insert(end_root) {
                                changed = true;
                            }
                        }
                    }
                }
                for pin_name in explicit_rail_pins {
                    let pin_root = straight_runs::alias_of(&aliases, pin_name);
                    for seg in &graph.segments {
                        if seg.layer != rail_layer {
                            continue;
                        }
                        let Some((dir, _)) = straight_runs::depart_from(seg, pin_root, |name| {
                            straight_runs::alias_of(&aliases, name)
                        }) else {
                            continue;
                        };
                        if !matches!(dir, Direction::LEFT | Direction::RIGHT) {
                            continue;
                        }
                        match straight_runs::trace_collinear_continuation(
                            &graph.segments,
                            seg,
                            dir,
                            pin_root,
                            &rail_layer,
                            |name| nodes_by_name.get(name).copied(),
                            |name| straight_runs::alias_of(&aliases, name),
                            |name| pin_layers.get(name).copied() == Some(rail_layer.as_str()),
                        ) {
                            Ok(trace) => {
                                for seg_name in trace.segments {
                                    if !extra.contains(&seg_name) {
                                        extra.push(seg_name);
                                    }
                                }
                            }
                            Err(_) => {
                                if !extra.contains(&seg.name) {
                                    extra.push(seg.name.clone());
                                }
                            }
                        }
                    }
                }
                extra
            };
            if !tracker.suppress_exports {
                if let Some(first) = tracker.rails.get(row) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} more than once (overlaps earlier \
                             {first})"
                        ),
                    ));
                    return None;
                }
                if let Some(first) = tracker.pin_sources.get(&rail_pin_source) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} which overlaps earlier terminal \
                             {first}"
                        ),
                    ));
                    return None;
                }
                // Verify no extension segment overlaps an earlier export before
                // mutating the routing graph or tracker.
                for seg in &extra_segments {
                    if let Some(first) = tracker.segments.get(seg) {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports {desc} whose continuation segment \
                                 `{seg}` overlaps earlier {first}"
                            ),
                        ));
                        return None;
                    }
                }
                // Ensure a pin node exists on the rail so lowering exports its physical pin.
                // Reuse an existing plain rail-pin terminal only if its identity matches; never
                // collide with an unrelated routing object or a continuation-requesting terminal.
                let existing = recorder
                    .routing
                    .things
                    .iter()
                    .find(|thing| {
                        matches!(
                            &thing.kind,
                            ThingKind::Terminal(t)
                                if t.source == rail_pin_source
                                    && t.net == shape.net
                                    && t.layer == shape.layer
                                    && t.rect == rect
                                    && matches!(t.area, crate::things::Area::Off)
                                    && !t.cell
                                    && !t.continues
                        )
                    })
                    .cloned();
                if let Some(existing) = &existing
                    && let Some(first) = tracker.pin_nodes.get(&existing.name)
                {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} which overlaps earlier terminal \
                             {first}"
                        ),
                    ));
                    return None;
                }
                let pin_name = if let Some(existing) = existing {
                    recorder.routing.write(std::slice::from_ref(&existing));
                    existing.name.clone()
                } else {
                    let mut candidate = format!("{row}.rail.pin");
                    if recorder.routing.named(&candidate).is_some() {
                        let mut suffix = 1usize;
                        loop {
                            let next = format!("{row}.rail.pin.{suffix}");
                            if recorder.routing.named(&next).is_none() {
                                candidate = next;
                                break;
                            }
                            suffix += 1;
                        }
                    }
                    let t = recorder.routing.make(
                        candidate.clone(),
                        place,
                        format!("the rail pin of `{row}`"),
                        ThingKind::Terminal(crate::things::Terminal {
                            source: rail_pin_source,
                            area: crate::things::Area::Off,
                            net: shape.net,
                            layer: shape.layer,
                            rect,
                            cell: false,
                            site_key: String::new(),
                            optional_site: false,
                            site_region: None,
                            continues: false,
                        }),
                    );
                    recorder.routing.write(std::slice::from_ref(&t));
                    candidate
                };
                tracker.rails.insert(row.clone(), desc.clone());
                tracker.pin_nodes.insert(pin_name.clone(), desc.clone());
                tracker
                    .pin_sources
                    .insert(rail_contact.name.clone(), desc.clone());
                for seg in &extra_segments {
                    tracker.segments.insert(seg.clone(), desc.clone());
                }
                if extra_segments.is_empty() {
                    recorder.routing.graph.exports.push(Export {
                        net: port_name.to_string(),
                        segment: pin_name,
                        run: false,
                        ..Default::default()
                    });
                } else {
                    let mut parts: Vec<String> = extra_segments[1..].to_vec();
                    parts.push(pin_name);
                    recorder.routing.graph.exports.push(Export {
                        net: port_name.to_string(),
                        segment: extra_segments[0].clone(),
                        run: false,
                        parts,
                        ..Default::default()
                    });
                }
            }
            Some(AuthoredAccessLeaf {
                label: desc,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                    row: row.clone(),
                    extra_segments,
                    ..Default::default()
                }))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::ChildSite { site, place } => {
            if site.net != port_name {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{site} connects to net {:?}, not port {port_name:?}",
                        site.net
                    ),
                ));
                return None;
            }
            let label = format!("{site}");
            if !tracker.suppress_exports {
                if let Some(first) = tracker.child_sites.get(&site.contact) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports child site {label} more than once (overlaps \
                             earlier {first})"
                        ),
                    ));
                    return None;
                }
                tracker
                    .child_sites
                    .insert(site.contact.clone(), label.clone());
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: site.contact.clone(),
                        row: site.row.clone(),
                        instance: site.instance.clone(),
                        child_port: site.port.clone(),
                        child_site_key: site.site_key.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::PinSet { set, place } => {
            let site =
                resolve_pin_set_single_site(inputs, recorder, set, Some(port_name), place, errors)?;
            let label = format!("{site}");
            if !tracker.suppress_exports {
                if let Some(first) = tracker.child_sites.get(&site.contact) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports child site {label} more than once (overlaps \
                             earlier {first})"
                        ),
                    ));
                    return None;
                }
                tracker
                    .child_sites
                    .insert(site.contact.clone(), label.clone());
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: site.contact,
                        row: site.row,
                        instance: site.instance,
                        child_port: site.port,
                        child_site_key: site.site_key,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::PinNode { thing, place } => {
            if let ThingKind::Terminal(term) = &thing.kind {
                if term.net != port_name {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "terminal `{}` is on net {:?}, not port {port_name:?}",
                            thing.name, term.net
                        ),
                    ));
                    return None;
                }
                if term.cell {
                    // Cell-pin terminal: locate its placed contact so it copies cleanly as ChildSite.
                    if let Some(placed) = recorder.placed.as_ref() {
                        for row in &placed.rows.rows {
                            if let Some(c) = row.contacts.iter().find(|c| c.name == term.source) {
                                if !tracker.suppress_exports {
                                    if let Some(first) = tracker.child_sites.get(&c.name) {
                                        errors.push(Diagnostic::at(
                                            place,
                                            format!(
                                                "port {port_name:?} exports child site `{}` more \
                                                 than once (overlaps earlier {first})",
                                                thing.name
                                            ),
                                        ));
                                        return None;
                                    }
                                    tracker
                                        .child_sites
                                        .insert(c.name.clone(), thing.name.clone());
                                    recorder.exported.insert(thing.index);
                                }
                                return Some(AuthoredAccessLeaf {
                                    label: thing.name.clone(),
                                    start: bound_u32(place.call.start),
                                    end: bound_u32(place.call.end),
                                    kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                        AuthoredChildSite {
                                            contact: c.name.clone(),
                                            row: row.name.clone(),
                                            instance: c.device.clone(),
                                            child_port: c.terminal.clone(),
                                            child_site_key: c.site_key.clone(),
                                            ..Default::default()
                                        },
                                    ))),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
                if !tracker.suppress_exports {
                    if let Some(first) = tracker.pin_nodes.get(&thing.name) {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports terminal `{}` more than once (overlaps \
                                 earlier {first})",
                                thing.name
                            ),
                        ));
                        return None;
                    }
                    if !term.source.is_empty()
                        && let Some(first) = tracker.pin_sources.get(&term.source)
                    {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports terminal `{}` on `{}` which overlaps \
                                 earlier {first}",
                                thing.name, term.source
                            ),
                        ));
                        return None;
                    }
                    tracker
                        .pin_nodes
                        .insert(thing.name.clone(), thing.name.clone());
                    if !term.source.is_empty() {
                        tracker
                            .pin_sources
                            .insert(term.source.clone(), thing.name.clone());
                    }
                    recorder.exported.insert(thing.index);
                }
            } else if !tracker.suppress_exports {
                if let Some(first) = tracker.pin_nodes.get(&thing.name) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports `{}` more than once (overlaps earlier \
                             {first})",
                            thing.name
                        ),
                    ));
                    return None;
                }
                tracker
                    .pin_nodes
                    .insert(thing.name.clone(), thing.name.clone());
            }
            if !tracker.suppress_exports {
                recorder.routing.graph.exports.push(Export {
                    net: port_name.to_string(),
                    segment: thing.name.clone(),
                    run: false,
                    ..Default::default()
                });
            }
            Some(AuthoredAccessLeaf {
                label: thing.name.clone(),
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::PinNode(thing.name.clone())),
                ..Default::default()
            })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_line_at(
    inputs: &Inputs,
    recorder: &Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    landmarks: &[(String, ScriptLine, Place)],
    line: &ScriptLine,
    coord: ScriptLineCoord,
    at_nm: i64,
    guaranteed: bool,
    guaranteed_landmark: String,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineAt, Option<BoundLine>)> {
    let (authored_line, _) = resolve_script_line(
        inputs,
        recorder,
        run_members,
        landmarks,
        line,
        false,
        errors,
    )?;
    let (resolved_line, bound_source) =
        resolve_script_line(inputs, recorder, run_members, landmarks, line, true, errors)?;
    let want_axis = match coord {
        ScriptLineCoord::X => ProtoAxis::AXIS_VERTICAL,
        ScriptLineCoord::Y => ProtoAxis::AXIS_HORIZONTAL,
    };
    if let Some(known) = resolved_line.axis.as_known()
        && known != ProtoAxis::AXIS_UNSPECIFIED
        && known != want_axis
    {
        let want_kw = if known == ProtoAxis::AXIS_VERTICAL {
            "x"
        } else {
            "y"
        };
        errors.push(Diagnostic::at(
            place,
            format!(
                "`line_at` sets `{}`, but this line is {:?} and takes `{want_kw}`",
                coord.word(),
                known
            ),
        ));
        return None;
    }
    let label = if guaranteed && !guaranteed_landmark.is_empty() {
        format!("landmark({guaranteed_landmark:?})")
    } else {
        authored_line.label.clone()
    };
    let bound = bound_source.map(|src| BoundLine {
        label: label.clone(),
        axis: EnumValue::from(match coord {
            ScriptLineCoord::X => LineAxis::X,
            ScriptLineCoord::Y => LineAxis::Y,
        }),
        at_nm,
        source: Some(src),
        ..Default::default()
    });
    Some((
        AuthoredLineAt {
            label,
            axis: EnumValue::from(want_axis),
            at_nm,
            line: MessageField::some(authored_line),
            guaranteed,
            guaranteed_landmark,
            start: bound_u32(place.call.start),
            end: bound_u32(place.call.end),
            ..Default::default()
        },
        bound,
    ))
}

fn resolve_script_line(
    inputs: &Inputs,
    recorder: &Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    landmarks: &[(String, ScriptLine, Place)],
    line: &ScriptLine,
    follow_landmarks: bool,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLine, Option<bound_line::Source>)> {
    match line {
        ScriptLine::Landmark { name, place } => {
            let found = landmarks.iter().find(|(n, ..)| n == name);
            let Some((_, target_line, _)) = found else {
                let port_hint = if inputs.module().ports.iter().any(|p| p.name == *name) {
                    " (a port of the same name is not a landmark; declare it in `landmarks`)"
                } else {
                    ""
                };
                errors.push(Diagnostic::at(
                    place,
                    format!("unknown landmark {name:?}{port_hint}"),
                ));
                return None;
            };
            if follow_landmarks {
                let mut cur = target_line;
                let mut seen: BTreeSet<&str> = BTreeSet::from([name.as_str()]);
                while let ScriptLine::Landmark { name: next, .. } = cur {
                    if !seen.insert(next.as_str()) {
                        return None;
                    }
                    cur = &landmarks.iter().find(|(n, ..)| n == next)?.1;
                }
                return resolve_script_line(
                    inputs,
                    recorder,
                    run_members,
                    landmarks,
                    cur,
                    true,
                    errors,
                );
            }
            Some((
                AuthoredLine {
                    label: format!("landmark({name:?})"),
                    axis: EnumValue::from(ProtoAxis::AXIS_UNSPECIFIED),
                    start: bound_u32(place.call.start),
                    end: bound_u32(place.call.end),
                    kind: Some(authored_line::Kind::LocalLandmark(name.clone())),
                    ..Default::default()
                },
                None,
            ))
        }
        ScriptLine::Axis {
            correspondence,
            place,
        } => {
            let matches: Vec<&graph_rust_proto::ledare::routing::Correspondence> = recorder
                .routing
                .graph
                .correspondences
                .iter()
                .filter(|c| c.name == *correspondence)
                .collect();
            let [corr] = matches.as_slice() else {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`axis({correspondence:?})` does not name a unique checked mirror \
                         correspondence (found {})",
                        matches.len()
                    ),
                ));
                return None;
            };
            let axis = match corr.transform.as_known() {
                Some(correspondence::Transform::MIRROR_X) => ProtoAxis::AXIS_VERTICAL,
                Some(correspondence::Transform::MIRROR_Y) => ProtoAxis::AXIS_HORIZONTAL,
                Some(correspondence::Transform::HALF_TURN) => {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`axis({correspondence:?})` names a `half_turn`, not a reflection \
                             mirror (`mirror_x` or `mirror_y`)"
                        ),
                    ));
                    return None;
                }
                _ => {
                    errors.push(Diagnostic::at(
                        place,
                        format!("`axis({correspondence:?})` has unknown transform"),
                    ));
                    return None;
                }
            };
            let mirror = MirrorAxis {
                name: correspondence.clone(),
                sources: vec![MirrorSource {
                    kind: Some(mirror_source::Kind::Correspondence(correspondence.clone())),
                    ..Default::default()
                }],
                ..Default::default()
            };
            Some((
                AuthoredLine {
                    label: format!("axis({correspondence:?})"),
                    axis: EnumValue::from(axis),
                    start: bound_u32(place.call.start),
                    end: bound_u32(place.call.end),
                    kind: Some(authored_line::Kind::Mirror(Box::new(mirror.clone()))),
                    ..Default::default()
                },
                Some(bound_line::Source::Mirror(Box::new(mirror))),
            ))
        }
        ScriptLine::LandmarkOf {
            target,
            name,
            place,
        } => {
            let (src, axis, term) =
                resolve_landmark_of_source(inputs, recorder, target, name, place, errors)?;
            Some((
                AuthoredLine {
                    label: src.label.clone(),
                    axis: EnumValue::from(axis),
                    start: bound_u32(place.call.start),
                    end: bound_u32(place.call.end),
                    kind: Some(authored_line::Kind::Single(Box::new(src))),
                    ..Default::default()
                },
                term.map(|t| bound_line::Source::Single(Box::new(t))),
            ))
        }
        ScriptLine::Midline {
            first,
            second,
            place,
        } => {
            let (s1, a1, t1) =
                resolve_midline_source(inputs, recorder, run_members, first, place, errors)?;
            let Some(second) = second else {
                return Some((
                    AuthoredLine {
                        label: format!("midline({})", s1.label),
                        axis: EnumValue::from(a1),
                        start: bound_u32(place.call.start),
                        end: bound_u32(place.call.end),
                        kind: Some(authored_line::Kind::Single(Box::new(s1))),
                        ..Default::default()
                    },
                    t1.map(|t| bound_line::Source::Single(Box::new(t))),
                ));
            };
            let (s2, a2, t2) =
                resolve_midline_source(inputs, recorder, run_members, second, place, errors)?;
            let axis = match (a1, a2) {
                (ProtoAxis::AXIS_UNSPECIFIED, other) | (other, ProtoAxis::AXIS_UNSPECIFIED) => {
                    other
                }
                (a, b) if a == b => a,
                _ => {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`midline({}, {})` combines perpendicular lines ({a1:?} and {a2:?})",
                            s1.label, s2.label
                        ),
                    ));
                    return None;
                }
            };
            let bound = match (t1, t2) {
                (Some(ft), Some(st)) => {
                    Some(bound_line::Source::Midpoint(Box::new(LineMidpoint {
                        first: MessageField::some(ft),
                        second: MessageField::some(st),
                        ..Default::default()
                    })))
                }
                _ => None,
            };
            Some((
                AuthoredLine {
                    label: format!("midline({}, {})", s1.label, s2.label),
                    axis: EnumValue::from(axis),
                    start: bound_u32(place.call.start),
                    end: bound_u32(place.call.end),
                    kind: Some(authored_line::Kind::Midpoint(Box::new(
                        AuthoredLineMidpoint {
                            first: MessageField::some(s1),
                            second: MessageField::some(s2),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                bound,
            ))
        }
    }
}

fn placed_line_term(
    rows: &Rows,
    row: &Row,
    axis: ProtoAxis,
    coord_quarter_nm: i64,
    source_id: String,
) -> LineTerm {
    let frame_offset = if rows.frames.is_empty() {
        0
    } else {
        rows.frames
            .iter()
            .find(|f| f.name == row.frame)
            .map_or(0, |f| f.offset)
    };
    let anchor_offset = match axis {
        ProtoAxis::AXIS_HORIZONTAL => row.offset,
        ProtoAxis::AXIS_VERTICAL => frame_offset,
        ProtoAxis::AXIS_UNSPECIFIED => 0,
    };
    let local_quarter_nm =
        i64::try_from(i128::from(coord_quarter_nm) - 4_i128 * i128::from(anchor_offset))
            .unwrap_or(0);
    LineTerm {
        kind: Some(line_term::Kind::Placed(Box::new(PlacedLine {
            row: row.name.clone(),
            frame: row.frame.clone(),
            local_quarter_nm,
            source_id,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resolve_landmark_of_source(
    inputs: &Inputs,
    recorder: &Recorder,
    target: &ScriptLandmarkTarget,
    landmark: &str,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            "`landmark_of` requires `place_rows` to have been called",
        ));
        return None;
    };
    let (inst_name, expect_subcell) = match target {
        ScriptLandmarkTarget::Instance(i) => (i.as_str(), false),
        ScriptLandmarkTarget::Subcell(i) => (i.as_str(), true),
    };
    let mut found = None;
    for row in &placed.rows.rows {
        if let Some(pi) = row
            .placed_instances
            .iter()
            .find(|p| p.is_subcell == expect_subcell && p.instance == inst_name)
        {
            found = Some((row, pi));
            break;
        }
    }
    let Some((row, pi)) = found else {
        if !expect_subcell {
            if placed.rows.rows.iter().any(|row| {
                row.placed_instances
                    .iter()
                    .any(|p| p.is_subcell && p.instance == inst_name)
            }) {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`landmark_of({inst_name:?}, {landmark:?})`: {inst_name:?} is a private \
                         subcell, not a direct schematic instance; pass the `subcell(...)` \
                         handle, parameterless subcell function, or row handle instead of a string"
                    ),
                ));
                return None;
            }
            if let Some((sub_row, sub_name)) =
                intervening_subcell_for_instance(inputs, recorder, inst_name)
            {
                let lm_hint = subcell_landmarks_hint(inputs, &sub_name)
                    .map(|lms| format!(" (available landmarks on `{sub_name}`: {lms})"))
                    .unwrap_or_default();
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`landmark_of({inst_name:?}, {landmark:?})` cannot reach through private \
                         subcell `{sub_name}` placed in row `{sub_row}` to inner instance \
                         {inst_name:?}: use `landmark_of({sub_row}, \"<landmark>\")` or pass the \
                         subcell handle instead{lm_hint}"
                    ),
                ));
                return None;
            }
        }
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: {} {inst_name:?} has no checked \
                 physical interface as placed",
                if expect_subcell {
                    "private subcell"
                } else {
                    "instance"
                }
            ),
        ));
        return None;
    };
    if !pi.checked {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: instance {inst_name:?} does not have \
                 a checked physical interface"
            ),
        ));
        return None;
    }
    let Some(lm) = pi.landmarks.iter().find(|l| l.name == landmark) else {
        let avail: Vec<String> = pi
            .landmarks
            .iter()
            .map(|l| format!("{:?}", l.name))
            .collect();
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: unknown landmark {landmark:?} on \
                 instance {inst_name:?} (available landmarks: {})",
                if avail.is_empty() {
                    "none".to_string()
                } else {
                    avail.join(", ")
                }
            ),
        ));
        return None;
    };
    let axis = lm.axis.as_known().unwrap_or(ProtoAxis::AXIS_UNSPECIFIED);
    let term = placed_line_term(
        &placed.rows,
        row,
        axis,
        lm.coordinate_quarter_nm,
        format!("{inst_name}.{landmark}"),
    );
    Some((
        AuthoredLineSource {
            label: format!("landmark_of({inst_name:?}, {landmark:?})"),
            kind: Some(authored_line_source::Kind::ChildLandmark(Box::new(
                AuthoredChildLandmark {
                    row: row.name.clone(),
                    instance: inst_name.to_string(),
                    landmark: landmark.to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        },
        axis,
        Some(term),
    ))
}

fn canonical_run_segment(run_members: &BTreeMap<String, Vec<String>>, seg: &str) -> String {
    run_members
        .get(seg)
        .and_then(|members| members.iter().min())
        .cloned()
        .unwrap_or_else(|| seg.to_string())
}

fn resolve_midline_source(
    inputs: &Inputs,
    recorder: &Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    src: &ScriptMidlineSource,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    match src {
        ScriptMidlineSource::Segment {
            thing,
            expand_whole_run,
        } => {
            let axis = segment_orientation(thing);
            // Canonicalize segments sharing one straight run under lowering's
            // chaining rules to a single deterministic representative segment
            // name so duplicate `line_at` validation rejects whole-run aliases.
            let term = LineTerm {
                kind: Some(line_term::Kind::Segment(canonical_run_segment(
                    run_members,
                    &thing.name,
                ))),
                ..Default::default()
            };
            Some((
                AuthoredLineSource {
                    label: thing.name.clone(),
                    kind: Some(authored_line_source::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec![thing.name.clone()],
                            expand_whole_run: *expand_whole_run,
                            straight_orientation: EnumValue::from(axis),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                axis,
                Some(term),
            ))
        }
        ScriptMidlineSource::Rail { row } => {
            let term = LineTerm {
                kind: Some(line_term::Kind::RailRow(row.clone())),
                ..Default::default()
            };
            Some((
                AuthoredLineSource {
                    label: format!("rail `{row}`"),
                    kind: Some(authored_line_source::Kind::RailRow(row.clone())),
                    ..Default::default()
                },
                ProtoAxis::AXIS_HORIZONTAL,
                Some(term),
            ))
        }
        ScriptMidlineSource::ChildSite { site } => {
            resolve_child_site_midline(recorder, site, place, errors)
        }
        ScriptMidlineSource::PinSet { set } => {
            let site = resolve_pin_set_single_site(inputs, recorder, set, None, place, errors)?;
            resolve_child_site_midline(recorder, &site, place, errors)
        }
    }
}

fn resolve_child_site_midline(
    recorder: &Recorder,
    site: &PlacedSiteValue,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            "`midline` on a placed site requires `place_rows`",
        ));
        return None;
    };
    let Some(row) = placed.rows.rows.iter().find(|r| r.name == site.row) else {
        errors.push(Diagnostic::at(
            place,
            format!("placed row `{}` not found for {site}", site.row),
        ));
        return None;
    };
    let axis = if site.site_designated_rect.is_some()
        && site.site_designated_orientation != ProtoAxis::AXIS_UNSPECIFIED
    {
        site.site_designated_orientation
    } else {
        site.site_orientation
    };
    let strip_rect = if axis == ProtoAxis::AXIS_UNSPECIFIED {
        None
    } else if let Some(ref r) = site.site_designated_rect {
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    } else if site.is_rectangle {
        Some(&site.rect)
    } else {
        None
    };
    let Some(strip_rect) = strip_rect else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`midline({site})` cannot derive a centreline from an undirected or bent site: \
                 publish a named child landmark and reference it with `landmark_of({:?}, \
                 \"<landmark>\")`",
                site.instance
            ),
        ));
        return None;
    };
    let coord_qnm = match axis {
        ProtoAxis::AXIS_HORIZONTAL => {
            i64::try_from(2_i128 * (i128::from(strip_rect.y0) + i128::from(strip_rect.y1))).ok()?
        }
        ProtoAxis::AXIS_VERTICAL => {
            i64::try_from(2_i128 * (i128::from(strip_rect.x0) + i128::from(strip_rect.x1))).ok()?
        }
        ProtoAxis::AXIS_UNSPECIFIED => return None,
    };
    let term = placed_line_term(
        &placed.rows,
        row,
        axis,
        coord_qnm,
        format!("site:{}", site.contact),
    );
    Some((
        AuthoredLineSource {
            label: format!("{site}"),
            kind: Some(authored_line_source::Kind::ChildSite(Box::new(
                AuthoredChildSite {
                    contact: site.contact.clone(),
                    row: site.row.clone(),
                    instance: site.instance.clone(),
                    child_port: site.port.clone(),
                    child_site_key: site.site_key.clone(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        },
        axis,
        Some(term),
    ))
}
