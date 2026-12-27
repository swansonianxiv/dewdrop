use super::{
    icons::{self, Icon},
    sidebar_button, with_help,
};
use crate::{
    app::{Edition, HelpTopic, Job, Message, Picker, ProviderFilter, Screen, Setup},
    theme::UiStyle,
};
use dewdrop_core::{
    clarity::{ProviderTier, TranslationProviderInfo, all_translation_providers, provider_info},
    config::{TranslationProviderKind, UiHeadingStyle},
    prefix::deps::DiskSpaceStatus,
};
use iced::{
    Border, Center, Color, Element, Fill,
    widget::{button, column, container, row, scrollable, space, text},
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
                "System Check",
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

fn step_nav<'a>(
    t: UiStyle,
    step: Step,
    current: Step,
    can_move: bool,
) -> iced::widget::Button<'a, Message> {
    let is_current = step == current;
    let is_done = step.index() < current.index();
    let indicator: Element<'a, Message> = if is_done {
        icons::icon(Icon::Check, t.green, 16)
    } else {
        t.mono(format!("{:02}", step.index() + 1), 12)
            .color(if is_current { t.gold } else { t.subtle })
            .into()
    };
    let active_bar = container(space())
        .width(3)
        .height(16)
        .style(move |_| container::Style {
            background: is_current.then_some(t.gold.into()),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.,
                radius: 2.into(),
            },
            ..Default::default()
        });
    button(
        row![
            active_bar,
            container(indicator).width(20).align_x(Center),
            t.label(step.copy().0, 14)
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([8, 10])
    .width(Fill)
    .on_press_maybe(can_move.then_some(Message::Step(step)))
    .style(move |_, status| {
        use button::Status::*;
        let (bg, fg, border_color) = match (status, is_current) {
            (Pressed, true) => (
                Some(t.gold.scale_alpha(0.20).into()),
                t.gold,
                t.gold.scale_alpha(0.68),
            ),
            (Hovered, true) => (
                Some(t.gold.scale_alpha(0.18).into()),
                t.gold,
                t.gold.scale_alpha(0.65),
            ),
            (_, true) => (
                Some(t.gold.scale_alpha(0.14).into()),
                t.gold,
                t.gold.scale_alpha(0.55),
            ),
            (Pressed, false) => (Some(t.press_bg.into()), t.ivory, t.line),
            (Hovered, false) => (Some(t.hover_bg.into()), t.ivory, Color::TRANSPARENT),
            (Disabled, false) => (None, t.subtle, Color::TRANSPARENT),
            (Active, false) => (None, t.muted, Color::TRANSPARENT),
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: Border {
                color: border_color,
                width: 1.,
                radius: 6.into(),
            },
            ..Default::default()
        }
    })
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let can_move = s.job.is_none() && !s.picking;
    let mut steps = column![
        t.brand(),
        space().height(20),
        t.label("Setup steps", 12).color(t.subtle)
    ]
    .spacing(4);
    for step in Step::ALL {
        steps = steps.push(step_nav(t, step, s.step, can_move));
    }
    let mut rail_col = steps.push(space().height(Fill));
    if s.can_return_home() {
        rail_col = rail_col
            .push(t.subtle_divider())
            .push(space().height(8))
            .push(sidebar_button(
                t,
                Icon::ArrowLeft,
                "Back to Launcher",
                Some(Message::Screen(Screen::Home)),
            ))
            .push(space().height(8));
    }
    rail_col = rail_col.push(t.body("Dragon Quest X Online", 12).color(t.subtle));
    let rail = t.sidebar(rail_col);

    let (_, title, subtitle) = s.step.copy();
    let body = match s.step {
        Step::Folder => folder(s),
        Step::Edition => edition(s),
        Step::Translation => translation(s),
        Step::Check => check(s),
        Step::Install => install(s),
    };
    let heading_row = row![
        t.heading(title, 24).width(Fill),
        t.badge(format!("Step {} of 5", s.step.index() + 1), t.subtle)
    ]
    .spacing(12)
    .align_y(Center);
    let content = column![
        column![heading_row, t.body(subtitle, 14).color(t.muted)].spacing(8),
        scrollable(
            container(container(body).width(Fill).max_width(1040))
                .width(Fill)
                .padding(iced::Padding::new(0.).right(14).bottom(12))
        )
        .id("wizard")
        .height(Fill)
        .direction(UiStyle::scrollbar())
        .style(move |_, status| t.scroll_style(status)),
        footer(s)
    ]
    .spacing(14)
    .padding([20, 28])
    .width(Fill)
    .height(Fill);
    row![rail, content].into()
}

fn footer(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let can_move = s.job.is_none() && !s.picking;
    let back = t.action(
        "Back",
        s.step.previous().filter(|_| can_move).map(Message::Step),
        false,
    );
    let next = match s.step.next() {
        Some(step) => t.action("Continue", can_move.then_some(Message::Step(step)), true),
        None => t.action(
            "Finish Setup",
            s.can_finish().then_some(Message::Finish),
            true,
        ),
    };
    let mut footer = column![t.subtle_divider()].spacing(12);
    if let Some(e) = &s.error {
        footer = footer.push(
            t.callout(
                row![
                    icons::icon(Icon::Alert, t.red, 16),
                    t.body(e, 13).color(t.ivory).width(Fill)
                ]
                .spacing(12)
                .align_y(Center),
                t.red,
            ),
        );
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
                t.body(status, 13).color(t.gold).width(Fill).align_x(Center),
                next
            ]
            .spacing(12)
            .align_y(Center),
        )
        .into()
}

