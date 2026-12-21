use super::{
    icons::{self, Icon},
    notice_with_help, wizard,
};
use crate::{
    app::{HelpTopic, Job, Message, Picker, Screen, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::{ClpkDigestStatus, ClpkInspection},
    config::BackendKind,
    session::LaunchMode,
};
use iced::{
    Border, Center, ContentFit, Element, Fill,
    widget::{button, column, container, image, row, text, tooltip},
};

fn help_icon(
    topic: HelpTopic,
    hint: &'static str,
    expanded: Option<HelpTopic>,
) -> Element<'static, Message> {
    let tint = if expanded == Some(topic) {
        BLUE_LIGHT
    } else {
        MUTED
    };
    tooltip(
        button(icons::icon(Icon::Notice, tint, 20))
            .padding(8)
            .style(button::text)
            .on_press(Message::ToggleHelp(topic)),
        container(text(hint).size(13))
            .padding(6)
            .style(container::rounded_box),
        tooltip::Position::Top,
    )
    .into()
}

fn banner_card(s: &Setup) -> Option<Element<'_, Message>> {
    if !s.profile().show_banners || s.banners.is_empty() {
        return None;
    }
    let idx = s.banner_index % s.banners.len();
    let slide = &s.banners[idx];
    let can_cycle = s.banners.len() > 1;
    let banner_btn = button(
        container(
            image(slide.handle.clone())
                .width(Fill)
                .height(160)
                .content_fit(ContentFit::Contain),
        )
        .width(Fill)
        .align_x(Center),
    )
    .padding(4)
    .width(Fill)
    .on_press(Message::BannerOpen)
    .style(|_, status| {
        use button::Status::*;
        let line = match status {
            Hovered | Pressed => HOVER_LINE,
            Active | Disabled => LINE,
        };
        button::Style {
            background: Some(INSET.into()),
            border: Border {
                color: line,
                width: 1.,
                radius: 8.into(),
            },
            ..Default::default()
        }
    });
    let caption = if slide.title.is_empty() {
        "Official Dragon Quest X announcement"
    } else {
        slide.title.as_str()
    };
    let controls = row![
        chip("‹", false, can_cycle.then_some(Message::BannerPrev)),
        chip("›", false, can_cycle.then_some(Message::BannerNext)),
        label(format!("{} / {}", idx + 1, s.banners.len()), 12).color(SUBTLE),
        text(caption)
            .size(13)
            .color(MUTED)
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Fill),
        chip("Open", false, Some(Message::BannerOpen)),
        chip("Hide", false, (!s.busy()).then_some(Message::ToggleBanners)),
    ]
    .spacing(8)
    .align_y(Center);
    Some(card(column![banner_btn, controls].spacing(12)).into())
}

