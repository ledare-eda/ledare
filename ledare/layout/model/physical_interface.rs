// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical block interface model, canonical region algebra, deterministic
//! identity & digests, child interface validation, and unchecked `ExternalGds`
//! projection.
//!
//! `PhysicalInterface` is a deterministic public build product containing zero
//! source spans, zero local filesystem paths, zero diagnostic text, and zero
//! report evidence.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use buffa::{EnumValue, Message, MessageField};
use cell_box::{BboxError, bbox};
use cell_fingerprint::FingerprintError;
use cell_rust_proto::ledare::{Rect as ProtoRect, cell};
use cell_tree::Tree;
use geometry::{Rect, Transform};
use pdk_rust_proto::ledare::Pdk;
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ConnectRequirement, ExpectedInterfaceIdentity, ExternalGdsIdentity,
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceIdentity,
    InterfacePort, InterfaceReport, MeasuredWitness, PhysicalInterface, Requirement, Site,
    guarantee, requirement, requirement_origin,
};
use sha2::{Digest, Sha256};

#[path = "physical_interface/authored_policy.rs"]
mod authored_policy;

#[path = "drawing_bindings.rs"]
pub mod drawing_bindings;

#[path = "physical_interface/drawing_bindings_check.rs"]
mod drawing_bindings_check;

#[path = "physical_interface_region.rs"]
pub mod region;

#[path = "physical_interface/structure.rs"]
mod structure;

#[cfg(test)]
#[path = "physical_interface/testing.rs"]
mod testing;

#[cfg(test)]
#[path = "physical_interface_tests.rs"]
mod tests;

pub use authored_policy::{
    AuthoredConnect, AuthoredConnectKind, AuthoredPortPolicyInput, check_authored_port_policy,
    check_private_port_optional_sites,
};
pub use drawing_bindings_check::validate_drawing_bindings;
pub(crate) use drawing_bindings_check::validate_unmerged_drawing_bindings;
pub use region::{Region, RegionError, Slab, YInterval};
pub use structure::validate_structure;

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
