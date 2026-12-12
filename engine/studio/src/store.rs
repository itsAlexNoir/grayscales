//! Keeps the current study on disk: the photo once, then each tile of paint as
//! it changes. Writing happens on its own thread, in order.
//!
//! A folder holds `photo` (size and compressed RGBA), `layers` (one line each,
//! bottom first) and tiles as `paint/X_Y` for the first layer, `paint/ID_X_Y`
//! for the others. Studies without `layers` have the first layer only.

use gs_core::{Blend, Props, TILE_BYTES, Tile, TileKey};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

const MAGIC: &[u8; 4] = b"GSP1";
/// Larger than any photo the apps make; guards against reading rubbish.
const MAX_SIDE: u32 = 8192;

enum Job {
    /// `None` removes the tile.
    Tile(u32, TileKey, Option<Arc<Tile>>),
    /// The list of layers, and whether the photo is to be replaced.
    Layers(Vec<(u32, Props)>),
    Photo(Vec<u8>),
    /// Forgets a layer's tiles.
    Drop(u32),
    /// The hand-set value scale, or `None` to forget it.
    Scale(Option<Vec<u8>>),
    /// What is taken for the subject, or `None` to forget it.
    Mask(Option<Vec<u8>>),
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
    /// Bottom first; never empty.
    pub layers: Vec<(u32, Props)>,
    /// Layer id, position and paint.
    pub tiles: Vec<(u32, TileKey, Tile)>,
    pub scale: Option<Vec<u8>>,
    pub mask: Option<Vec<u8>>,
}

/// Replaces a file in one step, so that it is never left half written.
fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, data)?;
    fs::rename(part, path)
}

fn tile_name(layer: u32, (x, y): TileKey) -> String {
    match layer {
        0 => format!("{x}_{y}"),
        _ => format!("{layer}_{x}_{y}"),
    }
}

fn parse_tile_name(name: &str) -> Option<(u32, TileKey)> {
    let parts: Vec<u32> = name
        .split('_')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [x, y] => Some((0, (x, y))),
        [layer, x, y] => Some((layer, (x, y))),
        _ => None,
    }
}

fn layer_lines(layers: &[(u32, Props)]) -> String {
    layers
        .iter()
        .map(|(id, p)| {
            format!(
                "{id} {} {} {} {} {}\n",
                p.visible as u8, p.opacity, p.blend as u8, p.clip as u8, p.locked as u8
            )
        })
        .collect()
}

fn parse_layers(text: &str) -> Vec<(u32, Props)> {
    let layers: Vec<(u32, Props)> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let id = parts.next()?.parse().ok()?;
            let visible = parts.next()? == "1";
            let opacity: f32 = parts.next()?.parse().ok()?;
            let blend = Blend::of(parts.next()?.parse().ok()?);
            let clip = parts.next()? == "1";
            let locked = parts.next()? == "1";
            let props = Props {
                visible,
                opacity: opacity.clamp(0.0, 1.0),
                blend,
                clip,
                locked,
            };
            Some((id, props))
        })
        .take(gs_core::MAX_LAYERS)
        .collect();
    if layers.is_empty() {
        vec![(0, Props::default())]
    } else {
        layers
    }
}

fn photo_file(width: u32, height: u32, photo: &[u8]) -> Vec<u8> {
    let mut data = MAGIC.to_vec();
    data.extend(width.to_le_bytes());
    data.extend(height.to_le_bytes());
    data.extend(lz4_flex::block::compress(photo));
    data
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl Store {
    /// Starts a study in `folder`, replacing whatever was there.
    pub fn create(folder: &Path, width: u32, height: u32, photo: &[u8]) -> io::Result<Store> {
        let data = photo_file(width, height, photo);
        fs::create_dir_all(folder)?;
        // Old paint must not turn up over the new photo.
        match fs::remove_dir_all(folder.join("paint")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::create_dir_all(folder.join("paint"))?;
        let _ = fs::remove_file(folder.join("scale"));
        let _ = fs::remove_file(folder.join("layers"));
        let _ = fs::remove_file(folder.join("mask"));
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
                let (layer, key) = parse_tile_name(path.file_name()?.to_str()?)?;
                let bytes = lz4_flex::block::decompress(&fs::read(&path).ok()?, TILE_BYTES).ok()?;
                (bytes.len() == TILE_BYTES).then(|| (layer, key, Tile(bytes.into_boxed_slice())))
            })
            .collect();
        Some(Saved {
            width,
            height,
            photo,
            layers: parse_layers(&fs::read_to_string(folder.join("layers")).unwrap_or_default()),
            tiles,
            scale: fs::read(folder.join("scale")).ok(),
            mask: fs::read(folder.join("mask")).ok(),
        })
    }

    fn writing_to(folder: &Path) -> Store {
        let folder = folder.to_owned();
        let (jobs, queue) = channel::<Job>();
        let writer = std::thread::spawn(move || {
            for job in queue {
                let result = match job {
                    Job::Tile(layer, key, Some(tile)) => write_whole(
                        &folder.join("paint").join(tile_name(layer, key)),
                        &lz4_flex::block::compress(&tile.0),
                    ),
                    Job::Tile(layer, key, None) => {
                        remove_if_there(&folder.join("paint").join(tile_name(layer, key)))
                    }
                    Job::Layers(layers) => {
                        write_whole(&folder.join("layers"), layer_lines(&layers).as_bytes())
                    }
                    Job::Photo(data) => write_whole(&folder.join("photo"), &data),
                    Job::Drop(layer) => fs::read_dir(folder.join("paint")).and_then(|entries| {
                        for entry in entries {
                            let path = entry?.path();
                            let name = path.file_name().and_then(|n| n.to_str());
                            if name.and_then(parse_tile_name).is_some_and(|t| t.0 == layer) {
                                remove_if_there(&path)?;
                            }
                        }
                        Ok(())
                    }),
                    Job::Scale(Some(data)) => write_whole(&folder.join("scale"), &data),
                    Job::Scale(None) => remove_if_there(&folder.join("scale")),
                    Job::Mask(Some(data)) => write_whole(&folder.join("mask"), &data),
                    Job::Mask(None) => remove_if_there(&folder.join("mask")),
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

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    pub fn tile(&self, layer: u32, key: TileKey, tile: Option<Arc<Tile>>) {
        self.send(Job::Tile(layer, key, tile));
    }

    pub fn layers(&self, layers: Vec<(u32, Props)>) {
        self.send(Job::Layers(layers));
    }

    pub fn photo(&self, width: u32, height: u32, photo: &[u8]) {
        self.send(Job::Photo(photo_file(width, height, photo)));
    }

    pub fn drop_layer(&self, layer: u32) {
        self.send(Job::Drop(layer));
    }

    pub fn scale(&self, data: Option<Vec<u8>>) {
        self.send(Job::Scale(data));
    }

    pub fn mask(&self, data: Option<Vec<u8>>) {
        self.send(Job::Mask(data));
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
