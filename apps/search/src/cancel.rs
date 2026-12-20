//! Cancellation primitives shared by every search provider.
//!
//! A [`CancelSource`] owns a generation counter. Each [`CancelToken`] remembers
//! the generation it was created in and is cancelled as soon as the source
//! advances. This makes stale-query rejection cheap (one atomic load) and
//! race-free: a token handed to a worker can never be un-cancelled.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Default)]
struct CancelState {
    generation: AtomicU64,
}

/// The owner of a cancellation generation. Held by the UI thread.
#[derive(Clone, Debug, Default)]
pub struct CancelSource {
    shared: Option<Arc<CancelState>>,
}

impl CancelSource {
    pub fn new() -> Self {
        Self {
            shared: Some(Arc::new(CancelState {
                generation: AtomicU64::new(0),
            })),
        }
    }

    /// Create a token for the current generation.
    pub fn token(&self) -> CancelToken {
        match &self.shared {
            Some(shared) => CancelToken {
                shared: Some(Arc::clone(shared)),
                generation: shared.generation.load(Ordering::SeqCst),
            },
            None => CancelToken::never(),
        }
    }

    /// Cancel every token created so far.
    pub fn cancel(&self) {
        if let Some(shared) = &self.shared {
            shared.generation.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn generation(&self) -> u64 {
        self.shared
            .as_ref()
            .map(|s| s.generation.load(Ordering::SeqCst))
            .unwrap_or(0)
    }
}

/// A cancellation token. Cheap to clone; never becomes valid again.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    shared: Option<Arc<CancelState>>,
    generation: u64,
}

impl CancelToken {
    /// A token that can never be cancelled (useful in tests).
    pub fn never() -> Self {
        Self::default()
    }

    pub fn is_cancelled(&self) -> bool {
        match &self.shared {
            Some(shared) => shared.generation.load(Ordering::Relaxed) != self.generation,
            None => false,
        }
    }

    /// Early-exit helper for provider loops.
    pub fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Returned when a provider stops because its query became stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_cancelled_only_after_source_advances() {
        let source = CancelSource::new();
        let old = source.token();
        assert!(!old.is_cancelled());
        source.cancel();
        assert!(old.is_cancelled());
        let fresh = source.token();
        assert!(!fresh.is_cancelled(), "new generation must be live again");
        assert!(old.is_cancelled(), "old token stays cancelled");
    }

    #[test]
    fn never_token_cannot_be_cancelled() {
        let token = CancelToken::never();
        assert!(!token.is_cancelled());
        assert!(token.check().is_ok());
    }

    #[test]
    fn clones_share_generation() {
        let source = CancelSource::new();
        let a = source.token();
        let b = a.clone();
        source.cancel();
        assert!(a.is_cancelled());
        assert!(b.is_cancelled());
    }
}
