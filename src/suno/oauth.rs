use super::RESOURCE;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::{Url, blocking::Client};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "無法產生授權碼")?;
    Ok(B64.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier))
}
fn callback(line: &str, state: &str) -> Option<Result<String, String>> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let path = parts.next()?;
    if !path.starts_with("/callback?") {
        return None;
    }
    let u = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let param = |name: &str| {
        let mut it = u.query_pairs().filter(|(key, _)| key == name);
        let v = it.next()?.1.into_owned();
        (it.next().is_none() && !v.is_empty()).then_some(v)
    };
    if param("state").as_deref() != Some(state) {
        return None;
    }
    if u.query_pairs().any(|(k, _)| k == "error") {
        return Some(Err("Suno 授權未完成".into()));
    }
    Some(param("code").ok_or_else(|| "未收到授權碼".into()))
}
fn wait(listener: TcpListener, state: &str) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| "無法啟動登入回呼")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(150) {
        match listener.accept() {
            Ok((mut stream, _)) => {
                if stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .is_err()
                {
                    continue;
                }
                let mut line = String::new();
                if BufReader::new((&stream).take(8192))
                    .read_line(&mut line)
                    .is_err()
                {
                    continue;
                }
                let result = callback(&line, state);
                let status = if result.is_some() {
                    "200 OK"
                } else {
                    "400 Bad Request"
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Sunohozen."
                );
                if let Some(code) = result {
                    return code;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(75))
            }
            Err(_) => return Err("無法接收登入回呼".into()),
        }
    }
    Err("登入逾時，請重新連接".into())
}
const BASE: &str = "https://studio-api-prod.suno.com/api/v2/external/oauth";
pub(super) struct Grant {
    pub id: String,
    pub refresh: String,
}
pub(crate) const PERMISSIONS: [(&str, &str); 6] = [
    ("api:v0", "存取 Suno 基礎 API"),
    ("library:read", "讀取作品庫、歌曲資料與歌詞"),
    ("library:search", "搜尋作品庫"),
    ("profile:read", "讀取帳號資訊"),
    ("offline_access", "維持登入並更新授權"),
    ("download", "下載作品，扣額度前逐首確認"),
];
fn requested_scope() -> String {
    PERMISSIONS.map(|(key, _)| key).join(" ")
}
pub(super) struct Access {
    pub token: String,
    pub scopes: Option<std::collections::HashSet<String>>,
}
type Login = Result<(Access, Option<Grant>), String>;
pub(super) fn login(client: &Client) -> Login {
    let scope = requested_scope();
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "無法綁定本機登入回呼")?;
    let redirect = format!(
        "http://{}/callback",
        listener.local_addr().map_err(|_| "無法取得登入位址")?
    );
    let registration:Value=client.post(format!("{BASE}/register/")).json(&json!({
        "client_name":env!("CARGO_BIN_NAME"),"redirect_uris":[redirect],"grant_types":["authorization_code","refresh_token"],
        "response_types":["code"],"token_endpoint_auth_method":"none","scope":scope
    })).send().and_then(|r|r.error_for_status()).and_then(|r|r.json()).map_err(|_|"Suno 登入註冊失敗，請檢查網路或授權支援")?;
    let id = registration["client_id"]
        .as_str()
        .ok_or("缺少登入用戶端識別碼")?;
    let state = random()?;
    let verifier = random()?;
    let url = Url::parse_with_params(
        &format!("{BASE}/authorize/"),
        &[
            ("response_type", "code"),
            ("client_id", id),
            ("state", &state),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("redirect_uri", &redirect),
            ("scope", scope.as_str()),
            ("resource", RESOURCE),
        ],
    )
    .map_err(|_| "授權網址無效")?;
    open::that(url.as_str()).map_err(|_| "無法開啟系統瀏覽器")?;
    let code = wait(listener, &state)?;
    let token: Value = client
        .post(format!("{BASE}/token/"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", id),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
            ("resource", RESOURCE),
        ])
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|_| "無法完成 Suno 登入")?;
    finish(&token, id, None)
}
fn finish(token: &Value, id: &str, old: Option<&str>) -> Login {
    let access = token["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .ok_or("授權回應缺少存取權杖")?;
    let access = Access {
        token: access,
        scopes: token["scope"]
            .as_str()
            .map(|raw| raw.split_ascii_whitespace().map(str::to_owned).collect()),
    };
    let Some(refresh) = token["refresh_token"]
        .as_str()
        .filter(|v| !v.is_empty())
        .or(old)
    else {
        return Ok((access, None));
    };
    if old.is_some() && old != Some(refresh) {
        super::account::save(id, refresh)?
    }
    Ok((
        access,
        Some(Grant {
            id: id.into(),
            refresh: refresh.into(),
        }),
    ))
}
pub(super) fn refresh(client: &Client) -> Login {
    let (id, secret) = super::account::load().ok_or("請在設定中連結 Suno")?;
    let r = client
        .post(format!("{BASE}/token/"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &id),
            ("refresh_token", &secret),
            ("resource", RESOURCE),
        ])
        .send()
        .map_err(|_| "網路無法連線，保留原授權")?;
    let value: Value = r.json().map_err(|_| "更新授權失敗，請稍後重試")?;
    if value["error"] == "invalid_grant" {
        return Err("授權已失效，請從設定重新連結".into());
    }
    finish(&value, &id, Some(&secret))
}
