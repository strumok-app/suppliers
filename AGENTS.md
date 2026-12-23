# Agent notes

## Source descriptions

The player remembers the selected source by its `description`, across episodes. Every
source returned by a supplier must read `[{extractor}] {seq_num}. {description}`:

- Extractors set only the `{description}` part; the supplier adds the rest with
  `utils::source_list` (`label_sources`, or `SourceList` when several extractor calls
  make one list). TMDB extractors are labeled by `run_extractors`.
- `seq_num` only counts sources with the same extractor and description. Don't put
  positions or other numbering into `{description}`: it must not change when another
  source or server is missing.
- Subtitles of a specific dub use `subtitle_description` to keep the dub name.

## `hls_proxy` on `ContentMediaItemSource::Video`

The name is misleading: this flag is **only** for MPEG-TS dejunking. When set, the app
routes the stream through its local HLS proxy, which strips a junk prefix (fake PNG/JPEG
header etc.) in front of clear MPEG-TS segments (`TsDejunker` in the app, which looks for
the `0x47` sync byte repeated every 188 bytes).

- Set it to `true` only when segment bodies actually start with junk before the TS sync,
  e.g. `\x89PNG...` followed by TS packets.
- Do **not** set it because segment urls end in `.jpg`/`.png`, because the CDN replies with
  an `image/*` content type, or because the stream needs headers/cookies. Those streams
  play directly; pass any required headers via `headers`.
- Never enable it blanket-wide for an extractor. Decide per source/server, after checking
  the first bytes of a real segment (no `0x47` at offset 0, but a sync run further in).
- It must not be used for fMP4 or AES-encrypted (`#EXT-X-KEY`) segments.
- To check a stream, run `scripts/hls_junk_probe.py <playlist url> [-H "Referer: ..."]`.
  It samples segments with the same sync rule as `TsDejunker` and prints a verdict.
