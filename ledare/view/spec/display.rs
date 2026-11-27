//! Figures as the page writes them, for a reader rather than a parser: µ for
//! the micro prefix, ² and ³ for powers, ° for degrees ("80.63°", "125 °C"),
//! and a true minus sign (−) in numbers. The summary and the view's content
//! keep the units' own spelling, which the quantities' library reads; the
//! script writes its axes' ticks alike (js/format.mjs, `num`).

/// The units that a micro prefix stands before, as the quantities' library
/// writes them: "uA", "um", "us".
const MICRO: &[&str] = &[
    "A", "V", "W", "F", "H", "S", "s", "m", "g", "Hz", "J", "C", "T", "ohm", "Ohm", "L", "l",
];

/// A number's text with a true minus sign: "-40" as "−40", "1e-5" as "1e−5".
pub fn number(text: &str) -> String {
    text.replace('-', "\u{2212}")
}

/// One unit's spelling for the reader: "uA" as "µA", "um^2" as "µm²",
/// "V/us" as "V/µs", "deg" as "°", "degC" as "°C"; others as they are.
pub fn unit(unit: &str) -> String {
    match unit {
        "deg" => return "°".to_string(),
        "degC" => return "°C".to_string(),
        _ => {}
    }
    // A square root of hertz, a noise density's: "V/Hz^(1/2)" as "V/√Hz".
    if let Some(before) = unit.strip_suffix("Hz^(1/2)") {
        return format!("{}√Hz", self::unit(before));
    }
    let mut out = String::new();
    let mut part = String::new();
    let flush = |part: &mut String, out: &mut String| {
        match part.strip_prefix('u') {
            // A micro prefix before a unit of the quantities' library.
            Some(rest) if MICRO.contains(&rest) => {
                out.push('µ');
                out.push_str(rest);
            }
            _ => out.push_str(part),
        }
        part.clear();
    };
    let mut chars = unit.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' | '*' | '.' | ' ' => {
                flush(&mut part, &mut out);
                out.push(c);
            }
            '^' => {
                flush(&mut part, &mut out);
                let mut power = String::new();
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() || (d == '-' && power.is_empty()) {
                        power.push(d);
                        chars.next();
                    } else {
                        break;
                    }
                }
                out.push_str(&superscript(&power));
            }
            c => part.push(c),
        }
    }
    flush(&mut part, &mut out);
    out
}

fn superscript(power: &str) -> String {
    power
        .chars()
        .map(|c| match c {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '-' => '⁻',
            c => c,
        })
        .collect()
}

/// A figure, its number's text and its unit: "80.63°", "125 °C", "−5 mV",
/// "277.2 µm²"; the number alone of no unit.
pub fn figure(number_text: &str, unit_text: &str) -> String {
    let shown = unit(unit_text);
    let value = number(number_text);
    match shown.as_str() {
        "" | "1" => value,
        "°" => format!("{value}°"),
        shown => format!("{value} {shown}"),
    }
}

/// Whether `word` is a number as the view writes one: "-40", "+3.2",
/// "1.5e-5".
fn is_number(word: &str) -> bool {
    let body = word.trim_start_matches(['-', '+']);
    body.starts_with(|c: char| c.is_ascii_digit())
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+'))
}

/// Whether `word` reads as a unit: letters, digits, `^`, `/` and `*`, and
/// not a word of prose.
fn is_unit(word: &str) -> bool {
    !word.is_empty()
        && word.starts_with(|c: char| c.is_ascii_alphabetic())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '^' | '/' | '*' | '-'))
}

/// A phrase of figures for the reader, its numbers' signs and the units
/// after them: "24 uA to 36 uA" as "24 µA to 36 µA", "≥ -5 mV" as
/// "≥ −5 mV", "-40 °C" as "−40 °C", "60 deg" as "60°". A word that follows no
/// number is left as it is, as are words of prose.
pub fn text(phrase: &str) -> String {
    let words: Vec<&str> = phrase.split(' ').collect();
    let mut out = String::new();
    let mut after_number = false;
    for (i, word) in words.iter().enumerate() {
        let (core, trail) = match word.strip_suffix(',') {
            Some(core) => (core, ","),
            None => (*word, ""),
        };
        if is_number(core) {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(&number(core));
            out.push_str(trail);
            after_number = trail.is_empty();
            continue;
        }
        if after_number && is_unit(core) {
            let shown = unit(core);
            if shown == "°" {
                out.push_str(&shown);
            } else {
                out.push(' ');
                out.push_str(&shown);
            }
            out.push_str(trail);
            after_number = false;
            continue;
        }
        if i > 0 {
            out.push(' ');
        }
        out.push_str(word);
        after_number = false;
    }
    out
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
