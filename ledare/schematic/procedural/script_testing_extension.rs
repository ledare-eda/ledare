// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.schematic.procedural._script_testing`: in-process evaluation of a
//! `.schi.star` schematic script through `procedural_schematic` and
//! `procedural_finish`, for test fixtures and unit tests alone.
//!
//! Runs the same Rust host (`procedural_schematic::declare`) and finish
//! (`procedural_finish::finish`) that `script_declarations` and
//! `script_circuit` run, without spawning subprocesses or writing temporary
//! files. Script errors (the host's diagnostics or the finish's
//! `Failed::Script`) raise `ValueError` with the rendered text, which
//! `testing.py` raises as `ScriptError`; malformed inputs or caller errors
//! raise `RuntimeError`.

#[pyo3::pymodule]
mod _script_testing {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use buffa::Message;
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::reflect::DynamicMessage;
    use circuit_rust_proto::ledare::Package;
    use declarations_rust_proto::ledare::procedural::{IntentSource, IntentSources, part};
    use pdk_classes::Pdk;
    use procedural_finish::{Failed, finish};
    use procedural_schematic::{Inputs, declare};
    use pyo3::exceptions::{PyRuntimeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    type Built<'py> = (
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
        Vec<(String, String)>,
        Bound<'py, PyBytes>,
    );

    /// Evaluates the `.schi.star` script `text` (named `script`, ending in
    /// `<module>.schi.star`) with `parameters` (encoded as `message` from
    /// `descriptors`), `pdk_descriptor` (encoded `ledare.Pdk`), and
    /// `children` (pairs of `(field, package_bytes)`).
    ///
    /// Returns `(package_bytes, intent_sources_bytes, instances)` where
    /// `instances` holds `(instance_name, child_field)` for each placed child.
    /// Raises `ValueError` on script errors and `RuntimeError` on malformed
    /// inputs or caller errors.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn build<'py>(
        py: Python<'py>,
        script: &str,
        text: &str,
        descriptors: &[u8],
        message: &str,
        parameters: &[u8],
        pdk_descriptor: &[u8],
        children: Vec<(String, Bound<'py, PyBytes>)>,
    ) -> PyResult<Built<'py>> {
        let pool = Arc::new(
            DescriptorPool::decode(descriptors)
                .map_err(|e| PyRuntimeError::new_err(format!("descriptors: {e}")))?,
        );
        let mut params = DynamicMessage::new_by_name(pool, message).ok_or_else(|| {
            PyRuntimeError::new_err(format!("descriptors have no message {message}"))
        })?;
        params
            .merge(parameters)
            .map_err(|e| PyRuntimeError::new_err(format!("parameters: {e}")))?;

        let mut child_packages = BTreeMap::new();
        for (field, bytes) in children {
            let package = Package::decode_from_slice(bytes.as_bytes())
                .map_err(|e| PyRuntimeError::new_err(format!("child `{field}`: {e}")))?;
            if child_packages.insert(field.clone(), package).is_some() {
                return Err(PyRuntimeError::new_err(format!(
                    "child `{field}` is given more than once"
                )));
            }
        }

        let inputs = Inputs::new(script, text.to_string(), params, &child_packages)
            .map_err(PyRuntimeError::new_err)?;
        let declarations = declare(&inputs).map_err(|diagnostics| {
            let mut rendered = String::new();
            for diagnostic in diagnostics {
                rendered.push_str(&diagnostic.render(script, inputs.text()));
            }
            PyValueError::new_err(rendered.strip_suffix('\n').unwrap_or(&rendered).to_string())
        })?;

        let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(pdk_descriptor)
            .map_err(|e| PyRuntimeError::new_err(format!("pdk descriptor: {e}")))
            .and_then(|decoded| {
                Pdk::new(decoded)
                    .map_err(|e| PyRuntimeError::new_err(format!("pdk descriptor: {e}")))
            })?;

        let finished = match finish(&declarations, inputs.text(), &pdk, &child_packages) {
            Ok(finished) => finished,
            Err(Failed::Script(words)) => {
                return Err(PyValueError::new_err(
                    words.strip_suffix('\n').unwrap_or(&words).to_string(),
                ));
            }
            Err(Failed::Caller(words)) => return Err(PyRuntimeError::new_err(words)),
        };

        let instances: Vec<(String, String)> = declarations
            .parts
            .iter()
            .filter_map(|stated| match &stated.part {
                Some(part::Part::Instance(instance)) => {
                    Some((stated.name.clone(), instance.child.clone()))
                }
                _ => None,
            })
            .collect();

        let written_sources = IntentSources {
            intents: finished
                .sources
                .into_iter()
                .map(|sourced| IntentSource {
                    source: sourced.source.to_string(),
                    intent: buffa::MessageField::some(sourced.intent),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };

        Ok((
            PyBytes::new(py, &finished.package.encode_to_vec()),
            PyBytes::new(py, &written_sources.encode_to_vec()),
            instances,
            PyBytes::new(py, &finished.bindings.encode_to_vec()),
        ))
    }
}
