use super::notice_with_help;
use crate::{
    app::{HelpTopic, Job, Message, Screen, Setup},
    theme::*,
};
use iced::{
    Element, Fill,
    widget::{column, row, space, text},
};

pub fn view(s: &Setup) -> Element<'_, Message> {
    let mut body = column![card(
        column![
            heading(format!("Game folder  ·  {}", s.name()), 18),
            text(s.profile().prefix_dir.display().to_string())
                .wrapping(text::Wrapping::WordOrGlyph)
                .color(MUTED),
        ]
        .spacing(8)
    )]
    .spacing(16);
    if let Some(saves) = s.check.as_ref().and_then(|c| c.report.easy_play.as_ref()) {
        let mut warning = column![
            heading(
                format!("Easy Play data found ({} files)", saves.file_count),
                18
            ),
            notice_with_help(
                "Deleting this folder permanently erases unregistered Easy Play characters. Metadata snapshots do not include saves.",
                RED,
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
        return body.push(callout(
            text("This folder is external. DQXPenguin only deletes managed game folders to protect other files."),
            AMBER,
        )).into();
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
        return body.push(text("No managed game folder to remove.")).into();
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
    } else {
        row![
            danger("Review Removal", s.can_arm().then_some(Message::ArmDelete)),
            space().width(Fill),
            cancel
        ]
    };
    let title = if s.armed {
        "Permanently delete this entire folder?"
    } else {
        "Remove game and local data"
    };
    let warning = "All files in this folder will be deleted, including the game, translation tools and local saves. Unregistered Easy Play characters will be lost forever. This cannot be undone.";
    body.push(callout(
        column![heading(title, 19), text(warning), controls].spacing(12),
        RED,
    ))
    .into()
}
