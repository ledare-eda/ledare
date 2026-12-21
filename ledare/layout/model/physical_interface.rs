// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical block interface model, canonical region algebra, deterministic
//! identity & digests, child interface validation, and unchecked `ExternalGds`
//! projection.
//!
//! `PhysicalInterface` is a deterministic public build product containing zero
//! source spans, zero local filesystem paths, zero diagnostic text, and zero
//! report evidence.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use buffa::{EnumValue, Message, MessageField};
use cell_box::{BboxError, bbox};
use cell_fingerprint::FingerprintError;
use cell_rust_proto::ledare::{Rect as ProtoRect, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::port;
use geometry::{Rect, Transform};
use pdk_rust_proto::ledare::Pdk;
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ConnectRequirement, ContributionKind, DesignatedConductor, DrawingBindings,
    ExpectedInterfaceIdentity, ExternalGdsIdentity, FinishingKind, InterfaceCheckEntry,
    InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceIdentity, InterfacePort,
    InterfaceReport, MeasuredWitness, PhysicalInterface, Requirement, Site, guarantee, requirement,
    requirement_origin,
};
use sha2::{Digest, Sha256};

#[path = "drawing_bindings.rs"]
pub mod drawing_bindings;

#[path = "physical_interface_region.rs"]
pub mod region;

#[cfg(test)]
#[path = "physical_interface_tests.rs"]
mod tests;

pub use region::{Region, RegionError, Slab, YInterval};

/// Current `PhysicalInterface` / `InterfaceReport` schema format version.
pub const FORMAT_VERSION: u32 = 1;

/// Current `PhysicalInterface` / `InterfaceReport` semantics version.
pub const SEMANTICS_VERSION: u32 = 1;

/// Why an interface operation, projection, or validation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterfaceError {
    /// Format version does not match [`FORMAT_VERSION`].
    UnsupportedFormatVersion { found: u32, expected: u32 },
    /// Semantics version does not match [`SEMANTICS_VERSION`].
    UnsupportedSemanticsVersion { found: u32, expected: u32 },
    /// The interface or report is missing required fields or breaks invariants.
    Malformed(String),
    /// A region inside a site is invalid.
    Region {
        port: String,
        site_key: String,
        error: RegionError,
    },
    /// An unchecked interface (external GDS or unmigrated legacy projection)
    /// was presented where a checked interface is required.
    UncheckedInterface {
        target_label: String,
        detail: String,
    },
    /// An `ExternalGds` projection was requested on a non-external cell, or
    /// published through the checked publishing gate.
    ExternalGds(String),
    /// The interface identity does not match the producer-supplied expectation
    /// or the actual cell library.
    IdentityMismatch(String),
    /// The interface report failed or does not match the candidate interface.
    ReportRejected(String),
    /// Computing the cell bounding box failed.
    Bbox(BboxError),
    /// Computing the cell fingerprint failed.
    Fingerprint(FingerprintError),
}

impl fmt::Display for InterfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InterfaceError::UnsupportedFormatVersion { found, expected } => {
                write!(
                    f,
                    "unsupported physical interface format_version {found} (expected {expected})"
                )
            }
            InterfaceError::UnsupportedSemanticsVersion { found, expected } => {
                write!(
                    f,
                    "unsupported physical interface semantics_version {found} (expected \
                     {expected})"
                )
            }
            InterfaceError::Malformed(msg) => write!(f, "malformed physical interface: {msg}"),
            InterfaceError::Region {
                port,
                site_key,
                error,
            } => {
                if site_key.is_empty() {
                    write!(f, "invalid region on port `{port}`: {error}")
                } else {
                    write!(
                        f,
                        "invalid region on port `{port}` site `{site_key}`: {error}"
                    )
                }
            }
            InterfaceError::UncheckedInterface {
                target_label,
                detail,
            } => {
                write!(
                    f,
                    "unchecked physical interface for {target_label} is refused: {detail}"
                )
            }
            InterfaceError::ExternalGds(msg) => write!(f, "external GDS interface: {msg}"),
            InterfaceError::IdentityMismatch(msg) => {
                write!(f, "physical interface identity mismatch: {msg}")
            }
            InterfaceError::ReportRejected(msg) => {
                write!(f, "physical interface validation rejected: {msg}")
            }
            InterfaceError::Bbox(err) => write!(f, "cell bounding box error: {err}"),
            InterfaceError::Fingerprint(err) => write!(f, "cell fingerprint error: {err}"),
        }
    }
}

impl std::error::Error for InterfaceError {}

/// Lowercase 64-character SHA-256 hex digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Validated PDK rules extracted from a `ledare.Pdk` descriptor for physical
/// interface emission and checking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdkInterfaceRules {
    /// Canonical SHA-256 hex digest of the PDK descriptor.
    pub digest: String,
    /// Declared routing metal layers (`pdk.layout.metals`).
    pub metals: Vec<String>,
    /// Manufacturing grid in integer nm (`pdk.grid_nm`), or `0` if unset.
    pub grid_nm: i64,
    /// Minimum widths in integer nm keyed by layer name (`pdk.layout.layers`).
    pub layer_min_widths: BTreeMap<String, i64>,
}

/// Decodes `bytes` as a `ledare.Pdk` descriptor, verifies that its `name`
/// matches `expected_pdk`, and returns [`PdkInterfaceRules`] carrying the
/// canonical digest, routing metals, manufacturing grid, and per-layer minimum
/// widths.
pub fn validate_pdk_descriptor_rules(
    bytes: &[u8],
    expected_pdk: &str,
) -> Result<PdkInterfaceRules, InterfaceError> {
    if expected_pdk.is_empty() {
        return Err(InterfaceError::Malformed(
            "expected PDK name must be non-empty".to_string(),
        ));
    }
    let pdk = build_decode::decode::<Pdk>(bytes).map_err(|e| {
        InterfaceError::Malformed(format!("PDK descriptor does not decode as ledare.Pdk: {e}"))
    })?;
    if pdk.name != expected_pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "PDK descriptor names {:?}, expected {:?}",
            pdk.name, expected_pdk
        )));
    }
    let mut metals = Vec::new();
    let mut layer_min_widths = BTreeMap::new();
    if let Some(layout) = pdk.layout.as_option() {
        metals = layout.metals.clone();
        for layer in &layout.layers {
            if !layer.name.is_empty() && layer.min_width_nm > 0 {
                layer_min_widths.insert(layer.name.clone(), layer.min_width_nm);
            }
        }
    }
    Ok(PdkInterfaceRules {
        digest: sha256_hex(&pdk.encode_to_vec()),
        metals,
        grid_nm: pdk.grid_nm,
        layer_min_widths,
    })
}

/// Decodes `bytes` as a `ledare.Pdk` descriptor, verifies that its `name`
/// matches `expected_pdk`, and returns `(pdk_rules_digest, metals)` where
/// `metals` are the PDK's declared routing metal layers (`pdk.layout.metals`).
pub fn validate_pdk_descriptor_with_metals(
    bytes: &[u8],
    expected_pdk: &str,
) -> Result<(String, Vec<String>), InterfaceError> {
    let rules = validate_pdk_descriptor_rules(bytes, expected_pdk)?;
    Ok((rules.digest, rules.metals))
}

/// Decodes `bytes` as a `ledare.Pdk` descriptor, verifies that its `name`
/// matches `expected_pdk`, and returns the canonical SHA-256 hex digest of its
/// deterministic protobuf encoding.
pub fn validate_pdk_descriptor(bytes: &[u8], expected_pdk: &str) -> Result<String, InterfaceError> {
    validate_pdk_descriptor_with_metals(bytes, expected_pdk).map(|(digest, _)| digest)
}

/// Normalizes a [`PhysicalInterface`]: normalizes every site's
/// `CanonicalRegion` into unique coalesced vertical slabs and strips unknown
/// protobuf fields so binary encoding is canonical and deterministic.
pub fn normalize(iface: &PhysicalInterface) -> Result<PhysicalInterface, InterfaceError> {
    let mut out = iface.clone();
    clear_unknown_fields_interface(&mut out);
    for port in &mut out.ports {
        for site in &mut port.sites {
            let region = match site.region.as_option() {
                Some(proto) => Region::from_proto_normalized(proto).map_err(|error| {
                    InterfaceError::Region {
                        port: port.name.clone(),
                        site_key: site.key.clone(),
                        error,
                    }
                })?,
                None => Region::empty(),
            };
            site.region = MessageField::some(region.to_proto());
        }
    }
    Ok(out)
}

/// Canonical deterministic bytes of the full [`PhysicalInterface`] (including
/// `identity.target_label`) after region normalization.
pub fn canonical_bytes(iface: &PhysicalInterface) -> Result<Vec<u8>, InterfaceError> {
    Ok(normalize(iface)?.encode_to_vec())
}

/// Canonical deterministic public bytes of `iface` for cross-target semantic
/// comparison.
///
/// Normalizes all equivalent region subdivisions first, clears unknown fields,
/// and excludes ONLY target identity (`identity.target_label`). Preserves
/// ordering (port groups, ports, landmarks, sites), origins, policy
/// (`can_leave_open`, `optional_site`, `requirements`), guarantees, PDK/circuit
/// digests, `declarations_digest`, `child_interfaces`, cell fingerprint, and
/// `unchecked` status.
pub fn canonical_public_bytes(iface: &PhysicalInterface) -> Result<Vec<u8>, InterfaceError> {
    let mut normalized = normalize(iface)?;
    if let Some(identity) = normalized.identity.as_option_mut() {
        identity.target_label.clear();
    }
    Ok(normalized.encode_to_vec())
}

/// Returns whether two [`PhysicalInterface`] values have identical canonical
/// public semantics (excluding only `identity.target_label`, after region
/// normalization).
pub fn same_public_interface(
    a: &PhysicalInterface,
    b: &PhysicalInterface,
) -> Result<bool, InterfaceError> {
    Ok(canonical_public_bytes(a)? == canonical_public_bytes(b)?)
}

/// Deterministic SHA-256 hex digest of `iface`, sensitive to target label,
/// policy, port group order, landmarks, guarantees, requirements, cell
/// fingerprint, PDK rules digest, declarations digest, and child interface
/// digests, and invariant to equivalent region subdivisions.
pub fn interface_digest(iface: &PhysicalInterface) -> String {
    let bytes = match canonical_bytes(iface) {
        Ok(bytes) => bytes,
        Err(_) => {
            let mut stripped = iface.clone();
            clear_unknown_fields_interface(&mut stripped);
            stripped.encode_to_vec()
        }
    };
    sha256_hex(&bytes)
}

/// Builds the producer-supplied [`ExpectedInterfaceIdentity`] for `iface`.
pub fn expected_identity_of(
    iface: &PhysicalInterface,
) -> Result<ExpectedInterfaceIdentity, InterfaceError> {
    let identity = iface
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing identity".to_string()))?;
    Ok(ExpectedInterfaceIdentity {
        target_label: identity.target_label.clone(),
        pdk: identity.pdk.clone(),
        interface_digest: interface_digest(iface),
        top_cell: identity.top_cell.clone(),
        cell_fingerprint: identity.cell_fingerprint.clone(),
        ..Default::default()
    })
}

/// Canonical `SourceHandle.handle` identifier for one `connect(...)`
/// requirement on `port`, keeping multiple active requirements on the same
/// port distinct regardless of declaration or canonicalization order.
pub fn connect_source_handle(port: &str, form: ConnectForm, site_keys: &[String]) -> String {
    let mut keys: Vec<&str> = site_keys.iter().map(String::as_str).collect();
    keys.sort_unstable();
    keys.dedup();
    let form_tag = match form {
        ConnectForm::CONNECT_FORM_ALL_OF => "all_of",
        ConnectForm::CONNECT_FORM_ANY_OF => "any_of",
        ConnectForm::CONNECT_FORM_UNSPECIFIED => "unspecified",
    };
    format!("{port}:{form_tag}:{}", keys.join(","))
}

/// Resolves a port's published requirements into concrete
/// [`ConnectRequirement`] choices (`any_of` / `all_of`) in declaration order,
/// preserving `WholeForwardRequirement.resolved_connects` across multi-level
/// forwarding chains.
pub fn resolve_port_connect_requirements(
    port: &InterfacePort,
    reqs: &[&Requirement],
) -> Vec<ConnectRequirement> {
    let mut out: Vec<ConnectRequirement> = Vec::new();
    let mut has_explicit = false;
    let active_keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();
    let active_set: HashSet<&str> = active_keys.iter().map(String::as_str).collect();

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                out.push((**c).clone());
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                has_explicit = true;
                if !fwd.resolved_connects.is_empty() {
                    out.extend(fwd.resolved_connects.iter().cloned());
                } else {
                    let forwarded_active: Vec<String> = fwd
                        .site_keys
                        .iter()
                        .filter(|k| active_set.contains(k.as_str()))
                        .cloned()
                        .collect();
                    if !forwarded_active.is_empty() {
                        out.push(ConnectRequirement {
                            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                            site_keys: forwarded_active,
                            ..Default::default()
                        });
                    }
                }
            }
            None => {}
        }
    }

    if !has_explicit && !active_keys.is_empty() {
        out.push(ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
            site_keys: active_keys,
            ..Default::default()
        });
    }
    out
}

