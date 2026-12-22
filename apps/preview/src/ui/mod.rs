mod find;
mod parts;
mod table;
mod tokens;
mod view;

use crate::explorer::{ExplorerEnvelope, ExplorerRequest, PreviewEnvelope, PreviewEvent};
use crate::open::{default_install_root, open_file, AppLauncher, OpenTarget, ProcessLauncher};
use crate::{
    parse_explorer_message, render_path_page_cancellable, FileIdentity, NavigationDirection,
    Preview, PreviewError, PreviewKind, PreviewOptions, ProcessRenderer, RenderCancellation,
};
use design_tokens::ui::art::{art_colors, Art, PICTURE, STEP_MS};
use design_tokens::ui::{motion, UiTheme};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use find::Find;
use parts::{file_size, file_tile, icon_button, note, one_line, strong, Icon};
use tokens::{apply_theme, ThemeColors, TokenSet};
pub use tokens::{ResolvedTheme, ThemeChoice, CANONICAL_TOKENS, TOKEN_SHA256, TOKEN_SOURCE_COMMIT};
use view::{UiPreview, ViewAction};

pub struct PreviewApp {
    renderer: ProcessRenderer,
    open_launcher: Box<dyn AppLauncher>,
    install_root: Option<PathBuf>,
    options: PreviewOptions,
    tokens: TokenSet,
    colors: ThemeColors,
    resolved_theme: ResolvedTheme,
    theme_choice: ThemeChoice,
    incoming: Receiver<String>,
    outgoing: Sender<PreviewEnvelope>,
    render_sender: Sender<RenderOutcome>,
    render_receiver: Receiver<RenderOutcome>,
    next_request_id: u64,
    last_explorer_request_id: u64,
    generation: u64,
    next_generation: u64,
    current_file: Option<FileIdentity>,
    preview: Option<UiPreview>,
    page: usize,
    /// Matches stay empty while the find bar is closed.
    find: Find,
    finding: bool,
    loading: Option<LoadState>,
    pending: Option<PendingRequest>,
    status: Option<String>,
    close_sent: bool,
    /// The file did not come from Explorer, so it has no neighbours to ask for.
    alone: bool,
    fonts_loaded: bool,
    /// When the picture in the empty window started to move.
    art_start: Option<f64>,
}

/// The loop goes on while the window has the focus, then ends its turn and rests.
fn art_step(ui: &egui::Ui, art: &Art, start: &mut Option<f64>) -> Option<usize> {
    let (now, focused) = ui.input(|input| (input.time, input.focused));
    let play = focused && !motion::reduced_motion();
    if start.is_none() && play {
        *start = Some(now);
    }
    let step = ((now - (*start)?) * 1000.0 / f64::from(STEP_MS)) as usize;
    if step >= art.steps() && !play {
        *start = None;
        return None;
    }
    let wait = std::time::Duration::from_millis(STEP_MS.into());
    ui.ctx().request_repaint_after(wait);
    Some(step)
}

/// Draws the picture in the middle of `free` if it fits, and says where it ends.
fn draw_art(
    ui: &egui::Ui,
    art: &Art,
    step: Option<usize>,
    theme: &str,
    free: egui::Rect,
) -> Option<f32> {
    let area = design_tokens::ui::Rect {
        left: free.left() as i32,
        top: free.top() as i32,
        right: free.right() as i32,
        bottom: free.bottom() as i32,
    };
    let at = art.layout(area, 96)?;
    // Sized so one letter is exactly one cell wide.
    let width =
        ui.fonts_mut(|fonts| fonts.glyph_width(&egui::FontId::monospace(100.0), '@')) / 100.0;
    let font = egui::FontId::monospace(at.cell as f32 / width);
    let (ink_layer, rose_layer) = art.layers(step);
    let (ink, rose) = art_colors(UiTheme::named(theme));
    for (layer, color) in [(ink_layer, ink), (rose_layer, rose)] {
        let color = egui::Color32::from_rgb(color.r, color.g, color.b);
        for (row, text) in layer.lines().enumerate() {
            let top = at.rect.top + row as i32 * at.line;
            let place = egui::pos2(at.rect.left as f32, top as f32);
            let align = egui::Align2::LEFT_TOP;
            ui.painter().text(place, align, text, font.clone(), color);
        }
    }
    Some(at.rect.bottom as f32)
}

struct LoadState {
    generation: u64,
    file: FileIdentity,
    page: usize,
    cancellation: RenderCancellation,
}

struct PendingRequest {
    generation: u64,
    kind: PendingKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingKind {
    Open,
    Navigate(NavigationDirection),
}

struct RenderOutcome {
    generation: u64,
    file: FileIdentity,
    page: usize,
    result: Result<Preview, PreviewError>,
}

impl PreviewApp {
    pub fn new(
        worker_path: impl AsRef<Path>,
        incoming: Receiver<String>,
        outgoing: Sender<PreviewEnvelope>,
    ) -> Result<Self, String> {
        let tokens = TokenSet::embedded()?;
        let colors = tokens.colors(ResolvedTheme::Light)?;
        let (render_sender, render_receiver) = channel();
        Ok(Self {
            renderer: ProcessRenderer::new(worker_path),
            open_launcher: Box::new(ProcessLauncher),
            install_root: default_install_root(),
            options: PreviewOptions::default(),
            tokens,
            colors,
            resolved_theme: ResolvedTheme::Light,
            theme_choice: ThemeChoice::System,
            incoming,
            outgoing,
            render_sender,
            render_receiver,
            next_request_id: 1,
            last_explorer_request_id: 0,
            generation: 0,
            next_generation: 0,
            current_file: None,
            preview: None,
            page: 0,
            find: Find::default(),
            finding: false,
            loading: None,
            pending: None,
            status: None,
            close_sent: false,
            alone: false,
            fonts_loaded: false,
            art_start: None,
        })
    }

