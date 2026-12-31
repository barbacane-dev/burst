//! Web push (ADR-019): Burst's VAPID key, and sending one encrypted message
//! to a browser's push service.

pub mod encrypt;
pub mod endpoint;
pub mod vapid;

use std::time::Duration;

use sqlx::PgPool;

use crate::config::PushConfig;
use crate::db::push_subscriptions::SubscriptionRow;
use vapid::VapidKey;

/// How long a push service keeps a message for a browser that is offline.
const TTL_SECS: u32 = 24 * 60 * 60;
/// How long one request to a push service may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Push {
    key: VapidKey,
    client: reqwest::Client,
    config: PushConfig,
}

/// What became of one push.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    /// The push service no longer knows the subscription (404 or 410): it is
    /// to be deleted.
    Gone,
    Failed(String),
}

/// A message for one browser.
pub struct Message<'a> {
    pub payload: &'a [u8],
    /// A push service holding an undelivered message with the same topic
    /// replaces it (RFC 8030 §5.4): at most 32 base64url characters.
    pub topic: Option<&'a str>,
}

impl Push {
    /// Push with the instance's VAPID key, generated at the first start.
    pub async fn load(pool: &PgPool, config: PushConfig) -> Result<Self, String> {
        let pkcs8 = crate::db::vapid_keys::ensure_one(pool, VapidKey::generate).await?;
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            // An endpoint is checked against `push.endpoint_hosts`; a redirect
            // would lead past that check.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("cannot build the push client: {e}"))?;
        Ok(Self {
            key: VapidKey::from_pkcs8(&pkcs8)?,
            client,
            config,
        })
    }

    /// The key browsers subscribe with (`applicationServerKey`), base64url.
    pub fn public_key(&self) -> &str {
        self.key.public_key()
    }

    pub fn config(&self) -> &PushConfig {
        &self.config
    }

    /// Encrypts `message` for `subscription` and posts it to its push service.
    pub async fn send(&self, subscription: &SubscriptionRow, message: &Message<'_>) -> Outcome {
        let Some(url) = endpoint::permitted(&subscription.endpoint, &self.config.endpoint_hosts)
        else {
            return Outcome::Failed("the endpoint's host is not in push.endpoint_hosts".into());
        };
        let body = match encrypt::encrypt(message.payload, &subscription.p256dh, &subscription.auth)
        {
            Ok(body) => body,
            Err(e) => return Outcome::Failed(e.to_string()),
        };
        let contact = self
            .config
            .contact
            .as_deref()
            .unwrap_or(&subscription.origin);
        let authorization =
            match self
                .key
                .authorization(&url, contact, jiff::Timestamp::now().as_second())
            {
                Ok(header) => header,
                Err(e) => return Outcome::Failed(e),
            };
        let mut request = self
            .client
            .post(url)
            .header("Authorization", authorization)
            .header("TTL", TTL_SECS.to_string())
            .header("Urgency", "high")
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .body(body);
        if let Some(topic) = message.topic {
            request = request.header("Topic", topic);
        }
        match request.send().await {
            Ok(response) => match response.status().as_u16() {
                200..=299 => Outcome::Delivered,
                404 | 410 => Outcome::Gone,
                status => Outcome::Failed(format!("the push service answered {status}")),
            },
            Err(e) => Outcome::Failed(e.to_string()),
        }
    }
}
