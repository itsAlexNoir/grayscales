//! Keeps the current study on disk: the photo once, then each tile of paint as
//! it changes. Writing happens on its own thread, in order.
//!
//! A folder holds `photo` (size and compressed RGBA) and `paint/X_Y` files.

use gs_core::{TILE_BYTES, Tile, TileKey};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

const MAGIC: &[u8; 4] = b"GSP1";
/// Larger than any photo the apps make; guards against reading rubbish.
const MAX_SIDE: u32 = 8192;

enum Job {
    /// `None` removes the tile.
    Tile(TileKey, Option<Arc<Tile>>),
    /// The hand-set value scale, or `None` to forget it.
    Scale(Option<Vec<u8>>),
    Flush(Sender<()>),
}

pub struct Store {
    jobs: Option<Sender<Job>>,
    writer: Option<JoinHandle<()>>,
}

pub struct Saved {
    pub width: u32,
    pub height: u32,
    pub photo: Vec<u8>,
    pub tiles: Vec<(TileKey, Tile)>,
    pub scale: Option<Vec<u8>>,
}

/// Replaces a file in one step, so that it is never left half written.
fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, data)?;
    fs::rename(part, path)
}

fn tile_path(folder: &Path, (x, y): TileKey) -> PathBuf {
    folder.join("paint").join(format!("{x}_{y}"))
}

impl Store {
    /// Starts a study in `folder`, replacing whatever was there.
    pub fn create(folder: &Path, width: u32, height: u32, photo: &[u8]) -> io::Result<Store> {
        let mut data = MAGIC.to_vec();
        data.extend(width.to_le_bytes());
        data.extend(height.to_le_bytes());
        data.extend(lz4_flex::block::compress(photo));
        fs::create_dir_all(folder)?;
        // Old paint must not turn up over the new photo.
        match fs::remove_dir_all(folder.join("paint")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::create_dir_all(folder.join("paint"))?;
        let _ = fs::remove_file(folder.join("scale"));
        write_whole(&folder.join("photo"), &data)?;
        Ok(Store::writing_to(folder))
    }

    /// Opens the study in `folder` to carry on saving into it.
    pub fn open(folder: &Path) -> Option<(Store, Saved)> {
        let saved = Store::read(folder)?;
        Some((Store::writing_to(folder), saved))
    }

    pub fn exists(folder: &Path) -> bool {
        folder.join("photo").exists()
    }

    /// Reads the study in `folder`. Damaged tiles are left out.
    pub fn read(folder: &Path) -> Option<Saved> {
        let data = fs::read(folder.join("photo")).ok()?;
        let rest = data.strip_prefix(MAGIC)?;
        let (width, rest) = rest.split_first_chunk::<4>()?;
        let (height, rest) = rest.split_first_chunk::<4>()?;
        let (width, height) = (u32::from_le_bytes(*width), u32::from_le_bytes(*height));
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return None;
        }
        let len = width as usize * height as usize * 4;
        let photo = lz4_flex::block::decompress(rest, len).ok()?;
        if photo.len() != len {
            return None;
        }
        let tiles = fs::read_dir(folder.join("paint"))
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let (x, y) = path.file_name()?.to_str()?.split_once('_')?;
                let key = (x.parse().ok()?, y.parse().ok()?);
                let bytes = lz4_flex::block::decompress(&fs::read(&path).ok()?, TILE_BYTES).ok()?;
                (bytes.len() == TILE_BYTES).then(|| (key, Tile(bytes.into_boxed_slice())))
            })
            .collect();
        Some(Saved {
            width,
            height,
            photo,
            tiles,
            scale: fs::read(folder.join("scale")).ok(),
        })
    }

    fn writing_to(folder: &Path) -> Store {
        let folder = folder.to_owned();
        let (jobs, queue) = channel::<Job>();
        let writer = std::thread::spawn(move || {
            for job in queue {
                let result = match job {
                    Job::Tile(key, Some(tile)) => write_whole(
                        &tile_path(&folder, key),
                        &lz4_flex::block::compress(&tile.0),
                    ),
                    Job::Tile(key, None) => match fs::remove_file(tile_path(&folder, key)) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    },
                    Job::Scale(Some(data)) => write_whole(&folder.join("scale"), &data),
                    Job::Scale(None) => match fs::remove_file(folder.join("scale")) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    },
                    Job::Flush(done) => {
                        let _ = done.send(());
                        Ok(())
                    }
                };
                if let Err(e) = result {
                    eprintln!("grayscales: could not save: {e}");
                }
            }
        });
        Store {
            jobs: Some(jobs),
            writer: Some(writer),
        }
    }

    pub fn tile(&self, key: TileKey, tile: Option<Arc<Tile>>) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Tile(key, tile));
        }
    }

    pub fn scale(&self, data: Option<Vec<u8>>) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Scale(data));
        }
    }

    /// Waits until everything sent so far is on disk.
    pub fn flush(&self) {
        let (done, wait) = channel();
        if let Some(jobs) = &self.jobs
            && jobs.send(Job::Flush(done)).is_ok()
        {
            let _ = wait.recv();
        }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}
