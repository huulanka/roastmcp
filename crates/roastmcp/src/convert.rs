//! `roastmcp aset import` and `roastmcp alog sanitize`: files in, files out,
//! without the daemon or the database.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;

use anyhow::Context as _;

/// Reads a text file; one that is not UTF-8 is read as Latin-1.
fn read_text(path: &Path) -> anyhow::Result<String> {
    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect()))
}

/// Writes a new file; never over one that is there.
fn write_new(path: &Path, text: &str) -> anyhow::Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("cannot create {}", path.display()))?;
    f.write_all(text.as_bytes())?;
    Ok(())
}

pub fn import_aset(file: &Path, out: Option<&Path>) -> anyhow::Result<()> {
    let imported = roast_machine::import_aset(&read_text(file)?)
        .with_context(|| format!("cannot import {}", file.display()))?;
    let toml = imported.profile.to_toml_string()?;
    match out {
        Some(out) => {
            write_new(out, &toml)?;
            eprintln!("Draft machine profile: {}", out.display());
        }
        None => print!("{toml}"),
    }
    eprintln!("Review before you use it:");
    for w in &imported.warnings {
        eprintln!("- {w}");
    }
    Ok(())
}

pub fn sanitize(files: &[std::path::PathBuf], out: &Path) -> anyhow::Result<()> {
    if files.is_empty() {
        anyhow::bail!("no .alog files found");
    }
    fs::create_dir_all(out)?;
    let mut texts = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let alog = roast_alog::parse(&read_text(file)?)
            .with_context(|| format!("cannot read {}", file.display()))?;
        let clean = roast_alog::sanitize(&alog);
        let literal = clean.to_literal();
        // A copy nobody can read would help nobody.
        roast_alog::read_alog(&literal)
            .with_context(|| format!("{} holds no roast", file.display()))?;
        // The name often is the title: the copies are numbered.
        write_new(&out.join(format!("roast-{:02}.alog", i + 1)), &literal)?;
        texts.extend(roast_alog::remaining_texts(&clean));
    }
    texts.sort();
    texts.dedup();
    println!("{} copies in {}", files.len(), out.display());
    println!("Texts left in them; check that none is personal:");
    for t in texts {
        println!("- {t}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_profile_is_written_once_and_never_over_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let aset = dir.path().join("my.aset");
        fs::write(
            &aset,
            "[Device]\nid=19\n[SerialPort]\ncomport=/dev/x\nbaudrate=57600\n",
        )
        .unwrap();
        let out = dir.path().join("machine.toml");
        import_aset(&aset, Some(&out)).unwrap();
        assert!(fs::read_to_string(&out).unwrap().contains("57600"));
        assert!(import_aset(&aset, Some(&out)).is_err());
    }
}