fn pack_summary<'a>(pack: &'a ClpkInspection, expanded: Option<HelpTopic>) -> Element<'a, Message> {
    let digest = match pack.digest_status {
        ClpkDigestStatus::MatchesSelfDeclaredHeader => "Matches self-declared digest",
        ClpkDigestStatus::MismatchWithHeader { .. } => "Digest mismatch — do not use",
        ClpkDigestStatus::NoHeaderDigest => "No declared digest",
    };
    let mut info = column![
        text(format!(
            "{} — CLPK v{} — {} entries — {digest}",
            pack.language.as_deref().unwrap_or("Unknown language"),
            pack.format_version,
            pack.entry_count
        ))
        .size(13)
        .color(IVORY)
        .wrapping(text::Wrapping::WordOrGlyph)
    ]
    .spacing(8);
    if pack.has_executable_plugins {
        info = info.push(notice_with_help(
            "This language pack includes executable plugins. Only use trusted sources.",
            AMBER,
            HelpTopic::LanguagePackPlugins,
            expanded,
        ));
    }
    panel(info, INSET, LINE).padding(12).width(Fill).into()
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    use LaunchMode::*;
    let idle = !s.busy();
    let english = s.profile().clarity_enabled;

    let (status_title, status_icon, status_tint, status_detail) = if s.scanning {
        (
            "Checking game files…",
            Icon::Refresh,
            BLUE_LIGHT,
            "Verifying your game folder and compatibility engine.",
        )
    } else if s.official_only.is_some() {
        (
            "Official client ready",
            Icon::Alert,
            AMBER,
            "Only the official Japanese client could be verified. Refresh Status after fixing the error above.",
        )
    } else if !s.game() {
        (
            "Game not located",
            Icon::Alert,
            AMBER,
            "Open the Setup Wizard to locate an existing installation or install the free trial.",
        )
    } else if !s.ready(false) {
        (
            "Engine setup needed",
            Icon::Alert,
            AMBER,
            "Check your compatibility engine and Gamescope setting in Settings.",
        )
    } else if english && s.ready(true) {
        (
            "Ready to play in English",
            Icon::Check,
            GREEN,
            "DQXClarity is installed. You can also launch the official Japanese client separately.",
        )
    } else if english {
        (
            "Ready in Japanese · DQXClarity needed for English",
            Icon::Info,
            BLUE_LIGHT,
            "Install DQXClarity below to play in English, or launch the official Japanese client.",
        )
    } else {
        (
            "Ready to play",
            Icon::Check,
            GREEN,
            "Official Japanese client verified. Enable optional English translation anytime below.",
        )
    };

    let mut header = row![
        icons::icon(status_icon, status_tint, 16),
        heading(status_title, 16).width(Fill),
        badge(format!("Profile: {}", s.name()), SUBTLE),
    ]
    .spacing(8)
    .align_y(Center);
    if let Some(check) = &s.check {
        let engine_label = match check.report.backend_kind {
            BackendKind::UmuProton => "UMU + Proton",
            BackendKind::SystemWine => "System Wine",
        };
        header = header.push(badge(engine_label, SUBTLE));
    }

    let play_row = if english {
        row![
            primary_play(
                "Play in English",
                s.start(Job::Launch(EnglishClarity {
                    autorun: s.profile().clarity_autorun,
                })),
            ),
            action(
                "Play in Japanese",
                s.start(Job::Launch(JapaneseBase)),
                false
            ),
        ]
        .spacing(12)
        .align_y(Center)
    } else {
        row![primary_play(
            "Play Dragon Quest X",
            s.start(Job::Launch(JapaneseBase)),
        )]
        .spacing(12)
        .align_y(Center)
    };

    let easy_play = s
        .check
        .as_ref()
        .is_some_and(|c| c.report.easy_play.is_some())
        || s.official_only
            .as_ref()
            .is_some_and(|status| status.easy_play);
    let play_row = if easy_play {
        play_row.push(help_icon(
            HelpTopic::EasyPlay,
            "Local Easy Play data detected",
            s.expanded_help,
        ))
    } else {
        play_row
    };
    let mut hero =
        column![header, text(status_detail).size(13).color(MUTED), play_row,].spacing(16);

    if easy_play && s.expanded_help == Some(HelpTopic::EasyPlay) {
        hero = hero.push(super::inset_help(
            "Local Easy Play data detected. Protect your characters before uninstalling.",
            HelpTopic::EasyPlay,
            s.expanded_help,
        ));
    }
    if s.relaunch {
        hero = hero.push(notice_with_help(
            "If DQXBoot just updated itself and closed, click Relaunch Update to finish patching.",
            GOLD,
            HelpTopic::SelfUpdate,
            s.expanded_help,
        ));
    }
    let update = if s.relaunch {
        "Relaunch Update"
    } else {
        "Update Game"
    };
    let actions = row![
        action(update, s.start(Job::Launch(UpdateOnly)), false),
        action("Config Tool", s.start(Job::Launch(ConfigUtility)), false),
        action(
            "Install Expansion…",
            (idle && s.game() && s.ready(false)).then_some(Message::Browse(Picker::Expansion)),
            false
        ),
        action("Refresh Status", idle.then_some(Message::Scan), false),
    ]
    .spacing(8)
    .wrap();
    hero = hero.push(subtle_divider()).push(actions).push(
        text(
            "Update Game runs official patches · Config Tool adjusts display, audio, and controller · Use Desktop Mode for updates and setup.",
        )
        .size(13)
        .color(MUTED),
    );

    let clarity_card = if !english {
        let mut inner = column![
            row![
                heading("English Translation (Optional)", 16).width(Fill),
                badge("Off", SUBTLE),
            ]
            .spacing(12)
            .align_y(Center),
            text(
                "Play with community English translation via DQXClarity without changing your official Japanese setup.",
            )
            .size(13)
            .color(MUTED),
            row![
                action(
                    "Enable in Settings",
                    idle.then_some(Message::Screen(Screen::Settings)),
                    false,
                ),
                action(
                    "Inspect .clpk Pack…",
                    s.allowed(Job::Inspect)
                        .then_some(Message::Browse(Picker::Pack)),
                    false,
                ),
            ]
            .spacing(8)
            .wrap(),
        ]
        .spacing(12);
        if let Some(pack) = &s.pack {
            inner = inner
                .push(label("Selected pack (read only)", 14))
                .push(pack_summary(pack, s.expanded_help));
        }
        card(inner)
    } else {
        let mut clarity = column![
            row![
                heading("English Translation (DQXClarity)", 16).width(Fill),
                if !s.ready(true) {
                    badge("Install needed", AMBER)
                } else if s.check.as_ref().is_some_and(|c| {
                    !c.report.clarity.game_mods_populated
                        || !c
                            .report
                            .clarity
                            .dragonhook
                            .as_ref()
                            .is_some_and(|h| h.installed)
                }) {
                    badge("Menus not set up", AMBER)
                } else {
                    badge("Ready", GREEN)
                },
            ]
            .spacing(12)
            .align_y(Center),
        ]
        .spacing(12);
        let menus_ok = s.check.as_ref().is_some_and(|c| {
            c.report
                .clarity
                .dragonhook
                .as_ref()
                .is_some_and(|h| h.installed)
                && c.report.clarity.game_mods_populated
        });
        if let Some(check) = &s.check {
            let status = &check.report.clarity;
            let version = status.version_update.as_deref().unwrap_or("unknown");
            let (hook_icon, hook_tint, hook_detail, hook_badge, hook_accent) =
                match &status.dragonhook {
                    Some(h) if h.matches_v690_reference => (
                        Icon::Check,
                        GREEN,
                        "Matches the verified v6.9.0 reference.",
                        "Verified",
                        GREEN,
                    ),
                    Some(h) if h.installed => (
                        Icon::Alert,
                        AMBER,
                        "Differs from v6.9.0 — DQXClarity may replace it on update.",
                        "Custom",
                        AMBER,
                    ),
                    Some(_) => (
                        Icon::Info,
                        SUBTLE,
                        "Not installed yet inside the DQXClarity folder.",
                        "Not installed",
                        SUBTLE,
                    ),
                    None => (
                        Icon::Info,
                        SUBTLE,
                        "Status unavailable until DQXClarity is checked.",
                        "Unavailable",
                        SUBTLE,
                    ),
                };
            let hook_ok = status.dragonhook.as_ref().is_some_and(|h| h.installed);
            let menus_ok = hook_ok && status.game_mods_populated;
            let (menus_icon, menus_tint, menus_detail, menus_badge, menus_accent) = if menus_ok
                && !status.language_packs.is_empty()
            {
                let count = status.language_packs.len();
                let word = if count == 1 {
                    "language pack"
                } else {
                    "language packs"
                };
                (
                    Icon::Check,
                    GREEN,
                    format!("{count} {word} active in Game/mods."),
                    "Ready",
                    GREEN,
                )
            } else if menus_ok {
                (
                    Icon::Check,
                    GREEN,
                    "Unpacked mod files detected in Game/mods.".to_string(),
                    "Active",
                    GREEN,
                )
            } else if !status.language_packs.is_empty() && !status.game_mods_populated {
                (
                        Icon::Alert,
                        AMBER,
                        "Language pack downloaded, but Game/mods is empty — check the box next to English in DQXClarity's Language tab.".to_string(),
                        "Not enabled",
                        AMBER,
                    )
            } else {
                (
                        Icon::Alert,
                        AMBER,
                        "No English pack active yet — menus and UI stay in Japanese until you download and check English in DQXClarity's Language tab.".to_string(),
                        "Setup needed",
                        AMBER,
                    )
            };
            clarity = clarity
                .push(status_row(
                    if status.installed {
                        Icon::Check
                    } else {
                        Icon::Info
                    },
                    if status.installed { GREEN } else { AMBER },
                    "DQXClarity",
                    format!("Version {version} · installed in its own isolated folder"),
                    if status.installed {
                        "Installed"
                    } else {
                        "Not installed"
                    },
                    if status.installed { GREEN } else { AMBER },
                ))
                .push(subtle_divider())
                .push(status_row(
                    hook_icon,
                    hook_tint,
                    "DragonHook (version.dll)",
                    hook_detail,
                    hook_badge,
                    hook_accent,
                ))
                .push(subtle_divider())
                .push(status_row(
                    menus_icon,
                    menus_tint,
                    "English menus & UI",
                    menus_detail,
                    menus_badge,
                    menus_accent,
                ));
            if status.installed && !menus_ok {
                let menu_summary = if !status.language_packs.is_empty() && !hook_ok {
                    "One step left for English menus: click Open DQXClarity Settings → Game → Add DragonHook."
                } else {
                    "Menus still in Japanese? Click Open DQXClarity Settings to add DragonHook or enable English in the Language tab."
                };
                clarity = clarity.push(notice_with_help(
                    menu_summary,
                    AMBER,
                    HelpTopic::EnglishMenus,
                    s.expanded_help,
                ));
            }
            for pack in &status.language_packs {
                clarity = clarity.push(pack_summary(pack, s.expanded_help));
            }
            if status
                .warnings
                .iter()
                .any(|w| w.starts_with("Could not inspect "))
            {
                clarity = clarity.push(
                    row![
                        icons::icon(Icon::Alert, AMBER, 16),
                        text("A language pack could not be inspected.")
                            .size(13)
                            .color(AMBER)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
        }
        clarity = clarity
            .push(row![
                switch(
                "Auto-run (/r)",
                "Skip DQXClarity's settings window on Play in English. Saved with your profile.",
                s.profile().clarity_autorun,
                idle.then_some(Message::Autorun),
            ),
                help_icon(HelpTopic::SimultaneousLaunch, "How to set up Auto-run", s.expanded_help)
            ].spacing(8).align_y(Center));
        if s.expanded_help == Some(HelpTopic::SimultaneousLaunch) {
            clarity = clarity.push(super::inset_help(
                "On fresh installs, open DQXClarity Settings → Game → Add DragonHook once before enabling Auto-run.",
                HelpTopic::SimultaneousLaunch,
                s.expanded_help,
            ));
        }
        clarity = clarity
            .push(notice_with_help(
                "DQXClarity is optional third-party software. Sign in through the official launcher to avoid storing passwords in plaintext.",
                AMBER,
                HelpTopic::ClaritySafety,
                s.expanded_help,
            ))
            .push(
                row![
                    action(
                        "Open DQXClarity Settings",
                        s.start(Job::Launch(EnglishClarity { autorun: false })),
                        s.ready(true) && !menus_ok
                    ),
                    action(
                        "Install / Update DQXClarity",
                        s.start(Job::Clarity),
                        !s.ready(true) && s.game()
                    ),
                    action(
                        "Inspect .clpk Pack…",
                        s.allowed(Job::Inspect)
                            .then_some(Message::Browse(Picker::Pack)),
                        false
                    )
                ]
                .spacing(8)
                .wrap(),
            );
        if let Some(pack) = &s.pack {
            clarity = clarity
                .push(label("Selected pack (read only)", 14))
                .push(pack_summary(pack, s.expanded_help));
        }
        card(clarity)
    };

    let guide_card = card(
        row![
            icons::icon(Icon::Book, GOLD, 16),
            column![
                label("Japanese Button Guide", 14),
                text("Translations for Square Enix's Japanese installer, launcher, and config windows.")
                    .size(13)
                    .color(MUTED)
            ]
            .spacing(4)
            .width(Fill),
            action(
                if s.show_guide {
                    "Hide Guide"
                } else {
                    "Show Guide"
                },
                Some(Message::ToggleGuide),
                false
            )
        ]
        .spacing(12)
        .align_y(Center),
    );

    let mut body = column![].spacing(16);
    if let Some(banner) = banner_card(s) {
        body = body.push(banner);
    }
    body = body.push(card(hero)).push(clarity_card).push(guide_card);
    if s.show_guide {
        body = body.push(wizard::guide(s.guide));
    }
    body.into()
}
