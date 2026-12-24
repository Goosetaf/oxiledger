use super::CONTROL;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Kind {
    #[default]
    Text,
    Email,
    Password,
    Date,
    Amount,
}

#[component]
pub fn Input(
    #[props(default)] kind: Kind,
    #[props(default)] class: String,
    oninput: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = input)] attributes: Vec<Attribute>,
) -> Element {
    let (input_type, style) = match kind {
        Kind::Text => ("text", ""),
        Kind::Email => ("email", ""),
        Kind::Password => ("password", ""),
        Kind::Date => (
            "date",
            "max-tablet:appearance-none max-tablet:[&::-webkit-date-and-time-value]:text-left",
        ),
        Kind::Amount => ("text", "text-right font-figures tabular-nums"),
    };
    rsx! {
        input {
            class: "{CONTROL} {style} {class}",
            oninput: move |event| oninput.call(event.value()),
            r#type: input_type,
            inputmode: if kind == Kind::Amount { "decimal" },
            ..attributes
        }
    }
}
