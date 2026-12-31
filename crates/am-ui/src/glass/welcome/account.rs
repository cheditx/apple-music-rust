//! The sign-in to the Apple Account, and what to do when its library does not
//! answer.

use rust_glass::context::HostCommand;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use super::appearance as look;
use super::badge::account_badge;
use super::parts::{
    back_button, column, failure, field, footer, heading, info_link, link, paragraph,
    proceed_button, COLUMN, FIELD, FOOTER,
};
use super::{GlassApp, Step};
use crate::theme::colors;
use crate::{App, Message};

/// Where a forgotten password is reset and a new account created.
const ACCOUNT_URL: &str = "https://account.apple.com/";

/// Two people side by side, the mark Apple puts next to what it does with
/// personal data.
fn privacy_mark(ui: &mut Ui) {
    let area = ui.allocate(vec2(ui.available_width(), 26.0));
    for (x, color) in [
        (9.0, colors::SYSTEM_BLUE),
        (25.0, colors::SYSTEM_BLUE.lerp(Color::WHITE, 0.45)),
    ] {
        let center = vec2(area.min.x + x, area.center().y);
        ui.painter().icon(center, 22.0, Icon::User, color);
    }
}

impl GlassApp {
    /// The address and, in the same group once it is there, the password.
    fn sign_in_fields(&mut self, ui: &mut Ui) {
        let texts = self.welcome.texts();
        let state = &mut self.welcome;
        let opened = ui.make_id("password-opened");
        let open = ui
            .ctx
            .animate_bool(opened, state.asks_password, Tuning::new(0.35, 1.0))
            .clamp(0.0, 1.0);
        let group = ui.allocate(vec2(ui.available_width(), FIELD * (1.0 + open)));
        ui.painter().fill(group, FIELD * 0.5, look::cell());
        let line = rect(group.min.x, group.min.y, group.width(), FIELD);
        let edit = TextEdit::new(&mut state.email).hint(texts.email);
        let email = field(ui, "email", line, edit);
        if open > 0.01 {
            let opacity = std::mem::replace(&mut ui.opacity, open);
            let below = line.translate(vec2(0.0, FIELD * open));
            let edge = rect(line.min.x + 20.0, below.min.y, line.width() - 40.0, 1.0);
            ui.painter().fill(edge, 0.0, look::line());
            let edit = TextEdit::new(&mut state.password).hint(texts.password);
            let password = field(ui, "password", below, edit.password());
            ui.opacity = opacity;
            if std::mem::take(&mut state.focus_password) {
                ui.ctx.set_focus(Some(password.id));
                ui.ctx.request_repaint();
            }
        }
        // Another address needs its own password.
        if email.changed() && state.asks_password {
            state.asks_password = false;
            state.password.clear();
        }
    }

    pub(super) fn draw_sign_in(&mut self, ui: &mut Ui, app: &App, area: Rect, active: bool) {
        let texts = self.welcome.texts();
        let busy = self.welcome_busy(ui.ctx, app);
        let signed_in = app.services.apple.read().is_some();
        let refused = self.welcome.attempted && app.error.is_some() && !busy;
        let mut web = false;
        let subtitle = if signed_in {
            texts.expired
        } else {
            texts.subtitle
        };
        column(ui, area, "welcome-account", COLUMN, FOOTER, |ui| {
            account_badge(ui);
            ui.space(30.0);
            heading(ui, texts.account, subtitle);
            ui.space(18.0);
            self.sign_in_fields(ui);
            if let Some(error) = app.error.as_deref().filter(|_| refused) {
                ui.space(12.0);
                failure(ui, error);
            }
            ui.space(8.0);
            // Offered to who has trouble getting in.
            if signed_in || refused {
                web = link(ui, texts.web_offer, 17.0);
            }
            if info_link(ui, texts.help, 17.0) {
                let page = HostCommand::OpenUrl(ACCOUNT_URL.into());
                ui.ctx.host_commands.push(page);
            }
            ui.space(26.0);
            privacy_mark(ui);
            ui.space(6.0);
            paragraph(ui, texts.privacy, 12.0, Weight::Regular, look::secondary());
        });
        let ready = self.welcome.email.contains('@')
            && (!self.welcome.asks_password || !self.welcome.password.is_empty());
        let mut submit = footer(ui, area, |ui| {
            proceed_button(ui, texts.proceed, ready && !busy, busy)
        });
        submit |= ready && !busy && active && ui.ctx.input.take_key(Key::Enter);
        let back = back_button(ui, area, texts.back);
        if !active {
            return;
        }
        if web && !busy {
            self.open_web();
            ui.ctx.set_focus(None);
        } else if submit && !self.welcome.asks_password {
            self.welcome.asks_password = true;
            self.welcome.focus_password = true;
            ui.ctx.request_repaint();
        } else if submit {
            self.welcome.sent_at = Some(ui.ctx.time);
            self.welcome.attempted = true;
            self.send(Message::LoginEmailChanged(self.welcome.email.clone()));
            self.send(Message::LoginPasswordChanged(self.welcome.password.clone()));
            self.send(Message::LoginSubmit);
        }
        if back && !busy {
            if signed_in {
                // Back to the account there was: maybe it answers now.
                self.send(Message::RetryLibraryLink);
            } else {
                self.welcome.step = Step::Theme;
            }
            ui.ctx.set_focus(None);
        }
    }

    /// The account is there, its library does not answer.
    pub(super) fn draw_unreachable(&mut self, ui: &mut Ui, app: &App, area: Rect, active: bool) {
        let texts = self.welcome.texts();
        let busy = self.welcome_busy(ui.ctx, app);
        let mut sign_in = false;
        let mut web = false;
        column(ui, area, "welcome-unreachable", COLUMN, FOOTER, |ui| {
            account_badge(ui);
            ui.space(30.0);
            heading(ui, texts.unreachable_title, texts.unreachable_text);
            ui.space(14.0);
            sign_in = link(ui, texts.sign_in_again, 17.0);
            web = link(ui, texts.web_offer, 17.0);
        });
        let mut retry = footer(ui, area, |ui| proceed_button(ui, texts.retry, !busy, busy));
        retry |= !busy && active && ui.ctx.input.take_key(Key::Enter);
        if !active || busy {
            return;
        }
        if web {
            self.send(Message::SignInAgain);
            self.open_web();
        } else if sign_in {
            self.send(Message::SignInAgain);
        } else if retry {
            self.welcome.sent_at = Some(ui.ctx.time);
            self.send(Message::RetryLibraryLink);
            ui.ctx.request_repaint();
        }
    }
}
