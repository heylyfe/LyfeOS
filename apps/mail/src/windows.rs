#![allow(unsafe_code)]

use crate::draw::{Fonts, Icon, Mark, Painter, Row, LEFT};
use crate::picture::{self, Picture};
use crate::reader::{self, Reader};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{art, colorref, Metrics};
use design_tokens::Rgb;
use mail_core::html::{misleading, Span, Style};
use mail_core::letter::{self, Attachment, Letter};
use mail_core::senders::Senders;
use mail_core::sort::{Tab, TABS};
use mail_core::worker::{self, Ask, News};
use mail_core::write::{people, Outgoing};
use mail_core::{config_path, newest_first, oldest, outlook, refresh, secrets, short_date};
use mail_core::{Account, Config, Mail, Outcome, Problem, Provider, PAGE};
use session_core::Performance;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Com;
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::Controls::Dialogs as dialogs;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, VK_ESCAPE, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, FOLDERID_Downloads, SHGetKnownFolderPath, SetWindowSubclass, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Mail.Window";
const WIDTH: i32 = 1120;
const HEIGHT: i32 = 720;
const SMALLEST: (i32, i32) = (940, 520);
const RAIL: i32 = 232;
const ROW: i32 = 44;
/// Longer lines are hard to read.
const LINE: i32 = 760;

/// A thread has something for the window.
const WM_NEWS: u32 = ui::WM_APP + 1;
/// The user clicked a row of the letters.
const WM_PICK: u32 = ui::WM_APP + 2;
/// Session has news, perhaps about a game.
const WM_SESSION: u32 = ui::WM_APP + 3;

// From winuser.h and richedit.h; windows-sys leaves these out.
const SS_NOPREFIX: u32 = 0x80;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_ENDELLIPSIS: u32 = 0x4000;
const EM_SETSEL: u32 = 0xB1;
const EM_SETRECT: u32 = 0xB3;
const EM_SETPASSWORDCHAR: u32 = 0xCC;
const EM_SETLIMITTEXT: u32 = 0xC5;
const EM_SETREADONLY: u32 = 0xCF;

const IDC_STATIC: i32 = 100;
const IDC_FOLDERS: i32 = 101;
const IDC_ADD: i32 = 102;
const IDC_SEARCH: i32 = 103;
const IDC_REFRESH: i32 = 104;
const IDC_LIST: i32 = 105;
const IDC_REMOVE: i32 = 106;
const IDC_SIGN_IN: i32 = 107;
const IDC_BACK: i32 = 108;
const IDC_UNREAD: i32 = 109;
const IDC_SAVE: i32 = 110;
const IDC_READER: i32 = 111;
const IDC_EMAIL: i32 = 112;
const IDC_PASSWORD: i32 = 113;
const IDC_SERVER: i32 = 114;
const IDC_PAGE: i32 = 115;
const IDC_SECOND_PAGE: i32 = 116;
const IDC_GO: i32 = 117;
const IDC_CANCEL: i32 = 118;
const IDC_ICON: i32 = 119;
const IDC_TAB: i32 = 120;
const IDC_HOLD: i32 = 150;
const IDC_LET_IN: i32 = 151;
const IDC_KEEP_OUT: i32 = 152;

const IDC_WRITE: i32 = 130;
const IDC_REPLY: i32 = 131;
const IDC_REPLY_ALL: i32 = 132;
const IDC_SEND: i32 = 133;
const IDC_ATTACH: i32 = 134;
const IDC_DISCARD: i32 = 135;
const IDC_FROM: i32 = 136;
const IDC_DROP_FILES: i32 = 137;
const IDC_TO: i32 = 140;
const IDC_CC: i32 = 141;
const IDC_SUBJECT: i32 = 142;
const IDC_BODY: i32 = 143;

/// What the big card shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Letter,
    /// Adding an account: first the address, then the password.
    Email,
    Password,
    Write,
}

enum Event {
    News(u64, News),
    /// A first sign-in finished.
    Tried(u64, Account, String, Outcome<()>),
}

/// One account and what is known of its mail. Only ever kept in memory.
struct Inbox {
    number: u64,
    account: Account,
    asks: Sender<Ask>,
    mails: Vec<Mail>,
    /// The first answer has come.
    loaded: bool,
    /// The provider has older mail than this.
    more: bool,
    /// The newest try to look for mail failed.
    trouble: Option<Problem>,
    picture: Option<Picture>,
}

/// How a provider wants its password made.
struct Steps {
    page: &'static str,
    address: &'static str,
    /// Another page that some people need first.
    second: Option<(&'static str, &'static str)>,
    steps: [&'static str; 3],
    note: &'static str,
}

fn steps(provider: Provider) -> Option<Steps> {
    Some(match provider {
        Provider::Gmail => Steps {
            page: "Open Google's page",
            address: "https://myaccount.google.com/apppasswords",
            second: Some((
                "Turn on 2-Step Verification",
                "https://myaccount.google.com/signinoptions/two-step-verification",
            )),
            steps: [
                "Open Google's page and sign in.",
                "Type LyfeOS as the name and choose Create.",
                "Copy the 16 letters that Google shows and paste them below.",
            ],
            note: "If Google says this is not available, turn on 2-Step Verification first.",
        },
        Provider::Yahoo => Steps {
            page: "Open Yahoo's page",
            address: "https://login.yahoo.com/account/security",
            second: None,
            steps: [
                "Open Yahoo's page and sign in.",
                "Find app passwords, type LyfeOS as the name and make one.",
                "Copy the password that Yahoo shows and paste it below.",
            ],
            note: "Yahoo does not offer app passwords on every account.",
        },
        Provider::ICloud => Steps {
            page: "Open Apple's page",
            address: "https://account.apple.com",
            second: None,
            steps: [
                "Open Apple's page and sign in.",
                "Choose App-Specific Passwords and make one called LyfeOS.",
                "Copy the password that Apple shows and paste it below.",
            ],
            note: "Apple needs two-factor authentication to be on for this.",
        },
        Provider::Outlook | Provider::Other => return None,
    })
}

struct State {
    hwnd: HWND,
    view: View,
    config_file: PathBuf,
    senders: Senders,
    inboxes: Vec<Inbox>,
    next_number: u64,
    events: Receiver<Event>,
    tell: Sender<Event>,
    /// 0 is All inboxes, then the accounts in order.
    folder: usize,
    tab: Tab,
    /// The rows on screen, each with its account's place.
    shown: Vec<(usize, Mail)>,
    /// What the servers found for these words.
    found: (String, Vec<Mail>),
    searching: usize,
    /// A game runs, so no account looks for mail by itself.
    quiet: bool,
    last_row: Option<String>,
    /// The open letter, and its files once it has come.
    letter: Option<(u64, Mail)>,
    files: Vec<Attachment>,
    /// The open letter without its files, for an answer.
    opened: Letter,
    /// The letter being written: its account and files, and the text it began
    /// with. The rest is in the fields, also while something else is shown.
    sender: String,
    sending_files: Vec<Attachment>,
    thread: Vec<String>,
    began: String,
    /// The account that is sending it right now.
    sending: Option<u64>,
    unsent: bool,
    reader: Reader,
    /// The bottom line shows the address of the link under the mouse.
    on_link: bool,
    /// Where the keyboard was when another window came in front.
    focus: HWND,
    /// The account being added and the number of the try.
    adding: Option<Account>,
    attempt: u64,
    connecting: bool,
    /// Ends the wait for Microsoft's page.
    stop: Arc<AtomicBool>,

    write: HWND,
    add: HWND,
    folders: HWND,
    search: HWND,
    refresh: HWND,
    tabs: Vec<HWND>,
    list: HWND,
    empty: HWND,
    back: HWND,
    reply: HWND,
    reply_all: HWND,
    unread: HWND,
    let_in: HWND,
    keep_out: HWND,
    save: HWND,
    letter_box: HWND,
    /// "From", "To", "Cc" and "Subject", then what stands behind each.
    names: [HWND; 4],
    from: HWND,
    to: HWND,
    cc: HWND,
    subject: HWND,
    body: HWND,
    attached: HWND,
    drop_files: HWND,
    not_sent: HWND,
    send: HWND,
    attach: HWND,
    discard: HWND,
    title: HWND,
    intro: HWND,
    steps: Vec<HWND>,
    page: HWND,
    second_page: HWND,
    note: HWND,
    email_label: HWND,
    email: HWND,
    password_label: HWND,
    password: HWND,
    server_label: HWND,
    server: HWND,
    smtp_label: HWND,
    smtp: HWND,
    problem: HWND,
    go: HWND,
    cancel: HWND,
    status: HWND,
    hold: HWND,
    sign_in: HWND,
    icon: HWND,
    remove: HWND,

