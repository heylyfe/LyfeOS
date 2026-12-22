//! Turns a letter's HTML into styled text. Nothing here can run a script,
//! load a picture or fetch anything: the result is only words, a few styles
//! and a list of links. What is not known is dropped.

use mail_parser::decoders::html::add_html_token;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub heading: bool,
    pub muted: bool,
    /// Index into [`Rich::links`].
    pub link: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rich {
    pub spans: Vec<Span>,
    /// Only http, https and mailto addresses.
    pub links: Vec<String>,
    /// Pictures that were left out.
    pub pictures: usize,
}

impl Rich {
    pub fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    /// Everything a link says, also when part of it is bold.
    pub fn link_words(&self, link: usize) -> String {
        let inside = |span: &Span| span.style.link == Some(link);
        let first = self.spans.iter().position(inside);
        let last = self.spans.iter().rposition(inside);
        let (Some(first), Some(last)) = (first, last) else {
            return String::new();
        };
        let spans = &self.spans[first..=last];
        spans.iter().map(|span| span.text.as_str()).collect()
    }

    /// Adds another part of the same letter below this one.
    pub fn join(&mut self, other: Self) {
        if !self.spans.is_empty() && !other.spans.is_empty() {
            self.push("\n\n", Style::default());
        }
        let before = self.links.len();
        for Span { text, mut style } in other.spans {
            style.link = style.link.map(|link| link + before);
            self.push(&text, style);
        }
        self.links.extend(other.links);
        self.pictures += other.pictures;
    }

    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.style == style => last.text.push_str(text),
            _ => self.spans.push(Span {
                text: text.into(),
                style,
            }),
        }
    }

    fn link(&mut self, address: &str) -> Option<usize> {
        let address = address.trim();
        let start = address.get(..8).unwrap_or(address).to_ascii_lowercase();
        let known = ["http://", "https://", "mailto:"];
        if !known.iter().any(|kind| start.starts_with(kind))
            || address.contains(|c: char| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        // A quote mark could end the quotes that Windows puts around it.
        self.links.push(address.replace('"', "%22"));
        Some(self.links.len() - 1)
    }
}

/// Without invisible characters, which are used to fake names and addresses.
pub fn visible(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}'
                | '\u{17b5}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}')
                && (!c.is_control() || matches!(c, '\n' | '\t'))
        })
        .collect()
}

/// One line, for names, subjects and previews.
pub fn one_line(text: &str) -> String {
    visible(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest
            .bytes()
            .take(32)
            .skip(1)
            .position(|b| b == b';' || b == b'&' || b.is_ascii_whitespace())
            .filter(|end| rest.as_bytes()[end + 1] == b';');
        let length = end.map_or(1, |end| end + 2);
        add_html_token(&mut out, &rest.as_bytes()[..length], false);
        rest = &rest[length..];
    }
    out + rest
}

struct Tag<'a> {
    name: String,
    closing: bool,
    attributes: &'a str,
}

/// The tag at the start of `text`, and its length.
fn tag(text: &str) -> Option<(Tag<'_>, usize)> {
    let bytes = text.as_bytes();
    let closing = bytes.get(1) == Some(&b'/');
    let start = 1 + usize::from(closing);
    if !bytes.get(start)?.is_ascii_alphabetic() {
        return None;
    }
    let name = bytes[start..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b':' || **b == b'-')
        .count();
    let (mut quote, mut end) = (None, None);
    // A tag longer than this is broken: a quote was never closed.
    for (at, &byte) in bytes.iter().enumerate().take(64 * 1024).skip(start + name) {
        match (quote, byte) {
            (None, b'>') => {
                end = Some(at);
                break;
            }
            (None, b'"' | b'\'') if bytes[at - 1] == b'=' || bytes[at - 1] == b' ' => {
                quote = Some(byte)
            }
            (Some(open), _) if open == byte => quote = None,
            _ => {}
        }
    }
    let end = end.or_else(|| text.find('>')).unwrap_or(text.len());
    let tag = Tag {
        name: text[start..start + name].to_ascii_lowercase(),
        closing,
        attributes: text.get(start + name..end).unwrap_or_default(),
    };
    Some((tag, (end + 1).min(text.len())))
}

