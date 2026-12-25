"""Screenshots of the dev shot harness (sample data) for the in-app FAQ.

Run the dev server first (npm run dev, port 1420), then:

    python scripts/faq-shots.py [--port 1420] [--lang en|tr|de] [--sheet FILE.png] [shot ...]

Writes src/faq/shots/<lang>/<shot>.webp (1440x900, light theme, WebP q82),
the files the FAQ markdown references as ![...](shot:<name>). Each shot is
taken in a fresh Chromium context whose locale is the shot's language, so the
app's i18n picks it up from navigator.language (nothing cached between shots).

Playwright's page.screenshot() returns only after the image is captured, and
the old WebP is deleted before the shot, so a failed shot leaves no stale file
behind and the script exits non-zero. A shot also fails when its sample-data
label is not in the shot's language or a retired name (Aleph Edge, Sentinel,
signal bots, v0.3.x) is visible in it; one below the fold is only reported.
Needs Python Playwright with Chromium
(pip install playwright, python -m playwright install chromium) and Pillow.
"""
import argparse
import io
import os
import sys
import urllib.request

from PIL import Image, ImageDraw
from playwright.sync_api import sync_playwright

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
OUT = os.path.join(ROOT, "src", "faq", "shots")
WIDTH, HEIGHT = 1440, 900
LOCALES = {"en": "en-US", "tr": "tr-TR", "de": "de-DE"}
LABEL_START = {"en": "Sample data", "tr": "Örnek veri", "de": "Beispieldaten"}
# Shot name = harness shot (src/dev/shot/ShotHarness.tsx) = file name.
SHOTS = [
    "dashboard", "bots", "bot-new",
    "dca", "dca-detail", "dca-settings", "dca-new", "grid", "grid-detail",
    "presets", "preset", "backtest", "backtest-report", "guide",
    "positions", "positions-exchange", "history", "risk",
    "settings-page", "accounts", "settings-devices", "settings-about", "account",
]
# A shot whose file name differs from the harness shot it renders.
# The default BTCUSDT form shows a minimum budget above the 1,000 USDT sample
# budget (an error state); the ETH form shows the same form within its minimum.
HARNESS = {"dca-new": "dca-new-eth"}
BUDGET_LABEL = {"en": "Budget", "tr": "Bütçe", "de": "Budget"}
# Retired names that must not reappear in a shot (case-sensitive: the data
# folder path com.sentinelaleph.edge is the real bundle id and stays).
RETIRED = ["Aleph Edge", "Sentinel", "Signal bots", "Sinyal botları", "Signalbots", "v0.3."]


def backtest_budget(page, lang):
    """Raise the backtest budget above BTCUSDT's minimum, so the run settings
    show a valid form instead of a red minimum budget. Nothing is run."""
    budget = page.get_by_label(BUDGET_LABEL[lang], exact=True).first
    budget.fill("5000")
    budget.blur()
    page.wait_for_timeout(800)
    # Filling the budget scrolled the settings panel: back to the top.
    page.evaluate("() => document.querySelectorAll('*').forEach((el) => { if (el.scrollTop) el.scrollTop = 0; })")
    page.wait_for_timeout(300)


ACTIONS = {"backtest": backtest_budget}


# Text nodes holding a retired word, split by whether they are inside the
# 1440x900 viewport (in the image) or outside it (scrolled away).
RETIRED_JS = """(words) => {
  const seen = new Set(), off = new Set();
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const hits = words.filter((w) => n.data.includes(w));
    if (!hits.length || !n.parentElement || !n.parentElement.checkVisibility()) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    const r = range.getBoundingClientRect();
    const inView = r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
    hits.forEach((w) => (inView ? seen : off).add(w));
  }
  return [[...seen], [...off]];
}"""


def retired_text(page):
    return page.evaluate(RETIRED_JS, RETIRED)