    card: RECT,
    art: win32::ArtPlayer,
    search_field: RECT,
    /// The boxes drawn around the visible fields of the card.
    fields: Vec<(HWND, RECT)>,
    numbers: Vec<RECT>,
    brushes: Brushes,
    fonts: Fonts,
}

pub fn run() -> Result<(), String> {
    let class_name = win32::wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            if ui::IsIconic(existing) != 0 {
                ui::ShowWindow(existing, ui::SW_RESTORE);
            }
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    picture::start();
    unsafe {
        // For opening web pages.
        Com::CoInitializeEx(null(), Com::COINIT_APARTMENTTHREADED as u32);
        if LoadLibraryW(win32::wide("Msftedit.dll").as_ptr()).is_null() {
            return Err("Windows is missing Msftedit.dll".into());
        }
    }
    let class = AppClass::register(CLASS, IconKind::Mail, Some(window_proc))?;
    let window = class.create("Mail", WIDTH, HEIGHT, null())? as isize;
    session_core::listen(move |_| unsafe {
        ui::PostMessageW(window as HWND, WM_SESSION, 0, 0);
    });
    win32::message_loop()
}

/// During a game, and in the mode "Minimal", there is only new mail for who asks.
fn rests() -> bool {
    session_core::gaming() == Some(true) || is_minimal()
}

fn is_minimal() -> bool {
    session_core::performance() == Performance::Minimal
}

fn no_fonts() -> Fonts {
    Fonts {
        body: null_mut(),
        bold: null_mut(),
        small: null_mut(),
        title: null_mut(),
    }
}

impl State {
    fn create(hwnd: HWND) -> Result<Box<Self>, String> {
        let roaming = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
        let config_file = config_path(roaming.as_ref());
        let config = Config::load(&config_file)?;
        let senders = mail_core::load(&Senders::path(&config_file))?;

        let child = |id, class: &str, text: &str, style| {
            win32::control(hwnd, id, class, text, ui::WS_CHILD | style, 0, 0, 1, 1)
        };
        let label = |text: &str| child(IDC_STATIC, "Static", text, SS_NOPREFIX);
        let line = |text: &str| {
            let style = SS_NOPREFIX | SS_ENDELLIPSIS | SS_CENTERIMAGE;
            child(IDC_STATIC, "Static", text, style)
        };
        let button = |id, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        let edit = |id, style: i32| {
            let style = ui::WS_TABSTOP | (ui::ES_AUTOHSCROLL | style) as u32;
            let edit = child(id, "Edit", "", style);
            unsafe {
                ui::SendMessageW(edit, EM_SETLIMITTEXT, 500, 0);
            }
            edit
        };
        let listbox = |id, name: &str| {
            let style = ui::LBS_OWNERDRAWFIXED
                | ui::LBS_HASSTRINGS
                | ui::LBS_NOTIFY
                | ui::LBS_NOINTEGRALHEIGHT;
            let style = style as u32 | ui::WS_TABSTOP | ui::WS_VSCROLL;
            child(id, "ListBox", name, style)
        };
        // Made in the order that Tab visits them. A label comes just before
        // its field, which is how Narrator names the field.
        let write = button(IDC_WRITE, "Write");
        line("Accounts");
        let folders = listbox(IDC_FOLDERS, "Accounts");
        let add = button(IDC_ADD, "Add account");
        line("Search mail");
        let search = edit(IDC_SEARCH, 0);
        let refresh = button(IDC_REFRESH, "Look for new mail");
        let tabs = (0..)
            .zip(TABS)
            .map(|(index, (_, name))| button(IDC_TAB + index, name))
            .collect();
        line("Mail");
        let list = listbox(IDC_LIST, "Mail");
        let empty = label("");
        let back = button(IDC_BACK, "Back");
        let reply = button(IDC_REPLY, "Reply");
        let reply_all = button(IDC_REPLY_ALL, "Reply all");
        let unread = button(IDC_UNREAD, "Mark unread");
        let let_in = button(IDC_LET_IN, "Let in");
        let keep_out = button(IDC_KEEP_OUT, "Keep out");
        let save = button(IDC_SAVE, "");
        let style = ui::ES_MULTILINE | ui::ES_READONLY | ui::ES_AUTOVSCROLL | ui::ES_NOHIDESEL;
        let style = style as u32 | ui::WS_TABSTOP | ui::WS_VSCROLL;
        let letter_box = child(IDC_READER, "RICHEDIT50W", "", style);
        let from_name = line("From");
        let from = button(IDC_FROM, "");
        let to_name = line("To");
        let to = edit(IDC_TO, 0);
        let cc_name = line("Cc");
        let cc = edit(IDC_CC, 0);
        let subject_name = line("Subject");
        let subject = edit(IDC_SUBJECT, 0);
        line("Letter");
        let style = ui::ES_MULTILINE | ui::ES_AUTOVSCROLL | ui::ES_WANTRETURN;
        let style = style as u32 | ui::WS_TABSTOP | ui::WS_VSCROLL;
        let body = child(IDC_BODY, "RICHEDIT50W", "", style);
        let attached = line("");
        let drop_files = button(IDC_DROP_FILES, "Remove files");
        let not_sent = label("");
        let send = button(IDC_SEND, "Send");
        let attach = button(IDC_ATTACH, "Attach files");
        let discard = button(IDC_DISCARD, "Discard");
        let title = line("");
        let intro = label("");
        let steps = (0..3).map(|_| line("")).collect();
        let page = button(IDC_PAGE, "");
        let second_page = button(IDC_SECOND_PAGE, "");
        let note = label("");
        let email_label = line("Email address");
        let email = edit(IDC_EMAIL, 0);
        let password_label = line("App password");
        let password = edit(IDC_PASSWORD, ui::ES_PASSWORD);
        let server_label = line("Mail server (IMAP)");
        let server = edit(IDC_SERVER, 0);
        let smtp_label = line("Outgoing server (SMTP)");
        let smtp = edit(IDC_SERVER, 0);
        let problem = label("");
        let go = button(IDC_GO, "Next");
        let cancel = button(IDC_CANCEL, "Cancel");
        let status = line("");
        let hold = button(IDC_HOLD, "Hold new senders");
        let sign_in = button(IDC_SIGN_IN, "Sign in again");
        let icon = button(IDC_ICON, "Change icon");
        let remove = button(IDC_REMOVE, "Remove account");
        unsafe {
            ui::SendMessageW(password, EM_SETPASSWORDCHAR, 0x25CF, 0);
            for field in [to, cc] {
                ui::SendMessageW(field, EM_SETLIMITTEXT, 10_000, 0);
            }
            for field in [search, email, password, server, smtp, to, cc, subject] {
                SetWindowSubclass(field, Some(field_proc), 0, 0);
            }
            SetWindowSubclass(list, Some(list_proc), 0, 0);
            SetWindowSubclass(letter_box, Some(reader_proc), 0, 0);
            SetWindowSubclass(body, Some(body_proc), 0, 0);
        }

        let (tell, events) = channel();
        let mut state = Box::new(Self {
            hwnd,
            view: View::List,
            config_file,
            senders,
            inboxes: Vec::new(),
            next_number: 1,
            events,
            tell,
            folder: 0,
            tab: Tab::Inbox,
            shown: Vec::new(),
            found: Default::default(),
            searching: 0,
            quiet: false,
            last_row: None,
            letter: None,
            files: Vec::new(),
            opened: Letter::default(),
            sender: String::new(),
            sending_files: Vec::new(),
            thread: Vec::new(),
            began: String::new(),
            sending: None,
            unsent: false,
            reader: Reader::default(),
            on_link: false,
            focus: null_mut(),
            adding: None,
            attempt: 0,
            connecting: false,
            stop: Arc::default(),
            write,
            add,
            folders,
            search,
            refresh,
            tabs,
            list,
            empty,
            back,
            reply,
            reply_all,
            unread,
            let_in,
            keep_out,
            save,
            letter_box,
            names: [from_name, to_name, cc_name, subject_name],
            from,
            to,
            cc,
            subject,
            body,
            attached,
            drop_files,
            not_sent,
            send,
            attach,
            discard,
            title,
            intro,
            steps,
            page,
            second_page,
            note,
            email_label,
            email,
            password_label,
            password,
            server_label,
            server,
            smtp_label,
            smtp,
            problem,
            go,
            cancel,
            status,
            hold,
            sign_in,
            icon,
            remove,
            card: RECT::default(),
            art: win32::ArtPlayer::default(),
            search_field: RECT::default(),
            fields: Vec::new(),
            numbers: Vec::new(),
            brushes: Brushes::new(),
            fonts: no_fonts(),
        });
        for account in config.accounts {
            state.start(account);
        }
        state.begin(Outgoing::default());
        state.set_fonts();
        state.refresh_theme();
        Ok(state)
    }

    fn painter(&self) -> Painter<'_> {
        Painter {
            theme: self.brushes.theme(),
            dpi: unsafe { GetDpiForWindow(self.hwnd) }.max(96),
            fonts: &self.fonts,
        }
    }

