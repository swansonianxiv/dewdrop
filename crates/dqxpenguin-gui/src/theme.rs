//! Modern Dragon Quest twilight indigo palette with double-beveled command windows.
use crate::{
    app::Message,
    views::icons::{self, Icon},
};
use iced::{
    Border, Center, Color, Element, Fill, Font, Shadow, Theme, color, font,
    theme::Palette,
    widget::{
        Button, Container, Text, TextInput, button, column, container, row, scrollable, space, svg,
        text, text_input,
    },
};

pub const RAIL: Color = color!(0x0A0E18);
pub const CANVAS: Color = color!(0x0F1422);
pub const CARD: Color = color!(0x151C2E);
pub const INSET: Color = color!(0x101626);
pub const RAISED: Color = color!(0x1C253B);
pub const HOVER_BG: Color = color!(0x242F49);
pub const PRESS_BG: Color = color!(0x182034);
pub const IVORY: Color = color!(0xF4F2EA);
pub const MUTED: Color = color!(0xB0B8CA);
pub const SUBTLE: Color = color!(0x909CB6);
pub const GOLD: Color = color!(0xE9C45A);
pub const GREEN: Color = color!(0x62CE96);
pub const AMBER: Color = color!(0xE8AF58);
pub const RED: Color = color!(0xE57873);
pub const LINE: Color = Color::from_rgba(0.957, 0.949, 0.918, 0.13);
pub const HOVER_LINE: Color = Color::from_rgba(0.957, 0.949, 0.918, 0.32);
pub const FRAME_OUTER: Color = Color::from_rgba(0.84, 0.81, 0.75, 0.68);
pub const FRAME_INNER: Color = Color::from_rgba(0.957, 0.949, 0.918, 0.13);

pub fn classic() -> Theme {
    Theme::custom(
        "Classic",
        Palette {
            background: CANVAS,
            text: IVORY,
            primary: GOLD,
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

pub fn mono<'a>(value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
    text(value.into()).size(size).font(Font::MONOSPACE)
}

pub fn brand() -> Element<'static, Message> {
    // Original penguin crest with an antique gold compass star.
    let mark = svg::Handle::from_memory(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 56">
    <path fill="#151D31" stroke="#E9C45A" stroke-width="2" d="M24 2 45 12V30Q45 43 24 54Q3 43 3 30V12Z"/>
    <path fill="#2B7FFF" d="M11 36Q8 34 13 25L14 19Q16 11 24 11T34 19L35 25Q40 34 37 36L33 32 31 43H17L15 32Z"/>
    <path fill="#F4F2EA" d="M24 20Q17 13 17 23L19 27Q11 39 24 45Q37 39 29 27L31 23Q31 13 24 20Z"/>
    <path fill="#E9C45A" d="M20 24 24 22 28 24 24 28ZM36 1 38 7 44 9 38 11 36 17 34 11 28 9 34 7Z"/>
    <circle cx="20" cy="21" r="1.35"/><circle cx="28" cy="21" r="1.35"/></svg>"##
            .as_slice(),
    );
    row![svg(mark).width(36).height(44), heading("DQXPenguin", 18)]
        .spacing(12)
        .align_y(Center)
        .into()
}

fn edge(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.,
        radius: radius.into(),
    }
}

fn frame_panel<'a>(
    content: impl Into<Element<'a, Message>>,
    background: Color,
    line: Color,
    radius: f32,
) -> Container<'a, Message> {
    container(content).style(move |_| container::Style {
        background: Some(background.into()),
        border: edge(line, radius),
        ..Default::default()
    })
}

pub fn panel<'a>(
    content: impl Into<Element<'a, Message>>,
    background: Color,
    line: Color,
) -> Container<'a, Message> {
    frame_panel(content, background, line, 8.)
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    // Double-beveled command window: outer pearl-silver bezel (12px), 3px recess, inner rule (9px).
    container(
        frame_panel(content, CARD, FRAME_INNER, 9.)
            .padding(20)
            .width(Fill),
    )
    .width(Fill)
    .padding(3)
    .style(|_| container::Style {
        background: Some(RAIL.into()),
        border: Border {
            color: FRAME_OUTER,
            width: 1.5,
            radius: 12.into(),
        },
        ..Default::default()
    })
}

