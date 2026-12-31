//! The first screens of someone who is not signed in, after the setup of an
//! iPhone: a greeting written by hand in many languages, dragged up with the
//! mouse, then the choice of the language and the sign-in to Apple.

use rust_glass::prelude::*;

use super::GlassApp;
use crate::theme::colors;
use crate::{App, LibraryLink, Message, Screen};

mod account;
mod appearance;
mod badge;
mod code;
mod first_check;
mod greeting;
mod hello;
mod ink;
mod languages;
mod miniature;
mod parts;
mod picture;
mod signing;
mod texts;
mod theme;
mod wake;
pub(super) mod web;
mod word;

use appearance as look;
use texts::Language;
pub(crate) use texts::LANGUAGES;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Greeting,
    Language,
    /// Light or dark.
    Theme,
    Account,
}

#[derive(Default)]
pub(super) struct Welcome {
    step: Step,
    /// Never shown: the tests of the other pages have no account.
    off: bool,
    /// The first check of the account is over: the app, or what is missing, shows.
    let_in: bool,
    /// When that check began.
    check_at: Option<f64>,
    /// The sign-in is asked, rather than another try with the saved account.
    asks_sign_in: bool,
    /// The screens were wanted in the last frame.
    wanted: bool,
    /// Nothing of the app shows behind them.
    pub(super) covers: bool,
    /// Some of them is on screen, even while they leave.
    pub(super) shown: bool,
    hello: hello::Hello,
    /// How far the greeting is up, in windows.
    lift: Spring,
    speed: f32,
    opened: bool,
    language: usize,
    email: String,
    password: String,
    asks_password: bool,
    /// The password field takes the focus as soon as it is drawn.
    focus_password: bool,
    code: String,
    /// The code was sent: its page stays until Apple has answered.
    verifying: bool,
    /// Apple accepted the account: its own page stays until it is connected.
    signing: bool,
    signing_at: Option<f64>,
    /// When a request was last sent. The app takes a moment to report it.
    sent_at: Option<f64>,
    attempted: bool,
    /// The temporary way in, on the web, is shown in place of the sign-in.
    web: bool,
    /// Apple's page is open to sign in on.
    browser: bool,
    /// This computer can't show Apple's page: the token is pasted instead.
    no_browser: bool,
    token: String,
}

impl Welcome {
    #[cfg(test)]
    pub(super) fn dismissed() -> Self {
        Self {
            off: true,
            ..Default::default()
        }
    }

    /// Back to the start, forgetting what was typed. Who has already signed in
    /// once goes straight to the account, in the language of the `catalog`.
    fn restart(&mut self, signed_in: bool, catalog: &str) {
        let short = |tag: &str| tag.split('-').next().map(str::to_lowercase);
        let language = LANGUAGES
            .iter()
            .position(|language| language.tag == catalog)
            .or_else(|| {
                LANGUAGES
                    .iter()
                    .position(|language| short(language.tag) == short(catalog))
            })
            .filter(|_| signed_in);
        *self = Self {
            step: if signed_in {
                Step::Account
            } else {
                Step::Greeting
            },
            language: language.unwrap_or(self.language),
            ..Default::default()
        };
    }

    fn texts(&self) -> &'static Language {
        &LANGUAGES[self.language.min(LANGUAGES.len() - 1)]
    }
}