fn attribute(attributes: &str, wanted: &str) -> Option<String> {
    let mut rest = attributes;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let end = rest
            .find(|c: char| c == '=' || c == '/' || c.is_whitespace())
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (inside, end) = match quote {
                Some(quote) => (&after[1..], after[1..].find(quote)),
                None => (after, after.find(char::is_whitespace)),
            };
            let end = end.unwrap_or(inside.len());
            value = &inside[..end];
            rest = &inside[end + usize::from(quote.is_some() && end < inside.len())..];
        } else if name.is_empty() {
            return None;
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(entities(value));
        }
    }
}

fn find_ignoring_case(text: &str, wanted: &str) -> Option<usize> {
    text.as_bytes()
        .windows(wanted.len())
        .position(|part| part.eq_ignore_ascii_case(wanted.as_bytes()))
}

#[derive(Default)]
struct Writer {
    rich: Rich,
    /// Line ends owed before the next word.
    lines: usize,
    space: bool,
    preformatted: usize,
}

impl Writer {
    fn lines(&mut self, count: usize) {
        self.lines = self.lines.max(count);
        self.space = false;
    }

    fn words(&mut self, text: &str, style: Style) {
        let text = visible(&entities(text));
        if self.preformatted > 0 {
            for (index, line) in text.split('\n').enumerate() {
                if index > 0 {
                    self.lines = (self.lines + 1).min(2);
                }
                if !line.is_empty() {
                    self.word(line, style, false);
                }
            }
            return;
        }
        let mut words = text.split_whitespace();
        self.space |= text.starts_with(char::is_whitespace);
        if let Some(first) = words.next() {
            self.word(first, style, self.space);
            for word in words {
                self.word(word, style, true);
            }
            self.space = text.ends_with(char::is_whitespace);
        }
    }

    fn word(&mut self, word: &str, style: Style, space: bool) {
        let started = !self.rich.spans.is_empty();
        let before = match (started, self.lines) {
            (false, _) => "",
            (true, 0) if space => " ",
            (true, 0) => "",
            (true, 1) => "\n",
            (true, _) => "\n\n",
        };
        // The gap belongs to the words before it, so links are not underlined
        // across it.
        if !before.is_empty() {
            let gap = self.rich.spans.last().map_or(style, |last| last.style);
            let gap = if gap == style {
                style
            } else {
                Style::default()
            };
            self.rich.push(before, gap);
        }
        self.rich.push(word, style);
        (self.lines, self.space) = (0, false);
    }
}

pub fn read(html: &str) -> Rich {
    let mut out = Writer::default();
    let mut open: Vec<(String, Style)> = Vec::new();
    // An element that is not shown, and how many of the same name are inside.
    let mut hidden: Option<(String, usize)> = None;
    let mut rest = html;
    while !rest.is_empty() {
        let style = open.last().map_or(Style::default(), |(_, style)| *style);
        let at = rest.find('<').unwrap_or(rest.len());
        if at > 0 {
            if hidden.is_none() {
                out.words(&rest[..at], style);
            }
            rest = &rest[at..];
            continue;
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
            continue;
        }
        let Some((tag, length)) = tag(rest) else {
            if hidden.is_none() {
                out.words("&lt;", style);
            }
            rest = &rest[1..];
            continue;
        };
        rest = &rest[length..];
        let name = tag.name.as_str();
        if let Some((outer, inside)) = &mut hidden {
            if name == outer {
                match (tag.closing, *inside) {
                    (true, 0) => hidden = None,
                    (true, _) => *inside -= 1,
                    (false, _) => *inside += 1,
                }
            }
            continue;
        }
        if !tag.closing
            && matches!(
                name,
                "script"
                    | "style"
                    | "title"
                    | "textarea"
                    | "svg"
                    | "template"
                    | "object"
                    | "iframe"
                    | "noscript"
                    | "select"
            )
        {
            rest = find_ignoring_case(rest, &format!("</{name}")).map_or("", |end| &rest[end..]);
            continue;
        }
        match name {
            "br" => {
                out.lines = (out.lines + 1).min(2);
                out.space = false;
            }
            "p" | "ul" | "ol" | "table" | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4"
            | "h5" | "h6" => out.lines(if name == "table" { 1 } else { 2 }),
            "div" | "tr" | "li" | "section" | "article" | "header" | "footer" | "center" | "hr"
            | "dt" | "dd" | "address" | "main" | "nav" => out.lines(1),
            "td" | "th" => out.space = true,
            _ => {}
        }
        if name == "pre" {
            out.preformatted = if tag.closing {
                out.preformatted.saturating_sub(1)
            } else {
                out.preformatted + 1
            };
        }
        if tag.closing {
            if let Some(at) = open.iter().rposition(|(open, _)| open == name) {
                open.truncate(at);
            }
            continue;
        }
        if name == "img" {
            out.rich.pictures += 1;
            let alt = attribute(tag.attributes, "alt").unwrap_or_default();
            if !alt.trim().is_empty() {
                out.space = true;
                // Escaped again, as `words` reads entities.
                out.words(
                    &alt.replace('&', "&amp;"),
                    Style {
                        muted: true,
                        ..style
                    },
                );
                out.space = true;
            }
            continue;
        }
        if matches!(
            name,
            "br" | "hr" | "meta" | "link" | "input" | "col" | "area" | "base" | "wbr" | "source"
        ) {
            continue;
        }
        let css = attribute(tag.attributes, "style").unwrap_or_default();
        let css = css.replace(char::is_whitespace, "").to_ascii_lowercase();
        if css.contains("display:none") || css.contains("visibility:hidden") {
            hidden = Some((tag.name, 0));
            continue;
        }
        let mut inner = style;
        match name {
            "b" | "strong" | "th" => inner.bold = true,
            "i" | "em" | "cite" => inner.italic = true,
            "h1" | "h2" | "h3" => (inner.bold, inner.heading) = (true, true),
            "h4" | "h5" | "h6" => inner.bold = true,
            "blockquote" => inner.muted = true,
            "li" => out.words("• ", style),
            "a" => {
                inner.link = attribute(tag.attributes, "href")
                    .and_then(|address| out.rich.link(&address))
                    .or(style.link)
            }
            _ => {}
        }
        // Deeper than any real letter; what is inside keeps the last style.
        if open.len() < 512 {
            open.push((tag.name, inner));
        }
    }
    out.rich
}

