use crate::files::FileError;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct XmlNode {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attributes: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }
}

pub(super) fn parse(input: &str) -> Result<XmlNode, FileError> {
    if input.len() > 1024 * 1024 {
        return Err(FileError("stack.xml exceeds 1 MiB".to_owned()));
    }
    let mut stack = vec![XmlNode::new("#document")];
    let mut cursor = 0;
    let mut nodes = 0;
    while let Some(relative) = input[cursor..].find('<') {
        let start = cursor + relative;
        if input[start..].starts_with("<!--") {
            let end = input[start + 4..]
                .find("-->")
                .map(|offset| start + 4 + offset + 3)
                .ok_or_else(|| FileError("unterminated XML comment".to_owned()))?;
            cursor = end;
            continue;
        }
        if input[start..].starts_with("<?") {
            let end = input[start + 2..]
                .find("?>")
                .map(|offset| start + 2 + offset + 2)
                .ok_or_else(|| FileError("unterminated XML declaration".to_owned()))?;
            cursor = end;
            continue;
        }
        if input[start..].starts_with("<!") {
            return Err(FileError(
                "XML doctype and declaration subsets are not supported".to_owned(),
            ));
        }
        let end = tag_end(input, start + 1)
            .ok_or_else(|| FileError("unterminated XML tag".to_owned()))?;
        let inner = &input[start + 1..end];
        cursor = end + 1;
        if let Some(closing) = inner.strip_prefix('/') {
            let name = closing.trim();
            let node = stack
                .pop()
                .ok_or_else(|| FileError("unexpected XML closing tag".to_owned()))?;
            if node.name != name || stack.is_empty() {
                return Err(FileError(format!("mismatched XML closing tag: {name}")));
            }
            let parent = stack.last_mut().expect("document root remains");
            parent.children.push(node);
            continue;
        }
        let (node, self_closing) = parse_start(inner)?;
        nodes += 1;
        if nodes > 10_000 {
            return Err(FileError("stack.xml exceeds 10000 elements".to_owned()));
        }
        if self_closing {
            stack
                .last_mut()
                .expect("document root remains")
                .children
                .push(node);
        } else {
            if stack.len() >= 16 {
                return Err(FileError("stack.xml exceeds 16 nesting levels".to_owned()));
            }
            stack.push(node);
        }
    }
    if stack.len() != 1 {
        return Err(FileError("stack.xml has unclosed elements".to_owned()));
    }
    Ok(stack.pop().expect("document root remains"))
}

fn tag_end(input: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, character) in input[start..].char_indices() {
        match (quote, character) {
            (Some(current), value) if current == value => quote = None,
            (None, '\'' | '"') => quote = Some(character),
            (None, '>') => return Some(start + offset),
            _ => {}
        }
    }
    None
}

fn parse_start(inner: &str) -> Result<(XmlNode, bool), FileError> {
    let mut inner = inner.trim();
    let self_closing = inner.ends_with('/');
    if self_closing {
        inner = inner[..inner.len() - 1].trim_end();
    }
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let name = &inner[..name_end];
    if name.is_empty() {
        return Err(FileError("XML element has no name".to_owned()));
    }
    let mut node = XmlNode::new(name);
    let mut cursor = name_end;
    let bytes = inner.as_bytes();
    while cursor < bytes.len() {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor == bytes.len() {
            break;
        }
        let name_start = cursor;
        while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() && bytes[cursor] != b'='
        {
            cursor += 1;
        }
        let attribute_name = &inner[name_start..cursor];
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor == bytes.len() || bytes[cursor] != b'=' {
            return Err(FileError(format!(
                "XML attribute {attribute_name} has no value"
            )));
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor == bytes.len() || !matches!(bytes[cursor], b'\'' | b'"') {
            return Err(FileError(format!(
                "XML attribute {attribute_name} is not quoted"
            )));
        }
        let quote = bytes[cursor];
        cursor += 1;
        let value_start = cursor;
        while cursor < bytes.len() && bytes[cursor] != quote {
            cursor += 1;
        }
        if cursor == bytes.len() {
            return Err(FileError(format!(
                "XML attribute {attribute_name} is unterminated"
            )));
        }
        let value = decode_entities(&inner[value_start..cursor])?;
        cursor += 1;
        if node
            .attributes
            .insert(attribute_name.to_owned(), value)
            .is_some()
        {
            return Err(FileError(format!(
                "duplicate XML attribute: {attribute_name}"
            )));
        }
    }
    Ok((node, self_closing))
}

fn decode_entities(value: &str) -> Result<String, FileError> {
    let mut output = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '&' {
            output.push(character);
            continue;
        }
        let mut entity = String::new();
        let mut terminated = false;
        for next in characters.by_ref() {
            if next == ';' {
                terminated = true;
                break;
            }
            entity.push(next);
            if entity.len() > 16 {
                return Err(FileError("XML entity is too long".to_owned()));
            }
        }
        if !terminated {
            return Err(FileError("unterminated XML entity".to_owned()));
        }
        match entity.as_str() {
            "amp" => output.push('&'),
            "lt" => output.push('<'),
            "gt" => output.push('>'),
            "quot" => output.push('"'),
            "apos" => output.push('\''),
            value => {
                let code = if let Some(hex) = value.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16)
                } else if let Some(decimal) = value.strip_prefix('#') {
                    decimal.parse::<u32>()
                } else {
                    return Err(FileError(format!("unknown XML entity: &{entity};")));
                }
                .ok()
                .and_then(char::from_u32)
                .ok_or_else(|| FileError("invalid numeric XML entity".to_owned()))?;
                output.push(code);
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_self_closing_layers_and_entities() {
        let root = parse(
            "<?xml version=\"1.0\"?><image w=\"2\" h=\"3\"><stack><layer name=\"A &amp; B\" src=\"data/a.png\" /><layer name=\"&#65;\" /></stack></image>",
        )
        .unwrap();
        let image = &root.children[0];
        assert_eq!(image.attribute("w"), Some("2"));
        assert_eq!(
            image.children[0].children[0].attribute("name"),
            Some("A & B")
        );
        assert_eq!(image.children[0].children[1].attribute("name"), Some("A"));
    }

    #[test]
    fn rejects_mismatched_tags_and_doctypes() {
        assert!(parse("<image><stack></image>").is_err());
        assert!(parse("<!DOCTYPE image><image />").is_err());
        assert!(parse("<image a=\"&unknown;\" />").is_err());
    }
}
