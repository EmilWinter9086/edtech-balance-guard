use receipt_sender::{
    account_balance_request, configure_recharge_request, decide_delivery, decode_envelope,
    email_request, require_success, DeliveryDecision, ServiceError,
};
use std::env;
use std::process::Command;

fn request(request: String) -> Result<String, ServiceError> {
    let mut lines = request.split("\r\n");
    let method_and_url = lines
        .next()
        .ok_or_else(|| ServiceError::Transport("empty request".into()))?;
    let mut parts = method_and_url.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let url = parts.next().unwrap_or_default();
    let mut command = Command::new("curl");
    command.args([
        "--fail-with-body",
        "--silent",
        "--show-error",
        "-X",
        method,
        url,
    ]);
    let mut body = None;
    while let Some(line) = lines.next() {
        if let Some(value) = line.strip_prefix("Authorization: ") {
            command.args(["-H", value]);
        } else if let Some(value) = line.strip_prefix("Content-Type: ") {
            command.args(["-H", &format!("Content-Type: {value}")]);
        } else if line.is_empty() {
            body = Some(lines.collect::<Vec<_>>().join("\r\n"));
            break;
        }
    }
    if let Some(body) = body {
        command.args(["--data", &body]);
    }
    let output = command
        .output()
        .map_err(|error| ServiceError::Transport(error.to_string()))?;
    if !output.status.success() {
        return Err(ServiceError::Transport(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| ServiceError::Transport(error.to_string()))
}

fn balance_from_response(body: &str) -> Result<f64, ServiceError> {
    let envelope = decode_envelope(body)?;
    let value = envelope.data.trim_matches('"');
    value.parse::<f64>().or_else(|_| {
        ["balance", "balance_usd"]
            .iter()
            .find_map(|field| {
                body.split(&format!("\"{field}\":"))
                    .nth(1)
                    .and_then(|part| part.split([',', '}']).next())
                    .and_then(|number| number.parse().ok())
            })
            .ok_or_else(|| ServiceError::InvalidEnvelope("balance is not numeric".into()))
    })
}

fn main() -> Result<(), ServiceError> {
    let key = env::var("INFRAI_API_KEY").map_err(|_| ServiceError::MissingKey)?;
    let base_url = "https://api.infrai.cc";
    // canonical capability marker: infrai.account.autorecharge.configure
    let trigger = 5.0;
    let course = "Rust async migration lab";
    let recipient = env::var("INFRAI_EMAIL_TO").map_err(|_| ServiceError::MissingRecipient)?;

    println!("course={course} deadline=2026-11-01");
    let balance_response = request(account_balance_request(base_url, &key))?;
    let balance = balance_from_response(&balance_response)?;
    match decide_delivery(balance, trigger) {
        DeliveryDecision::ConfigureRecharge => {
            println!("balance={balance:.2}; recharge decision selected");
            require_success(&request(configure_recharge_request(
                base_url, &key, trigger, 25.0,
            ))?)?;
            require_success(&request(email_request(
                base_url,
                &key,
                &recipient,
                "Recharge scheduled",
                "Course delivery remains queued for the deadline.",
            ))?)?;
        }
        DeliveryDecision::Deliver => println!("balance={balance:.2}; deliver course content"),
    }
    println!("same key and base URL serve account.autorecharge.configure and email.send");
    Ok(())
}
