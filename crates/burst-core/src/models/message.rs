use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub user_id: Uuid,
    pub thread_id: Option<Uuid>,
    pub content: String,
    #[serde(default, with = "crate::time::utc::option")]
    pub edited_at: Option<Timestamp>,
    #[serde(default, with = "crate::time::utc::option")]
    pub deleted_at: Option<Timestamp>,
    #[serde(with = "crate::time::utc")]
    pub created_at: Timestamp,
}