/// Validates the structural invariants of a [`PhysicalInterface`].
pub fn validate_structure(iface: &PhysicalInterface) -> Result<(), InterfaceError> {
    if iface.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: iface.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if iface.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: iface.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }
    let identity = iface
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing identity".to_string()))?;
    if identity.target_label.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.target_label must be non-empty".to_string(),
        ));
    }
    if identity.pdk.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.pdk must be non-empty".to_string(),
        ));
    }
    if identity.top_cell.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.top_cell must be non-empty".to_string(),
        ));
    }
    if identity.cell_fingerprint.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.cell_fingerprint must be non-empty".to_string(),
        ));
    }
    let outline = iface
        .outline
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing outline".to_string()))?;
    if outline.x0 >= outline.x1 || outline.y0 >= outline.y1 {
        return Err(InterfaceError::Malformed(format!(
            "outline ({}, {})-({}, {}) is empty",
            outline.x0, outline.y0, outline.x1, outline.y1
        )));
    }
    let outline_rect = Rect::new(outline.x0, outline.y0, outline.x1, outline.y1);

    // Validate child interface digest entries.
    let mut child_fields = HashSet::new();
    for child in &identity.child_interfaces {
        if child.field.is_empty() {
            return Err(InterfaceError::Malformed(
                "identity.child_interfaces contains an entry with empty field".to_string(),
            ));
        }
        if !child_fields.insert(child.field.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate child field `{}` in identity.child_interfaces",
                child.field
            )));
        }
        if child.target_label.is_empty() || child.interface_digest.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "child interface entry `{}` is missing target_label or interface_digest",
                child.field
            )));
        }
    }

    // Validate landmarks.
    let mut landmarks: HashMap<&str, Axis> = HashMap::new();
    for landmark in &iface.landmarks {
        if landmark.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "landmark name must be non-empty".to_string(),
            ));
        }
        let axis = known_axis(landmark.axis).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "landmark `{}` has unspecified or unknown axis",
                landmark.name
            ))
        })?;
        if landmarks.insert(landmark.name.as_str(), axis).is_some() {
            return Err(InterfaceError::Malformed(format!(
                "duplicate landmark `{}`",
                landmark.name
            )));
        }
    }

    // Validate ports and sites.
    struct PortSites<'a> {
        all: HashSet<&'a str>,
        optional: HashSet<&'a str>,
        active: HashSet<&'a str>,
        site_count: usize,
    }
    let mut port_sites: HashMap<&str, PortSites<'_>> = HashMap::new();
    let mut sites_by_layer: HashMap<&str, Vec<(&str, &str, Region)>> = HashMap::new();
    let mut port_groups_seen: Vec<(String, Vec<String>)> = Vec::new();
    let mut closed_groups: HashSet<&str> = HashSet::new();
    let mut active_group: Option<&str> = None;

    for port in &iface.ports {
        if port.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "port name must be non-empty".to_string(),
            ));
        }
        if port_sites.contains_key(port.name.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate port `{}`",
                port.name
            )));
        }
        if port.group.is_empty() {
            if let Some(prev) = active_group.take() {
                closed_groups.insert(prev);
            }
        } else {
            let group = port.group.as_str();
            if active_group != Some(group) {
                if let Some(prev) = active_group.take() {
                    closed_groups.insert(prev);
                }
                if closed_groups.contains(group) {
                    return Err(InterfaceError::Malformed(format!(
                        "port group `{group}` is not a single contiguous run in ports"
                    )));
                }
                active_group = Some(group);
                port_groups_seen.push((group.to_string(), Vec::new()));
            }
            if let Some((_, members)) = port_groups_seen.last_mut() {
                members.push(port.name.clone());
            }
        }

        let mut site_keys = HashSet::new();
        let mut optional_sites = HashSet::new();
        let mut active_sites = HashSet::new();
        if port.single_unnamed_site {
            if port.sites.len() != 1 || !port.sites[0].key.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` has single_unnamed_site=true but does not have exactly one site \
                     with an empty key",
                    port.name
                )));
            }
        } else if !identity.unchecked && port.sites.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` must export at least one physical site",
                port.name
            )));
        }

        for site in &port.sites {
            if !port.single_unnamed_site && site.key.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` has single_unnamed_site=false but contains a site with an empty key",
                    port.name
                )));
            }
            if !site_keys.insert(site.key.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` defines duplicate site key `{}`",
                    port.name, site.key
                )));
            }
            if site.optional_site {
                optional_sites.insert(site.key.as_str());
            } else {
                active_sites.insert(site.key.as_str());
            }
            let region = validate_site(&port.name, site, outline_rect, !identity.unchecked)?;
            if !identity.unchecked {
                let same_layer = sites_by_layer.entry(site.layer.as_str()).or_default();
                for (prev_port, prev_key, prev_region) in same_layer.iter() {
                    if prev_region.overlaps_interior(&region) {
                        return Err(InterfaceError::Malformed(format!(
                            "port `{prev_port}` site `{prev_key}` and port `{}` site `{}` have \
                             intersecting interiors on layer `{}`",
                            port.name, site.key, site.layer
                        )));
                    }
                }
                same_layer.push((port.name.as_str(), site.key.as_str(), region));
            }
        }
        if !identity.unchecked && !port.sites.is_empty() && active_sites.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` marks every site as optional_site",
                port.name
            )));
        }
        port_sites.insert(
            port.name.as_str(),
            PortSites {
                all: site_keys,
                optional: optional_sites,
                active: active_sites,
                site_count: port.sites.len(),
            },
        );
    }

    // Validate port_groups match contiguous runs on ports in schematic order.
    let declared_groups: Vec<(String, Vec<String>)> = iface
        .port_groups
        .iter()
        .map(|g| (g.name.clone(), g.ports.clone()))
        .collect();
    if declared_groups != port_groups_seen {
        return Err(InterfaceError::Malformed(
            "port_groups do not match the contiguous port group runs and order of ports"
                .to_string(),
        ));
    }

    // Validate guarantees.
    let mut seen_abutment_edges: HashSet<i32> = HashSet::new();
    let mut seen_published_positions: HashSet<&str> = HashSet::new();
    let mut seen_mating_offers: HashSet<(&str, &str, i32)> = HashSet::new();
    for g in &iface.guarantees {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                if abut.edges.is_empty() {
                    return Err(InterfaceError::Malformed(
                        "abutment guarantee must specify at least one edge".to_string(),
                    ));
                }
                for edge in &abut.edges {
                    let known = known_edge(*edge).ok_or_else(|| {
                        InterfaceError::Malformed(
                            "abutment guarantee contains unspecified or unknown edge".to_string(),
                        )
                    })?;
                    if !seen_abutment_edges.insert(known as i32) {
                        return Err(InterfaceError::Malformed(
                            "abutment guarantee lists duplicate edge".to_string(),
                        ));
                    }
                }
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let Some(&landmark_axis) = landmarks.get(pos.landmark.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "published position references unknown local landmark `{}`",
                        pos.landmark
                    )));
                };
                let axis = known_axis(pos.axis).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "published position on `{}` has unspecified or unknown axis",
                        pos.landmark
                    ))
                })?;
                if axis != landmark_axis {
                    return Err(InterfaceError::Malformed(format!(
                        "published position on `{}` axis does not match landmark axis",
                        pos.landmark
                    )));
                }
                if !seen_published_positions.insert(pos.landmark.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate published position guarantee on landmark `{}`",
                        pos.landmark
                    )));
                }
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let Some(sites) = port_sites.get(offer.port.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown port `{}`",
                        offer.port
                    )));
                };
                if !sites.all.contains(offer.site_key.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown site `{}` on port `{}`",
                        offer.site_key, offer.port
                    )));
                }
                let side = known_edge(offer.side).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "mating offer on port `{}` has unspecified or unknown side",
                        offer.port
                    ))
                })?;
                if !seen_mating_offers.insert((
                    offer.port.as_str(),
                    offer.site_key.as_str(),
                    side as i32,
                )) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate mating offer guarantee on port `{}` site `{}` side {side:?}",
                        offer.port, offer.site_key
                    )));
                }
            }
            None => {
                return Err(InterfaceError::Malformed(
                    "guarantee has no kind set".to_string(),
                ));
            }
        }
    }

    // Validate requirements, per-port policy coverage, and non-redundancy.
    #[derive(Default)]
    struct PortPolicy<'a> {
        has_whole_forward: bool,
        has_resolved_whole_forward: bool,
        has_connect: bool,
        covered_sites: HashSet<&'a str>,
        choices: Vec<BTreeSet<&'a str>>,
    }
    let mut port_policies: HashMap<&str, PortPolicy<'_>> = HashMap::new();

    for req in &iface.requirements {
        let Some(sites) = port_sites.get(req.port.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "requirement references unknown port `{}`",
                req.port
            )));
        };
        if let Some(origin) = req.origin.as_option() {
            match &origin.source {
                Some(requirement_origin::Source::Own(_)) => {}
                Some(requirement_origin::Source::Child(child)) => {
                    if child.instance.is_empty() || child.child_port.is_empty() {
                        return Err(InterfaceError::Malformed(format!(
                            "child requirement origin on port `{}` must name instance and \
                             child_port",
                            req.port
                        )));
                    }
                }
                None => {
                    return Err(InterfaceError::Malformed(format!(
                        "requirement on port `{}` has empty origin",
                        req.port
                    )));
                }
            }
        }
        let policy = port_policies.entry(req.port.as_str()).or_default();
        match &req.kind {
            Some(requirement::Kind::Connect(connect)) => {
                let form = match connect.form.as_known() {
                    Some(
                        f @ (ConnectForm::CONNECT_FORM_ANY_OF | ConnectForm::CONNECT_FORM_ALL_OF),
                    ) => f,
                    _ => {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` has invalid form",
                            req.port
                        )));
                    }
                };
                if connect.site_keys.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "connect requirement on port `{}` has no site_keys",
                        req.port
                    )));
                }
                policy.has_connect = true;
                let mut seen_keys = HashSet::new();
                for key in &connect.site_keys {
                    if !sites.all.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` references unknown site `{key}`",
                            req.port
                        )));
                    }
                    if !seen_keys.insert(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` lists duplicate site `{key}`",
                            req.port
                        )));
                    }
                    if sites.optional.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` references optional site `{key}`",
                            req.port
                        )));
                    }
                    policy.covered_sites.insert(key.as_str());
                }
                match form {
                    ConnectForm::CONNECT_FORM_ALL_OF => {
                        for key in &connect.site_keys {
                            policy.choices.push(BTreeSet::from([key.as_str()]));
                        }
                    }
                    ConnectForm::CONNECT_FORM_ANY_OF => {
                        policy.choices.push(
                            connect
                                .site_keys
                                .iter()
                                .map(String::as_str)
                                .collect::<BTreeSet<&str>>(),
                        );
                    }
                    ConnectForm::CONNECT_FORM_UNSPECIFIED => unreachable!(),
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                if fwd.instance.is_empty() || fwd.child_port.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` must name instance and child_port",
                        req.port
                    )));
                }
                if policy.has_whole_forward {
                    return Err(InterfaceError::Malformed(format!(
                        "port `{}` declares duplicate whole_forward requirements",
                        req.port
                    )));
                }
                if fwd.site_keys.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` has no site_keys",
                        req.port
                    )));
                }
                policy.has_whole_forward = true;
                let mut seen_keys = HashSet::new();
                for key in &fwd.site_keys {
                    if !sites.all.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` references unknown site \
                             `{key}`",
                            req.port
                        )));
                    }
                    if !seen_keys.insert(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` lists duplicate site `{key}`",
                            req.port
                        )));
                    }
                }
                if seen_keys != sites.all {
                    let mut missing: Vec<&str> = sites
                        .all
                        .iter()
                        .copied()
                        .filter(|k| !seen_keys.contains(k))
                        .collect();
                    missing.sort_unstable();
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` does not cover all sites of the \
                         port (missing: {})",
                        req.port,
                        missing.join(", ")
                    )));
                }
                if let Some(origin) = req.origin.as_option() {
                    match &origin.source {
                        Some(requirement_origin::Source::Child(child))
                            if child.instance == fwd.instance
                                && child.child_port == fwd.child_port => {}
                        Some(requirement_origin::Source::Child(child)) => {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` forwards `{}.{}`, but \
                                 origin names `{}.{}`",
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                child.instance,
                                child.child_port
                            )));
                        }
                        _ => {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` forwarding `{}.{}` cannot \
                                 have a non-child origin",
                                req.port, fwd.instance, fwd.child_port
                            )));
                        }
                    }
                }
                if let Some(port_msg) = iface.ports.iter().find(|p| p.name == req.port) {
                    let port_key_order: Vec<&str> =
                        port_msg.sites.iter().map(|s| s.key.as_str()).collect();
                    let fwd_key_order: Vec<&str> =
                        fwd.site_keys.iter().map(String::as_str).collect();
                    if fwd_key_order != port_key_order {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` lists site_keys \
                             {fwd_key_order:?} out of port site declaration order \
                             {port_key_order:?}",
                            req.port
                        )));
                    }
                    for site in &port_msg.sites {
                        if site.origins.len() != 1 {
                            return Err(InterfaceError::Malformed(format!(
                                "site `{}` on whole_forward port `{}` (forwarding `{}.{}`) must \
                                 declare exactly one direct SiteOrigin (`{}.{}` site `{}`), found \
                                 {}",
                                site.key,
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                fwd.instance,
                                fwd.child_port,
                                site.key,
                                site.origins.len()
                            )));
                        }
                        let origin = &site.origins[0];
                        if origin.instance != fwd.instance
                            || origin.port != fwd.child_port
                            || origin.site_key != site.key
                        {
                            return Err(InterfaceError::Malformed(format!(
                                "site `{}` on whole_forward port `{}` (forwarding `{}.{}`) has \
                                 contradictory origin `{}.{}` site `{}`",
                                site.key,
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                origin.instance,
                                origin.port,
                                origin.site_key
                            )));
                        }
                    }
                }
                if !fwd.resolved_connects.is_empty() {
                    policy.has_resolved_whole_forward = true;
                    for connect in &fwd.resolved_connects {
                        let form = match connect.form.as_known() {
                            Some(
                                f @ (ConnectForm::CONNECT_FORM_ANY_OF
                                | ConnectForm::CONNECT_FORM_ALL_OF),
                            ) => f,
                            _ => {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` has resolved connect \
                                     with invalid form",
                                    req.port
                                )));
                            }
                        };
                        if connect.site_keys.is_empty() {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` has resolved connect with \
                                 no site_keys",
                                req.port
                            )));
                        }
                        let mut seen_resolved = HashSet::new();
                        for key in &connect.site_keys {
                            if !sites.all.contains(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     references unknown site `{key}`",
                                    req.port
                                )));
                            }
                            if !seen_resolved.insert(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     lists duplicate site `{key}`",
                                    req.port
                                )));
                            }
                            if sites.optional.contains(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     references optional site `{key}`",
                                    req.port
                                )));
                            }
                            policy.covered_sites.insert(key.as_str());
                        }
                        match form {
                            ConnectForm::CONNECT_FORM_ALL_OF => {
                                for key in &connect.site_keys {
                                    policy.choices.push(BTreeSet::from([key.as_str()]));
                                }
                            }
                            ConnectForm::CONNECT_FORM_ANY_OF => {
                                policy.choices.push(
                                    connect
                                        .site_keys
                                        .iter()
                                        .map(String::as_str)
                                        .collect::<BTreeSet<&str>>(),
                                );
                            }
                            ConnectForm::CONNECT_FORM_UNSPECIFIED => unreachable!(),
                        }
                    }
                }
            }
            None => {
                return Err(InterfaceError::Malformed(format!(
                    "requirement on port `{}` has no kind set",
                    req.port
                )));
            }
        }
    }

    for port in &iface.ports {
        let sites = &port_sites[port.name.as_str()];
        let policy = port_policies.get(port.name.as_str());
        if let Some(policy) = policy {
            if policy.has_whole_forward && policy.has_connect {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` mixes whole_forward and explicit connect requirements",
                    port.name
                )));
            }
            for i in 0..policy.choices.len() {
                for j in (i + 1)..policy.choices.len() {
                    let a = &policy.choices[i];
                    let b = &policy.choices[j];
                    if a.is_subset(b) || b.is_subset(a) {
                        let fmt_choice = |s: &BTreeSet<&str>| -> String {
                            s.iter().copied().collect::<Vec<_>>().join(", ")
                        };
                        return Err(InterfaceError::Malformed(format!(
                            "port `{}` has redundant connect choices [{}] and [{}]",
                            port.name,
                            fmt_choice(a),
                            fmt_choice(b)
                        )));
                    }
                }
            }
        }
        if !identity.unchecked && sites.site_count > 1 {
            let has_whole_forward = policy.is_some_and(|p| p.has_whole_forward);
            let has_resolved_wf = policy.is_some_and(|p| p.has_resolved_whole_forward);
            if !has_whole_forward || has_resolved_wf {
                let Some(policy) = policy.filter(|p| p.has_connect || p.has_resolved_whole_forward)
                else {
                    return Err(InterfaceError::Malformed(format!(
                        "multi-site port `{}` requires at least one connect requirement",
                        port.name
                    )));
                };
                let mut uncovered: Vec<&str> = sites
                    .active
                    .iter()
                    .copied()
                    .filter(|k| !policy.covered_sites.contains(k))
                    .collect();
                uncovered.sort_unstable();
                if !uncovered.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "multi-site port `{}` leaves active site(s) uncovered by connect \
                         requirements: {}",
                        port.name,
                        uncovered.join(", ")
                    )));
                }
            }
        }
    }

    Ok(())
}

