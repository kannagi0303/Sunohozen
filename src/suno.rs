pub mod account;
mod download;
pub mod media;
mod oauth;
pub(crate) use oauth::PERMISSIONS;
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Read},
    time::Duration,
};

const RESOURCE: &str = "https://api.suno.com/mcp";
const VERSION: &str = "2025-11-25";
#[derive(Deserialize, serde::Serialize, Clone, Default)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default, skip_serializing_if = "media::temporary")]
    pub cover_image_url: Option<String>,
    #[serde(default, skip_serializing_if = "media::temporary")]
    pub cover_image_large_url: Option<String>,
    #[serde(default)]
    pub metadata: Option<Metadata>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub details: Value,
}
#[derive(Deserialize, serde::Serialize, Clone, Default)]
pub struct Metadata {
    pub duration: Option<f64>,
    pub caption: Option<String>,
    pub description: Option<String>,
    pub gpt_description_prompt: Option<String>,
    pub style: Option<String>,
    pub negative_style: Option<String>,
}
impl Metadata {
    pub fn generation_prompt(&self) -> Option<&str> {
        self.gpt_description_prompt
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .or(self.description.as_deref())
    }
}
pub fn caption(raw: &Value) -> Option<&str> {
    raw["caption"]
        .as_str()
        .or_else(|| raw["metadata"]["caption"].as_str())
}
pub fn generation_prompt(raw: &Value) -> Option<&str> {
    let m = &raw["metadata"];
    m["gpt_description_prompt"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| m["description"].as_str())
}
impl Item {
    pub fn cover_url(&self) -> Option<&str> {
        [
            self.cover_image_url.as_deref(),
            self.cover_image_large_url.as_deref(),
        ]
        .into_iter()
        .flatten()
        .find(|v| media::trusted(v))
    }
    pub fn differences<'a>(
        &'a self,
        s: &'a crate::library::Song,
    ) -> Vec<(&'static str, &'a str, &'a str)> {
        [(
            "歌名",
            s.title.as_str(),
            (!self.title.is_empty()).then_some(self.title.as_str()),
        )]
        .into_iter()
        .filter_map(|(label, local, remote)| {
            let remote = remote?;
            (local != remote).then_some((label, local, remote))
        })
        .collect()
    }
}
pub struct Snapshot {
    pub account: Option<String>,
    pub session: Session,
    pub items: Vec<Item>,
    pub profile: Option<account::Profile>,
    pub usage: Option<account::Summary>,
}
pub struct Session {
    cache_key: Option<String>,
    renewable: bool,
    available: HashSet<String>,
    m4a_download: bool,
    client: Client,
    access: oauth::Access,
    session: Option<String>,
    version: Option<String>,
    sequence: u64,
}

fn decode(reader: impl Read, sse: bool, id: u64) -> Result<Value, String> {
    let mut input = BufReader::new(reader.take(8 * 1024 * 1024));
    let mut data = String::new();
    loop {
        if sse {
            let mut line = String::new();
            let n = input.read_line(&mut line).map_err(|_| "事件串流中斷")?;
            if let Some(d) = line.strip_prefix("data:") {
                data.push_str(d.trim_start());
                continue;
            }
            if n == 0 && data.is_empty() {
                return Err("事件串流未回傳結果".into());
            }
            if !line.trim().is_empty() || data.is_empty() {
                continue;
            }
        } else {
            input.read_to_string(&mut data).map_err(|_| "回應中斷")?;
        }
        let mut v: Value = serde_json::from_str(&data).map_err(|_| "無法解析 Suno 回應")?;
        if v["jsonrpc"] == "2.0" && v["id"] == id {
            if v.get("error").is_some() || v.get("result").is_none() {
                return Err("Suno 拒絕查詢".into());
            }
            return Ok(v["result"].take());
        }
        if !sse {
            return Err("Suno 回應識別碼不符".into());
        }
        data.clear();
    }
}
impl Session {
    pub fn scopes(&self) -> Option<&HashSet<String>> {
        self.access.scopes.as_ref()
    }
    pub fn compare(
        &mut self,
        dir: &std::path::Path,
        id: &str,
    ) -> Result<crate::backup::Comparison, String> {
        let song = self.call("audio-retrieve", json!({"id":id}))?;
        if song["id"] != id {
            return Err("作品來源不符".into());
        }
        let image = ["cover_image_large_url", "cover_image_url"]
            .into_iter()
            .filter_map(|field| song[field].as_str())
            .find(|url| media::trusted(url))
            .and_then(|url| media::cover_bytes(&self.client, url))
            .filter(|b| media::decode_cover(b).is_some());
        let alignment = self.call("audio-lyrics-alignment", json!({"id":id})).ok();
        Ok(crate::backup::compare(
            dir,
            id,
            image.as_deref(),
            alignment.as_ref(),
        ))
    }

