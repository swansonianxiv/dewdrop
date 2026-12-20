use crate::{
    app::{Job, Message, Picker, Setup},
    theme::*,
};
use dqxpenguin_core::{
    Result,
    config::ProfileConfig,
    diagnostics::{
        DiagnosticExportFormat as Format, DiagnosticReport, collect_diagnostics,
        format_json_preview, format_text_preview,
    },
    host_env::SandboxKind,
    runtime::{ProcessRunner, RuntimeState},
};
use iced::{
    Element, Fill, Font,
    widget::{column, row, space, text},
};

#[derive(Debug)]
pub struct Preview {
    pub report: DiagnosticReport,
    text: String,
    json: String,
}

impl Preview {
    pub fn collect(
        profile: &ProfileConfig,
        state: &RuntimeState,
        runner: &dyn ProcessRunner,
    ) -> Result<Self> {
        let report = collect_diagnostics(profile, state, SandboxKind::detect(), runner)?;
        Ok(Self {
            text: format_text_preview(&report),
            json: format_json_preview(&report)?,
            report,
        })
    }

    pub fn contents(&self, format: Format) -> &str {
        match format {
            Format::Text => &self.text,
            Format::Json => &self.json,
        }
    }
}

pub fn view(s: &Setup) -> Element<'_, Message> {
    let tab = |label, format| {
        chip(
            label,
            s.format == format,
            (!s.busy()).then_some(Message::Format(format)),
        )
    };
    let notice = "Review before sharing. This report includes hardware, software versions and whether local saves exist. It excludes login details, cookies and logs. Nothing is uploaded.";
    let mut body = column![
        callout(text(notice), BLUE),
        row![
            action("Generate / Refresh Preview", s.start(Job::Preview), true),
            space().width(Fill),
            tab("Text", Format::Text),
            tab("JSON", Format::Json),
            action(
                "Save Report…",
                s.allowed(Job::Export)
                    .then_some(Message::Browse(Picker::Report(s.format))),
                false
            )
        ]
        .align_y(iced::Center)
        .spacing(8)
    ]
    .spacing(16);
    if let Some(preview) = &s.preview {
        body = body.push(
            panel(
                text(preview.contents(s.format))
                    .font(Font::MONOSPACE)
                    .size(14)
                    .wrapping(text::Wrapping::WordOrGlyph),
                INSET,
                LINE,
            )
            .padding(16)
            .width(Fill),
        );
    }
    body.into()
}
