pub mod wizard;

use crate::{
    app::{App, Message, Screen, Setup},
    theme::*,
};
use iced::{
    Element, Fill,
    widget::{center, column, row, scrollable, space, text},
};

pub fn view(app: &App) -> Element<'_, Message> {
    match app {
        App::Loading => {
            center(column![brand(), text("Opening your settings…").color(MUTED)].spacing(18)).into()
        }
        App::Failed(error) => center(
            card(
                column![
                    brand(),
                    text(error),
                    action("Retry", Some(Message::Retry), true)
                ]
                .spacing(18),
            )
            .max_width(460),
        )
        .into(),
        App::Ready(setup) if setup.screen == Screen::Wizard => wizard::view(setup),
        App::Ready(setup) => shell(setup),
    }
}

fn shell(setup: &Setup) -> Element<'_, Message> {
    use Screen::*;
    let mut rail = column![brand(), space().height(22)].spacing(10);
    for (screen, label) in [
        (Home, "Home"),
        (Settings, "Settings"),
        (Diagnostics, "Diagnostics"),
        (Uninstall, "Uninstall"),
    ] {
        rail = rail.push(choice(
            heading(label, 16),
            setup.screen == screen,
            Message::Screen(screen),
        ));
    }
    let rail = rail
        .push(space().height(Fill))
        .push(action("Open Setup", Some(Message::Screen(Wizard)), true).width(Fill));
    row![
        panel(rail, INSET, LINE).width(250).height(Fill).padding(22),
        scrollable(summary(setup)).height(Fill).width(Fill)
    ]
    .into()
}

fn summary(setup: &Setup) -> Element<'_, Message> {
    let (title, description) = match setup.screen {
        Screen::Home => (
            "Dragon Quest X Online",
            "Open Setup to review your game files or install an expansion.",
        ),
        Screen::Settings => (
            "Settings",
            "Open Setup to change the game folder or translation preferences.",
        ),
        Screen::Diagnostics => (
            "Diagnostics",
            "Use System Check in setup to review compatibility and disk space.",
        ),
        Screen::Uninstall => (
            "Uninstall",
            "Removing this folder permanently erases unregistered Easy Play characters. Removal is unavailable here.",
        ),
        Screen::Wizard => unreachable!(),
    };
    let status = if setup.scanning {
        "Checking game files…"
    } else if setup.game() {
        "Game files detected"
    } else {
        "Game files not confirmed"
    };
    let mode = if setup.profile().clarity_enabled {
        "English translation selected"
    } else {
        "Japanese only"
    };
    let mut body = column![
        heading(title, 32),
        text(description).color(if setup.screen == Screen::Uninstall {
            AMBER
        } else {
            MUTED
        }),
        card(
            column![
                heading(status, 18),
                text(setup.profile().prefix_dir.display().to_string()).color(MUTED),
                text(mode)
            ]
            .spacing(12)
        )
    ]
    .padding(36)
    .spacing(24);
    if let Some(error) = &setup.error {
        body = body.push(text(error).color(AMBER));
    }
    body.into()
}
