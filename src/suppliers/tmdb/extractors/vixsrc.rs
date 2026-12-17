//! VixSrc (vixsrc.to), VixCloud-style player.
//!
//! `api/{movie|tv}/...` returns the embed path, the embed page inlines
//! `window.masterPlaylist = { params: { token, expires }, url }`. The resulting
//! master playlist needs no headers and carries audio/subtitle renditions.
//! Segments are AES-128 encrypted, so `hls_proxy` must stay off.

use std::sync::OnceLock;

use anyhow::anyhow;
use futures::future::BoxFuture;
use log::info;
use regex::Regex;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const URL: &str = "https://vixsrc.to";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let api_url = match &params.ep {
        Some(ep) => format!("{URL}/api/tv/{}/{}/{}", params.id, ep.s, ep.e),
        None => format!("{URL}/api/movie/{}", params.id),
    };

    let client = utils::create_client();
    let res = client
        .get(&api_url)
        .header("Referer", format!("{URL}/"))
        .send()
        .await?;

    if res.status() == StatusCode::NOT_FOUND {
        info!("[vixsrc] no content for {api_url}");
        return Ok(vec![]);
    }

    let embed: EmbedResponse = res.error_for_status()?.json().await?;

    let page = client
        .get(format!("{URL}{}", embed.src))
        .header("Referer", format!("{URL}/"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;

    let link = parse_playlist_url(&page)?;

    Ok(vec![ContentMediaItemSource::Video {
        link,
        description: "[VixSrc]".to_owned(),
        headers: None,
        hls_proxy: false,
        language: None,
    }])
}

fn parse_playlist_url(page: &str) -> anyhow::Result<String> {
    static TOKEN_RE: OnceLock<Regex> = OnceLock::new();
    static EXPIRES_RE: OnceLock<Regex> = OnceLock::new();
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static FHD_RE: OnceLock<Regex> = OnceLock::new();

    let capture = |re: &OnceLock<Regex>, pattern: &str, name: &str| {
        re.get_or_init(|| Regex::new(pattern).unwrap())
            .captures(page)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_owned())
            .ok_or_else(|| anyhow!("[vixsrc] {name} not found in embed page"))
    };

    let token = capture(
        &TOKEN_RE,
        r#"['"]token['"]\s*:\s*['"]([^'"]+)['"]"#,
        "token",
    )?;
    let expires = capture(
        &EXPIRES_RE,
        r#"['"]expires['"]\s*:\s*['"]([^'"]+)['"]"#,
        "expires",
    )?;
    let url = capture(
        &URL_RE,
        r#"window\.masterPlaylist\s*=\s*\{(?s:.*?)\burl\s*:\s*['"]([^'"]+)['"]"#,
        "playlist url",
    )?;

    let can_play_fhd = FHD_RE
        .get_or_init(|| Regex::new(r"window\.canPlayFHD\s*=\s*(true|false)").unwrap())
        .captures(page)
        .is_some_and(|c| &c[1] == "true");

    let sep = if url.contains('?') { '&' } else { '?' };
    let mut link = format!("{url}{sep}token={token}&expires={expires}");
    // `h=1` unlocks 1080p, but the playlist answers 403 unless the page allows it.
    if can_play_fhd {
        link.push_str("&h=1");
    }

    Ok(link)
}

#[derive(Debug, Deserialize)]
struct EmbedResponse {
    src: String,
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    const PAGE: &str = r#"
        window.video = {"id":214325};
        window.streams = [{"name":"Server1","active":true,"url":"https:\/\/vixsrc.to\/playlist\/214325?cf=1"}];
        window.masterPlaylist = {
            params: {
                'token': 'abc123',
                'expires': '1802699537',
                'asn': '',
            },
            url: 'https://vixsrc.to/playlist/214325',
        }
        window.canPlayFHD = CAN_FHD
    "#;

    #[test]
    fn should_parse_playlist_url() {
        let link = parse_playlist_url(&PAGE.replace("CAN_FHD", "false")).unwrap();
        assert_eq!(
            link,
            "https://vixsrc.to/playlist/214325?token=abc123&expires=1802699537"
        );
    }

    #[test]
    fn should_request_fhd_when_allowed() {
        let link = parse_playlist_url(&PAGE.replace("CAN_FHD", "true")).unwrap();
        assert!(link.ends_with("&h=1"));
    }

    #[test_log::test(tokio::test)]
    async fn vixsrc_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn vixsrc_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 1 }),
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn vixsrc_should_return_empty_for_unknown() {
        let res = extract(&SourceParams {
            id: 1,
            imdb_id: None,
            ep: None,
        })
        .await
        .unwrap();
        assert!(res.is_empty());
    }
}
