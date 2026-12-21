#![forbid(unsafe_code)]

mod app;
mod theme;
mod views;

use iced::{Size, window};

fn main() -> iced::Result {
    let _ = dqxpenguin_core::logging::init_logging(false);
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title("DQXPenguin — Dragon Quest X Online")
        .theme(|_: &app::App| theme::dusk())
        .subscription(app::App::subscription)
        .window(window::Settings {
            size: Size::new(1280., 800.),
            min_size: Some(Size::new(960., 640.)),
            ..Default::default()
        })
        .run()
}
