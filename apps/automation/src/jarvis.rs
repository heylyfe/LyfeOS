use crate::{Api, CoreError, DryRunReport, Plan};

pub trait JarvisPlanner: Send + Sync {
    fn propose_plan(&self, plan: &Plan) -> Result<DryRunReport, CoreError>;
}

#[derive(Clone)]
pub struct JarvisCoreAdapter {
    api: Api,
}

impl JarvisCoreAdapter {
    pub fn new(api: Api) -> Self {
        Self { api }
    }

    pub fn propose_plan(&self, plan: &Plan) -> Result<DryRunReport, CoreError> {
        <Self as JarvisPlanner>::propose_plan(self, plan)
    }
}

impl JarvisPlanner for JarvisCoreAdapter {
    fn propose_plan(&self, plan: &Plan) -> Result<DryRunReport, CoreError> {
        self.api.dry_run(plan)
    }
}
