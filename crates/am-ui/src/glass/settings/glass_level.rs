//! How much shows through the glass: a picture under real buttons and the slider
//! of macOS 27, with its marks for the clearest, the usual and the most tinted.
use super::*;
use rust_glass::material::Glass;
use rust_glass::paint::Feather;

const PREVIEW: Vec2 = vec2(268.0, 180.0);
const BUTTON: f32 = 36.0;

impl GlassApp {
    pub(super) fn glass_level(&mut self, ui: &mut Ui, app: &App, level: f32) {
        let start = ui.next_pos();
        let room = ui.available_width() - PAD.x * 2.0;
        let below = room < PREVIEW.x + WORDS;
        let words = if below { room } else { room - PREVIEW.x - 20.0 };
        let (ink, soft) = (ui.surface.text_color(), ui.surface.secondary_color());
        let line = rect(start.x + PAD.x, start.y, room, 1.0);
        ui.painter().fill(line, 0.0, ink.alpha(0.08));
        let name = TextStyle::new(15.5).weight(Weight::Medium).wrap(words);
        let name = ui.layout_text(tr("Transparency"), &name);
        let text = tr("How much shows through the glass.");
        let text = ui.layout_text(text, &TextStyle::new(12.5).wrap(words));
        let at = start + PAD;
        ui.painter().text(at, &name, ink);
        let under = at + vec2(0.0, name.size.y + 3.0);
        ui.painter().text(under, &text, soft);

        let mut top = at.y;
        if below {
            top += name.size.y + text.size.y + 15.0;
        }
        let preview = rect(at.x + room - PREVIEW.x, top, PREVIEW.x, PREVIEW.y);
        self.glass_preview(ui, app, preview);
        let slider = rect(preview.min.x, preview.max.y + 6.0, PREVIEW.x, CONTROL);
        let middle = slider.center().y;
        for (x, tinted) in [(slider.min.x + 9.0, false), (slider.max.x - 9.0, true)] {
            let color = soft.alpha(0.8);
            for (move_by, over) in [(vec2(-1.8, -1.6), false), (vec2(1.8, 1.6), true)] {
                let plate = Rect::from_center_size(vec2(x, middle) + move_by, vec2(12.0, 9.0));
                if tinted {
                    let shade = if over { color } else { color.fade(0.6) };
                    ui.painter().fill(plate, 3.0, shade);
                } else {
                    ui.painter().stroke(plate, 3.0, 1.2, color);
                }
            }
        }
        let mut chosen = level;
        let track = slider.shrink2(vec2(24.0, 0.0));
        ui.row_in_rect("glass-level", track, |ui| {
            let control = Slider::new(&mut chosen, 0.0..=1.0).ticks(3);
            let response = ui.add(control.width(track.width()));
            ui.ctx.access_label(response.id, tr("Transparency"));
        });
        if chosen != level {
            self.send(Message::SetGlassLevel(chosen));
        }
        let height = slider.max.y - start.y + PAD.y;
        let whole = rect(start.x, start.y, room + PAD.x * 2.0, height);
        browser::target(ui, tr("Transparency"), whole);
        ui.allocate(whole.size());
    }

    /// The buttons of a window over the cover of the song, or over one of the
    /// library.
    fn glass_preview(&mut self, ui: &mut Ui, app: &App, area: Rect) {
        let corner = Corner::Radius(14.0);
        let playing = app.now.as_ref().and_then(|now| now.artwork.as_ref());
        let mut library = app.library.albums.iter();
        let artwork = playing.or_else(|| library.find_map(|album| album.artwork.as_ref()));
        self.request_visible_artwork(true, artwork);
        let Some(image) = self.listed_artwork(artwork) else {
            let (from, to) = (Color::hex(0x5AC8FA), Color::hex(0x5856D6));
            ui.painter()
                .gradient(area, corner, from, to, vec2(1.0, 1.0));
            return self.glass_buttons(ui, app, area);
        };
        let mask = ui
            .painter()
            .add_mask(area, corner, false, Feather::default());
        let share = area.height() / area.width();
        let uv = rect(0.0, (1.0 - share) * 0.5, 1.0, share);
        ui.painter().with_mask(mask, |painter| {
            painter.image(area, 0.0, image, uv, Color::WHITE);
        });
        self.glass_buttons(ui, app, area);
    }

    fn glass_buttons(&self, ui: &mut Ui, app: &App, area: Rect) {
        let material = ui.ctx.theme.regular;
        let ink = Surface::Glass {
            dark: app.dark as u32 as f32,
        }
        .text_color();
        let top = area.min.y + 8.0;
        let mut x = area.min.x + 8.0;
        let search = tr("Search");
        for (width, icons) in [
            (BUTTON * 2.0, &[Icon::Share, Icon::Ellipsis][..]),
            (BUTTON, &[Icon::Copy]),
            (area.width() - BUTTON * 3.0 - 30.0, &[Icon::Search]),
        ] {
            let glass = rect(x, top, width, BUTTON);
            ui.painter()
                .glass(&Glass::new(glass, Corner::Capsule, material));
            for (index, icon) in icons.iter().enumerate() {
                let center = vec2(x + BUTTON * (index as f32 + 0.5), glass.center().y);
                ui.painter().icon(center, 17.0, *icon, ink);
            }
            if icons == [Icon::Search] {
                let label = ui.layout_text(search, &TextStyle::new(13.0));
                let at = vec2(x + BUTTON - 2.0, glass.center().y - label.size.y * 0.5);
                ui.painter().text(at, &label, ink.alpha(0.6));
            }
            x += width + 7.0;
        }
    }
}
