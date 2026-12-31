//! System tray icon and menu: StatusNotifierItem on Linux, native tray on
//! Windows and macOS.

use crate::lang::tr;
use crate::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    ToggleVisible,
    Quit,
}

fn labels(visible: bool, playing: bool) -> (&'static str, &'static str) {
    (
        if visible { tr("Hide") } else { tr("Show") },
        if playing { tr("Pause") } else { tr("Play") },
    )
}

#[cfg(target_os = "linux")]
mod platform {
    use std::sync::Arc;

    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::StandardItem;
    use ksni::{Icon, MenuItem, Status, Tray as KsniTray};

    use super::{labels, Message, TrayCommand};
    use crate::lang::tr;

    type SendMsg = Arc<dyn Fn(Message) + Send + Sync>;
    type SendCmd = Arc<dyn Fn(TrayCommand) + Send + Sync>;

    pub(super) fn rgba_to_argb(rgba: &[u8]) -> Vec<u8> {
        let mut argb = Vec::with_capacity(rgba.len());
        for px in rgba.chunks_exact(4) {
            argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
        }
        argb
    }

    fn load_icon() -> Vec<Icon> {
        let Some(icon) = crate::app_icon::load() else {
            return Vec::new();
        };
        let Some(img) = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba) else {
            return Vec::new();
        };
        let resized = image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Lanczos3);
        vec![Icon {
            width: 64,
            height: 64,
            data: rgba_to_argb(resized.as_raw()),
        }]
    }

    struct LinuxTray {
        icon: Vec<Icon>,
        visible: bool,
        playing: bool,
        send_msg: SendMsg,
        send_cmd: SendCmd,
    }

    impl KsniTray for LinuxTray {
        fn id(&self) -> String {
            "apple-music-rust".into()
        }

        fn title(&self) -> String {
            "Apple Music Rust".into()
        }

        fn status(&self) -> Status {
            Status::Active
        }

        fn icon_name(&self) -> String {
            "apple-music-rust".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            self.icon.clone()
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            (self.send_cmd)(TrayCommand::ToggleVisible);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let (show_label, play_label) = labels(self.visible, self.playing);
            vec![
                StandardItem {
                    label: show_label.into(),
                    activate: Box::new(|this: &mut Self| {
                        (this.send_cmd)(TrayCommand::ToggleVisible);
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: play_label.into(),
                    activate: Box::new(|this: &mut Self| {
                        (this.send_msg)(Message::TogglePlay);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: tr("Previous").into(),
                    activate: Box::new(|this: &mut Self| {
                        (this.send_msg)(Message::Previous);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: tr("Next").into(),
                    activate: Box::new(|this: &mut Self| {
                        (this.send_msg)(Message::Next);
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: tr("Quit").into(),
                    activate: Box::new(|this: &mut Self| {
                        (this.send_cmd)(TrayCommand::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub(crate) struct Tray {
        handle: Handle<LinuxTray>,
        visible: bool,
        playing: bool,
    }

    impl Tray {
        pub(crate) fn start(
            send_msg: impl Fn(Message) + Send + Sync + 'static,
            send_cmd: impl Fn(TrayCommand) + Send + Sync + 'static,
        ) -> Option<Self> {
            let tray = LinuxTray {
                icon: load_icon(),
                visible: true,
                playing: false,
                send_msg: Arc::new(send_msg),
                send_cmd: Arc::new(send_cmd),
            };
            match tray.spawn() {
                Ok(handle) => Some(Self {
                    handle,
                    visible: true,
                    playing: false,
                }),
                Err(error) => {
                    tracing::warn!(%error, "system tray unavailable");
                    None
                }
            }
        }

        pub(crate) fn sync(&mut self, visible: bool, playing: bool) {
            if self.visible == visible && self.playing == playing {
                return;
            }
            self.visible = visible;
            self.playing = playing;
            self.handle.update(|tray| {
                tray.visible = visible;
                tray.playing = playing;
            });
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            self.handle.shutdown();
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod platform {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::{labels, Message, TrayCommand};
    use crate::lang::tr;

    pub(crate) struct Tray {
        _icon: TrayIcon,
        show_hide: MenuItem,
        play_pause: MenuItem,
        visible: bool,
        playing: bool,
    }

    impl Tray {
        pub(crate) fn start(
            send_msg: impl Fn(Message) + Send + Sync + 'static,
            send_cmd: impl Fn(TrayCommand) + Send + Sync + 'static,
        ) -> Option<Self> {
            let (show_label, play_label) = labels(true, false);
            let show_hide = MenuItem::new(show_label, true, None);
            let play_pause = MenuItem::new(play_label, true, None);
            let previous = MenuItem::new(tr("Previous"), true, None);
            let next = MenuItem::new(tr("Next"), true, None);
            let quit = MenuItem::new(tr("Quit"), true, None);

            let menu = Menu::new();
            let _ = menu.append(&show_hide);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&play_pause);
            let _ = menu.append(&previous);
            let _ = menu.append(&next);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&quit);

            let mut builder = TrayIconBuilder::new()
                .with_tooltip("Apple Music Rust")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false);
            if let Some(icon) = crate::app_icon::load() {
                if let Ok(icon) = Icon::from_rgba(icon.rgba, icon.width, icon.height) {
                    builder = builder.with_icon(icon);
                }
            }

            let tray = match builder.build() {
                Ok(tray) => tray,
                Err(error) => {
                    tracing::warn!(%error, "system tray unavailable");
                    return None;
                }
            };

            let (show_id, play_id, prev_id, next_id, quit_id) = (
                show_hide.id().clone(),
                play_pause.id().clone(),
                previous.id().clone(),
                next.id().clone(),
                quit.id().clone(),
            );

            let cmd_for_click = std::sync::Arc::new(send_cmd);
            let cmd_for_menu = cmd_for_click.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    cmd_for_click(TrayCommand::ToggleVisible);
                }
            }));

            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let id = event.id;
                if id == show_id {
                    cmd_for_menu(TrayCommand::ToggleVisible);
                } else if id == play_id {
                    send_msg(Message::TogglePlay);
                } else if id == prev_id {
                    send_msg(Message::Previous);
                } else if id == next_id {
                    send_msg(Message::Next);
                } else if id == quit_id {
                    cmd_for_menu(TrayCommand::Quit);
                }
            }));

            Some(Self {
                _icon: tray,
                show_hide,
                play_pause,
                visible: true,
                playing: false,
            })
        }

        pub(crate) fn sync(&mut self, visible: bool, playing: bool) {
            if self.visible == visible && self.playing == playing {
                return;
            }
            self.visible = visible;
            self.playing = playing;
            let (show_label, play_label) = labels(visible, playing);
            self.show_hide.set_text(show_label);
            self.play_pause.set_text(play_label);
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
            MenuEvent::set_event_handler(None::<fn(MenuEvent)>);
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod platform {
    use super::{Message, TrayCommand};

    pub(crate) struct Tray;

    impl Tray {
        pub(crate) fn start(
            _send_msg: impl Fn(Message) + Send + Sync + 'static,
            _send_cmd: impl Fn(TrayCommand) + Send + Sync + 'static,
        ) -> Option<Self> {
            None
        }

        pub(crate) fn sync(&mut self, _visible: bool, _playing: bool) {}
    }
}

pub(crate) use platform::Tray;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_labels_reflect_visibility_and_playback() {
        assert_eq!(labels(true, false), ("Hide", "Play"));
        assert_eq!(labels(false, true), ("Show", "Pause"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rgba_converts_to_argb() {
        assert_eq!(
            platform::rgba_to_argb(&[10, 20, 30, 255, 1, 2, 3, 0]),
            vec![255, 10, 20, 30, 0, 1, 2, 3]
        );
    }
}
