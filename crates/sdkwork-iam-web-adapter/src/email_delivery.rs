//! Email delivery primitives shared by the IAM verification issuer and
//! the messaging admin store.
//!
//! Two transports cover the whole seeded provider catalog:
//!
//! - **SMTP** (`transport: "smtp"` presets — enterprise mailboxes and the
//!   cloud direct-mail products): a small blocking SMTP client run on
//!   `spawn_blocking`, supporting implicit TLS, STARTTLS, plain
//!   connections and `AUTH LOGIN`.
//! - **HTTP APIs** (`transport: "http_api"`): SendGrid, Resend, Mailgun
//!   and Postmark JSON/form APIs with bearer/basic authentication.
//!
//! Callers own the record-first contract (queued record committed
//! before dispatch); these helpers only perform the wire call and
//! report sent/failed.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};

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

/// RFC 2047-encodes a header value when it contains non-ASCII or
/// CR/LF characters; plain ASCII printable values pass through.
pub fn encode_email_header(value: &str) -> String {
    let needs_encoding = !value.is_ascii()
        || value
            .chars()
            .any(|ch| (ch as u32) < 0x20 || (ch as u32) == 0x7f);
    if !needs_encoding {
        return value.to_owned();
    }
    format!("=?UTF-8?B?{}?=", STANDARD.encode(value.as_bytes()))
}

/// Builds the RFC 5322 message sent in the SMTP `DATA` phase (headers
/// separated from the body by a blank line, CRLF line endings). The
/// caller dot-stuffs lines when writing to the wire.
pub fn build_smtp_message(
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> String {
    let from = match from_name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(name) => format!("{} <{from_address}>", encode_email_header(name)),
        None => from_address.to_owned(),
    };
    let normalized_body = html_body.replace("\r\n", "\n").replace('\n', "\r\n");
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{}",
        encode_email_header(subject),
        normalized_body
    )
}

/// Sends one HTML email over SMTP. Runs the blocking dialogue on
/// `spawn_blocking` (socket timeouts bound every step) so async callers
/// never block the runtime. `Ok(None)` — SMTP rarely returns a message
/// id, and the queue text is not surfaced.
pub async fn send_email_smtp(
    config: SmtpDeliveryConfig,
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> Result<Option<String>, String> {
    let config = config.clone();
    let from_address = from_address.to_owned();
    let from_name = from_name.map(str::to_owned);
    let to = to.to_owned();
    let subject = subject.to_owned();
    let html_body = html_body.to_owned();
    tokio::task::spawn_blocking(move || {
        send_email_smtp_blocking(
            &config,
            &from_address,
            from_name.as_deref(),
            &to,
            &subject,
            &html_body,
        )
    })
    .await
    .map_err(|error| format!("SMTP delivery task failed: {error}"))?
}

enum ConnStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for ConnStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Tls(stream) => stream.read(buffer),
        }
    }
}

impl Write for ConnStream {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buffer),
            Self::Tls(stream) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Tls(stream) => stream.flush(),
        }
    }
}

struct LineSession {
    stream: ConnStream,
    buffer: Vec<u8>,
    position: usize,
}

impl LineSession {
    fn new(stream: ConnStream) -> Self {
        Self {
            stream,
            buffer: Vec::new(),
            position: 0,
        }
    }

    fn fill(&mut self) -> Result<(), String> {
        if self.position > 0 {
            self.buffer.drain(..self.position);
            self.position = 0;
        }
        let mut chunk = [0u8; 4096];
        let read = self
            .stream
            .read(&mut chunk)
            .map_err(|error| format!("SMTP read failed: {error}"))?;
        if read == 0 {
            return Err("SMTP server closed the connection".to_owned());
        }
        self.buffer.extend_from_slice(&chunk[..read]);
        Ok(())
    }

    fn read_line(&mut self) -> Result<String, String> {
        loop {
            if let Some(end) = self.buffer[self.position..]
                .iter()
                .position(|byte| *byte == b'\n')
            {
                let line_end = self.position + end + 1;
                let line = String::from_utf8_lossy(&self.buffer[self.position..line_end])
                    .trim_end_matches(['\r', '\n'])
                    .to_owned();
                self.position = line_end;
                return Ok(line);
            }
            self.fill()?;
        }
    }