fn folder_checks(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let Some(check) = &s.check else {
        return t
            .body(
                if s.scanning {
                    "Checking free space, game files and saves…"
                } else {
                    "Re-check the folder to see its status."
                },
                13,
            )
            .color(t.muted)
            .into();
    };
    let deps = &check.report.dependencies;
    let free = deps.available_disk_bytes.map_or_else(
        || "Free space unknown".into(),
        |bytes| format!("{:.1} GiB free", bytes as f64 / (1u64 << 30) as f64),
    );
    let (disk_icon, disk_label, disk_accent) = match deps.disk_status {
        DiskSpaceStatus::Sufficient => (Icon::Check, "Ready", t.green),
        DiskSpaceStatus::MinimumOnly => (Icon::Alert, "Minimum only", t.amber),
        DiskSpaceStatus::Insufficient => (Icon::Alert, "Low space", t.amber),
        DiskSpaceStatus::Unknown => (Icon::Info, "Unknown", t.subtle),
    };
    let disk = t.status_row(
        disk_icon,
        disk_accent,
        "Disk Space",
        format!("{free} · 48 GiB minimum for a new install, 60 GiB recommended"),
        disk_label,
        disk_accent,
    );
    let game = if s.game() {
        t.status_row(
            Icon::Check,
            t.green,
            "Game files in this folder",
            "You can use this installation.",
            "Found",
            t.green,
        )
    } else {
        t.status_row(
            Icon::Folder,
            t.subtle,
            "Game files in this folder",
            "For a new trial, you can keep this folder.",
            "Not found",
            t.subtle,
        )
    };
    let saves: Element<'_, Message> = if check.report.easy_play.is_some() {
        with_help(
            s,
            HelpTopic::EasyPlay,
            t.status_row(
                Icon::Alert,
                t.amber,
                "Easy Play saves",
                "Local saves found. Deleting this folder can erase unregistered Easy Play characters.",
                "Protect saves",
                t.amber,
            ),
        )
    } else {
        t.status_row(
            Icon::Info,
            t.subtle,
            "Easy Play saves",
            "No local save data detected in this folder.",
            "None found",
            t.subtle,
        )
    };
    column![disk, t.subtle_divider(), game, t.subtle_divider(), saves]
        .spacing(12)
        .into()
}

