use crate::speed::{macro_request, LocalState, Macro};
use crate::uia::{
    find_expected, normalize, parse_named_click, ScreenFingerprint, UiaCache, UiaMatch,
};
use crate::{check_lines_with_context, PlanContext, PlanDirective, Planner, PlannerCancellation};

pub struct SpeedPlanner {
    inner: Box<dyn Planner>,
    state: LocalState,
    cache: UiaCache,
    replay: Option<ReplayState>,
    instant: Option<InstantState>,
}

struct ReplayState {
    request: String,
    macro_value: Macro,
    next: usize,
    turn: usize,
    finished: bool,
}

struct InstantState {
    request: String,
    turn: usize,
}

impl SpeedPlanner {
    pub fn new(inner: Box<dyn Planner>, state: LocalState) -> Self {
        Self {
            inner,
            state,
            cache: UiaCache::default(),
            replay: None,
            instant: None,
        }
    }

    /// The full plan in one reply: a local directive, else the inner planner.
    pub fn plan_directive(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<PlanDirective, String> {
        match self.local_directive(task, context)? {
            Some(directive) => Ok(directive),
            None => self
                .inner
                .plan_with_context(task, context)
                .map(PlanDirective::new),
        }
    }

    fn local(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        if self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.request != task)
        {
            self.replay = None;
        }
        if self
            .instant
            .as_ref()
            .is_some_and(|instant| instant.request != task)
        {
            self.instant = None;
        }
        if macro_request(task).is_some() {
            self.instant = None;
            return self.replay(task, context).map(Some);
        }
        if self
            .instant
            .as_ref()
            .is_some_and(|instant| instant.request == task && context.turn > 1)
        {
            let turn = self.instant.as_ref().map_or(0, |instant| instant.turn);
            if context.turn <= turn {
                return Err("instant command did not receive a fresh frame".into());
            }
            self.instant = None;
            return Ok(Some(PlanDirective::new(format!(
                "done {}",
                freefall_lines::commands::quote("instant command finished")
            ))));
        }
        if let Some(directive) = self.instant(task, context)? {
            self.instant = Some(InstantState {
                request: task.to_string(),
                turn: context.turn,
            });
            return Ok(Some(directive));
        }
        self.replay = None;
        self.instant = None;
        Ok(None)
    }

    fn instant(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        let normalized = normalize(task);
        let hotkey = match normalized.as_str() {
            "new tab" | "open a new tab" => Some("press ctrl+t"),
            "show desktop" | "show my desktop" => Some("press win+d"),
            _ => None,
        };
        if let Some(line) = hotkey {
            return directive(line, line, false, context).map(Some);
        }
        let target = match normalized.as_str() {
            "open inbox" | "open my inbox" => Some("Inbox"),
            _ => switch_target(task),
        };
        let Some(target) = target else {
            return Ok(None);
        };
        validate_target(target)?;
        let number = match self.cache.resolve(target, context) {
            UiaMatch::Unique(number) => number,
            UiaMatch::Ambiguous => {
                return Err(format!(
                    "instant command needs one enabled UIA match for {target:?}; no model call was made"
                ));
            }
            UiaMatch::Missing => {
                return Err(format!(
                    "instant command could not find {target:?} through UI Automation; no model call was made"
                ));
            }
        };
        let source = format!("click @{}", freefall_lines::commands::quote(target));
        directive(&format!("press #{number}"), &source, false, context).map(Some)
    }

