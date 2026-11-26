//! `ledare.signoff._catalogue`: the crate `catalogue`, a PDK's catalogue
//! judged, which catalogue.py gives until the tests' program is Rust
//! (proposals/layout_in_rust.md, step 16i-15, where this binding goes). A
//! judge's binding, which no action's program loads. A message is given as
//! the bytes of its known fields, a str as its code points,
//! `encode("utf-8", "surrogatepass")`. Each argument is read as exact bytes
//! or an exact int, which runs none of Python's hooks, before anything is
//! computed: a TypeError of any other, a subclass among them.

#[pyo3::pymodule]
mod _catalogue {
    use buffa::Message;
    use decks_rust_proto::drc::Decks;
    use pdk_rust_proto::ledare::DeckRules;
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyInt};

    /// `value`'s bytes, of exact bytes.
    fn exact_bytes(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<u8>> {
        value
            .cast_exact::<PyBytes>()
            .map(|b| b.as_bytes().to_vec())
            .map_err(|_| PyTypeError::new_err(format!("{what} is bytes")))
    }

    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    fn catalogue(value: &Bound<'_, PyAny>) -> PyResult<buffa_descriptor::reflect::DynamicMessage> {
        catalogue::read(&exact_bytes(value, "a catalogue")?)
            .ok_or_else(|| PyValueError::new_err("the catalogue doesn't decode"))
    }

    /// catalogue.py's `decked`, of the catalogue's bytes: the hazards that
    /// it answers by a deck, in its order.
    #[pyfunction]
    fn decked(answers: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        let answers = catalogue(answers)?;
        Ok(catalogue::decked(&answers)
            .into_iter()
            .map(|(name, _)| name.to_owned())
            .collect())
    }

    /// catalogue.py's `claims`, of the answer's bytes, the deck's kind and
    /// the rule's code points.
    #[pyfunction]
    fn claims(
        answer: &Bound<'_, PyAny>,
        kind: &Bound<'_, PyAny>,
        rule: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let answer = exact_bytes(answer, "an answer")?;
        let kind = kind
            .cast_exact::<PyInt>()
            .map_err(|_| PyTypeError::new_err("a deck's kind is an int"))?;
        let rule = exact_bytes(rule, "a rule")?;
        let answer: DeckRules = decoded(&answer, "answer")?;
        // A kind past 32 bits is no deck's.
        Ok(match kind.extract::<i32>() {
            Ok(kind) => catalogue::claims(&answer, kind, &rule),
            Err(_) => false,
        })
    }

    /// catalogue.py's `unanswered`, of the decks' configuration's bytes and
    /// the catalogue's: what is unanswered, or an AttributeError's words.
    #[pyfunction]
    fn unanswered(
        config: &Bound<'_, PyAny>,
        answers: &Bound<'_, PyAny>,
    ) -> PyResult<(Vec<String>, Option<String>)> {
        let config = exact_bytes(config, "a configuration")?;
        let answers = exact_bytes(answers, "a catalogue")?;
        let config: Decks = decoded(&config, "configuration")?;
        let answers = catalogue::read(&answers)
            .ok_or_else(|| PyValueError::new_err("the catalogue doesn't decode"))?;
        Ok(match catalogue::unanswered(&config, &answers) {
            Ok(found) => (found, None),
            Err(words) => (Vec::new(), Some(words)),
        })
    }

    /// The crate's decks: each deck's package ID, by its kind, and the
    /// kinds of the decks of a hazard alone and of the decks whose rules
    /// have no names.
    #[pyfunction]
    fn decks() -> (Vec<(i32, &'static str)>, Vec<i32>, Vec<i32>) {
        (
            catalogue::DECKS.to_vec(),
            catalogue::WHOLE.to_vec(),
            catalogue::UNNAMED.to_vec(),
        )
    }
}
