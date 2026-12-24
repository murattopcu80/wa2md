#!/usr/bin/env python3
"""Builds the ordinary-word lists adlar/en-common.txt and adlar/tr-common.txt of the language packs (issue #2).

Standard library only. Two steps, the inputs kept in a directory outside the repository:
    python tools/build_common_lists.py --books tools/books_en.tsv --fetch INPUTS [--record]
    python tools/build_common_lists.py --books tools/books_en.tsv --corpus INPUTS --given adlar/en-given.txt \\
        adlar/en-given-more.txt adlar/tr-adlar.txt --out adlar

--fetch downloads the listed books and the Wikidata lemmas (a file that is already in INPUTS is not asked for again)
and reports every input that is not the one recorded in --sums (changed or new). Only with --record it writes the
sha256 of every input, with the retrieval date, into that tracked file. The build reads only the listed books,
reports every input whose sha256 differs from the record, and writes the same bytes for the same inputs. Books come
from a mirror (MIRROR), not from the www.gutenberg.org website, which is for human readers only
(https://www.gutenberg.org/policy/robot_access.html), with a pause of PAUSE seconds between requests.

The corpus. The committed en-common.txt was built from the 54 books of tools/books_en.tsv: widely read e-texts of
Project Gutenberg, nearly all of them 19th and early 20th century fiction (why these 54 was not written down at the
time, issue #13). They are free to use, anybody can download the same ones, and only the number of books a word occurs
in is taken from them. tools/books_en_more.tsv adds works of 1900-1929, plays, letters, non-fiction and science by the
rule written in that file, so that the DOC_SHARE_MIN bound depends less on one kind of book; give both files to
--books for that corpus. The texts are not in the repository (tens of megabytes). Gutenberg corrects its e-texts and
Wikidata Lexemes change daily, and no old state of either is served: the inputs of 2026-11-20 cannot be downloaded
again, and the record in --sums only tells that an input is no longer the one that was used (a download of
2026-12-24 still gave the same 8119 words from the 54 books).

Everything the lists are built from is CC0, public domain or this repository's own work (MIT):
  * Wikidata Lexemes (CC0 1.0), English lemmas with their lexical category (QUERY_LEXEMES below; CSV columns lem,c).
  * Project Gutenberg e-texts in the public domain (the books in the corpus directory, one file per book; the
    Project Gutenberg licence header and footer of each file are cut off). Only the document frequency of lower-case
    words is used (in how many books a word occurs in lower case), so that character names never count.
  * Hand-reviewed word lists in this file (EXTRA_EN, DROP_EN, FUNCTION_EN, TR_WORDS): the project's own work.

en-common.txt (ordinary words of English). Used by the engine for three things: (1) a capitalized unknown word right
after a given name is a surname unless it is an ordinary word ("Emily Always"), (2) the same for a lone word after a
closing phrase ("Thanks, everyone"), (3) a lower-case given name that is an ordinary word of the pack is the word
("120 miles"), also in a chat where several packs are selected. A word is listed when
    (a) it occurs in lower case in at least DOC_SHARE_MIN (30%) of the corpus books and is an English word: a lower-case
        Wikidata Lexeme lemma, or a regular inflection of one (plural, third person, past, -ing, -ly, comparative), or
        a word of FUNCTION_EN (closed-class words: Wikidata lemmas of those categories are incomplete), or a word of
        FORMS_EN (irregular forms and British spellings, reviewed by hand: every frequent word that is none of the
        above has to be put by hand into FORMS_EN or REJECT_EN, the tool stops otherwise), or
    (b) it is in EXTRA_EN: a word below that frequency (the books are 19th and early 20th century) that is common in
        present-day chat text and equals a given name or a name part (hand-reviewed, see the comments there);
and it is not in DROP_EN (frequent in the books for a reason that makes it a poor "ordinary word" test: archaic
forms, and words that are mainly a name part).

tr-common.txt (ordinary words of Turkish) is small on purpose. Its only job: a given name of ANOTHER selected pack
that is an ordinary Turkish word is a word-name ("Ben", "Kim", "Kira"). It lists the entries of TR_WORDS that are
also entries of the given-name dictionaries named with --given (the tool stops if a TR_WORDS entry is in none of
them). TR_WORDS was compiled by reading through those name dictionaries and keeping the tokens that are everyday
Turkish words (pronouns, question and function words, very common nouns and verb forms); it is the project's own
work, not copied from any word list. Wikidata Lexemes cover Turkish only thinly (a few thousand entries), so they
are not the basis of the Turkish list.
"""
import argparse
import csv
import datetime
import hashlib
import os
import re
import sys
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request

