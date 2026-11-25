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
}
