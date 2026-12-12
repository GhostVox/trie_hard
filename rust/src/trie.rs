//! The trie and its prefix iterator.

use std::borrow::Cow;
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::iter::FusedIterator;
use std::slice;

use crate::trie_node::TrieNode;

/// A UTF-8 prefix tree that stores a value for each key.
///
/// Keys are case-sensitive by default. Use [`Trie::case_insensitive`] to
/// apply Unicode lowercase mappings. Iteration yields keys in lexicographic order.
///
/// ```
/// use trie_hard_rs::Trie;
///
/// let mut terms = Trie::case_insensitive();
/// terms.insert("Inbox", 25);
/// terms.insert("Invoice", 10);
/// assert_eq!(terms.get("INBOX"), Some(&25));
/// assert_eq!(terms.top_k("in", 1, |count| *count), vec![("inbox".into(), &25)]);
/// ```
pub struct Trie<TValue> {
    nodes: Vec<TrieNode<TValue>>,
    free: Vec<u32>,
    len: usize,
    lowercase: bool,
}

impl<TValue> Trie<TValue> {
    /// Creates an empty, case-sensitive trie.
    #[inline]
    pub fn new() -> Self {
        Self::with_capacity(1)
    }

    /// Creates an empty, case-sensitive trie with room for at least `capacity`
    /// arena slots, including the root.
    pub fn with_capacity(capacity: usize) -> Self {
        let mut nodes = Vec::with_capacity(capacity.max(1));
        nodes.push(TrieNode::new());
        Self {
            nodes,
            free: Vec::new(),
            len: 0,
            lowercase: false,
        }
    }

    /// Creates an empty trie that lowercases keys and prefixes using
    /// [`char::to_lowercase`], including mappings that produce several characters.
    ///
    /// Keys returned by iteration and autocomplete use their lowercase spelling.
    /// Keys with the same lowercase spelling share one value. Lowercasing is
    /// locale-independent and performs neither full case folding nor NFKC or
    /// other Unicode normalization. Canonically equivalent spellings can
    /// therefore remain distinct.
    pub fn case_insensitive() -> Self {
        Self {
            lowercase: true,
            ..Self::new()
        }
    }

