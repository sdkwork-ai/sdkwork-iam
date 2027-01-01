//! Email delivery primitives shared by the IAM verification issuer and
//! the messaging admin store.
//!
//! Two transports cover the whole seeded provider catalog:
//!
//! - **SMTP** (`transport: "smtp"` presets — enterprise mailboxes and the
//!   cloud direct-mail products): provided by `sdkwork-open-libs`
//!   `sdkwork-open-smtp` (implicit TLS, STARTTLS, plain connections, auth).
//! - **HTTP APIs** (`transport: "http_api"`): SendGrid, Resend, Mailgun
//!   and Postmark provided by `sdkwork-open-libs` email adapters.
//!
//! Callers own the record-first contract (queued record committed
//! before dispatch); these helpers only perform the wire call and
//! report sent/failed.

use std::time::Duration;

use sdkwork_open::messaging::EmailSender as _;

/// SMTP connection security, from the account `encryption` config key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SmtpEncryption {
    /// Implicit TLS from the first byte (typically port 465).
    Ssl,
    /// Plain connect, then `STARTTLS` upgrade (typically port 587).
    StartTls,
    /// Plaintext (local relays and development servers).
    None,
}

impl SmtpEncryption {
    pub fn from_config(value: Option<&str>) -> Self {
        match value
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("ssl") | Some("tls") | Some("smtps") => Self::Ssl,
            Some("starttls") | Some("start_tls") => Self::StartTls,
            _ => Self::None,
        }
    }

    pub fn default_port(&self) -> u16 {
        match self {
            Self::Ssl => 465,
            Self::StartTls => 587,
            Self::None => 25,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SmtpDeliveryConfig {
    pub host: String,
    pub port: u16,
    pub encryption: SmtpEncryption,
    pub username: Option<String>,
    pub secret: Option<String>,
}

/// Validates an email address for the receiving field.
pub fn validate_email_address(value: &str, field: &str) -> Result<(), String> {
    let trimmed = value.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= 320
        && trimmed.matches('@').count() == 1
        && trimmed
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
        && !trimmed.chars().any(|ch| {
            ch.is_whitespace()
                || ch == '<'
                || ch == '>'
                || (ch as u32) < 0x20
                || (ch as u32) == 0x7f
        });
    if valid {
        Ok(())
    } else {
        Err(format!("invalid email address for {field}: {value:?}"))
    }
}

/// Sends one HTML email through the open-libs SMTP client.
pub async fn send_email_smtp(
    config: SmtpDeliveryConfig,
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> Result<Option<String>, String> {
    validate_email_address(from_address, "from address")?;
    validate_email_address(to, "recipient address")?;
    let implicit_tls = matches!(config.encryption, SmtpEncryption::Ssl);
    let use_tls = !matches!(config.encryption, SmtpEncryption::None);
    let from = match from_name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(name) => format!("{name} <{from_address}>"),
        None => from_address.to_owned(),
    };
    let client = sdkwork_open::smtp::SmtpClient::new(sdkwork_open::smtp::SmtpConfig {
        host: config.host,
        port: config.port,
        use_tls,
        implicit_tls,
        username: config.username,
        password: config.secret,
        from_email: from_address.to_owned(),
        max_send_retries: 2,
    });
    let message = sdkwork_open::messaging::EmailMessage {
        from,
        to: vec![to.to_owned()],
        subject: subject.to_owned(),
        html: Some(html_body.to_owned()),
        ..sdkwork_open::messaging::EmailMessage::default()
    };
    client
        .send_email_message(&message)
        .await
        .map(|_| None)
        .map_err(|error| error.to_string())
}

// ------------------------------------------------------------ HTTP APIs

/// Sends one HTML email through an SDKWork open-libs email provider adapter
/// (`sendgrid`, `resend`, `mailgun`, `postmark`). Returns the provider message id
/// when the API reports one.
#[allow(clippy::too_many_arguments)] // mirrors the providers' common send fields
pub async fn send_email_http_api(
    provider: &str,
    config: &serde_json::Value,
    secret: Option<&str>,
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> Result<Option<String>, String> {
    let config_str = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| config.get(*key))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let require_secret = |secret: Option<&str>| -> Result<String, String> {
        secret
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                format!(
                    "not_configured: {provider} email provider account has no readable secret configured"
                )
            })
    };
    validate_email_address(from_address, "from address")?;
    validate_email_address(to, "recipient address")?;

    let transport: std::sync::Arc<dyn sdkwork_open::core::HttpTransport> = std::sync::Arc::new(
        sdkwork_open::core::transport::ReqwestTransport::new(Duration::from_secs(5))
            .map_err(|error| format!("failed to build email API HTTP client: {error}"))?,
    );
    let from = match from_name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(name) => format!("{name} <{from_address}>"),
        None => from_address.to_owned(),
    };
    let message = sdkwork_open::messaging::EmailMessage {
        from,
        to: vec![to.to_string()],
        subject: subject.to_string(),
        html: Some(html_body.to_string()),
        ..sdkwork_open::messaging::EmailMessage::default()
    };
    let base = config_str(&["apiBaseUrl", "api_base_url", "endpoint"]);
    let result = match provider {
        "sendgrid" => {
            let mut client =
                sdkwork_open::sendgrid::SendGridClient::new(require_secret(secret)?, transport);
            if let Some(base) = base {
                client = client.with_base_url(base);
            }
            client.send_email(&message).await
        }
        "resend" => {
            let mut client =
                sdkwork_open::resend::ResendClient::new(require_secret(secret)?, transport);
            if let Some(base) = base {
                client = client.with_base_url(base);
            }
            client.send_email(&message).await
        }
        "postmark" => {
            let mut client =
                sdkwork_open::postmark::PostmarkClient::new(require_secret(secret)?, transport);
            if let Some(base) = base {
                client = client.with_base_url(base);
            }
            client.send_email(&message).await
        }
        "mailgun" => {
            let Some(domain) = config_str(&["domain"]) else {
                return Err(
                    "not_configured: mailgun email provider account has no domain configured"
                        .to_owned(),
                );
            };
            let mut client = sdkwork_open::mailgun::MailgunClient::new(
                require_secret(secret)?,
                domain,
                transport,
            );
            if let Some(base) = base {
                let trimmed = base.trim_end_matches('/');
                let base_url = if trimmed.ends_with("/v3") {
                    trimmed.to_string()
                } else {
                    format!("{trimmed}/v3")
                };
                client = client.with_base_url(base_url);
            }
            client.send_email(&message).await
        }
        other => {
            return Err(format!(
                "email provider `{other}` has no wired HTTP API dispatch"
            ));
        }
    }
    .map_err(|error| format!("{provider} email API request failed: {error}"))?;
    Ok(result.message_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[tokio::test]
    async fn smtp_plain_delivery_against_local_mock_server() {
        use std::io::{BufRead, BufReader};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock smtp");
        let port = listener.local_addr().expect("mock smtp addr").port();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let captured_sink = captured.clone();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut seen = String::new();
                let mut write_line = |line: &str| {
                    let _ = stream.write_all(format!("{line}\r\n").as_bytes());
                    let _ = stream.flush();
                };
                write_line("220 mock.smtp ready");
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            seen.push_str(&line);
                            let upper = line.to_ascii_uppercase();
                            if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                                write_line("250 mock.smtp");
                            } else if upper.starts_with("MAIL FROM") {
                                write_line("250 OK");
                            } else if upper.starts_with("RCPT TO") {
                                write_line("250 OK");
                            } else if upper.trim() == "DATA" {
                                write_line("354 End data with <CR><LF>.<CR><LF>");
                                loop {
                                    line.clear();
                                    match reader.read_line(&mut line) {
                                        Ok(0) | Err(_) => break,
                                        Ok(_) => {
                                            seen.push_str(&line);
                                            if line.trim() == "." {
                                                break;
                                            }
                                        }
                                    }
                                }
                                write_line("250 queued");
                            } else if upper.starts_with("QUIT") {
                                write_line("221 Bye");
                                break;
                            } else {
                                write_line("250 OK");
                            }
                        }
                    }
                }
                *captured_sink.lock().expect("capture lock") = seen;
            }
        });

        let config = SmtpDeliveryConfig {
            host: "127.0.0.1".to_owned(),
            port,
            encryption: SmtpEncryption::None,
            username: None,
            secret: None,
        };
        let result = send_email_smtp(
            config,
            "no-reply@example.com",
            Some("SDKWork"),
            "user@example.com",
            "Your verification code",
            "<p>Your code is 123456</p>",
        )
        .await;
        assert!(result.is_ok(), "smtp delivery failed: {result:?}");
        let captured = captured.lock().expect("capture lock").clone();
        assert!(
            captured.contains("RCPT TO:<user@example.com>"),
            "{captured}"
        );
        assert!(captured.contains("123456"), "{captured}");
    }

    #[test]
    fn email_address_validation_rejects_injection_shapes() {
        assert!(validate_email_address("user@example.com", "to").is_ok());
        assert!(validate_email_address("a@b", "to").is_ok());
        for invalid in [
            "user@@example.com",
            "userexample.com",
            "@example.com",
            "user@",
            "user name@example.com",
            "user@example.com\r\nRCPT TO:<evil@x.io>",
            "user<evil>@example.com",
            "",
        ] {
            assert!(
                validate_email_address(invalid, "to").is_err(),
                "{invalid:?} must be rejected"
            );
        }
    }

    #[tokio::test]
    async fn smtp_auth_plain_fallback_when_login_rejected() {
        use std::io::{BufRead, BufReader};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock smtp");
        let port = listener.local_addr().expect("mock smtp addr").port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut write_line = |line: &str| {
                    let _ = stream.write_all(format!("{line}\r\n").as_bytes());
                    let _ = stream.flush();
                };
                write_line("220 mock.smtp ready");
                let mut line = String::new();
                let mut in_data = false;
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let upper = line.to_ascii_uppercase();
                            if in_data {
                                if line.trim() == "." {
                                    in_data = false;
                                    write_line("250 queued");
                                }
                                continue;
                            }
                            if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                                write_line("250-mock.smtp");
                                write_line("250-AUTH PLAIN LOGIN");
                                write_line("250 OK");
                            } else if upper.starts_with("AUTH LOGIN") {
                                write_line("504 LOGIN not offered");
                            } else if upper.starts_with("AUTH PLAIN") {
                                write_line("235 Authentication successful");
                            } else if upper.starts_with("MAIL FROM") || upper.starts_with("RCPT TO")
                            {
                                write_line("250 OK");
                            } else if upper.trim() == "DATA" {
                                in_data = true;
                                write_line("354 go ahead");
                            } else if upper.starts_with("QUIT") {
                                write_line("221 Bye");
                                break;
                            } else {
                                write_line("250 OK");
                            }
                        }
                    }
                }
            }
        });

        let config = SmtpDeliveryConfig {
            host: "127.0.0.1".to_owned(),
            port,
            encryption: SmtpEncryption::None,
            username: Some("no-reply@example.com".to_owned()),
            secret: Some("mailbox-secret".to_owned()),
        };
        let result = send_email_smtp(
            config,
            "no-reply@example.com",
            None,
            "user@example.com",
            "Your code",
            "<p>Your code is 123456</p>",
        )
        .await;
        assert!(result.is_ok(), "plain fallback delivery failed: {result:?}");
    }

    #[test]
    fn smtp_encryption_and_default_ports() {
        assert_eq!(
            SmtpEncryption::from_config(Some("ssl")),
            SmtpEncryption::Ssl
        );
        assert_eq!(
            SmtpEncryption::from_config(Some("starttls")),
            SmtpEncryption::StartTls
        );
        assert_eq!(SmtpEncryption::Ssl.default_port(), 465);
        assert_eq!(SmtpEncryption::StartTls.default_port(), 587);
    }
}
