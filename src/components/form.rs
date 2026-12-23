use dioxus::prelude::*;

const CONTROL: &str = "w-full min-w-0 min-h-12 rounded-md border-2 border-line bg-page px-3 \
    text-base font-medium text-t1 transition-colors placeholder:text-t3 enabled:hover:border-line-hover \
    user-invalid:border-neg aria-invalid:border-neg enabled:focus:border-sun focus:outline-offset-1 \
    disabled:bg-transparent disabled:text-t3";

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

#[component]
pub fn Select(
    #[props(default)] class: String,
    onchange: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = select)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        select { class: "{CONTROL} {class}", onchange: move |event| onchange.call(event.value()), ..attributes, {children} }
    }
}

#[component]
pub fn TextArea(
    #[props(default)] class: String,
    oninput: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = textarea)] attributes: Vec<Attribute>,
) -> Element {
    rsx! {
        textarea { class: "{CONTROL} min-h-24 resize-y py-3 {class}", oninput: move |event| oninput.call(event.value()), ..attributes }
    }
}
