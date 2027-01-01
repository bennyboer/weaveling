use leptos::prelude::*;
use leptos::{IntoView, view};

#[derive(Clone, Copy)]
pub enum Icon {
    Open,
    Closed,
    Grip,
    Earlier,
    Later,
    Promote,
    Demote,
    Remove,
    Scene,
    Hollow,
    Plus,
    Quill,
    Idea,
    Section,
    Flash,
    More,
    Ellipsis,
    Saved,
    Saving,
    PullOut,
    PushIn,
    Settings,
    Cogwheel,
    UnfoldAll,
    FoldAll,
    Focus,
    People,
    Bell,
    Share,
    Trash,
    Home,
    Key,
    Person,
    Shield,
    Archive,
    Blocked,
    SignOut,
    Bold,
    Italic,
    Quote,
    ClearFormatting,
    Link,
    Comment,
    Reply,
    OpenPage,
    Back,
    Copied,
    Book,
    Clock,
    Remark,
    Watch,
    Chevron,
    Info,
    Reload,
    Undo,
    Redo,
}

impl Icon {
    /// The lines the icon is drawn with, as an SVG path on a grid of 24.
    #[expect(
        clippy::too_many_lines,
        reason = "one path for each icon, read as a table"
    )]
    fn drawn(self) -> &'static str {
        match self {
            Icon::Open => "m6 9 6 6 6-6",
            Icon::Closed => "m9 18 6-6-6-6",
            Icon::Grip => "M9 5h.01M9 12h.01M9 19h.01M15 5h.01M15 12h.01M15 19h.01",
            Icon::Earlier => "M12 19V5M5 12l7-7 7 7",
            Icon::Later => "M12 5v14M19 12l-7 7-7-7",
            Icon::Promote => "m15 18-6-6 6-6",
            Icon::Demote => "m9 18 6-6-6-6",
            Icon::Remove => "M18 6 6 18M6 6l12 12",
            Icon::Scene => "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6",
            Icon::Hollow => "M12 8v4M12 16h.01",
            Icon::Info => "M12 11v5M12 8h.01",
            Icon::Reload => "M21 12a9 9 0 1 1-3-6.7L21 8M21 3v5h-5",
            Icon::Undo => "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11",
            Icon::Redo => "m15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13",
            Icon::Plus => "M12 5v14M5 12h14",
            Icon::Quill => "M17.25 2.25 21.75 6.75 8.25 20.25 2.25 21.75 3.75 15.75z",
            Icon::Idea => "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.5 10.9V16h7v-2.1A6 6 0 0 0 12 3z",
            Icon::Section => "M4 6h16M8 12h12M8 18h12",
            Icon::Flash => "M13 2 3 14h9l-1 8 10-12h-9z",
            Icon::More => "M12 5h.01M12 12h.01M12 19h.01",
            Icon::Ellipsis => "M5 12h.01M12 12h.01M19 12h.01",
            Icon::Saved => "M20 6 9 17l-5-5",
            Icon::PullOut => "m15 18-6-6 6-6",
            Icon::PushIn => "m9 18 6-6-6-6",
            Icon::Settings => {
                "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"
            }
            Icon::Focus => {
                "M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
            }
            Icon::Share => {
                "M12.5 8a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0zM2.5 20c.8-3.6 3.4-5.5 6.5-5.5s5.7 1.9 6.5 5.5M18 8v6M15 11h6"
            }
            Icon::Watch => {
                "M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
            }
            Icon::Bell => "M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9M10.3 21a1.94 1.94 0 0 0 3.4 0",
            Icon::Home => "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z",
            Icon::Key => {
                "M9 2h6a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM12 6h.01M10 17h4"
            }
            Icon::Trash => {
                "M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2M10 11v6M14 11v6"
            }
            Icon::Person => {
                "M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2M12 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8z"
            }
            Icon::Shield => {
                "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"
            }
            Icon::Archive => "M21 8v13H3V8M1 3h22v5H1zM10 12h4",
            Icon::Blocked => "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0zM4.93 4.93l14.14 14.14",
            Icon::Bold => "M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8",
            Icon::Italic => "M19 4h-9M14 20H5M15 4 9 20",
            Icon::Quote => "M7 7h3v4c0 2.5-1 4-3 5M15 7h3v4c0 2.5-1 4-3 5",
            Icon::ClearFormatting => "M4 7V4h16v3M5 20h6M13 4 8 20M15 15l5 5M20 15l-5 5",
            Icon::Link => {
                "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"
            }
            Icon::Comment => "M21 12a8 8 0 0 1-11.6 7.1L4 20l1-4.6A8 8 0 1 1 21 12z",
            Icon::Reply => "m9 17-5-5 5-5M20 18v-2a4 4 0 0 0-4-4H4",
            Icon::Back => "m15 18-6-6 6-6",
            Icon::Copied => "M20 6 9 17l-5-5",
            Icon::Chevron => "m6 9 6 6 6-6",
            Icon::Remark => "M9 3h6M10 3v6l-3 4h10l-3-4V3M12 13v8",
            Icon::Clock => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
            Icon::Book => {
                "M4 5.5A1.5 1.5 0 0 1 5.5 4H11v16H5.5A1.5 1.5 0 0 1 4 18.5zM20 5.5A1.5 1.5 0 0 0 18.5 4H13v16h5.5a1.5 1.5 0 0 0 1.5-1.5z"
            }
            Icon::OpenPage => {
                "M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"
            }
            Icon::SignOut => "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9",
            Icon::UnfoldAll => "m7 15 5 5 5-5M7 9l5-5 5 5",
            Icon::FoldAll => "m7 20 5-5 5 5M7 4l5 5 5-5",
            Icon::Cogwheel => {
                "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2zM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
            }
            Icon::People => {
                "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"
            }
            Icon::Saving => {
                "M5 22h14M5 2h14M17 22v-4.17a2 2 0 0 0-.59-1.42L12 12l-4.41 4.41A2 2 0 0 0 7 17.83V22M7 2v4.17a2 2 0 0 0 .59 1.42L12 12l4.41-4.41A2 2 0 0 0 17 6.17V2"
            }
        }
    }
}

pub fn mark(icon: Icon) -> impl IntoView {
    let drawn = icon.drawn();
    let ringed = matches!(icon, Icon::Hollow | Icon::Info);

    view! {
        <svg
            width="15"
            height="15"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
        >
            {ringed.then(|| view! { <circle cx="12" cy="12" r="9"></circle> })}
            <path d=drawn></path>
        </svg>
    }
}
