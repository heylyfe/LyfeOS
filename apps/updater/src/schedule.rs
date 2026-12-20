use network_diagnostics::{MeteredStatus, NetworkDiagnostics};
use resource_engine::{PolicyEngine, PolicyState};

pub trait GamingMode {
    fn gaming_mode(&mut self) -> Result<bool, String>;
}

pub trait MeteredNetwork {
    fn metered(&mut self) -> Result<bool, String>;
}

impl GamingMode for PolicyEngine {
    fn gaming_mode(&mut self) -> Result<bool, String> {
        match self.state() {
            Some(PolicyState::Gaming) => Ok(true),
            Some(_) => Ok(false),
            None => Err("Resource Engine has not produced a policy state".to_string()),
        }
    }
}

impl<T: NetworkDiagnostics> MeteredNetwork for T {
    fn metered(&mut self) -> Result<bool, String> {
        let snapshot = self.sample().map_err(|error| error.to_string())?;
        match snapshot.metered {
            MeteredStatus::Metered => Ok(true),
            MeteredStatus::Unmetered => Ok(false),
            MeteredStatus::Unknown => Err("Network crate has no metered-status sample".to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleBlock {
    GamingMode,
    MeteredNetwork,
    ResourceStatusUnavailable(String),
    NetworkStatusUnavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleDecision {
    Allow,
    Defer(Vec<ScheduleBlock>),
}

pub struct UpdateScheduler<G, N> {
    resource: G,
    network: N,
}

impl<G: GamingMode, N: MeteredNetwork> UpdateScheduler<G, N> {
    pub fn new(resource: G, network: N) -> Self {
        Self { resource, network }
    }

    pub fn evaluate(&mut self) -> ScheduleDecision {
        let resource = self.resource.gaming_mode();
        let network = self.network.metered();
        let mut blocks = Vec::new();
        match resource {
            Ok(true) => blocks.push(ScheduleBlock::GamingMode),
            Ok(false) => {}
            Err(error) => blocks.push(ScheduleBlock::ResourceStatusUnavailable(error)),
        }
        match network {
            Ok(true) => blocks.push(ScheduleBlock::MeteredNetwork),
            Ok(false) => {}
            Err(error) => blocks.push(ScheduleBlock::NetworkStatusUnavailable(error)),
        }
        if blocks.is_empty() {
            ScheduleDecision::Allow
        } else {
            ScheduleDecision::Defer(blocks)
        }
    }

    pub fn resource_mut(&mut self) -> &mut G {
        &mut self.resource
    }

    pub fn network_mut(&mut self) -> &mut N {
        &mut self.network
    }
}

#[cfg(test)]
mod tests {
    use network_diagnostics::{Connectivity, DnsProbe, FakeDiagnostics, Snapshot};
    use resource_engine::PolicyConfig;

    use super::*;

    struct FakeGaming(Result<bool, String>);

    impl GamingMode for FakeGaming {
        fn gaming_mode(&mut self) -> Result<bool, String> {
            self.0.clone()
        }
    }

    struct FakeMetered(Result<bool, String>);

    impl MeteredNetwork for FakeMetered {
        fn metered(&mut self) -> Result<bool, String> {
            self.0.clone()
        }
    }

    #[test]
    fn scheduler_allows_only_known_idle_unmetered_state() {
        let mut scheduler = UpdateScheduler::new(FakeGaming(Ok(false)), FakeMetered(Ok(false)));
        assert_eq!(scheduler.evaluate(), ScheduleDecision::Allow);
    }

    #[test]
    fn scheduler_defers_for_gaming_metered_and_unknown_states() {
        let mut scheduler = UpdateScheduler::new(FakeGaming(Ok(true)), FakeMetered(Ok(true)));
        assert_eq!(
            scheduler.evaluate(),
            ScheduleDecision::Defer(vec![
                ScheduleBlock::GamingMode,
                ScheduleBlock::MeteredNetwork
            ])
        );

        let mut scheduler = UpdateScheduler::new(
            FakeGaming(Err("no sample".to_string())),
            FakeMetered(Err("unknown".to_string())),
        );
        assert!(matches!(
            scheduler.evaluate(),
            ScheduleDecision::Defer(blocks)
                if blocks.len() == 2
                    && matches!(blocks[0], ScheduleBlock::ResourceStatusUnavailable(_))
                    && matches!(blocks[1], ScheduleBlock::NetworkStatusUnavailable(_))
        ));
    }

    #[test]
    fn resource_engine_without_a_sample_fails_closed() {
        let engine = PolicyEngine::new(PolicyConfig::default()).unwrap();
        let mut scheduler = UpdateScheduler::new(engine, FakeMetered(Ok(false)));
        assert!(matches!(
            scheduler.evaluate(),
            ScheduleDecision::Defer(blocks)
                if matches!(&blocks[0], ScheduleBlock::ResourceStatusUnavailable(_))
        ));
    }

    #[test]
    fn network_adapter_reads_metered_status_and_rejects_unknown() {
        let snapshot = Snapshot::new(Vec::new(), Connectivity::new(0), DnsProbe::not_configured())
            .with_metered(MeteredStatus::Metered);
        let mut diagnostics = FakeDiagnostics::new(snapshot);
        assert_eq!(diagnostics.metered(), Ok(true));

        let snapshot = Snapshot::new(Vec::new(), Connectivity::new(0), DnsProbe::not_configured());
        let mut diagnostics = FakeDiagnostics::new(snapshot);
        assert!(diagnostics.metered().is_err());
    }
}
