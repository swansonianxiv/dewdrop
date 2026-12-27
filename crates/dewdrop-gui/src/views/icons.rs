use crate::app::Message;
use iced::{
    Color, Element,
    widget::{svg, svg::Handle},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Settings,
    Diagnostics,
    Uninstall,
    Setup,
    Play,
    Check,
    Alert,
    Info,
    Notice,
    Folder,
    Refresh,
    Book,
    ArrowLeft,
    Shield,
    ChevronDown,
    ChevronRight,
    ExternalLink,
}

impl Icon {
    const fn bytes(self) -> &'static [u8] {
        // Original 16x16 stroke icons tinted at render time via svg::Style.
        match self {
            Self::Home => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 7.5 8 2.5l6 5"/><path d="M3.5 6.8V13a.5.5 0 0 0 .5.5h8a.5.5 0 0 0 .5-.5V6.8"/><path d="M6.5 13.5V9.5h3v4"/></svg>"##
            }
            Self::Settings => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 4h4m3 0h4M2.5 8h7m3 0h1M2.5 12h2m3 0h6"/><circle cx="8" cy="4" r="1.5"/><circle cx="11" cy="8" r="1.5"/><circle cx="6" cy="12" r="1.5"/></svg>"##
            }
            Self::Diagnostics => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M1.5 8.5h3l1.75-4.5 3.5 8 1.75-3.5h3"/></svg>"##
            }
            Self::Uninstall => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 4.5h11"/><path d="M5.5 4.5V3a.5.5 0 0 1 .5-.5h4a.5.5 0 0 1 .5.5v1.5"/><path d="M4 4.5l.7 8.5a.5.5 0 0 0 .5.5h5.6a.5.5 0 0 0 .5-.5l.7-8.5"/><path d="M6.75 7.25v3.5m2.5-3.5v3.5"/></svg>"##
            }
            Self::Setup => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6"/><path d="m10.5 5.5-1.4 3.6-3.6 1.4 1.4-3.6 3.6-1.4Z"/></svg>"##
            }
            Self::Play => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="#FFFFFF"><path d="M4.5 2.75 13 8l-8.5 5.25Z"/></svg>"##
            }
            Self::Check => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#FFFFFF" d="M2.5 8.5 6 12l7.5-7.5-1.5-1.5L6 9 4 7Z"/></svg>"##
            }
            Self::Alert => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.5 14 13H2L8 2.5Z"/><path d="M8 6.5v3"/><circle cx="8" cy="11.3" r="0.35" fill="#FFFFFF"/></svg>"##
            }
            Self::Notice => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6"/><path d="M8 5v3.5"/><circle cx="8" cy="10.8" r="0.35" fill="#FFFFFF"/></svg>"##
            }
            Self::Info => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6"/><path d="M8 7.5v3.5"/><circle cx="8" cy="5.2" r="0.35" fill="#FFFFFF"/></svg>"##
            }
            Self::Folder => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5A1 1 0 0 1 3 3.5h3.1l1.4 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4.5Z"/></svg>"##
            }
            Self::Refresh => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M13 7.5A5 5 0 0 0 4.2 4.3L2.5 6"/><path d="M2.5 3.2V6h2.8"/><path d="M3 8.5a5 5 0 0 0 8.8 3.2l1.7-1.7"/><path d="M13.5 12.8V10h-2.8"/></svg>"##
            }
            Self::Book => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4.2C6.8 3.3 4.8 3 2.5 3.2V12c2.3-.2 4.3.1 5.5 1 1.2-.9 3.2-1.2 5.5-1V3.2C11.2 3 9.2 3.3 8 4.2Z"/><path d="M8 4.2V13"/></svg>"##
            }
            Self::ArrowLeft => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M13 8H3.5"/><path d="m7.5 4-4 4 4 4"/></svg>"##
            }
            Self::Shield => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2 13 4v3.8c0 3.2-2.1 5.4-5 6.4-2.9-1-5-3.2-5-6.4V4l5-2Z"/><path d="m5.8 8 1.6 1.6 3-3.2"/></svg>"##
            }
            Self::ChevronDown => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m4 6 4 4 4-4"/></svg>"##
            }
            Self::ChevronRight => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m6 4 4 4-4 4"/></svg>"##
            }
            Self::ExternalLink => {
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 3h3.5v3.5"/><path d="M13 3 7.5 8.5"/><path d="M11 9.5V12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h2.5"/></svg>"##
            }
        }
    }
}

pub fn icon<'a>(kind: Icon, tint: Color, size: u32) -> Element<'a, Message> {
    svg(Handle::from_memory(kind.bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(tint) })
        .into()
}
