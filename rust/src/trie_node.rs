pub(crate) struct TrieNode<TValue> {
    pub(crate) children: Vec<(char, u32)>,
    pub(crate) value: Option<TValue>,
}

impl<TValue> TrieNode<TValue> {
    #[inline]
    pub(crate) fn new() -> Self {
        Self {
            children: Vec::new(),
            value: None,
        }
    }

    // The vacant position also gives insert the offset needed to keep the edges sorted.
    #[inline]
    pub(crate) fn child_position(&self, character: char) -> Result<usize, usize> {
        if self.children.len() > 8 {
            return self.children.binary_search_by_key(&character, |&(c, _)| c);
        }
        for (position, &(c, _)) in self.children.iter().enumerate() {
            if c >= character {
                return if c == character {
                    Ok(position)
                } else {
                    Err(position)
                };
            }
        }
        Err(self.children.len())
    }

    #[inline]
    pub(crate) fn get_child(&self, character: char) -> Option<u32> {
        self.child_position(character)
            .ok()
            .map(|position| self.children[position].1)
    }
}