    pub fn handle_explorer_message(&mut self, ctx: &egui::Context, message: &str) {
        match parse_explorer_message(message) {
            Ok(envelope) => self.handle_explorer_envelope(ctx, envelope),
            Err(error) => {
                self.status = Some(concise(&format!("Explorer request rejected: {error}")))
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if !std::mem::replace(&mut self.fonts_loaded, true) {
            parts::load_fonts(ctx);
        }
        match apply_theme(ctx, &self.tokens, self.theme_choice) {
            Ok(theme) => {
                self.resolved_theme = theme;
                match self.tokens.colors(theme) {
                    Ok(colors) => self.colors = colors,
                    Err(error) => self.status = Some(concise(&error)),
                }
            }
            Err(error) => self.status = Some(concise(&error)),
        }

        while let Ok(message) = self.incoming.try_recv() {
            self.handle_explorer_message(ctx, &message);
        }
        while let Ok(outcome) = self.render_receiver.try_recv() {
            self.apply_render_outcome(ctx, outcome);
        }
        let dropped = ctx.input(|input| {
            let files = &input.raw.dropped_files;
            files.first().and_then(|file| file.path.clone())
        });
        if let Some(path) = dropped {
            self.open_path(ctx, &path);
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.close_sent {
            let generation = self.active_generation();
            self.close(ctx, generation, true);
        }
    }

    /// Shows a file without Explorer: from the command line or dropped here.
    pub fn open_path(&mut self, ctx: &egui::Context, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        match FileIdentity::capture(path) {
            Ok(file) => {
                let generation = self.fresh_generation();
                self.start_file_load(ctx, file, generation);
                self.alone = true;
            }
            Err(error) => self.status = Some(status_for_error(&error)),
        }
    }

    pub fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn current_file(&self) -> Option<&FileIdentity> {
        self.current_file.as_ref()
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn preview_format(&self) -> Option<String> {
        self.preview.as_ref().map(UiPreview::format_label)
    }

    fn open_in(&mut self, target: OpenTarget) {
        let Some(file) = self.current_file.clone() else {
            self.status = Some("No file is open".to_string());
            return;
        };
        let Some(install_root) = self.install_root.clone() else {
            self.status = Some(format!(
                "Could not open in {}: LOCALAPPDATA is unavailable",
                target.label()
            ));
            return;
        };
        match open_file(target, &file, &install_root, self.open_launcher.as_mut()) {
            Ok(_) => {
                self.status = Some(format!("Opening in {}", target.label()));
            }
            Err(error) => {
                self.status = Some(concise(&format!(
                    "Could not open in {}: {error}",
                    target.label()
                )));
            }
        }
    }

    fn handle_explorer_envelope(&mut self, ctx: &egui::Context, envelope: ExplorerEnvelope) {
        let (request_id, generation) = request_fields(&envelope.request);
        if request_id <= self.last_explorer_request_id {
            self.status = Some("Stale Explorer request discarded".to_string());
            return;
        }
        self.last_explorer_request_id = request_id;
        self.alone = false;
        match envelope.request {
            ExplorerRequest::Open { file, .. } => {
                if self.pending_matches(generation, PendingKind::Open)
                    || (self.pending.is_none() && generation > self.next_generation)
                {
                    self.start_file_load(ctx, file, generation);
                } else {
                    self.status =
                        Some("Stale or mismatched Explorer open response discarded".to_string());
                }
            }
            ExplorerRequest::Navigate {
                generation: message_generation,
                direction,
                file,
                ..
            } => {
                if self.pending_matches(message_generation, PendingKind::Navigate(direction))
                    || (self.pending.is_none() && message_generation > self.next_generation)
                {
                    self.start_file_load(ctx, file, message_generation);
                } else {
                    self.status = Some(
                        "Stale or mismatched Explorer navigation response discarded".to_string(),
                    );
                }
            }
            ExplorerRequest::Empty { generation, .. } => {
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.generation == generation)
                {
                    self.pending = None;
                    self.status = Some("No adjacent file is available".to_string());
                } else {
                    self.status = Some("Stale Explorer empty response discarded".to_string());
                }
            }
            ExplorerRequest::Error {
                generation,
                message,
                ..
            } => {
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.generation == generation)
                {
                    self.pending = None;
                    self.status = Some(status_for_message(&message));
                } else if self
                    .loading
                    .as_ref()
                    .is_some_and(|loading| loading.generation == generation)
                {
                    self.cancel_load();
                    self.preview = None;
                    self.status = Some(status_for_message(&message));
                } else {
                    self.status = Some("Stale Explorer error response discarded".to_string());
                }
            }
            ExplorerRequest::Cancel { generation, .. } => {
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.generation == generation)
                {
                    self.pending = None;
                    self.status = Some("Explorer request cancelled".to_string());
                } else if self
                    .loading
                    .as_ref()
                    .is_some_and(|loading| loading.generation == generation)
                {
                    self.cancel_load();
                    self.status = Some("Preview cancelled".to_string());
                } else {
                    self.status = Some("Stale Explorer cancellation discarded".to_string());
                }
            }
            ExplorerRequest::Close { generation, .. } => {
                if generation == self.active_generation() {
                    self.close(ctx, generation, false);
                } else {
                    self.status = Some("Stale Explorer close request discarded".to_string());
                }
            }
        }
    }

    fn start_file_load(&mut self, ctx: &egui::Context, file: FileIdentity, generation: u64) {
        if generation <= self.generation {
            self.status = Some("Stale Explorer generation discarded".to_string());
            return;
        }
        self.pending = None;
        self.start_load(ctx, file, generation, 0);
    }

    fn start_load(
        &mut self,
        ctx: &egui::Context,
        file: FileIdentity,
        generation: u64,
        page: usize,
    ) {
        self.cancel_load();
        self.next_generation = self.next_generation.max(generation);
        self.generation = generation;
        // Another page of the same file: the old one stays until it is ready.
        if self.current_file.replace(file.clone()).as_ref() != Some(&file) {
            self.preview = None;
        }
        self.page = page;
        self.status = None;
        let cancellation = RenderCancellation::default();
        self.loading = Some(LoadState {
            generation,
            file: file.clone(),
            page,
            cancellation: cancellation.clone(),
        });
        let renderer = self.renderer.clone();
        let mut options = self.options.clone();
        // Pictures and pages fill the window. A document can hold sixteen
        // pictures, which have to fit in one answer together.
        options.max_thumbnail_dimension = match PreviewKind::from_path(&file.path) {
            Ok(PreviewKind::Docx | PreviewKind::Pptx | PreviewKind::Xlsx) => 640,
            _ => 2048,
        };
        let sender = self.render_sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = render_identity(&renderer, &file, page as u32, &options, &cancellation);
            let _ = sender.send(RenderOutcome {
                generation,
                file,
                page,
                result,
            });
            ctx.request_repaint();
        });
    }

