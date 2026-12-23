//! Steam's own text format: `"name" "value"` or `"name" { ... }`.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Map(Vec<(String, Node)>);

#[derive(Debug, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Map(Map),
}

impl Map {
    fn node(&self, name: &str) -> Option<&Node> {
        // Steam changes capitals between versions.
        let found = self
            .0
            .iter()
            .find(|(own, _)| own.eq_ignore_ascii_case(name));
        found.map(|(_, node)| node)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.node(name)? {
            Node::Text(text) => Some(text),
            Node::Map(_) => None,
        }
    }

    pub fn map(&self, name: &str) -> Option<&Map> {
        match self.node(name)? {
            Node::Map(map) => Some(map),
            Node::Text(_) => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Node)> {
        self.0.iter().map(|(name, node)| (name.as_str(), node))
    }
}

/// `None` when the text is cut off or not in this format.
pub fn read(text: &str) -> Option<Map> {
    // Maps that are still open, each with the name it gets. No recursion, so a
    // strange file cannot use up the stack.
    let mut open = vec![(String::new(), Map::default())];
    let mut name: Option<String> = None;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            _ if letter.is_whitespace() || letter == '\u{feff}' => {}
            '/' if letters.peek() == Some(&'/') => {
                letters.by_ref().find(|letter| *letter == '\n');
            }
            '{' => open.push((name.take()?, Map::default())),
            '}' => {
                let (own, map) = open.pop()?;
                open.last_mut()?.1 .0.push((own, Node::Map(map)));
            }
            '"' => {
                let mut word = String::new();
                loop {
                    match letters.next()? {
                        '"' => break,
                        '\\' => match letters.next()? {
                            'n' => word.push('\n'),
                            't' => word.push('\t'),
                            other => word.push(other),
                        },
                        other => word.push(other),
                    }
                }
                match name.take() {
                    None => name = Some(word),
                    Some(own) => open.last_mut()?.1 .0.push((own, Node::Text(word))),
                }
            }
            _ => return None,
        }
    }
    let (_, map) = open.pop()?;
    (open.is_empty() && name.is_none()).then_some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_words_and_escapes_are_read() {
        let map = read(
            "// a comment\n\"AppState\"\n{\n\t\"name\"\t\t\"Portal \\\"2\\\"\"\n\t\"dir\" \"D:\\\\Games\"\n\t\"in\" { \"x\" \"1\" }\n}\n",
        )
        .unwrap();
        let app = map.map("appstate").unwrap();
        assert_eq!(app.text("Name"), Some("Portal \"2\""));
        assert_eq!(app.text("dir"), Some("D:\\Games"));
        assert_eq!(app.map("in").unwrap().text("x"), Some("1"));
        assert_eq!(app.text("in"), None);
    }

    #[test]
    fn a_broken_file_is_not_half_read() {
        for broken in ["\"a\" {", "}", "\"a", "\"a\"", "{ }", "a b", "\"a\" { } }"] {
            assert_eq!(read(broken), None, "{broken}");
        }
        assert!(read("").is_some());
        // Deep, but no crash.
        assert_eq!(read(&"\"a\" {".repeat(200_000)), None);
    }
}
