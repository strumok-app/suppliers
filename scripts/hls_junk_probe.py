#!/usr/bin/env python3
"""Check whether an HLS stream needs `hls_proxy` (MPEG-TS dejunking).

Fetches a playlist (master or media), samples the first segments and reports where
the MPEG-TS sync starts, using the same rule as the app's `TsDejunker`: three 0x47
bytes exactly 188 bytes apart. See AGENTS.md for when to set `hls_proxy`.

Usage:
    scripts/hls_junk_probe.py URL [-H "Name: value"]... [-n SEGMENTS] [--all-variants]

Example:
    scripts/hls_junk_probe.py "https://example.com/master.m3u8" -H "Referer: https://example.com/"
"""

import argparse
import sys
import urllib.parse
import urllib.request

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/137.0.0.0 Safari/537.36"
)
PACKET = 188
SYNC = 0x47
# TsDejunker gives up after 2 MiB without sync.
MAX_SCAN = 2 * 1024 * 1024


def fetch(url, headers, limit=None):
    req = urllib.request.Request(url, headers={"User-Agent": UA, **headers})
    with urllib.request.urlopen(req, timeout=20) as res:
        body = res.read(limit) if limit else res.read()
        return res.status, res.headers.get("content-type"), body


def uris(playlist):
    return [l.strip() for l in playlist.splitlines() if l.strip() and not l.startswith("#")]


def ts_offset(data):
    for i in range(len(data) - 2 * PACKET):
        if data[i] == SYNC and data[i + PACKET] == SYNC and data[i + 2 * PACKET] == SYNC:
            return i
    return None


def classify(data):
    """Returns (needs_dejunk, description)."""
    if len(data) >= 8 and data[4:8] in (b"ftyp", b"styp", b"moof", b"sidx"):
        return False, "fMP4 segment"
    offset = ts_offset(data)
    if offset is None:
        return False, "no MPEG-TS sync found (not TS, or junk > scanned bytes)"
    if offset == 0:
        return False, "clean MPEG-TS (sync at offset 0)"
    return True, f"{offset} junk bytes before MPEG-TS sync"


def probe_media(url, headers, count):
    _, _, body = fetch(url, headers)
    text = body.decode("utf-8", "replace")
    if not text.lstrip().startswith("#EXTM3U"):
        print(f"  not a playlist: {text[:120]!r}")
        return None

    if "#EXT-X-KEY" in text and "METHOD=NONE" not in text:
        print("  encrypted (#EXT-X-KEY): hls_proxy must be false")
        return False
    if "#EXT-X-MAP" in text:
        print("  fMP4 (#EXT-X-MAP): hls_proxy must be false")
        return False

    verdicts = []
    for seg in uris(text)[:count]:
        seg_url = urllib.parse.urljoin(url, seg)
        try:
            status, ctype, data = fetch(seg_url, headers, MAX_SCAN)
        except Exception as err:  # noqa: BLE001 - report and keep sampling
            print(f"  segment error: {err} ({seg_url[:100]})")
            continue
        needs, desc = classify(data)
        verdicts.append(needs)
        print(f"  {status} {ctype or '-'} head={data[:8]!r} -> {desc}")

    if not verdicts:
        return None
    if all(verdicts):
        return True
    if not any(verdicts):
        return False
    print("  mixed results across segments")
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("url", help="master or media playlist url")
    parser.add_argument("-H", "--header", action="append", default=[], help='"Name: value", repeatable')
    parser.add_argument("-n", "--segments", type=int, default=3, help="segments to sample per playlist")
    parser.add_argument("--all-variants", action="store_true", help="probe every variant, not just the first")
    args = parser.parse_args()

    headers = {}
    for h in args.header:
        name, _, value = h.partition(":")
        headers[name.strip()] = value.strip()

    status, _, body = fetch(args.url, headers)
    text = body.decode("utf-8", "replace")
    print(f"playlist {status} {args.url}")

    if "#EXT-X-STREAM-INF" in text:
        variants = [urllib.parse.urljoin(args.url, u) for u in uris(text)]
        if not args.all_variants:
            variants = variants[:1]
    else:
        variants = [args.url]

    results = []
    for variant in variants:
        print(f"variant {variant[:140]}")
        results.append(probe_media(variant, headers, args.segments))

    if results and all(r is True for r in results):
        print("verdict: hls_proxy = true (junk prefix before TS)")
    elif results and all(r is False for r in results):
        print("verdict: hls_proxy = false")
    else:
        print("verdict: inconclusive, inspect output above")
        sys.exit(2)


if __name__ == "__main__":
    main()
