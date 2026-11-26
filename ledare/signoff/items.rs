//! How every check of a hazard names a device in its items, as a block
//! lists it in `known_violations`, as items.py named it
//! (proposals/layout_in_rust.md, step 14a): a crate of its own, which
//! depends on nothing, with a binding of its own, `ledare.signoff._items`,
//! so that the sign-off checks' program and the programs of the checks that
//! read the pool, which carry neither the catalogue nor the sign-off
//! report's crate, name a device one way (decisions/verification.md, "A
//! check's accepted shortfalls are entries of `known_violations`, ...").

/// Device `name` of the module that `instances` place, as an item names
/// it: of the block's own module by its name, "M3", and of a placed block
/// by the path of its instances, "/" between them, and ":", "X1:M3",
/// "X1/X3:M3", as the matching test names a placed block's group.
pub fn device<S: AsRef<str>>(instances: &[S], name: &str) -> String {
    if instances.is_empty() {
        return name.to_owned();
    }
    let mut item = String::new();
    for (i, instance) in instances.iter().enumerate() {
        if i > 0 {
            item.push('/');
        }
        item.push_str(instance.as_ref());
    }
    item.push(':');
    item.push_str(name);
    item
}

/// How Python reads a name's characters past ASCII as digits, which the
/// natural order of names asks of them (`natural`), and the most digits
/// that it reads as an int: the binding asks Python, and a Rust caller of
/// ASCII names gives `Ascii`.
pub trait Digits {
    /// The value of `c`, past ASCII, where it is a decimal digit, of
    /// Unicode's `Nd`, which Python's `re` reads as `\d`
    /// (`unicodedata.decimal`).
    fn decimal(&self, c: char) -> Option<u8>;
    /// Whether `c`, past ASCII and no decimal digit, is a digit, as
    /// Python's `str.isdigit` reads it.
    fn digit(&self, c: char) -> bool;
    /// The most digits that Python reads as an int,
    /// `sys.get_int_max_str_digits()`, 0 for none: asked only of a run of
    /// more than `LEAST_MAX_DIGITS`, as no limit is less.
    fn max_digits(&self) -> usize;
}

/// The least limit of an int's digits that Python takes
/// (`sys.int_info.str_digits_check_threshold`).
pub const LEAST_MAX_DIGITS: usize = 640;

#[path = "unicode_digits.rs"]
mod unicode_digits;
pub use unicode_digits::UNICODE_VERSION;

/// The most digits that Python reads as an int by default, where no
/// environment sets another (`sys.get_int_max_str_digits()`).
pub const DEFAULT_MAX_DIGITS: usize = 4300;

/// Names read as Python reads them, with no Python: its decimal digits
/// (`unicodedata.decimal`) and the other characters that `str.isdigit`
/// accepts, of Unicode's `UNICODE_VERSION`, as unicode_digits.py writes
/// them of Python's table, which unicode_digits_test.py holds them to, and
/// Python's default limit of an int's digits.
pub struct Unicode;

impl Unicode {
    fn decimal_of(c: char) -> Option<u8> {
        let point = u32::from(c);
        let at = unicode_digits::DECIMALS.partition_point(|&(_, last, _)| last < point);
        let &(first, last, value) = unicode_digits::DECIMALS.get(at)?;
        (first <= point && point <= last).then(|| value + (point - first) as u8)
    }
}

impl Digits for Unicode {
    fn decimal(&self, c: char) -> Option<u8> {
        Unicode::decimal_of(c)
    }

    fn digit(&self, c: char) -> bool {
        let point = u32::from(c);
        let at = unicode_digits::DIGITS.partition_point(|&(_, last)| last < point);
        Unicode::decimal_of(c).is_some()
            || unicode_digits::DIGITS
                .get(at)
                .is_some_and(|&(first, last)| first <= point && point <= last)
    }

    fn max_digits(&self) -> usize {
        DEFAULT_MAX_DIGITS
    }
}

/// Names of ASCII alone: no digit past it, and no limit.
pub struct Ascii;

impl Digits for Ascii {
    fn decimal(&self, _: char) -> Option<u8> {
        None
    }

    fn digit(&self, _: char) -> bool {
        false
    }

    fn max_digits(&self) -> usize {
        0
    }
}

/// A part of a name in the natural order of names, as the checks' Python
/// ordered items (their `_natural`s, matching_rules.py's `natural`): its
/// letters before its numbers, its numbers by their value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NamePart {
    /// A run of characters that aren't decimal digits.
    Text(String),
    /// A run of decimal digits, as their values' ASCII without leading
    /// zeros, by their count first, so that two numbers are in the order
    /// of their values.
    Number(usize, String),
}

