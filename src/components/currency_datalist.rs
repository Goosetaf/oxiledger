use crate::models::currency::iso_currencies;
use dioxus::prelude::*;

#[component]
pub fn CurrencyDatalist(#[props(into)] id: String) -> Element {
    rsx! {
        datalist { id: "{id}",
            for curr in iso_currencies() {
                option { value: "{curr.code}", "{curr.code} - {curr.name}" }
            }
        }
    }
}

#[component]
pub fn CurrencyInput(
    #[props(into)] id: String,
    value: Signal<String>,
    #[props(default)] disabled: bool,
    #[props(default = true)] required: bool,
) -> Element {
    let datalist_id = format!("{id}-options");

    rsx! {
        input {
            id: "{id}",
            class: "input",
            r#type: "text",
            list: "{datalist_id}",
            maxlength: 3,
            value: value,
            disabled,
            required,
            oninput: move |e| value.set(e.value().to_uppercase()),
        }
        CurrencyDatalist { id: &datalist_id }
    }
}
