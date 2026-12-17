"""Draws the made-up Axis card pages in fixtures/axiscard/ (no real data).

    uv run --project ../fetchers python tests/make_card_pages.py
"""
import shutil
from pathlib import Path

from playwright.sync_api import sync_playwright

OUT = Path(__file__).parent / "fixtures" / "axiscard"

# day, month, shop, ref, amount, money back, label
UNBILLED = [
    ("17", "DEC", "CORNER STORE 4471", "1900000001", "1,250.41", False, "IN PROCESS"),
    ("13", "DEC", "Fuel Cashback Rebates", "13000000002", "14.41", True, ""),
    ("12", "DEC", "TEA HOUSE,CITY", "13000000003", "447.20", False, ""),
    ("12", "DEC", "TEA HOUSE,CITY", "13000000004", "447.20", False, ""),
    ("09", "DEC", "A VERY LONG SHOP NAME THAT DOES NOT FIT ON ONE LINE", "13000000005", "77,111.00", False, "CONVERT TO EMI"),
    ("08", "DEC", "ANNUAL FEE", "", "500.00", False, ""),
    ("07", "DEC", "BOOKS AND MORE", "13000000006", "1,02,345.67", False, ""),
    ("06", "DEC", "Payment received", "13000000007", "9,000.00", True, ""),
    ("05", "DEC", "GREEN GROCER", "13000000008", "38.90", False, ""),
    ("01", "DEC", "METRO CARD", "13000000009", "200.00", False, ""),
]
PAST = [
    ("09", "JAN", "TEA HOUSE,CITY", "12000000001", "60.00", False, ""),
    ("02", "JAN", "METRO CARD", "12000000002", "200.00", False, ""),
    ("28", "DEC", "GREEN GROCER", "12000000003", "741.10", False, ""),
    ("12", "DEC", "Payment received", "12000000004", "3,300.00", True, ""),
]

CSS = """*{box-sizing:border-box}body{margin:0;background:#f9f9f9;font:22px 'Noto Sans','Liberation Sans',sans-serif;color:#222}
.p{background:#fff;width:1053px;margin:0 auto;padding:0 26px 120px;min-height:1500px}
.h{background:#08080c;color:#fff;margin:0 -26px;padding:60px 40px;height:370px}.h b{font-size:32px}
.r{position:relative;height:107px}.r:after{content:'';position:absolute;left:55px;right:-26px;bottom:21px;height:3px;background:#f9f9f9}
.d{position:absolute;left:0;top:0;width:71px;height:71px;background:#f9f9f9;border-radius:9px;text-align:center;color:#757575;font-size:19px;line-height:22px;padding-top:14px}
.d small{font-size:15px;display:block}.s{position:absolute;left:96px;top:0;width:430px;font-size:22px;line-height:25px;color:#000}
.f{position:absolute;left:541px;top:6px;font-size:15px;color:#949494;letter-spacing:1px}
.a{position:absolute;right:15px;top:2px;font-size:25px}.a svg{width:18px;height:18px;margin-left:12px}
.l{position:absolute;right:15px;top:42px;font-size:14px;letter-spacing:1px;color:#ef7b10}
.in .s,.in .d,.in .f{color:#1b8a3a}.in .a{color:#00695c}"""


def row(r):
    d, m, shop, ref, amount, back, label = r
    path = "M16 2L2 16M2 5V16H13" if back else "M2 16L16 2M5 2H16V13"
    colour = "#669c93" if back else "#fa4224"
    return (f'<div class="r {"in" if back else ""}"><div class="d">{d}<small>{m}</small></div><div class="s">{shop}</div>'
            + (f'<div class="f">REF# {ref}</div>' if ref else "")
            + f'<div class="a">₹{amount}<svg viewBox="0 0 18 18" fill="none" stroke="{colour}" stroke-width="2"><path d="{path}"/></svg></div>'
            + f'<div class="l">{label}</div></div>')


def html(title, note, rows, count):
    return (f"<style>{CSS}</style><div class=p><div class=h><b>{title}</b><p>Made Up Easy ••1234</p><i>{note}</i></div>"
            f"<h3>All Transactions ({count})</h3>" + "".join(map(row, rows)) + "</div>")


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    pages = {
        "unbilled": (html("Unbilled Transactions", "Transactions made after your current bill generation", UNBILLED, 10),
                     (0, 333, 610)),
        "missing": (html("Unbilled Transactions", "Transactions made after your current bill generation", UNBILLED, 10), (0,)),
        "past": (html("Statement", "11 Dec 2025 - 10 Jan 2026", PAST, 4), (0, 200)),
    }
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for name, (content, stops) in pages.items():
            (OUT / name).mkdir(parents=True)
            page = browser.new_page(viewport={"width": 1500, "height": 900})
            page.set_content(content)
            for i, y in enumerate(stops, 1):
                page.evaluate(f"scrollTo(0, {y})")
                page.screenshot(path=OUT / name / f"{i:03d}.png")
        dash = browser.new_page(viewport={"width": 1500, "height": 900})
        dash.set_content("<body style='margin:0;background:#08080c;color:#fff;font:20px sans-serif'><div style='padding:60px'>"
                         "Total Outstanding<div style='font-size:32px;margin-top:8px'>₹12.35K</div></div>")
        dash.screenshot(path=OUT / "unbilled" / "004.png")
        browser.close()


if __name__ == "__main__":
    main()
