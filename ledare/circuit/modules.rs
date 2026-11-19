//! A package's modules by name, as the Python's `{m.name: m for m in
//! package.modules}` holds them, which every function of the library that
//! takes Python's `modules` takes.

use std::collections::HashMap;

use circuit_rust_proto::ledare::{Module, Package};

/// A package's modules by name: each name where it first comes in the
/// package, with the last module of that name, as a dict comprehension
/// keeps a key at its first insertion and the value of its last, so that
/// iterating them is iterating the Python's dict.
#[derive(Clone, Debug)]
pub struct Modules<'a> {
    /// Each name, in the order of its first module.
    order: Vec<&'a str>,
    /// Each name's last module.
    by_name: HashMap<&'a str, &'a Module>,
}

impl<'a> Modules<'a> {
    /// The modules of `package`.
    pub fn of(package: &'a Package) -> Modules<'a> {
        let mut order = Vec::new();
        let mut by_name = HashMap::new();
        for module in &package.modules {
            if by_name.insert(module.name.as_str(), module).is_none() {
                order.push(module.name.as_str());
            }
        }
        Modules { order, by_name }
    }

    /// The module named `name`, or `None` where the package has none.
    pub fn get(&self, name: &str) -> Option<&'a Module> {
        self.by_name.get(name).copied()
    }

    /// Each name and its module, in the dict's order.
    pub fn iter(&self) -> impl Iterator<Item = (&'a str, &'a Module)> + '_ {
        self.order.iter().map(|name| (*name, self.by_name[name]))
    }

    /// How many names there are.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether the package has no module.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

#[cfg(test)]
#[path = "modules_tests.rs"]
mod tests;
