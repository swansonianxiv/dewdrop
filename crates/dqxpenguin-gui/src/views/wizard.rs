use super::notice_with_help;
use crate::{
    app::{Edition, HelpTopic, Job, Message, Picker, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::{ProviderTier, TranslationProviderInfo, all_translation_providers, provider_info},
    config::TranslationProviderKind,
    prefix::deps::DiskSpaceStatus,
};
use iced::{
    Center, Color, Element, Fill,
    widget::{column, container, row, scrollable, space, text},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Folder,
    Edition,
    Translation,
    Check,
    Install,
}

impl Step {
    const ALL: [Self; 5] = [
        Self::Folder,
        Self::Edition,
        Self::Translation,
        Self::Check,
        Self::Install,
    ];

    fn copy(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Folder => (
                "Game Folder",
                "Game Data Folder",
                "Choose a dedicated folder for Dragon Quest X and its local saves.",
            ),
            Self::Edition => (
                "Game Edition",
                "Choose your edition",
                "Start a trial or continue with game files you already have.",
            ),
            Self::Translation => (
                "Language",
                "Optional English Translation",
                "Choose how you want to read the game. You can change this later.",
            ),
            Self::Check => (
                "System Check",
                "System Pre-Flight Check",
                "Review your computer and the selected game folder before setup.",
            ),
            Self::Install => (
                "Install & Setup",
                "Install & Setup",
                "Save your choices and follow the guide as you work through the Japanese windows.",
            ),
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    fn previous(self) -> Option<Self> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }
    fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    let mut steps = column![
        brand(),
        space().height(20),
        label("Setup steps", 12).color(GOLD)
    ]
    .spacing(8);
    for step in Step::ALL {
        let current = s.step == step;
        let number = format!("{:02}", step.index() + 1);
        let chip = row![
            label(number, 13).color(if current { BLUE } else { MUTED }),
            label(step.copy().0, 15)
        ]
        .spacing(12)
        .align_y(Center);
        steps =
            steps
                .push(choice(chip, current, Message::Step(step)).on_press_maybe(
                    (s.job.is_none() && !s.picking).then_some(Message::Step(step)),
                ));
    }
    let rail = panel(
        steps
            .push(space().height(Fill))
            .push(text("Dragon Quest X Online").size(12).color(MUTED)),
        INSET,
        LINE,
    )
    .padding(20)
    .width(240)
    .height(Fill);
    let (_, title, subtitle) = s.step.copy();
    let body = match s.step {
        Step::Folder => folder(s),
        Step::Edition => edition(s),
        Step::Translation => translation(s),
        Step::Check => check(s),
        Step::Install => install(s),
    };
    let heading_row = row![
        heading(title, 28).width(Fill),
        label(format!("Step {} of 5", s.step.index() + 1), 13).color(MUTED)
    ]
    .align_y(Center);
    let content = column![
        column![heading_row, text(subtitle).color(MUTED)].spacing(8),
        scrollable(
            container(body)
                .width(Fill)
                .padding(iced::Padding::new(0.).right(16))
        )
        .id("wizard")
        .height(Fill),
        footer(s)
    ]
    .spacing(20)
    .padding([24, 28])
    .width(Fill)
    .height(Fill);
    row![rail, content].into()
}

fn footer(s: &Setup) -> Element<'_, Message> {
    let can_move = s.job.is_none() && !s.picking;
    let back = action(
        "Back",
        s.step.previous().filter(|_| can_move).map(Message::Step),
        false,
    );
    let next = match s.step.next() {
        Some(step) => action("Continue", can_move.then_some(Message::Step(step)), true),
        None => action(
            "Finish Setup",
            s.can_finish().then_some(Message::Finish),
            true,
        ),
    };
    let mut footer = column![].spacing(8);
    if let Some(e) = &s.error {
        footer = footer.push(panel(text(e).size(15), INSET, RED).padding(10).width(Fill));
    }
    let status = if let Some(job) = s.job {
        job.activity()
    } else if s.scanning {
        "Checking your system…"
    } else if s.picking {
        "Waiting for selection…"
    } else {
        s.notice.unwrap_or("")
    };
    footer
        .push(
            row![
                back,
                text(status)
                    .size(14)
                    .color(GOLD)
                    .width(Fill)
                    .align_x(Center),
                next
            ]
            .spacing(14)
            .align_y(Center),
        )
        .into()
}

