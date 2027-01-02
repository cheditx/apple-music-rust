use super::*;
use rust_glass::input::Event;

/// Every bare button of the bar lights up alike: a round light as large as the
/// button. Shuffle and repeat had none.
#[tokio::test]
#[ignore = "requires a GPU"]
async fn the_buttons_of_the_bar_light_up_alike() {
    let services = services().await;
    for (width, dark) in [(1280u32, true), (1280, false), (900, true)] {
        let mut app = preview_app(services.clone());
        app.app.lock().dark = dark;
        let mut host = Headless::new(width, 800, 1.0).expect("GPU headless renderer");
        app.setup(&mut host.ctx);
        host.ctx.set_accessibility(true);
        host.settle(&mut app, 1.0);
        let rest = host.pixels();
        let nodes = host.ctx.access_nodes();
        let buttons: Vec<(&str, Rect)> = [
            tr("Shuffle"),
            tr("Don’t Repeat"),
            tr("Previous"),
            tr("Next"),
            tr("Add to Favourites"),
            tr("Effects"),
            tr("Volume"),
            tr("Queue"),
            tr("Lyrics"),
        ]
        .into_iter()
        .filter_map(|name| {
            let y = 700.0;
            let found = |n: &&rust_glass::accessibility::Node| n.label == name && n.rect.min.y > y;
            nodes.iter().find(found).map(|n| (name, n.rect))
        })
        .collect();
        println!("{width}: {buttons:?}");
        assert!(buttons.len() >= 5);
        let mut all = image::RgbaImage::new(100 * buttons.len() as u32, 100);
        for (index, (name, area)) in buttons.iter().enumerate() {
            host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(area.center())]);
            // Before the tooltip comes.
            for _ in 0..20 {
                host.step(&mut app, 1.0 / 60.0, &[]);
            }
            let lit = host.pixels();
            let whole = image::RgbaImage::from_raw(width, 800, lit.clone()).expect("picture");
            let c = area.center();
            let part = image::imageops::crop_imm(&whole, c.x as u32 - 25, c.y as u32 - 25, 50, 50);
            let filter = image::imageops::FilterType::Nearest;
            let part = image::imageops::resize(&part.to_image(), 100, 100, filter);
            image::imageops::replace(&mut all, &part, index as i64 * 100, 0);
            let off = |at: Vec2| {
                let at = (at.y as usize * width as usize + at.x as usize) * 4;
                (0..3).map(|i| lit[at + i].abs_diff(rest[at + i])).max()
            };
            let edge = area.width() * 0.5 - 3.0;
            for side in [
                vec2(0.0, -edge),
                vec2(0.0, edge),
                vec2(edge, 0.0),
                vec2(-edge, 0.0),
            ] {
                assert!(
                    off(c + side) > Some(5),
                    "{name} {width}: no light at {side:?}"
                );
            }
            let corner = Vec2::splat(edge);
            assert!(off(c + corner) <= Some(3), "{name} {width}: not round");
            host.step(&mut app, 1.0 / 60.0, &[Event::PointerLeft]);
            host.settle(&mut app, 0.5);
        }
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-previews");
        std::fs::create_dir_all(&folder).expect("preview folder");
        all.save(folder.join(format!("bar-hover-{width}-{dark}.png")))
            .expect("preview");
    }
    services.engine.shutdown();
}

/// Shuffle and repeat that are on keep the same square plate under the pointer, and
/// AirPlay has its button in both looks of the bar, also in a small window.
#[tokio::test]
#[ignore = "requires a GPU"]
async fn modes_that_are_on_keep_their_plate_and_airplay_its_place() {
    use am_config::InterfaceStyle::{Classic, Golden};
    let services = services().await;
    for (style, look) in [(Classic, "classic"), (Golden, "golden")] {
        for (width, dark) in [(1280u32, true), (1280, false), (900, true), (620, true)] {
            services.config.lock().ui.interface = style;
            services.config.lock().audio.effect = am_core::effect::Effect::new(1.2, 0.0);
            let mut app = preview_app(services.clone());
            {
                let mut state = app.app.lock();
                state.dark = dark;
                state.shuffle = true;
                state.repeat = crate::Repeat::One;
                state.now = Some(track(0));
            }
            let mut host = Headless::new(width, 800, 1.0).expect("GPU headless renderer");
            app.setup(&mut host.ctx);
            host.ctx.set_accessibility(true);
            let image = host.ctx.add_image(256, 256, cover_pixels());
            let cover = artwork().sized(ARTWORK_DETAIL_SIZE);
            app.covers.insert(cover.clone(), image, None);
            app.covers.set_color(&cover, Color::rgb(0.55, 0.06, 0.09));
            host.settle(&mut app, 3.0);
            let find = |host: &Headless, name: &str| {
                let nodes = host.ctx.access_nodes();
                let found =
                    |n: &&rust_glass::accessibility::Node| n.label == name && n.rect.min.y > 600.0;
                nodes.iter().find(found).map(|n| n.rect)
            };
            let airplay = find(&host, "AirPlay");
            let airplay = airplay.unwrap_or_else(|| panic!("no AirPlay, {look} {width}"));
            assert!(airplay.min.x > 0.0 && airplay.max.x < width as f32);
            save_preview(
                &host,
                width,
                800,
                &format!("bar-modes-{look}-{width}-{dark}"),
            );

            // The lyrics button is on over its own page only.
            app.app.lock().screen = Screen::Lyrics;
            host.settle(&mut app, 3.0);
            save_preview(
                &host,
                width,
                800,
                &format!("bar-modes-{look}-{width}-{dark}-lyrics"),
            );
            let pixel = |host: &Headless, at: Vec2| {
                let at = (at.y as usize * width as usize + at.x as usize) * 4;
                let all = host.pixels();
                [all[at], all[at + 1], all[at + 2]]
            };
            let close = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| a[i].abs_diff(b[i]) < 12);
            for name in ["Shuffle On", "Effects", "Lyrics"] {
                let Some(area) = find(&host, tr(name)) else {
                    assert_eq!(name, "Effects", "{look} {width}");
                    continue;
                };
                let half = area.width() * 0.5;
                // Just inside the corner of the square: a circle would leave it out.
                let inside = area.center() + Vec2::splat(half - 6.0);
                let corner = area.center() + Vec2::splat(half - 1.0);
                let (rest, outside) = (pixel(&host, inside), pixel(&host, corner));
                let why = format!("{name}, {look} {width}");
                assert!(!close(rest, outside), "{why}: no plate");
                host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(area.center())]);
                for _ in 0..20 {
                    host.step(&mut app, 1.0 / 60.0, &[]);
                }
                save_preview(
                    &host,
                    width,
                    800,
                    &format!("bar-modes-{look}-{width}-{dark}-{name}"),
                );
                assert!(close(rest, pixel(&host, inside)), "{why}: inside");
                assert!(close(outside, pixel(&host, corner)), "{why}: corner");
                host.step(&mut app, 1.0 / 60.0, &[Event::PointerLeft]);
                host.settle(&mut app, 1.0);
            }
        }
    }
    services.engine.shutdown();
}
