use dioxus::prelude::*;

#[component]
pub fn Table(children: Element) -> Element {
    rsx! {
        table { class: "w-full border-separate border-spacing-0 rounded-card bg-s1 max-tablet:block max-tablet:[&>thead]:hidden max-tablet:[&>tbody]:block",
            {children}
        }
    }
}

#[component]
pub fn Column(#[props(default)] right: bool, children: Element) -> Element {
    rsx! {
        th {
            class: "px-3 py-3 text-sm font-medium text-t3",
            class: if right { "text-right" } else { "text-left" },
            {children}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Expansion {
    #[default]
    None,
    Actions,
    Details,
}

#[component]
pub fn Row(#[props(default)] expansion: Expansion, children: Element) -> Element {
    let behavior = match expansion {
        Expansion::None => "",
        Expansion::Actions => "max-tablet:has-checked:bg-s2",
        Expansion::Details => "has-checked:bg-s2 has-checked:[&+tr]:bg-s2 tablet:has-checked:[&+tr]:table-row max-tablet:has-checked:[&+tr]:block",
    };
    rsx! {
        tr {
            class: "hover:bg-s2 max-tablet:relative max-tablet:flex max-tablet:flex-wrap max-tablet:items-baseline
                max-tablet:gap-x-2.5 max-tablet:px-4 max-tablet:py-3 max-tablet:not-first:border-t
                max-tablet:border-line max-tablet:before:basis-full max-tablet:before:order-3
                max-tablet:after:basis-full max-tablet:after:order-5 {behavior}",
            class: if expansion != Expansion::None { "group max-tablet:pr-10 has-focus-visible:outline-2 has-focus-visible:outline-sun" },
            {children}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Kind {
    #[default]
    Plain,
    Code,
    Name,
    Value,
    Amount,
    Meta,
    Date,
    Actions,
}

impl Kind {
    fn style(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Code => "font-figures tabular-nums font-semibold text-t2 max-tablet:min-w-11 max-tablet:text-sm",
            Self::Name => "wrap-anywhere max-tablet:order-1 max-tablet:flex-1",
            Self::Value | Self::Amount => "max-tablet:order-2 max-tablet:max-w-3/5 max-tablet:text-right",
            Self::Meta | Self::Date => "max-tablet:order-4 max-tablet:mt-1 max-tablet:text-sm max-tablet:text-t3",
            Self::Actions => "text-right max-tablet:order-6 max-tablet:mt-3 max-tablet:basis-full",
        }
    }
}

#[component]
pub fn Cell(
    #[props(default)] kind: Kind,
    #[props(default)] class: String,
    label: Option<String>,
    toggle: Option<String>,
    #[props(default)] expandable: bool,
    children: Element,
) -> Element {
    rsx! {
        td {
            class: "max-tablet:min-w-0 tablet:border-t tablet:border-line {kind.style()} {class}",
            class: if toggle.is_none() { "tablet:px-3 tablet:py-3 tablet:align-top" },
            class: if kind == Kind::Amount { "text-right font-figures tabular-nums font-semibold" },
            class: if kind == Kind::Date { "font-figures tabular-nums font-semibold tablet:text-t2" },
            class: if label.is_some() { "tablet:text-t2 max-tablet:basis-full max-tablet:before:content-[attr(data-label)] max-tablet:before:mr-1" },
            class: if expandable { "max-tablet:after:absolute max-tablet:after:top-4 max-tablet:after:right-4
                max-tablet:after:size-2 max-tablet:after:border-r-2 max-tablet:after:border-b-2
                max-tablet:after:border-t3 max-tablet:after:rotate-45 max-tablet:after:transition-transform
                max-tablet:group-has-checked:after:rotate-225" },
            "data-label": label,
            if let Some(id) = toggle.as_deref() {
                label {
                    class: "cursor-pointer tablet:block tablet:p-3",
                    class: if kind == Kind::Name { "font-medium max-tablet:after:absolute max-tablet:after:inset-0" },
                    r#for: id,
                    {children}
                }
            } else {
                {children}
            }
        }
    }
}
