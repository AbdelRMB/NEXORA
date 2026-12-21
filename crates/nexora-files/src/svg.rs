//! Draws an SVG as a picture. There is no script engine here; the default
//! options would however read the files and network shares the drawing
//! names, so every reference to something outside of it is refused.

use std::sync::{Arc, LazyLock};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, Options, Tree, fontdb::Database};

/// The longest side of the picture, in pixels.
const LONGEST: f32 = 1024.0;

/// The fonts of the computer, read for the first drawing with text.
static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

/// Whether embedded data is a picture, and not another drawing.
fn is_picture(data: &[u8]) -> bool {
    [&b"\x89PNG"[..], b"\xff\xd8\xff", b"GIF8", b"RIFF"]
        .iter()
        .any(|m| data.starts_with(m))
}

fn options(text: &str) -> Options<'static> {
    let embedded = ImageHrefResolver::default_data_resolver();
    Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, options| {
                is_picture(&data).then(|| embedded(mime, data, options)).flatten()
            }),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: if text.contains("<text") {
            FONTS.clone()
        } else {
            Arc::default()
        },
        ..Options::default()
    }
}

/// The drawing `text` as a PNG; `None` when it is not valid.
#[must_use]
pub(crate) fn draw(text: &str) -> Option<Vec<u8>> {
    let tree = Tree::from_str(text, &options(text)).ok()?;
    let size = tree.size();
    let scale = LONGEST / size.width().max(size.height());
    let pixels = |length: f32| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "between 1 and LONGEST"
        )]
        let count = (length * scale).round().clamp(1.0, LONGEST) as u32;
        count
    };
    let mut picture = Pixmap::new(pixels(size.width()), pixels(size.height()))?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut picture.as_mut());
    picture.encode_png().ok()
}
