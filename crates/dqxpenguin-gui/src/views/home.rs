use super::wizard;
use crate::{
    app::{Job, Message, Picker, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::{ClpkDigestStatus, ClpkInspection},
    session::LaunchMode,
};
use iced::{
    Element, Fill,
    widget::{column, row, text},
};

pub const CLARITY_WARNING: &str = "DQXClarity is optional. It may violate Square Enix’s Terms of Service and put your account at risk. DirectLogin passwords and API keys are stored in plaintext in user_settings.ini. Use SimultaneousLaunch and sign in through the official launcher.";

fn pack_summary(pack: &ClpkInspection) -> Element<'_, Message> {
    let digest = match pack.digest_status {
        ClpkDigestStatus::MatchesSelfDeclaredHeader => "Matches self-declared digest",
        ClpkDigestStatus::MismatchWithHeader { .. } => "Digest mismatch — do not use",
        ClpkDigestStatus::NoHeaderDigest => "No declared digest",
    };
    let mut info = column![
        text(format!(
            "{}  ·  CLPK v{}  ·  {} entries  ·  {digest}",
            pack.language.as_deref().unwrap_or("Unknown language"),
            pack.format_version,
            pack.entry_count
        ))
        .wrapping(text::Wrapping::WordOrGlyph)
    ]
    .spacing(6);
    if pack.has_executable_plugins {
        info = info.push(
            heading(
                "Contains executable plugins. Only use packs from sources you trust.",
                15,
            )
            .color(AMBER),
        );
    }
    panel(info, INSET, LINE).padding(12).width(Fill).into()
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    use LaunchMode::*;
    let idle = !s.busy();
    let english = s.profile().clarity_enabled;
    let readiness = |yes, no, ok| {
        if ok {
            badge(yes, GREEN)
        } else {
            badge(no, SUBTLE)
        }
    };
    let mut hero = column![
        row![
            heading(format!("Profile  ·  {}", s.name()), 18).width(Fill),
            readiness("Japanese ready", "Japanese unavailable", s.ready(false)),
            readiness("English ready", "English unavailable", s.ready(true))
        ]
        .spacing(8)
        .align_y(iced::Center),
        text(if s.scanning {
            "Checking game files…"
        } else if s.official_only.is_some() {
            "Game installed. Only the official client could be checked. Refresh Status after fixing the problem."
        } else if !s.game() {
            "Game not confirmed. Open Setup to locate your installation."
        } else if !s.ready(false) {
            "Game installed. Check the engine and Gamescope in Settings."
        } else if !english {
            "Game installed. Enable DQXClarity in Settings for English play."
        } else {
            "Game installed. Japanese play works independently of DQXClarity."
        })
        .color(MUTED),
        row![
            action(
                "Play in English (DQXClarity)",
                s.start(Job::Launch(EnglishClarity { autorun: s.autorun })),
                english
            )
            .width(Fill),
            action(
                "Play in Japanese (Official Client)",
                s.start(Job::Launch(JapaneseBase)),
                !english
            )
            .width(Fill)
        ]
        .spacing(10),
        switch(
            "Auto-run (/r)",
            "Enable SimultaneousLaunch in DQXClarity first.",
            s.autorun,
            (idle && english).then_some(Message::Autorun)
        ),
    ]
    .spacing(14);
    if s.check
        .as_ref()
        .is_some_and(|c| c.report.easy_play.is_some())
        || s.official_only
            .as_ref()
            .is_some_and(|status| status.easy_play)
    {
        hero = hero.push(
            text(
                "Easy Play saves found. Register your characters before removing this game folder.",
            )
            .color(AMBER),
        );
    }
    if s.relaunch {
        hero = hero.push(callout(text("If DQXBoot just updated itself and closed, choose Relaunch Update to finish patching."), GOLD));
    }
    let update = if s.relaunch {
        "Relaunch Update"
    } else {
        "Update Game"
    };
    let actions = row![
        action(update, s.start(Job::Launch(UpdateOnly)), false),
        action(
            "Config Tool (DQXConfig)",
            s.start(Job::Launch(ConfigUtility)),
            false
        ),
        action(
            "Install Expansion…",
            (idle && s.game() && s.ready(false)).then_some(Message::Browse(Picker::Expansion)),
            false
        ),
        action("Refresh Status", idle.then_some(Message::Scan), false),
    ]
    .spacing(8)
    .wrap();
    let hint = "Use Desktop Mode for updates and setup. Choose only trusted Square Enix expansion installers.";
    hero = hero
        .push(divider())
        .push(actions)
        .push(text(hint).size(14).color(MUTED));

    let mut clarity = column![heading("DQXClarity & language packs", 20)].spacing(12);
    if let Some(check) = &s.check {
        let status = &check.report.clarity;
        let hook = match &status.dragonhook {
            Some(h) if h.matches_v690_reference => "matches v6.9.0",
            Some(h) if h.installed => "differs from v6.9.0 — Clarity may replace it",
            Some(_) => "missing",
            None => "unavailable",
        };
        clarity = clarity.push(text(format!(
            "{}  ·  Version {}  ·  DragonHook version.dll {hook}",
            if status.installed {
                "Installed"
            } else {
                "Not installed"
            },
            status.version_update.as_deref().unwrap_or("unknown")
        )));
        for pack in &status.language_packs {
            clarity = clarity.push(pack_summary(pack));
        }
        if status
            .warnings
            .iter()
            .any(|w| w.starts_with("Could not inspect "))
        {
            clarity = clarity.push(text("A language pack could not be inspected.").color(AMBER));
        }
    }
    clarity = clarity
        .push(text(CLARITY_WARNING).size(15).color(AMBER))
        .push(
            row![
                action("Install / Update DQXClarity", s.start(Job::Clarity), false),
                action(
                    "Inspect .clpk Pack…",
                    s.allowed(Job::Inspect)
                        .then_some(Message::Browse(Picker::Pack)),
                    false
                )
            ]
            .spacing(10)
            .wrap(),
        );
    if let Some(pack) = &s.pack {
        clarity = clarity
            .push(heading("Selected pack  ·  Read only", 16))
            .push(pack_summary(pack));
    }
    let mut body = column![
        card(hero),
        card(clarity),
        action(
            if s.show_guide {
                "Hide What to Click"
            } else {
                "What to Click"
            },
            Some(Message::ToggleGuide),
            false
        )
    ]
    .spacing(16);
    if s.show_guide {
        body = body.push(wizard::guide(s.guide));
    }
    body.into()
}
