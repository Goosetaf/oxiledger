use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Primary,
    Secondary,
    Danger,
    Warning,
}

impl Action {
    fn classes(self, size: &str) -> String {
        let color = match self {
            Self::Primary => "bg-sun shadow-sun-e",
            Self::Secondary => "bg-lilac shadow-lilac-e",
            Self::Danger => "bg-danger shadow-danger-edge",
            Self::Warning => "bg-warn shadow-sun-e",
        };
        format!(
            "inline-flex max-w-full items-center justify-center gap-2 mb-1 py-1.5 text-center \
             font-semibold leading-tight text-dk wrap-break-word cursor-pointer shadow-button \
             transition duration-300 ease-spring hover:brightness-105 \
             active:translate-y-0.75 active:shadow-pressed active:duration-75 \
             disabled:pointer-events-none disabled:opacity-55 disabled:shadow-none {color} {size}"
        )
    }

    pub fn regular(self) -> String {
        self.classes("min-h-12 px-5 rounded-lg")
    }

    pub fn small(self) -> String {
        self.classes("min-h-10 px-3 rounded-sm text-sm")
    }
}

#[component]
pub fn Button(
    class: Option<String>,
    r#type: Option<String>,
    disabled: Option<bool>,
    aria_label: Option<String>,
    onclick: Option<Callback<Event<MouseData>>>,
    children: Element,
) -> Element {
    let classes = class.unwrap_or_else(|| Action::Primary.regular());

    rsx! {
        button {
            class: "{classes}",
            r#type: r#type.as_deref().unwrap_or("button"),
            disabled: disabled.unwrap_or(false),
            aria_label: aria_label.as_deref(),
            onclick: move |event| {
                if let Some(callback) = onclick {
                    callback.call(event);
                }
            },
            {children}
        }
    }
}
