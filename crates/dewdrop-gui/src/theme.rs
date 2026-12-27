//! Profile-selected colors, command windows, and controls.
use crate::{
    app::Message,
    views::icons::{self, Icon},
};
use dewdrop_core::config::{ProfileConfig, UiHeadingStyle, UiTheme, UiWindowFrame};
use iced::{
    Background, Border, Center, Color, Element, Fill, Font, Shadow, Theme, Vector, color, font,
    theme::{Palette, palette::mix},
    widget::{
        Button, Container, Text, TextInput, button, column, container, row, scrollable, space, svg,
        text, text_input,
    },
};

pub const APP_ICON_SVG: &[u8] = include_bytes!("../../../assets/icon.svg");
pub const DOTGOTHIC16_NAME: &str = "DotGothic16";
pub const DOTGOTHIC16_TTF: &[u8] = include_bytes!("../assets/fonts/DotGothic16-Regular.ttf");
pub const DOTGOTHIC16_FONT: Font = Font::with_name(DOTGOTHIC16_NAME);

pub const ALL_THEMES: [UiTheme; 6] = [
    UiTheme::TwilightIndigo,
    UiTheme::MateriaBlue,
    UiTheme::MakoEmerald,
    UiTheme::RoyalCrimson,
    UiTheme::TavernUmber,
    UiTheme::ClassicRetro,
];
pub const ALL_FRAMES: [UiWindowFrame; 2] = [UiWindowFrame::ClassicBevel, UiWindowFrame::Minimal];
pub const ALL_HEADINGS: [UiHeadingStyle; 3] = [
    UiHeadingStyle::ModernSans,
    UiHeadingStyle::RetroMono,
    UiHeadingStyle::DotGothic,
];

pub fn theme_label(preset: UiTheme) -> &'static str {
    match preset {
        UiTheme::TwilightIndigo => "Twilight Indigo",
        UiTheme::MateriaBlue => "Materia Blue",
        UiTheme::MakoEmerald => "Mako Emerald",
        UiTheme::RoyalCrimson => "Royal Crimson",
        UiTheme::TavernUmber => "Tavern Umber",
        UiTheme::ClassicRetro => "Classic Retro",
    }
}

pub fn theme_summary(preset: UiTheme) -> &'static str {
    match preset {
        UiTheme::TwilightIndigo => "Midnight indigo with warm ivory text and sky blue accents",
        UiTheme::MateriaBlue => "Deep blue gradients with luminous cyan accents",
        UiTheme::MakoEmerald => "Emerald gradients with luminous mint accents",
        UiTheme::RoyalCrimson => "Crimson gradients with soft rose accents",
        UiTheme::TavernUmber => "Dark wood tones with parchment text and copper accents",
        UiTheme::ClassicRetro => "Near-black windows with crisp white text and sky blue accents",
    }
}

pub fn frame_label(frame: UiWindowFrame) -> &'static str {
    match frame {
        UiWindowFrame::ClassicBevel => "RPG Bevel",
        UiWindowFrame::Minimal => "Minimal",
    }
}

pub fn heading_label(style: UiHeadingStyle) -> &'static str {
    match style {
        UiHeadingStyle::ModernSans => "Modern Sans",
        UiHeadingStyle::RetroMono => "Retro Mono",
        UiHeadingStyle::DotGothic => "DotGothic16",
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UiStyle {
    pub preset: UiTheme,
    pub frame: UiWindowFrame,
    pub headings: UiHeadingStyle,
    pub full_pixel_font: bool,
    pub rail: Color,
    pub canvas: Color,
    pub card: Color,
    pub card_gradient: Option<(Color, Color, Color)>,
    pub inset: Color,
    pub raised: Color,
    pub hover_bg: Color,
    pub press_bg: Color,
    pub ivory: Color,
    pub muted: Color,
    pub subtle: Color,
    pub gold: Color,
    pub gold_hover: Color,
    pub gold_press: Color,
    pub green: Color,
    pub amber: Color,
    pub red: Color,
    pub line: Color,
    pub hover_line: Color,
    pub frame_outer: Color,
    pub frame_recess: Color,
    pub frame_inner: Color,
    pub scroll_thumb: Color,
    pub scroll_hover: Color,
    pub scroll_drag: Color,
}

impl Default for UiStyle {
    fn default() -> Self {
        Self::new(
            UiTheme::default(),
            UiWindowFrame::default(),
            UiHeadingStyle::default(),
            true,
        )
    }
}

fn edge(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.,
        radius: radius.into(),
    }
}

impl UiStyle {
    pub fn from_profile(profile: &ProfileConfig) -> Self {
        Self::new(
            profile.ui_theme,
            profile.ui_frame,
            profile.ui_headings,
            profile.ui_pixel_font,
        )
    }

