pub mod diagnostics;
pub mod errors;
mod home;
mod settings;
mod uninstall;
pub mod wizard;

use crate::{
    app::{App, HelpTopic, Message, Screen, Setup},
    theme::*,
};
use iced::{
    Center, Color, Element, Fill,
    widget::{center, column, row, scrollable, space, text},
};

pub fn view(app: &App) -> Element<'_, Message> {
    match app {
        App::Loading => {
            center(column![brand(), text("Opening your settings…").color(MUTED)].spacing(16)).into()
        }
        App::Failed(error) => center(
            card(
                column![
                    brand(),
                    text(error),
                    action("Retry", Some(Message::Retry), true)
                ]
                .spacing(16),
            )
            .max_width(480),
        )
        .into(),
        App::Ready(setup) if setup.screen == Screen::Wizard => wizard::view(setup),
        App::Ready(setup) => shell(setup),
    }
}

pub(crate) fn notice_with_help<'a>(
    summary: &'a str,
    accent: Color,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    let open = expanded == Some(topic);
    let mut inner = column![
        row![
            text(summary).size(14).color(IVORY).width(Fill),
            chip(
                if open { "Hide details" } else { "Learn more" },
                open,
                Some(Message::ToggleHelp(topic)),
            )
        ]
        .spacing(12)
        .align_y(Center),
    ]
    .spacing(12);
    if open {
        let (title, lines) = topic.content();
        let mut details = column![heading(title, 14).color(IVORY)].spacing(8);
        for line in lines {
            details = details.push(text(*line).size(13).color(MUTED));
        }
        inner = inner.push(divider()).push(details);
    }
    callout(inner, accent).into()
}

fn shell(setup: &Setup) -> Element<'_, Message> {
    use Screen::*;
    let mut rail = column![brand(), space().height(20)].spacing(8);
    for (screen, label_text) in [
        (Home, "Home"),
        (Settings, "Settings"),
        (Diagnostics, "Diagnostics"),
        (Uninstall, "Uninstall"),
    ] {
        rail = rail.push(
            choice(
                label(label_text, 15),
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
    let mut top = row![heading(title, 28).width(Fill)]
        .spacing(12)
        .align_y(Center);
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
        page = page.push(text(info).size(14).color(GOLD));
    }
    if let Some(error) = &setup.error {
        page = page.push(callout(
            row![
                text(error).size(14).width(Fill),
                chip("Dismiss", false, Some(Message::Dismiss))
            ]
            .spacing(12)
            .align_y(Center),
            RED,
        ));
    }
    row![
        panel(rail, INSET, LINE).width(240).height(Fill).padding(20),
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
