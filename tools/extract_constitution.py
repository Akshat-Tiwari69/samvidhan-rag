"""One-off converter: the pinned Constitution PDF -> data/constitution.json (canonical clause-level units).

Run: python -P -E tools/extract_constitution.py data/constitution.pdf data/constitution.json
Needs PyMuPDF (already installed here; see data/AUDIT.md for why it replaced pdf-extract).
There are no manual corrections: what the converter cannot resolve is printed in its log and listed in AUDIT.md.
"""

import json
import os
import re
import sys

import fitz  # PyMuPDF

FIRST_PAGE, LAST_PAGE = 32, 381  # sources.json excludes pp. 1-31 (front matter) and 382-402 (appendices)
STAR = ""  # the edition's asterisk glyph for "awaiting commencement" markers
MARK = "\x00"  # marker token: \x00{page}:{key}\x00 in body text


# ---------- stage 1: lines ----------

def read_lines(pdf):
    doc = fitz.open(pdf)
    pages = {}
    for pno in range(FIRST_PAGE, LAST_PAGE + 1):
        rows = []
        for b in doc[pno - 1].get_text("dict")["blocks"]:
            for l in b.get("lines", []):
                spans = [s for s in l["spans"] if s["text"]]
                text = "".join(s["text"] for s in spans)
                if not text.strip():
                    continue
                rows.append({
                    "x": l["bbox"][0], "y": l["bbox"][1], "x1": l["bbox"][2],
                    "spans": [{"t": s["text"], "sz": s["size"], "bold": "Bo" in s["font"] or "Bold" in s["font"],
                               "x": s["bbox"][0]} for s in spans],
                })
        pages[pno] = rows
    return pages


def max_size(row):
    return max(s["sz"] for s in row["spans"])


def plain(row):
    return "".join(s["t"] for s in row["spans"])


# ---------- stage 2: footnotes ----------

FN_START = re.compile(r"^\s*(?:(\d+)(?:\.\s*|\s+)|(" + STAR + r"+|\*+)\s*)(\S.*)$")


def text_size(row):
    """The size of the row's longest span: markers and glyphs are short, the text itself is long."""
    return max(row["spans"], key=lambda s: len(s["t"].strip()))["sz"]


def split_page(rows):
    """Body rows, footnote rows. The footnote area is everything after the first small-print line that sits
    below a blank gap and either starts a note (number or star at the margin) or continues one (hanging indent)."""
    rows = [r for r in rows if not (re.fullmatch(r"\s*\d{1,3}\s*", plain(r)) and r["y"] > 440)]  # page number
    rows = [r for r in rows if r["y"] >= 58]  # a running head on a few pages ("144 THE CONSTITUTION OF INDIA")
    zone_y, prev_y = None, None
    margin = min((r["x"] for r in rows), default=36)  # 36 on most pages, 48 in the Sixth Schedule
    for r in rows:
        r["m"] = margin
    for r in sorted(rows, key=lambda r: r["y"]):  # blocks aren't always in page order
        if prev_y is not None and r["y"] > 180 and r["y"] - prev_y > 14 and text_size(r) <= 8.05:
            if (r["x"] < margin + 4 and FN_START.match(plain(r))) or margin + 6 <= r["x"] <= margin + 11:
                zone_y = r["y"]
                break
        prev_y = r["y"]
    if zone_y is None:
        return rows, []
    foot = sorted((r for r in rows if r["y"] >= zone_y), key=lambda r: (r["y"], r["x"]))
    return [r for r in rows if r["y"] < zone_y], foot


def parse_footnotes(pages_foot, log):
    """{page: {key: text}}; a page whose footnote area starts mid-note continues the previous page's last note."""
    notes = {}
    last = None
    for pno in sorted(pages_foot):
        notes[pno] = {}
        for r in pages_foot[pno]:
            t = re.sub(r"\s+", " ", plain(r)).strip()
            m = FN_START.match(t) if r["x"] < r["m"] + 4 else None
            if m:
                key = (m.group(1) or m.group(2)).replace("*", STAR)
                if key in notes[pno]:
                    # the edition misnumbers a footnote (p. 107 prints "2." twice): the first copy takes the
                    # missing number before it, which the page's markers use; anything else is logged
                    prev_key = str(int(key) - 1) if key.isdigit() else None
                    if prev_key and prev_key not in notes[pno]:
                        notes[pno][prev_key] = notes[pno].pop(key)
                        if last == (pno, key):
                            last = (pno, prev_key)
                        log.append(f"p{pno}: footnote {key} printed twice; the first read as {prev_key}")
                    else:
                        log.append(f"p{pno}: footnote {key} printed twice; the second replaces the first")
                notes[pno][key] = m.group(3)
                last = (pno, key)
            elif last:
                # a quoted provision inside a note keeps its paragraphs, like the body text does
                para = r["x"] >= r["m"] + 24 and re.match(r'^["\u201c]?(\(|Provided|Explanation)', t)
                prev = notes[last[0]][last[1]]
                notes[last[0]][last[1]] += ("\n" if para else "" if prev.endswith("-") else " ") + t
    return notes


# ---------- stage 3: body lines -> paragraphs ----------

MARK_RE = re.compile(MARK + r"(\d+):([^\x00]+)" + MARK)
SMALL_MARK = re.compile(r"\s*(\d+|[" + STAR + r"*]+)\s*")
ART_HEAD = re.compile(r"^(\d+ ?[A-Z]*(?:-[A-Z]+)?)\.\s*(.*)$", re.S)  # the edition prints "243 ZI."
CLAUSE = re.compile(r"^\((\d+[A-Z]*)\)\s*(.*)$", re.S)
SUBITEM = re.compile(r"^\(([a-z]{1,4})\)\s*(.*)$", re.S)
STUB = re.compile(r"^\[\d+[A-Z]*\.\s+[A-Z][^\u2014]{0,120}\u2014")
ENDS_SENTENCE = re.compile(r"([.;:—\]*]|\bor|\band)\s*$")  # "*": an omitted clause
SCHEDULES = ["FIRST", "SECOND", "THIRD", "FOURTH", "FIFTH", "SIXTH", "SEVENTH", "EIGHTH", "NINTH", "TENTH",
             "ELEVENTH", "TWELFTH"]


