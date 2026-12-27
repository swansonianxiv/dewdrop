use super::{
    expanded_help_panel, help_icon,
    icons::{self, Icon},
    with_help, wizard,
};
use crate::{
    app::{HelpTopic, Job, Message, Picker, Setup},
    theme::*,
};
use dewdrop_core::{
    clarity::{ProviderTier, all_translation_providers, provider_info},
    config::{BackendKind, UiHeadingStyle, UiScale},
    runtime::RuntimeCatalog,
};
use iced::{
    Center, Element, Fill, Padding, Top,
    widget::{button, column, container, row, text},
};

pub(crate) fn format_gpu_label(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new());
    }
    let first = trimmed.split_whitespace().next().unwrap_or_default();
    let pci = if first.contains(':') && first.contains('.') {
        format!("PCI {first}")
    } else {
        String::new()
    };
    let Some((_, after_colon)) = trimmed.split_once(": ") else {
        return (trimmed.to_string(), pci);
    };
    let body = after_colon
        .split(" (rev ")
        .next()
        .unwrap_or(after_colon)
        .trim();
    let lower = body.to_ascii_lowercase();
    let vendor = if lower.contains("nvidia") {
        Some("NVIDIA")
    } else if lower.contains("intel") {
        Some("Intel")
    } else if lower.contains("amd") || lower.contains("ati]") || lower.contains("radeon") {
        Some("AMD")
    } else {
        None
    };

    let mut bracket_name = None;
    let mut rest = body;
    while let Some(open) = rest.find('[') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(']') else {
            break;
        };
        let inside = after_open[..close].trim();
        if !inside.is_empty() && !inside.eq_ignore_ascii_case("amd/ati") {
            bracket_name = Some(inside);
        }
        rest = &after_open[close + 1..];
    }

    let name = if let Some(model) = bracket_name {
        match vendor {
            Some(v)
                if !model
                    .to_ascii_lowercase()
                    .starts_with(&v.to_ascii_lowercase()) =>
            {
                format!("{v} {model}")
            }
            _ => model.to_string(),
        }
    } else {
        body.replace("Advanced Micro Devices, Inc. [AMD/ATI] ", "AMD ")
            .replace("NVIDIA Corporation ", "NVIDIA ")
            .replace("Intel Corporation ", "Intel ")
            .trim()
            .to_string()
    };
    (name, pci)
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let p = s.profile();
    let idle = !s.busy();
    let mut general = column![
        t.heading("Selected game folder", 16),
        row![
            t.panel(
                t.mono(p.prefix_dir.display().to_string(), 13)
                    .color(t.muted)
                    .wrapping(text::Wrapping::WordOrGlyph),
                t.inset,
                t.line,
            )
            .padding(12)
            .width(Fill),
            t.action(
                "Change Folder…",
                idle.then_some(Message::Browse(Picker::Folder)),
                false
            ),
        ]
        .spacing(12)
        .align_y(Center)
    ]
    .spacing(12);
    if let Some(check) = &s.check {
        let others: Vec<_> = check
            .discovered
            .iter()
            .flatten()
            .filter(|d| d.prefix_dir != p.prefix_dir)
            .collect();
        if !others.is_empty() {
            let mut chips = row![].spacing(8);
            for item in others {
                chips = chips.push(t.chip(
                    format!("Use {}", item.prefix_dir.display()),
                    false,
                    idle.then_some(Message::SelectDiscovered(item.prefix_dir.clone())),
                ));
            }
            general = general
                .push(t.heading("Games found in other folders", 14))
                .push(chips.wrap());
        }
    }
    general = general.push(t.subtle_divider()).push(t.switch(
        "English translation",
        "Use optional third-party DQXClarity translation",
        p.clarity_enabled,
        idle.then_some(Message::Clarity(!p.clarity_enabled)),
    ));
    if p.clarity_enabled {
        let mut choices = row![].spacing(8);
        for provider in all_translation_providers() {
            choices = choices.push(t.chip(
                provider.display_name,
                provider.kind == p.translation_provider,
                idle.then_some(Message::Provider(provider.kind)),
            ));
        }
        let selected_info = provider_info(p.translation_provider);
        let tier_label = match selected_info.tier {
            ProviderTier::PaidApi => "Paid API",
            ProviderTier::FreeApi => "Free API",
            ProviderTier::SelfHostedLocal => "Self-hosted",
            ProviderTier::Diagnostic => "Diagnostic",
        };
        general = general
            .push(wizard::provider_heading(s))
            .push(choices.wrap())
            .push(
                t.panel(
                    column![
                        row![
                            t.label(selected_info.display_name, 13).width(Fill),
                            t.badge(tier_label, t.gold),
                        ]
                        .spacing(8)
                        .align_y(Center),
                        t.body(wizard::provider_notes(selected_info), 13)
                            .color(t.muted),
                    ]
                    .spacing(6),
                    t.inset,
                    t.line,
                )
                .padding(12)
                .width(Fill),
            )
            .push(t.switch(
                "Skip DQXClarity settings on launch",
                "When you choose Play in English, DQXClarity skips its settings screen. You can still open DQXClarity settings from Home.",
                p.clarity_autorun,
                idle.then_some(Message::Autorun),
            ));
    }

    let deps = s.check.as_ref().map(|c| &c.report.dependencies);
    let show_gpu_help = deps.is_some_and(|d| d.multi_gpu_detected)
        || p.dri_prime.is_some()
        || p.dxvk_device_filter.is_some();
    let mut heading = row![t.heading("Graphics & display", 16)]
        .spacing(8)
        .align_y(Center);
    if show_gpu_help {
        heading = heading.push(help_icon(t, HelpTopic::GpuSelection, s.expanded_help));
    }
    let mut graphics = column![
        heading,
        t.switch_with_help(
            "Gamescope (1280 × 800)",
            match deps {
                Some(d) if d.gamescope.is_some() => "Available",
                Some(_) => "Unavailable. Turn this off to launch without Gamescope.",
                None => "Availability unknown",
            },
            p.use_gamescope,
            idle.then_some(Message::Gamescope),
            help_icon(t, HelpTopic::Gamescope, s.expanded_help),
        ),
    ]
    .extend(expanded_help_panel(
        t,
        HelpTopic::Gamescope,
        s.expanded_help,
    ))
    .spacing(12);
    if let Some(deps) = deps {
        let mut gpu_chips = row![].spacing(8);
        for gpu in &deps.gpus {
            // lspci omits the domain on single-domain systems.
            let address = gpu.split_whitespace().next().unwrap_or_default();
            let domain = if address.matches(':').count() == 1 {
                "0000_"
            } else {
                ""
            };
            let prime = format!("pci-{domain}{}", address.replace([':', '.'], "_"));
            let (friendly, pci) = format_gpu_label(gpu);
            let chip_label = if pci.is_empty() {
                friendly
            } else {
                format!("{friendly} · {pci}")
            };
            gpu_chips = gpu_chips.push(t.chip(
                chip_label,
                p.dri_prime.as_ref() == Some(&prime),
                idle.then_some(Message::Prime(prime)),
            ));
        }
        if !deps.gpus.is_empty() {
            graphics = graphics.push(gpu_chips.wrap());
        }
    }
    if show_gpu_help {
        graphics = graphics.extend(expanded_help_panel(
            t,
            HelpTopic::GpuSelection,
            s.expanded_help,
        ));
    }
    for (field_label, hint, value, change) in [
        (
            "DRI_PRIME",
            "Select a card above or enter a device",
            &p.dri_prime,
            Message::Prime as fn(String) -> Message,
        ),
        (
            "DXVK device filter",
            "Part of the graphics card name, e.g. 9070",
            &p.dxvk_device_filter,
            Message::Dxvk,
        ),
    ] {
        graphics = graphics.push(
            row![
                t.label(field_label, 14).width(160),
                t.field(
                    hint,
                    value.as_deref().unwrap_or_default(),
                    idle.then_some(change)
                ),
                t.chip(
                    "Clear",
                    false,
                    (idle && value.is_some()).then(|| change(String::new()))
                )
            ]
            .align_y(Center)
            .spacing(12),
        );
    }

    let advanced_toggle = button(
        row![
            icons::icon(
                if s.advanced {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                if s.advanced { t.gold } else { t.muted },
                16,
            ),
            column![
                t.heading("Advanced / Compatibility", 15),
                t.body(
                    "Engine versions, Proton troubleshooting, snapshots, and typography.",
                    13,
                )
                .color(t.muted),
            ]
            .spacing(2)
            .width(Fill),
            t.badge(
                if s.advanced { "Expanded" } else { "Show" },
                if s.advanced { t.gold } else { t.subtle },
            ),
        ]
        .spacing(12)
        .align_y(Center),
    )
    .padding([12, 16])
    .width(Fill)
    .on_press_maybe(idle.then_some(Message::Advanced))
    .style(move |_, status| t.action_style(status, false));

    let mut body = column![
        t.card(general),
        appearance(s),
        t.card(graphics),
        advanced_toggle
    ]
    .spacing(16);
    if s.advanced {
        body = body.push(advanced(s));
    }
    body.into()
}

