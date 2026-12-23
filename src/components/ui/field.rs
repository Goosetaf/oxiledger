use dioxus::prelude::*;

#[component]
pub fn Field(label: String, r#for: Option<String>, children: Element) -> Element {
    rsx! {
        div { class: "flex min-w-0 flex-col gap-1.5",
            if let Some(id) = r#for {
                label { class: "text-sm font-medium text-t2", r#for: id, "{label}" }
            } else {
                span { class: "text-sm font-medium text-t2", "{label}" }
            }
            {children}
        }
    }
}