    fn set_fonts(&mut self) {
        let paint = self.painter();
        let (dpi, row, folder) = (paint.dpi, paint.px(ROW), paint.px(48));
        let metrics = Metrics::standard();
        self.drop_fonts();
        self.fonts = Fonts {
            body: win32::create_font(dpi, metrics.font_body, false),
            bold: win32::create_font(dpi, metrics.font_body, true),
            small: win32::create_font(dpi, metrics.font_small, false),
            title: win32::create_font(dpi, 24, true),
        };
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(set_child_font), self.fonts.body as isize);
            ui::SendMessageW(self.list, ui::LB_SETITEMHEIGHT, 0, row as isize);
            ui::SendMessageW(self.folders, ui::LB_SETITEMHEIGHT, 0, folder as isize);
        }
        win32::set_font(self.title, self.fonts.title);
        if self.view == View::Letter {
            self.open_letter_again();
        }
    }

    fn drop_fonts(&mut self) {
        let old = std::mem::replace(&mut self.fonts, no_fonts());
        for font in [old.body, old.bold, old.small, old.title] {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }

    fn refresh_theme(&mut self) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        let dark = i32::from(theme.name != "minimal");
        let round = dwm::DWMWCP_ROUND;
        let style = if theme.name == "dark" {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        let style = win32::wide(style);
        unsafe {
            let set = |what: i32, value: *const i32| {
                dwm::DwmSetWindowAttribute(self.hwnd, what as u32, value.cast(), 4);
            };
            set(dwm::DWMWA_USE_IMMERSIVE_DARK_MODE, &dark);
            set(dwm::DWMWA_WINDOW_CORNER_PREFERENCE, &round);
            for scrolls in [self.list, self.folders, self.letter_box, self.body] {
                controls::SetWindowTheme(scrolls, style.as_ptr(), null());
            }
        }
        reader::prepare(self.letter_box, &theme);
        reader::prepare_writing(self.body, &theme);
        if self.view == View::Letter {
            self.open_letter_again();
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn say(&self, text: &str) {
        change_text(self.status, text);
    }

    // Accounts

    /// Starts the thread that talks to this account's server.
    fn start(&mut self, account: Account) {
        let number = self.next_number;
        self.next_number += 1;
        let (tell, window) = (self.tell.clone(), self.hwnd as isize);
        let who = account.clone();
        let picture = account
            .icon_path(&self.folder_of_icons())
            .and_then(|path| Picture::load(&path));
        let looks = AtomicU32::new(0);
        let asks = worker::start(
            move || {
                let password = secrets::load(&who.email).map_err(Problem::Refused)?;
                mail_core::connect(&who, &password, |new| secrets::save(&who.email, new))
            },
            move || rests() || worker::skips(session_core::performance(), &looks),
            move |news| send(&tell, window, Event::News(number, news)),
        );
        let _ = asks.send(Ask::Newest);
        self.inboxes.push(Inbox {
            number,
            account,
            asks,
            mails: Vec::new(),
            loaded: false,
            more: false,
            trouble: None,
            picture,
        });
    }

    fn save_config(&self) -> Result<(), String> {
        let accounts = self.inboxes.iter().map(|inbox| inbox.account.clone());
        Config {
            accounts: accounts.collect(),
        }
        .save(&self.config_file)
    }

    /// The accounts of the chosen folder, with their places.
    fn scope(&self) -> impl Iterator<Item = (usize, &Inbox)> {
        let folder = self.folder;
        let all = self.inboxes.iter().enumerate();
        all.filter(move |(index, _)| folder == 0 || folder == index + 1)
    }

    fn remove_account(&mut self) {
        let Some(inbox) = self
            .folder
            .checked_sub(1)
            .and_then(|at| self.inboxes.get(at))
        else {
            return;
        };
        let (number, email) = (inbox.number, inbox.account.email.clone());
        let question = format!(
            "Remove {email} from this app?\n\nIts password is deleted from this PC. \
             The mail itself stays with {}.",
            match inbox.account.provider {
                Provider::Other => "your mail company",
                provider => provider.name(),
            }
        );
        if !sure(self.hwnd, &question, ui::MB_ICONQUESTION) {
            return;
        }
        // The password first: if that fails, the account is still here to try again.
        if let Err(error) = secrets::forget(&email) {
            return self.say(&error);
        }
        if self.sending == Some(number) {
            self.not_sent(number, "The account was removed");
        }
        self.set_icon(number, None);
        self.inboxes.retain(|inbox| inbox.number != number);
        let saved = self.save_config();
        self.folder = 0;
        self.letter = None;
        self.found.1.retain(|mail| mail.account != email);
        self.show(if self.inboxes.is_empty() {
            View::Email
        } else {
            View::List
        });
        self.say(&saved.err().unwrap_or(format!("{email} is removed")));
    }

    fn folder_of_icons(&self) -> PathBuf {
        self.config_file.with_file_name("icons")
    }

    /// The user's own picture for the chosen account, or the letter again.
    fn change_icon(&mut self) {
        let chosen = self.folder.checked_sub(1);
        let Some(inbox) = chosen.and_then(|at| self.inboxes.get(at)) else {
            return;
        };
        let number = inbox.number;
        if inbox.account.icon.is_some() {
            let choices = ["Choose another picture…", "Use the letter"];
            match menu(self.hwnd, self.icon, &choices) {
                1 => {}
                2 => {
                    self.set_icon(number, None);
                    return self.icon_changed(number);
                }
                _ => return,
            }
        }
        let filter = "Pictures\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.ico\0";
        let title = "Choose a picture for this account";
        let Some(from) = pick_files(self.hwnd, title, filter, false).pop() else {
            return;
        };
        let folder = self.folder_of_icons();
        let name = format!("icon-{}.png", chrono::Utc::now().timestamp_millis());
        let saved = std::fs::create_dir_all(&folder)
            .map_err(|error| format!("Could not save the picture: {error}"))
            .and_then(|()| Picture::load(&from).ok_or("This file is not a picture".into()))
            .and_then(|picture| picture.save_square(&folder.join(&name)));
        if let Err(error) = saved {
            return self.say(&error);
        }
        self.set_icon(number, Some(name));
        self.icon_changed(number);
    }

    /// Changes the picture and deletes the copy of the old one.
    fn set_icon(&mut self, number: u64, icon: Option<String>) {
        let folder = self.folder_of_icons();
        let Some(inbox) = self.inboxes.iter_mut().find(|inbox| inbox.number == number) else {
            return;
        };
        inbox.picture = None; // Windows keeps the file locked until here.
        if let Some(old) = inbox.account.icon_path(&folder) {
            let _ = std::fs::remove_file(old);
        }
        inbox.account.icon = icon;
        let path = inbox.account.icon_path(&folder);
        inbox.picture = path.and_then(|path| Picture::load(&path));
    }

    fn icon_changed(&self, number: u64) {
        redraw(self.folders);
        redraw(self.list);
        let inbox = self.inboxes.iter().find(|inbox| inbox.number == number);
        let picture = inbox.is_some_and(|inbox| inbox.picture.is_some());
        self.say(&self.save_config().err().unwrap_or_else(|| {
            let text = if picture {
                "Your picture is on the stamp"
            } else {
                "The letter is back on the stamp"
            };
            text.into()
        }));
    }

    // Views

    fn show(&mut self, view: View) {
        self.view = view;
        if view != View::Password {
            self.stop.store(true, Ordering::Relaxed);
            // Also stops a sign-in that is still running from being used.
            self.attempt += 1;
            self.connecting = false;
            win32::set_text(self.password, "");
        }
        if !matches!(view, View::Email | View::Password) {
            self.adding = None;
        }
        change_text(self.problem, "");
        if view == View::List {
            self.letter = None;
            self.files.clear();
            win32::set_text(self.letter_box, "");
        }
        self.fill_folders();
        self.fill_list();
        self.fill_steps();
        self.fill_write();
        self.layout();
        select_all(self.email);
        win32::focus(self.first_focus());
    }

    fn first_focus(&self) -> HWND {
        match self.view {
            View::List if self.shown.is_empty() => self.folders,
            View::List => self.list,
            View::Letter => self.letter_box,
            View::Email => self.email,
            View::Password if self.microsoft() => self.go,
            View::Password => self.password,
            View::Write if win32::window_text(self.to).is_empty() => self.to,
            View::Write => self.body,
        }
    }

    fn fill_folders(&self) {
        let name = |name: &str, unread: usize, trouble: bool| match (trouble, unread) {
            (true, _) => format!("{name}, sign in again"),
            (_, 0) => name.to_owned(),
            (_, unread) => format!("{name}, {unread} unread"),
        };
        let mut names = Vec::new();
        if !self.inboxes.is_empty() {
            let all = self.inboxes.iter().map(|inbox| self.unread_of(inbox)).sum();
            names.push(name("All inboxes", all, false));
        }
        for inbox in &self.inboxes {
            names.push(name(
                &inbox.account.email,
                self.unread_of(inbox),
                inbox.refused(),
            ));
        }
        fill(self.folders, &names);
        let adding = matches!(self.view, View::Email | View::Password);
        let chosen = if adding { -1 } else { self.folder as isize };
        unsafe {
            ui::SendMessageW(self.folders, ui::LB_SETCURSEL, chosen as usize, 0);
        }
    }

    fn words(&self) -> String {
        win32::window_text(self.search).trim().to_owned()
    }

    fn fill_list(&mut self) {
        let words = self.words();
        let mut shown: Vec<(usize, Mail)> = Vec::new();
        for (index, inbox) in self.scope() {
            let mails = inbox.mails.iter().filter(|mail| {
                if words.is_empty() {
                    self.senders.tab(mail) == Some(self.tab)
                } else {
                    mail.matches(&words)
                }
            });
            let first = shown.len();
            shown.extend(mails.map(|mail| (index, mail.clone())));
            if !words.is_empty() && self.found.0 == words {
                for mail in &self.found.1 {
                    let known = shown[first..].iter().any(|(_, old)| old.id == mail.id);
                    if mail.account == inbox.account.email && !known {
                        shown.push((index, mail.clone()));
                    }
                }
            }
        }
        shown.sort_by_key(|(_, mail)| std::cmp::Reverse(mail.order()));
        let more = words.is_empty()
            && self.scope().any(|(_, inbox)| {
                let waiting = || {
                    let oldest = oldest(&inbox.mails);
                    oldest.is_some_and(|mail| self.senders.may_wait(mail.when))
                };
                inbox.more && (self.tab != Tab::New || waiting())
            });
        let last_row = more.then(|| {
            if shown.is_empty() {
                "Nothing here in the newest mail. Look in older mail".to_owned()
            } else {
                "Show older mail".to_owned()
            }
        });
        let waiting = self.scope().any(|(_, inbox)| !inbox.loaded);
        let trouble = self.scope().find_map(|(_, inbox)| inbox.trouble.as_ref());
        let empty = if self.searching > 0 {
            "Searching…".to_owned()
        } else if !words.is_empty() {
            if self.found.0 == words {
                format!("No mail with “{words}”.")
            } else {
                format!(
                    "No “{words}” in the mail shown so far. Press Enter to search all your mail."
                )
            }
        } else if waiting {
            "Getting your mail…".to_owned()
        } else if let Some(problem) = trouble {
            problem.text().to_owned()
        } else {
            match self.tab {
                Tab::Inbox => "Your inbox is empty.",
                Tab::Updates => "No updates. Receipts, bookings and notices land here.",
                Tab::Promotions => "No promotions. Offers and newsletters land here.",
                Tab::Social => "Nothing social. Mail from social networks lands here.",
                Tab::New if self.senders.is_on() => {
                    "Nobody new. People who write to you for the first time wait here."
                }
                Tab::New => {
                    "People who write to you for the first time can wait here until you let \
                     them in. Choose “Hold new senders” below to start."
                }
            }
            .to_owned()
        };
        if win32::window_text(self.empty) != empty {
            win32::set_text(self.empty, &empty);
            // The picture under the words comes and goes with them.
            unsafe {
                gdi::InvalidateRect(self.hwnd, &self.card, 1);
            }
        }
        let no_rows = shown.is_empty() && last_row.is_none();
        if self.view == View::List {
            show(self.list, !no_rows);
            show(self.empty, no_rows);
        }
        for (hwnd, (tab, name)) in self.tabs.iter().zip(TABS) {
            let text = match self.unread_in(tab) {
                0 => name.to_owned(),
                unread => format!("{name}, {unread} unread"),
            };
            change_text(*hwnd, &text);
            redraw(*hwnd);
        }
        if shown == self.shown && last_row == self.last_row {
            self.play_art();
            return;
        }
        let names: Vec<String> = shown
            .iter()
            .map(|(_, mail)| {
                let unread = if mail.unread { "Unread, " } else { "" };
                format!("{unread}{}, {}", mail.from, mail.subject)
            })
            .chain(last_row.clone())
            .collect();
        // Keep the same letter chosen while rows come and go around it.
        let chosen = self
            .chosen()
            .and_then(|at| self.shown.get(at))
            .and_then(|old| {
                let same =
                    |new: &(usize, Mail)| new.1.id == old.1.id && new.1.account == old.1.account;
                shown.iter().position(same)
            });
        (self.shown, self.last_row) = (shown, last_row);
        self.play_art();
        fill(self.list, &names);
        if let Some(at) = chosen {
            unsafe {
                let top = ui::SendMessageW(self.list, ui::LB_GETTOPINDEX, 0, 0);
                ui::SendMessageW(self.list, ui::LB_SETCURSEL, at, 0);
                ui::SendMessageW(self.list, ui::LB_SETTOPINDEX, top as usize, 0);
            }
        }
    }

    fn chosen(&self) -> Option<usize> {
        let at = unsafe { ui::SendMessageW(self.list, ui::LB_GETCURSEL, 0, 0) };
        usize::try_from(at).ok()
    }

    fn unread_in(&self, tab: Tab) -> usize {
        let mails = self.scope().flat_map(|(_, inbox)| &inbox.mails);
        mails
            .filter(|mail| mail.unread && self.senders.tab(mail) == Some(tab))
            .count()
    }

    /// Without the letters that wait or are kept out.
    fn unread_of(&self, inbox: &Inbox) -> usize {
        let mails = inbox.mails.iter().filter(|mail| mail.unread);
        mails
            .filter(|mail| !matches!(self.senders.tab(mail), None | Some(Tab::New)))
            .count()
    }

    // New senders

    fn save_senders(&self) -> Result<(), String> {
        mail_core::save(&self.senders, &Senders::path(&self.config_file))
    }

    fn hold_new_senders(&mut self) {
        let on = !self.senders.is_on();
        self.senders
            .turn(on.then(|| chrono::Utc::now().timestamp()));
        for inbox in &self.inboxes {
            self.senders.learn(&inbox.mails);
        }
        let saved = self.save_senders();
        self.start_over();
        self.mail_changed();
        self.say(&saved.err().unwrap_or_else(|| {
            let text = if on {
                "New senders wait here from now on"
            } else {
                "New senders go to your inbox again"
            };
            text.into()
        }));
    }

    fn decide(&mut self, let_in: bool) {
        let Some((_, mail)) = self.letter.clone() else {
            return;
        };
        self.senders.decide(&mail.address, let_in);
        let saved = self.save_senders();
        self.back();
        self.say(&saved.err().unwrap_or_else(|| {
            if let_in {
                format!("{} goes to your inbox from now on", mail.address)
            } else {
                format!(
                    "{} is kept out. Search still finds their mail",
                    mail.address
                )
            }
        }));
    }

    /// Everything that depends on the mail, after it changed.
    fn mail_changed(&mut self) {
        self.fill_folders();
        self.fill_list();
        self.layout_links();
    }

    /// The top of the list, for a new tab, folder or search.
    fn start_over(&mut self) {
        self.shown.clear();
        self.last_row = Some(String::new()); // Never equal, so the rows are filled.
        unsafe {
            ui::SendMessageW(self.list, ui::LB_RESETCONTENT, 0, 0);
        }
        self.fill_list();
    }

    fn clear_search(&mut self) {
        if !self.words().is_empty() {
            win32::set_text(self.search, "");
        }
        self.found = Default::default();
        self.searching = 0;
    }

    // Letters

    fn pick(&mut self) {
        let Some(at) = self.chosen() else { return };
        let Some((index, mail)) = self.shown.get(at).cloned() else {
            return self.older();
        };
        let Some(inbox) = self.inboxes.get(index) else {
            return;
        };
        self.letter = Some((inbox.number, mail.clone()));
        self.files.clear();
        self.opened = Letter::default();
        self.open_letter_again();
        self.show(View::Letter);
        self.say("");
    }

    /// Shows what is known, and asks the server for the rest.
    fn open_letter_again(&mut self) {
        let Some((number, mail)) = self.letter.clone() else {
            return;
        };
        let waiting = Letter {
            subject: mail.subject.clone(),
            from: mail.from.clone(),
            ..Letter::default()
        };
        self.show_letter(&mail, &waiting, "Opening…");
        self.ask(number, Ask::Open(mail.id));
    }

    fn show_letter(&mut self, mail: &Mail, letter: &Letter, note: &str) {
        let style = Style::default();
        let (bold, muted) = (
            Style {
                bold: true,
                ..style
            },
            Style {
                muted: true,
                ..style
            },
        );
        let heading = Style {
            heading: true,
            ..bold
        };
        let mut head: Vec<Span> = Vec::new();
        let mut add = |text: String, style| head.push(Span { text, style });
        let subject = match letter.subject.as_str() {
            "" => &mail.subject,
            subject => subject,
        };
        add(format!("{subject}\n"), heading);
        add(letter.from.clone(), bold);
        let when = chrono::DateTime::from_timestamp(mail.when, 0).map(|when| {
            when.with_timezone(&chrono::Local)
                .format("%-d %B %Y, %H:%M")
        });
        add(
            when.map(|when| format!("   {when}")).unwrap_or_default(),
            muted,
        );
        let to = if letter.to.is_empty() {
            &mail.account
        } else {
            &letter.to
        };
        add(format!("\nTo {to}\n"), muted);
        if !letter.attachments.is_empty() {
            let names: Vec<&str> = letter.attachments.iter().map(|a| a.name.as_str()).collect();
            add(format!("Files: {}\n", names.join(", ")), muted);
        }
        match letter.body.pictures {
            0 => {}
            1 => add("1 picture not loaded\n".into(), muted),
            count => add(format!("{count} pictures not loaded\n"), muted),
        }
        add("\n".into(), style);
        add(note.into(), muted);
        let theme = self.brushes.theme();
        self.reader
            .show(self.letter_box, &theme, &head, &letter.body);
    }

    fn letter_came(&mut self, number: u64, id: String, mut letter: Letter) {
        let Some((of, mail)) = self.letter.clone() else {
            return;
        };
        if of != number || mail.id != id {
            return;
        }
        let empty = letter.body.text().trim().is_empty();
        self.show_letter(
            &mail,
            &letter,
            if empty { "This mail has no text." } else { "" },
        );
        self.files = std::mem::take(&mut letter.attachments);
        self.opened = letter;
        let save = match self.files.len() {
            1 => "Save 1 file".to_owned(),
            count => format!("Save {count} files"),
        };
        change_text(self.save, &save);
        self.layout();
        if mail.unread {
            self.set_read(number, &mail, true);
        }
    }

    fn set_read(&mut self, number: u64, mail: &Mail, read: bool) {
        self.ask(number, Ask::SetRead(mail.id.clone(), read));
        self.mark(number, &mail.id, read);
    }

    fn mark(&mut self, number: u64, id: &str, read: bool) {
        let Some(inbox) = self.inboxes.iter_mut().find(|inbox| inbox.number == number) else {
            return;
        };
        let found = self.found.1.iter_mut();
        let found = found.filter(|mail| mail.account == inbox.account.email);
        for mail in inbox.mails.iter_mut().chain(found) {
            if mail.id == id {
                mail.unread = !read;
            }
        }
        self.mail_changed();
    }

    fn save_files(&self) {
        let Some(folder) = downloads() else {
            return self.say("Windows did not say where your Downloads folder is");
        };
        let mut saved = 0;
        for file in &self.files {
            match letter::save(file, &folder) {
                Ok(_) => saved += 1,
                Err(error) => return self.say(&error),
            }
        }
        self.say(&match saved {
            1 => format!("{} is in your Downloads folder", self.files[0].name),
            count => format!("{count} files are in your Downloads folder"),
        });
    }

    fn open_link(&self, words: &str, address: &str) {
        if misleading(words, address) {
            let question = format!(
                "This link says {}\nbut opens {}\n\nOpen it anyway?",
                clip(words, 200),
                clip(address, 200)
            );
            if !sure(self.hwnd, &question, ui::MB_ICONWARNING) {
                return;
            }
        }
        self.open(address);
    }

    /// Only for addresses that start with http, https or mailto.
    fn open(&self, address: &str) {
        let address = win32::wide(address);
        let verb = win32::wide("open");
        let done = unsafe {
            ShellExecuteW(
                self.hwnd,
                verb.as_ptr(),
                address.as_ptr(),
                null(),
                null(),
                ui::SW_SHOWNORMAL,
            )
        };
        if done as isize <= 32 {
            self.say("Windows could not open that page");
        }
    }

    /// Says why no mail comes by itself, and looks once when that ends.
    fn rest_changed(&mut self) {
        if self.quiet == rests() {
            return;
        }
        self.quiet = !self.quiet;
        if self.inboxes.is_empty() {
            return;
        }
        self.say_state();
        if self.quiet {
            return;
        }
        // Trying a refused password again and again locks accounts.
        for inbox in self.inboxes.iter().filter(|inbox| !inbox.refused()) {
            let _ = inbox.asks.send(Ask::Newest);
            self.say("Looking for new mail…");
        }
    }

    // Asking and hearing back

    fn ask(&self, number: u64, ask: Ask) {
        if let Some(inbox) = self.inboxes.iter().find(|inbox| inbox.number == number) {
            // Fails only if the thread is gone, and it never ends by itself.
            let _ = inbox.asks.send(ask);
        }
    }

    fn look_again(&self) {
        for (_, inbox) in self.scope() {
            let _ = inbox.asks.send(Ask::Newest);
        }
        self.say("Looking for new mail…");
    }

    fn older(&self) {
        for (_, inbox) in self.scope().filter(|(_, inbox)| inbox.more) {
            if let Some(oldest) = oldest(&inbox.mails) {
                let _ = inbox.asks.send(Ask::Older(oldest.id.clone()));
            }
        }
        self.say("Getting older mail…");
    }

    fn search_servers(&mut self) {
        let words = self.words();
        if words.is_empty() {
            return;
        }
        self.found = (words.clone(), Vec::new());
        let asked = self.scope().map(|(_, inbox)| {
            let _ = inbox.asks.send(Ask::Search(words.clone()));
        });
        self.searching = asked.count();
        self.say("Searching all your mail…");
        self.fill_list();
    }

    fn hear(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::News(number, news) => self.news(number, news),
                Event::Tried(attempt, account, password, outcome) if attempt == self.attempt => {
                    self.tried(account, &password, outcome);
                }
                Event::Tried(..) => {}
            }
        }
    }

    fn news(&mut self, number: u64, news: News) {
        let Some(inbox) = self.inboxes.iter_mut().find(|inbox| inbox.number == number) else {
            return; // It was removed.
        };
        match news {
            News::Newest(fresh) => {
                let full = fresh.len() >= PAGE;
                let kept = refresh(&mut inbox.mails, fresh);
                // Older pages stay, and so does what is known about their end.
                if !kept || !full {
                    inbox.more = full;
                }
                inbox.loaded = true;
                inbox.trouble = None;
                let learned = self.senders.learn(&inbox.mails);
                self.mail_changed();
                if self.view == View::List && self.searching == 0 {
                    self.say_state();
                }
                self.keep_learned(learned);
            }
            News::Older(older) => {
                inbox.more = older.len() >= PAGE;
                for mail in older {
                    if inbox.mails.iter().all(|old| old.id != mail.id) {
                        inbox.mails.push(mail);
                    }
                }
                newest_first(&mut inbox.mails);
                let learned = self.senders.learn(&inbox.mails);
                self.mail_changed();
                self.say_state();
                self.keep_learned(learned);
            }
            News::Found(words, mails) => {
                if words == self.found.0 {
                    self.found.1.extend(mails);
                    self.search_ended();
                }
            }
            News::Letter(id, letter) => self.letter_came(number, id, letter),
            News::Read(..) => {}
            News::Sent(note) => {
                inbox.trouble = None;
                self.mail_changed();
                self.sent(number, note);
            }
            News::Trouble(ask, problem) => {
                let email = inbox.account.email.clone();
                if matches!(ask, Ask::Newest) || matches!(problem, Problem::Refused(_)) {
                    inbox.loaded = true;
                    inbox.trouble = Some(problem.clone());
                }
                if let Ask::SetRead(id, read) = &ask {
                    self.mark(number, id, !read); // It did not happen.
                }
                let open = self.letter.clone().filter(|(of, _)| *of == number);
                if let (Ask::Open(id), Some((_, mail))) = (&ask, open) {
                    if mail.id == *id {
                        let empty = Letter {
                            from: mail.from.clone(),
                            ..Letter::default()
                        };
                        self.show_letter(&mail, &empty, problem.text());
                    }
                }
                if matches!(ask, Ask::Send(_)) {
                    self.not_sent(number, problem.text());
                }
                self.mail_changed();
                if matches!(&ask, Ask::Search(words) if *words == self.found.0) {
                    self.search_ended();
                }
                self.say(&format!("{email}: {}", problem.text()));
            }
        }
    }

    fn keep_learned(&self, learned: bool) {
        if learned {
            if let Err(error) = self.save_senders() {
                self.say(&error);
            }
        }
    }

    fn search_ended(&mut self) {
        self.searching = self.searching.saturating_sub(1);
        self.fill_list();
        if self.searching == 0 {
            self.say_state();
        }
    }

    /// What the bottom line says when nothing special happens.
    fn say_state(&self) {
        let trouble = self
            .scope()
            .find_map(|(_, inbox)| Some((&inbox.account.email, inbox.trouble.as_ref()?)));
        if let Some((email, problem)) = trouble {
            return self.say(&format!("{email}: {}", problem.text()));
        }
        if self.scope().any(|(_, inbox)| !inbox.loaded) {
            return self.say("Getting your mail…");
        }
        if self.quiet {
            let mode = if is_minimal() { "Minimal" } else { "Game" };
            return self.say(&format!(
                "{mode} mode is on. Refresh still looks for new mail"
            ));
        }
        self.say(
            &chrono::Local::now()
                .format("Up to date at %H:%M")
                .to_string(),
        );
    }

    // Adding an account

    fn fill_steps(&mut self) {
        let account = self.adding.clone();
        let (Some(account), View::Password) = (account, self.view) else {
            change_text(self.title, "Add a mail account");
            let works = if outlook::APP.is_empty() {
                "Gmail, Yahoo, iCloud and most other mail work. Outlook and Hotmail come later."
            } else {
                "Gmail, Yahoo, Outlook, Hotmail, iCloud and most other mail work."
            };
            change_text(self.intro, works);
            change_text(self.go, "Next");
            return;
        };
        let provider = account.provider;
        change_text(self.title, &format!("Connect {}", account.email));
        change_text(
            self.go,
            if provider == Provider::Outlook {
                if self.connecting {
                    "Waiting for Microsoft…"
                } else {
                    "Sign in with Microsoft"
                }
            } else if self.connecting {
                "Connecting…"
            } else {
                "Connect"
            },
        );
        if provider == Provider::Outlook {
            change_text(
                self.intro,
                "Microsoft's page opens in your browser. You type your password there, \
                 and this app never sees it.",
            );
        } else if let Some(steps) = steps(provider) {
            let intro = format!(
                "{} gives this app its own password, so your real one stays private.",
                match provider {
                    Provider::Gmail => "Google",
                    Provider::ICloud => "Apple",
                    _ => provider.name(),
                }
            );
            change_text(self.intro, &intro);
            for (hwnd, step) in self.steps.iter().zip(steps.steps) {
                change_text(*hwnd, step);
            }
            change_text(self.page, steps.page);
            change_text(self.second_page, steps.second.map_or("", |second| second.0));
            change_text(self.note, steps.note);
            change_text(self.password_label, "App password");
        } else {
            change_text(
                self.intro,
                "Type the password of this mail account. Some companies want an app password \
                 instead, made on their website.",
            );
            change_text(self.password_label, "Password");
        }
    }

    fn go(&mut self) {
        match self.view {
            View::Email => self.email_typed(),
            View::Password if !self.connecting => self.connect(),
            _ => {}
        }
    }

    fn email_typed(&mut self) {
        let email = win32::window_text(self.email).trim().to_owned();
        let known = |inbox: &Inbox| inbox.account.email.eq_ignore_ascii_case(&email);
        let problem = match Provider::of(&email) {
            None => "Type a full address, like name@gmail.com",
            Some(Provider::Outlook) if outlook::APP.is_empty() => {
                "Outlook and Hotmail are not switched on in this copy of Mail yet."
            }
            Some(_) if self.inboxes.iter().any(known) => "This account is already here.",
            Some(provider) => {
                let server = provider.server(&email);
                self.ask_password(Account {
                    email,
                    provider,
                    server,
                    smtp: String::new(),
                    icon: None,
                });
                return;
            }
        };
        change_text(self.problem, problem);
        win32::focus(self.email);
    }

    fn ask_password(&mut self, account: Account) {
        win32::set_text(self.server, &account.server);
        win32::set_text(self.smtp, &account.outgoing());
        self.adding = Some(account);
        self.show(View::Password);
    }

    fn sign_in_again(&mut self) {
        let mut refused = self.scope().filter(|(_, inbox)| inbox.refused());
        if let Some(account) = refused.next().map(|(_, inbox)| inbox.account.clone()) {
            drop(refused);
            self.ask_password(account);
        }
    }

    fn connect(&mut self) {
        let Some(mut account) = self.adding.clone() else {
            return;
        };
        if account.provider == Provider::Outlook {
            return self.connect_microsoft(account);
        }
        let mut password = win32::window_text(self.password);
        if account.provider != Provider::Other {
            // They are shown in groups of four, with spaces that do not count.
            password.retain(|c| !c.is_whitespace());
        }
        if password.is_empty() {
            change_text(self.problem, "Paste the password first.");
            return win32::focus(self.password);
        }
        if account.provider == Provider::Other {
            account.server = win32::window_text(self.server).trim().to_owned();
            if account.server.is_empty() {
                change_text(
                    self.problem,
                    "Type the name of the mail server, like imap.example.com",
                );
                return win32::focus(self.server);
            }
            account.smtp = win32::window_text(self.smtp).trim().to_owned();
        }
        self.attempt += 1;
        self.connecting = true;
        change_text(self.problem, "");
        change_text(self.go, "Connecting…");
        redraw(self.go);
        let (tell, window, attempt) = (self.tell.clone(), self.hwnd as isize, self.attempt);
        std::thread::spawn(move || {
            let work = std::panic::AssertUnwindSafe(|| {
                mail_core::connect(&account, &password, |_| Ok(())).map(drop)
            });
            let outcome = std::panic::catch_unwind(work).unwrap_or_else(|_| {
                Err(Problem::Failed(
                    "The mail server gave a strange answer".into(),
                ))
            });
            send(
                &tell,
                window,
                Event::Tried(attempt, account, password, outcome),
            );
        });
    }

    fn tried(&mut self, account: Account, password: &str, outcome: Outcome<()>) {
        self.connecting = false;
        let outcome = outcome
            .map_err(|problem| problem.text().to_owned())
            .and_then(|()| secrets::save(&account.email, password));
        if let Err(error) = outcome {
            change_text(self.problem, &error);
            self.fill_steps();
            redraw(self.go);
            if self.microsoft() {
                return win32::focus(self.go);
            }
            select_all(self.password); // The next paste replaces the wrong one.
            return win32::focus(self.password);
        }
        let old = self
            .inboxes
            .iter()
            .position(|inbox| inbox.account.email == account.email);
        self.start(account);
        let mut at = self.inboxes.len() - 1;
        if let Some(old) = old {
            self.inboxes.swap_remove(old); // The new one takes its place.
            at = old;
        }
        let saved = self.save_config();
        self.folder = at + 1;
        self.tab = Tab::Inbox;
        self.clear_search();
        win32::set_text(self.email, "");
        self.show(View::List);
        match saved {
            Ok(()) => self.say("Getting your mail…"),
            Err(error) => self.say(&error),
        }
    }

    // Commands

    fn command(&mut self, id: i32, code: u32) {
        let focus = unsafe { GetFocus() };
        match id {
            ui::IDOK => self.enter(focus),
            ui::IDCANCEL => self.escape(),
            IDC_ADD => self.show(View::Email),
            IDC_WRITE => self.write_letter(),
            IDC_REPLY => self.answer(false),
            IDC_REPLY_ALL => self.answer(true),
            IDC_SEND => self.send_letter(),
            IDC_ATTACH => self.attach_files(),
            IDC_DROP_FILES => {
                self.sending_files.clear();
                self.files_changed();
                win32::focus(self.attach);
            }
            IDC_DISCARD => self.discard_letter(),
            IDC_FROM => self.choose_sender(),
            IDC_FOLDERS if code == ui::LBN_SELCHANGE => {
                let at = unsafe { ui::SendMessageW(self.folders, ui::LB_GETCURSEL, 0, 0) };
                self.folder = at.max(0) as usize;
                self.clear_search();
                self.start_over();
                self.show(View::List);
                win32::focus(self.folders);
                self.say_state();
            }
            IDC_SEARCH if code == ui::EN_CHANGE => {
                if self.view != View::List && !self.words().is_empty() {
                    self.show(View::List);
                    win32::focus(self.search);
                }
                self.searching = 0;
                self.start_over();
            }
            IDC_REFRESH => self.look_again(),
            IDC_REMOVE => self.remove_account(),
            IDC_ICON => self.change_icon(),
            IDC_SIGN_IN => self.sign_in_again(),
            IDC_BACK => self.back(),
            IDC_UNREAD => {
                if let Some((number, mail)) = self.letter.clone() {
                    self.set_read(number, &mail, false);
                }
                self.back();
            }
            IDC_HOLD => self.hold_new_senders(),
            IDC_LET_IN => self.decide(true),
            IDC_KEEP_OUT => self.decide(false),
            IDC_SAVE => self.save_files(),
            IDC_PAGE | IDC_SECOND_PAGE => {
                let account = self.adding.as_ref();
                let steps = account.and_then(|account| steps(account.provider));
                if let Some(steps) = steps {
                    match steps.second {
                        Some((_, address)) if id == IDC_SECOND_PAGE => self.open(address),
                        _ => self.open(steps.address),
                    }
                }
            }
            IDC_GO => self.go(),
            IDC_CANCEL => self.escape(),
            _ => {
                let tab = usize::try_from(id - IDC_TAB).ok();
                if let Some((tab, _)) = tab.and_then(|tab| TABS.get(tab)) {
                    self.tab = *tab;
                    self.clear_search();
                    self.start_over();
                    self.layout_links();
                }
            }
        }
        if [ui::EN_SETFOCUS, ui::EN_KILLFOCUS].contains(&code) {
            let fields = self.fields.iter().map(|(_, rect)| rect);
            for rect in fields.chain([&self.search_field]) {
                unsafe {
                    gdi::InvalidateRect(self.hwnd, rect, 1);
                }
            }
        }
    }

    fn back(&mut self) {
        let top = unsafe { ui::SendMessageW(self.list, ui::LB_GETTOPINDEX, 0, 0) };
        self.show(View::List);
        unsafe {
            ui::SendMessageW(self.list, ui::LB_SETTOPINDEX, top as usize, 0);
        }
        self.say_state();
    }

    fn enter(&mut self, focus: HWND) {
        if focus == self.search {
            self.search_servers();
        } else if focus == self.list {
            self.pick();
        } else if focus == self.folders {
            win32::focus(self.list);
        } else if focus == self.letter_box {
            let link = self.reader.link_at_caret(focus);
            if let Some((words, address)) = link.map(|(a, b)| (a.to_owned(), b.to_owned())) {
                self.open_link(&words, &address);
            }
        } else if [self.email, self.password, self.server, self.smtp].contains(&focus) {
            self.go();
        } else if focus == self.to {
            win32::focus(self.cc);
        } else if focus == self.cc {
            win32::focus(self.subject);
        } else if focus == self.subject {
            win32::focus(self.body);
        } else if unsafe { ui::GetParent(focus) } == self.hwnd {
            // A button: Enter does what Space does.
            unsafe {
                ui::PostMessageW(focus, ui::BM_CLICK, 0, 0);
            }
        }
    }

    fn escape(&mut self) {
        match self.view {
            View::Letter | View::Write => self.back(),
            View::List => {
                self.clear_search();
                self.start_over();
                self.say_state();
            }
            // Without an account there is nothing to go back to.
            View::Password if self.inboxes.is_empty() => self.show(View::Email),
            View::Email if self.inboxes.is_empty() => {}
            View::Email | View::Password => {
                self.show(View::List);
                self.say_state();
            }
        }
    }

    // Writing

    fn microsoft(&self) -> bool {
        let adding = self.adding.as_ref();
        adding.is_some_and(|account| account.provider == Provider::Outlook)
    }

    /// Opens Microsoft's page and waits for what the browser brings back.
    fn connect_microsoft(&mut self, account: Account) {
        let door = match outlook::Door::open(&account.email) {
            Ok(door) => door,
            Err(problem) => return change_text(self.problem, problem.text()),
        };
        self.attempt += 1;
        self.connecting = true;
        self.stop = Arc::default();
        change_text(self.problem, "");
        self.fill_steps();
        redraw(self.go);
        self.open(&door.page);
        let (tell, window, attempt) = (self.tell.clone(), self.hwnd as isize, self.attempt);
        let stop = self.stop.clone();
        let known = self
            .inboxes
            .iter()
            .any(|inbox| inbox.account.email == account.email);
        std::thread::spawn(move || {
            let mut account = account;
            let mut token = String::new();
            let outcome = door.wait(&stop).and_then(|pass| {
                let same = pass.email.eq_ignore_ascii_case(&account.email);
                if known && !same {
                    return Err(Problem::Failed(format!(
                        "You signed in as {}. Choose {} on Microsoft's page.",
                        pass.email, account.email
                    )));
                }
                if !same {
                    account.email = pass.email;
                }
                token = pass.token;
                Ok(())
            });
            send(
                &tell,
                window,
                Event::Tried(attempt, account, token, outcome),
            );
        });
    }

    /// What is written so far. The files are not in it.
    fn written(&self) -> Outgoing {
        let text = win32::window_text;
        Outgoing {
            from: self.sender.clone(),
            to: text(self.to),
            cc: text(self.cc),
            subject: text(self.subject),
            body: text(self.body),
            files: Vec::new(),
            thread: self.thread.clone(),
        }
    }

    fn all_text(&self) -> String {
        let letter = self.written();
        [letter.to, letter.cc, letter.subject, letter.body].join("\0")
    }

    fn unfinished(&self) -> bool {
        self.sending.is_some() || !self.sending_files.is_empty() || self.all_text() != self.began
    }

    /// Goes on with the unfinished letter, or starts one.
    fn write_letter(&mut self) {
        if !self.unfinished() {
            let chosen = self.folder.saturating_sub(1);
            let inbox = self.inboxes.get(chosen);
            let from = inbox.map(|inbox| inbox.account.email.clone());
            self.begin(Outgoing {
                from: from.unwrap_or_default(),
                ..Outgoing::default()
            });
        }
        self.show(View::Write);
        self.say("");
    }

    fn answer(&mut self, all: bool) {
        let Some((number, mail)) = self.letter.clone() else {
            return;
        };
        if self.opened.reply_to.is_empty() {
            return self.say("This letter does not say who sent it");
        }
        let Some(inbox) = self.inboxes.iter().find(|inbox| inbox.number == number) else {
            return;
        };
        let email = inbox.account.email.clone();
        if !self.may_discard() {
            return;
        }
        let when = chrono::DateTime::from_timestamp(mail.when, 0).map(|when| {
            let when = when.with_timezone(&chrono::Local);
            when.format("%-d %B %Y at %H:%M").to_string()
        });
        let when = when.unwrap_or_default();
        self.begin(Outgoing::reply(&email, &self.opened, &when, all));
        self.show(View::Write);
        self.say("");
    }

    fn begin(&mut self, letter: Outgoing) {
        win32::set_text(self.to, &letter.to);
        win32::set_text(self.cc, &letter.cc);
        win32::set_text(self.subject, &letter.subject);
        win32::set_text(self.body, &letter.body.replace('\n', "\r\n"));
        (self.sender, self.thread) = (letter.from, letter.thread);
        self.sending_files.clear();
        self.unsent = false;
        change_text(self.not_sent, "");
        self.began = self.all_text();
    }

    /// True when there is nothing to lose, or the user does not mind.
    fn may_discard(&self) -> bool {
        if self.sending.is_some() {
            self.say("A letter is still being sent. Wait a moment.");
            return false;
        }
        let question = "Throw away the letter that you were writing?";
        !self.unfinished() || sure(self.hwnd, question, ui::MB_ICONQUESTION)
    }

    fn discard_letter(&mut self) {
        if self.may_discard() {
            self.begin(Outgoing::default());
            self.back();
        }
    }

    fn may_close(&self) -> bool {
        let question = if self.sending.is_some() {
            "A letter is still being sent. Close Mail anyway?"
        } else {
            "The letter that you were writing is not sent and will be lost. Close Mail anyway?"
        };
        !self.unfinished() || sure(self.hwnd, question, ui::MB_ICONWARNING)
    }

    fn choose_sender(&mut self) {
        let emails = self
            .inboxes
            .iter()
            .map(|inbox| inbox.account.email.as_str());
        let emails: Vec<&str> = emails.collect();
        let chosen = match menu(self.hwnd, self.from, &emails).checked_sub(1) {
            Some(at) => emails.get(at).map(|email| (*email).to_owned()),
            None => None,
        };
        if let Some(email) = chosen {
            self.sender = email;
            self.fill_write();
        }
    }

    fn attach_files(&mut self) {
        let picked = pick_files(self.hwnd, "Attach files", "All files\0*.*\0", true);
        if !picked.is_empty() {
            change_text(self.not_sent, "");
        }
        for path in picked {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let size = std::fs::metadata(&path).map_or(0, |file| file.len());
            let sum = self.weight() as u64 + size;
            let most = self.most();
            if sum > most as u64 * 1_000_000 {
                self.trouble_sending(&format!(
                    "{name} is too large. The files of one letter can be {most} MB together."
                ));
                break;
            }
            match std::fs::read(&path) {
                Ok(bytes) => self.sending_files.push(Attachment {
                    name: letter::file_name(&name),
                    bytes,
                }),
                Err(error) => {
                    self.trouble_sending(&format!("Could not read {name}: {error}"));
                    break;
                }
            }
        }
        self.files_changed();
    }

    fn weight(&self) -> usize {
        self.sending_files.iter().map(|file| file.bytes.len()).sum()
    }

    fn most(&self) -> usize {
        let mut accounts = self.inboxes.iter().map(|inbox| &inbox.account);
        let account = accounts.find(|account| account.email == self.sender);
        account.map_or(0, Account::most)
    }

    fn files_changed(&mut self) {
        self.fill_write();
        self.layout();
    }

    /// The parts of the writing page that are not typed.
    fn fill_write(&self) {
        let writing = if self.sending.is_some() {
            "Sending…"
        } else if self.unsent {
            "Check letter"
        } else if self.view != View::Write && self.unfinished() {
            "Continue letter"
        } else {
            "Write"
        };
        change_text(self.write, writing);
        redraw(self.write);
        let busy = self.sending.is_some();
        change_text(self.send, if busy { "Sending…" } else { "Send" });
        let locked = [
            self.send,
            self.attach,
            self.discard,
            self.from,
            self.drop_files,
        ];
        let fields = [self.to, self.cc, self.subject];
        unsafe {
            for part in locked.into_iter().chain(fields) {
                EnableWindow(part, i32::from(!busy));
            }
            ui::SendMessageW(self.body, EM_SETREADONLY, usize::from(busy), 0);
        }
        change_text(self.from, &self.sender);
        redraw(self.from);
        let names: Vec<&str> = self
            .sending_files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        let weight = (self.weight() as f64 / 1e6).max(0.1);
        change_text(
            self.attached,
            &format!("{} ({weight:.1} MB)", names.join(", ")),
        );
    }

    fn send_letter(&mut self) {
        let mut letter = self.written();
        let problem = match (people(&letter.to), people(&letter.cc)) {
            (Err(error), _) => Some((error, self.to)),
            (_, Err(error)) => Some((error, self.cc)),
            (Ok(to), Ok(_)) if to.is_empty() => {
                Some(("Who is it for? Type an address.".into(), self.to))
            }
            _ => None,
        };
        if let Some((problem, field)) = problem {
            self.trouble_sending(&problem);
            return win32::focus(field);
        }
        let most = self.most();
        if self.weight() > most * 1_000_000 {
            return self.trouble_sending(&format!(
                "The files are too large for this account. They can be {most} MB together."
            ));
        }
        let question = "Send it without a subject?";
        if letter.subject.trim().is_empty() && !sure(self.hwnd, question, ui::MB_ICONQUESTION) {
            return win32::focus(self.subject);
        }
        let inbox = self
            .inboxes
            .iter()
            .find(|inbox| inbox.account.email == self.sender);
        let Some(number) = inbox.map(|inbox| inbox.number) else {
            return self.trouble_sending("This account is gone. Choose another one after From.");
        };
        letter.files = self.sending_files.clone();
        self.trouble_sending("");
        self.sending = Some(number);
        self.unsent = false;
        self.ask(number, Ask::Send(Box::new(letter)));
        self.fill_write();
        self.say("Sending…");
        win32::focus(self.folders); // The fields are locked now.
    }

    fn sent(&mut self, number: u64, note: Option<String>) {
        if self.sending != Some(number) {
            return;
        }
        self.sending = None;
        let to = win32::window_text(self.to);
        if self.senders.is_on() {
            // Their answer does not have to wait.
            let written = self.written();
            for typed in [&written.to, &written.cc] {
                for person in people(typed).unwrap_or_default() {
                    let address = person.email.to_string().to_lowercase();
                    self.senders.decide(&address, true);
                }
            }
            self.keep_learned(true);
        }
        self.begin(Outgoing::default());
        if self.view == View::Write {
            self.show(View::List);
        }
        self.fill_write();
        self.say(&note.unwrap_or(format!("Sent to {}", clip(&to, 200))));
    }

    fn not_sent(&mut self, number: u64, why: &str) {
        if self.sending == Some(number) {
            self.sending = None;
            self.unsent = true;
            self.fill_write();
            self.trouble_sending(why);
        }
    }

    /// Says it on the page itself, in the place that it needs.
    fn trouble_sending(&mut self, text: &str) {
        change_text(self.not_sent, text);
        self.layout();
    }

    // Layout and painting

    fn layout(&mut self) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        if client.right == 0 {
            return; // Minimised.
        }
        let paint = self.painter();
        let px = |value| paint.px(value);
        let (edge, gap, bar) = (px(16), px(8), px(40));
        let has_mail = !self.inboxes.is_empty();
        let adding = matches!(self.view, View::Email | View::Password);

        let left = edge + px(RAIL) + edge;
        let right = client.right - edge;
        let mut card = RECT {
            left: if has_mail { left } else { edge },
            top: if has_mail { edge + bar + px(12) } else { edge },
            right,
            bottom: client.bottom - edge - px(24),
        };
        let wide = (right - left - bar - gap).min(px(560));
        let search = RECT {
            left,
            top: edge,
            right: left + wide,
            bottom: edge + bar,
        };
        let line = px(24);
        let at = (edge + (bar - line) / 2, px(44));
        let mut fields = Vec::new();
        let mut numbers = Vec::new();

        place(self.write, edge, edge, px(RAIL), bar);
        place(
            self.folders,
            edge,
            card.top,
            px(RAIL),
            card.bottom - card.top - bar - gap,
        );
        place(self.add, edge, card.bottom - bar, px(RAIL), bar);
        place(
            self.search,
            left + at.1,
            at.0 + px(2),
            wide - at.1 - px(16),
            line - px(2),
        );
        place(self.refresh, search.right + gap, edge, bar, bar);
        let parts = [
            self.write,
            self.add,
            self.folders,
            self.search,
            self.refresh,
        ];
        for part in parts {
            show(part, has_mail);
        }

        // The list
        let listing = self.view == View::List;
        let tab_height = px(52);
        let mut x = card.left + px(8);
        for tab in &self.tabs {
            let width = ((card.right - card.left - px(16)) / TABS.len() as i32).min(px(190));
            place(*tab, x, card.top + px(4), width, tab_height);
            show(*tab, listing);
            x += width;
        }
        let top = card.top + tab_height + px(12);
        let inside = card.right - card.left - px(16);
        let height = card.bottom - top - px(12);
        place(self.list, card.left + px(8), top, inside, height);
        place(
            self.empty,
            card.left + px(32),
            top + px(24),
            inside - px(48),
            px(48),
        );
        let no_rows = self.shown.is_empty() && self.last_row.is_none();
        show(self.list, listing && !no_rows);
        show(self.empty, listing && no_rows);

        // The letter
        let reading = self.view == View::Letter;
        let button = px(36);
        let mut x = card.left + px(16);
        let came = !self.opened.reply_to.is_empty();
        let many = came && self.opened.others.len() + self.opened.reply_to.len() > 2;
        let open = self.letter.as_ref();
        let tab = open.map_or(Some(Tab::Inbox), |(_, mail)| self.senders.tab(mail));
        let stranger = matches!(tab, None | Some(Tab::New));
        for (hwnd, width, useful) in [
            (self.back, 84, true),
            (self.reply, 76, came),
            (self.reply_all, 92, many && !stranger),
            (self.unread, 116, !stranger),
            (self.let_in, 84, stranger),
            (self.keep_out, 96, self.senders.is_on() && tab.is_some()),
            (self.save, 108, !self.files.is_empty()),
        ] {
            show(hwnd, reading && useful);
            if useful {
                place(hwnd, x, card.top + px(14), px(width), button);
                x += px(width) + gap;
            }
        }
        let top = card.top + px(14) + button + px(12);
        let width = card.right - card.left - px(12);
        place(
            self.letter_box,
            card.left + px(6),
            top,
            width,
            card.bottom - top - px(14),
        );
        let margin = px(22);
        let spare = (width - margin - px(LINE)).max(margin);
        unsafe {
            let words = RECT {
                left: margin,
                top: 0,
                right: width - spare,
                bottom: card.bottom - top - px(14),
            };
            ui::SendMessageW(self.letter_box, EM_SETRECT, 0, &raw const words as isize);
        }
        show(self.letter_box, reading);

        // Writing
        let writing = self.view == View::Write;
        let (mut x, top) = (card.left + px(16), card.top + px(14));
        for (hwnd, width) in [(self.send, 104), (self.attach, 116), (self.discard, 92)] {
            place(hwnd, x, top, px(width), button);
            show(hwnd, writing);
            x += px(width) + gap;
        }
        let (x, right_edge) = (card.left + px(16), card.right - px(16));
        let mut y = top + button + px(12);
        let start = x + px(68);
        for (name, hwnd) in self
            .names
            .into_iter()
            .zip([self.from, self.to, self.cc, self.subject])
        {
            place(name, x + px(4), y, start - x - px(4), button);
            let rect = RECT {
                left: start,
                top: y,
                right: right_edge,
                bottom: y + button,
            };
            if hwnd == self.from {
                place(hwnd, start, y, (right_edge - start).min(px(320)), button);
            } else {
                place(
                    hwnd,
                    start + px(14),
                    y + px(8),
                    right_edge - start - px(28),
                    px(22),
                );
                if writing {
                    fields.push((hwnd, rect));
                }
            }
            show(name, writing);
            show(hwnd, writing);
            y += button + px(6);
        }
        let mut bottom = card.bottom - px(14);
        let trouble = writing && !win32::window_text(self.not_sent).is_empty();
        if trouble {
            bottom -= px(40);
            place(
                self.not_sent,
                x + px(4),
                bottom,
                right_edge - x - px(8),
                px(40),
            );
            bottom -= px(6);
        }
        let files = writing && !self.sending_files.is_empty();
        if files {
            bottom -= px(28);
            let width = right_edge - x - px(4) - px(120);
            place(self.attached, x + px(4), bottom, width, px(28));
            place(
                self.drop_files,
                right_edge - px(112),
                bottom,
                px(112),
                px(28),
            );
            bottom -= px(6);
        }
        show(self.not_sent, trouble);
        show(self.attached, files);
        show(self.drop_files, files);
        let rect = RECT {
            left: x,
            top: y,
            right: right_edge,
            bottom,
        };
        let height = bottom - y - px(16);
        place(
            self.body,
            x + px(12),
            y + px(8),
            right_edge - x - px(16),
            height,
        );
        show(self.body, writing);
        if writing {
            fields.push((self.body, rect));
        }

        // Adding an account, on a card that is only as large as it needs to be.
        if adding {
            let width = px(624).min(card.right - card.left);
            if !has_mail {
                card.left += (card.right - card.left - width) / 2;
                card.top += px(40);
            }
            card.right = card.left + width;
        }
        let email_page = self.view == View::Email;
        let password_page = self.view == View::Password;
        let provider = self.adding.as_ref().map(|account| account.provider);
        let guided = password_page && provider.is_some_and(|provider| steps(provider).is_some());
        let second = guided && !win32::window_text(self.second_page).is_empty();
        let x = card.left + px(32);
        let width = (card.right - x - px(32)).min(px(560));
        let mut y = card.top + px(24);
        place(self.title, x, y, width, px(36));
        y += px(36) + px(4);
        let microsoft = password_page && self.microsoft();
        let tall = if password_page && !guided {
            px(44)
        } else {
            px(24)
        };
        place(self.intro, x, y, width, tall);
        y += tall + px(16);
        if guided {
            let size = px(28);
            for step in &self.steps {
                numbers.push(RECT {
                    left: x,
                    top: y,
                    right: x + size,
                    bottom: y + size,
                });
                place(*step, x + size + px(12), y, width - size - px(12), size);
                y += size + gap;
            }
            y += px(4);
            place(self.page, x, y, px(176), button);
            place(self.second_page, x + px(176) + gap, y, px(224), button);
            y += button + gap;
            place(self.note, x, y, width, px(22));
            y += px(22) + px(12);
        }
        let other = password_page && !guided && !microsoft;
        let half = (width - px(12)) / 2;
        // The two servers stand side by side, so that all fits a small window.
        for (label, edit, visible, at, wide, last) in [
            (self.email_label, self.email, email_page, 0, px(400), true),
            (
                self.password_label,
                self.password,
                password_page && !microsoft,
                0,
                px(400),
                true,
            ),
            (self.server_label, self.server, other, 0, half, false),
            (self.smtp_label, self.smtp, other, half + px(12), half, true),
        ] {
            show(label, visible);
            show(edit, visible);
            if !visible {
                continue;
            }
            let (x, wide) = (x + at, wide.min(width));
            place(label, x, y, wide, px(24));
            let rect = RECT {
                left: x,
                top: y + px(28),
                right: x + wide,
                bottom: y + px(28) + bar,
            };
            place(edit, x + px(14), rect.top + px(10), wide - px(28), px(22));
            fields.push((edit, rect));
            if last {
                y = rect.bottom + px(12);
            }
        }
        let go = if microsoft { px(196) } else { px(124) };
        place(self.go, x, y, go, button);
        place(self.cancel, x + go + gap, y, px(92), button);
        y += button + px(12);
        place(self.problem, x, y, width, px(44));
        if adding {
            card.bottom = card.bottom.min(y + px(44) + px(12));
        }
        for part in [self.title, self.intro, self.go, self.problem] {
            show(part, adding);
        }
        show(self.cancel, adding && (has_mail || password_page));
        for part in self.steps.iter().chain([&self.page, &self.note]) {
            show(*part, guided);
        }
        show(self.second_page, second);
        change_text(self.cancel, if has_mail { "Cancel" } else { "Back" });

        self.card = card;
        self.search_field = if has_mail { search } else { RECT::default() };
        self.fields = fields;
        self.numbers = numbers;
        self.layout_links();
        win32::invalidate_tree(self.hwnd);
    }

    /// The bottom line: what is going on, and quiet links for an account.
    fn layout_links(&self) {
        let paint = self.painter();
        let px = |value| paint.px(value);
        let listing = self.view == View::List;
        let new = listing && self.tab == Tab::New;
        let account = listing && !new && self.folder > 0;
        let hold = if self.senders.is_on() {
            "Stop holding them"
        } else {
            "Hold new senders"
        };
        change_text(self.hold, hold);
        let refused = listing && self.scope().any(|(_, inbox)| inbox.refused());
        let (top, line) = (self.card.bottom + px(8), px(24));
        let mut right = self.card.right;
        for (hwnd, width, visible) in [
            (self.remove, 124, account),
            (self.icon, 104, account),
            (self.hold, 136, new && !self.inboxes.is_empty()),
            (self.sign_in, 104, refused),
        ] {
            show(hwnd, visible);
            if visible {
                right -= px(width);
                place(hwnd, right, top, px(width), line);
                right -= px(8);
            }
        }
        let left = self.card.left + px(8);
        place(self.status, left, top, right - left, line);
        show(self.status, true);
    }

    /// Where the envelope goes: under the tabs and the words that say why the
    /// list is empty. `None` when there is mail or a problem.
    fn art_area(&self) -> Option<design_tokens::ui::Rect> {
        let empty = self.shown.is_empty() && self.last_row.is_none();
        let trouble = self.scope().any(|(_, inbox)| inbox.trouble.is_some());
        let paint = self.painter();
        (self.view == View::List && empty && !trouble).then(|| design_tokens::ui::Rect {
            left: self.card.left,
            top: self.card.top + paint.px(152),
            right: self.card.right,
            bottom: self.card.bottom - paint.px(16),
        })
    }

    fn play_art(&mut self) {
        if self.art_area().is_some() {
            self.art.play(self.hwnd);
        }
    }

    fn draw_background(&self, hdc: gdi::HDC) {
        let paint = self.painter();
        let theme = &paint.theme;
        let focus = unsafe { GetFocus() };
        paint.card(hdc, self.card);
        if let Some(area) = self.art_area() {
            let step = self.art.step();
            win32::draw_art(
                hdc,
                area,
                &art::ENVELOPE,
                step,
                *theme,
                theme.surface,
                paint.dpi,
            );
        }
        let search = self.search_field;
        if search.right > 0 {
            paint.field(hdc, search, focus == self.search, 20, theme.background);
            let icon = RECT {
                left: search.left + paint.px(14),
                right: search.left + paint.px(34),
                top: search.top + paint.px(10),
                bottom: search.top + paint.px(30),
            };
            paint.icon(
                hdc,
                icon,
                Icon::Search,
                theme.text_muted,
                theme.surface_raised,
            );
        }
        for (hwnd, rect) in &self.fields {
            paint.field(hdc, *rect, focus == *hwnd, 12, theme.surface);
        }
        for (index, rect) in self.numbers.iter().enumerate() {
            let number = char::from(b'1' + index as u8);
            let mark = Mark {
                index,
                letter: number,
                picture: None,
            };
            paint.stamp(hdc, *rect, mark, theme.surface);
        }
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let paint = self.painter();
        let theme = &paint.theme;
        let hwnd = item.hwndItem;
        let at = item.itemID as usize;
        if hwnd == self.folders {
            if at == 0 {
                let unread = self.inboxes.iter().map(|inbox| self.unread_of(inbox)).sum();
                paint.account(item, "All inboxes", unread, None, false);
            } else if let Some(inbox) = self.inboxes.get(at - 1) {
                let email = &inbox.account.email;
                let stamp = Some(inbox.mark(at - 1));
                paint.account(item, email, self.unread_of(inbox), stamp, inbox.refused());
            }
        } else if hwnd == self.list {
            if let Some((index, mail)) = self.shown.get(at) {
                let row = Row {
                    from: &mail.from,
                    subject: &mail.subject,
                    snippet: &mail.snippet,
                    date: &short_date(mail.when, &chrono::Local::now()),
                    unread: mail.unread,
                    stamp: (self.folder == 0 && self.inboxes.len() > 1)
                        .then(|| self.inboxes.get(*index).map(|inbox| inbox.mark(*index)))
                        .flatten(),
                };
                paint.letter(item, &row);
            } else if let Some(text) = &self.last_row {
                paint.more(item, text);
            }
        } else if let Some(index) = self.tabs.iter().position(|tab| *tab == hwnd) {
            let (tab, name) = TABS[index];
            // A search looks in every tab.
            let active = tab == self.tab && self.words().is_empty();
            paint.tab(item, Icon::of(tab), name, self.unread_in(tab), active);
        } else if hwnd == self.refresh {
            paint.round_button(item, Icon::Refresh, theme.background);
        } else if hwnd == self.write {
            paint.button(item, &win32::window_text(hwnd), true, theme.background);
            let disabled = item.itemState & controls::ODS_DISABLED != 0;
            if !disabled {
                self.button_icon(&paint, item, Icon::Pencil);
            }
        } else if hwnd == self.from {
            // Like the fields below it, with the account's stamp.
            paint.button(item, "", false, theme.surface);
            let rect = item.rcItem;
            let mut inbox = self.inboxes.iter().enumerate();
            if let Some((at, inbox)) = inbox.find(|(_, inbox)| inbox.account.email == self.sender) {
                let (size, left) = (paint.px(22), rect.left + paint.px(10));
                let top = (rect.top + rect.bottom - size) / 2;
                let stamp = RECT {
                    left,
                    top,
                    right: left + size,
                    bottom: top + size,
                };
                paint.stamp(item.hDC, stamp, inbox.mark(at), theme.surface_raised);
            }
            let words = RECT {
                left: rect.left + paint.px(42),
                right: rect.right - paint.px(10),
                ..rect
            };
            let font = self.fonts.body;
            paint.text(item.hDC, &self.sender, words, font, theme.text, LEFT);
        } else if hwnd == self.drop_files {
            paint.link(item, &win32::window_text(hwnd), theme.surface);
        } else if [self.remove, self.icon, self.hold, self.sign_in].contains(&hwnd) {
            paint.link(item, &win32::window_text(hwnd), theme.background);
        } else if hwnd == self.add {
            paint.button(item, "Add account", false, theme.background);
            self.button_icon(&paint, item, Icon::Plus);
        } else if hwnd == self.back {
            paint.button(item, "    Back", false, theme.surface);
            self.button_icon(&paint, item, Icon::Back);
        } else {
            let primary = [self.go, self.send, self.reply].contains(&hwnd);
            paint.button(item, &win32::window_text(hwnd), primary, theme.surface);
        }
    }

    fn button_icon(&self, paint: &Painter, item: &controls::DRAWITEMSTRUCT, icon: Icon) {
        let rect = item.rcItem;
        let (size, left) = (paint.px(18), rect.left + paint.px(14));
        let top = (rect.top + rect.bottom - size) / 2;
        let place = RECT {
            left,
            top,
            right: left + size,
            bottom: top + size,
        };
        let pressed = item.itemState & controls::ODS_SELECTED != 0;
        let theme = &paint.theme;
        let (color, behind) = if item.hwndItem == self.write {
            (theme.accent_text, theme.accent_fill)
        } else if pressed {
            (theme.text, theme.surface)
        } else {
            (theme.text, theme.surface_raised)
        };
        paint.icon(item.hDC, place, icon, color, behind);
    }

    /// Colours for the labels, fields and lists that Windows paints.
    fn colors(&self, hdc: gdi::HDC, hwnd: HWND, message: u32) -> isize {
        let theme = self.brushes.theme();
        let (text, behind): (Rgb, Rgb) = if message == ui::WM_CTLCOLOREDIT {
            (theme.text, theme.surface_raised)
        } else if hwnd == self.status {
            (theme.text_muted, theme.background)
        } else if hwnd == self.folders {
            (theme.text, theme.background)
        } else if [self.problem, self.not_sent].contains(&hwnd) {
            (theme.danger, theme.surface)
        } else if [self.intro, self.note, self.empty, self.attached].contains(&hwnd)
            || self.names.contains(&hwnd)
        {
            (theme.text_muted, theme.surface)
        } else {
            (theme.text, theme.surface)
        };
        unsafe {
            gdi::SetTextColor(hdc, colorref(text));
            gdi::SetBkColor(hdc, colorref(behind));
            gdi::SetDCBrushColor(hdc, colorref(behind));
            gdi::GetStockObject(gdi::DC_BRUSH) as isize
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.drop_fonts();
    }
}

