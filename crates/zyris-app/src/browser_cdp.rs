//! The direct CDP path: a browser that is already listening on a DevTools port.
//!
//! [`crate::browser`] reaches the DevTools Protocol through the extension's `chrome.debugger`.
//! That carries one command at a time over the native-messaging socket, needs the extension
//! installed, and exists in Chromium only. This is the other way in: a Chromium-family browser
//! started with `--remote-debugging-port`, whose own endpoint answers on loopback.
//!
//! **The two are not the same tool twice.** The relay reaches a tab somebody is already using and
//! needs nothing set up beyond pressing "Link browsers"; it cannot be used by anything but Zyris,
//! and a person cannot watch. This one needs the port and no extension at all, speaks to any
//! target the browser lists, and leaves the browser's own `/json` endpoint answering anyone else
//! on this machine who knows the port. An agent picks with `via`: `extension` for a browser a
//! person is using, `direct` when Chrome was started for automation.
//!
//! **Nothing here launches a browser.** Starting one would mean choosing a profile, a window and
//! a port for somebody, and a browser that is already running cannot be given a new debugging port
//! from outside — so the honest interface is discovery plus a clear error naming the flag. The
//! endpoint is `ZYRIS_CDP_ENDPOINT` when it is set, `endpoint` on the call when it is given, and
//! `http://127.0.0.1:9222` otherwise, which is Chrome's own default.
//!
//! The protocol itself is the browser's: a command goes out as JSON, one reply comes back with the
//! same `id`, and everything else that arrives is an event. Events belong to a target, not to a
//! request, so they are buffered here and drained by `cdp_events` rather than lost between calls.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Chrome's default `--remote-debugging-port`, and the one every document about it uses.
const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:9222";
/// One command, from connecting to the browser's answer. A page that takes longer is read by the
/// next call, not by holding the agent open.
const CALL_DEADLINE: Duration = Duration::from_secs(30);
/// How many events one target's connection holds before the oldest are dropped.
const MAX_EVENTS: usize = 1000;
/// How many events one `cdp_events` call returns when it is not told a limit.
const DEFAULT_LIMIT: usize = 200;

/// Every DevTools connection open right now, by the WebSocket address it was opened on.
#[derive(Default)]
pub struct Direct {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    next: AtomicU64,
}

/// One target's WebSocket, its in-flight commands, and the events that have arrived on it.
struct Session {
    /// The target this connection belongs to, so `cdp_events` can name it.
    target: String,
    /// Writing is a task of its own; this is how a command reaches it.
    outbox: mpsc::UnboundedSender<Message>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    events: Mutex<Vec<Value>>,
}

impl Session {
    /// Send one command and wait for the reply that carries its id.
    async fn call(&self, id: u64, method: &str, params: &Value) -> Result<Value, String> {
        let (send, answer) = oneshot::channel();
        self.pending.lock().await.insert(id, send);
        let request = json!({ "id": id, "method": method, "params": params });
        if self.outbox.send(Message::text(request.to_string())).is_err() {
            self.pending.lock().await.remove(&id);
            return Err(CLOSED.to_string());
        }
        match tokio::time::timeout(CALL_DEADLINE, answer).await {
            Ok(Ok(reply)) => match reply.get("error") {
                Some(error) => {
                    // CDP's own failure is the tool's answer, message and all.
                    let message = error.get("message").and_then(Value::as_str).unwrap_or("the browser refused the command");
                    Err(message.to_string())
                }
                None => Ok(reply.get("result").cloned().unwrap_or(Value::Null)),
            },
            Ok(Err(_)) => Err(CLOSED.to_string()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(format!("the browser did not answer within {CALL_DEADLINE:?}"))
            }
        }
    }
}

/// What a call answers when the socket under it went away; `send` opens a new one and retries once.
const CLOSED: &str = "the DevTools connection closed";

