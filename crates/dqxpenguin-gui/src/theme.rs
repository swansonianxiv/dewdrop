//! Astoltia Dusk
use crate::{
    app::Message,
    views::icons::{self, Icon},
};
use iced::{
    Border, Center, Color, Element, Fill, Font, Theme, color, font,
    theme::Palette,
    widget::{
        Button, Container, Text, TextInput, button, column, container, row, space, svg, text,
        text_input,
    },
};

pub const CANVAS: Color = color!(0x131A26);
pub const CARD: Color = color!(0x1B2434);
pub const LINE: Color = color!(0x2D3B52);
pub const INSET: Color = color!(0x141C2B);
pub const HOVER_BG: Color = color!(0x222D40);
pub const HOVER_LINE: Color = color!(0x425472);
pub const PRESS_BG: Color = color!(0x101724);
pub const BLUE: Color = color!(0x2063D6);
pub const BLUE_LIGHT: Color = color!(0x4F97FF);
pub const GOLD: Color = color!(0xD9A441);
pub const GREEN: Color = color!(0x2F9E66);
pub const AMBER: Color = color!(0xE0912C);
pub const RED: Color = color!(0xD64545);
pub const IVORY: Color = color!(0xF3F5F9);
pub const MUTED: Color = color!(0xAAB6C8);
pub const SUBTLE: Color = color!(0x7B889E);

pub fn dusk() -> Theme {
    Theme::custom(
        "Astoltia Dusk",
        Palette {
            background: CANVAS,
            text: IVORY,
            primary: BLUE,
            success: GREEN,
            warning: AMBER,
            danger: RED,
        },
    )
}

pub fn heading<'a>(label: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
    text(label.into()).size(size).font(Font {
        weight: font::Weight::Semibold,
        ..Font::DEFAULT
    })
}

pub fn label<'a>(value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
    text(value.into()).size(size).font(Font {
        weight: font::Weight::Medium,
        ..Font::DEFAULT
    })
}

pub fn brand() -> Element<'static, Message> {
    // Original penguin crest with a gold compass star.
    let mark = svg::Handle::from_memory(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 56">
    <path fill="#131A26" stroke="#D9A441" stroke-width="2" d="M24 2 45 12V30Q45 43 24 54Q3 43 3 30V12Z"/>
    <path fill="#2B7FFF" d="M11 36Q8 34 13 25L14 19Q16 11 24 11T34 19L35 25Q40 34 37 36L33 32 31 43H17L15 32Z"/>
    <path fill="#F3F5F9" d="M24 20Q17 13 17 23L19 27Q11 39 24 45Q37 39 29 27L31 23Q31 13 24 20Z"/>
    <path fill="#D9A441" d="M20 24 24 22 28 24 24 28ZM36 1 38 7 44 9 38 11 36 17 34 11 28 9 34 7Z"/>
    <circle cx="20" cy="21" r="1.35"/><circle cx="28" cy="21" r="1.35"/></svg>"##
            .as_slice(),
    );
    row![svg(mark).width(36).height(42), heading("DQXPenguin", 20)]
        .spacing(12)
        .align_y(iced::Center)
        .into()
}

fn edge(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.,
        radius: radius.into(),
    }
}

pub fn panel<'a>(
    content: impl Into<Element<'a, Message>>,
    background: Color,
    line: Color,
) -> Container<'a, Message> {
    container(content).style(move |_| container::Style {
        background: Some(background.into()),
        border: edge(line, 8.),
        ..Default::default()
    })
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content)
        .width(Fill)
        .padding(20)
        .style(|_| container::Style {
            background: Some(CARD.into()),
            border: edge(LINE, 12.),
            ..Default::default()
        })
}

pub fn badge<'a>(
    text_label: impl Into<std::borrow::Cow<'a, str>>,
    accent: Color,
) -> Container<'a, Message> {
    container(label(text_label, 12).color(IVORY))
        .padding([4, 8])
        .style(move |_| container::Style {
            background: Some(accent.scale_alpha(0.16).into()),
            border: edge(accent.scale_alpha(0.75), 6.),
            ..Default::default()
        })
}

