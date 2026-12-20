use crate::builtin::execute_builtin;
use crate::protocol::{read_request, write_response, WorkerResponse};
use crate::ActionError;
use std::io;

pub fn run_builtin_worker() -> Result<(), ActionError> {
    let request = read_request(io::stdin().lock())?;
    let response = match execute_builtin(&request.action) {
        Ok(output) => WorkerResponse::Succeeded(output),
        Err(error) => WorkerResponse::Failed(error.to_string()),
    };
    write_response(io::stdout().lock(), &response)
}