/// A part of a name that Python's `int` refuses, which the natural order
/// read as one: a run of decimal digits past its limit, or a run of other
/// characters that are all digits ("²").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotAnInt(pub String);

/// `name`'s key in the natural order of names, as Python's
/// `[(int(part), "") if part.isdigit() else (-1, part) for part in
/// re.split(r"(\d+)", name) if part]` keys it, its digits read as
/// `digits` says; the part that Python's `int` refuses.
pub fn natural(name: &str, digits: &impl Digits) -> Result<Vec<NamePart>, NotAnInt> {
    let value = |c: char| match c.to_digit(10) {
        Some(v) if c.is_ascii() => Some(v as u8),
        _ if c.is_ascii() => None,
        _ => digits.decimal(c),
    };
    let mut limit: Option<usize> = None;
    let mut parts = Vec::new();
    let mut run = String::new();
    let mut values = String::new();
    let mut decimal = false;
    let mut close =
        |run: &mut String, values: &mut String, decimal: bool, parts: &mut Vec<NamePart>| {
            if run.is_empty() {
                return Ok(());
            }
            let part = std::mem::take(run);
            let read = std::mem::take(values);
            if decimal {
                let count = part.chars().count();
                if count > LEAST_MAX_DIGITS {
                    let most = *limit.get_or_insert_with(|| digits.max_digits());
                    if most > 0 && count > most {
                        return Err(NotAnInt(part));
                    }
                }
                let value = read.trim_start_matches('0').to_owned();
                parts.push(NamePart::Number(value.len(), value));
            } else {
                if part.chars().all(|c| !c.is_ascii() && digits.digit(c)) {
                    return Err(NotAnInt(part));
                }
                parts.push(NamePart::Text(part));
            }
            Ok(())
        };
    for c in name.chars() {
        let v = value(c);
        if v.is_some() != decimal {
            close(&mut run, &mut values, decimal, &mut parts)?;
            decimal = v.is_some();
        }
        run.push(c);
        if let Some(v) = v {
            values.push(char::from(b'0' + v));
        }
    }
    close(&mut run, &mut values, decimal, &mut parts)?;
    Ok(parts)
}

/// Device `name` of the module placed at `path`, the instances' names
/// joined by "/" as `Cell.flat` joins them, "" for the block's own, as an
/// item names it (tap_distance.py's `item`): "M3", "XC:M3", "X1/X3:M3".
pub fn flat_device(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}:{name}")
    }
}

/// The placements of a walk of a block's hierarchy: the block's own module,
/// `ROOT`, and each module that an instance places within another's
/// placement, by that placement and the instance's name, so that a walk
/// names a placed module by the path of its instances, "X1/X3", without
/// copying its parent's path for each of its children, as a chain of
/// placements would cost its depth's square. A placement whose branch the
/// walk has left is released, and its slot reused, so that the walk holds
/// those of its branch and their pending siblings alone.
#[derive(Clone, Debug)]
pub struct Placements<'a> {
    /// Each slot's placement, its parent and its instance's name; the
    /// root's are its own and "".
    placed: Vec<(usize, &'a str)>,
    /// The slots released, to reuse.
    free: Vec<usize>,
    /// The most placements held at once.
    peak: usize,
}

impl Default for Placements<'_> {
    fn default() -> Self {
        Placements {
            placed: vec![(ROOT, "")],
            free: Vec::new(),
            peak: 1,
        }
    }
}

/// The block's own module's placement.
pub const ROOT: usize = 0;

impl<'a> Placements<'a> {
    /// The module that `instance` places within `parent`'s placement.
    pub fn place(&mut self, parent: usize, instance: &'a str) -> usize {
        let at = match self.free.pop() {
            Some(at) => {
                self.placed[at] = (parent, instance);
                at
            }
            None => {
                self.placed.push((parent, instance));
                self.placed.len() - 1
            }
        };
        self.peak = self.peak.max(self.placed.len() - self.free.len());
        at
    }

    /// Releases `at`, whose branch the walk has left, and whose children
    /// it has released; never the root.
    pub fn release(&mut self, at: usize) {
        if at != ROOT {
            self.free.push(at);
        }
    }

    /// The most placements that the walk held at once.
    pub fn peak(&self) -> usize {
        self.peak
    }

