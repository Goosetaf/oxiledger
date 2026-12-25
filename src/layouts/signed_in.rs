use crate::{
    components::ui::{ButtonLink, Notice, Page},
    models::user::CurrentUser,
    navigation::Destination,
    pages::auth::login_redirect::LoginRedirect,
    preferences::use_preferences_provider,
    Route,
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
pub fn SignedInLayout() -> Element {
    let user_future = use_server_future(get_current_user)?;

    match user_future() {
        Some(Ok(Some(user))) => rsx! {
            Shell { user }
        },
        Some(Ok(None)) => rsx! {
            LoginRedirect {
                title: "Please sign in".to_string(),
                message: "You need an active session to view this page.".to_string(),
            }
        },
        Some(Err(err)) => Err(err.into()),
        None => rsx! {
            Page {
                Notice { "Checking your session..." }
            }
        },
    }
}

const ICON: &str = "size-5.5 shrink-0";
const ICON_BUTTON: &str = "grid size-11 shrink-0 cursor-pointer place-items-center rounded-sm text-t2 hover:bg-s3 hover:text-t1";
const BEHIND_SHEET: &str =
    "sheet-open:invisible sheet-open:transition-[visibility] sheet-open:duration-400";
const AVATAR: &str =
    "grid size-9 shrink-0 place-items-center rounded-full bg-avatar font-bold text-dk";
const LABEL: &str =
    "@max-rail:fixed @max-rail:left-27 @max-rail:z-10 @max-rail:pointer-events-none \
    @max-rail:rounded-sm @max-rail:bg-lilac @max-rail:px-3 @max-rail:py-2 @max-rail:text-dk \
    @max-rail:whitespace-nowrap @max-rail:text-sm @max-rail:font-semibold @max-rail:shadow-lg \
    @max-rail:opacity-0 @max-rail:transition-opacity @max-rail:group-hover:opacity-100 \
    @max-rail:group-focus-visible:opacity-100";

fn sidebar_link(active: bool) -> String {
    let color = if active {
        "bg-lilac text-dk font-semibold shadow-button shadow-lilac-e"
    } else {
        "text-t2 font-medium hover:bg-s3 hover:text-t1 hover:shadow-button"
    };
    format!("group flex min-h-12 w-full items-center gap-3 mb-1.5 px-3 rounded-lg cursor-pointer \
        transition duration-300 ease-spring active:translate-y-0.75 active:shadow-pressed active:duration-75 \
        @max-rail:justify-center @max-rail:px-0 {color}")
}

fn tab(active: bool) -> String {
    let color = if active {
        "font-semibold text-t1 *:first:bg-lilac *:first:text-dk *:first:shadow-button *:first:shadow-lilac-e"
    } else {
        "font-medium text-t2"
    };
    format!(
        "flex flex-1 min-w-0 flex-col items-center gap-1 min-h-14 pt-1.5 cursor-pointer \
        text-xs tracking-tighter max-narrow:text-tab rounded-sm -outline-offset-2 {color}"
    )
}

const TAB_ICON: &str = "grid h-8 w-13 max-w-full place-items-center rounded-sm transition-transform ease-spring active:translate-y-0.5";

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
            class: "flex min-h-screen",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    close_menu(menu_open);
                }
            },

            if !open {
                a {
                    class: "fixed left-3 top-3 z-90 rounded-sm bg-sun px-4 py-2.5 font-semibold text-dk -translate-y-20 focus:translate-y-0 max-phone:sheet-open:invisible",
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
                class: "@container flex flex-col shrink-0 self-start overflow-y-auto overscroll-contain bg-s1 p-3.5 pt-4 *:shrink-0
                    phone:sticky phone:z-20 phone:top-3.5 phone:mt-3.5 phone:ml-3.5 phone:h-[calc(100dvh-1.75rem)]
                    phone:rounded-card phone:inset-ring phone:inset-ring-line phone:max-lg:w-22
                    max-phone:fixed max-phone:inset-y-0 max-phone:left-0 max-phone:z-70 max-phone:h-dvh
                    max-phone:w-80 max-phone:max-w-5/6 max-phone:rounded-r-card max-phone:shadow-2xl
                    max-phone:pl-gutter-left max-phone:pt-safe-start max-phone:pb-safe-end
                    max-phone:transition max-phone:duration-400 max-phone:ease-out",
                class: if folded() { "lg:w-22" } else { "lg:w-58 xl:w-64" },
                class: if !open { "max-phone:invisible max-phone:-translate-x-full" },
                aria_label: "Sidebar",
                div { class: "flex items-center justify-between gap-2 pb-3.5 @max-rail:flex-col",
                    Brand { menu_open }
                    button {
                        class: "{ICON_BUTTON} max-lg:hidden",
                        aria_expanded: if folded() { "false" } else { "true" },
                        r#type: "button",
                        aria_label: if folded() { "Expand sidebar" } else { "Collapse sidebar" },
                        onclick: move |_| folded.toggle(),
                        if folded() {
                            Icon { class: ICON, icon: LdPanelLeftOpen }
                        } else {
                            Icon { class: ICON, icon: LdPanelLeftClose }
                        }
                    }
                    button {
                        class: "{ICON_BUTTON} phone:hidden",
                        r#type: "button",
                        aria_label: "Close menu",
                        onmounted: move |event| close_button.set(Some(event.data())),
                        onclick: move |_| close_menu(menu_open),
                        Icon { class: ICON, icon: LdX }
                    }
                }

                ButtonLink {
                    to: Route::NewTransaction {},
                    class: format!("group w-full @max-rail:px-0 @rail:px-2 focus-visible:outline-t1 focus-visible:outline-offset-8 {}",
                        if adding { "ring-2 ring-sun ring-offset-2 ring-offset-s1" } else { "" }),
                    aria_label: "New transaction",
                    onclick: move |_| close_menu(menu_open),
                    Icon { class: ICON, icon: LdPlus }
                    span { class: LABEL, "New transaction" }
                }

                nav { class: "mt-3 flex flex-col gap-2", aria_label: "Main",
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

                div { class: "mt-auto border-t border-line pt-3",
                    div { class: "flex items-center gap-2.5 px-2 pb-2 font-semibold @max-rail:justify-center @max-rail:px-0", title: "{user.username}",
                        span { class: AVATAR, aria_hidden: "true", "{initial}" }
                        span { class: "truncate @max-rail:hidden", "{user.username}" }
                    }
                    Link {
                        to: Route::Customize {},
                        class: sidebar_link(matches!(route, Route::Customize {})),
                        aria_label: "Customize",
                        onclick: move |_| close_menu(menu_open),
                        Icon { class: ICON, icon: LdSlidersHorizontal }
                        span { class: LABEL, "Customize" }
                    }
                    button { class: sidebar_link(false), r#type: "button", aria_label: "Sign out", onclick: handle_logout,
                        Icon { class: ICON, icon: LdLogOut }
                        span { class: LABEL, "Sign out" }
                    }
                }
            }

            if open {
                div { class: "fixed inset-0 z-65 bg-black/60 phone:hidden", onclick: move |_| close_menu(menu_open) }
            }

            div { class: "min-w-0 flex-1 phone:pt-8 phone:pl-7 phone:pr-7 phone:pb-20 xl:pr-9 2xl:pr-11", "inert": if open { "true" },
                header {
                    class: "sticky top-0 z-30 flex items-center justify-between bg-page min-h-16 border-b border-line px-3 pt-safe-top phone:hidden {BEHIND_SHEET}",
                    onresize: move |event| {
                        if event.get_content_box_size().is_ok_and(|size| size.width == 0.0) {
                            close_menu(menu_open);
                        }
                    },
                    Brand { menu_open }
                    button {
                        class: "grid size-12 place-items-center rounded-full cursor-pointer",
                        r#type: "button",
                        aria_label: "Menu for {user.username}",
                        aria_expanded: "{open}",
                        aria_controls: "primary-navigation",
                        onmounted: move |e| avatar_button.set(Some(e.data())),
                        onclick: move |_| {
                            opened_from_avatar.set(true);
                            menu_open.set(true);
                        },
                        span { class: AVATAR, aria_hidden: "true", "{initial}" }
                    }
                }

                main {
                    id: "main",
                    class: "max-phone:pt-5 max-phone:pl-gutter-left max-phone:pr-gutter-right max-phone:pb-safe-content",
                    tabindex: "-1",
                    aria_label: route.title(),
                    onmounted: move |event| main_element.set(Some(event.data())),
                    SuspenseBoundary {
                        fallback: |_| rsx! {
                            Page {
                                Notice { "Loading page..." }
                            }
                        },
                        Outlet::<Route> {}
                    }
                }
                nav { class: "fixed inset-x-0 bottom-0 z-40 flex items-end border-t border-line bg-s1 pt-2 px-0.5 pb-safe-tabs phone:hidden {BEHIND_SHEET}", aria_label: "Shortcuts",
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
                        class: format!("grid size-16 shrink-0 place-items-center -mt-7 mx-1 mb-1.5 rounded-full bg-sun text-dk
                            shadow-button shadow-sun-e ring-offset-6 ring-offset-page transition duration-300 ease-spring
                            active:translate-y-0.75 active:shadow-pressed focus-visible:outline-t1 focus-visible:outline-offset-10 {}",
                            if adding { "ring-3 ring-sun" } else { "ring-1 ring-page" }),
                        aria_label: "New transaction",
                        Icon { class: "size-7", icon: LdPlus }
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
                            class: tab(menu_active),
                            r#type: "button",
                            aria_expanded: "{open}",
                            aria_controls: "primary-navigation",
                            onmounted: move |e| tab_button.set(Some(e.data())),
                            onclick: move |_| {
                                opened_from_avatar.set(false);
                                menu_open.set(true);
                            },
                            span { class: TAB_ICON, Icon { class: ICON, icon: LdMenu } }
                            span { class: "max-w-full truncate", "Menu" }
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
            class: "flex items-center gap-2.5 px-1 min-h-11 rounded-sm text-xl font-bold tracking-tight",
            aria_label: "OxiLedger, dashboard",
            onclick: move |_| close_menu(menu_open),
            img { src: asset!("/assets/header.svg"), alt: "", width: "36", height: "36" }
            span { class: "@max-rail:hidden", "OxiLedger" }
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
        div { class: "@max-rail:before:block @max-rail:before:w-7 @max-rail:before:h-0.5 @max-rail:before:bg-line @max-rail:before:mx-auto @max-rail:before:my-2",
            button {
                r#type: "button",
                class: "flex items-center justify-between w-full h-9 px-3 rounded-sm text-t3 text-sm font-semibold cursor-pointer hover:text-t1 @max-rail:hidden",
                aria_expanded: "{expanded}",
                aria_controls: "group-{name}",
                onclick: move |_| expanded.toggle(),
                "{name}"
                Icon {
                    class: if expanded() { "size-4 transition-transform ease-spring" } else { "size-4 -rotate-90 transition-transform ease-spring" },
                    icon: LdChevronDown
                }
            }
            div { id: "group-{name}", class: "grid transition-all duration-400 ease-settle",
                class: if expanded() { "grid-rows-1" } else { "@rail:grid-rows-[0fr] @rail:invisible" },
                div { class: "min-h-0 overflow-hidden p-1.5 -m-1.5",
                    for destination in destinations {
                        Link {
                            key: "{destination:?}",
                            to: destination.info().route,
                            class: sidebar_link(current == Some(destination)),
                            aria_label: destination.info().label,
                            onclick: move |_| close_menu(menu_open),
                            {(destination.info().icon)()}
                            span { class: LABEL, "{destination.info().label}" }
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
            class: tab(active),
            aria_label: info.label,
            span { class: TAB_ICON, {(info.icon)()} }
            span { class: "max-w-full truncate", "{info.short_label}" }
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