    pub fn new(
        preset: UiTheme,
        frame: UiWindowFrame,
        headings: UiHeadingStyle,
        full_pixel_font: bool,
    ) -> Self {
        match preset {
            UiTheme::TwilightIndigo => {
                let rail = color!(0x0A0E18);
                let ivory = color!(0xF4F2EA);
                let line = Color::from_rgb(0.957, 0.949, 0.918).scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x0F1422),
                    card: color!(0x151C2E),
                    card_gradient: None,
                    inset: color!(0x101626),
                    raised: color!(0x1C253B),
                    hover_bg: color!(0x242F49),
                    press_bg: color!(0x182034),
                    ivory,
                    muted: color!(0xB0B8CA),
                    subtle: color!(0x909CB6),
                    gold: color!(0x6CB4EE),
                    gold_hover: color!(0x8AC7F6),
                    gold_press: color!(0x5099D6),
                    green: color!(0x62CE96),
                    amber: color!(0xE8AF58),
                    red: color!(0xE57873),
                    line,
                    hover_line: Color::from_rgb(0.957, 0.949, 0.918).scale_alpha(0.32),
                    frame_outer: Color::from_rgba(0.84, 0.81, 0.75, 0.68),
                    frame_recess: rail,
                    frame_inner: line,
                    scroll_thumb: color!(0x697CAC),
                    scroll_hover: color!(0x8397C7),
                    scroll_drag: color!(0x9FB2DF),
                }
            }
            UiTheme::MateriaBlue => {
                let rail = color!(0x03040A);
                let ivory = color!(0xF2F4FA);
                let line = ivory.scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x050712),
                    card: color!(0x06115F),
                    card_gradient: Some((color!(0x0C23A8), color!(0x06105B), color!(0x020524))),
                    inset: color!(0x040A36),
                    raised: color!(0x0E1D78),
                    hover_bg: color!(0x172B96),
                    press_bg: color!(0x09134D),
                    ivory,
                    muted: color!(0xC6D8F6),
                    subtle: color!(0x92CAF0),
                    gold: color!(0x5EE6F5),
                    gold_hover: color!(0x8CF0FA),
                    gold_press: color!(0x3EC5D6),
                    green: color!(0x5CE46C),
                    amber: color!(0xF4BA4A),
                    red: color!(0xF06464),
                    line,
                    hover_line: ivory.scale_alpha(0.32),
                    frame_outer: color!(0xECEEF2),
                    frame_recess: color!(0x6E748C),
                    frame_inner: color!(0x161B4A),
                    scroll_thumb: color!(0x6B94E8),
                    scroll_hover: color!(0x86ABF2),
                    scroll_drag: color!(0xA3C2FA),
                }
            }
            UiTheme::MakoEmerald => {
                let rail = color!(0x030B09);
                let ivory = color!(0xF1FAF6);
                let line = ivory.scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x05110E),
                    card: color!(0x053329),
                    card_gradient: Some((color!(0x095948), color!(0x043228), color!(0x021712))),
                    inset: color!(0x04211B),
                    raised: color!(0x0A4639),
                    hover_bg: color!(0x125C4C),
                    press_bg: color!(0x062921),
                    ivory,
                    muted: color!(0xBFE2D7),
                    subtle: color!(0x91D1C0),
                    gold: color!(0x6CEBC4),
                    gold_hover: color!(0x94F5D7),
                    gold_press: color!(0x4ACAA4),
                    green: color!(0x68E39A),
                    amber: color!(0xF0BA52),
                    red: color!(0xEE7474),
                    line,
                    hover_line: ivory.scale_alpha(0.32),
                    frame_outer: color!(0xE4ECE9),
                    frame_recess: color!(0x5B7870),
                    frame_inner: color!(0x0D2F27),
                    scroll_thumb: color!(0x60A897),
                    scroll_hover: color!(0x7ABFAF),
                    scroll_drag: color!(0x99D4C6),
                }
            }
            UiTheme::RoyalCrimson => {
                let rail = color!(0x0C0407);
                let ivory = color!(0xFAF2F3);
                let line = ivory.scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x14060B),
                    card: color!(0x3C0C16),
                    card_gradient: Some((color!(0x661526), color!(0x3B0B16), color!(0x1B050A))),
                    inset: color!(0x26070F),
                    raised: color!(0x501321),
                    hover_bg: color!(0x691A2C),
                    press_bg: color!(0x320912),
                    ivory,
                    muted: color!(0xE0C4CA),
                    subtle: color!(0xCCA4AD),
                    gold: color!(0xF5A3B7),
                    gold_hover: color!(0xFAC0CE),
                    gold_press: color!(0xD98298),
                    green: color!(0x72DA9B),
                    amber: color!(0xF2B65A),
                    red: color!(0xF27B78),
                    line,
                    hover_line: ivory.scale_alpha(0.32),
                    frame_outer: color!(0xEDE4E6),
                    frame_recess: color!(0x7A5C64),
                    frame_inner: color!(0x34101A),
                    scroll_thumb: color!(0xB87886),
                    scroll_hover: color!(0xCD919F),
                    scroll_drag: color!(0xDFABB7),
                }
            }
            UiTheme::TavernUmber => {
                let rail = color!(0x110D0A);
                let ivory = color!(0xF6EFE2);
                let line = ivory.scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x18130F),
                    card: color!(0x241C16),
                    card_gradient: None,
                    inset: color!(0x1A1410),
                    raised: color!(0x30261E),
                    hover_bg: color!(0x3D3127),
                    press_bg: color!(0x201913),
                    ivory,
                    muted: color!(0xC9BDAD),
                    subtle: color!(0xB4A897),
                    gold: color!(0xE59A6E),
                    gold_hover: color!(0xF0B48E),
                    gold_press: color!(0xC87E52),
                    green: color!(0x6FD096),
                    amber: color!(0xEEB052),
                    red: color!(0xEB7A74),
                    line,
                    hover_line: ivory.scale_alpha(0.32),
                    frame_outer: color!(0xCDB68C).scale_alpha(0.72),
                    frame_recess: rail,
                    frame_inner: line,
                    scroll_thumb: color!(0x9C876E),
                    scroll_hover: color!(0xB49E84),
                    scroll_drag: color!(0xCBB59B),
                }
            }
            UiTheme::ClassicRetro => {
                let rail = color!(0x06070B);
                let ivory = color!(0xFFFEF8);
                let line = ivory.scale_alpha(0.13);
                Self {
                    preset,
                    frame,
                    headings,
                    full_pixel_font,
                    rail,
                    canvas: color!(0x0B0C12),
                    card: color!(0x07080D),
                    card_gradient: None,
                    inset: color!(0x0E1018),
                    raised: color!(0x171925),
                    hover_bg: color!(0x232638),
                    press_bg: color!(0x12141E),
                    ivory,
                    muted: color!(0xC6C8D4),
                    subtle: color!(0xA2A6BC),
                    gold: color!(0x84BFFF),
                    gold_hover: color!(0xA8D4FF),
                    gold_press: color!(0x64A1E6),
                    green: color!(0x86DBA2),
                    amber: color!(0xF8B865),
                    red: color!(0xFF8C84),
                    line,
                    hover_line: ivory.scale_alpha(0.32),
                    frame_outer: color!(0xF4F2EA),
                    frame_recess: rail,
                    frame_inner: color!(0xF4F2EA).scale_alpha(0.42),
                    scroll_thumb: color!(0x7680A3),
                    scroll_hover: color!(0x929CBE),
                    scroll_drag: color!(0xAFB9D6),
                }
            }
        }
    }

    pub fn iced_theme(&self) -> Theme {
        Theme::custom(
            theme_label(self.preset),
            Palette {
                background: self.canvas,
                text: self.ivory,
                primary: self.gold,
                success: self.green,
                warning: self.amber,
                danger: self.red,
            },
        )
    }

    /// Lifts small text sizes for readability and aligns DotGothic16 closer to its native 16 px grid.
    const fn text_size(self, base: u32) -> u32 {
        if self.full_pixel_font {
            match base {
                ..=12 => 14,
                13 => 15,
                14 => 16,
                15 => 16,
                16 => 18,
                _ => base + 2,
            }
        } else {
            match base {
                ..=14 => base + 1,
                15 => 16,
                16 => 17,
                _ => base + 1,
            }
        }
    }

    pub fn heading<'a>(&self, label: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        let font = if self.full_pixel_font {
            DOTGOTHIC16_FONT
        } else {
            match self.headings {
                UiHeadingStyle::ModernSans => Font {
                    weight: font::Weight::Semibold,
                    ..Font::DEFAULT
                },
                UiHeadingStyle::RetroMono => Font {
                    weight: font::Weight::Semibold,
                    ..Font::MONOSPACE
                },
                UiHeadingStyle::DotGothic => DOTGOTHIC16_FONT,
            }
        };
        text(label.into()).size(self.text_size(size)).font(font)
    }

    pub fn label<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        let font = if self.full_pixel_font {
            DOTGOTHIC16_FONT
        } else {
            Font {
                weight: font::Weight::Medium,
                ..Font::DEFAULT
            }
        };
        text(value.into()).size(self.text_size(size)).font(font)
    }

    pub fn body<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        let widget = text(value.into())
            .size(self.text_size(size))
            .line_height(text::LineHeight::Relative(1.45));
        if self.full_pixel_font {
            widget.font(DOTGOTHIC16_FONT)
        } else {
            widget
        }
    }

    /// Keeps Latin macrons (`ā ē ī ō ū`) crisp even when DotGothic16 full UI is enabled.
    pub fn romaji<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        text(value.into()).size(size + 1).font(Font::DEFAULT)
    }

    pub fn mono<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        text(value.into())
            .size(self.text_size(size))
            .font(if self.full_pixel_font {
                DOTGOTHIC16_FONT
            } else {
                Font::MONOSPACE
            })
    }

    pub fn brand(&self) -> Element<'static, Message> {
        let mark = svg::Handle::from_memory(APP_ICON_SVG);
        row![svg(mark).width(38).height(38), self.heading("Dewdrop", 20)]
            .spacing(10)
            .align_y(Center)
            .into()
    }

    fn frame_panel<'a>(
        content: impl Into<Element<'a, Message>>,
        background: Background,
        line: Color,
        radius: f32,
    ) -> Container<'a, Message> {
        container(content).style(move |_| container::Style {
            background: Some(background),
            border: edge(line, radius),
            ..Default::default()
        })
    }

    pub fn panel<'a>(
        self,
        content: impl Into<Element<'a, Message>>,
        background: Color,
        line: Color,
    ) -> Container<'a, Message> {
        Self::frame_panel(content, background.into(), line, 8.)
    }

    pub fn card<'a>(&self, content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
        let background = match self.card_gradient {
            Some((tl, mid, br)) => Background::Gradient(iced::Gradient::Linear(
                // iced measures clockwise from up. 135° runs from top left to bottom right.
                iced::gradient::Linear::new(std::f32::consts::FRAC_PI_4 * 3.0)
                    .add_stop(0.0, tl)
                    .add_stop(0.5, mid)
                    .add_stop(1.0, br),
            )),
            None => Background::Color(self.card),
        };
        let card_shadow = Shadow {
            color: Color::from_rgba(0., 0., 0., 0.16),
            offset: Vector::new(0., 2.),
            blur_radius: 6.,
        };
        let (padding, width, radius) = match self.frame {
            UiWindowFrame::Minimal => {
                let line = self.line;
                return container(content).padding(20).width(Fill).style(move |_| {
                    container::Style {
                        background: Some(background),
                        border: edge(line, 10.),
                        shadow: card_shadow,
                        ..Default::default()
                    }
                });
            }
            UiWindowFrame::ClassicBevel if self.card_gradient.is_some() => (2u16, 2., 10.),
            UiWindowFrame::ClassicBevel => (3, 1.5, 12.),
        };
        let inner = Self::frame_panel(
            content,
            background,
            self.frame_inner,
            radius - f32::from(padding),
        )
        .padding(20)
        .width(Fill);
        let border = Border {
            color: self.frame_outer,
            width,
            radius: radius.into(),
        };
        let recess = self.frame_recess;
        container(inner)
            .width(Fill)
            .padding(padding)
            .style(move |_| container::Style {
                background: Some(recess.into()),
                border,
                shadow: card_shadow,
                ..Default::default()
            })
    }

    pub fn badge<'a>(
        self,
        text_label: impl Into<std::borrow::Cow<'a, str>>,
        accent: Color,
    ) -> Container<'a, Message> {
        let a = 0.10;
        let bg = Color::from_rgb(
            self.inset.r * (1. - a) + accent.r * a,
            self.inset.g * (1. - a) + accent.g * a,
            self.inset.b * (1. - a) + accent.b * a,
        );
        container(self.label(text_label, 12).color(accent))
            .padding([3, 9])
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: edge(accent.scale_alpha(0.36), 6.),
                ..Default::default()
            })
    }

    pub fn radio_dot<'a>(self, selected: bool) -> Container<'a, Message> {
        let dot: Element<'a, Message> = if selected {
            container(space())
                .width(8)
                .height(8)
                .style(move |_| container::Style {
                    background: Some(self.gold.into()),
                    border: Border {
                        color: Color::TRANSPARENT,
                        width: 0.,
                        radius: 4.into(),
                    },
                    ..Default::default()
                })
                .into()
        } else {
            space().into()
        };
        container(dot)
            .width(16)
            .height(16)
            .center_x(16)
            .center_y(16)
            .style(move |_| container::Style {
                background: Some(
                    if selected {
                        self.gold.scale_alpha(0.12)
                    } else {
                        self.inset
                    }
                    .into(),
                ),
                border: Border {
                    color: if selected { self.gold } else { self.hover_line },
                    width: 1.5,
                    radius: 8.into(),
                },
                ..Default::default()
            })
    }

    pub fn segmented_bar<'a>(
        self,
        content: impl Into<Element<'a, Message>>,
    ) -> Container<'a, Message> {
        container(content)
            .padding(4)
            .style(move |_| container::Style {
                background: Some(self.inset.into()),
                border: edge(self.line, 8.),
                ..Default::default()
            })
    }

    pub fn segmented_tab<'a>(
        self,
        text_label: &'a str,
        selected: bool,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        button(self.label(text_label, 13).align_x(Center))
            .padding([7, 12])
            .on_press_maybe(msg)
            .style(move |_, status| {
                use button::Status::*;
                let (bg, fg, border_color) = match (status, selected) {
                    (Pressed, true) => (
                        Some(self.gold.scale_alpha(0.20).into()),
                        self.gold,
                        self.gold.scale_alpha(0.65),
                    ),
                    (Hovered, true) => (
                        Some(self.gold.scale_alpha(0.18).into()),
                        self.gold,
                        self.gold.scale_alpha(0.65),
                    ),
                    (_, true) => (
                        Some(self.gold.scale_alpha(0.14).into()),
                        self.gold,
                        self.gold.scale_alpha(0.55),
                    ),
                    (Pressed, false) => (Some(self.press_bg.into()), self.ivory, self.line),
                    (Hovered, false) => {
                        (Some(self.hover_bg.into()), self.ivory, Color::TRANSPARENT)
                    }
                    (Disabled, false) => (None, self.subtle, Color::TRANSPARENT),
                    (Active, false) => (None, self.muted, Color::TRANSPARENT),
                };
                button::Style {
                    background: bg,
                    text_color: fg,
                    border: edge(border_color, 5.),
                    ..Default::default()
                }
            })
    }

    pub fn theme_chip<'a>(
        self,
        preset: UiTheme,
        selected: bool,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        let preview = Self::new(preset, self.frame, self.headings, self.full_pixel_font);
        let bg_swatch = preview.card;
        let accent_swatch = preview.gold;
        let frame_swatch = preview.frame_outer;
        let swatch =
            container(
                container(space())
                    .width(5)
                    .height(5)
                    .style(move |_| container::Style {
                        background: Some(accent_swatch.into()),
                        border: Border {
                            color: Color::TRANSPARENT,
                            width: 0.,
                            radius: 2.5.into(),
                        },
                        ..Default::default()
                    }),
            )
            .width(14)
            .height(14)
            .center_x(14)
            .center_y(14)
            .style(move |_| container::Style {
                background: Some(bg_swatch.into()),
                border: edge(frame_swatch, 3.5),
                ..Default::default()
            });
        button(
            row![swatch, self.label(theme_label(preset), 13)]
                .spacing(6)
                .align_y(Center),
        )
        .padding([7, 9])
        .on_press_maybe(msg)
        .style(move |_, status| self.chip_style(status, selected))
    }

    pub fn sidebar<'a>(self, content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
        container(row![
            container(content).padding(20).width(Fill).height(Fill),
            container(space())
                .width(1)
                .height(Fill)
                .style(move |_| container::Style {
                    background: Some(self.line.into()),
                    ..Default::default()
                })
        ])
        .width(228)
        .height(Fill)
        .style(move |_| container::Style {
            background: Some(self.rail.into()),
            ..Default::default()
        })
    }

    pub fn nav_item<'a>(
        self,
        kind: Icon,
        text_label: &'a str,
        selected: bool,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        let icon_tint = if selected {
            self.gold
        } else if msg.is_some() {
            self.muted
        } else {
            self.subtle
        };
        let indicator = container(space())
            .width(3)
            .height(16)
            .style(move |_| container::Style {
                background: selected.then_some(self.gold.into()),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.,
                    radius: 2.into(),
                },
                ..Default::default()
            });
        button(
            row![
                indicator,
                container(icons::icon(kind, icon_tint, 16))
                    .width(20)
                    .align_x(Center),
                self.label(text_label, 14)
            ]
            .spacing(10)
            .align_y(Center),
        )
        .padding([8, 10])
        .width(Fill)
        .on_press_maybe(msg)
        .style(move |_, status| {
            use button::Status::*;
            let (bg, fg, border_color) = match (status, selected) {
                (Pressed, true) => (
                    Some(self.gold.scale_alpha(0.20).into()),
                    self.gold,
                    self.gold.scale_alpha(0.68),
                ),
                (Hovered, true) => (
                    Some(self.gold.scale_alpha(0.18).into()),
                    self.gold,
                    self.gold.scale_alpha(0.65),
                ),
                (_, true) => (
                    Some(self.gold.scale_alpha(0.14).into()),
                    self.gold,
                    self.gold.scale_alpha(0.55),
                ),
                (Pressed, false) => (Some(self.press_bg.into()), self.ivory, self.line),
                (Hovered, false) => (Some(self.hover_bg.into()), self.ivory, Color::TRANSPARENT),
                (Disabled, false) => (None, self.subtle, Color::TRANSPARENT),
                (Active, false) => (None, self.muted, Color::TRANSPARENT),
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
        self,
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
            column![
                self.label(title, 14),
                self.body(detail, 13).color(self.muted)
            ]
            .spacing(4)
            .width(Fill),
            self.badge(badge_label, badge_tint)
        ]
        .spacing(12)
        .align_y(Center)
        .into()
    }

    pub fn primary_play<'a>(
        self,
        text_label: &'a str,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        let icon_tint = if msg.is_some() {
            self.rail
        } else {
            self.subtle
        };
        button(
            row![
                icons::icon(Icon::Play, icon_tint, 16),
                self.heading(text_label, 15)
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([12, 20])
        .on_press_maybe(msg)
        .style(move |_, status| self.action_style(status, true))
    }

    pub fn subtle_divider<'a>(self) -> Container<'a, Message> {
        container(space())
            .width(Fill)
            .height(1)
            .style(move |_| container::Style {
                background: Some(self.line.into()),
                ..Default::default()
            })
    }

    fn tile(
        self,
        selected: bool,
        idle_bg: Color,
        radius: f32,
    ) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| {
            let hovered = status == button::Status::Hovered;
            let pressed = status == button::Status::Pressed;
            let disabled = status == button::Status::Disabled;
            button::Style {
                text_color: if disabled && !selected {
                    self.muted
                } else {
                    self.ivory
                },
                background: Some(
                    if pressed && selected {
                        self.gold.scale_alpha(0.20)
                    } else if pressed {
                        self.press_bg
                    } else if hovered && selected {
                        self.gold.scale_alpha(0.17)
                    } else if selected {
                        self.gold.scale_alpha(0.12)
                    } else if hovered {
                        self.hover_bg
                    } else {
                        idle_bg
                    }
                    .into(),
                ),
                border: edge(
                    if selected && (hovered || pressed) {
                        self.gold.scale_alpha(0.78)
                    } else if selected {
                        self.gold.scale_alpha(0.60)
                    } else if hovered || pressed {
                        self.hover_line
                    } else {
                        self.line
                    },
                    radius,
                ),
                ..Default::default()
            }
        }
    }

    pub fn choice<'a>(
        self,
        content: impl Into<Element<'a, Message>>,
        selected: bool,
        msg: Message,
    ) -> Button<'a, Message> {
        button(content)
            .padding(12)
            .width(Fill)
            .on_press(msg)
            .style(self.tile(selected, self.inset, 8.))
    }

    fn chip_style(self, status: button::Status, selected: bool) -> button::Style {
        let hovered = status == button::Status::Hovered;
        let pressed = status == button::Status::Pressed;
        let disabled = status == button::Status::Disabled;
        button::Style {
            text_color: if disabled && !selected {
                self.subtle
            } else if selected {
                self.gold
            } else {
                self.ivory
            },
            background: Some(
                if pressed && selected {
                    self.gold.scale_alpha(0.22)
                } else if pressed {
                    self.press_bg
                } else if hovered && selected {
                    self.gold.scale_alpha(0.20)
                } else if selected {
                    self.gold.scale_alpha(0.15)
                } else if hovered {
                    self.hover_bg
                } else if disabled {
                    self.inset
                } else {
                    self.raised
                }
                .into(),
            ),
            border: edge(
                if selected && (hovered || pressed) {
                    self.gold.scale_alpha(0.85)
                } else if selected {
                    self.gold.scale_alpha(0.65)
                } else if hovered || pressed {
                    self.hover_line
                } else {
                    self.line
                },
                6.,
            ),
            shadow: if hovered && !disabled && !pressed {
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.18),
                    offset: Vector::new(0., 1.),
                    blur_radius: 4.,
                }
            } else {
                Shadow::default()
            },
            ..Default::default()
        }
    }

    /// Compact selectable chip, for quick picks such as providers or graphics cards.
    pub fn chip<'a>(
        self,
        text_label: impl Into<std::borrow::Cow<'a, str>>,
        selected: bool,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        button(self.label(text_label, 13))
            .padding([8, 12])
            .on_press_maybe(msg)
            .style(move |_, status| self.chip_style(status, selected))
    }

    fn toggle_pill<'a>(self, on: bool, enabled: bool) -> Container<'a, Message> {
        let knob_color = if !enabled {
            self.subtle.scale_alpha(0.55)
        } else if on {
            self.rail
        } else {
            self.muted
        };
        let knob = container(space())
            .width(14)
            .height(14)
            .style(move |_| container::Style {
                background: Some(knob_color.into()),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.,
                    radius: 7.into(),
                },
                ..Default::default()
            });
        let track_content = if on {
            row![space().width(Fill), knob]
        } else {
            row![knob, space().width(Fill)]
        }
        .align_y(Center);
        let (track_bg, track_border) = if !enabled {
            (self.inset, self.line)
        } else if on {
            (self.green, self.green)
        } else {
            (self.raised, self.hover_line)
        };
        container(track_content)
            .width(38)
            .height(20)
            .padding(3)
            .align_y(Center)
            .style(move |_| container::Style {
                background: Some(track_bg.into()),
                border: Border {
                    color: track_border,
                    width: 1.,
                    radius: 10.into(),
                },
                ..Default::default()
            })
    }

    /// A labelled on/off row. `msg` should request the opposite state.
    pub fn switch<'a>(
        self,
        text_label: &'a str,
        detail: impl Into<std::borrow::Cow<'a, str>>,
        on: bool,
        msg: Option<Message>,
    ) -> Button<'a, Message> {
        let enabled = msg.is_some();
        let pill = self.toggle_pill(on, enabled);
        button(
            row![
                column![
                    self.label(text_label, 14),
                    self.body(detail, 13).color(self.muted)
                ]
                .spacing(4)
                .width(Fill),
                pill
            ]
            .spacing(12)
            .align_y(Center),
        )
        .padding([10, 12])
        .width(Fill)
        .on_press_maybe(msg)
        .style(self.tile(false, self.inset, 8.))
    }

    /// Full-width labelled on/off row with an inline help trigger next to the title.
    pub fn switch_with_help<'a>(
        self,
        text_label: &'a str,
        detail: impl Into<std::borrow::Cow<'a, str>>,
        on: bool,
        msg: Option<Message>,
        help: Element<'a, Message>,
    ) -> Container<'a, Message> {
        let enabled = msg.is_some();
        let title_btn = button(self.label(text_label, 14))
            .padding(0)
            .on_press_maybe(msg.clone())
            .style(move |_, status| button::Style {
                background: None,
                text_color: if status == button::Status::Disabled {
                    self.muted
                } else {
                    self.ivory
                },
                ..Default::default()
            });
        let pill_btn = button(self.toggle_pill(on, enabled))
            .padding(4)
            .on_press_maybe(msg)
            .style(move |_, status| {
                use button::Status::*;
                let bg = match status {
                    Hovered => Some(self.hover_bg.into()),
                    Pressed => Some(self.press_bg.into()),
                    Active | Disabled => None,
                };
                button::Style {
                    background: bg,
                    border: edge(Color::TRANSPARENT, 12.),
                    ..Default::default()
                }
            });
        self.panel(
            row![
                column![
                    row![title_btn, help].spacing(6).align_y(Center),
                    self.body(detail, 13).color(self.muted)
                ]
                .spacing(4)
                .width(Fill),
                pill_btn
            ]
            .spacing(12)
            .align_y(Center),
            self.inset,
            self.line,
        )
        .padding([10, 12])
        .width(Fill)
    }

    /// Destructive action. Always pair it with an explicit confirmation step.
    pub fn danger<'a>(&self, text_label: &'a str, message: Option<Message>) -> Button<'a, Message> {
        let t = *self;
        button(self.label(text_label, 14))
            .on_press_maybe(message)
            .padding([10, 16])
            .style(move |_, status| t.danger_style(status))
    }

    fn danger_style(self, status: button::Status) -> button::Style {
        use button::Status::*;
        let (bg, shadow) = match status {
            Disabled => return self.action_style(Disabled, false),
            Hovered => (
                mix(self.red, self.ivory, 0.12),
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.32),
                    offset: Vector::new(0., 2.),
                    blur_radius: 8.,
                },
            ),
            Pressed => (mix(self.red, self.rail, 0.30), Shadow::default()),
            Active => (
                self.red,
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.22),
                    offset: Vector::new(0., 1.),
                    blur_radius: 4.,
                },
            ),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: self.rail,
            border: edge(bg, 6.),
            shadow,
            ..Default::default()
        }
    }

    pub fn field<'a>(
        self,
        placeholder: &str,
        value: &str,
        on_input: Option<fn(String) -> Message>,
    ) -> TextInput<'a, Message> {
        let input = text_input(placeholder, value)
            .on_input_maybe(on_input)
            .padding([10, 12])
            .size(self.text_size(14));
        let input = if self.full_pixel_font {
            input.font(DOTGOTHIC16_FONT)
        } else {
            input
        };
        input.style(move |_, status| {
            use text_input::Status::*;
            let line = match status {
                Focused { .. } => self.gold,
                Hovered => self.hover_line,
                Active | Disabled => self.line,
            };
            text_input::Style {
                background: self.inset.into(),
                border: edge(line, 6.),
                icon: self.muted,
                placeholder: self.subtle,
                value: if status == Disabled {
                    self.muted
                } else {
                    self.ivory
                },
                selection: self.gold.scale_alpha(0.35),
            }
        })
    }

    /// Tinted callout used for warnings, confirmations and inline help.
    pub fn callout<'a>(
        self,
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
    pub fn accent_action<'a>(
        self,
        text_label: &'a str,
        message: Option<Message>,
        accent: Color,
    ) -> Button<'a, Message> {
        button(self.label(text_label, 14))
            .on_press_maybe(message)
            .padding([10, 16])
            .style(move |_, status| {
                use button::Status::*;
                let (bg, fg, line) = match status {
                    Disabled => (self.inset, self.subtle, self.line),
                    Pressed => (
                        accent.scale_alpha(0.14),
                        self.ivory,
                        accent.scale_alpha(0.80),
                    ),
                    Hovered => (accent.scale_alpha(0.28), self.ivory, accent),
                    Active => (
                        accent.scale_alpha(0.18),
                        self.ivory,
                        accent.scale_alpha(0.65),
                    ),
                };
                button::Style {
                    background: Some(bg.into()),
                    text_color: fg,
                    border: edge(line, 6.),
                    ..Default::default()
                }
            })
    }

    pub fn action<'a>(
        self,
        text_label: &'a str,
        message: Option<Message>,
        primary: bool,
    ) -> Button<'a, Message> {
        button(self.label(text_label, 14))
            .on_press_maybe(message)
            .padding([10, 16])
            .style(move |_, status| self.action_style(status, primary))
    }

    pub(crate) fn action_style(self, status: button::Status, primary: bool) -> button::Style {
        use button::Status::*;
        let (bg, fg, line, shadow) = match (status, primary) {
            (Disabled, _) => (self.inset, self.subtle, self.line, Shadow::default()),
            (Pressed, true) => (
                self.gold_press,
                self.rail,
                self.gold_press,
                Shadow::default(),
            ),
            (Hovered, true) => (
                self.gold_hover,
                self.rail,
                self.gold_hover,
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.32),
                    offset: Vector::new(0., 3.),
                    blur_radius: 10.,
                },
            ),
            (Active, true) => (
                self.gold,
                self.rail,
                self.gold,
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.24),
                    offset: Vector::new(0., 2.),
                    blur_radius: 6.,
                },
            ),
            (Pressed, false) => (
                self.press_bg,
                self.ivory,
                self.hover_line,
                Shadow::default(),
            ),
            (Hovered, false) => (
                self.hover_bg,
                self.ivory,
                self.hover_line,
                Shadow {
                    color: Color::from_rgba(0., 0., 0., 0.20),
                    offset: Vector::new(0., 1.),
                    blur_radius: 4.,
                },
            ),
            (Active, false) => (self.raised, self.ivory, self.line, Shadow::default()),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: edge(line, 6.),
            shadow,
            ..Default::default()
        }
    }

    pub fn scroll_style(self, status: scrollable::Status) -> scrollable::Style {
        let (thumb, rail_bg) = match status {
            scrollable::Status::Dragged { .. } => {
                (self.scroll_drag, Some(self.inset.scale_alpha(0.55).into()))
            }
            scrollable::Status::Hovered { .. } => {
                (self.scroll_hover, Some(self.inset.scale_alpha(0.35).into()))
            }
            scrollable::Status::Active { .. } => (self.scroll_thumb, None),
        };
        let rail = scrollable::Rail {
            background: rail_bg,
            border: edge(Color::TRANSPARENT, 4.),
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
                background: self.card.into(),
                border: edge(self.line, 8.),
                shadow: Shadow::default(),
                icon: self.ivory,
            },
        }
    }

    pub fn scrollbar() -> scrollable::Direction {
        scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(2),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_meet_wcag_contrast_targets() {
        for preset in ALL_THEMES {
            let t = UiStyle::new(
                preset,
                UiWindowFrame::ClassicBevel,
                UiHeadingStyle::ModernSans,
                false,
            );
            let check = |fg: Color, bg: Color, minimum: f32| {
                let ratio = fg.relative_contrast(bg);
                assert!(
                    ratio >= minimum,
                    "{preset:?}: {fg:?} on {bg:?} has contrast {ratio}, expected at least {minimum}"
                );
            };
            for fg in [t.ivory, t.muted, t.subtle] {
                for bg in [
                    t.card, t.rail, t.inset, t.hover_bg, t.raised, t.canvas, t.press_bg,
                ] {
                    check(fg, bg, 4.5);
                }
                if let Some((tl, mid, br)) = t.card_gradient {
                    for stop in [tl, mid, br] {
                        check(fg, stop, 4.5);
                    }
                }
            }
            for status in [
                button::Status::Active,
                button::Status::Hovered,
                button::Status::Pressed,
            ] {
                for style in [t.action_style(status, true), t.danger_style(status)] {
                    let Some(Background::Color(bg)) = style.background else {
                        panic!("{preset:?}: expected a solid button background")
                    };
                    assert_eq!(style.text_color, t.rail);
                    check(style.text_color, bg, 4.5);
                }
            }
            for thumb in [t.scroll_thumb, t.scroll_hover, t.scroll_drag] {
                check(thumb, t.inset, 3.2);
            }
            for accent in [t.gold, t.green, t.amber, t.red, t.subtle] {
                let a = 0.10;
                let pill_bg = Color::from_rgb(
                    t.inset.r * (1. - a) + accent.r * a,
                    t.inset.g * (1. - a) + accent.g * a,
                    t.inset.b * (1. - a) + accent.b * a,
                );
                check(accent, pill_bg, 4.5);
            }
        }
    }

    #[test]
    fn dotgothic16_asset_and_heading_option_are_registered() {
        assert!(APP_ICON_SVG.starts_with(b"<svg"));
        assert!(
            APP_ICON_SVG
                .windows(br#"viewBox="0 0 48 48""#.len())
                .any(|w| w == br#"viewBox="0 0 48 48""#)
        );
        assert_eq!(DOTGOTHIC16_TTF.len(), 2_069_236);
        assert!(DOTGOTHIC16_TTF.starts_with(b"\0\x01\0\0"));
        assert!(ALL_HEADINGS.contains(&UiHeadingStyle::DotGothic));
        assert_eq!(heading_label(UiHeadingStyle::DotGothic), "DotGothic16");
    }
}
