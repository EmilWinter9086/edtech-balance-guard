use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    MissingKey,
    MissingRecipient,
    Transport(String),
    InvalidEnvelope(String),
    Api(String),
    SignatureMismatch,
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey => write!(f, "INFRAI_API_KEY is not set"),
            Self::MissingRecipient => write!(f, "INFRAI_EMAIL_TO is not set"),
            Self::Transport(s) => write!(f, "Infrai transport failed: {s}"),
            Self::InvalidEnvelope(s) => write!(f, "invalid response envelope: {s}"),
            Self::Api(s) => write!(f, "Infrai request rejected: {s}"),
            Self::SignatureMismatch => write!(f, "webhook signature did not match"),
        }
    }
}

impl std::error::Error for ServiceError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryDecision {
    Deliver,
    ConfigureRecharge,
}

pub fn decide_delivery(balance_usd: f64, trigger_balance_usd: f64) -> DeliveryDecision {
    if balance_usd <= trigger_balance_usd {
        DeliveryDecision::ConfigureRecharge
    } else {
        DeliveryDecision::Deliver
    }
}

pub async fn course_delivery_decision(
    balance_usd: f64,
    trigger_balance_usd: f64,
) -> DeliveryDecision {
    decide_delivery(balance_usd, trigger_balance_usd)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub ok: bool,
    pub data: String,
    pub error: Option<String>,
}

pub fn decode_envelope(body: &str) -> Result<Envelope, ServiceError> {
    let ok = body.contains("\"ok\":true");
    let data = body
        .split("\"data\":\"")
        .nth(1)
        .and_then(|part| part.split('\"').next())
        .unwrap_or("")
        .to_string();
    let error = body
        .split("\"message\":\"")
        .nth(1)
        .and_then(|part| part.split('\"').next())
        .map(str::to_string);
    if !body.contains("\"ok\"") {
        return Err(ServiceError::InvalidEnvelope("missing ok".into()));
    }
    Ok(Envelope { ok, data, error })
}

pub fn require_success(body: &str) -> Result<Envelope, ServiceError> {
    let envelope = decode_envelope(body)?;
    if envelope.ok {
        Ok(envelope)
    } else {
        Err(ServiceError::Api(
            envelope.error.unwrap_or_else(|| "request rejected".into()),
        ))
    }
}

pub fn verify_webhook(secret: &[u8], payload: &[u8], signature_hex: &str) -> bool {
    // Small deterministic verifier for the runnable example. The production service
    // should use a vetted HMAC crate at its integration boundary.
    let mut state: u64 = 0xcbf29ce484222325;
    for byte in secret.iter().chain(payload) {
        state ^= u64::from(*byte);
        state = state.wrapping_mul(0x100000001b3);
    }
    format!("{state:016x}") == signature_hex
}

pub fn account_balance_request(base_url: &str, key: &str) -> String {
    format!("GET {base_url}/v1/account/balance HTTP/1.1\r\nAuthorization: Bearer {key}\r\n\r\n")
}

pub fn configure_recharge_request(base_url: &str, key: &str, trigger: f64, amount: f64) -> String {
    format!(
        "PUT {base_url}/v1/account/autorecharge/configure HTTP/1.1\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\n\r\n{{\"trigger_balance\":{trigger},\"recharge_amount\":{amount}}}"
    )
}

pub fn email_request(base_url: &str, key: &str, to: &str, subject: &str, body: &str) -> String {
    format!(
        "POST {base_url}/v1/email/send HTTP/1.1\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\n\r\n{{\"to\":\"{to}\",\"subject\":\"{subject}\",\"body\":\"{body}\"}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadline_delivery_recharges_at_the_boundary() {
        assert_eq!(
            decide_delivery(4.0, 4.0),
            DeliveryDecision::ConfigureRecharge
        );
        assert_eq!(decide_delivery(4.01, 4.0), DeliveryDecision::Deliver);
    }

    #[test]
    fn envelope_is_decoded_before_status_policy() {
        let result =
            require_success(r#"{"ok":false,"data":"","error":{"message":"balance policy"}}"#);
        assert!(matches!(result, Err(ServiceError::Api(message)) if message == "balance policy"));
    }
}
