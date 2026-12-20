use crate::model::{Approach, Operation, PackageRow, ParsedOutput};
use serde_json::{Map, Value};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ParseError {}

fn error(message: impl Into<String>) -> ParseError {
    ParseError(message.into())
}

pub fn parse_output(
    approach: Approach,
    operation: Operation,
    input: &str,
) -> Result<ParsedOutput, ParseError> {
    match approach {
        Approach::Cli => parse_cli(operation, input),
        Approach::Com | Approach::PowerShell | Approach::Index => {
            parse_structured(operation, input)
        }
        Approach::Rest => parse_rest(operation, input),
    }
}

pub fn parse_cli(operation: Operation, input: &str) -> Result<ParsedOutput, ParseError> {
    if operation.is_startup_proxy() {
        let lower = input.to_lowercase();
        if !lower.contains("usage") && !lower.contains("winget") {
            return Err(error("CLI startup proxy did not return help output"));
        }
        return Ok(ParsedOutput::new(
            Vec::new(),
            Some("cli-help".to_owned()),
            Some("startup only; no installer executed".to_owned()),
        ));
    }
    if operation == Operation::Show {
        return parse_cli_show(input);
    }
    parse_cli_table(operation, input)
}

fn parse_cli_show(input: &str) -> Result<ParsedOutput, ParseError> {
    let mut id = None;
    let mut name = None;
    let mut version = None;
    let mut publisher = None;
    let mut source = None;
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if let Some(found) = line.strip_prefix("Found ") {
            let open = found
                .rfind('[')
                .ok_or_else(|| error("CLI show Found line has no package ID"))?;
            if !found.ends_with(']') {
                return Err(error("CLI show Found line has an unterminated package ID"));
            }
            let found_id = found[open + 1..found.len() - 1].trim();
            if found_id.is_empty() {
                return Err(error("CLI show package ID is empty"));
            }
            id = Some(found_id.to_owned());
            let found_name = found[..open].trim();
            name = Some(if found_name.is_empty() {
                found_id.to_owned()
            } else {
                found_name.to_owned()
            });
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match normalize(key).as_str() {
            "version" if version.is_none() => version = Some(value.to_owned()),
            "publisher" => publisher = Some(value.to_owned()),
            "source" => source = Some(value.to_owned()),
            _ => {}
        }
    }
    let id = id.ok_or_else(|| error("CLI show output has no package identity"))?;
    let version = version.ok_or_else(|| error("CLI show output has no exact version"))?;
    let row = PackageRow {
        name: name.unwrap_or_else(|| id.clone()),
        id,
        available_version: version,
        publisher: publisher.unwrap_or_default(),
        source: source.unwrap_or_default(),
        ..PackageRow::default()
    };
    Ok(ParsedOutput::new(
        vec![row],
        None,
        Some("cli-show".to_owned()),
    ))
}

fn parse_cli_table(operation: Operation, input: &str) -> Result<ParsedOutput, ParseError> {
    let lower = input.to_lowercase();
    if lower.contains("no package found matching input criteria")
        || lower.contains("no installed package found matching input criteria")
        || (operation == Operation::CheckUpdates && lower.contains("no applicable upgrade"))
    {
        return Ok(ParsedOutput::new(
            Vec::new(),
            None,
            Some("cli-empty".to_owned()),
        ));
    }
    let lines: Vec<&str> = input.lines().collect();
    let header_index = lines
        .iter()
        .position(|line| {
            let columns = split_columns(line);
            has_column(&columns, "name")
                && has_column(&columns, "id")
                && has_column(&columns, "version")
        })
        .ok_or_else(|| error("CLI package table header is missing"))?;
    let header_line = lines[header_index];
    let headers = split_columns(header_line);
    let positions = column_positions(header_line);
    if positions.len() != headers.len() {
        return Err(error("CLI package table header is ambiguous"));
    }
    if operation == Operation::CheckUpdates && !has_column(&headers, "available") {
        return Err(error("CLI update table has no available-version column"));
    }
    let mut rows = Vec::new();
    for line in lines.iter().skip(header_index + 1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if rows.is_empty() {
                continue;
            }
            break;
        }
        if is_separator(trimmed) {
            continue;
        }
        if trimmed.starts_with("PS ") {
            break;
        }
        let values = row_values(line, &positions)?;
        let id = required_value(&headers, &values, "id")?;
        if id.chars().any(char::is_whitespace) {
            return Err(error("CLI package ID contains whitespace"));
        }
        let name = required_value(&headers, &values, "name")?;
        let version = optional_value(&headers, &values, "version").unwrap_or_default();
        let available = optional_value(&headers, &values, "available").unwrap_or_default();
        let source = optional_value(&headers, &values, "source").unwrap_or_default();
        let (current_version, available_version) = match operation {
            Operation::Search => (String::new(), version),
            Operation::ListInstalled | Operation::CheckUpdates => (version, available),
            _ => return Err(error("unsupported CLI table operation")),
        };
        rows.push(PackageRow {
            id,
            name,
            current_version,
            available_version,
            source,
            update_available: (operation == Operation::CheckUpdates).then_some(true),
            ..PackageRow::default()
        });
    }
    Ok(ParsedOutput::new(rows, None, Some("cli-table".to_owned())))
}

