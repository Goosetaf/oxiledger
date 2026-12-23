use dioxus::prelude::*;

#[component]
pub fn EmptyState(title: Option<String>, description: String, children: Element) -> Element {
    rsx! {
        div { class: "flex min-w-0 flex-col items-center gap-3 rounded-card bg-s1 px-4 py-6 text-center",
            if let Some(title) = title {
                div { class: "grid size-14 place-items-center rounded-lg bg-s2 text-xl text-sun", aria_hidden: "true", "+" }
                h3 { class: "text-xl font-bold leading-tight wrap-anywhere", "{title}" }
            }
            p { class: "text-t2", "{description}" }
            {children}
        }
    }
}