QUERY_LEXEMES = ('SELECT DISTINCT ?lem ?c WHERE { ?l dct:language wd:Q1860; wikibase:lemma ?lem; '
                 'wikibase:lexicalCategory ?c }')
PROPER_NOUN = "Q147276"             # lexical category "proper noun": never an ordinary word
DOC_SHARE_MIN = 0.30                # a word must occur in lower case in at least this share of the corpus books
MIN_LETTERS = 2
MIRROR = "https://mirror.cs.odu.edu/gutenberg-epub/{0}/pg{0}.txt"   # a mirror listed in gutenberg.org/MIRRORS.ALL
SPARQL = "https://query.wikidata.org/sparql?" + urllib.parse.urlencode({"query": QUERY_LEXEMES})
HOSTS = {urllib.parse.urlsplit(u).hostname for u in (MIRROR, SPARQL)}   # a redirect may not leave these, or https
START = re.compile(r"\*\*\* ?START OF (?:THE|THIS) PROJECT GUTENBERG EBOOK[^\n]*\n")
LEXEMES_FILE = "lexemes-en.csv"
USER_AGENT = "wa2md-list-builder/1.0"
PAUSE = 2.0                         # seconds between two requests
SUMS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "common_inputs.sha256")

# closed-class words (pronouns, determiners, prepositions, conjunctions, auxiliaries, particles, greetings) and
# very common chat words; the Wikidata lemma list is thin for these
FUNCTION_EN = set((
    "i me my mine myself you your yours yourself he him his himself she her hers herself it its itself we us our ours "
    "ourselves they them their theirs themselves who whom whose which what that this these those someone somebody "
    "something anyone anybody anything everyone everybody everything nobody nothing none one ones each every either "
    "neither both all any some many much more most few fewer less least several enough other another such own same "
    "a an the and or but nor so yet for if then than though although because since while whereas unless until till "
    "whether as at by in on of off to up out over under into onto upon from with within without about above across "
    "after against along among around before behind below beneath beside besides between beyond despite during down "
    "except inside near outside past per plus round through throughout toward towards via is am are was were be been "
    "being have has had having do does did done doing will would shall should can could may might must ought not no "
    "yes yeah yep nope ok okay hi hey hello bye goodbye thanks thank please sorry cheers hmm oh ah wow ouch well "
    "here there where when why how now then today tomorrow yesterday tonight always never ever often sometimes "
    "already still just only also too very quite rather really maybe perhaps again once twice not mum mom dad mate "
    "pal bro sis").split())

# hand-reviewed additions to the frequency selection (rule (b)). Method: every token of the name dictionaries
# (en-given.txt, the labels of en-given-more.txt, tr-adlar.txt) that is an English word (a lower-case Lexeme lemma or a
# regular inflection of one) but below the frequency bound was read through (about 640 tokens that are not already in
# en-word-names.txt or sozcuk-adlar.txt). Kept: the words that present-day chat text uses in lower case all the time;
# the books (19th and early 20th century) hardly contain them (french, german, irish, muslim, christmas: typed in lower
# case in chat, capitalized in books). Not kept (borderline, decided by hand): aspen, caprice,
# charisma, fang, gala, gore, hank, lore, mace, mars, mills, serif, ado, ailing (rare in chat); august (a month name,
# the pack's calendar words already cover it); and every token whose lower-case use is mainly a name (john, anna, ...)
EXTRA_EN = set("euros rice increase query ants mini hub pastor staples french german irish muslim christmas".split())