pub fn sidebar<'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(row![
        container(content).padding(20).width(Fill).height(Fill),
        container(space())
            .width(1)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(LINE.into()),
                ..Default::default()
            })
    ])
    .width(240)
    .height(Fill)
    .style(|_| container::Style {
        background: Some(INSET.into()),
        ..Default::default()
    })
}

pub fn nav_item<'a>(
    kind: Icon,
    text_label: &'a str,
    selected: bool,
    msg: Option<Message>,
) -> Button<'a, Message> {
    let icon_tint = if selected {
        BLUE_LIGHT
    } else if msg.is_some() {
        MUTED
    } else {
        SUBTLE
    };
    button(
        row![icons::icon(kind, icon_tint, 16), label(text_label, 14)]
            .spacing(12)
            .align_y(Center),
    )
    .padding(12)
    .width(Fill)
    .on_press_maybe(msg)
    .style(move |_, status| {
        use button::Status::*;
        let (bg, fg, border_color) = match (status, selected) {
            (Pressed, _) => (Some(PRESS_BG.into()), IVORY, LINE),
            (_, true) => (
                Some(BLUE_LIGHT.scale_alpha(0.14).into()),
                IVORY,
                BLUE_LIGHT.scale_alpha(0.45),
            ),
            (Hovered, false) => (Some(HOVER_BG.into()), IVORY, Color::TRANSPARENT),
            (Disabled, false) => (None, SUBTLE, Color::TRANSPARENT),
            (Active, false) => (None, MUTED, Color::TRANSPARENT),
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: edge(border_color, 8.),
            ..Default::default()
        }
    })
}

pub fn status_row<'a>(
    kind: Icon,
    tint: Color,
    title: &'a str,
    detail: impl Into<std::borrow::Cow<'a, str>>,
    badge_label: &'a str,
    badge_tint: Color,
) -> Element<'a, Message> {
    row![
        icons::icon(kind, tint, 16),
        column![label(title, 14), text(detail.into()).size(13).color(MUTED)]
            .spacing(4)
            .width(Fill),
        badge(badge_label, badge_tint)
    ]
    .spacing(12)
    .align_y(Center)
    .into()
}

pub fn primary_play<'a>(text_label: &'a str, msg: Option<Message>) -> Button<'a, Message> {
    let icon_tint = if msg.is_some() { IVORY } else { SUBTLE };
    button(
        row![
            icons::icon(Icon::Play, icon_tint, 16),
            heading(text_label, 16)
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([12, 20])
    .on_press_maybe(msg)
    .style(|_, status| {
        use button::Status::*;
        let (bg, fg, line) = match status {
            Disabled => (INSET, SUBTLE, LINE),
            Pressed => (color!(0x1A53B8), IVORY, BLUE),
            Hovered => (color!(0x2B72E8), IVORY, BLUE_LIGHT),
            Active => (BLUE, IVORY, BLUE),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: edge(line, 8.),
            ..Default::default()
        }
    })
}

pub fn subtle_divider<'a>() -> Container<'a, Message> {
    container(space())
        .width(Fill)
        .height(1)
        .style(|_| container::Style {
            background: Some(LINE.scale_alpha(0.55).into()),
            ..Default::default()
        })
}

fn tile(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = status == button::Status::Hovered;
        let pressed = status == button::Status::Pressed;
        let disabled = status == button::Status::Disabled;
        button::Style {
            text_color: if disabled && !selected { MUTED } else { IVORY },
            background: Some(
                if pressed {
                    PRESS_BG
                } else if selected {
                    BLUE_LIGHT.scale_alpha(0.14)
                } else if hovered {
                    HOVER_BG
                } else {
                    CARD
                }
                .into(),
            ),
            border: edge(
                if selected {
                    BLUE_LIGHT
                } else if hovered || pressed {
                    HOVER_LINE
                } else {
                    LINE
                },
                8.,
            ),
            ..Default::default()
        }
    }
}

