#![forbid(unsafe_code)]

mod app;
mod theme;
mod views;

use iced::{Size, window};

// Fit a 632 × 157 Hiroba slide at 160 px high plus the sidebar and card margins.
const INITIAL_SIZE: Size = Size::new(1000., 800.);

fn main() -> iced::Result {
    let _ = dqxpenguin_core::logging::init_logging(false);
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title("DQXPenguin — Dragon Quest X Online")
        .theme(|_: &app::App| theme::classic())
        .subscription(app::App::subscription)
        .window(window::Settings {
            size: INITIAL_SIZE,
            min_size: Some(Size::new(960., 640.)),
            ..Default::default()
        })
        .run()
}
