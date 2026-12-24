//! 請使用者在瀏覽器同意「只能讀取」，並把拿到的憑證加密存在這台電腦。
use crate::{feed, win};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 等使用者在網頁上按同意的時間
const WAIT: Duration = Duration::from_secs(300);
const SCOPE: &str = "orchestration:read";

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("t3-island").join("access.bin"))
}

/// 用 Windows 帳號加密保存，換一個使用者或電腦就解不開。
pub fn save(token: &str) {
    let write = || -> std::io::Result<()> {
        let path = file().ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::create_dir_all(path.parent().expect("憑證檔一定在資料夾裡"))?;
        std::fs::write(path, win::seal(token.as_bytes()).ok_or(std::io::ErrorKind::InvalidData)?)
    };
    if let Err(error) = write() {
        eprintln!("授權無法保存，下次開啟要重新同意：{error}");
    }
}

pub fn load() -> Option<String> {
    String::from_utf8(win::unseal(&std::fs::read(file()?).ok()?)?).ok()
}

pub fn clear() {
    if let Some(path) = file() {
        // 本來就沒有檔案也算清掉了。
        let _ = std::fs::remove_file(path);
    }
}

/// 通知 T3 撤銷；失敗也無妨，憑證本身會到期。
pub fn revoke(token: &str) {
    if let Some(origin) = feed::server() {
        let _ = http().post(&format!("{origin}/oauth/mcp/revoke")).send_form(&[("token", token)]);
    }
}

fn http() -> ureq::Agent {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(20));
    match native_tls::TlsConnector::new() {
        Ok(tls) => agent.tls_connector(Arc::new(tls)).build(),
        // 沒有加密連線仍可走本機授權；走 https 時會回報錯誤。
        Err(_) => agent.build(),
    }
}

/// 請使用者同意並取得憑證；失敗時回傳可以直接給使用者看的說明。
pub fn request() -> Result<String, String> {
    let origin = feed::server().ok_or("T3 Code 沒有在執行，請先打開它。")?;
    // 走 T3 Connect 的網址時，登入過的人按一下就能同意；沒開 T3 Connect 則用本機頁面。
    authorize(&public_origin().unwrap_or(origin), win::open_url)
}

/// 走完一次授權。T3 只在「使用者按同意的那個網址」兌換同意碼，所以每一步都用同一個 `door`。
fn authorize(door: &str, open: impl FnOnce(&str)) -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| trouble("等待回覆", &e))?;
    let back = format!("http://{}/callback", listener.local_addr().map_err(|e| trouble("等待回覆", &e))?);

    let form = json!({ "client_name": "T3 Code 動態島", "redirect_uris": [back], "token_endpoint_auth_method": "none" });
    let register = http().post(&format!("{door}/oauth/mcp/register")).set("content-type", "application/json");
    let client = field(register.send_string(&form.to_string()), "client_id", "登記")?;

    let resource = format!("{door}/mcp");
    let (verifier, state) = (random(), random());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let page = url::Url::parse_with_params(
        &format!("{door}/oauth/mcp/authorize"),
        [
            ("response_type", "code"),
            ("client_id", &client),
            ("redirect_uri", &back),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("scope", SCOPE),
            ("resource", &resource),
        ],
    )
    .map_err(|e| trouble("網址", &e))?;
    open(page.as_str());

    let code = wait(&listener, &state)?;
    let fields = [
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &back),
        ("client_id", &client),
        ("code_verifier", &verifier),
        ("resource", &resource),
    ];
    field(http().post(&format!("{door}/oauth/mcp/token")).send_form(&fields), "access_token", "換取憑證")
}

fn trouble(step: &str, why: &dyn std::fmt::Display) -> String {
    format!("無法向 T3 Code 申請授權（{step}）：{why}")
}

/// 取出回應裡的欄位；T3 拒絕時附上它說的原因。
#[allow(clippy::result_large_err)] // ureq 自己的錯誤型別
fn field(reply: Result<ureq::Response, ureq::Error>, key: &str, step: &str) -> Result<String, String> {
    let reply = match reply {
        Ok(reply) | Err(ureq::Error::Status(_, reply)) => reply,
        Err(error) => return Err(trouble(step, &error)),
    };
    let status = reply.status();
    let body: Value = reply.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let why = || body["error_description"].as_str().map_or(format!("回應 {status}"), str::to_owned);
    body[key].as_str().map(str::to_owned).ok_or_else(|| trouble(step, &why()))
}

