//! Fixed-height song lists share their enclosing page's scroll area. Leave
//! the offscreen space and widget IDs in place without building each row.
use crate::widgets::TRACK_ROW;
use rust_glass::prelude::*;
use std::ops::Range;

const STRIDE: f32 = TRACK_ROW + 1.0;
const NEIGHBOURS: f32 = 192.0;

pub(super) fn window(ui: &Ui, count: usize, reveal: Option<usize>) -> Range<usize> {
    // Preserve the existing path when a row anywhere in the list can own
    // focus, a menu, a screen-reader action or the Show Current Song command.
    if ui.ctx.accessibility()
        || ui.ctx.anything_focused()
        || ui.ctx.any_popup_open()
        || reveal.is_some()
    {
        return 0..count;
    }
    let top = ui.next_pos().y;
    let first = ((ui.clip.min.y - NEIGHBOURS - top) / STRIDE) as usize;
    let end = ((ui.clip.max.y + NEIGHBOURS - top) / STRIDE).ceil() as usize;
    first.min(count)..end.max(first).min(count)
}

/// Allocation snaps edges to the nearest physical pixel. Keep both sides
/// of that boundary in the painted set, including at fractional scales.
pub(super) fn painted(ui: &Ui, row: Rect) -> bool {
    row.expand(1.0 / ui.ctx.pixels_per_point)
        .intersects(&ui.clip)
}

/// A hidden song takes one automatic ID and one divider, except at the end
/// of the list. Drag insertion still uses the coordinates of the entire list.
pub(super) fn skip(
    ui: &mut Ui,
    range: Range<usize>,
    count: usize,
    drag: Option<&mut Vec<(usize, Rect)>>,
) {
    if range.is_empty() {
        return;
    }
    let width = ui.available_width();
    let rows = range.len();
    let last = range.end == count;
    if let Some(drag) = drag {
        let top = ui.next_pos();
        drag.extend(range.enumerate().map(|(i, index)| {
            let origin = top + vec2(0., i as f32 * STRIDE);
            (index, Rect::from_min_size(origin, vec2(width, TRACK_ROW)))
        }));
    }
    ui.allocate(vec2(width, rows as f32 * STRIDE - f32::from(last)));
    ui.skip_ids(rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Layout {
        drawn: Vec<(Id, Rect)>,
        drag: Vec<(usize, Rect)>,
        next: (Id, Vec2),
    }

    fn render(ctx: &mut Context, count: usize, offset: f32, scale: f32, skip_rows: bool) -> Layout {
        ctx.begin_frame(vec2(900., 660.), scale, ctx.time + 1. / 60., &[]);
        let screen = ctx.screen;
        let page = rect(0., -offset, 900., 100_000.);
        let result = region(ctx, "songs", page, |ui| {
            ui.clip = screen;
            ui.spacing = 0.;
            let mut drawn = Vec::new();
            let mut drag = Vec::new();
            let rows = if skip_rows {
                window(ui, count, None)
            } else {
                0..count
            };
            if skip_rows {
                assert!(rows.len() <= 23);
            }
            skip(ui, 0..rows.start, count, Some(&mut drag));
            for i in rows.clone() {
                let size = vec2(ui.available_width(), TRACK_ROW);
                let slot = Rect::from_min_size(ui.next_pos(), size);
                drag.push((i, slot));
                let row = ui.allocate_response(size, Sense::Click);
                if row.rect.intersects(&ui.clip) {
                    assert!(painted(ui, slot));
                    drawn.push((row.id, row.rect));
                }
                if i + 1 < count {
                    ui.allocate(vec2(size.x, 1.));
                }
            }
            skip(ui, rows.end..count, count, Some(&mut drag));
            Layout {
                drawn,
                drag,
                next: (ui.next_id(), ui.next_pos()),
            }
        });
        ctx.end_frame();
        result
    }

    #[test]
    fn a_window_has_the_same_song_ids_positions_dividers_and_drop_targets() {
        let mut ctx = Context::new();
        for (n, offset) in [
            (0, 0.),
            (1, 0.),
            (90, -800.),
            (573, 0.),
            (573, 9500.5),
            (1852, 90000.),
            (1852, 99500.),
        ] {
            for scale in [1., 1.25, 1.5, 2.] {
                assert_eq!(
                    render(&mut ctx, n, offset, scale, true),
                    render(&mut ctx, n, offset, scale, false)
                );
            }
        }
    }

    #[test]
    fn offscreen_actions_keep_their_row() {
        let mut ctx = Context::new();
        ctx.begin_frame(vec2(800., 560.), 1., 0., &[]);
        let screen = ctx.screen;
        region(&mut ctx, "songs", screen, |ui| {
            ui.clip = screen;
            let count = 573;
            let id = ui.make_id("owner");
            assert!(window(ui, count, None).end < count);
            assert_eq!(window(ui, count, Some(505)), 0..count);
            ui.ctx.set_focus(Some(id));
            assert_eq!(window(ui, count, None), 0..count);
            ui.ctx.set_focus(None);
            ui.ctx.set_popup(id, true);
            assert_eq!(window(ui, count, None), 0..count);
            ui.ctx.set_popup(id, false);
            ui.ctx.set_accessibility(true);
            assert_eq!(window(ui, count, None), 0..count);
        });
        ctx.end_frame();
    }
}