fn appearance(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let p = s.profile();
    let idle = !s.busy();
    let mut themes = row![].spacing(8).width(Fill);
    for preset in ALL_THEMES {
        themes = themes.push(t.theme_chip(
            preset,
            p.ui_theme == preset,
            idle.then_some(Message::Theme(preset)),
        ));
    }
    let mut frames = row![].spacing(8);
    for frame in ALL_FRAMES {
        frames = frames.push(t.chip(
            frame_label(frame),
            p.ui_frame == frame,
            idle.then_some(Message::WindowFrame(frame)),
        ));
    }
    let mut scales = row![].spacing(4);
    for scale in UiScale::ALL {
        scales = scales.push(t.segmented_tab(
            scale.label(),
            p.ui_scale == scale,
            idle.then_some(Message::Scale(scale)),
        ));
    }
    let pixel_detail: std::borrow::Cow<'_, str> = if p.ui_pixel_font {
        "Use DotGothic16 across all menus, buttons, labels, and body text".into()
    } else if p.ui_headings != UiHeadingStyle::ModernSans {
        format!(
            "Off — headings only ({}) set in Advanced",
            heading_label(p.ui_headings)
        )
        .into()
    } else {
        "Off — using the system font across the launcher".into()
    };
    let title = |name| t.label(name, 14).width(120);
    t.card(
        column![
            t.heading("Appearance & theme", 16),
            column![
                row![
                    container(title("Theme")).padding(Padding::new(0.).top(7)),
                    themes.wrap()
                ]
                .spacing(12)
                .align_y(Top),
                row![
                    iced::widget::space().width(120),
                    t.body(theme_summary(p.ui_theme), 13).color(t.muted)
                ]
                .spacing(12)
            ]
            .spacing(8),
            column![
                row![title("UI scale"), t.segmented_bar(scales)]
                    .spacing(12)
                    .align_y(Center),
                row![
                    iced::widget::space().width(120),
                    t.body(
                        "Applies live across the launcher. Shortcuts: Ctrl +, Ctrl −, and Ctrl 0.",
                        12,
                    )
                    .color(t.muted)
                ]
                .spacing(12)
            ]
            .spacing(6),
            row![title("Window frame"), frames]
                .spacing(12)
                .align_y(Center),
            t.switch(
                "DotGothic16 full UI",
                pixel_detail,
                p.ui_pixel_font,
                idle.then_some(Message::TogglePixelFont),
            ),
            t.switch(
                "Hiroba event banners",
                "Show rotating official Dragon Quest X banners from hiroba.dqx.jp on Home",
                p.show_banners,
                idle.then_some(Message::ToggleBanners)
            ),
        ]
        .spacing(12),
    )
    .into()
}