# frequent in the books but not an ordinary word for the engine's tests: archaic forms
DROP_EN = set("thou thee thy thine hath doth art ye shalt wilt dost hast wert o'er ere nay aye".split())

# Words that pass the frequency bound but are neither a lemma nor a regular inflection of one: reviewed by hand (the
# tool stops when a new such word appears that is in neither list). Accepted: irregular verb and noun forms and British
# spellings (a Lexeme lemma list has the base forms only). Rejected: abbreviations, fragments and archaic forms.
FORMS_EN = set((
    "arisen arose ate awoke became befallen began begun beheld bitten blew borne bought bred brought caught children "
    "clung crept daresay dealt demeanour drank dreamt drew dwelt eaten fed feet fled flew flung forgiven forgot "
    "foresaw foreseen foretold fought gave geese got grew hid knelt knew lain learnt led lent lustre met mice misled "
    "overcame overtaken overtook parlour pretence ran rang repaid rode sank sat seen shone shown shrank shrunk slept "
    "slid slung smouldering sprang sprung spun stood strewn strode strove sung swam swore swung threw told took trod "
    "trodden undergone undertaken undertook vigour went wept withdrew withheld women wore workmen wrote wrung").split())
REJECT_EN = set("bade bethought bidden co et etc forbade hast smote st te un".split())

# Turkish ordinary words that are also tokens of the given-name dictionaries (see the module docstring)
TR_WORDS = set((
    "abi ada adam adi adin al alan alma aman ana anne ara aya ben cam cami dan dede elli genis hadi hakim hayat ilan kal "
    "kara kat kaya kim kira kirk lan mal ona oran sabah sal sari sen sira sol sonu yan").split())
# Second pass: the tokens of the given-name dictionaries that also occur in the Turkish word lists of this repository's own
# rules (wa2md_lang/tr.py, wa2md.py) were read through as well (adi adin alma ilan sira genis sonu hadi cami hakim were added).
# Third pass: the Turkish case, possessive and copula suffixes (da de dan den la le ya ye nin in un ... ) that an apostrophe
# splits off a name ("Mehmet'dan") were checked against the given-name dictionaries; the only collision is 'dan' (added).
# Considered and not kept: bil, eder, han, rey, tan (not everyday words by themselves); baba, bin, ton (not an entry of
# the English given-name dictionaries: English ordinary words or hand-removed labels, so the cross-pack rule never asks).
# 'kirk' and 'kira' are the Turkish 'kırk' (forty) and 'kira' (rent) as the engine folds them (ı -> i).


def fold(w):
    w = unicodedata.normalize("NFD", w.lower())
    return unicodedata.normalize("NFC", "".join(c for c in w if not unicodedata.combining(c)))


def read_words(path):
    with open(path, encoding="utf-8") as f:
        return {fold(w) for ln in f if not ln.startswith("#") for w in ln.replace("\t", " ").split()}


