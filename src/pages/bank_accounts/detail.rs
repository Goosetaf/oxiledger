use super::layout::{Action, BankAccountsContext, SyncTrigger};
use crate::components::{
    currency::figure::AmountFigure,
    ui::{
        button, icon, input, Button, ButtonLink, DetailCard, DetailSection, Fact, Facts, Field,
        Icon, IconButton, IconLink, Input, Notice, Tone,
    },
};
use crate::models::bank_sync::{
    BankAccountBalanceComparison, BankAccountBalanceView, BankAccountSummary, BankTransaction,
    BankTransactionOverview, LazySyncState,
};
use crate::models::currency::Money;
use crate::Route;
use dioxus::prelude::*;
use std::collections::HashSet;
use strum::VariantArray;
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

#[get("/api/bank-accounts/:id/sync-state")]
pub async fn get_bank_account_sync_state(id: Uuid) -> Result<LazySyncState, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return crate::server::bank_sync_cache::lazy_sync_state(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new);
    }

    #[allow(unreachable_code)]
    Ok(LazySyncState::Idle)
}

#[get("/api/bank-accounts/:id/balance")]
pub async fn get_bank_account_balance(
    id: Uuid,
) -> Result<BankAccountBalanceView, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let lazy_sync = crate::server::bank_sync_cache::lazy_sync_state(&storage, user_id, id)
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
            return Ok(BankAccountBalanceView {
                comparison: BankAccountBalanceComparison {
                    bank_account_id: id,
                    internal_balance,
                    bank_balance: None,
                    difference: None,
                },
                last_synced_at: account.last_synced_at,
                lazy_sync: LazySyncState::Idle,
            });
        }

        let difference = match (&account.balance, &account.assignment) {
            (Some(bank), Some(_)) => bank.checked_sub(&internal_balance),
            _ => None,
        };

        return Ok(BankAccountBalanceView {
            comparison: BankAccountBalanceComparison {
                bank_account_id: id,
                internal_balance,
                bank_balance: account.balance,
                difference,
            },
            last_synced_at: account.last_synced_at,
            lazy_sync,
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
    let context = use_context::<BankAccountsContext>();
    let BankAccountsContext {
        accounts,
        mut notices,
        run,
        ..
    } = context;
    let sync_state_resource = use_resource(move || {
        let is_manual = accounts
            .read()
            .iter()
            .find(|a| a.id == id)
            .is_some_and(|a| a.is_manual);
        async move {
            if is_manual {
                return Ok(LazySyncState::Idle);
            }
            get_bank_account_sync_state(id).await
        }
    });
    let balance_resource = use_resource(move || {
        accounts.read();
        get_bank_account_balance(id)
    });
    use_effect(move || {
        let state_due = matches!(
            &*sync_state_resource.read(),
            Some(Ok(state)) if state.should_refresh()
        );
        let balance_due = matches!(
            &*balance_resource.read(),
            Some(Ok(view)) if view.lazy_sync.should_refresh()
        );
        if state_due || balance_due {
            run((id, Action::Sync(SyncTrigger::Lazy)));
        }
    });
    let mut confirm_disconnect = use_signal(|| false);

    use_drop(move || {
        notices.write().remove(&id);
    });

    let Some(account) = accounts.read().iter().find(|a| a.id == id).cloned() else {
        return rsx! {
            DetailCard { name: "Bank account",
                Notice { tone: Tone::Error, "Bank account not found" }
            }
        };
    };
    let bank = account.aspsp_name.as_deref().unwrap_or("Unknown bank");
    let action = context.action(id);
    let busy = action.is_some();
    let syncing = action.is_some_and(Action::is_sync);
    let last_synced_at = match &*balance_resource.read() {
        Some(Ok(view)) => view.last_synced_at,
        _ => account.last_synced_at,
    };
    let label = match account.aspsp_country.as_deref() {
        _ if account.is_manual => format!("Manual · {}", account.currency),
        Some(country) => format!("{bank}, {country} · {}", account.currency),
        None => format!("{bank} · {}", account.currency),
    };
    let assigned = account.assignment.is_some();

    rsx! {
        DetailCard {
            name: account.display_name(),
            code: account.secondary_iban().map(str::to_string),
            label,
            full_length: true,
            actions: rsx! {
                if !account.is_manual {
                    IconButton {
                        label: if syncing { "Syncing..." } else { "Sync now" },
                        disabled: busy,
                        onclick: move |_| run((id, Action::Sync(SyncTrigger::Manual))),
                        Icon {
                            kind: icon::Kind::Sync,
                            class: if syncing { "size-5.5 animate-[spin_1s_linear_infinite_reverse]" } else { "size-5.5" },
                        }
                    }
                }
                IconLink { to: Route::BankAccountEdit { id }, label: "Edit",
                    Icon { kind: icon::Kind::Edit }
                }
            },

            if !assigned {
                Notice {
                    div { class: "flex flex-wrap items-center justify-between gap-3",
                        span {
                            "This bank account is not assigned to a ledger. Newly imported transactions cannot be posted until you assign it."
                        }
                        ButtonLink {
                            kind: button::Kind::Neutral,
                            size: button::Size::Small,
                            to: Route::BankAccountEdit { id },
                            "Assign to ledger"
                        }
                    }
                }
            }

            if let Some(notice) = notices.read().get(&id) {
                Notice { tone: notice.tone, "{notice.message}" }
            }

            div { class: "grid items-start gap-8 @3xl:grid-cols-2",
                match &*balance_resource.read() {
                    None => rsx! {
                        div { class: "min-h-40",
                            Notice { "Loading balance..." }
                        }
                    },
                    Some(Err(err)) => rsx! {
                        Notice { tone: Tone::Warning, "Could not load bank balance: {err}" }
                    },
                    Some(Ok(view)) => rsx! {
                        Balance {
                            bank: (!account.is_manual).then(|| bank.to_string()),
                            assigned,
                            comparison: view.comparison.clone(),
                        }
                    },
                }

                DetailSection { title: "Connection",
                    Facts {
                        if !account.is_manual {
                            Fact {
                                label: "Last synced",
                                caption: last_synced_at.map(|at| at.format("%H:%M").to_string()),
                                {
                                    last_synced_at
                                        .map_or("Never".to_string(), |at| at.format("%-d %b %Y").to_string())
                                }
                            }
                        }
                        Fact { label: "Status",
                            span { class: if account.is_expired() { "text-warn" }, "{account.status()}" }
                        }
                        Fact {
                            label: "Linked account",
                            caption: account.assignment.as_ref().map(|a| a.ledger_name.clone()),
                            {
                                account
                                    .assignment
                                    .as_ref()
                                    .map(|a| a.internal_account_name.as_str())
                                    .unwrap_or("Unassigned")
                            }
                        }
                    }
                    div { class: "mt-5 flex flex-wrap items-center gap-3",
                        if account.is_manual {
                            ButtonLink {
                                kind: button::Kind::Neutral,
                                size: button::Size::Small,
                                to: Route::BankConnect {
                                    source_id: Some(id),
                                },
                                "Connect to bank"
                            }
                        } else {
                            if account.is_expired() {
                                ButtonLink {
                                    size: button::Size::Small,
                                    to: Route::BankConnect {
                                        source_id: None,
                                    },
                                    "Reconnect"
                                }
                            }
                            Button {
                                kind: button::Kind::Neutral,
                                size: button::Size::Small,
                                disabled: busy,
                                onclick: move |_| confirm_disconnect.toggle(),
                                if confirm_disconnect() {
                                    "Cancel"
                                } else {
                                    "Disconnect"
                                }
                            }
                            if confirm_disconnect() {
                                Button {
                                    kind: button::Kind::Danger,
                                    size: button::Size::Small,
                                    disabled: busy,
                                    onclick: move |_| run((id, Action::Disconnect)),
                                    if action == Some(Action::Disconnect) {
                                        "Disconnecting..."
                                    } else {
                                        "Confirm disconnect"
                                    }
                                }
                            }
                        }
                        Button {
                            kind: button::Kind::Danger,
                            size: button::Size::Small,
                            class: "ml-auto",
                            disabled: busy,
                            onclick: move |_| run((id, Action::Remove)),
                            "Remove"
                        }
                    }
                }
            }

            BankTransactions { account }
        }
    }
}

#[component]
fn Balance(bank: Option<String>, assigned: bool, comparison: BankAccountBalanceComparison) -> Element {
    let BankAccountBalanceComparison {
        internal_balance,
        bank_balance,
        difference,
        ..
    } = comparison;
    let from_bank = bank.as_ref().zip(bank_balance);

    rsx! {
        section { class: "min-w-0",
            p { class: "text-sm font-medium text-t2",
                if let Some((bank, _)) = &from_bank {
                    "Balance at {bank}"
                } else {
                    "Balance in the ledger"
                }
            }
            if let Some((_, balance)) = &from_bank {
                AmountFigure { amount: balance.clone() }
            } else if assigned {
                AmountFigure { amount: internal_balance.clone() }
            } else {
                p { class: "mt-1 text-2xl font-bold text-t2", "Unassigned" }
                p { class: "mt-1 text-sm text-t3", "Assign to a ledger to track its balance." }
            }
            if let Some(bank) = &bank {
                div { class: "mt-6",
                    Facts {
                        if from_bank.is_some() {
                            if assigned {
                                Fact { label: "Balance in the ledger", "{internal_balance}" }
                            } else {
                                Fact {
                                    label: "Balance in the ledger",
                                    caption: "Assign to a ledger to compare",
                                    "Unassigned"
                                }
                            }
                        } else {
                            Fact { label: "Balance at {bank}", "Unavailable" }
                        }
                        if let Some(difference) = difference {
                            Fact {
                                label: "Difference",
                                caption: if difference.amount == 0 { "Balanced" } else { "Bank vs. ledger mismatch" },
                                span { class: if difference.amount == 0 { "text-pos" } else { "text-neg" },
                                    "{difference}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, VariantArray)]
enum TransactionFilter {
    Pending,
    Linked,
    Dismissed,
}

impl TransactionFilter {
    fn status(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Linked => "linked",
            Self::Dismissed => "dismissed",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Linked => "Linked",
            Self::Dismissed => "Dismissed",
        }
    }

    fn empty_message(self) -> &'static str {
        match self {
            Self::Pending => "All imported transactions have been posted or dismissed.",
            Self::Linked => "No bank transactions have been linked to journal entries yet.",
            Self::Dismissed => "No transactions have been dismissed.",
        }
    }
}

#[component]
fn BankTransactions(account: BankAccountSummary) -> Element {
    let id = account.id;
    let active_ledger = crate::layouts::signed_in::use_active_ledger();
    let multi_ledger = active_ledger.ledgers().len() > 1;
    let assigned_ledger_id = account.assignment.as_ref().map(|a| a.ledger_id);
    let BankAccountsContext {
        accounts,
        mut notices,
        ..
    } = use_context();
    let mut transactions = use_resource(move || {
        accounts.read();
        list_all_bank_transactions(id)
    });
    let mut cached_transactions = use_signal(|| None::<Vec<BankTransactionOverview>>);
    use_effect(move || {
        if let Some(Ok(list)) = transactions.read().as_ref() {
            if cached_transactions.peek().as_deref() != Some(list.as_slice()) {
                cached_transactions.set(Some(list.clone()));
            }
        }
    });
    let mut filter = use_signal(|| TransactionFilter::Pending);
    let mut adding = use_signal(|| false);
    let mut confirming = use_signal(|| None::<Uuid>);
    let mut working = use_signal(HashSet::<Uuid>::new);

    let handle_dismiss = move |txn_id: Uuid| async move {
        if !working.write().insert(txn_id) {
            return;
        }
        notices.write().remove(&id);
        match dismiss_bank_transaction(txn_id).await {
            Ok(_) => transactions.restart(),
            Err(err) => {
                notices.write().insert(id, super::layout::AccountNotice::other(Tone::Error, err.to_string()));
            }
        }
        working.write().remove(&txn_id);
        confirming.set(None);
    };

    let handle_restore = move |txn_id: Uuid| async move {
        if !working.write().insert(txn_id) {
            return;
        }
        notices.write().remove(&id);
        match restore_bank_transaction(txn_id).await {
            Ok(_) => transactions.restart(),
            Err(err) => {
                notices.write().insert(id, super::layout::AccountNotice::other(Tone::Error, err.to_string()));
            }
        }
        working.write().remove(&txn_id);
    };

    let current = transactions.read();
    let cached = cached_transactions.read();
    let (load_error, items) = match &*current {
        Some(Ok(list)) => (None, Some(list.as_slice())),
        Some(Err(err)) => (Some(err), cached.as_deref()),
        None => (None, cached.as_deref()),
    };
    let matching = |wanted: TransactionFilter| {
        items
            .into_iter()
            .flat_map(|list| list.iter())
            .filter(move |txn| txn.status == wanted.status())
    };

    rsx! {
        DetailSection { title: "Transactions",
            div { class: "flex flex-wrap items-center gap-2",
                div { class: "grid grid-cols-3 gap-1.5 @max-sm:w-full @max-sm:*:px-1 @max-sm:*:text-xs @sm:flex @sm:gap-2",
                    for option in TransactionFilter::VARIANTS.iter().copied() {
                        Button {
                            kind: if filter() == option { button::Kind::Secondary } else { button::Kind::Neutral },
                            size: button::Size::Small,
                            class: if filter() == option { "translate-y-0.75 shadow-pressed" } else { "" },
                            aria_pressed: filter() == option,
                            onclick: move |_| filter.set(option),
                            {option.label()}
                            if items.is_some() {
                                span { class: "font-figures tabular-nums opacity-75",
                                    {matching(option).count().to_string()}
                                }
                            }
                        }
                    }
                }
                if account.is_manual {
                    Button {
                        kind: button::Kind::Neutral,
                        size: button::Size::Small,
                        class: "@max-lg:w-full @lg:ml-auto",
                        onclick: move |_| adding.toggle(),
                        if adding() {
                            "Cancel"
                        } else {
                            Icon { kind: icon::Kind::Add, class: "size-4.5" }
                            "Add transaction"
                        }
                    }
                }
            }

            if account.is_manual {
                NewBankTransaction {
                    account_id: id,
                    currency: account.currency.clone(),
                    open: adding,
                    onadded: move |_| transactions.restart(),
                }
            }

            if let Some(err) = load_error {
                Notice { tone: Tone::Warning, class: "mt-4",
                    "Could not load transactions: {err}"
                }
            }

            match items {
                None if load_error.is_some() => rsx! {},
                None => rsx! {
                    Notice { class: "mt-4", "Loading transactions..." }
                },
                Some(_) if matching(filter()).next().is_none() => rsx! {
                    div { class: "mt-5",
                        p { class: "font-medium", "No {filter().status()} transactions" }
                        p { class: "mt-1 text-sm text-t2", {filter().empty_message()} }
                    }
                },
                Some(_) => rsx! {
                    ul {
                        class: "mt-3 @max-lg:divide-y @max-lg:divide-line",
                        role: "list",
                        for txn in matching(filter()) {
                            TransactionRow {
                                key: "{txn.id}",
                                txn: txn.clone(),
                                filter: filter(),
                                multi_ledger,
                                assigned_ledger_id,
                                confirming,
                                working: working.read().contains(&txn.id),
                                ondismiss: handle_dismiss,
                                onrestore: handle_restore,
                            }
                        }
                    }
                },
            }
        }
    }
}

#[component]
fn TransactionRow(
    txn: BankTransactionOverview,
    filter: TransactionFilter,
    multi_ledger: bool,
    assigned_ledger_id: Option<Uuid>,
    confirming: Signal<Option<Uuid>>,
    working: bool,
    ondismiss: EventHandler<Uuid>,
    onrestore: EventHandler<Uuid>,
) -> Element {
    let id = txn.id;
    let active_ledger = crate::layouts::signed_in::use_active_ledger();
    let ledger_label = match txn.ledger_id {
        None => Some("Unassigned".to_string()),
        Some(lid) if multi_ledger || assigned_ledger_id != Some(lid) => Some(
            active_ledger
                .for_id(lid)
                .map(|l| l.name)
                .unwrap_or_else(|| "Other ledger".to_string()),
        ),
        Some(_) => None,
    };

    rsx! {
        li { class: "grid min-h-13 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1 py-3 @lg:py-2 @lg:grid-cols-[5.5rem_minmax(0,1fr)_auto_auto]",
            span { class: "font-figures text-sm font-medium text-t3 @max-lg:order-3",
                {txn.date.format("%-d %b %Y").to_string()}
            }
            span { class: "min-w-0 @max-lg:order-1",
                span { class: "block wrap-anywhere", "{txn.description}" }
                if let Some(reference) = &txn.reference {
                    span { class: "block font-figures text-sm text-t3 wrap-anywhere",
                        "{reference}"
                    }
                }
                if let Some(original) = &txn.original {
                    span { class: "block font-figures text-sm text-t3 wrap-anywhere",
                        {txn.amount.format_receipt("Orig.", original)}
                    }
                }
                if let Some(label) = ledger_label {
                    span { class: "block text-xs text-t3 wrap-anywhere",
                        "{label}"
                    }
                }
            }
            span {
                class: "text-right font-figures font-medium tabular-nums whitespace-nowrap @max-lg:order-2 @max-lg:self-start",
                class: if txn.is_inflow() { "text-pos" },
                "{txn.amount}"
            }
            span { class: "flex items-center justify-end gap-1 @max-lg:order-4",
                match filter {
                    TransactionFilter::Pending => rsx! {
                        if let Some(post_ledger_id) = txn.ledger_id.filter(|lid| active_ledger.can_write(*lid)) {
                            ButtonLink {
                                kind: button::Kind::Neutral,
                                size: button::Size::Small,
                                aria_label: "Post {txn.description}",
                                to: Route::NewTransactionFromBank {
                                    ledger_id: post_ledger_id,
                                    bank_txn_id: id,
                                },
                                "Post"
                            }
                        }
                        IconButton { label: "Dismiss", onclick: move |_| confirming.set(Some(id)),
                            Icon { kind: icon::Kind::Close }
                        }
                    },
                    TransactionFilter::Linked => rsx! {
                        if let Some(transaction_id) = txn.linked_transaction_id {
                            if let Some(ledger_id) = txn.ledger_id.filter(|lid| active_ledger.can_write(*lid)) {
                                ButtonLink {
                                    kind: button::Kind::Neutral,
                                    size: button::Size::Small,
                                    to: Route::EditTransaction {
                                        ledger_id,
                                        id: transaction_id,
                                    },
                                    "View journal entry"
                                }
                            } else if let Some(ledger_id) = txn.ledger_id.filter(|lid| active_ledger.for_id(*lid).is_some()) {
                                ButtonLink {
                                    kind: button::Kind::Neutral,
                                    size: button::Size::Small,
                                    to: Route::Transactions { ledger_id },
                                    "View ledger"
                                }
                            }
                        }
                    },
                    TransactionFilter::Dismissed => rsx! {
                        Button {
                            kind: button::Kind::Neutral,
                            size: button::Size::Small,
                            disabled: working,
                            onclick: move |_| onrestore(id),
                            if working {
                                "Restoring..."
                            } else {
                                "Restore"
                            }
                        }
                    },
                }
            }
            if confirming() == Some(id) {
                span { class: "order-5 col-span-full flex flex-wrap items-center gap-2 @lg:col-start-2",
                    span { class: "text-sm text-t2", "Dismiss?" }
                    Button {
                        kind: button::Kind::Neutral,
                        size: button::Size::Small,
                        onclick: move |_| confirming.set(None),
                        "Cancel"
                    }
                    Button {
                        kind: button::Kind::Danger,
                        size: button::Size::Small,
                        disabled: working,
                        onclick: move |_| ondismiss(id),
                        "Yes, dismiss"
                    }
                }
            }
        }
    }
}

#[component]
fn NewBankTransaction(
    account_id: Uuid,
    currency: String,
    open: Signal<bool>,
    onadded: EventHandler,
) -> Element {
    let mut date = use_signal(|| chrono::Local::now().naive_local().date());
    let mut description = use_signal(String::new);
    let mut amount = use_signal(String::new);
    let mut reference = use_signal(String::new);
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let amount_label = format!("Amount ({currency})");
    let unit = 10i64.pow(Money::zero(&currency).minor_unit());
    let amount_placeholder = format!(
        "e.g. {} or {}",
        Money::new(150 * unit, &currency).input_amount(),
        Money::new(-50 * unit, &currency).input_amount(),
    );

    let handle_add = move |_| {
        let currency = currency.clone();
        async move {
            error.set(None);
            let text = description().trim().to_string();
            if text.is_empty() {
                error.set(Some("Description is required.".to_string()));
                return;
            }
            let money = match Money::parse(&amount(), currency) {
                Ok(money) if money.amount != 0 => money,
                Ok(_) => {
                    error.set(Some("Amount must be non-zero.".to_string()));
                    return;
                }
                Err(err) => {
                    error.set(Some(err));
                    return;
                }
            };
            let entered_reference = Some(reference().trim().to_string()).filter(|r| !r.is_empty());
            saving.set(true);
            match create_manual_bank_transaction(account_id, date(), text, money, entered_reference)
                .await
            {
                Ok(_) => {
                    open.set(false);
                    description.set(String::new());
                    amount.set(String::new());
                    reference.set(String::new());
                    date.set(chrono::Local::now().naive_local().date());
                    onadded(());
                }
                Err(err) => error.set(Some(err.to_string())),
            }
            saving.set(false);
        }
    };

    if !open() {
        return rsx! {};
    }

    rsx! {
        div { class: "mt-4 flex flex-col gap-4 rounded-lg bg-s2 p-4",
            div { class: "grid gap-4 @lg:grid-cols-2",
                Field { label: "Date", r#for: "new-txn-date",
                    Input {
                        kind: input::Kind::Date,
                        id: "new-txn-date",
                        value: date().format("%Y-%m-%d").to_string(),
                        oninput: move |value: String| {
                            if let Ok(value) = value.parse() {
                                date.set(value);
                            }
                        },
                    }
                }
                Field { label: amount_label, r#for: "new-txn-amount",
                    Input {
                        kind: input::Kind::Amount,
                        id: "new-txn-amount",
                        placeholder: amount_placeholder,
                        value: amount,
                        oninput: move |value| amount.set(value),
                    }
                }
                Field { label: "Description", r#for: "new-txn-desc",
                    Input {
                        id: "new-txn-desc",
                        placeholder: "e.g. Office supplies",
                        value: description,
                        oninput: move |value| description.set(value),
                    }
                }
                Field { label: "Reference (optional)", r#for: "new-txn-ref",
                    Input {
                        id: "new-txn-ref",
                        placeholder: "e.g. INV-001",
                        value: reference,
                        oninput: move |value| reference.set(value),
                    }
                }
            }
            if let Some(err) = error() {
                Notice { tone: Tone::Error, "{err}" }
            }
            div {
                Button {
                    size: button::Size::Small,
                    disabled: saving(),
                    onclick: handle_add,
                    if saving() {
                        "Adding..."
                    } else {
                        "Save transaction"
                    }
                }
            }
        }
    }
}
