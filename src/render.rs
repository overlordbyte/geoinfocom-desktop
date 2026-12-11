//! SVG rendering helpers shared by every layer of the scene.

use resvg::tiny_skia::{self, Pixmap, Transform};
use resvg::usvg;
use std::sync::{Arc, OnceLock};

/// The design canvas every layer is drawn on (same as the mockup).
pub const DESIGN_W: f32 = 1280.0;
pub const DESIGN_H: f32 = 800.0;

static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();

/// System fonts plus the bundled "Great Vibes" script font, loaded once on first use.
fn fonts() -> &'static usvg::FontdbResolver {
    FONTS.get_or_init(|| {
        usvg::FontdbResolver::new(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            db.load_font_data(include_bytes!("../assets/GreatVibes-Regular.ttf").to_vec());
            db.set_sans_serif_family("Segoe UI");
            db
        })
    })
}

/// Parses an SVG document. `href="tree.png"` is resolved to the bundled tree picture.
pub fn parse(svg: &str) -> usvg::Tree {
    let opt = usvg::Options::default();
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|href, _opts, _res| match href {
                "tree.png" => Some(usvg::ImageKind::PNG(Arc::new(
                    include_bytes!("../assets/scene/tree.png").to_vec(),
                ))),
                _ => None,
            }),
        },
        font: fonts(),
    };
    usvg::Tree::from_str(svg, &opt, &resolvers).expect("ichki SVG noto'g'ri")
}

/// Renders `tree` into a new transparent pixmap of the given size with `ts` applied.
pub fn render(tree: &usvg::Tree, width: u32, height: u32, ts: Transform) -> Pixmap {
    let mut pm = Pixmap::new(width.max(1), height.max(1)).expect("pixmap");
    resvg::render(tree, ts, &mut pm.as_mut());
    pm
}

/// How the 1280x800 design maps onto a screen: scaled to cover it, anchored to the bottom,
/// so the snowy ground always stays visible and extra height is cut from the sky.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub scale: f32,
    pub ox: f32,
    pub oy: f32,
}

impl Fit {
    pub fn cover(w: u32, h: u32) -> Self {
        let scale = (w as f32 / DESIGN_W).max(h as f32 / DESIGN_H);
        Fit {
            scale,
            ox: (w as f32 - DESIGN_W * scale) / 2.0,
            oy: h as f32 - DESIGN_H * scale,
        }
    }
    pub fn transform(&self) -> Transform {
        Transform::from_row(self.scale, 0.0, 0.0, self.scale, self.ox, self.oy)
    }
}

/// Draws `src` on top of `dst` at the given offset with an opacity.
pub fn blit(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, opacity: f32) {
    let paint = tiny_skia::PixmapPaint {
        opacity,
        ..Default::default()
    };
    dst.draw_pixmap(x, y, src.as_ref(), &paint, Transform::identity(), None);
}