def wait_ready(page):
    """The harness has mounted, its sample label is shown and fonts are in."""
    page.wait_for_selector(".ae-shot", state="attached", timeout=20000)
    page.wait_for_selector(".ae-shot__label", state="visible", timeout=20000)
    page.evaluate("() => document.fonts.ready")
    page.wait_for_load_state("networkidle")
    page.wait_for_timeout(1500)


def shoot(port, langs, shots):
    failed, files = [], []
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for lang in langs:
            os.makedirs(os.path.join(OUT, lang), exist_ok=True)
            for name in shots:
                dst = os.path.join(OUT, lang, f"{name}.webp")
                if os.path.exists(dst):
                    os.remove(dst)  # never leave a stale image behind
                ctx = browser.new_context(
                    viewport={"width": WIDTH, "height": HEIGHT},
                    device_scale_factor=1,
                    locale=LOCALES[lang],
                    color_scheme="light",
                    reduced_motion="reduce",
                )
                page = ctx.new_page()
                errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                try:
                    shot = HARNESS.get(name, name)
                    page.goto(f"http://localhost:{port}/?shot={shot}&theme=light", wait_until="networkidle")
                    wait_ready(page)
                    if name in ACTIONS:
                        ACTIONS[name](page, lang)
                    # The harness labels the shot in i18n's resolved language.
                    got = page.inner_text(".ae-shot__label")
                    if not got.startswith(LABEL_START[lang]):
                        raise RuntimeError(f"sample label is {got!r}: page not rendered in {lang}")
                    seen, offscreen = retired_text(page)
                    if seen:
                        raise RuntimeError(f"retired wording in the shot: {seen}")
                    if offscreen:
                        errors.append(f"retired wording below the fold (not in the image): {offscreen}")
                    png = page.screenshot(type="png")
                    im = Image.open(io.BytesIO(png)).convert("RGB")
                    if im.size != (WIDTH, HEIGHT):
                        raise RuntimeError(f"size {im.size}")
                    im.save(dst, "WEBP", quality=82, method=6)
                    files.append(dst)
                    note = ("  page errors: " + "; ".join(errors)[:300]) if errors else ""
                    print(f"{lang} {name} {os.path.getsize(dst) // 1024} KB{note}")
                except Exception as e:  # report and carry on with the next shot
                    failed.append(f"{lang}/{name}")
                    print(f"FAILED {lang} {name}: {e}", file=sys.stderr)
                finally:
                    ctx.close()
        browser.close()
    return files, failed


def contact_sheet(path, files, cols=6, width=360):
    height = width * HEIGHT // WIDTH
    label = 18
    rows = (len(files) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * (width + 8) + 8, rows * (height + label + 8) + 8), "white")
    draw = ImageDraw.Draw(sheet)
    for i, f in enumerate(files):
        x = 8 + (i % cols) * (width + 8)
        y = 8 + (i // cols) * (height + label + 8)
        thumb = Image.open(f).convert("RGB").resize((width, height), Image.LANCZOS)
        sheet.paste(thumb, (x, y + label))
        rel = os.path.relpath(f, OUT).replace("\\", "/")
        draw.text((x, y + 3), rel, fill="black")
    sheet.save(path)
    return path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", default="1420")
    ap.add_argument("--lang", choices=sorted(LOCALES), help="one language (default: all)")
    ap.add_argument("--sheet", help="also write a contact sheet PNG of the shots taken")
    ap.add_argument("shots", nargs="*")
    args = ap.parse_intermixed_args()
    unknown = [s for s in args.shots if s not in SHOTS]
    if unknown:
        ap.error(f"unknown shot(s): {', '.join(unknown)}")
    try:
        urllib.request.urlopen(f"http://localhost:{args.port}/", timeout=5)
    except OSError as e:
        sys.exit(f"dev server not reachable on :{args.port} ({e}); run npm run dev first")
    langs = [args.lang] if args.lang else list(LOCALES)
    files, failed = shoot(args.port, langs, args.shots or SHOTS)
    if args.sheet and files:
        print(contact_sheet(args.sheet, files))
    if failed:
        sys.exit("failed: " + ", ".join(failed))


if __name__ == "__main__":
    main()
