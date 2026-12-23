//! Nomorflix, backed by streamstart.cfd. Each server answers
//! `/{server}/{movie/{id}|tv/{id}/{s}/{e}}` with JSON streams and VTT subtitles.
//! The "Iris" server is skipped: it proxies VixSrc, which has its own extractor.

use std::collections::{HashMap, HashSet};

use futures::future::BoxFuture;
use log::{debug, warn};
use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils};

use super::SourceParams;

const URL: &str = "https://streamstart.cfd";
const SERVERS: [&str; 2] = ["Arke", "Poseidon"];

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let path = match &params.ep {
        Some(ep) => format!("tv/{}/{}/{}", params.id, ep.s, ep.e),
        None => format!("movie/{}", params.id),
    };

    let responses = futures::future::join_all(SERVERS.iter().map(|server| {
        let path = &path;
        async move {
            match load_server(server, path).await {
                Ok(res) => Some((*server, res)),
                Err(err) => {
                    warn!("[nomorflix] {server} failed: {err}");
                    None
                }
            }
        }
    }))
    .await;

    let mut videos = vec![];
    let mut subtitles = vec![];
    let mut seen = HashSet::new();

    for (server, res) in responses.into_iter().flatten() {
        if let Some(error) = &res.error {
            debug!("[nomorflix] {server}: {error}");
        }

        for source in res.providers.into_iter().flat_map(|p| p.sources) {
            if source.kind.as_deref().is_some_and(|k| k != "hls")
                || !seen.insert(source.url.clone())
            {
                continue;
            }

            let details: Vec<_> = [source.language, source.quality]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty() && s != "auto")
                .collect();
            let description = if details.is_empty() {
                server.to_owned()
            } else {
                format!("{server} ({})", details.join(", "))
            };

            videos.push(ContentMediaItemSource::Video {
                link: source.url,
                description,
                headers: Some(headers()),
                hls_proxy: false,
                language: None,
            });
        }

        for subtitle in res.subtitles {
            if !seen.insert(subtitle.url.clone()) {
                continue;
            }
            let language = subtitle
                .lang
                .as_deref()
                .or(subtitle.label.as_deref())
                .and_then(utils::lang::normalize);
            let label = subtitle
                .label
                .or(subtitle.lang)
                .unwrap_or_else(|| "Unknown".to_owned());
            subtitles.push(ContentMediaItemSource::Subtitle {
                link: subtitle.url,
                description: label,
                headers: None,
                language,
            });
        }
    }

    videos.extend(subtitles);
    Ok(videos)
}

async fn load_server(server: &str, path: &str) -> anyhow::Result<Response> {
    Ok(utils::create_client()
        .get(format!("{URL}/{server}/{path}"))
        .headers((&headers()).try_into()?)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

fn headers() -> HashMap<String, String> {
    HashMap::from([
        ("Origin".to_owned(), URL.to_owned()),
        ("Referer".to_owned(), format!("{URL}/")),
    ])
}

#[derive(Debug, Deserialize)]
struct Response {
    #[serde(default)]
    providers: Vec<Provider>,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Provider {
    #[serde(default)]
    sources: Vec<Source>,
}

#[derive(Debug, Deserialize)]
struct Source {
    url: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    language: Option<String>,
    quality: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Subtitle {
    url: String,
    lang: Option<String>,
    label: Option<String>,
}

#[cfg(test)]
mod tests {
    use crate::suppliers::tmdb::extractors::Episode;

    use super::*;

    #[test_log::test(tokio::test)]
    async fn nomorflix_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: None,
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn nomorflix_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 1399,
            imdb_id: None,
            ep: Some(Episode { s: 1, e: 2 }),
        })
        .await;
        println!("{res:#?}")
    }
}
