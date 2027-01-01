"""Build Russian descriptions for every skill in catalog-dist/catalog.json.

Uses the public Google Translate web endpoint (clients5.google.com) via POST,
caches results in catalog/translations.json and resumes safely.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

URL = "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl=ru"
CATALOG = Path("catalog-dist/catalog.json")
OUT = Path("catalog/translations.json")
PROTECT_RE = re.compile(r"`[^`]+`|https?://[^\s]+")


def protect(text: str) -> tuple[str, list[str]]:
    terms: list[str] = []

    def repl(m: re.Match[str]) -> str:
        terms.append(m.group(0))
        return f"QZXTERM{len(terms) - 1}XZQ"

    return PROTECT_RE.sub(repl, text), terms


def restore(text: str, terms: list[str]) -> str:
    for i, term in enumerate(terms):
        token = f"QZXTERM{i}XZQ"
        if token not in text:
            # Tolerate rare spacing/case changes by the translator.
            text = re.sub(re.escape(token), term, text, flags=re.IGNORECASE)
        text = text.replace(token, term)
    return text


def translate_batch(batch: list[tuple[str, list[str]]], retries: int = 6) -> list[str]:
    data = urllib.parse.urlencode([("q", item[0]) for item in batch]).encode("utf-8")
    last_error: Exception | None = None
    for attempt in range(retries):
        try:
            req = urllib.request.Request(
                URL,
                data=data,
                headers={
                    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
                    "Content-Type": "application/x-www-form-urlencoded",
                },
            )
            with urllib.request.urlopen(req, timeout=60) as resp:
                payload = json.loads(resp.read().decode("utf-8"))
            if isinstance(payload, list) and len(payload) == len(batch):
                out = []
                for i, entry in enumerate(payload):
                    if isinstance(entry, list) and entry and isinstance(entry[0], str):
                        text = entry[0]
                    elif isinstance(entry, str):
                        text = entry
                    else:
                        raise ValueError(f"unexpected response item: {entry!r}")
                    out.append(restore(text, batch[i][1]))
                return out
            raise ValueError(f"unexpected response shape: {str(payload)[:300]}")
        except Exception as e:  # noqa: BLE001
            last_error = e
            wait = [3, 8, 20, 40, 60, 90][min(attempt, 5)]
            print(f"  retry {attempt + 1}/{retries} after error: {e!r}; sleep {wait}s", flush=True)
            time.sleep(wait)
    raise RuntimeError(f"translation failed: {last_error!r}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--limit", type=int, default=0, help="translate only first N missing items (for testing)")
    parser.add_argument("--batch-size", type=int, default=18)
    parser.add_argument("--max-chars", type=int, default=5500)
    parser.add_argument("--input", default=str(CATALOG))
    parser.add_argument("--output", default=str(OUT))
    args = parser.parse_args()

    catalog = json.loads(Path(args.input).read_text(encoding="utf-8"))
    out_path = Path(args.output)
    data = {"generatedAt": "", "translations": {}}
    if out_path.exists():
        data = json.loads(out_path.read_text(encoding="utf-8"))
        data.setdefault("translations", {})

    translations: dict[str, str] = data["translations"]
    primaries = {s["id"]: s for s in catalog["skills"] if s.get("primary")}
    # Existing curated summaries are reused.
    for sid, skill in primaries.items():
        if sid not in translations and skill.get("summary_ru"):
            translations[sid] = skill["summary_ru"]

    missing = [sid for sid in primaries if sid not in translations or not translations[sid].strip()]
    if args.limit:
        missing = missing[: args.limit]
    print(f"skills: {len(primaries)}, already translated: {len(translations)}, to translate: {len(missing)}", flush=True)

    # Cache identical source descriptions to avoid duplicate requests.
    known_by_text: dict[str, str] = {}
    for sid, ru in translations.items():
        if sid in primaries:
            known_by_text[primaries[sid]["description"]] = ru

    pending: list[tuple[str, str, list[str]]] = []
    for sid in missing:
        desc = primaries[sid]["description"]
        if desc in known_by_text:
            translations[sid] = known_by_text[desc]
            continue
        cyr = len(re.findall(r"[А-Яа-яЁё]", desc))
        lat = len(re.findall(r"[A-Za-z]", desc))
        if cyr > lat:
            # Description is already Russian: keep the author's wording intact.
            translations[sid] = re.sub(r"\s+", " ", desc).strip()
            known_by_text[desc] = translations[sid]
            continue
        protected, terms = protect(desc)
        pending.append((sid, protected, terms))

    batches: list[list[tuple[str, str, list[str]]]] = []
    current: list[tuple[str, str, list[str]]] = []
    chars = 0
    for item in pending:
        if current and (len(current) >= args.batch_size or chars + len(item[1]) > args.max_chars):
            batches.append(current)
            current = []
            chars = 0
        current.append(item)
        chars += len(item[1])
    if current:
        batches.append(current)

    started = time.time()
    data["translations"] = translations
    data["generatedAt"] = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    for bi, batch in enumerate(batches, 1):
        results = translate_batch([(item[1], item[2]) for item in batch])
        for (sid, protected, terms), ru in zip(batch, results):
            ru = re.sub(r"\s+", " ", ru).strip()
            if not ru or "QZXTERM" in ru:
                raise RuntimeError(f"bad translation for {sid}: {ru!r}")
            translations[sid] = ru
            known_by_text[primaries[sid]["description"]] = ru
        data["translations"] = translations
        data["generatedAt"] = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(
            f"batch {bi}/{len(batches)} done: {len(translations)} translations, {time.time() - started:.1f}s",
            flush=True,
        )
        time.sleep(0.4)

    # Final consistency check (only for the items considered in this run).
    missing_after = [sid for sid in primaries if not translations.get(sid, "").strip()]
    print(f"missing translations after run: {len(missing_after)}", flush=True)
    if missing_after:
        print("first missing:", ", ".join(missing_after[:20]), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