    /// Returns the number of stored keys.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns whether the trie has no stored keys.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the number of occupied and reusable arena slots, including the root.
    ///
    /// Deletion makes slots reusable. Use [`Trie::compact`] to release them.
    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    fn normalize<'a>(&self, key: &'a str) -> Cow<'a, str> {
        if self.lowercase {
            Cow::Owned(key.chars().flat_map(char::to_lowercase).collect())
        } else {
            Cow::Borrowed(key)
        }
    }

    fn alloc_node(&mut self) -> u32 {
        if let Some(index) = self.free.pop() {
            let node = &mut self.nodes[index as usize];
            node.value = None;
            node.children.clear();
            return index;
        }
        let index =
            u32::try_from(self.nodes.len()).expect("trie arena exceeded its u32 index limit");
        self.nodes.push(TrieNode::new());
        index
    }

    /// Inserts a key and its value, returning the previous value if the key existed.
    ///
    /// The empty string is a valid key.
    ///
    /// # Panics
    ///
    /// Panics if a new arena slot would exceed the `u32` index limit.
    pub fn insert(&mut self, key: &str, value: TValue) -> Option<TValue> {
        let key = self.normalize(key);
        let mut current = 0;
        for c in key.chars() {
            let node = &self.nodes[current as usize];
            current = match node.child_position(c) {
                Ok(position) => node.children[position].1,
                Err(position) => {
                    let index = self.alloc_node();
                    self.nodes[current as usize]
                        .children
                        .insert(position, (c, index));
                    index
                }
            };
        }

        let previous = self.nodes[current as usize].value.replace(value);
        if previous.is_none() {
            self.len += 1;
        }
        previous
    }

    #[inline]
    fn find_node(&self, key: &str) -> Option<u32> {
        let mut current = 0;
        for c in key.chars() {
            current = self.nodes[current as usize].get_child(c)?;
        }
        Some(current)
    }

    /// Returns a reference to the value for the given key, if present.
    #[inline]
    pub fn get(&self, key: &str) -> Option<&TValue> {
        self.find_node(&self.normalize(key))
            .and_then(|index| self.nodes[index as usize].value.as_ref())
    }

    /// Removes a key and its value, returning whether the key was present.
    ///
    /// Dead branches are pruned and their slots are kept for reuse.
    pub fn delete(&mut self, key: &str) -> bool {
        let key = self.normalize(key);
        let mut path = Vec::with_capacity(key.len());
        let mut child = 0;
        for c in key.chars() {
            let node = &self.nodes[child as usize];
            let Ok(position) = node.child_position(c) else {
                return false;
            };
            path.push((child, position));
            child = node.children[position].1;
        }

        let Some(value) = self.nodes[child as usize].value.take() else {
            return false;
        };
        self.len -= 1;

        for (parent, position) in path.into_iter().rev() {
            let node = &self.nodes[child as usize];
            if node.value.is_some() || !node.children.is_empty() {
                break;
            }
            self.nodes[parent as usize].children.remove(position);
            self.free.push(child);
            child = parent;
        }

        drop(value);
        true
    }

    /// Packs live nodes densely and releases unused arena storage.
    ///
    /// This remaps child indices without cloning values. It takes time linear
    /// in the number of arena slots and may allocate a temporary index table.
    pub fn compact(&mut self) {
        if !self.free.is_empty() {
            let mut remap = vec![0; self.nodes.len()];
            for index in self.free.drain(..) {
                remap[index as usize] = u32::MAX;
            }

            let mut old_index = 0;
            let mut next_index = 0;
            self.nodes.retain(|_| {
                let mapped = &mut remap[old_index];
                old_index += 1;
                if *mapped == u32::MAX {
                    return false;
                }
                // The new index is at most the old index, which already fits in u32.
                *mapped = next_index as u32;
                next_index += 1;
                true
            });

            for node in &mut self.nodes {
                for (_, child) in &mut node.children {
                    *child = remap[*child as usize];
                }
            }
        }
        self.nodes.shrink_to_fit();
        self.free.shrink_to_fit();
    }

    /// Returns whether a key starts with the given prefix.
    ///
    /// The empty prefix always matches, including in an empty trie.
    #[inline]
    pub fn prefix_search(&self, prefix: &str) -> bool {
        self.find_node(&self.normalize(prefix)).is_some()
    }

    /// Iterates over all keys and their values in lexicographic order.
    #[inline]
    pub fn iter(&self) -> Iter<'_, TValue> {
        self.prefix_iter("")
    }

    /// Iterates over keys with the given prefix and their values in lexicographic order.
    ///
    /// If the prefix is itself a key, it is yielded first. Each key is returned
    /// as an owned string and each value as a shared reference.
    pub fn prefix_iter(&self, prefix: &str) -> Iter<'_, TValue> {
        let prefix = self.normalize(prefix);
        let start = self.find_node(&prefix);
        Iter {
            nodes: &self.nodes,
            start,
            stack: Vec::new(),
            key: if start.is_some() {
                prefix.into_owned()
            } else {
                String::new()
            },
        }
    }

    /// Returns up to `max_results` keys with the given prefix, in lexicographic order.
    pub fn auto_complete(&self, prefix: &str, max_results: usize) -> Vec<String> {
        if max_results == 0 {
            return Vec::new();
        }
        self.prefix_iter(prefix)
            .take(max_results)
            .map(|(key, _)| key)
            .collect()
    }

    /// Returns up to `k` matching keys with their values, highest score first.
    ///
    /// Equal scores are ordered by ascending key. Examines all matching keys
    /// and retains at most `k` scored entries. A zero limit skips traversal
    /// and scoring.
    pub fn top_k<S: Ord>(
        &self,
        prefix: &str,
        k: usize,
        score: impl Fn(&TValue) -> S,
    ) -> Vec<(String, &TValue)> {
        if k == 0 {
            return Vec::new();
        }

        let mut matches = self.prefix_iter(prefix);
        let mut heap: BinaryHeap<Reverse<RankedEntry<'_, TValue, S>>> = BinaryHeap::new();
        while let Some((key, value)) = matches.next_entry() {
            let score = score(value);
            if heap.len() < k {
                heap.push(Reverse(RankedEntry {
                    key: key.to_owned(),
                    value,
                    score,
                }));
                continue;
            }

            let mut worst = heap.peek_mut().expect("a full heap has at least one entry");
            if (&score, Reverse(key)) > worst.0.rank() {
                let entry = &mut worst.0;
                entry.key.clear();
                entry.key.push_str(key);
                entry.value = value;
                entry.score = score;
            }
        }

        heap.into_sorted_vec()
            .into_iter()
            .map(|Reverse(entry)| (entry.key, entry.value))
            .collect()
    }

    /// Inserts each item as a key with a value computed by `value_generator`.
    pub fn add_word_list<T, F>(&mut self, items: &[T], value_generator: F)
    where
        T: AsRef<str>,
        F: Fn(&T) -> TValue,
    {
        self.extend(items.iter().map(|item| (item, value_generator(item))));
    }
}