fn validate_site(
    port_name: &str,
    site: &Site,
    outline: Rect,
    checked: bool,
) -> Result<Region, InterfaceError> {
    if site.layer.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has empty layer",
            site.key
        )));
    }
    let proto_region = site.region.as_option().ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has no region",
            site.key
        ))
    })?;
    let region =
        Region::from_proto_normalized(proto_region).map_err(|error| InterfaceError::Region {
            port: port_name.to_string(),
            site_key: site.key.clone(),
            error,
        })?;
    if region.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has an empty region",
            site.key
        )));
    }
    if checked && !region.is_connected() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` region is disconnected",
            site.key
        )));
    }
    if checked
        && let Some(bounds) = region.bounds()
        && (bounds.x0 < outline.x0
            || bounds.x1 > outline.x1
            || bounds.y0 < outline.y0
            || bounds.y1 > outline.y1)
    {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` region bounds {bounds} extend outside cell outline \
             {outline}",
            site.key
        )));
    }
    let straight_orientation = match site.straight_orientation.as_known() {
        Some(Axis::AXIS_UNSPECIFIED) => None,
        Some(axis @ (Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL)) => Some(axis),
        None => {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` has unknown straight_orientation ({})",
                site.key,
                site.straight_orientation.to_i32()
            )));
        }
    };
    if let Some(axis) = straight_orientation
        && !region.is_rectangle()
    {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` declares straight_orientation ({axis:?}) on a \
             non-rectangular region",
            site.key
        )));
    }
    let mut seen_origins: HashSet<(&str, &str, &str)> = HashSet::new();
    for origin in &site.origins {
        if origin.instance.is_empty() || origin.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` has an origin missing instance or port",
                site.key
            )));
        }
        if !seen_origins.insert((
            origin.instance.as_str(),
            origin.port.as_str(),
            origin.site_key.as_str(),
        )) {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` lists duplicate origin `{}.{}` site `{}`",
                site.key, origin.instance, origin.port, origin.site_key
            )));
        }
    }
    if let Some(designated) = site.designated.as_option() {
        let designated_axis =
            validate_designated(port_name, &site.key, designated, &region, outline)?;
        if let Some(axis) = straight_orientation
            && axis != designated_axis
        {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` straight_orientation ({axis:?}) contradicts \
                 designated conductor orientation ({designated_axis:?})",
                site.key
            )));
        }
    }
    Ok(region)
}

fn validate_designated(
    port_name: &str,
    site_key: &str,
    designated: &DesignatedConductor,
    region: &Region,
    outline: Rect,
) -> Result<Axis, InterfaceError> {
    let orientation = known_axis(designated.orientation).ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has unspecified or \
             unknown orientation"
        ))
    })?;
    if designated.x0 >= designated.x1 || designated.y0 >= designated.y1 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has empty bounds"
        )));
    }
    let strip = Rect::new(designated.x0, designated.y0, designated.x1, designated.y1);
    if !region.contains_rect(&strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` site `{site_key}` is not \
             contained in the site's region"
        )));
    }
    let maximal = region.maximal_strip(orientation, &strip);
    if maximal != Some(strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` site `{site_key}` is not the \
             maximal continuous full-width strip in the site's region (maximal is {maximal:?})"
        )));
    }
    if designated.mating_ends.len() > 2 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has more than 2 mating \
             ends"
        )));
    }
    let mut sides = HashSet::new();
    for end in &designated.mating_ends {
        let side = known_edge(end.side).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "designated conductor on port `{port_name}` site `{site_key}` has invalid mating \
                 end side"
            ))
        })?;
        let compatible = match orientation {
            Axis::AXIS_HORIZONTAL => matches!(side, port::Edge::LEFT | port::Edge::RIGHT),
            Axis::AXIS_VERTICAL => matches!(side, port::Edge::TOP | port::Edge::BOTTOM),
            Axis::AXIS_UNSPECIFIED => false,
        };
        if !compatible {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor mating end side does not match orientation on port \
                 `{port_name}` site `{site_key}`"
            )));
        }
        let reaches_outline = match side {
            port::Edge::LEFT => strip.x0 == outline.x0,
            port::Edge::RIGHT => strip.x1 == outline.x1,
            port::Edge::BOTTOM => strip.y0 == outline.y0,
            port::Edge::TOP => strip.y1 == outline.y1,
            _ => false,
        };
        if !reaches_outline {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor {strip} on port `{port_name}` site `{site_key}` offers \
                 mating end {side:?} that does not reach cell outline {outline}"
            )));
        }
        if !sides.insert(side as i32) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate mating end side on port `{port_name}` site `{site_key}`"
            )));
        }
    }
    if designated.mating_ends.iter().any(|end| end.continuable) {
        let (across, depth) = match orientation {
            Axis::AXIS_HORIZONTAL => (
                i128::from(strip.y1) - i128::from(strip.y0),
                i128::from(strip.x1) - i128::from(strip.x0),
            ),
            Axis::AXIS_VERTICAL => (
                i128::from(strip.x1) - i128::from(strip.x0),
                i128::from(strip.y1) - i128::from(strip.y0),
            ),
            Axis::AXIS_UNSPECIFIED => unreachable!(),
        };
        if 2 * depth < across {
            return Err(InterfaceError::Malformed(format!(
                "continuable designated conductor {strip} on port `{port_name}` site `{site_key}` \
                 has depth {depth} nm, less than half its width ({across} nm)"
            )));
        }
    }
    Ok(orientation)
}

/// Validates a child [`PhysicalInterface`] against its drawn [`Tree`] and the
/// producer-supplied [`ExpectedInterfaceIdentity`].
///
/// Rejects:
/// - unsupported format or semantics versions,
/// - malformed structure or invalid regions,
/// - any `ExternalGds` cell (`tree.external(0).is_some()`) or interface carrying
///   `identity.external_gds`, regardless of `identity.unchecked`,
/// - any non-`Geometry` top cell body,
/// - unchecked interfaces (`identity.unchecked == true`, including unmigrated
///   legacy projections),
/// - target label, PDK, or top cell mismatches (against both `expected` and
///   `tree`),
/// - stale PDK rules (`identity.pdk_rules_digest` vs `expected_pdk_rules_digest`
///   whenever `Some` is provided),
/// - stale cell fingerprints (verified against `cell_fingerprint::fingerprints`),
/// - digest mismatches (detecting swapped policies on identical geometry,
///   stale descriptors, changed group order, etc.).
pub fn validate_child_interface(
    iface: &PhysicalInterface,
    tree: &Tree,
    expected: &ExpectedInterfaceIdentity,
    expected_pdk_rules_digest: Option<&str>,
) -> Result<(), InterfaceError> {
    if iface.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: iface.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if iface.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: iface.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }
    let identity = iface
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing identity".to_string()))?;

    if identity.external_gds.as_option().is_some() || tree.external(0).is_some() {
        return Err(InterfaceError::UncheckedInterface {
            target_label: identity.target_label.clone(),
            detail: "external GDS projection cannot be used as a checked child interface"
                .to_string(),
        });
    }
    if !matches!(tree.message(0).body, Some(cell::Body::Geometry(_))) {
        return Err(InterfaceError::Malformed(format!(
            "top cell `{}` for {} must have Geometry body",
            tree.name(0),
            identity.target_label
        )));
    }
    if identity.unchecked {
        return Err(InterfaceError::UncheckedInterface {
            target_label: identity.target_label.clone(),
            detail:
                "legacy/unmigrated interface is unchecked and cannot satisfy a checked consumer"
                    .to_string(),
        });
    }

    validate_structure(iface)?;
    require_resolved_whole_forwards(iface)?;

    if expected.target_label.is_empty()
        || expected.pdk.is_empty()
        || expected.top_cell.is_empty()
        || expected.cell_fingerprint.is_empty()
        || expected.interface_digest.is_empty()
    {
        return Err(InterfaceError::Malformed(
            "ExpectedInterfaceIdentity must set target_label, pdk, top_cell, cell_fingerprint, \
             and interface_digest"
                .to_string(),
        ));
    }

    if identity.target_label != expected.target_label {
        return Err(InterfaceError::IdentityMismatch(format!(
            "target_label {:?} does not match expected {:?}",
            identity.target_label, expected.target_label
        )));
    }
    if identity.pdk != expected.pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "interface for {} is on PDK {:?}, expected {:?}",
            identity.target_label, identity.pdk, expected.pdk
        )));
    }
    if tree.library().pdk != expected.pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "library for {} is drawn on PDK {:?}, expected {:?}",
            identity.target_label,
            tree.library().pdk,
            expected.pdk
        )));
    }
    if identity.top_cell != expected.top_cell {
        return Err(InterfaceError::IdentityMismatch(format!(
            "interface for {} names top_cell {:?}, expected {:?}",
            identity.target_label, identity.top_cell, expected.top_cell
        )));
    }
    if tree.library().top != expected.top_cell {
        return Err(InterfaceError::IdentityMismatch(format!(
            "library for {} has top cell {:?}, expected {:?}",
            identity.target_label,
            tree.library().top,
            expected.top_cell
        )));
    }

    let actual_fingerprint = top_cell_fingerprint(tree)?;
    if identity.cell_fingerprint != actual_fingerprint {
        return Err(InterfaceError::IdentityMismatch(format!(
            "stale cell_fingerprint in interface for {}: interface has {}, drawn library has {}",
            identity.target_label, identity.cell_fingerprint, actual_fingerprint
        )));
    }
    if expected.cell_fingerprint != actual_fingerprint {
        return Err(InterfaceError::IdentityMismatch(format!(
            "expected cell_fingerprint for {} is {}, but drawn library has {}",
            identity.target_label, expected.cell_fingerprint, actual_fingerprint
        )));
    }

    let actual_digest = interface_digest(iface);
    if actual_digest != expected.interface_digest {
        return Err(InterfaceError::IdentityMismatch(format!(
            "interface_digest for {} is {}, expected {} (policy, declarations, descriptor, or \
             child interface changed)",
            identity.target_label, actual_digest, expected.interface_digest
        )));
    }

    if let Some(expected_pdk_digest) = expected_pdk_rules_digest {
        if identity.pdk_rules_digest.is_empty() {
            return Err(InterfaceError::IdentityMismatch(format!(
                "interface for {} is missing pdk_rules_digest",
                identity.target_label
            )));
        }
        if identity.pdk_rules_digest != expected_pdk_digest {
            return Err(InterfaceError::IdentityMismatch(format!(
                "pdk_rules_digest for {} is {}, expected {} (PDK descriptor changed)",
                identity.target_label, identity.pdk_rules_digest, expected_pdk_digest
            )));
        }
    }

    Ok(())
}

/// Whether `status` represents a passing check verdict admissible in a
/// published `InterfaceReport` (`PASSED`, `SATISFIED_LOCALLY`,
/// `COVERED_BY_REQUIREMENT`, or `DELIBERATELY_UNUSED`).
fn is_passing_check_status(status: EnumValue<InterfaceCheckStatus>) -> bool {
    matches!(
        status.as_known(),
        Some(
            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                | InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY
                | InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT
                | InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED
        )
    )
}

/// Publishing gate run by the separate validation action
/// (`LedarePhysicalInterfaceValidate`): verifies `candidate` and `report`
/// against the drawn `tree`, the current `pdk_rules_digest`, and optional
/// `expected` identity, returning the canonical normalized [`PhysicalInterface`]
/// ONLY on success.
///
/// Unconditionally requires:
/// - matching schema format and semantics versions,
/// - valid canonical structure and non-empty regions,
/// - `report.checked == true`, `report.passed == true`, and
///   `!candidate.identity.unchecked`,
/// - `cell::Body::Geometry` top cell (refusing `ExternalGds` and unset bodies),
///   and `!candidate.identity.external_gds.is_set()`,
/// - `report.candidate_digest == interface_digest(&normalized)` so any
///   post-emission mutation to any candidate field is rejected,
/// - `candidate.identity.pdk_rules_digest == pdk_rules_digest` (non-empty),
/// - matching `top_cell`, `pdk`, `cell_fingerprint`, and optional `expected`.
pub fn validate_for_publication(
    candidate: &PhysicalInterface,
    report: &InterfaceReport,
    tree: &Tree,
    pdk_rules_digest: &str,
    expected: Option<&ExpectedInterfaceIdentity>,
) -> Result<PhysicalInterface, InterfaceError> {
    if pdk_rules_digest.is_empty() {
        return Err(InterfaceError::Malformed(
            "expected pdk_rules_digest must be non-empty".to_string(),
        ));
    }
    if report.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: report.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if report.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: report.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }

    let normalized = normalize(candidate)?;

    if normalized.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: normalized.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if normalized.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: normalized.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }

    let cand_id = normalized
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("candidate missing identity".to_string()))?;
    let mut rep_id = report
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::ReportRejected("report missing identity".to_string()))?
        .clone();
    clear_unknown_fields_identity(&mut rep_id);

    if *cand_id != rep_id {
        return Err(InterfaceError::ReportRejected(format!(
            "report identity for {} does not match candidate interface identity",
            cand_id.target_label
        )));
    }

    if cand_id.external_gds.as_option().is_some() || tree.external(0).is_some() {
        return Err(InterfaceError::UncheckedInterface {
            target_label: cand_id.target_label.clone(),
            detail: "external GDS projection is unchecked and cannot be published".to_string(),
        });
    }
    if !matches!(tree.message(0).body, Some(cell::Body::Geometry(_))) {
        return Err(InterfaceError::Malformed(format!(
            "top cell `{}` for {} must have Geometry body",
            tree.name(0),
            cand_id.target_label
        )));
    }

    if cand_id.unchecked || !report.checked {
        return Err(InterfaceError::UncheckedInterface {
            target_label: cand_id.target_label.clone(),
            detail: "interface publication requires checked=true and unchecked=false".to_string(),
        });
    }

    validate_structure(&normalized)?;
    require_resolved_whole_forwards(&normalized)?;
    if !report.passed {
        return Err(InterfaceError::ReportRejected(format!(
            "interface checks failed for {}: {}",
            cand_id.target_label, report.summary
        )));
    }
    if let Some(entry) = report
        .entries
        .iter()
        .find(|e| !is_passing_check_status(e.status))
    {
        return Err(InterfaceError::ReportRejected(format!(
            "report for {} claims passed=true but contains non-passing entry `{}` ({:?})",
            cand_id.target_label, entry.key, entry.status
        )));
    }

    let actual_digest = interface_digest(&normalized);
    if report.candidate_digest.is_empty() {
        return Err(InterfaceError::ReportRejected(format!(
            "report for {} is missing candidate_digest",
            cand_id.target_label
        )));
    }
    if report.candidate_digest != actual_digest {
        return Err(InterfaceError::ReportRejected(format!(
            "report candidate_digest {} for {} does not match candidate interface_digest {}",
            report.candidate_digest, cand_id.target_label, actual_digest
        )));
    }

    if cand_id.pdk_rules_digest.is_empty() {
        return Err(InterfaceError::IdentityMismatch(format!(
            "candidate for {} is missing pdk_rules_digest",
            cand_id.target_label
        )));
    }
    if cand_id.pdk_rules_digest != pdk_rules_digest {
        return Err(InterfaceError::IdentityMismatch(format!(
            "candidate pdk_rules_digest {} for {} does not match current PDK descriptor digest {}",
            cand_id.pdk_rules_digest, cand_id.target_label, pdk_rules_digest
        )));
    }

    if tree.library().top != cand_id.top_cell {
        return Err(InterfaceError::IdentityMismatch(format!(
            "candidate top_cell {:?} does not match library top {:?}",
            cand_id.top_cell,
            tree.library().top
        )));
    }
    if tree.library().pdk != cand_id.pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "candidate pdk {:?} does not match library pdk {:?}",
            cand_id.pdk,
            tree.library().pdk
        )));
    }
    let actual_fingerprint = top_cell_fingerprint(tree)?;
    if cand_id.cell_fingerprint != actual_fingerprint {
        return Err(InterfaceError::IdentityMismatch(format!(
            "candidate cell_fingerprint {} does not match library fingerprint {}",
            cand_id.cell_fingerprint, actual_fingerprint
        )));
    }

    if let Some(expected) = expected {
        if cand_id.target_label != expected.target_label {
            return Err(InterfaceError::IdentityMismatch(format!(
                "candidate target_label {:?} does not match expected {:?}",
                cand_id.target_label, expected.target_label
            )));
        }
        if cand_id.pdk != expected.pdk {
            return Err(InterfaceError::IdentityMismatch(format!(
                "candidate pdk {:?} does not match expected {:?}",
                cand_id.pdk, expected.pdk
            )));
        }
        if cand_id.top_cell != expected.top_cell {
            return Err(InterfaceError::IdentityMismatch(format!(
                "candidate top_cell {:?} does not match expected {:?}",
                cand_id.top_cell, expected.top_cell
            )));
        }
        if cand_id.cell_fingerprint != expected.cell_fingerprint {
            return Err(InterfaceError::IdentityMismatch(format!(
                "candidate cell_fingerprint {} does not match expected {}",
                cand_id.cell_fingerprint, expected.cell_fingerprint
            )));
        }
        if actual_digest != expected.interface_digest {
            return Err(InterfaceError::IdentityMismatch(format!(
                "candidate interface_digest {} does not match expected {}",
                actual_digest, expected.interface_digest
            )));
        }
    }

    Ok(normalized)
}

/// Projects an `ExternalGds` top cell into an explicitly **unchecked**
/// `(PhysicalInterface, InterfaceReport)` pair for inspection.
///
/// Reads `ExternalGds.pins` via [`cell_box::pins`], preserving every declared
/// pin rectangle, layer, net, and GDS identity (`gds_cell`, `gds_digest`,
/// `cell_fingerprint`). Marks `identity.unchecked = true` and
/// `report.checked = false`, `report.passed = false`. Both
/// [`validate_child_interface`] and [`validate_for_publication`] explicitly
/// refuse this unchecked projection.
pub fn project_external_gds(
    tree: &Tree,
    target_label: &str,
    pdk: &str,
) -> Result<(PhysicalInterface, InterfaceReport), InterfaceError> {
    let Some((gds_bytes, gds_cell)) = tree.external(0) else {
        return Err(InterfaceError::ExternalGds(format!(
            "top cell `{}` is not an ExternalGds cell",
            tree.name(0)
        )));
    };
    if target_label.is_empty() {
        return Err(InterfaceError::Malformed(
            "target_label must be non-empty".to_string(),
        ));
    }
    if pdk.is_empty() {
        return Err(InterfaceError::Malformed(
            "pdk must be non-empty".to_string(),
        ));
    }
    if tree.library().pdk != pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "external GDS cell library is on PDK {:?}, expected {:?}",
            tree.library().pdk,
            pdk
        )));
    }

    let bounds = bbox(tree).map_err(InterfaceError::Bbox)?;
    let cell_fp = top_cell_fingerprint(tree)?;
    let gds_digest = sha256_hex(gds_bytes);
    let pins = cell_box::pins(tree, 0);

    // Group declared pins by net in first-seen order without merging or
    // inferring grouping, preserving every declared pin rectangle and layer.
    let mut net_order: Vec<&str> = Vec::new();
    let mut by_net: BTreeMap<&str, Vec<(&str, Rect)>> = BTreeMap::new();
    for pin in pins {
        let rect = cell_tree::rect(pin.rect.as_option());
        let entry = by_net.entry(pin.net.as_str()).or_insert_with(|| {
            net_order.push(pin.net.as_str());
            Vec::new()
        });
        entry.push((pin.layer.as_str(), rect));
    }

    let mut ports = Vec::with_capacity(net_order.len());
    for net in net_order {
        let net_pins = &by_net[net];
        let single_unnamed_site = net_pins.len() == 1;
        let mut sites = Vec::with_capacity(net_pins.len());
        for (idx, &(layer, rect)) in net_pins.iter().enumerate() {
            let key = if single_unnamed_site {
                String::new()
            } else {
                format!("pin_{idx}")
            };
            let region = Region::from_rects([rect]).map_err(|error| InterfaceError::Region {
                port: net.to_string(),
                site_key: key.clone(),
                error,
            })?;
            sites.push(Site {
                key,
                layer: layer.to_string(),
                region: MessageField::some(region.to_proto()),
                ..Default::default()
            });
        }
        ports.push(InterfacePort {
            name: net.to_string(),
            single_unnamed_site,
            sites,
            ..Default::default()
        });
    }

    let identity = InterfaceIdentity {
        target_label: target_label.to_string(),
        pdk: pdk.to_string(),
        top_cell: tree.name(0).to_string(),
        cell_fingerprint: cell_fp,
        unchecked: true,
        external_gds: MessageField::some(ExternalGdsIdentity {
            gds_cell: gds_cell.to_string(),
            gds_digest: gds_digest.clone(),
            ..Default::default()
        }),
        ..Default::default()
    };

    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(identity.clone()),
        outline: MessageField::some(proto_rect(bounds)),
        ports,
        ..Default::default()
    };

    let candidate_digest = interface_digest(&iface);
    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(identity),
        passed: false,
        checked: false,
        candidate_digest,
        summary: format!(
            "unchecked ExternalGds projection of cell `{gds_cell}` (sha256:{gds_digest}); \
             cannot establish grouping, internal wiring, or provenance"
        ),
        entries: vec![InterfaceCheckEntry {
            key: format!("external_gds:{gds_cell}"),
            kind: EnumValue::from(
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_EXTERNAL_PROJECTION,
            ),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED),
            witnesses: vec![MeasuredWitness {
                label: "declared_pins".to_string(),
                unit: "count".to_string(),
                actual: pins.len() as i64,
                requested: 0,
                detail: format!("gds_cell={gds_cell}, gds_digest={gds_digest}"),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    Ok((iface, report))
}

/// Converts a [`geometry::Rect`] to a protobuf [`ProtoRect`].
pub fn proto_rect(rect: Rect) -> ProtoRect {
    ProtoRect {
        x0: rect.x0,
        y0: rect.y0,
        x1: rect.x1,
        y1: rect.y1,
        ..Default::default()
    }
}

/// Top cell (cell 0) deterministic fingerprint via `cell_fingerprint::fingerprints`.
pub fn top_cell_fingerprint(tree: &Tree) -> Result<String, InterfaceError> {
    let prints = tree_fingerprints(tree)?;
    prints
        .into_iter()
        .next()
        .ok_or_else(|| InterfaceError::Malformed("tree has no top cell".to_string()))
}

/// Computes deterministic bottom-up fingerprints for every cell in `tree` once.
pub fn tree_fingerprints(tree: &Tree) -> Result<Vec<String>, InterfaceError> {
    cell_fingerprint::fingerprints(tree).map_err(InterfaceError::Fingerprint)
}

/// One direct placed non-subcell child instance embedded in a parent's drawn
/// [`Tree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedChildInstance {
    pub cell_name: String,
    pub cell_fingerprint: String,
    pub transform: Transform,
}

/// Result of walking cell `0`'s placed non-subcell child instances in a
/// [`Tree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedChildInstances {
    /// Map from placed non-subcell instance name to embedded cell name,
    /// bottom-up subtree fingerprint, and accumulated transform into cell `0`.
    pub instances: BTreeMap<String, EmbeddedChildInstance>,
    /// Sorted unique instance names encountered more than once across subcells.
    pub duplicates: Vec<String>,
}