fn parse_structured(operation: Operation, input: &str) -> Result<ParsedOutput, ParseError> {
    let value: Value = serde_json::from_str(input).map_err(|parse_error| {
        error(format!(
            "structured output is not valid JSON: {parse_error}"
        ))
    })?;
    let (rows_value, proxy, detail) = structured_envelope(&value)?;
    if operation.is_startup_proxy() {
        if let Some(rows) = rows_value.as_array() {
            if !rows.is_empty() {
                return Err(error("startup proxy returned package rows"));
            }
        }
        return Ok(ParsedOutput::new(
            Vec::new(),
            Some(proxy.unwrap_or_else(|| "structured-startup".to_owned())),
            detail.or_else(|| Some("startup only; no installer executed".to_owned())),
        ));
    }
    let values = rows_value
        .as_array()
        .ok_or_else(|| error("structured output rows are not an array"))?;
    let mut rows = Vec::new();
    for value in values {
        let object = value
            .as_object()
            .ok_or_else(|| error("structured package row is not an object"))?;
        let row = structured_row(object, operation)?;
        if operation == Operation::CheckUpdates && row.update_available == Some(false) {
            continue;
        }
        rows.push(row);
    }
    if operation == Operation::Show
        && (rows.is_empty() || rows.iter().any(|row| row.available_version.is_empty()))
    {
        return Err(error(
            "structured show output has no exact available version",
        ));
    }
    Ok(ParsedOutput::new(rows, proxy, detail))
}

fn structured_envelope(
    value: &Value,
) -> Result<(Value, Option<String>, Option<String>), ParseError> {
    if let Some(array) = value.as_array() {
        return Ok((Value::Array(array.clone()), None, None));
    }
    let object = value
        .as_object()
        .ok_or_else(|| error("structured output is not an object or array"))?;
    if let Some(rows) = field(object, &["rows"]) {
        let proxy = field(object, &["proxy"]).and_then(value_string);
        let detail = field(object, &["detail"]).and_then(value_string);
        return Ok((rows.clone(), proxy, detail));
    }
    if field(object, &["id", "packageidentifier", "packageid"]).is_some() {
        return Ok((Value::Array(vec![value.clone()]), None, None));
    }
    Err(error("structured output has no rows envelope"))
}

fn structured_row(
    object: &Map<String, Value>,
    operation: Operation,
) -> Result<PackageRow, ParseError> {
    let id = field(object, &["id", "packageidentifier", "packageid"])
        .and_then(value_string)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| error("structured package row has no ID"))?;
    let nested_locale = field(object, &["defaultlocale", "locale"]).and_then(Value::as_object);
    let nested_available =
        field(object, &["defaultinstallversion", "availableversion"]).and_then(Value::as_object);
    let nested_current = field(object, &["installedversion"]).and_then(Value::as_object);
    let name = field(object, &["name", "packagename", "displayname"])
        .and_then(value_string)
        .or_else(|| {
            nested_locale
                .and_then(|locale| field(locale, &["packagename", "name"]))
                .and_then(value_string)
        })
        .unwrap_or_else(|| id.clone());
    let publisher = field(object, &["publisher"])
        .and_then(value_string)
        .or_else(|| {
            nested_locale
                .and_then(|locale| field(locale, &["publisher"]))
                .and_then(value_string)
        })
        .or_else(|| {
            nested_available
                .and_then(|version| field(version, &["publisher"]))
                .and_then(value_string)
        })
        .unwrap_or_default();
    let source = field(object, &["source", "sourcename"])
        .and_then(value_string)
        .or_else(|| {
            nested_available
                .and_then(|version| field(version, &["source", "sourcename"]))
                .and_then(value_string)
        })
        .unwrap_or_default();
    let version_value =
        field(object, &["availableversion", "version", "packageversion"]).or_else(|| {
            nested_available.and_then(|version| field(version, &["version", "packageversion"]))
        });
    let available_version = value_string(version_value.unwrap_or(&Value::Null))
        .or_else(|| first_version(object))
        .unwrap_or_default();
    let current_version = field(object, &["currentversion", "installedversion"])
        .and_then(value_string)
        .or_else(|| {
            nested_current
                .and_then(|version| field(version, &["version"]))
                .and_then(value_string)
        })
        .unwrap_or_default();
    let update_available = field(object, &["updateavailable", "isupdateavailable"])
        .map(|value| value_bool(value).ok_or_else(|| error("update_available is not boolean")))
        .transpose()?;
    if operation == Operation::CheckUpdates && update_available.is_none() {
        return Err(error("update row has no explicit update_available flag"));
    }
    let available_version = if operation == Operation::ListInstalled && available_version.is_empty()
    {
        field(object, &["version"])
            .and_then(value_string)
            .unwrap_or_default()
    } else {
        available_version
    };
    Ok(PackageRow {
        id,
        name,
        current_version,
        available_version,
        source,
        publisher,
        update_available,
    })
}

