use dioxus::prelude::*;

#[component]
pub fn Facts(children: Element) -> Element {
    rsx! {
        dl { class: "grid grid-cols-[repeat(auto-fit,minmax(9rem,1fr))] gap-x-6 gap-y-5 max-phone:grid-cols-2 max-phone:gap-4",
            {children}
        }
    }
}

#[component]
pub fn Fact(label: String, caption: Option<String>, children: Element) -> Element {
    rsx! {
        div { class: "min-w-0",
            dt { class: "text-sm font-medium text-t2", "{label}" }
            dd { class: "mt-1 font-figures text-lg leading-tight font-semibold tabular-nums wrap-anywhere",
                {children}
                if let Some(caption) = caption {
                    small { class: "mt-1 block font-body text-xs font-medium text-t3", "{caption}" }
                }
            }
        }
    }
}
