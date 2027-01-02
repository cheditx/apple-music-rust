//! One image of a page, to paint it again apart from the page.

use std::cmp::Ordering;

use super::{IMAGE, ImageId, LayerList, PaintMark, ShapeInst};
use crate::context::Context;
use crate::geometry::{Rect, vec2};
use crate::ui::Ui;
use crate::widgets::panel::region_id;

/// A picture as it was painted, without what held it.
#[derive(Clone, Copy, Debug)]
pub struct PaintedImage {
    /// Where it was, in points.
    pub rect: Rect,
    /// What it shows.
    pub image: ImageId,
    shape: ShapeInst,
}

impl PaintedImage {
    /// How much of the image it shows, 1 for all of it, and how large.
    fn shown(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.shape.uv;
        (((right - left) * (bottom - top)).abs(), self.rect.width() * self.rect.height())
    }
}

impl LayerList {
    /// The pictures painted from `first` on, and where they are seen.
    fn pictures(&self, first: usize, ppp: f32) -> impl Iterator<Item = (PaintedImage, Rect)> + '_ {
        let area = move |r: [f32; 4]| Rect {
            min: vec2(r[0], r[1]) / ppp,
            max: vec2(r[2], r[3]) / ppp,
        };
        let painted = self.order[first.min(self.order.len())..].iter().filter(|o| !o.0);
        painted.filter_map(move |&(_, index, image)| {
            let shape = self.shapes[index as usize];
            let picture = PaintedImage { rect: area(shape.rect), image, shape };
            (shape.kind == IMAGE).then(|| (picture, area(shape.clip)))
        })
    }
}

impl Context {
    /// The picture of what was pressed last, as the frame before painted it:
    /// of those in it with sides of `least` or more, the one that shows the
    /// most of its image. `None` when the press went elsewhere than to these
    /// [regions](crate::widgets::panel::region), to a menu over them for one.
    pub fn pressed_picture(&self, regions: &[&str], least: f32) -> Option<PaintedImage> {
        let hit = self.press_hit.filter(|_| !self.focus_by_key)?;
        let mut layers = regions.iter().filter_map(|name| self.layer_of(region_id(name)));
        let layer = layers.find(|layer| *layer == hit.layer)?;
        let center = |p: &PaintedImage| p.rect.center();
        self.paint
            .last
            .layers
            .get(layer)?
            .pictures(0, self.paint.ppp)
            .filter(|(p, seen)| hit.rect.contains(center(p)) && seen.contains(center(p)))
            .map(|(p, _)| p)
            .filter(|p| p.rect.width() >= least && p.rect.height() >= least)
            .max_by(|a, b| a.shown().partial_cmp(&b.shown()).unwrap_or(Ordering::Equal))
    }
}

impl Ui<'_> {
    /// Where the image of `picture` is painted in this layer since `mark`, as
    /// large as it was. The nearest to where it was, if it is there twice.
    pub fn same_image(&self, mark: PaintMark, picture: &PaintedImage) -> Option<PaintedImage> {
        let paint = &self.ctx.paint;
        let center = picture.rect.center();
        let far = |p: &PaintedImage| (p.rect.center() - center).length();
        paint.layers[self.layer]
            .pictures(mark.order, paint.ppp)
            .filter(|(p, seen)| p.image == picture.image && seen.contains(p.rect.center()))
            .map(|(p, _)| p)
            .filter(|p| (p.rect.size() - picture.rect.size()).length() < 1.0)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// Paints `picture` where it was, the whole of it and nothing around.
    pub fn repaint(&mut self, picture: &PaintedImage) {
        let shape = ShapeInst { clip: picture.shape.rect, mask: 0, ..picture.shape };
        self.painter().push(shape, picture.image);
    }
}

#[cfg(test)]
mod tests {
    use crate::input::Event;
    use crate::prelude::*;
    use crate::widgets::panel::region;

    use super::*;

