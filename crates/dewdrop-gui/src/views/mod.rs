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
    Border, Center, Color, Element, Fill, Padding, Shadow, Vector,
    widget::{button, center, column, container, row, scrollable, space, tooltip},
};
use icons::Icon;
use std::time::Duration;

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

pub(crate) fn help_icon(
    t: UiStyle,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Element<'static, Message> {
    let is_expanded = expanded == Some(topic);
    let (kind, tint) = match topic {
        HelpTopic::EasyPlay | HelpTopic::LanguagePackPlugins(_) => (Icon::Notice, t.amber),
        _ => (Icon::Info, t.muted),
    };
    let (tint, hint) = if is_expanded {
        (t.gold, "Hide details (Esc)")
    } else {
        let hint = match topic {
            HelpTopic::LanguagePackPlugins(_) => "Contains executable plugins",
            HelpTopic::EasyPlay => "Local Easy Play data detected",
            _ => topic.content().0,
        };
        (tint, hint)
    };
    tooltip(
        button(icons::icon(kind, tint, 15))
            .padding([5, 6])
            .style(move |_, status| {
                use button::Status::*;
                let (bg, border_color) = if is_expanded {
                    (
                        Some(t.gold.scale_alpha(0.14).into()),
                        t.gold.scale_alpha(0.55),
                    )
                } else {
                    match status {
                        Hovered => (Some(t.hover_bg.into()), t.hover_line),
                        Pressed => (Some(t.press_bg.into()), t.line),
                        Active | Disabled => (None, Color::TRANSPARENT),
                    }
                };
                button::Style {
                    background: bg,
                    border: Border {
                        color: border_color,
                        width: 1.,
                        radius: 6.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(Message::ToggleHelp(topic)),
        container(t.body(hint, 12).color(t.ivory))
            .padding([6, 10])
            .style(move |_| container::Style {
                background: Some(t.raised.into()),
                border: Border {
                    color: t.hover_line,
                    width: 1.,
                    radius: 6.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.35),
                    offset: Vector::new(0., 3.),
                    blur_radius: 10.,
                },
                ..Default::default()
            }),
        tooltip::Position::Top,
    )
    .delay(Duration::from_millis(350))
    .gap(6)
    .into()
}

pub(crate) fn expanded_help_panel(
    t: UiStyle,
    topic: HelpTopic,
    expanded: Option<HelpTopic>,
) -> Option<Element<'static, Message>> {
    if expanded != Some(topic) {
        return None;
    }
    let (title, lines) = topic.content();
    let mut details = column![
        row![
            t.heading(title, 14).color(t.ivory).width(Fill),
            t.chip("Hide details", true, Some(Message::ToggleHelp(topic))),
        ]
        .spacing(12)
        .align_y(Center)
    ]
    .spacing(8);
    let note = match topic {
        HelpTopic::LanguagePackPlugins(_) => {
            Some("This language pack includes executable plugins.")
        }
        HelpTopic::SimultaneousLaunch => Some(
            "On fresh installs, open DQXClarity Settings → Game → Add DragonHook once before skipping settings.",
        ),
        HelpTopic::MetadataSnapshots => {
            Some("Newer engines can change compatibility files in this folder.")
        }
        HelpTopic::ProtonTroubleshooting => Some(
            "Leave these off during normal play unless diagnosing a controller, launch, or graphics issue.",
        ),
        _ => None,
    };
    if let Some(note) = note {
        details = details.push(t.body(note, 13).color(t.ivory));
    }
    for line in lines {
        details = details.push(t.body(*line, 13).color(t.muted));
    }
    Some(
        t.panel(details, t.inset, t.line)
            .padding(12)
            .width(Fill)
            .into(),
    )
}

pub(crate) fn with_help<'a>(
    s: &Setup,
    topic: HelpTopic,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = s.style();
    column![
        row![control.into(), help_icon(t, topic, s.expanded_help)]
            .spacing(8)
            .align_y(Center)
    ]
    .extend(expanded_help_panel(t, topic, s.expanded_help))
    .spacing(8)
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
    let rail = rail
        .push(t.subtle_divider())
        .push(space().height(8))
        .push(sidebar_button(
            t,
            Icon::Setup,
            "Setup Wizard",
            can_nav.then_some(Message::Screen(Wizard)),
        ))
        .push(space().height(8))
        .push(
            t.mono(format!("Dewdrop v{}", env!("CARGO_PKG_VERSION")), 12)
                .color(t.subtle),
        );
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
        top = top.push(t.badge("Unsaved changes", t.amber)).push(t.action(
            "Save Settings",
            setup.start(Job::Save),
            true,
        ));
    } else if setup.screen == Settings {
        top = top.push(
            container(
                row![
                    icons::icon(Icon::Check, t.green, 14),
                    t.label("All changes saved", 12).color(t.green)
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 10])
            .style(move |_| container::Style {
                background: Some(t.green.scale_alpha(0.10).into()),
                border: Border {
                    color: t.green.scale_alpha(0.32),
                    width: 1.,
                    radius: 6.into(),
                },
                ..Default::default()
            }),
        );
    }
    let mut page = column![top].spacing(16).padding([24, 28]).width(Fill);
    let active_status = if let Some(job) = setup.job {
        Some(job.activity())
    } else if setup.scanning {
        Some("Refreshing status…")
    } else if setup.picking {
        Some("Waiting for selection…")
    } else {
        None
    };
    if let Some(info) = active_status {
        let mut dots = row![].spacing(4).align_y(Center);
        for i in 0..3u8 {
            let active = i == setup.activity_frame;
            let dot_color = if active {
                t.gold
            } else {
                t.gold.scale_alpha(0.30)
            };
            dots =
                dots.push(
                    container(space())
                        .width(6)
                        .height(6)
                        .style(move |_| container::Style {
                            background: Some(dot_color.into()),
                            border: Border {
                                color: Color::TRANSPARENT,
                                width: 0.,
                                radius: 3.into(),
                            },
                            ..Default::default()
                        }),
                );
        }
        page = page.push(
            t.panel(
                row![dots, t.body(info, 13).color(t.ivory).width(Fill)]
                    .spacing(12)
                    .align_y(Center),
                t.inset,
                t.gold.scale_alpha(0.42),
            )
            .padding([10, 14])
            .width(Fill),
        );
    } else if let Some(notice) = setup.notice {
        page = page.push(
            t.panel(
                row![
                    icons::icon(Icon::Check, t.green, 16),
                    t.body(notice, 13).color(t.ivory).width(Fill),
                    t.chip("Dismiss", false, Some(Message::Dismiss))
                ]
                .spacing(12)
                .align_y(Center),
                t.green.scale_alpha(0.08),
                t.green.scale_alpha(0.35),
            )
            .padding([8, 12])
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
                    .padding(Padding::new(0.).right(14).bottom(12))
            )
            .id("page")
            .height(Fill)
            .direction(UiStyle::scrollbar())
            .style(move |_, status| t.scroll_style(status))
        )
    ]
    .into()
}
