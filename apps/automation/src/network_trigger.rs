use std::sync::Arc;

use network_diagnostics::{GamingHealthSource, GamingHealthState};

use crate::UserTrigger;

pub const NETWORK_TRIGGER_SOURCE: &str = "network.gaming";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NetworkTriggerOn {
    Unstable,
    Bad,
    Good,
}

impl NetworkTriggerOn {
    fn state(self) -> GamingHealthState {
        match self {
            Self::Unstable => GamingHealthState::Unstable,
            Self::Bad => GamingHealthState::Bad,
            Self::Good => GamingHealthState::Good,
        }
    }

    fn event(self) -> &'static str {
        match self {
            Self::Unstable => "entered-unstable",
            Self::Bad => "entered-bad",
            Self::Good => "recovered-good",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkTriggerEvent {
    pub trigger: UserTrigger,
    pub state: GamingHealthState,
    pub reason: String,
    pub sequence: u64,
}

pub trait NetworkTriggerSource: Send {
    fn poll_network_trigger(&mut self) -> Option<NetworkTriggerEvent>;
}

pub struct NetworkHealthTrigger {
    source: Arc<dyn GamingHealthSource>,
    trigger_on: NetworkTriggerOn,
    previous: Option<GamingHealthState>,
}

impl NetworkHealthTrigger {
    pub fn new(source: Arc<dyn GamingHealthSource>, trigger_on: NetworkTriggerOn) -> Self {
        Self {
            source,
            trigger_on,
            previous: None,
        }
    }

    pub fn poll(&mut self) -> Option<NetworkTriggerEvent> {
        let snapshot = self.source.read_gaming_health();
        let current = match snapshot.state {
            Some(state) => state,
            None => {
                self.previous = None;
                return None;
            }
        };
        let previous = self.previous.replace(current);
        if previous.is_none() || previous == Some(current) || current != self.trigger_on.state() {
            return None;
        }
        Some(NetworkTriggerEvent {
            trigger: UserTrigger::new(NETWORK_TRIGGER_SOURCE, self.trigger_on.event()),
            state: current,
            reason: snapshot.reason,
            sequence: snapshot.sequence,
        })
    }
}

impl NetworkTriggerSource for NetworkHealthTrigger {
    fn poll_network_trigger(&mut self) -> Option<NetworkTriggerEvent> {
        self.poll()
    }
}
