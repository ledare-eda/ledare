//! `ledare._parameters`: PyO3 bindings to `//ledare/params:params_rust`, the
//! descriptor-driven parameter and requirement validation, merging, clearing,
//! variant/child assembly, lifetime extraction, and deterministic serialization
//! core.
//!
//! Private to `//ledare`: imported only by `ledare/parameters.py`,
//! `ledare/merged_parameters.py`, and `ledare/requirements.py`.

#[pyo3::pymodule]
mod _parameters {
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::{Arc, Mutex, OnceLock};

    use ledare_params::{ChildInput, ParamError, ParamKey, ParamValue, Schema, VariantInput};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString};

    const SCHEMA_CACHE_CAP: usize = 64;
    const MAX_VALUE_DEPTH: usize = 128;

    struct SchemaCache {
        entries: HashMap<Vec<Vec<u8>>, Arc<Schema>>,
        order: VecDeque<Vec<Vec<u8>>>,
    }

    impl SchemaCache {
        fn new() -> Self {
            Self {
                entries: HashMap::new(),
                order: VecDeque::new(),
            }
        }
    }

    fn schema_cache() -> &'static Mutex<SchemaCache> {
        static CACHE: OnceLock<Mutex<SchemaCache>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(SchemaCache::new()))
    }

    fn raised<T>(result: Result<T, ParamError>) -> PyResult<T> {
        result.map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn get_schema(fds: &[Bound<'_, PyBytes>]) -> PyResult<Arc<Schema>> {
        let key: Vec<Vec<u8>> = fds.iter().map(|b| b.as_bytes().to_vec()).collect();
        if let Ok(guard) = schema_cache().lock()
            && let Some(cached) = guard.entries.get(&key)
        {
            return Ok(Arc::clone(cached));
        }

        let slices: Vec<&[u8]> = key.iter().map(Vec::as_slice).collect();
        let built = Arc::new(raised(Schema::from_descriptor_sets(&slices))?);

        if let Ok(mut guard) = schema_cache().lock()
            && !guard.entries.contains_key(&key)
        {
            if guard.order.len() >= SCHEMA_CACHE_CAP
                && let Some(evicted) = guard.order.pop_front()
            {
                guard.entries.remove(&evicted);
            }
            guard.order.push_back(key.clone());
            guard.entries.insert(key, Arc::clone(&built));
        }
        Ok(built)
    }

    fn py_to_param_key(obj: &Bound<'_, PyAny>) -> PyResult<ParamKey> {
        if obj.is_instance_of::<PyString>() {
            return Ok(ParamKey::Str(obj.extract::<String>()?));
        }
        // Check `bool` before `int` because `bool` subclasses `int` in Python.
        if obj.is_instance_of::<PyBool>() {
            return Ok(ParamKey::Bool(obj.extract::<bool>()?));
        }
        if obj.is_instance_of::<PyInt>() {
            return match obj.extract::<i128>() {
                Ok(n) => Ok(ParamKey::Int(n)),
                Err(_) => Ok(ParamKey::BigInt(obj.str()?.to_str()?.to_owned())),
            };
        }
        if obj.is_instance_of::<PyFloat>() {
            return Ok(ParamKey::Float(obj.extract::<f64>()?));
        }
        Ok(ParamKey::Other(obj.repr()?.to_str()?.to_owned()))
    }

    fn py_to_param_value(
        py: Python<'_>,
        obj: &Bound<'_, PyAny>,
        source: &str,
    ) -> PyResult<ParamValue> {
        let mut active = HashSet::new();
        py_to_param_value_inner(py, obj, source, 0, &mut active)
    }

    fn py_to_param_value_inner(
        py: Python<'_>,
        obj: &Bound<'_, PyAny>,
        source: &str,
        depth: usize,
        active: &mut HashSet<usize>,
    ) -> PyResult<ParamValue> {
        if depth > MAX_VALUE_DEPTH {
            return Err(PyValueError::new_err(format!(
                "{source}: values nested deeper than {MAX_VALUE_DEPTH} levels"
            )));
        }
        if obj.is_none() {
            return Ok(ParamValue::Null);
        }
        // Check `bool` before `int` because `bool` subclasses `int` in Python.
        if obj.is_instance_of::<PyBool>() {
            return Ok(ParamValue::Bool(obj.extract::<bool>()?));
        }
        if obj.is_instance_of::<PyInt>() {
            return match obj.extract::<i128>() {
                Ok(n) => Ok(ParamValue::Int(n)),
                Err(_) => Ok(ParamValue::BigInt(obj.str()?.to_str()?.to_owned())),
            };
        }
        if obj.is_instance_of::<PyFloat>() {
            return Ok(ParamValue::Float(obj.extract::<f64>()?));
        }
        if obj.is_instance_of::<PyString>() {
            return Ok(ParamValue::Str(obj.extract::<String>()?));
        }
        if obj.is_instance_of::<PyList>() {
            let ptr = obj.as_ptr() as usize;
            if !active.insert(ptr) {
                return Err(PyValueError::new_err(format!(
                    "{source}: circular reference in values"
                )));
            }
            let result = (|| -> PyResult<ParamValue> {
                let list = obj.extract::<Bound<'_, PyList>>()?;
                let mut items = Vec::with_capacity(list.len());
                for item in list.iter() {
                    items.push(py_to_param_value_inner(
                        py,
                        &item,
                        source,
                        depth + 1,
                        active,
                    )?);
                }
                Ok(ParamValue::List(items))
            })();
            active.remove(&ptr);
            return result;
        }
        if let Ok(dict) = obj.extract::<Bound<'_, PyDict>>() {
            let ptr = obj.as_ptr() as usize;
            if !active.insert(ptr) {
                return Err(PyValueError::new_err(format!(
                    "{source}: circular reference in values"
                )));
            }
            let result = (|| -> PyResult<ParamValue> {
                let mut entries = Vec::with_capacity(dict.len());
                for (k, v) in dict.iter() {
                    entries.push((
                        py_to_param_key(&k)?,
                        py_to_param_value_inner(py, &v, source, depth + 1, active)?,
                    ));
                }
                Ok(ParamValue::Map(entries))
            })();
            active.remove(&ptr);
            return result;
        }
        let mapping_abc = py.import("collections.abc")?.getattr("Mapping")?;
        if obj.is_instance(&mapping_abc)? {
            let ptr = obj.as_ptr() as usize;
            if !active.insert(ptr) {
                return Err(PyValueError::new_err(format!(
                    "{source}: circular reference in values"
                )));
            }
            let result = (|| -> PyResult<ParamValue> {
                let mut entries = Vec::new();
                for item in obj.call_method0("items")?.try_iter()? {
                    let pair = item?;
                    let k = pair.get_item(0)?;
                    let v = pair.get_item(1)?;
                    entries.push((
                        py_to_param_key(&k)?,
                        py_to_param_value_inner(py, &v, source, depth + 1, active)?,
                    ));
                }
                Ok(ParamValue::Map(entries))
            })();
            active.remove(&ptr);
            return result;
        }
        Ok(ParamValue::Other(obj.repr()?.to_str()?.to_owned()))
    }

    type ChildArg<'py> = (String, String, Option<String>, String, Bound<'py, PyBytes>);
    type VariantArg<'py> = (String, String, Bound<'py, PyBytes>, Option<String>);

    /// Checks required fields, numeric bounds, and `ledare.Quantity` fields on
    /// `msg_bytes` of type `msg_full_name`.
    #[pyfunction]
    fn check_fields(
        fds: Vec<Bound<'_, PyBytes>>,
        msg_full_name: &str,
        msg_bytes: &[u8],
        source: &str,
    ) -> PyResult<()> {
        let schema = get_schema(&fds)?;
        let msg = raised(schema.decode_message(msg_full_name, msg_bytes))?;
        raised(ledare_params::check_fields(&schema, &msg, source))
    }

    /// Returns out-of-range numeric bound violations on `msg_bytes` of type
    /// `msg_full_name`.
    #[pyfunction]
    fn outside_ranges(
        fds: Vec<Bound<'_, PyBytes>>,
        msg_full_name: &str,
        msg_bytes: &[u8],
    ) -> PyResult<Vec<String>> {
        let schema = get_schema(&fds)?;
        let msg = raised(schema.decode_message(msg_full_name, msg_bytes))?;
        raised(ledare_params::outside_ranges(&schema, &msg))
    }

    /// Checks every `ledare.Quantity` on `msg_bytes` of type `msg_full_name`.
    #[pyfunction]
    fn check_quantities(
        fds: Vec<Bound<'_, PyBytes>>,
        msg_full_name: &str,
        msg_bytes: &[u8],
        source: &str,
        whole: bool,
    ) -> PyResult<()> {
        let schema = get_schema(&fds)?;
        let msg = raised(schema.decode_message(msg_full_name, msg_bytes))?;
        raised(ledare_params::check_quantities(
            &schema, &msg, source, whole,
        ))
    }

    /// Merges inline `values` dict strictly over `base_bytes`, returning
    /// deterministic serialized bytes.
    #[pyfunction]
    fn with_values<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        base_bytes: &[u8],
        values: &Bound<'py, PyAny>,
        source: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let base = raised(schema.decode_message(msg_full_name, base_bytes))?;
        let val = py_to_param_value(py, values, source)?;
        let merged = raised(ledare_params::with_values(&schema, &base, &val, source))?;
        let out = raised(ledare_params::encode_deterministic(&schema, &merged))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Overlays `changes_bytes` over `base_bytes` field-by-field (including
    /// extensions), checking quantities whole first, returning deterministic
    /// serialized bytes.
    #[pyfunction]
    fn replaced<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        base_bytes: &[u8],
        changes_bytes: &[u8],
        source: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let base = raised(schema.decode_message(msg_full_name, base_bytes))?;
        let changes = raised(schema.decode_message(msg_full_name, changes_bytes))?;
        let merged = raised(ledare_params::replaced(&schema, &base, &changes, source))?;
        let out = raised(ledare_params::encode_deterministic(&schema, &merged))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Clears dot-separated field `paths` from `base_bytes`, returning
    /// deterministic serialized bytes.
    #[pyfunction]
    fn cleared<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        base_bytes: &[u8],
        paths: Vec<String>,
        source: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let base = raised(schema.decode_message(msg_full_name, base_bytes))?;
        let path_refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let result = raised(ledare_params::cleared(&schema, &base, &path_refs, source))?;
        let out = raised(ledare_params::encode_deterministic(&schema, &result))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Returns top-level fields marked `[(ledare.variant) = true]` on
    /// `msg_full_name`, refusing unequally exposed oneofs.
    #[pyfunction]
    fn exposed_fields(fds: Vec<Bound<'_, PyBytes>>, msg_full_name: &str) -> PyResult<Vec<String>> {
        let schema = get_schema(&fds)?;
        raised(ledare_params::exposed_fields(&schema, msg_full_name))
    }

    /// Merges block or variant parameters with optional file bytes, inline
    /// values, child parameters, and base variant, returning deterministic
    /// serialized bytes.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    fn merge_parameters<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        file_bytes: Option<&[u8]>,
        file_path: Option<&str>,
        values: Option<&Bound<'py, PyAny>>,
        source: &str,
        children: Vec<ChildArg<'py>>,
        variant: Option<VariantArg<'py>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let file_msg = match file_bytes {
            Some(bytes) => Some(raised(schema.decode_message(msg_full_name, bytes))?),
            None => None,
        };
        let values_source = format!("{source}, parameters");
        let param_values = match values {
            Some(v) => Some(py_to_param_value(py, v, &values_source)?),
            None => None,
        };
        let mut decoded_children = Vec::with_capacity(children.len());
        for (field, target, reference, message_type, bytes) in children {
            let msg = raised(schema.decode_message(&message_type, bytes.as_bytes()))?;
            decoded_children.push((field, target, reference, message_type, msg));
        }
        let child_inputs: Vec<ChildInput<'_>> = decoded_children
            .iter()
            .map(|(field, target, reference, message_type, msg)| ChildInput {
                field,
                target,
                reference: reference.as_deref(),
                message_type,
                message: msg,
            })
            .collect();

        let decoded_variant = match variant {
            Some((block, base_path, base_bytes, exposed_by)) => {
                let base_msg = raised(schema.decode_message(msg_full_name, base_bytes.as_bytes()))?;
                Some((block, base_path, base_msg, exposed_by))
            }
            None => None,
        };
        let variant_input =
            decoded_variant
                .as_ref()
                .map(|(block, base_path, base_msg, exposed_by)| VariantInput {
                    block,
                    base_path,
                    base_msg,
                    exposed_by: exposed_by.as_deref(),
                });

        let result = raised(ledare_params::merge_parameters(
            &schema,
            msg_full_name,
            file_msg.as_ref(),
            file_path,
            param_values.as_ref(),
            source,
            &child_inputs,
            variant_input.as_ref(),
        ))?;
        let out = raised(ledare_params::encode_deterministic(&schema, &result))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Merges block or variant requirements with optional file bytes, inline
    /// values, and optional base bytes, returning deterministic serialized bytes.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    fn merge_requirements<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        file_bytes: Option<&[u8]>,
        source: &str,
        values: Option<&Bound<'py, PyAny>>,
        values_source: &str,
        base_bytes: Option<&[u8]>,
        base_source: Option<&str>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let file_msg = match file_bytes {
            Some(bytes) => Some(raised(schema.decode_message(msg_full_name, bytes))?),
            None => None,
        };
        let param_values = match values {
            Some(v) => Some(py_to_param_value(py, v, values_source)?),
            None => None,
        };
        let base_msg = match base_bytes {
            Some(bytes) => Some(raised(schema.decode_message(msg_full_name, bytes))?),
            None => None,
        };
        let base_pair = base_msg.as_ref().map(|m| (m, base_source));
        let result = raised(ledare_params::merge_requirements(
            &schema,
            msg_full_name,
            file_msg.as_ref(),
            source,
            param_values.as_ref(),
            values_source,
            base_pair,
        ))?;
        let out = raised(ledare_params::encode_deterministic(&schema, &result))?;
        Ok(PyBytes::new(py, &out))
    }

    /// Finds, validates, and returns the deterministic serialized
    /// `ledare.Lifetime` bytes from a requirements message.
    #[pyfunction]
    fn extract_lifetime<'py>(
        py: Python<'py>,
        fds: Vec<Bound<'py, PyBytes>>,
        msg_full_name: &str,
        msg_bytes: &[u8],
        target: &str,
        pdk: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let schema = get_schema(&fds)?;
        let msg = raised(schema.decode_message(msg_full_name, msg_bytes))?;
        let out = raised(ledare_params::extract_lifetime(&schema, &msg, target, pdk))?;
        Ok(PyBytes::new(py, &out))
    }
}