    const WINDOW: Rect = Rect { min: Vec2::ZERO, max: vec2(400.0, 300.0) };
    const CARD: Rect = Rect { min: vec2(20.0, 40.0), max: vec2(140.0, 160.0) };

    fn show(ui: &mut Ui, at: Rect, image: u32) {
        let uv = rect(0.0, 0.0, 1.0, 1.0);
        ui.painter().image(at, 8.0, ImageId(image), uv, Color::WHITE);
    }

    /// A card with its words and a button over it, in front of a large picture.
    fn page(ctx: &mut Context, time: f64, events: &[Event]) {
        ctx.begin_frame(WINDOW.max, 2.0, time, events);
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        ctx.background().image(WINDOW, 0.0, ImageId(9), whole, Color::WHITE);
        region(ctx, "page", WINDOW, |ui| {
            let card = Rect { max: vec2(140.0, 220.0), ..CARD };
            ui.interact(Id::new("card"), card, Sense::Click);
            let end = rect(0.0, 0.96, 1.0, 0.04);
            ui.painter().image(card, 8.0, ImageId(3), end, Color::WHITE);
            show(ui, CARD, 3);
            show(ui, CARD.translate(vec2(130.0, 0.0)), 4);
        });
        region(ctx, "bar", rect(20.0, 40.0, 60.0, 30.0), |ui| {
            let all = ui.max_rect;
            ui.interact(Id::new("button"), all, Sense::Click);
        });
        ctx.end_frame();
    }

    #[test]
    fn the_picture_of_what_was_pressed_is_its_cover() {
        let pressed = |at: Vec2, least: f32| {
            let mut ctx = Context::new();
            page(&mut ctx, 0.0, &[]);
            page(&mut ctx, 0.1, &[Event::PointerMoved(at), Event::PointerDown]);
            page(&mut ctx, 0.2, &[Event::PointerUp]);
            ctx.pressed_picture(&["page", "unknown"], least).map(|p| (p.rect, p.image))
        };
        let cover = Some((CARD, ImageId(3)));
        assert_eq!(pressed(vec2(60.0, 100.0), 100.0), cover);
        assert_eq!(pressed(vec2(60.0, 200.0), 100.0), cover, "its words");
        assert_eq!(pressed(vec2(60.0, 100.0), 130.0), None, "too small");
        assert_eq!(pressed(vec2(200.0, 100.0), 100.0), None, "not in a card");
        assert_eq!(pressed(vec2(60.0, 50.0), 100.0), None, "the button over it");
    }

    #[test]
    fn a_picture_is_found_where_it_went_and_painted_whole() {
        let mut ctx = Context::new();
        page(&mut ctx, 0.0, &[]);
        let press = [Event::PointerMoved(vec2(60.0, 100.0)), Event::PointerDown];
        ctx.begin_frame(WINDOW.max, 2.0, 0.1, &press);
        let card = ctx.pressed_picture(&["page"], 100.0).unwrap();
        region(&mut ctx, "page", WINDOW, |ui| {
            let mark = ui.paint_mark();
            assert!(ui.same_image(mark, &card).is_none());
            show(ui, CARD, 4);
            let small = Rect { max: vec2(60.0, 80.0), ..CARD };
            show(ui, small, 3);
            assert!(ui.same_image(mark, &card).is_none(), "another size");
            let away = CARD.translate(vec2(200.0, 0.0));
            show(ui, away.translate(vec2(0.0, 90.0)), 3);
            show(ui, away, 3);
            let found = ui.same_image(mark, &card).unwrap();
            assert_eq!(found.rect, away, "the nearest");
            ui.clip = Rect { max: vec2(300.0, 300.0), ..WINDOW };
            ui.repaint(&found);
            let last = *ui.ctx.paint.layers[ui.layer].shapes.last().unwrap();
            assert_eq!((last.clip, last.mask), (last.rect, 0));
        });
        ctx.end_frame();
    }
}
