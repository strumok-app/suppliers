//! VidEm player (videm.buzz, also served as vidsrc.buzz).
//!
//! The embed page inlines a `var Q = {...}` config holding a signed token `t`.
//! `api.php?a=sources` lists servers and `api.php?a=play&ref=` resolves one
//! server to an HLS url. Only the embed page requires a Referer (any value).

use std::sync::OnceLock;

use anyhow::anyhow;
use futures::future::BoxFuture;
use log::{debug, warn};
use regex::Regex;
use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const URL: &str = "https://videm.buzz";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let embed_url = match &params.ep {
        Some(ep) => format!("{URL}/embed/tv/{}/{}/{}", params.id, ep.s, ep.e),
        None => format!("{URL}/embed/movie/{}", params.id),
    };

    let client = utils::create_client();
    let page = client
        .get(&embed_url)
        .header("Referer", format!("{URL}/"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;

    let config = parse_config(&page)?;

    let servers = match load_servers(client, &embed_url, &config).await {
        Ok(servers) if !servers.is_empty() => servers,
        Ok(_) => config.ssr.map(|ssr| ssr.servers).unwrap_or_default(),
        Err(err) => {
            warn!("[videm] sources request failed, using embedded list: {err}");
            config.ssr.map(|ssr| ssr.servers).unwrap_or_default()
        }
    };

    let futures = servers.iter().map(|server| async {
        match load_stream(client, &embed_url, &config.t, server).await {
            Ok(source) => source,
            Err(err) => {
                debug!("[videm] {} failed: {err}", server.name);
                None
            }
        }
    });

    Ok(futures::future::join_all(futures)
        .await
        .into_iter()
        .flatten()
        .collect())
}

fn parse_config(page: &str) -> anyhow::Result<PlayerConfig> {
    static CONFIG_RE: OnceLock<Regex> = OnceLock::new();
    let re = CONFIG_RE.get_or_init(|| Regex::new(r"(?m)^\s*var Q\s*=\s*(\{.*\});\s*$").unwrap());

    let json = re
        .captures(page)
        .and_then(|c| c.get(1))
        .ok_or_else(|| anyhow!("[videm] player config not found"))?;

    Ok(serde_json::from_str(json.as_str())?)
}

async fn load_servers(
    client: &reqwest::Client,
    referer: &str,
    config: &PlayerConfig,
) -> anyhow::Result<Vec<Server>> {
    let res: SourcesResponse = client
        .get(format!("{URL}/api.php"))
        .query(&[
            ("a", "sources"),
            ("type", &config.kind),
            ("id", &config.id),
            ("s", &config.s.to_string()),
            ("e", &config.e.to_string()),
            ("t", &config.t),
        ])
        .header("Referer", referer)
        .send()
        .await?
        .json()
        .await?;

    Ok(res.servers)
}

async fn load_stream(
    client: &reqwest::Client,
    referer: &str,
    token: &str,
    server: &Server,
) -> anyhow::Result<Option<ContentMediaItemSource>> {
    let res: PlayResponse = client
        .get(format!("{URL}/api.php"))
        .query(&[("a", "play"), ("ref", &server.reference), ("t", token)])
        .header("Referer", referer)
        .send()
        .await?
        .json()
        .await?;

    let Some(url) = res.url else {
        return Err(anyhow!(res.error.unwrap_or_else(|| "no url".to_owned())));
    };

    let kind = res.kind.as_deref().unwrap_or("hls");
    if !matches!(kind, "hls" | "mp4") {
        debug!("[videm] skipping unsupported source type '{kind}'");
        return Ok(None);
    }

    let link = if url.starts_with('/') {
        format!("{URL}{url}")
    } else {
        url
    };

    let name = server.name.trim_start_matches("Server ").trim();
    let description = match server.lang.as_deref().filter(|l| !l.is_empty()) {
        Some(lang) => format!("[VidEm] {name} ({lang})"),
        None => format!("[VidEm] {name}"),
    };

    Ok(Some(ContentMediaItemSource::Video {
        link,
        description,
        headers: None,
        hls_proxy: kind == "hls" && needs_ts_dejunk(name),
        language: None,
    }))
}

/// XPK segments are clear MPEG-TS behind a fake PNG prefix (120 bytes).
/// VR* servers serve `.jpg`/`image/jpeg` urls but the bytes are plain TS.
fn needs_ts_dejunk(server_name: &str) -> bool {
    server_name.starts_with("XPK")
}

#[derive(Debug, Deserialize)]
struct PlayerConfig {
    #[serde(rename = "type")]
    kind: String,
    id: String,
    s: u32,
    e: u32,
    t: String,
    ssr: Option<SourcesResponse>,
}

#[derive(Debug, Deserialize)]
struct SourcesResponse {
    #[serde(default)]
    servers: Vec<Server>,
}

#[derive(Debug, Deserialize)]
struct Server {
    #[serde(rename = "ref")]
    reference: String,
    name: String,
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlayResponse {
    url: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    error: Option<String>,
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    #[test]
    fn should_parse_player_config() {
        let page = concat!(
            "<script>\n(function(){\n",
            r#"  var Q = {"type":"tv","id":"tt0944947","s":1,"e":2,"t":"tok","ap":false,"ssr":{"status":"ok","more":true,"servers":[{"ref":"r1","k":"k1","name":"Server XPK","lang":null,"rm":true}]},"emb":"<iframe src=\"https:\/\/videm.cc\"><\/iframe>"};"#,
            "\n\n  var $=function(x){return document.getElementById(x);};\n",
        );

        let config = parse_config(page).unwrap();
        assert_eq!(config.kind, "tv");
        assert_eq!(config.id, "tt0944947");
        assert_eq!((config.s, config.e), (1, 2));
        assert_eq!(config.t, "tok");

        let servers = config.ssr.unwrap().servers;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].reference, "r1");
        assert_eq!(servers[0].name, "Server XPK");
    }

    #[test]
    fn should_dejunk_only_xpk() {
        assert!(needs_ts_dejunk("XPK"));
        assert!(!needs_ts_dejunk("VRS1-Hindi"));
        assert!(!needs_ts_dejunk("VNR"));
    }

    #[test_log::test(tokio::test)]
    async fn videm_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn videm_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 1 }),
        })
        .await;
        println!("{res:#?}")
    }
}
