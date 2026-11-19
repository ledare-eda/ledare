//! The Rust's answers of the parity of `dummy_switch_size`
//! (dummy_switch_size_parity_test.py): of each case of a binary
//! `ledare.words_parity.Cases`, the dummy's size that
//! `schematic_words::dummy_switch_size` gives, or its refusal's words, a
//! ratio read from the parameters refused by `Ratio::read` first, as
//! Python's `units.fraction` refuses one. It writes a binary
//! `ledare.words_parity.Answers` and exits 0; where its inputs don't read,
//! or a written ratio's denominator is 0, which no case states, it says so
//! on stderr and exits 2.
//!
//! Usage:
//!
//! ```text
//! dummy_switch_size_answers --cases=<cases.binpb> --output=<answers.binpb>
//! ```

use std::process::ExitCode;

use buffa::Message;
use dummy_switch_size_parity_rust_proto::ledare::words_parity::{
    Answer, Answers, Case, Cases, Size, answer,
};
use schematic_words::{MosfetSize, Ratio, dummy_switch_size};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("dummy_switch_size_answers: {message}");
            ExitCode::from(2)
        }
    }
}

/// The value of each flag, `--cases` and `--output`, each given once.
fn args() -> Result<(String, String), String> {
    let (mut cases, mut output) = (None, None);
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        let once = match flag {
            "--cases" => &mut cases,
            "--output" => &mut output,
            _ => return Err(format!("{flag} is no flag of dummy_switch_size_answers")),
        };
        if once.replace(value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    Ok((
        cases.ok_or("--cases is required")?,
        output.ok_or("--output is required")?,
    ))
}

fn run() -> Result<(), String> {
    let (cases, output) = args()?;
    let bytes = std::fs::read(&cases).map_err(|e| format!("{cases}: {e}"))?;
    let cases = Cases::decode_from_slice(&bytes)
        .map_err(|e| format!("{cases}: no binary ledare.words_parity.Cases: {e}"))?;
    let answers = cases
        .cases
        .iter()
        .map(answered)
        .collect::<Result<Vec<Answer>, String>>()?;
    let answers = Answers {
        answers,
        ..Default::default()
    };
    std::fs::write(&output, answers.encode_to_vec()).map_err(|e| format!("{output}: {e}"))
}

/// The answer of `case`: the dummy's size, or why it has none.
fn answered(case: &Case) -> Result<Answer, String> {
    let given = case.switch_size.as_option().cloned().unwrap_or_default();
    let switch = MosfetSize {
        width_nm: given.width_nm,
        length_nm: given.length_nm,
        fingers: given.fingers,
        multiplier: given.multiplier,
    };
    let ratio = if case.written {
        let Some(ratio) = Ratio::new(case.numerator, case.denominator) else {
            return Err(format!(
                "a written ratio, {}/0, whose denominator is 0, which no case states",
                case.numerator
            ));
        };
        Ok(ratio)
    } else {
        Ratio::read(case.numerator, case.denominator).map_err(|refused| refused.to_string())
    };
    let outcome = match ratio {
        Err(refused) => answer::Outcome::Refused(refused),
        Ok(ratio) => match dummy_switch_size(switch, ratio) {
            Err(refused) => answer::Outcome::Refused(refused.to_string()),
            Ok(size) => answer::Outcome::Size(Box::new(Size {
                width_nm: size.width_nm,
                length_nm: size.length_nm,
                fingers: size.fingers,
                multiplier: size.multiplier,
                ..Default::default()
            })),
        },
    };
    Ok(Answer {
        outcome: Some(outcome),
        ..Default::default()
    })
}