    /// The instances that place `at`, from the block's own module down;
    /// none of the root.
    pub fn path(&self, mut at: usize) -> Vec<&'a str> {
        let mut path = Vec::new();
        while at != ROOT {
            let (parent, instance) = self.placed[at];
            path.push(instance);
            at = parent;
        }
        path.reverse();
        path
    }
}

/// A module placed within itself, at any depth, which the Python's
/// recursion met again until it raised a `RecursionError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle;

/// A depth-first walk of a block's hierarchy, with a stack of its own, of
/// steps `T`: each step visited is entered by its key, its module or a
/// module and a net, which its branch holds until the walk leaves it, so
/// that a key met again on its own branch is a [`Cycle`], as the Python's
/// recursion was; and its placement released when the walk leaves it.
#[derive(Debug)]
pub struct Walk<'a, K, T> {
    pub placements: Placements<'a>,
    active: std::collections::HashSet<K>,
    pending: Vec<Step<K, T>>,
}

#[derive(Debug)]
enum Step<K, T> {
    Visit(T),
    Leave(usize, K),
}

impl<'a, K: std::hash::Hash + Eq + Clone, T> Walk<'a, K, T> {
    /// A walk from `first`.
    pub fn new(first: T) -> Self {
        Walk {
            placements: Placements::default(),
            active: std::collections::HashSet::new(),
            pending: vec![Step::Visit(first)],
        }
    }

    /// The next step to visit, leaving each branch that is done.
    pub fn visit(&mut self) -> Option<T> {
        loop {
            match self.pending.pop()? {
                Step::Visit(step) => return Some(step),
                Step::Leave(at, key) => {
                    self.active.remove(&key);
                    self.placements.release(at);
                }
            }
        }
    }

    /// Enters the step just visited, by `key`, placed at `at`, whose
    /// children the caller pushes next; a [`Cycle`] where its branch holds
    /// `key` already.
    pub fn enter(&mut self, key: K, at: usize) -> Result<(), Cycle> {
        if !self.active.insert(key.clone()) {
            return Err(Cycle);
        }
        self.pending.push(Step::Leave(at, key));
        Ok(())
    }

    /// A step to visit after those pushed after it: the caller pushes a
    /// step's children last first.
    pub fn push(&mut self, step: T) {
        self.pending.push(Step::Visit(step));
    }

    /// The placement of `instance` within `parent`'s.
    pub fn place(&mut self, parent: usize, instance: &'a str) -> usize {
        self.placements.place(parent, instance)
    }

