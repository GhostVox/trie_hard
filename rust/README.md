# trie_hard_rs

[![Crates.io](https://img.shields.io/crates/v/trie_hard_rs.svg)](https://crates.io/crates/trie_hard_rs)
[![Documentation](https://docs.rs/trie_hard_rs/badge.svg)](https://docs.rs/trie_hard_rs)
[![Rust tests](https://github.com/GhostVox/trie_hard/actions/workflows/rust_test.yml/badge.svg)](https://github.com/GhostVox/trie_hard/actions/workflows/rust_test.yml)

An arena-backed UTF-8 trie for term dictionaries, exact lookup, and autocomplete. Store application data such as term frequencies or posting lists alongside each key. Values can be any type.

## Quick start

Add the dependency to Cargo.toml.

```toml
[dependencies]
trie_hard_rs = "0.2"
```

```rust
use trie_hard_rs::Trie;

let mut terms = Trie::case_insensitive();
terms.extend([("Invoice", 12), ("Invitation", 5), ("Inbox", 20)]);

// Exact lookup and prefix search accept the same casing variants.
assert_eq!(terms.get("INVOICE"), Some(&12));
assert!(terms.prefix_search("IN"));

// Get keys with or without their values in lexicographic order.
assert_eq!(terms.auto_complete("in", 2), ["inbox", "invitation"]);
let matches: Vec<_> = terms.prefix_iter("inv").collect();
assert_eq!(matches, vec![("invitation".into(), &5), ("invoice".into(), &12)]);

// Rank by frequency. Equal scores are ordered by ascending key.
assert_eq!(
    terms.top_k("in", 2, |frequency| *frequency),
    vec![("inbox".into(), &20), ("invoice".into(), &12)],
);

// Replacing an entry returns its old value.
assert_eq!(terms.insert("inbox", 24), Some(20));
assert!(terms.delete("invitation"));
assert_eq!(terms.len(), 2);
terms.compact();
```

`Trie::new()`, `Default`, and collecting `(key, value)` pairs into a `Trie`
create case-sensitive dictionaries. `Trie::case_insensitive()` applies
`char::to_lowercase` to keys and query prefixes, including mappings such as
`İ` to `i̇` (an `i` followed by a combining dot). Matching spellings
share one value, and iteration returns lowercase keys. This is
locale-independent lowercase matching without full case folding or Unicode
normalization such as NFKC. For example, `Straße` and `STRASSE` remain distinct.

## Storage and queries

- `len()` counts stored keys. `node_count()` counts arena slots, including
  the root and slots available for reuse after deletion. `compact()` packs
  live slots and releases unused arena storage.
- `iter()` and `prefix_iter()` yield owned keys with borrowed values. The traversal
  uses an explicit stack and reuses one UTF-8 buffer while walking the trie.
- `auto_complete()` stops after its result limit. `top_k()` scores every match
  and stores up to `k` candidates in a heap.

## Benchmarks

The release comparison uses 100,000 distinct generated terms and a dev
dependency on [the published 0.1.0 crate](https://crates.io/crates/trie_hard_rs/0.1.0).
The ranked baseline collects all completions, looks up their values, sorts by
descending score and ascending key, and truncates to 10.

Criterion point estimates per workload on an AMD Ryzen AI 9 HX 370 with
Rust 1.97.1.

| Workload | 0.1.0 | 0.2.0 | Speedup |
|---|---:|---:|---:|
| Insert 100,000 terms | 24.01 ms | 7.60 ms | 3.16× |
| Get 4,096 keys (75% hits) | 491.76 µs | 214.89 µs | 2.29× |
| Autocomplete 8 prefixes, up to 10 each | 3.53 µs | 1.34 µs | 2.63× |
| Delete and reinsert 1,024 keys | 314.57 µs | 120.82 µs | 2.60× |
| Rank the top 10 for 8 prefixes | 1,172.80 µs | 40.81 µs | 28.74× |

Children are kept in sorted vectors so iteration can yield keys in order.
The lookup microbenchmark mixes 1,024 hits and misses per batch. At fan-out 4,
linear and binary search took 0.98 and 1.10 µs, respectively. At fan-out 8 they
were close at 1.64 and 1.59 µs. At fan-out 32, linear search took 5.28 µs and
binary search took 2.85 µs. The trie uses linear search through 8 children and
binary search above that.

Run the two Criterion groups from the Rust crate directory.

```sh
while pgrep -x cargo >/dev/null || pgrep -x rustc >/dev/null; do sleep 20; done
cargo bench -j 4 --bench trie_benchmarks -- 'release_100k|children_lookup' \
    --warm-up-time 1 --measurement-time 2 --sample-size 25
```

See [CHANGELOG.md](CHANGELOG.md) for 0.1.0 migration details.

## License

Licensed under either [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.
