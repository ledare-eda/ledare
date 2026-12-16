// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.layout.draw._failure_words_testing`: the crate `failure_words`
//! reached from Python, for `failure_words_test`, which holds plain failure
//! texts and room descriptions to Python's `messages.error_of_message` and
//! `Room.describe`. For the tests alone: no library but the test's links it.

#[pyo3::pymodule]
mod _failure_words_testing {
    use buffa::Message;
    use lowering_rust_proto::ledare::lowering;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    fn failure_of(failure: &[u8]) -> PyResult<failures::Failure> {
        let message = lowering::Failure::decode_from_slice(failure)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        messages::error_of_message(&message).map_err(PyValueError::new_err)
    }

    /// The text of the failure in `failure`, a `Failure`'s bytes, as
    /// `str(messages.error_of_message(m))` writes it: a ValueError in the
    /// decoding's words where it doesn't decode.
    #[pyfunction]
    fn text(failure: &[u8]) -> PyResult<String> {
        Ok(failure_words::text(&failure_of(failure)?))
    }

    /// The plain description of `room`, a `Room`'s bytes, as
    /// `room.describe()` writes it.
    #[pyfunction]
    fn room_describe(room: &[u8]) -> PyResult<String> {
        let message = lowering::Room::decode_from_slice(room)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let room = messages::room_of_message(&message).map_err(PyValueError::new_err)?;
        Ok(failure_words::room_describe(&room, None))
    }
}
