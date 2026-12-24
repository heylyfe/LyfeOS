//! One quiet thread for each account. It keeps its connection open and looks
//! for new mail every five minutes; the window never waits for it.

use crate::letter::{self, Letter};
use crate::write::Outgoing;
use crate::{Mail, Mailbox, Outcome, Problem};
use session_core::Performance;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(5 * 60);
/// The mode "Saver" looks every half hour: one time in six.
const SAVER: u32 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Newest,
    /// The page before this letter.
    Older(String),
    Search(String),
    Open(String),
    SetRead(String, bool),
    Send(Box<Outgoing>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Newest(Vec<Mail>),
    Older(Vec<Mail>),
    /// The words that were searched, then what was found.
    Found(String, Vec<Mail>),
    Letter(String, Letter),
    Read(String, bool),
    /// Perhaps with a word about a small problem.
    Sent(Option<String>),
    Trouble(Ask, Problem),
}

fn answer(mailbox: &mut dyn Mailbox, ask: &Ask) -> Outcome<News> {
    Ok(match ask {
        Ask::Newest => News::Newest(mailbox.newest()?),
        Ask::Older(id) => News::Older(mailbox.older(id)?),
        Ask::Search(words) => {
            let found = mailbox.search(words)?;
            News::Found(words.clone(), found)
        }
        Ask::Open(id) => {
            let letter = letter::open(&mailbox.raw(id)?);
            News::Letter(id.clone(), letter)
        }
        Ask::SetRead(id, read) => {
            mailbox.set_read(id, *read)?;
            News::Read(id.clone(), *read)
        }
        Ask::Send(letter) => News::Sent(mailbox.send(letter)?),
    })
}

/// Whether to leave out this look. `looks` counts them for one account.
pub fn skips(mode: Performance, looks: &AtomicU32) -> bool {
    let look = looks.fetch_add(1, Ordering::Relaxed) + 1;
    mode == Performance::Saver && look % SAVER != 0
}

/// Drop the sender to stop the thread. While `quiet` says so, there is only
/// new mail for who asks.
pub fn start(
    connect: impl Fn() -> Outcome<Box<dyn Mailbox>> + Send + 'static,
    quiet: impl Fn() -> bool + Send + 'static,
    tell: impl Fn(News) + Send + 'static,
) -> Sender<Ask> {
    start_every(EVERY, connect, quiet, tell)
}

