use crate::components::layout::{Notice, PAGE};
use crate::{
    models::user::CurrentUser, navigation::Destination, preferences::use_preferences_provider,
    views::error::LoginRedirectNotice, Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdMenu, LdPlus},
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
            div { class: PAGE,
                Notice { "Checking your session..." }
            }
        },
    }
}

const TAB: &str = "flex flex-1 min-w-0 flex-col items-center justify-center gap-1 h-15 text-xs tracking-tight max-narrow:text-tab font-medium cursor-pointer -outline-offset-2";
const LINK: &str = "flex items-center px-6 py-3 text-sm font-medium hover:bg-s2 focus-visible:bg-s2 tablet:text-xs tablet:uppercase tablet:tracking-widest";

/// The sidebar, tab bar and menu around every signed-in page.
#[component]
fn Shell(user: CurrentUser) -> Element {
    let nav = use_navigator();
    let route = use_route::<Route>();
    let preferences = use_preferences_provider(user.preferences.clone());
    let mut menu_open = use_signal(|| false);
    let mut menu_element = use_signal(|| None::<Rc<MountedData>>);
    let mut menu_button = use_signal(|| None::<Rc<MountedData>>);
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
            menu_element.peek().clone()
        } else {
            menu_button.peek().clone()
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
    let current = route.destination();
    let shortcuts = navigation.shortcuts();
    let (before_add, after_add) = shortcuts.split_at(shortcuts.len().div_ceil(2));
    let current_is_in_menu = !current.is_some_and(|destination| shortcuts.contains(&destination));

    rsx! {
        div {
            class: "min-h-screen",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    close_menu(menu_open);
                }
            },

            nav {
                id: "primary-navigation",
                class: "fixed z-50 flex flex-col overflow-y-auto overscroll-contain border-line bg-s1 py-2 tablet:inset-y-0 tablet:left-0 tablet:w-64 tablet:border-r tablet:pt-8",
                class: if !menu_open() { "max-tablet:hidden" } else { "max-tablet:inset-x-0 max-tablet:bottom-[calc(3.75rem+env(safe-area-inset-bottom))] max-tablet:max-h-[72dvh] max-tablet:rounded-t-card" },
                aria_label: "Main",
                tabindex: "-1",
                onmounted: move |event| menu_element.set(Some(event.data())),
                onclick: move |_| close_menu(menu_open),

                // Brand
                div { class: "px-6 mb-10 max-tablet:hidden",
                    span { class: "text-lg font-black tracking-tight text-orange-500", "OxiLedger" }
                }

                // Nav links
                div { class: "flex flex-col gap-0.5 tablet:flex-1",
                    for destination in navigation.shown().iter().copied() {
                        Link {
                            key: "{destination:?}",
                            to: destination.info().route,
                            class: if current == Some(destination) { "{LINK} bg-orange-500/10 text-orange-400 border-r-2 border-orange-500" } else { "{LINK} text-t3" },
                            "{destination.info().label}"
                        }
                    }
                }

                // Footer
                div { class: "border-t border-line",
                    Link {
                        to: Route::Customize {},
                        class: if matches!(route, Route::Customize {}) { "{LINK} bg-orange-500/10 text-orange-400 border-r-2 border-orange-500" } else { "{LINK} text-t3" },
                        "Customize"
                    }
                    div { class: "flex items-center justify-between gap-2 px-6 pt-3 border-t border-line",
                        div { class: "flex flex-col min-w-0",
                            span { class: "text-sm text-t2 font-medium", "Signed In" }
                            span { class: "truncate", "{user.username}" }
                        }
                        button {
                            class: "cursor-pointer text-sm text-t3 hover:text-t1 min-h-11 tablet:text-xs tablet:uppercase tablet:tracking-widest",
                            r#type: "button",
                            onclick: handle_logout,
                            "Sign out"
                        }
                    }
                }
            }

            if menu_open() {
                div {
                    class: "fixed inset-0 z-40 bg-black/60 tablet:hidden",
                    onclick: move |_| close_menu(menu_open),
                }
            }

            // Fixed top bar
            header { class: "flex items-center min-h-13 pl-(--gutter-left) pr-(--gutter-right) tablet:fixed tablet:left-64 tablet:inset-y-auto tablet:top-0 tablet:right-0 tablet:z-30 tablet:h-16 tablet:border-b tablet:border-line tablet:bg-black/50 tablet:px-6 tablet:backdrop-blur-xl",
                span { class: "font-medium text-orange-100 max-tablet:hidden", "{route.title()}" }
                span { class: "text-lg font-black tracking-tight text-orange-500 tablet:hidden", "OxiLedger" }
            }

            // Main content
            main { class: "pt-2 pb-[calc(6rem+env(safe-area-inset-bottom))] tablet:ml-64 tablet:pt-24 tablet:pb-12", "inert": if menu_open() { "true" },
                SuspenseBoundary {
                    fallback: |_| rsx! {
                        div { class: PAGE,
                            Notice { "Loading page..." }
                        }
                    },
                    Outlet::<Route> {}
                }
            }

            // Bottom tab bar for phones
            nav {
                class: "fixed inset-x-0 bottom-0 z-50 flex items-center border-t border-line bg-zinc-950 pb-safe-bottom tablet:hidden",
                aria_label: "Shortcuts",
                onclick: move |_| close_menu(menu_open),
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
                    class: "mx-1 grid size-12 place-items-center rounded-md bg-sun text-dk active:scale-95",
                    aria_label: "New transaction",
                    Icon { class: "size-6", icon: LdPlus }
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
                        class: if menu_open() || current_is_in_menu { "{TAB} text-orange-400 border-t-2 border-orange-500" } else { "{TAB} text-t3" },
                        r#type: "button",
                        "aria-expanded": "{menu_open}",
                        "aria-controls": "primary-navigation",
                        onmounted: move |event| menu_button.set(Some(event.data())),
                        onclick: move |event| {
                            // Don't let the tab bar's handler close it again
                            event.stop_propagation();
                            menu_open.toggle();
                        },
                        Icon { class: "size-6", icon: LdMenu }
                        span { class: "max-w-full truncate", "Menu" }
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
        Link { to: info.route, class: if active { "{TAB} text-orange-400 border-t-2 border-orange-500" } else { "{TAB} text-t3" },
            {(info.icon)()}
            span { class: "max-w-full truncate", "{info.short_label}" }
        }
    }
}
