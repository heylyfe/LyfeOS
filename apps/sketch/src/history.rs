use crate::document::DocumentData;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    label: String,
    pub(crate) before: DocumentData,
    pub(crate) after: DocumentData,
    bytes: usize,
}

impl HistoryEntry {
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[derive(Debug, Default)]
pub struct History {
    pub(crate) undo: VecDeque<HistoryEntry>,
    pub(crate) redo: VecDeque<HistoryEntry>,
    bytes: usize,
}

impl History {
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().map(|entry| entry.label())
    }

    pub(crate) fn push(
        &mut self,
        label: &str,
        before: DocumentData,
        after: DocumentData,
        base_bytes: usize,
        memory_cap: usize,
    ) -> usize {
        self.clear_redo();
        let bytes = before
            .memory_bytes()
            .saturating_add(after.memory_bytes())
            .saturating_add(label.len());
        self.bytes = self.bytes.saturating_add(bytes);
        self.undo.push_back(HistoryEntry {
            label: label.to_owned(),
            before,
            after,
            bytes,
        });
        self.evict(base_bytes, memory_cap)
    }

    pub(crate) fn evict(&mut self, base_bytes: usize, memory_cap: usize) -> usize {
        let mut evicted = 0;
        while base_bytes.saturating_add(self.bytes) > memory_cap && !self.undo.is_empty() {
            if let Some(entry) = self.undo.pop_front() {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                evicted += 1;
            }
        }
        while base_bytes.saturating_add(self.bytes) > memory_cap && !self.redo.is_empty() {
            if let Some(entry) = self.redo.pop_front() {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                evicted += 1;
            }
        }
        evicted
    }

    pub(crate) fn undo(&mut self, data: &mut DocumentData) -> Option<String> {
        let mut entry = self.undo.pop_back()?;
        let label = entry.label.clone();
        std::mem::swap(data, &mut entry.before);
        self.redo.push_back(entry);
        Some(label)
    }

    pub(crate) fn redo(&mut self, data: &mut DocumentData) -> Option<String> {
        let mut entry = self.redo.pop_back()?;
        let label = entry.label.clone();
        std::mem::swap(data, &mut entry.after);
        self.undo.push_back(entry);
        Some(label)
    }

    fn clear_redo(&mut self) {
        for entry in self.redo.drain(..) {
            self.bytes = self.bytes.saturating_sub(entry.bytes);
        }
    }
}