fn folder(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let detected: Vec<_> = if !s.picked_matches.is_empty() {
        s.picked_matches.iter().collect()
    } else if let Some(check) = &s.check {
        check
            .discovered
            .iter()
            .flatten()
            .filter(|d| d.prefix_dir != s.profile().prefix_dir)
            .collect()
    } else {
        Vec::new()
    };
    let promote_detected = !s.game() && !detected.is_empty();

    let mut controls = row![
        t.action(
            "Browse Folder…",
            (!s.busy()).then_some(Message::Browse(Picker::Folder)),
            !promote_detected
        ),
        t.action(
            "Use Default",
            (!s.busy()).then_some(Message::DefaultFolder),
            false
        ),
    ]
    .spacing(8);
    if !s.busy() {
        controls = controls.push(t.action("Check Folder", Some(Message::Scan), false));
    }

    let selected_card = t.card(
        column![
            t.heading("Selected folder", 16),
            t.panel(
                t.mono(s.profile().prefix_dir.display().to_string(), 13)
                    .wrapping(text::Wrapping::WordOrGlyph),
                t.inset,
                t.line
            )
            .padding(12)
            .width(Fill),
            controls.wrap(),
            t.body(
                "For an existing game, choose DRAGON QUEST X, drive_c, or the folder containing drive_c.",
                13,
            )
            .color(t.muted)
        ]
        .spacing(12),
    );

    let detected_card = (!detected.is_empty()).then(|| {
        let mut list = column![
            t.heading("Games found on this computer", 16),
            t.body(
                "Choose a game to select its folder and check for saves.",
                13
            )
            .color(t.muted)
        ]
        .spacing(8);
        for item in detected {
            let mut meta = row![
                icons::icon(Icon::Folder, t.gold, 16),
                t.mono(item.prefix_dir.display().to_string(), 13)
                    .color(t.ivory)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Fill),
            ]
            .spacing(12)
            .align_y(Center);
            if item.easy_play_detected {
                meta = meta.push(t.badge("Easy Play saves", t.amber));
            }
            list = list.push(
                t.panel(
                    row![
                        meta,
                        t.action(
                            "Use This Game",
                            (!s.busy())
                                .then_some(Message::SelectDiscovered(item.prefix_dir.clone())),
                            !s.game()
                        )
                    ]
                    .spacing(12)
                    .align_y(Center),
                    t.inset,
                    t.line,
                )
                .padding(12)
                .width(Fill),
            );
        }
        t.card(list)
    });

    let mut body = column![].spacing(16);
    if !s.game()
        && let Some(card_el) = detected_card
    {
        body = body.push(card_el).push(selected_card);
    } else {
        body = body.push(selected_card);
        if let Some(card_el) = detected_card {
            body = body.push(card_el);
        }
    }

    if let Some(root) = &s.standalone_hint {
        body = body.push(t.callout(
            column![
                row![
                    icons::icon(Icon::Alert, t.amber, 16),
                    t.heading("Standalone game folder detected", 16)
                ]
                .spacing(8)
                .align_y(Center),
                t.body(
                    format!(
                        "Dragon Quest X files were found at {}, outside a compatibility folder. Choose the enclosing folder that contains drive_c, or install into a managed folder.",
                        root.display()
                    ),
                    13,
                )
                .color(t.muted)
                .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(8),
            t.amber,
        ));
    }

    body.push(
        t.card(column![t.heading("Selected folder checks", 16), folder_checks(s)].spacing(12)),
    )
    .into()
}

fn option<'a>(
    t: UiStyle,
    title: &'a str,
    description: &'a str,
    selected: bool,
    message: Message,
) -> Element<'a, Message> {
    t.choice(
        row![
            t.radio_dot(selected),
            column![t.label(title, 14), t.body(description, 13).color(t.muted)]
                .spacing(4)
                .width(Fill),
            selected.then(|| t.badge("Selected", t.gold))
        ]
        .align_y(Center)
        .spacing(12),
        selected,
        message,
    )
    .into()
}