    fn apply_render_outcome(&mut self, ctx: &egui::Context, outcome: RenderOutcome) {
        let Some(loading) = &self.loading else {
            return;
        };
        if loading.generation != outcome.generation
            || loading.page != outcome.page
            || loading.file != outcome.file
        {
            return;
        }
        self.loading = None;
        match outcome.result {
            Ok(Preview::Unsupported(preview)) => {
                self.preview = None;
                self.status = Some(unsupported_message(&preview.reason));
            }
            Ok(preview) => match UiPreview::new(ctx, outcome.generation, preview) {
                Ok(preview) => {
                    self.page = outcome.page;
                    self.preview = Some(preview);
                    self.status = None;
                    self.search(ctx);
                }
                Err(error) => {
                    self.preview = None;
                    self.status = Some(concise(&format!("Invalid worker output: {error}")));
                }
            },
            Err(error) => {
                self.preview = None;
                self.status = Some(status_for_error(&error));
            }
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if self.close_sent || !ctx.input(|input| input.viewport().visible().unwrap_or(true)) {
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            self.finding = true;
            self.find.focus = true;
            self.search(ctx);
        }
        // Everything typed in the find field belongs to it.
        if self.finding && ctx.memory(|memory| memory.has_focus(Find::field())) {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.close_find(ctx);
            }
            return;
        }
        let mut actions = Vec::new();
        ctx.input_mut(|input| {
            let space_pressed = input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Space,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            });
            for (key, action) in [
                (egui::Key::Escape, KeyAction::Close),
                (egui::Key::Space, KeyAction::Space),
                (egui::Key::ArrowLeft, KeyAction::PreviousFile),
                (egui::Key::ArrowUp, KeyAction::PreviousFile),
                (egui::Key::ArrowRight, KeyAction::NextFile),
                (egui::Key::ArrowDown, KeyAction::NextFile),
                (egui::Key::PageUp, KeyAction::PreviousPage),
                (egui::Key::PageDown, KeyAction::NextPage),
                (egui::Key::Plus, KeyAction::ZoomIn),
                (egui::Key::Equals, KeyAction::ZoomIn),
                (egui::Key::Minus, KeyAction::ZoomOut),
                (egui::Key::Num0, KeyAction::ZoomReset),
            ] {
                if input.consume_key(egui::Modifiers::NONE, key)
                    && (key != egui::Key::Space || space_pressed)
                {
                    actions.push(action);
                }
            }
        });
        for action in actions {
            match action {
                KeyAction::Close if self.finding && self.has_text() => self.close_find(ctx),
                KeyAction::Close => {
                    let generation = self.active_generation();
                    self.close(ctx, generation, true);
                }
                KeyAction::Space => self.space(ctx),
                KeyAction::PreviousFile => {
                    self.request_file_navigation(NavigationDirection::Previous)
                }
                KeyAction::NextFile => self.request_file_navigation(NavigationDirection::Next),
                KeyAction::PreviousPage => self.request_page(-1, ctx),
                KeyAction::NextPage => self.request_page(1, ctx),
                KeyAction::ZoomIn => self.adjust_zoom(0.25),
                KeyAction::ZoomOut => self.adjust_zoom(-0.25),
                KeyAction::ZoomReset => self.reset_zoom(),
            }
            if self.close_sent {
                break;
            }
        }
    }

    fn space(&mut self, ctx: &egui::Context) {
        if self.current_file.is_some() || self.pending.is_some() || self.loading.is_some() {
            let generation = self.active_generation();
            self.close(ctx, generation, true);
            return;
        }
        let generation = self.fresh_generation();
        self.pending = Some(PendingRequest {
            generation,
            kind: PendingKind::Open,
        });
        self.status = Some("Waiting for Explorer to open the selected file".to_string());
        self.emit(|request_id| PreviewEvent::Open {
            request_id,
            generation,
        });
    }

    fn request_file_navigation(&mut self, direction: NavigationDirection) {
        if self.pending.is_some() || self.current_file.is_none() || self.alone {
            return;
        }
        self.cancel_load();
        let generation = self.fresh_generation();
        self.pending = Some(PendingRequest {
            generation,
            kind: PendingKind::Navigate(direction),
        });
        self.status = Some("Waiting for Explorer to select the adjacent file".to_string());
        self.emit(|request_id| PreviewEvent::Navigate {
            request_id,
            generation,
            direction,
        });
    }

    fn request_page(&mut self, delta: isize, ctx: &egui::Context) {
        if self.loading.is_some() || self.pending.is_some() {
            return;
        }
        let Some(preview) = &self.preview else {
            return;
        };
        let total = preview.page_count();
        if total <= 1 {
            return;
        }
        let target = (self.page as isize + delta).clamp(0, total as isize - 1) as usize;
        self.go_to_page(target, ctx);
    }

    fn go_to_page(&mut self, target: usize, ctx: &egui::Context) {
        if target == self.page || self.loading.is_some() || self.pending.is_some() {
            return;
        }
        if matches!(self.preview, Some(UiPreview::Document(_))) {
            self.page = target;
            return;
        }
        if matches!(self.preview, Some(UiPreview::Pdf(_))) {
            if let Some(file) = self.current_file.clone() {
                let generation = self.fresh_generation();
                self.start_load(ctx, file, generation, target);
            }
        }
    }

    fn search(&mut self, ctx: &egui::Context) {
        if !self.finding {
            return;
        }
        let texts = self.preview.as_ref().map(UiPreview::texts);
        self.find
            .search(texts.unwrap_or_default().into_iter(), self.page);
        if let Some(page) = self.find.page() {
            self.go_to_page(page, ctx);
        }
    }

    /// Without text there is no find bar to close or fill in.
    fn has_text(&self) -> bool {
        let texts = self.preview.as_ref().map(UiPreview::texts);
        !texts.unwrap_or_default().is_empty()
    }

    fn close_find(&mut self, ctx: &egui::Context) {
        self.finding = false;
        self.find.matches.clear();
        ctx.memory_mut(|memory| memory.surrender_focus(Find::field()));
    }

    fn draw_find(&mut self, ui: &mut egui::Ui) -> (bool, Option<usize>) {
        let mut research = false;
        let mut step = None;
        let mut close = false;
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let label = ui.label("Find");
            let field = egui::TextEdit::singleline(&mut self.find.query)
                .id(Find::field())
                .margin(egui::Margin::symmetric(12, 8))
                .desired_width(240.0);
            let field = ui.add(field).labelled_by(label.id);
            if std::mem::take(&mut self.find.focus) {
                field.request_focus();
            }
            if field.changed() {
                research = true;
            }
            if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                step = Some(ui.input(|input| input.modifiers.shift));
                field.request_focus();
            }
            let any = !self.find.matches.is_empty();
            ui.spacing_mut().item_spacing.x = 0.0;
            if icon_button(ui, Icon::Up, "Previous match", any).clicked() {
                step = Some(true);
            }
            if icon_button(ui, Icon::Down, "Next match", any).clicked() {
                step = Some(false);
            }
            ui.add_space(8.0);
            note(ui, &self.find.summary(), self.colors);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                close = icon_button(ui, Icon::Close, "Close Find", true).clicked();
            });
        });
        if close {
            self.close_find(&ui.ctx().clone());
        }
        let page = step.and_then(|back| self.find.step(back));
        (research, page)
    }

    /// The text of the page or sheet that is showing.
    fn page_text(&self) -> String {
        let texts = self.preview.as_ref().map(UiPreview::texts);
        let texts = texts.unwrap_or_default().into_iter();
        let here = texts.filter(|(page, ..)| *page == self.page);
        here.map(|(.., text)| text).collect()
    }

    fn adjust_zoom(&mut self, amount: f32) {
        if let Some(preview) = &mut self.preview {
            preview.adjust_zoom(amount);
        }
    }

    fn reset_zoom(&mut self) {
        if let Some(preview) = &mut self.preview {
            preview.reset_zoom();
        }
    }

    fn handle_view_action(&mut self, ctx: &egui::Context, action: ViewAction) {
        match action {
            ViewAction::Page(page) => self.go_to_page(page, ctx),
            ViewAction::PagePrevious => self.request_page(-1, ctx),
            ViewAction::PageNext => self.request_page(1, ctx),
            ViewAction::ZoomIn => self.adjust_zoom(0.25),
            ViewAction::ZoomOut => self.adjust_zoom(-0.25),
            ViewAction::ZoomReset => self.reset_zoom(),
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let has_text = self.has_text();
        let mut asked = Asked::default();
        let mut view_actions = Vec::new();
        let frame = egui::Frame::new().fill(self.colors.background);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if self.current_file.is_some() {
                self.draw_header(ui, has_text, &mut asked);
            }
            if self.finding && has_text {
                let (changed, page) = self.draw_find(ui);
                asked.search |= changed;
                asked.match_page = page;
            }
            if self.preview.is_some() {
                if let Some(status) = &self.status {
                    parts::column(ui, 760.0, |ui| note(ui, status, self.colors));
                }
            }
            if let Some(preview) = &mut self.preview {
                view_actions = preview.draw(ui, self.page, &mut self.find, self.colors);
            } else {
                self.draw_message(ui, &mut asked);
            }
        });
        if let Some(preview) = self.preview.as_ref().filter(|preview| preview.has_bar()) {
            egui::Area::new(egui::Id::new("preview-bar"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -20.0))
                .show(&ctx, |ui| {
                    let round = parts::card(self.colors, 24);
                    round.inner_margin(6).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            view_actions.extend(preview.draw_bar(ui, self.page));
                        });
                    });
                });
        }

        if asked.find {
            self.finding = true;
            self.find.focus = true;
        }
        if asked.search || asked.find {
            self.search(&ctx);
        } else if let Some(page) = asked.match_page {
            self.go_to_page(page, &ctx);
        }
        if asked.copy {
            ctx.copy_text(self.page_text());
        }
        if let Some(target) = asked.open_in {
            self.open_in(target);
        }
        if let Some(theme) = asked.theme {
            self.theme_choice = theme;
        }
        if asked.open_selected {
            self.space(&ctx);
        }
        if let Some(direction) = asked.file {
            self.request_file_navigation(direction);
        }
        for action in view_actions {
            self.handle_view_action(&ctx, action);
        }
    }

    /// The name of the file, what it is, and the few things to do with it.
    fn draw_header(&self, ui: &mut egui::Ui, has_text: bool, asked: &mut Asked) {
        let Some(file) = &self.current_file else {
            return;
        };
        let idle = self.pending.is_none();
        let size = egui::vec2(ui.available_width(), 64.0);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_height(size.y);
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            let more = icon_button(ui, Icon::More, "More", true);
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(180.0);
                if has_text && ui.button("Copy all text").clicked() {
                    asked.copy = true;
                }
                self.theme_menu(ui, asked);
            });
            if has_text && icon_button(ui, Icon::Find, "Find", true).clicked() {
                asked.find = true;
            }
            ui.add_enabled_ui(idle && self.loading.is_none(), |ui| {
                ui.menu_button("Open in", |ui| {
                    for target in OpenTarget::ALL {
                        if ui.button(target.label()).clicked() {
                            asked.open_in = Some(target);
                            ui.close();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.with_layout(left, |ui| {
                ui.add_space(12.0);
                if !self.alone {
                    let back = icon_button(ui, Icon::Back, "Previous file", idle);
                    let next = icon_button(ui, Icon::Forward, "Next file", idle);
                    if back.clicked() {
                        asked.file = Some(NavigationDirection::Previous);
                    }
                    if next.clicked() {
                        asked.file = Some(NavigationDirection::Next);
                    }
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add_space(12.0);
                    let name = file.path.file_name().unwrap_or(file.path.as_os_str());
                    let bold = strong(ui, 16.0);
                    one_line(ui, &name.to_string_lossy(), bold, self.colors.text)
                        .on_hover_text(file.path.display().to_string());
                    let size = file_size(file.size);
                    let details = match &self.preview {
                        Some(preview) => format!("{}, {size}", preview.details()),
                        None => size,
                    };
                    let small = egui::FontId::proportional(13.0);
                    one_line(ui, &details, small, self.colors.text_muted);
                });
            });
        });
    }

    fn theme_menu(&self, ui: &mut egui::Ui, asked: &mut Asked) {
        ui.menu_button("Theme", |ui| {
            for choice in ThemeChoice::ALL {
                let chosen = self.theme_choice == choice;
                if ui.radio(chosen, choice.label()).clicked() {
                    asked.theme = Some(choice);
                    ui.close();
                }
            }
        });
    }

    /// What the window says while there is no file to look at.
    fn draw_message(&mut self, ui: &mut egui::Ui, asked: &mut Asked) {
        let free = ui.available_rect_before_wrap();
        let name = self.current_file.as_ref().and_then(|file| {
            let name = file.path.file_name()?;
            Some(name.to_string_lossy().into_owned())
        });
        let (title, detail) = match &self.status {
            Some(status) => match status.split_once('\n') {
                Some((title, detail)) => (title.to_string(), detail.to_string()),
                None if name.is_some() => ("No preview".to_string(), status.clone()),
                None => (status.clone(), String::new()),
            },
            None if self.loading.is_some() => ("Opening…".to_string(), String::new()),
            None if self.pending.is_some() => ("Waiting for Explorer…".to_string(), String::new()),
            None => {
                let hint = "or press Space to see the file selected in Explorer.";
                ("Drop a file here".to_string(), hint.to_string())
            }
        };
        let empty = name.is_none();
        let mut top = free.center().y - 90.0;
        if empty {
            let mut above = free.shrink(24.0);
            above.max.y -= 150.0;
            let step = art_step(ui, &PICTURE, &mut self.art_start);
            if let Some(end) = draw_art(ui, &PICTURE, step, self.resolved_theme.name(), above) {
                top = end + 24.0;
            }
        }
        ui.vertical_centered(|ui| {
            ui.add_space((top - free.top()).max(16.0));
            if let Some(name) = name.filter(|_| self.status.is_some()) {
                let tile = egui::Vec2::splat(64.0);
                let (rect, _) = ui.allocate_exact_size(tile, egui::Sense::hover());
                let plain = self.resolved_theme == ResolvedTheme::HighContrast;
                file_tile(ui, rect, &name, false, plain);
                ui.add_space(8.0);
            }
            let title = egui::RichText::new(title).font(strong(ui, 22.0));
            ui.add(egui::Label::new(title).selectable(true));
            if !detail.is_empty() {
                ui.set_max_width(520.0_f32.min(free.width() - 32.0));
                note(ui, &detail, self.colors);
            }
            if empty && self.pending.is_none() {
                ui.add_space(8.0);
                asked.open_selected = ui.button("Open selected file").clicked();
            }
        });
    }

    fn fresh_generation(&mut self) -> u64 {
        self.next_generation = self.next_generation.max(self.generation).saturating_add(1);
        self.next_generation
    }

    fn pending_matches(&self, generation: u64, kind: PendingKind) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.generation == generation && pending.kind == kind)
    }

    fn active_generation(&self) -> u64 {
        self.pending
            .as_ref()
            .map(|pending| pending.generation)
            .unwrap_or(self.generation)
            .max(1)
    }

    fn cancel_load(&mut self) {
        if let Some(loading) = self.loading.take() {
            loading.cancellation.cancel();
        }
    }

    fn close(&mut self, ctx: &egui::Context, generation: u64, notify: bool) {
        if self.close_sent {
            return;
        }
        self.cancel_load();
        self.pending = None;
        if notify {
            self.emit(|request_id| PreviewEvent::Close {
                request_id,
                generation,
            });
        }
        self.close_sent = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn emit(&mut self, event: impl FnOnce(u64) -> PreviewEvent) {
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1).max(1);
        let _ = self.outgoing.send(PreviewEnvelope::new(event(request_id)));
    }
}

