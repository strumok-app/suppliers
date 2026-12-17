//! VidOut (vidout.pages.dev). Its catalogue is a public GitHub repo: movies map
//! to a plain-text playlist url, shows to a per-season JSON `{episode: url}`.
//! The stream CDN only answers when Origin/Referer point at the player.

use std::collections::HashMap;

use futures::future::BoxFuture;
use log::info;
use reqwest::StatusCode;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const CATALOGUE_URL: &str =
    "https://raw.githubusercontent.com/Watchout2025/api/refs/heads/main/hls";
const PLAYER_URL: &str = "https://vidout.pages.dev";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let url = match &params.ep {
        Some(ep) => format!("{CATALOGUE_URL}/tv/{}/S{}.json", params.id, ep.s),
        None => format!("{CATALOGUE_URL}/movie/{}", params.id),
    };

    let res = utils::create_client().get(&url).send().await?;

    if res.status() == StatusCode::NOT_FOUND {
        info!("[vidout] no content for {url}");
        return Ok(vec![]);
    }

    let body = res.error_for_status()?.text().await?;

    let link = match &params.ep {
        Some(ep) => serde_json::from_str::<HashMap<String, String>>(&body)?
            .remove(&ep.e.to_string())
            .unwrap_or_default(),
        None => body.trim().to_owned(),
    };

    if !link.starts_with("http") {
        return Ok(vec![]);
    }

    Ok(vec![ContentMediaItemSource::Video {
        link,
        description: "[VidOut]".to_owned(),
        headers: Some(HashMap::from([
            ("Origin".to_owned(), PLAYER_URL.to_owned()),
            ("Referer".to_owned(), format!("{PLAYER_URL}/")),
        ])),
        hls_proxy: false,
        language: None,
    }])
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    #[test_log::test(tokio::test)]
    async fn vidout_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn vidout_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 1 }),
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn vidout_should_return_empty_for_unknown() {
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
