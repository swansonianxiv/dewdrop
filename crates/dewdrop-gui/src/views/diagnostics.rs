use super::icons::{self, Icon};
use crate::app::{Job, Message, Picker, Setup};
use dewdrop_core::{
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
    Center, Element, Fill,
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
        t.segmented_tab(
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
                t.body(notice, 13).color(t.ivory).width(Fill),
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
            t.segmented_bar(row![tab("Text", Format::Text), tab("JSON", Format::Json)].spacing(4)),
            t.action(
                "Save Report…",
                s.allowed(Job::Export)
                    .then_some(Message::Browse(Picker::Report(s.format))),
                false
            )
        ]
        .align_y(Center)
        .spacing(10)
    ]
    .spacing(16);

    if let Some(preview) = &s.preview {
        let contents = preview.contents(s.format);
        let fmt_name = match s.format {
            Format::Text => "Text",
            Format::Json => "JSON",
        };
        let line_count = contents.lines().count();
        body = body.push(
            t.card(
                column![
                    row![
                        t.heading("Report preview", 16).width(Fill),
                        t.badge(format!("{fmt_name} · {line_count} lines"), t.gold),
                    ]
                    .spacing(12)
                    .align_y(Center),
                    t.panel(
                        t.mono(contents, 13).wrapping(text::Wrapping::WordOrGlyph),
                        t.inset,
                        t.line,
                    )
                    .padding(14)
                    .width(Fill),
                ]
                .spacing(12),
            ),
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
                col = col.push(t.body(format!("• {item}"), 13).color(t.muted));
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
                    t.body(
                        "Click Generate Preview above to review the exact report before saving.",
                        13
                    )
                    .color(t.muted),
                ]
                .spacing(16),
            ),
        );
    }
    body.into()
}
