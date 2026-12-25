pub mod diagnostics;
pub mod errors;
mod home;
pub mod icons;
mod settings;
mod uninstall;
pub mod wizard;

use crate::{
    app::{App, HelpTopic, Job, Message, Screen, Setup},
    theme::UiStyle,
};
use iced::{
    Center, Color, Element, Fill,
    widget::{button, center, column, container, row, scrollable, space},
};
use icons::Icon;

pub fn view(app: &App) -> Element<'_, Message> {
    let t = UiStyle::default();
    match app {
        App::Loading => center(
            column![
                t.brand(),
                t.body("Opening your settings…", 14).color(t.muted)
            ]
            .spacing(16),
        )
        .into(),
        App::Failed(error) => center(
            t.card(
                column![
                    t.brand(),
                    t.body(error, 14),
                    t.action("Retry", Some(Message::Retry), true)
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
    t: UiStyle,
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
        .push(t.body(summary, 13).color(t.ivory).width(Fill))
        .push(t.chip(
            if open { "Hide details" } else { "Learn more" },
            open,
            Some(Message::ToggleHelp(topic)),
        ));
    let mut inner = column![header].spacing(12);
    if open {
        let (title, lines) = topic.content();
        let mut details = column![t.heading(title, 14).color(t.ivory)].spacing(8);
        for line in lines {
            details = details.push(t.body(*line, 13).color(t.muted));
        }
        inner = inner.push(t.subtle_divider()).push(details);
    }
    inner.into()
}

pub(crate) fn notice_with_help<'a>(
    t: UiStyle,
    summary: &'a str,
    accent: Color,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    let kind = if accent == t.amber || accent == t.red {
        Icon::Notice
    } else {
        Icon::Info
    };
    t.callout(
        help_drawer(t, Some((kind, accent)), summary, topic, expanded),
        accent,
    )
    .into()
}

pub(crate) fn inset_help<'a>(
    t: UiStyle,
    summary: &'a str,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    t.panel(
        help_drawer(t, None, summary, topic, expanded),
        t.inset,
        t.line,
    )
    .padding(12)
    .width(Fill)
    .into()
}

pub(crate) fn sidebar_button<'a>(
    t: UiStyle,
    kind: Icon,
    text_label: &'a str,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let tint = if msg.is_some() { t.muted } else { t.subtle };
    button(
        row![
            container(icons::icon(kind, tint, 16))
                .width(20)
                .align_x(Center),
            t.label(text_label, 14)
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([10, 12])
    .width(Fill)
    .on_press_maybe(msg)
    .style(move |_, status| t.action_style(status, false))
    .into()
}

fn shell(setup: &Setup) -> Element<'_, Message> {
    use Screen::*;
    let t = setup.style();
    let can_nav = setup.job.is_none() && !setup.picking;
    let mut rail = column![t.brand(), space().height(20)].spacing(4);
    for (screen, kind, label_text) in [
        (Home, Icon::Home, "Home"),
        (Settings, Icon::Settings, "Settings"),
        (Diagnostics, Icon::Diagnostics, "Diagnostics"),
        (Uninstall, Icon::Uninstall, "Uninstall"),
    ] {
        rail = rail.push(t.nav_item(
            kind,
            label_text,
            setup.screen == screen,
            can_nav.then_some(Message::Screen(screen)),
        ));
    }
    rail = rail.push(space().height(Fill));
    if setup.profile().show_mascot {
        rail = rail.push(
            iced::widget::svg(iced::widget::svg::Handle::from_memory(
                include_bytes!("cureslime.svg").as_slice(),
            ))
            .width(Fill)
            .height(96),
        );
    }
    let rail = rail
        .push(t.subtle_divider())
        .push(space().height(8))
        .push(sidebar_button(
            t,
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
    let mut top = row![t.heading(title, 24).width(Fill)]
        .spacing(12)
        .align_y(Center);
    if !setup.saved {
        top = top.push(t.badge("Unsaved changes", t.amber));
    }
    if setup.screen == Settings || !setup.saved {
        top = top.push(t.action("Save Settings", setup.start(Job::Save), true));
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
            t.panel(
                row![
                    icons::icon(Icon::Info, t.gold, 16),
                    t.body(info, 13).color(t.ivory).width(Fill)
                ]
                .spacing(12)
                .align_y(Center),
                t.inset,
                t.gold.scale_alpha(0.40),
            )
            .padding([10, 12])
            .width(Fill),
        );
    }
    if let Some(error) = &setup.error {
        page = page.push(
            t.callout(
                row![
                    icons::icon(Icon::Alert, t.red, 16),
                    t.body(error, 13).color(t.ivory).width(Fill),
                    t.chip("Dismiss", false, Some(Message::Dismiss))
                ]
                .spacing(12)
                .align_y(Center),
                t.red,
            ),
        );
    }
    row![
        t.sidebar(rail),
        page.push(
            scrollable(
                container(container(content).width(Fill).max_width(1040))
                    .width(Fill)
                    .padding(iced::Padding::default().right(16))
            )
            .id("page")
            .height(Fill)
            .style(move |_, status| t.scroll_style(status))
        )
    ]
    .into()
}
