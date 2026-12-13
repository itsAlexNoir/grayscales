//! All studies in one file, to keep somewhere safe or move to another device.
//!
//! The file is `GSB1`, then for each file a u16 name length, the name as
//! `study/path`, a u64 data length and the data. A name length of zero ends it,
//! so a file cut short is noticed. A backup may come from anywhere, so reading
//! one trusts none of it.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 4] = b"GSB1";
/// Larger than any file a study holds.
const MAX_FILE: u64 = 1 << 30;
/// The folder beside the studies for the artist's sets of materials, a file
/// each. It holds no photo, so no gallery shows it, and older builds leave it.
const SETS: &str = "0";

/// Adds the files of `from` that `to` does not have.
fn merge(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_file() && !target.exists() {
            fs::rename(entry.path(), target)?;
        }
    }
    Ok(())
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// The files under `folder`, as paths relative to it.
fn files(folder: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        // Half-written files are left behind, and small pictures are made again.
        if name.ends_with(".part") || name.starts_with("thumb") {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files(&entry.path(), &format!("{prefix}{name}/"), out)?;
        } else if kind.is_file() {
            out.push(format!("{prefix}{name}"));
        }
    }
    Ok(())
}

/// Writes every study under `studies` into `file`, and says how many.
pub fn backup(studies: &Path, file: &Path) -> io::Result<u32> {
    let mut out = BufWriter::new(File::create(file)?);
    out.write_all(MAGIC)?;
    let mut count = 0;
    for entry in fs::read_dir(studies)? {
        let entry = entry?;
        let Some(id) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        // Without a photo there is no study.
        let study = entry.path().join("photo").is_file();
        if !study && !(id == SETS && entry.path().is_dir()) {
            continue;
        }
        let mut names = Vec::new();
        files(&entry.path(), "", &mut names)?;
        for name in names {
            let data = fs::read(entry.path().join(&name))?;
            let name = format!("{id}/{name}");
            out.write_all(&(name.len() as u16).to_le_bytes())?;
            out.write_all(name.as_bytes())?;
            out.write_all(&(data.len() as u64).to_le_bytes())?;
            out.write_all(&data)?;
        }
        count += u32::from(study);
    }
    out.write_all(&0u16.to_le_bytes())?;
    out.flush()?;
    Ok(count)
}

/// A study's number and a path inside it that cannot lead anywhere else.
fn split(name: &str) -> Option<(&str, &str)> {
    let (id, rest) = name.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let digits = !id.is_empty() && id.chars().all(|c| c.is_ascii_digit());
    (digits && rest.split('/').count() <= 2 && rest.split('/').all(plain)).then_some((id, rest))
}

fn unpack(file: &Path, into: &Path) -> io::Result<Vec<String>> {
    let mut input = BufReader::new(File::open(file)?);
    let mut magic = [0; 4];
    input.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid("not a backup"));
    }
    let mut ids = BTreeMap::new();
    loop {
        let mut length = [0; 2];
        input.read_exact(&mut length)?;
        let length = u16::from_le_bytes(length) as usize;
        if length == 0 {
            return Ok(ids.into_keys().collect());
        }
        let mut name = vec![0; length];
        input.read_exact(&mut name)?;
        let name = String::from_utf8(name).map_err(|_| invalid("name"))?;
        let (id, rest) = split(&name).ok_or_else(|| invalid("name"))?;
        let mut size = [0; 8];
        input.read_exact(&mut size)?;
        let size = u64::from_le_bytes(size);
        if size > MAX_FILE {
            return Err(invalid("size"));
        }
        let path = into.join(id).join(rest);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let written = io::copy(&mut (&mut input).take(size), &mut File::create(path)?)?;
        if written != size {
            return Err(invalid("cut short"));
        }
        ids.insert(id.to_string(), ());
    }
}

/// Brings back the studies in `file` that are not already under `studies`,
/// never overwriting one, and says how many came back. Nothing is added from a
/// damaged file.
pub fn restore(file: &Path, studies: &Path) -> io::Result<u32> {
    fs::create_dir_all(studies)?;
    // Unpacked aside first. It holds no photo of its own, so no gallery shows it.
    let aside = studies.join(".restoring");
    let _ = fs::remove_dir_all(&aside);
    let result = unpack(file, &aside).and_then(|ids| {
        let mut count = 0;
        for id in ids {
            let (from, to) = (aside.join(&id), studies.join(&id));
            if id == SETS {
                merge(&from, &to)?;
            } else if from.join("photo").is_file() && !to.join("photo").exists() {
                let _ = fs::remove_dir_all(&to);
                fs::rename(from, to)?;
                count += 1;
            }
        }
        Ok(count)
    });
    let _ = fs::remove_dir_all(&aside);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("gs-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn studies_come_back_and_existing_ones_are_kept() {
        let root = folder("round");
        let (from, to) = (root.join("from"), root.join("to"));
        for id in ["1", "2"] {
            fs::create_dir_all(from.join(id).join("paint")).unwrap();
            fs::write(from.join(id).join("photo"), id).unwrap();
            fs::write(from.join(id).join("paint/0_0"), "tile").unwrap();
        }
        let file = root.join("all.gsb");
        assert_eq!(backup(&from, &file).unwrap(), 2);

        fs::create_dir_all(to.join("2")).unwrap();
        fs::write(to.join("2/photo"), "mine").unwrap();
        assert_eq!(restore(&file, &to).unwrap(), 1);
        assert_eq!(fs::read(to.join("1/paint/0_0")).unwrap(), b"tile");
        assert_eq!(fs::read(to.join("2/photo")).unwrap(), b"mine");
        assert!(!to.join(".restoring").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn damaged_and_hostile_files_add_nothing() {
        let root = folder("bad");
        let to = root.join("to");
        let file = root.join("bad.gsb");
        let entry = |name: &str| {
            let mut out = MAGIC.to_vec();
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(1u64.to_le_bytes());
            out.push(b'x');
            out
        };
        for name in [
            "../escape",
            "1/../../escape",
            "1//etc",
            "a/photo",
            "1/.hidden",
        ] {
            let mut data = entry(name);
            data.extend(0u16.to_le_bytes());
            fs::write(&file, data).unwrap();
            assert!(restore(&file, &to).is_err(), "{name}");
        }
        // Cut short: the end mark is missing.
        fs::write(&file, entry("1/photo")).unwrap();
        assert!(restore(&file, &to).is_err());
        fs::write(&file, b"nonsense").unwrap();
        assert!(restore(&file, &to).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        assert!(!root.join("escape").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sets_of_materials_travel_with_the_studies() {
        let root = folder("sets");
        let (studies, file) = (root.join("studies"), root.join("backup"));
        fs::create_dir_all(studies.join("0")).unwrap();
        fs::write(studies.join("0/a.set"), "mine").unwrap();
        fs::write(studies.join("0/b.set"), "other").unwrap();
        // Sets are not counted as studies.
        assert_eq!(backup(&studies, &file).unwrap(), 0);
        fs::remove_file(studies.join("0/b.set")).unwrap();
        fs::write(studies.join("0/a.set"), "changed").unwrap();
        assert_eq!(restore(&file, &studies).unwrap(), 0);
        assert_eq!(
            fs::read_to_string(studies.join("0/a.set")).unwrap(),
            "changed"
        );
        assert_eq!(
            fs::read_to_string(studies.join("0/b.set")).unwrap(),
            "other"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