fn edition(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let trial = s.edition == Edition::Trial;
    let mut body = column![
        option(
            t,
            "Free Trial (Recommended)",
            "Download the official installer from Square Enix or use your own trial ZIP.",
            trial,
            Message::Edition(Edition::Trial)
        ),
        option(
            t,
            "Existing Game or Expansion",
            "Use the game in your selected folder. Expansions require the base game.",
            !trial,
            Message::Edition(Edition::Existing)
        )
    ]
    .spacing(12);
    let mut source = column![].spacing(12);
    if trial {
        if let Some(path) = &s.trial {
            source = source
                .push(
                    t.body(path.display().to_string(), 13)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
                .push(t.action(
                    "Use official download",
                    Some(Message::AutomaticDownload),
                    false,
                ));
        } else {
            source = source.push(t.heading("Automatic download from Square Enix", 16));
        }
        source = source.push(t.action(
            "Choose DQXInstaller_ft.zip…",
            (!s.busy()).then_some(Message::Browse(Picker::Trial)),
            false,
        ));
    } else {
        source = source.push(t.body(
            if s.scanning {
                "Checking for the base game…"
            } else if s.game() {
                "Game found. Continue to use it or choose an expansion."
            } else {
                "Return to Game Folder to locate the base game."
            },
            14,
        ));
        if let Some(path) = &s.expansion {
            source = source.push(
                t.body(path.display().to_string(), 13)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        source = source.push(t.action(
            "Choose Setup.exe or DQXVerNInstaller.exe…",
            (!s.busy()).then_some(Message::Browse(Picker::Expansion)),
            false,
        ));
    }
    body = body.push(
        t.card(
            source.push(
                t.body("Only use installer files you trust from Square Enix.", 13)
                    .color(t.muted),
            ),
        ),
    );
    body.into()
}

const PROVIDER_HINT: &str = "This choice applies only to a fresh DQXClarity install. To change an existing provider, open DQXClarity settings.";

pub(super) fn provider_heading(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    column![
        with_help(s, HelpTopic::ClaritySafety, t.heading("Translation provider", 16)),
        (s.expanded_help != Some(HelpTopic::ClaritySafety)).then(|| {
            t.body(
                "DQXClarity stores DirectLogin passwords and API keys in plaintext. Sign in through the official launcher.",
                13,
            )
            .color(t.muted)
        }),
        t.body(PROVIDER_HINT, 13).color(t.muted),
    ]
    .spacing(4)
    .into()
}

pub(crate) fn provider_notes(provider: &TranslationProviderInfo) -> &'static str {
    if provider.kind == TranslationProviderKind::Ollama {
        "Use 127.0.0.1:11434. Translations that take longer than 6 s may be lost."
    } else {
        provider.notes
    }
}

pub(crate) fn filtered_providers(
    filter: ProviderFilter,
    selected: TranslationProviderKind,
) -> Vec<&'static TranslationProviderInfo> {
    let all = all_translation_providers();
    let mut list: Vec<_> = match filter {
        ProviderFilter::Recommended => {
            const PICKS: [TranslationProviderKind; 4] = [
                TranslationProviderKind::GoogleFree,
                TranslationProviderKind::DeepL,
                TranslationProviderKind::Ollama,
                TranslationProviderKind::LibreTranslate,
            ];
            PICKS.iter().map(|kind| provider_info(*kind)).collect()
        }
        ProviderFilter::Free => all
            .iter()
            .filter(|p| p.tier == ProviderTier::FreeApi)
            .collect(),
        ProviderFilter::Local => all
            .iter()
            .filter(|p| p.tier == ProviderTier::SelfHostedLocal)
            .collect(),
        ProviderFilter::Paid => all
            .iter()
            .filter(|p| p.tier == ProviderTier::PaidApi)
            .collect(),
        ProviderFilter::All => all.iter().collect(),
    };
    if !list.iter().any(|p| p.kind == selected) {
        list.push(provider_info(selected));
    }
    list
}

fn translation(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let enabled = s.profile().clarity_enabled;
    let mut body = column![
        option(
            t,
            "Japanese Only (Official Client)",
            "Keep the original game text",
            !enabled,
            Message::Clarity(false)
        ),
        option(
            t,
            "English with DQXClarity",
            "Use a third-party tool for English text",
            enabled,
            Message::Clarity(true)
        )
    ]
    .spacing(12);
    if enabled {
        let mut filters = row![].spacing(8);
        for (filter, name) in [
            (ProviderFilter::Recommended, "Recommended"),
            (ProviderFilter::Free, "Free (3)"),
            (ProviderFilter::Local, "Local (3)"),
            (ProviderFilter::Paid, "Paid (3)"),
            (ProviderFilter::All, "All (11)"),
        ] {
            filters = filters.push(t.chip(
                name,
                s.provider_filter == filter,
                Some(Message::ProviderFilter(filter)),
            ));
        }
        body = body.push(provider_heading(s)).push(filters.wrap());
        for provider in filtered_providers(s.provider_filter, s.profile().translation_provider) {
            let tier = match provider.tier {
                ProviderTier::PaidApi => "Paid API",
                ProviderTier::FreeApi => "Free API",
                ProviderTier::SelfHostedLocal => "Self-hosted",
                ProviderTier::Diagnostic => "Diagnostic",
            };
            let selected = s.profile().translation_provider == provider.kind;
            body = body.push(
                t.choice(
                    row![
                        t.radio_dot(selected),
                        column![
                            row![
                                t.label(provider.display_name, 14).width(Fill),
                                t.badge(tier, if selected { t.gold } else { t.subtle })
                            ]
                            .spacing(12)
                            .align_y(Center),
                            t.body(provider_notes(provider), 13).color(t.muted)
                        ]
                        .spacing(4)
                        .width(Fill),
                    ]
                    .spacing(12)
                    .align_y(Center),
                    selected,
                    Message::Provider(provider.kind),
                ),
            );
        }
    }
    body.into()
}

fn check(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let mut body = column![].spacing(16);
    if let Some(check) = &s.check {
        let report = &check.report;
        let deps = &report.dependencies;
        let engine = if check.engine {
            t.status_row(
                Icon::Check,
                t.green,
                "Compatibility Engine",
                "Available for this game folder.",
                "Ready",
                t.green,
            )
        } else {
            t.status_row(
                Icon::Alert,
                t.amber,
                "Compatibility Engine",
                "The selected engine is missing. Install it before running a game installer.",
                "Missing",
                t.amber,
            )
        };
        let language = if deps.ja_jp_locale {
            t.status_row(
                Icon::Check,
                t.green,
                "Japanese Text Support",
                "Japanese language settings detected.",
                "Found",
                t.green,
            )
        } else {
            t.status_row(
                Icon::Alert,
                t.amber,
                "Japanese Text Support",
                "Some characters may display incorrectly.",
                "Check",
                t.amber,
            )
        };
        let video = if deps.gstreamer.missing.is_empty() {
            t.status_row(
                Icon::Check,
                t.green,
                "Cutscene Video Support",
                "System video components detected.",
                "Found",
                t.green,
            )
        } else {
            t.status_row(
                Icon::Alert,
                t.amber,
                "Cutscene Video Support",
                "System support is incomplete or unknown. The engine may supply its own video support.",
                "Check",
                t.amber,
            )
        };
        let graphics = if deps.multi_gpu_detected {
            t.status_row(
                Icon::Alert,
                t.amber,
                "Graphics Cards",
                "Multiple cards found. You can pick the faster one in Settings.",
                "Multiple",
                t.amber,
            )
        } else if deps.gpus.is_empty() {
            t.status_row(
                Icon::Info,
                t.subtle,
                "Graphics Cards",
                "Could not identify a graphics card.",
                "Unknown",
                t.subtle,
            )
        } else {
            t.status_row(
                Icon::Check,
                t.green,
                "Graphics Cards",
                "One card detected.",
                "Found",
                t.green,
            )
        };
        let has_system_note = !check.engine
            || !deps.ja_jp_locale
            || !deps.gstreamer.missing.is_empty()
            || deps.multi_gpu_detected;
        let heading = t.heading("System compatibility", 16);
        let system_card = column![
            if has_system_note {
                with_help(s, HelpTopic::SystemChecks, heading)
            } else {
                heading.into()
            },
            engine,
            t.subtle_divider(),
            language,
            t.subtle_divider(),
            video,
            t.subtle_divider(),
            graphics,
        ]
        .spacing(8);
        body = body.push(t.card(system_card)).push(
            t.card(column![t.heading("Selected game folder", 16), folder_checks(s)].spacing(12)),
        );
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
                t.panel(t.mono(details, 13).color(t.muted), t.inset, t.line)
                    .padding(16)
                    .width(Fill),
            );
        }
    }
    body.push(
        row![
            t.action("Re-check", (!s.busy()).then_some(Message::Scan), false),
            t.action(
                if s.details {
                    "Hide Technical Details"
                } else {
                    "Show Technical Details"
                },
                s.check.as_ref().map(|_| Message::Details),
                false
            )
        ]
        .spacing(8),
    )
    .into()
}

