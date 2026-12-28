//! A progress bar on the Dock icon.
//!
//! AppKit has no progress bar for the Dock, so the tile gets a view that draws the app's icon with
//! a bar under it.

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSBezierPath, NSColor, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// The bar's top, as a share of the tile: the bottom edge of the icon's body. The bar ends above the
/// dot the Dock draws under a running app.
const TOP: f64 = 0.11;

/// The bar's height, as a share of the tile.
const HEIGHT: f64 = 0.07;

define_class!(
    // SAFETY: NSView has no subclassing requirement that this class breaks, and
    // the class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "StemdDockTile"]
    #[ivars = Cell<f64>]
    struct Tile;

    impl Tile {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.bounds();
            if let Some(icon) = NSApplication::sharedApplication(self.mtm()).applicationIconImage()
            {
                icon.drawInRect(bounds);
            }
            draw_bar(bounds.size.width, self.ivars().get());
        }
    }
);

impl Tile {
    fn new(mtm: MainThreadMarker, size: NSSize) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(0.0));
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), size);
        // SAFETY: NSView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

/// Draw the bar on a tile `side` points wide: a gray pill, filled with blue up to `fraction`.
fn draw_bar(side: f64, fraction: f64) {
    let height = HEIGHT * side;
    // At least as wide as it is high, so its ends stay round.
    let done = (side * fraction).max(height);
    // Fixed colors that show on a light and a dark Dock. Do not use label colors: the tile does not
    // take the Dock's appearance.
    for (width, color) in [
        (side, NSColor::colorWithWhite_alpha(0.55, 0.6)),
        (done, NSColor::systemBlueColor()),
    ] {
        let pill = NSRect::new(
            NSPoint::new(0.0, TOP * side - height),
            NSSize::new(width, height),
        );
        let radius = height / 2.0;
        color.setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(pill, radius, radius).fill();
    }
}

/// The Dock icon.
#[derive(Default)]
pub struct Icon(OnceCell<Retained<Tile>>);

impl Icon {
    /// Show `percent` on the icon, or the plain icon when it is `None`.
    pub fn set(&self, _frame: &eframe::Frame, percent: Option<u8>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        let dock = app.dockTile();
        match percent {
            Some(percent) => {
                let tile = self.0.get_or_init(|| Tile::new(mtm, dock.size()));
                tile.ivars().set(f64::from(percent) / 100.0);
                dock.setContentView(Some(tile));
                dock.display();
            }
            None => {
                dock.setContentView(None);
                // Without its view, the tile shows the bundle's icon, which an unbundled run lacks.
                // SAFETY: the image is the one the app already uses.
                unsafe { app.setApplicationIconImage(app.applicationIconImage().as_deref()) };
            }
        }
    }
}