pub fn badge<'a>(
    text_label: impl Into<std::borrow::Cow<'a, str>>,
    accent: Color,
) -> Container<'a, Message> {
    container(label(text_label, 12).color(accent))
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
        background: Some(RAIL.into()),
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
        GOLD
    } else if msg.is_some() {
        MUTED
    } else {
        SUBTLE
    };
    button(
        row![
            container(icons::icon(kind, icon_tint, 16))
                .width(20)
                .align_x(Center),
            label(text_label, 14)
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([8, 12])
    .width(Fill)
    .on_press_maybe(msg)
    .style(move |_, status| {
        use button::Status::*;
        let (bg, fg, border_color) = match (status, selected) {
            (Pressed, _) => (Some(PRESS_BG.into()), IVORY, LINE),
            (_, true) => (
                Some(GOLD.scale_alpha(0.14).into()),
                GOLD,
                GOLD.scale_alpha(0.55),
            ),
            (Hovered, false) => (Some(HOVER_BG.into()), IVORY, Color::TRANSPARENT),
            (Disabled, false) => (None, SUBTLE, Color::TRANSPARENT),
            (Active, false) => (None, MUTED, Color::TRANSPARENT),
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: edge(border_color, 6.),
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
        container(icons::icon(kind, tint, 16))
            .width(20)
            .align_x(Center),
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
    let icon_tint = if msg.is_some() { RAIL } else { SUBTLE };
    button(
        row![
            icons::icon(Icon::Play, icon_tint, 16),
            heading(text_label, 15)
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
            Pressed => (color!(0xCFA742), RAIL, color!(0xCFA742)),
            Hovered => (color!(0xF4D57A), RAIL, color!(0xF4D57A)),
            Active => (GOLD, RAIL, GOLD),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: edge(line, 6.),
            ..Default::default()
        }
    })
}

pub fn subtle_divider<'a>() -> Container<'a, Message> {
    container(space())
        .width(Fill)
        .height(1)
        .style(|_| container::Style {
            background: Some(LINE.into()),
            ..Default::default()
        })
}

fn tile(
    selected: bool,
    idle_bg: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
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
                    GOLD.scale_alpha(0.12)
                } else if hovered {
                    HOVER_BG
                } else {
                    idle_bg
                }
                .into(),
            ),
            border: edge(
                if selected {
                    GOLD.scale_alpha(0.60)
                } else if hovered || pressed {
                    HOVER_LINE
                } else {
                    LINE
                },
                radius,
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
        .style(tile(selected, INSET, 8.))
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
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let pressed = status == button::Status::Pressed;
            let disabled = status == button::Status::Disabled;
            button::Style {
                text_color: if disabled && !selected {
                    SUBTLE
                } else if selected {
                    GOLD
                } else {
                    IVORY
                },
                background: Some(
                    if pressed {
                        PRESS_BG
                    } else if selected {
                        GOLD.scale_alpha(0.15)
                    } else if hovered {
                        HOVER_BG
                    } else if disabled {
                        INSET
                    } else {
                        RAISED
                    }
                    .into(),
                ),
                border: edge(
                    if selected {
                        GOLD.scale_alpha(0.65)
                    } else if hovered || pressed {
                        HOVER_LINE
                    } else {
                        LINE
                    },
                    6.,
                ),
                ..Default::default()
            }
        })
}

/// A labelled on/off row. `msg` should request the opposite state.
pub fn switch<'a>(
    text_label: &'a str,
    detail: impl Into<std::borrow::Cow<'a, str>>,
    on: bool,
    msg: Option<Message>,
) -> Button<'a, Message> {
    let state =
        container(label(if on { "On" } else { "Off" }, 12).color(if on { GREEN } else { SUBTLE }))
            .padding([4, 10])
            .style(move |_| container::Style {
                background: Some(if on { GREEN.scale_alpha(0.14) } else { INSET }.into()),
                border: edge(if on { GREEN.scale_alpha(0.40) } else { LINE }, 6.),
                ..Default::default()
            });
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
    .padding([10, 12])
    .width(Fill)
    .on_press_maybe(msg)
    .style(tile(false, INSET, 8.))
}

