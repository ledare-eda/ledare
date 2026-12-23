// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed rows that `place_rows` returns, and the placed instances, ports
//! and sites that a script reaches from them; the `site(...)` reference by which
//! a pin filter names a site; and what an error says of the private subcell that
//! stands between a script and an instance.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use allocative::Allocative;
use cell_rust_proto::ledare::Rect;
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};
use procedural_host::{Call, Keywords, known_keywords, no_keywords, str_of};
use reference_kinds::Kind as Reference;
use starlark::environment::MethodsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::list::AllocList;
use starlark::values::structs::AllocStruct;
use starlark::values::tuple::UnpackTuple;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::cells::{Cell, cell_of};
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::references::{name_of, net_value};
use crate::rows::rect_value;

/// `site(port("X1.vdd"), key = "top")`, a reference used in `only` / `without` pin filters.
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
            Some(key) => write!(
                f,
                "site(port(\"{}.{}\"), key = {:?})",
                self.device, self.terminal, key
            ),
            None => write!(f, "site(port(\"{}.{}\"))", self.device, self.terminal),
        }
    }
}

#[starlark_value(type = "site_ref")]
impl<'v> StarlarkValue<'v> for SiteRefValue {}

/// Placed site handle returned by `placed.cell(part("X")).port("p").site([key])`
/// or `.sites`, and of a subcell by `placed.cell(...).site(net("n"))`.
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
            "net" => net_value(&self.net, heap),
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

/// Placed port handle returned by `placed.cell(part("X")).port("p")`.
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
    fn net<'v>(this: &PlacedPortValue, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        Ok(net_value(&this.net, heap))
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
        let key = match args.items.as_slice() {
            [] => None,
            [key] => Some(*key),
            _ => {
                return Err(call.fail("`site` takes at most one positional argument, the site key"));
            }
        };
        let chosen = this.chosen(&call, key, &|key| match key {
            None => format!("`{}.{}.site()`", this.instance, this.port),
            Some(key) => format!("`{}.{}.site({key:?})`", this.instance, this.port),
        })?;
        Ok(eval.heap().alloc(chosen))
    }
}

impl PlacedPortValue {
    /// The site of `key`, or the sole, unnamed one where there is none.
    /// `written` is the script's call for a key, as a message names it.
    fn chosen(
        &self,
        call: &Call,
        key: Option<Value<'_>>,
        written: &dyn Fn(Option<&str>) -> String,
    ) -> starlark::Result<PlacedSiteValue> {
        let avail = || -> String {
            let names: Vec<String> = (self.sites.iter())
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
        let Some(key) = key else {
            return match self.sites.as_slice() {
                [only] if only.site_key.is_empty() => Ok(only.clone()),
                [only] => Err(call.fail(format!(
                    "{} expects an unnamed site, but `{}.{}` has named site {:?}: write {}",
                    written(None),
                    self.instance,
                    self.port,
                    only.site_key,
                    written(Some(&only.site_key)),
                ))),
                [] => Err(call.fail(format!(
                    "`{}.{}` has no placed sites",
                    self.instance, self.port
                ))),
                _ => Err(call.fail(format!(
                    "{} is ambiguous across {} sites ({}); pass a site key explicitly",
                    written(None),
                    self.sites.len(),
                    avail()
                ))),
            };
        };
        let key = str_of(call, "key", key, "a site name, a str")?;
        if key.is_empty() || !file_format::is_identifier(key) {
            return Err(call.fail(format!(
                "{}: site key {key:?} must be a non-empty identifier; omit it to select a single \
                 unnamed site",
                written(Some(key))
            )));
        }
        (self.sites.iter().find(|s| s.site_key == key).cloned()).ok_or_else(|| {
            call.fail(format!(
                "{} names unknown site {key:?} (available sites: {})",
                written(Some(key)),
                avail()
            ))
        })
    }
}

starlark::methods_static!(pub(crate) PLACED_PORT_METHODS = placed_port_methods);

/// Placed cell handle returned by `placed.cell(part("X"))`, or by
/// `placed.cell(...)` of a subcell's call. An instance's sites are its ports',
/// and a subcell's, which has no ports, its nets'.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PlacedInstanceValue {
    pub instance: String,
    pub subcell: bool,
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
        if this.subcell {
            return Err(call.fail(format!(
                "`{}` is a subcell, which has no ports: name the net that its site is on, \
                 `placed.cell(...).site({})`",
                this.instance,
                Reference::Net.written(name.unpack_str().unwrap_or("tail"))
            )));
        }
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