fn status<'a>(
    name: &'a str,
    description: impl Into<String>,
    label: &'a str,
    accent: Color,
) -> Element<'a, Message> {
    row![
        column![
            heading(name, 16),
            text(description.into()).size(15).color(MUTED)
        ]
        .spacing(4)
        .width(Fill),
        badge(label, accent)
    ]
    .spacing(14)
    .align_y(Center)
    .into()
}

fn folder_checks(s: &Setup) -> Element<'_, Message> {
    let Some(check) = &s.check else {
        return text(if s.scanning {
            "Checking free space, game files and saves…"
        } else {
            "Re-check the folder to see its status."
        })
        .color(MUTED)
        .into();
    };
    let deps = &check.report.dependencies;
    let free = deps.available_disk_bytes.map_or_else(
        || "Free space unknown".into(),
        |bytes| format!("{:.1} GiB free", bytes as f64 / (1u64 << 30) as f64),
    );
    let (label, accent) = match deps.disk_status {
        DiskSpaceStatus::Sufficient => ("Ready", GREEN),
        DiskSpaceStatus::MinimumOnly => ("Minimum only", AMBER),
        DiskSpaceStatus::Insufficient => ("Low space", AMBER),
        DiskSpaceStatus::Unknown => ("Unknown", SUBTLE),
    };
    let disk = status(
        "Disk Space",
        format!("{free}  /  48 GiB minimum for a new install, 60 GiB recommended"),
        label,
        accent,
    );
    let game = if s.game() {
        status(
            "Existing Game Files",
            "You can use this installation.",
            "Found",
            GREEN,
        )
    } else {
        status(
            "Existing Game Files",
            "Choose a different folder or start a new trial.",
            "Not found",
            SUBTLE,
        )
    };
    let saves = if check.report.easy_play.is_some() {
        column![
            status(
                "Easy Play saves",
                "Local character save data found in this folder.",
                "Protect saves",
                AMBER,
            ),
            notice_with_help(
                "Deleting this folder can erase unregistered Easy Play characters.",
                AMBER,
                HelpTopic::EasyPlay,
                s.expanded_help,
            ),
        ]
        .spacing(8)
        .into()
    } else {
        status(
            "Easy Play saves",
            "No local save data detected in this folder.",
            "None found",
            SUBTLE,
        )
    };
    column![disk, game, saves].spacing(16).into()
}

fn folder(s: &Setup) -> Element<'_, Message> {
    let mut controls = row![
        action(
            "Browse Folder...",
            (!s.busy()).then_some(Message::Browse(Picker::Folder)),
            true
        ),
        action(
            "Use Default",
            (!s.busy()).then_some(Message::DefaultFolder),
            false
        ),
    ]
    .spacing(10);
    if !s.busy() {
        controls = controls.push(action("Re-scan Folder", Some(Message::Scan), false));
    }
    let mut body = column![card(
        column![
            heading("Selected folder", 16).color(GOLD),
            panel(
                text(s.profile().prefix_dir.display().to_string())
                    .wrapping(text::Wrapping::WordOrGlyph),
                INSET,
                LINE
            )
            .padding(13)
            .width(Fill),
            controls,
            text(
                "Pick the prefix folder, drive_c, or DRAGON QUEST X folder — DQXPenguin finds the installation automatically."
            )
            .size(15)
            .color(MUTED)
        ]
        .spacing(13)
    )]
    .spacing(16);
    if let Some(root) = &s.standalone_hint {
        body = body.push(callout(
            column![
                heading("Standalone game folder detected", 16).color(GOLD),
                text(format!(
                    "Dragon Quest X files were found at {}, outside a compatibility folder. Choose the enclosing folder that contains drive_c, or install into a managed folder.",
                    root.display()
                ))
                .size(15)
                .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(6),
            AMBER,
        ));
    }
    let detected: Vec<_> = if !s.picked_matches.is_empty() {
        s.picked_matches.iter().collect()
    } else if let Some(check) = &s.check {
        check
            .discovered
            .iter()
            .filter(|d| d.prefix_dir != s.profile().prefix_dir)
            .collect()
    } else {
        Vec::new()
    };
    if !detected.is_empty() {
        let mut list = column![heading("Detected on this computer", 16).color(GOLD)].spacing(10);
        for item in detected {
            let mut meta = row![
                text(item.prefix_dir.display().to_string())
                    .size(14)
                    .color(MUTED)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Fill),
            ]
            .spacing(8)
            .align_y(Center);
            if item.easy_play_detected {
                meta = meta.push(badge("Easy Play saves", AMBER));
            }
            list = list.push(
                panel(
                    row![
                        meta,
                        action(
                            "Use This Installation",
                            (!s.busy())
                                .then_some(Message::SelectDiscovered(item.prefix_dir.clone())),
                            !s.game()
                        )
                    ]
                    .spacing(12)
                    .align_y(Center),
                    INSET,
                    LINE,
                )
                .padding(11)
                .width(Fill),
            );
        }
        body = body.push(card(list));
    }
    body.push(card(folder_checks(s))).into()
}

