use crate::model::{Plan, Trigger, Value};

use super::{idea_action, IdeaError, ALERT_NOTIFY_ACTION};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiskSample {
    pub resource: String,
    pub free_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemperatureSample {
    pub resource: String,
    pub millicelsius: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SensorSample {
    pub disk: Option<DiskSample>,
    pub temperature: Option<TemperatureSample>,
}

pub trait SensorPort: Send + Sync {
    fn sample(&self) -> Result<SensorSample, IdeaError>;
}

pub trait NotifierPort: Send + Sync {
    fn notify(&self, notice: &AlertNotice) -> Result<(), IdeaError>;
}

#[derive(Clone, Copy, Debug)]
pub struct AlertThresholds {
    pub min_free_disk_bytes: u64,
    pub max_temperature_millicelsius: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlertKind {
    LowDisk,
    HighTemperature,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LowDisk => "low-disk",
            Self::HighTemperature => "high-temperature",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlertNotice {
    pub kind: AlertKind,
    pub resource: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct AlertPlan {
    pub notices: Vec<AlertNotice>,
    pub plan: Option<Plan>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AlertPlanner;

impl AlertPlanner {
    pub fn evaluate(
        &self,
        sensors: &dyn SensorPort,
        thresholds: AlertThresholds,
    ) -> Result<AlertPlan, IdeaError> {
        if thresholds.max_temperature_millicelsius <= 0 {
            return Err(IdeaError::new("temperature threshold must be positive"));
        }
        let sample = sensors.sample()?;
        let mut notices = Vec::new();
        if let Some(disk) = sample.disk {
            validate_resource(&disk.resource)?;
            if disk.free_bytes < thresholds.min_free_disk_bytes {
                notices.push(AlertNotice {
                    kind: AlertKind::LowDisk,
                    resource: disk.resource,
                    message: format!(
                        "Low disk: only {} bytes are free; notify first and take no corrective action without a new approval.",
                        disk.free_bytes
                    ),
                });
            }
        }
        if let Some(temperature) = sample.temperature {
            validate_resource(&temperature.resource)?;
            if temperature.millicelsius >= thresholds.max_temperature_millicelsius {
                notices.push(AlertNotice {
                    kind: AlertKind::HighTemperature,
                    resource: temperature.resource,
                    message: format!(
                        "High temperature: {} millidegrees Celsius; notify first and take no corrective action without a new approval.",
                        temperature.millicelsius
                    ),
                });
            }
        }
        let actions = notices
            .iter()
            .enumerate()
            .map(|(index, notice)| {
                idea_action(
                    format!("alert-notify-{}", index + 1),
                    ALERT_NOTIFY_ACTION,
                    "automation.alert.notify",
                    notice.resource.clone(),
                    "Notify only after the user approves this exact alert",
                    notice.message.clone(),
                    "Dismiss only the recorded notification; no device, file, or system setting is changed.",
                )
                .with_input("alert_kind", Value::Text(notice.kind.as_str().to_owned()))
                .with_input("sensor", Value::Text(notice.resource.clone()))
                .with_input("message", Value::Text(notice.message.clone()))
            })
            .collect::<Vec<_>>();
        let plan = if actions.is_empty() {
            None
        } else {
            Some(Plan::new(
                "sensor-alert-notification",
                "Sensor alert notification only",
                Trigger::user_defined(
                    "sensor-alert",
                    "Review sensor alert",
                    crate::model::UserTrigger::new("sensor-adapter", "threshold-crossed"),
                ),
                actions,
            ))
        };
        Ok(AlertPlan { notices, plan })
    }
}

fn validate_resource(resource: &str) -> Result<(), IdeaError> {
    if resource.trim().is_empty() {
        Err(IdeaError::new("sensor resource must be non-empty"))
    } else {
        Ok(())
    }
}
