"""Gera slides-pessoa2.pptx a partir de slides-pessoa2.html."""
from __future__ import annotations

import json
import re
from pathlib import Path

from lxml import etree
from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.enum.shapes import MSO_SHAPE
from pptx.enum.text import MSO_ANCHOR, PP_ALIGN
from pptx.oxml.ns import qn
from pptx.util import Emu, Inches, Pt

HERE = Path(__file__).resolve().parent
HTML = HERE / "slides-pessoa2.html"
OUT = HERE / "slides-pessoa2.pptx"

BG = RGBColor(0x12, 0x14, 0x1A)
PANEL = RGBColor(0x1C, 0x21, 0x2B)
BORDER = RGBColor(0x2E, 0x36, 0x44)
TEXT = RGBColor(0xE8, 0xED, 0xF5)
MUTED = RGBColor(0x8B, 0x95, 0xA8)
DIM = RGBColor(0x6A, 0x73, 0x84)
ACCENT = RGBColor(0xF5, 0xC5, 0x42)
ACCENT_DIM = RGBColor(0x3D, 0x34, 0x20)
OK = RGBColor(0x3D, 0xD6, 0x8C)
ERR = RGBColor(0xFF, 0x6B, 0x7A)
COMMENT = RGBColor(0x7F, 0x8B, 0x9E)
KW = RGBColor(0xC6, 0x78, 0xDD)
FN = RGBColor(0x61, 0xAF, 0xEF)
TY = RGBColor(0xE5, 0xC0, 0x7B)
ST = RGBColor(0x98, 0xC3, 0x79)
CODE = RGBColor(0xAB, 0xB2, 0xBF)

KW_SET = {
    "pub", "fn", "let", "mut", "enum", "struct", "match", "for", "in",
    "const", "return", "if", "else", "as",
}
TY_SET = {
    "IResult", "AdtDecl", "VariantDecl", "Decl", "Program",
    "UncheckedProgram", "UncheckedFunDecl", "String", "Vec", "Type",
}
FN_SET = {
    "preceded", "terminated", "multispace0", "multispace1", "tag", "char",
    "identifier", "adt_decl", "fun_decl", "variant", "verify",
    "separated_list0", "separated_list1", "opt", "delimited", "map", "alt",
    "many0", "all_consuming", "program", "has_unique_names", "type_name",
    "take_while1", "take_while", "recognize", "pair", "contains",
    "to_string", "unwrap_or_default", "push",
}


def strip_html(s: str) -> str:
    s = s.replace("<li>", "• ").replace("</li>", "\n")
    s = re.sub(r"<br\s*/?>", "\n", s)
    s = re.sub(r"</p>", "\n\n", s)
    s = re.sub(r"<[^>]+>", "", s)
    return re.sub(r"\n{3,}", "\n\n", s).strip()


def js_value_to_json(text: str) -> str:
    """Turn a JS object/array literal (single quotes, bare keys) into JSON."""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    out = []
    i = 0
    n = len(text)
    in_str = None
    escape = False
    buf: list[str] = []
    while i < n:
        ch = text[i]
        if in_str is not None:
            if escape:
                buf.append(ch)
                escape = False
            elif ch == "\\":
                buf.append(ch)
                escape = True
            elif ch == in_str:
                raw = "".join(buf).replace("\\'", "'").replace('\\"', '"')
                if "\\" in raw:
                    try:
                        decoded = bytes(raw, "utf-8").decode("unicode_escape")
                    except Exception:
                        decoded = raw
                else:
                    decoded = raw
                out.append(json.dumps(decoded, ensure_ascii=False))
                in_str = None
                buf = []
            else:
                buf.append(ch)
            i += 1
            continue
        if ch in "\"'":
            in_str = ch
            buf = []
            i += 1
            continue
        m = re.match(r"(\w+):", text[i:])
        if m and (i == 0 or text[i - 1] in " \n\r\t{,"):
            out.append('"' + m.group(1) + '":')
            i += m.end()
            continue
        out.append(ch)
        i += 1
    text = "".join(out)
    text = re.sub(r",(\s*[}\]])", r"\1", text)
    return text


