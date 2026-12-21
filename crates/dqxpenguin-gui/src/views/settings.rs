use super::{notice_with_help, wizard};
use crate::{
    app::{HelpTopic, Job, Message, Picker, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::{all_translation_providers, provider_info},
    config::BackendKind,
    runtime::RuntimeCatalog,
};
use iced::{
    Center, Element, Fill,
    widget::{column, row, text},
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
    let p = s.profile();
    let idle = !s.busy();
    let mut general = column![
        heading("Game folder", 16),
        panel(
            text(p.prefix_dir.display().to_string())
                .size(13)
                .color(MUTED)
                .wrapping(text::Wrapping::WordOrGlyph),
            INSET,
            LINE,
        )
        .padding(12)
        .width(Fill),
        action(
            "Change Folder…",
            idle.then_some(Message::Browse(Picker::Folder)),
            false
        ),
    ]
    .spacing(12);
    if let Some(check) = &s.check {
        let others: Vec<_> = check
            .discovered
            .iter()
            .filter(|d| d.prefix_dir != p.prefix_dir)
            .collect();
        if !others.is_empty() {
            let mut chips = row![].spacing(8);
            for item in others {
                chips = chips.push(chip(
                    format!("Use detected: {}", item.prefix_dir.display()),
                    false,
                    idle.then_some(Message::SelectDiscovered(item.prefix_dir.clone())),
                ));
            }
            general = general.push(chips.wrap());
        }
    }
    general = general.push(subtle_divider()).push(switch(
        "English translation",
        "Use optional third-party DQXClarity translation.",
        p.clarity_enabled,
        idle.then_some(Message::Clarity(!p.clarity_enabled)),
    ));
    if p.clarity_enabled {
        let mut choices = row![].spacing(8);
        for provider in all_translation_providers() {
            choices = choices.push(chip(
                provider.display_name,
                provider.kind == p.translation_provider,
                idle.then_some(Message::Provider(provider.kind)),
            ));
        }
        let selected_info = provider_info(p.translation_provider);
        general = general
            .push(notice_with_help(
                "DQXClarity stores DirectLogin passwords and API keys in plaintext. Sign in through the official launcher when possible.",
                AMBER,
                HelpTopic::ClaritySafety,
                s.expanded_help,
            ))
            .push(heading("Translation provider", 16))
            .push(choices.wrap())
            .push(
                panel(
                    text(format!(
                        "{}: {}",
                        selected_info.display_name,
                        wizard::provider_notes(selected_info)
                    ))
                    .size(13)
                    .color(MUTED),
                    INSET,
                    LINE,
                )
                .padding(12)
                .width(Fill),
            )
            .push(switch(
                "Auto-run (/r)",
                "Skip DQXClarity's settings screen on Play in English (use Open DQXClarity Settings on Home to reconfigure).",
                p.clarity_autorun,
                idle.then_some(Message::Autorun),
            ))
            .push(
                text(
                    "Pre-configured for fresh DQXClarity installs. Existing DQXClarity installs keep their own settings.",
                )
                .size(13)
                .color(MUTED),
            );
    }

    let deps = s.check.as_ref().map(|c| &c.report.dependencies);
    let mut graphics = column![
        heading("Graphics & display", 16),
        switch(
            "Gamescope (1280 × 800)",
            match deps {
                Some(d) if d.gamescope.is_some() => "Available",
                Some(_) => "Unavailable. Turn this off to launch without Gamescope.",
                None => "Availability unknown",
            },
            p.use_gamescope,
            idle.then_some(Message::Gamescope)
        ),
        switch(
            "Hiroba event banners",
            "Show rotating official Dragon Quest X banners from hiroba.dqx.jp on Home.",
            p.show_banners,
            idle.then_some(Message::ToggleBanners)
        ),
        notice_with_help(
            "Gamescope keeps window scaling predictable on Steam Deck. Desktop users can turn it off for native resolution.",
            BLUE_LIGHT,
            HelpTopic::Gamescope,
            s.expanded_help,
        ),
    ]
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
            gpu_chips = gpu_chips.push(chip(
                chip_label,
                p.dri_prime.as_ref() == Some(&prime),
                idle.then_some(Message::Prime(prime)),
            ));
        }
        if !deps.gpus.is_empty() {
            graphics = graphics.push(gpu_chips.wrap());
        }
        if deps.multi_gpu_detected || p.dri_prime.is_some() || p.dxvk_device_filter.is_some() {
            graphics = graphics.push(notice_with_help(
                "Leave GPU overrides blank for the system default, or click your faster card above on dual-GPU PCs.",
                BLUE_LIGHT,
                HelpTopic::GpuSelection,
                s.expanded_help,
            ));
        }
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
                label(field_label, 14).width(160),
                field(
                    hint,
                    value.as_deref().unwrap_or_default(),
                    idle.then_some(change)
                ),
                chip(
                    "Clear",
                    false,
                    (idle && value.is_some()).then(|| change(String::new()))
                )
            ]
            .align_y(Center)
            .spacing(12),
        );
    }

    let mut body = column![
        card(general),
        card(graphics),
        action(
            if s.advanced {
                "Hide Advanced"
            } else {
                "Advanced / Compatibility"
            },
            idle.then_some(Message::Advanced),
            false
        )
    ]
    .spacing(16);
    if s.advanced {
        body = body.push(advanced(s));
    }
    body.into()
}

