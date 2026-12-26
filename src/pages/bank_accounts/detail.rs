use super::layout::{Action, BankAccountsContext};
use crate::components::{
    currency::figure::AmountFigure,
    ui::{
        button, icon, input, Button, ButtonLink, Confirm, DetailCard, DetailSection, Fact, Facts,
        Field, Icon, IconButton, IconLink, Input, Notice, Tone,
    },
};
use crate::models::bank_sync::{
    BankAccountBalanceComparison, BankAccountSummary, BankTransaction, BankTransactionOverview,
    SyncResult,
};
use crate::models::currency::Money;
use crate::Route;
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts/:id")]
pub async fn get_bank_account_detail(id: Uuid) -> Result<BankAccountSummary, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        crate::server::bank_sync_cache::maybe_lazy_sync_for_user(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new)?;

        let account = storage
            .bank_accounts
            .find(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

        let internal_balance_currency = storage.currencies.for_user(user_id).await?;
        let internal_amount = match account.internal_account_id {
            Some(account_id) => storage.accounts.balance(user_id, account_id).await?,
            None => 0,
        };
        let internal_balance = Money::new(internal_amount, internal_balance_currency);

        if account.is_manual {
            return Ok(BankAccountBalanceComparison {
                bank_account_id: id,
                internal_balance,
                bank_balance: None,
                difference: None,
            });
        }

        let difference = match (&account.balance, account.internal_account_id) {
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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
            server::auth::{extract_context, require_auth},
            storage::bank_transactions::NewBankTransaction,
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
    let BankAccountsContext {
        accounts,
        running,
        mut notices,
        run,
    } = use_context();
    let balance_resource = use_resource(move || {
        accounts.read();
        async move {
            let comparison = get_bank_account_balance(id).await?;
            let latest = get_bank_account_detail(id).await.ok();
            Ok::<_, ServerFnError>((comparison, latest))
        }
    });
    let mut confirming = use_signal(|| None::<Action>);
    let mut disconnect_button = use_signal(|| None);
    let mut remove_button = use_signal(|| None);

    use_effect(use_reactive(&use_route::<Route>(), move |_| {
        confirming.set(None)
    }));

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
    let action = running.read().get(&id).copied();
    let busy = action.is_some();
    let syncing = action == Some(Action::Sync);
    let last_synced_at = match &*balance_resource.read() {
        Some(Ok((_, Some(latest)))) => latest.last_synced_at,
        _ => account.last_synced_at,
    };
    let label = match account.aspsp_country.as_deref() {
        _ if account.is_manual => format!("Manual · {}", account.currency),
        Some(country) => format!("{bank}, {country} · {}", account.currency),
        None => format!("{bank} · {}", account.currency),
    };

    rsx! {
        DetailCard {
            name: account.display_name(),
            code: account.name.as_ref().and(account.iban.clone()),
            label,
            full_length: true,
            actions: rsx! {
                if !account.is_manual {
                    IconButton {
                        label: if syncing { "Syncing..." } else { "Sync now" },
                        disabled: busy,
                        onclick: move |_| {
                            confirming.set(None);
                            run((id, Action::Sync));
                        },
                        Icon {
                            kind: icon::Kind::Sync,
                            class: if syncing { "size-5.5 animate-spin" } else { "size-5.5" },
                        }
                    }
                }
                IconLink { to: Route::BankAccountEdit { id }, label: "Edit",
                    Icon { kind: icon::Kind::Edit }
                }
            },

            if let Some((tone, message)) = notices.read().get(&id) {
                Notice { tone: *tone, "{message}" }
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
                    Some(Ok((comparison, _))) => rsx! {
                        Balance { bank, is_manual: account.is_manual, comparison: comparison.clone() }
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
                        Fact { label: "Linked account",
                            {account.internal_account_name.as_deref().unwrap_or("None")}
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
                                onclick: move |_| confirming.set(Some(Action::Disconnect)),
                                onmounted: move |event: MountedEvent| disconnect_button.set(Some(event.data())),
                                if action == Some(Action::Disconnect) {
                                    "Disconnecting..."
                                } else {
                                    "Disconnect"
                                }
                            }
                        }
                        Button {
                            kind: button::Kind::Danger,
                            size: button::Size::Small,
                            class: "ml-auto",
                            disabled: busy,
                            onclick: move |_| confirming.set(Some(Action::Remove)),
                            onmounted: move |event: MountedEvent| remove_button.set(Some(event.data())),
                            "Remove"
                        }
                        if confirming() == Some(Action::Disconnect) {
                            Confirm {
                                question: "Disconnect {account.display_name()}?",
                                action: "Confirm disconnect",
                                trigger: disconnect_button,
                                onconfirm: move |_| run((id, Action::Disconnect)),
                                onclose: move |_| confirming.set(None),
                            }
                        }
                        if confirming() == Some(Action::Remove) {
                            Confirm {
                                question: "Remove {account.display_name()}?",
                                action: "Confirm remove",
                                trigger: remove_button,
                                onconfirm: move |_| run((id, Action::Remove)),
                                onclose: move |_| confirming.set(None),
                            }
                        }
                    }
                }
            }

            BankTransactions { account }
        }
    }
}