/// Walks cell `0`'s placed non-subcell instances in `tree`, recursing only into
/// `Geometry` cells marked `subcell == true`, handling `ExternalGds` (and unset
/// cell bodies) without panicking, and detecting duplicate placed non-subcell
/// instance names.
///
/// `fingerprints` must be computed once from `tree` via [`tree_fingerprints`].
pub fn placed_child_instances(tree: &Tree, fingerprints: &[String]) -> PlacedChildInstances {
    let mut instances: BTreeMap<String, EmbeddedChildInstance> = BTreeMap::new();
    let mut duplicates: Vec<String> = Vec::new();
    if tree.cells().is_empty() {
        return PlacedChildInstances {
            instances,
            duplicates,
        };
    }

    let identity = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut stack: Vec<(usize, usize, Transform)> = vec![(0, 0, identity)];
    while let Some((cell_idx, next_idx, cur_tf)) = stack.last_mut() {
        let cur_cell = *cell_idx;
        let parent_tf = *cur_tf;
        if !matches!(tree.message(cur_cell).body, Some(cell::Body::Geometry(_))) {
            stack.pop();
            continue;
        }
        let placed = &tree.cells()[cur_cell].instances;
        let Some(inst) = placed.get(*next_idx) else {
            stack.pop();
            continue;
        };
        *next_idx += 1;
        let child_idx = inst.cell;
        let child_tf = inst
            .transform
            .checked_then(&parent_tf)
            .unwrap_or(inst.transform);
        let is_subcell = matches!(
            &tree.message(child_idx).body,
            Some(cell::Body::Geometry(geom)) if geom.subcell
        );
        if is_subcell {
            stack.push((child_idx, 0, child_tf));
        } else if instances.contains_key(&inst.name) {
            if !duplicates.contains(&inst.name) {
                duplicates.push(inst.name.clone());
            }
        } else {
            instances.insert(
                inst.name.clone(),
                EmbeddedChildInstance {
                    cell_name: tree.name(child_idx).to_string(),
                    cell_fingerprint: fingerprints.get(child_idx).cloned().unwrap_or_default(),
                    transform: child_tf,
                },
            );
        }
    }

    duplicates.sort();
    PlacedChildInstances {
        instances,
        duplicates,
    }
}

