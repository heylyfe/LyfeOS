use crate::consent::ConsentDecision;
use crate::error::SourceError;
use crate::model::{OperationReport, Package, PackageDetails};
use crate::process::CallControl;
use crate::source::SourceAdapter;
use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

pub const DEFAULT_CACHE_FRESH_FOR: Duration = Duration::from_secs(5 * 60);
pub const DEFAULT_CACHE_MAX_ENTRIES: usize = 64;
pub const DEFAULT_REFRESH_BUDGET: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CachePolicy {
    pub fresh_for: Duration,
    pub max_entries: usize,
}

impl CachePolicy {
    pub fn new(fresh_for: Duration, max_entries: usize) -> Self {
        Self {
            fresh_for,
            max_entries: max_entries.max(1),
        }
    }
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_FRESH_FOR, DEFAULT_CACHE_MAX_ENTRIES)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheStatus {
    Fresh,
    Refreshed,
    StaleFallback,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefreshReport {
    pub refreshed: usize,
    pub already_fresh: usize,
    pub failures: Vec<String>,
}

#[derive(Clone, Debug)]
struct CachedValue<T> {
    value: T,
    fetched: Instant,
    last_used: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum CacheKey {
    List,
    Search(String),
    Show(String),
}

impl fmt::Display for CacheKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::List => formatter.write_str("list"),
            Self::Search(query) => write!(formatter, "search:{query}"),
            Self::Show(id) => write!(formatter, "show:{id}"),
        }
    }
}

enum RefreshValue {
    List(Vec<Package>),
    Search(Vec<Package>),
    Show(Box<PackageDetails>),
}

pub struct CachedSource<A> {
    inner: A,
    policy: CachePolicy,
    list: Option<CachedValue<Vec<Package>>>,
    searches: BTreeMap<String, CachedValue<Vec<Package>>>,
    shows: BTreeMap<String, CachedValue<PackageDetails>>,
    tick: u64,
    last_read_status: CacheStatus,
}

impl<A: SourceAdapter> CachedSource<A> {
    pub fn new(inner: A, policy: CachePolicy) -> Self {
        Self {
            inner,
            policy,
            list: None,
            searches: BTreeMap::new(),
            shows: BTreeMap::new(),
            tick: 0,
            last_read_status: CacheStatus::Error,
        }
    }