fn advanced(s: &Setup) -> Element<'_, Message> {
    let t = s.style();
    let p = s.profile();
    let idle = !s.busy();
    let backend = |name, kind| {
        t.chip(
            name,
            p.backend == kind,
            idle.then_some(Message::Backend(kind)),
        )
    };
    let mut engine = column![
        t.heading("Compatibility engine", 16),
        row![
            backend("UMU + Proton (Recommended)", BackendKind::UmuProton),
            backend("System Wine", BackendKind::SystemWine)
        ]
        .spacing(8)
        .wrap(),
        t.subtle_divider(),
        with_help(
            s,
            HelpTopic::MetadataSnapshots,
            t.heading("Compatibility engine versions", 16)
        ),
    ]
    .spacing(12);
    if p.proton_path.is_some() {
        engine = engine.push(t.action(
            "Remove profile override and use managed Proton",
            idle.then_some(Message::ManagedProton),
            false,
        ));
    }
    let mut maintenance = column![
        t.heading("Game folder maintenance", 16),
        t.body(
            "Cache cleanup removes only Temp/.net and dxvk in this dedicated folder.",
            13
        )
        .color(t.muted),
        row![
            t.action("Create Metadata Snapshot", s.start(Job::Snapshot), false),
            t.action("Clear Runtime Caches", s.start(Job::ClearCaches), false)
        ]
        .spacing(8)
        .wrap()
    ]
    .spacing(12);
    if let Some(check) = &s.check {
        match &check.runtime {
            Ok(state) => {
                engine = engine.push(
                    t.mono(
                        format!(
                            "Active Proton · {}   |   Active UMU · {}",
                            state.active_proton_id.as_deref().unwrap_or("Automatic"),
                            state.active_umu_id.as_deref().unwrap_or("System default")
                        ),
                        12,
                    )
                    .color(t.muted),
                );
                for (i, release) in RuntimeCatalog::builtin().releases.into_iter().enumerate() {
                    let active = [
                        state.active_umu_id.as_ref(),
                        state.active_proton_id.as_ref(),
                    ]
                    .contains(&Some(&release.id));
                    let installed = state.installed.contains_key(&release.id);
                    let mut release_row = row![t.label(release.id, 13).width(Fill)]
                        .align_y(Center)
                        .spacing(8);
                    if active {
                        release_row = release_row.push(t.badge("Active", t.green));
                    } else {
                        if installed {
                            release_row = release_row.push(t.badge("Installed", t.subtle));
                        }
                        release_row = release_row.push(t.chip(
                            if installed {
                                "Activate"
                            } else {
                                "Install & activate"
                            },
                            false,
                            s.start(Job::Runtime(i)),
                        ));
                    }
                    engine = engine.push(
                        t.panel(release_row, t.inset, t.line)
                            .padding([8, 12])
                            .width(Fill),
                    );
                }
                if state.previous_proton_id.is_some() {
                    engine = engine.push(t.action(
                        "Restore Previous Proton",
                        s.start(Job::Rollback),
                        false,
                    ));
                }
            }
            Err(e) => engine = engine.push(t.body(e.message(), 13).color(t.amber)),
        }
        if !check.report.umu_caps.proton_builds.is_empty() {
            let mut builds = row![].spacing(8);
            for build in &check.report.umu_caps.proton_builds {
                builds = builds.push(t.badge(&build.name, t.subtle));
            }
            engine = engine.push(
                column![
                    t.label("Discovered on this system", 13).color(t.muted),
                    builds.wrap()
                ]
                .spacing(6),
            );
        }
        match &check.snapshots {
            Err(e) => maintenance = maintenance.push(t.body(e.message(), 13).color(t.amber)),
            Ok(list) if list.is_empty() => {
                maintenance = maintenance.push(t.body("No snapshots yet.", 13).color(t.muted))
            }
            Ok(list) => {
                for (i, meta) in list.iter().enumerate() {
                    let mut item = row![
                        t.body(
                            format!(
                                "{} · {} files",
                                meta.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
                                meta.files.len()
                            ),
                            13,
                        )
                        .width(Fill)
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if s.restore == Some(i) {
                        maintenance = maintenance.push(
                            t.body("Replace registry and metadata in the selected game folder with this snapshot?", 13)
                                .color(t.amber),
                        );
                        item = item
                            .push(t.danger("Confirm Restore", s.start(Job::Restore(i))))
                            .push(t.chip("Cancel", false, Some(Message::ArmRestore(None))));
                    } else {
                        item = item.push(t.chip(
                            "Restore…",
                            false,
                            (idle && check.prefix_exists).then_some(Message::ArmRestore(Some(i))),
                        ));
                    }
                    maintenance = maintenance.push(item);
                }
            }
        }
    }
    let headings_only = !p.ui_pixel_font && p.ui_headings != UiHeadingStyle::ModernSans;
    let mut headings = row![].spacing(8);
    for style in ALL_HEADINGS {
        headings = headings.push(t.chip(
            heading_label(style),
            !p.ui_pixel_font && p.ui_headings == style,
            idle.then_some(Message::HeadingStyle(style)),
        ));
    }
    let typography = t.card(
        column![
            t.heading("Typography", 16),
            t.switch(
                "Headings only",
                "Keep body text in the system font and apply the selected style to headings only",
                headings_only,
                idle.then_some(Message::ToggleHeadingsOnly),
            ),
            row![t.label("Heading style", 14).width(120), headings.wrap()]
                .spacing(12)
                .align_y(Center),
        ]
        .spacing(12),
    );
    column![
        t.card(engine),
        t.card(
            column![
                with_help(
                    s,
                    HelpTopic::ProtonTroubleshooting,
                    t.heading("Proton troubleshooting", 16)
                ),
                t.switch(
                    "Disable Xalia",
                    "PROTON_USE_XALIA=0 can help with controller startup problems",
                    p.disable_xalia,
                    idle.then_some(Message::Xalia)
                ),
                t.switch(
                    "Enable Proton logs",
                    format!(
                        "PROTON_LOG=1 writes to {}. Keep logs private.",
                        s.paths.logs_dir().display()
                    ),
                    p.enable_proton_log,
                    idle.then_some(Message::ProtonLog)
                ),
                t.switch(
                    "Use WineD3D",
                    "PROTON_USE_WINED3D=1 uses OpenGL for troubleshooting until Dewdrop closes",
                    s.use_wined3d,
                    idle.then_some(Message::WineD3d)
                )
            ]
            .spacing(12)
        ),
        t.card(maintenance),
        typography
    ]
    .spacing(16)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_common_lspci_gpu_lines_cleanly() {
        assert_eq!(
            format_gpu_label(
                "03:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE] (rev c0)"
            ),
            (
                "AMD Radeon RX 9070/9070 XT/9070 GRE".into(),
                "PCI 03:00.0".into()
            )
        );
        assert_eq!(
            format_gpu_label(
                "0f:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Raphael (rev c1)"
            ),
            ("AMD Raphael".into(), "PCI 0f:00.0".into())
        );
        assert_eq!(
            format_gpu_label(
                "0000:01:00.0 3D controller: NVIDIA Corporation AD102 [GeForce RTX 4090] (rev a1)"
            ),
            ("NVIDIA GeForce RTX 4090".into(), "PCI 0000:01:00.0".into())
        );
        assert_eq!(
            format_gpu_label(
                "00:02.0 VGA compatible controller: Intel Corporation Alder Lake-P Integrated Graphics Controller [Iris Xe Graphics] (rev 0c)"
            ),
            ("Intel Iris Xe Graphics".into(), "PCI 00:02.0".into())
        );
        assert_eq!(
            format_gpu_label("Virtual Display Adapter"),
            ("Virtual Display Adapter".into(), String::new())
        );
    }
}