fn known_axis(value: EnumValue<Axis>) -> Option<Axis> {
    match value.as_known() {
        Some(Axis::AXIS_HORIZONTAL) => Some(Axis::AXIS_HORIZONTAL),
        Some(Axis::AXIS_VERTICAL) => Some(Axis::AXIS_VERTICAL),
        _ => None,
    }
}

fn known_edge(value: EnumValue<port::Edge>) -> Option<port::Edge> {
    match value.as_known() {
        Some(
            edge @ (port::Edge::TOP | port::Edge::BOTTOM | port::Edge::LEFT | port::Edge::RIGHT),
        ) => Some(edge),
        _ => None,
    }
}

fn clear_unknown_fields_identity(identity: &mut InterfaceIdentity) {
    identity.__buffa_unknown_fields.clear();
    for child in &mut identity.child_interfaces {
        child.__buffa_unknown_fields.clear();
    }
    if let Some(ext) = identity.external_gds.as_option_mut() {
        ext.__buffa_unknown_fields.clear();
    }
}

/// Strips all protobuf unknown fields recursively from `iface` without
/// normalizing regions so raw declaration hashing cannot fail on invalid
/// regions.
pub fn clear_unknown_fields_interface(iface: &mut PhysicalInterface) {
    iface.__buffa_unknown_fields.clear();
    if let Some(identity) = iface.identity.as_option_mut() {
        clear_unknown_fields_identity(identity);
    }
    if let Some(outline) = iface.outline.as_option_mut() {
        outline.__buffa_unknown_fields.clear();
    }
    for group in &mut iface.port_groups {
        group.__buffa_unknown_fields.clear();
    }
    for landmark in &mut iface.landmarks {
        landmark.__buffa_unknown_fields.clear();
    }
    for port in &mut iface.ports {
        port.__buffa_unknown_fields.clear();
        for site in &mut port.sites {
            site.__buffa_unknown_fields.clear();
            if let Some(region) = site.region.as_option_mut() {
                region.__buffa_unknown_fields.clear();
                for slab in &mut region.slabs {
                    slab.__buffa_unknown_fields.clear();
                    for iv in &mut slab.y_intervals {
                        iv.__buffa_unknown_fields.clear();
                    }
                }
            }
            if let Some(des) = site.designated.as_option_mut() {
                des.__buffa_unknown_fields.clear();
                for end in &mut des.mating_ends {
                    end.__buffa_unknown_fields.clear();
                }
            }
            for origin in &mut site.origins {
                origin.__buffa_unknown_fields.clear();
            }
        }
    }
    for g in &mut iface.guarantees {
        g.__buffa_unknown_fields.clear();
        match &mut g.kind {
            Some(guarantee::Kind::Abutment(a)) => a.__buffa_unknown_fields.clear(),
            Some(guarantee::Kind::PublishedPosition(p)) => p.__buffa_unknown_fields.clear(),
            Some(guarantee::Kind::MatingOffer(m)) => m.__buffa_unknown_fields.clear(),
            None => {}
        }
    }
    for r in &mut iface.requirements {
        r.__buffa_unknown_fields.clear();
        if let Some(origin) = r.origin.as_option_mut() {
            origin.__buffa_unknown_fields.clear();
            match &mut origin.source {
                Some(requirement_origin::Source::Own(o)) => o.__buffa_unknown_fields.clear(),
                Some(requirement_origin::Source::Child(c)) => c.__buffa_unknown_fields.clear(),
                None => {}
            }
        }
        match &mut r.kind {
            Some(requirement::Kind::Connect(c)) => c.__buffa_unknown_fields.clear(),
            Some(requirement::Kind::WholeForward(w)) => {
                w.__buffa_unknown_fields.clear();
                for c in &mut w.resolved_connects {
                    c.__buffa_unknown_fields.clear();
                }
            }
            None => {}
        }
    }
}

fn require_resolved_whole_forwards(iface: &PhysicalInterface) -> Result<(), InterfaceError> {
    for req in &iface.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind
            && fwd.resolved_connects.is_empty()
        {
            return Err(InterfaceError::Malformed(format!(
                "whole_forward requirement on port `{}` is missing resolved_connects",
                req.port
            )));
        }
    }
    Ok(())
}

fn check_proto_rect(rect: Option<&ProtoRect>, ctx: &str) -> Result<Rect, InterfaceError> {
    let Some(r) = rect else {
        return Err(InterfaceError::Malformed(format!("{ctx}: missing rect")));
    };
    Rect::checked(r.x0, r.y0, r.x1, r.y1)
        .map_err(|_| InterfaceError::Malformed(format!("{ctx}: empty rect")))
}

fn check_shape_reference(
    shapes: &[cell_rust_proto::ledare::Shape],
    shape_index: u32,
    layer: &str,
    net: &str,
    rect: Option<&ProtoRect>,
    scope: &str,
    ctx: &str,
) -> Result<(), InterfaceError> {
    let expected_rect = check_proto_rect(rect, ctx)?;
    let idx = shape_index as usize;
    let Some(shape) = shapes.get(idx) else {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} out of bounds (cell has {} shapes)",
            shapes.len()
        )));
    };
    let actual_rect = cell_tree::rect(shape.rect.as_option());
    if shape.layer != layer {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} layer {:?} does not match cell shape layer {:?}",
            layer, shape.layer
        )));
    }
    if shape.net != net {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} net {:?} does not match cell shape net {:?}",
            net, shape.net
        )));
    }
    if actual_rect != expected_rect {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} rect {expected_rect} does not match cell shape rect \
             {actual_rect}"
        )));
    }
    if shape.scope != scope {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} scope {:?} does not match cell shape scope {:?}",
            scope, shape.scope
        )));
    }
    Ok(())
}

/// Validates index, geometry, scope, identity, and placement integrity of
/// `bindings` against the drawn cell library `tree`.
///
/// Every `shape_index` must be in bounds of the top cell's `shapes` and match
/// its `(layer, net, rect, scope)`; every `pin_index` must be in bounds of the
/// top cell's `pins` and match its `(net, layer, rect, scope)`; every
/// `contribution_id` referenced by `site_backings` must exist on the same net;
/// and `instances` must match all placed non-subcell child instances in `tree`.
pub fn validate_drawing_bindings(
    bindings: &DrawingBindings,
    tree: &Tree,
) -> Result<(), InterfaceError> {
    validate_drawing_bindings_inner(bindings, tree, false)
}

/// Validates an unmerged private subcell's [`DrawingBindings`] against its
/// drawn `tree`, permitting unmerged `flattened_subcells`, unresolved subcell
/// `child_pin_index` placeholders, and schematic child placements whose
/// `PlacedInstanceBinding`s reside in those not-yet-merged subcells.
pub(crate) fn validate_unmerged_drawing_bindings(
    bindings: &DrawingBindings,
    tree: &Tree,
) -> Result<(), InterfaceError> {
    validate_drawing_bindings_inner(bindings, tree, true)
}