/// Plain text, with its web addresses made into links.
pub fn plain(text: &str) -> Rich {
    let mut rich = Rich::default();
    let text = visible(&text.replace("\r\n", "\n"));
    let mut rest = text.trim_end();
    while let Some(at) = ["http://", "https://"]
        .iter()
        .filter_map(|start| rest.find(start))
        .min()
    {
        rich.push(&rest[..at], Style::default());
        rest = &rest[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "<>\"".contains(c))
            .unwrap_or(rest.len());
        let address = rest[..end].trim_end_matches(['.', ',', ';', ':', ')', ']', '!', '?', '\'']);
        let link = rich.link(address);
        rich.push(
            address,
            Style {
                link,
                ..Style::default()
            },
        );
        rest = &rest[address.len()..];
    }
    rich.push(rest, Style::default());
    rich
}

fn host(address: &str) -> Option<String> {
    let after = address.split_once("://")?.1;
    let host = after.split(['/', '?', '#', '\\']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    Some(host.trim_start_matches("www.").to_ascii_lowercase())
}

/// The words look like one website but the link goes to another.
pub fn misleading(words: &str, address: &str) -> bool {
    let words = words.trim();
    if words.contains(char::is_whitespace) {
        // In a sentence only a full address counts: "Node.js" is not a website.
        return words
            .split_whitespace()
            .filter(|word| word.contains("://"))
            .any(|word| misleading(word.trim_end_matches(['.', ',', ')', '!', '?']), address));
    }
    let shown = if words.contains("://") {
        host(words)
    } else {
        host(&format!("http://{words}")).filter(|host| {
            let end = host.rsplit('.').next().unwrap_or_default();
            host.contains('.') && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())
        })
    };
    match (shown, host(address)) {
        (Some(shown), Some(real)) => real != shown && !real.ends_with(&format!(".{shown}")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_hidden_words_and_pictures_stay_out() {
        let rich = read(
            r#"<html><head><title>T</title><style>p{color:red}</style></head><body onload="x()">
            <div style="display: none">Secret <div>preview</div> text</div>
            <SCRIPT>alert("<p>no</p>")</SCRIPT><p>Hello&nbsp;<b>Marie</b>,</p>
            <img src="https://track.example/p.gif" alt="Our &amp; logo"><img src=x>
            <p>5 &lt; 6 &amp; caf&eacute; &#8364;</p></body></html>"#,
        );
        assert_eq!(rich.text(), "Hello Marie,\n\nOur & logo\n\n5 < 6 & café €");
        assert_eq!(rich.pictures, 2);
        assert!(rich
            .spans
            .iter()
            .any(|span| span.text == "Marie" && span.style.bold));
    }

    #[test]
    fn only_web_and_mail_links_survive() {
        let rich = read(
            "<a href='javascript:alert(1)'>a</a> <a href=\"https://ex.fr/?a=1&amp;b=2\">b</a> \
             <a href=file:///c:/x.exe>c</a> <a href=' MAILTO:x@y.fr '>d</a> <a href='\\\\host\\x'>e</a>",
        );
        assert_eq!(rich.links, ["https://ex.fr/?a=1&b=2", "MAILTO:x@y.fr"]);
        assert_eq!(rich.text(), "a b c d e");
        let linked: Vec<_> = rich
            .spans
            .iter()
            .filter(|s| s.style.link.is_some())
            .collect();
        assert_eq!(linked.len(), 2);
        assert_eq!(linked[0].text, "b");
    }

    #[test]
    fn broken_html_still_ends() {
        for html in [
            "<",
            "<a",
            "<a href=\"x",
            "<!--",
            "<script>x",
            "a < b",
            "</",
            "<p style='display:none",
            "&",
            "&#xffffffff;",
            "&#0;x",
            "<é>",
            "<a =\"",
            "<a href",
            "<table><td>1<td>2",
        ] {
            read(html);
        }
        assert_eq!(read("a < b").text(), "a < b");
        assert_eq!(read("Tom & Jerry &amp; co").text(), "Tom & Jerry & co");
        assert_eq!(read("<td>1<td>2").text(), "1 2");
        let deep = "<div>".repeat(100_000) + "x";
        assert_eq!(read(&deep).text(), "x");
        read(&"<a href=\"".repeat(2_000));
        read(&"<script>".repeat(100_000));
    }

    #[test]
    fn lists_and_lines_keep_their_shape() {
        let rich =
            read("<h1>Trip</h1><ul><li>Tent</li><li>Map</li></ul>One<br>two<br><br><br>three");
        assert_eq!(rich.text(), "Trip\n\n• Tent\n• Map\n\nOne\ntwo\n\nthree");
        assert_eq!(read("<pre>a\n  b</pre>c").text(), "a\n  b\n\nc");
    }

    #[test]
    fn plain_text_links_end_before_punctuation() {
        let rich = plain("See https://ex.fr/a. Or (http://b.fr)\r\nBye");
        assert_eq!(rich.links, ["https://ex.fr/a", "http://b.fr"]);
        assert_eq!(rich.text(), "See https://ex.fr/a. Or (http://b.fr)\nBye");
    }

    #[test]
    fn links_that_pretend_are_noticed() {
        assert!(misleading("www.paypal.com", "https://paypal.com.evil.ru/x"));
        assert!(misleading(
            "https://bank.fr/login",
            "https://evil.ru/bank.fr"
        ));
        assert!(misleading("https://bank.fr", "https://bank.fr@evil.ru/"));
        assert!(misleading(
            "Log in at https://bank.fr now",
            "https://evil.ru/"
        ));
        assert!(!misleading("bank.fr", "https://www.bank.fr/login"));
        assert!(!misleading("bank.fr", "https://click.bank.fr/login"));
        assert!(!misleading("Log in", "https://anything.example"));
        assert!(!misleading("v1.2", "https://anything.example"));
    }

    #[test]
    fn a_link_in_several_styles_is_judged_whole() {
        let rich =
            read("<a href='https://evil.ru'>www.pay<b>pal</b>.com</a> <a href='http://b.fr'>b</a>");
        assert_eq!(rich.link_words(0), "www.paypal.com");
        assert_eq!(rich.link_words(1), "b");
        assert!(misleading(&rich.link_words(0), &rich.links[0]));
    }

    #[test]
    fn a_link_cannot_end_the_quotes_around_it() {
        let rich = read("<a href='https://ex.fr/\"--x'>a</a>");
        assert_eq!(rich.links, ["https://ex.fr/%22--x"]);
    }

    #[test]
    fn direction_tricks_are_removed() {
        assert_eq!(one_line("in\u{202e}voice\u{200b}\r\n  x"), "invoice x");
    }
}
