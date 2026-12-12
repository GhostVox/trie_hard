# Changelog

## 0.2.0

### API changes from 0.1.0

- `insert(key, value)` takes the value by ownership and returns the previous
  value as `Option<TValue>`. Pass `value.clone()` if you need to retain your
  own copy. `Trie<TValue>` and `add_word_list` now support values without
  a `Clone` bound.
- `delete("")` removes the empty key, which can already be inserted and read.
- `auto_complete(prefix, limit)` keeps its signature and returns keys in
  lexicographic order. Limited queries now yield the first matching keys in
  that order.

### Added

- `prefix_iter` and `iter` yield `(String, &TValue)` pairs.
- `top_k` ranks matching keys by score, with equal scores ordered by ascending key.
- `Trie::case_insensitive()` applies Unicode lowercase mappings to keys and
  query prefixes. Returned keys use their lowercase spelling.
- `len`, `is_empty`, `node_count`, `with_capacity`, `Extend`, and `FromIterator`.

### Storage and performance

- Arena nodes use sorted vectors of child indices. Delete prunes unused branches
  and makes their slots available for reuse. `compact` packs live slots and
  releases unused arena storage.
- Autocomplete walks the trie iteratively and reuses a UTF-8 key buffer.
- Criterion compares common operations on a 100,000-term corpus with the
  published 0.1.0 crate.