fn advanced(s: &Setup) -> Element<'_, Message> {
    let p = s.profile();
    let idle = !s.busy();
    let backend = |name, kind| {
        chip(
            name,
            p.backend == kind,
            idle.then_some(Message::Backend(kind)),
        )
    };
    let mut engine = column![
        heading("Compatibility engine", 16),
        row![
            backend("UMU + Proton (Recommended)", BackendKind::UmuProton),
            backend("System Wine", BackendKind::SystemWine)
        ]
        .spacing(8)
        .wrap(),
        subtle_divider(),
        heading("Managed releases", 16),
        notice_with_help(
            "Create a metadata snapshot before switching versions — newer engines can alter compatibility files.",
            AMBER,
            HelpTopic::MetadataSnapshots,
            s.expanded_help,
        ),
    ]
    .spacing(12);
    if p.proton_path.is_some() {
        engine = engine.push(action(
            "Remove profile override and use managed Proton",
            idle.then_some(Message::ManagedProton),
            false,
        ));
    }
    let mut maintenance = column![
        heading("Game folder maintenance", 16),
        text("Cache cleanup removes only Temp/.net and dxvk in this dedicated folder.")
            .size(13)
            .color(MUTED),
        row![
            action("Create Metadata Snapshot", s.start(Job::Snapshot), false),
            action("Clear Runtime Caches", s.start(Job::ClearCaches), false)
        ]
        .spacing(8)
        .wrap()
    ]
    .spacing(12);
    if let Some(check) = &s.check {
        match &check.runtime {
            Ok(state) => {
                engine = engine.push(
                    text(format!(
                        "Active Proton · {}   |   Active UMU · {}",
                        state.active_proton_id.as_deref().unwrap_or("Automatic"),
                        state.active_umu_id.as_deref().unwrap_or("System default")
                    ))
                    .size(13)
                    .color(MUTED),
                );
                for (i, release) in RuntimeCatalog::builtin().releases.into_iter().enumerate() {
                    let active = [
                        state.active_umu_id.as_ref(),
                        state.active_proton_id.as_ref(),
                    ]
                    .contains(&Some(&release.id));
                    let installed = state.installed.contains_key(&release.id);
                    let (status_label, status_color) = if active {
                        ("Active", GREEN)
                    } else if installed {
                        ("Installed", SUBTLE)
                    } else {
                        ("Available", SUBTLE)
                    };
                    let btn_label = if active {
                        "Active"
                    } else if installed {
                        "Activate"
                    } else {
                        "Install & activate"
                    };
                    engine = engine.push(
                        panel(
                            row![
                                label(release.id, 13).width(Fill),
                                badge(status_label, status_color),
                                chip(
                                    btn_label,
                                    active,
                                    if active {
                                        None
                                    } else {
                                        s.start(Job::Runtime(i))
                                    }
                                )
                            ]
                            .align_y(Center)
                            .spacing(8),
                            INSET,
                            LINE,
                        )
                        .padding([8, 12])
                        .width(Fill),
                    );
                }
                if state.previous_proton_id.is_some() {
                    engine = engine.push(action(
                        "Rollback Previous Proton",
                        s.start(Job::Rollback),
                        false,
                    ));
                }
            }
            Err(e) => engine = engine.push(text(e.message()).size(13).color(AMBER)),
        }
        for build in &check.report.umu_caps.proton_builds {
            engine = engine.push(
                text(format!("Discovered · {}", build.name))
                    .size(13)
                    .color(MUTED),
            );
        }
        match &check.snapshots {
            Err(e) => maintenance = maintenance.push(text(e.message()).size(13).color(AMBER)),
            Ok(list) if list.is_empty() => {
                maintenance = maintenance.push(text("No snapshots yet.").size(13).color(MUTED))
            }
            Ok(list) => {
                for (i, meta) in list.iter().enumerate() {
                    let mut item = row![
                        text(format!(
                            "{} · {} files",
                            meta.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
                            meta.files.len()
                        ))
                        .size(13)
                        .width(Fill)
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if s.restore == Some(i) {
                        maintenance = maintenance.push(
                            text("Replace registry and metadata in the selected game folder with this snapshot?")
                                .size(13)
                                .color(AMBER),
                        );
                        item = item
                            .push(danger("Confirm Restore", s.start(Job::Restore(i))))
                            .push(chip("Cancel", false, Some(Message::ArmRestore(None))));
                    } else {
                        item = item.push(chip(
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
    column![
        card(engine),
        card(
            column![
                heading("Proton troubleshooting", 16),
                notice_with_help(
                    "Leave these off during normal play unless diagnosing a controller, launch, or graphics issue.",
                    BLUE_LIGHT,
                    HelpTopic::ProtonTroubleshooting,
                    s.expanded_help,
                ),
                switch(
                    "Disable Xalia",
                    "PROTON_USE_XALIA=0 can help with controller startup problems.",
                    p.disable_xalia,
                    idle.then_some(Message::Xalia)
                ),
                switch(
                    "Enable Proton logs",
                    format!(
                        "PROTON_LOG=1 writes to {}. Keep logs private.",
                        s.paths.logs_dir().display()
                    ),
                    p.enable_proton_log,
                    idle.then_some(Message::ProtonLog)
                ),
                switch(
                    "Use WineD3D",
                    "PROTON_USE_WINED3D=1 uses OpenGL for troubleshooting until DQXPenguin closes.",
                    s.use_wined3d,
                    idle.then_some(Message::WineD3d)
                )
            ]
            .spacing(12)
        ),
        card(maintenance)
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