def load_data():
    html = HTML.read_text(encoding="utf-8")
    script = html.split("<script>", 1)[1].split("</script>", 1)[0]
    mix = re.search(r'const MIX = "(.*?)";', script, re.S).group(1).encode().decode("unicode_escape")
    shape = re.search(r'const SHAPE = "(.*?)";', script).group(1)
    lixo = re.search(r'const LIXO = "(.*?)";', script, re.S).group(1).encode().decode("unicode_escape")
    vazio = re.search(r'const VAZIO = "(.*?)";', script).group(1)
    dup = re.search(r'const DUP = "(.*?)";', script).group(1)

    sn_raw = script.split("const SNIPPETS = ", 1)[1].split("const MIX", 1)[0].strip()
    if sn_raw.endswith(";"):
        sn_raw = sn_raw[:-1]
    snippets = json.loads(js_value_to_json(sn_raw))

    st_src = script.split("const STEPS = ", 1)[1].lstrip()
    assert st_src.startswith("[")
    depth = 0
    in_str = None
    escape = False
    end = None
    for j, ch in enumerate(st_src):
        if in_str:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == in_str:
                in_str = None
            continue
        if ch in "\"'":
            in_str = ch
            continue
        if ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
            if depth == 0:
                end = j + 1
                break
    st_raw = st_src[:end]
    st_raw = (
        st_raw.replace("MIX", json.dumps(mix))
        .replace("SHAPE", json.dumps(shape))
        .replace("LIXO", json.dumps(lixo))
        .replace("VAZIO", json.dumps(vazio))
        .replace("DUP", json.dumps(dup))
    )
    steps = json.loads(js_value_to_json(st_raw))
    return snippets, steps


def set_bg(slide, rgb):
    fill = slide.background.fill
    fill.solid()
    fill.fore_color.rgb = rgb


def add_rect(slide, l, t, w, h, fill, line=None):
    sh = slide.shapes.add_shape(MSO_SHAPE.RECTANGLE, l, t, w, h)
    sh.fill.solid()
    sh.fill.fore_color.rgb = fill
    if line is None:
        sh.line.fill.background()
    else:
        sh.line.color.rgb = line
        sh.line.width = Emu(6350)
    sh.shadow.inherit = False
    return sh


def _run_font(run, size, color, bold=False, italic=False, name="Consolas"):
    run.font.size = Pt(size)
    run.font.color.rgb = color
    run.font.bold = bold
    run.font.italic = italic
    run.font.name = name
    rPr = run._r.get_or_add_rPr()
    for tag in ("latin", "cs", "ea"):
        el = rPr.find(qn(f"a:{tag}"))
        if el is None:
            el = etree.SubElement(rPr, qn(f"a:{tag}"))
        el.set("typeface", name)


def add_textbox(slide, l, t, w, h):
    return slide.shapes.add_textbox(l, t, w, h)


TOKEN = re.compile(
    r'("(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'|//.*|\b\w+\b|[^\w\s]+|\s+)'
)


def color_for_token(tok: str, minic: bool = False) -> tuple[RGBColor, bool, bool]:
    if tok.startswith("//"):
        return COMMENT, False, True
    if tok.startswith('"') or (tok.startswith("'") and len(tok) >= 2):
        return ST, False, False
    if minic and tok in {"type", "match", "void", "int", "return", "bool", "float", "str"}:
        return KW, False, False
    if minic and tok[:1].isupper() and tok.isalnum():
        return TY, False, False
    if tok in KW_SET:
        return KW, False, False
    if tok in TY_SET:
        return TY, False, False
    if tok in FN_SET:
        return FN, False, False
    if tok.isdigit():
        return RGBColor(0xD1, 0x9A, 0x66), False, False
    return CODE, False, False


