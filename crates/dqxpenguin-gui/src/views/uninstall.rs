use super::{
    icons::{self, Icon},
    inset_help,
};
use crate::{
    app::{HelpTopic, Job, Message, Screen, Setup},
    theme::*,
};
use iced::{
    Center, Element, Fill,
    widget::{column, row, space, text},
};

pub fn view(s: &Setup) -> Element<'_, Message> {
    let mut body = column![card(
        column![
            row![
                icons::icon(Icon::Folder, BLUE_LIGHT, 16),
                heading(format!("Game folder · {}", s.name()), 16),
            ]
            .spacing(8)
            .align_y(Center),
            text(s.profile().prefix_dir.display().to_string())
                .size(13)
                .wrapping(text::Wrapping::WordOrGlyph)
                .color(MUTED),
            subtle_divider(),
            text(
                "Removed: game files, compatibility folder, isolated DQXClarity, and local Easy Play saves in this folder."
            )
            .size(13)
            .color(MUTED),
            text(
                "Kept safe: DQXPenguin itself, your saved launcher settings, and any folders outside this path."
            )
            .size(13)
            .color(MUTED),
        ]
        .spacing(8)
    )]
    .spacing(16);

    if let Some(saves) = s.check.as_ref().and_then(|c| c.report.easy_play.as_ref()) {
        let count_label = if saves.file_count == 1 {
            "1 file".to_string()
        } else {
            format!("{} files", saves.file_count)
        };
        let mut warning = column![
            row![
                icons::icon(Icon::Alert, RED, 16),
                heading(format!("Easy Play data found ({count_label})"), 16),
            ]
            .spacing(8)
            .align_y(Center),
            inset_help(
                "Deleting this folder permanently erases unregistered Easy Play characters. Metadata snapshots do not include saves.",
                HelpTopic::EasyPlay,
                s.expanded_help,
            ),
        ]
        .spacing(12);
        if s.managed() {
            warning = warning.push(switch(
                "I accept permanent loss of my Easy Play characters",
                "Required before removal",
                s.accept_loss,
                (!s.busy()).then_some(Message::AcceptLoss),
            ));
        }
        body = body.push(callout(warning, RED));
    }

    if !s.managed() {
        return body
            .push(callout(
                row![
                    icons::icon(Icon::Alert, AMBER, 16),
                    text(
                        "This folder is external. DQXPenguin only deletes managed game folders to protect other files."
                    )
                    .size(13)
                    .color(IVORY)
                    .width(Fill),
                ]
                .spacing(12)
                .align_y(Center),
                AMBER,
            ))
            .into();
    }

    let Some(check) = &s.check else {
        return body
            .push(action(
                "Refresh Status",
                (!s.busy()).then_some(Message::Scan),
                false,
            ))
            .into();
    };
    if !check.prefix_exists {
        return body
            .push(
                text("No managed game folder to remove.")
                    .size(14)
                    .color(MUTED),
            )
            .into();
    }

    // Keep confirmation away from the first click, even on a double tap.
    let cancel = action(
        "Cancel",
        (!s.busy()).then_some(Message::Screen(Screen::Home)),
        false,
    );
    let controls = if s.armed {
        row![
            cancel,
            space().width(Fill),
            danger("Confirm Permanent Deletion", s.start(Job::Delete))
        ]
        .align_y(Center)
    } else {
        row![
            danger("Review Removal", s.can_arm().then_some(Message::ArmDelete)),
            space().width(Fill),
            cancel
        ]
        .align_y(Center)
    };
    let title = if s.armed {
        "Permanently delete this entire folder?"
    } else {
        "Remove game and local data"
    };
    let warning = "All files in this folder will be deleted, including the game, translation tools, and local saves. Unregistered Easy Play characters will be lost forever. This cannot be undone.";
    body.push(callout(
        column![
            heading(title, 16),
            text(warning).size(13).color(IVORY),
            controls
        ]
        .spacing(12),
        RED,
    ))
    .into()
}
