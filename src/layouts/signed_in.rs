use crate::{
    components::{
        auth::redirect::Redirect,
        ui::{ButtonLink, Notice, Page},
    },
    models::{
        ledger::{LedgerKind, LedgerSummary},
        user::CurrentUser,
    },
    navigation::Destination,
    pages::auth::login_redirect::LoginRedirect,
    preferences::use_preferences_provider,
    Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{
        LdBookOpen, LdCheck, LdChevronDown, LdChevronsUpDown, LdLogOut, LdMail, LdMenu,
        LdPanelLeftClose, LdPanelLeftOpen, LdPlus, LdSettings, LdSlidersHorizontal, LdUsers, LdX,
    },
    Icon,
};
use std::rc::Rc;
use uuid::Uuid;

#[get("/api/auth/me")]
async fn get_current_user() -> Result<Option<CurrentUser>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        match require_auth(&storage, &cookies).await {
            Ok(user_id) => Ok(storage.users.find_current(user_id).await?),
            Err(ServerFnError::ServerError { code, .. })
                if code == StatusCode::UNAUTHORIZED.as_u16() =>
            {
                Ok(None)
            }
            Err(err) => Err(err),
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

#[derive(Clone, Copy, PartialEq)]
pub struct ActiveLedgerStore {
    user_id: Uuid,
    ledgers: Signal<Vec<LedgerSummary>>,
    active_id: Signal<Uuid>,
    pending_invitations: Signal<usize>,
    switch: Callback<Uuid>,
    refresh: Callback<()>,
}

impl ActiveLedgerStore {
    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn ledgers(&self) -> Vec<LedgerSummary> {
        (self.ledgers)()
    }

    pub fn active_id(&self) -> Uuid {
        (self.active_id)()
    }

    pub fn for_id(&self, ledger_id: Uuid) -> Option<LedgerSummary> {
        self.ledgers
            .read()
            .iter()
            .find(|l| l.id == ledger_id)
            .cloned()
    }

    pub fn can_write(&self, ledger_id: Uuid) -> bool {
        self.for_id(ledger_id).is_some_and(|l| l.can_write())
    }

    pub fn pending_invitations(&self) -> usize {
        (self.pending_invitations)()
    }

    pub fn switch(&self, ledger_id: Uuid) {
        self.switch.call(ledger_id);
    }

    pub fn refresh(&self) {
        self.refresh.call(());
    }
}

pub fn use_active_ledger() -> ActiveLedgerStore {
    use_context()
}

fn resolve_ledger_id(
    ledgers: &[LedgerSummary],
    url_id: Option<Uuid>,
    pref_id: Option<Uuid>,
) -> Option<Uuid> {
    url_id
        .filter(|id| ledgers.iter().any(|l| l.id == *id))
        .or_else(|| pref_id.filter(|id| ledgers.iter().any(|l| l.id == *id)))
        .or_else(|| ledgers.first().map(|l| l.id))
}

#[component]
pub fn Home() -> Element {
    let ledger_id = use_active_ledger().active_id();
    rsx! {
        Redirect { to: Route::Dashboard { ledger_id } }
    }
}

fn close_menu(mut menu_open: Signal<bool>) {
    if *menu_open.peek() {
        menu_open.set(false);
    }
}

#[component]
pub fn SignedInLayout() -> Element {
    let session_future = use_server_future(get_current_user)?;

    match session_future() {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SwitcherMenu {
    Closed,
    Sidebar,
    Header,
}

fn close_switcher(mut switcher_menu: Signal<SwitcherMenu>) {
    if *switcher_menu.peek() != SwitcherMenu::Closed {
        switcher_menu.set(SwitcherMenu::Closed);
    }
}

fn popover_item(state: &str) -> String {
    format!(
        "flex w-full cursor-pointer items-center gap-2.5 rounded-sm px-2.5 py-2 text-left text-sm font-medium transition hover:bg-s3 hover:text-t1 focus-visible:outline-2 focus-visible:outline-sun focus-visible:-outline-offset-2 {state}"
    )
}

#[component]
fn Shell(user: CurrentUser) -> Element {
    let nav = use_navigator();
    let route = use_route::<Route>();
    let preferences = use_preferences_provider(user.preferences.clone());
    let mut ledgers = use_signal(|| user.ledgers.clone());
    let mut active_id = use_signal(|| {
        resolve_ledger_id(
            &user.ledgers,
            route.ledger_id(),
            user.preferences.last_active_ledger_id,
        )
        .unwrap_or_else(Uuid::nil)
    });
    let mut pending_invitations = use_signal(|| user.pending_invitations);
    let mut current_route = use_signal(|| route.clone());
    let mut menu_open = use_signal(|| false);
    let mut switcher_menu = use_signal(|| SwitcherMenu::Closed);
    let mut main_element = use_signal(|| None::<Rc<MountedData>>);
    let mut close_button = use_signal(|| None::<Rc<MountedData>>);
    let mut avatar_button = use_signal(|| None::<Rc<MountedData>>);
    let mut tab_button = use_signal(|| None::<Rc<MountedData>>);
    let mut opened_from_avatar = use_signal(|| false);
    let mut folded = use_signal(|| false);
    let mut menu_was_open = use_signal(|| false);

    let persist_active = move |id: Uuid| {
        let mut prefs = preferences.peek();
        if prefs.last_active_ledger_id != Some(id) {
            prefs.last_active_ledger_id = Some(id);
            preferences.set(prefs);
        }
    };

    let switch = use_callback(move |next_id: Uuid| {
        if !ledgers.peek().iter().any(|l| l.id == next_id) {
            return;
        }
        active_id.set(next_id);
        persist_active(next_id);
        close_switcher(switcher_menu);
        close_menu(menu_open);
        let cur = current_route.peek().clone();
        if let Some(next_route) = cur.for_ledger(next_id) {
            if next_route != cur {
                nav.push(next_route);
            }
        }
    });

    let refresh = use_callback(move |()| {
        spawn(async move {
            if let Ok(Some(session)) = get_current_user().await {
                pending_invitations.set(session.pending_invitations);
                let current_id = *active_id.peek();
                let cur = current_route.peek().clone();
                let desired_id = cur.ledger_id().or(Some(current_id));
                let next_active = resolve_ledger_id(
                    &session.ledgers,
                    desired_id,
                    session.preferences.last_active_ledger_id,
                );
                ledgers.set(session.ledgers);
                if let Some(next_id) = next_active {
                    if next_id != current_id {
                        active_id.set(next_id);
                        persist_active(next_id);
                        if let Some(next_route) = cur.for_ledger(next_id) {
                            if next_route != cur {
                                nav.push(next_route);
                            }
                        }
                    }
                }
            }
        });
    });

    let active_ledger = use_context_provider(|| ActiveLedgerStore {
        user_id: user.id,
        ledgers,
        active_id,
        pending_invitations,
        switch,
        refresh,
    });

    use_effect(use_reactive!(|route| {
        current_route.set(route.clone());
        close_switcher(switcher_menu);
        close_menu(menu_open);
        if let Some(url_id) = route.ledger_id() {
            if ledgers.peek().iter().any(|l| l.id == url_id) {
                if *active_id.peek() != url_id {
                    active_id.set(url_id);
                }
                persist_active(url_id);
            }
        }
    }));

    use_effect(move || {
        let open = menu_open();
        if open == *menu_was_open.peek() {
            return;
        }
        menu_was_open.set(open);
        close_switcher(switcher_menu);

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
    let active_ledger_id = active_ledger.active_id();
    let can_write = active_ledger.can_write(active_ledger_id);
    let adding = matches!(
        route,
        Route::NewTransaction { .. } | Route::NewTransactionFromBank { .. }
    );
    let on_ledgers = matches!(route, Route::Ledgers { .. });
    let current = route.destination().filter(|_| !adding);
    let shortcuts = navigation.shortcuts();
    let (before_add, after_add) = shortcuts.split_at(shortcuts.len().div_ceil(2));
    let menu_active = menu_open()
        || (!adding && !on_ledgers && current.is_none_or(|d| !shortcuts.contains(&d)));
    let initial = user.username.chars().next().unwrap_or('?');
    let open = menu_open();
    let sidebar_switcher_open = switcher_menu() == SwitcherMenu::Sidebar;
    let header_switcher_open = switcher_menu() == SwitcherMenu::Header;

    rsx! {
        div {
            class: "flex min-h-screen",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    if *switcher_menu.peek() != SwitcherMenu::Closed {
                        switcher_menu.set(SwitcherMenu::Closed);
                    } else {
                        close_menu(menu_open);
                    }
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
                    phone:sticky phone:top-3.5 phone:mt-3.5 phone:ml-3.5 phone:h-[calc(100dvh-1.75rem)]
                    phone:rounded-card phone:inset-ring phone:inset-ring-line phone:max-lg:w-22
                    max-phone:fixed max-phone:inset-y-0 max-phone:left-0 max-phone:z-70 max-phone:h-dvh
                    max-phone:w-80 max-phone:max-w-5/6 max-phone:rounded-r-card max-phone:shadow-2xl
                    max-phone:pl-gutter-left max-phone:pt-safe-start max-phone:pb-safe-end
                    max-phone:transition max-phone:duration-400 max-phone:ease-out",
                class: if sidebar_switcher_open { "phone:z-65" } else { "phone:z-20" },
                class: if folded() { "lg:w-22" } else { "lg:w-58 xl:w-64" },
                class: if !open { "max-phone:invisible max-phone:-translate-x-full" },
                aria_label: "Sidebar",
                div { class: "flex items-center justify-between gap-2 pb-3 @max-rail:flex-col",
                    Brand { menu_open, ledger_id: active_ledger_id }
                    button {
                        class: "{ICON_BUTTON} max-lg:hidden",
                        aria_expanded: if folded() { "false" } else { "true" },
                        r#type: "button",
                        aria_label: if folded() { "Expand sidebar" } else { "Collapse sidebar" },
                        onclick: move |_| {
                            close_switcher(switcher_menu);
                            folded.toggle();
                        },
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

                if can_write {
                    ButtonLink {
                        to: Route::NewTransaction { ledger_id: active_ledger_id },
                        class: format!("group w-full @max-rail:px-0 @rail:px-2 focus-visible:outline-t1 focus-visible:outline-offset-8 {}",
                            if adding { "ring-2 ring-sun ring-offset-2 ring-offset-s1" } else { "" }),
                        aria_label: "New transaction",
                        onclick: move |_| close_menu(menu_open),
                        Icon { class: ICON, icon: LdPlus }
                        span { class: LABEL, "New transaction" }
                    }
                }

                LedgerSwitcher {
                    active_ledger,
                    slot: SwitcherMenu::Sidebar,
                    switcher_menu,
                    menu_open,
                    on_ledgers,
                }

                nav { class: "mt-3 flex flex-col gap-2", aria_label: "Main",
                    for (name, destinations) in groups(navigation.shown()) {
                        NavGroup {
                            key: "{name}",
                            name,
                            destinations: destinations.to_vec(),
                            ledger_id: active_ledger_id,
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
                    class: "sticky top-0 flex items-center justify-between gap-3 bg-page min-h-16 border-b border-line px-3.5 pt-safe-top phone:hidden {BEHIND_SHEET}",
                    class: if header_switcher_open { "z-50" } else { "z-30" },
                    onresize: move |event| {
                        if event.get_content_box_size().is_ok_and(|size| size.width == 0.0) {
                            close_switcher(switcher_menu);
                            close_menu(menu_open);
                        }
                    },
                    Brand { menu_open, ledger_id: active_ledger_id, compact_mobile: true }
                    div { class: "flex min-w-0 items-center gap-1.5",
                        LedgerSwitcher {
                            active_ledger,
                            slot: SwitcherMenu::Header,
                            switcher_menu,
                            menu_open,
                            on_ledgers,
                        }
                        button {
                            class: "grid size-12 shrink-0 place-items-center rounded-full cursor-pointer",
                            r#type: "button",
                            aria_label: "Menu for {user.username}",
                            aria_expanded: "{open}",
                            aria_controls: "primary-navigation",
                            onmounted: move |e| avatar_button.set(Some(e.data())),
                            onclick: move |_| {
                                close_switcher(switcher_menu);
                                opened_from_avatar.set(true);
                                menu_open.set(true);
                            },
                            span { class: AVATAR, aria_hidden: "true", "{initial}" }
                        }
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
                                ledger_id: active_ledger_id,
                                active: current == Some(destination),
                            }
                        }
                    }
                    if can_write {
                        Link {
                            to: Route::NewTransaction { ledger_id: active_ledger_id },
                            class: format!("grid size-16 shrink-0 place-items-center -mt-7 mx-1 mb-1.5 rounded-full bg-sun text-dk
                                shadow-button shadow-sun-e ring-offset-6 ring-offset-page transition duration-300 ease-spring
                                active:translate-y-0.75 active:shadow-pressed focus-visible:outline-t1 focus-visible:outline-offset-10 {}",
                                if adding { "ring-3 ring-sun" } else { "ring-1 ring-page" }),
                            aria_label: "New transaction",
                            Icon { class: "size-7", icon: LdPlus }
                        }
                    } else {
                        button {
                            r#type: "button",
                            disabled: true,
                            class: "grid size-16 shrink-0 place-items-center -mt-7 mx-1 mb-1.5 rounded-full bg-s3 text-t3 ring-1 ring-page opacity-55 cursor-not-allowed",
                            aria_label: "Read-only ledger",
                            Icon { class: "size-7", icon: LdPlus }
                        }
                    }
                    div { class: "flex flex-1 min-w-0",
                        for destination in after_add.iter().copied() {
                            TabLink {
                                key: "{destination:?}",
                                destination,
                                ledger_id: active_ledger_id,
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
                                close_switcher(switcher_menu);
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
fn LedgerSwitcher(
    active_ledger: ActiveLedgerStore,
    slot: SwitcherMenu,
    mut switcher_menu: Signal<SwitcherMenu>,
    menu_open: Signal<bool>,
    on_ledgers: bool,
) -> Element {
    let mut trigger_button = use_signal(|| None::<Rc<MountedData>>);
    let ledgers = active_ledger.ledgers();
    let active_id = active_ledger.active_id();
    let invite_count = active_ledger.pending_invitations();
    let Some(current) = ledgers
        .iter()
        .find(|l| l.id == active_id)
        .or_else(|| ledgers.first())
    else {
        return rsx! {};
    };
    let is_header = slot == SwitcherMenu::Header;
    let is_shared = current.kind == LedgerKind::Shared;
    let open = switcher_menu() == slot;
    let highlighted = open || on_ledgers;
    let trigger_state = if highlighted {
        "border-lilac/60 bg-s3"
    } else {
        "border-line bg-s2 hover:bg-s3"
    };
    let trigger_class = if is_header {
        format!(
            "relative z-50 flex h-10 max-w-60 min-w-0 cursor-pointer items-center gap-2 rounded-full border px-3 text-sm font-medium text-t1 transition {trigger_state}"
        )
    } else {
        format!(
            "group relative z-50 flex h-10 w-full cursor-pointer items-center gap-2 rounded-lg border px-2.5 text-sm font-medium text-t1 transition @max-rail:justify-center @max-rail:px-0 {trigger_state}"
        )
    };
    let aria_label = match invite_count {
        0 => format!("Ledger: {} ({})", current.name, current.base_currency),
        1 => format!(
            "Ledger: {} ({}), 1 pending invitation",
            current.name, current.base_currency
        ),
        n => format!(
            "Ledger: {} ({}), {n} pending invitations",
            current.name, current.base_currency
        ),
    };

    rsx! {
        div {
            class: if is_header { "relative min-w-0" } else { "relative mt-2" },
            onkeydown: move |event| {
                if event.key() == Key::Escape && switcher_menu() == slot {
                    event.stop_propagation();
                    switcher_menu.set(SwitcherMenu::Closed);
                    if let Some(target) = trigger_button.peek().clone() {
                        spawn(async move {
                            let _ = target.set_focus(true).await;
                        });
                    }
                }
            },

            if open {
                div {
                    class: if is_header {
                        "fixed inset-0 z-40 bg-black/35"
                    } else {
                        "fixed inset-0 z-40"
                    },
                    onclick: move |_| switcher_menu.set(SwitcherMenu::Closed),
                }
            }

            button {
                class: "{trigger_class}",
                r#type: "button",
                aria_label: "{aria_label}",
                aria_haspopup: "menu",
                aria_expanded: "{open}",
                onmounted: move |event| trigger_button.set(Some(event.data())),
                onclick: move |_| {
                    if *switcher_menu.peek() == slot {
                        switcher_menu.set(SwitcherMenu::Closed);
                    } else {
                        switcher_menu.set(slot);
                    }
                },
                span { class: "relative shrink-0",
                    if is_shared {
                        Icon { class: "size-4 text-lilac", icon: LdUsers }
                    } else {
                        Icon { class: "size-4 text-t2", icon: LdBookOpen }
                    }
                    if invite_count > 0 {
                        span { class: "absolute -top-0.5 -right-0.5 size-2 rounded-full bg-sun ring-2 ring-s2" }
                    }
                }
                span {
                    class: if is_header {
                        "min-w-0 truncate"
                    } else {
                        "min-w-0 flex-1 truncate text-left @max-rail:hidden"
                    },
                    "{current.name}"
                }
                span {
                    class: if is_header {
                        "shrink-0 rounded bg-s3 px-1.5 py-0.5 font-figures text-xs font-semibold text-t3"
                    } else {
                        "shrink-0 rounded bg-s3 px-1.5 py-0.5 font-figures text-xs font-semibold text-t3 @max-rail:hidden"
                    },
                    "{current.base_currency}"
                }
                Icon {
                    class: if is_header {
                        "size-4 shrink-0 text-t3"
                    } else {
                        "size-4 shrink-0 text-t3 @max-rail:hidden"
                    },
                    icon: LdChevronsUpDown
                }
                if !is_header && !open {
                    span { class: "{LABEL} @rail:hidden", "{current.name} ({current.base_currency})" }
                }
            }

            if open {
                div {
                    role: "menu",
                    aria_label: "Ledgers",
                    class: if is_header {
                        "fixed inset-x-3 top-[calc(4.25rem+env(safe-area-inset-top))] z-50 ml-auto w-auto max-w-80 rounded-lg border border-line bg-s1 p-1.5 shadow-raised"
                    } else {
                        "absolute left-0 right-0 top-full z-50 mt-1.5 rounded-lg border border-line bg-s1 p-1.5 shadow-raised @max-rail:fixed @max-rail:left-27 @max-rail:right-auto @max-rail:top-auto @max-rail:-mt-10 @max-rail:w-68"
                    },

                    if invite_count > 0 {
                        Link {
                            to: Route::Ledgers { create: None },
                            role: "menuitem",
                            class: "mb-1.5 flex w-full items-center gap-2 rounded-sm bg-warning-soft px-2.5 py-2 text-sm font-semibold text-warn transition hover:brightness-110 focus-visible:outline-2 focus-visible:outline-sun focus-visible:-outline-offset-2",
                            onclick: move |_| {
                                switcher_menu.set(SwitcherMenu::Closed);
                                close_menu(menu_open);
                            },
                            Icon { class: "size-4 shrink-0", icon: LdMail }
                            span { class: "min-w-0 truncate",
                                if invite_count == 1 {
                                    "1 pending invitation"
                                } else {
                                    "{invite_count} pending invitations"
                                }
                            }
                        }
                    }

                    div { class: "px-2.5 py-1 text-xs font-semibold text-t3", "Ledgers" }
                    div { class: "flex max-h-60 flex-col gap-0.5 overflow-y-auto",
                        for ledger in &ledgers {
                            {
                                let ledger_id = ledger.id;
                                let selected = ledger_id == active_id;
                                let shared = ledger.kind == LedgerKind::Shared;
                                rsx! {
                                    button {
                                        key: "{ledger_id}",
                                        r#type: "button",
                                        role: "menuitemradio",
                                        aria_checked: "{selected}",
                                        class: popover_item(if selected { "bg-selected text-t1" } else { "text-t2" }),
                                        onclick: move |_| {
                                            switcher_menu.set(SwitcherMenu::Closed);
                                            active_ledger.switch(ledger_id);
                                        },
                                        if shared {
                                            Icon { class: "size-4 shrink-0 text-lilac", icon: LdUsers }
                                        } else {
                                            Icon { class: "size-4 shrink-0 text-t2", icon: LdBookOpen }
                                        }
                                        span { class: "min-w-0 flex-1 truncate", "{ledger.name}" }
                                        span { class: "shrink-0 font-figures text-xs text-t3", "{ledger.base_currency}" }
                                        if selected {
                                            Icon { class: "size-4 shrink-0 text-sun", icon: LdCheck }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "my-1.5 border-t border-line" }
                    div { class: "flex flex-col gap-0.5",
                        Link {
                            to: Route::Ledgers { create: None },
                            role: "menuitem",
                            class: popover_item(if on_ledgers { "bg-s2 text-t1" } else { "text-t2" }),
                            onclick: move |_| {
                                switcher_menu.set(SwitcherMenu::Closed);
                                close_menu(menu_open);
                            },
                            Icon { class: "size-4 shrink-0 text-t2", icon: LdSettings }
                            span { class: "min-w-0 flex-1 truncate", "Manage ledgers" }
                        }
                        Link {
                            to: Route::Ledgers { create: Some(true) },
                            role: "menuitem",
                            class: popover_item("text-t2"),
                            onclick: move |_| {
                                switcher_menu.set(SwitcherMenu::Closed);
                                close_menu(menu_open);
                            },
                            Icon { class: "size-4 shrink-0 text-t2", icon: LdPlus }
                            span { class: "min-w-0 flex-1 truncate", "New ledger" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Brand(
    menu_open: Signal<bool>,
    ledger_id: Uuid,
    #[props(default = false)] compact_mobile: bool,
) -> Element {
    rsx! {
        Link {
            to: Route::Dashboard { ledger_id },
            class: "flex shrink-0 items-center gap-2.5 px-1 min-h-11 rounded-sm text-xl font-bold tracking-tight",
            aria_label: "OxiLedger, dashboard",
            onclick: move |_| close_menu(menu_open),
            img { src: asset!("/assets/header.svg"), class: "size-9 shrink-0", alt: "", width: "36", height: "36" }
            span {
                class: if compact_mobile { "hidden min-[30rem]:inline" } else { "@max-rail:hidden" },
                "OxiLedger"
            }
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
    ledger_id: Uuid,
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
                            to: destination.route(ledger_id),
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
fn TabLink(destination: Destination, ledger_id: Uuid, active: bool) -> Element {
    let info = destination.info();

    rsx! {
        Link {
            to: destination.route(ledger_id),
            class: tab(active),
            aria_label: info.label,
            span { class: TAB_ICON, {(info.icon)()} }
            span { class: "max-w-full truncate", "{info.short_label}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{groups, resolve_ledger_id, Destination::*};
    use crate::models::ledger::{LedgerKind, LedgerRole, LedgerSummary};
    use uuid::Uuid;

    fn summary(id: Uuid) -> LedgerSummary {
        LedgerSummary {
            id,
            name: "Ledger".into(),
            kind: LedgerKind::Personal,
            base_currency: "EUR".into(),
            role: LedgerRole::Owner,
            archived: false,
            currency_locked: false,
        }
    }

    #[test]
    fn active_ledger_prefers_url_then_preference_then_first() {
        let (a, b, missing) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let list = [summary(a), summary(b)];
        assert_eq!(resolve_ledger_id(&list, Some(b), Some(a)), Some(b));
        assert_eq!(resolve_ledger_id(&list, Some(missing), Some(b)), Some(b));
        assert_eq!(resolve_ledger_id(&list, None, Some(missing)), Some(a));
        assert_eq!(resolve_ledger_id(&[], Some(a), Some(b)), None);
    }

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