    /// Reads a (possibly multi-line) SMTP reply and returns its code
    /// plus the final line.
    fn read_reply(&mut self) -> Result<(u16, String), String> {
        let mut code = 0u16;
        loop {
            let line = self.read_line()?;
            if line.len() >= 3 {
                code = line[..3]
                    .parse::<u16>()
                    .map_err(|_| format!("malformed SMTP reply: {line}"))?;
            }
            if line.len() < 4 || line.as_bytes().get(3) != Some(&b'-') {
                return Ok((code, line));
            }
        }
    }

    fn expect_reply(&mut self, expected: &[u16]) -> Result<String, String> {
        let (code, line) = self.read_reply()?;
        if expected.contains(&code) {
            Ok(line)
        } else {
            Err(format!("unexpected SMTP reply {code}: {line}"))
        }
    }

    fn write_line(&mut self, line: &str) -> Result<(), String> {
        self.stream
            .write_all(line.as_bytes())
            .and_then(|()| self.stream.write_all(b"\r\n"))
            .and_then(|()| self.stream.flush())
            .map_err(|error| format!("SMTP write failed: {error}"))
    }
}

fn smtp_tls_connector() -> Result<rustls::ClientConfig, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if roots.roots.is_empty() {
        return Err("no root certificates available for SMTP TLS".to_owned());
    }
    Ok(rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn send_email_smtp_blocking(
    config: &SmtpDeliveryConfig,
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> Result<Option<String>, String> {
    use std::net::ToSocketAddrs;

    let mut addresses = (config.host.as_str(), config.port)
        .to_socket_addrs()
        .map_err(|error| format!("resolve SMTP host {} failed: {error}", config.host))?;
    let address = addresses
        .next()
        .ok_or_else(|| format!("SMTP host {} resolved to no addresses", config.host))?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(5)).map_err(|error| {
        format!(
            "connect SMTP {}:{} failed: {error}",
            config.host, config.port
        )
    })?;
    tcp.set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|error| format!("set SMTP read timeout failed: {error}"))?;
    tcp.set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|error| format!("set SMTP write timeout failed: {error}"))?;

    let initial_stream = match config.encryption {
        SmtpEncryption::Ssl => {
            let server_name = rustls::pki_types::ServerName::try_from(config.host.clone())
                .map_err(|error| format!("invalid SMTP host for TLS: {error}"))?;
            let tls_config = smtp_tls_connector()?;
            let client =
                rustls::ClientConnection::new(std::sync::Arc::new(tls_config), server_name)
                    .map_err(|error| format!("build SMTP TLS connection failed: {error}"))?;
            ConnStream::Tls(Box::new(rustls::StreamOwned::new(client, tcp)))
        }
        _ => ConnStream::Plain(tcp),
    };
    let mut session = LineSession::new(initial_stream);
    session.expect_reply(&[220])?;
    session.write_line("EHLO localhost")?;
    session.expect_reply(&[250])?;

    if config.encryption == SmtpEncryption::StartTls {
        session.write_line("STARTTLS")?;
        session.expect_reply(&[220])?;
        if session.position != session.buffer.len() {
            return Err("unexpected buffered data before STARTTLS upgrade".to_owned());
        }
        let ConnStream::Plain(tcp_stream) = session.stream else {
            return Err("STARTTLS requested on an already-TLS stream".to_owned());
        };
        tcp_stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| format!("set SMTP read timeout failed: {error}"))?;
        tcp_stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| format!("set SMTP write timeout failed: {error}"))?;
        let server_name = rustls::pki_types::ServerName::try_from(config.host.clone())
            .map_err(|error| format!("invalid SMTP host for TLS: {error}"))?;
        let tls_config = smtp_tls_connector()?;
        let client = rustls::ClientConnection::new(std::sync::Arc::new(tls_config), server_name)
            .map_err(|error| format!("build SMTP TLS connection failed: {error}"))?;
        session = LineSession::new(ConnStream::Tls(Box::new(rustls::StreamOwned::new(
            client, tcp_stream,
        ))));
        session.write_line("EHLO localhost")?;
        session.expect_reply(&[250])?;
    }

    if let Some(username) = config.username.as_deref().filter(|v| !v.is_empty()) {
        session.write_line("AUTH LOGIN")?;
        session.expect_reply(&[334])?;
        session.write_line(&STANDARD.encode(username.as_bytes()))?;
        session.expect_reply(&[334])?;
        session.write_line(&STANDARD.encode(config.secret.as_deref().unwrap_or_default()))?;
        session.expect_reply(&[235])?;
    }

    session.write_line(&format!("MAIL FROM:<{from_address}>"))?;
    session.expect_reply(&[250])?;
    session.write_line(&format!("RCPT TO:<{to}>"))?;
    session.expect_reply(&[250, 251])?;
    session.write_line("DATA")?;
    session.expect_reply(&[354])?;

    let message = build_smtp_message(from_address, from_name, to, subject, html_body);
    for line in message.split("\r\n") {
        if line.starts_with('.') {
            session.write_line(&format!(".{line}"))?;
        } else {
            session.write_line(line)?;
        }
    }
    session.write_line(".")?;
    session.expect_reply(&[250])?;
    let _ = session.write_line("QUIT");
    Ok(None)
}

