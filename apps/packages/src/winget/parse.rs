use crate::error::SourceError;
use crate::model::{Operation, OperationReport, OperationStatus, Package, PackageDetails};
use crate::process::CommandOutput;

#[derive(Clone, Copy)]
enum Section {
    None,
    Installer,
    Dependencies,
}

pub fn parse_list_output(output: &str) -> Result<Vec<Package>, SourceError> {
    parse_package_table(output)
}

pub fn parse_search_output(output: &str) -> Result<Vec<Package>, SourceError> {
    parse_package_table(output)
}

fn parse_package_table(output: &str) -> Result<Vec<Package>, SourceError> {
    if is_no_results(output) {
        return Ok(Vec::new());
    }
    let lines: Vec<&str> = output.lines().collect();
    let header_index = lines
        .iter()
        .position(|line| {
            let columns = split_columns(line);
            has_column(&columns, "name")
                && has_column(&columns, "id")
                && has_column(&columns, "version")
        })
        .ok_or_else(|| SourceError::Parse("package table header is missing".to_owned()))?;
    let header_line = lines[header_index];
    let headers = split_columns(header_line);
    let positions = column_positions(header_line);
    if positions.len() != headers.len() {
        return Err(SourceError::Parse(
            "package table header is ambiguous".to_owned(),
        ));
    }
    let mut packages = Vec::new();
    for line in lines.iter().skip(header_index + 1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if packages.is_empty() {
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
        let values = row_values(line, &headers, &positions)?;
        let id = required_value(&headers, &values, "id")?;
        if id.chars().any(char::is_whitespace) {
            return Err(SourceError::Parse(format!(
                "package ID contains whitespace: {id:?}"
            )));
        }
        let name = required_value(&headers, &values, "name")?;
        let version = optional_value(&headers, &values, "version");
        let available_version = optional_value(&headers, &values, "available");
        let source = match optional_value(&headers, &values, "source") {
            Some(source) => source,
            None if has_column(&headers, "source") => {
                return Err(SourceError::Parse("table row is missing source".to_owned()));
            }
            None => "winget".to_owned(),
        };
        let mut package = Package::new(id, name, source);
        package.version = version;
        package.available_version = available_version;
        packages.push(package);
    }
    Ok(packages)
}

fn is_no_results(output: &str) -> bool {
    let output = output.to_lowercase();
    output.contains("no package found matching input criteria")
        || output.contains("no installed package found matching input criteria")
}

fn is_separator(line: &str) -> bool {
    !line.is_empty()
        && line
            .chars()
            .all(|character| character == '-' || character == ' ')
}

fn has_column(columns: &[String], name: &str) -> bool {
    columns
        .iter()
        .any(|column| column.eq_ignore_ascii_case(name))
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

fn row_values(
    line: &str,
    headers: &[String],
    positions: &[usize],
) -> Result<Vec<String>, SourceError> {
    let values = split_columns(line);
    let mut aligned = vec![String::new(); headers.len()];
    let mut search_start = 0;
    let mut previous_column = None;
    for value in values {
        let relative_start = line[search_start..].find(&value).ok_or_else(|| {
            SourceError::Parse(format!("table value is not preserved in row: {value:?}"))
        })?;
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
        let column = assigned.ok_or_else(|| {
            SourceError::Parse(format!("table value crosses column boundaries: {value:?}"))
        })?;
        if previous_column.is_some_and(|previous| column <= previous) {
            return Err(SourceError::Parse(
                "table values are duplicated or out of order".to_owned(),
            ));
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

fn column_index(headers: &[String], name: &str) -> Option<usize> {
    headers
        .iter()
        .position(|header| header.eq_ignore_ascii_case(name))
}

fn required_value(
    headers: &[String],
    values: &[String],
    name: &str,
) -> Result<String, SourceError> {
    optional_value(headers, values, name)
        .ok_or_else(|| SourceError::Parse(format!("table row is missing {name}")))
}

fn optional_value(headers: &[String], values: &[String], name: &str) -> Option<String> {
    column_index(headers, name).and_then(|index| {
        values
            .get(index)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

pub fn parse_show_output(output: &str) -> Result<PackageDetails, SourceError> {
    let mut found = 0;
    let mut id = None;
    let mut name = None;
    let mut version = None;
    let mut publisher = None;
    let mut description = None;
    let mut homepage = None;
    let mut license = None;
    let mut installer_type = None;
    let mut installer_sha256 = None;
    let mut dependencies = Vec::new();
    let mut section = Section::None;
    let mut pending_dependency = None;
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Found ") {
            found += 1;
            if found > 1 {
                return Err(SourceError::Parse(
                    "show output contains multiple packages".to_owned(),
                ));
            }
            let (found_name, found_id) = parse_found(rest)?;
            name = Some(found_name);
            id = Some(found_id);
            section = Section::None;
            continue;
        }
        if line == "Installer:" {
            section = Section::Installer;
            continue;
        }
        if line == "Dependencies:" {
            section = Section::Dependencies;
            continue;
        }
        if matches!(section, Section::Dependencies) {
            if let Some(kind) = line
                .strip_prefix("- ")
                .and_then(|value| value.strip_suffix(':'))
            {
                pending_dependency = Some(kind.to_owned());
                continue;
            }
            if let Some(kind) = pending_dependency.take() {
                dependencies.push(format!("{kind}: {line}"));
                continue;
            }
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            match key {
                "Version" if version.is_none() => version = nonempty(value),
                "Publisher" => publisher = nonempty(value),
                "Description" => description = nonempty(value),
                "Homepage" => homepage = nonempty(value),
                "License" => license = nonempty(value),
                "Type" if matches!(section, Section::Installer) => {
                    installer_type = nonempty(value);
                }
                "SHA256" if matches!(section, Section::Installer) => {
                    installer_sha256 = nonempty(value);
                }
                _ => {}
            }
        }
    }
    let id =
        id.ok_or_else(|| SourceError::Parse("show output has no package identity".to_owned()))?;
    let name = name.unwrap_or_else(|| id.clone());
    let version = version.ok_or_else(|| {
        SourceError::Parse("show output does not contain an exact version".to_owned())
    })?;
    let mut package = Package::new(id, name, "winget".to_owned());
    package.publisher = publisher;
    package.version = Some(version);
    let mut details = PackageDetails::new(package);
    details.description = description;
    details.homepage = homepage;
    details.license = license;
    details.installer_type = installer_type;
    details.installer_sha256 = installer_sha256;
    details.dependencies = dependencies;
    Ok(details)
}

fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn parse_found(line: &str) -> Result<(String, String), SourceError> {
    let open = line
        .rfind('[')
        .ok_or_else(|| SourceError::Parse("Found line does not contain a package ID".to_owned()))?;
    if !line.ends_with(']') {
        return Err(SourceError::Parse(
            "Found line has an unterminated package ID".to_owned(),
        ));
    }
    let id = line[open + 1..line.len() - 1].trim();
    if id.is_empty() {
        return Err(SourceError::Parse("package ID is empty".to_owned()));
    }
    let name = line[..open].trim();
    Ok((
        if name.is_empty() { id } else { name }.to_owned(),
        id.to_owned(),
    ))
}

pub fn parse_operation_output(
    operation: Operation,
    package_id: &str,
    version: &str,
    output: &CommandOutput,
) -> OperationReport {
    let combined = format!("{}\n{}", output.stdout, output.stderr);
    let lower = combined.to_lowercase();
    let success_marker = match operation {
        Operation::Install | Operation::Update => "successfully installed",
        Operation::Uninstall => "successfully uninstalled",
    };
    let status = if !output.success {
        OperationStatus::ReportedFailure
    } else if lower.contains(success_marker) {
        OperationStatus::ReportedSuccess
    } else {
        OperationStatus::Unknown
    };
    let message = match status {
        OperationStatus::ReportedSuccess => combined
            .lines()
            .find(|line| line.to_lowercase().contains(success_marker)),
        OperationStatus::ReportedFailure => {
            last_nonempty(&output.stderr).or_else(|| last_nonempty(&output.stdout))
        }
        OperationStatus::Unknown => last_nonempty(&combined),
    }
    .unwrap_or(match status {
        OperationStatus::ReportedFailure => "WinGet command failed",
        _ => "WinGet returned no operation status",
    })
    .to_owned();
    OperationReport {
        operation,
        package_id: package_id.to_owned(),
        version: version.to_owned(),
        status,
        message,
        exit_code: output.code,
    }
}

fn last_nonempty(output: &str) -> Option<&str> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
}