def write_code_line(p, text: str, size: float, active: bool, minic: bool = False):
    p.clear()
    pPr = p._p.get_or_add_pPr()
    spc = etree.SubElement(pPr, qn("a:spcAft"))
    spcPts = etree.SubElement(spc, qn("a:spcPts"))
    spcPts.set("val", "0")
    spcB = etree.SubElement(pPr, qn("a:spcBef"))
    spcBpts = etree.SubElement(spcB, qn("a:spcPts"))
    spcBpts.set("val", "0")
    if not text:
        run = p.add_run()
        run.text = " "
        _run_font(run, size, DIM if not active else CODE)
        return
    for tok in TOKEN.findall(text):
        run = p.add_run()
        run.text = tok
        col, bold, italic = color_for_token(tok, minic=minic)
        if not active and not tok.startswith("//"):
            col = DIM
        elif not active:
            col = RGBColor(0x5C, 0x65, 0x75)
        _run_font(run, size, col, bold, italic)


def fill_runs_source(tf, source: str, consumed: str, cursor: str, fail: bool):
    tf.clear()
    p = tf.paragraphs[0]
    p.word_wrap = True
    a = len(consumed or "")
    b = a + len(cursor or "")
    src = source or ""
    chunks = [
        (src[:a], DIM, False),
        (src[a:b], RGBColor(0x1A, 0x14, 0x08), True),
        (src[b:], TEXT, False),
    ]
    first = True
    for text, color, is_cur in chunks:
        if not text:
            continue
        run = p.add_run() if first else p.add_run()
        first = False
        run.text = text.replace("\n", "↵\n")
        _run_font(run, 18, RGBColor(0x2A, 0x0A, 0x10) if (is_cur and fail) else color, is_cur)
        if is_cur:
            rPr = run._r.get_or_add_rPr()
            hl = etree.SubElement(rPr, qn("a:highlight"))
            clr = etree.SubElement(hl, qn("a:srgbClr"))
            clr.set("val", "FF6B7A" if fail else "F5C542")


def add_label(slide, l, t, w, h, text, size=10, color=MUTED, bold=False):
    box = add_textbox(slide, l, t, w, h)
    tf = box.text_frame
    tf.word_wrap = True
    parts = str(text).split("\n")
    for i, part in enumerate(parts):
        p = tf.paragraphs[0] if i == 0 else tf.add_paragraph()
        run = p.add_run()
        run.text = part
        _run_font(run, size, color, bold, name="Calibri")
    return box


