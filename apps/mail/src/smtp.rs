//! Handing a letter to the outgoing server, always encrypted.

use crate::write::Ready;
use crate::{Account, Outcome, Problem, Provider};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{SmtpConnection, TlsParameters};
use lettre::transport::smtp::extension::ClientId;
use lettre::transport::smtp::Error;
use std::time::Duration;

/// A closed door must not hold things up for long.
const KNOCK: Option<Duration> = Some(Duration::from_secs(15));
const WAIT: Option<Duration> = Some(Duration::from_secs(60));

/// Said when the answer to the last step is lost.
pub const UNSURE: &str = "The connection was lost while sending. \
Look in your Sent folder before you send it again.";

fn no(error: &Error) -> Option<Problem> {
    error.status()?;
    let text = crate::html::one_line(&error.to_string());
    let why = text.split_once("): ").map_or(text.as_str(), |(_, why)| why);
    Some(Problem::Failed(format!(
        "Not sent. The mail server said no: {why}"
    )))
}

fn connect(server: &str, provider: Provider) -> Result<SmtpConnection, Problem> {
    // Says "[127.0.0.1]" instead of this PC's name.
    let hello = ClientId::default();
    let tls = TlsParameters::new_native(server.into())
        .map_err(|error| Problem::Failed(format!("Not sent: {error}")))?;
    let secure = |port| SmtpConnection::connect((server, port), KNOCK, &hello, Some(&tls), None);
    let lost = |error: Error| {
        no(&error).unwrap_or_else(|| {
            Problem::Failed(if error.is_tls() {
                format!("{server} could not prove who it is, so nothing was sent")
            } else {
                format!("Not sent. Could not reach {server}. Check the internet connection.")
            })
        })
    };
    // Apple only opens the other door.
    if provider != Provider::ICloud {
        match secure(465) {
            Ok(connection) => return Ok(connection),
            Err(error) if error.is_tls() => return Err(lost(error)),
            Err(_) => {}
        }
    }
    // It starts in the open and switches before anything is said.
    let mut connection =
        SmtpConnection::connect((server, 587), KNOCK, &hello, None, None).map_err(lost)?;
    if !connection.can_starttls() {
        return Err(Problem::Failed(format!(
            "{server} does not offer a safe connection, so nothing was sent"
        )));
    }
    connection.starttls(&tls, &hello).map_err(lost)?;
    Ok(connection)
}

pub fn send(account: &Account, password: &str, letter: &Ready) -> Outcome<()> {
    let mut connection = connect(&account.outgoing(), account.provider)?;
    let _ = connection.set_timeout(WAIT);
    let who = Credentials::new(account.email.clone(), password.into());
    connection
        .auth(&[Mechanism::Plain, Mechanism::Login], &who)
        .map_err(|error| {
            if error.is_permanent() {
                Problem::Refused(format!(
                    "Not sent. {} did not accept the password",
                    account.provider.name()
                ))
            } else {
                Problem::Failed("Not sent. The outgoing mail server did not answer.".into())
            }
        })?;
    let sent = connection.send(&letter.envelope, &letter.bytes);
    sent.map_err(|error| no(&error).unwrap_or_else(|| Problem::Failed(UNSURE.into())))?;
    let _ = connection.quit();
    Ok(())
}
