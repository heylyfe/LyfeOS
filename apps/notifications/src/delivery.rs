use crate::model::{valid_route, Action, Activation, Notification, Source};
use std::fmt;

/// URI scheme used in toast activation arguments. Registering it is Setup's
/// job (per-user, reversible); clicking only ever opens an app screen.
pub const ACTIVATION_SCHEME: &str = "lyfeos-notify";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery<'a> {
    pub id: u64,
    pub notification: &'a Notification,
    /// false: no popup or sound, straight to the notification center.
    pub popup: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryError(pub String);

impl fmt::Display for DeliveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DeliveryError {}

pub trait DeliveryBackend {
    fn show(&mut self, delivery: &Delivery<'_>) -> Result<(), DeliveryError>;
    /// Removes a shown notification from the notification center.
    fn withdraw(&mut self, id: u64, source: &Source) -> Result<(), DeliveryError>;
}

/// Records deliveries in memory. For tests and headless runs.
#[derive(Clone, Debug, Default)]
pub struct FakeBackend {
    pub shown: Vec<(u64, Notification, bool)>,
    pub withdrawn: Vec<u64>,
    pub fail_next: Option<String>,
}

impl DeliveryBackend for FakeBackend {
    fn show(&mut self, delivery: &Delivery<'_>) -> Result<(), DeliveryError> {
        if let Some(message) = self.fail_next.take() {
            return Err(DeliveryError(message));
        }
        self.shown
            .push((delivery.id, delivery.notification.clone(), delivery.popup));
        Ok(())
    }

    fn withdraw(&mut self, id: u64, _source: &Source) -> Result<(), DeliveryError> {
        self.withdrawn.push(id);
        Ok(())
    }
}

/// Toast tag (unique per notification, max 64 chars on Windows).
pub fn toast_tag(id: u64) -> String {
    format!("n{id}")
}

/// Activation argument for an `Open` action or a click on the toast body.
pub fn activation_uri(id: u64, source: &Source, route: &str) -> String {
    format!("{ACTIVATION_SCHEME}:open?id={id}&source={source}&route={route}")
}

/// Parses activation arguments. Only `open` is understood; there is no way
/// to express an approval, so a crafted URI can at most open an app screen.
pub fn parse_activation(uri: &str) -> Option<Activation> {
    let rest = uri
        .strip_prefix(ACTIVATION_SCHEME)?
        .strip_prefix(":open?")?;
    let (mut id, mut source, mut route) = (None, None, None);
    for pair in rest.split('&') {
        let (key, value) = pair.split_once('=')?;
        match key {
            "id" => id = value.parse::<u64>().ok(),
            "source" => source = Source::new(value).ok(),
            "route" => route = Some(value.to_owned()),
            _ => return None,
        }
    }
    let route = route.filter(|r| valid_route(r))?;
    Some(Activation::Open {
        id: id?,
        source: source?,
        route,
    })
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

/// Builds the toast XML (ToastGeneric template). Pure, so it is tested on
/// every platform. Never sets `scenario="urgent"`: Windows Do Not Disturb
/// stays in charge.
pub fn toast_xml(delivery: &Delivery<'_>) -> String {
    let n = delivery.notification;
    let launch = activation_uri(delivery.id, &n.source, n.source.as_str());
    let mut xml = format!(
        "<toast launch=\"{}\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>{}</text>",
        escape(&launch),
        escape(&n.title)
    );
    if !n.body.is_empty() {
        xml.push_str(&format!("<text>{}</text>", escape(&n.body)));
    }
    xml.push_str(&format!(
        "<text placement=\"attribution\">{}</text></binding></visual>",
        escape(n.source.as_str())
    ));
    if !n.actions.is_empty() {
        xml.push_str("<actions>");
        for action in &n.actions {
            match action {
                Action::Open { label, route } => xml.push_str(&format!(
                    "<action content=\"{}\" arguments=\"{}\" activationType=\"protocol\"/>",
                    escape(label),
                    escape(&activation_uri(delivery.id, &n.source, route))
                )),
                Action::Dismiss => xml.push_str(
                    "<action content=\"\" arguments=\"dismiss\" activationType=\"system\"/>",
                ),
            }
        }
        xml.push_str("</actions>");
    }
    if !delivery.popup {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}
