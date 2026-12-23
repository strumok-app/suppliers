use anyhow::anyhow;
use indexmap::IndexMap;
use scraper::{ElementRef, Selector};

use crate::{
    models::{
        ContentDetails, ContentInfo, ContentMediaItem, ContentMediaItemSource, ContentType,
        MediaType,
    },
    utils::{
        html::{self, DOMProcessor},
        playerjs,
    },
};

use crate::utils::{self, datalife};

use super::ContentSupplier;

const URL: &str = "https://animeua.club";
const LATEST_CHANNEL: &str = "Новинки";
const TOP_CHANNEL: &str = "ТОП 100";
const FILMS_CHANNEL: &str = "Повнометражки";
const SERIES_CHANNEL: &str = "Аніме серіали";

pub struct AnimeUAContentSupplier {
    channels_map: IndexMap<&'static str, String>,
    processor_content_info_items: html::ItemsProcessor<ContentInfo>,
    processor_top_items: html::ItemsProcessor<ContentInfo>,
    processor_content_details: html::ScopeProcessor<ContentDetails>,
}

impl Default for AnimeUAContentSupplier {
    fn default() -> Self {
        Self {
            channels_map: IndexMap::from([
                // `/page/N/` is a static home page, only `lastnews` is paginated
                (LATEST_CHANNEL, format!("{URL}/lastnews/page/")),
                (TOP_CHANNEL, format!("{URL}/top.html")),
                (FILMS_CHANNEL, format!("{URL}/film/page/")),
                (SERIES_CHANNEL, format!("{URL}/anime/page/")),
            ]),
            processor_content_info_items: html::ItemsProcessor::new(
                // review articles are listed along with titles, but have no poster
                ".shortstory a.image:not(:has(img[src='']))",
                content_info_processor(html::attr_value("img", "alt"), "img"),
            ),
            processor_top_items: html::ItemsProcessor::new(
                // other tabs of the page are subsets by content type
                ".top-list[data-panel='all'] .top-link",
                content_info_processor(own_title(), ".top-poster img"),
            ),
            processor_content_details: html::ScopeProcessor::new(
                "#dle-content",
                html::ContentDetailsProcessor {
                    media_type: MediaType::Video,
                    title: html::text_value(".title > h1"),
                    original_title: html::optional_text_value(".title > small.infocontent"),
                    image: html::self_hosted_image(URL, "img.poster-main", "src"),
                    description: html::text_value_map(".description .limiter", |s| s.trim().into()),
                    additional_info: html::merge(vec![
                        html::items_processor(
                            ".rating-total .grade",
                            html::TextValue::new().boxed(),
                        ),
                        html::items_processor(".first-info a", html::TextValue::new().boxed()),
                        Box::new(InfoRowsProcessor::new()),
                    ]),
                    similar: html::items_processor(
                        ".related-item",
                        content_info_processor(own_title(), "img"),
                    ),
                    // first tab is the PlayerJS based one
                    params: html::attr_value_map(".player iframe", "src", |s| vec![s]),
                }
                .boxed(),
            ),
        }
    }
}

/// Processes link elements which point to the content page
fn content_info_processor(
    title: Box<dyn DOMProcessor<String>>,
    image_selector: &str,
) -> Box<html::ContentInfoProcessor> {
    html::ContentInfoProcessor {
        id: html::AttrValue::new("href")
            .map_optional(|s| datalife::extract_id_from_url(URL, s))
            .unwrap_or_default()
            .boxed(),
        title,
        secondary_title: html::default_value(),
        image: html::self_hosted_image(URL, image_selector, "src"),
    }
    .into()
}

fn own_title() -> Box<dyn DOMProcessor<String>> {
    html::AttrValue::new("title").unwrap_or_default().boxed()
}

/// Turns `<div><strong>label:</strong></div><div>value</div>` pairs into "label: value"
struct InfoRowsProcessor {
    label: Selector,
}

impl InfoRowsProcessor {
    fn new() -> Self {
        Self {
            label: Selector::parse(".title + .row strong").unwrap(),
        }
    }
}