fn validate_drawing_bindings_inner(
    bindings: &DrawingBindings,
    tree: &Tree,
    allow_unmerged_subcells: bool,
) -> Result<(), InterfaceError> {
    if bindings.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: bindings.format_version,
            expected: FORMAT_VERSION,
        });
    }
    let id = bindings.identity.as_option().ok_or_else(|| {
        InterfaceError::Malformed("DrawingBindings is missing identity".to_string())
    })?;
    if id.top_cell != tree.library().top {
        return Err(InterfaceError::IdentityMismatch(format!(
            "DrawingBindings top_cell {:?} does not match cell library top {:?}",
            id.top_cell,
            tree.library().top
        )));
    }
    if id.pdk != tree.library().pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "DrawingBindings pdk {:?} does not match cell library pdk {:?}",
            id.pdk,
            tree.library().pdk
        )));
    }
    if tree.cells().is_empty() {
        return Err(InterfaceError::Malformed(
            "drawn cell library has no top cell".to_string(),
        ));
    }
    if !allow_unmerged_subcells && !bindings.flattened_subcells.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "DrawingBindings contains {} unmerged flattened_subcells entry(ies); merge subcell \
             bindings before validation or emission",
            bindings.flattened_subcells.len()
        )));
    }
    let Some(cell::Body::Geometry(geom)) = &tree.message(0).body else {
        return Err(InterfaceError::Malformed(format!(
            "top cell {:?} does not have a Geometry body",
            tree.library().top
        )));
    };

    for (i, handle) in bindings.source_handles.iter().enumerate() {
        if handle.handle.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "source_handles[{i}]: handle must be non-empty"
            )));
        }
        match handle.orientation.as_known() {
            Some(Axis::AXIS_UNSPECIFIED | Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL) => {}
            _ => {
                return Err(InterfaceError::Malformed(format!(
                    "source_handles[{i}] ({}): unknown orientation {}",
                    handle.handle,
                    handle.orientation.to_i32()
                )));
            }
        }
        if let Some(loc) = handle.location.as_option()
            && loc.end_line > 0
            && (loc.line > loc.end_line
                || (loc.line == loc.end_line && loc.end_column > 0 && loc.column > loc.end_column))
        {
            return Err(InterfaceError::Malformed(format!(
                "source_handles[{i}] ({}): inverted source location {}:{}-{}:{}",
                handle.handle, loc.line, loc.column, loc.end_line, loc.end_column
            )));
        }
    }

    let mut contribution_nets: HashMap<&str, &str> =
        HashMap::with_capacity(bindings.run_contributions.len());
    let mut contribution_shapes: HashMap<&str, u32> =
        HashMap::with_capacity(bindings.run_contributions.len());
    for (i, contrib) in bindings.run_contributions.iter().enumerate() {
        let ctx = format!("run_contributions[{i}] ({})", contrib.contribution_id);
        if contrib.contribution_id.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "run_contributions[{i}]: contribution_id must be non-empty"
            )));
        }
        if contribution_nets
            .insert(contrib.contribution_id.as_str(), contrib.net.as_str())
            .is_some()
        {
            return Err(InterfaceError::Malformed(format!(
                "run_contributions[{i}]: duplicate contribution_id {:?}",
                contrib.contribution_id
            )));
        }
        contribution_shapes.insert(contrib.contribution_id.as_str(), contrib.shape_index);
        match contrib.kind.as_known() {
            Some(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED) | None => {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: invalid ContributionKind {}",
                    contrib.kind.to_i32()
                )));
            }
            Some(_) => {}
        }
        let mut seen_segs: HashSet<&str> = HashSet::with_capacity(contrib.segment_handles.len());
        for (j, seg) in contrib.segment_handles.iter().enumerate() {
            if seg.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: segment_handles[{j}] must be non-empty"
                )));
            }
            if !seen_segs.insert(seg.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: duplicate segment handle {seg:?}"
                )));
            }
        }
        check_shape_reference(
            &geom.shapes,
            contrib.shape_index,
            &contrib.layer,
            &contrib.net,
            contrib.rect.as_option(),
            &contrib.scope,
            &ctx,
        )?;
    }

    for (i, owner) in bindings.layer_ownership.iter().enumerate() {
        let ctx = format!("layer_ownership[{i}]");
        if owner.is_via_cut && owner.is_via_pad {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: cannot set both is_via_cut and is_via_pad"
            )));
        }
        check_shape_reference(
            &geom.shapes,
            owner.shape_index,
            &owner.layer,
            &owner.net,
            owner.rect.as_option(),
            &owner.scope,
            &ctx,
        )?;
    }

    let mut piece_ids: HashSet<&str> = HashSet::with_capacity(bindings.terminal_pieces.len());
    for (i, piece) in bindings.terminal_pieces.iter().enumerate() {
        let ctx = format!("terminal_pieces[{i}] ({})", piece.piece_id);
        if piece.piece_id.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "terminal_pieces[{i}]: piece_id must be non-empty"
            )));
        }
        if !piece_ids.insert(piece.piece_id.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "terminal_pieces[{i}]: duplicate piece_id {:?}",
                piece.piece_id
            )));
        }
        if piece.terminal.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: terminal must be non-empty"
            )));
        }
        if piece.endpoints.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: endpoints must be non-empty"
            )));
        }
        for (j, ep) in piece.endpoints.iter().enumerate() {
            if ep.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: endpoints[{j}] must be non-empty"
                )));
            }
            if j > 0 && piece.endpoints[j - 1] >= *ep {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: endpoints must be strictly sorted and unique ({:?} >= {:?})",
                    piece.endpoints[j - 1],
                    ep
                )));
            }
        }
        check_shape_reference(
            &geom.shapes,
            piece.shape_index,
            &piece.layer,
            &piece.net,
            piece.rect.as_option(),
            &piece.scope,
            &ctx,
        )?;
    }

    for (i, fin) in bindings.finishing_provenance.iter().enumerate() {
        let ctx = format!("finishing_provenance[{i}]");
        match fin.kind.as_known() {
            Some(FinishingKind::FINISHING_KIND_UNSPECIFIED) | None => {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: invalid FinishingKind {}",
                    fin.kind.to_i32()
                )));
            }
            Some(_) => {}
        }
        check_shape_reference(
            &geom.shapes,
            fin.shape_index,
            &fin.layer,
            &fin.net,
            fin.rect.as_option(),
            &fin.scope,
            &ctx,
        )?;
        if let Some(orig_idx) = fin.origin_shape_index {
            if orig_idx == fin.shape_index {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: origin_shape_index {orig_idx} cannot equal shape_index"
                )));
            }
            let Some(orig_shape) = geom.shapes.get(orig_idx as usize) else {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: origin_shape_index {orig_idx} out of bounds (cell has {} shapes)",
                    geom.shapes.len()
                )));
            };
            if orig_shape.net != fin.net {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: origin_shape_index {orig_idx} net {:?} does not match finishing net \
                     {:?}",
                    orig_shape.net, fin.net
                )));
            }
        }
        if !fin.origin_contribution_id.is_empty() {
            let Some(&orig_net) = contribution_nets.get(fin.origin_contribution_id.as_str()) else {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: references unknown origin_contribution_id {:?}",
                    fin.origin_contribution_id
                )));
            };
            if orig_net != fin.net {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: origin_contribution_id {:?} is on net {orig_net:?}, expected {:?}",
                    fin.origin_contribution_id, fin.net
                )));
            }
            if let Some(orig_idx) = fin.origin_shape_index
                && let Some(&contrib_shape) =
                    contribution_shapes.get(fin.origin_contribution_id.as_str())
                && contrib_shape != orig_idx
            {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: origin_contribution_id {:?} targets shape_index {contrib_shape}, \
                     expected origin_shape_index {orig_idx}",
                    fin.origin_contribution_id
                )));
            }
        }
    }

    let mut seen_forwarded: HashSet<(u32, &str, &str, &str, &str)> =
        HashSet::with_capacity(bindings.forwarded_copies.len());
    for (i, fwd) in bindings.forwarded_copies.iter().enumerate() {
        let ctx = format!("forwarded_copies[{i}]");
        if fwd.instance.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: instance must be non-empty"
            )));
        }
        if fwd.child_port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: child_port must be non-empty"
            )));
        }
        if fwd.parent_port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: parent_port must be non-empty"
            )));
        }
        if !allow_unmerged_subcells && fwd.child_pin_index.is_some() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: unresolved subcell child_pin_index; merge subcell bindings first"
            )));
        }
        if !seen_forwarded.insert((
            fwd.pin_index,
            fwd.instance.as_str(),
            fwd.child_port.as_str(),
            fwd.child_site_key.as_str(),
            fwd.parent_site_key.as_str(),
        )) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate forwarded copy for (pin_index={}, instance={:?}, \
                 child_port={:?}, child_site_key={:?}, parent_site_key={:?})",
                fwd.pin_index,
                fwd.instance,
                fwd.child_port,
                fwd.child_site_key,
                fwd.parent_site_key
            )));
        }
        let expected_rect = check_proto_rect(fwd.rect.as_option(), &ctx)?;
        let pin_idx = fwd.pin_index as usize;
        let Some(pin) = geom.pins.get(pin_idx) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} out of bounds (cell has {} pins)",
                fwd.pin_index,
                geom.pins.len()
            )));
        };
        let actual_rect = cell_tree::rect(pin.rect.as_option());
        if pin.net != fwd.parent_port {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} net {:?} does not match parent_port {:?}",
                fwd.pin_index, pin.net, fwd.parent_port
            )));
        }
        if pin.layer != fwd.layer {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} layer {:?} does not match cell pin layer {:?}",
                fwd.pin_index, fwd.layer, pin.layer
            )));
        }
        if !actual_rect.contains(&expected_rect) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} rect {expected_rect} is not contained within cell pin rect \
                 {actual_rect}",
                fwd.pin_index
            )));
        }
        if let Some(proto_reg) = fwd.region.as_option() {
            let fwd_region = Region::from_proto_strict(proto_reg)
                .map_err(|e| InterfaceError::Malformed(format!("{ctx}: invalid region: {e}")))?;
            if fwd_region.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: region must be non-empty"
                )));
            }
            if fwd_region.bounds() != Some(expected_rect) {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: region bounds {:?} do not match rect {expected_rect}",
                    fwd_region.bounds()
                )));
            }
            if !fwd_region.rects().iter().all(|r| actual_rect.contains(r)) {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: pin_index {} region is not contained within cell pin rect \
                     {actual_rect}",
                    fwd.pin_index
                )));
            }
        }
        if pin.scope != fwd.scope {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} scope {:?} does not match cell pin scope {:?}",
                fwd.pin_index, fwd.scope, pin.scope
            )));
        }
    }

    let forwarded_pin_indices: HashSet<u32> = bindings
        .forwarded_copies
        .iter()
        .map(|f| f.pin_index)
        .collect();
    let mut seen_unattributed_pins: HashSet<u32> =
        HashSet::with_capacity(bindings.unattributed_copied_pins.len());
    for (i, &pin_index) in bindings.unattributed_copied_pins.iter().enumerate() {
        let ctx = format!("unattributed_copied_pins[{i}]");
        if !seen_unattributed_pins.insert(pin_index) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate pin_index {pin_index}"
            )));
        }
        if (pin_index as usize) >= geom.pins.len() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} out of bounds (cell has {} pins)",
                geom.pins.len()
            )));
        }
        if forwarded_pin_indices.contains(&pin_index) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} is also present in forwarded_copies"
            )));
        }
    }

    let mut port_pin_counts: HashMap<&str, u32> = HashMap::new();
    let mut pin_ordinals: Vec<u32> = Vec::with_capacity(geom.pins.len());
    for pin in &geom.pins {
        let next = port_pin_counts.entry(pin.net.as_str()).or_insert(0);
        pin_ordinals.push(*next);
        *next += 1;
    }

    let mut seen_site_backings: HashSet<(&str, &str)> =
        HashSet::with_capacity(bindings.site_backings.len());
    let mut port_backing_counts: HashMap<&str, (usize, bool)> = HashMap::new();
    for (i, backing) in bindings.site_backings.iter().enumerate() {
        let ctx = format!("site_backings[{i}] ({})", backing.port);
        if backing.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "site_backings[{i}]: port must be non-empty"
            )));
        }
        if !seen_site_backings.insert((backing.port.as_str(), backing.site_key.as_str())) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate site_backing for (port={:?}, site_key={:?})",
                backing.port, backing.site_key
            )));
        }
        let entry = port_backing_counts
            .entry(backing.port.as_str())
            .or_insert((0, false));
        entry.0 += 1;
        if backing.site_key.is_empty() {
            entry.1 = true;
        }
        let mut seen_pins: HashSet<u32> = HashSet::with_capacity(backing.pin_indices.len());
        for &pin_index in &backing.pin_indices {
            if !seen_pins.insert(pin_index) {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: duplicate pin_index {pin_index}"
                )));
            }
            let Some(pin) = geom.pins.get(pin_index as usize) else {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: pin_index {pin_index} out of bounds (cell has {} pins)",
                    geom.pins.len()
                )));
            };
            if pin.net != backing.port {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: pin_index {pin_index} net {:?} does not match port {:?}",
                    pin.net, backing.port
                )));
            }
        }
        if backing.pin_shape_ordinals.len() != backing.pin_indices.len() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_shape_ordinals length {} does not match pin_indices length {}",
                backing.pin_shape_ordinals.len(),
                backing.pin_indices.len()
            )));
        }
        for (j, (&pin_index, &ordinal)) in backing
            .pin_indices
            .iter()
            .zip(&backing.pin_shape_ordinals)
            .enumerate()
        {
            let expected_ordinal = pin_ordinals[pin_index as usize];
            if ordinal != expected_ordinal {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: pin_shape_ordinals[{j}] ({ordinal}) does not match expected per-port \
                     ordinal {expected_ordinal} for pin_index {pin_index}"
                )));
            }
        }
        for &shape_index in &backing.shape_indices {
            let Some(shape) = geom.shapes.get(shape_index as usize) else {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: shape_index {shape_index} out of bounds (cell has {} shapes)",
                    geom.shapes.len()
                )));
            };
            if shape.net != backing.port {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: shape_index {shape_index} net {:?} does not match port {:?}",
                    shape.net, backing.port
                )));
            }
        }
        for cid in &backing.contribution_ids {
            let Some(&net) = contribution_nets.get(cid.as_str()) else {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: references unknown contribution_id {cid:?}"
                )));
            };
            if net != backing.port {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: contribution_id {cid:?} is on net {net:?}, expected {:?}",
                    backing.port
                )));
            }
        }
        let backing_region = if let Some(proto_reg) = backing.region.as_option() {
            let region = Region::from_proto_strict(proto_reg)
                .map_err(|e| InterfaceError::Malformed(format!("{ctx}: invalid region: {e}")))?;
            if region.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: region must be non-empty"
                )));
            }
            Some(region)
        } else {
            None
        };
        for (j, pt) in backing.representative_points.iter().enumerate() {
            if pt.layer.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: representative_points[{j}] layer must be non-empty"
                )));
            }
            if !backing.layer.is_empty() && pt.layer != backing.layer {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: representative_points[{j}] layer {:?} does not match site backing \
                     layer {:?}",
                    pt.layer, backing.layer
                )));
            }
            if let Some(region) = &backing_region
                && !region.contains_point(pt.x_nm, pt.y_nm)
            {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: representative_points[{j}] ({}, {}) lies outside site backing region",
                    pt.x_nm, pt.y_nm
                )));
            }
        }
    }
    for (port, (count, has_empty_key)) in port_backing_counts {
        if count > 1 && has_empty_key {
            return Err(InterfaceError::Malformed(format!(
                "site_backings for port {port:?}: cannot combine an empty site_key with multiple \
                 site backings ({count})"
            )));
        }
    }

    for (i, ps) in bindings.private_sites.iter().enumerate() {
        let ctx = format!("private_sites[{i}] ({}:{})", ps.scope, ps.port);
        if ps.scope.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: scope must be non-empty"
            )));
        }
        if ps.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: port must be non-empty"
            )));
        }
        if ps.layer.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: layer must be non-empty"
            )));
        }
        let Some(proto_reg) = ps.region.as_option() else {
            return Err(InterfaceError::Malformed(format!("{ctx}: missing region")));
        };
        let region = Region::from_proto_strict(proto_reg)
            .map_err(|e| InterfaceError::Malformed(format!("{ctx}: invalid region: {e}")))?;
        if region.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: region must be non-empty"
            )));
        }
    }

    let placed_scan = placed_child_instances(tree, &[]);
    if !placed_scan.duplicates.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "drawn cell {:?} places duplicate non-subcell instance(s): {:?}",
            tree.library().top,
            placed_scan.duplicates
        )));
    }
    let mut seen_instances: HashSet<&str> = HashSet::with_capacity(bindings.instances.len());
    for (i, inst) in bindings.instances.iter().enumerate() {
        let ctx = format!("instances[{i}] ({})", inst.instance);
        if inst.instance.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "instances[{i}]: instance name must be non-empty"
            )));
        }
        if !seen_instances.insert(inst.instance.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate PlacedInstanceBinding"
            )));
        }
        let Some(embedded) = placed_scan.instances.get(inst.instance.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: instance is not placed as a non-subcell instance in {:?}",
                tree.library().top
            )));
        };
        if embedded.cell_name != inst.child_top_cell {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: child_top_cell {:?} does not match placed cell {:?}",
                inst.child_top_cell, embedded.cell_name
            )));
        }
        let tf = embedded.transform;
        if (inst.x, inst.y, inst.rotation, inst.mirror) != (tf.x, tf.y, tf.rotation, tf.mirror) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: placement ({}, {}, {}, {}) does not match cell placement ({}, {}, {}, {})",
                inst.x, inst.y, inst.rotation, inst.mirror, tf.x, tf.y, tf.rotation, tf.mirror
            )));
        }
    }
    if !allow_unmerged_subcells {
        for placed_name in placed_scan.instances.keys() {
            if !seen_instances.contains(placed_name.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "DrawingBindings is missing PlacedInstanceBinding for placed instance \
                     {placed_name:?}"
                )));
            }
        }
    }

    Ok(())
}