    pub fn inner(&self) -> &A {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut A {
        &mut self.inner
    }

    pub fn into_inner(self) -> A {
        self.inner
    }

    pub fn set_policy(&mut self, policy: CachePolicy) {
        self.policy = policy;
        evict_bounded(&mut self.searches, self.policy);
        evict_bounded(&mut self.shows, self.policy);
    }

    pub fn last_read_status(&self) -> CacheStatus {
        self.last_read_status
    }

    pub fn cached_entries(&self) -> usize {
        usize::from(self.list.is_some()) + self.searches.len() + self.shows.len()
    }

    pub fn clear(&mut self) {
        self.list = None;
        self.searches.clear();
        self.shows.clear();
        self.last_read_status = CacheStatus::Error;
    }

    pub fn invalidate_package(&mut self, id: &str) {
        self.list = None;
        self.searches.clear();
        self.shows.remove(id);
    }

    pub fn refresh_stale(&mut self, control: &CallControl) -> Result<RefreshReport, SourceError> {
        let started = Instant::now();
        let (keys, already_fresh) = self.refresh_keys();
        let mut report = RefreshReport {
            refreshed: 0,
            already_fresh,
            failures: Vec::new(),
        };
        for key in keys {
            ensure_refresh_control(control, started)?;
            let result = match &key {
                CacheKey::List => self.inner.list().map(RefreshValue::List),
                CacheKey::Search(query) => self.inner.search(query).map(RefreshValue::Search),
                CacheKey::Show(id) => self
                    .inner
                    .show(id)
                    .map(|value| RefreshValue::Show(Box::new(value))),
            };
            ensure_refresh_control(control, started)?;
            match result {
                Ok(value) => {
                    let tick = self.next_tick();
                    match (key, value) {
                        (CacheKey::List, RefreshValue::List(value)) => {
                            self.store_list(value, tick);
                        }
                        (CacheKey::Search(key), RefreshValue::Search(value)) => {
                            self.store_search(key, value, tick);
                        }
                        (CacheKey::Show(key), RefreshValue::Show(value)) => {
                            self.store_show(key, *value, tick);
                        }
                        _ => {
                            return Err(SourceError::Parse(
                                "refresh result did not match its cache key".to_owned(),
                            ));
                        }
                    }
                    report.refreshed += 1;
                }
                Err(error) if can_use_stale(&error) => {
                    report.failures.push(key.to_string());
                }
                Err(error) => return Err(error),
            }
        }
        if !report.failures.is_empty() {
            self.last_read_status = CacheStatus::StaleFallback;
        } else if report.refreshed > 0 {
            self.last_read_status = CacheStatus::Refreshed;
        }
        Ok(report)
    }

    fn refresh_keys(&self) -> (Vec<CacheKey>, usize) {
        let mut keys = Vec::new();
        let mut fresh = 0;
        if let Some(entry) = &self.list {
            if self.is_fresh(entry) {
                fresh += 1;
            } else {
                keys.push(CacheKey::List);
            }
        }
        for (query, entry) in &self.searches {
            if self.is_fresh(entry) {
                fresh += 1;
            } else {
                keys.push(CacheKey::Search(query.clone()));
            }
        }
        for (id, entry) in &self.shows {
            if self.is_fresh(entry) {
                fresh += 1;
            } else {
                keys.push(CacheKey::Show(id.clone()));
            }
        }
        (keys, fresh)
    }

    fn is_fresh<T>(&self, entry: &CachedValue<T>) -> bool {
        entry.fetched.elapsed() < self.policy.fresh_for
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    fn store_list(&mut self, value: Vec<Package>, tick: u64) {
        self.list = Some(CachedValue {
            value,
            fetched: Instant::now(),
            last_used: tick,
        });
    }

    fn store_search(&mut self, key: String, value: Vec<Package>, tick: u64) {
        insert_bounded(&mut self.searches, key, value, self.policy, tick);
    }

    fn store_show(&mut self, key: String, value: PackageDetails, tick: u64) {
        insert_bounded(&mut self.shows, key, value, self.policy, tick);
    }

    fn fallback<T>(&mut self, stale: Option<T>, error: SourceError) -> Result<T, SourceError> {
        match stale {
            Some(value) if can_use_stale(&error) => {
                self.last_read_status = CacheStatus::StaleFallback;
                Ok(value)
            }
            _ => {
                self.last_read_status = CacheStatus::Error;
                Err(error)
            }
        }
    }
}

impl<A: SourceAdapter> SourceAdapter for CachedSource<A> {
    fn source(&self) -> &'static str {
        self.inner.source()
    }

    fn list(&mut self) -> Result<Vec<Package>, SourceError> {
        let tick = self.next_tick();
        let fresh_for = self.policy.fresh_for;
        let fresh = self.list.as_mut().map(|entry| {
            entry.last_used = tick;
            entry.fetched.elapsed() < fresh_for
        });
        if fresh == Some(true) {
            self.last_read_status = CacheStatus::Fresh;
            return self
                .list
                .as_ref()
                .map(|entry| entry.value.clone())
                .ok_or_else(|| SourceError::Parse("cached list disappeared".to_owned()));
        }
        let stale = self.list.as_ref().map(|entry| entry.value.clone());
        match self.inner.list() {
            Ok(value) => {
                self.store_list(value.clone(), tick);
                self.last_read_status = CacheStatus::Refreshed;
                Ok(value)
            }
            Err(error) => self.fallback(stale, error),
        }
    }

    fn search(&mut self, query: &str) -> Result<Vec<Package>, SourceError> {
        let key = query.to_owned();
        let tick = self.next_tick();
        let fresh_for = self.policy.fresh_for;
        let fresh = self.searches.get_mut(&key).map(|entry| {
            entry.last_used = tick;
            entry.fetched.elapsed() < fresh_for
        });
        if fresh == Some(true) {
            self.last_read_status = CacheStatus::Fresh;
            return self
                .searches
                .get(&key)
                .map(|entry| entry.value.clone())
                .ok_or_else(|| SourceError::Parse("cached search disappeared".to_owned()));
        }
        let stale = self.searches.get(&key).map(|entry| entry.value.clone());
        match self.inner.search(query) {
            Ok(value) => {
                self.store_search(key, value.clone(), tick);
                self.last_read_status = CacheStatus::Refreshed;
                Ok(value)
            }
            Err(error) => self.fallback(stale, error),
        }
    }

    fn show(&mut self, id: &str) -> Result<PackageDetails, SourceError> {
        let key = id.to_owned();
        let tick = self.next_tick();
        let fresh_for = self.policy.fresh_for;
        let fresh = self.shows.get_mut(&key).map(|entry| {
            entry.last_used = tick;
            entry.fetched.elapsed() < fresh_for
        });
        if fresh == Some(true) {
            self.last_read_status = CacheStatus::Fresh;
            return self
                .shows
                .get(&key)
                .map(|entry| entry.value.clone())
                .ok_or_else(|| {
                    SourceError::Parse("cached package details disappeared".to_owned())
                });
        }
        let stale = self.shows.get(&key).map(|entry| entry.value.clone());
        match self.inner.show(id) {
            Ok(value) => {
                self.store_show(key, value.clone(), tick);
                self.last_read_status = CacheStatus::Refreshed;
                Ok(value)
            }
            Err(error) => self.fallback(stale, error),
        }
    }

    fn install(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        let id = package.package.id.clone();
        let report = self.inner.install(package, decision)?;
        self.invalidate_package(&id);
        Ok(report)
    }

    fn uninstall(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        let id = package.package.id.clone();
        let report = self.inner.uninstall(package, decision)?;
        self.invalidate_package(&id);
        Ok(report)
    }
}

fn insert_bounded<T>(
    entries: &mut BTreeMap<String, CachedValue<T>>,
    key: String,
    value: T,
    policy: CachePolicy,
    tick: u64,
) {
    entries.insert(
        key,
        CachedValue {
            value,
            fetched: Instant::now(),
            last_used: tick,
        },
    );
    evict_bounded(entries, policy);
}

fn evict_bounded<T>(entries: &mut BTreeMap<String, CachedValue<T>>, policy: CachePolicy) {
    while entries.len() > policy.max_entries.max(1) {
        let Some(oldest) = entries
            .iter()
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(key, _)| key.clone())
        else {
            break;
        };
        entries.remove(&oldest);
    }
}

fn can_use_stale(error: &SourceError) -> bool {
    matches!(
        error,
        SourceError::CommandFailed { .. }
            | SourceError::Timeout { .. }
            | SourceError::Unavailable(_)
            | SourceError::Io(_)
    )
}

fn ensure_refresh_control(control: &CallControl, started: Instant) -> Result<(), SourceError> {
    if control.is_cancelled() {
        return Err(SourceError::Cancelled {
            operation: "refresh",
        });
    }
    if control.expired(started) {
        return Err(SourceError::Timeout {
            operation: "refresh",
        });
    }
    Ok(())
}