fn option<'a>(
    title: &'a str,
    description: &'a str,
    selected: bool,
    message: Message,
) -> Element<'a, Message> {
    choice(
        row![
            column![heading(title, 17), text(description).size(15).color(MUTED)]
                .spacing(6)
                .width(Fill),
            badge(
                if selected { "Selected" } else { "Select" },
                if selected { BLUE } else { SUBTLE }
            )
        ]
        .align_y(Center)
        .spacing(10),
        selected,
        message,
    )
    .into()
}

fn edition(s: &Setup) -> Element<'_, Message> {
    let trial = s.edition == Edition::Trial;
    let mut body = column![
        option(
            "Free Trial (Recommended)",
            "Download the official installer from Square Enix or use your own trial ZIP.",
            trial,
            Message::Edition(Edition::Trial)
        ),
        option(
            "Existing Install / Expansion Installer",
            "Use the game in your selected folder. Expansions require the base game.",
            !trial,
            Message::Edition(Edition::Existing)
        )
    ]
    .spacing(14);
    let mut source = column![].spacing(12);
    if trial {
        if let Some(path) = &s.trial {
            source = source
                .push(text(path.display().to_string()).wrapping(text::Wrapping::WordOrGlyph))
                .push(action(
                    "Use official download",
                    Some(Message::AutomaticDownload),
                    false,
                ));
        } else {
            source = source.push(heading("Automatic download from Square Enix", 16).color(GOLD));
        }
        source = source.push(action(
            "Choose DQXInstaller_ft.zip…",
            (!s.busy()).then_some(Message::Browse(Picker::Trial)),
            false,
        ));
    } else {
        source = source.push(text(if s.scanning {
            "Checking for the base game…"
        } else if s.game() {
            "Game found. Continue to use it or choose an expansion."
        } else {
            "Return to Game Folder to locate the base game."
        }));
        if let Some(path) = &s.expansion {
            source =
                source.push(text(path.display().to_string()).wrapping(text::Wrapping::WordOrGlyph));
        }
        source = source.push(action(
            "Choose Setup.exe or DQXVerNInstaller.exe…",
            (!s.busy()).then_some(Message::Browse(Picker::Expansion)),
            false,
        ));
    }
    body = body.push(card(
        source.push(
            text("Only use installer files you trust from Square Enix.")
                .size(15)
                .color(MUTED),
        ),
    ));
    body.into()
}

fn provider_notes(provider: &TranslationProviderInfo) -> &'static str {
    if provider.kind == TranslationProviderKind::Ollama {
        "Use 127.0.0.1:11434. The web pipe times out after 6 s, so slower translations may be lost."
    } else {
        provider.notes
    }
}

fn translation(s: &Setup) -> Element<'_, Message> {
    let enabled = s.profile().clarity_enabled;
    let mut body = column![
        option(
            "Japanese Only (Official Client)",
            "Keep the original game text.",
            !enabled,
            Message::Clarity(false)
        ),
        option(
            "English Translation (DQXClarity — Optional)",
            "Use a third-party tool for English text.",
            enabled,
            Message::Clarity(true)
        )
    ]
    .spacing(12);
    if enabled {
        body = body
            .push(notice_with_help(
                "DQXClarity is an optional third-party tool. Use SimultaneousLaunch so passwords stay in the official launcher.",
                AMBER,
                HelpTopic::ClaritySafety,
                s.expanded_help,
            ))
            .push(heading("Translation provider", 18))
            .push(
                text("This saves a preference in DQXPenguin. Select the same provider in DQXClarity.")
                    .color(MUTED),
            );
        for provider in all_translation_providers() {
            let tier = match provider.tier {
                ProviderTier::PaidApi => "Paid API",
                ProviderTier::FreeApi => "Free API",
                ProviderTier::SelfHostedLocal => "Self-hosted",
                ProviderTier::Diagnostic => "Diagnostic",
            };
            let selected = s.profile().translation_provider == provider.kind;
            body = body.push(choice(
                column![
                    row![
                        heading(provider.display_name, 16).width(Fill),
                        badge(tier, if selected { BLUE } else { SUBTLE })
                    ]
                    .align_y(Center),
                    text(provider_notes(provider)).size(15).color(MUTED)
                ]
                .spacing(6),
                selected,
                Message::Provider(provider.kind),
            ));
        }
    }
    body.into()
}