    /// The sole site of a placed subcell on the net `net`, or its site there
    /// of the key `key`.
    fn site<'v>(
        #[starlark(this)] this: &PlacedInstanceValue,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "site", &keywords, &["key"])?;
        if !this.subcell {
            return Err(call.fail(format!(
                "`{0}` is an instance, whose sites are its ports': \
                 `placed.cell(part({0:?})).port(\"vdd\").site()`",
                this.instance
            )));
        }
        let net = name_of(&call, "`site`'s `net`", net, Reference::Net)?;
        let Some(found) = this.ports.iter().find(|p| p.port == net) else {
            let avail: Vec<String> = (this.ports.iter())
                .map(|p| Reference::Net.written(&p.port))
                .collect();
            return Err(call.fail(format!(
                "the placed subcell `{}` has no site on `{}` (it has sites on: {})",
                this.instance,
                Reference::Net.written(&net),
                if avail.is_empty() {
                    "none".to_string()
                } else {
                    avail.join(", ")
                }
            )));
        };
        let named = format!("site({}", Reference::Net.written(&net));
        let chosen = found.chosen(&call, keywords.given("key"), &|key| match key {
            None => format!("`{named})`"),
            Some(key) => format!("`{named}, key = {key:?})`"),
        })?;
        Ok(eval.heap().alloc(chosen))
    }
}

starlark::methods_static!(pub(crate) PLACED_INSTANCE_METHODS = placed_instance_methods);

/// Return value of `place_rows(...)`: the rows' contacts by name, `.contacts`,
/// and `.cell(...)` for a placed child of the block or a placed subcell.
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

pub(super) fn site_value_from_contact(row: &Row, c: &Contact) -> PlacedSiteValue {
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
    subcell: bool,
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
                subcell,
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
                subcell,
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
        parts.push(format!("nets/sites: {}", port_descs.join(", ")));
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
    /// Every contact of the placed rows by name with `{name, net, layer, rect}`.
    #[starlark(attribute)]
    fn contacts<'v>(this: &PlacedRowsValue, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let entries = this.rows.pins.iter().map(|pin| {
            let shape = pin.shape.as_option().cloned().unwrap_or_default();
            let rect = shape.rect.as_option().cloned().unwrap_or_default();
            let value = heap.alloc(AllocStruct([
                ("name", heap.alloc(pin.name.as_str())),
                ("net", net_value(&shape.net, heap)),
                ("layer", heap.alloc(shape.layer.as_str())),
                ("rect", rect_value(&rect, heap)),
            ]));
            (heap.alloc(pin.name.as_str()), value)
        });
        Ok(heap.alloc(AllocDict(entries)))
    }

    /// The placed cell of a direct child of the block, `part("X1")`, or of a
    /// subcell, by its call.
    fn cell<'v>(
        #[starlark(this)] this: &PlacedRowsValue,
        #[starlark(require = pos)] cell: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "cell", kwargs)?;
        let selected = cell_of(&call, "`placed.cell`'s `cell`", cell)?;
        if let Cell::Part(inst_name) = &selected {
            let written = Reference::Part.written(inst_name);
            if !this.direct_instances.contains(inst_name) {
                return Err(call.fail(format!(
                    "`placed.cell({written})`: {inst_name:?} is a device, and a row of cells \
                     places instances of blocks"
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
                    .find(|p| !p.is_subcell && p.instance == *inst_name)
                {
                    matches.push((row, Some(pi)));
                } else if !is_subcell_entry(&row.name, inst_name)
                    && !row
                        .placed_instances
                        .iter()
                        .any(|p| p.is_subcell && p.instance == *inst_name)
                    && row.contacts.iter().any(|c| c.device == *inst_name)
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
                            "`placed.cell({written})` cannot reach through private \
                             subcell `{sub_name}` placed in row `{row_name}` to inner instance \
                             {inst_name:?}: look up the subcell by its call, `placed.cell(...)`, \
                             instead{summary}"
                        )));
                    }
                    Err(call.fail(format!(
                        "`placed.cell({written})`: instance {inst_name:?} is not placed \
                         in any row"
                    )))
                }
                [(row, pi)] => Ok(eval
                    .heap()
                    .alloc(build_placed_instance_value(inst_name, false, row, *pi))),
                _ => Err(call.fail(format!(
                    "`placed.cell({written})`: instance {inst_name:?} appears in more \
                     than one placed row"
                ))),
            };
        }
        let sub_name = selected.name().to_string();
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
                "`placed.cell({sub_name})`: private subcell `{sub_name}` is not placed in any \
                 row"
            ))),
            [(row, pi)] => Ok(eval
                .heap()
                .alloc(build_placed_instance_value(&sub_name, true, row, *pi))),
            _ => Err(call.fail(format!(
                "`placed.cell({sub_name})`: private subcell `{sub_name}` appears in more than \
                 one placed row"
            ))),
        }
    }
}

starlark::methods_static!(pub(crate) PLACED_ROWS_METHODS = placed_rows_methods);

#[cfg(test)]
#[path = "placed_tests.rs"]
mod tests;