impl GlassApp {
    /// Draws the welcome when nobody is signed in, or when the library of the
    /// account does not answer: the app needs both. Returns `true` while it
    /// hides the whole app, which then need not be drawn.
    pub(super) fn draw_welcome(&mut self, ctx: &mut Context, app: &App) -> bool {
        let signed_in = app.services.apple.read().is_some();
        let link = app.library_link;
        let account_page = matches!(app.screen, Screen::Account);
        if self.draw_first_check(ctx, app, signed_in) {
            return true;
        }
        // A new sign-in waits here for the library.
        let waiting = link == LibraryLink::Checking && self.welcome.wanted;
        let wanted = !self.welcome.off && (!signed_in || link.blocked() || waiting);
        if wanted && !self.welcome.wanted {
            let catalog = app.config().apple_music.language;
            self.welcome.hello.release(ctx);
            self.welcome.restart(signed_in, &catalog);
        }
        if !signed_in || link == LibraryLink::SignInNeeded {
            self.welcome.asks_sign_in = true;
        } else if link == LibraryLink::Unreachable {
            self.welcome.asks_sign_in = false;
        }
        if !wanted && self.welcome.wanted {
            // Neither the password nor the focus outlive the screens.
            self.welcome.password.clear();
            self.welcome.code.clear();
            self.welcome.token.clear();
            ctx.set_focus(None);
            if signed_in && account_page {
                self.send(Message::Navigate(Screen::Home));
            }
        }
        self.welcome.wanted = wanted;
        if !(wanted && self.welcome.web && self.welcome.browser) {
            self.web_signin = None;
        }
        let present = ctx.animate_bool(Id::new("welcome"), wanted, Tuning::new(0.6, 1.0));
        self.welcome.shown = present > 0.003;
        self.welcome.covers = wanted && present > 0.998;
        if !self.welcome.shown {
            self.welcome.hello.release(ctx);
            return false;
        }

        let theme = ctx.theme.clone();
        let darkness = ctx.animate_bool(Id::new("welcome-dark"), app.dark, Tuning::SMOOTH);
        look::set_darkness(darkness.clamp(0.0, 1.0));
        ctx.theme.dark = app.dark;
        ctx.theme.accent = colors::SYSTEM_BLUE;
        ctx.theme.body_size = 17.0;
        ctx.theme.control_height = 52.0;
        ctx.theme.spacing = 0.0;
        // Below the window buttons and the notifications.
        let layer = ctx.layer(Id::new("welcome"), Order::Window);
        let area = ctx
            .screen
            .translate(vec2(0.0, (present - 1.0) * ctx.screen.height()));
        let mut ui = Ui::new(ctx, layer, Id::new("welcome"), area);
        ui.interact(Id::new("welcome-floor"), area, Sense::Hover);
        self.draw_welcome_pages(&mut ui, app, area, wanted);
        if self.welcome.step == Step::Greeting {
            self.draw_greeting(&mut ui, area, wanted);
        }
        ctx.theme = theme;
        self.welcome.covers
    }

    fn draw_welcome_pages(&mut self, ui: &mut Ui, app: &App, area: Rect, active: bool) {
        ui.painter().fill(area, 0.0, look::page());
        if self.welcome.step == Step::Greeting && self.welcome.lift.value <= 0.001 {
            return;
        }
        if active && !self.welcome_busy(ui.ctx, app) {
            self.welcome.verifying = false;
            self.welcome.signing = false;
        }
        // The password is forgotten as soon as Apple accepts it.
        let accepted = self.welcome.web || app.login_password.is_empty();
        self.welcome.signing |=
            app.account_busy && self.welcome.attempted && accepted && app.pending_2fa.is_none();
        let asks_code = (app.pending_2fa.is_some() || self.welcome.verifying)
            && self.welcome.step == Step::Account;
        if !asks_code {
            self.welcome.code.clear();
        }
        let current = match self.welcome.step {
            Step::Greeting | Step::Language => 0,
            Step::Theme => 1,
            Step::Account if self.welcome.signing || self.welcome.web => 3,
            Step::Account => 2,
        };
        let position = ui.ctx.animate(
            Id::new("welcome-page"),
            current as f32,
            Tuning::new(0.5, 1.0),
        );
        for page in 0..4 {
            let away = page as f32 - position;
            if away <= -0.998 || away >= 0.998 {
                continue;
            }
            // The page that leaves moves less than the one that covers it.
            let shift = if away < 0.0 { away * 0.3 } else { away };
            let place = area.translate(vec2(shift * area.width(), 0.0));
            let id = Id::new(("welcome-page", page));
            if away > 0.001 {
                ui.painter()
                    .shadow(place, 0.0, 18.0, Color::black(0.18 * (1.0 - away)));
            }
            ui.painter().fill(place, 0.0, look::page());
            ui.interact(id, place, Sense::Hover);
            let active = active && page == current;
            ui.in_rect(id.0, place, |ui| match page {
                0 => self.draw_languages(ui, place, active),
                1 => self.draw_theme(ui, app, place, active),
                2 if self.welcome.asks_sign_in => {
                    self.draw_sign_in(ui, app, place, active && !asks_code);
                }
                2 => self.draw_unreachable(ui, app, place, active),
                _ if self.welcome.web && !self.welcome.signing => {
                    self.draw_web(ui, app, place, active);
                }
                _ => self.draw_signing(ui, app, place),
            });
            if away < 0.0 {
                ui.painter().fill(place, 0.0, Color::black(-away * 0.12));
            }
        }
        if position < 2.002 || (self.welcome.web && !self.welcome.signing) {
            self.welcome.signing_at = None;
        }
        let asked = active && asks_code && !self.welcome.signing;
        self.draw_code(ui.ctx, app, asked);
    }

    /// A request is on its way. The app reports it a few frames later.
    fn welcome_busy(&self, ctx: &Context, app: &App) -> bool {
        let just_sent = self
            .welcome
            .sent_at
            .is_some_and(|sent| ctx.time - sent < 0.4);
        let checking =
            app.library_link == LibraryLink::Checking && app.services.apple.read().is_some();
        app.account_busy || just_sent || checking
    }
}

#[cfg(test)]
mod tests;
