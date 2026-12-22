use crate::{Item, ItemKind};
use design_tokens::ui::IconKind;

impl Item {
    /// The picture beside the item: the app's own logo where there is one.
    pub fn logo(&self) -> IconKind {
        match self.kind {
            ItemKind::LyfeOsApp => {
                IconKind::for_app(self.id.strip_prefix("lyfeos:").unwrap_or(&self.id))
            }
            ItemKind::WindowsApp => IconKind::App,
            ItemKind::File => IconKind::File,
            ItemKind::Folder => IconKind::Explorer,
            ItemKind::Workspace => IconKind::Workspaces,
            ItemKind::Jarvis => IconKind::Jarvis,
            ItemKind::Calculator => IconKind::Calculator,
            ItemKind::Timer | ItemKind::Alarm => IconKind::Clock,
            ItemKind::Note => IconKind::Notes,
            ItemKind::Screenshot => IconKind::Screenshot,
            ItemKind::CalendarEvent => IconKind::Calendar,
            ItemKind::Window => IconKind::Window,
            ItemKind::Sound => IconKind::Controls,
        }
    }
}
