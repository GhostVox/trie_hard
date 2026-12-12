use std::cmp::Reverse;
use std::collections::BTreeMap;

use trie_hard_rs::Trie;

#[test]
fn arena_size_stays_bounded_under_churn() {
    let mut trie = Trie::new();
    trie.insert("mailbox", 0);
    let mut high_water = 0;

    for generation in 0..128 {
        let words: Vec<_> = (0..256)
            .map(|index| format!("mailbox/{generation:03}/{index:03}"))
            .collect();
        for (index, word) in words.iter().enumerate() {
            assert_eq!(trie.insert(word, index), None);
        }
        assert_eq!(trie.len(), 257);
        if generation == 0 {
            high_water = trie.node_count();
        }
        assert_eq!(trie.node_count(), high_water);

        for (index, word) in words.iter().enumerate() {
            assert_eq!(trie.get(word), Some(&index));
            assert!(trie.delete(word));
        }
        assert_eq!(trie.len(), 1);
        assert_eq!(trie.node_count(), high_water);
        assert_eq!(trie.get("mailbox"), Some(&0));
        assert!(!trie.prefix_search("mailbox/"));
    }
}

#[test]
fn delete_then_reinsert_reuses_slots_without_stale_entries() {
    let mut trie: Trie<_> = [("a", 1), ("ab", 2), ("abc", 3)].into_iter().collect();
    assert!(trie.delete("abc"));
    assert!(trie.delete("ab"));
    assert_eq!(trie.insert("a🦀x", 4), None);
    assert_eq!(trie.insert("a🦀", 5), None);
    assert_eq!(trie.node_count(), 4);
    assert_eq!(trie.get("ab"), None);
    assert_eq!(trie.get("abc"), None);
    assert_eq!(
        trie.iter().collect::<Vec<_>>(),
        vec![("a".into(), &1), ("a🦀".into(), &5), ("a🦀x".into(), &4)]
    );

    assert!(trie.delete("a🦀x"));
    assert!(trie.delete("a🦀"));
    assert_eq!(trie.insert("abc", 6), None);
    assert_eq!(trie.get("abc"), Some(&6));
    assert_eq!(trie.get("ab"), None);
    assert_eq!(trie.node_count(), 4);
}

#[test]
fn compact_remaps_live_nodes_and_preserves_owned_values() {
    #[derive(Debug, PartialEq)]
    struct Term(u32);

    let mut trie = Trie::with_capacity(256);
    trie.extend([("", Term(0)), ("abc", Term(1)), ("cat", Term(2))]);
    assert!(trie.delete("abc"));
    assert_eq!(trie.insert("cash", Term(3)), None);
    let high_water = trie.node_count();
    trie.compact();
    assert!(trie.node_count() < high_water);
    assert_eq!(trie.node_count(), 6);
    assert_eq!(
        trie.iter().collect::<Vec<_>>(),
        vec![
            ("".into(), &Term(0)),
            ("cash".into(), &Term(3)),
            ("cat".into(), &Term(2))
        ]
    );
    assert_eq!(trie.insert("cash", Term(4)), Some(Term(3)));
    assert_eq!(trie.len(), 3);
    trie.compact();
    assert_eq!(trie.node_count(), 6);
    assert_eq!(trie.get("cash"), Some(&Term(4)));

    for word in ["", "cash", "cat"] {
        assert!(trie.delete(word));
    }
    trie.compact();
    assert!(trie.is_empty());
    assert_eq!(trie.node_count(), 1);
    assert_eq!(trie.insert("cat", Term(5)), None);
    assert_eq!(trie.get("cat"), Some(&Term(5)));
}

#[test]
fn lowercases_every_key_and_prefix_operation() {
    let mut trie = Trie::case_insensitive();
    trie.extend([("İstanbul", 1), ("İS", 2), ("CAFÉ", 3), ("Straße", 4)]);

    assert_eq!(trie.insert("i\u{307}STANBUL", 6), Some(1));
    assert_eq!(trie.len(), 4);
    assert_eq!(trie.get("İSTANBUL"), Some(&6));
    assert_eq!(trie.get("Istanbul"), None);
    assert_eq!(trie.get("café"), Some(&3));
    assert_eq!(trie.get("cafe\u{301}"), None);
    assert_eq!(trie.get("STRASSE"), None);
    assert!(trie.prefix_search("İs"));
    assert_eq!(
        trie.prefix_iter("İS").collect::<Vec<_>>(),
        vec![("i\u{307}s".into(), &2), ("i\u{307}stanbul".into(), &6)]
    );
    assert_eq!(trie.auto_complete("İS", 1), ["i\u{307}s"]);
    assert_eq!(
        trie.top_k("İS", 1, |v| *v),
        vec![("i\u{307}stanbul".into(), &6)]
    );
    assert!(trie.delete("İSTANBUL"));
    assert_eq!(trie.get("i\u{307}stanbul"), None);
    assert!(trie.delete("i\u{307}s"));
    assert!(!trie.prefix_search("İS"));
}