impl Direct {
    /// The `cdp_*` tools, for the ones an agent asked for with `via: "direct"`.
    pub async fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "cdp_targets" => self.targets(params).await,
            "cdp_send" => self.send(params).await,
            "cdp_events" => self.events(params).await,
            "cdp_attach" | "cdp_detach" => Err(format!(
                "{method} belongs to the extension path: a DevTools endpoint is already open to \
                 commands, and nothing here attaches. Send with `via: \"direct\"` and no attach."
            )),
            other => Err(format!("unknown tool: {other}")),
        }
    }

    /// Every target the endpoint lists, and which browser is answering.
    async fn targets(&self, params: &Value) -> Result<Value, String> {
        let endpoint = endpoint(params);
        let version = get(&endpoint, "/json/version").await?;
        let list = get(&endpoint, "/json/list").await?;
        let targets = list
            .as_array()
            .map(|targets| {
                targets
                    .iter()
                    .map(|target| {
                        json!({
                            "id": target.get("id").cloned().unwrap_or(Value::Null),
                            "type": target.get("type").cloned().unwrap_or(Value::Null),
                            "title": target.get("title").cloned().unwrap_or(Value::Null),
                            "url": target.get("url").cloned().unwrap_or(Value::Null),
                            "attached": target.get("attached").cloned().unwrap_or(Value::Null),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(json!({
            "endpoint": endpoint,
            "browser": version.get("Browser").cloned().unwrap_or(Value::Null),
            "targets": targets,
        }))
    }

    /// One command, against the target it names or the first page the browser lists.
    async fn send(&self, params: &Value) -> Result<Value, String> {
        let method = params
            .get("method")
            .and_then(Value::as_str)
            .filter(|method| !method.is_empty())
            .ok_or("`method` must be a CDP method name, such as \"Runtime.evaluate\"")?;
        let args = match params.get("params") {
            None | Some(Value::Null) => json!({}),
            Some(Value::Object(object)) => Value::Object(object.clone()),
            Some(_) => return Err("`params` must be an object".into()),
        };
        let endpoint = endpoint(params);
        let (target, url) = self.resolve(&endpoint, params).await?;

        let session = self.session(&target, &url).await?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let result = match session.call(id, method, &args).await {
            // A browser that was restarted between two calls left a socket that looks open and
            // answers nothing. A second attempt on a fresh connection is the whole recovery.
            Err(error) if error == CLOSED => {
                self.forget(&url).await;
                let session = self.session(&target, &url).await?;
                let id = self.next.fetch_add(1, Ordering::Relaxed);
                session.call(id, method, &args).await?
            }
            other => other?,
        };
        Ok(json!({ "targetId": target, "method": method, "result": result }))
    }

    /// The events buffered since the last call, oldest first, drained unless `clear` is false.
    async fn events(&self, params: &Value) -> Result<Value, String> {
        let only = params.get("targetId").and_then(Value::as_str);
        let limit = params
            .get("limit")
            .and_then(Value::as_u64)
            .filter(|limit| *limit > 0)
            .map_or(DEFAULT_LIMIT, |limit| limit as usize);
        let clear = params.get("clear") != Some(&Value::Bool(false));

        let sessions = self.sessions.lock().await;
        let mut taken = Vec::new();
        for session in sessions.values() {
            if only.is_some_and(|target| target != session.target) {
                continue;
            }
            let mut events = session.events.lock().await;
            let take = limit.saturating_sub(taken.len()).min(events.len());
            // Draining is the removal: with `clear: false` the events stay for the next call.
            let picked: Vec<Value> = if clear {
                events.drain(..take).collect()
            } else {
                events[..take].to_vec()
            };
            for mut event in picked {
                // Which connection it arrived on is not part of CDP's event, and an agent
                // draining two targets at once needs it to tell them apart.
                if let Value::Object(object) = &mut event {
                    object.insert("targetId".into(), Value::String(session.target.clone()));
                }
                taken.push(event);
            }
        }
        Ok(json!({ "events": taken }))
    }

    /// The target id and WebSocket address a command should go to.
    async fn resolve(&self, endpoint: &str, params: &Value) -> Result<(String, String), String> {
        let list = get(endpoint, "/json/list").await?;
        let targets = list.as_array().cloned().unwrap_or_default();
        let wanted = params.get("targetId").and_then(Value::as_str);
        let found = match wanted {
            Some(id) => targets
                .iter()
                .find(|target| target.get("id").and_then(Value::as_str) == Some(id)),
            None => targets
                .iter()
                .find(|target| target.get("type").and_then(Value::as_str) == Some("page")),
        };
        let target = found.ok_or_else(|| match wanted {
            Some(id) => format!("no CDP target with id {id} at {endpoint}; cdp_targets lists them"),
            None => format!("no page target at {endpoint}; cdp_targets lists what is there"),
        })?;
        let id = target.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let url = target
            .get("webSocketDebuggerUrl")
            .and_then(Value::as_str)
            .ok_or("that target has no webSocketDebuggerUrl, so no command can be sent to it")?
            .to_string();
        Ok((id, url))
    }

    /// The open connection for one target, opening it when there is none.
    async fn session(&self, target: &str, url: &str) -> Result<Arc<Session>, String> {
        if let Some(session) = self.sessions.lock().await.get(url) {
            return Ok(session.clone());
        }
        let (stream, _) = tokio::time::timeout(CALL_DEADLINE, tokio_tungstenite::connect_async(url))
            .await
            .map_err(|_| format!("connecting to {url} timed out"))?
            .map_err(|error| format!("could not open a WebSocket to {url}: {error}"))?;
        let (mut sink, mut source) = stream.split();
        let (outbox, mut outbox_rx) = mpsc::unbounded_channel();
        let session = Arc::new(Session {
            target: target.to_string(),
            outbox,
            pending: Mutex::default(),
            events: Mutex::default(),
        });
        tokio::spawn(async move {
            while let Some(message) = outbox_rx.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
        });
        let reading = session.clone();
        tokio::spawn(async move {
            while let Some(Ok(message)) = source.next().await {
                let Message::Text(text) = message else { continue };
                let Ok(reply) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                match reply.get("id").and_then(Value::as_u64) {
                    Some(id) => {
                        if let Some(waiter) = reading.pending.lock().await.remove(&id) {
                            let _ = waiter.send(reply);
                        }
                    }
                    // Anything without an id is an event: the browser sends it unprompted.
                    None if reply.get("method").is_some() => {
                        let mut events = reading.events.lock().await;
                        events.push(reply);
                        if events.len() > MAX_EVENTS {
                            let excess = events.len() - MAX_EVENTS;
                            events.drain(..excess);
                        }
                    }
                    None => {}
                }
            }
            // Dropping the waiters answers every command still in flight with "disconnected".
            reading.pending.lock().await.clear();
        });
        self.sessions.lock().await.insert(url.to_string(), session.clone());
        Ok(session)
    }

    async fn forget(&self, url: &str) {
        self.sessions.lock().await.remove(url);
    }
}

/// Where the DevTools endpoint is: the call's `endpoint`, then `ZYRIS_CDP_ENDPOINT`, then 9222.
fn endpoint(params: &Value) -> String {
    params
        .get("endpoint")
        .and_then(Value::as_str)
        .filter(|endpoint| !endpoint.is_empty())
        .map(str::to_string)
        .or_else(|| std::env::var("ZYRIS_CDP_ENDPOINT").ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| DEFAULT_ENDPOINT.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// `GET` one of the endpoint's own JSON documents.
///
/// Hand-written rather than through the workspace's HTTP client on purpose: this address is
/// loopback, plaintext, and answers one small document to one request, and the client that is
/// already in the tree is a TLS stack this would configure for nothing.
async fn get(endpoint: &str, path: &str) -> Result<Value, String> {
    let base = endpoint.trim_end_matches('/');
    let authority = base
        .strip_prefix("http://")
        .ok_or_else(|| format!("`endpoint` must be an http:// address, such as {DEFAULT_ENDPOINT}"))?
        .split('/')
        .next()
        .unwrap_or_default();
    let connect = tokio::net::TcpStream::connect(authority);
    let mut stream = tokio::time::timeout(CALL_DEADLINE, connect)
        .await
        .map_err(|_| format!("connecting to {authority} timed out"))?
        .map_err(|error| {
            format!(
                "no DevTools endpoint at {base} ({error}). Start Chrome, Chromium, Brave or Edge \
                 with --remote-debugging-port={} (or give `endpoint`, or set ZYRIS_CDP_ENDPOINT).",
                authority.rsplit(':').next().unwrap_or("9222"),
            )
        })?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    let exchange = async {
        stream.write_all(request.as_bytes()).await?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await?;
        Ok::<_, std::io::Error>(response)
    };
    let response = tokio::time::timeout(CALL_DEADLINE, exchange)
        .await
        .map_err(|_| format!("{base}{path} did not answer within {CALL_DEADLINE:?}"))?
        .map_err(|error| format!("{base}{path} failed: {error}"))?;
    parse(&response)
}

/// The JSON body of one HTTP/1.1 response, with the status line read rather than assumed.
fn parse(response: &[u8]) -> Result<Value, String> {
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("the DevTools endpoint did not answer with HTTP")?;
    let (head, body) = response.split_at(split + 4);
    let head = String::from_utf8_lossy(head);
    let mut lines = head.lines();
    let status = lines.next().unwrap_or_default();
    if !status.contains(" 200") {
        return Err(format!("the DevTools endpoint answered `{status}`"));
    }
    let length = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    let body = match length {
        Some(length) if length <= body.len() => &body[..length],
        _ => body,
    };
    serde_json::from_slice(body)
        .map_err(|error| format!("the DevTools endpoint answered something that is not JSON: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_devtools_body_is_read_by_its_content_length() {
        let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{\"id\":\"abc\"}";
        assert_eq!(parse(response).unwrap(), json!({ "id": "abc" }));
    }

    #[test]
    fn a_body_that_stops_at_the_headers_is_still_json() {
        let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n[{\"type\":\"page\"}]";
        assert_eq!(parse(response).unwrap(), json!([{ "type": "page" }]));
    }

    #[test]
    fn a_status_that_is_not_200_is_reported_with_its_line() {
        let response = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
        assert!(parse(response).unwrap_err().contains("404"));
    }

    #[test]
    fn an_answer_that_is_not_http_is_not_a_json_error_to_decipher() {
        assert!(parse(b"not http at all").unwrap_err().contains("did not answer with HTTP"));
    }

    #[test]
    fn the_endpoint_falls_back_from_the_call_to_the_environment_to_9222() {
        let saved = std::env::var_os("ZYRIS_CDP_ENDPOINT");
        // SAFETY: the test process sets this variable itself and puts it back below; no other
        // test in this crate reads it while it is set.
        unsafe { std::env::remove_var("ZYRIS_CDP_ENDPOINT") };
        assert_eq!(endpoint(&json!({})), DEFAULT_ENDPOINT);
        assert_eq!(endpoint(&json!({ "endpoint": "http://127.0.0.1:9333/" })), "http://127.0.0.1:9333");

        unsafe { std::env::set_var("ZYRIS_CDP_ENDPOINT", "http://127.0.0.1:9444") };
        assert_eq!(endpoint(&json!({})), "http://127.0.0.1:9444");
        assert_eq!(endpoint(&json!({ "endpoint": "http://127.0.0.1:9333" })), "http://127.0.0.1:9333");

        match saved {
            Some(value) => unsafe { std::env::set_var("ZYRIS_CDP_ENDPOINT", value) },
            None => unsafe { std::env::remove_var("ZYRIS_CDP_ENDPOINT") },
        }
    }
}
