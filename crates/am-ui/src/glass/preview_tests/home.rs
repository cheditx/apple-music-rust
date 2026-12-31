use super::*;
use am_applemusic::home::{HomeItem, HomeSection, ItemKind, Pick};
use rust_glass::input::Event;

/// Two colors that run into each other, for a cover or an upright picture.
fn picture(app: &mut GlassApp, host: &mut Headless, name: &str, colors: [u32; 2]) {
    const SIDE: u32 = 256;
    let [from, to] = colors.map(Color::hex);
    let pixels: Vec<u8> = (0..SIDE * SIDE)
        .flat_map(|at| {
            let (x, y) = ((at % SIDE) as f32, (at / SIDE) as f32);
            let wave = (x * 0.018 + (y * 0.014).sin() * 2.0).sin() * 0.5 + 0.5;
            let color = from.lerp(to, wave);
            [color.r, color.g, color.b, 1.0].map(|part| (part * 255.0) as u8)
        })
        .collect();
    let image = host.ctx.add_image(SIDE, SIDE, pixels);
    app.covers
        .insert(format!("preview://{name}/800/800"), image, None);
}

const COLORS: [[u32; 2]; 6] = [
    [0xFF9A8B, 0xF5003D],
    [0xFF3FA4, 0xFF3FA4],
    [0x1B3A5C, 0x0D0F14],
    [0x5B2BD9, 0x1FA97A],
    [0xE8A33D, 0x7A3B12],
    [0xD9D9D9, 0x8A8F98],
];

fn item(index: usize, kind: ItemKind, words: [&str; 4], tall: bool) -> HomeItem {
    let [title, subtitle, reason, notes] = words;
    let picture = || am_core::Artwork {
        url_template: format!("preview://home-{}/{{w}}/{{h}}", index % COLORS.len()),
        width: None,
        height: None,
    };
    let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
    let own = if title == "Favourite Songs" {
        "pl.u-"
    } else {
        ""
    };
    HomeItem {
        kind,
        id: format!("{own}{index}"),
        title: title.into(),
        subtitle: subtitle.into(),
        artwork: Some(picture()),
        motion: None,
        pick: Box::new(Pick {
            reason: some(reason),
            notes: some(notes),
            tall: tall.then(picture),
            motion: None,
        }),
    }
}

pub(super) fn sections() -> Vec<HomeSection> {
    let section = |title: &str, hero, recent, items| HomeSection {
        title: title.into(),
        hero,
        recent,
        items,
        tracks: Vec::new(),
    };
    let names = "Studio Aurora, Mira Lane, Night Choir, Ivo Marsh, Blue Hour and more";
    let picks = vec![
        item(
            0,
            ItemKind::Playlist,
            ["Mix", "", "Made for You", names],
            true,
        ),
        item(
            1,
            ItemKind::Station,
            [
                "Love",
                "",
                "Mood for You",
                "Romantic music that captures the perfect mood.",
            ],
            true,
        ),
        item(
            2,
            ItemKind::Playlist,
            [
                "Favourite Songs",
                "",
                "Made By You",
                "All the songs that made you reach for the star.",
            ],
            false,
        ),
        item(
            3,
            ItemKind::Album,
            ["Harbour Lights - EP", "Mira Lane", "New Release", ""],
            false,
        ),
        item(
            4,
            ItemKind::Album,
            [
                "Glass Rivers and Other Songs of the North",
                "Night Choir",
                "Recently Added",
                "",
            ],
            true,
        ),
        item(
            5,
            ItemKind::Station,
            [
                "Studio Aurora & Similar Artists Station",
                "",
                "Featuring Studio Aurora",
                "",
            ],
            true,
        ),
        item(
            6,
            ItemKind::Playlist,
            ["Chill", "", "Made for You", names],
            true,
        ),
    ];
    let small = |from: usize| {
        let names = [
            "Discovery Station",
            "Listening These Days",
            "Harbour - Single",
            "Blue Hour",
        ];
        (0..9)
            .map(|at| {
                item(
                    from + at,
                    ItemKind::Album,
                    [names[at % 4], "Mira Lane", "", ""],
                    false,
                )
            })
            .collect()
    };
    vec![
        section("Top Picks for You", true, false, picks),
        section("Recently Played", false, true, small(2)),
        section("Studio Aurora Fans Like", false, false, small(4)),
        section("New Releases", false, false, small(1)),
    ]
}

pub(super) fn stage(services: Arc<Services>, dark: bool, size: (u32, u32)) -> (GlassApp, Headless) {
    // San Francisco can't be in the repository: say where a copy of it is.
    static FONTS: std::sync::Once = std::sync::Once::new();
    FONTS.call_once(|| {
        let Some(from) = std::env::var_os("SAN_FRANCISCO") else {
            return;
        };
        let folder = crate::apple_fonts::folder(&services.paths.data_dir);
        std::fs::create_dir_all(&folder).expect("fonts folder");
        for name in [crate::apple_fonts::DISPLAY, crate::apple_fonts::TEXT] {
            // Another test may be reading it: a copy already there stays.
            if !folder.join(name).exists() {
                std::fs::copy(std::path::Path::new(&from).join(name), folder.join(name))
                    .expect(name);
            }
        }
    });
    let mut app = preview_app(services);
    {
        let mut state = app.app.lock();
        state.dark = dark;
        state.now = None;
        state.home.sections = sections();
    }
    app.window_buttons = am_config::WindowButtons::Mac;
    let mut host = Headless::new(size.0, size.1, 1.0).expect("preview renderer");
    app.setup(&mut host.ctx);
    let cover = host.ctx.add_image(256, 256, cover_pixels());
    app.covers
        .insert("preview://cover/800/800".into(), cover, None);
    for (index, colors) in COLORS.into_iter().enumerate() {
        picture(&mut app, &mut host, &format!("home-{index}"), colors);
    }
    // Until the scroll bars are gone.
    host.settle(&mut app, 2.0);
    (app, host)
}

/// The two windows measured on a Mac, and the usual one of this app.
#[tokio::test]
#[ignore = "requires a GPU; writes ../../target/ui-previews/home-*.png"]
async fn renders_home_as_on_a_mac() {
    let services = services().await;
    for (theme, dark) in [("light", false), ("dark", true)] {
        for (size, middle) in [
            ((980, 602), 298.0),
            ((1090, 709), 322.0),
            ((1440, 900), 335.0),
        ] {
            let (mut app, mut host) = stage(services.clone(), dark, size);
            let name = format!("home-{}-{theme}", size.0);
            save_preview(&host, size.0, size.1, &name);
            // Over the cards, then on the arrow, which stands between the last
            // whole card and the next one.
            let over = vec2(size.0 as f32 * 0.6, middle);
            host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(over)]);
            host.settle(&mut app, 0.5);
            save_preview(&host, size.0, size.1, &format!("{name}-over"));
            let arrow = vec2(size.0 as f32 - 34.0, middle);
            for event in [
                Event::PointerMoved(arrow),
                Event::PointerDown,
                Event::PointerUp,
            ] {
                host.step(&mut app, 1.0 / 60.0, &[event]);
            }
            host.settle(&mut app, 1.5);
            save_preview(&host, size.0, size.1, &format!("{name}-moved"));
        }
    }
    services.engine.shutdown();
}
