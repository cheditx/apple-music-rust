//! Images made here rather than loaded.

use rust_glass::prelude::*;

use crate::glyphs::image_key;

/// Width, height and pixels.
pub(super) type Pixels = (u32, u32, Vec<u8>);

/// An image made again whenever what it shows changes.
#[derive(Default)]
pub(super) struct Picture {
    shown: Option<(Id, ImageId)>,
}

impl Picture {
    /// The image of `what`, which `make` draws.
    pub(super) fn show(
        &mut self,
        ctx: &mut Context,
        what: impl std::hash::Hash,
        make: impl FnOnce() -> Pixels,
    ) -> ImageId {
        let key = image_key(what);
        match self.shown {
            Some((shown, image)) if shown == key => image,
            _ => {
                self.release(ctx);
                let (width, height, rgba) = make();
                let image = ctx.add_image(width, height, rgba);
                self.shown = Some((key, image));
                image
            }
        }
    }

    pub(super) fn release(&mut self, ctx: &mut Context) {
        if let Some((_, image)) = self.shown.take() {
            ctx.remove_image(image);
        }
    }
}