    /// The instances that place `at`.
    pub fn path(&self, at: usize) -> Vec<&'a str> {
        self.placements.path(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_of_the_blocks_module_and_of_placed_blocks() {
        assert_eq!(device::<&str>(&[], "M3"), "M3");
        assert_eq!(device(&["X1"], "M3"), "X1:M3");
        assert_eq!(device(&["X1", "X3"], "M3"), "X1/X3:M3");
        // Empty names are kept as they are, as Python's join kept them.
        assert_eq!(device(&["", ""], ""), "/:");
    }

    /// Digits past ASCII as a test reads them: Arabic-Indic, U+0660 to
    /// U+0669, decimal; superscript two a digit that isn't; and a limit of
    /// 700, asked once.
    struct Indic(std::cell::Cell<usize>);

    impl Digits for Indic {
        fn decimal(&self, c: char) -> Option<u8> {
            ('\u{660}'..='\u{669}')
                .contains(&c)
                .then(|| (c as u32 - 0x660) as u8)
        }

        fn digit(&self, c: char) -> bool {
            c == '\u{b2}'
        }

        fn max_digits(&self) -> usize {
            self.0.set(self.0.get() + 1);
            700
        }
    }

    #[test]
    fn names_in_their_natural_order_as_python_reads_them() {
        let key = |n: &str| natural(n, &Ascii).unwrap();
        let mut names = vec!["M10", "M9", "X1/X2:M3", "X1:M3", "a", "M", "M01b", "M1a"];
        names.sort_by_cached_key(|n| key(n));
        assert_eq!(
            names,
            ["M", "M1a", "M01b", "M9", "M10", "X1/X2:M3", "X1:M3", "a"]
        );
        assert_eq!(key("M007"), key("M7"));
        // Arabic-Indic digits by their values, as Python's int reads them.
        let indic = Indic(std::cell::Cell::new(0));
        assert_eq!(natural("M\u{661}\u{662}", &indic), natural("M12", &Ascii));
        // A run of other digits, and a run past the limit, refused, the
        // limit asked only past 640.
        assert_eq!(
            natural("M1\u{b2}", &indic),
            Err(NotAnInt("\u{b2}".to_owned()))
        );
        assert!(natural(&"1".repeat(700), &indic).is_ok());
        assert_eq!(indic.0.get(), 1);
        let long = "\u{661}".repeat(701);
        assert_eq!(natural(&long, &indic), Err(NotAnInt(long.clone())));
        assert!(natural(&"1".repeat(640), &indic).is_ok());
        assert_eq!(indic.0.get(), 2);
    }

    #[test]
    fn a_device_by_its_flat_path() {
        assert_eq!(flat_device("", "M3"), "M3");
        assert_eq!(flat_device("X1/X3", "M3"), device(&["X1", "X3"], "M3"));
        // A path of an empty name, as Python's `split` keeps it.
        assert_eq!(flat_device("/", "M3"), device(&["", ""], "M3"));
    }

    #[test]
    fn a_placements_path() {
        let mut placements = Placements::default();
        let x1 = placements.place(ROOT, "X1");
        let x3 = placements.place(x1, "X3");
        let x2 = placements.place(ROOT, "X2");
        assert_eq!(placements.path(ROOT), Vec::<&str>::new());
        assert_eq!(placements.path(x3), ["X1", "X3"]);
        assert_eq!(placements.path(x2), ["X2"]);
        // Released, its slot is reused, and the most held at once kept.
        placements.release(x3);
        let x4 = placements.place(x1, "X4");
        assert_eq!(x4, x3);
        assert_eq!(placements.path(x4), ["X1", "X4"]);
        assert_eq!(placements.peak(), 4);
    }

    /// A walk of a module placing itself within a child: the second entry
    /// on its own branch is a cycle, and a module met again on another
    /// branch isn't.
    #[test]
    fn a_walks_cycles_are_its_own_branchs() {
        let mut walk: Walk<'_, &str, (&str, usize)> = Walk::new(("top", ROOT));
        let mut seen = Vec::new();
        let tree: &[(&str, &[&str])] = &[
            ("top", &["a", "b"]),
            ("a", &["leaf"]),
            ("b", &["leaf"]),
            ("leaf", &[]),
        ];
        while let Some((name, at)) = walk.visit() {
            walk.enter(name, at).unwrap();
            seen.push(name);
            let children = tree.iter().find(|(n, _)| *n == name).unwrap().1;
            for child in children.iter().rev() {
                let inner = walk.place(at, child);
                walk.push((child, inner));
            }
        }
        assert_eq!(seen, ["top", "a", "leaf", "b", "leaf"]);
        let mut walk: Walk<'_, &str, &str> = Walk::new("top");
        let first = walk.visit().unwrap();
        walk.enter(first, ROOT).unwrap();
        walk.push("top");
        let again = walk.visit().unwrap();
        assert_eq!(walk.enter(again, ROOT), Err(Cycle));
    }

    /// Each run of the table read at its edges and past them: a decimal's
    /// value, counting up by one, and a digit, as Python reads them
    /// (unicode_digits_test.py holds the runs to Python's); a code point
    /// past every run, neither.
    #[test]
    fn the_unicode_digits_read_their_runs() {
        let char_of = |point: u32| char::from_u32(point).expect("a char");
        for &(first, last, value) in unicode_digits::DECIMALS {
            assert_eq!(Unicode.decimal(char_of(first)), Some(value));
            assert_eq!(
                Unicode.decimal(char_of(last)),
                Some(value + (last - first) as u8)
            );
            assert!(Unicode.digit(char_of(last)));
            if let Some(after) = char::from_u32(last + 1) {
                let next = unicode_digits::DECIMALS
                    .iter()
                    .any(|&(f, _, _)| f == last + 1);
                assert_eq!(Unicode.decimal(after).is_some(), next);
            }
        }
        for &(first, last) in unicode_digits::DIGITS {
            for point in [first, last] {
                assert!(Unicode.digit(char_of(point)));
                assert_eq!(Unicode.decimal(char_of(point)), None);
            }
        }
        assert_eq!(Unicode.decimal('\u{663}'), Some(3));
        assert!(Unicode.digit('\u{b2}'));
        assert!(!Unicode.digit('a'));
        assert_eq!(Unicode.decimal('\u{10FFFF}'), None);
        assert_eq!(Unicode.max_digits(), 4300);
    }
}