/// Destructive action. Always pair it with an explicit confirmation step.
pub fn danger(text_label: &str, message: Option<Message>) -> Button<'_, Message> {
    button(label(text_label, 14))
        .on_press_maybe(message)
        .padding([10, 16])
        .style(|_, status| {
            use button::Status::*;
            let (bg, fg, line) = match status {
                Disabled => (INSET, SUBTLE, LINE),
                Hovered => (color!(0xF08B86), RAIL, color!(0xF08B86)),
                Pressed => (color!(0xC65D58), RAIL, color!(0xC65D58)),
                Active => (RED, RAIL, RED),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line, 6.),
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
                Focused { .. } => GOLD,
                Hovered => HOVER_LINE,
                Active | Disabled => LINE,
            };
            text_input::Style {
                background: INSET.into(),
                border: edge(line, 6.),
                icon: MUTED,
                placeholder: SUBTLE,
                value: if status == Disabled { MUTED } else { IVORY },
                selection: GOLD.scale_alpha(0.35),
            }
        })
}

/// Tinted callout used for warnings, confirmations and inline help.
pub fn callout<'a>(
    content: impl Into<Element<'a, Message>>,
    accent: Color,
) -> Container<'a, Message> {
    container(content)
        .padding([12, 16])
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(accent.scale_alpha(0.08).into()),
            border: edge(accent.scale_alpha(0.38), 8.),
            ..Default::default()
        })
}

/// Secondary-hero tinted action inside callouts so solid gold stays reserved for Play.
pub fn accent_action(
    text_label: &str,
    message: Option<Message>,
    accent: Color,
) -> Button<'_, Message> {
    button(label(text_label, 14))
        .on_press_maybe(message)
        .padding([10, 16])
        .style(move |_, status| {
            use button::Status::*;
            let (bg, fg, line) = match status {
                Disabled => (INSET, SUBTLE, LINE),
                Pressed => (accent.scale_alpha(0.14), IVORY, accent.scale_alpha(0.80)),
                Hovered => (accent.scale_alpha(0.28), IVORY, accent),
                Active => (accent.scale_alpha(0.18), IVORY, accent.scale_alpha(0.65)),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line, 6.),
                ..Default::default()
            }
        })
}

pub fn action(text_label: &str, message: Option<Message>, primary: bool) -> Button<'_, Message> {
    button(label(text_label, 14))
        .on_press_maybe(message)
        .padding([10, 16])
        .style(move |_, status| {
            use button::Status::*;
            let (bg, fg, line) = match (status, primary) {
                (Disabled, _) => (INSET, SUBTLE, LINE),
                (Pressed, true) => (color!(0xCFA742), RAIL, color!(0xCFA742)),
                (Hovered, true) => (color!(0xF4D57A), RAIL, color!(0xF4D57A)),
                (Active, true) => (GOLD, RAIL, GOLD),
                (Pressed, false) => (PRESS_BG, IVORY, HOVER_LINE),
                (Hovered, false) => (HOVER_BG, IVORY, HOVER_LINE),
                (Active, false) => (RAISED, IVORY, LINE),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line, 6.),
                ..Default::default()
            }
        })
}

pub fn scroll_style(_: &Theme, status: scrollable::Status) -> scrollable::Style {
    let thumb = match status {
        scrollable::Status::Dragged { .. } => color!(0x9FB2DF),
        scrollable::Status::Hovered { .. } => color!(0x8397C7),
        scrollable::Status::Active { .. } => color!(0x697CAC),
    };
    let rail = scrollable::Rail {
        background: Some(INSET.into()),
        border: edge(LINE, 4.),
        scroller: scrollable::Scroller {
            background: thumb.into(),
            border: edge(Color::TRANSPARENT, 4.),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: CARD.into(),
            border: edge(LINE, 8.),
            shadow: Shadow::default(),
            icon: IVORY,
        },
    }
}