impl Inbox {
    fn mark(&self, index: usize) -> Mark<'_> {
        Mark {
            index,
            letter: initial(&self.account.email),
            picture: self.picture.as_ref(),
        }
    }

    fn refused(&self) -> bool {
        matches!(self.trouble, Some(Problem::Refused(_)))
    }
}

/// From any thread. The window may be gone, and then nobody needs it.
fn send(tell: &Sender<Event>, window: isize, event: Event) {
    if tell.send(event).is_ok() {
        unsafe {
            ui::PostMessageW(window as HWND, WM_NEWS, 0, 0);
        }
    }
}

/// The letter on an account's stamp. People often use one name everywhere, so
/// it comes from the company: G for Gmail, Y for Yahoo.
fn initial(email: &str) -> char {
    let company = match Provider::of(email) {
        None | Some(Provider::Other) => email.rsplit('@').next().unwrap_or_default(),
        Some(provider) => provider.name(),
    };
    company.chars().next().unwrap_or('@')
}

fn clip(text: &str, most: usize) -> String {
    let mut short: String = text.chars().take(most).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short
}

/// A small menu at a button. The answer counts from 1; 0 is none of them.
fn menu(window: HWND, button: HWND, choices: &[&str]) -> usize {
    let mut place = RECT::default();
    unsafe {
        ui::GetWindowRect(button, &mut place);
        let menu = ui::CreatePopupMenu();
        for (id, text) in (1..).zip(choices) {
            let text = win32::wide(&text.replace('&', "&&"));
            ui::AppendMenuW(menu, ui::MF_STRING, id, text.as_ptr());
        }
        let flags = ui::TPM_RETURNCMD | ui::TPM_BOTTOMALIGN | ui::TPM_NONOTIFY;
        let (x, y) = (place.left, place.top);
        let chosen = ui::TrackPopupMenu(menu, flags, x, y, 0, window, null());
        ui::DestroyMenu(menu);
        chosen as usize
    }
}

