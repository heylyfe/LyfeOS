use std::collections::VecDeque;

use crate::content::ClipboardContent;

/// Several items to paste one after another, in the order they were added.
/// Lives in memory only.
#[derive(Default)]
pub struct PasteQueue {
    items: VecDeque<ClipboardContent>,
    /// New copies join the queue by themselves.
    pub collecting: bool,
}

impl PasteQueue {
    pub fn add(&mut self, content: ClipboardContent) {
        self.items.push_back(content);
    }

    /// A new copy. Copying the same thing twice in a row counts once, because
    /// many apps announce one copy more than once.
    pub fn collect(&mut self, content: &ClipboardContent) {
        if self.collecting && self.items.back() != Some(content) {
            self.items.push_back(content.clone());
        }
    }

    pub fn next(&self) -> Option<&ClipboardContent> {
        self.items.front()
    }

    /// The next item is pasted. Ends collecting: what is pasted now lands on
    /// the clipboard, and must not join the queue again.
    pub fn done(&mut self) {
        self.collecting = false;
        self.items.pop_front();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.collecting = false;
        self.items.clear();
    }
}