// ------------------------------------------------------------ HTTP APIs

pub fn sendgrid_mail_payload(
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> serde_json::Value {
    serde_json::json!({
        "personalizations": [{ "to": [{ "email": to }] }],
        "from": { "email": from_address, "name": from_name.unwrap_or_default() },
        "subject": subject,
        "content": [{ "type": "text/html", "value": html_body }],
    })
}

pub fn resend_mail_payload(
    from_address: &str,
    from_name: Option<&str>,
    to: &str,
    subject: &str,
    html_body: &str,
) -> serde_json::Value {
    let from = match from_name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(name) => format!("{name} <{from_address}>"),
        None => from_address.to_owned(),
    };
    serde_json::json!({
        "from": from,
        "to": [to],
        "subject": subject,
        "html": html_body,
    })
}

pub fn postmark_mail_payload(
    from_address: &str,
    to: &str,
    subject: &str,
    html_body: &str,
) -> serde_json::Value {
    serde_json::json!({
        "From": from_address,
        "To": to,
        "Subject": subject,
        "HtmlBody": html_body,
        "MessageStream": "outbound",
    })
}

/// Sends one HTML email through an HTTP-API provider (`sendgrid`,
/// `resend`, `mailgun`, `postmark`). Returns the provider message id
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
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|error| format!("failed to build email API HTTP client: {error}"))?;

    let require_secret = |secret: Option<&str>| -> Result<String, String> {
        secret
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                format!("{provider} email provider account has no readable secret configured")
            })
    };

    let (request, id_fields): (reqwest::RequestBuilder, &[&str]) = match provider {
        "sendgrid" => {
            let base = config_str(&["apiBaseUrl", "api_base_url", "endpoint"])
                .unwrap_or_else(|| "https://api.sendgrid.com".to_owned());
            let payload = sendgrid_mail_payload(from_address, from_name, to, subject, html_body);
            (
                client
                    .post(format!("{}/v3/mail/send", base.trim_end_matches('/')))
                    .bearer_auth(require_secret(secret)?)
                    .json(&payload),
                &["id"],
            )
        }
        "resend" => {
            let base = config_str(&["apiBaseUrl", "api_base_url", "endpoint"])
                .unwrap_or_else(|| "https://api.resend.com".to_owned());
            let payload = resend_mail_payload(from_address, from_name, to, subject, html_body);
            (
                client
                    .post(format!("{}/emails", base.trim_end_matches('/')))
                    .bearer_auth(require_secret(secret)?)
                    .json(&payload),
                &["id"],
            )
        }
        "postmark" => {
            let base = config_str(&["apiBaseUrl", "api_base_url", "endpoint"])
                .unwrap_or_else(|| "https://api.postmarkapp.com".to_owned());
            let payload = postmark_mail_payload(from_address, to, subject, html_body);
            (
                client
                    .post(format!("{}/email", base.trim_end_matches('/')))
                    .header("X-Postmark-Server-Token", require_secret(secret)?)
                    .json(&payload),
                &["MessageID", "MessageId", "id"],
            )
        }
        "mailgun" => {
            let base = config_str(&["apiBaseUrl", "api_base_url", "endpoint"])
                .unwrap_or_else(|| "https://api.mailgun.net".to_owned());
            let Some(domain) = config_str(&["domain"]) else {
                return Err("mailgun email provider account has no domain configured".to_owned());
            };
            let from = match from_name.map(str::trim).filter(|value| !value.is_empty()) {
                Some(name) => format!("{name} <{from_address}>"),
                None => from_address.to_owned(),
            };
            (
                client
                    .post(format!(
                        "{}/v3/{}/messages",
                        base.trim_end_matches('/'),
                        domain
                    ))
                    .basic_auth("api", Some(require_secret(secret)?))
                    .form(&[
                        ("from", from.as_str()),
                        ("to", to),
                        ("subject", subject),
                        ("html", html_body),
                    ]),
                &["id"],
            )
        }
        other => {
            return Err(format!(
                "email provider `{other}` has no wired HTTP API dispatch"
            ));
        }
    };

    let response = request
        .send()
        .await
        .map_err(|error| format!("{provider} email API request failed: {error}"))?;
    let http_status = response.status();
    let header_message_id = response
        .headers()
        .get("x-message-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let text = response.text().await.unwrap_or_default();
    if !http_status.is_success() {
        return Err(format!(
            "{provider} email API responded {http_status}: {}",
            text.chars().take(300).collect::<String>()
        ));
    }
    let body_message_id = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| {
            id_fields
                .iter()
                .find_map(|field| value.get(*field))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
    Ok(body_message_id.or(header_message_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_encoding_applies_rfc2047_only_when_needed() {
        assert_eq!(encode_email_header("Your code"), "Your code");
        let encoded = encode_email_header("【SDKWork】您的验证码");
        assert!(encoded.starts_with("=?UTF-8?B?"), "{encoded}");
        assert!(encoded.ends_with("?="), "{encoded}");
    }

    #[test]
    fn smtp_message_carries_headers_and_html_body() {
        let message = build_smtp_message(
            "no-reply@example.com",
            Some("SDKWork"),
            "user@example.com",
            "Your code",
            "<p>123456</p>\n<p>second</p>",
        );
        assert!(message.starts_with("From: SDKWork <no-reply@example.com>\r\n"));
        assert!(message.contains("To: user@example.com\r\n"));
        assert!(message.contains("Content-Type: text/html; charset=utf-8\r\n\r\n"));
        assert!(message.contains("<p>123456</p>\r\n<p>second</p>"));
    }

    #[test]
    fn http_api_payloads_match_provider_shapes() {
        let sendgrid =
            sendgrid_mail_payload("a@x.io", Some("SDKWork"), "b@y.io", "Code", "<p>1</p>");
        assert_eq!(sendgrid["personalizations"][0]["to"][0]["email"], "b@y.io");
        assert_eq!(sendgrid["from"]["email"], "a@x.io");
        assert_eq!(sendgrid["content"][0]["value"], "<p>1</p>");

        let resend = resend_mail_payload("a@x.io", Some("SDKWork"), "b@y.io", "Code", "<p>1</p>");
        assert_eq!(resend["from"], "SDKWork <a@x.io>");
        assert_eq!(resend["to"][0], "b@y.io");

        let postmark = postmark_mail_payload("a@x.io", "b@y.io", "Code", "<p>1</p>");
        assert_eq!(postmark["From"], "a@x.io");
        assert_eq!(postmark["HtmlBody"], "<p>1</p>");
    }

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
