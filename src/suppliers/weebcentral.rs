use std::sync::OnceLock;

use anyhow::anyhow;
use indexmap::IndexMap;
use scraper::Selector;

use crate::{
    models::{
        ContentDetails, ContentInfo, ContentMediaItem, ContentMediaItemSource, ContentType,
        MediaType,
    },
    suppliers::{ContentSupplier, MangaPagesLoader},
    utils::{
        self, create_client,
        html::{self, DOMProcessor, ItrDOMProcessor},
        source_list::label_sources,
    },
};

const URL: &str = "https://weebcentral.com";
const PAGE_SIZE: u16 = 32;

pub struct WeebCentralContentSupplier {
    channels_map: IndexMap<&'static str, &'static str>,
    processor_content_info_items: html::ItemsProcessor<ContentInfo>,
    processor_content_details: html::ScopeProcessor<ContentDetails>,
    processor_content_media_item: html::FilterProcessor<ContentMediaItem>,
}

impl Default for WeebCentralContentSupplier {
    fn default() -> Self {
        Self {
            channels_map: IndexMap::from([
                ("Latest", "Latest Updates"),
                ("Popular", "Popularity"),
                ("Recently", "Recently Added"),
            ]),
            processor_content_info_items: html::ItemsProcessor::new(
                "article > section > a",
                html::ContentInfoProcessor {
                    id: html::AttrValue::new("href")
                        .map_optional(extract_id)
                        .unwrap_or_default()
                        .boxed(),
                    title: html::text_value("article > div:not([class]) > div.bottom-0 > div"),
                    secondary_title: html::default_value(),
                    image: html::attr_value("article > picture > img", "src"),
                }
                .boxed(),
            ),
            processor_content_details: html::ScopeProcessor::new(
                "main",
                html::ContentDetailsProcessor {
                    media_type: MediaType::Manga,
                    title: html::text_value("#top > section > section > h1"),
                    original_title: html::default_value(),
                    image: html::attr_value(
                        "#top > section > section:nth-child(1) > section > picture > img",
                        "src",
                    ),
                    description: html::text_value(
                        "#top > section > section:nth-child(2) > section:nth-child(3) ul li p",
                    ),
                    additional_info: html::items_processor(
                        "#top > section > section:nth-child(1) > section:nth-child(5) ul li",
                        html::TextValue::new()
                            .all_nodes()
                            .map(|s| utils::text::sanitize_text(&s))
                            .boxed(),
                    )
                    .filter(|s| !s.starts_with("RSS") && !s.starts_with("Track"))
                    .boxed(),
                    similar: html::items_processor(
                        "#top > section:nth-child(2) > div ul li",
                        html::ContentInfoProcessor {
                            id: html::attr_value_map("a", "href", extract_id),
                            title: html::text_value("a > div > div:nth-child(2) div"),
                            secondary_title: html::default_value(),
                            image: html::attr_value("a > div > div:nth-child(1) img", "src"),
                        }
                        .boxed(),
                    ),
                    params: html::default_value(),
                }
                .boxed(),
            ),
            processor_content_media_item: html::ItemsProcessor {
                scope: None,
                item_processor: html::ContentMediaItemProcessor {
                    title: html::text_value("a > span:nth-child(2) > span:nth-child(1)"),
                    section: html::default_value(),
                    image: html::default_value(),
                    sources: html::attr_value_map("input", "value", |chapter_id| {
                        Some(label_sources(
                            "weebcentral",
                            [ContentMediaItemSource::Manga {
                                description: "Default".to_string(),
                                headers: None,
                                pages: None,
                                params: vec![chapter_id],
                                language: None,
                            }],
                        ))
                    }),
                    params: html::default_value(),
                }
                .boxed(),
            }
            .filter(|i| !i.title.is_empty()),
        }
    }
}

impl ContentSupplier for WeebCentralContentSupplier {
    fn get_channels(&self) -> Vec<String> {
        self.channels_map.keys().map(|&s| s.to_string()).collect()
    }

    fn get_default_channels(&self) -> Vec<String> {
        vec![]
    }

    fn get_supported_types(&self) -> Vec<ContentType> {
        vec![ContentType::Manga]
    }

    fn get_supported_languages(&self) -> Vec<String> {
        vec!["en".to_string()]
    }

    async fn search(&self, query: &str, page: u16) -> anyhow::Result<Vec<ContentInfo>> {
        let mut request_builder = utils::create_client()
            .get(format!("{URL}/search/data"))
            .query(&[
                ("text", query),
                ("sort", "Best Match"),
                ("order", "Descending"),
                ("official", "Any"),
                ("anime", "Any"),
                ("adult", "Any"),
                ("display_mode", "Full Display"),
            ]);

        if page > 1 {
            request_builder =
                request_builder.query(&[("offset", PAGE_SIZE * page), ("limit", PAGE_SIZE)]);
        }

        utils::scrap_fragment(request_builder, &self.processor_content_info_items).await
    }

