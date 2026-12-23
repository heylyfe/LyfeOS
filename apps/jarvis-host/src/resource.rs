use notifications_core::PolicyState;
pub use notifications_core::{ActivityPoll, FixedActivity, ResourceEngineActivity};

/// What the other apps go by counts here too. JARVIS's own sensors stay: they
/// also see low memory, and work without Session.
pub struct WithSession<A, G> {
    own: A,
    gaming: G,
}

impl<A: ActivityPoll, G: Fn() -> Option<bool>> WithSession<A, G> {
    pub fn new(own: A, gaming: G) -> Self {
        Self { own, gaming }
    }
}

impl<A: ActivityPoll, G: Fn() -> Option<bool>> ActivityPoll for WithSession<A, G> {
    fn poll(&mut self) -> Result<PolicyState, String> {
        Ok(match self.own.poll()? {
            PolicyState::Normal if (self.gaming)() == Some(true) => PolicyState::Gaming,
            state => state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_can_quiet_jarvis_but_never_hide_low_memory() {
        let poll = |own, gaming| {
            WithSession::new(FixedActivity::new(own), move || gaming)
                .poll()
                .unwrap()
        };
        assert_eq!(poll(PolicyState::Normal, Some(true)), PolicyState::Gaming);
        assert_eq!(
            poll(PolicyState::Pressure, Some(true)),
            PolicyState::Pressure
        );
        assert_eq!(poll(PolicyState::Standby, Some(true)), PolicyState::Standby);
        assert_eq!(poll(PolicyState::Normal, Some(false)), PolicyState::Normal);
        // Its own sensors still count, and are all there is without Session.
        assert_eq!(poll(PolicyState::Gaming, Some(false)), PolicyState::Gaming);
        assert_eq!(poll(PolicyState::Gaming, None), PolicyState::Gaming);
    }
}
