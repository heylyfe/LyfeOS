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
        if let Some(error) = &image.history_error {
            body.push_str(&format!("\n{error}"));
        }
        let warning = image.save_error.is_some() || image.history_error.is_some();
        let title = if image.save_error.is_some() {
            "Copied; auto-save failed"
        } else if image.history_error.is_some() {
            "Copied; history not updated"
        } else {
            "Copied"
        };
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            if warning {
                Severity::Warning
            } else {
                Severity::Info
            },
            title,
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

    pub fn text_copied(
        &mut self,
        characters: usize,
        warning: Option<&str>,
        now: notifications_core::Now,
    ) -> Result<Option<Receipt>, NotificationError> {
        if !self.enabled {
            return Ok(None);
        }
        self.sequence += 1;
        let mut body = format!("{characters} characters · ready to paste");
        if let Some(warning) = warning {
            body.push_str(&format!("\n{warning}"));
        }
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            if warning.is_some() {
                Severity::Warning
            } else {
                Severity::Info
            },
            if warning.is_some() {
                "Text copied; warning"
            } else {
                "Text copied"
            },
        )
        .body(clip_text(&body))
        .dedup_key(format!("text-copied-{}", self.sequence));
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

    pub fn color_copied(
        &mut self,
        hex: &str,
        now: notifications_core::Now,
    ) -> Result<Option<Receipt>, NotificationError> {
        if !self.enabled {
            return Ok(None);
        }
        self.sequence += 1;
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            Severity::Info,
            "Colour copied",
        )
        .body(clip_text(&format!("{hex} · ready to paste")))
        .dedup_key(format!("colour-copied-{}", self.sequence));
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

    pub fn vault_link_copied(
        &mut self,
        markdown: &str,
        warning: Option<&str>,
        now: notifications_core::Now,
    ) -> Result<Option<Receipt>, NotificationError> {
        if !self.enabled {
            return Ok(None);
        }
        self.sequence += 1;
        let mut body = markdown.to_owned();
        if let Some(warning) = warning {
            body.push_str(&format!("\n{warning}"));
        }
        let notification = Notification::new(
            Source::new(Source::SCREENSHOT)?,
            if warning.is_some() {
                Severity::Warning
            } else {
                Severity::Info
            },
            if warning.is_some() {
                "Notepad link copied; warning"
            } else {
                "Notepad link copied"
            },
        )
        .body(clip_text(&body))
        .dedup_key(format!("vault-{}", self.sequence));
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
