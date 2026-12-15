"""Screenshots of the dev shot harness (sample data) for ribqa.com/edge.

Run the dev server first (npm run dev, port 1420), then:

    python scripts/edge-shots.py OUT_DIR [--port 1420] [slug ...]

Writes OUT_DIR/app-<slug>-light.webp and app-<slug>-dark.webp at 1440x900,
plus OUT_DIR/contact-sheet.png with every image as a thumbnail.
Needs Python Playwright with its Chromium (pip install playwright,
python -m playwright install chromium) and Pillow.
"""
import argparse
import os

from PIL import Image, ImageDraw
from playwright.sync_api import sync_playwright

# Site slug -> harness shot (src/dev/shot/ShotHarness.tsx).
SLUGS = {
    "dashboard": "dashboard",
    "risk": "risk",
    "bot-new": "bot-new",
    "presets": "presets",
    "preset": "preset",
    # ETH: the default BTCUSDT form shows a minimum budget above the sample budget.
    "dca-new": "dca-new-eth",
    "dca": "dca",
    "grid": "grid",
    "backtest": "backtest",
    "positions": "positions-exchange",
    "history": "history",
    "keys": "accounts",
    "about": "settings-about",
    "account": "account",
}


def backtest_multi_start(page):
    """Run a multi-start backtest so the page shows the spread of starts.
    The budget is raised first: 1,000 USDT is below BTCUSDT's minimum."""
    page.get_by_label("Budget", exact=True).fill("5000")
    page.get_by_text("Multi-start", exact=True).first.click()
    page.get_by_role("button", name="Run 8 starts").first.click()
    page.wait_for_timeout(1500)
    # Filling the budget scrolled the settings panel: back to the top.
    page.evaluate("() => document.querySelectorAll('*').forEach((el) => { if (el.scrollTop) el.scrollTop = 0; })")
    page.wait_for_timeout(300)


ACTIONS = {"backtest": backtest_multi_start}


def shoot(out, port, slugs):
    files = []
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for slug in slugs:
            for theme in ("light", "dark"):
                ctx = browser.new_context(
                    viewport={"width": 1440, "height": 900},
                    device_scale_factor=1,
                    locale="en-US",
                    color_scheme=theme,
                    reduced_motion="reduce",
                )
                page = ctx.new_page()
                errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.goto(f"http://localhost:{port}/?shot={SLUGS[slug]}&theme={theme}", wait_until="networkidle")
                page.wait_for_timeout(2000)
                if slug in ACTIONS:
                    ACTIONS[slug](page)
                png = os.path.join(out, f"app-{slug}-{theme}.png")
                page.screenshot(path=png)
                ctx.close()
                webp = png[:-4] + ".webp"
                Image.open(png).save(webp, "WEBP", quality=88, method=6)
                os.remove(png)
                files.append(webp)
                print(os.path.basename(webp), "page errors: " + "; ".join(errors)[:300] if errors else "")
        browser.close()
    return files


def contact_sheet(out, files, cols=4, width=360):
    height = width * 900 // 1440
    label = 18
    rows = (len(files) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * (width + 8) + 8, rows * (height + label + 8) + 8), "white")
    draw = ImageDraw.Draw(sheet)
    for i, f in enumerate(files):
        x = 8 + (i % cols) * (width + 8)
        y = 8 + (i // cols) * (height + label + 8)
        thumb = Image.open(f).convert("RGB").resize((width, height), Image.LANCZOS)
        sheet.paste(thumb, (x, y + label))
        draw.text((x, y + 3), os.path.basename(f), fill="black")
    path = os.path.join(out, "contact-sheet.png")
    sheet.save(path)
    return path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--port", default="1420")
    ap.add_argument("slugs", nargs="*")
    args = ap.parse_intermixed_args()
    slugs = args.slugs or list(SLUGS)
    os.makedirs(args.out, exist_ok=True)
    files = shoot(args.out, args.port, slugs)
    if not args.slugs:
        print(contact_sheet(args.out, files))


if __name__ == "__main__":
    main()