/// Transforms a conductor or line [`Axis`] under an orthogonal [`Transform`].
pub fn transform_axis(axis: Axis, transform: &Transform) -> Result<Axis, InterfaceError> {
    if transform.unit_images().is_err() {
        return Err(InterfaceError::Malformed(format!(
            "unsupported placement rotation {} degrees (expected 0, 90, 180, or 270)",
            transform.rotation
        )));
    }
    Ok(match (axis, transform.rotation) {
        (Axis::AXIS_UNSPECIFIED, _) => Axis::AXIS_UNSPECIFIED,
        (Axis::AXIS_HORIZONTAL, 0 | 180) => Axis::AXIS_HORIZONTAL,
        (Axis::AXIS_HORIZONTAL, 90 | 270) => Axis::AXIS_VERTICAL,
        (Axis::AXIS_VERTICAL, 0 | 180) => Axis::AXIS_VERTICAL,
        (Axis::AXIS_VERTICAL, 90 | 270) => Axis::AXIS_HORIZONTAL,
        _ => unreachable!("unit_images checked rotation"),
    })
}

/// Transforms an exact quarter-nm line `(axis, coordinate_quarter_nm)` under an
/// orthogonal [`Transform`] (mirror about x, then CCW rotate, then translate).
pub fn transform_line_quarter_nm(
    axis: Axis,
    coordinate_quarter_nm: i64,
    transform: &Transform,
) -> Result<(Axis, i128), InterfaceError> {
    if transform.unit_images().is_err() {
        return Err(InterfaceError::Malformed(format!(
            "unsupported placement rotation {} degrees (expected 0, 90, 180, or 270)",
            transform.rotation
        )));
    }
    let q = i128::from(coordinate_quarter_nm);
    let tx = i128::from(transform.x) * 4;
    let ty = i128::from(transform.y) * 4;
    match axis {
        Axis::AXIS_HORIZONTAL => {
            let qm = if transform.mirror { -q } else { q };
            Ok(match transform.rotation {
                0 => (Axis::AXIS_HORIZONTAL, qm + ty),
                90 => (Axis::AXIS_VERTICAL, -qm + tx),
                180 => (Axis::AXIS_HORIZONTAL, -qm + ty),
                270 => (Axis::AXIS_VERTICAL, qm + tx),
                _ => unreachable!("unit_images checked rotation"),
            })
        }
        Axis::AXIS_VERTICAL => Ok(match transform.rotation {
            0 => (Axis::AXIS_VERTICAL, q + tx),
            90 => (Axis::AXIS_HORIZONTAL, q + ty),
            180 => (Axis::AXIS_VERTICAL, -q + tx),
            270 => (Axis::AXIS_HORIZONTAL, -q + ty),
            _ => unreachable!("unit_images checked rotation"),
        }),
        Axis::AXIS_UNSPECIFIED => Err(InterfaceError::Malformed(
            "cannot transform a line with unspecified axis".to_string(),
        )),
    }
}

/// Formats an exact quarter-nanometer coordinate in nanometers without
/// rounding (e.g. `400` -> `100 nm`, `402` -> `100.5 nm`, `401` -> `100.25 nm`).
pub fn format_quarter_nm(quarter_nm: i128) -> String {
    let neg = quarter_nm < 0;
    let abs = quarter_nm.unsigned_abs();
    let whole = abs / 4;
    let rem = abs % 4;
    let sign = if neg { "-" } else { "" };
    match rem {
        0 => format!("{sign}{whole} nm"),
        1 => format!("{sign}{whole}.25 nm"),
        2 => format!("{sign}{whole}.5 nm"),
        3 => format!("{sign}{whole}.75 nm"),
        _ => unreachable!(),
    }
}

/// Returns the known straight-conductor orientation of a [`Site`], preferring
/// its explicit `straight_orientation` and falling back to its
/// `designated` conductor strip orientation if set.
pub fn site_straight_orientation(site: &Site) -> Axis {
    if let Some(axis) = known_axis(site.straight_orientation) {
        return axis;
    }
    if let Some(designated) = site.designated.as_option()
        && let Some(axis) = known_axis(designated.orientation)
    {
        return axis;
    }
    Axis::AXIS_UNSPECIFIED
}

/// Returns the effective straight-conductor orientation for deriving a placed
/// site's midline: prefers `designated_orientation` whenever a designated
/// conductor strip is present (matching [`placed_site_strip_rect`]), and falls
/// back to `straight_orientation`.
///
/// Keeping `straight_orientation` and `designated_orientation` stored
/// independently on placed contacts while sharing this helper for midline
/// derivation ensures forwarding never promotes `designated.orientation` into
/// `Site.straight_orientation`.
pub fn placed_site_effective_orientation(
    straight_orientation: Axis,
    has_designated_rect: bool,
    designated_orientation: Axis,
) -> Axis {
    if has_designated_rect && designated_orientation != Axis::AXIS_UNSPECIFIED {
        return designated_orientation;
    }
    if straight_orientation != Axis::AXIS_UNSPECIFIED {
        return straight_orientation;
    }
    designated_orientation
}

/// Returns the transverse bounds `(low, high)` in integer nm of a rectangular
/// straight site along its known orientation, or `None` if the site is
/// nonrectangular or has no known straight orientation.
///
/// For a horizontal conductor (`AXIS_HORIZONTAL`), returns `(y0, y1)` (so its
/// horizontal midline lies at `2 * (y0 + y1)` quarter-nm). For a vertical
/// conductor (`AXIS_VERTICAL`), returns `(x0, x1)`.
pub fn site_transverse_bounds(region: &Region, orientation: Axis) -> Option<(i64, i64)> {
    let rect = region.single_rect()?;
    match orientation {
        Axis::AXIS_HORIZONTAL => Some((rect.y0, rect.y1)),
        Axis::AXIS_VERTICAL => Some((rect.x0, rect.x1)),
        Axis::AXIS_UNSPECIFIED => None,
    }
}

/// Returns the straight-conductor strip rectangle for a placed site whose
/// transformed `orientation`, optional `designated_rect`, and optional
/// canonical `region` are known.
///
/// Requires a known orientation (`AXIS_HORIZONTAL` or `AXIS_VERTICAL`). When
/// `designated_rect` is present and non-empty, returns that exact strip even
/// when `region` is non-rectangular (for example an L- or U-shaped site with a
/// designated arm). Otherwise requires `region` to be a single rectangle,
/// rejecting an undesignated non-rectangular bend.
pub fn placed_site_strip_rect(
    orientation: Axis,
    designated_rect: Option<Rect>,
    region: Option<&Region>,
) -> Option<Rect> {
    if orientation == Axis::AXIS_UNSPECIFIED {
        return None;
    }
    if let Some(rect) = designated_rect {
        return (rect.x0 < rect.x1 && rect.y0 < rect.y1).then_some(rect);
    }
    region.and_then(Region::single_rect)
}

/// Returns the exact signed quarter-nm midline coordinate of `rect` along
/// `orientation` (`2 * (y0 + y1)` for horizontal, `2 * (x0 + x1)` for
/// vertical), or `None` if `orientation` is unspecified.
pub fn rect_midline_quarter_nm(rect: Rect, orientation: Axis) -> Option<i128> {
    match orientation {
        Axis::AXIS_HORIZONTAL => Some(2 * (i128::from(rect.y0) + i128::from(rect.y1))),
        Axis::AXIS_VERTICAL => Some(2 * (i128::from(rect.x0) + i128::from(rect.x1))),
        Axis::AXIS_UNSPECIFIED => None,
    }
}

/// Returns the exact signed quarter-nm midline coordinate of a placed checked
/// site given its proto `site_orientation`, optional `site_designated_rect`,
/// and optional `site_region`, or `None` if the site is undirected or
/// non-rectangular without a designated conductor strip.
pub fn placed_site_midline_quarter_nm(
    orientation: Axis,
    designated_rect: Option<&ProtoRect>,
    site_region: Option<&physical_interface_rust_proto::ledare::CanonicalRegion>,
) -> Option<i128> {
    let designated = designated_rect.map(|r| Rect::new(r.x0, r.y0, r.x1, r.y1));
    let region = site_region.and_then(|r| Region::from_proto_normalized(r).ok());
    let strip = placed_site_strip_rect(orientation, designated, region.as_ref())?;
    rect_midline_quarter_nm(strip, orientation)
}

/// Authored requirement form for a `connect(...)` declaration checked statically
/// before placement by both Stick and procedural front ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthoredConnectKind {
    AllOf(Vec<String>),
    AnyOf(Vec<String>),
    AllSites,
}