def is_marker_span(s, body_sz):
    return s["sz"] < body_sz * 0.8 and SMALL_MARK.fullmatch(s["t"]) is not None


def line_text(row, pno):
    """Text with footnote markers as tokens."""
    body_sz = max_size(row)  # small caps make the longest span smaller than the text
    out = []
    for s in row["spans"]:
        if is_marker_span(s, body_sz):
            out.append(f"{MARK}{pno}:{s['t'].strip().replace('*', STAR)}{MARK}")
        else:
            out.append(s["t"])
    t = "".join(out).replace("\u2013\u2013", "\u2014")
    t = re.sub(r"(?<![\w*])(\*+)(?=\[)", lambda m: f"{MARK}{pno}:{STAR * len(m.group(1))}{MARK}", t)
    # a body-size star before a provision number is a marker too ("*7. Bar of jurisdiction", Sch. X)
    t = re.sub(r"^(\s*)(\*+)(?=\d+[A-Z]*\.\s)", lambda m: f"{m.group(1)}{MARK}{pno}:{STAR * len(m.group(2))}{MARK}", t)
    return re.sub(r"[ \t\u00a0]+", " ", t)


def clean(t):
    """Text without markers, amendment brackets that open at a marker, or leading brackets."""
    return MARK_RE.sub("", t).replace(STAR, "")


def lead(t):
    return clean(t).lstrip("[ *")


def starts_bold_number(row):
    body_sz = max_size(row)  # small caps make the longest span smaller than the text
    for s in row["spans"]:
        if is_marker_span(s, body_sz) or not s["t"].strip(" [*"):
            continue
        return s["bold"] and s["t"].lstrip(" [*")[:1].isdigit()
    return False


def title_case(s):
    small = {"and", "of", "the", "in", "to", "for", "on", "with", "or", "its", "by", "a", "an", "at", "within",
             "between", "under", "as"}
    words = s.lower().split()
    return " ".join(w if (i and w in small) else w[:1].upper() + w[1:] for i, w in enumerate(words))


def body_lines(body):
    """Body rows of the Articles (pp. 32 to the First Schedule) as dicts with text and kind."""
    out = []
    for pno in sorted(body):
        rows = []  # a justified line can come as two PDF lines at one height: merge them, in reading order
        for r in body[pno]:
            g = next((g for g in rows if abs(g["y"] - r["y"]) <= 2.5), None)
            if g is None:
                rows.append(dict(r, spans=list(r["spans"])))
            else:
                g["spans"] = sorted(g["spans"] + [dict(r["spans"][0], t=" ", x=r["x"] - 0.1)] + r["spans"],
                                    key=lambda s: s["x"])
                g["x"], g["x1"] = min(g["x"], r["x"]), max(g["x1"], r["x1"])
        for r in sorted(rows, key=lambda r: r["y"]):  # block order can put a line before its heading
            t = line_text(r, pno)
            out.append({"p": pno, "x": r["x"], "y": r["y"], "x1": r["x1"], "t": t, "lead": lead(t).strip(),
                        "bold_num": starts_bold_number(r)})
    return out


def classify(lines):
    """Tag each line: part, part_title, heading (ignored), stars (ignored), art, cl, sub, prov, expl, cont."""
    prev_text = ""
    after_part = False
    for i, ln in enumerate(lines):
        t, x = ln["lead"], ln["x"]
        centred = (x > 95 or re.match(r"^CHAPTER [IVXL]+\b", t)) and not re.match(r"^\(", t)
        ended = bool(ENDS_SENTENCE.search(clean(prev_text))) or not prev_text
        if re.fullmatch(r"PART [IVXLC]+[A-Z]*\.?", t.rstrip(" ]")):
            ln["k"] = "part"
            after_part = True
        elif after_part and t.isupper() and not t.startswith("CHAPTER") and not ART_HEAD.match(t):
            ln["k"] = "part_title"  # may wrap onto a second line
        elif re.fullmatch(r"[*\s\]]+", t) or not t:
            ln["k"] = "stars"
        elif any(re.fullmatch(r"(THE )?%s SCHEDULE" % n, t.rstrip(" ]")) for n in SCHEDULES):
            ln["k"] = "schedule"
        elif centred:
            ln["k"] = "heading"
        elif x < 66 and ART_HEAD.match(t) and (ln["bold_num"] or STUB.match(ln["t"].strip())):
            ln["k"] = "art"
        elif ended and x >= 54 and x < 66 and CLAUSE.match(t):
            ln["k"] = "cl"
        elif ended and x >= 66 and (SUBITEM.match(t) or re.match(r"^\([ivxl]+\)", t)):
            ln["k"] = "sub"
        elif ended and t.startswith("Provided"):
            ln["k"] = "prov" if x < 66 else "sub"
        elif ended and t.startswith("Explanation"):
            ln["k"] = "expl" if x < 66 else "sub"
        else:
            ln["k"] = "cont"
        if ln["k"] not in ("part", "part_title"):
            after_part = False
        if ln["k"] not in ("heading", "stars", "part", "part_title"):
            prev_text = t
    return lines


