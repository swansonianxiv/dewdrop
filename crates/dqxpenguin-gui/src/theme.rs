//! Astoltia Dusk
use crate::app::Message;
use iced::{
    Border, Color, Element, Fill, Font, Theme, color, font,
    theme::Palette,
    widget::{Button, Container, Text, button, container, row, svg, text},
};

pub const CANVAS: Color = color!(0x131A26);
pub const CARD: Color = color!(0x1B2434);
pub const LINE: Color = color!(0x2D3B52);
pub const INSET: Color = color!(0x141C2B);
pub const BLUE: Color = color!(0x2B7FFF);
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
        weight: font::Weight::Bold,
        ..Font::DEFAULT
    })
}

pub fn brand() -> Element<'static, Message> {
    // Original penguin crest with a gold compass star.
    let mark = svg::Handle::from_memory(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 56">
    <path fill="#131A26" stroke="#D9A441" stroke-width="2" d="M24 2 45 12V30Q45 43 24 54Q3 43 3 30V12Z"/>
    <path fill="#2B7FFF" d="M11 36Q8 34 13 25L14 19Q16 11 24 11T34 19L35 25Q40 34 37 36L33 32 31 43H17L15 32Z"/>
    <path fill="#F3F5F9" d="M24 20Q17 13 17 23L19 27Q11 39 24 45Q37 39 29 27L31 23Q31 13 24 20Z"/>
    <path fill="#D9A441" d="M20 24 24 22 28 24 24 28ZM36 1 38 7 44 9 38 11 36 17 34 11 28 9 34 7Z"/>
    <circle cx="20" cy="21" r="1.35"/><circle cx="28" cy="21" r="1.35"/></svg>"##.as_slice());
    row![svg(mark).width(39).height(46), heading("DQXPenguin", 21)]
        .spacing(10)
        .align_y(iced::Center)
        .into()
}

fn edge(color: Color) -> Border {
    Border {
        color,
        width: 1.,
        radius: 9.into(),
    }
}

pub fn panel<'a>(
    content: impl Into<Element<'a, Message>>,
    background: Color,
    line: Color,
) -> Container<'a, Message> {
    container(content).style(move |_| container::Style {
        background: Some(background.into()),
        border: edge(line),
        ..Default::default()
    })
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    panel(content, CARD, LINE).width(Fill).padding(18)
}

pub fn badge(label: &str, accent: Color) -> Container<'_, Message> {
    panel(
        heading(label, 13).color(IVORY),
        accent.scale_alpha(0.18),
        accent,
    )
    .padding([4, 9])
}

pub fn choice<'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    msg: Message,
) -> Button<'a, Message> {
    button(content)
        .padding(13)
        .width(Fill)
        .on_press(msg)
        .style(move |_, status| {
            let active = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                text_color: IVORY,
                background: Some(
                    if selected {
                        BLUE.scale_alpha(0.17)
                    } else if active {
                        LINE
                    } else {
                        CARD
                    }
                    .into(),
                ),
                border: edge(if active {
                    GOLD
                } else if selected {
                    BLUE
                } else {
                    LINE
                }),
                ..Default::default()
            }
        })
}

pub fn action(label: &str, message: Option<Message>, primary: bool) -> Button<'_, Message> {
    button(heading(label, 15))
        .on_press_maybe(message)
        .padding([11, 16])
        .style(move |_, status| {
            use button::Status::*;
            let (bg, fg, line) = match (status, primary) {
                (Disabled, _) => (INSET, SUBTLE, LINE),
                (Pressed, _) => (LINE, IVORY, GOLD),
                (Hovered, true) => (color!(0x559AFF), CANVAS, BLUE),
                (_, true) => (BLUE, color!(0x060F20), BLUE),
                (Hovered, false) => (LINE, IVORY, GOLD),
                _ => (CARD, IVORY, LINE),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(line),
                ..Default::default()
            }
        })
}
