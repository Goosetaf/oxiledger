use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Kind {
    #[default]
    Primary,
    Secondary,
    Danger,
    Warning,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Size {
    #[default]
    Regular,
    Small,
}

fn button_classes(kind: Kind, size: Size, class: &str) -> String {
    let color = match kind {
        Kind::Primary => "bg-sun shadow-sun-e",
        Kind::Secondary => "bg-lilac shadow-lilac-e",
        Kind::Danger => "bg-danger shadow-danger-edge",
        Kind::Warning => "bg-warn shadow-sun-e",
    };
    let dimensions = match size {
        Size::Regular => "min-h-12 px-5 rounded-lg",
        Size::Small => "min-h-10 px-3 rounded-sm text-sm",
    };
    format!(
        "inline-flex max-w-full items-center justify-center gap-2 mb-1 py-1.5 text-center \
         font-semibold leading-tight text-dk wrap-break-word cursor-pointer shadow-button \
         transition duration-300 ease-spring hover:brightness-105 \
         active:translate-y-0.75 active:shadow-pressed active:duration-75 \
         disabled:pointer-events-none disabled:opacity-55 disabled:shadow-none {color} {dimensions} {class}"
    )
}

#[component]
pub fn Button(
    #[props(default)] kind: Kind,
    #[props(default)] size: Size,
    #[props(default)] class: String,
    #[props(default = "button".to_string())] r#type: String,
    #[props(default)] disabled: bool,
    aria_label: Option<String>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    rsx! {
        button {
            class: button_classes(kind, size, &class),
            r#type,
            disabled,
            aria_label,
            onclick: move |event| {
                if let Some(callback) = onclick {
                    callback.call(event);
                }
            },
            {children}
        }
    }
}

#[component]
pub fn ButtonLink(
    #[props(into)] to: NavigationTarget<crate::Route>,
    #[props(default)] kind: Kind,
    #[props(default)] size: Size,
    #[props(default)] class: String,
    aria_label: Option<String>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    rsx! {
        Link {
            to,
            class: button_classes(kind, size, &class),
            aria_label,
            onclick: move |event| {
                if let Some(callback) = onclick {
                    callback.call(event);
                }
            },
            {children}
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use dioxus::ssr::render_element;

    #[test]
    fn layout_classes_preserve_the_default_button_style_and_type() {
        let html = render_element(rsx! {
            Button { class: "w-full", "Add line" }
        });
        assert!(html.contains(r#"type="button""#));
        assert!(html.contains("bg-sun"));
        assert!(html.contains("min-h-12"));
        assert!(html.contains(" w-full"));
    }
}
