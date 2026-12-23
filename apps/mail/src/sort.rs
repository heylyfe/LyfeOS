//! The tabs. Gmail says which tab a letter belongs in; for every other
//! provider it is worked out here from the letter's own headers.

use mail_parser::{HeaderName, Message};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// People, and anything that is not clearly one of the others.
    Inbox,
    Updates,
    Promotions,
    Social,
    /// People who never wrote before: see `senders`.
    New,
}

pub const TABS: [(Tab, &str); 5] = [
    (Tab::Inbox, "Inbox"),
    (Tab::Updates, "Updates"),
    (Tab::Promotions, "Promotions"),
    (Tab::Social, "Social"),
    (Tab::New, "New senders"),
];

const SOCIAL: [&str; 20] = [
    "bsky.app",
    "discord.com",
    "discordapp.com",
    "facebook.com",
    "facebookmail.com",
    "instagram.com",
    "linkedin.com",
    "mastodon.social",
    "meetup.com",
    "nextdoor.com",
    "pinterest.com",
    "quora.com",
    "reddit.com",
    "redditmail.com",
    "snapchat.com",
    "threads.net",
    "tiktok.com",
    "tumblr.com",
    "twitch.tv",
    "x.com",
];

/// Words of letters that matter even when a shop sends them. English and French.
const UPDATES: [&str; 36] = [
    "alert",
    "alerte",
    "appointment",
    "bill",
    "booking",
    "code",
    "colis",
    "commande",
    "confirm",
    "confirmation",
    "confirmé",
    "confirmée",
    "delivered",
    "delivery",
    "expédié",
    "expédiée",
    "facture",
    "invoice",
    "livraison",
    "livré",
    "order",
    "paiement",
    "passe",
    "password",
    "payment",
    "receipt",
    "refund",
    "remboursement",
    "rendez-vous",
    "reçu",
    "réservation",
    "security",
    "shipped",
    "sécurité",
    "ticket",
    "verify",
];

const ROBOTS: [&str; 9] = [
    "alert",
    "automated",
    "do-not-reply",
    "donotreply",
    "mailer-daemon",
    "ne-pas-repondre",
    "no-reply",
    "noreply",
    "notification",
];

pub fn tab(message: &Message, address: &str) -> Tab {
    let address = address.to_lowercase();
    let (name, domain) = address.rsplit_once('@').unwrap_or((&address, ""));
    if SOCIAL
        .iter()
        .any(|site| domain == *site || domain.ends_with(&format!(".{site}")))
    {
        return Tab::Social;
    }
    let has = |header: HeaderName<'static>| message.header_raw(header).is_some();
    let says = |header: &'static str, value: &str| {
        message
            .header_raw(header)
            .is_some_and(|raw| raw.to_lowercase().contains(value))
    };
    let robot = ROBOTS.iter().any(|word| name.contains(word))
        || (has(HeaderName::Other("Auto-Submitted".into())) && !says("Auto-Submitted", "no"));
    let list = has(HeaderName::ListUnsubscribe) || says("Precedence", "bulk");
    if !robot && !list {
        // A mailing list where people talk, or a person.
        return if has(HeaderName::ListId) {
            Tab::Updates
        } else {
            Tab::Inbox
        };
    }
    let subject = message.subject().unwrap_or_default().to_lowercase();
    let matters = subject
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .any(|word| UPDATES.contains(&word));
    if matters || !list || has(HeaderName::ListPost) {
        Tab::Updates
    } else {
        Tab::Promotions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_parser::MessageParser;

    #[test]
    fn letters_go_to_the_right_tab() {
        for (from, headers, expected) in [
            ("lea@example.fr", "Subject: Dinner on Friday?", Tab::Inbox),
            (
                "lea@example.fr",
                "Subject: my order\r\nAuto-Submitted: no",
                Tab::Inbox,
            ),
            (
                "shop@brand.com",
                "Subject: -40% today\r\nList-Unsubscribe: <https://x>",
                Tab::Promotions,
            ),
            (
                "shop@brand.com",
                "Subject: Votre commande\r\nList-Unsubscribe: <https://x>",
                Tab::Updates,
            ),
            ("no-reply@bank.fr", "Subject: Your statement", Tab::Updates),
            (
                "security@mail.instagram.com",
                "Subject: New login",
                Tab::Social,
            ),
            ("a@notx.com", "Subject: hi", Tab::Inbox),
            (
                "a@club.org",
                "Subject: hi\r\nList-Id: <c.club.org>",
                Tab::Updates,
            ),
            (
                "a@club.org",
                "Subject: hi\r\nList-Post: <mailto:c@club.org>\r\nList-Unsubscribe: <x>",
                Tab::Updates,
            ),
        ] {
            let raw = format!("From: {from}\r\n{headers}\r\n\r\n");
            let message = MessageParser::default().parse(&raw).unwrap();
            assert_eq!(tab(&message, from), expected, "{from} {headers}");
        }
    }
}