fn install(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let run = |job| s.allowed(job).then_some(Message::Start(job));
    let mut actions = row![
        t.action("Save Settings", run(Job::Save), !s.saved),
        t.action("Check Folder", (!s.busy()).then_some(Message::Scan), false)
    ]
    .spacing(8);
    let mut hint = "Save your settings and confirm the game files to finish.";
    match s.edition {
        Edition::Trial if !s.game() => {
            actions = actions.push(t.action("Install Free Trial", run(Job::Trial), s.saved));
            hint = "Keep the default installation folder in the Square Enix installer.";
        }
        Edition::Existing if !s.game() => {
            hint = "Select a folder with the base game or choose Free Trial."
        }
        Edition::Existing if s.expansion.is_some() => {
            actions = actions.push(t.action("Run Expansion Installer", run(Job::Expansion), true));
        }
        _ => {}
    }
    if s.profile().clarity_enabled {
        actions = actions.push(t.action("Install DQXClarity", run(Job::Clarity), false));
    }
    if s.check.is_none() && !s.scanning {
        hint = "Choose Check Folder before installing.";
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
        hint = "Settings saved and game files detected. You can finish setup.";
    }

    let mut checklist = column![
        t.status_row(
            if s.saved { Icon::Check } else { Icon::Info },
            if s.saved { t.green } else { t.amber },
            "Settings",
            if s.saved {
                "Your preferences are saved."
            } else {
                "Save your choices before finishing setup."
            },
            if s.saved { "Saved" } else { "Not saved" },
            if s.saved { t.green } else { t.amber },
        ),
        t.subtle_divider(),
        t.status_row(
            if s.game() { Icon::Check } else { Icon::Folder },
            if s.game() { t.green } else { t.subtle },
            "Game files",
            if s.game() {
                "Dragon Quest X detected in the selected folder."
            } else {
                "Run the trial installer or choose an existing game folder."
            },
            if s.game() { "Found" } else { "Needed" },
            if s.game() { t.green } else { t.amber },
        ),
    ]
    .spacing(12);
    if s.profile().clarity_enabled {
        let provider = provider_info(s.profile().translation_provider);
        let clarity_ok = s.check.as_ref().is_some_and(|c| c.report.clarity.installed);
        checklist = checklist.push(t.subtle_divider()).push(t.status_row(
            if clarity_ok { Icon::Check } else { Icon::Info },
            if clarity_ok { t.green } else { t.gold },
            "DQXClarity (Optional)",
            format!(
                "Installs separately after game detection · Provider for new installs · {}",
                provider.display_name
            ),
            if clarity_ok { "Installed" } else { "Optional" },
            if clarity_ok { t.green } else { t.subtle },
        ));
    }

    let mut summary = column![
        t.mono(s.profile().prefix_dir.display().to_string(), 13)
            .wrapping(text::Wrapping::WordOrGlyph)
            .color(t.muted),
        checklist,
        t.subtle_divider(),
        actions.wrap(),
        t.body(hint, 13).color(t.gold)
    ]
    .spacing(12);
    let local = match s.edition {
        Edition::Trial if !s.game() => s.trial.as_ref(),
        Edition::Existing => s.expansion.as_ref(),
        _ => None,
    };
    if let Some(path) = local {
        summary = summary.push(
            t.body(format!("Selected installer · {}", path.display()), 13)
                .wrapping(text::Wrapping::WordOrGlyph)
                .color(t.muted),
        );
    }
    column![t.card(summary), guide(t, s.guide)]
        .spacing(16)
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    Installer,
    Launcher,
    Config,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuideTone {
    Success,
    Danger,
    Progress,
    Warning,
}

struct Reference {
    japanese: &'static str,
    romaji: &'static str,
    meaning: &'static str,
    tag: Option<(&'static str, GuideTone)>,
}

const fn entry(
    japanese: &'static str,
    romaji: &'static str,
    meaning: &'static str,
    tag: Option<(&'static str, GuideTone)>,
) -> Reference {
    Reference {
        japanese,
        romaji,
        meaning,
        tag,
    }
}

impl Guide {
    fn entries(self) -> &'static [Reference] {
        const INSTALLER: &[Reference] = &[
            entry(
                "一括インストール",
                "Ikkatsu Insutōru",
                "Install All — keep the default install folder",
                Some(("Click this", GuideTone::Success)),
            ),
            entry(
                "一括アンインストール",
                "Ikkatsu Aninsutōru",
                "Uninstall All — removes installed game files",
                Some(("Do not click", GuideTone::Danger)),
            ),
            entry(
                "インストール済",
                "Insutōru zumi",
                "Installed (blue OK icon)",
                Some(("Done", GuideTone::Progress)),
            ),
            entry(
                "インストール中",
                "Insutōru chū",
                "Installing (hourglass icon)",
                Some(("In progress", GuideTone::Progress)),
            ),
            entry("未インストール", "Mi insutōru", "Not yet installed", None),
            entry(
                "終了する",
                "Shūryō suru",
                "Close / Exit after all versions show OK",
                None,
            ),
        ];
        const LAUNCHER: &[Reference] = &[
            entry(
                "バージョンアップ進行状況",
                "Bājon appu shinkō jōkyō",
                "Update Progress — expect about 30 GB and one restart as the launcher updates itself",
                None,
            ),
            entry("コンフィグ", "Konfigu", "Config Tool", None),
            entry("プレイ", "Purei", "Play", None),
            entry("バージョンアップ", "Bājon appu", "Version Update", None),
            entry(
                "スクウェア・エニックス アカウントでプレイ",
                "Sukuwea Enikkusu akaunto de purei",
                "Play with Square Enix Account",
                Some(("Recommended", GuideTone::Success)),
            ),
            entry(
                "かんたんプレイ",
                "Kantan Purei",
                "Easy Play — local-only character. Deleting the game folder permanently erases unregistered characters.",
                Some(("Local saves", GuideTone::Warning)),
            ),
        ];
        const CONFIG: &[Reference] = &[
            entry("画面設定", "Gamen settei", "Display Settings", None),
            entry(
                "仮想フルスクリーン",
                "Kasō furu sukurīn",
                "Virtual Fullscreen",
                Some(("Recommended", GuideTone::Success)),
            ),
            entry("サウンド設定", "Saundo settei", "Audio Settings", None),
            entry(
                "ゲームパッド設定",
                "Gēmu paddo settei",
                "Controller Settings",
                None,
            ),
            entry("決定", "Kettei", "Confirm & Save", None),
            entry("キャンセル", "Kyanseru", "Cancel", None),
        ];
        match self {
            Self::Installer => INSTALLER,
            Self::Launcher => LAUNCHER,
            Self::Config => CONFIG,
        }
    }
}

pub(crate) fn guide(t: UiStyle, tab: Guide) -> Element<'static, Message> {
    let mut tabs = row![].spacing(4);
    for (id, name) in [
        (Guide::Installer, "1. Installer"),
        (Guide::Launcher, "2. Launcher & Patching"),
        (Guide::Config, "3. Config Tool"),
    ] {
        tabs = tabs.push(
            t.segmented_tab(name, tab == id, Some(Message::Guide(id)))
                .width(Fill),
        );
    }
    let subtitle: Element<'static, Message> = match tab {
        Guide::Installer => row![
            t.label("インストールランチャー", 13).color(t.muted),
            t.romaji("· Insutōru ranchā", 13).color(t.muted),
        ]
        .spacing(6)
        .into(),
        Guide::Launcher => t.label("DQXLauncher", 13).color(t.muted).into(),
        Guide::Config => t.label("DQXConfig", 13).color(t.muted).into(),
    };
    let mut body = column![
        row![t.heading("What to Click", 16).width(Fill), subtitle,]
            .spacing(12)
            .align_y(Center),
        t.segmented_bar(tabs).width(Fill),
    ]
    .spacing(10);
    for item in tab.entries() {
        let danger_row = matches!(item.tag, Some((_, GuideTone::Danger)));
        let jp_pill = t
            .panel(
                column![
                    (if t.headings == UiHeadingStyle::DotGothic {
                        t.heading(item.japanese, 14)
                    } else {
                        t.label(item.japanese, 14)
                    })
                    .wrapping(text::Wrapping::WordOrGlyph),
                    t.romaji(item.romaji, 12).color(t.muted)
                ]
                .spacing(4),
                if danger_row {
                    t.red.scale_alpha(0.10)
                } else {
                    t.raised
                },
                if danger_row {
                    t.red.scale_alpha(0.35)
                } else {
                    t.line
                },
            )
            .width(240)
            .padding([8, 12]);
        let bg = if danger_row {
            t.red.scale_alpha(0.08)
        } else {
            t.inset
        };
        let border = if danger_row {
            t.red.scale_alpha(0.38)
        } else {
            t.line
        };
        let mut right = row![t.body(item.meaning, 14).color(t.ivory).width(Fill)]
            .spacing(12)
            .align_y(Center)
            .width(Fill);
        if let Some((tag_label, tone)) = item.tag {
            let tag_color = match tone {
                GuideTone::Success => t.green,
                GuideTone::Danger => t.red,
                GuideTone::Progress => t.gold,
                GuideTone::Warning => t.amber,
            };
            right = right.push(t.badge(tag_label, tag_color));
        }
        body = body.push(
            t.panel(row![jp_pill, right].spacing(16).align_y(Center), bg, border)
                .padding(10)
                .width(Fill),
        );
    }
    t.card(body).into()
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
    fn provider_filter_narrows_choices_and_preserves_selected() {
        assert_eq!(
            filtered_providers(
                ProviderFilter::Recommended,
                TranslationProviderKind::GoogleFree
            )
            .len(),
            4
        );
        assert_eq!(
            filtered_providers(ProviderFilter::Free, TranslationProviderKind::GoogleFree).len(),
            3
        );
        assert_eq!(
            filtered_providers(ProviderFilter::Local, TranslationProviderKind::Ollama).len(),
            3
        );
        assert_eq!(
            filtered_providers(ProviderFilter::Paid, TranslationProviderKind::DeepL).len(),
            3
        );
        assert_eq!(
            filtered_providers(ProviderFilter::All, TranslationProviderKind::DeepL).len(),
            11
        );
        let with_selected =
            filtered_providers(ProviderFilter::Recommended, TranslationProviderKind::Yandex);
        assert_eq!(with_selected.len(), 5);
        assert!(
            with_selected
                .iter()
                .any(|p| p.kind == TranslationProviderKind::Yandex)
        );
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
                    assert_eq!(item.tag, Some(("Do not click", GuideTone::Danger)));
                }
            }
        }
    }
}
