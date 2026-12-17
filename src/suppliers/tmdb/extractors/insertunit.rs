//! InsertUnit (api.insertunit.ws), a VenomPlayer embed with RU/UA voiceovers.
//!
//! `embed/imdb/{imdb}` returns HTML with a `makePlayer({...})` call. Movies carry
//! `source: { hls, cc, ... }`; shows carry `seasons: [...]` JSON with every episode
//! (the page defaults to the latest season, so the episode is picked from the list).
//! Stream urls are signed for the User-Agent that loaded the page, so the player
//! must send the same one.

use std::{collections::HashMap, sync::OnceLock};

use anyhow::anyhow;
use futures::future::BoxFuture;
use log::info;
use regex::Regex;
use reqwest::StatusCode;
use serde::{Deserialize, de::DeserializeOwned};

use crate::{models::ContentMediaItemSource, utils};

use super::{Episode, SourceParams};

const URL: &str = "https://api.insertunit.ws";

pub fn extract_boxed<'a>(
    params: &'a SourceParams,
) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>> {
    Box::pin(extract(params))
}

pub async fn extract(params: &SourceParams) -> anyhow::Result<Vec<ContentMediaItemSource>> {
    let Some(imdb_id) = &params.imdb_id else {
        return Ok(vec![]);
    };

    let res = utils::create_client()
        .get(format!("{URL}/embed/imdb/{imdb_id}"))
        .header("Referer", format!("{URL}/"))
        .send()
        .await?;

    if res.status() == StatusCode::NOT_FOUND {
        info!("[insertunit] no content for {imdb_id}");
        return Ok(vec![]);
    }

    let page = res.error_for_status()?.text().await?;

    let media = match &params.ep {
        Some(ep) => find_episode(&page, ep)?,
        None => parse_movie(&page)?,
    };

    Ok(media.map(into_sources).unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct Season {
    season: u32,
    #[serde(default)]
    blocked: bool,
    episodes: Vec<EpisodeMedia>,
}

#[derive(Debug, Deserialize)]
struct EpisodeMedia {
    episode: String,
    #[serde(flatten)]
    media: Media,
}

#[derive(Debug, Default, Deserialize)]
struct Media {
    #[serde(default)]
    hls: String,
    #[serde(default)]
    cc: Vec<Caption>,
}

#[derive(Debug, Deserialize)]
struct Caption {
    url: String,
    name: String,
}

fn find_episode(page: &str, ep: &Episode) -> anyhow::Result<Option<Media>> {
    let seasons: Vec<Season> = json_after(page, "seasons:", '[')
        .ok_or_else(|| anyhow!("[insertunit] seasons not found in player config"))?;

    let episode = ep.e.to_string();
    Ok(seasons
        .into_iter()
        .filter(|s| s.season == ep.s && !s.blocked)
        .flat_map(|s| s.episodes)
        .find(|e| e.episode == episode)
        .map(|e| e.media))
}

fn parse_movie(page: &str) -> anyhow::Result<Option<Media>> {
    static HLS_RE: OnceLock<Regex> = OnceLock::new();
    let source_start = page
        .find("source:")
        .ok_or_else(|| anyhow!("[insertunit] source not found in player config"))?;
    let source = &page[source_start..];

    let hls = HLS_RE
        .get_or_init(|| Regex::new(r#"\bhls:\s*"([^"]*)""#).unwrap())
        .captures(source)
        .map(|c| c[1].to_owned())
        .unwrap_or_default();

    let cc = json_after(source, "cc:", '[').unwrap_or_default();

    Ok(Some(Media { hls, cc }))
}

/// Deserializes the JSON value that starts at the first `open` char after `marker`,
/// ignoring the JS that follows it.
fn json_after<T: DeserializeOwned>(text: &str, marker: &str, open: char) -> Option<T> {
    let at = text.find(marker)? + marker.len();
    let start = at + text[at..].find(open)?;
    serde_json::Deserializer::from_str(&text[start..])
        .into_iter::<T>()
        .next()?
        .ok()
}

fn into_sources(media: Media) -> Vec<ContentMediaItemSource> {
    if media.hls.is_empty() {
        return vec![];
    }

    let headers = HashMap::from([("User-Agent".to_owned(), utils::get_user_agent().to_owned())]);

    let mut sources = vec![ContentMediaItemSource::Video {
        link: media.hls,
        description: "[InsertUnit]".to_owned(),
        headers: Some(headers.clone()),
        hls_proxy: false,
        language: None,
    }];

    sources.extend(
        media
            .cc
            .into_iter()
            .map(|cc| ContentMediaItemSource::Subtitle {
                link: cc.url,
                description: format!("[InsertUnit] {}", cc.name),
                headers: Some(headers.clone()),
                language: None,
            }),
    );

    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    const TV_PAGE: &str = r#"
        makePlayer({
            playlist: {
                current: { season: 7, episode: "1" },
                seasons: [{"season":7,"blocked":false,"episodes":[{"episode":"1","hls":"https://cdn/s7e1.m3u8","cc":[]}]},{"season":1,"blocked":false,"episodes":[{"episode":"1","hls":"https://cdn/s1e1.m3u8","audio":{"names":["Eng"]},"cc":[{"url":"https://cdn/s1e1.vtt","name":"Rus"}]}]}],
            },
        });
    "#;

    const MOVIE_PAGE: &str = r#"
        makePlayer({ blocked: false , title: "Matrix", id: 1 ,
            source: { dash: "https://cdn/m.mpd", hls: "https://cdn/m.m3u8", audio: {"names":["Ukr"],"order":[0]}, cc: [{"url":"https://cdn/m.vtt","name":"Eng"}] },
        });
    "#;

    #[test]
    fn should_pick_requested_episode() {
        let media = find_episode(TV_PAGE, &Episode { s: 1, e: 1 })
            .unwrap()
            .unwrap();
        assert_eq!(media.hls, "https://cdn/s1e1.m3u8");
        assert_eq!(media.cc.len(), 1);

        assert!(
            find_episode(TV_PAGE, &Episode { s: 2, e: 1 })
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn should_parse_movie() {
        let media = parse_movie(MOVIE_PAGE).unwrap().unwrap();
        assert_eq!(media.hls, "https://cdn/m.m3u8");
        assert_eq!(media.cc[0].name, "Eng");
    }

    #[test_log::test(tokio::test)]
    async fn insertunit_should_extract_movie() {
        let res = extract(&SourceParams {
            id: 603,
            imdb_id: Some("tt0133093".to_owned()),
            ep: None,
        })
        .await;
        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn insertunit_should_extract_tv() {
        let res = extract(&SourceParams {
            id: 580,
            imdb_id: Some("tt0106145".to_owned()),
            ep: Some(Episode { s: 1, e: 1 }),
        })
        .await;
        println!("{res:#?}")
    }
}