impl<TValue> Default for Trie<TValue> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<K: AsRef<str>, TValue> Extend<(K, TValue)> for Trie<TValue> {
    fn extend<I: IntoIterator<Item = (K, TValue)>>(&mut self, iter: I) {
        for (key, value) in iter {
            self.insert(key.as_ref(), value);
        }
    }
}

impl<K: AsRef<str>, TValue> FromIterator<(K, TValue)> for Trie<TValue> {
    fn from_iter<I: IntoIterator<Item = (K, TValue)>>(iter: I) -> Self {
        let mut trie = Self::new();
        trie.extend(iter);
        trie
    }
}

/// A lexicographic iterator over owned keys and borrowed values in a [`Trie`].
///
/// Created by [`Trie::iter`] or [`Trie::prefix_iter`].
pub struct Iter<'a, TValue> {
    nodes: &'a [TrieNode<TValue>],
    start: Option<u32>,
    stack: Vec<slice::Iter<'a, (char, u32)>>,
    key: String,
}

impl<'a, TValue> Iter<'a, TValue> {
    fn next_child(&mut self) -> Option<u32> {
        while let Some(children) = self.stack.last_mut() {
            if let Some(&(c, index)) = children.next() {
                self.key.push(c);
                return Some(index);
            }
            self.stack.pop();
            self.key.pop();
        }
        None
    }

    // Ranking can inspect the shared traversal buffer and copy only retained keys.
    fn next_entry(&mut self) -> Option<(&str, &'a TValue)> {
        let mut next = self.start.take().or_else(|| self.next_child());
        while let Some(index) = next {
            let node = &self.nodes[index as usize];
            self.stack.push(node.children.iter());
            if let Some(value) = &node.value {
                return Some((&self.key, value));
            }
            next = self.next_child();
        }
        None
    }
}

impl<'a, TValue> Iterator for Iter<'a, TValue> {
    type Item = (String, &'a TValue);

    fn next(&mut self) -> Option<Self::Item> {
        self.next_entry()
            .map(|(key, value)| (key.to_owned(), value))
    }
}

impl<TValue> FusedIterator for Iter<'_, TValue> {}

struct RankedEntry<'a, TValue, S> {
    key: String,
    value: &'a TValue,
    score: S,
}

impl<TValue, S> RankedEntry<'_, TValue, S> {
    fn rank(&self) -> (&S, Reverse<&str>) {
        (&self.score, Reverse(self.key.as_str()))
    }
}

impl<TValue, S: Ord> Ord for RankedEntry<'_, TValue, S> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl<TValue, S: Ord> PartialOrd for RankedEntry<'_, TValue, S> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<TValue, S: Ord> PartialEq for RankedEntry<'_, TValue, S> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl<TValue, S: Ord> Eq for RankedEntry<'_, TValue, S> {}
