use super::{
    icons::{self, Icon},
    notice_with_help, wizard,
};
use crate::{
    app::{HelpTopic, Job, Message, Picker, Screen, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::{ClarityUpdateSummary, ClpkDigestStatus, ClpkInspection, ENGLISH_PACK_FILE},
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
    let (kind, tint) = if expanded == Some(topic) {
        (
            if matches!(topic, HelpTopic::LanguagePackPlugins(_)) {
                Icon::Notice
            } else {
                Icon::Info
            },
            GOLD,
        )
    } else if matches!(topic, HelpTopic::LanguagePackPlugins(_)) {
        (Icon::Notice, AMBER)
    } else {
        (Icon::Info, MUTED)
    };
    tooltip(
        button(icons::icon(kind, tint, 16))
            .padding(8)
            .style(button::text)
            .on_press(Message::ToggleHelp(topic)),
        container(text(hint).size(12).color(IVORY))
            .padding([6, 10])
            .style(|_| container::Style {
                background: Some(RAISED.into()),
                border: Border {
                    color: HOVER_LINE,
                    width: 1.,
                    radius: 6.into(),
                },
                ..Default::default()
            }),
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
        mono(format!("{} / {}", idx + 1, s.banners.len()), 12).color(SUBTLE),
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

fn pack_summary<'a>(
    pack: &'a ClpkInspection,
    installed_index: Option<usize>,
    update_available: bool,
    expanded: Option<HelpTopic>,
) -> Element<'a, Message> {
    let digest = match pack.digest_status {
        ClpkDigestStatus::MatchesSelfDeclaredHeader => "Matches the checksum supplied by the pack",
        ClpkDigestStatus::MismatchWithHeader { .. } => "Digest mismatch — do not use",
        ClpkDigestStatus::NoHeaderDigest => "No declared digest",
    };
    let mut summary = row![
        text(format!(
            "{} — CLPK v{} — {} entries — {digest}",
            pack.language.as_deref().unwrap_or("Unknown language"),
            pack.format_version,
            pack.entry_count
        ))
        .size(13)
        .color(IVORY)
        .width(Fill)
        .wrapping(text::Wrapping::WordOrGlyph)
    ]
    .align_y(Center)
    .spacing(8);
    if update_available {
        summary = summary.push(badge("Update available", GOLD));
    }
    let topic = HelpTopic::LanguagePackPlugins(installed_index);
    if pack.has_executable_plugins {
        summary = summary.push(help_icon(topic, "Contains executable plugins", expanded));
    }
    let mut info = column![summary].spacing(8);
    if pack.has_executable_plugins && expanded == Some(topic) {
        info = info.push(super::inset_help(
            "This language pack includes executable plugins. Only use trusted sources.",
            topic,
            expanded,
        ));
    }
    panel(info, INSET, LINE).padding(12).width(Fill).into()
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    use LaunchMode::*;
    let idle = !s.busy();
    let english = s.profile().clarity_enabled;
    let hook_ok = s.check.as_ref().is_some_and(|c| {
        c.report
            .clarity
            .dragonhook
            .as_ref()
            .is_some_and(|h| h.installed)
    });
    let menus_ok = hook_ok
        && s.check
            .as_ref()
            .is_some_and(|c| c.report.clarity.game_mods_populated);
    let setup_menus = english && s.ready(true) && !menus_ok;

    let (status_title, status_icon, status_tint, status_detail) = if s.scanning {
        (
            "Checking game files…",
            Icon::Refresh,
            GOLD,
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
    } else if setup_menus {
        (
            "Finish English menu setup",
            Icon::Info,
            GOLD,
            if hook_ok {
                "In DQXClarity, open Language and enable English. Then return here and choose Refresh Status."
            } else {
                "In DQXClarity, choose Game → Add DragonHook. Then return here and choose Refresh Status."
            },
        )
    } else if english && s.ready(true) {
        (
            "Ready to launch with DQXClarity",
            Icon::Check,
            GREEN,
            "Choose English for DQXClarity or Japanese for the official client",
        )
    } else if english {
        (
            "Ready to play in Japanese",
            Icon::Info,
            GOLD,
            "Install DQXClarity below for English, or launch the official Japanese client",
        )
    } else {
        (
            "Ready to play",
            Icon::Check,
            GREEN,
            "Official Japanese client verified. Enable optional English translation anytime below.",
        )
    };

    let mut meta_parts = vec![s.name().to_owned()];
    if let Some(check) = &s.check {
        if let Some(ver) = check
            .report
            .game
            .as_ref()
            .and_then(|g| g.game_version.as_deref())
        {
            meta_parts.push(format!("DQX {ver}"));
        }
        meta_parts.push(match check.report.backend_kind {
            BackendKind::UmuProton => "UMU + Proton".into(),
            BackendKind::SystemWine => "System Wine".into(),
        });
    }
    let header = row![
        container(icons::icon(status_icon, status_tint, 16))
            .width(20)
            .align_x(Center),
        heading(status_title, 16).width(Fill),
        mono(meta_parts.join(" · "), 12).color(SUBTLE),
    ]
    .spacing(8)
    .align_y(Center);

    let play_row = if !s.scanning && !s.game() {
        row![action(
            "Open Setup Wizard",
            idle.then_some(Message::Screen(Screen::Wizard)),
            true
        )]
    } else if english {
        let autorun = s.profile().clarity_autorun;
        let launch = s.start(Job::Launch(EnglishClarity { autorun }));
        let mut commands = row![].spacing(12).align_y(Center);
        if setup_menus {
            commands = commands.push(primary_play(
                "Open DQXClarity Settings",
                s.start(Job::Launch(EnglishClarity { autorun: false })),
            ));
            if autorun {
                commands = commands.push(action("Play in English", launch, false));
            }
        } else if s.ready(false) && !s.ready(true) && s.official_only.is_none() {
            commands = commands.push(action("Install DQXClarity", s.start(Job::Clarity), true));
        } else {
            commands = commands.push(primary_play("Play in English", launch));
        }
        commands.push(action(
            "Play in Japanese",
            s.start(Job::Launch(JapaneseBase)),
            false,
        ))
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
    }
    .wrap();
    let mut hero =
        column![header, text(status_detail).size(13).color(MUTED), play_row,].spacing(16);

    if easy_play && s.expanded_help == Some(HelpTopic::EasyPlay) {
        hero = hero.push(super::inset_help(
            "Local Easy Play data detected. Protect your characters before uninstalling.",
            HelpTopic::EasyPlay,
            s.expanded_help,
        ));
    }
    let updates = s.clarity_updates();
    let has_update = english
        && s.ready(true)
        && updates
            .as_ref()
            .is_some_and(ClarityUpdateSummary::has_any_update);
    let only_en = s
        .check
        .as_ref()
        .is_some_and(|c| c.report.clarity.only_english_pack_present);
    let pack_newer = english
        && menus_ok
        && s.check
            .as_ref()
            .is_some_and(|c| c.report.clarity.english_pack_newer_than_mods);
    let topic = HelpTopic::PostUpdateRecovery;
    let recovery_help = || help_icon(topic, "About post-update recovery", s.expanded_help);
    let settings = || {
        accent_action(
            "Open DQXClarity Settings",
            s.start(Job::Launch(EnglishClarity { autorun: false })),
            GOLD,
        )
    };
    let patch = s
        .game_just_updated
        .as_ref()
        .map(|(old, new)| format!("Dragon Quest X updated ({old} → {new})"));
    if let Some(u) = updates.as_ref().filter(|_| has_update) {
        let (title, detail, button) = if u.clarity_update_available {
            let (suffix, caption) = if u.english_pack_update_available {
                (" & English pack", "Update DQXClarity & Pack")
            } else {
                ("", "Update DQXClarity")
            };
            (
                format!(
                    "DQXClarity v{}{suffix} update available",
                    u.latest_clarity_version
                ),
                "Update before playing in English. Your settings will be preserved.",
                accent_action(caption, s.start(Job::Clarity), GOLD),
            )
        } else if only_en {
            (
                "English language pack update available".into(),
                "Update the pack and refresh existing English menus",
                accent_action("Update English Pack", s.start(Job::UpdateEnglishPack), GOLD),
            )
        } else {
            (
                "English language pack update available".into(),
                "Multiple language packs detected. Update them under Language in DQXClarity.",
                settings(),
            )
        };
        let mut left = column![].spacing(4).width(Fill);
        if let Some(patch) = patch {
            left = left.push(mono(patch, 12).color(GOLD));
        }
        left = left
            .push(heading(title, 15))
            .push(text(detail).size(13).color(MUTED));
        hero = hero.push(callout(
            row![left, button, recovery_help()]
                .spacing(12)
                .align_y(Center),
            GOLD,
        ));
    } else if let Some(patch) = patch {
        let detail = if s.checking_updates {
            "Checking for matching DQXClarity and English pack updates…"
        } else if english {
            "DQXClarity and the English pack are on the latest release. If menus look Japanese after a brand-new patch, click Refresh Status later once the community pack updates."
        } else {
            "Update finished and ready to play"
        };
        let mut right = row![].spacing(4).align_y(Center);
        if english {
            right = right.push(recovery_help());
        }
        right = right.push(chip("Dismiss", false, Some(Message::DismissPostUpdate)));
        hero = hero.push(callout(
            row![
                column![heading(patch, 15), text(detail).size(13).color(MUTED)]
                    .spacing(4)
                    .width(Fill),
                right
            ]
            .spacing(12)
            .align_y(Center),
            GOLD,
        ));
    }
    if pack_newer && !has_update {
        let button = if only_en {
            accent_action(
                "Refresh English Menus",
                s.start(Job::SyncEnglishMods),
                AMBER,
            )
        } else {
            accent_action(
                "Open DQXClarity Settings",
                s.start(Job::Launch(EnglishClarity { autorun: false })),
                AMBER,
            )
        };
        hero = hero.push(callout(
            row![
                heading("English pack is newer than unpacked menu files", 15).width(Fill),
                button,
                recovery_help()
            ]
            .spacing(12)
            .align_y(Center),
            AMBER,
        ));
    }
    if english
        && (has_update || s.game_just_updated.is_some() || pack_newer)
        && s.expanded_help == Some(topic)
    {
        hero = hero.push(super::inset_help(
            "Keeping English menus up to date",
            topic,
            s.expanded_help,
        ));
    }
    let relaunch = s.relaunch && !has_update && s.game_just_updated.is_none();
    if relaunch {
        hero = hero.push(notice_with_help(
            "If DQXBoot just updated itself and closed, click Relaunch Update to finish patching.",
            GOLD,
            HelpTopic::SelfUpdate,
            s.expanded_help,
        ));
    }
    let update = if relaunch {
        "Relaunch Update"
    } else {
        "Update Game"
    };
    let actions = row![
        chip(update, false, s.start(Job::Launch(UpdateOnly))),
        chip("Config Tool", false, s.start(Job::Launch(ConfigUtility))),
        chip(
            "Install Expansion…",
            false,
            (idle && s.game() && s.ready(false)).then_some(Message::Browse(Picker::Expansion))
        ),
        chip("Refresh Status", false, idle.then_some(Message::Scan)),
    ]
    .spacing(8)
    .wrap();
    hero = hero.push(subtle_divider()).push(column![
        actions,
        text("Use Config Tool for display, sound and controls. On Steam Deck, run updates in Desktop Mode.").size(13).color(MUTED),
    ].spacing(8));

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
                .push(pack_summary(pack, None, false, s.expanded_help));
        }
        card(inner)
    } else {
        let mut clarity = column![
            row![
                heading("English Translation (DQXClarity)", 16).width(Fill),
                help_icon(
                    HelpTopic::ClaritySafety,
                    "DQXClarity and password safety",
                    s.expanded_help
                ),
                if let Some(check) = &s.check {
                    if !check.report.clarity.installed {
                        badge("Install needed", AMBER)
                    } else if !menus_ok {
                        badge("Menu setup needed", AMBER)
                    } else {
                        badge("Installed", GREEN)
                    }
                } else {
                    badge("Not checked", SUBTLE)
                },
            ]
            .spacing(12)
            .align_y(Center),
        ]
        .spacing(12);
        if s.expanded_help == Some(HelpTopic::ClaritySafety) {
            clarity = clarity.push(super::inset_help(
                "Sign in through the official launcher to avoid storing passwords in plaintext.",
                HelpTopic::ClaritySafety,
                s.expanded_help,
            ));
        }
        if let Some(check) = &s.check {
            let status = &check.report.clarity;
            let version = status.version_update.as_deref().unwrap_or("unknown");
            let (hook_icon, hook_tint, hook_detail, hook_badge, hook_accent) =
                match &status.dragonhook {
                    Some(h) if h.matches_v690_reference => (
                        Icon::Check,
                        GREEN,
                        "Matches the verified v6.9.0 reference",
                        "Verified",
                        GREEN,
                    ),
                    Some(h)
                        if h.installed
                            && status
                                .version_update
                                .as_deref()
                                .is_some_and(|v| v.trim_start_matches(['v', 'V']) != "6.9.0") =>
                    {
                        (
                            Icon::Check,
                            GREEN,
                            "Installed with DQXClarity (different from v6.9.0 baseline)",
                            "Installed",
                            GREEN,
                        )
                    }
                    Some(h) if h.installed => (
                        Icon::Alert,
                        AMBER,
                        "Differs from v6.9.0 — DQXClarity may replace it on update",
                        "Custom",
                        AMBER,
                    ),
                    Some(_) => (
                        Icon::Info,
                        SUBTLE,
                        "Not found in the game folder",
                        "Not installed",
                        SUBTLE,
                    ),
                    None => (
                        Icon::Info,
                        SUBTLE,
                        "Status unavailable until DQXClarity is checked",
                        "Unavailable",
                        SUBTLE,
                    ),
                };

            let (clarity_badge, clarity_tint) =
                if updates.as_ref().is_some_and(|u| u.clarity_update_available) {
                    ("Update available", GOLD)
                } else if status.installed && updates.is_some() {
                    ("Up to date", GREEN)
                } else if status.installed {
                    ("Installed", GREEN)
                } else {
                    ("Not installed", AMBER)
                };
            let (menus_icon, menus_tint, menus_detail, menus_badge) =
                if menus_ok && status.english_pack_newer_than_mods {
                    (
                        Icon::Alert,
                        AMBER,
                        "English pack is newer than Game/mods — refresh to apply updated menus",
                        "Refresh needed",
                    )
                } else if menus_ok {
                    (
                        Icon::Check,
                        GREEN,
                        "Menu files detected. Check the selected language in DQXClarity.",
                        "Files found",
                    )
                } else if !status.installed {
                    (Icon::Info, SUBTLE, "Install DQXClarity first", "Pending")
                } else if !hook_ok {
                    (
                        Icon::Alert,
                        AMBER,
                        "DragonHook loads the menu translations when the game starts",
                        "Setup needed",
                    )
                } else {
                    (
                        Icon::Alert,
                        AMBER,
                        "No unpacked menu files detected",
                        "Setup needed",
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
                    if status.installed {
                        format!("Version {version}")
                    } else {
                        "Adds English menus and dialogue translation.".into()
                    },
                    clarity_badge,
                    clarity_tint,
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
                    menus_tint,
                ));
            if status.installed && !menus_ok {
                let menu_summary = if !hook_ok {
                    "Open DQXClarity Settings → Game → Add DragonHook."
                } else {
                    "Open DQXClarity Settings → Language. Download English if needed, then check its box."
                };
                clarity = clarity.push(notice_with_help(
                    menu_summary,
                    AMBER,
                    HelpTopic::EnglishMenus,
                    s.expanded_help,
                ));
            }
            for (index, pack) in status.language_packs.iter().enumerate() {
                clarity = clarity.push(pack_summary(
                    pack,
                    Some(index),
                    pack.path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case(ENGLISH_PACK_FILE))
                        && updates
                            .as_ref()
                            .is_some_and(|u| u.english_pack_update_available),
                    s.expanded_help,
                ));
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
        clarity = clarity.push(
            row![
                switch(
                    "Skip DQXClarity settings on launch",
                    "Play in English goes straight to the official launcher after setup.",
                    s.profile().clarity_autorun,
                    idle.then_some(Message::Autorun),
                ),
                help_icon(
                    HelpTopic::SimultaneousLaunch,
                    "How to set up automatic launch",
                    s.expanded_help
                )
            ]
            .spacing(8)
            .align_y(Center),
        );
        if s.expanded_help == Some(HelpTopic::SimultaneousLaunch) {
            clarity = clarity.push(super::inset_help(
                "On fresh installs, open DQXClarity Settings → Game → Add DragonHook once before skipping settings.",
                HelpTopic::SimultaneousLaunch,
                s.expanded_help,
            ));
        }
        clarity = clarity.push(
            row![
                action(
                    "Open DQXClarity Settings",
                    s.start(Job::Launch(EnglishClarity { autorun: false })),
                    false
                ),
                action("Install / Update DQXClarity", s.start(Job::Clarity), false),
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
                .push(pack_summary(pack, None, false, s.expanded_help));
        }
        card(clarity)
    };

    let guide_card = card(
        row![
            icons::icon(Icon::Book, GOLD, 16),
            column![
                label("Japanese Button Guide", 14),
                text("Translations for Square Enix's Japanese installer, launcher, and config windows")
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
