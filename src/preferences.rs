use crate::navigation::NavPreferences;
use dioxus::prelude::*;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default, deserialize_with = "or_default")]
    pub navigation: NavPreferences,
    #[serde(default, deserialize_with = "or_default")]
    pub last_active_ledger_id: Option<Uuid>,
}

fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    if deserializer.is_human_readable() {
        let stored = serde_json::Value::deserialize(deserializer)?;
        Ok(serde_json::from_value(stored).unwrap_or_default())
    } else {
        T::deserialize(deserializer)
    }
}

#[post("/api/preferences")]
async fn save_preferences(preferences: Preferences) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        storage
            .users
            .save_preferences(user_id, &preferences)
            .await?;
    }

    Ok(())
}

#[derive(Clone, Copy)]
pub struct PreferencesStore {
    current: Signal<Preferences>,
    save_error: Signal<Option<String>>,
    set: Callback<Preferences>,
}

impl PreferencesStore {
    pub fn get(&self) -> Preferences {
        (self.current)()
    }

    pub fn peek(&self) -> Preferences {
        self.current.peek().clone()
    }

    pub fn save_error(&self) -> Option<String> {
        (self.save_error)()
    }

    pub fn set(&self, next: Preferences) {
        self.set.call(next);
    }
}

pub fn use_preferences() -> PreferencesStore {
    use_context()
}

pub fn use_preferences_provider(initial: Preferences) -> PreferencesStore {
    let mut current = use_signal(|| initial.clone());
    let mut saved = use_signal(|| initial);
    let mut save_error = use_signal(|| None::<String>);
    let mut saving = use_signal(|| false);
    let mut queued = use_signal(|| None::<Preferences>);

    let set = use_callback(move |next: Preferences| {
        current.set(next.clone());
        save_error.set(None);

        if saving() {
            queued.set(Some(next));
            return;
        }

        saving.set(true);
        spawn(async move {
            let mut next = next;
            loop {
                match save_preferences(next.clone()).await {
                    Ok(()) => {
                        saved.set(next);
                        save_error.set(None);
                    }
                    Err(err) => save_error.set(Some(err.to_string())),
                }

                match queued.take() {
                    Some(newer) => next = newer,
                    None => break,
                }
            }

            if save_error.peek().is_some() {
                current.set(saved());
            }
            saving.set(false);
        });
    });

    use_context_provider(|| PreferencesStore {
        current,
        save_error,
        set,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_or_unreadable_preferences_fall_back_to_defaults() {
        let read = |stored| serde_json::from_value::<Preferences>(stored).unwrap();

        assert_eq!(read(json!({})), Preferences::default());
        assert_eq!(
            read(json!({ "navigation": 5, "last_active_ledger_id": "bad" })),
            Preferences::default()
        );
    }

    #[test]
    fn what_is_saved_is_read_back_unchanged() {
        let mut preferences = Preferences::default();
        preferences
            .navigation
            .move_later(crate::navigation::Destination::Dashboard);
        preferences.last_active_ledger_id = Some(Uuid::new_v4());

        let saved = serde_json::to_value(&preferences).unwrap();

        assert_eq!(
            serde_json::from_value::<Preferences>(saved).unwrap(),
            preferences
        );
    }

    #[test]
    fn binary_hydration_round_trips_preferences_with_active_ledger() {
        use dioxus::fullstack::Transportable;

        let mut preferences = Preferences::default();
        preferences
            .navigation
            .move_later(crate::navigation::Destination::Dashboard);
        preferences.last_active_ledger_id = Some(Uuid::new_v4());

        let bytes = preferences.transport_to_bytes();
        assert_eq!(
            Preferences::transport_from_bytes(&bytes).ok(),
            Some(preferences)
        );
    }
}