/// Windows' own window for choosing files.
fn pick_files(window: HWND, title: &str, filter: &str, many: bool) -> Vec<PathBuf> {
    let (title, filter) = (win32::wide(title), win32::wide(filter));
    let mut path = vec![0_u16; 32 * 1024];
    let many = if many {
        dialogs::OFN_ALLOWMULTISELECT
    } else {
        0
    };
    let mut dialog = dialogs::OPENFILENAMEW {
        lStructSize: size_of::<dialogs::OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: dialogs::OFN_FILEMUSTEXIST
            | dialogs::OFN_HIDEREADONLY
            | dialogs::OFN_NOCHANGEDIR
            | dialogs::OFN_EXPLORER
            | many,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { dialogs::GetOpenFileNameW(&mut dialog) } == 0 {
        return Vec::new();
    }
    // One path, or a folder and then the names in it.
    let mut parts = path.split(|unit| *unit == 0).map(String::from_utf16_lossy);
    let first = PathBuf::from(parts.next().unwrap_or_default());
    let names: Vec<String> = parts.take_while(|name| !name.is_empty()).collect();
    if names.is_empty() {
        vec![first]
    } else {
        names.iter().map(|name| first.join(name)).collect()
    }
}

/// Yes or no, where Enter means no.
fn sure(window: HWND, question: &str, icon: u32) -> bool {
    let (question, title) = (win32::wide(question), win32::wide("Mail"));
    let flags = ui::MB_YESNO | icon | ui::MB_DEFBUTTON2;
    unsafe { ui::MessageBoxW(window, question.as_ptr(), title.as_ptr(), flags) == ui::IDYES }
}

fn downloads() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let mut path = null_mut();
        let result = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, null_mut(), &mut path);
        let found = (result >= 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, length)).into()
        });
        Com::CoTaskMemFree(path.cast());
        found
    }
}