fn start_every(
    every: Duration,
    connect: impl Fn() -> Outcome<Box<dyn Mailbox>> + Send + 'static,
    quiet: impl Fn() -> bool + Send + 'static,
    tell: impl Fn(News) + Send + 'static,
) -> Sender<Ask> {
    let (sender, asks) = channel();
    std::thread::spawn(move || {
        let mut mailbox: Option<Box<dyn Mailbox>> = None;
        let mut refused = false;
        loop {
            let ask = match asks.recv_timeout(every) {
                Ok(ask) => ask,
                // Trying a refused password again and again locks accounts.
                Err(RecvTimeoutError::Timeout) if refused => continue,
                Err(RecvTimeoutError::Timeout) if quiet() => continue,
                Err(RecvTimeoutError::Timeout) => Ask::Newest,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // A letter goes out once, on a connection that is surely alive.
            let sending = matches!(ask, Ask::Send(_));
            if sending {
                mailbox = None;
            }
            let mut attempt = || {
                if mailbox.is_none() {
                    mailbox = Some(connect()?);
                }
                let mailbox_now = mailbox.as_mut().expect("just connected").as_mut();
                // A letter that breaks a parser must not end this thread.
                let work = AssertUnwindSafe(|| answer(mailbox_now, &ask));
                let result = catch_unwind(work)
                    .unwrap_or_else(|_| Err(Problem::Failed("This mail could not be read".into())));
                if result.is_err() {
                    mailbox = None;
                }
                result
            };
            // Servers hang up on quiet connections, so one failure is normal.
            let result = match attempt() {
                Err(Problem::Failed(_)) if !sending => attempt(),
                other => other,
            };
            refused = matches!(result, Err(Problem::Refused(_)));
            tell(result.unwrap_or_else(|problem| News::Trouble(ask, problem)));
        }
    });
    sender
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn saver_looks_one_time_in_six_and_the_others_every_time() {
        let looks = AtomicU32::new(0);
        let count = |mode| (0..12).filter(|_| !skips(mode, &looks)).count();
        assert_eq!(count(Performance::Saver), 2);
        assert_eq!(count(Performance::Normal), 12);
    }

    struct Fake {
        works: bool,
    }

    impl Mailbox for Fake {
        fn newest(&mut self) -> Outcome<Vec<Mail>> {
            if self.works {
                Ok(Vec::new())
            } else {
                Err(Problem::Failed("lost".into()))
            }
        }
        fn older(&mut self, _: &str) -> Outcome<Vec<Mail>> {
            Err(Problem::Failed("gone".into()))
        }
        fn search(&mut self, _: &str) -> Outcome<Vec<Mail>> {
            Ok(Vec::new())
        }
        fn raw(&mut self, _: &str) -> Outcome<Vec<u8>> {
            Ok(b"Subject: x\r\n\r\nhi".to_vec())
        }
        fn set_read(&mut self, _: &str, _: bool) -> Outcome<()> {
            Ok(())
        }
        fn send(&mut self, _: &Outgoing) -> Outcome<Option<String>> {
            Err(Problem::Failed("lost".into()))
        }
    }

    #[test]
    fn a_lost_connection_is_tried_once_more() {
        let connections = Arc::new(AtomicUsize::new(0));
        let count = connections.clone();
        let (send, news) = channel();
        let asks = start(
            move || {
                let works = count.fetch_add(1, Ordering::SeqCst) == 1;
                Ok(Box::new(Fake { works }) as Box<dyn Mailbox>)
            },
            || false,
            move |one| send.send(one).unwrap(),
        );
        asks.send(Ask::Newest).unwrap();
        assert_eq!(news.recv().unwrap(), News::Newest(Vec::new()));
        assert_eq!(connections.load(Ordering::SeqCst), 2);
        asks.send(Ask::Older("1".into())).unwrap();
        assert!(matches!(
            news.recv().unwrap(),
            News::Trouble(Ask::Older(_), _)
        ));
        // A second try could send the letter twice.
        let before = connections.load(Ordering::SeqCst);
        asks.send(Ask::Send(Box::default())).unwrap();
        assert!(matches!(
            news.recv().unwrap(),
            News::Trouble(Ask::Send(_), _)
        ));
        assert_eq!(connections.load(Ordering::SeqCst), before + 1);
    }

    #[test]
    fn a_refused_password_is_not_tried_twice() {
        let tries = Arc::new(AtomicUsize::new(0));
        let count = tries.clone();
        let (send, news) = channel();
        let asks = start(
            move || {
                count.fetch_add(1, Ordering::SeqCst);
                Err(Problem::Refused("no".into()))
            },
            || false,
            move |one| send.send(one).unwrap(),
        );
        asks.send(Ask::Newest).unwrap();
        assert!(matches!(news.recv().unwrap(), News::Trouble(..)));
        assert_eq!(tries.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn no_automatic_check_during_a_game_but_refresh_works() {
        let quiet = Arc::new(AtomicBool::new(true));
        let game = Arc::clone(&quiet);
        let (tell, news) = channel();
        let asks = start_every(
            Duration::from_millis(20),
            || Ok(Box::new(Fake { works: true }) as Box<dyn Mailbox>),
            move || game.load(Ordering::SeqCst),
            move |item| drop(tell.send(item)),
        );
        let long = Duration::from_secs(5);
        assert!(news.recv_timeout(Duration::from_millis(300)).is_err());
        asks.send(Ask::Newest).unwrap();
        assert!(matches!(news.recv_timeout(long), Ok(News::Newest(_))));
        assert!(news.recv_timeout(Duration::from_millis(300)).is_err());
        quiet.store(false, Ordering::SeqCst);
        assert!(matches!(news.recv_timeout(long), Ok(News::Newest(_))));
    }
}
