use crate::models::currency::iso_currencies;
use dioxus::prelude::*;

#[component]
pub fn CurrencyDatalist(id: &'static str) -> Element {
    rsx! {
        datalist { id: "{id}",
            for curr in iso_currencies() {
                option { value: "{curr.code}", "{curr.code} - {curr.name}" }
            }
        }
    }
}
