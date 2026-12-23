use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum ButtonKind {
    #[default]
    Primary,
    Secondary,
    Danger,
    Warning,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum ButtonSize {
    #[default]
    Regular,
    Small,
}

fn button_classes(kind: ButtonKind, size: ButtonSize, class: &str) -> String {
    let color = match kind {
        ButtonKind::Primary => "bg-sun shadow-sun-e",
        ButtonKind::Secondary => "bg-lilac shadow-lilac-e",
        ButtonKind::Danger => "bg-danger shadow-danger-edge",
        ButtonKind::Warning => "bg-warn shadow-sun-e",
    };
    let dimensions = match size {
        ButtonSize::Regular => "min-h-12 px-5 rounded-lg",
        ButtonSize::Small => "min-h-10 px-3 rounded-sm text-sm",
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
    #[props(default)] kind: ButtonKind,
    #[props(default)] size: ButtonSize,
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
    #[props(default)] kind: ButtonKind,
    #[props(default)] size: ButtonSize,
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

    #[test]
    fn kind_and_size_are_independent_of_form_behavior() {
        let html = render_element(rsx! {
            Button {
                kind: ButtonKind::Danger,
                size: ButtonSize::Small,
                r#type: "submit",
                disabled: true,
                "Delete"
            }
        });
        assert!(html.contains(r#"type="submit""#));
        assert!(html.contains(" disabled="));
        assert!(html.contains("bg-danger"));
        assert!(html.contains("min-h-10"));
    }

    #[test]
    fn styled_links_keep_their_destinations_and_accessible_names() {
        #[derive(Clone, Routable)]
        enum TestRoute {
            #[route("/")]
            Links {},
        }

        #[component]
        fn Links() -> Element {
            rsx! {
                ButtonLink {
                    to: crate::Route::Accounts {},
                    kind: ButtonKind::Secondary,
                    size: ButtonSize::Small,
                    aria_label: "View accounts",
                    "View"
                }
                ButtonLink {
                    to: NavigationTarget::External("/auth/oidc/example/start".into()),
                    "Sign in"
                }
            }
        }

        let mut dom = VirtualDom::new(|| rsx! { Router::<TestRoute> {} });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains(r#"href="/accounts""#));
        assert!(html.contains(r#"aria-label="View accounts""#));
        assert!(html.contains("bg-lilac"));
        assert!(html.contains("min-h-10"));
        assert!(html.contains(r#"href="/auth/oidc/example/start""#));
    }
}
