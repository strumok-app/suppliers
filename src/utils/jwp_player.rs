use std::collections::HashMap;

use serde::Deserialize;

use crate::{models::ContentMediaItemSource, utils::lang};

#[derive(Deserialize, Debug)]
pub struct Track {
    pub file: String,
    pub kind: String,
    pub label: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct Source {
    #[serde(alias = "url")]
    pub file: String,
    pub label: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct JWPConfig {
    #[serde(default, deserialize_with = "deserialize_sources")]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

fn deserialize_sources<'de, D>(deserializer: D) -> Result<Vec<Source>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ListOrSingle<T> {
        List(Vec<T>),
        Single(T),
    }

    // Try to deserialize into the helper enum
    match ListOrSingle::<Source>::deserialize(deserializer)? {
        ListOrSingle::List(list) => Ok(list),
        ListOrSingle::Single(item) => Ok(vec![item]),
    }
}

impl JWPConfig {
    pub fn to_media_item_sources(
        &self,
        prefix: &str,
        headers: Option<HashMap<String, String>>,
        hls_proxy: bool,
    ) -> Vec<ContentMediaItemSource> {
        let mut result = vec![];

        self.sources.iter().for_each(|source| {
            let mut description = prefix.to_owned();

            if let Some(label) = &source.label {
                description.push(' ');
                description.push_str(label);
            }

            result.push(ContentMediaItemSource::Video {
                link: String::from(&source.file),
                headers: headers.clone(),
                description,
                hls_proxy: hls_proxy,
                language: None,
            });
        });

        self.tracks
            .iter()
            .filter(|&track| {
                track.kind == "caption" || track.kind == "captions" || track.kind == "subtitle"
            })
            .for_each(|track| {
                let mut description = prefix.to_owned();

                if let Some(label) = &track.label {
                    description.push(' ');
                    description.push_str(label);
                }

                result.push(ContentMediaItemSource::Subtitle {
                    link: track.file.clone(),
                    headers: headers.clone(),
                    description,
                    language: track.label.as_deref().and_then(lang::normalize),
                });
            });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_map_subtitle_tracks_with_language() {
        let config: JWPConfig = serde_json::from_str(
            r#"{"tracks":[
                {"file":"en","kind":"captions","label":"English"},
                {"file":"uk","kind":"captions","label":"Ukrainian"},
                {"file":"ja","kind":"captions","label":"Japanese"},
                {"file":"es","kind":"captions","label":"Spanish"},
                {"file":"thumbs","kind":"thumbnails"}
            ]}"#,
        )
        .unwrap();

        let subtitles: Vec<_> = config
            .to_media_item_sources("server", None, false)
            .into_iter()
            .map(|source| match source {
                ContentMediaItemSource::Subtitle { link, language, .. } => (link, language),
                other => panic!("unexpected {other:?}"),
            })
            .collect();

        assert_eq!(
            subtitles,
            [
                ("en".to_owned(), Some("en".to_owned())),
                ("uk".to_owned(), Some("uk".to_owned())),
                ("ja".to_owned(), None),
                ("es".to_owned(), None),
            ]
        );
    }
}