fn place(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    unsafe {
        ui::MoveWindow(hwnd, x, y, width.max(1), height.max(1), 1);
    }
}

fn show(hwnd: HWND, visible: bool) {
    unsafe {
        ui::ShowWindow(hwnd, if visible { ui::SW_SHOWNA } else { ui::SW_HIDE });
    }
}

fn select_all(field: HWND) {
    unsafe {
        ui::SendMessageW(field, EM_SETSEL, 0, -1);
    }
}

fn redraw(hwnd: HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}

/// Only when it is new, so nothing flickers and Narrator stays quiet.
fn change_text(hwnd: HWND, text: &str) {
    if win32::window_text(hwnd) != text {
        win32::set_text(hwnd, text);
    }
}

/// Puts these rows in a list, without moving it.
fn fill(list: HWND, names: &[String]) {
    unsafe {
        let top = ui::SendMessageW(list, ui::LB_GETTOPINDEX, 0, 0);
        ui::SendMessageW(list, ui::WM_SETREDRAW, 0, 0);
        ui::SendMessageW(list, ui::LB_RESETCONTENT, 0, 0);
        for name in names {
            let name = win32::wide(name);
            ui::SendMessageW(list, ui::LB_ADDSTRING, 0, name.as_ptr() as isize);
        }
        ui::SendMessageW(list, ui::LB_SETTOPINDEX, top as usize, 0);
        ui::SendMessageW(list, ui::WM_SETREDRAW, 1, 0);
        gdi::InvalidateRect(list, null(), 1);
    }
}