#[component]
fn Balance(bank: String, is_manual: bool, comparison: BankAccountBalanceComparison) -> Element {
    let BankAccountBalanceComparison {
        internal_balance,
        bank_balance,
        difference,
        ..
    } = comparison;
    let bank_balance = bank_balance.filter(|_| !is_manual);
    let from_bank = bank_balance.is_some();

    rsx! {
        section { class: "min-w-0",
            p { class: "text-sm font-medium text-t2",
                if from_bank {
                    "Balance at {bank}"
                } else {
                    "Balance in the ledger"
                }
            }
            AmountFigure { amount: bank_balance.unwrap_or_else(|| internal_balance.clone()) }
            if !is_manual {
                div { class: "mt-6",
                    Facts {
                        if from_bank {
                            Fact { label: "Balance in the ledger", "{internal_balance}" }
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

#[component]
fn BankTransactions(account: BankAccountSummary) -> Element {
    let id = account.id;
    let BankAccountsContext {
        accounts,
        mut notices,
        ..
    } = use_context();
    let mut transactions = use_resource(move || {
        accounts.read();
        list_all_bank_transactions(id)
    });
    let mut filter = use_signal(|| "pending");
    let mut adding = use_signal(|| false);
    let mut confirming = use_signal(|| None::<Uuid>);
    let mut working = use_signal(|| None::<Uuid>);

    let handle_dismiss = move |txn_id: Uuid| async move {
        notices.write().remove(&id);
        working.set(Some(txn_id));
        match dismiss_bank_transaction(txn_id).await {
            Ok(_) => transactions.restart(),
            Err(err) => {
                notices.write().insert(id, (Tone::Error, err.to_string()));
            }
        }
        working.set(None);
        confirming.set(None);
    };

    let handle_restore = move |txn_id: Uuid| async move {
        notices.write().remove(&id);
        working.set(Some(txn_id));
        match restore_bank_transaction(txn_id).await {
            Ok(_) => transactions.restart(),
            Err(err) => {
                notices.write().insert(id, (Tone::Error, err.to_string()));
            }
        }
        working.set(None);
    };

    let all: Vec<BankTransactionOverview> = transactions().and_then(Result::ok).unwrap_or_default();
    let count = |status: &str| all.iter().filter(|txn| txn.status == status).count();
    let shown: Vec<_> = all.iter().filter(|txn| txn.status == filter()).collect();

    rsx! {
        DetailSection { title: "Transactions",
            div { class: "flex flex-wrap items-center gap-2",
                div { class: "grid grid-cols-3 gap-1.5 @max-sm:w-full @max-sm:*:px-1 @max-sm:*:text-xs @sm:flex @sm:gap-2",
                    for (status , label) in [("pending", "Pending"), ("linked", "Linked"), ("dismissed", "Dismissed")] {
                        Button {
                            kind: if filter() == status { button::Kind::Secondary } else { button::Kind::Neutral },
                            size: button::Size::Small,
                            class: if filter() == status { "translate-y-0.75 shadow-pressed" } else { "" },
                            aria_pressed: filter() == status,
                            onclick: move |_| filter.set(status),
                            "{label}"
                            span { class: "font-figures tabular-nums opacity-75",
                                {count(status).to_string()}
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

            if transactions.read().is_none() {
                Notice { class: "mt-4", "Loading transactions..." }
            } else if shown.is_empty() {
                div { class: "mt-5",
                    p { class: "font-medium",
                        match filter() {
                            "pending" => "No pending transactions",
                            "linked" => "No linked transactions",
                            _ => "No dismissed transactions",
                        }
                    }
                    p { class: "mt-1 text-sm text-t2",
                        match filter() {
                            "pending" => "All imported transactions have been posted or dismissed.",
                            "linked" => "No bank transactions have been linked to journal entries yet.",
                            _ => "No transactions have been dismissed.",
                        }
                    }
                }
            } else {
                ul {
                    class: "mt-3 @max-lg:divide-y @max-lg:divide-line",
                    role: "list",
                    for txn in shown {
                        TransactionRow {
                            key: "{txn.id}",
                            txn: txn.clone(),
                            confirming,
                            working: working() == Some(txn.id),
                            ondismiss: handle_dismiss,
                            onrestore: handle_restore,
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TransactionRow(
    txn: BankTransactionOverview,
    confirming: Signal<Option<Uuid>>,
    working: bool,
    ondismiss: EventHandler<Uuid>,
    onrestore: EventHandler<Uuid>,
) -> Element {
    let id = txn.id;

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
            }
            span {
                class: "text-right font-figures font-medium tabular-nums whitespace-nowrap @max-lg:order-2 @max-lg:self-start",
                class: if txn.is_inflow() { "text-pos" },
                "{txn.amount}"
            }
            span { class: "flex items-center justify-end gap-1 @max-lg:order-4",
                match txn.status.as_str() {
                    "pending" => rsx! {
                        ButtonLink {
                            kind: button::Kind::Neutral,
                            size: button::Size::Small,
                            aria_label: "Post {txn.description}",
                            to: Route::NewTransactionFromBank {
                                bank_txn_id: id,
                            },
                            "Post"
                        }
                        IconButton { label: "Dismiss", onclick: move |_| confirming.set(Some(id)),
                            Icon { kind: icon::Kind::Close }
                        }
                    },
                    "linked" => rsx! {
                        if let Some(transaction_id) = txn.linked_transaction_id {
                            ButtonLink {
                                kind: button::Kind::Neutral,
                                size: button::Size::Small,
                                to: Route::EditTransaction {
                                    id: transaction_id,
                                },
                                "View journal entry"
                            }
                        }
                    },
                    "dismissed" => rsx! {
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
                    _ => rsx! {},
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
