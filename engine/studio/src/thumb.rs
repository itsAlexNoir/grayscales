//! A small picture of each study, kept beside it so that a page of studies can
//! be shown at once. It is made again when the photo or the paint has changed.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

const MAGIC: &[u8; 4] = b"GST1";
/// The files a picture is made from, besides the tiles under `paint`.
const SOURCES: [&str; 2] = ["photo", "layers"];

/// Changes whenever something the picture is made from does.
pub fn stamp(folder: &Path) -> u64 {
    fn file(path: &Path) -> Option<(String, u64, u128)> {
        let meta = fs::metadata(path).ok()?;
        let changed = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        let name = path.file_name()?.to_str()?.to_string();
        Some((name, meta.len(), changed.as_nanos()))
    }
    let mut seen: Vec<_> = SOURCES
        .iter()
        .filter_map(|name| file(&folder.join(name)))
        .collect();
    seen.extend(
        fs::read_dir(folder.join("paint"))
            .into_iter()
            .flatten()
            .filter_map(|entry| file(&entry.ok()?.path())),
    );
    seen.sort();
    let mut hash = DefaultHasher::new();
    seen.hash(&mut hash);
    hash.finish()
}

fn path(folder: &Path, max_side: u32) -> std::path::PathBuf {
    folder.join(format!("thumb{max_side}"))
}

/// The kept picture, if it was made from what is there now.
pub fn read(folder: &Path, max_side: u32, stamp: u64) -> Option<(Vec<u8>, u32, u32)> {
    let data = fs::read(path(folder, max_side)).ok()?;
    let rest = data.strip_prefix(MAGIC)?;
    let (kept, rest) = rest.split_first_chunk::<8>()?;
    let (width, rest) = rest.split_first_chunk::<4>()?;
    let (height, rest) = rest.split_first_chunk::<4>()?;
    let (width, height) = (u32::from_le_bytes(*width), u32::from_le_bytes(*height));
    let fits = |side: u32| (1..=max_side).contains(&side);
    if u64::from_le_bytes(*kept) != stamp || !fits(width) || !fits(height) {
        return None;
    }
    let len = width as usize * height as usize * 4;
    let pixels = lz4_flex::block::decompress(rest, len).ok()?;
    (pixels.len() == len).then_some((pixels, width, height))
}

/// Keeps a picture. Failing only means it is made again next time.
pub fn write(folder: &Path, max_side: u32, stamp: u64, pixels: &[u8], width: u32, height: u32) {
    let mut data = MAGIC.to_vec();
    data.extend(stamp.to_le_bytes());
    data.extend(width.to_le_bytes());
    data.extend(height.to_le_bytes());
    data.extend(lz4_flex::block::compress(pixels));
    let part = folder.join(format!("thumb{max_side}.part"));
    if fs::write(&part, data).is_ok() {
        let _ = fs::rename(part, path(folder, max_side));
    }
}
