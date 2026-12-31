//! The verification code, asked in a card over the sign-in.

use rust_glass::accessibility::Role;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use super::parts::{link, paragraph, proceed_button, quiet_button, spinner};
use super::{appearance as look, GlassApp};
use crate::{App, Message};

/// Digits of a verification code.
const LENGTH: usize = 6;
/// Width of the card.
const CARD: f32 = 340.0;

/// Draws a line for each digit still to come and returns where they are. While
/// the code is checked something turns in their place.
fn digits(ui: &mut Ui, code: &str, name: &str, busy: bool) -> Rect {
    const STEP: f32 = 27.0;
    /// Between the two halves of the code.
    const GAP: f32 = 18.0;
    let row = ui.allocate(vec2(ui.available_width(), 44.0));
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::TextInput, row) {
        node.label(name).value(code);
    }
    if busy {
        spinner(ui, row.center(), look::secondary());
        return row;
    }
    let left = row.center().x - (STEP * (LENGTH - 1) as f32 + GAP) * 0.5;
    let mut typed = code.chars();
    for index in 0..LENGTH {
        let half = if index < LENGTH / 2 { 0.0 } else { GAP };
        let center = vec2(left + index as f32 * STEP + half, row.center().y);
        if let Some(digit) = typed.next() {
            let style = TextStyle::new(28.0).weight(Weight::Medium);
            let layout = ui.layout_text(digit.encode_utf8(&mut [0; 4]), &style);
            let place = Rect::from_center_size(center, vec2(STEP, 40.0));
            ui.painter()
                .text_centered(place, &layout, look::text(), 1.0);
        } else {
            let line = Rect::from_center_size(center, vec2(16.0, 3.0));
            ui.painter().fill(line, Corner::Capsule, look::text());
        }
    }
    row
}

impl GlassApp {
    /// The card with the code, while it is `asked`.
    pub(super) fn draw_code(&mut self, ctx: &mut Context, app: &App, asked: bool) {
        let texts = self.welcome.texts();
        let busy = self.welcome_busy(ctx, app);
        let before = self.welcome.code.len();
        let sms = app.pending_2fa.as_ref().and_then(|p| p.sms.as_ref());
        let mut by_sms = false;
        let mut web = false;
        if asked && !busy {
            let typed = std::mem::take(&mut ctx.input.text);
            let code = &mut self.welcome.code;
            code.extend(typed.chars().filter(char::is_ascii_digit));
            code.truncate(LENGTH);
            if ctx.input.take_key(Key::Backspace) {
                code.pop();
            }
        }
        // A TV has no keys for the digits until its keyboard is up.
        let short = self.welcome.code.len() < LENGTH;
        if asked && !busy && ctx.remote && short && ctx.input.take_key(Key::Enter) {
            ctx.open_remote_keyboard();
        }
        let complete = self.welcome.code.len() == LENGTH;
        // The last digit sends the code by itself.
        let mut submit = complete && before < LENGTH;
        let mut code_row = Rect::NOTHING;
        let mut cancel = false;
        let state = &mut self.welcome;
        let mut open = asked;
        let width = CARD.min(ctx.screen.width() - 40.0);
        modal(ctx, Id::new("welcome-code"), &mut open, width, |ui| {
            ui.spacing = 0.0;
            paragraph(ui, texts.code_title, 17.0, Weight::Semibold, look::text());
            ui.space(6.0);
            let text = if sms.is_some() {
                texts.sms_text
            } else {
                texts.code_text
            };
            paragraph(ui, text, 15.0, Weight::Regular, look::secondary());
            if let Some(phone) = sms.filter(|phone| !phone.number.is_empty()) {
                ui.space(4.0);
                let number = phone.number.as_str();
                paragraph(ui, number, 15.0, Weight::Semibold, look::text());
            }
            ui.space(18.0);
            code_row = digits(ui, &state.code, texts.code_title, busy);
            ui.space(18.0);
            if sms.is_none() {
                by_sms = proceed_button(ui, texts.sms_button, !busy, false);
                ui.space(10.0);
            }
            cancel = quiet_button(ui, texts.cancel, !busy);
            ui.space(8.0);
            web = link(ui, texts.web_offer, 13.0) && !busy;
        });
        // Closed with the Escape key.
        cancel |= asked && !open;
        submit |= complete && asked && ctx.input.take_key(Key::Enter);
        // A phone has no field here to tap: the cells of the digits do it.
        if asked
            && !busy
            && ctx.screen_keyboard
            && ctx.input.released
            && ctx.input.pointer.is_some_and(|p| code_row.contains(p))
        {
            ctx.open_remote_keyboard();
        }
        if !asked || busy {
            return;
        }
        if web {
            self.welcome.code.clear();
            self.send(Message::LoginCancelled);
            self.open_web();
        } else if submit {
            self.welcome.sent_at = Some(ctx.time);
            self.welcome.verifying = true;
            self.send(Message::LoginCodeChanged(self.welcome.code.clone()));
            self.send(Message::LoginCodeSubmit);
            ctx.request_repaint();
        } else if by_sms {
            self.welcome.code.clear();
            self.send(Message::LoginSendSms);
        } else if cancel {
            self.send(Message::LoginCancelled);
        }
    }
}
