use super::{
    expanded_help_panel, help_icon,
    icons::{self, Icon},
    with_help, wizard,
};
use crate::app::{HelpTopic, Job, Message, Picker, Screen, Setup};
use dewdrop_core::{
    clarity::{ClarityUpdateSummary, ClpkDigestStatus, ClpkInspection, ENGLISH_PACK_FILE},
    config::BackendKind,
    session::LaunchMode,
};
use iced::{
    Border, Center, Color, ContentFit, Element, Fill,
    widget::{Column, button, column, container, image, row, space, text},
};

fn banner_card(s: &Setup) -> Option<Element<'_, Message>> {
    let t = s.style();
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
    .style(move |_, status| {
        use button::Status::*;
        let line = match status {
            Hovered | Pressed => t.hover_line,
            Active | Disabled => t.line,
        };
        button::Style {
            background: Some(t.inset.into()),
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
    let mut dots = row![].spacing(5).align_y(Center);
    if can_cycle {
        for i in 0..s.banners.len() {
            let active = i == idx;
            let dot_color = if active {
                t.gold
            } else {
                t.subtle.scale_alpha(0.45)
            };
            dots = dots.push(
                container(space())
                    .width(if active { 14 } else { 6 })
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
    }
    let controls = row![
        t.chip("‹", false, can_cycle.then_some(Message::BannerPrev)),
        t.chip("›", false, can_cycle.then_some(Message::BannerNext)),
        dots,
        t.body(caption, 13)
            .color(t.muted)
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Fill),
        button(
            row![
                t.label("Open", 13),
                icons::icon(Icon::ExternalLink, t.muted, 13),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([8, 12])
        .on_press(Message::BannerOpen)
        .style(move |_, status| t.action_style(status, false)),
        t.chip("Hide", false, (!s.busy()).then_some(Message::ToggleBanners)),
    ]
    .spacing(8)
    .align_y(Center);
    Some(t.card(column![banner_btn, controls].spacing(12)).into())
}

fn pack_summary<'a>(
    s: &Setup,
    pack: &'a ClpkInspection,
    installed_index: Option<usize>,
    update_available: bool,
) -> Element<'a, Message> {
    let t = s.style();
    let (digest_icon, digest_tint, digest_text) = match pack.digest_status {
        ClpkDigestStatus::MatchesSelfDeclaredHeader => (
            Icon::Check,
            t.green,
            "Matches the checksum supplied by the pack",
        ),
        ClpkDigestStatus::MismatchWithHeader { .. } => {
            (Icon::Alert, t.red, "Digest mismatch — do not use")
        }
        ClpkDigestStatus::NoHeaderDigest => (Icon::Info, t.subtle, "No declared digest"),
    };
    let lang = pack.language.as_deref().unwrap_or("Unknown language");
    let mut header = row![
        t.label(format!("{lang} language pack"), 13).color(t.ivory),
        t.mono(
            format!(
                "CLPK v{} · {} entries",
                pack.format_version, pack.entry_count
            ),
            12,
        )
        .color(t.subtle)
        .width(Fill),
    ]
    .align_y(Center)
    .spacing(8);
    if update_available {
        header = header.push(t.badge("Update available", t.gold));
    }
    if pack.has_executable_plugins {
        header = header.push(help_icon(
            t,
            HelpTopic::LanguagePackPlugins(installed_index),
            s.expanded_help,
        ));
    }
    let digest_row = row![
        icons::icon(digest_icon, digest_tint, 14),
        t.body(digest_text, 12)
            .color(
                if matches!(
                    pack.digest_status,
                    ClpkDigestStatus::MismatchWithHeader { .. }
                ) {
                    t.red
                } else {
                    t.muted
                }
            )
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Center);
    let mut inner = column![header, digest_row].spacing(6);
    if pack.has_executable_plugins {
        inner = inner.extend(expanded_help_panel(
            t,
            HelpTopic::LanguagePackPlugins(installed_index),
            s.expanded_help,
        ));
    }
    t.panel(inner, t.inset, t.line)
        .padding([10, 12])
        .width(Fill)
        .into()
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let mut body = column![].spacing(16);
    if let Some(banner) = banner_card(s) {
        body = body.push(banner);
    }
    body = body
        .push(hero_card(s))
        .push(clarity_card(s))
        .push(guide_card(s));
    if s.show_guide {
        body = body.push(wizard::guide(t, s.guide));
    }
    body.into()
}

fn menu_readiness(s: &Setup) -> (bool, bool) {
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
    (hook_ok, menus_ok)
}

fn hero_card(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    use LaunchMode::*;
    let idle = !s.busy();
    let english = s.profile().clarity_enabled;
    let (hook_ok, menus_ok) = menu_readiness(s);
    let setup_menus = english && s.ready(true) && !menus_ok;

    let (status_title, status_icon, status_tint, status_detail) = if s.scanning {
        (
            "Checking game files…",
            Icon::Refresh,
            t.gold,
            "Verifying your game folder and compatibility engine.",
        )
    } else if s.official_only.is_some() {
        (
            "Official client ready",
            Icon::Alert,
            t.amber,
            "Only the official Japanese client could be verified. Refresh Status after fixing the error above.",
        )
    } else if !s.game() {
        (
            "Game not located",
            Icon::Alert,
            t.amber,
            "Open the Setup Wizard to locate an existing installation or install the free trial.",
        )
    } else if !s.ready(false) {
        (
            "Engine setup needed",
            Icon::Alert,
            t.amber,
            "Check your compatibility engine and Gamescope setting in Settings.",
        )
    } else if setup_menus {
        (
            "Finish English menu setup",
            Icon::Info,
            t.gold,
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
            t.green,
            "Choose English for DQXClarity or Japanese for the official client.",
        )
    } else if english {
        (
            "Ready to play in Japanese",
            Icon::Info,
            t.gold,
            "Install DQXClarity below for English, or launch the official Japanese client.",
        )
    } else {
        (
            "Ready to play",
            Icon::Check,
            t.green,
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
        t.heading(status_title, 16).width(Fill),
        t.mono(meta_parts.join(" · "), 12).color(t.subtle),
    ]
    .spacing(8)
    .align_y(Center);

    let play_row = if !s.scanning && !s.game() && s.official_only.is_none() {
        row![t.action(
            "Open Setup Wizard",
            idle.then_some(Message::Screen(Screen::Wizard)),
            true
        )]
    } else if english {
        let autorun = s.profile().clarity_autorun;
        let launch = s.start(Job::Launch(EnglishClarity { autorun }));
        let mut commands = row![].spacing(12).align_y(Center);
        if setup_menus {
            commands = commands.push(t.primary_play(
                "Open DQXClarity Settings",
                s.start(Job::Launch(EnglishClarity { autorun: false })),
            ));
            if autorun {
                commands = commands.push(t.action("Play in English", launch, false));
            }
        } else if s.ready(false) && !s.ready(true) && s.official_only.is_none() {
            commands = commands.push(t.action("Install DQXClarity", s.start(Job::Clarity), true));
        } else {
            commands = commands.push(t.primary_play("Play in English", launch));
        }
        commands.push(t.action(
            "Play in Japanese",
            s.start(Job::Launch(JapaneseBase)),
            false,
        ))
    } else {
        row![t.primary_play("Play Dragon Quest X", s.start(Job::Launch(JapaneseBase)),)]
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
        let expanded = s.expanded_help == Some(HelpTopic::EasyPlay);
        let easy_play_pill = button(
            row![
                icons::icon(Icon::Notice, if expanded { t.gold } else { t.amber }, 14),
                t.label("Easy Play saves", 12)
                    .color(if expanded { t.gold } else { t.amber }),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([7, 11])
        .on_press(Message::ToggleHelp(HelpTopic::EasyPlay))
        .style(move |_, status| {
            use button::Status::*;
            let accent = if expanded { t.gold } else { t.amber };
            let (bg, line) = match status {
                Hovered => (accent.scale_alpha(0.18), accent.scale_alpha(0.65)),
                Pressed => (accent.scale_alpha(0.24), accent.scale_alpha(0.75)),
                Active | Disabled => (
                    accent.scale_alpha(if expanded { 0.16 } else { 0.09 }),
                    accent.scale_alpha(if expanded { 0.55 } else { 0.35 }),
                ),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: accent,
                border: Border {
                    color: line,
                    width: 1.,
                    radius: 6.into(),
                },
                ..Default::default()
            }
        });
        play_row.push(easy_play_pill)
    } else {
        play_row
    }
    .wrap();
    let mut hero = column![header, t.body(status_detail, 13).color(t.muted), play_row,].spacing(16);

    if easy_play {
        hero = hero.extend(expanded_help_panel(t, HelpTopic::EasyPlay, s.expanded_help));
    }
    let (mut hero, relaunch) = update_callouts(s, hero, menus_ok);
    let update = t.chip(
        if relaunch {
            "Relaunch Update"
        } else {
            "Update Game"
        },
        false,
        s.start(Job::Launch(UpdateOnly)),
    );
    let mut update_row = row![update].align_y(Center);
    if relaunch {
        update_row = update_row.push(help_icon(t, HelpTopic::SelfUpdate, s.expanded_help));
    }
    let actions = row![
        update_row,
        t.chip("Config Tool", false, s.start(Job::Launch(ConfigUtility))),
        t.chip(
            "Install Expansion…",
            false,
            (idle && s.game() && s.ready(false)).then_some(Message::Browse(Picker::Expansion))
        ),
        t.chip("Refresh Status", false, idle.then_some(Message::Scan)),
    ]
    .spacing(8)
    .wrap();
    let mut tools = column![actions].spacing(8);
    if relaunch {
        tools = tools
            .push(t.body("If DQXBoot closed after updating itself, click Relaunch Update to finish patching.", 13).color(t.gold))
            .extend(expanded_help_panel(t, HelpTopic::SelfUpdate, s.expanded_help));
    }
    hero = hero.push(t.subtle_divider()).push(tools.push(
        t.body("Use Config Tool for display, sound and controls. On Steam Deck, run updates in Desktop Mode.", 13).color(t.muted),
    ));
    t.card(hero).into()
}

fn update_callouts<'a>(
    s: &'a Setup,
    mut hero: Column<'a, Message>,
    menus_ok: bool,
) -> (Column<'a, Message>, bool) {
    use LaunchMode::EnglishClarity;
    let t = s.style();
    let english = s.profile().clarity_enabled;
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
    let recovery_help = || help_icon(t, topic, s.expanded_help);
    let settings = || {
        t.accent_action(
            "Open DQXClarity Settings",
            s.start(Job::Launch(EnglishClarity { autorun: false })),
            t.gold,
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
                t.accent_action(caption, s.start(Job::Clarity), t.gold),
            )
        } else if only_en {
            (
                "English language pack update available".into(),
                "Update the pack and refresh existing English menus",
                t.accent_action(
                    "Update English Pack",
                    s.start(Job::UpdateEnglishPack),
                    t.gold,
                ),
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
            left = left.push(t.mono(patch, 12).color(t.gold));
        }
        left = left
            .push(t.heading(title, 15))
            .push(t.body(detail, 13).color(t.muted));
        hero = hero.push(
            t.callout(
                row![left, button, recovery_help()]
                    .spacing(12)
                    .align_y(Center),
                t.gold,
            ),
        );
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
        right = right.push(t.chip("Dismiss", false, Some(Message::DismissPostUpdate)));
        hero = hero.push(
            t.callout(
                row![
                    column![t.heading(patch, 15), t.body(detail, 13).color(t.muted)]
                        .spacing(4)
                        .width(Fill),
                    right
                ]
                .spacing(12)
                .align_y(Center),
                t.gold,
            ),
        );
    }
    if pack_newer && !has_update {
        let button = if only_en {
            t.accent_action(
                "Refresh English Menus",
                s.start(Job::SyncEnglishMods),
                t.amber,
            )
        } else {
            t.accent_action(
                "Open DQXClarity Settings",
                s.start(Job::Launch(EnglishClarity { autorun: false })),
                t.amber,
            )
        };
        hero = hero.push(
            t.callout(
                row![
                    t.heading("English pack is newer than unpacked menu files", 15)
                        .width(Fill),
                    button,
                    recovery_help()
                ]
                .spacing(12)
                .align_y(Center),
                t.amber,
            ),
        );
    }
    if english && (has_update || s.game_just_updated.is_some() || pack_newer) {
        hero = hero.extend(expanded_help_panel(t, topic, s.expanded_help));
    }
    let relaunch = s.relaunch && !has_update && s.game_just_updated.is_none();
    (hero, relaunch)
}

fn clarity_card(s: &Setup) -> Element<'_, Message> {
    use LaunchMode::EnglishClarity;
    let t = s.style();
    let idle = !s.busy();
    let (hook_ok, menus_ok) = menu_readiness(s);
    let updates = s.clarity_updates();
    let clarity_card = if !s.profile().clarity_enabled {
        let mut inner = column![
            row![
                t.heading("English Translation (Optional)", 16).width(Fill),
                t.badge("Off", t.subtle),
            ]
            .spacing(12)
            .align_y(Center),
            t.body(
                "Play with community English translation via DQXClarity without changing your official Japanese setup.",
                13,
            )
            .color(t.muted),
            row![
                t.action(
                    "Enable in Settings",
                    idle.then_some(Message::Screen(Screen::Settings)),
                    false,
                ),
                t.action(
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
                .push(t.label("Selected pack (read only)", 14))
                .push(pack_summary(s, pack, None, false));
        }
        t.card(inner)
    } else {
        let mut clarity = column![
            row![
                row![
                    t.heading("English Translation (DQXClarity)", 16),
                    help_icon(t, HelpTopic::ClaritySafety, s.expanded_help),
                ]
                .spacing(6)
                .align_y(Center)
                .width(Fill),
                if let Some(check) = &s.check {
                    if !check.report.clarity.installed {
                        t.badge("Install needed", t.amber)
                    } else if !menus_ok {
                        t.badge("Menu setup needed", t.amber)
                    } else {
                        t.badge("Installed", t.green)
                    }
                } else {
                    t.badge("Not checked", t.subtle)
                },
            ]
            .spacing(12)
            .align_y(Center),
        ]
        .spacing(12);
        clarity = clarity.extend(expanded_help_panel(
            t,
            HelpTopic::ClaritySafety,
            s.expanded_help,
        ));
        if let Some(check) = &s.check {
            let status = &check.report.clarity;
            let version = status.version_update.as_deref().unwrap_or("unknown");
            let (hook_icon, hook_tint, hook_detail, hook_badge, hook_accent) =
                match &status.dragonhook {
                    Some(h) if h.matches_v690_reference => (
                        Icon::Check,
                        t.green,
                        "Matches the verified v6.9.0 reference",
                        "Verified",
                        t.green,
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
                            t.green,
                            "Installed with DQXClarity (different from v6.9.0 baseline)",
                            "Installed",
                            t.green,
                        )
                    }
                    Some(h) if h.installed => (
                        Icon::Alert,
                        t.amber,
                        "Differs from v6.9.0 — DQXClarity may replace it on update",
                        "Custom",
                        t.amber,
                    ),
                    Some(_) => (
                        Icon::Info,
                        t.subtle,
                        "Not found in the game folder",
                        "Not installed",
                        t.subtle,
                    ),
                    None => (
                        Icon::Info,
                        t.subtle,
                        "Status unavailable until DQXClarity is checked",
                        "Unavailable",
                        t.subtle,
                    ),
                };

            let (clarity_badge, clarity_tint) =
                if updates.as_ref().is_some_and(|u| u.clarity_update_available) {
                    ("Update available", t.gold)
                } else if status.installed && updates.is_some() {
                    ("Up to date", t.green)
                } else if status.installed {
                    ("Installed", t.green)
                } else {
                    ("Not installed", t.amber)
                };
            let (menus_icon, menus_tint, menus_detail, menus_badge) = if menus_ok
                && status.english_pack_newer_than_mods
            {
                (
                    Icon::Alert,
                    t.amber,
                    "English pack is newer than Game/mods — refresh to apply updated menus",
                    "Refresh needed",
                )
            } else if menus_ok {
                (
                    Icon::Check,
                    t.green,
                    "Menu files detected. Check the selected language in DQXClarity.",
                    "Files found",
                )
            } else if !status.installed {
                (Icon::Info, t.subtle, "Install DQXClarity first", "Pending")
            } else if !hook_ok {
                (
                    Icon::Alert,
                    t.amber,
                    "Open DQXClarity Settings → Game → Add DragonHook.",
                    "Setup needed",
                )
            } else {
                (
                    Icon::Alert,
                    t.amber,
                    "Open DQXClarity Settings → Language. Download English if needed, then check its box.",
                    "Setup needed",
                )
            };
            clarity = clarity
                .push(t.status_row(
                    if status.installed {
                        Icon::Check
                    } else {
                        Icon::Info
                    },
                    if status.installed { t.green } else { t.amber },
                    "DQXClarity",
                    if status.installed {
                        format!("Version {version}")
                    } else {
                        "Adds English menus and dialogue translation.".into()
                    },
                    clarity_badge,
                    clarity_tint,
                ))
                .push(t.subtle_divider())
                .push(t.status_row(
                    hook_icon,
                    hook_tint,
                    "DragonHook (version.dll)",
                    hook_detail,
                    hook_badge,
                    hook_accent,
                ))
                .push(t.subtle_divider());
            let menus = t.status_row(
                menus_icon,
                menus_tint,
                "English menus & UI",
                menus_detail,
                menus_badge,
                menus_tint,
            );
            clarity = clarity.push(if status.installed && !menus_ok {
                with_help(s, HelpTopic::EnglishMenus, menus)
            } else {
                menus
            });
            for (index, pack) in status.language_packs.iter().enumerate() {
                clarity = clarity.push(pack_summary(
                    s,
                    pack,
                    Some(index),
                    pack.path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case(ENGLISH_PACK_FILE))
                        && updates
                            .as_ref()
                            .is_some_and(|u| u.english_pack_update_available),
                ));
            }
            if status
                .warnings
                .iter()
                .any(|w| w.starts_with("Could not inspect "))
            {
                clarity = clarity.push(
                    row![
                        icons::icon(Icon::Alert, t.amber, 16),
                        t.body("A language pack could not be inspected.", 13)
                            .color(t.amber)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
        }
        clarity = clarity
            .push(t.switch_with_help(
                "Skip DQXClarity settings on launch",
                "Play in English goes straight to the official launcher after setup.",
                s.profile().clarity_autorun,
                idle.then_some(Message::Autorun),
                help_icon(t, HelpTopic::SimultaneousLaunch, s.expanded_help),
            ))
            .extend(expanded_help_panel(
                t,
                HelpTopic::SimultaneousLaunch,
                s.expanded_help,
            ));
        clarity = clarity.push(
            row![
                t.action(
                    "Open DQXClarity Settings",
                    s.start(Job::Launch(EnglishClarity { autorun: false })),
                    false
                ),
                t.action("Install / Update DQXClarity", s.start(Job::Clarity), false),
                t.action(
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
                .push(t.label("Selected pack (read only)", 14))
                .push(pack_summary(s, pack, None, false));
        }
        t.card(clarity)
    };
    clarity_card.into()
}

fn guide_card(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    t.card(
        row![
            icons::icon(Icon::Book, t.gold, 16),
            column![
                t.label("Japanese Button Guide", 14),
                t.body("Translations for Square Enix's Japanese installer, launcher, and config windows.", 13)
                    .color(t.muted)
            ]
            .spacing(4)
            .width(Fill),
            t.action(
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
    ).into()
}