    fn replay(&mut self, request: &str, context: &PlanContext) -> Result<PlanDirective, String> {
        let continuing = self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.request == request && context.turn > replay.turn);
        if !continuing {
            self.replay = None;
            let name = macro_request(request).unwrap_or("");
            let macro_value = self.state.macro_named(name)?;
            self.replay = Some(ReplayState {
                request: request.to_string(),
                macro_value,
                next: 0,
                turn: context.turn,
                finished: false,
            });
        }
        if self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.finished && context.turn == replay.turn + 1)
        {
            self.replay = None;
            return Ok(PlanDirective::new(format!(
                "done {}",
                freefall_lines::commands::quote("macro finished")
            )));
        }
        let Some(mut replay) = self.replay.take() else {
            return Err("macro replay could not start".into());
        };
        if replay.finished {
            return Err("macro replay stopped because a fresh frame was not received".into());
        }
        if context.turn != replay.turn + 1 && !(replay.next == 0 && context.turn == replay.turn) {
            return Err("macro replay stopped because a fresh frame was not received".into());
        }
        let step_number = replay.next + 1;
        let step = replay.macro_value.steps[replay.next].clone();
        if ScreenFingerprint::capture(context) != step.screen {
            return Err(format!(
                "macro replay stopped at step {step_number}: the screen differs"
            ));
        }
        let (line, source) = match parse_named_click(&step.line)? {
            Some(target) => {
                let expected = step.target.as_ref().ok_or_else(|| {
                    format!("macro replay step {step_number} has no UIA expectation")
                })?;
                match find_expected(context.elements.as_ref(), &target, expected) {
                    UiaMatch::Unique(number) => (format!("press #{number}"), step.line.clone()),
                    UiaMatch::Ambiguous => {
                        return Err(format!(
                            "macro replay stopped at step {step_number}: the element is ambiguous"
                        ));
                    }
                    UiaMatch::Missing => {
                        return Err(format!(
                            "macro replay stopped at step {step_number}: the element is missing"
                        ));
                    }
                }
            }
            None => (step.line.clone(), step.line.clone()),
        };
        let checked = check_lines_with_context(&line, Some(context));
        if checked.len() != 1 {
            return Err(format!(
                "macro replay stopped at step {step_number}: the safety gate rejected the step"
            ));
        }
        let force_confirm = step.require_confirm
            || checked[0].verdict == "confirm"
            || context.mode == Some(crate::Mode::Drive);
        let directive = PlanDirective {
            lines: line,
            source_lines: Some(source),
            allow_vision: false,
            force_confirm,
            defer_turn: true,
        };
        replay.next += 1;
        replay.turn = context.turn;
        replay.finished = replay.next == replay.macro_value.steps.len();
        self.replay = Some(replay);
        Ok(directive)
    }
}

impl Planner for SpeedPlanner {
    fn plan(&mut self, task: &str) -> Result<String, String> {
        self.plan_directive(task, &PlanContext::default())
            .map(|directive| directive.lines)
    }

    fn plan_with_context(&mut self, task: &str, context: &PlanContext) -> Result<String, String> {
        self.plan_directive(task, context)
            .map(|directive| directive.lines)
    }

    fn local_directive(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        self.local(task, context)
    }

    /// Streams the inner planner. The session asks `local_directive` first.
    fn plan_stream_with_context(
        &mut self,
        task: &str,
        context: &PlanContext,
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        self.inner
            .plan_stream_with_context(task, context, cancel, on_chunk)
    }
}

fn directive(
    line: &str,
    source: &str,
    defer_turn: bool,
    context: &PlanContext,
) -> Result<PlanDirective, String> {
    let checked = check_lines_with_context(line, Some(context));
    if checked.len() != 1 {
        return Err("instant command did not produce exactly one gate-checked line".into());
    }
    Ok(PlanDirective {
        lines: line.to_string(),
        source_lines: Some(source.to_string()),
        allow_vision: false,
        force_confirm: checked[0].verdict == "confirm",
        defer_turn,
    })
}

fn switch_target(task: &str) -> Option<&str> {
    let task = task.trim();
    task.get(..10)
        .filter(|prefix| prefix.eq_ignore_ascii_case("switch to "))
        .map(|_| task[10..].trim())
}

fn validate_target(target: &str) -> Result<(), String> {
    if target.is_empty()
        || target.trim() != target
        || target.chars().count() > 256
        || target.chars().any(|ch| ch.is_control())
    {
        return Err("instant UIA target must be printable text of at most 256 characters".into());
    }
    Ok(())
}
