//! Pictures of the screens in every language, and on the move.

use super::super::texts::GREETINGS;
use super::*;

/// Every language on the pages that have the most to say, dark this time.
#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn render_every_language() {
    let mut stage = Stage::new(1000, 720, 1.0).await;
    stage.step(&[]);
    stage.app.app.lock().dark = true;
    stage.app.welcome.attempted = true;
    stage.app.app.lock().error = Some("…".into());
    for (index, language) in LANGUAGES.iter().enumerate() {
        stage.app.welcome.language = index;
        stage.app.welcome.web = false;
        for (step, name) in [(Step::Theme, "theme"), (Step::Account, "account")] {
            stage.app.welcome.step = step;
            stage.wait(1.6);
            stage.save(&format!("welcome-{}-{name}", language.tag));
        }
        stage.app.welcome.verifying = true;
        {
            let mut app = stage.app.app.lock();
            app.account_busy = true;
            app.login_password = "secret".into();
        }
        stage.wait(1.6);
        stage.save(&format!("welcome-{}-code", language.tag));
        // Accepted: the account is being connected.
        stage.app.app.lock().login_password.clear();
        stage.wait(2.6);
        stage.save(&format!("welcome-{}-signing", language.tag));
        stage.app.app.lock().account_busy = false;
        stage.app.welcome.web = true;
        stage.wait(1.6);
        stage.save(&format!("welcome-{}-web", language.tag));
    }
    stage.finish();
}

/// Who asks for less motion finds each page whole as soon as the app rests:
/// nothing waits for a frame that never comes.
#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn a_page_at_rest_is_whole_with_less_motion() {
    let mut stage = Stage::new(1000, 720, 1.0).await;
    stage.headless.ctx.theme.reduce_motion = true;
    stage.step(&[]);
    // A greeting that has just taken the place of another one.
    let now = stage.headless.ctx.time;
    stage.app.welcome.hello.woke_at = Some(now - 3.46);
    stage.headless.settle(&mut stage.app, 1.0);
    stage.save("welcome-still-greeting");
    let rested = stage.headless.pixels();
    stage.wait(1.0);
    assert!(
        rested == stage.headless.pixels(),
        "the greeting was not whole"
    );
    for (step, name) in [
        (Step::Language, "languages"),
        (Step::Theme, "theme"),
        (Step::Account, "account"),
    ] {
        stage.app.welcome.step = step;
        stage.headless.settle(&mut stage.app, 3.0);
        assert!(!stage.headless.ctx.wants_repaint(), "{name} never rests");
        stage.save(&format!("welcome-still-{name}"));
        let rested = stage.headless.pixels();
        stage.wait(3.0);
        assert!(rested == stage.headless.pixels(), "{name} was not whole");
    }
    stage.finish();
}

/// Each greeting fully written, with its invitation, in both appearances.
#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn render_every_greeting() {
    let mut stage = Stage::new(900, 600, 1.0).await;
    for (dark, name) in [(false, "light"), (true, "dark")] {
        stage.app.app.lock().dark = dark;
        stage.wait(1.0);
        for index in 0..GREETINGS.len() {
            let now = stage.headless.ctx.time;
            stage.app.welcome.hello.go_to(now, index, 1.9);
            stage.step(&[]);
            stage.save(&format!("welcome-greeting-{name}-{index:02}"));
        }
    }
    stage.finish();
}

/// The first greeting from the apple to its last letter, then the next one that
/// takes its place, on a screen the size of an iPhone.
#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn render_the_greeting_in_motion() {
    let mut stage = Stage::new(402, 874, 1.5).await;
    stage.step(&[]);
    for (name, turn, start, gap) in [
        ("apple", 0, -1.3, 0.16),
        ("drop", 0, -0.27, 0.05),
        ("pen", 0, 0.03, 0.05),
        ("line", 0, 0.7, 0.12),
        ("swap", 6, 0.05, 0.0667),
        ("hint", 7, 0.0, 0.25),
    ] {
        for frame in 0..12 {
            let now = stage.headless.ctx.time;
            let hello = &mut stage.app.welcome.hello;
            hello.go_to(now, turn, start + f64::from(frame) * gap);
            stage.step(&[]);
            stage.save(&format!("hello-{name}-{frame:02}"));
        }
    }
    stage.finish();
}

/// The pages on their way in, a refused password, then the account that is
/// accepted, frame by frame.
#[tokio::test]
#[ignore = "requires a GPU; writes visual previews under target/ui-previews"]
async fn render_the_welcome_in_motion() {
    let mut stage = Stage::new(1000, 720, 1.0).await;
    stage.step(&[]);
    stage.app.welcome.language = 6;
    for (step, name) in [(Step::Theme, "theme"), (Step::Account, "account")] {
        stage.app.welcome.step = step;
        for frame in 0..4 {
            stage.wait(0.12);
            stage.save(&format!("welcome-motion-{name}-{frame}"));
        }
        stage.wait(1.0);
    }
    stage.app.welcome.email = "nom@example.com".into();
    stage.app.welcome.password = "secret".into();
    stage.app.welcome.asks_password = true;
    stage.wait(0.1);
    stage.save("welcome-motion-password");
    stage.wait(1.0);
    stage.app.welcome.attempted = true;
    stage.app.app.lock().error = Some("mot de passe refusé".into());
    stage.wait(0.5);
    stage.save("welcome-motion-refused");
    {
        let mut app = stage.app.app.lock();
        app.error = None;
        app.account_busy = true;
    }
    for frame in 0..24 {
        stage.wait(0.2);
        stage.save(&format!("welcome-motion-signing-{frame:02}"));
    }
    stage.finish();
}

/// The page behind the card of the code hears nothing of what is typed.
#[tokio::test]
#[ignore = "requires a GPU"]
async fn what_is_typed_is_the_code_even_after_tab() {
    let mut stage = Stage::new(1000, 720, 1.0).await;
    stage.step(&[]);
    stage.app.welcome.step = Step::Account;
    stage.app.welcome.email = "nom@example.com".into();
    stage.app.welcome.password = "secret".into();
    stage.app.welcome.asks_password = true;
    stage.wait(1.0);
    stage.app.app.lock().pending_2fa = Some(am_auth::PendingTwoFactor {
        identity_token: String::new(),
        validate_url: String::new(),
        code_sent: true,
        sms: None,
    });
    stage.wait(0.5);
    for (tab, digit) in ["1", "2", "3", "4"].into_iter().enumerate() {
        stage.step(&[Event::Key(Key::Tab)]);
        stage.step(&[Event::Text(digit.into())]);
        assert_eq!(stage.app.welcome.code.len(), tab + 1);
    }
    stage.step(&[Event::Key(Key::Backspace)]);
    assert_eq!(stage.app.welcome.code, "123");
    assert_eq!(stage.app.welcome.email, "nom@example.com");
    assert_eq!(stage.app.welcome.password, "secret");
    stage.finish();
}