fn first_version(object: &Map<String, Value>) -> Option<String> {
    let versions = field(object, &["versions", "availableversions"])?.as_array()?;
    versions.iter().find_map(|value| {
        if let Some(text) = value_string(value) {
            return Some(text);
        }
        let object = value.as_object()?;
        field(object, &["packageversion", "version"]).and_then(value_string)
    })
}

fn parse_rest(operation: Operation, input: &str) -> Result<ParsedOutput, ParseError> {
    let value: Value = serde_json::from_str(input)
        .map_err(|parse_error| error(format!("REST output is not valid JSON: {parse_error}")))?;
    if operation.is_startup_proxy() {
        if !value.is_object() && !value.is_array() {
            return Err(error("REST startup proxy returned a scalar"));
        }
        return Ok(ParsedOutput::new(
            Vec::new(),
            Some("rest-information".to_owned()),
            Some("read-only information endpoint; no installer executed".to_owned()),
        ));
    }
    if operation == Operation::Show {
        let rows = rest_show_rows(&value, 0)?;
        if rows.is_empty() || rows.iter().any(|row| row.available_version.is_empty()) {
            return Err(error(
                "REST show output contains no exact available version",
            ));
        }
        return Ok(ParsedOutput::new(
            rows,
            None,
            Some("rest-package-manifest".to_owned()),
        ));
    }
    let values = rest_search_values(&value, 0)
        .ok_or_else(|| error("REST output has no recognized search result array"))?;
    let mut rows = Vec::new();
    for value in values {
        let object = value
            .as_object()
            .ok_or_else(|| error("REST package row is not an object"))?;
        rows.push(structured_row(object, operation)?);
    }
    Ok(ParsedOutput::new(
        rows,
        None,
        Some("rest-manifest-search".to_owned()),
    ))
}

fn rest_search_values(value: &Value, depth: usize) -> Option<Vec<Value>> {
    if depth > 8 {
        return None;
    }
    if let Some(array) = value.as_array() {
        return Some(array.clone());
    }
    let object = value.as_object()?;
    if let Some(rows) = field(object, &["rows"]) {
        return rows.as_array().cloned();
    }
    for key in ["items", "results", "matches", "packagemanifests", "data"] {
        if let Some(value) = field(object, &[key]) {
            if let Some(array) = value.as_array() {
                return Some(array.clone());
            }
            if let Some(found) = rest_search_values(value, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

fn rest_show_rows(value: &Value, depth: usize) -> Result<Vec<PackageRow>, ParseError> {
    if depth > 8 {
        return Err(error("REST show nesting is too deep"));
    }
    if let Some(array) = value.as_array() {
        let mut rows = Vec::new();
        for value in array {
            rows.extend(rest_show_rows(value, depth + 1)?);
        }
        return Ok(rows);
    }
    let object = value
        .as_object()
        .ok_or_else(|| error("REST show output is not an object"))?;
    if field(object, &["packageidentifier", "packageid", "id"]).is_some() {
        if let Some(version) = field(object, &["versions"])
            .and_then(Value::as_array)
            .and_then(|versions| versions.first())
        {
            let mut merged = object.clone();
            if let Some(version_object) = version.as_object() {
                for (key, value) in version_object {
                    merged.insert(key.clone(), value.clone());
                }
            } else {
                merged.insert("available_version".to_owned(), version.clone());
            }
            return Ok(vec![structured_row(&merged, Operation::Show)?]);
        }
        return Ok(vec![structured_row(object, Operation::Show)?]);
    }
    for key in ["data", "packagemanifest", "manifest"] {
        if let Some(value) = field(object, &[key]) {
            return rest_show_rows(value, depth + 1);
        }
    }
    Err(error("REST show output has no package manifest"))
}

fn field<'a>(object: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    object.iter().find_map(|(key, value)| {
        let normalized = normalize(key);
        names
            .iter()
            .any(|name| normalized == normalize(name))
            .then_some(value)
    })
}

fn value_string(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Object(object) => {
            field(object, &["version", "packageversion"]).and_then(value_string)
        }
        _ => None,
    }
}

