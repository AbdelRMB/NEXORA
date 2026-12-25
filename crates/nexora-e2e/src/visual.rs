//! Compares what a window shows with an image accepted before.

use std::path::Path;

use nexora_platform::automation::{Bounds, Image};

/// Channels closer than this are the same colour: smoothing varies a bit.
const TOLERANCE: u8 = 24;
/// Pixels that may differ, for a million: a caret, a shadow.
const ALLOWED: usize = 100;

/// Writes `image` as a PNG.
///
/// # Panics
/// When the file cannot be written.
pub fn write(path: &Path, image: &Image) {
    std::fs::create_dir_all(path.parent().expect("a file in a folder")).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&image.pixels).unwrap();
    writer.finish().unwrap();
}

/// The image written at `path`; `None` when there is none.
///
/// # Panics
/// When the file is not one of [`write`].
pub fn read(path: &Path) -> Option<Image> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().expect("a small image")];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    Some(Image {
        width: info.width,
        height: info.height,
        pixels,
    })
}

/// Paints `areas` in one colour: what changes at every run.
pub fn hide(image: &mut Image, areas: &[Bounds]) {
    let place = |v: i32, max: u32| usize::try_from(v.max(0)).unwrap_or(0).min(max as usize);
    for area in areas {
        let (left, right) = (place(area.left, image.width), place(area.right, image.width));
        for y in place(area.top, image.height)..place(area.bottom, image.height) {
            let line = y * image.width as usize;
            for x in left..right {
                let at = (line + x) * 4;
                image.pixels[at..at + 4].copy_from_slice(&[128, 128, 128, 255]);
            }
        }
    }
}

/// How two images differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// Not the same size: accepted on another screen.
    Size,
    /// Too many pixels, painted red in the image.
    Pixels(usize, Image),
}

/// What differs between the image accepted and the current one, when it can
/// be seen.
pub fn difference(accepted: &Image, current: &Image) -> Option<Difference> {
    if (accepted.width, accepted.height) != (current.width, current.height) {
        return Some(Difference::Size);
    }
    let mut marked = current.clone();
    let mut count = 0;
    for (i, (a, b)) in accepted
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(current.pixels.as_chunks::<4>().0)
        .enumerate()
    {
        if a.iter().zip(b).take(3).any(|(a, b)| a.abs_diff(*b) > TOLERANCE) {
            marked.pixels[i * 4..i * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
            count += 1;
        }
    }
    let pixels = accepted.pixels.len() / 4;
    (count * 1_000_000 > pixels * ALLOWED).then_some(Difference::Pixels(count, marked))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            pixels: [40, 40, 40, 255].repeat((width * height) as usize),
        }
    }

    #[test]
    fn a_change_is_seen_noise_and_hidden_areas_are_not() {
        let accepted = grey(100, 50);
        let mut current = accepted.clone();
        current.pixels[0] = 50;
        assert_eq!(difference(&accepted, &current), None, "a nuance");
        current.pixels[410] = 255;
        let Some(Difference::Pixels(1, marked)) = difference(&accepted, &current) else {
            panic!("a pixel changed");
        };
        assert_eq!(marked.pixels[408..412], [255, 0, 0, 255]);
        let area = [Bounds {
            left: -5,
            top: 1,
            right: 10,
            bottom: 900,
        }];
        let mut accepted = accepted;
        hide(&mut accepted, &area);
        hide(&mut current, &area);
        assert_eq!(difference(&accepted, &current), None);
        assert_eq!(difference(&grey(2, 2), &grey(2, 3)), Some(Difference::Size));
    }

    #[test]
    fn an_image_is_written_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/a.png");
        assert_eq!(read(&path), None);
        write(&path, &grey(3, 2));
        assert_eq!(read(&path), Some(grey(3, 2)));
    }
}