    fn discover(&mut self) -> Result<(), String> {
        let mut params = json!({});
        let mut cursors = HashSet::new();
        loop {
            let result = self.rpc("tools/list", params.clone())?;
            let tools = result["tools"].as_array().ok_or("無法取得 Suno 工具清單")?;
            if let Some(tool) = tools.iter().find(|t| t["name"] == "audio-download") {
                self.m4a_download = tool
                    .pointer("/inputSchema/properties/format/enum")
                    .and_then(Value::as_array)
                    .is_some_and(|values| values.iter().any(|v| v == "m4a"));
            }
            self.available.extend(
                tools
                    .iter()
                    .filter_map(|v| v["name"].as_str().map(str::to_owned)),
            );
            let Some(cursor) = result["nextCursor"].as_str().filter(|v| !v.is_empty()) else {
                break;
            };
            if !cursors.insert(cursor.to_owned()) {
                return Err("工具清單分頁重複".into());
            }
            params["cursor"] = json!(cursor);
        }
        Ok(())
    }
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.sequence += 1;
        let download = params["name"] == "audio-download";
        let notification = method == "notifications/initialized";
        let mut body = json!({"jsonrpc":"2.0","method":method,"params":params});
        if !notification {
            body["id"] = json!(self.sequence)
        }
        let mut req = self
            .client
            .post(RESOURCE)
            .header("Accept", "application/json, text/event-stream")
            .json(&body);
        if let Some(v) = &self.version {
            req = req.header("MCP-Protocol-Version", v)
        }
        if let Some(s) = &self.session {
            req = req.header("Mcp-Session-Id", s)
        }
        if download {
            req = req.timeout(Duration::from_secs(75));
        }
        let send = |token: &str| {
            req.try_clone()
                .ok_or("無法建立查詢")?
                .bearer_auth(token)
                .send()
                .map_err(|_| "Suno 連線失敗")
        };
        let mut r = send(&self.access.token)?;
        // Never replay a download request, including after authentication failure.
        if !download && r.status() == reqwest::StatusCode::UNAUTHORIZED && self.renewable {
            self.access = oauth::refresh(&self.client)?.0;
            r = send(&self.access.token)?;
        }
        if !r.status().is_success() {
            return Err(format!("Suno 查詢失敗（HTTP {}）", r.status().as_u16()));
        }
        if notification {
            return Ok(Value::Null);
        }
        if method == "initialize" {
            self.session = r
                .headers()
                .get("Mcp-Session-Id")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        }
        let sse = r
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        decode(r, sse, self.sequence)
    }
    fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        if !matches!(
            name,
            "audio-analysis"
                | "account-me"
                | "account-usage"
                | "library-list"
                | "audio-retrieve"
                | "audio-lyrics-alignment"
        ) {
            return Err("僅支援唯讀查詢".into());
        }
        if !self.available.contains(name) {
            return Err(format!("帳號未提供 {name}"));
        }
        self.invoke(name, args)
    }
    fn invoke(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let mut result = self.rpc("tools/call", json!({"name":name,"arguments":args}))?;
        if name == "audio-download"
            && (result["isError"] == true || result["structuredContent"]["error"].is_string())
        {
            return Err(download::failure(&result).into());
        }
        if result["isError"] == true {
            return Err(format!("無法讀取 {name}"));
        }
        if result["structuredContent"].is_object() {
            return Ok(result["structuredContent"].take());
        }
        serde_json::from_str(
            result["content"][0]["text"]
                .as_str()
                .ok_or("查詢結果缺少內容")?,
        )
        .map_err(|_| "無法解析工具結果".into())
    }
}
fn pages(mut fetch: impl FnMut(Value) -> Result<Value, String>) -> Result<Vec<Item>, String> {
    let mut cursors = HashSet::new();
    let mut ids = HashSet::new();
    let mut items = Vec::new();
    let mut args = json!({"limit":50});
    loop {
        let mut page = fetch(args.clone())?;
        if let Some(entries) = page["items"].as_array_mut() {
            for entry in entries.iter_mut().filter(|v| v.is_object()) {
                if let Some(value) = entry["caption"].as_str().map(str::to_owned)
                    && (entry["metadata"].is_null() || entry["metadata"].is_object())
                {
                    entry["metadata"]["caption"] = json!(value);
                }
                entry["details"] = crate::backup::insights::fields(entry);
            }
        }
        let list: Vec<Item> =
            serde_json::from_value(page["items"].take()).map_err(|_| "遠端清單格式無效")?;
        items.extend(
            list.into_iter()
                .filter(|item| !item.id.is_empty() && ids.insert(item.id.clone())),
        );
        let Some(cursor) = page["next_cursor"].as_str().filter(|c| !c.is_empty()) else {
            break;
        };
        if !cursors.insert(cursor.to_owned()) {
            return Err("遠端清單分頁重複".into());
        }
        args["cursor"] = json!(cursor)
    }
    Ok(items)
}
impl Session {
    fn usage(&mut self) -> Option<account::Summary> {
        account::Summary::usage(&self.call("account-usage", json!({})).ok()?)
    }
    fn refresh_download_usage(&mut self) -> Option<account::Summary> {
        let usage = self.usage().filter(|u| u.downloads.is_some())?;
        let key = self.cache_key.as_deref().unwrap_or(account::SESSION);
        if let Some(mut cached) = account::cached(key) {
            cached.summary.merge_usage(&usage);
            // Refreshing credits must not mark a stale library as newly checked.
            let _ = account::cache(
                key,
                &cached.items,
                &cached.summary,
                cached.checked,
                account::now(),
            );
        }
        Some(usage)
    }
}
pub fn resume() -> Result<Session, String> {
    start(false).map(|(s, _)| s)
}
fn start(interactive: bool) -> Result<(Session, Option<oauth::Grant>), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(Policy::none())
        .build()
        .map_err(|_| "無法建立連線")?;
    let (token, account) = if interactive {
        oauth::login(&client)?
    } else {
        oauth::refresh(&client)?
    };
    let mut s = Session {
        cache_key: account.as_ref().map(|g| account::key(&g.id)),
        renewable: !interactive,
        available: HashSet::new(),
        m4a_download: false,
        client,
        access: token,
        version: None,
        session: None,
        sequence: 0,
    };
    let init=s.rpc("initialize",json!({"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":env!("CARGO_BIN_NAME"),"version":env!("CARGO_PKG_VERSION")}}))?;
    let version = init["protocolVersion"]
        .as_str()
        .ok_or("缺少 MCP 協定版本")?;
    if !matches!(version, "2025-11-25" | "2025-06-18" | "2025-03-26") {
        return Err("不支援此 MCP 版本".into());
    }
    s.version = Some(version.into());
    s.rpc("notifications/initialized", json!({}))?;
    s.discover()?;
    Ok((s, account))
}
pub fn read_library(interactive: bool) -> Result<Snapshot, String> {
    let (mut s, account) = start(interactive)?;
    let items = pages(|args| s.call("library-list", args))?;
    let usage = s.usage();

    let profile = s
        .call("account-me", json!({}))
        .ok()
        .and_then(|v| serde_json::from_value::<account::Profile>(v).ok())
        .filter(|v| !v.display_name.is_empty() || !v.handle.is_empty());
    let account = if let Some(grant) = account {
        if interactive {
            account::save(&grant.id, &grant.refresh)?
        }
        s.renewable = true;
        Some(account::key(&grant.id))
    } else {
        if interactive && account::load().is_some() {
            return Err("新帳號未提供續期授權，已保留原連結".into());
        }
        None
    };
    Ok(Snapshot {
        account,
        items,
        usage,
        profile,
        session: s,
    })
}
impl Session {
    fn collect_insights(
        &mut self,
        root: &std::path::Path,
        id: &str,
        song: &Value,
    ) -> Result<String, String> {
        if song["id"] != id {
            return Err("作品來源不符".into());
        }
        let mut analysis = self.call("audio-analysis", json!({"id":id})).ok();
        for delay in [3, 5, 8, 10] {
            if !analysis
                .as_ref()
                .is_some_and(|a| a["status"] == "processing" && a["audio_id"] == id)
            {
                break;
            }
            std::thread::sleep(Duration::from_secs(delay));
            let Ok(next) = self.call("audio-analysis", json!({"id":id})) else {
                break;
            };
            if next["audio_id"] != id {
                break;
            }
            let current = analysis.as_mut().unwrap();
            if let Some(fields) = next.as_object() {
                for (k, v) in fields {
                    if !v.is_null() && !v.as_array().is_some_and(Vec::is_empty) {
                        current[k] = v.clone();
                    }
                }
            }
        }
        crate::backup::insights::save(root, id, song, analysis.as_ref())
    }
    pub fn backup(
        &mut self,
        root: &std::path::Path,
        dir: &std::path::Path,
        id: &str,
        listed: Option<&Metadata>,
    ) -> Result<(String, Option<crate::backup::Comparison>), String> {
        let mut song = self.call("audio-retrieve", json!({"id":id}))?;
        let mut urls = vec![];
        for field in ["cover_image_large_url", "cover_image_url"] {
            if let Some(url) = song[field].as_str().map(str::to_string) {
                if url.contains(['?', '#'])
                    && let Some(map) = song.as_object_mut()
                {
                    map.remove(field);
                }
                if media::trusted(&url) && !urls.contains(&url) {
                    urls.push(url)
                }
            }
        }
        let alignment = self.call("audio-lyrics-alignment", json!({"id":id})).ok();
        let mut msg = crate::backup::store_with_list(root, id, &song, alignment.as_ref(), listed)?;
        let mut primary = None;
        if !urls.is_empty() {
            let result = crate::backup::save_images(root, id, &urls, |url| {
                let bytes = media::cover_bytes(&self.client, url)?;
                if url == urls[0] && !dir.as_os_str().is_empty() {
                    primary = Some(bytes.clone());
                }
                Some(bytes)
            });
            msg.push_str(&result.unwrap_or_else(|_| "。封面未完成，已保留其他資料".into()));
        }
        let comparison = (!dir.as_os_str().is_empty())
            .then(|| crate::backup::compare(dir, id, primary.as_deref(), alignment.as_ref()));
        msg.push('。');
        msg.push_str(
            &self
                .collect_insights(root, id, &song)
                .unwrap_or_else(|_| "延伸資訊未更新，已保留原資料".into()),
        );
        Ok((msg, comparison))
    }
}
