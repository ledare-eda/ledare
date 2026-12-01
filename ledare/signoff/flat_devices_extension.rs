// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff._flat_devices`: each device of a block, at every level of
//! its hierarchy, by its name in its flat netlist, of the crate
//! `signoff_devices`' walk (`flat_devices`), the one that the readings'
//! programs walk a block by, which flat_devices.py gives the sign-off checks'
//! fixtures and tests; an extension of its own, so that they load none of
//! the checks' programs' crates. The block crosses as its package's bytes;
//! each device crosses back as its flat name, the instances that place it
//! and its message's bytes; and the walk's refusals as the Python classes
//! that it names, a StopIteration bare.

#[pyo3::pymodule]
mod _flat_devices {
    use buffa::{DecodeOptions, Message};
    use circuit_rust_proto::ledare::Package;
    use pyo3::exceptions::{
        PyKeyError, PyRecursionError, PyRuntimeError, PyStopIteration, PyValueError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use signoff_readings::{Class, Raised};

    /// `raised` as the Python class that it names.
    fn error(raised: Raised) -> PyErr {
        match raised.class {
            Class::StopIteration => PyStopIteration::new_err(()),
            Class::KeyError => PyKeyError::new_err(raised.words),
            Class::ValueError => PyValueError::new_err(raised.words),
            Class::RecursionError => PyRecursionError::new_err(raised.words),
            other => PyRuntimeError::new_err(format!("{}: {}", other.name(), raised.words)),
        }
    }

    /// A device as it crosses back: its flat name, the instances that place
    /// it, outermost first, and its message's bytes.
    type Flat<'py> = (String, Vec<String>, Bound<'py, PyBytes>);

    /// Each device of the block whose package's bytes are `package`, at every
    /// level, in the walk's order (`Flat`).
    #[pyfunction]
    fn flat_devices<'py>(py: Python<'py>, package: &[u8]) -> PyResult<Vec<Flat<'py>>> {
        let options = DecodeOptions::new().with_element_memory_limit(usize::MAX);
        let package: Package = options
            .decode_from_slice(package)
            .map_err(|e| PyValueError::new_err(format!("the package doesn't decode: {e}")))?;
        let placed = signoff_devices::flat_devices(&package).map_err(error)?;
        Ok(placed
            .into_iter()
            .map(|found| {
                let device = PyBytes::new(py, &found.device.encode_to_vec());
                (found.flat, found.instances, device)
            })
            .collect())
    }
}
