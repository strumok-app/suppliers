//! Punkflix (punkflix.net), the backend of player.vidcine.net.
//!
//! `{movie/{id}|tv/{id}/{s}/{e}}.json` returns a signed HLS url. Both the API and
//! the stream only accept requests coming from the vidcine player.

use std::collections::HashMap;

use futures::future::BoxFuture;
use log::info;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const URL: &str = "https://punkflix.net";
const PLAYER_URL: &str = "https://player.vidcine.net";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let url = match &params.ep {
        Some(ep) => format!("{URL}/tv/{}/{}/{}.json", params.id, ep.s, ep.e),
        None => format!("{URL}/movie/{}.json", params.id),
    };

    let res = utils::create_client()
        .get(&url)
        .header("Origin", PLAYER_URL)
        .header("Referer", format!("{PLAYER_URL}/"))
        .send()
        .await?;

    if res.status() == StatusCode::NOT_FOUND {
        info!("[punkflix] no content for {url}");
        return Ok(vec![]);
    }

    let res: Response = res.error_for_status()?.json().await?;

    let Some(link) = res.stream.hls.or(res.stream.original) else {
        return Ok(vec![]);
    };

    let description = match res.quality.and_then(|q| q.resolution) {
        Some(resolution) => format!("[Punkflix] {resolution}"),
        None => "[Punkflix]".to_owned(),
    };

    Ok(vec![ContentMediaItemSource::Video {
        link,
        description,
        headers: Some(HashMap::from([
            ("Origin".to_owned(), PLAYER_URL.to_owned()),
            ("Referer".to_owned(), format!("{PLAYER_URL}/")),
        ])),
        hls_proxy: false,
        language: None,
    }])
}

#[derive(Debug, Deserialize)]
struct Response {
    stream: Stream,
    quality: Option<Quality>,
}

#[derive(Debug, Deserialize)]
struct Stream {
    hls: Option<String>,
    original: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Quality {
    resolution: Option<String>,
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    #[test_log::test(tokio::test)]
    async fn punkflix_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn punkflix_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 2 }),
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn punkflix_should_return_empty_for_unknown() {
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
