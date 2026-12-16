//! Shared HTTPS transport for official media. No stored credentials.

use reqwest::{
    Url,
    blocking::{Client, Response},
    header::LOCATION,
    redirect::Policy,
};
use std::{io::Read, time::Duration};

pub fn trusted(raw: &str) -> bool {
    Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some_and(|host| {
                ["suno.com", "suno.ai"]
                    .iter()
                    .any(|d| host == *d || host.ends_with(&format!(".{d}")))
            })
    })
}
pub fn temporary(raw: &Option<String>) -> bool {
    raw.as_deref()
        .is_none_or(|v| !trusted(v) || v.contains(['?', '#']))
}
fn allowed(url: &Url, download: bool) -> bool {
    trusted(url.as_str())
        || (download
            && url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str() == Some("suno-data-uploads.s3.amazonaws.com"))
}
pub(super) fn get(client: &Client, mut url: Url, download: bool) -> Result<Response, String> {
    for _ in 0..=3 {
        if !allowed(&url, download) {
            return Err("媒體來源並非 Suno 官方網域".into());
        }
        let r = client
            .get(url.clone())
            .send()
            .map_err(|_| "連線到 Suno 媒體失敗")?;
        if r.status().is_redirection() {
            url = r
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| url.join(v).ok())
                .ok_or("媒體轉址無效")?;
            continue;
        }
        if r.status() != reqwest::StatusCode::OK {
            return Err(format!("Suno 無法提供媒體（HTTP {}）", r.status().as_u16()));
        }
        return Ok(r);
    }
    Err("媒體轉址次數過多".into())
}
pub fn image_client() -> Option<Client> {
    Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .ok()
}
pub fn cover_bytes(client: &Client, raw: &str) -> Option<Vec<u8>> {
    let r = get(client, Url::parse(raw).ok()?, false).ok()?;
    const LIMIT: u64 = 8 * 1024 * 1024;
    if r.content_length().is_some_and(|n| n > LIMIT) {
        return None;
    }
    let mut bytes = vec![];
    r.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    Some(bytes)
}
pub fn cover(client: &Client, raw: &str) -> Option<image::DynamicImage> {
    decode_cover(&cover_bytes(client, raw)?)
}
pub fn decode_cover(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(80 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

// Some account-me URLs still name the old image CDN, which returns HTTP 403.
// Only public avatar paths may be retried on the current library CDN.
fn avatar_mirror(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    if !trusted(raw)
        || url.host_str() != Some("cdn2.suno.ai")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let id = url.path().strip_prefix("/image_")?.strip_suffix(".jpeg")?;
    if id.len() != 36 || uuid::Uuid::parse_str(id).is_err() {
        return None;
    }
    url.set_host(Some("cdn1.suno.ai")).ok()?;
    Some(url)
}

pub fn avatar(client: &Client, raw: &str) -> Option<image::DynamicImage> {
    cover(client, raw).or_else(|| cover(client, avatar_mirror(raw)?.as_str()))
}