#[test]
fn prefix_iteration_handles_deep_unicode_keys_and_exhaustion() {
    let key = "🦀".repeat(25_000);
    let mut trie = Trie::new();
    trie.insert("", 0);
    trie.insert(&key, 1);
    trie.insert("🦀é", 2);
    let prefix = String::from("🦀");
    let mut matches = trie.prefix_iter(&prefix);
    drop(prefix);
    assert_eq!(matches.next(), Some(("🦀é".into(), &2)));
    assert_eq!(matches.next(), Some((key, &1)));
    assert_eq!(matches.next(), None);
    assert_eq!(matches.next(), None);
    assert_eq!(trie.iter().next(), Some((String::new(), &0)));
    assert_eq!(trie.prefix_iter("x").next(), None);
}

#[test]
fn rank_orders_by_score_then_key_and_handles_limits() {
    let trie = [
        ("apple", 7),
        ("ape", 2),
        ("app", 7),
        ("apron", 9),
        ("apt", 7),
        ("a", 99),
    ]
    .into_iter()
    .collect::<Trie<_>>();
    assert_eq!(
        trie.top_k("ap", 3, |value| *value),
        vec![
            ("apron".into(), &9),
            ("app".into(), &7),
            ("apple".into(), &7)
        ]
    );
    assert_eq!(trie.top_k("ap", usize::MAX, |v| *v).len(), 5);
    assert!(
        trie.top_k("ap", 0, |_| -> i32 { panic!("must not score") })
            .is_empty()
    );
    assert!(
        trie.top_k("b", 3, |_| -> i32 { panic!("no match to score") })
            .is_empty()
    );
}

fn random(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state as usize
}

#[test]
fn mixed_operations_match_a_btree_map() {
    let keys: Vec<_> = [""]
        .into_iter()
        .map(str::to_owned)
        .chain(
            ["a", "A", "ab", "å", "é", "e\u{301}", "İ", "i\u{307}", "🦀"]
                .into_iter()
                .flat_map(|stem| {
                    ["", "A", "B", "α", "🦀s"]
                        .into_iter()
                        .map(move |suffix| format!("{stem}{suffix}"))
                }),
        )
        .collect();

    for lowercase in [false, true] {
        let mut map = BTreeMap::new();
        let mut trie = if lowercase {
            Trie::case_insensitive()
        } else {
            Trie::new()
        };
        let mut state = 0x76bb_aca9_55bc_d247;

        let normalize = |s: &str| -> String {
            if lowercase {
                s.chars().flat_map(char::to_lowercase).collect()
            } else {
                s.to_owned()
            }
        };

        for step in 0..8_000 {
            let key = &keys[random(&mut state) % keys.len()];
            let canonical = normalize(key);
            match random(&mut state) % 5 {
                0 | 1 => {
                    let value = random(&mut state) % 13;
                    assert_eq!(trie.insert(key, value), map.insert(canonical, value));
                }
                2 => assert_eq!(trie.delete(key), map.remove(&canonical).is_some()),
                3 => assert_eq!(trie.get(key), map.get(&canonical)),
                _ => {
                    let positions: Vec<_> = key
                        .char_indices()
                        .map(|(i, _)| i)
                        .chain([key.len()])
                        .collect();
                    let prefix = &key[..positions[random(&mut state) % positions.len()]];
                    let canonical_prefix = normalize(prefix);
                    let expected: Vec<_> = map
                        .range(canonical_prefix.clone()..)
                        .take_while(|(key, _)| key.starts_with(&canonical_prefix))
                        .map(|(key, value)| (key.clone(), value))
                        .collect();

                    assert_eq!(
                        trie.prefix_search(prefix),
                        prefix.is_empty() || !expected.is_empty()
                    );
                    assert_eq!(trie.prefix_iter(prefix).collect::<Vec<_>>(), expected);
                    let k = random(&mut state) % 12;
                    let mut ranked = expected;
                    ranked.sort_unstable_by(|(key_a, value_a), (key_b, value_b)| {
                        (Reverse(*value_a), key_a).cmp(&(Reverse(*value_b), key_b))
                    });
                    ranked.truncate(k);
                    assert_eq!(trie.top_k(prefix, k, |value| *value), ranked);
                }
            }
            assert_eq!(trie.len(), map.len());
            assert_eq!(trie.is_empty(), map.is_empty());
            if step % 113 == 0 {
                trie.compact();
                assert!(
                    trie.iter()
                        .eq(map.iter().map(|(key, value)| (key.clone(), value)))
                );
            }
        }

        assert!(
            trie.iter()
                .eq(map.iter().map(|(key, value)| (key.clone(), value)))
        );
    }
}
