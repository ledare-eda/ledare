//! Holder selection compares unsigned areas across the full i64 domain.

use super::*;

#[test]
fn a_holder_compares_areas_across_the_full_coordinate_range() {
    // (2^64-1)^2 exceeds i128 but fits u128. The 10x10 object wins
    // wherever it contains the shape; the huge objects otherwise tie by
    // name, until native roles give huge2 the earlier place.
    let (min, max) = (i64::MIN, i64::MAX);
    let mut objects = Ordered::new();
    objects.insert(
        "huge2".to_string(),
        Object::of(Rect::new(min, min, max, max)),
    );
    objects.insert("small".to_string(), Object::of(Rect::new(0, 0, 10, 10)));
    objects.insert(
        "huge".to_string(),
        Object::of(Rect::new(min, min, max, max)),
    );
    let none = Places::default();
    for (rect, held) in [
        (Rect::new(1, 1, 2, 2), "small"),
        (Rect::new(-5, -5, 20, 20), "huge"),
        (Rect::new(min, min, max, max), "huge"),
    ] {
        assert_eq!(holder(&objects, &rect, &none), held, "{rect:?}");
    }
    // Of the two as large, the first by their native keys.
    let mut native = Places::default();
    native
        .native
        .insert("huge2".into(), (0, 0, (0, 0, 1, 1), 0));
    native.native.insert("huge".into(), (0, 1, (0, 0, 1, 1), 0));
    assert_eq!(
        holder(&objects, &Rect::new(-5, -5, 20, 20), &native),
        "huge2"
    );
}
