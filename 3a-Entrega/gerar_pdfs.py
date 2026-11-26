"""Gera os PDFs da Entrega 3 a partir dos HTMLs desta pasta.

Uso: python 3a-Entrega/gerar_pdfs.py            (gera os dois PDFs)
     python 3a-Entrega/gerar_pdfs.py --png DIR  (também salva um PNG por slide, para revisão)
"""
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent


def main() -> None:
    png_dir = Path(sys.argv[sys.argv.index("--png") + 1]) if "--png" in sys.argv else None
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": 960, "height": 540})

        page.goto((HERE / "slides.html").as_uri())
        page.pdf(path=str(HERE / "TerceiraEntrega.pdf"), width="960px", height="540px", print_background=True)
        overflow = page.evaluate("""() => [...document.querySelectorAll('.slide')].flatMap((s, i) =>
            [...s.querySelectorAll('pre, .card, .note, .body')]
              .filter(e => e.scrollWidth > e.clientWidth + 6 || (e.tagName !== 'PRE' && e.scrollHeight > e.clientHeight + 3))
              .map(e => `slide ${i + 1}: ${e.tagName.toLowerCase()}.${e.className}`))""")
        for item in overflow:
            print("overflow:", item)
        if png_dir:
            png_dir.mkdir(parents=True, exist_ok=True)
            for i, slide in enumerate(page.query_selector_all(".slide"), start=1):
                slide.screenshot(path=str(png_dir / f"slide{i:02d}.png"))

        page.goto((HERE / "roteiro.html").as_uri())
        page.pdf(path=str(HERE / "Roteiro_Slides_1-22.pdf"), format="A4", print_background=True,
                 margin={"top": "16mm", "bottom": "16mm", "left": "15mm", "right": "15mm"},
                 display_header_footer=True, header_template="<span></span>",
                 footer_template='<div style="font-size:7px;color:#888;width:100%;padding:0 15mm;display:flex;'
                                 'justify-content:space-between;"><span>IF688 · MiniC · Entrega 3 — Roteiro (slides 1–22)</span>'
                                 '<span class="pageNumber"></span></div>')
        browser.close()


if __name__ == "__main__":
    main()