impl DOMProcessor<Vec<String>> for InfoRowsProcessor {
    fn process(&self, el: &ElementRef) -> Vec<String> {
        el.select(&self.label)
            .filter_map(|label| {
                let value = label.parent()?.next_siblings().find_map(ElementRef::wrap)?;

                Some(utils::text::sanitize_text(&format!(
                    "{} {}",
                    label.text().collect::<String>(),
                    value.text().collect::<String>()
                )))
            })
            .collect()
    }
}

impl ContentSupplier for AnimeUAContentSupplier {
    fn get_channels(&self) -> Vec<String> {
        self.channels_map.keys().map(|&s| s.into()).collect()
    }

    fn get_default_channels(&self) -> Vec<String> {
        vec![]
    }

    fn get_supported_types(&self) -> Vec<ContentType> {
        vec![ContentType::Anime]
    }

    fn get_supported_languages(&self) -> Vec<String> {
        vec!["uk".into()]
    }

    async fn search(&self, query: &str, page: u16) -> anyhow::Result<Vec<ContentInfo>> {
        if page > 1 {
            return Ok(vec![]);
        }

        utils::scrap_page(
            datalife::search_request(URL, query),
            &self.processor_content_info_items,
        )
        .await
    }

    async fn load_channel(&self, channel: &str, page: u16) -> anyhow::Result<Vec<ContentInfo>> {
        let url = datalife::get_channel_url(&self.channels_map, channel, page)?;

        let processor = if channel == TOP_CHANNEL {
            if page > 1 {
                return Ok(vec![]);
            }
            &self.processor_top_items
        } else {
            &self.processor_content_info_items
        };

        utils::scrap_page(utils::create_client().get(&url), processor).await
    }

    async fn get_content_details(&self, id: &str) -> anyhow::Result<Option<ContentDetails>> {
        let url = datalife::format_id_from_url(URL, id);

        utils::scrap_page(
            utils::create_client().get(&url),
            &self.processor_content_details,
        )
        .await
    }

    async fn load_media_items(
        &self,
        _id: &str,
        params: Vec<String>,
    ) -> anyhow::Result<Vec<ContentMediaItem>> {
        if !params.is_empty() {
            playerjs::load_and_parse_playerjs(
                utils::create_client().get(&params[0]),
                playerjs::convert_strategy_dub_season_ep,
            )
            .await
        } else {
            Err(anyhow!("iframe url expected"))
        }
    }

    async fn load_media_item_sources(
        &self,
        _id: &str,
        _params: Vec<String>,
    ) -> anyhow::Result<Vec<ContentMediaItemSource>> {
        Err(anyhow!("unimplemented"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn should_load_channel() {
        let supplier = AnimeUAContentSupplier::default();

        for channel in supplier.get_channels() {
            let res = supplier.load_channel(&channel, 1).await.unwrap();

            println!("{res:#?}");
            assert!(!res.is_empty(), "{channel} is empty");
            assert!(
                res.iter().all(|i| !i.id.is_empty()
                    && !i.title.is_empty()
                    && i.image.len() > URL.len() + 1),
                "{channel} has incomplete items"
            );
        }
    }

    #[tokio::test]
    async fn should_search() {
        let res = AnimeUAContentSupplier::default()
            .search("Доктор Стоун", 0)
            .await
            .unwrap();

        println!("{res:#?}");
        assert!(!res.is_empty());
    }

    #[tokio::test]
    async fn should_load_content_details() {
        let res = AnimeUAContentSupplier::default()
            .get_content_details("7736-urusei-yatsura-2024")
            .await
            .unwrap()
            .unwrap();

        println!("{res:#?}");
        assert!(!res.title.is_empty());
        assert!(!res.description.is_empty());
        assert!(res.params[0].starts_with("https://ashdi.vip/"));
    }

    #[tokio::test]
    async fn should_load_media_items() {
        let res = AnimeUAContentSupplier::default()
            .load_media_items(
                "7633-dr-stone-4",
                vec![String::from("https://ashdi.vip/serial/971?season=4")],
            )
            .await
            .unwrap();

        println!("{res:#?}");
    }
}