def book_text(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        t = f.read()
    a = START.search(t)
    b = re.search(r"\*\*\* ?END OF (?:THE|THIS) PROJECT GUTENBERG EBOOK", t)
    return t[a.end() if a else 0: b.start() if b else len(t)]


def read_books(paths):
    """(ebook number, title, year or period) of the tab-separated list files, in their order."""
    out, numbers = [], set()
    for path in paths:
        with open(path, encoding="utf-8") as f:
            for ln in f:
                if ln.startswith("#") or not ln.strip():
                    continue
                number, title, period = ln.rstrip("\n").split("\t")
                if int(number) in numbers:
                    raise SystemExit(f"book {number} is listed twice")
                numbers.add(int(number))
                out.append((int(number), title, period))
    return out


def book_file(number):
    return f"pg{number}.txt"


def read_sums(path):
    """(retrieval date, {file name: sha256}) of the input record; ("", {}) when there is none."""
    date, sums = "", {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            for ln in f:
                if ln.startswith("# retrieved: "):
                    date = ln.split(": ", 1)[1].strip()
                elif ln.strip() and not ln.startswith("#"):
                    digest, name = ln.split()
                    sums[name] = digest
    return date, sums


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def compare(directory, names, sums):
    """One message per input that is not the recorded one."""
    out = []
    for name in names:
        if name not in sums:
            out.append("not recorded: " + name)
        elif sha256(os.path.join(directory, name)) != sums[name]:
            out.append("changed: " + name)
    return out


class HostsOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        target = urllib.parse.urlsplit(newurl)
        if target.scheme != "https" or target.hostname not in HOSTS:
            raise urllib.error.HTTPError(req.full_url, code, "redirect refused: " + newurl, headers, fp)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(books, directory, sums_path, retrieved, opener=None, sleep=time.sleep, record=False):
    """Downloads what is missing in the directory and returns the messages about inputs that differ from the record.
    Only with `record` the sha256 of every input is written into the record; new inputs are then no message."""
    opener = opener or urllib.request.build_opener(HostsOnly).open
    os.makedirs(directory, exist_ok=True)
    wanted = [(LEXEMES_FILE, SPARQL)] + [(book_file(b[0]), MIRROR.format(b[0])) for b in books]
    asked = False
    for name, url in wanted:
        path = os.path.join(directory, name)
        if os.path.exists(path):
            continue
        if asked:
            sleep(PAUSE)
        asked = True
        request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "text/csv, text/plain"})
        try:
            with opener(request, timeout=180) as response:
                data = response.read()
        except OSError as e:
            raise SystemExit(f"{name} could not be downloaded from {url}: {e}")
        if name == LEXEMES_FILE:        # the query service returns the rows in no fixed order
            rows = data.decode("utf-8").splitlines()
            data = "".join(r + "\n" for r in rows[:1] + sorted(rows[1:])).encode("utf-8")
        elif not START.search(data.decode("utf-8", "replace")):    # an error page, say
            raise SystemExit(f"{name} from {url} has no Project Gutenberg START line: not saved")
        with open(path + ".part", "wb") as f:
            f.write(data)
        os.replace(path + ".part", path)
    date, sums = read_sums(sums_path)
    names = [name for name, _ in wanted]
    report = compare(directory, names, sums)
    if not record:
        return report
    report = [m for m in report if m.startswith("changed: ")]
    if asked or not date:
        date = retrieved
    sums.update((name, sha256(os.path.join(directory, name))) for name in names)
    with open(sums_path, "w", encoding="utf-8", newline="\n") as f:
        f.write("# Inputs of tools/build_common_lists.py (sha256, file name); written by its --fetch --record step.\n")
        f.write(f"# retrieved: {date}\n")
        f.write("".join(f"{sums[n]}  {n}\n" for n in sorted(sums)))
    return report


def doc_freq(corpus_dir, names):
    """word -> number of the named books in which it occurs in lower case; second value: number of books."""
    df, books = {}, 0
    for fn in names:
        books += 1
        seen = set(re.findall(r"(?<![A-Za-z'’])[a-z]{%d,}(?![A-Za-z'’])" % MIN_LETTERS, book_text(os.path.join(corpus_dir, fn))))
        for w in seen:
            df[w] = df.get(w, 0) + 1
    return df, books


