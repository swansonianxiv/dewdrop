use super::icons::{self, Icon};
use crate::app::{Job, Message, Picker, Setup};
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
    Center, Element, Fill, Font,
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
    let t = s.style();
    let tab = |name, format| {
        t.chip(
            name,
            s.format == format,
            (!s.busy()).then_some(Message::Format(format)),
        )
    };
    let notice = "Review before sharing. This report includes hardware, software versions, and whether local saves exist. Nothing is uploaded automatically.";
    let mut body = column![
        t.callout(
            row![
                icons::icon(Icon::Shield, t.gold, 16),
                text(notice).size(13).color(t.ivory).width(Fill),
            ]
            .spacing(12)
            .align_y(Center),
            t.gold,
        ),
        row![
            t.action(
                if s.preview.is_some() {
                    "Refresh Preview"
                } else {
                    "Generate Preview"
                },
                s.start(Job::Preview),
                true,
            ),
            space().width(Fill),
            tab("Text", Format::Text),
            tab("JSON", Format::Json),
            t.action(
                "Save Report…",
                s.allowed(Job::Export)
                    .then_some(Message::Browse(Picker::Report(s.format))),
                false
            )
        ]
        .align_y(Center)
        .spacing(8)
    ]
    .spacing(16);

    if let Some(preview) = &s.preview {
        let contents = preview.contents(s.format);
        let fmt_name = match s.format {
            Format::Text => "Text",
            Format::Json => "JSON",
        };
        let line_count = contents.lines().count();
        body = body
            .push(
                t.mono(format!("Preview — {fmt_name} ({line_count} lines)"), 12)
                    .color(t.muted),
            )
            .push(
                t.panel(
                    text(contents)
                        .font(Font::MONOSPACE)
                        .size(13)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    t.inset,
                    t.line,
                )
                .padding(16)
                .width(Fill),
            );
    } else {
        let bullet_list = |title, kind, tint, items: &[&str]| {
            let mut col = column![
                row![icons::icon(kind, tint, 16), t.heading(title, 16)]
                    .spacing(8)
                    .align_y(Center)
            ]
            .spacing(8)
            .width(Fill);
            for item in items {
                col = col.push(text(format!("• {item}")).size(13).color(t.muted));
            }
            col
        };
        body = body.push(
            t.card(
                column![
                    row![
                        bullet_list(
                            "Included in report",
                            Icon::Check,
                            t.green,
                            &[
                                "Linux OS and graphics hardware",
                                "Compatibility engine and versions",
                                "Game and DQXClarity install status",
                                "Sanitized error categories and exit codes",
                                "Easy Play save count only",
                            ],
                        ),
                        bullet_list(
                            "Never included",
                            Icon::Shield,
                            t.gold,
                            &[
                                "Square Enix logins or passwords",
                                "DQXClarity API keys or user_settings.ini",
                                "Cookies, tokens, or IP addresses",
                                "Home paths or Linux username",
                                "Raw Proton logs",
                            ],
                        ),
                    ]
                    .spacing(24),
                    t.subtle_divider(),
                    text("Click Generate Preview above to review the exact report before saving")
                        .size(13)
                        .color(t.muted),
                ]
                .spacing(16),
            ),
        );
    }
    body.into()
}
