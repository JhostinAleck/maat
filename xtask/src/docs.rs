use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

fn markdown_files(dir: &Path, base: &Path, skip: &Path, out: &mut BTreeSet<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path == skip {
            continue;
        }
        if path.is_dir() {
            markdown_files(&path, base, skip, out)?;
        } else if path.extension().is_some_and(|e| e == "md") {
            out.insert(path.strip_prefix(base)?.to_path_buf());
        }
    }
    Ok(())
}

fn headings(path: &Path) -> Result<usize> {
    let text = std::fs::read_to_string(path)?;
    let mut in_code = false;
    let mut count = 0;
    for line in text.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
        } else if !in_code && line.starts_with('#') {
            count += 1;
        }
    }
    Ok(count)
}

pub(crate) fn run() -> Result<()> {
    let root = crate::root();
    let docs = root.join("docs");
    let es = docs.join("es");

    let mut english = BTreeSet::new();
    markdown_files(&docs, &docs, &es, &mut english)?;
    let mut spanish = BTreeSet::new();
    markdown_files(&es, &es, &es.join("__none__"), &mut spanish)?;

    let mut pairs: Vec<(PathBuf, PathBuf)> =
        vec![(root.join("README.md"), root.join("README.es.md"))];
    let mut problems = Vec::new();
    for missing in english.difference(&spanish) {
        problems.push(format!(
            "docs/{} has no Spanish version in docs/es/",
            missing.display()
        ));
    }
    for orphan in spanish.difference(&english) {
        problems.push(format!(
            "docs/es/{} has no English original in docs/",
            orphan.display()
        ));
    }
    pairs.extend(
        english
            .intersection(&spanish)
            .map(|rel| (docs.join(rel), es.join(rel))),
    );

    for (en, es) in pairs {
        let shown = en.strip_prefix(&root).unwrap_or(&en).display().to_string();
        if !es.exists() {
            problems.push(format!("{shown} has no Spanish version"));
            continue;
        }
        let (a, b) = (headings(&en)?, headings(&es)?);
        if a != b {
            problems.push(format!(
                "{shown} has {a} headings but its Spanish version has {b}"
            ));
        }
    }

    if !problems.is_empty() {
        bail!("documentation out of sync:\n  {}", problems.join("\n  "));
    }
    println!("docs: ok");
    Ok(())
}
