use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Dashboard,
    Ledger,
    Transactions,
    Accounts,
    Bank,
    Add,
    Edit,
    Delete,
    Close,
    Chevron,
    Lock,
    Sync,
    Link,
    Check,
    Alert,
    Archive,
    Restore,
    Import,
}

const TONE: &str = ".28";

impl Kind {
    fn shapes(self) -> Element {
        match self {
            Self::Ledger => rsx! {
                path { d: "M3 5.5C6 4 9 4 12 6v14c-3-2-6-2-9-.5zM21 5.5C18 4 15 4 12 6v14c3-2 6-2 9-.5z" }
            },
            Self::Dashboard => rsx! {
                rect { fill: "currentColor", fill_opacity: TONE, x: "3", y: "9", width: "14", height: "11", rx: "2.5" }
                rect { x: "7", y: "4", width: "14", height: "11", rx: "2.5" }
            },
            Self::Transactions => rsx! {
                rect { fill: "currentColor", fill_opacity: TONE, x: "3.5", y: "3.5", width: "17", height: "17", rx: "4" }
                path { d: "M8 9h8M8 12.5h8M8 16h5" }
            },
            Self::Accounts => rsx! {
                path { fill: "currentColor", fill_opacity: TONE, d: "M12 3.5 20.5 8 12 12.5 3.5 8z" }
                path { d: "M3.5 12l8.5 4.5 8.5-4.5M3.5 16l8.5 4.5 8.5-4.5" }
            },
            Self::Bank => rsx! {
                path { fill: "currentColor", fill_opacity: TONE, d: "M3.5 9 12 4.5 20.5 9z" }
                path { d: "M6 12v5M10 12v5M14 12v5M18 12v5M4 20h16" }
            },
            Self::Add => rsx! {
                path { d: "M12 5v14M5 12h14" }
            },
            Self::Edit => rsx! {
                path { fill: "currentColor", fill_opacity: TONE, d: "M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16z" }
                path { d: "M13.5 6.5l4 4" }
            },
            Self::Delete => rsx! {
                path { fill: "currentColor", fill_opacity: TONE, d: "M6.5 7.5h11l-1 12.5h-9z" }
                path { d: "M4 7.5h16M9.5 7V4.5h5V7" }
            },
            Self::Close => rsx! {
                path { d: "M7 7l10 10M17 7 7 17" }
            },
            Self::Chevron => rsx! {
                path { d: "m7 10 5 5 5-5" }
            },
            Self::Lock => rsx! {
                rect { fill: "currentColor", fill_opacity: TONE, x: "5", y: "10.5", width: "14", height: "10", rx: "3" }
                path { d: "M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" }
            },
            Self::Sync => rsx! {
                path { d: "M19.5 10.5A7.7 7.7 0 0 0 6 7.4L4.5 9M4.5 4.5V9H9M4.5 13.5A7.7 7.7 0 0 0 18 16.6l1.5-1.6M19.5 19.5V15H15" }
            },
            Self::Link => rsx! {
                path { d: "m10 14 4-4M9 10.5l-2.3 2.3a3.3 3.3 0 0 0 4.7 4.7l2.3-2.3M15 13.5l2.3-2.3a3.3 3.3 0 0 0-4.7-4.7L10.3 8.8" }
            },
            Self::Check => rsx! {
                circle { fill: "currentColor", fill_opacity: TONE, cx: "12", cy: "12", r: "9" }
                path { d: "m8 12.3 2.8 2.8 5.4-5.6" }
            },
            Self::Alert => rsx! {
                circle { fill: "currentColor", fill_opacity: TONE, cx: "12", cy: "12", r: "9" }
                path { d: "M12 7.5v5.5M12 16.5h.01" }
            },
            Self::Archive => rsx! {
                path { fill: "currentColor", fill_opacity: TONE, d: "M4.5 9v9.5A1.5 1.5 0 0 0 6 20h12a1.5 1.5 0 0 0 1.5-1.5V9" }
                rect { x: "3", y: "4.5", width: "18", height: "4.5", rx: "1.5" }
                path { d: "M10 13h4" }
            },
            Self::Restore => rsx! {
                path { d: "M4.5 12a7.5 7.5 0 1 0 2.3-5.4L4.5 9M4.5 4.5V9H9" }
            },
            Self::Import => rsx! {
                path { d: "M12 4v10M7.5 9.5 12 14l4.5-4.5M4 15v3.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V15" }
            },
        }
    }
}

#[component]
pub fn Icon(kind: Kind, #[props(default = "size-5.5".to_string())] class: String) -> Element {
    rsx! {
        svg {
            class: "shrink-0 {class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            {kind.shapes()}
        }
    }
}