impl eframe::App for PreviewApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.handle_keys(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.colors.background.to_normalized_gamma_f32()
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

impl Drop for PreviewApp {
    fn drop(&mut self) {
        self.cancel_load();
    }
}

/// What was clicked while the window was drawn.
#[derive(Default)]
struct Asked {
    copy: bool,
    find: bool,
    search: bool,
    match_page: Option<usize>,
    open_in: Option<OpenTarget>,
    open_selected: bool,
    file: Option<NavigationDirection>,
    theme: Option<ThemeChoice>,
}

#[derive(Clone, Copy)]
enum KeyAction {
    Close,
    Space,
    PreviousFile,
    NextFile,
    PreviousPage,
    NextPage,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

fn request_fields(request: &ExplorerRequest) -> (u64, u64) {
    match request {
        ExplorerRequest::Open {
            request_id,
            generation,
            ..
        }
        | ExplorerRequest::Navigate {
            request_id,
            generation,
            ..
        }
        | ExplorerRequest::Empty {
            request_id,
            generation,
        }
        | ExplorerRequest::Cancel {
            request_id,
            generation,
        }
        | ExplorerRequest::Close {
            request_id,
            generation,
        }
        | ExplorerRequest::Error {
            request_id,
            generation,
            ..
        } => (*request_id, *generation),
    }
}

fn render_identity(
    renderer: &ProcessRenderer,
    file: &FileIdentity,
    page: u32,
    options: &PreviewOptions,
    cancellation: &RenderCancellation,
) -> Result<Preview, PreviewError> {
    match file.matches_current_file() {
        Ok(true) => {}
        Ok(false) => {
            return Err(PreviewError::InvalidData(
                "File identity changed before preview".to_string(),
            ));
        }
        Err(error) => return Err(error),
    }
    let result = render_path_page_cancellable(renderer, &file.path, page, options, cancellation);
    match file.matches_current_file() {
        Ok(true) => result,
        Ok(false) => Err(PreviewError::InvalidData(
            "File identity changed during preview".to_string(),
        )),
        Err(error) => Err(error),
    }
}

fn too_large_message(detail: &str) -> String {
    format!(
        "File too large or over a safety limit\n{}\nChoose a smaller file. Nothing was opened, extracted, or executed.",
        concise(detail)
    )
}

fn blocked_message(detail: &str) -> String {
    format!(
        "Preview blocked by the sandbox\n{}\nThe file was not opened, extracted, or executed.",
        concise(detail)
    )
}

fn unsupported_message(detail: &str) -> String {
    format!(
        "Unsupported file type\n{}\nChoose a supported file type. Nothing was opened, extracted, or executed.",
        concise(detail)
    )
}

fn is_blocked_input(message: &str) -> bool {
    message.contains("regular file") || message.contains("blocked by policy")
}

fn status_for_message(message: &str) -> String {
    if message.starts_with("input exceeds the ") || message.starts_with("preview limit exceeded:") {
        too_large_message(message)
    } else if message.starts_with("unsupported preview format:") {
        unsupported_message(message)
    } else if message.starts_with("sandbox unavailable:")
        || message.starts_with("blocked")
        || is_blocked_input(message)
    {
        blocked_message(message)
    } else {
        concise(message)
    }
}

fn status_for_error(error: &PreviewError) -> String {
    match error {
        PreviewError::InputTooLarge { .. } | PreviewError::LimitExceeded(_) => {
            too_large_message(&error.to_string())
        }
        PreviewError::UnsupportedFormat(_) => unsupported_message(&error.to_string()),
        PreviewError::SandboxUnavailable(_) => blocked_message(&error.to_string()),
        PreviewError::InvalidData(message) if is_blocked_input(message) => {
            blocked_message(&error.to_string())
        }
        PreviewError::Worker(message) => status_for_message(message),
        _ => concise(&error.to_string()),
    }
}

fn concise(message: &str) -> String {
    message
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(512)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PreviewEvent, TextPreview, UnsupportedPreview};
    use eframe::egui::{Event, Key, Modifiers, RawInput};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeOpenLauncher {
        calls: Arc<Mutex<Vec<(PathBuf, PathBuf)>>>,
    }

    impl AppLauncher for FakeOpenLauncher {
        fn launch(&mut self, executable: &Path, file: &Path) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push((executable.to_path_buf(), file.to_path_buf()));
            Ok(())
        }
    }

    fn app() -> (PreviewApp, Sender<String>, Receiver<PreviewEnvelope>) {
        let (incoming_sender, incoming) = channel();
        let (outgoing, outgoing_receiver) = channel();
        let app = PreviewApp::new("/nonexistent/preview-worker", incoming, outgoing).unwrap();
        (app, incoming_sender, outgoing_receiver)
    }

    fn apply_result(
        app: &mut PreviewApp,
        ctx: &egui::Context,
        result: Result<Preview, PreviewError>,
    ) {
        let file = FileIdentity {
            path: "/tmp/a.txt".into(),
            size: 1,
            modified_unix_ms: 1,
        };
        app.current_file = Some(file.clone());
        app.generation = 1;
        app.loading = Some(LoadState {
            generation: 1,
            file: file.clone(),
            page: 0,
            cancellation: RenderCancellation::default(),
        });
        app.render_sender
            .send(RenderOutcome {
                generation: 1,
                file,
                page: 0,
                result,
            })
            .unwrap();
        app.poll(ctx);
    }

    fn pdf_result(text: &[&str]) -> Preview {
        Preview::Pdf(crate::PdfPreview {
            page: 0,
            total_pages: text.len() as u32,
            thumbnail: crate::Thumbnail {
                width: 1,
                height: 1,
                rgba: vec![255, 255, 255, 255],
            },
            text: text.iter().map(|text| text.to_string()).collect(),
            text_truncated: false,
        })
    }

    fn rendered_text(output: &egui::FullOutput) -> String {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) => Some(shape.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn key(ctx: &egui::Context, key: Key, app: &mut PreviewApp) {
        key_event(ctx, key, false, true, app);
    }

    fn key_with_repeat(ctx: &egui::Context, key: Key, repeat: bool, app: &mut PreviewApp) {
        key_event(ctx, key, repeat, false, app);
    }

    fn key_event(ctx: &egui::Context, key: Key, repeat: bool, release: bool, app: &mut PreviewApp) {
        let mut events = vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        }];
        if release {
            events.push(Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| app.handle_keys(ui.ctx()),
        );
    }

    #[test]
    fn space_opens_and_escape_closes_with_versioned_events() {
        let (mut app, _incoming, outgoing) = app();
        let ctx = egui::Context::default();
        key_with_repeat(&ctx, Key::Space, false, &mut app);
        let event = outgoing.try_recv().unwrap();
        assert_eq!(event.version, 1);
        assert!(matches!(
            event.event,
            PreviewEvent::Open { generation: 1, .. }
        ));
        key_with_repeat(&ctx, Key::Space, true, &mut app);
        let repeated = outgoing.try_recv();
        assert!(repeated.is_err(), "{repeated:?}");
        key(&ctx, Key::Escape, &mut app);
        let event = outgoing.try_recv().unwrap();
        assert!(matches!(event.event, PreviewEvent::Close { .. }));
    }

    #[test]
    fn arrows_emit_navigation_and_empty_response_preserves_the_file() {
        let (mut app, _incoming, outgoing) = app();
        app.current_file = Some(FileIdentity {
            path: "/tmp/a.txt".into(),
            size: 1,
            modified_unix_ms: 1,
        });
        app.generation = 2;
        let ctx = egui::Context::default();
        key(&ctx, Key::ArrowRight, &mut app);
        let event = outgoing.try_recv().unwrap();
        assert!(matches!(
            event.event,
            PreviewEvent::Navigate {
                generation: 3,
                direction: NavigationDirection::Next,
                ..
            }
        ));
        app.handle_explorer_message(
            &ctx,
            "{\"version\":1,\"request\":{\"type\":\"empty\",\"request_id\":1,\"generation\":3}}",
        );
        assert!(app.current_file().is_some());
        assert_eq!(app.generation(), 2);
        assert_eq!(app.status(), Some("No adjacent file is available"));
        app.handle_explorer_message(
            &ctx,
            "{\"version\":1,\"request\":{\"type\":\"navigate\",\"request_id\":2,\"generation\":3,\"direction\":\"next\",\"file\":{\"path\":\"/tmp/late.txt\",\"size\":1,\"modified_unix_ms\":1}}}",
        );
        assert_eq!(app.generation(), 2);
        assert!(!app.is_loading());
        key(&ctx, Key::ArrowRight, &mut app);
        let event = outgoing.try_recv().unwrap();
        assert!(matches!(
            event.event,
            PreviewEvent::Navigate {
                generation: 4,
                direction: NavigationDirection::Next,
                ..
            }
        ));
    }

    #[test]
    fn stale_render_results_are_discarded() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        let file = FileIdentity {
            path: "/tmp/a.txt".into(),
            size: 1,
            modified_unix_ms: 1,
        };
        app.current_file = Some(file.clone());
        app.generation = 2;
        app.loading = Some(LoadState {
            generation: 2,
            file: file.clone(),
            page: 0,
            cancellation: RenderCancellation::default(),
        });
        app.render_sender
            .send(RenderOutcome {
                generation: 1,
                file: file.clone(),
                page: 0,
                result: Ok(Preview::Text(TextPreview {
                    text: "stale".to_string(),
                    truncated: false,
                })),
            })
            .unwrap();
        app.poll(&ctx);
        assert!(app.preview_format().is_none());
        assert!(app.is_loading());
        app.render_sender
            .send(RenderOutcome {
                generation: 2,
                file,
                page: 0,
                result: Ok(Preview::Text(TextPreview {
                    text: "current".to_string(),
                    truncated: false,
                })),
            })
            .unwrap();
        app.poll(&ctx);
        assert_eq!(app.preview_format().as_deref(), Some("Text"));
        assert!(!app.is_loading());
    }

    #[test]
    fn open_in_uses_the_per_user_launcher_and_preserves_the_file() {
        let root = std::env::temp_dir().join(format!("preview-ui-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("note.md");
        std::fs::write(&path, b"# Title").unwrap();
        let file = FileIdentity::capture(&path).unwrap();
        let install = root.join("install");
        let (mut app, _incoming, _outgoing) = app();
        app.current_file = Some(file);
        app.install_root = Some(install.clone());
        let launcher = FakeOpenLauncher::default();
        let calls = launcher.calls.clone();
        app.open_launcher = Box::new(launcher);

        app.open_in(OpenTarget::Notepad);

        assert_eq!(app.status(), Some("Opening in Notepad"));
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, install.join("notepad").join("launch.exe"));
        assert_eq!(calls[0].1, path);
        drop(calls);
        assert_eq!(std::fs::read(&path).unwrap(), b"# Title");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn too_large_files_have_a_clear_fallback() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        apply_result(
            &mut app,
            &ctx,
            Err(PreviewError::InputTooLarge { limit: 3 }),
        );
        let status = app.status().unwrap();
        assert!(status.starts_with("File too large or over a safety limit\n"));
        assert!(status.contains("input exceeds the 3-byte limit"));
        assert!(status.contains("Nothing was opened, extracted, or executed."));
        assert!(app.preview_format().is_none());

        let worker_status = status_for_error(&PreviewError::Worker(
            "input exceeds the 4-byte limit".to_string(),
        ));
        assert!(worker_status.starts_with("File too large or over a safety limit\n"));
    }

    #[test]
    fn blocked_files_have_a_clear_fallback() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        apply_result(
            &mut app,
            &ctx,
            Err(PreviewError::SandboxUnavailable(
                "worker policy denied launch".to_string(),
            )),
        );
        let status = app.status().unwrap();
        assert!(status.starts_with("Preview blocked by the sandbox\n"));
        assert!(status.contains("sandbox unavailable: worker policy denied launch"));
        assert!(status.contains("The file was not opened, extracted, or executed."));
        assert!(app.preview_format().is_none());

        let input_status = status_for_error(&PreviewError::InvalidData(
            "preview input must be a regular file".to_string(),
        ));
        assert!(input_status.starts_with("Preview blocked by the sandbox\n"));
    }

    #[test]
    fn unsupported_files_have_a_clear_fallback() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        apply_result(
            &mut app,
            &ctx,
            Ok(Preview::Unsupported(UnsupportedPreview {
                reason: "unknown extension".to_string(),
            })),
        );
        let status = app.status().unwrap();
        assert!(status.starts_with("Unsupported file type\n"));
        assert!(status.contains("unknown extension"));
        assert!(status.contains("Choose a supported file type."));
        assert!(status.contains("Nothing was opened, extracted, or executed."));
        assert!(app.preview_format().is_none());

        let worker_status = status_for_error(&PreviewError::Worker(
            "unsupported preview format: xyz".to_string(),
        ));
        assert!(worker_status.starts_with("Unsupported file type\n"));
    }

    #[test]
    fn worker_errors_use_the_fallback_state() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        let file = FileIdentity {
            path: "/tmp/a.txt".into(),
            size: 1,
            modified_unix_ms: 1,
        };
        app.current_file = Some(file.clone());
        app.generation = 1;
        app.loading = Some(LoadState {
            generation: 1,
            file: file.clone(),
            page: 0,
            cancellation: RenderCancellation::default(),
        });
        app.render_sender
            .send(RenderOutcome {
                generation: 1,
                file,
                page: 0,
                result: Err(PreviewError::WorkerTimeout),
            })
            .unwrap();
        app.poll(&ctx);
        assert_eq!(app.status(), Some("worker wall-clock deadline exceeded"));
        assert!(app.preview_format().is_none());
    }

    #[test]
    fn escape_closes_at_once_when_there_is_nothing_to_find_in() {
        let (mut app, _incoming, outgoing) = app();
        let ctx = egui::Context::default();
        app.finding = true;
        key(&ctx, Key::Escape, &mut app);
        assert!(outgoing.try_recv().is_ok());
    }

    #[test]
    fn pdf_text_find_copy_and_page_navigation_work() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        apply_result(
            &mut app,
            &ctx,
            Ok(pdf_result(&["Café à ç\n", "Second café\n"])),
        );
        let output = ctx.run_ui(RawInput::default(), |ui| app.draw(ui));
        let shown = rendered_text(&output);
        assert!(shown.contains("Café à ç"));
        assert!(shown.contains("Page text"));
        assert_eq!(app.page_text(), "Café à ç\n");

        let position = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.text().contains("Café à ç") => {
                    Some(shape.pos)
                }
                _ => None,
            })
            .unwrap();
        let pointer = |pressed| Event::PointerButton {
            pos: position + egui::vec2(1.0, 1.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for pressed in [true, false] {
            let _ = ctx.run_ui(
                RawInput {
                    events: vec![pointer(pressed)],
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
        }
        let output = ctx.run_ui(
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::A,
                        physical_key: Some(Key::A),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    },
                    Event::Copy,
                ],
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        assert!(output.platform_output.commands.iter().any(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text == "Café à ç\n")
        }));

        app.finding = true;
        app.find.query = "CAFÉ".to_string();
        app.search(&ctx);
        assert_eq!((app.page, app.find.summary().as_str()), (0, "1 of 2"));
        let next = app.find.step(false);
        assert_eq!(next, Some(1));
        app.go_to_page(next.unwrap(), &ctx);
        assert_eq!(app.page, 1);
        assert_eq!(app.loading.as_ref().map(|loading| loading.page), Some(1));
    }

    #[test]
    fn invalid_pdf_text_page_counts_are_rejected() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        let Preview::Pdf(mut preview) = pdf_result(&["one"]) else {
            panic!("wrong preview kind");
        };
        preview.total_pages = 2;
        apply_result(&mut app, &ctx, Ok(Preview::Pdf(preview)));
        assert!(app.status().unwrap().contains("invalid PDF text pages"));
        assert!(app.preview.is_none());
    }

    #[test]
    fn scanned_pdf_says_it_has_no_selectable_text() {
        let (mut app, _incoming, _outgoing) = app();
        let ctx = egui::Context::default();
        apply_result(&mut app, &ctx, Ok(pdf_result(&["", ""])));
        let output = ctx.run_ui(RawInput::default(), |ui| app.draw(ui));
        let shown = rendered_text(&output);
        assert!(shown.contains("This PDF has no selectable text. It may be a scanned document."));
        assert!(!shown.contains("Copy all text"));
        assert!(app.page_text().is_empty());
    }

    #[test]
    fn find_and_copy_work_across_sheets() {
        let (mut app, _incoming, outgoing) = app();
        let ctx = egui::Context::default();
        let sheet = |label: &str, text: &str| crate::DocumentPage {
            label: label.to_string(),
            blocks: vec![crate::DocumentBlock::Text(text.to_string())],
        };
        let document = crate::DocumentPreview {
            format: crate::DocumentFormat::Xlsx,
            pages: vec![sheet("One", "rent\t10\n"), sheet("Two", "food\t20\n")],
            truncated: false,
            warnings: Vec::new(),
        };
        apply_result(&mut app, &ctx, Ok(Preview::Document(document)));
        assert_eq!(app.page_text(), "rent\t10\n");

        app.finding = true;
        app.find.query = "FOOD".to_string();
        app.search(&ctx);
        assert_eq!((app.page, app.page_text().as_str()), (1, "food\t20\n"));
        app.find.focus = true;
        let draw = |app: &mut PreviewApp, events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                app.handle_keys(ui.ctx());
                app.draw(ui);
            })
        };
        let _ = draw(&mut app, Vec::new());
        assert!(!app.find.scroll, "the match was not scrolled to");
        // Keys that are shortcuts elsewhere are letters in the find field.
        let _ = draw(&mut app, vec![Event::Text(" 0".to_string())]);
        assert_eq!(app.find.summary(), "Not found");
        let escape = |app: &mut PreviewApp| key(&ctx, Key::Escape, app);
        escape(&mut app);
        assert!(!app.finding && outgoing.try_recv().is_err());
        escape(&mut app);
        assert!(outgoing.try_recv().is_ok());
    }
}