fn check(s: &Setup) -> Element<'_, Message> {
    let mut body = column![].spacing(14);
    if let Some(check) = &s.check {
        let report = &check.report;
        let deps = &report.dependencies;
        let engine = if check.engine {
            status(
                "Compatibility Engine",
                "Available for this game folder.",
                "Ready",
                GREEN,
            )
        } else {
            status(
                "Compatibility Engine",
                "The selected engine is missing. Install it before running a game installer.",
                "Missing",
                AMBER,
            )
        };
        let language = if deps.ja_jp_locale {
            status(
                "Japanese Text Support",
                "Japanese language settings detected.",
                "Found",
                GREEN,
            )
        } else {
            status(
                "Japanese Text Support",
                "Some characters may display incorrectly.",
                "Check",
                AMBER,
            )
        };
        let video = if deps.gstreamer.missing.is_empty() {
            status(
                "Cutscene Video Support",
                "System video components detected.",
                "Found",
                GREEN,
            )
        } else {
            status(
                "Cutscene Video Support",
                "System support is incomplete or unknown. The engine may supply its own video support.",
                "Check",
                AMBER,
            )
        };
        let graphics = if deps.multi_gpu_detected {
            status(
                "Graphics Cards",
                "Multiple cards found. Check that the game uses the faster one.",
                "Multiple",
                AMBER,
            )
        } else if deps.gpus.is_empty() {
            status(
                "Graphics Cards",
                "Could not identify a graphics card.",
                "Unknown",
                SUBTLE,
            )
        } else {
            status("Graphics Cards", "One card detected.", "Found", GREEN)
        };
        body = body.push(card(
            column![engine, language, video, graphics, folder_checks(s)].spacing(16),
        ));
        if s.details {
            let details = format!(
                "Backend  {:?}\nSystem umu-run  {}   /   Proton builds  {}   /   System Wine  {}\nja_JP.UTF-8  {}   /   Winetricks  {}   /   Gecko  {}\nMissing GStreamer components  {}\nGraphics cards  {}",
                report.backend_kind,
                report.umu_caps.executable.is_some(),
                report.umu_caps.proton_builds.len(),
                report.wine_caps.executable.is_some(),
                deps.ja_jp_locale,
                deps.winetricks.is_some(),
                deps.wine_gecko_system,
                deps.gstreamer.missing.join(", "),
                deps.gpus.join("\n")
            );
            body = body.push(
                panel(text(details).size(15).color(MUTED), INSET, LINE)
                    .padding(14)
                    .width(Fill),
            );
        }
    }
    body.push(
        row![
            action("Re-check", (!s.busy()).then_some(Message::Scan), true),
            action(
                if s.details {
                    "Hide Technical Details"
                } else {
                    "Show Technical Details"
                },
                s.check.as_ref().map(|_| Message::Details),
                false
            )
        ]
        .spacing(10),
    )
    .into()
}

