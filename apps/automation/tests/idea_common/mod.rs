use automation_core::ideas::{receipt_for, IdeaPolicy};
use automation_core::{
    Action, ActionError, ActionKind, ActionOutput, ActionWorker, Approval, CancellationToken, Core,
    ExplicitConsent, MemoryAuditLog, Plan, RunReport, Value, WorkerLauncher,
};
use std::sync::{Arc, Mutex};

pub type Calls = Arc<Mutex<Vec<String>>>;
pub type Handler = dyn Fn(Action) -> Result<ActionOutput, ActionError> + Send + Sync;

#[derive(Clone)]
struct FakeLauncher {
    handler: Arc<Handler>,
}

struct FakeWorker {
    action: Action,
    handler: Arc<Handler>,
}

impl WorkerLauncher for FakeLauncher {
    fn launch(
        &self,
        action: Action,
        cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError> {
        cancellation.check()?;
        Ok(Box::new(FakeWorker {
            action,
            handler: Arc::clone(&self.handler),
        }))
    }
}

impl ActionWorker for FakeWorker {
    fn wait(&mut self, cancellation: &CancellationToken) -> Result<ActionOutput, ActionError> {
        cancellation.check()?;
        (self.handler)(self.action.clone())
    }
}

pub fn calls() -> Calls {
    Arc::new(Mutex::new(Vec::new()))
}

pub fn core(kinds: &[&str], handler: Arc<Handler>) -> Core {
    let mut builder = Core::builder(Arc::new(MemoryAuditLog::default()));
    for kind in kinds {
        builder
            .register_action(
                ActionKind::from(*kind),
                Arc::new(IdeaPolicy),
                Arc::new(FakeLauncher {
                    handler: Arc::clone(&handler),
                }),
            )
            .unwrap();
    }
    builder.build()
}

pub fn approve_all(core: &Core, plan: &Plan) -> Approval {
    let action_ids = plan
        .actions
        .iter()
        .map(|action| action.id.clone())
        .collect::<Vec<_>>();
    core.approval_authority()
        .approve(plan, &action_ids, ExplicitConsent::new("test-user"))
        .unwrap()
}

pub fn run_approved(core: &Core, plan: &Plan) -> RunReport {
    let approval = approve_all(core, plan);
    core.api().start(approval).unwrap().wait()
}

pub fn text_input(action: &Action, key: &str) -> String {
    match action.input.get(key) {
        Some(Value::Text(value)) => value.clone(),
        _ => panic!("missing text input {key}"),
    }
}

pub fn idea_output(action: &Action, message: &str) -> ActionOutput {
    ActionOutput::new(message).with_idea_undo(receipt_for(action, message))
}
