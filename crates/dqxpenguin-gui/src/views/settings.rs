use super::notice_with_help;
use crate::{
    app::{HelpTopic, Job, Message, Picker, Setup},
    theme::*,
};
use dqxpenguin_core::{
    clarity::all_translation_providers, config::BackendKind, runtime::RuntimeCatalog,
};
use iced::{
    Center, Element, Fill,
    widget::{column, row, text},
};

pub fn view(s: &Setup) -> Element<'_, Message> {
    let p = s.profile();
    let idle = !s.busy();
    let mut general = column![
        heading("Game folder", 18),
        text(p.prefix_dir.display().to_string())
            .color(MUTED)
            .wrapping(text::Wrapping::WordOrGlyph),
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
            let mut chips = row![].spacing(7);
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
    general = general.push(divider()).push(switch(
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
                text(
                    "Choose the same provider in DQXClarity. This preference stays in DQXPenguin.",
                )
                .size(13)
                .color(MUTED),
            );
    }
    let deps = s.check.as_ref().map(|c| &c.report.dependencies);
    let mut graphics = column![
        heading("Graphics & display", 18),
        switch(
            "Gamescope (1280 × 800)",
            match deps {
                Some(d) if d.gamescope.is_some() => "Available",
                Some(_) => "Unavailable. Turn this off to launch without Gamescope.",
                None => "Availability unknown",
            },
            p.use_gamescope,
            idle.then_some(Message::Gamescope)
        )
    ]
    .spacing(12);
    if let Some(deps) = deps {
        for gpu in &deps.gpus {
            // lspci omits the domain on single-domain systems.
            let address = gpu.split_whitespace().next().unwrap_or_default();
            let domain = if address.matches(':').count() == 1 {
                "0000_"
            } else {
                ""
            };
            let prime = format!("pci-{domain}{}", address.replace([':', '.'], "_"));
            graphics = graphics.push(chip(
                gpu.as_str(),
                p.dri_prime.as_ref() == Some(&prime),
                idle.then_some(Message::Prime(prime)),
            ));
        }
    }
    for (label, hint, value, change) in [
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
                heading(label, 15).width(155),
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
            .spacing(10),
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
    let backend = |label, kind| {
        chip(
            label,
            p.backend == kind,
            idle.then_some(Message::Backend(kind)),
        )
    };
    let snapshot_hint = "Create a metadata snapshot before switching versions. A newer engine can change the game folder in ways an older version cannot read.";
    let mut engine = column![
        heading("Compatibility engine", 18),
        row![
            backend("UMU + Proton (Recommended)", BackendKind::UmuProton),
            backend("System Wine", BackendKind::SystemWine)
        ]
        .spacing(8),
        divider(),
        heading("Managed releases", 17),
        text(snapshot_hint).size(15).color(AMBER)
    ]
    .spacing(12);
    if p.proton_path.is_some() {
        engine = engine.push(action(
            "Remove profile override and use managed Proton",
            idle.then_some(Message::ManagedProton),
            false,
        ));
    }
    let details = "Snapshots include registry and compatibility metadata only. They exclude game files and saves. Cache cleanup removes only Temp/.net and dxvk in this dedicated folder.";
    let mut maintenance = column![
        heading("Game folder maintenance", 18),
        text(details).color(MUTED),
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
                engine = engine.push(text(format!(
                    "Active Proton  ·  {}\nActive UMU  ·  {}",
                    state.active_proton_id.as_deref().unwrap_or("Automatic"),
                    state.active_umu_id.as_deref().unwrap_or("System default")
                )));
                for (i, release) in RuntimeCatalog::builtin().releases.into_iter().enumerate() {
                    let active = [
                        state.active_umu_id.as_ref(),
                        state.active_proton_id.as_ref(),
                    ]
                    .contains(&Some(&release.id));
                    let label = if active {
                        "Active"
                    } else if state.installed.contains_key(&release.id) {
                        "Activate"
                    } else {
                        "Install & activate"
                    };
                    engine = engine.push(
                        row![
                            text(release.id).width(Fill),
                            chip(
                                label,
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
            Err(e) => engine = engine.push(text(e.message()).color(AMBER)),
        }
        for build in &check.report.umu_caps.proton_builds {
            engine = engine.push(
                text(format!("Discovered  ·  {}", build.name))
                    .size(14)
                    .color(MUTED),
            );
        }
        match &check.snapshots {
            Err(e) => maintenance = maintenance.push(text(e.message()).color(AMBER)),
            Ok(list) if list.is_empty() => {
                maintenance = maintenance.push(text("No snapshots yet.").color(MUTED))
            }
            Ok(list) => {
                for (i, meta) in list.iter().enumerate() {
                    let mut item = row![
                        text(format!(
                            "{}  ·  {} files",
                            meta.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
                            meta.files.len()
                        ))
                        .width(Fill)
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if s.restore == Some(i) {
                        maintenance = maintenance.push(text("Replace registry and metadata in the selected game folder with this snapshot?").color(AMBER));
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
                heading("Proton troubleshooting", 18),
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