fn install(s: &Setup) -> Element<'_, Message> {
    let run = |job| s.allowed(job).then_some(Message::Start(job));
    let mut actions = row![
        action("Save Configuration", run(Job::Save), !s.saved),
        action(
            "Re-scan Folder",
            (!s.busy()).then_some(Message::Scan),
            false
        )
    ]
    .spacing(9);
    let mut hint = "Save your configuration and confirm the game files to finish.";
    match s.edition {
        Edition::Trial if !s.game() => {
            actions = actions.push(action("Install Free Trial", run(Job::Trial), s.saved));
            hint = "Keep the default installation folder in the Square Enix installer.";
        }
        Edition::Existing if !s.game() => {
            hint = "Select a folder with the base game or choose Free Trial."
        }
        Edition::Existing if s.expansion.is_some() => {
            actions = actions.push(action("Run Expansion Installer", run(Job::Expansion), true));
        }
        _ => {}
    }
    if s.profile().clarity_enabled {
        actions = actions.push(action(
            "Install DQXClarity (Isolated)",
            run(Job::Clarity),
            false,
        ));
    }
    if s.check.is_none() && !s.scanning {
        hint = "Re-scan the folder before installing.";
    }
    if let Some(check) = &s.check {
        if !check.engine && (!s.game() || s.expansion.is_some()) {
            hint = "Review the missing compatibility engine in System Check.";
        }
        if !s.game() && check.report.dependencies.disk_status == DiskSpaceStatus::Insufficient {
            hint = "Free at least 48 GiB before starting the trial installer.";
        }
    }
    if s.can_finish() && (s.expansion.is_none() || s.check.as_ref().is_some_and(|c| c.engine)) {
        hint = "Configuration saved and game files detected. You can finish setup.";
    }
    let mut summary = column![
        text(s.profile().prefix_dir.display().to_string())
            .wrapping(text::Wrapping::WordOrGlyph)
            .color(MUTED)
            .size(15),
        actions.wrap(),
        text(hint).size(15).color(GOLD)
    ]
    .spacing(10);
    let local = match s.edition {
        Edition::Trial if !s.game() => s.trial.as_ref(),
        Edition::Existing => s.expansion.as_ref(),
        _ => None,
    };
    if let Some(path) = local {
        summary = summary.push(
            text(format!("Selected installer  ·  {}", path.display()))
                .wrapping(text::Wrapping::WordOrGlyph)
                .size(15)
                .color(MUTED),
        );
    }
    if s.profile().clarity_enabled {
        let provider = provider_info(s.profile().translation_provider);
        summary = summary.push(
            text(format!(
                "DQXClarity  ·  {}  /  Optional separate install after game detection.",
                provider.display_name
            ))
            .size(15)
            .color(MUTED),
        );
    }
    column![card(summary), heading("What to Click", 22), guide(s.guide)]
        .spacing(14)
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    Installer,
    Launcher,
    Config,
}

struct Reference {
    japanese: &'static str,
    romaji: &'static str,
    meaning: &'static str,
    accent: Color,
}

const fn entry(
    japanese: &'static str,
    romaji: &'static str,
    meaning: &'static str,
    accent: Color,
) -> Reference {
    Reference {
        japanese,
        romaji,
        meaning,
        accent,
    }
}

impl Guide {
    fn entries(self) -> &'static [Reference] {
        const INSTALLER: &[Reference] = &[
            entry(
                "一括インストール",
                "Ikkatsu Insutōru",
                "Install All — CLICK THIS. Keep the default install folder.",
                GREEN,
            ),
            entry(
                "一括アンインストール",
                "Ikkatsu Aninsutōru",
                "Uninstall All — DO NOT CLICK",
                RED,
            ),
            entry(
                "インストール済",
                "Insutōru zumi",
                "Installed (blue OK)",
                BLUE,
            ),
            entry(
                "インストール中",
                "Insutōru chū",
                "Installing (hourglass)",
                GOLD,
            ),
            entry("未インストール", "Mi insutōru", "Pending", LINE),
            entry(
                "終了する",
                "Shūryō suru",
                "Close / Exit after all versions show OK.",
                LINE,
            ),
        ];
        const LAUNCHER: &[Reference] = &[
            entry(
                "バージョンアップ進行状況",
                "Bājon appu shinkō jōkyō",
                "Update Progress — expect about 30 GB and one restart as the launcher updates itself.",
                BLUE,
            ),
            entry("コンフィグ", "Konfigu", "Config Tool", LINE),
            entry("プレイ", "Purei", "Play", GREEN),
            entry("バージョンアップ", "Bājon appu", "Version Update", LINE),
            entry(
                "スクウェア・エニックス アカウントでプレイ",
                "Sukuwea Enikkusu akaunto de purei",
                "Play with Square Enix Account (Recommended)",
                GREEN,
            ),
            entry(
                "かんたんプレイ",
                "Kantan Purei",
                "Easy Play — local-only character. Deleting the game folder permanently erases unregistered characters.",
                AMBER,
            ),
        ];
        const CONFIG: &[Reference] = &[
            entry("画面設定", "Gamen settei", "Display Settings", LINE),
            entry(
                "仮想フルスクリーン",
                "Kasō furu sukurīn",
                "Virtual Fullscreen (Recommended)",
                GREEN,
            ),
            entry("サウンド設定", "Saundo settei", "Audio Settings", LINE),
            entry(
                "ゲームパッド設定",
                "Gēmu paddo settei",
                "Controller Settings",
                LINE,
            ),
            entry("決定", "Kettei", "Confirm & Save", BLUE),
            entry("キャンセル", "Kyanseru", "Cancel", LINE),
        ];
        match self {
            Self::Installer => INSTALLER,
            Self::Launcher => LAUNCHER,
            Self::Config => CONFIG,
        }
    }
}