fn value_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::Number(value) => value.as_i64().map(|value| value != 0),
        Value::String(value) => match value.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn has_column(columns: &[String], name: &str) -> bool {
    columns
        .iter()
        .any(|column| normalize(column) == normalize(name))
}

fn column_positions(line: &str) -> Vec<usize> {
    let mut positions = Vec::new();
    let mut in_column = false;
    for (index, character) in line.char_indices() {
        if character.is_whitespace() {
            in_column = false;
        } else {
            if !in_column {
                positions.push(index);
            }
            in_column = true;
        }
    }
    positions
}

fn row_values(line: &str, positions: &[usize]) -> Result<Vec<String>, ParseError> {
    let values = split_columns(line);
    let mut aligned = vec![String::new(); positions.len()];
    let mut search_start = 0;
    let mut previous_column = None;
    for value in values {
        let relative_start = line[search_start..]
            .find(&value)
            .ok_or_else(|| error("CLI table value is not preserved in row"))?;
        let start = search_start + relative_start;
        let end = start + value.len();
        search_start = end;
        let mut assigned = None;
        for (index, header_start) in positions.iter().enumerate() {
            let region_end = positions.get(index + 1).copied().unwrap_or(line.len());
            if start >= *header_start && end <= region_end {
                assigned = Some(index);
                break;
            }
        }
        let column = assigned.ok_or_else(|| error("CLI table value crosses column boundaries"))?;
        if previous_column.is_some_and(|previous| column <= previous) {
            return Err(error("CLI table values are duplicated or out of order"));
        }
        aligned[column] = value;
        previous_column = Some(column);
    }
    Ok(aligned)
}

fn split_columns(line: &str) -> Vec<String> {
    let mut columns = Vec::new();
    let mut current = String::new();
    let mut gap = 0;
    for character in line.trim().chars() {
        if character.is_whitespace() {
            gap += 1;
            if character == '\t' {
                gap = 2;
            }
            if gap >= 2 && !current.is_empty() {
                columns.push(std::mem::take(&mut current));
            }
        } else {
            if gap == 1 && !current.is_empty() {
                current.push(' ');
            }
            current.push(character);
            gap = 0;
        }
    }
    if !current.is_empty() {
        columns.push(current);
    }
    columns
}

fn is_separator(line: &str) -> bool {
    line.contains('-')
        && line
            .chars()
            .all(|character| character == '-' || character == ' ')
}

fn required_value(headers: &[String], values: &[String], name: &str) -> Result<String, ParseError> {
    optional_value(headers, values, name)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| error(format!("CLI table row is missing {name}")))
}

fn optional_value(headers: &[String], values: &[String], name: &str) -> Option<String> {
    let index = headers
        .iter()
        .position(|header| normalize(header) == normalize(name))?;
    values
        .get(index)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

impl ParsedOutput {
    pub fn new(rows: Vec<PackageRow>, proxy: Option<String>, detail: Option<String>) -> Self {
        let result_hash = hash_rows(&rows);
        Self {
            rows,
            result_hash,
            proxy,
            detail,
        }
    }
}

pub fn hash_rows(rows: &[PackageRow]) -> String {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|left, right| {
        (
            &left.id,
            &left.current_version,
            &left.available_version,
            &left.source,
        )
            .cmp(&(
                &right.id,
                &right.current_version,
                &right.available_version,
                &right.source,
            ))
    });
    let mut hash = 0xcbf29ce484222325_u64;
    for row in &sorted {
        for value in [
            row.id.as_str(),
            row.current_version.as_str(),
            row.available_version.as_str(),
            row.source.as_str(),
        ] {
            hash_field(&mut hash, value.as_bytes());
        }
    }
    format!("{hash:016x}")
}

fn hash_field(hash: &mut u64, value: &[u8]) {
    for byte in (value.len() as u64).to_le_bytes().iter().chain(value) {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}
