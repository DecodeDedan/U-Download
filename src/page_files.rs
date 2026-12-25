//! Finds the files a web page openly links to, for the Google Play edition,
//! which has no yt-dlp to read pages with.
//!
//! Only plain `<a href>` links count: what the page itself offers for
//! download. Nothing is pulled out of players or scripts, and links to or
//! through streaming sites are refused.

use crate::{accel, router};
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::header::CONTENT_TYPE;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

const TIMEOUT: Duration = Duration::from_secs(20);
/// Read at most this much of a page; links past it are not listed.
const MAX_PAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_FILES: usize = 200;
/// Decoration on nearly every page, never what someone came to download.
const NOT_LISTED: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "svg", "json", "ttf", "otf"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageFile {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageFiles {
    /// False when the link is a file itself and can simply be downloaded.
    pub is_page: bool,
    pub files: Vec<PageFile>,
}

fn on_streaming_site(url: &Url) -> bool {
    url.host_str().is_some_and(router::is_media_host)
}

fn listed_name(url: &Url) -> Option<String> {
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    // `/wiki/File:Clip.webm` and `/wiki/Special:Usage/Clip.webm` are wiki pages
    // about a file, not the file.
    if path.contains(':') {
        return None;
    }
    let name = path.rsplit('/').next()?.to_string();
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let is_file = router::is_file_extension(&ext) && !NOT_LISTED.contains(&ext.as_str());
    is_file.then_some(name)
}

/// Every distinct file linked from `html`, in page order.
pub fn files_in(html: &str, page: &Url) -> Vec<PageFile> {
    static HREF: OnceLock<Regex> = OnceLock::new();
    // ponytail: a regex, not an HTML parser; links written by scripts or inside
    // comments are read as plain text. Swap in a parser if real pages need it.
    let href = HREF.get_or_init(|| {
        Regex::new(r#"(?is)<a\s[^>]*?href\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("valid pattern")
    });
    let mut seen = HashSet::new();
    href.captures_iter(html)
        .filter_map(|c| c.get(1).or_else(|| c.get(2)))
        .filter_map(|m| page.join(&m.as_str().trim().replace("&amp;", "&")).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https") && !on_streaming_site(url))
        .filter_map(|mut url| {
            url.set_fragment(None);
            Some(PageFile { name: listed_name(&url)?, url: url.into() })
        })
        .filter(|file| seen.insert(file.url.clone()))
        .take(MAX_FILES)
        .collect()
}

async fn read(url: Url) -> Result<PageFiles, String> {
    let unreachable = |e: reqwest::Error| format!("Could not open that link: {}", e.without_url());
    let mut response = accel::client()?.get(url).send().await.map_err(unreachable)?;
    if on_streaming_site(response.url()) {
        return Err(router::FILES_ONLY_REFUSAL.into());
    }
    if !response.status().is_success() {
        return Err(format!("The site refused that link ({})", response.status()));
    }
    let is_page = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("html"));
    if !is_page {
        return Ok(PageFiles { is_page: false, files: Vec::new() });
    }
    let page = response.url().clone();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_PAGE_BYTES {
            break;
        }
    }
    Ok(PageFiles { is_page: true, files: files_in(&String::from_utf8_lossy(&body), &page) })
}

#[tauri::command]
pub async fn find_page_files(url: String) -> Result<PageFiles, String> {
    let url = Url::parse(url.trim()).map_err(|e| format!("Not a valid link: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only http and https links can be opened".into());
    }
    if on_streaming_site(&url) {
        return Err(router::FILES_ONLY_REFUSAL.into());
    }
    tokio::time::timeout(TIMEOUT, read(url)).await.map_err(|_| "The site took too long to answer".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(html: &str) -> Vec<String> {
        let page = Url::parse("https://a.example/films/page").unwrap();
        files_in(html, &page).into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn lists_linked_files_once_with_full_addresses() {
        let page = Url::parse("https://a.example/films/page").unwrap();
        let html = r##"<a class="x" href="/dl/Big%20Film.mp4?a=1&amp;b=2">Get</a>
            <A HREF='track.mp3#t'>x</A> <a href="track.mp3">again</a>"##;
        assert_eq!(
            files_in(html, &page),
            vec![
                PageFile { name: "Big Film.mp4".into(), url: "https://a.example/dl/Big%20Film.mp4?a=1&b=2".into() },
                PageFile { name: "track.mp3".into(), url: "https://a.example/films/track.mp3".into() },
            ]
        );
    }

    #[test]
    fn leaves_out_pages_pictures_and_wiki_file_pages() {
        assert!(names(
            r#"<a href="/about">x</a><a href="logo.png">x</a><a href="/wiki/File:Clip.webm">x</a><a href="/wiki/Special:Usage/Clip.webm">x</a><a href="javascript:x('a.mp4')">x</a>"#
        )
        .is_empty());
    }

    #[test]
    fn never_lists_players_or_streaming_sites() {
        assert!(names(
            r#"<video src="/hidden.mp4"></video><script>var u="/x.mp4"</script><a href="https://www.youtube.com/a.mp4">x</a>"#
        )
        .is_empty());
    }

    #[tokio::test]
    async fn refuses_streaming_sites_before_opening_them() {
        assert_eq!(find_page_files("https://youtu.be/abc".into()).await.unwrap_err(), router::FILES_ONLY_REFUSAL);
        assert!(find_page_files("file:///etc/passwd".into()).await.is_err());
    }
}