unsafe extern "system" fn set_child_font(hwnd: HWND, font: isize) -> i32 {
    win32::set_font(hwnd, font as gdi::HFONT);
    1
}

unsafe fn state<'a>(window: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(window, ui::GWLP_USERDATA) as *mut State).as_mut()
}

fn point(lparam: isize) -> (i32, i32) {
    (i32::from(lparam as i16), i32::from((lparam >> 16) as i16))
}

/// Ctrl+A, which old edit boxes lack, and "Search mail" in the empty search.
unsafe extern "system" fn field_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    if message == ui::WM_CHAR && wparam == 1 {
        select_all(hwnd);
        return 0;
    }
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    // Edit boxes paint over the placeholder at these moments, without WM_PAINT.
    let painted = [
        ui::WM_SETFOCUS,
        ui::WM_KILLFOCUS,
        ui::WM_SETTEXT,
        ui::WM_CHAR,
    ];
    if painted.contains(&message) && ui::GetWindowTextLengthW(hwnd) == 0 {
        redraw(hwnd);
    }
    if message == ui::WM_PAINT && ui::GetWindowTextLengthW(hwnd) == 0 {
        if let Some(state) = state(ui::GetParent(hwnd)).filter(|state| state.search == hwnd) {
            let mut rect = RECT::default();
            ui::GetClientRect(hwnd, &mut rect);
            rect.left += 2;
            let paint = state.painter();
            let hdc = gdi::GetDC(hwnd);
            let muted = paint.theme.text_muted;
            paint.text(hdc, "Search mail", rect, state.fonts.body, muted, LEFT);
            gdi::ReleaseDC(hwnd, hdc);
        }
    }
    result
}

