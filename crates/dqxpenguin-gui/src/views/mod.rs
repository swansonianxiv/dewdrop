pub mod diagnostics;
pub mod errors;
mod home;
mod settings;
mod uninstall;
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
        rail = rail.push(
            choice(
                heading(label, 16),
                setup.screen == screen,
                Message::Screen(screen),
            )
            .on_press_maybe(
                (setup.job.is_none() && !setup.picking).then_some(Message::Screen(screen)),
            ),
        );
    }
    let rail = rail.push(space().height(Fill)).push(
        action(
            "Open Setup",
            (setup.job.is_none() && !setup.picking).then_some(Message::Screen(Wizard)),
            true,
        )
        .width(Fill),
    );
    let (title, content) = match setup.screen {
        Home => ("Dragon Quest X Online", home::view(setup)),
        Settings => ("Settings", settings::view(setup)),
        Diagnostics => ("Diagnostics", diagnostics::view(setup)),
        Uninstall => ("Uninstall", uninstall::view(setup)),
        Wizard => unreachable!(),
    };
    let mut top = row![heading(title, 29).width(Fill)]
        .spacing(12)
        .align_y(iced::Center);
    if !setup.saved {
        top = top.push(badge("Unsaved changes", AMBER));
    }
    if setup.screen == Settings {
        top = top.push(action(
            "Save Settings",
            setup.start(crate::app::Job::Save),
            true,
        ));
    }
    let mut page = column![top].spacing(16).padding([24, 28]).width(Fill);
    let status = if let Some(job) = setup.job {
        Some(job.activity())
    } else if setup.scanning {
        Some("Refreshing status…")
    } else if setup.picking {
        Some("Waiting for selection…")
    } else {
        setup.notice
    };
    if let Some(info) = status {
        page = page.push(text(info).color(GOLD));
    }
    if let Some(error) = &setup.error {
        page = page.push(callout(
            row![
                text(error).width(Fill),
                chip("Dismiss", false, Some(Message::Dismiss))
            ]
            .spacing(10)
            .align_y(iced::Center),
            RED,
        ));
    }
    row![
        panel(rail, INSET, LINE).width(236).height(Fill).padding(20),
        page.push(
            scrollable(
                iced::widget::container(content)
                    .width(Fill)
                    .padding(iced::Padding::default().right(16))
            )
            .id("page")
            .height(Fill)
        )
    ]
    .into()
}