/// T3 自己公布的對外網址（`t3 mcp url`）。
fn public_origin() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let cli = feed::data_dir().parent()?.join("bin").join("t3.cmd");
    let out = std::process::Command::new(cli).args(["mcp", "url"]).creation_flags(NO_WINDOW).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let url = text.lines().map(str::trim).find(|l| l.starts_with("https://"))?;
    Some(url.strip_suffix("/mcp")?.to_owned())
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("系統亂數一定可用");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// 等瀏覽器帶著結果回來。
fn wait(listener: &TcpListener, state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let start = Instant::now();
    while start.elapsed() < WAIT {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = receive(stream, state) {
                    return result;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("等了五分鐘沒有收到同意，已經取消。需要時再從選單按一次就好。".into())
}

/// 處理一個連進來的請求；不是授權結果（例如網站圖示）就回傳 `None` 繼續等。
fn receive(mut stream: TcpStream, state: &str) -> Option<Result<String, String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).ok()?;
    let result = parse(&line, state);
    let (status, text) = match &result {
        Some(Ok(_)) => ("200 OK", "完成了，可以關掉這個分頁。"),
        Some(Err(_)) => ("200 OK", "沒有取得同意，可以關掉這個分頁。"),
        None => ("404 Not Found", ""),
    };
    let body = format!("<!doctype html><meta charset=utf-8><title>T3 Code 動態島</title><body style=\"font:18px 'Microsoft JhengHei UI',sans-serif;display:grid;place-items:center;height:90vh\">{text}");
    // 頁面沒送到也不影響授權結果。
    let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
    result
}

fn parse(request: &str, state: &str) -> Option<Result<String, String>> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    let url = url::Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let get = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    // 編號對不上的不是這次的回覆，不理它。
    if url.path() != "/callback" || get("state").as_deref() != Some(state) {
        return None;
    }
    Some(match (get("code"), get("error")) {
        (Some(code), _) => Ok(code),
        (None, Some(error)) if error == "access_denied" => Err("你沒有同意授權，島維持只顯示這台電腦。".into()),
        (None, error) => Err(format!("T3 Code 沒有給授權：{}", get("error_description").or(error).unwrap_or_else(|| "沒有說明原因".into()))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::mcp::tests::serve;

    /// 使用者按下同意：瀏覽器帶著同意碼回到島。
    fn approve(page: &str) {
        let page = url::Url::parse(page).unwrap();
        let get = |key: &str| page.query_pairs().find(|(k, _)| k == key).unwrap().1.into_owned();
        let back = format!("{}?code=yes&state={}", get("redirect_uri"), get("state"));
        std::thread::spawn(move || ureq::get(&back).call().unwrap());
    }

    #[test]
    fn the_code_is_redeemed_where_it_was_approved() {
        let json = "200 OK\r\ncontent-type: application/json";
        let (door, server) = serve(vec![(json, r#"{"client_id":"me"}"#.into()), (json, r#"{"access_token":"key"}"#.into())]);
        let mut shown = String::new();
        let token = authorize(&door, |page| {
            shown = page.to_owned();
            approve(page);
        });
        assert_eq!(token.as_deref(), Ok("key"));
        assert!(shown.starts_with(&format!("{door}/oauth/mcp/authorize?")));
        let seen = server.join().unwrap();
        // 兌換時的 resource 必須和同意時一樣，也必須送到同一台
        let resource: String = url::form_urlencoded::byte_serialize(format!("{door}/mcp").as_bytes()).collect();
        assert!(seen[1].starts_with("POST /oauth/mcp/token") && seen[1].contains(&resource) && seen[1].contains("code=yes"), "{}", seen[1]);
    }

    #[test]
    fn a_refusal_says_why() {
        let json = "200 OK\r\ncontent-type: application/json";
        let refusal = r#"{"error":"invalid_grant","error_description":"The authorization code is invalid or expired."}"#;
        let (door, _server) = serve(vec![(json, r#"{"client_id":"me"}"#.into()), ("400 Bad Request", refusal.into())]);
        assert!(authorize(&door, approve).unwrap_err().ends_with("invalid or expired."));
    }

    /// 對真的 T3 Connect 走到兌換那一步（假的同意碼會被拒絕），確認加密連線與網址都通。
    #[test]
    #[ignore = "需要執行中的 T3 Code 與 T3 Connect"]
    fn the_real_door_answers() {
        let why = authorize(&public_origin().unwrap(), approve).unwrap_err();
        assert!(why.ends_with("The authorization code is invalid or expired."), "{why}");
    }

    #[test]
    fn only_the_matching_reply_is_accepted() {
        assert_eq!(parse("GET /callback?code=a%2Bb&state=s HTTP/1.1", "s"), Some(Ok("a+b".into())));
        assert_eq!(parse("GET /callback?code=evil&state=other HTTP/1.1", "s"), None);
        assert_eq!(parse("GET /favicon.ico HTTP/1.1", "s"), None);
        assert!(matches!(parse("GET /callback?error=access_denied&state=s HTTP/1.1", "s"), Some(Err(_))));
    }

    #[test]
    fn stored_access_is_encrypted_and_comes_back() {
        let sealed = win::seal(b"secret-token").unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"secret"));
        assert_eq!(win::unseal(&sealed).unwrap(), b"secret-token");
        assert!(win::unseal(b"garbage").is_none());
    }
}
