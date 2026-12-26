use crate::components::ui::{
    button, input, metrics, table, Button, ButtonLink, Cell, Column, EmptyState, Field, Input,
    Metric, Metrics, Notice, Page, PageHeader, Row, Table, Tone,
};
use crate::models::bank_sync::{
    BankAccountBalanceComparison, BankAccountSummary, BankTransaction, BankTransactionOverview,
    SyncResult,
};
use crate::models::currency::{format_minor, minor_unit_for, Money};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts/:id")]
pub async fn get_bank_account_detail(id: Uuid) -> Result<BankAccountSummary, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return storage
            .bank_accounts
            .find_summary(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/bank-accounts/:id/balance")]
pub async fn get_bank_account_balance(
    id: Uuid,
) -> Result<BankAccountBalanceComparison, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        crate::server::bank_sync_cache::maybe_lazy_sync_for_user(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new)?;

        let account = storage
            .bank_accounts
            .find(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

        let internal_amount = match &account.assignment {
            Some(assignment) => {
                storage
                    .accounts
                    .balance(assignment.ledger_id, assignment.internal_account_id)
                    .await?
            }
            None => 0,
        };
        let internal_balance = Money::new(internal_amount, account.currency.clone());

        if account.is_manual {
            return Ok(BankAccountBalanceComparison {
                bank_account_id: id,
                internal_balance,
                bank_balance: None,
                difference: None,
            });
        }

        let difference = match (&account.balance, &account.assignment) {
            (Some(bank), Some(_)) => bank.checked_sub(&internal_balance),
            _ => None,
        };

        return Ok(BankAccountBalanceComparison {
            bank_account_id: id,
            internal_balance,
            bank_balance: account.balance,
            difference,
        });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/bank-accounts/:id/transactions")]
pub async fn list_bank_transactions(id: Uuid) -> Result<Vec<BankTransaction>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        crate::server::bank_sync_cache::maybe_lazy_sync_for_user(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new)?;

        return Ok(storage.bank_transactions.list_pending(user_id, id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[get("/api/bank-accounts/:id/transactions/all")]
pub async fn list_all_bank_transactions(
    id: Uuid,
) -> Result<Vec<BankTransactionOverview>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        crate::server::bank_sync_cache::maybe_lazy_sync_for_user(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new)?;

        return Ok(storage.bank_transactions.list_overview(user_id, id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/bank-transactions/:id/restore")]
pub async fn restore_bank_transaction(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        if !storage.bank_transactions.restore(user_id, id).await? {
            return Err(ServerFnError::new(
                "Transaction not found or not in dismissed state",
            ));
        }
    }

    Ok(())
}

#[post("/api/bank-accounts/:id/transactions")]
pub async fn create_manual_bank_transaction(
    id: Uuid,
    date: chrono::NaiveDate,
    description: String,
    amount: Money,
    reference: Option<String>,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::auth_context,
            storage::bank_transactions::NewBankTransaction,
        };

        let (storage, user_id) = auth_context().await?;

        let description = description.trim().to_string();
        if description.is_empty() {
            return Err(ServerFnError::new("Description is required"));
        }
        if amount.amount == 0 || amount.amount == i64::MIN {
            return Err(ServerFnError::new("Amount must be non-zero"));
        }
        let reference = reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(str::to_string);

        let account = storage
            .bank_accounts
            .find(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;
        if !account.is_manual {
            return Err(ServerFnError::new(
                "Manual transactions can only be added to manual bank accounts",
            ));
        }
        if amount.currency != account.currency {
            return Err(ServerFnError::new(format!(
                "Account currency changed to {}. Please reload and try again.",
                account.currency
            )));
        }

        storage
            .bank_transactions
            .create(
                user_id,
                id,
                NewBankTransaction {
                    external_id: format!("manual-{}", Uuid::new_v4()),
                    date,
                    amount,
                    original: None,
                    description,
                    reference,
                },
            )
            .await?;
    }

    Ok(())
}

#[post("/api/bank-transactions/:id/dismiss")]
pub async fn dismiss_bank_transaction(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        if !storage.bank_transactions.dismiss(user_id, id).await? {
            return Err(ServerFnError::new(
                "Transaction not found or already processed",
            ));
        }
    }

    Ok(())
}

#[post("/api/bank-accounts/:id/sync")]
pub async fn sync_bank_account_detail(
    id: Uuid,
    force: Option<bool>,
) -> Result<SyncResult, ServerFnError> {
    super::list::sync_bank_account(id, force).await
}

#[post("/api/bank-accounts/:id/disconnect")]
pub async fn disconnect_bank_account(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let account = storage
            .bank_accounts
            .find_syncable(id, Some(user_id))
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

        if account.is_manual {
            return Err(ServerFnError::new("This bank account is already manual"));
        }

        storage
            .bank_accounts
            .disconnect_from_provider(user_id, id)
            .await?;
        crate::server::bank_sync_cache::clear_sync_attempt(id);

        if let Some(session) = account.session {
            let remaining = storage
                .bank_accounts
                .count_for_connection(session.connection_id)
                .await?;

            if remaining == 0 {
                if let Ok(provider) = crate::bank_sync::get_provider(&session.provider_id).await {
                    let _ = provider.revoke_session(&session.provider_session_id).await;
                }

                storage
                    .bank_accounts
                    .delete_connection(user_id, session.connection_id)
                    .await?;
            }
        }
    }

    Ok(())
}

#[component]
pub fn BankAccountDetail(id: Uuid) -> Element {
    let nav = use_navigator();
    let active_ledger = crate::layouts::signed_in::use_active_ledger();
    let account_resource = use_server_future(move || get_bank_account_detail(id))?;
    let mut balance_resource = use_resource(move || get_bank_account_balance(id));
    let mut txns_resource = use_resource(move || list_all_bank_transactions(id));

    let mut status_filter = use_signal(|| "pending");

    let mut action_error = use_signal(|| None::<String>);
    let mut action_warning = use_signal(|| None::<String>);
    let mut action_success = use_signal(|| None::<String>);
    let mut syncing = use_signal(|| false);
    let mut dismissing = use_signal(|| None::<Uuid>);
    let mut confirm_dismiss = use_signal(|| None::<Uuid>);
    let mut restoring = use_signal(|| None::<Uuid>);
    let mut disconnecting = use_signal(|| false);
    let mut confirm_disconnect = use_signal(|| false);
    let mut show_add_form = use_signal(|| false);
    let mut new_date = use_signal(|| chrono::Local::now().naive_local().date());
    let mut new_description = use_signal(String::new);
    let mut new_amount = use_signal(String::new);
    let mut new_reference = use_signal(String::new);
    let mut adding_txn = use_signal(|| false);
    let mut add_txn_error = use_signal(|| None::<String>);

    let account = match account_resource() {
        Some(Ok(a)) => a,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "{err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading..." }
                }
            };
        }
    };

    let handle_sync = move |_| async move {
        action_error.set(None);
        action_warning.set(None);
        action_success.set(None);
        syncing.set(true);
        match sync_bank_account_detail(id, Some(true)).await {
            Ok(result) => {
                if result.rejected_count > 0 {
                    action_warning.set(Some(result.summary_message()));
                } else {
                    action_success.set(Some(result.summary_message()));
                }
                txns_resource.restart();
                balance_resource.restart();
            }
            Err(err) => action_error.set(Some(err.to_string())),
        }
        syncing.set(false);
    };

    let handle_dismiss = move |txn_id: Uuid| async move {
        action_error.set(None);
        dismissing.set(Some(txn_id));
        match dismiss_bank_transaction(txn_id).await {
            Ok(_) => txns_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
        dismissing.set(None);
        confirm_dismiss.set(None);
    };

    let handle_restore = move |txn_id: Uuid| async move {
        action_error.set(None);
        restoring.set(Some(txn_id));
        match restore_bank_transaction(txn_id).await {
            Ok(_) => txns_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
        restoring.set(None);
    };

    let handle_disconnect = move |_| async move {
        action_error.set(None);
        action_warning.set(None);
        action_success.set(None);
        disconnecting.set(true);
        match disconnect_bank_account(id).await {
            Ok(_) => {
                action_success.set(Some(
                    "Bank connection disconnected. The account is now manual.".to_string(),
                ));
                let _ = nav.push(crate::Route::BankAccounts {});
            }
            Err(err) => {
                action_error.set(Some(err.to_string()));
                disconnecting.set(false);
                confirm_disconnect.set(false);
            }
        }
    };

    let account_currency = account.currency.clone();
    let account_minor_unit = minor_unit_for(&account_currency);

    let handle_add_txn = move |_| {
        let account_currency = account_currency.clone();
        async move {
            add_txn_error.set(None);
            let desc = new_description();
            let desc = desc.trim().to_string();
            if desc.is_empty() {
                add_txn_error.set(Some("Description is required.".to_string()));
                return;
            }
            let amount_str = new_amount();
            let amount = match Money::parse(&amount_str, account_currency) {
                Ok(money) if money.amount != 0 => money,
                Ok(_) => {
                    add_txn_error.set(Some("Amount must be non-zero.".to_string()));
                    return;
                }
                Err(err) => {
                    add_txn_error.set(Some(err));
                    return;
                }
            };
            adding_txn.set(true);
            match create_manual_bank_transaction(
                id,
                new_date(),
                desc,
                amount,
                Some(new_reference())
                    .filter(|r| !r.trim().is_empty())
                    .map(|r| r.trim().to_string()),
            )
            .await
            {
                Ok(_) => {
                    show_add_form.set(false);
                    new_description.set(String::new());
                    new_amount.set(String::new());
                    new_reference.set(String::new());
                    new_date.set(chrono::Local::now().naive_local().date());
                    txns_resource.restart();
                }
                Err(err) => add_txn_error.set(Some(err.to_string())),
            }
            adding_txn.set(false);
        }
    };

    let all_txns: Vec<BankTransactionOverview> =
        txns_resource().and_then(Result::ok).unwrap_or_default();

    let filter = status_filter();
    let filtered_txns: Vec<_> = all_txns
        .iter()
        .filter(|txn| txn.status == filter)
        .cloned()
        .collect();

    let pending_count = all_txns.iter().filter(|t| t.status == "pending").count();
    let linked_count = all_txns.iter().filter(|t| t.status == "linked").count();
    let dismissed_count = all_txns.iter().filter(|t| t.status == "dismissed").count();

    let account_name = account.display_name().to_string();
    let is_manual = account.is_manual;
    let amount_placeholder = format!(
        "e.g. {} or -{}",
        format_minor(150 * 10i64.pow(account_minor_unit), account_minor_unit),
        format_minor(50 * 10i64.pow(account_minor_unit), account_minor_unit),
    );

    let current_assignment = account.assignment.clone();
    let multi_ledger = active_ledger.ledgers().len() > 1;

    rsx! {
        Page {
            PageHeader {
                title: "{account_name}",
                subtitle: if is_manual {
                    format!("Manual · {}", account.currency)
                } else {
                    format!("{} · {}", account.aspsp_name.as_deref().unwrap_or("Unknown bank"), account.currency)
                },
                detail: rsx! {
                    if let Some(iban) = account.iban.as_deref() {
                        p { class: "mt-1.5 wrap-anywhere text-t2 font-figures font-semibold tabular-nums", "{iban}" }
                    }
                    if let Some(ref assignment) = current_assignment {
                        p { class: "mt-1 text-sm text-t3 wrap-anywhere",
                            "Assigned to {assignment.ledger_name} · {assignment.internal_account_name}"
                        }
                    }
                },
                div { class: "flex flex-wrap items-center gap-3",
                    ButtonLink {
                        kind: button::Kind::Secondary,
                        to: crate::Route::BankAccountEdit {
                            id,
                        },
                        "Edit"
                    }
                    if is_manual {
                        ButtonLink {
                            kind: button::Kind::Secondary,
                            to: crate::Route::BankConnect {
                                source_id: Some(id),
                            },
                            "Connect to bank"
                        }
                    } else {
                        Button {
                            kind: button::Kind::Secondary,
                            disabled: syncing(),
                            onclick: handle_sync,
                            if syncing() {
                                "Syncing..."
                            } else {
                                "Sync now"
                            }
                        }
                        if confirm_disconnect() {
                            Button {
                                kind: button::Kind::Danger,
                                class: "max-tablet:ml-auto",
                                disabled: disconnecting(),
                                onclick: handle_disconnect,
                                if disconnecting() {
                                    "Disconnecting..."
                                } else {
                                    "Confirm disconnect"
                                }
                            }
                            Button {
                                kind: button::Kind::Secondary,
                                onclick: move |_| confirm_disconnect.set(false),
                                "Cancel"
                            }
                        } else {
                            Button {
                                kind: button::Kind::Secondary,
                                onclick: move |_| confirm_disconnect.set(true),
                                "Disconnect"
                            }
                        }
                    }
                    ButtonLink {
                        kind: button::Kind::Secondary,
                        class: "max-tablet:hidden",
                        to: crate::Route::BankAccounts {},
                        "Back"
                    }
                }
            }

            if current_assignment.is_none() {
                Notice {
                    div { class: "flex flex-wrap items-center justify-between gap-3",
                        span {
                            "This bank account is not assigned to a ledger. Newly imported transactions cannot be posted until you assign it."
                        }
                        ButtonLink {
                            kind: button::Kind::Secondary,
                            size: button::Size::Small,
                            to: crate::Route::BankAccountEdit { id },
                            "Assign to ledger"
                        }
                    }
                }
            }

            if let Some(err) = action_error() {
                Notice { tone: Tone::Error, "{err}" }
            }
            if let Some(warn) = action_warning() {
                Notice { tone: Tone::Warning, "{warn}" }
            }
            if let Some(msg) = action_success() {
                Notice { tone: Tone::Success, "{msg}" }
            }

            match balance_resource() {
                None => rsx! {
                    Notice { "Loading balance..." }
                },
                Some(Err(err)) => rsx! {
                    Notice { tone: Tone::Warning, "Could not load bank balance: {err}" }
                },
                Some(Ok(cmp)) => rsx! {
                    Metrics {
                        if let Some(ref assignment) = current_assignment {
                            Metric {
                                label: "Internal balance",
                                caption: "{assignment.ledger_name} · {assignment.internal_account_name}",
                                "{cmp.internal_balance}"
                            }
                        } else {
                            Metric {
                                label: "Internal balance",
                                tone: metrics::Tone::Muted,
                                caption: "Assign to a ledger to compare",
                                "Unassigned"
                            }
                        }
                        if let Some(ref balance) = cmp.bank_balance {
                            Metric {
                                label: "Bank balance",
                                caption: "{balance.currency} · from last sync",
                                "{balance}"
                            }
                        } else {
                            Metric { label: "Bank balance", tone: metrics::Tone::Muted, "Unavailable" }
                        }
                        if let Some(ref diff) = cmp.difference {
                            Metric {
                                label: "Difference",
                                tone: if diff.amount == 0 { metrics::Tone::Positive } else { metrics::Tone::Negative },
                                caption: if diff.amount == 0 { "Balanced" } else { "Bank vs. ledger mismatch" },
                                "{diff}"
                            }
                        } else {
                            Metric { label: "Difference", tone: metrics::Tone::Muted, "-" }
                        }
                    }
                },
            }

            if is_manual {
                div { class: "flex flex-wrap items-center gap-3",
                    Button {
                        size: button::Size::Small,
                        onclick: move |_| {
                            let next = !show_add_form();
                            show_add_form.set(next);
                        },
                        if show_add_form() {
                            "Cancel"
                        } else {
                            "Add transaction"
                        }
                    }
                }
                if show_add_form() {
                    div {
                        class: "flex flex-col gap-4 rounded-card bg-s1 p-4",
                        div { class: "grid gap-4 tablet:grid-cols-2",
                            Field { label: "Date", r#for: "new-txn-date",
                                Input { kind: input::Kind::Date,
                                    id: "new-txn-date",
                                    value: new_date().format("%Y-%m-%d").to_string(),
                                    oninput: move |value: String| {
                                        if let Ok(d) = value.parse::<chrono::NaiveDate>() {
                                            new_date.set(d);
                                        }
                                    },
                                }
                            }
                            Field { label: "Amount ({account.currency})", r#for: "new-txn-amount",
                                Input {
                                    kind: input::Kind::Amount,
                                    id: "new-txn-amount",
                                    placeholder: "{amount_placeholder}",
                                    value: new_amount,
                                    oninput: move |value| new_amount.set(value),
                                }
                            }
                            Field { label: "Description", r#for: "new-txn-desc",
                                Input {
                                    id: "new-txn-desc",
                                    placeholder: "e.g. Office supplies",
                                    value: new_description,
                                    oninput: move |value| new_description.set(value),
                                }
                            }
                            Field { label: "Reference (optional)", r#for: "new-txn-ref",
                                Input {
                                    id: "new-txn-ref",
                                    placeholder: "e.g. INV-001",
                                    value: new_reference,
                                    oninput: move |value| new_reference.set(value),
                                }
                            }
                        }
                        if let Some(err) = add_txn_error() {
                            Notice { tone: Tone::Error, "{err}" }
                        }
                        div { class: "flex flex-wrap items-center gap-3",
                            Button {
                                disabled: adding_txn(),
                                onclick: handle_add_txn,
                                if adding_txn() {
                                    "Adding..."
                                } else {
                                    "Save transaction"
                                }
                            }
                        }
                    }
                }
            }

            div { class: "grid grid-cols-3 gap-1.5 tablet:flex tablet:gap-3 max-tablet:*:px-1 max-tablet:*:text-xs",
                Button {
                    kind: if filter == "pending" { button::Kind::Primary } else { button::Kind::Secondary },
                    size: button::Size::Small,
                    onclick: move |_| status_filter.set("pending"),
                    "Pending ({pending_count})"
                }
                Button {
                    kind: if filter == "linked" { button::Kind::Primary } else { button::Kind::Secondary },
                    size: button::Size::Small,
                    onclick: move |_| status_filter.set("linked"),
                    "Linked ({linked_count})"
                }
                Button {
                    kind: if filter == "dismissed" { button::Kind::Primary } else { button::Kind::Secondary },
                    size: button::Size::Small,
                    onclick: move |_| status_filter.set("dismissed"),
                    "Dismissed ({dismissed_count})"
                }
            }

            if txns_resource().is_none() {
                Notice { "Loading transactions..." }
            } else if filtered_txns.is_empty() {
                EmptyState {
                    title: if filter == "pending" {
                        "No pending transactions"
                    } else if filter == "linked" {
                        "No linked transactions"
                    } else {
                        "No dismissed transactions"
                    },
                    description: if filter == "pending" {
                        "All imported transactions have been posted or dismissed."
                    } else if filter == "linked" {
                        "No bank transactions have been linked to journal entries yet."
                    } else {
                        "No transactions have been dismissed."
                    },
                }
            } else {
                Table {
                    thead {
                        tr {
                            Column { "Date" }
                            Column { "Description" }
                            Column { right: true, "Amount" }
                            Column { right: true, "Actions" }
                        }
                    }
                    tbody {
                        for txn in filtered_txns {
                            Row {
                                Cell { kind: table::Kind::Date, "{txn.date}" }
                                Cell { kind: table::Kind::Name,
                                    div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                        span { class: "font-medium text-t1 wrap-anywhere", "{txn.description}" }
                                        if let Some(ref r) = txn.reference {
                                            span { class: "text-sm text-t3 font-figures font-semibold tabular-nums wrap-anywhere",
                                                "{r}"
                                            }
                                        }
                                        if let Some(label) = match txn.ledger_id {
                                            None => Some("Unassigned".to_string()),
                                            Some(lid)
                                                if multi_ledger
                                                    || current_assignment
                                                        .as_ref()
                                                        .map(|a| a.ledger_id)
                                                        != Some(lid) =>
                                            {
                                                Some(
                                                    active_ledger
                                                        .for_id(lid)
                                                        .map(|l| l.name)
                                                        .unwrap_or_else(|| "Other ledger".to_string()),
                                                )
                                            }
                                            Some(_) => None,
                                        } {
                                            span { class: "text-xs text-t3 wrap-anywhere",
                                                "{label}"
                                            }
                                        }
                                    }
                                }
                                Cell { kind: table::Kind::Amount,
                                    span { class: if txn.is_inflow() { "text-pos" } else { "text-neg" },
                                        "{txn.amount}"
                                    }
                                    if let Some(ref orig) = txn.original {
                                        span { class: "block text-sm text-t3",
                                            "{txn.amount.format_receipt(\"Orig.\", orig)}"
                                        }
                                    }
                                }
                                Cell { kind: table::Kind::Actions,
                                    div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                        if txn.status == "pending" {
                                            if let Some(post_ledger_id) = txn
                                                .ledger_id
                                                .filter(|id| active_ledger.can_write(*id))
                                            {
                                                ButtonLink {
                                                    size: button::Size::Small,
                                                    to: crate::Route::NewTransactionFromBank {
                                                        ledger_id: post_ledger_id,
                                                        bank_txn_id: txn.id,
                                                    },
                                                    "Post"
                                                }
                                            }
                                            if confirm_dismiss() == Some(txn.id) {
                                                span { class: "text-sm text-t3",
                                                    "Dismiss?"
                                                }
                                                Button {
                                                    kind: button::Kind::Danger,
                                                    size: button::Size::Small,
                                                    class: "max-tablet:ml-auto",
                                                    disabled: dismissing() == Some(txn.id),
                                                    onclick: move |_| handle_dismiss(txn.id),
                                                    "Yes, dismiss"
                                                }
                                                Button {
                                                    kind: button::Kind::Secondary,
                                                    size: button::Size::Small,
                                                    onclick: move |_| confirm_dismiss.set(None),
                                                    "Cancel"
                                                }
                                            } else {
                                                Button {
                                                    kind: button::Kind::Secondary,
                                                    size: button::Size::Small,
                                                    onclick: move |_| confirm_dismiss.set(Some(txn.id)),
                                                    "Dismiss"
                                                }
                                            }
                                        } else if txn.status == "linked" {
                                            if let Some(txn_id) = txn.linked_transaction_id {
                                                if let Some(ledger_id) = txn
                                                    .ledger_id
                                                    .filter(|lid| active_ledger.can_write(*lid))
                                                {
                                                    ButtonLink {
                                                        kind: button::Kind::Secondary,
                                                        size: button::Size::Small,
                                                        to: crate::Route::EditTransaction {
                                                            ledger_id,
                                                            id: txn_id,
                                                        },
                                                        "View journal entry"
                                                    }
                                                } else if let Some(ledger_id) = txn
                                                    .ledger_id
                                                    .filter(|lid| active_ledger.for_id(*lid).is_some())
                                                {
                                                    ButtonLink {
                                                        kind: button::Kind::Secondary,
                                                        size: button::Size::Small,
                                                        to: crate::Route::Transactions { ledger_id },
                                                        "View ledger"
                                                    }
                                                }
                                            }
                                        } else if txn.status == "dismissed" {
                                            Button {
                                                kind: button::Kind::Secondary,
                                                size: button::Size::Small,
                                                disabled: restoring() == Some(txn.id),
                                                onclick: move |_| handle_restore(txn.id),
                                                if restoring() == Some(txn.id) {
                                                    "Restoring..."
                                                } else {
                                                    "Restore"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
