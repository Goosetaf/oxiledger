use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OidcProviderInfo {
    pub id: String,
    pub name: String,
}
