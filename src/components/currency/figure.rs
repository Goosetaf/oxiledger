use crate::models::currency::Money;
use dioxus::prelude::*;

#[component]
pub fn AmountFigure(amount: Money) -> Element {
    let parts = amount.figure_parts();

    rsx! {
        p { class: "font-figures text-figure leading-none font-extrabold tracking-tight wrap-anywhere max-phone:text-[min(2.75rem,11.25vw)]",
            span { class: "sr-only", "{amount}" }
            span { aria_hidden: "true",
                "{parts.sign}"
                if let Some(prefix) = parts.prefix {
                    span { class: "text-[.4em] font-bold tracking-normal text-t3", "{prefix}" }
                }
                "{parts.whole}"
                span { class: "text-[.5em] font-bold whitespace-nowrap text-t2", "{parts.decimals}" }
                if let Some(suffix) = parts.suffix {
                    span { class: "text-[.4em] font-bold tracking-normal text-t3", "{suffix}" }
                }
            }
        }
    }
}
