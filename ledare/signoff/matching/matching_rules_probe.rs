//! The crate `matching_rules`'s rules, the level that a group meets and a
//! group's name, for matching_rules_test.py, which holds them to
//! matching_rules.py's, the copy that the check's program keeps until it is
//! Rust, so that an edit of either fails there. A test's program alone,
//! which no action runs.
//!
//!     matching_rules_probe rules           each rule and its lowest level,
//!                                          apart by a tab
//!     matching_rules_probe meets           each line of stdin a level, the
//!                                          rules passed or not (`rule=1`,
//!                                          `rule=0`) and those unmeasured,
//!                                          apart by tabs, a field's items
//!                                          by "|"; each line of stdout the
//!                                          level met
//!     matching_rules_probe names <limit>   each line of stdin a name's
//!                                          code points, as surrogatepass
//!                                          writes them, in hex; each line
//!                                          of stdout `value <hex>` of its
//!                                          normal name's, or `ValueError
//!                                          <hex>` of its refusal's words,
//!                                          of `<limit>`, Python's of an
//!                                          int's digits, 0 for none

use std::io::{self, BufRead, BufWriter, Write};

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("a byte in hex"))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A field's items, apart by "|"; none of an empty field.
fn items(field: &str) -> Vec<&str> {
    field.split('|').filter(|item| !item.is_empty()).collect()
}

fn main() {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("rules") => {
            for (rule, level) in matching_rules::RULES {
                writeln!(out, "{rule}\t{}", matching_rules::LEVELS[level]).expect("stdout");
            }
        }
        Some("meets") => {
            for line in io::stdin().lock().lines() {
                let line = line.expect("stdin");
                let fields: Vec<&str> = line.split('\t').collect();
                let [level, passed, unmeasured] = fields[..] else {
                    panic!("a level, the rules passed and those unmeasured: {line:?}");
                };
                let passed: Vec<(&str, bool)> = items(passed)
                    .into_iter()
                    .map(|item| {
                        let (rule, pass) = item.rsplit_once('=').expect("rule=1 or rule=0");
                        (rule, pass == "1")
                    })
                    .collect();
                let met = matching_rules::meets(&passed, level, &items(unmeasured));
                writeln!(out, "{met}").expect("stdout");
            }
        }
        Some("names") => {
            let limit: usize = args
                .get(2)
                .and_then(|limit| limit.parse().ok())
                .expect("Python's limit of an int's digits");
            for line in io::stdin().lock().lines() {
                let line = line.expect("stdin");
                match matching_rules::normal_name(&unhex(&line), limit) {
                    Ok(normal) => writeln!(out, "value {}", hex(&normal)),
                    Err(words) => writeln!(out, "ValueError {}", hex(&words)),
                }
                .expect("stdout");
            }
        }
        _ => panic!("rules, meets or names <limit>"),
    }
}