def stems(w):
    """Possible lemmas of a regularly inflected English word."""
    out = {w}
    if w.endswith("ies"):
        out.add(w[:-3] + "y")
    if w.endswith("ves"):
        out.update((w[:-3] + "f", w[:-3] + "fe"))
    if w.endswith("es"):
        out.add(w[:-2])
    if w.endswith("s"):
        out.add(w[:-1])
    if w.endswith("ied"):
        out.add(w[:-3] + "y")
    if w.endswith("ed"):
        out.update((w[:-2], w[:-1]))
        if len(w) > 4 and w[-3] == w[-4]:
            out.add(w[:-3])
    if w.endswith("ing"):
        out.update((w[:-3], w[:-3] + "e"))
        if len(w) > 5 and w[-4] == w[-5]:
            out.add(w[:-4])
    if w.endswith("ly"):
        out.add(w[:-2])
        if w.endswith("ily"):
            out.add(w[:-3] + "y")
    if w.endswith("er") or w.endswith("est"):
        base = w[:-2] if w.endswith("er") else w[:-3]
        out.update((base, base + "e"))
        if base.endswith("i"):
            out.add(base[:-1] + "y")
        if len(base) > 2 and base[-1] == base[-2]:
            out.add(base[:-1])
    return out


def lemma_set(path):
    """Lower-case lemmas (letters only) of the Wikidata Lexemes CSV, proper nouns left out."""
    out = set()
    with open(path, encoding="utf-8") as f:
        for r in csv.DictReader(f):
            lem = r["lem"].strip()
            if r["c"].endswith("/" + PROPER_NOUN) or not lem.islower():
                continue
            k = fold(lem)
            if re.fullmatch(r"[a-z]{%d,}" % MIN_LETTERS, k):
                out.add(k)
    return out


