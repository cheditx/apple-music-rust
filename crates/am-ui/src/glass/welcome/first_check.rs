//! The page shown when the app starts, while Apple says whether the saved
//! account works.

use rust_glass::prelude::*;

use super::parts::spinner;
use super::{appearance as look, GlassApp};
use crate::glass::logo;
use crate::{App, LibraryLink};

/// Seconds the app stays closed at the start while Apple does not say whether
/// the account works.
pub(super) const CHECK_LIMIT: f64 = 30.0;

impl GlassApp {
    /// The page shown when the app starts, until the saved account is known to
    /// work: neither the home nor the sign-in appears for nothing. Returns
    /// `true` while it hides the app.
    pub(super) fn draw_first_check(
        &mut self,
        ctx: &mut Context,
        app: &App,
        signed_in: bool,
    ) -> bool {
        let since = *self.welcome.check_at.get_or_insert(ctx.time);
        let unknown = matches!(
            app.library_link,
            LibraryLink::Checking | LibraryLink::Delayed(_)
        );
        let checking = !self.welcome.off
            && !self.welcome.let_in
            && signed_in
            && unknown
            && ctx.time - since < CHECK_LIMIT;
        self.welcome.let_in |= !checking;
        // It dissolves over the app; the sign-in takes its place at once.
        let present = ctx.animate_bool(Id::new("first-check"), checking, Tuning::new(0.35, 1.0));
        if !checking && (present < 0.003 || !signed_in || app.library_link.blocked()) {
            return false;
        }
        look::set_darkness(if app.dark { 1.0 } else { 0.0 });
        let layer = ctx.layer(Id::new("first-check"), Order::Window);
        let area = ctx.screen;
        let mut ui = Ui::new(ctx, layer, Id::new("first-check"), area);
        if checking {
            ui.interact(Id::new("first-check-floor"), area, Sense::Hover);
        }
        ui.painter().fill(area, 0.0, look::page().alpha(present));
        let center = area.center();
        let apple = look::text().alpha(present);
        logo::draw_apple(&mut ui, center - vec2(0.0, 26.0), 56.0, apple);
        // Most of the times the answer comes before there is something to wait for.
        if checking && ui.ctx.time - since > 0.6 {
            spinner(&mut ui, center + vec2(0.0, 40.0), look::secondary());
        }
        ui.ctx.request_repaint();
        checking
    }
}
