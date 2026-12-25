pub mod diagnostics;
pub mod errors;
mod home;
pub mod icons;
mod settings;
mod uninstall;
pub mod wizard;

use crate::{
    app::{App, HelpTopic, Job, Message, Screen, Setup},
    theme::*,
};
use iced::{
    Border, Center, Color, Element, Fill,
    widget::{button, center, column, container, row, scrollable, space, text},
};
use icons::Icon;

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

fn help_drawer<'a>(
    lead: Option<(Icon, Color)>,
    summary: &'a str,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    let open = expanded == Some(topic);
    let mut header = row![].spacing(12).align_y(Center);
    if let Some((kind, tint)) = lead {
        header = header.push(icons::icon(kind, tint, 16));
    }
    header = header
        .push(text(summary).size(13).color(IVORY).width(Fill))
        .push(chip(
            if open { "Hide details" } else { "Learn more" },
            open,
            Some(Message::ToggleHelp(topic)),
        ));
    let mut inner = column![header].spacing(12);
    if open {
        let (title, lines) = topic.content();
        let mut details = column![heading(title, 14).color(IVORY)].spacing(8);
        for line in lines {
            details = details.push(text(*line).size(13).color(MUTED));
        }
        inner = inner.push(subtle_divider()).push(details);
    }
    inner.into()
}

pub(crate) fn notice_with_help<'a>(
    summary: &'a str,
    accent: Color,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    let kind = if accent == AMBER || accent == RED {
        Icon::Alert
    } else {
        Icon::Info
    };
    callout(
        help_drawer(Some((kind, accent)), summary, topic, expanded),
        accent,
    )
    .into()
}

pub(crate) fn inset_help<'a>(
    summary: &'a str,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    panel(help_drawer(None, summary, topic, expanded), INSET, LINE)
        .padding(12)
        .width(Fill)
        .into()
}

pub(crate) fn sidebar_button<'a>(
    kind: Icon,
    text_label: &'a str,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let tint = if msg.is_some() { MUTED } else { SUBTLE };
    button(
        row![
            container(icons::icon(kind, tint, 16))
                .width(20)
                .align_x(Center),
            label(text_label, 14)
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([10, 12])
    .width(Fill)
    .on_press_maybe(msg)
    .style(|_, status| {
        use button::Status::*;
        let (bg, fg, line) = match status {
            Disabled => (INSET, SUBTLE, LINE),
            Pressed => (PRESS_BG, IVORY, HOVER_LINE),
            Hovered => (HOVER_BG, IVORY, HOVER_LINE),
            Active => (RAISED, IVORY, LINE),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: line,
                width: 1.,
                radius: 6.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn shell(setup: &Setup) -> Element<'_, Message> {
    use Screen::*;
    let can_nav = setup.job.is_none() && !setup.picking;
    let mut rail = column![brand(), space().height(20)].spacing(4);
    for (screen, kind, label_text) in [
        (Home, Icon::Home, "Home"),
        (Settings, Icon::Settings, "Settings"),
        (Diagnostics, Icon::Diagnostics, "Diagnostics"),
        (Uninstall, Icon::Uninstall, "Uninstall"),
    ] {
        rail = rail.push(nav_item(
            kind,
            label_text,
            setup.screen == screen,
            can_nav.then_some(Message::Screen(screen)),
        ));
    }
    let rail = rail
        .push(space().height(Fill))
        .push(
            iced::widget::svg(iced::widget::svg::Handle::from_memory(
                include_bytes!("cureslime.svg").as_slice(),
            ))
            .width(Fill)
            .height(96),
        )
        .push(subtle_divider())
        .push(space().height(8))
        .push(sidebar_button(
            Icon::Setup,
            "Setup Wizard",
            can_nav.then_some(Message::Screen(Wizard)),
        ));
    let (title, content) = match setup.screen {
        Home => ("Dragon Quest X Online", home::view(setup)),
        Settings => ("Settings", settings::view(setup)),
        Diagnostics => ("Diagnostics", diagnostics::view(setup)),
        Uninstall => ("Uninstall", uninstall::view(setup)),
        Wizard => unreachable!(),
    };
    let mut top = row![heading(title, 24).width(Fill)]
        .spacing(12)
        .align_y(Center);
    if !setup.saved {
        top = top.push(badge("Unsaved changes", AMBER));
    }
    if setup.screen == Settings || !setup.saved {
        top = top.push(action("Save Settings", setup.start(Job::Save), true));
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
        page = page.push(
            panel(
                row![
                    icons::icon(Icon::Info, GOLD, 16),
                    text(info).size(13).color(IVORY).width(Fill)
                ]
                .spacing(12)
                .align_y(Center),
                INSET,
                GOLD.scale_alpha(0.40),
            )
            .padding([10, 12])
            .width(Fill),
        );
    }
    if let Some(error) = &setup.error {
        page = page.push(callout(
            row![
                icons::icon(Icon::Alert, RED, 16),
                text(error).size(13).color(IVORY).width(Fill),
                chip("Dismiss", false, Some(Message::Dismiss))
            ]
            .spacing(12)
            .align_y(Center),
            RED,
        ));
    }
    row![
        sidebar(rail),
        page.push(
            scrollable(
                container(container(content).width(Fill).max_width(1040))
                    .width(Fill)
                    .padding(iced::Padding::default().right(16))
            )
            .id("page")
            .height(Fill)
            .style(scroll_style)
        )
    ]
    .into()
}