def make():
    snippets, steps = load_data()
    prs = Presentation()
    prs.slide_width = Inches(13.333)
    prs.slide_height = Inches(7.5)
    blank = prs.slide_layouts[6]
    n = len(steps)

    for i, s in enumerate(steps):
        slide = prs.slides.add_slide(blank)
        set_bg(slide, BG)

        if s.get("kind") == "cover":
            add_rect(slide, Inches(0), Inches(0), Inches(0.12), Inches(7.5), ACCENT)
            add_label(
                slide, Inches(0.85), Inches(1.55), Inches(11.5), Inches(0.4),
                s.get("kicker", "IF688 · MiniC"), 14, ACCENT, True,
            )
            add_label(
                slide, Inches(0.85), Inches(2.05), Inches(11.5), Inches(2.15),
                s.get("title", ""), 32, TEXT, True,
            )
            members = s.get("members") or []
            slots = [(0.85, 4.6), (7.15, 4.6), (0.85, 5.65), (7.15, 5.65)]
            for name, (x, y) in zip(members, slots):
                add_rect(slide, Inches(x), Inches(y + 0.52), Inches(5.35), Inches(0.015), BORDER)
                add_label(slide, Inches(x), Inches(y), Inches(5.35), Inches(0.48), name, 18, DIM)
            add_label(
                slide, Inches(11.85), Inches(7.05), Inches(1.2), Inches(0.28),
                f"{i + 1}/{n}", 11, MUTED,
            )
            continue

        add_rect(slide, Inches(0), Inches(0), Inches(13.333), Inches(0.62), RGBColor(0x16, 0x19, 0x20))
        add_rect(slide, Inches(0), Inches(7.18), Inches(13.333), Inches(0.32), RGBColor(0x16, 0x19, 0x20))
        add_label(slide, Inches(0.28), Inches(0.12), Inches(9.2), Inches(0.4), s["title"], 18, TEXT, True)
        add_label(
            slide,
            Inches(9.6),
            Inches(0.16),
            Inches(2.2),
            Inches(0.35),
            s.get("section", ""),
            12,
            ACCENT,
            True,
        )
        add_label(
            slide,
            Inches(11.85),
            Inches(0.16),
            Inches(1.2),
            Inches(0.35),
            f"{i + 1}/{n}",
            12,
            MUTED,
        )

        if s.get("kind") == "title":
            add_label(
                slide,
                Inches(0.7),
                Inches(1.4),
                Inches(12),
                Inches(5.2),
                strip_html(s.get("note") or ""),
                22,
                TEXT,
            )
            continue

        if s.get("kind") == "syntax":
            cards = s.get("cards") or []
            slots = [
                (0.28, 0.72),
                (6.82, 0.72),
                (0.28, 3.42),
                (6.82, 3.42),
            ]
            for card, (x, y) in zip(cards, slots):
                add_rect(slide, Inches(x), Inches(y), Inches(6.22), Inches(2.58), PANEL, BORDER)
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 0.08), Inches(5.85), Inches(0.24),
                    str(card.get("n", "")).upper(), 10, ACCENT, True,
                )
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 0.28), Inches(5.85), Inches(0.28),
                    card.get("title", ""), 14, TEXT, True,
                )
                add_rect(slide, Inches(x + 0.18), Inches(y + 0.58), Inches(5.86), Inches(1.42), RGBColor(0x16, 0x19, 0x20))
                code_box = add_textbox(slide, Inches(x + 0.28), Inches(y + 0.62), Inches(5.66), Inches(1.34))
                tf = code_box.text_frame
                tf.word_wrap = False
                lines = str(card.get("code", "")).split("\n")
                size = 10 if len(lines) > 4 else (11 if len(lines) > 3 else 12)
                for li, line in enumerate(lines):
                    p = tf.paragraphs[0] if li == 0 else tf.add_paragraph()
                    write_code_line(p, line, size, True, minic=True)
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 2.04), Inches(5.85), Inches(0.48),
                    card.get("meaning", ""), 11, MUTED,
                )
            rules = s.get("rules") or []
            add_label(
                slide, Inches(0.28), Inches(6.18), Inches(12.8), Inches(0.85),
                "   ·   ".join(rules),
                12,
                MUTED,
            )
            continue

        if s.get("kind") == "contrib":
            cards = s.get("cards") or []
            slots = [
                (0.28, 0.78),
                (6.82, 0.78),
                (0.28, 3.95),
                (6.82, 3.95),
            ]
            for card, (x, y) in zip(cards, slots):
                add_rect(slide, Inches(x), Inches(y), Inches(6.22), Inches(3.02), PANEL, BORDER)
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 0.1), Inches(5.85), Inches(0.28),
                    f"{card.get('n', '')}  CONTRIBUIÇÃO", 10, ACCENT, True,
                )
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 0.38), Inches(5.85), Inches(0.55),
                    card.get("title", ""), 16, TEXT, True,
                )
                add_rect(slide, Inches(x + 0.18), Inches(y + 1.0), Inches(2.85), Inches(0.95), RGBColor(0x3A, 0x18, 0x20))
                add_label(slide, Inches(x + 0.26), Inches(y + 1.04), Inches(2.7), Inches(0.2), "ANTES", 9, RGBColor(0xFF, 0xB4, 0xBC))
                add_label(slide, Inches(x + 0.26), Inches(y + 1.24), Inches(2.7), Inches(0.65), card.get("before", ""), 11, RGBColor(0xFF, 0xB4, 0xBC))
                add_rect(slide, Inches(x + 3.18), Inches(y + 1.0), Inches(2.85), Inches(0.95), RGBColor(0x16, 0x35, 0x28))
                add_label(slide, Inches(x + 3.26), Inches(y + 1.04), Inches(2.7), Inches(0.2), "DEPOIS", 9, RGBColor(0x9A, 0xEC, 0xC0))
                add_label(slide, Inches(x + 3.26), Inches(y + 1.24), Inches(2.7), Inches(0.65), card.get("after", ""), 11, RGBColor(0x9A, 0xEC, 0xC0))
                add_label(
                    slide, Inches(x + 0.18), Inches(y + 2.05), Inches(5.85), Inches(0.85),
                    card.get("meaning", ""), 12, MUTED,
                )
            continue

        fail = s.get("outcome") == "fail"
        add_label(
            slide,
            Inches(11.0),
            Inches(0.16),
            Inches(0.85),
            Inches(0.35),
            "falha" if fail else "sucesso",
            11,
            ERR if fail else OK,
            True,
        )

        add_rect(slide, Inches(0.22), Inches(0.72), Inches(7.55), Inches(6.38), PANEL, BORDER)
        add_label(slide, Inches(0.32), Inches(0.76), Inches(7.3), Inches(0.28), "SNIPPET", 9, MUTED)

        lines = snippets[s["snippet"]]
        active = set(s.get("lines") or [])
        code_box = add_textbox(slide, Inches(0.28), Inches(1.05), Inches(7.42), Inches(5.95))
        tf = code_box.text_frame
        tf.word_wrap = False
        size = 8.5 if len(lines) > 30 else (10 if len(lines) > 18 else 11)
        for li, line in enumerate(lines):
            p = tf.paragraphs[0] if li == 0 else tf.add_paragraph()
            write_code_line(p, line, size, li in active)

        add_rect(slide, Inches(7.92), Inches(0.72), Inches(5.15), Inches(2.15), PANEL, BORDER)
        add_label(slide, Inches(8.02), Inches(0.76), Inches(4.9), Inches(0.26), "FONTE MINIC", 9, MUTED)
        src_box = add_textbox(slide, Inches(8.02), Inches(1.05), Inches(4.95), Inches(1.7))
        src_tf = src_box.text_frame
        src_tf.word_wrap = True
        fill_runs_source(
            src_tf,
            s.get("source") or "",
            s.get("consumed") or "",
            s.get("cursor") or "",
            fail,
        )

        rest = s.get("rest")
        rest_s = '""' if rest == "" else str(rest).replace("\n", "\\n")
        add_rect(slide, Inches(7.92), Inches(3.0), Inches(5.15), Inches(1.05), PANEL, BORDER)
        add_label(slide, Inches(8.02), Inches(3.04), Inches(4.9), Inches(0.22), "REST", 9, MUTED)
        add_label(slide, Inches(8.02), Inches(3.28), Inches(4.95), Inches(0.7), rest_s, 13, ACCENT)

        ast = s.get("ast") or "—"
        add_rect(slide, Inches(7.92), Inches(4.18), Inches(5.15), Inches(1.35), PANEL, BORDER)
        add_label(slide, Inches(8.02), Inches(4.22), Inches(4.9), Inches(0.22), "AST / RESULTADO", 9, MUTED)
        add_label(slide, Inches(8.02), Inches(4.46), Inches(4.95), Inches(1.0), ast, 12, ERR if fail else OK)

        note = s.get("note") or ""
        add_rect(slide, Inches(7.92), Inches(5.66), Inches(5.15), Inches(1.44), PANEL, BORDER)
        add_label(slide, Inches(8.02), Inches(5.7), Inches(4.9), Inches(0.22), "NOTA", 9, MUTED)
        add_label(slide, Inches(8.02), Inches(5.94), Inches(4.95), Inches(1.08), note, 12, TEXT)

    prs.save(OUT)
    print(f"wrote {OUT} ({n} slides)")


if __name__ == "__main__":
    make()
