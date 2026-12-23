#![allow(dead_code)]

pub mod crypto;
pub mod crypto_js;
pub mod datalife;
// pub mod dns_over_https;
pub mod enc_dec_app;
pub mod html;
pub mod jwp_player;
pub mod lang;
pub mod nextjs;
pub mod playerjs;
pub mod source_list;
pub mod text;
pub mod unpack;

use std::{sync::OnceLock, time::Duration};

// use dns_over_https::DoHResolver;
use log::info;
use reqwest::{
    ClientBuilder,
    header::{self, HeaderMap},
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct GenericResponse {
    pub result: String,
}

pub fn get_user_agent<'a>() -> &'a str {
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36"
}

pub fn create_client() -> &'static reqwest::Client {
    #[cfg(test)]
    {
        thread_local! {
            static TEST_CLIENT: &'static reqwest::Client = Box::leak(Box::new(build_client()));
        }
        return TEST_CLIENT.with(|c| *c);
    }

    #[allow(unreachable_code)]
    {
        static LAZZY_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
        LAZZY_CLIENT.get_or_init(build_client)
    }
}

fn build_client() -> reqwest::Client {
    let builder = create_client_builder();

    let mut headers = get_default_headers();
    headers.insert(
        header::ACCEPT,
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"
            .parse()
            .unwrap(),
    );

    builder.default_headers(headers).build().unwrap()
}

pub fn create_json_client() -> &'static reqwest::Client {
    #[cfg(test)]
    {
        thread_local! {
            static TEST_CLIENT: &'static reqwest::Client = Box::leak(Box::new(build_json_client()));
        }
        return TEST_CLIENT.with(|c| *c);
    }

    #[allow(unreachable_code)]
    {
        static LAZZY_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
        LAZZY_CLIENT.get_or_init(build_json_client)
    }
}

fn build_json_client() -> reqwest::Client {
    let builder = create_client_builder();

    let mut headers = get_default_headers();
    headers.insert(header::ACCEPT, "application/json".parse().unwrap());
    headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());

    builder.default_headers(headers).build().unwrap()
}

pub fn create_client_builder() -> reqwest::ClientBuilder {
    ClientBuilder::new()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(Duration::from_secs(15))
        .user_agent(get_user_agent())
        .danger_accept_invalid_certs(true)
        .cookie_store(true)
    // .dns_resolver(Arc::new(DoHResolver::default()))
}

pub fn get_default_headers() -> HeaderMap {
    let mut headers = HeaderMap::default();

    headers.insert(
        header::ACCEPT_ENCODING,
        "gzip, deflate, br".parse().unwrap(),
    );
    headers.insert(header::ACCEPT_LANGUAGE, "en-US,en;q=0.5".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
    headers.insert(header::PRAGMA, "no-cache".parse().unwrap());
    headers.insert(header::CONNECTION, "keep-alive".parse().unwrap());
    headers.insert(header::DNT, "1".parse().unwrap());
    headers.insert(header::UPGRADE_INSECURE_REQUESTS, "1".parse().unwrap());
    headers.insert(header::TE, "trailers".parse().unwrap());
    headers
}

pub async fn scrap_page<T>(
    request_builder: reqwest::RequestBuilder,
    processor: &dyn html::DOMProcessor<T>,
) -> Result<T, anyhow::Error> {
    let html = request_builder.send().await?.text().await?;

    // println!("{html}");

    let document = scraper::Html::parse_document(&html);
    let root = document.root_element();

    let start = std::time::Instant::now();
    let res = processor.process(&root);
    info!("page processing took {:?}", start.elapsed());

    Ok(res)
}

pub async fn scrap_fragment<T>(
    request_builder: reqwest::RequestBuilder,
    processor: &dyn html::DOMProcessor<T>,
) -> Result<T, anyhow::Error> {
    let html = request_builder.send().await?.text().await?;

    // debug!("{html}");

    let document = scraper::Html::parse_fragment(&html);
    let root = document.root_element();

    let start = std::time::Instant::now();
    let res = processor.process(&root);
    info!("fragment processing took {:?}", start.elapsed());

    Ok(res)
}