/// One click opens a letter; the arrow keys only move.
unsafe extern "system" fn list_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    if message == ui::WM_LBUTTONUP {
        let at = ui::SendMessageW(hwnd, ui::LB_ITEMFROMPOINT, 0, lparam);
        let chosen = ui::SendMessageW(hwnd, ui::LB_GETCURSEL, 0, 0);
        // The high part says that the click was below the last row.
        if at >> 16 == 0 && at == chosen {
            ui::PostMessageW(ui::GetParent(hwnd), WM_PICK, 0, 0);
        }
    }
    result
}

/// Links in a letter: the mouse, Tab and Enter.
unsafe extern "system" fn reader_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let pass = || DefSubclassProc(hwnd, message, wparam, lparam);
    let Some(state) = state(ui::GetParent(hwnd)) else {
        return pass();
    };
    let back = || GetKeyState(i32::from(VK_SHIFT)) < 0;
    match message {
        ui::WM_GETDLGCODE => {
            // Tab goes from link to link, then leaves the letter.
            let key = (lparam as *const ui::MSG).as_ref();
            let tab = key.is_some_and(|key| {
                key.message == ui::WM_KEYDOWN && key.wParam == usize::from(VK_TAB)
            });
            let stay = tab && state.reader.next_link(hwnd, back()).is_some();
            let wants = ui::DLGC_WANTARROWS | if stay { ui::DLGC_WANTMESSAGE } else { 0 };
            wants as isize
        }
        ui::WM_KEYDOWN if wparam == usize::from(VK_TAB) => {
            if let Some(link) = state.reader.next_link(hwnd, back()) {
                state.reader.go_to(hwnd, link);
                if let Some((_, address)) = state.reader.link_at_caret(hwnd) {
                    state.say(&clip(address, 300));
                }
            }
            0
        }
        ui::WM_CHAR if wparam == usize::from(VK_TAB) => 0,
        ui::WM_SETFOCUS => {
            let result = pass();
            ui::HideCaret(hwnd); // Nothing can be typed here.
            result
        }
        ui::WM_SETCURSOR => {
            let mut at = POINT { x: 0, y: 0 };
            ui::GetCursorPos(&mut at);
            gdi::ScreenToClient(hwnd, &mut at);
            if (lparam & 0xFFFF) as u32 == ui::HTCLIENT
                && state.reader.link_at(hwnd, at.x, at.y).is_some()
            {
                ui::SetCursor(ui::LoadCursorW(null_mut(), ui::IDC_HAND));
                return 1;
            }
            pass()
        }
        ui::WM_MOUSEMOVE => {
            let (x, y) = point(lparam);
            let link = state.reader.link_at(hwnd, x, y);
            // Leaves other news alone, such as where a file was saved.
            if link.is_some() || state.on_link {
                state.on_link = link.is_some();
                let address = link.map(|(_, address)| clip(address, 300));
                state.say(&address.unwrap_or_default());
            }
            pass()
        }
        ui::WM_LBUTTONUP => {
            let result = pass();
            let (x, y) = point(lparam);
            let (start, end) = state.reader.caret(hwnd);
            let link = state.reader.link_at(hwnd, x, y);
            if let (true, Some((words, address))) = (start == end, link) {
                let (words, address) = (words.to_owned(), address.to_owned());
                state.open_link(&words, &address);
            }
            result
        }
        _ => pass(),
    }
}

/// Tab leaves the letter and Esc goes back, as in every other field.
unsafe extern "system" fn body_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    if message == ui::WM_GETDLGCODE {
        let key = (lparam as *const ui::MSG).as_ref();
        let leaves = key.is_some_and(|key| {
            [VK_TAB, VK_ESCAPE].map(usize::from).contains(&key.wParam)
                && key.message == ui::WM_KEYDOWN
        });
        if leaves {
            return (ui::DLGC_WANTARROWS | ui::DLGC_WANTCHARS) as isize;
        }
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        return match State::create(hwnd) {
            Ok(new) => {
                ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, Box::into_raw(new) as isize);
                if let Some(state) = state(hwnd) {
                    let first = state.inboxes.is_empty();
                    state.show(if first { View::Email } else { View::List });
                }
                0
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                -1
            }
        };
    }
    let Some(state) = state(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => {
            state.layout();
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let paint = state.painter();
            info.ptMinTrackSize.x = paint.px(SMALLEST.0);
            info.ptMinTrackSize.y = paint.px(SMALLEST.1);
            0
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            state.set_fonts();
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
            0
        }
        ui::WM_ACTIVATE => {
            if wparam & 0xFFFF == ui::WA_INACTIVE as usize {
                state.focus = GetFocus();
            } else {
                state.play_art();
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        ui::WM_TIMER if wparam == win32::ArtPlayer::TIMER => {
            let (area, paint) = (state.art_area(), state.painter());
            let (theme, dpi) = (paint.theme, paint.dpi);
            let art = &art::ENVELOPE;
            state.art.tick(hwnd, area, art, theme, theme.surface, dpi);
            0
        }
        ui::WM_SETFOCUS => {
            let last = state.focus;
            let there = ui::GetParent(last) == hwnd && ui::IsWindowVisible(last) != 0;
            win32::focus(if there { last } else { state.first_focus() });
            0
        }
        WM_NEWS => {
            state.hear();
            0
        }
        WM_SESSION => {
            state.rest_changed();
            0
        }
        WM_PICK => {
            state.pick();
            0
        }
        ui::WM_COMMAND => {
            state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            0
        }
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            // An empty list asks to paint its focus, as row -1.
            if item.itemID != u32::MAX || item.CtlType == controls::ODT_BUTTON {
                state.draw_item(item);
            }
            1
        }
        // A field's box is a little larger than the field itself.
        ui::WM_LBUTTONDOWN => {
            let (x, y) = point(lparam);
            let inside = |rect: &RECT| {
                (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y)
            };
            let search = [(state.search, state.search_field)];
            let hit = search
                .iter()
                .chain(&state.fields)
                .find(|(_, rect)| inside(rect))
                .map(|(field, _)| *field);
            if let Some(field) = hit {
                win32::focus(field);
            }
            0
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            state.colors(wparam as gdi::HDC, lparam as HWND, message)
        }
        ui::WM_ERASEBKGND => {
            let erased = win32::erase_background(hwnd, wparam as gdi::HDC, &state.brushes);
            state.draw_background(wparam as gdi::HDC);
            erased as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            state.refresh_theme();
            0
        }
        ui::WM_CLOSE => {
            if state.may_close() {
                ui::DestroyWindow(hwnd);
            }
            0
        }
        ui::WM_DESTROY => {
            ui::PostQuitMessage(0);
            0
        }
        ui::WM_NCDESTROY => {
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
