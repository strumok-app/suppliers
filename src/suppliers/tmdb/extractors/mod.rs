// mod flix;
mod cinepro;
mod insertunit;
mod movix;
mod nomorflix;
mod open_subs;
mod punkflix;
mod videm;
mod vidlink;
mod vidout;
mod vixsrc;

use std::time;

use futures::future::BoxFuture;
use log::{info, warn};
use serde::{Deserialize, Serialize};

use crate::{models::ContentMediaItemSource, utils::source_list::SourceList};

type BoxExtractor =
    for<'a> fn(&'a SourceParams) -> BoxFuture<'a, anyhow::Result<Vec<ContentMediaItemSource>>>;

const EXTRACTORS: [(&str, BoxExtractor); 10] = [
    ("vidlink", vidlink::extract_boxed),
    ("cinepro", cinepro::extract_boxed),
    ("videm", videm::extract_boxed),
    ("vixsrc", vixsrc::extract_boxed),
    ("insertunit", insertunit::extract_boxed),
    ("punkflix", punkflix::extract_boxed),
    ("movix", movix::extract_boxed),
    ("vidout", vidout::extract_boxed),
    ("nomorflix", nomorflix::extract_boxed),
    ("open_subs", open_subs::extract_boxed),
];

pub async fn run_extractors(params: &SourceParams) -> Vec<ContentMediaItemSource> {
    let etractors_itr = EXTRACTORS.into_iter().map(|(name, f)| async move {
        let start_ts = time::Instant::now();
        let res = match f(params).await {
            Ok(r) => r,
            Err(err) => {
                warn!("[tmdb] extractor '{name}' failed: {err}");
                vec![]
            }
        };
        let end_ts = time::Instant::now();
        let duration = end_ts.duration_since(start_ts);
        info!("[tmdb] extractor '{name}' finished in {duration:?}");
        (name, res)
    });

    let mut sources = SourceList::default();
    for (name, res) in futures::future::join_all(etractors_itr).await {
        sources.add(name, res);
    }
    sources.into_vec()
}

#[derive(Deserialize, Serialize, Debug)]
pub struct Episode {
    pub s: u32,
    pub e: u32,
}

#[derive(Deserialize, Serialize, Debug)]
pub struct SourceParams {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ep: Option<Episode>,
}
