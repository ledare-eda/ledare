// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._text_format_testing`: the text format of the crate
//! `reports` (text_format.rs) on a message of any descriptors, for
//! text_format_python_test, which holds it to Python's protobuf's on every
//! kind of field; `ledare.spec._reports` writes reports alone. For the tests
//! alone.

#[pyo3::pymodule]
mod _text_format_testing {
    use std::sync::Arc;

    use buffa_descriptor::{DescriptorPool, DynamicMessage};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    /// `message`, the bytes of the message `name` of `descriptors`, a
    /// `FileDescriptorSet`'s bytes that holds it and every file that it
    /// imports, in protobuf's text format, as the crate writes it.
    #[pyfunction]
    fn text(descriptors: &[u8], name: &str, message: &[u8]) -> PyResult<String> {
        let pool = DescriptorPool::decode(descriptors)
            .map_err(|e| PyValueError::new_err(format!("the descriptors don't decode: {e}")))?;
        let pool = Arc::new(pool);
        let index = pool
            .message_index(name)
            .ok_or_else(|| PyValueError::new_err(format!("the descriptors have no {name}")))?;
        let message = DynamicMessage::decode(pool, index, message)
            .map_err(|e| PyValueError::new_err(format!("the message doesn't decode: {e}")))?;
        Ok(reports::text_format::text(&message))
    }
}