def english(args):
    lemmas = lemma_set(args.lexemes_en)
    df, books = doc_freq(args.corpus, [book_file(n) for n in args.numbers])
    need = max(1, -(-int(DOC_SHARE_MIN * 1000) * books // 1000))      # ceil(share * books)
    freq = {w for w, n in df.items() if n >= need}
    sel = {w for w in freq if w in FUNCTION_EN or stems(w) & lemmas}
    unreviewed = sorted(freq - sel - FORMS_EN - REJECT_EN)
    if unreviewed:
        raise SystemExit(f"frequent words that are no lemma or regular inflection, to review by hand (FORMS_EN or REJECT_EN): {unreviewed}")
    sel |= FORMS_EN & freq
    words = sorted((sel | EXTRA_EN | {w for w in FUNCTION_EN if re.fullmatch(r"[a-z]{2,}", w)}) - DROP_EN)
    return words, books, need, len(lemmas)


def turkish(args):
    names = set()
    for fn in args.given:
        names |= read_words(fn)
    missing = sorted(w for w in TR_WORDS if w not in names)
    if missing:
        raise SystemExit(f"TR_WORDS entries that are in no --given dictionary: {missing}")
    return sorted(TR_WORDS)


def write(path, title, lines, words):
    head = [f"# {title}"] + [f"# {x}" for x in lines] + [f"# Built by tools/build_common_lists.py; entries: {len(words)}",
                                                         "# Format: one word per line (lower case, accents folded); matching is case- and "
                                                         "accent-insensitive (wa2md._key)."]
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(head) + "\n" + "\n".join(words) + "\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--books", nargs="+", required=True, help="book list files (tools/books_en*.tsv)")
    ap.add_argument("--fetch", metavar="DIR", help="download the inputs into DIR; no build")
    ap.add_argument("--record", action="store_true", help="with --fetch: write the inputs' sha256 into --sums")
    ap.add_argument("--sums", default=SUMS, help="record of the inputs' sha256")
    ap.add_argument("--corpus", help="directory with the fetched inputs")
    ap.add_argument("--lexemes-en", help="CSV (lem,c) of the query QUERY_LEXEMES; default: the one in --corpus")
    ap.add_argument("--given", nargs="+", help="given-name dictionaries (for the Turkish list)")
    ap.add_argument("--out")
    ap.add_argument("--retrieved", help="retrieval date of the downloads; default: the one in --sums")
    args = ap.parse_args()
    books_listed = read_books(args.books)
    if args.fetch:
        today = args.retrieved or datetime.date.today().isoformat()
        for message in fetch(books_listed, args.fetch, args.sums, today, record=args.record):
            print(message, file=sys.stderr)
        print(f"{len(books_listed)} books and {LEXEMES_FILE} in {args.fetch}")
        return
    if not (args.corpus and args.given and args.out):
        ap.error("a build needs --corpus, --given and --out")
    args.numbers = [b[0] for b in books_listed]
    missing = [book_file(n) for n in args.numbers if not os.path.exists(os.path.join(args.corpus, book_file(n)))]
    if missing:
        raise SystemExit(f"listed books that are not in {args.corpus}: {missing}")
    args.lexemes_en = args.lexemes_en or os.path.join(args.corpus, LEXEMES_FILE)
    date, sums = read_sums(args.sums)
    args.retrieved = args.retrieved or date
    if not args.retrieved:
        ap.error("no retrieval date: run --fetch --record first or give --retrieved")
    for message in compare(args.corpus, [book_file(n) for n in args.numbers], sums):
        print(message, file=sys.stderr)
    for message in compare(os.path.dirname(os.path.abspath(args.lexemes_en)), [os.path.basename(args.lexemes_en)], sums):
        print(message, file=sys.stderr)

    en, books, need, nlem = english(args)
    write(os.path.join(args.out, "en-common.txt"), "Ordinary words of the 'en' language pack", [
        "Source: Wikidata Lexemes (CC0 1.0, https://www.wikidata.org/wiki/Wikidata:Licensing), English lemmas, retrieved "
        + args.retrieved + ", query:", " " + QUERY_LEXEMES,
        f"  combined with the lower-case word counts of {books} public-domain books of Project Gutenberg (https://www.gutenberg.org,",
        "  numbers: " + ",".join(map(str, args.numbers)) + "), and a hand-reviewed list of this repository.",
        "Licence: CC0 1.0 / public domain for the sources; this list is compiled for this repository and distributed under",
        " the repository licence (MIT). No share-alike material is used.",
        f"Method: a word is listed when it occurs in lower case in at least {need} of the {books} books and is a lower-case",
        f" Lexeme lemma ({nlem} lemmas) or a regular inflection of one, or is a closed-class word (FUNCTION_EN) or a hand-reviewed irregular form (FORMS_EN in the tool); plus the",
        " hand-reviewed present-day words of EXTRA_EN; minus the archaic forms of DROP_EN (all in tools/build_common_lists.py).",
        "Use: a capitalized word after a given name is no surname when it is listed here, a lone word after a closing phrase is",
        " no name, and with several packs selected a lower-case given name listed here is the word, not the name."], en)
    tr = turkish(args)
    write(os.path.join(args.out, "tr-common.txt"), "Ordinary words of the 'tr' language pack (those that are also given names elsewhere)", [
        "Source: this repository's own hand-compiled list (TR_WORDS in tools/build_common_lists.py), distributed under the",
        " repository licence (MIT). Not copied from any word list; no share-alike material is used.",
        "Method: the given-name dictionaries (en-given.txt, en-given-more.txt, tr-adlar.txt; CC0, Wikidata) were read through and",
        " the tokens that are everyday Turkish words were kept (pronouns, question and function words, very common nouns and",
        " verb forms); also checked: the tokens that these dictionaries share with the Turkish word lists of this repository's",
        " own rules (wa2md_lang/tr.py). Compiled 2026-11-20. Wikidata Lexemes cover Turkish too thinly to be the basis.",
        "Use: with several packs selected, a given name of another pack that is listed here (and is no given name of the",
        " Turkish pack) is a word-name: masked only with context (Ben, Kim, Kira)."], tr)
    print(f"en-common {len(en)} words ({books} books, doc-freq >= {need}); tr-common {len(tr)} words")


if __name__ == "__main__":
    main()