def paragraphs(lines):
    """Join lines into paragraphs; a big vertical gap inside a paragraph keeps a line break (the Preamble)."""
    paras = []
    for ln in lines:
        if ln["k"] == "cont" and paras and paras[-1]["k"] not in ("part", "heading", "stars", "schedule"):
            last = paras[-1]
            gap = ln["y"] - last["last_y"] if ln["p"] == last["last_p"] else 0
            last["t"] += ("\n" if gap > 17 else "" if last["t"].endswith("-") else " ") + ln["t"]
            last["last_y"], last["last_p"], last["p1"] = ln["y"], ln["p"], ln["p"]
        else:
            paras.append({"k": ln["k"] if ln["k"] != "cont" else "orphan", "t": ln["t"], "p0": ln["p"], "p1": ln["p"],
                          "last_y": ln["y"], "last_p": ln["p"], "x": ln["x"]})
    for para in paras:
        para["t"] = re.sub(r" *\n *", "\n", re.sub(r"[ \t]+", " ", para["t"])).strip()
    return paras


# ---------- stage 4: paragraphs -> units, with notes from bracket coverage ----------

LAW, SRC = "Constitution of India", "coi"
MAX_UNIT_CHARS = 6000  # src/source.rs
MAX_HEADER_CHARS = 179  # src/source.rs: label + title
SPLIT = {"coi/art19/cl1"}  # reviewed: sub-clauses here become their own units (see AUDIT.md)
ACTION = re.compile(r"^(Ins\.|Subs\.|Added|Omitted|Renumbered|Re-numbered|Inserted|Substituted|Re-lettered)", re.I)
ACT_RE = re.compile(r"the ((?:Constitution \([^)]*\) Act|[A-Z][\w,'()\- ]*? (?:Act|Order)),? \d{4}(?: \(\d+ of \d{4}\))?)")


def expand_footnotes(fns):
    """'s. 2, ibid.' -> 'the <last Act named>, s. 2,'; 's.2' -> 's. 2'; one pass in page/footnote order."""
    out, last_act = {}, None
    for p in sorted(fns):
        for k, t in fns[p].items():
            t = re.sub(r"\bs\.(?=\d)", "s. ", t)
            if last_act:
                # "by s. 29 and Sch., ibid., for", "by s. 3, ibid, for", "by ss. 2 and 3, ibid."
                t = re.sub(r"\bby ((?:s|ss)\.[^\"“]*?)\s*,?\s*ibid\b\.?,?", lambda m: f"by the {last_act}, {m.group(1)},", t)
            t = re.sub(r",\s+\((w\.e\.f|date|with)", r" (\1", t)
            t = re.sub(r"[ \t]+", " ", t).strip()
            acts = ACT_RE.findall(t)
            if acts:
                last_act = acts[-1]
            out[(p, k)] = t
    return out


def note_kind(t):
    if re.search(r"to be notified|shall stand", t, re.I):
        return "pending"
    if re.search(r"\b(ins|subs|omitted|added|renumbered|re-numbered|re-lettered|inserted|substituted)\b", t, re.I):
        return "amendment"
    return "other"


SCH_ROMAN = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"]
SCH_PARAS = {2, 5, 6, 10}  # Schedules of numbered paragraphs, cited "para."
SCH1_PAGES, SCH1_CUT = range(284, 294), 100  # pinned edition: the First Schedule's names sit left of x=100
SCH_SUBTITLE = {
    3: "Forms of Oaths or Affirmations",
    4: "Allocation of seats in the Council of States",
    5: "Provisions as to the Administration and Control of Scheduled Areas and Scheduled Tribes",
    6: "Provisions as to the Administration of Tribal Areas in the States of Assam, Meghalaya, Tripura and Mizoram",
    8: "Languages",
    10: "Provisions as to disqualification on ground of defection",
}
REFS = re.compile(r"^[\[(]Articles? .*[\])]$")
ENTRY = re.compile(r"^(\d+)([A-Z]*)\.(?=[\]\s]|$)")
NUM_RAW = re.compile(r"^(?:" + MARK + r"[^\x00]*" + MARK + r"|[\[\s*" + STAR + r"])*\d+[A-Z]*\.(?:\s*\])*\s*")
STARS_ROW = re.compile(r"[\[\s]*(?:\d+[A-Z]*\.?\]*)?[*\s\[\]]*\*[*\s\[\]]*")  # "87* * * *": an omitted entry


def schedule_lines(body, start):
    """Body rows from the First Schedule on, as visual lines: rows at one height merged left to right (justified
    table text comes out word by word). In the First Schedule the name and territory columns stay apart."""
    out = []
    for pno in sorted(p for p in body if p >= start[0]):
        cut = SCH1_CUT if pno in SCH1_PAGES else None

        def side(r):
            return int(cut is not None and r["x"] >= cut)

        groups = []
        for r in sorted((r for r in body[pno] if (pno, r["y"]) >= start), key=lambda r: (side(r), r["y"], r["x"])):
            g = groups[-1] if groups else None
            if g and g["side"] == side(r) and abs(r["y"] - g["y"]) <= 2.5:
                g["rows"].append(r)
            else:
                groups.append({"side": side(r), "y": r["y"], "rows": [r]})
        for g in groups:
            rs = sorted(g["rows"], key=lambda r: r["x"])
            t = re.sub(r"[ \t]+", " ", " ".join(line_text(r, pno) for r in rs)).strip()
            if clean(t).strip() in ("Name", "Territories", "Extent", "TABLE"):  # column headers
                continue
            # a name cell starts a little below its territory cell's first line: read names first
            y = g["y"] - (3 if cut and g["side"] == 0 else 0)
            out.append({"p": pno, "y": y, "x": rs[0]["x"], "side": g["side"], "t": t})
    return sorted(out, key=lambda l: (l["p"], l["y"], l["side"]))


def join_line(buf, t):
    if not buf:
        return t
    if (ENDS_SENTENCE.search(clean(buf).rstrip()) or re.search(r"\b(PART|Part) [IVX]+A?\s*$", clean(buf))) and re.match(
            r"^(\(|Provided|Explanation|\d+[A-Z]*\.\s|PART\b|Part\b)", lead(t).strip()):
        return buf + "\n" + t
    return buf + ("" if buf.endswith("-") else " ") + t