/// One active `connect(...)` declaration on a port with its frontend source tag.
#[derive(Clone, Debug)]
pub struct AuthoredConnect<S> {
    pub kind: AuthoredConnectKind,
    pub source: S,
    pub display: String,
    pub location: String,
}

/// Inputs for validating the authored `connect(...)` policy and `optional_sites`
/// on one declared block port before placement.
#[derive(Clone, Debug)]
pub struct AuthoredPortPolicyInput<'a, S> {
    pub port: &'a str,
    pub port_source: S,
    /// `None` for a single unnamed site (`port("a", access)`), or
    /// `Some((site_keys_in_authored_order, optional_site_keys))` for
    /// `port("vdd", sites = {...}, optional_sites = [...])`.
    pub named_sites: Option<(&'a [String], &'a [String])>,
    pub connects: &'a [AuthoredConnect<S>],
}

/// Validates `sites` and `optional_sites` on an explicit private subcell port
/// before placement.
///
/// Enforces:
/// - Non-empty `sites`.
/// - Every entry of `optional_sites` is distinct and names a declared site key.
/// - At least one site remains in the default selection (cannot mark all sites
///   optional).
///
/// Private subcell ports do not author `connect(...)` policies; `optional_sites`
/// controls bulk `contacts(row, net)` selection at this private cut alone.
pub fn check_private_port_optional_sites<S: Copy>(
    port: &str,
    port_source: S,
    sites: &[String],
    optional_sites: &[String],
) -> Vec<(S, String)> {
    let mut errors = Vec::new();
    if sites.is_empty() {
        errors.push((
            port_source,
            format!("port `{port}` must declare at least one site in `sites`"),
        ));
        return errors;
    }
    let known: BTreeSet<&str> = sites.iter().map(String::as_str).collect();
    let available_list: String = sites
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut opt_set: BTreeSet<&str> = BTreeSet::new();
    let mut structural_error = false;
    for opt in optional_sites {
        if !known.contains(opt.as_str()) {
            errors.push((
                port_source,
                format!(
                    "port `{port}` `optional_sites` names unknown site {opt:?} (available sites: \
                     {available_list})"
                ),
            ));
            structural_error = true;
        } else if !opt_set.insert(opt.as_str()) {
            errors.push((
                port_source,
                format!("port `{port}` `optional_sites` lists {opt:?} more than once"),
            ));
            structural_error = true;
        }
    }
    if !structural_error && opt_set.len() == known.len() {
        errors.push((
            port_source,
            format!(
                "port `{port}` marks every site as optional ({available_list}): at least one site \
                 must remain in the default selection"
            ),
        ));
    }
    errors
}

/// Validates authored `connect(...)` requirements and `optional_sites` for one
/// block port by site name before placement.
///
/// Enforces:
/// - Single unnamed site allows 0 `connect`s or a single `all_sites = True`.
/// - Non-empty `sites`; `optional_sites` known and not covering all sites.
/// - `all_sites = True` stands alone and cannot be combined with `optional_sites`.
/// - `all_of`/`any_of` non-empty, known, and disjoint from `optional_sites`.
/// - Multi-site port requires at least one active `connect` (omission diagnostic
///   shows both `all_sites = True` / `all_of` and `any_of` over remaining
///   non-optional sites without auto-selecting).
/// - Union of active `connect`s and `optional_sites` covers every active site
///   (actionable omission diagnostic lists existing active declarations
///   alongside uncovered sites).
/// - Static redundancy check by site name: expands `all_of`/`all_sites` into
///   singletons and keeps each `any_of` as one choice; rejects equal choices or
///   any choice subsuming another in full while allowing overlapping
///   non-contained choices such as `(a, b)` + `(b, c)`.
pub fn check_authored_port_policy<S: Copy>(
    input: &AuthoredPortPolicyInput<'_, S>,
) -> Vec<(S, String)> {
    let mut errors = Vec::new();
    let port = input.port;
    let Some((sites, optional_sites)) = input.named_sites else {
        // Single unnamed site.
        let mut seen_all_sites = false;
        for c in input.connects {
            match &c.kind {
                AuthoredConnectKind::AllSites => {
                    if seen_all_sites {
                        errors.push((
                            c.source,
                            format!(
                                "duplicate `connect({port:?}, all_sites = True)` on port `{port}`"
                            ),
                        ));
                    }
                    seen_all_sites = true;
                }
                AuthoredConnectKind::AllOf(_) | AuthoredConnectKind::AnyOf(_) => {
                    errors.push((
                        c.source,
                        format!(
                            "port `{port}` has a single unnamed site and cannot use `all_of` or \
                             `any_of`: omit `connect` or write `connect({port:?}, all_sites = True)`"
                        ),
                    ));
                }
            }
        }
        return errors;
    };

    if sites.is_empty() {
        errors.push((
            input.port_source,
            format!("port `{port}` must declare at least one site in `sites`"),
        ));
        return errors;
    }

    let known: BTreeSet<&str> = sites.iter().map(String::as_str).collect();
    let available_list: String = sites
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");

    let mut opt_set: BTreeSet<&str> = BTreeSet::new();
    let mut structural_error = false;
    for opt in optional_sites {
        if !known.contains(opt.as_str()) {
            errors.push((
                input.port_source,
                format!(
                    "port `{port}` `optional_sites` names unknown site {opt:?} (available sites: \
                     {available_list})"
                ),
            ));
            structural_error = true;
        } else {
            opt_set.insert(opt.as_str());
        }
    }
    if !structural_error && opt_set.len() == known.len() {
        errors.push((
            input.port_source,
            format!(
                "port `{port}` marks every site as optional ({available_list}): at least one site \
                 must remain required"
            ),
        ));
        structural_error = true;
    }

    for c in input.connects {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                if !opt_set.is_empty() {
                    errors.push((
                        c.source,
                        format!(
                            "`connect({port:?}, all_sites = True)` includes every site and cannot \
                             be combined with `optional_sites` on port `{port}`"
                        ),
                    ));
                    structural_error = true;
                }
                if input.connects.len() > 1 {
                    errors.push((
                        c.source,
                        format!(
                            "`connect({port:?}, all_sites = True)` stands alone and cannot be \
                             combined with other `connect` declarations on port `{port}`"
                        ),
                    ));
                    structural_error = true;
                }
            }
            AuthoredConnectKind::AllOf(keys) | AuthoredConnectKind::AnyOf(keys) => {
                let kw = if matches!(c.kind, AuthoredConnectKind::AllOf(_)) {
                    "all_of"
                } else {
                    "any_of"
                };
                if keys.is_empty() {
                    errors.push((
                        c.source,
                        format!(
                            "`connect({port:?}, {kw} = [...])` must list at least one site name"
                        ),
                    ));
                    structural_error = true;
                    continue;
                }
                for k in keys {
                    if !known.contains(k.as_str()) {
                        errors.push((
                            c.source,
                            format!(
                                "`connect` on port `{port}` names unknown site {k:?} (available \
                                 sites: {available_list})"
                            ),
                        ));
                        structural_error = true;
                    } else if opt_set.contains(k.as_str()) {
                        errors.push((
                            c.source,
                            format!(
                                "`connect` on port `{port}` names optional site {k:?}: \
                                 `optional_sites` must be disjoint from connection requirements"
                            ),
                        ));
                        structural_error = true;
                    }
                }
            }
        }
    }

    if structural_error {
        return errors;
    }

    // Single named site: allowed with 0 connects (defaults to 1 connection).
    if sites.len() == 1 && input.connects.is_empty() {
        return errors;
    }

    // Multi-site port missing its entire policy.
    if sites.len() > 1 && input.connects.is_empty() {
        let remaining: Vec<&str> = sites
            .iter()
            .map(String::as_str)
            .filter(|s| !opt_set.contains(s))
            .collect();
        let rem_quoted: String = remaining
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let msg = if opt_set.is_empty() {
            format!(
                "multi-site port `{port}` requires at least one `connect` declaration in \
                 `requires_from_parent`: write `connect({port:?}, all_sites = True)` if every \
                 site must be fed, or `connect({port:?}, any_of = [{rem_quoted}])` if any one \
                 feed suffices"
            )
        } else {
            format!(
                "multi-site port `{port}` requires at least one `connect` declaration in \
                 `requires_from_parent` for its non-optional sites ({rem_quoted}): write \
                 `connect({port:?}, all_of = [{rem_quoted}])` (or drop `optional_sites` and use \
                 `all_sites = True`) if every required site must be fed, or \
                 `connect({port:?}, any_of = [{rem_quoted}])` if any one required feed suffices"
            )
        };
        errors.push((input.port_source, msg));
        return errors;
    }

    // Coverage check: union of active connects + optional_sites must cover all sites.
    let mut covered: BTreeSet<&str> = opt_set.clone();
    for c in input.connects {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                covered.extend(known.iter().copied());
            }
            AuthoredConnectKind::AllOf(keys) | AuthoredConnectKind::AnyOf(keys) => {
                for k in keys {
                    covered.insert(k.as_str());
                }
            }
        }
    }
    let uncovered: Vec<&str> = sites
        .iter()
        .map(String::as_str)
        .filter(|s| !covered.contains(s))
        .collect();
    if !uncovered.is_empty() {
        let count_words = if uncovered.len() == 1 {
            "one site".to_string()
        } else {
            format!("{} sites", uncovered.len())
        };
        let uncovered_plain = uncovered.join(", ");
        let uncovered_quoted = uncovered
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let existing_lines = input
            .connects
            .iter()
            .map(|c| format!("  existing: {}", c.display))
            .collect::<Vec<_>>()
            .join("\n");
        let example = if uncovered.len() == 1 {
            format!("connect({port:?}, all_of = [{uncovered_quoted}])")
        } else {
            format!("connect({port:?}, any_of = [{uncovered_quoted}])")
        };
        errors.push((
            input.port_source,
            format!(
                "{port} has {count_words} outside its connection requirements: {uncovered_plain}\n\
                 {existing_lines}\n  For a separate feed, add another connect on {port}. Both \
                 lines must hold.\n  Example: {example}\n  Extend the existing any_of only if one \
                 feed can serve the entire port.\n  For extra access that cannot replace a \
                 required feed, use optional_sites."
            ),
        ));
    }

    // Static redundancy check by site name before placement:
    // expand `all_of`/`all_sites` into singletons, keep each `any_of` as one choice.
    let mut choices: Vec<(BTreeSet<&str>, usize)> = Vec::new();
    for (idx, c) in input.connects.iter().enumerate() {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                for k in sites {
                    choices.push((BTreeSet::from([k.as_str()]), idx));
                }
            }
            AuthoredConnectKind::AllOf(keys) => {
                for k in keys {
                    choices.push((BTreeSet::from([k.as_str()]), idx));
                }
            }
            AuthoredConnectKind::AnyOf(keys) => {
                let set: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
                choices.push((set, idx));
            }
        }
    }
    let fmt_choice = |set: &BTreeSet<&str>| -> String {
        let items: Vec<&str> = set.iter().copied().collect();
        format!("({})", items.join(", "))
    };
    let fmt_src = |c: &AuthoredConnect<S>| -> String {
        if c.location.is_empty() {
            format!("`{}`", c.display)
        } else {
            format!("`{}` ({})", c.display, c.location)
        }
    };
    let mut reported_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for i in 0..choices.len() {
        for j in (i + 1)..choices.len() {
            let (set_i, ci) = &choices[i];
            let (set_j, cj) = &choices[j];
            if set_i == set_j {
                if reported_pairs.insert((*ci, *cj)) {
                    let a = &input.connects[*ci];
                    let b = &input.connects[*cj];
                    errors.push((
                        b.source,
                        format!(
                            "redundant connection requirement on port `{port}`: {} repeats {} \
                             (both require {})",
                            fmt_src(b),
                            fmt_src(a),
                            fmt_choice(set_i)
                        ),
                    ));
                }
            } else if set_i.is_subset(set_j) {
                if reported_pairs.insert((*ci, *cj)) {
                    let stronger = &input.connects[*ci];
                    let weaker = &input.connects[*cj];
                    errors.push((
                        weaker.source,
                        format!(
                            "redundant connection requirement on port `{port}`: {} requiring {} \
                             already satisfies {} requiring {}; use `optional_sites` for extra \
                             access instead",
                            fmt_src(stronger),
                            fmt_choice(set_i),
                            fmt_src(weaker),
                            fmt_choice(set_j)
                        ),
                    ));
                }
            } else if set_j.is_subset(set_i) && reported_pairs.insert((*cj, *ci)) {
                let stronger = &input.connects[*cj];
                let weaker = &input.connects[*ci];
                errors.push((
                    weaker.source,
                    format!(
                        "redundant connection requirement on port `{port}`: {} requiring {} \
                         already satisfies {} requiring {}; use `optional_sites` for extra access \
                         instead",
                        fmt_src(stronger),
                        fmt_choice(set_j),
                        fmt_src(weaker),
                        fmt_choice(set_i)
                    ),
                ));
            }
        }
    }

    errors
}
