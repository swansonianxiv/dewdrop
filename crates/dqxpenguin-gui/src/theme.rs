//! Profile-selected colors, command windows, and controls.
use crate::{
    app::Message,
    views::icons::{self, Icon},
};
use dqxpenguin_core::config::{ProfileConfig, UiHeadingStyle, UiTheme, UiWindowFrame};
use iced::{
    Background, Border, Center, Color, Element, Fill, Font, Shadow, Theme, color, font,
    theme::{Palette, palette::mix},
    widget::{
        Button, Container, Text, TextInput, button, column, container, row, scrollable, space, svg,
        text, text_input,
    },
};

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
        UiTheme::TwilightIndigo => "Midnight indigo with warm ivory text and gold accents",
        UiTheme::MateriaBlue => "Deep blue gradients with cyan details and lemon yellow accents",
        UiTheme::MakoEmerald => "Emerald gradients with mint details and bright yellow accents",
        UiTheme::RoyalCrimson => "Crimson gradients with rose details and warm gold accents",
        UiTheme::TavernUmber => "Dark wood tones with parchment text and brass accents",
        UiTheme::ClassicRetro => "Near-black windows with crisp white text and pale gold accents",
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
            false,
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
                    gold: color!(0xE9C45A),
                    gold_hover: color!(0xF4D57A),
                    gold_press: color!(0xCFA742),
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
                    gold: color!(0xF2E24B),
                    gold_hover: color!(0xFFF07A),
                    gold_press: color!(0xD4C334),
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
                    gold: color!(0xF0DE52),
                    gold_hover: color!(0xFCF07E),
                    gold_press: color!(0xCFB834),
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
                    gold: color!(0xF2CB63),
                    gold_hover: color!(0xFADC86),
                    gold_press: color!(0xD1AA42),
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
                    gold: color!(0xEAB949),
                    gold_hover: color!(0xF5CE72),
                    gold_press: color!(0xC99832),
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
                    gold: color!(0xF6D577),
                    gold_hover: color!(0xFFF0A8),
                    gold_press: color!(0xDAB765),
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
        text(label.into()).size(size).font(font)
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
        text(value.into()).size(size).font(font)
    }

    pub fn body<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        let widget = text(value.into()).size(size);
        if self.full_pixel_font {
            widget.font(DOTGOTHIC16_FONT)
        } else {
            widget
        }
    }

    /// Keeps Latin macrons (`ā ē ī ō ū`) crisp even when DotGothic16 full UI is enabled.
    pub fn romaji<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        text(value.into()).size(size).font(Font::DEFAULT)
    }

    pub fn mono<'a>(self, value: impl Into<std::borrow::Cow<'a, str>>, size: u32) -> Text<'a> {
        text(value.into()).size(size).font(if self.full_pixel_font {
            DOTGOTHIC16_FONT
        } else {
            Font::MONOSPACE
        })
    }

    pub fn brand(&self) -> Element<'static, Message> {
        fn hex(color: Color) -> String {
            let [r, g, b, _] = color.into_rgba8();
            format!("#{r:02X}{g:02X}{b:02X}")
        }
        let shield = hex(self.card);
        let accent = hex(self.gold);
        let belly = hex(self.ivory);
        let crest = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 56">
    <path fill="{shield}" stroke="{accent}" stroke-width="2" d="M24 2 45 12V30Q45 43 24 54Q3 43 3 30V12Z"/>
    <path fill="#2B7FFF" d="M11 36Q8 34 13 25L14 19Q16 11 24 11T34 19L35 25Q40 34 37 36L33 32 31 43H17L15 32Z"/>
    <path fill="{belly}" d="M24 20Q17 13 17 23L19 27Q11 39 24 45Q37 39 29 27L31 23Q31 13 24 20Z"/>
    <path fill="{accent}" d="M20 24 24 22 28 24 24 28ZM36 1 38 7 44 9 38 11 36 17 34 11 28 9 34 7Z"/>
    <circle cx="20" cy="21" r="1.35"/><circle cx="28" cy="21" r="1.35"/></svg>"##
        );
        let mark = svg::Handle::from_memory(crest.into_bytes());
        row![
            svg(mark).width(36).height(44),
            self.heading("DQXPenguin", 18)
        ]
        .spacing(12)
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
        let (padding, width, radius) = match self.frame {
            UiWindowFrame::Minimal => {
                return Self::frame_panel(content, background, self.line, 10.)
                    .padding(20)
                    .width(Fill);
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
                ..Default::default()
            })
    }

    pub fn badge<'a>(
        self,
        text_label: impl Into<std::borrow::Cow<'a, str>>,
        accent: Color,
    ) -> Container<'a, Message> {
        container(self.label(text_label, 12).color(accent))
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
        .width(240)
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
        button(
            row![
                container(icons::icon(kind, icon_tint, 16))
                    .width(20)
                    .align_x(Center),
                self.label(text_label, 14)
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
                (Pressed, _) => (Some(self.press_bg.into()), self.ivory, self.line),
                (_, true) => (
                    Some(self.gold.scale_alpha(0.14).into()),
                    self.gold,
                    self.gold.scale_alpha(0.55),
                ),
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
                    if pressed {
                        self.press_bg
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
                    if selected {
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
            .style(move |_, status| {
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
                        if pressed {
                            self.press_bg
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
                        if selected {
                            self.gold.scale_alpha(0.65)
                        } else if hovered || pressed {
                            self.hover_line
                        } else {
                            self.line
                        },
                        6.,
                    ),
                    ..Default::default()
                }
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
        let state = container(self.label(if on { "On" } else { "Off" }, 12).color(if on {
            self.green
        } else {
            self.subtle
        }))
        .padding([4, 10])
        .style(move |_| container::Style {
            background: Some(
                if on {
                    self.green.scale_alpha(0.14)
                } else {
                    self.inset
                }
                .into(),
            ),
            border: edge(
                if on {
                    self.green.scale_alpha(0.40)
                } else {
                    self.line
                },
                6.,
            ),
            ..Default::default()
        });
        button(
            row![
                column![
                    self.label(text_label, 14),
                    self.body(detail, 13).color(self.muted)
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
        .style(self.tile(false, self.inset, 8.))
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
        let bg = match status {
            Disabled => return self.action_style(Disabled, false),
            Hovered => mix(self.red, self.ivory, 0.12),
            Pressed => mix(self.red, self.rail, 0.30),
            Active => self.red,
        };
        button::Style {
            background: Some(bg.into()),
            text_color: self.rail,
            border: edge(bg, 6.),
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
            .padding([8, 12])
            .size(14);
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
        let (bg, fg, line) = match (status, primary) {
            (Disabled, _) => (self.inset, self.subtle, self.line),
            (Pressed, true) => (self.gold_press, self.rail, self.gold_press),
            (Hovered, true) => (self.gold_hover, self.rail, self.gold_hover),
            (Active, true) => (self.gold, self.rail, self.gold),
            (Pressed, false) => (self.press_bg, self.ivory, self.hover_line),
            (Hovered, false) => (self.hover_bg, self.ivory, self.hover_line),
            (Active, false) => (self.raised, self.ivory, self.line),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: edge(line, 6.),
            ..Default::default()
        }
    }

    pub fn scroll_style(self, status: scrollable::Status) -> scrollable::Style {
        let thumb = match status {
            scrollable::Status::Dragged { .. } => self.scroll_drag,
            scrollable::Status::Hovered { .. } => self.scroll_hover,
            scrollable::Status::Active { .. } => self.scroll_thumb,
        };
        let rail = scrollable::Rail {
            background: Some(self.inset.into()),
            border: edge(self.line, 4.),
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
        }
    }

    #[test]
    fn dotgothic16_asset_and_heading_option_are_registered() {
        assert_eq!(DOTGOTHIC16_TTF.len(), 2_069_236);
        assert!(DOTGOTHIC16_TTF.starts_with(b"\0\x01\0\0"));
        assert!(ALL_HEADINGS.contains(&UiHeadingStyle::DotGothic));
        assert_eq!(heading_label(UiHeadingStyle::DotGothic), "DotGothic16");
    }
}
