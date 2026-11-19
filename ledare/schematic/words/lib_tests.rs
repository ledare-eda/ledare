use super::*;

#[test]
fn every_word_is_one_tables_once() {
    let mut words: Vec<&str> = words().collect();
    assert_eq!(words.len(), 7 + 5 + 13 + 20);
    words.sort();
    words.dedup();
    assert_eq!(words.len(), 45);
}
