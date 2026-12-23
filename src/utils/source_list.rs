use std::collections::HashMap;

use crate::models::ContentMediaItemSource;

/// Collects sources and turns every description into
/// `[{extractor}] {seq_num}. {description}`.
///
/// The player remembers the selected source by description across episodes, so
/// `seq_num` only counts sources with the same extractor and description: it
/// must not shift when some unrelated source is missing.
#[derive(Default)]
pub struct SourceList {
    sources: Vec<ContentMediaItemSource>,
    seen: HashMap<String, u32>,
}

impl SourceList {
    pub fn add(
        &mut self,
        extractor: &str,
        sources: impl IntoIterator<Item = ContentMediaItemSource>,
    ) {
        for mut source in sources {
            let (ContentMediaItemSource::Video { description, .. }
            | ContentMediaItemSource::Subtitle { description, .. }
            | ContentMediaItemSource::Manga { description, .. }) = &mut source;

            let name = description.trim();
            let seq_num = self
                .seen
                .entry(format!("[{extractor}] {name}"))
                .or_default();
            *seq_num += 1;

            *description = if name.is_empty() {
                format!("[{extractor}] {seq_num}.")
            } else {
                format!("[{extractor}] {seq_num}. {name}")
            };

            self.sources.push(source);
        }
    }

    pub fn into_vec(self) -> Vec<ContentMediaItemSource> {
        self.sources
    }
}

/// [`SourceList`] for sources produced by a single extractor.
pub fn label_sources(
    extractor: &str,
    sources: impl IntoIterator<Item = ContentMediaItemSource>,
) -> Vec<ContentMediaItemSource> {
    let mut list = SourceList::default();
    list.add(extractor, sources);
    list.into_vec()
}

/// Keeps the name of the video source (dub) in the subtitle description, so
/// equally labeled subtitles of different dubs stay distinguishable.
pub fn subtitle_description(source: &str, label: Option<&str>) -> String {
    let source = source.trim();
    match label {
        Some(label) if source.is_empty() => label.to_owned(),
        Some(label) => format!("{source} - {label}"),
        None => source.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(description: &str) -> ContentMediaItemSource {
        ContentMediaItemSource::Video {
            link: String::new(),
            description: description.to_owned(),
            headers: None,
            hls_proxy: false,
            language: None,
        }
    }

    fn descriptions(sources: &[ContentMediaItemSource]) -> Vec<&str> {
        sources
            .iter()
            .map(|source| match source {
                ContentMediaItemSource::Video { description, .. }
                | ContentMediaItemSource::Subtitle { description, .. }
                | ContentMediaItemSource::Manga { description, .. } => description.as_str(),
            })
            .collect()
    }

    #[test]
    fn should_number_only_duplicates_across_calls() {
        let mut list = SourceList::default();
        list.add("a", [video("Dub"), video(" Sub "), video("")]);
        list.add("b", [video("Dub")]);
        list.add("a", [video("Dub"), video("")]);

        assert_eq!(
            descriptions(&list.into_vec()),
            [
                "[a] 1. Dub",
                "[a] 1. Sub",
                "[a] 1.",
                "[b] 1. Dub",
                "[a] 2. Dub",
                "[a] 2.",
            ]
        );
    }
}
