//! Laid lists against the lists they were laid from, and a reverse index against one built by
//! pushing.

use bumpstorage::Bump;

use super::{Index, Lists, lay_lists};

#[test]
fn laid_lists_keep_each_list_in_order() {
    let bump = Bump::new();
    let lists: Vec<Vec<u32>> = vec![vec![1, 2], vec![], vec![3], vec![4, 5, 6], vec![]];
    let laid = lay_lists(&bump, lists.iter().map(|list| list.iter().copied()));
    assert_eq!(laid.len(), lists.len());
    for (laid, list) in laid.iter().zip(&lists) {
        assert_eq!(*laid, &list[..]);
    }
    let none: &[&[u32]] = lay_lists(&bump, std::iter::empty::<Vec<u32>>());
    assert!(none.is_empty());
}

#[test]
fn an_index_files_each_value_under_its_key_in_order() {
    let bump = Bump::new();
    let pairs = [(2, 'a'), (0, 'b'), (2, 'c'), (3, 'd'), (2, 'e'), (0, 'f')];
    let index = Index::new(&bump, 5, pairs.iter().copied());
    let mut pushed = vec![Vec::new(); 5];
    for (key, value) in pairs {
        pushed[key].push(value);
    }
    for (key, pushed) in pushed.iter().enumerate() {
        assert_eq!(index.get(key), &pushed[..], "key {key}");
    }
    let laid: Vec<&[char]> = index.laid(&bump).collect();
    assert_eq!(laid, pushed.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let empty = Index::new(&bump, 3, std::iter::empty::<(usize, u8)>());
    assert!((0..3).all(|key| empty.get(key).is_empty()));
}

#[test]
fn lists_keep_each_closed_list_and_spans_run_end_to_end() {
    let bump = Bump::new();
    let mut lists = Lists::new(&bump);
    for list in [&[1, 2][..], &[], &[3], &[4, 5, 6]] {
        for &item in list {
            lists.push(item);
        }
        lists.close();
    }
    assert_eq!(lists.get(0), &[1, 2]);
    assert_eq!(lists.get(1), &[] as &[i32]);
    assert_eq!(lists.get(3), &[4, 5, 6]);
    assert_eq!(lists.span(1..4), &[3, 4, 5, 6]);
    assert_eq!(lists.span(2..2), &[] as &[i32]);
    assert_eq!(lists.iter().count(), 4);
}
