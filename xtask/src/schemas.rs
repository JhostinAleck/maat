use anyhow::{Result, bail};

pub(crate) fn run(check: bool) -> Result<()> {
    let dir = crate::root().join("schemas");
    std::fs::create_dir_all(&dir)?;
    let mut drift = Vec::new();
    for (name, schema) in maat_cli::schema::all() {
        let path = dir.join(format!("{name}.schema.json"));
        let generated = serde_json::to_string_pretty(&schema)? + "\n";
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        if current == generated {
            continue;
        }
        if check {
            drift.push(path.display().to_string());
        } else {
            std::fs::write(&path, generated)?;
            println!("wrote {}", path.display());
        }
    }
    if !drift.is_empty() {
        bail!(
            "schemas out of date, run `cargo xtask schemas`: {}",
            drift.join(", ")
        );
    }
    println!("schemas: ok");
    Ok(())
}
