# Agent notes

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
