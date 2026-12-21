use crate::session::CopiedImage;
use notifications_core::{
    ActivitySource, Notification, NotificationConfig, NotificationError, Notifier, NotifyOptions,
    Receipt, Severity, Source, SystemPresenceSource, Thumbnail, MAX_BODY_CHARS,
};
use screenshot_config::ScreenshotConfig;

pub struct Feedback<B: notifications_core::DeliveryBackend> {
    notifier: Notifier<B>,
    enabled: bool,
    sound: bool,
    sequence: u64,
}

impl<B: notifications_core::DeliveryBackend> Feedback<B> {
    pub fn new(
        screenshot: &ScreenshotConfig,
        notifications: NotificationConfig,
        backend: B,
        activity: Box<dyn ActivitySource>,
        presence: Box<dyn SystemPresenceSource>,
    ) -> Self {
        Self {
            notifier: Notifier::new(notifications, backend, activity, presence),
            enabled: screenshot.notification,
            sound: screenshot.sound,
            sequence: 0,
        }
    }

    pub fn notifier(&self) -> &Notifier<B> {
        &self.notifier
    }

    pub fn copied(
        &mut self,
        image: &CopiedImage,
        thumbnail: Option<&Thumbnail>,
        now: notifications_core::Now,
    ) -> Result<Option<Receipt>, NotificationError> {
        if !self.enabled {
            return Ok(None);
        }
        self.sequence += 1;
        let frame = image.payload.frame();
        let mut body = format!("{} × {} · ready to paste", frame.width(), frame.height());
        if let Some(error) = &image.save_error {
            body.push_str(&format!("\n{error}"));
        }
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            if image.save_error.is_some() {
                Severity::Warning
            } else {
                Severity::Info
            },
            if image.save_error.is_some() {
                "Copied; auto-save failed"
            } else {
                "Copied"
            },
        )
        .body(clip_text(&body))
        .dedup_key(format!("copied-{}", self.sequence));
        let receipt = self.notifier.notify_with_options(
            notification,
            now,
            NotifyOptions {
                thumbnail,
                silent: !self.sound,
            },
        )?;
        Ok(Some(receipt))
    }

    pub fn error(
        &mut self,
        message: &str,
        now: notifications_core::Now,
    ) -> Result<Option<Receipt>, NotificationError> {
        if !self.enabled {
            return Ok(None);
        }
        self.sequence += 1;
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            Severity::Warning,
            "Screenshot failed",
        )
        .body(clip_text(message))
        .dedup_key(format!("error-{}", self.sequence));
        let receipt = self.notifier.notify_with_options(
            notification,
            now,
            NotifyOptions {
                thumbnail: None,
                silent: !self.sound,
            },
        )?;
        Ok(Some(receipt))
    }
}

fn clip_text(value: &str) -> String {
    value.chars().take(MAX_BODY_CHARS).collect()
}
