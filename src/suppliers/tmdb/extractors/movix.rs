//! Movix (api.movix.tokyo) PurStream endpoint: plain JSON with HLS urls. The
//! stream host's Cloudflare rejects some clients by `User-Agent`, and the player
//! sets none itself. Audio is usually French + English ("MULTI").

use std::collections::HashMap;

use futures::future::BoxFuture;
use log::info;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const API_URL: &str = "https://api.movix.tokyo/api/purstream";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let url = match &params.ep {
        Some(ep) => format!(
            "{API_URL}/tv/{}/stream?season={}&episode={}",
            params.id, ep.s, ep.e
        ),
        None => format!("{API_URL}/movie/{}/stream", params.id),
    };

    let res = utils::create_client().get(&url).send().await?;

    if res.status() == StatusCode::NOT_FOUND {
        info!("[movix] no content for {url}");
        return Ok(vec![]);
    }

    let res: Response = res.error_for_status()?.json().await?;
    let headers = HashMap::from([("User-Agent".to_owned(), utils::get_user_agent().to_owned())]);

    Ok(res
        .sources
        .into_iter()
        .filter(|s| matches!(s.format.as_deref(), None | Some("m3u8" | "mp4")))
        .map(|s| ContentMediaItemSource::Video {
            description: s.name.unwrap_or_default(),
            link: s.url,
            headers: Some(headers.clone()),
            hls_proxy: false,
            language: None,
        })
        .collect())
}

#[derive(Debug, Deserialize)]
struct Response {
    #[serde(default)]
    sources: Vec<Source>,
}

#[derive(Debug, Deserialize)]
struct Source {
    url: String,
    name: Option<String>,
    format: Option<String>,
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    #[test_log::test(tokio::test)]
    async fn movix_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn movix_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 2 }),
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn movix_should_return_empty_for_unknown() {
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
