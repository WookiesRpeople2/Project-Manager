//! Sends email through Resend.

use serde::Serialize;

use crate::http::error::{AppError, AppResult};

const RESEND_URL: &str = "https://api.resend.com/emails";

#[derive(Clone)]
pub struct EmailClient {
    http: reqwest::Client,
    api_key: String,
    from: String,
}

#[derive(Debug, Clone)]
pub struct OutboundEmail {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
    pub idempotency_key: Option<String>,
}

#[derive(Serialize)]
struct ResendPayload<'a> {
    from: &'a str,
    to: [&'a str; 1],
    subject: &'a str,
    html: &'a str,
    text: &'a str,
}

impl EmailClient {
    pub fn from_env() -> Option<Self> {
        let api_key = std::env::var("RESEND_API_KEY")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())?;
        let from = std::env::var("RESEND_FROM")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Project Manager <onboarding@resend.dev>".into());
        Some(Self {
            http: reqwest::Client::new(),
            api_key,
            from,
        })
    }

    pub async fn send(&self, email: &OutboundEmail) -> AppResult<()> {
        let mut request =
            self.http
                .post(RESEND_URL)
                .bearer_auth(&self.api_key)
                .json(&ResendPayload {
                    from: &self.from,
                    to: [email.to.as_str()],
                    subject: &email.subject,
                    html: &email.html,
                    text: &email.text,
                });
        if let Some(key) = &email.idempotency_key {
            request = request.header("Idempotency-Key", key);
        }

        let response = request
            .send()
            .await
            .map_err(|error| AppError::Internal(format!("resend request failed: {error}")))?;
        if response.status().is_success() {
            return Ok(());
        }

        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        Err(AppError::Internal(format!(
            "resend rejected email ({status}): {body}"
        )))
    }
}