    async fn load_channel(&self, channel: &str, page: u16) -> anyhow::Result<Vec<ContentInfo>> {
        let sort = match self.channels_map.get(channel) {
            Some(&sort) => sort,
            None => return Err(anyhow!("unknown channel")),
        };

        let mut request_builder = utils::create_client()
            .get(format!("{URL}/search/data"))
            .query(&[
                ("sort", sort),
                ("order", "Descending"),
                ("official", "Any"),
                ("anime", "Any"),
                ("adult", "Any"),
                ("display_mode", "Full Display"),
            ]);

        if page > 1 {
            request_builder =
                request_builder.query(&[("offset", PAGE_SIZE * page), ("limit", PAGE_SIZE)]);
        }

        utils::scrap_fragment(request_builder, &self.processor_content_info_items).await
    }

    async fn get_content_details(&self, id: &str) -> anyhow::Result<Option<ContentDetails>> {
        let url = format!("{URL}/series/{id}");

        utils::scrap_page(
            utils::create_client().get(&url),
            &self.processor_content_details,
        )
        .await
    }

    async fn load_media_items(
        &self,
        id: &str,
        _params: Vec<String>,
    ) -> anyhow::Result<Vec<ContentMediaItem>> {
        let maybe_actual_id = id.split_once("/").and_then(|(left, _)| left.into());
        let actual_id = match maybe_actual_id {
            Some(s) => s,
            None => return Err(anyhow!("incorrect id value")),
        };

        let url = format!("{URL}/series/{actual_id}/full-chapter-list");

        let media_items = utils::scrap_fragment(
            create_client().get(&url),
            &self.processor_content_media_item,
        )
        .await?;

        Ok(media_items.into_iter().rev().collect()) // reverse to have chapters in correct order
    }

    async fn load_media_item_sources(
        &self,
        _id: &str,
        _params: Vec<String>,
    ) -> anyhow::Result<Vec<ContentMediaItemSource>> {
        Err(anyhow!("unimplemented"))
    }
}

impl MangaPagesLoader for WeebCentralContentSupplier {
    async fn load_pages(&self, _id: &str, params: Vec<String>) -> anyhow::Result<Vec<String>> {
        if params.len() != 1 {
            return Err(anyhow!("expected singe param"));
        }

        let chapter_id = &params[0];

        let html = utils::create_client()
            .get(format!("{URL}/chapters/{chapter_id}/images"))
            .query(&[("is_prev", "False"), ("reading_style", "long_strip")])
            .send()
            .await?
            .text()
            .await?;

        static SELECTOR: OnceLock<Selector> = OnceLock::new();
        let selector = SELECTOR.get_or_init(|| Selector::parse("section > img").unwrap());

        let doc = scraper::Html::parse_fragment(&html);

        let pages: Vec<_> = doc
            .root_element()
            .select(selector)
            .filter_map(|el| el.attr("src"))
            .map(|s| s.to_string())
            .collect();

        Ok(pages)
    }
}

fn extract_id(text: String) -> String {
    static OFFSET: usize = URL.len() + 8usize;
    text[OFFSET..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test_log::test(tokio::test)]
    async fn should_search() {
        let res = WeebCentralContentSupplier::default()
            .search("fairy", 1)
            .await;

        println!("{res:#?}");
    }

    #[test_log::test(tokio::test)]
    async fn should_load_channel() {
        let res = WeebCentralContentSupplier::default()
            .load_channel("Popular", 1)
            .await;

        println!("{res:#?}");
    }

    #[test_log::test(tokio::test)]
    async fn should_get_content_details() {
        let res = WeebCentralContentSupplier::default()
            .get_content_details("01J76XY7E5E1C5Y9J0M2FCVQ8H/Fairy-Tail")
            .await;

        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn should_load_media_items() {
        let res = WeebCentralContentSupplier::default()
            .load_media_items("01J76XY7E5E1C5Y9J0M2FCVQ8H/Fairy-Tail", vec![])
            .await;

        println!("{res:#?}")
    }

    #[test_log::test(tokio::test)]
    async fn should_load_pages() {
        let res = WeebCentralContentSupplier::default()
            .load_pages("", vec!["01J76XYY73BP96JM3WRJSTBVMX".to_string()])
            .await;

        println!("{res:#?}")
    }
}
