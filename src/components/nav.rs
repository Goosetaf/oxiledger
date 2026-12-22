use crate::{
    models::user::CurrentUser, navigation::Destination, preferences::use_preferences_provider,
    views::error::LoginRedirectNotice, Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{
        LdChevronDown, LdLogOut, LdMenu, LdPanelLeftClose, LdPanelLeftOpen, LdPlus,
        LdSlidersHorizontal, LdX,
    },
    Icon,
};
use std::rc::Rc;

#[get("/api/auth/me")]
async fn get_current_user() -> Result<Option<CurrentUser>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        match require_auth(&storage, &cookies).await {
            Ok(user_id) => return Ok(storage.users.find_current(user_id).await?),
            Err(ServerFnError::ServerError { code, .. })
                if code == StatusCode::UNAUTHORIZED.as_u16() =>
            {
                return Ok(None);
            }
            Err(err) => return Err(err),
        }
    }

    #[cfg(not(feature = "server"))]
    Ok(None)
}

#[post("/api/auth/logout")]
async fn logout_action() -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, SESSION_COOKIE};
        use tower_cookies::Cookie;

        let (storage, cookies) = extract_context().await?;

        if let Some(cookie) = cookies.get(SESSION_COOKIE) {
            let token = cookie.value().to_string();
            let _ = crate::server::auth::delete_session(&storage, &token).await;
        }

        let mut removal = Cookie::new(SESSION_COOKIE, "");
        removal.set_path("/");
        cookies.remove(removal);
    }

    Ok(())
}

fn close_menu(mut menu_open: Signal<bool>) {
    if *menu_open.peek() {
        menu_open.set(false);
    }
}

#[component]
pub fn Navbar() -> Element {
    let user_future = use_server_future(get_current_user)?;

    match user_future() {
        Some(Ok(Some(user))) => rsx! {
            Shell { user }
        },
        Some(Ok(None)) => rsx! {
            LoginRedirectNotice {
                title: "Please sign in".to_string(),
                message: "You need an active session to view this page.".to_string(),
            }
        },
        Some(Err(err)) => Err(err.into()),
        None => rsx! {
            div { class: "app-container",
                div { class: "message message-info", "Checking your session..." }
            }
        },
    }
}