class Builder:
    def __init__(self, fns, log, split):
        self.fns, self.log, self.split, self.split_x = fns, log, split, {}
        self.units = {}
        self.pieces = []  # (owner addr or None, raw text, is_label, p0, p1, heading text or None)
        self.part = None
        self.art = self.container = self.clause = None
        self.counts = {}

    def unit(self, addr, parent, label, title, kind):
        self.units[addr] = {"addr": addr, "parent": parent, "law": LAW, "label": label, "title": title,
                            "part": self.part, "kind": kind, "text": "", "notes": [], "pages": None, "source": SRC}
        return addr

    def piece(self, owner, raw, para, label=False, heading=None):
        self.pieces.append((owner, raw, label, para["p0"], para["p1"], heading))

    def child(self, parent, kind, para):
        n = self.counts[(parent, kind)] = self.counts.get((parent, kind), 0) + 1
        short = {"proviso": "proviso", "explanation": "expl"}[kind]
        u = self.units[parent]
        addr = self.unit(f"{parent}/{short}{n}", parent, f"{u['label']}, {kind}", u["title"], kind)
        self.piece(addr, para["t"], para)
        return addr

    def feed(self, paras):
        part_no = None
        for para in paras:
            k, t = para["k"], para["t"]
            if k == "schedule":
                break
            if k == "part":
                self.part_no = "Part " + clean(t).strip(" []").split()[1].rstrip(".")
                self.part_words = ""
                self.part = self.part_no
                self.piece(None, t, para, heading=self.part)
            elif k == "part_title":
                self.part_words += " " + re.sub(r"[\[\]*]", "", clean(t))
                self.part = f"{self.part_no} \u2014 {title_case(self.part_words.strip())}"
                self.piece(None, t, para, heading=f"The heading of {self.part_no}")
            elif k == "heading" and clean(t).strip() == "solemnly affirm" and self.container:
                # printed under "swear in the name of God" as the alternative wording (as in the Third Schedule)
                for i in range(len(self.pieces) - 1, -1, -1):
                    o, r, *rest = self.pieces[i]
                    if o == self.container and "name of God" in r:
                        j = r.rfind("name of God") + len("name of God")
                        self.pieces[i] = (o, r[:j] + "/solemnly affirm" + r[j:], *rest)
                        break
            elif k in ("heading", "stars"):
                h = clean(t).strip(" []")
                m = re.match(r"CHAPTER ([IVXLC]+[A-Z]*)\.?\s*(?:—\s*(.+))?$", h)
                name = m and f"Chapter {m.group(1)}" + (f" ({title_case(m.group(2))})" if m.group(2) else "")
                plain_h = re.sub(r"[\[\]*]", "", h).strip()
                self.piece(None, t, para, heading=name or (k == "heading" and plain_h and f'The heading "{title_case(plain_h)}"') or None)
                if k == "stars" and MARK_RE.search(t):
                    self.log.append(f"p{para['p0']}: note on an omission row ({clean(t)!r}) attached to the next unit")
                if h.upper() == "PREAMBLE":
                    self.art = self.container = self.unit("coi/preamble", None, "Preamble", "Preamble", "operative")
                    self.units[self.art]["part"] = None
            elif k == "art":
                self.start_article(para)
            elif k == "cl" and self.art:
                self.start_clause(para)
            elif k == "sub" and self.container:
                base = self.clause or self.art
                m = re.match(r"^\((\d+[A-Z]*|[a-z]{1,4})\)\s*", lead(t))
                first_x = self.split_x.setdefault(base, para["x"]) if base in self.split and m else None
                if first_x is not None and abs(para["x"] - first_x) < 3:
                    item = m.group(1)
                    bu = self.units[base]
                    addr = self.unit(f"{base}/{'cl' + item if item[0].isdigit() else item}", base,
                                     f"{bu['label']}({item})", bu["title"], "operative")
                    self.container = addr
                    self.split_label(addr, para, re.escape(f"({item})") + r"\s*")
                else:
                    self.piece(self.container, "\n" + t, para)
            elif k == "prov" and self.container:
                self.container = self.child(self.clause or self.art, "proviso", para)
            elif k == "expl" and self.container:
                self.container = self.child(self.clause or self.art, "explanation", para)
            elif self.container:  # orphan continuation after a heading or omission row
                self.piece(self.container, "\n" + t, para)
            else:
                self.log.append(f"p{para['p0']}: text outside any unit dropped: {clean(t)[:60]!r}")

    def split_label(self, owner, para, label_re):
        raw = para["t"]
        m = re.search(r"^(?:" + MARK + r"[^\x00]*" + MARK + r"|\[|\s)*" + label_re, raw)
        if not m:
            self.log.append(f"p{para['p0']}: label not found in {clean(raw)[:40]!r}")
            self.piece(owner, raw, para)
            return
        self.piece(owner, raw[:m.end()], para, label=True)
        self.piece(owner, raw[m.end():], para)

    def start_article(self, para):
        raw = para["t"]
        num = ART_HEAD.match(lead(raw)).group(1).replace(" ", "")
        self.art = self.container = self.unit(f"coi/art{num}", None, f"Art. {num}", "", "operative")
        self.art_start = len(self.pieces)
        self.clause = None
        dash = raw.find("\u2014")
        head, body = (raw, "") if dash < 0 else (raw[:dash + 1], raw[dash + 1:])
        title = re.sub(r"^\s*\d+ ?[A-Z]*(?:-[A-Z]+)?\.\s*", "", lead(head)).rstrip("\u2014").strip()
        omitted = re.match(r"^\[(.+?)\]\.?$", title) if clean(body).strip().startswith("Omitted") else None
        if omitted:
            title = omitted.group(1)
        title = title[:-1] if title.endswith(".") and not title.endswith("etc.") else title
        self.units[self.art]["title"] = re.sub(r"[\[\]]", "", title).strip()
        self.piece(self.art, head, para, label=True)
        if omitted:
            rest = clean(body).strip()
            om = re.match(r"^Omitted\s*(.*?)\]?$", rest, re.S)
            self.units[self.art]["omitted_note"] = f"Article {num} omitted {om.group(1)}".strip() if om else None
            self.piece(self.art, f"[{omitted.group(1)}]\u2014Omitted.", para, label=False)
            self.piece(None, body, para)  # the "by the ... Act" tail becomes a note, not text
            return
        if STUB.match(raw.strip()):  # the stub's own brackets aren't amendment brackets
            body = re.sub(r"\]\.?\s*$", ".", body)
        if CLAUSE.match(lead(body).strip()):
            self.units[self.art]["kind"] = "heading"
            self.start_clause(dict(para, t=body))
        else:
            self.piece(self.art, body, para)

    def start_clause(self, para):
        n = CLAUSE.match(lead(para["t"]).strip()).group(1)
        au = self.units[self.art]
        if au["kind"] == "operative" and not any(o == self.art and not lab and clean(r).strip()
                                                  for o, r, lab, *_ in self.pieces[self.art_start:]):
            au["kind"] = "heading"
        self.clause = self.container = self.unit(f"{self.art}/cl{n}", self.art, f"{au['label']}({n})", au["title"],
                                                 "operative")
        self.split_label(self.clause, para, rf"\({n}\)\s*")

    # ----- Schedules -----

    def feed_schedules(self, lines):
        self.sch, self.entry, self.state, self.last = 0, None, None, None
        for ln in lines:
            raw, para = ln["t"], {"p0": ln["p"], "p1": ln["p"]}
            c = re.sub(r"\s+", " ", clean(raw)).strip()
            t = c.lstrip("[ *").rstrip(" ]").strip()
            name = SCHEDULES[self.sch - 1].title() if self.sch else ""
            if re.fullmatch(r"(?:THE )?(?:%s) SCHEDULE" % "|".join(SCHEDULES), t):
                self.start_schedule(SCHEDULES.index(t.split()[-2]) + 1, raw, para)
            elif REFS.match(c) and self.state in ("head", "body"):
                if self.state == "body":
                    self.log.append(f"p{ln['p']}: the {SCHEDULES[self.sch].title()} Schedule heading is not in the "
                                    f"text layer; it starts at its article references")
                    self.start_schedule(self.sch + 1, "", para)
                    name = SCHEDULES[self.sch - 1].title()
                self.units[f"coi/sch{self.sch}"]["title"] += f" ({re.sub(r'^[\[(]|[\])]$', '', c)})"
                self.piece(None, raw, para, heading=f"The {name} Schedule")
                self.state = "pre"
            elif self.state in ("head", "pre") and self.sch in SCH_SUBTITLE and re.findall(r"[a-z]+", c.lower()) \
                    and set(re.findall(r"[a-z]+", c.lower())) <= set(re.findall(r"[a-z]+", SCH_SUBTITLE[self.sch].lower())):
                self.piece(None, raw, para, heading=f"The title of the {name} Schedule")
            elif re.fullmatch(r"List ([IVX]+)\s*[—-]+\s*(.+)", t) or re.fullmatch(r"([IVX]+)\. THE (STATES|UNION TERRITORIES)", t):
                self.flush()
                m = re.fullmatch(r"List ([IVX]+)\s*[—-]+\s*(.+)", t)
                if m:
                    seg, lab, title = f"list{SCH_ROMAN.index(m.group(1)) + 1}", f"List {m.group(1)}", m.group(2)
                else:
                    states = t.endswith("STATES")
                    seg, lab, title = ("states", "States", "The States") if states else \
                        ("uts", "Union territories", "The Union Territories")
                sch = f"coi/sch{self.sch}"
                self.cont = self.unit(f"{sch}/{seg}", sch, f"{self.units[sch]['label']}, {lab}", title, "heading")
                self.piece(None, raw, para, heading=f"The heading of {self.units[self.cont]['label']}")
                self.prev, self.state, self.last = (0, ""), "body", None
            elif self.sch in (2, 5) and re.fullmatch(r"PART ([A-Z])", t):
                self.flush()
                self.part_letter, self.part_words, self.state = t.split()[1], "", "part"
                self.piece(None, raw, para, heading=f"Part {self.part_letter} of the {name} Schedule")
            elif self.state == "part" and t.isupper():
                self.part_words += " " + re.sub(r"[\[\]*]", "", c)
                self.part = f"{name} Schedule, Part {self.part_letter} — {title_case(self.part_words.strip())}"
                self.piece(None, raw, para, heading=f"The heading of Part {self.part_letter} of the {name} Schedule")
            elif self.sch == 4 and t.startswith("Total"):
                self.flush()
                addr = self.unit("coi/sch4/total", "coi/sch4", "Sch. IV, total", self.units["coi/sch4"]["title"],
                                 "table_row")
                self.entry = {"addr": addr, "left": raw, "right": "", "p0": ln["p"], "p1": ln["p"], "intro": True}
            elif STARS_ROW.fullmatch(c):
                self.flush()
                self.piece(None, raw, para)
                if MARK_RE.search(raw):
                    self.log.append(f"p{ln['p']}: note on an omission row ({c!r}) attached to the next unit")
            elif self.sch == 3 and self.form_line(t, raw, ln, para):
                pass
            elif ENTRY.match(t) and ln["side"] == 0 and ln["x"] <= 80 and self.next_number(ENTRY.match(t)):
                self.flush()
                m = ENTRY.match(t)
                num = m.group(1) + m.group(2)
                parent = self.cont or f"coi/sch{self.sch}"
                para_sch = self.sch in SCH_PARAS
                addr = f"{parent}/{'para' if para_sch else 'e'}{num}"
                if addr in self.units:
                    self.log.append(f"p{ln['p']}: duplicate {addr}; kept as {addr}-2")
                    addr += "-2"
                self.unit(addr, parent, f"{self.units[parent]['label']}, {'para.' if para_sch else 'entry'} {num}",
                          "", "table_row")
                self.entry = {"addr": addr, "left": raw, "right": "", "p0": ln["p"], "p1": ln["p"]}
                self.state = "body"
            elif self.entry:
                side = "right" if ln["side"] else "left"
                if ln["p"] != self.entry["p1"]:  # where each page starts, for split paragraphs
                    self.entry.setdefault("breaks", []).append((len(self.entry[side]), ln["p"]))
                self.entry[side] = join_line(self.entry[side], raw)
                self.entry["p1"] = ln["p"]
            elif self.last and self.state == "body":  # the entry goes on after an omission row
                self.entry = {"addr": self.last, "left": "\n" + raw, "right": "", "p0": ln["p"], "p1": ln["p"],
                              "intro": True}
            elif self.state in ("head", "pre"):  # words before the first entry (the Fourth Schedule's)
                sch = f"coi/sch{self.sch}"
                addr = self.unit(f"{sch}/intro", sch, f"{self.units[sch]['label']}, opening words",
                                 self.units[sch]["title"], "operative")
                self.entry = {"addr": addr, "left": raw, "right": "", "p0": ln["p"], "p1": ln["p"], "intro": True}
                self.state = "body"
            else:
                self.log.append(f"p{ln['p']}: schedule text outside any unit dropped: {c[:60]!r}")
        self.flush()

    def start_schedule(self, n, raw, para):
        self.flush()
        self.sch, self.cont, self.prev, self.form, self.state, self.last = n, None, (0, ""), None, "head", None
        name = SCHEDULES[n - 1].title()
        self.part = f"{name} Schedule"
        title = self.part + (f" — {SCH_SUBTITLE[n]}" if n in SCH_SUBTITLE else "")
        self.unit(f"coi/sch{n}", None, f"Sch. {SCH_ROMAN[n - 1]}", title, "heading")
        if raw:
            self.piece(None, raw, para, heading=f"The {name} Schedule")

    def next_number(self, m):
        """Entry numbers rise in small steps: a line opening with "1950." mid-entry is text, not an entry."""
        n, suf = int(m.group(1)), m.group(2)
        pn, psuf = self.prev
        if pn < n <= pn + 12 or (n == pn and suf > psuf):
            self.prev = (n, suf)
            return True
        return False

    def form_line(self, t, raw, ln, para):
        """Third Schedule: a roman numeral (and a letter) heads each Form; its first sentence is the title."""
        if re.fullmatch(r"[IVX]+", t) or (re.fullmatch(r"[A-D]", t) and self.form):
            self.flush()
            if re.fullmatch(r"[IVX]+", t):
                self.form = [t, "", ""]
            else:
                self.form[1] = t
            self.form[2] += raw + " "
            self.state = "body"
            return True
        if t == "solemnly affirm" and self.entry:  # printed under "swear in the name of God" as the alternative
            e = self.entry
            i = e["left"].rfind("name of God")
            if i >= 0:
                e["left"] = e["left"][:i + 11] + "/solemnly affirm" + e["left"][i + 11:]
            return True
        if self.form and not self.form[2].endswith("\x01"):  # the Form's title line(s), up to ":—"
            roman, letter, head = self.form
            addr = f"coi/sch3/form{SCH_ROMAN.index(roman) + 1}{letter}"
            if addr not in self.units:
                self.unit(addr, "coi/sch3", f"Sch. III, Form {roman}" + (f"-{letter}" if letter else ""), "",
                          "table_row")
                self.entry = {"addr": addr, "left": "", "right": "", "p0": ln["p"], "p1": ln["p"],
                              "form": head, "title": ""}
            e = self.entry
            e["form"] += raw + " "
            e["title"] = join_line(e["title"], c := clean(raw).strip())
            if "—" in c:
                self.form[2] += "\x01"
            return True
        return False

    def flush(self):
        e, self.entry = self.entry, None
        if not e:
            return
        self.last = e["addr"]
        addr, u = e["addr"], self.units[e["addr"]]
        para = {"p0": e["p0"], "p1": e["p1"]}
        raw = e["left"] + (" " + e["right"] if e["right"] else "")
        if e.get("intro"):
            self.piece(addr, raw, para)
            return
        if "form" in e:
            u["title"] = re.sub(r"[:—\s]+$", "", re.sub(r"\s+", " ", e["title"]))
            self.piece(addr, e["form"], {"p0": e["p0"], "p1": e["p0"]}, label=True)
            self.piece(addr, raw, para)
            return
        m = NUM_RAW.match(raw)
        if not m:
            raise SystemExit(f"no number: {e['addr']} {raw[:80]!r}")
        head, body = raw[:m.end()], raw[m.end():]
        title = ""
        if self.sch == 1:  # "Andhra Pradesh" | "The territories specified in ..."
            k = re.search(r"(?:" + MARK + r"[^\x00]*" + MARK + r"|\[)*The territor", body)
            if k:
                title, head, body = body[:k.start()], head + body[:k.start()], body[k.start():]
        elif self.sch == 4:  # "Andhra Pradesh ......... 11"
            k = re.search(r"\s*[.…]{4,}\s*", body)
            if k:
                title, head, body = body[:k.start()], head + body[:k.end()], body[k.end():]
        elif self.sch in SCH_PARAS:  # "Interpretation.—In this Schedule ..."
            k = re.match(r"((?:" + MARK + r"[^\x00]*" + MARK + r"|[^\x00.—\n]){1,200})\.—", body)
            if k:
                title, head, body = k.group(1), head + body[:k.end()], body[k.end():]
        title = re.sub(r"\s+", " ", re.sub(r"[\[\]*]", "", clean(title))).strip()
        parent = self.units[u["parent"]]
        u["title"] = title or (self.part.split(" — ", 1)[1] if " — " in self.part else "") or \
            (parent["title"] if parent["kind"] == "heading" and u["parent"].count("/") > 1 else "") or \
            self.units[f"coi/sch{self.sch}"]["title"]
        room = MAX_HEADER_CHARS - len(u["label"])  # a long Part heading is cut at a word to fit the index header
        if len(u["title"]) > room:
            u["title"] = u["title"][:room - 1].rsplit(" ", 1)[0] + "…"
        self.piece(addr, head, {"p0": e["p0"], "p1": e["p0"]}, label=True)
        if addr not in self.split:
            self.piece(addr, body, para)
            return
        u["kind"] = "heading"
        segs = re.split(r"\n(?=(?:" + MARK + r"[^\x00]*" + MARK + r"|\[)*\(\d+[A-Z]*\))", body)
        def page_at(off):
            return max([p for o, p in e.get("breaks", []) if o <= off], default=e["p0"])

        pos = m.end()
        for seg in segs:
            para = {"p0": page_at(pos), "p1": page_at(pos + len(seg) - 1)}
            pos += len(seg) + 1
            k = re.match(r"^(?:" + MARK + r"[^\x00]*" + MARK + r"|[\[\s])*\((\d+[A-Z]*)\)\s*", seg)
            if not k:
                self.log.append(f"{addr}: text before the first sub-paragraph kept with it")
                k = re.match(r"", seg)
            n = k.group(1) if k.groups() and k.group(1) else "0"
            sub = self.unit(f"{addr}/sp{n}", addr, f"{u['label']}({n})", u["title"], "table_row")
            self.piece(sub, seg[:k.end()], para, label=True)
            self.piece(sub, seg[k.end():], para)

    # ----- finishing: text, brackets, notes, pages -----

    def finish(self):
        spans, pos = [], 0  # global text and piece spans
        for i, (owner, raw, *_) in enumerate(self.pieces):
            spans.append((pos, pos + len(raw), i))
            pos += len(raw)
        g = "".join(p[1] for p in self.pieces)
        owner_at = [None] * len(g)
        piece_at = [0] * len(g)
        for s, e, i in spans:
            for j in range(s, e):
                owner_at[j], piece_at[j] = self.pieces[i][0], i
        deleted = bytearray(len(g))
        brackets = []  # (marker key, marker start, bracket open, bracket close or None)
        stack = []
        for m in re.finditer(MARK + r"(\d+):([^\x00]+)" + MARK + r"|\[|\]", g):
            tok = m.group(0)
            if tok.startswith(MARK):
                key = (int(m.group(1)), m.group(2))
                if g[m.end():m.end() + 1] == "[":
                    stack.append((key, m.start(), m.end()))
                else:
                    brackets.append((key, m.start(), None, None))
            elif tok == "[":
                if stack and stack[-1][0] is not None and stack[-1][2] == m.start():  # the marker's own bracket
                    deleted[m.start()] = 1
                    continue
                stack.append((None, m.start(), m.start()))
            else:
                if not stack:
                    self.log.append(f"unmatched ] near {clean(g[max(0, m.start() - 40):m.start()])!r}")
                    continue
                key, ms, bs = stack.pop()
                if key is not None:
                    deleted[m.start()] = 1
                    brackets.append((key, ms, bs, m.start()))
        unclosed = [(key, ms, bs) for key, ms, bs in stack if key is not None]

        chars = [("" if deleted[j] else ch) for j, ch in enumerate(g)]

        def text(a, b):
            return "".join(chars[a:b])

        own, subtree = {}, {}  # spans a unit owns; spans it or a descendant owns
        for s, e, i in spans:
            o = self.pieces[i][0]
            if o:
                own.setdefault(o, []).append((s, e, i))
                a = o
                while a:
                    subtree.setdefault(a, []).append((s, e, i))
                    a = a.rsplit("/", 1)[0] if "/" in a else None

        # the edition sometimes never closes a bracket: it then runs to the end of its Article
        for key, ms, bs in unclosed:
            owner = next((self.pieces[i][0] for i in range(piece_at[bs], len(self.pieces)) if self.pieces[i][0]), None)
            if owner:
                top = owner if owner.startswith("coi/sch") else "/".join(owner.split("/")[:2])
                brackets.append((key, ms, bs, max(e for s, e, i in subtree[top])))
                self.log.append(f"p{key[0]}: bracket {key[1]} never closes; closed at the end of {top}")

        # unit text and pages
        for addr, u in self.units.items():
            body = "".join(text(s, e) for s, e, i in own.get(addr, []) if not self.pieces[i][2])
            u["text"] = re.sub(r" *\n+ *", "\n", re.sub(r"[ \t]+", " ", clean(body))).strip()
            mine = subtree if u["kind"] == "heading" else own  # a heading spans its children; others their own text
            ps = [p for s, e, i in mine.get(addr, []) for p in self.pieces[i][3:5]]
            u["pages"] = [min(ps), max(ps)] if ps else [0, 0]
            if not u["text"] and u["kind"] != "heading":
                u["text"] = "* * *"
            om = u.pop("omitted_note", None)
            if om:
                u["notes"].append({"kind": "amendment", "text": om})

        def letters(s):
            return re.sub(r"\W", "", clean(s))

        def full_text(addr):
            return "".join(text(s, e) for s, e, i in subtree.get(addr, []))

        def noun(addr):
            u = self.units[addr]
            tail = addr.split("/")[-1]
            if addr.startswith("coi/sch"):
                return u["label"]
            if addr.count("/") == 1:
                return "Article " + tail[3:] if tail.startswith("art") else u["label"]
            if tail.startswith("cl"):
                return f"Clause ({tail[2:]})"
            if tail.startswith("proviso"):
                return "Proviso"
            if tail.startswith("expl"):
                return "Explanation"
            return f"Sub-clause ({tail})"

        for key, ms, bs, be in sorted(brackets, key=lambda b: b[1]):
            fn, targets = self.fns.get(key), None
            if fn is None:
                self.log.append(f"p{key[0]}: no footnote {key[1]!r}")
                continue
            if be is None:  # a point marker: the note belongs to the unit it sits in
                owner = next((self.pieces[i][0] for i in range(piece_at[ms], len(self.pieces)) if self.pieces[i][0]), None)
                subject = None
            else:
                owners = [owner_at[j] for j in range(bs, be) if not deleted[j] and g[j].strip()]
                touched = [o for o in dict.fromkeys(owners) if o]
                heads = [self.pieces[piece_at[j]][5] for j in range(ms, be) if owner_at[j] is None]
                heads = [h for h in dict.fromkeys(heads) if h]
                if not touched:  # a bracket around a heading or an omission row: note the next unit
                    owner = next((self.pieces[i][0] for i in range(piece_at[ms], len(self.pieces))
                                  if self.pieces[i][0]), None)
                    self.log.append(f"p{key[0]}: bracket {key[1]} covers only a heading; noted on {owner}")
                    if owner is None:
                        continue
                    subject = heads[0] if heads else None
                elif None in owners and heads and not any(o.startswith("coi/art") for o in touched):
                    parts = [o.split("/") for o in touched]  # a Schedule heading bracket: note on the common unit
                    common = []
                    for level in zip(*parts):
                        if len(set(level)) > 1:
                            break
                        common.append(level[0])
                    owner = "/".join(common)
                    while owner and owner not in self.units:
                        owner = owner.rsplit("/", 1)[0] if "/" in owner else ""
                    subject = heads[0]
                elif None in owners and heads:
                    arts = list(dict.fromkeys(o.split("/")[1][3:] for o in touched if o.startswith("coi/art")))
                    owner = "coi/art" + arts[0] if arts else touched[0]
                    span = f"article {arts[0]}" if len(arts) == 1 else f"articles {arts[0]} to {arts[-1]}"
                    subject = f"{heads[0]} and {span}"
                else:
                    parts = [o.split("/") for o in touched]
                    common = []
                    for level in zip(*parts):
                        if len(set(level)) > 1:
                            break
                        common.append(level[0])
                    owner = "/".join(common)
                    while owner and owner not in self.units:
                        owner = owner.rsplit("/", 1)[0] if "/" in owner else ""
                    covered = text(bs, be)
                    c = clean(covered).strip()
                    if not owner:  # several whole Articles under one bracket
                        arts = list(dict.fromkeys(o.split("/")[1][3:] for o in touched))
                        owner = "coi/art" + arts[0]
                        subject = f"Articles {arts[0]} to {arts[-1]}"
                    elif letters(covered) == letters(full_text(owner)):
                        subject = noun(owner)
                    elif owner.startswith("coi/sch") and self.units[owner]["kind"] == "heading" and len(
                            kids := list(dict.fromkeys("/".join(o.split("/")[:owner.count("/") + 2]) for o in touched))) > 1 \
                            and letters(covered) == letters("".join(full_text(k) for k in kids)):
                        first, last = (self.units[k]["label"].rsplit(", ", 1)[1] for k in (kids[0], kids[-1]))
                        word = {"entry": "Entries", "para.": "Paragraphs"}.get(first.split()[0], "Forms")
                        subject = f"{word} {first.split()[-1]} to {last.split()[-1]}"
                        targets = kids
                    elif re.match(r"^\(([a-z]{1,4}|[ivxl]+)\)\s", c) and ("\n" + c.rstrip(";., ")) in ("\n" + clean(self.units[owner]["text"])):
                        item = re.match(r"^\(([a-z]{1,4}|[ivxl]+)\)", c).group(1)
                        sub = "Clause" if owner.count("/") == 1 or owner.startswith("coi/sch") else "Sub-clause"
                        subject = f"{sub} ({item})"
                    else:
                        words = re.sub(r"\s+", " ", c).split(" ")
                        subject = '"' + (" ".join(words) if len(words) <= 12 else " ".join(words[:10]) + " \u2026") + '"'
            kind = note_kind(fn)
            note = f"{subject} {fn[0].lower()}{fn[1:]}" if subject and ACTION.match(fn) else fn
            if kind == "pending" and owner and owner.startswith("coi/art") and owner.count("/") > 1:
                top = "/".join(owner.split("/")[:2])
                if not re.match(r"^(Cl\.|Art|Article)", note):
                    note = f"{noun(owner).replace('Clause', 'Cl.')}: {note}"
                owner = top
            for tgt in (targets or [owner]):
                if tgt and tgt in self.units:
                    notes = self.units[tgt]["notes"]
                    if not any(n["text"] == note for n in notes):
                        notes.append({"kind": kind, "text": note})
        return list(self.units.values())


def build(pdf):
    pages = read_lines(pdf)
    body, foot = {}, {}
    for p, rows in pages.items():
        body[p], foot[p] = split_page(rows)
    fn_log = []
    fns = expand_footnotes(parse_footnotes(foot, fn_log))
    lines = classify(body_lines(body))
    split = set(SPLIT)
    while True:
        log = list(fn_log)
        b = Builder(fns, log, split)
        b.feed(paragraphs(lines))
        start = next((l["p"], l["y"]) for l in lines if l["k"] == "schedule")
        b.feed_schedules(schedule_lines(body, start))
        units = b.finish()
        big = {u["addr"] for u in units if len(u["text"]) > MAX_UNIT_CHARS and "\n(" in u["text"]} - split
        if not big:
            return units, log, lines
        split |= big


if __name__ == "__main__":
    units, log, _ = build(sys.argv[1])
    json.dump(units, open(sys.argv[2], "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"{len(units)} units, {len(log)} log lines")
    for l in log:
        print("  ", l.encode("ascii", "backslashreplace").decode())
