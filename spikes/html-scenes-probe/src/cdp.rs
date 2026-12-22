//! A blocking DevTools connection: one call at a time, with a deadline.

use std::net::TcpStream;
use std::time::{Duration, Instant};

use anyhow::Context;
use base64::Engine as _;
use serde_json::{Value, json};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

/// The address the page is served at. It exists nowhere but here.
pub const PAGE: &str = "https://scene.invalid/";

/// How long one call may take before the page counts as stuck.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Connection {
    socket: WebSocket<TcpStream>,
    next: u64,
    pub patience: Duration,
    /// The page served at [`PAGE`], and its headers.
    page: Option<(String, Vec<Value>)>,
    /// Addresses the page asked for and did not get.
    pub refused: Vec<String>,
    /// Names of the events seen, for waiting on one.
    events: Vec<String>,
}

impl Connection {
    pub fn open(port: u16, endpoint: &str) -> anyhow::Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_nodelay(true)?;
        // A browser that has just started may take seconds to say hello.
        stream.set_read_timeout(Some(PATIENCE))?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(256 << 20))
            .max_frame_size(Some(256 << 20));
        let (mut socket, _) = tungstenite::client::client_with_config(
            format!("ws://127.0.0.1:{port}{endpoint}"),
            stream,
            Some(config),
        )
        .map_err(|error| anyhow::anyhow!("opening the DevTools connection: {error}"))?;
        socket
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(500)))?;
        Ok(Self {
            socket,
            next: 0,
            patience: PATIENCE,
            page: None,
            refused: Vec::new(),
            events: Vec::new(),
        })
    }

    /// Answers the page's own address with `html` and refuses every other.
    pub fn serve(&mut self, html: String, headers: &[(&str, &str)]) {
        let headers = headers
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        self.page = Some((html, headers));
    }

    /// The same call again if it is not answered in `patience`.
    pub fn insist(
        &mut self,
        method: &str,
        params: Value,
        patience: Duration,
    ) -> anyhow::Result<Value> {
        let usual = std::mem::replace(&mut self.patience, patience);
        let first = self.call(method, params.clone());
        self.patience = usual;
        first.or_else(|error| {
            eprintln!("asked again: {error}");
            self.call(method, params)
        })
    }

    pub fn call(&mut self, method: &str, params: Value) -> anyhow::Result<Value> {
        let id = self.send(method, params)?;
        let deadline = Instant::now() + self.patience;
        loop {
            let message = self
                .read(deadline)?
                .with_context(|| format!("{method}: no answer in {:?}", self.patience))?;
            if message["id"].as_u64() == Some(id) {
                if let Some(error) = message.get("error") {
                    anyhow::bail!("{method}: {error}");
                }
                return Ok(message["result"].clone());
            }
            self.event(&message)?;
        }
    }

    /// Forgets the events seen, so the next wait is for a new one.
    pub fn forget(&mut self) {
        self.events.clear();
    }

    /// Reads events until `name` has come.
    pub fn wait(&mut self, name: &str) -> anyhow::Result<()> {
        let deadline = Instant::now() + self.patience;
        while !self.events.iter().any(|seen| seen == name) {
            let message = self
                .read(deadline)?
                .with_context(|| format!("{name} never came"))?;
            self.event(&message)?;
        }
        self.events.retain(|seen| seen != name);
        Ok(())
    }

    /// Reads events for `time`, whatever they are.
    pub fn idle(&mut self, time: Duration) -> anyhow::Result<()> {
        let deadline = Instant::now() + time;
        while let Some(message) = self.read(deadline)? {
            self.event(&message)?;
        }
        Ok(())
    }

    pub fn eval(&mut self, script: &str) -> anyhow::Result<Value> {
        let answer = self.call(
            "Runtime.evaluate",
            json!({ "expression": script, "awaitPromise": true, "returnByValue": true }),
        )?;
        if let Some(problem) = answer.get("exceptionDetails") {
            anyhow::bail!("in the page: {problem}");
        }
        Ok(answer["result"]["value"].clone())
    }

    fn send(&mut self, method: &str, params: Value) -> anyhow::Result<u64> {
        self.next += 1;
        let text = json!({ "id": self.next, "method": method, "params": params }).to_string();
        self.socket.send(Message::text(text))?;
        Ok(self.next)
    }

    /// The next message, or none once `deadline` has passed.
    fn read(&mut self, deadline: Instant) -> anyhow::Result<Option<Value>> {
        // Checked before each read, so events that never stop end too.
        while Instant::now() <= deadline {
            match self.socket.read() {
                Ok(Message::Text(text)) => return Ok(Some(serde_json::from_str(text.as_str())?)),
                Ok(_) => {}
                Err(tungstenite::Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(None)
    }

    fn event(&mut self, message: &Value) -> anyhow::Result<()> {
        let Some(name) = message["method"].as_str() else {
            return Ok(());
        };
        if name == "Fetch.requestPaused" {
            let request = message["params"]["requestId"].clone();
            let address = message["params"]["request"]["url"]
                .as_str()
                .unwrap_or_default();
            // Fonts Bardo puts in the page are data of the page itself.
            if address.starts_with("data:") {
                self.send("Fetch.continueRequest", json!({ "requestId": request }))?;
            } else if let Some((html, headers)) = self.page.as_ref().filter(|_| address == PAGE) {
                let answer = json!({
                    "requestId": request,
                    "responseCode": 200,
                    "responseHeaders": headers,
                    "body": base64::engine::general_purpose::STANDARD.encode(html),
                });
                self.send("Fetch.fulfillRequest", answer)?;
            } else {
                self.refused.push(address.to_owned());
                self.send(
                    "Fetch.failRequest",
                    json!({ "requestId": request, "errorReason": "BlockedByClient" }),
                )?;
            }
        } else {
            self.events.push(name.to_owned());
        }
        Ok(())
    }
}