pub fn choice<'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    msg: Message,
) -> Button<'a, Message> {
    button(content)
        .padding(12)
        .width(Fill)
        .on_press(msg)
        .style(tile(selected))
}

/// Compact selectable chip, for quick picks such as providers or graphics cards.
pub fn chip<'a>(
    text_label: impl Into<std::borrow::Cow<'a, str>>,
    selected: bool,
    msg: Option<Message>,
) -> Button<'a, Message> {
    button(label(text_label, 13))
        .padding([8, 12])
        .on_press_maybe(msg)
        .style(tile(selected))
}

/// A labelled on/off row. `msg` should request the opposite state.
pub fn switch<'a>(
    text_label: &'a str,
    detail: impl Into<std::borrow::Cow<'a, str>>,
    on: bool,
    msg: Option<Message>,
) -> Button<'a, Message> {
    let state = badge(
        if on { "On" } else { "Off" },
        if on { GREEN } else { SUBTLE },
    );
    button(
        row![
            column![
                label(text_label, 14),
                text(detail.into()).size(13).color(MUTED)
            ]
            .spacing(4)
            .width(Fill),
            state
        ]
        .spacing(12)
        .align_y(Center),
    )
    .padding(12)
    .width(Fill)
    .on_press_maybe(msg)
    .style(tile(on))
}

/// Destructive action. Always pair it with an explicit confirmation step.
pub fn danger(text_label: &str, message: Option<Message>) -> Button<'_, Message> {
    button(label(text_label, 14))
        .on_press_maybe(message)
        .padding([12, 16])
        .style(|_, status| {
            use button::Status::*;
            let (bg, fg, line) = match status {
                Disabled => (INSET, SUBTLE, LINE),
                Hovered => (color!(0xE35D5D), color!(0x140808), RED),
                Pressed => (color!(0xB63636), IVORY, RED),
                Active => (RED, IVORY, RED),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line, 8.),
                ..Default::default()
            }
        })
}

pub fn field<'a>(
    placeholder: &str,
    value: &str,
    on_input: Option<fn(String) -> Message>,
) -> TextInput<'a, Message> {
    text_input(placeholder, value)
        .on_input_maybe(on_input)
        .padding([8, 12])
        .size(14)
        .style(|_, status| {
            use text_input::Status::*;
            let line = match status {
                Focused { .. } => BLUE_LIGHT,
                Hovered => HOVER_LINE,
                Active | Disabled => LINE,
            };
            text_input::Style {
                background: INSET.into(),
                border: edge(line, 8.),
                icon: MUTED,
                placeholder: SUBTLE,
                value: if status == Disabled { MUTED } else { IVORY },
                selection: BLUE_LIGHT.scale_alpha(0.35),
            }
        })
}

/// Tinted callout used for warnings, confirmations and inline help.
pub fn callout<'a>(
    content: impl Into<Element<'a, Message>>,
    accent: Color,
) -> Container<'a, Message> {
    container(content)
        .padding(16)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(accent.scale_alpha(0.10).into()),
            border: edge(accent, 8.),
            ..Default::default()
        })
}

pub fn action(text_label: &str, message: Option<Message>, primary: bool) -> Button<'_, Message> {
    button(label(text_label, 14))
        .on_press_maybe(message)
        .padding([12, 16])
        .style(move |_, status| {
            use button::Status::*;
            let (bg, fg, line) = match (status, primary) {
                (Disabled, _) => (INSET, SUBTLE, LINE),
                (Pressed, true) => (color!(0x1A53B8), IVORY, BLUE),
                (Hovered, true) => (color!(0x2B72E8), IVORY, BLUE_LIGHT),
                (_, true) => (BLUE, IVORY, BLUE),
                (Pressed, false) => (PRESS_BG, IVORY, HOVER_LINE),
                (Hovered, false) => (HOVER_BG, IVORY, HOVER_LINE),
                _ => (CARD, IVORY, LINE),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line, 8.),
                ..Default::default()
            }
        })
}
