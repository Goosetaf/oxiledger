use crate::models::currency::Money;
use dioxus::prelude::*;

#[component]
pub fn AmountFigure(amount: Money) -> Element {
    let formatted = amount.format_amount();
    let (whole, decimals) = formatted.split_at(formatted.find(',').unwrap_or(formatted.len()));

    rsx! {
        p { class: "font-figures text-figure leading-none font-extrabold tracking-tight wrap-anywhere max-phone:text-[2.75rem]",
            span { class: "sr-only", "{amount}" }
            span { aria_hidden: "true",
                "{whole}"
                span { class: "text-[.5em] font-bold whitespace-nowrap text-t2", "{decimals}" }
                " "
                span { class: "text-[.4em] font-bold tracking-normal text-t3", "{amount.currency}" }
            }
        }
    }
}