pub(crate) fn guide(tab: Guide) -> Element<'static, Message> {
    let mut tabs = row![].spacing(8);
    for (id, label) in [
        (Guide::Installer, "1. Installer"),
        (Guide::Launcher, "2. Launcher & Patching"),
        (Guide::Config, "3. Config Tool"),
    ] {
        tabs = tabs.push(choice(
            heading(label, 15).align_x(Center).width(Fill),
            tab == id,
            Message::Guide(id),
        ));
    }
    let title = match tab {
        Guide::Installer => "インストールランチャー   /   Insutōru ranchā",
        Guide::Launcher => "DQXLauncher",
        Guide::Config => "DQXConfig",
    };
    let mut body = column![tabs, heading(title, 16).color(GOLD)].spacing(10);
    for item in tab.entries() {
        let label = panel(
            column![
                heading(item.japanese, 17).wrapping(text::Wrapping::WordOrGlyph),
                text(item.romaji).color(MUTED).size(14)
            ]
            .spacing(3),
            INSET,
            item.accent,
        )
        .width(265)
        .padding([9, 12]);
        let bg = if item.accent == RED {
            RED.scale_alpha(0.22)
        } else {
            CARD
        };
        body = body.push(
            panel(
                row![label, heading(item.meaning, 16).width(Fill)]
                    .spacing(16)
                    .align_y(Center),
                bg,
                item.accent,
            )
            .padding(10)
            .width(Fill),
        );
    }
    body.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_navigation_is_bounded_and_reversible() {
        assert_eq!(Step::Folder.previous(), None);
        assert_eq!(Step::Install.next(), None);
        for pair in Step::ALL.windows(2) {
            assert_eq!(pair[0].next(), Some(pair[1]));
            assert_eq!(pair[1].previous(), Some(pair[0]));
        }
    }

    #[test]
    fn wizard_titles_and_subtitles_are_plain_english() {
        for step in Step::ALL {
            let (label, title, subtitle) = step.copy();
            let copy = format!("{label} {title} {subtitle}").to_lowercase();
            for term in [
                "wineprefix",
                "umu-run",
                "winetricks",
                "bash",
                "proton_",
                "wine",
                "proton",
                "terminal",
            ] {
                assert!(!copy.contains(term), "{copy} contains {term}");
            }
        }
    }

    #[test]
    fn registry_includes_all_eleven_provider_choices() {
        let providers = all_translation_providers();
        assert_eq!(providers.len(), 11);
        for info in all_translation_providers() {
            assert_eq!(providers.iter().filter(|p| p.kind == info.kind).count(), 1);
            let notes = provider_notes(info);
            assert!(!notes.is_empty() && !notes.to_lowercase().contains("wine"));
            if info.kind == TranslationProviderKind::Ollama {
                assert!(notes.contains("127.0.0.1:11434") && notes.contains("6 s"));
            }
        }
    }

    #[test]
    fn references_cover_each_window_and_flag_uninstall_as_dangerous() {
        for (page, labels) in [
            (
                Guide::Installer,
                &[
                    "一括インストール",
                    "一括アンインストール",
                    "インストール済",
                    "インストール中",
                    "未インストール",
                    "終了する",
                ][..],
            ),
            (
                Guide::Launcher,
                &[
                    "バージョンアップ進行状況",
                    "コンフィグ",
                    "プレイ",
                    "バージョンアップ",
                    "スクウェア・エニックス アカウントでプレイ",
                    "かんたんプレイ",
                ],
            ),
            (
                Guide::Config,
                &[
                    "画面設定",
                    "仮想フルスクリーン",
                    "サウンド設定",
                    "ゲームパッド設定",
                    "決定",
                    "キャンセル",
                ],
            ),
        ] {
            for label in labels {
                let item = page
                    .entries()
                    .iter()
                    .find(|r| r.japanese == *label)
                    .unwrap();
                assert!(!item.romaji.is_empty() && !item.meaning.is_empty());
                if *label == "一括アンインストール" {
                    assert_eq!(item.accent, RED);
                    assert!(item.meaning.contains("DO NOT CLICK"));
                }
            }
        }
    }
}
