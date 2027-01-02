//! The artist's transparent lettering shares the title's baseline. It never
//! moves the controls or the rows below them when the image arrives.
use super::{ArtistPage, Page};
use am_applemusic::artist::Wordmark;
use rust_glass::accessibility::Role;
use rust_glass::prelude::*;
use rust_glass::text::TextLayout;
use std::rc::Rc;

fn fit(title: Rect, width: u32, height: u32) -> Rect {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let (max_width, max_height) = if title.width() < 560. {
        (192., 84.)
    } else {
        (220., 96.)
    };
    let scale = (title.width().min(max_width) / w).min(max_height / h);
    let size = vec2(w, h) * scale;
    rect(
        title.center().x - size.x * 0.5,
        title.max.y - size.y,
        size.x,
        size.y,
    )
}

pub(super) fn draw(
    ui: &mut Ui,
    title: Rect,
    artist: &ArtistPage,
    page: Page,
    layout: &Rc<TextLayout>,
    mark: Option<(&Wordmark, ImageId)>,
) -> Page {
    let id = ui.make_id(("artist-heading", &artist.id));
    let show = mark.is_some() && !ui.ctx.theme.increase_contrast;
    let alpha = if ui.ctx.theme.reduce_motion {
        f32::from(show)
    } else {
        ui.ctx
            .animate_bool(id.with("mark"), show, Tuning::SNAP)
            .clamp(0., 1.)
    };
    let mut bounds = title;
    let mut controls = page;
    let mut opacity = 1.0;
    if let Some((logo, image)) = mark.filter(|_| show && alpha > 0.) {
        let art = &logo.artwork;
        bounds = fit(title, art.width.unwrap_or(1), art.height.unwrap_or(1));
        ui.painter()
            .image(bounds, 0., image, rect(0., 0., 1., 1.), Color::white(alpha));
        opacity -= alpha;
        if let Some(ink) = logo.color.map(Color::hex) {
            if (ink.luma() - page.paper.luma()).abs() >= 0.4 {
                controls.ink = page.ink.lerp(ink, alpha);
            }
        }
    }
    if opacity > 0. {
        let at = vec2(title.center().x - layout.size.x * 0.5, title.min.y);
        ui.painter().text(at, layout, page.ink.fade(opacity));
    }
    if let Some(node) = ui.access(id, Role::Heading, bounds) {
        node.label(&artist.name);
    }
    controls
}

#[test]
fn artist_lettering_fits_without_moving_the_buttons() {
    for width in [140., 322., 560., 1040., 3200.] {
        let title = rect(0., 280., width, 50.);
        for (w, h) in [(2192, 960), (400, 400), (1800, 300)] {
            let mark = fit(title, w, h);
            assert!(mark.width() <= width && mark.height() <= 96.);
            assert!((mark.max.y - title.max.y).abs() < 0.01);
            assert!((mark.center().x - title.center().x).abs() < 0.01);
            assert!((mark.width() / mark.height() - w as f32 / h as f32).abs() < 0.001);
        }
    }
}
