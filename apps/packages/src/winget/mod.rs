mod parse;

pub use parse::{
    parse_list_output, parse_operation_output, parse_search_output, parse_show_output,
};

use crate::consent::{verify_consent, ConsentDecision, ConsentPrompt};
use crate::error::SourceError;
use crate::model::{Operation, OperationReport, Package, PackageDetails};
use crate::process::{CallControl, CancellationToken, CommandOutput, CommandRunner};
use crate::source::SourceAdapter;
use std::time::Duration;

pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(30);

pub struct WingetAdapter<R> {
    runner: R,
    read_control: CallControl,
}

impl<R: CommandRunner> WingetAdapter<R> {
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            read_control: CallControl::new(DEFAULT_READ_TIMEOUT, CancellationToken::new()),
        }
    }

    pub fn with_read_timeout(mut self, timeout: Duration) -> Self {
        self.read_control = CallControl::new(timeout, self.read_control.cancellation().clone());
        self
    }

    pub fn cancellation_token(&self) -> CancellationToken {
        self.read_control.cancellation().clone()
    }

    pub fn into_runner(self) -> R {
        self.runner
    }

    fn run(
        &mut self,
        operation: &'static str,
        args: &[String],
        control: Option<&CallControl>,
    ) -> Result<CommandOutput, SourceError> {
        self.runner
            .run("winget", args, control)
            .map_err(|error| map_run_error(operation, control, error))
    }

    fn run_checked(
        &mut self,
        operation: &'static str,
        args: &[String],
    ) -> Result<CommandOutput, SourceError> {
        let control = self.read_control.clone();
        let output = self.run(operation, args, Some(&control))?;
        if output.success {
            return Ok(output);
        }
        Err(SourceError::CommandFailed {
            operation,
            code: output.code,
            message: command_message(&output),
        })
    }

    fn validate_package_source(details: &PackageDetails) -> Result<(), SourceError> {
        if details.package.source.eq_ignore_ascii_case("winget") {
            Ok(())
        } else {
            Err(SourceError::InvalidInput(
                "package source must be winget".to_owned(),
            ))
        }
    }

    fn validate_packages(packages: &[Package]) -> Result<(), SourceError> {
        if packages
            .iter()
            .all(|package| package.source.eq_ignore_ascii_case("winget"))
        {
            Ok(())
        } else {
            Err(SourceError::Parse(
                "WinGet returned a package from an unexpected source".to_owned(),
            ))
        }
    }
}

impl<R: CommandRunner> SourceAdapter for WingetAdapter<R> {
    fn source(&self) -> &'static str {
        "winget"
    }

    fn list(&mut self) -> Result<Vec<Package>, SourceError> {
        let args = arguments(&["list", "--source", "winget", "--disable-interactivity"]);
        let output = self.run_checked("list", &args)?;
        let packages = parse_list_output(&output.stdout)?;
        Self::validate_packages(&packages)?;
        Ok(packages)
    }

    fn search(&mut self, query: &str) -> Result<Vec<Package>, SourceError> {
        validate_query(query)?;
        let args = arguments(&[
            "search",
            "--query",
            query,
            "--source",
            "winget",
            "--disable-interactivity",
        ]);
        let output = self.run_checked("search", &args)?;
        let packages = parse_search_output(&output.stdout)?;
        Self::validate_packages(&packages)?;
        Ok(packages)
    }

    fn show(&mut self, id: &str) -> Result<PackageDetails, SourceError> {
        let id = validate_id(id)?;
        let args = arguments(&[
            "show",
            "--id",
            id,
            "--exact",
            "--source",
            "winget",
            "--disable-interactivity",
        ]);
        let output = self.run_checked("show", &args)?;
        let details = parse_show_output(&output.stdout)?;
        Self::validate_package_source(&details)?;
        if !details.package.id.eq_ignore_ascii_case(id) {
            return Err(SourceError::Parse(format!(
                "show returned {} instead of {id}",
                details.package.id
            )));
        }
        Ok(details)
    }

    fn install(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        Self::validate_package_source(&package)?;
        let prompt = ConsentPrompt::for_install(&package)?;
        verify_consent(&prompt, &decision)?;
        let id = validate_id(&package.package.id)?;
        let version = validate_version(&prompt.version)?;
        let args = arguments(&[
            "install",
            "--id",
            id,
            "--exact",
            "--version",
            version,
            "--source",
            "winget",
            "--disable-interactivity",
        ]);
        let output = self.run("install", &args, None)?;
        Ok(parse_operation_output(
            Operation::Install,
            id,
            version,
            &output,
        ))
    }

    fn uninstall(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        Self::validate_package_source(&package)?;
        let prompt = ConsentPrompt::for_uninstall(&package)?;
        verify_consent(&prompt, &decision)?;
        let id = validate_id(&package.package.id)?;
        let version = validate_version(&prompt.version)?;
        let args = arguments(&[
            "uninstall",
            "--id",
            id,
            "--exact",
            "--version",
            version,
            "--source",
            "winget",
            "--disable-interactivity",
        ]);
        let output = self.run("uninstall", &args, None)?;
        Ok(parse_operation_output(
            Operation::Uninstall,
            id,
            version,
            &output,
        ))
    }
}

fn map_run_error(
    operation: &'static str,
    control: Option<&CallControl>,
    error: std::io::Error,
) -> SourceError {
    match error.kind() {
        std::io::ErrorKind::TimedOut => SourceError::Timeout { operation },
        std::io::ErrorKind::Interrupted if control.is_some_and(CallControl::is_cancelled) => {
            SourceError::Cancelled { operation }
        }
        _ => SourceError::CommandFailed {
            operation,
            code: None,
            message: error.to_string(),
        },
    }
}

fn arguments(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn validate_query(query: &str) -> Result<(), SourceError> {
    if query.trim().is_empty() {
        return Err(SourceError::InvalidInput(
            "search query is required".to_owned(),
        ));
    }
    if query.contains('\0') {
        return Err(SourceError::InvalidInput(
            "search query contains a null character".to_owned(),
        ));
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<&str, SourceError> {
    if id.is_empty() || id.len() > 256 {
        return Err(SourceError::InvalidInput(
            "package ID must contain 1 to 256 bytes".to_owned(),
        ));
    }
    if !id.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+' | '{' | '}')
    }) {
        return Err(SourceError::InvalidInput(
            "package ID contains unsupported characters".to_owned(),
        ));
    }
    if !(id.as_bytes()[0].is_ascii_alphanumeric() || id.starts_with('{')) {
        return Err(SourceError::InvalidInput(
            "package ID must start with a letter, number, or opening brace".to_owned(),
        ));
    }
    Ok(id)
}

fn validate_version(version: &str) -> Result<&str, SourceError> {
    if version.trim().is_empty() || version.len() > 128 {
        return Err(SourceError::InvalidInput(
            "package version must contain 1 to 128 bytes".to_owned(),
        ));
    }
    if version.starts_with('-') || version.chars().any(char::is_control) {
        return Err(SourceError::InvalidInput(
            "package version contains unsupported characters".to_owned(),
        ));
    }
    Ok(version)
}

fn command_message(output: &CommandOutput) -> String {
    let stderr = output.stderr.trim();
    if !stderr.is_empty() {
        return stderr.to_owned();
    }
    let stdout = output.stdout.trim();
    if !stdout.is_empty() {
        return stdout.to_owned();
    }
    "WinGet returned no error output".to_owned()
}
