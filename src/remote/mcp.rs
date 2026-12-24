//! 最小的 MCP 用戶端：連本機 T3 伺服器的 `/mcp`，呼叫唯讀工具。
use super::Ask;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::time::Duration;

#[derive(Debug)]
pub enum Error {
    /// 授權過期或被撤銷
    Unauthorized,
    Failed(String),
}

pub struct Client {
    agent: ureq::Agent,
    endpoint: String,
    token: String,
    session: Option<String>,
    next: u64,
}

const VERSION: &str = "2025-06-18";

impl Client {
    pub fn open(origin: &str, token: &str) -> Result<Self, Error> {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).build();
        let mut client = Self { agent, endpoint: format!("{origin}/mcp"), token: token.to_owned(), session: None, next: 0 };
        let info = json!({ "name": "t3-island", "version": env!("CARGO_PKG_VERSION") });
        client.request("initialize", json!({ "protocolVersion": VERSION, "capabilities": {}, "clientInfo": info }))?;
        client.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(client)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        self.next += 1;
        let id = self.next;
        let response = self.post(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let mut answer = answer(response, id)?;
        if let Some(error) = answer.get("error") {
            return Err(Error::Failed(error["message"].as_str().unwrap_or("沒有說明原因").to_owned()));
        }
        Ok(answer["result"].take())
    }

    fn post(&mut self, body: &Value) -> Result<ureq::Response, Error> {
        let mut request = self
            .agent
            .post(&self.endpoint)
            .set("content-type", "application/json")
            .set("accept", "application/json, text/event-stream")
            .set("authorization", &format!("Bearer {}", self.token));
        if let Some(session) = &self.session {
            request = request.set("mcp-session-id", session).set("mcp-protocol-version", VERSION);
        }
        match request.send_string(&body.to_string()) {
            Ok(response) => {
                if let Some(session) = response.header("mcp-session-id") {
                    self.session = Some(session.to_owned());
                }
                Ok(response)
            }
            Err(ureq::Error::Status(401 | 403, _)) => Err(Error::Unauthorized),
            Err(ureq::Error::Status(code, _)) => Err(Error::Failed(format!("T3 Code 回應 {code}"))),
            Err(error) => Err(Error::Failed(error.to_string())),
        }
    }
}

impl Ask for Client {
    fn ask(&mut self, tool: &str, args: Value) -> Result<Value, Error> {
        let result = self.request("tools/call", json!({ "name": tool, "arguments": args }))?;
        unpack(result)
    }
}

/// 回應可能是一段 JSON，也可能是事件串流；讀到對應編號的那一則為止。
fn answer(response: ureq::Response, id: u64) -> Result<Value, Error> {
    let stream = response.content_type() == "text/event-stream";
    let mut reader = BufReader::new(response.into_reader());
    if !stream {
        return serde_json::from_reader(reader).map_err(|e| Error::Failed(e.to_string()));
    }
    let (mut line, mut data) = (String::new(), String::new());
    loop {
        line.clear();
        let read = reader.read_line(&mut line).map_err(|e| Error::Failed(e.to_string()))?;
        let text = line.trim_end();
        if let Some(part) = text.strip_prefix("data:") {
            data.push_str(part.trim_start());
        } else if text.is_empty() && !data.is_empty() {
            let message: Value = serde_json::from_str(&data).map_err(|e| Error::Failed(e.to_string()))?;
            if message["id"] == id {
                return Ok(message);
            }
            data.clear();
        }
        if read == 0 {
            return Err(Error::Failed("回應中斷".into()));
        }
    }
}

/// 工具結果的內容；工具回報失敗時轉成錯誤。
fn unpack(mut result: Value) -> Result<Value, Error> {
    let text = result["content"][0]["text"].as_str().unwrap_or_default().to_owned();
    if result["isError"] == true {
        return Err(Error::Failed(text));
    }
    if result["structuredContent"].is_object() {
        return Ok(result["structuredContent"].take());
    }
    serde_json::from_str(&text).map_err(|e| Error::Failed(format!("看不懂 T3 Code 的回應：{e}")))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// 依序回覆固定內容的假伺服器，回傳收到的請求。
    pub fn serve(replies: Vec<(&'static str, String)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for (head, body) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut request, mut size) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        size = n.trim().parse().unwrap();
                    }
                    request += &line;
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut rest = vec![0; size];
                reader.read_exact(&mut rest).unwrap();
                request += &String::from_utf8(rest).unwrap();
                seen.push(request);
                write!(stream, "HTTP/1.1 {head}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
            seen
        });
        (origin, handle)
    }

    #[test]
    fn speaks_both_json_and_event_streams() {
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "result": {} }).to_string();
        let payload = json!({ "content": [{ "type": "text", "text": "{\"links\":[]}" }] });
        let stream = format!("data: {{\"jsonrpc\":\"2.0\",\"method\":\"ping\"}}\n\ndata: {}\n\n", json!({ "jsonrpc": "2.0", "id": 2, "result": payload }));
        let (origin, server) = serve(vec![
            ("200 OK\r\ncontent-type: application/json\r\nmcp-session-id: s1", hello),
            ("202 Accepted", String::new()),
            ("200 OK\r\ncontent-type: text/event-stream", stream),
        ]);
        let mut client = Client::open(&origin, "secret").unwrap();
        assert_eq!(client.ask("t3_environment_links", json!({})).unwrap(), json!({ "links": [] }));
        let seen = server.join().unwrap();
        assert!(seen[2].contains("Bearer secret") && seen[2].contains("mcp-session-id: s1") && seen[2].contains("t3_environment_links"));
    }

    #[test]
    fn expired_access_is_told_apart_from_other_trouble() {
        let (origin, _server) = serve(vec![("401 Unauthorized", String::new())]);
        assert!(matches!(Client::open(&origin, "old"), Err(Error::Unauthorized)));
        let (origin, _server) = serve(vec![("500 Oops", String::new())]);
        assert!(matches!(Client::open(&origin, "x"), Err(Error::Failed(_))));
        assert!(matches!(unpack(json!({ "isError": true, "content": [{ "text": "離線" }] })), Err(Error::Failed(t)) if t == "離線"));
    }
}
