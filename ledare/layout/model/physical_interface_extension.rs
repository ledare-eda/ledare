// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.layout.model._physical_interface`: minimal PyO3 bridge exposing
//! `physical_interface_rust`'s canonical public comparison, digests, child
//! interface validation, and `ExternalGds` projection to Python (used by
//! `ledare/layout/child_cells.py` so Python never reimplements field-by-field
//! interface comparison).

#[pyo3::pymodule]
mod _physical_interface {
    use buffa::Message;
    use cell_tree::Tree;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, ExpectedInterfaceIdentity, PhysicalInterface,
    };
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn decode_interface(bytes: &[u8]) -> PyResult<PhysicalInterface> {
        build_decode::decode::<PhysicalInterface>(bytes)
            .map_err(|e| PyValueError::new_err(format!("PhysicalInterface does not decode: {e}")))
    }

    /// Canonical deterministic public bytes of a serialized `PhysicalInterface`,
    /// after normalizing all site regions and excluding ONLY `identity.target_label`.
    #[pyfunction]
    fn canonical_public_bytes<'py>(
        py: Python<'py>,
        interface_bytes: &[u8],
    ) -> PyResult<Bound<'py, PyBytes>> {
        let iface = decode_interface(interface_bytes)?;
        let out = ::physical_interface::canonical_public_bytes(&iface)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Whether two serialized `PhysicalInterface` messages have identical
    /// canonical public semantics (excluding only `identity.target_label`,
    /// after normalizing equivalent region subdivisions).
    #[pyfunction]
    fn same_public_interface(a_bytes: &[u8], b_bytes: &[u8]) -> PyResult<bool> {
        let a = decode_interface(a_bytes)?;
        let b = decode_interface(b_bytes)?;
        ::physical_interface::same_public_interface(&a, &b)
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Deterministic SHA-256 hex digest of a serialized `PhysicalInterface`
    /// (including `identity.target_label`, after region normalization).
    #[pyfunction]
    fn interface_digest(interface_bytes: &[u8]) -> PyResult<String> {
        let iface = decode_interface(interface_bytes)?;
        Ok(::physical_interface::interface_digest(&iface))
    }

    /// Validates a serialized `PhysicalInterface` against a serialized `Library`,
    /// producer-supplied `ExpectedInterfaceIdentity`, and optional current
    /// `expected_pdk_rules_digest`, raising `ValueError` on any mismatch, stale
    /// fingerprint, stale PDK rules, swapped policy, version mismatch, or
    /// unchecked interface.
    #[pyfunction]
    #[pyo3(signature = (interface_bytes, library_bytes, expected_bytes, expected_pdk_rules_digest = None))]
    fn validate_child_interface(
        interface_bytes: &[u8],
        library_bytes: &[u8],
        expected_bytes: &[u8],
        expected_pdk_rules_digest: Option<&str>,
    ) -> PyResult<()> {
        let iface = decode_interface(interface_bytes)?;
        let tree = Tree::read(library_bytes.to_vec())
            .map_err(|e| PyValueError::new_err(format!("Library does not decode: {e}")))?;
        let expected =
            build_decode::decode::<ExpectedInterfaceIdentity>(expected_bytes).map_err(|e| {
                PyValueError::new_err(format!("ExpectedInterfaceIdentity does not decode: {e}"))
            })?;
        ::physical_interface::validate_child_interface(
            &iface,
            &tree,
            &expected,
            expected_pdk_rules_digest,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Projects an `ExternalGds` `Library` into an explicitly unchecked
    /// `(PhysicalInterface, InterfaceReport)` pair (serialized bytes).
    #[pyfunction]
    fn project_external_gds<'py>(
        py: Python<'py>,
        library_bytes: &[u8],
        target_label: &str,
        pdk: &str,
    ) -> PyResult<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)> {
        let tree = Tree::read(library_bytes.to_vec())
            .map_err(|e| PyValueError::new_err(format!("Library does not decode: {e}")))?;
        let (iface, report) = ::physical_interface::project_external_gds(&tree, target_label, pdk)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok((
            PyBytes::new(py, &iface.encode_to_vec()),
            PyBytes::new(py, &report.encode_to_vec()),
        ))
    }

    /// Validates a serialized `DrawingBindings` sidecar against a serialized
    /// drawn `Library`, raising `ValueError` on any index, geometry, scope,
    /// identity, or placement mismatch.
    #[pyfunction]
    fn validate_drawing_bindings(bindings_bytes: &[u8], library_bytes: &[u8]) -> PyResult<()> {
        let bindings = build_decode::decode::<DrawingBindings>(bindings_bytes)
            .map_err(|e| PyValueError::new_err(format!("DrawingBindings does not decode: {e}")))?;
        let tree = Tree::read(library_bytes.to_vec())
            .map_err(|e| PyValueError::new_err(format!("Library does not decode: {e}")))?;
        ::physical_interface::validate_drawing_bindings(&bindings, &tree)
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }
}