/// The sidebar, tab bar and menu around every signed-in page.
#[component]
fn Shell(user: CurrentUser) -> Element {
    let nav = use_navigator();
    let route = use_route::<Route>();
    let preferences = use_preferences_provider(user.preferences.clone());
    let mut menu_open = use_signal(|| false);
    let mut main_element = use_signal(|| None::<Rc<MountedData>>);
    let mut close_button = use_signal(|| None::<Rc<MountedData>>);
    let mut avatar_button = use_signal(|| None::<Rc<MountedData>>);
    let mut tab_button = use_signal(|| None::<Rc<MountedData>>);
    let mut opened_from_avatar = use_signal(|| false);
    let mut folded = use_signal(|| false);
    let mut menu_was_open = use_signal(|| false);

    use_effect(use_reactive!(|route| {
        let _ = route;
        close_menu(menu_open);
    }));

    use_effect(move || {
        let open = menu_open();
        if open == *menu_was_open.peek() {
            return;
        }
        menu_was_open.set(open);

        let target = if open {
            close_button.peek().clone()
        } else if *opened_from_avatar.peek() {
            avatar_button.peek().clone()
        } else {
            tab_button.peek().clone()
        };
        if let Some(target) = target {
            spawn(async move {
                let _ = target.set_focus(true).await;
            });
        }
    });

    let handle_logout = move |_| async move {
        let _ = logout_action().await;
        nav.push(Route::Login {});
    };

    let navigation = preferences.get().navigation;
    let adding = matches!(
        route,
        Route::NewTransaction {} | Route::NewTransactionFromBank { .. }
    );
    let current = route.destination().filter(|_| !adding);
    let shortcuts = navigation.shortcuts();
    let (before_add, after_add) = shortcuts.split_at(shortcuts.len().div_ceil(2));
    let menu_active = menu_open() || (!adding && current.is_none_or(|d| !shortcuts.contains(&d)));
    let initial = user.username.chars().next().unwrap_or('?');
    let open = menu_open();

    rsx! {
        div {
            class: "app-shell min-h-screen",
            class: if folded() { "is-folded" },
            class: if open { "menu-open" },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    close_menu(menu_open);
                }
            },

            if !open {
                a {
                    class: "fixed left-3 top-3 z-90 rounded-sm bg-sun px-4 py-2.5 font-semibold text-dk -translate-y-[160%] focus:translate-y-0",
                    href: "#main",
                    onclick: move |event| {
                        event.prevent_default();
                        let target = main_element.peek().clone();
                        async move {
                            if let Some(target) = target {
                                let _ = target.set_focus(true).await;
                            }
                        }
                    },
                    "Skip to content"
                }
            }
            aside {
                id: "primary-navigation",
                class: "sidebar flex flex-col self-start overscroll-contain bg-s1",
                aria_label: "Sidebar",
                div { class: "sidebar-top flex items-center justify-between gap-2",
                    Brand { menu_open }
                    button {
                        class: "btn btn-icon fold",
                        aria_expanded: if folded() { "false" } else { "true" },
                        r#type: "button",
                        aria_label: if folded() { "Expand sidebar" } else { "Collapse sidebar" },
                        onclick: move |_| folded.toggle(),
                        if folded() {
                            Icon { class: "icon", icon: LdPanelLeftOpen }
                        } else {
                            Icon { class: "icon", icon: LdPanelLeftClose }
                        }
                    }
                    button {
                        class: "btn btn-icon close-menu",
                        r#type: "button",
                        aria_label: "Close menu",
                        onmounted: move |event| close_button.set(Some(event.data())),
                        onclick: move |_| close_menu(menu_open),
                        Icon { class: "icon", icon: LdX }
                    }
                }

                Link {
                    to: Route::NewTransaction {},
                    class: if adding { "btn btn-primary sidebar-new is-active" } else { "btn btn-primary sidebar-new" },
                    aria_label: "New transaction",
                    onclick: move |_| close_menu(menu_open),
                    Icon { class: "icon", icon: LdPlus }
                    span { class: "nav-label", "New transaction" }
                }

                nav { class: "flex flex-col gap-2", aria_label: "Main",
                    for (name, destinations) in groups(navigation.shown()) {
                        NavGroup {
                            key: "{name}",
                            name,
                            destinations: destinations.to_vec(),
                            current,
                            menu_open,
                        }
                    }
                }

                div { class: "sidebar-footer mt-auto pt-3",
                    div { class: "sidebar-account flex items-center gap-2.5 font-semibold", title: "{user.username}",
                        span { class: "avatar grid place-items-center flex-none size-9 rounded-full text-dk", aria_hidden: "true", "{initial}" }
                        span { class: "account-name truncate", "{user.username}" }
                    }
                    Link {
                        to: Route::Customize {},
                        class: "nav-link",
                        aria_label: "Customize",
                        onclick: move |_| close_menu(menu_open),
                        Icon { class: "icon", icon: LdSlidersHorizontal }
                        span { class: "nav-label", "Customize" }
                    }
                    button { class: "nav-link", r#type: "button", aria_label: "Sign out", onclick: handle_logout,
                        Icon { class: "icon", icon: LdLogOut }
                        span { class: "nav-label", "Sign out" }
                    }
                }
            }

            if open {
                div { class: "menu-backdrop fixed inset-0 z-[65]", onclick: move |_| close_menu(menu_open) }
            }

            div { class: "shell-inner min-w-0", "inert": if open { "true" },
                header {
                    class: "phone-header sticky top-0 z-30 items-center justify-between bg-page",
                    onresize: move |event| {
                        if event.get_content_box_size().is_ok_and(|size| size.width == 0.0) {
                            close_menu(menu_open);
                        }
                    },
                    Brand { menu_open }
                    button {
                        class: "avatar-button grid place-items-center rounded-full bg-transparent p-0 cursor-pointer",
                        r#type: "button",
                        aria_label: "Menu for {user.username}",
                        aria_expanded: "{open}",
                        aria_controls: "primary-navigation",
                        onmounted: move |e| avatar_button.set(Some(e.data())),
                        onclick: move |_| {
                            opened_from_avatar.set(true);
                            menu_open.set(true);
                        },
                        span { class: "avatar grid place-items-center flex-none size-9 rounded-full text-dk", aria_hidden: "true", "{initial}" }
                    }
                }

                main {
                    id: "main",
                    tabindex: "-1",
                    aria_label: route.title(),
                    onmounted: move |event| main_element.set(Some(event.data())),
                    SuspenseBoundary {
                        fallback: |_| rsx! {
                            div { class: "app-container",
                                div { class: "message message-info", "Loading page..." }
                            }
                        },
                        Outlet::<Route> {}
                    }
                }
                nav { class: "tabbar fixed inset-x-0 bottom-0 z-40 items-end bg-s1", aria_label: "Shortcuts",
                    div { class: "flex flex-1 min-w-0",
                        for destination in before_add.iter().copied() {
                            TabLink {
                                key: "{destination:?}",
                                destination,
                                active: current == Some(destination),
                            }
                        }
                    }
                    Link {
                        to: Route::NewTransaction {},
                        class: if adding { "tab-add is-active" } else { "tab-add" },
                        aria_label: "New transaction",
                        Icon { class: "icon", icon: LdPlus }
                    }
                    div { class: "flex flex-1 min-w-0",
                        for destination in after_add.iter().copied() {
                            TabLink {
                                key: "{destination:?}",
                                destination,
                                active: current == Some(destination),
                            }
                        }
                        button {
                            class: if menu_active { "tab is-active" } else { "tab" },
                            r#type: "button",
                            aria_expanded: "{open}",
                            aria_controls: "primary-navigation",
                            onmounted: move |e| tab_button.set(Some(e.data())),
                            onclick: move |_| {
                                opened_from_avatar.set(false);
                                menu_open.set(true);
                            },
                            span { class: "tab-icon grid place-items-center h-8", Icon { class: "icon", icon: LdMenu } }
                            span { class: "tab-label", "Menu" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Brand(menu_open: Signal<bool>) -> Element {
    rsx! {
        Link {
            to: Route::Dashboard {},
            class: "shell-brand flex items-center gap-2.5 px-1",
            aria_label: "OxiLedger, dashboard",
            onclick: move |_| close_menu(menu_open),
            img { src: asset!("/assets/header.svg"), alt: "", width: "36", height: "36" }
            span { "OxiLedger" }
        }
    }
}

fn groups(shown: &[Destination]) -> Vec<(&'static str, &[Destination])> {
    use Destination::BankAccounts;
    match shown {
        [] => vec![],
        [BankAccounts] => vec![("Banks", shown)],
        [BankAccounts, books @ ..] => vec![("Banks", &shown[..1]), ("Books", books)],
        [books @ .., BankAccounts] => vec![("Books", books), ("Banks", &shown[books.len()..])],
        _ if shown.contains(&BankAccounts) => vec![("Navigation", shown)],
        _ => vec![("Books", shown)],
    }
}

#[component]
fn NavGroup(
    name: &'static str,
    destinations: Vec<Destination>,
    current: Option<Destination>,
    menu_open: Signal<bool>,
) -> Element {
    let mut expanded = use_signal(|| true);

    rsx! {
        div { class: "nav-group",
            button {
                r#type: "button",
                class: "group-toggle justify-between",
                aria_expanded: "{expanded}",
                aria_controls: "group-{name}",
                onclick: move |_| expanded.toggle(),
                "{name}"
                Icon { class: "icon", icon: LdChevronDown }
            }
            div { id: "group-{name}", class: "group-links",
                div {
                    for destination in destinations {
                        Link {
                            key: "{destination:?}",
                            to: destination.info().route,
                            class: if current == Some(destination) { "nav-link is-active" } else { "nav-link" },
                            aria_label: destination.info().label,
                            onclick: move |_| close_menu(menu_open),
                            {(destination.info().icon)()}
                            span { class: "nav-label", "{destination.info().label}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TabLink(destination: Destination, active: bool) -> Element {
    let info = destination.info();

    rsx! {
        Link {
            to: info.route,
            class: if active { "tab is-active" } else { "tab" },
            aria_label: info.label,
            span { class: "tab-icon grid place-items-center h-8", {(info.icon)()} }
            span { class: "tab-label", "{info.short_label}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{groups, Destination::*};

    #[test]
    fn grouping_keeps_the_saved_order_and_never_adds_hidden_destinations() {
        for shown in [
            vec![],
            vec![BankAccounts],
            vec![Accounts, Transactions],
            vec![BankAccounts, Accounts, Dashboard],
            vec![Dashboard, Accounts, BankAccounts],
            vec![Transactions, BankAccounts, Accounts],
        ] {
            let grouped = groups(&shown);
            assert!(grouped.iter().all(|(_, members)| !members.is_empty()));
            let displayed: Vec<_> = grouped
                .iter()
                .flat_map(|(_, members)| members.iter().copied())
                .collect();
            assert_eq!(displayed, shown);
        }
        assert_eq!(groups(&[Accounts, BankAccounts, Dashboard]).len(), 1);
    }
}
