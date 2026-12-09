use std::io::{Read, Write};
use std::process::ExitCode;

use maat_protocol::VerifyRequest;

fn main() -> ExitCode {
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        let _ = writeln!(std::io::stderr(), "cannot read request: {e}");
        return ExitCode::FAILURE;
    }
    let request: VerifyRequest = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "invalid request: {e}");
            return ExitCode::FAILURE;
        }
    };
    let response = maat_plugin_architecture::verify(&request);
    match serde_json::to_string(&response) {
        Ok(json) if writeln!(std::io::stdout().lock(), "{json}").is_ok() => ExitCode::SUCCESS,
        Ok(_) | Err(_) => ExitCode::FAILURE,
    }
}
