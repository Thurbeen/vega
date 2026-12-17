use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageReader, Limits};

pub(super) const WIDEST: usize = 56;
const LARGEST: u32 = 4096;
const MEMORY: u64 = 160 << 20;

pub type Pixel = [u8; 3];
pub type Rows = Vec<Vec<(Pixel, Pixel)>>;

pub(super) fn named(dir: &Path, src: &str) -> Option<PathBuf> {
    let name = src.rsplit(['/', '\\']).next().unwrap_or_default();
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains([':', '\0']);
    plain.then(|| dir.join(name))
}

pub fn half_blocks(path: &Path, cols: usize) -> Option<Rows> {
    let cols = cols.clamp(1, WIDEST);
    let raw = crate::web::image_at(path)?;
    let mut reader = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST);
    limits.max_image_height = Some(LARGEST);
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    let (wide, tall) = (picture.width() as usize, picture.height() as usize);
    if wide == 0 || tall == 0 {
        return None;
    }
    let rows = ((cols * tall / wide).clamp(2, 2 * cols) / 2) * 2;
    let at = |x: usize, y: usize| -> Pixel {
        let (px, py) = ((x * wide / cols) as u32, (y * tall / rows) as u32);
        let [r, g, b, a] = picture.get_pixel(px, py).0;
        [r, g, b].map(|c| (u16::from(c) * u16::from(a) / 255) as u8)
    };
    Some(
        (0..rows)
            .step_by(2)
            .map(|y| (0..cols).map(|x| (at(x, y), at(x, y + 1))).collect())
            .collect(),
    )
}
