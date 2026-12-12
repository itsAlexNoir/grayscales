//! Writes layered Photoshop files: 8-bit RGB with transparency, PackBits
//! compressed, following Adobe's published file format.

use crate::Blend;

pub struct PsdLayer {
    pub name: String,
    /// Straight (not premultiplied) RGBA, the size of the picture.
    pub rgba: Vec<u8>,
    pub opacity: f32,
    pub blend: Blend,
    pub clip: bool,
    pub visible: bool,
}

/// One row, PackBits encoded.
fn pack(row: &[u8], out: &mut Vec<u8>) {
    let run_at = |i: usize| {
        row[i..]
            .iter()
            .take(128)
            .take_while(|&&v| v == row[i])
            .count()
    };
    let mut i = 0;
    while i < row.len() {
        let run = run_at(i);
        if run >= 2 {
            out.extend([(257 - run) as u8, row[i]]);
            i += run;
        } else {
            let start = i;
            i += 1;
            while i < row.len() && i - start < 128 && run_at(i) < 3 {
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend_from_slice(&row[start..i]);
        }
    }
}

/// A channel as row lengths and rows.
fn channel(rgba: &[u8], width: usize, which: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut lengths, mut data) = (Vec::new(), Vec::new());
    let mut row = vec![0; width];
    for line in rgba.chunks_exact(width * 4) {
        for (v, pixel) in row.iter_mut().zip(line.as_chunks::<4>().0) {
            *v = pixel[which];
        }
        let before = data.len();
        pack(&row, &mut data);
        lengths.extend(((data.len() - before) as u16).to_be_bytes());
    }
    (lengths, data)
}

fn length_prefixed(out: &mut Vec<u8>, block: &[u8]) {
    out.extend((block.len() as u32).to_be_bytes());
    out.extend_from_slice(block);
}

/// `layers` are bottom first. `merged` is the picture as it looks, opaque RGBA.
pub fn psd(width: u32, height: u32, layers: &[PsdLayer], merged: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let mut out = b"8BPS".to_vec();
    out.extend(1u16.to_be_bytes());
    out.extend([0; 6]);
    out.extend(3u16.to_be_bytes()); // channels of the merged picture
    out.extend(height.to_be_bytes());
    out.extend(width.to_be_bytes());
    out.extend(8u16.to_be_bytes());
    out.extend(3u16.to_be_bytes()); // RGB
    out.extend(0u32.to_be_bytes()); // no colour table
    out.extend(0u32.to_be_bytes()); // no image resources

    let mut records = Vec::new();
    let mut pixels = Vec::new();
    for layer in layers {
        // Alpha first, then red, green and blue.
        let channels: Vec<(i16, Vec<u8>)> = [(-1i16, 3), (0, 0), (1, 1), (2, 2)]
            .map(|(id, which)| {
                let (lengths, data) = channel(&layer.rgba, w, which);
                let mut block = 1u16.to_be_bytes().to_vec();
                block.extend(lengths);
                block.extend(data);
                (id, block)
            })
            .into();
        for v in [0, 0, height, width] {
            records.extend(v.to_be_bytes());
        }
        records.extend((channels.len() as u16).to_be_bytes());
        for (id, block) in &channels {
            records.extend(id.to_be_bytes());
            records.extend((block.len() as u32).to_be_bytes());
        }
        records.extend(b"8BIM");
        records.extend(match layer.blend {
            Blend::Normal => b"norm",
            Blend::Multiply => b"mul ",
            Blend::Screen => b"scrn",
            Blend::Overlay => b"over",
        });
        records.push((layer.opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        records.push(layer.clip as u8);
        records.push(if layer.visible { 0 } else { 2 });
        records.push(0);
        // Extra data: no mask, no blending ranges, then the name.
        let mut extra = [0u32.to_be_bytes(), 0u32.to_be_bytes()].concat();
        let name: String = layer.name.chars().filter(char::is_ascii).take(31).collect();
        extra.push(name.len() as u8);
        extra.extend(name.as_bytes());
        while (extra.len() - 8) % 4 != 0 {
            extra.push(0);
        }
        length_prefixed(&mut records, &extra);
        for (_, block) in channels {
            pixels.extend(block);
        }
    }
    let mut info = (layers.len() as u16).to_be_bytes().to_vec();
    info.extend(records);
    info.extend(pixels);
    if !info.len().is_multiple_of(2) {
        info.push(0);
    }
    let mut section = Vec::new();
    length_prefixed(&mut section, &info);
    section.extend(0u32.to_be_bytes()); // no global mask
    length_prefixed(&mut out, &section);

    out.extend(1u16.to_be_bytes());
    let planes: Vec<(Vec<u8>, Vec<u8>)> = (0..3).map(|c| channel(merged, w, c)).collect();
    for (lengths, _) in &planes {
        out.extend_from_slice(lengths);
    }
    for (_, data) in planes {
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(mut data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        while let Some((&n, rest)) = data.split_first() {
            data = if n < 128 {
                out.extend_from_slice(&rest[..n as usize + 1]);
                &rest[n as usize + 1..]
            } else {
                out.extend(std::iter::repeat_n(rest[0], 257 - n as usize));
                &rest[1..]
            };
        }
        out
    }

    #[test]
    fn packbits_round_trips() {
        let mut row: Vec<u8> = (0..300).map(|i| (i * 7 % 251) as u8).collect();
        row.extend([9; 400]);
        row.extend([1, 1, 2, 2, 3]);
        let mut packed = Vec::new();
        pack(&row, &mut packed);
        assert_eq!(unpack(&packed), row);
        assert!(packed.len() < row.len());
    }
}
