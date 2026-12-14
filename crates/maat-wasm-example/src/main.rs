use std::io::{Read as _, Write as _};

fn main() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let Ok(text) = maat_wasm_example::respond(&input) else {
        std::process::exit(2);
    };
    let _ = writeln!(std::io::stdout().lock(), "{text}");
}
