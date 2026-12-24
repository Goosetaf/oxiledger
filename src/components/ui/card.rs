use super::Heading;
use dioxus::prelude::*;

#[component]
pub fn Card(title: Option<String>, #[props(default)] class: String, children: Element) -> Element {
    rsx! {
        section { class: "flex min-w-0 flex-col gap-4 rounded-card bg-s1 px-4 py-5 tablet:p-6 {class}",
            if let Some(title) = title {
                Heading { class: "mb-4", "{title}" }
            }
            {children}
        }
    }
}
