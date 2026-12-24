#!/usr/bin/env python3
"""Converts WhatsApp "Export chat" output (zip / folder) to Markdown and anonymizes it.

One runtime dependency: wasmtime, which runs the masking core (wa2md_core.py). Usage:
    python wa2md.py <input> [<input>...] --out <folder> [--only "a,b"] [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--name NAME]
                    [--no-media] [--copy-documents] [--extra-names "A B,C" | @file] [--review-dir DIR] [--no-dictionary]
                    [--no-anonymize] [--lang en|tr]
Default: the output is anonymized (direct identifiers are removed, see Anonymizer); --no-anonymize writes real names.
The Turkish option names (--medya-yok, --belgeleri-kopyala, --ek-adlar, --inceleme-dizini, --sozluksuz, --anonim,
--no-anonim) are accepted aliases. Help and console messages are English; --lang tr or WA2MD_LANG=tr selects Turkish
(one table: MSG); the same switch selects the output labels (Chat-N, Person N, [phone] / Sohbet-N, Kişi N, [telefon]).
--packs auto|en|tr|en,tr (WA2MD_PACKS) selects the language packs used on the chat text; default auto (per chat).
"""
__version__ = "0.1.0"   # the ONE place of the version number (pyproject.toml reads it)

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
import unicodedata
import zipfile

try:
    import wa2md_lang
except ImportError:     # run as a script in isolated mode (python -I wa2md.py): the package sits next to this file
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import wa2md_lang
import wa2md_core       # host of the masking core (wa2md_assets/wa2md_core.wasm); loads it on first use
import wa2md_masked     # the ONE Markdown writer (no engine)

# ---------------------------------------------------------------- message language (command line, help, console)
# ONE table for every user-facing command-line string of wa2md.py and wa_web.py. Selection order: --lang, then the
# WA2MD_LANG environment variable, then English. The OUTPUT labels inside the Markdown (Sohbet-N, Kişi N, [telefon], ...)
# are NOT part of this table: the anonymizer's own patterns embed them (see the language-pack design issue).
LANGS = ("en", "tr")
_LANG = [None]      # set explicitly by init_lang() for the duration of one main() call; None = follow WA2MD_LANG / English


def _norm_lang(value):
    """'tr', 'TR', 'tr_TR', 'tr-TR' -> 'tr'; unknown or empty -> None."""
    code = re.split(r"[-_.]", (value or "").strip().lower(), maxsplit=1)[0]
    return code if code in LANGS else None


def init_lang(argv=None, env=None):
    """Pick the message language before the parser is built, so help text is already in that language.
    --lang (anywhere in argv; '--lang tr' or '--lang=tr') beats WA2MD_LANG beats English. Unknown --lang values are
    reported by the parser (choices); an unknown WA2MD_LANG value is ignored."""
    argv = sys.argv[1:] if argv is None else list(argv)
    env = os.environ if env is None else env
    value = None
    for i, a in enumerate(argv):
        if a == "--lang" and i + 1 < len(argv):
            value = argv[i + 1]
        elif a.startswith("--lang="):
            value = a[len("--lang="):]
    _LANG[0] = _norm_lang(value) or _norm_lang(env.get("WA2MD_LANG")) or "en"
    packs = None
    for i, a in enumerate(argv):
        if a == "--packs" and i + 1 < len(argv):
            packs = argv[i + 1]
        elif a.startswith("--packs="):
            packs = a[len("--packs="):]
    _PACKS[0] = _norm_packs(packs) or _norm_packs(env.get("WA2MD_PACKS")) or "auto"
    raw = (env.get("WA2MD_PACKS") or "").strip()
    _PACKS_ENV_BAD[0] = raw if packs is None and raw and _norm_packs(raw) is None else None
    return _LANG[0]


def check_packs_env(parser):
    """Checks before any work, after the arguments are parsed (wa2md and wa2md-web call this; exit code 2): an invalid
    WA2MD_PACKS value (without --packs) is a usage error like an invalid --packs; the masking core must load."""
    if _PACKS_ENV_BAD[0] is not None:
        parser.error(t("bad_packs_env", value=_PACKS_ENV_BAD[0], packs=",".join(wa2md_lang.PACKS)))
    why = wa2md_core.available()
    if why:
        parser.error(t("core_no_runtime") if why == "wasmtime" else t("core_no_module"))


def reset_lang():
    """End of a main() call: library-style calls (import_bundles, write_chat, ...) follow WA2MD_LANG again."""
    _LANG[0] = None
    _PACKS[0] = None


def current_lang():
    return _LANG[0] or _norm_lang(os.environ.get("WA2MD_LANG")) or "en"


def _packs_arg(value):
    if _norm_packs(value) is None:
        raise argparse.ArgumentTypeError(t("bad_packs", value=value, packs=",".join(wa2md_lang.PACKS)))
    return value


def add_lang_arg(p):
    """--lang and --packs on the top-level parser and on every sub-command (SUPPRESS: a sub-command never overwrites
    the value; init_lang() reads both from argv before the parser runs)."""
    p.add_argument("--lang", type=str.lower, choices=LANGS, default=argparse.SUPPRESS, metavar="{en,tr}",
                   help=t("help_lang"))
    p.add_argument("--packs", type=_packs_arg, default=argparse.SUPPRESS, metavar="auto|en|tr|en,tr",
                   help=t("help_packs"))


def t(key, **kw):
    """Message text in the selected language; {placeholders} are filled from kw."""
    text = MSG[key][current_lang()]
    return text.format(**kw) if kw else text


def t_stat(cat):
    """Display name of an internal statistics category (internal ids are English and language-neutral)."""
    return STAT_LABEL.get(cat, {}).get(current_lang(), cat)


# internal statistics / origin id -> display name per message language
STAT_LABEL = {
    "sender": {"en": "sender", "tr": "gönderen"}, "system_line": {"en": "system line", "tr": "sistem satırı"},
    "extra_name": {"en": "extra name", "tr": "ek ad"}, "dictionary": {"en": "dictionary", "tr": "sözlük"},
    "honorific": {"en": "honorific", "tr": "hitap"}, "mention": {"en": "mention", "tr": "anma"},
    "contact": {"en": "contact", "tr": "iletişim"}, "signature": {"en": "signature", "tr": "imza"},
    "company": {"en": "company", "tr": "firma"}, "chat_name": {"en": "chat name", "tr": "sohbet adı"},
    "phone": {"en": "phone", "tr": "telefon"}, "email": {"en": "e-mail", "tr": "e-posta"},
    "username": {"en": "username", "tr": "kullanıcı adı"}, "iban": {"en": "iban", "tr": "iban"},
    "national_id": {"en": "national id", "tr": "tckn"}, "plate": {"en": "plate", "tr": "plaka"},
    "password": {"en": "password", "tr": "parola"}, "code": {"en": "code", "tr": "kod"},
    "place_unclear": {"en": "place/institution unclear", "tr": "yer/kurum belirsiz"}}

MSG = {
    # ---- errors and warnings (stderr) ----
    "err": {"en": "ERROR", "tr": "HATA"},
    "warn": {"en": "WARNING", "tr": "UYARI"},
    "ref_input": {"en": "input {n}", "tr": "girdi {n}"},
    "no_chat_in_zip": {"en": "no chat (.txt) file found in '{path}'.",
                       "tr": "'{path}' içinde sohbet (.txt) dosyası bulunamadı."},
    "no_chat_in_dir": {"en": "no chat (.txt) file found in folder '{path}'.",
                       "tr": "'{path}' klasöründe sohbet (.txt) dosyası bulunamadı."},
    "no_chat_in_input": {"en": "no chat (.txt) file found.", "tr": "sohbet (.txt) dosyası bulunamadı."},
    "input_missing": {"en": "Input not found: {path}", "tr": "Girdi bulunamadı: {path}"},
    "input_not_zip": {"en": "Unsupported file (zip or .json expected): {path}",
                      "tr": "Desteklenmeyen dosya (zip ya da .json bekleniyordu): {path}"},
    "no_zip_or_dir": {"en": "no zip or chat folder found in '{path}'.",
                      "tr": "'{path}' içinde zip veya sohbet klasörü bulunamadı."},
    "json_file": {"en": "the JSON file", "tr": "JSON dosyası"},
    "json_bad_json": {"en": "{path}: not valid JSON.", "tr": "{path}: geçerli bir JSON değil."},
    "json_telegram": {"en": "{path}: the Telegram format of WhatsApp-Chat-Exporter is not read; export again with --json "
                            "and without --telegram.",
                      "tr": "{path}: WhatsApp-Chat-Exporter'ın Telegram biçimi okunmaz; --telegram olmadan, --json ile "
                            "yeniden dışa aktar."},
    "json_not_exporter": {"en": "{path}: not the JSON of WhatsApp-Chat-Exporter (--json); no other JSON is read here "
                                "(wa-bundle-*.json: wa2md-web import).",
                          "tr": "{path}: WhatsApp-Chat-Exporter'ın JSON'u (--json) değil; burada başka JSON okunmaz "
                                "(wa-bundle-*.json: wa2md-web import)."},
    "json_no_messages": {"en": "{path}: no chat in it has a message.", "tr": "{path}: içindeki hiçbir sohbette mesaj yok."},
    "json_read": {"en": "JSON of WhatsApp-Chat-Exporter: {chats} chat(s), {n} messages; {empty} chat(s) without messages "
                        "skipped.",
                  "tr": "WhatsApp-Chat-Exporter JSON'u: {chats} sohbet, {n} mesaj; mesajı olmayan {empty} sohbet atlandı."},
    "json_unsupported": {"en": "{n} message(s) of kinds that are not read stand in the output as \"unsupported message\" "
                               "({kinds}).",
                         "tr": "okunmayan türdeki {n} mesaj çıktıda \"unsupported message\" olarak duruyor ({kinds})."},
    "json_fields": {"en": "{n} detail(s) of messages in fields this version does not know were left out{names}",
                    "tr": "mesajların bu sürümün bilmediği alanlardaki {n} ayrıntısı dışarıda bırakıldı{names}"},
    "json_media_outside": {"en": "{n} media path(s) point outside the export folder: not read.",
                           "tr": "{n} medya yolu dışa aktarım klasörünün dışını gösteriyor: okunmadı."},
    "json_damaged": {"en": "{n} message(s) or field(s) of the JSON are damaged: left out.",
                     "tr": "JSON'daki {n} mesaj ya da alan bozuk: dışarıda bırakıldı."},
    "json_no_time": {"en": "{n} message(s) have no clock time: shown in UTC.",
                     "tr": "{n} mesajın saati yok: UTC olarak gösterildi."},
    "json_beside_chat": {"en": "{n} JSON file(s) of WhatsApp-Chat-Exporter beside the chat were not read. To convert one, "
                               "give the .json file itself.",
                         "tr": "sohbetin yanındaki {n} WhatsApp-Chat-Exporter JSON dosyası okunmadı. Dönüştürmek için "
                               ".json dosyasının kendisini ver."},
    "chats_unread": {"en": "{n} more file(s) with a chat in this input were not read{names}. To convert one, give it (or its "
                           "folder) as an input of its own.",
                     "tr": "bu girdide sohbet içeren {n} dosya daha var, okunmadı{names}. Dönüştürmek için onu (ya da "
                           "klasörünü) ayrı bir girdi olarak ver."},
    "not_a_zip": {"en": "{who} is not a valid zip file.", "tr": "{who} geçerli bir zip dosyası değil."},
    "unexpected": {"en": "unexpected error ({kind}); for details the user must run with --no-anonymize.",
                   "tr": "beklenmeyen hata ({kind}); ayrıntı için kullanıcı --no-anonim ile çalıştırmalı."},
    "no_match": {"en": "No chat matched the filter.", "tr": "Filtreye uyan sohbet bulunamadı."},
    "no_messages_count": {"en": "No messages could be parsed. Format not recognized. Number of unparsed lines: {n}.",
                          "tr": "Hiç mesaj ayrıştırılamadı. Biçim tanınmadı. Ayrıştırılamayan satır sayısı: {n}."},
    "no_messages_lines": {"en": "No messages could be parsed. Format not recognized. First 3 unparsed lines:",
                          "tr": "Hiç mesaj ayrıştırılamadı. Biçim tanınmadı. İlk 3 ayrıştırılamayan satır:"},
    "file_empty": {"en": "   (the file looks empty)", "tr": "   (dosya boş görünüyor)"},
    "empty_range": {"en": "No messages in the selected date range, skipped.",
                    "tr": "Seçilen tarih aralığında mesaj yok, atlandı."},
    "empty_range_web": {"en": "No messages in the selected range, skipped.",
                        "tr": "Seçilen aralıkta mesaj yok, atlandı."},
    "dict_missing": {"en": "name dictionary missing ({names}; expected location: {path}). Get the complete tool folder "
                           "or explicitly accept running without it: --no-dictionary",
                     "tr": "ad sözlüğü eksik ({names}; beklenen yer: {path}). Araç klasörünü eksiksiz al ya da "
                           "sözlüksüz çalışmayı açıkça kabul et: --sozluksuz"},
    "review_in_git": {"en": "the review file is not written inside a git work tree ({path}). It contains possible "
                            "real names; give a folder outside git with --review-dir.",
                      "tr": "inceleme dosyası bir git çalışma ağacının içine yazılmaz ({path}). Olası gerçek adlar "
                            "içerir; --inceleme-dizini ile git dışında bir klasör ver."},
    "review_unwritable": {"en": "the review folder cannot be created or written ({path}; {err}). No output was "
                                "written; give a writable folder outside git with --review-dir.",
                          "tr": "inceleme klasörü oluşturulamıyor ya da yazılamıyor ({path}; {err}). Hiçbir çıktı "
                                "yazılmadı; --inceleme-dizini ile yazılabilir, git dışında bir klasör ver."},
    "review_in_git_exc": {"en": "the review folder is inside a git work tree",
                          "tr": "inceleme klasörü bir git çalışma ağacının içinde"},
    "dict_missing_exc": {"en": "name dictionary (adlar/) missing; to run without it use --no-dictionary",
                         "tr": "ad sözlüğü (adlar/) eksik; sözlüksüz çalışmak için --sozluksuz"},
    "json_error": {"en": "JSON error (line {line}, column {col})", "tr": "JSON hatası (satır {line}, sütun {col})"},
    "names_unreadable": {"en": "Name file could not be read ({kind})", "tr": "Ad dosyası okunamadı ({kind})"},
    "extra_bad_kind": {"en": "unknown kind marker before ':' in a name entry (only company: is known)",
                       "tr": "bir ad girdisinde ':' öncesindeki tür imi bilinmiyor (yalnız company: tanınır)"},
    "extra_bad_name": {"en": "a name entry has no name after company:", "tr": "bir ad girdisinde company: sonrasında ad yok"},
    "bad_date": {"en": "Invalid date '{value}' (expected YYYY-MM-DD)",
                 "tr": "Geçersiz tarih '{value}' (YYYY-AA-GG olmalı)"},
    "bad_packs": {"en": "Invalid --packs value '{value}' (auto or a list of: {packs})",
                  "tr": "Geçersiz --packs değeri '{value}' (auto ya da şunların listesi: {packs})"},
    "bad_packs_env": {"en": "Invalid WA2MD_PACKS value '{value}' (auto or a list of: {packs})",
                      "tr": "Geçersiz WA2MD_PACKS değeri '{value}' (auto ya da şunların listesi: {packs})"},
    "chat_file_missing": {"en": "the file named with --chat-file is not in this input: '{name}' (in '{path}').",
                          "tr": "--chat-file ile verilen dosya bu girdide yok: '{name}' ('{path}')."},
    "chat_file_missing_red": {"en": "the file named with --chat-file is not in this input.",
                              "tr": "--chat-file ile verilen dosya bu girdide yok."},
    "other_format": {"en": "{n} line(s) in another export format are part of the message they were pasted into.",
                     "tr": "başka bir dışa aktarım biçimindeki {n} satır, içine yapıştırıldığı mesajın parçası sayıldı."},
    "not_read": {"en": "THE CHAT WAS NOT READ PROPERLY: {n} line(s) in another export format outnumber the {own} "
                       "line(s) in the format of the first message line, which decides the format of the file; the {n} "
                       "line(s) are only text inside other messages, and names in them can still be readable. Look at the top of the .txt: if the first message "
                       "line is a note or a pasted line, remove it in a copy and convert the copy; if two exports stand "
                       "in one file, convert them one by one.",
                 "tr": "SOHBET DOĞRU OKUNMADI: başka bir dışa aktarım biçimindeki {n} satır, ilk mesaj satırının "
                       "biçimindeki {own} satırdan çok. Dosyanın biçimini ilk mesaj satırı belirler; o {n} satır başka "
                       "mesajların içinde yalnız metin olarak duruyor, içlerindeki adlar okunur kalmış olabilir. .txt dosyasının başına bak: ilk mesaj satırı not "
                       "ya da yapıştırılmış bir satırsa bir kopyasında onu sil ve kopyayı dönüştür; tek dosyada iki "
                       "dışa aktarım duruyorsa ayrı ayrı dönüştür."},
    "no_sender": {"en": "no message with a sender was found: nothing was written.",
                  "tr": "gönderenli hiçbir mesaj bulunamadı: hiçbir şey yazılmadı."},
    "day_month": {"en": "day/month", "tr": "gün/ay"},
    "month_day": {"en": "month/day", "tr": "ay/gün"},
    "dates_conflict": {"en": "the dates disagree: {dmy} date(s) only work as day/month, {mdy} only as month/day; read "
                             "as {order}.",
                       "tr": "tarihler çelişiyor: {dmy} tarih yalnız gün/ay, {mdy} tarih yalnız ay/gün olabilir; {order} "
                             "olarak okundu."},
    "dates_by_time": {"en": "the numbers in the dates do not settle day and month; read as {order} from the time order "
                            "of the messages.",
                      "tr": "tarihlerdeki sayılar gün ile ayı ayırt ettirmiyor; mesajların zaman sırasından {order} "
                            "olarak okundu."},
    "dates_against_time": {"en": "the dates are read as {order}, but the messages then go back in time more often than the "
                                 "other way round. Check the dates.",
                           "tr": "tarihler {order} olarak okundu, ama mesajlar böyle öteki sıradakinden daha çok geriye "
                                 "gidiyor. Tarihleri denetle."},
    "jumps_back": {"en": "{n} large jump(s) back in time (more than {days} days), the first to {date}: the .txt may hold "
                         "pasted older lines, which are read as messages of their own. Check the chat around these dates.",
                   "tr": "zamanda {n} büyük geri sıçrama ({days} günden fazla), ilki {date} tarihine: .txt içinde "
                         "yapıştırılmış eski satırlar olabilir, bunlar ayrı mesaj olarak okunur. Bu tarihlerin "
                         "çevresini denetle."},
    "dates_invalid": {"en": "{n} record(s) with an invalid date.", "tr": "tarihi geçersiz {n} kayıt."},
    "dates_invalid_kept": {"en": "{n} record(s) with an invalid date are not messages of their own: their text is kept "
                                 "in the message before them (at the top when there is none). Check these dates.",
                           "tr": "tarihi geçersiz {n} kayıt ayrı mesaj sayılmadı: metinleri önceki mesajın içinde "
                                 "(yoksa en üstte) duruyor. Bu tarihleri denetle."},
    "lines_before": {"en": "{n} line(s) before the first message are not a message: kept at the top of the output.",
                     "tr": "ilk mesajdan önceki {n} satır mesaj değil: çıktının en üstünde duruyor."},
    "txt_size": {"en": "{lines} message lines, {kb} KB", "tr": "{lines} mesaj satırı, {kb} KB"},
    "several_chats": {"en": "{n} chat files in the input. Read: {read}. Skipped: {skipped}. To read another one: "
                            "--chat-file NAME.",
                      "tr": "girdide {n} sohbet dosyası var. Okunan: {read}. Atlanan: {skipped}. Başkasını okumak "
                            "için: --chat-file AD."},
    "txt_attached": {"en": "{n} .txt attachment(s) of the chat are handled as attachments, not read as a chat{names}",
                     "tr": "sohbetin {n} .txt eki sohbet olarak okunmadı, ek olarak işlendi{names}"},
    "txt_other": {"en": "{n} other .txt file(s) that are not the chat were not read{names}",
                  "tr": "sohbet olmayan başka {n} .txt dosyası okunmadı{names}"},
    # ---- per-chat summary (stdout) ----
    "summary": {"en": "[{shown}] {real} messages, {copied} media copied, {missing} media missing -> {path}",
                "tr": "[{shown}] {real} mesaj, {copied} medya kopyalandı, {missing} medya eksik -> {path}"},
    "summary_days": {"en": "   first {first}, last {last}: compare the number of messages and these dates with the phone",
                     "tr": "   ilk {first}, son {last}: mesaj sayısını ve bu tarihleri telefonla karşılaştır"},
    "packs_auto": {"en": "   Language packs (auto, from the chat text): {codes} - {n} of {total}",
                   "tr": "   Dil paketleri (otomatik, sohbet metninden): {codes} - {total} paketten {n}"},
    "attach_warn": {"en": "   WARNING: attachments: {c} copied, manual check needed ({cd}); {s} not copied ({sd}) -> {path}",
                    "tr": "   UYARI: ekler: {c} kopyalandı, elle kontrol gerekli ({cd}); {s} kopyalanmadı ({sd}) -> {path}"},
    "media_warn": {"en": "   WARNING: {n} media/attachment files were copied as they are and are NOT anonymized (faces, ID "
                         "documents, bank cards, screenshots with names). Use --no-media before sharing.",
                   "tr": "   UYARI: {n} medya/ek dosyası olduğu gibi kopyalandı ve anonimleştirilmedi (yüzler, kimlik "
                         "belgeleri, banka kartları, ad içeren ekran görüntüleri). Paylaşmadan önce --medya-yok kullan."},
    "masked": {"en": "   masked: {counts}", "tr": "   maskelenen: {counts}"},
    "no_dict_warn": {"en": "   WARNING: name dictionary MISSING (--no-dictionary): names that the dictionary or "
                           "honorifics would find were not masked, the suspect-remaining count is incomplete",
                     "tr": "   UYARI: ad sözlüğü YOK (--sozluksuz): sözlük/hitapla bulunacak adlar maskelenmedi, "
                           "şüpheli kalan sayımı eksik"},
    "review_summary": {"en": "   suspect remaining: {n} words ({first} priority), {passes} occurrences -> {path} "
                             "(outside the output; contains possible real names, do not share, for your eyes only)",
                       "tr": "   şüpheli kalan: {n} sözcük ({first} öncelikli), {passes} geçiş -> {path} (çıktının "
                             "dışında; olası gerçek adlar içerir, paylaşma, yalnız sen bak)"},
    "review_zero": {"en": "   suspect remaining: 0", "tr": "   şüpheli kalan: 0"},
    "review_count_only": {"en": "   suspect remaining: {n} words (masked in the browser tab: the word list stays there and "
                                "is not written; for the list use the console path, `snippet` + `import`)",
                          "tr": "   şüpheli kalan: {n} sözcük (maskeleme tarayıcı sekmesinde yapıldı: sözcük listesi orada "
                                "kalır, yazılmaz; liste için konsol yolunu kullan, `snippet` + `import`)"},
    "web_masked_cleared": {"en": "leak check: {n} more names or numbers masked, {hidden} messages left out.",
                           "tr": "sızıntı denetimi: {n} ad ya da numara daha maskelendi, {hidden} mesaj çıkarıldı."},
    "web_masked_leak": {"en": "the masked text still shows {n} raw name / number / e-mail match(es): nothing was written "
                              "(the check runs in the browser tab; the console path, `snippet` + `import`, writes the "
                              "file and the review list).",
                        "tr": "maskelenmiş metinde hâlâ {n} ham ad / numara / e-posta eşleşmesi var: hiçbir şey "
                              "yazılmadı (denetim tarayıcı sekmesinde yapılır; konsol yolu, `snippet` + `import`, "
                              "dosyayı ve inceleme listesini yazar)."},
    "web_rows_missing": {"en": "{n} rows were listed by WhatsApp Web but not drawn, {gaps} places were jumped over: messages may be missing.",
                         "tr": "WhatsApp Web {n} satırı listeledi ama çizmedi, {gaps} yer atlandı: mesaj eksik olabilir."},
    "web_albums": {"en": "{messages} messages have more pictures than WhatsApp Web shows as tiles (\"+N\"): {got} of {want} pictures were saved, the others are MISSING in the output.",
                   "tr": "{messages} mesajda WhatsApp Web'in gösterdiği karelerden çok fotoğraf var (\"+N\"): kaydedilen fotoğraf {got}/{want}, ötekiler çıktıda EKSİK."},
    "web_albums_unsure": {"en": "In {unsure} of them the exact number of pictures is not certain.",
                          "tr": "Bunların {unsure} tanesinde fotoğraf sayısı kesin değil."},
    "web_rows_unread": {"en": "{n} messages were drawn by WhatsApp Web but could not be read (a kind wa2md does not read, such as a poll, or one whose sender side does not show): they are NOT in the output.",
                        "tr": "WhatsApp Web {n} mesajı çizdi ama mesaj okunamadı (wa2md'nin okumadığı bir tür, örneğin anket, ya da kimden geldiği belli olmayan mesaj): çıktıda YOK."},
    "web_rows_cut": {"en": "{n} long messages were not opened to their end by WhatsApp Web: the end of their text is MISSING in the output.",
                     "tr": "WhatsApp Web {n} uzun mesajı sonuna kadar açmadı: metinlerinin sonu çıktıda EKSİK."},
    "web_days_unsure": {"en": "{n} messages have no date of their own on the page: they are in the output, their DAY is not certain.",
                        "tr": "{n} mesajın sayfada kendi tarihi yok: mesajlar çıktıda, GÜNLERİ kesin değil."},
    "web_start_unsure": {"en": "it is not certain that the chat was read back to the asked start ({why}; read back to: {oldest}): "
                               "older messages may be missing. Run it again (what the word means: docs/whatsapp-web.md).",
                         "tr": "sohbetin istenen başlangıca kadar okunduğu kesin değil ({why}; geriye doğru okunan gün: {oldest}): "
                               "daha eski mesajlar eksik olabilir. Yeniden çalıştır (sözcüğün anlamı: docs/tr/whatsapp-web.md)."},
    "web_masked_incomplete": {"en": "messages may be missing (reason: {reason}): nothing was written. Run it again; if it repeats, use another date range (what the reasons mean: docs/whatsapp-web.md).",
                              "tr": "mesaj eksik olabilir (neden: {reason}): hiçbir şey yazılmadı. Yeniden çalıştır; yinelenirse başka bir tarih aralığı ver (nedenlerin anlamı: docs/tr/whatsapp-web.md)."},
    "web_masked_mismatch": {"en": "the masked chat has {got} messages, {want} were expected: nothing was written.",
                            "tr": "maskelenmiş sohbette {got} mesaj var, {want} bekleniyordu: hiçbir şey yazılmadı."},
    "limit_note": {"en": "Mode: removal of direct identifiers. In the legal sense (for example under the Turkish KVKK) "
                         "the result is NOT anonymous while content that identifies people remains in the text or photos, "
                         "or while the original chat exists: names that are not in a dictionary and nicknames, photo "
                         "content (faces, screenshots; use --no-media for output without photos), the content of "
                         "copied attachments, exact timestamps, places and writing style can still identify people.",
                   "tr": "Mod: doğrudan tanımlayıcıların kaldırılması. KVKK açısından sonuç, metinde/fotoğraflarda "
                         "kimliği belli eden içerik kaldığı sürece veya özgün sohbet durdukça anonim SAYILMAZ: "
                         "sözlükte olmayan adlar ve takma adlar, fotoğraf içeriği (yüzler, ekran görüntüleri; "
                         "fotoğrafsız çıktı için --medya-yok), kopyalanan eklerin içeriği, kesin zaman damgaları, "
                         "yerler ve yazım üslubu kişileri yine belli edebilir."},
    # ---- review file (operator-only text file) ----
    "review_head": {"en": "# MAY CONTAIN REAL NAMES - DO NOT SHARE, DO NOT COMMIT. Words left unmasked for {shown} "
                          "that could be names.\n"
                          "# The file is kept outside the output folder, in the user state folder. Words and example\n"
                          "# contexts are taken from the text AFTER masking: the file only shows what already stands\n"
                          "# as-is in the output text, never a masked name. It still flags which remaining word could\n"
                          "# be a name, so do not share it together with the output. Give the ones that are real\n"
                          "# names with --extra-names and re-run on the same input.\n"
                          "# word<TAB>occurrences<TAB>reason<TAB>example context (at most 3)\n",
                    "tr": "# OLASI GERÇEK ADLAR İÇERİR - PAYLAŞMA, COMMIT ETME. {shown} için maskelenmeden kalan, ad "
                          "olabilecek\n"
                          "# sözcükler. Dosya çıktı klasörünün dışında, kullanıcı durum klasöründe tutulur. Sözcükler ve "
                          "örnek\n"
                          "# bağlamlar maskelemeden SONRAKİ metinden alınır: yalnız çıktı metninde zaten olduğu gibi "
                          "duran şeyleri\n"
                          "# gösterir, maskelenmiş bir adı göstermez. Ama kalan sözcüğün ad olabileceğini işaretler; "
                          "bu yüzden\n"
                          "# çıktıyla birlikte paylaşma. Gerçek ad olanları --ek-adlar ile verip aynı girdiyle yeniden "
                          "çalıştır.\n"
                          "# sözcük<TAB>geçiş<TAB>neden<TAB>örnek bağlam (en çok 3)\n"},
    "why_honorific": {"en": "before an honorific, not in the dictionary (sentence start) - look at this first",
                  "tr": "hitaptan önce, sözlükte yok (cümle başı) - önce buna bak"},
    "why_capitalized": {"en": "name that is also an ordinary word, capitalized (sentence start) - look at this first",
                  "tr": "sözcük anlamı da olan ad, büyük harfle (cümle başı) - önce buna bak"},
    "why_lowercase": {"en": "name that is also an ordinary word, lower case (mostly ordinary words)",
                  "tr": "sözcük anlamı da olan ad, küçük harfle (çoğu sıradan sözcük)"},
    # ---- wa_web.py ----
    "web_not_bundle": {"en": "bundle part {no} is not a wa-web-bundle file.",
                       "tr": "paket parçası {no} bir wa-web-bundle dosyası değil."},
    "web_no_final": {"en": "Final bundle part not found: the collection may have been cut short.",
                     "tr": "Son paket (final) bulunamadı: toplama yarıda kesilmiş olabilir."},
    "web_missing_parts": {"en": "Missing bundle part(s): {parts}", "tr": "Eksik paket parçası: {parts}"},
    "web_incomplete": {"en": "   Note: the collection did not finish; the newest checkpoint (part {no}) was used, messages "
                             "collected after it are missing.",
                       "tr": "   Not: toplama bitmedi; en yeni ara kayıt (parça {no}) kullanıldı, ondan sonra toplanan "
                             "mesajlar eksik."},
    "web_stopped": {"en": "   Note: the collection was stopped early; older messages are not included.",
                    "tr": "   Not: toplama erken durduruldu; daha eski mesajlar dahil değil."},
    "web_seal_no_key": {"en": "the key of these sealed bundles is not in the user state folder (bundles from another computer "
                               "or user, or the key was already used and deleted).",
                        "tr": "bu mühürlü paketlerin anahtarı kullanıcı durum klasöründe yok (başka bilgisayarın ya da "
                              "kullanıcının paketleri, ya da anahtar kullanılıp silinmiş)."},
    "web_seal_bad": {"en": "sealed bundle part {no} failed the integrity check (damaged file or wrong key).",
                     "tr": "mühürlü paket parçası {no} bütünlük denetimini geçemedi (bozuk dosya ya da yanlış anahtar)."},
    "web_key_kept": {"en": "   Key kept: {done} of {total} sessions of this run are imported; the key is deleted when the last one is.",
                     "tr": "   Anahtar duruyor: bu koşunun {total} oturumundan {done} tanesi içe aktarıldı; sonuncusunda anahtar silinir."},
    "web_key_kept_bundles": {"en": "   Key kept: sealed bundle files of this run that were not converted are still in the input; "
                                   "the key is deleted when they are.",
                             "tr": "   Anahtar duruyor: bu koşunun dönüştürülmemiş mühürlü paket dosyaları girdide duruyor; "
                                   "onlar dönüşünce anahtar silinir."},
    "web_seal_format": {"en": "sealed bundle part {no} uses the seal format {alg}, which this version does not read (it is not a "
                              "damaged file); import it with the version of wa2md that wrote it.",
                        "tr": "mühürlü paket parçası {no} bu sürümün okumadığı mühür biçimini ({alg}) kullanıyor (bozuk dosya "
                              "değil); onu yazan wa2md sürümüyle içe aktarın."},
    "web_deleted": {"en": "   {n} converted bundle file(s) deleted (--keep-bundles keeps them).",
                    "tr": "   Dönüştürülen {n} paket dosyası silindi (--keep-bundles saklar)."},
    "web_parts_kept": {"en": "   The collection has no final part: the bundle files stay where they are; import them "
                             "again together with the final part if it turns up.",
                       "tr": "   Toplamanın son parçası yok: paket dosyaları yerinde kalır; son parça bulunursa "
                             "onunla birlikte yeniden içe aktarın."},
    "web_salvage": {"en": "   The collection did not finish: converting what was collected (checkpoints).",
                    "tr": "   Toplama bitmedi: toplananlar (ara kayıtlar) dönüştürülüyor."},
    "web_parts_left": {"en": "   Bundle parts that could not be converted are kept in {path}. They cannot be imported later: "
                             "the key of an `export` run lives only in memory, so the chat text in them (encrypted) can no "
                             "longer be opened; parts without text hold photos only. Delete the folder when you do not need them.",
                       "tr": "   Dönüştürülemeyen paket parçaları {path} klasöründe duruyor. Sonradan içe aktarılamazlar: "
                             "`export` koşusunun anahtarı yalnız bellekte durur, içlerindeki (şifreli) sohbet metni artık "
                             "açılamaz; metinsiz parçalar yalnız fotoğraf içerir. Gerekmiyorsa klasörü silin."},
    "web_run_stopped": {"en": "Stopped by the user: {n} remaining chat(s) were not collected.",
                        "tr": "Kullanıcı durdurdu: kalan {n} sohbet toplanmadı."},
    "web_delete_failed": {"en": "   {n} bundle file(s) could not be deleted; delete them by hand (they hold the unmasked chat).",
                          "tr": "   {n} paket dosyası silinemedi; elle silin (maskelenmemiş sohbeti içerir)."},
    "web_no_bundles": {"en": "wa-bundle-*.json not found.", "tr": "wa-bundle-*.json bulunamadı."},
    "web_skipped_media": {"en": "   {n} video/audio/document items could not be downloaded, written as placeholder lines.",
                          "tr": "   {n} video/ses/belge indirilemedi, yer tutucu satır olarak yazıldı."},
    "web_older_on_phone": {"en": "   Note: older messages are on the phone; the WhatsApp Web button 'Click here to get "
                                 "older messages from your phone' appeared (the script did not click it).",
                           "tr": "   Not: daha eski mesajlar telefonda; WhatsApp Web'de 'Telefonunuzdaki eski mesajları "
                                 "almak için buraya tıklayın' düğmesi göründü (betik tıklamadı)."},
    "web_done": {"en": "Done: {done} chats written, {failed} skipped/failed.",
                 "tr": "Bitti: {done} sohbet yazıldı, {failed} atlandı/hatalı."},
    "web_chats_empty": {"en": "--chats is empty.", "tr": "--chats boş."},
    "web_snippet_ready": {"en": "\n[{kb} KB of JS ready; {copied}]\n", "tr": "\n[{kb} KB JS hazır; {copied}]\n"},
    "web_copied": {"en": "copied to the clipboard", "tr": "panoya kopyalandı"},
    "web_not_copied": {"en": "clipboard not available, copy the text above", "tr": "pano kullanılamadı, yukarıyı kopyala"},
    "web_snippet_steps": {"en": "Steps: 1) In the WhatsApp Web tab press F12 -> Console. 2) Paste (the first time Chrome asks "
                                "you to type 'allow pasting'), Enter. 3) Watch the '[wa] ...' progress lines in the console; "
                                "when it finishes the bundles are downloaded to your Downloads folder (if Chrome asks about "
                                "'downloading multiple files', allow it). 4) python wa_web.py import <Downloads> --out <folder>",
                          "tr": "Adımlar: 1) WhatsApp Web sekmesinde F12 -> Console. 2) Yapıştır (Chrome ilk seferde "
                                "'allow pasting' yazmanı ister), Enter. 3) Konsolda '[wa] ...' ilerleme satırlarını izle; "
                                "bitince paketler İndirilenler'e iner (Chrome 'birden çok dosya indirme' sorarsa İzin ver). "
                                "4) python wa_web.py import <İndirilenler> --out <klasör>"},
    "web_required_step": {"en": "Could not connect to Chrome via remote debugging (experimental path, connection not verified).\n"
                                "The working path is the console path: `python wa_web.py snippet --chats \"Name\"` prints the "
                                "ready-made JS and copies it to the clipboard; paste it into F12 -> Console in the WhatsApp tab; "
                                "convert the downloaded wa-bundle-*.json files with "
                                "`python wa_web.py import <folder> --out <folder>`.\n"
                                "(For CDP: allow remote debugging at chrome://inspect/#remote-debugging and click 'Allow' in the "
                                "permission dialog.)",
                          "tr": "Chrome'a uzaktan hata ayıklama ile bağlanılamadı (deneysel yol, bağlantı doğrulanmadı).\n"
                                "Çalışan yol: konsol yolu. `python wa_web.py snippet --chats \"Ad\"` komutu hazır JS'yi "
                                "yazdırır ve panoya kopyalar; WhatsApp sekmesinde F12 -> Console'a yapıştır; inen "
                                "wa-bundle-*.json dosyalarını `python wa_web.py import <klasör> --out <klasör>` ile "
                                "Markdown'a çevir.\n"
                                "(CDP için: chrome://inspect/#remote-debugging'de uzaktan hata ayıklamaya izin ver ve izin "
                                "penceresinde 'İzin ver'e tıkla.)"},
    "web_bad_port_file": {"en": "DevToolsActivePort file is invalid ({path}).", "tr": "DevToolsActivePort dosyası geçersiz ({path})."},
    "web_connecting": {"en": "Connecting to Chrome (experimental)... If Chrome shows a permission dialog, click 'Allow'.",
                       "tr": "Chrome'a bağlanılıyor (deneysel)... Chrome bir izin penceresi gösterirse 'İzin ver'e tıkla."},
    "web_connect_failed": {"en": "Could not connect to Chrome ({kind}).", "tr": "Chrome'a bağlanılamadı ({kind})."},
    "web_no_playwright": {"en": "playwright is not installed (CDP path only). `.venv\\Scripts\\pip install -r requirements.txt`; "
                                "for the console path use the `snippet` command.",
                          "tr": "playwright kurulu değil (yalnız CDP yolu için). `.venv\\Scripts\\pip install -r "
                                "requirements.txt`; konsol yolu için `snippet` komutunu kullan."},
    "web_total": {"en": "Total: {n} chats.", "tr": "Toplam {n} sohbet."},
    "web_collect_failed": {"en": "collection failed", "tr": "toplama başarısız"},
    "web_collect_failed_kind": {"en": "collection failed ({kind}).", "tr": "toplama başarısız ({kind})."},
    # ---- help text ----
    "help_chat_file": {"en": "name of the chat .txt to read when the input holds several (default: the one with the "
                             "most message lines)",
                       "tr": "girdide birden çok sohbet .txt'si varsa okunacak dosyanın adı (varsayılan: mesaj "
                             "satırı en çok olan)"},
    "help_lang": {"en": "language of help, console messages and the labels written into the output (Chat-N, Person N, "
                        "[phone] / Sohbet-N, Kişi N, [telefon]); default: English; environment variable WA2MD_LANG",
                  "tr": "yardım, konsol iletileri ve çıktıya yazılan etiketlerin dili (Chat-N, Person N, [phone] / "
                        "Sohbet-N, Kişi N, [telefon]); varsayılan: İngilizce; ortam değişkeni WA2MD_LANG"},
    "help_packs": {"en": "language packs used to find names in the chat text: auto (default: chosen per chat from its "
                         "messages), or a list such as en, tr, en,tr; environment variable WA2MD_PACKS",
                   "tr": "sohbet metninde ad aramak için dil paketleri: auto (varsayılan: her sohbet için mesajlarından "
                         "seçilir) ya da en, tr, en,tr gibi bir liste; ortam değişkeni WA2MD_PACKS"},
    "help_description": {"en": "Converts WhatsApp chat exports to Markdown.",
                         "tr": "WhatsApp sohbet dışa aktarımını Markdown'a çevirir."},
    "help_inputs": {"en": "zip, extracted folder, a folder containing zips, or the JSON of WhatsApp-Chat-Exporter "
                          "(.json, or a folder or zip with it)",
                    "tr": "zip, çıkarılmış klasör, zip'lerin bulunduğu klasör ya da WhatsApp-Chat-Exporter JSON'u "
                          "(.json veya onu içeren klasör ya da zip)"},
    "help_out": {"en": "output folder", "tr": "çıktı klasörü"},
    "help_only": {"en": 'chat name filter, comma-separated: "ali,veli"',
                  "tr": 'sohbet adı filtresi, virgülle: "naime,mehmet"'},
    "help_name": {"en": "set the chat name by hand (when anonymizing: this label instead of Sohbet-N)",
                  "tr": "sohbet adını elle belirle (anonimde: Sohbet-N yerine bu etiket)"},
    "help_no_media": {"en": "leave media out of the output (a 'media not included' note is written instead); photos are not "
                            "anonymized (faces, screenshots, documents), recommended for output you will share",
                      "tr": "medyayı çıktıya koyma (yerine 'medya dahil edilmemiş' notu); fotoğraflar anonimleştirilmez "
                            "(yüzler, ekran görüntüleri, belgeler), paylaşılacak çıktı için önerilir"},
    "help_copy_documents": {"en": "when anonymizing, only images, video and audio are copied by default; with this option the "
                                  "other attachments are copied too (contact card, PDF, office document, archive, unknown or "
                                  "extension-less file). They are not anonymized; they may contain names, numbers, signatures",
                            "tr": "anonim modda varsayılan olarak yalnız görüntü, video ve ses kopyalanır; bu seçenekle diğer "
                                  "ekler de (kişi kartı, PDF, ofis belgesi, arşiv, bilinmeyen/uzantısız dosya) kopyalanır. "
                                  "Bunlar anonimleştirilmez; içlerinde ad, numara, imza olabilir"},
    "help_anonymize": {"en": "anonymization (removal of direct identifiers); ON by default, turn off with --no-anonymize. "
                             "Person names become 'Person N', chat/folder/file name 'Chat-N' (N: position in this run), "
                             "phone -> [phone], e-mail -> [email], IBAN -> [iban], national ID -> [national-id], plate -> "
                             "[plate], trade name (a distinctive name before a sector word such as haulage/freight/logistics "
                             "or before a legal form such as Ltd/Limited/Inc/LLC; see docs/anonymization.md) and sector domain name -> "
                             "[company], the path of a link with a masked domain -> [path]; participant "
                             "names (senders and the people in system lines; full name, a first name alone when unambiguous, "
                             "inflected forms like \"Naime'ye\"), names found in the name dictionary, with an honorific, in a "
                             "contact field or next to a phone are masked in message text too; the chat name only in the "
                             "title, in system lines and in file names. The real name <-> label mapping is written nowhere "
                             "(file, console). This mode is 'removal of direct identifiers'; in the legal sense (for example under the "
                             "Turkish KVKK) it does NOT count as anonymous while content that identifies people remains in the "
                             "text/photos or while the original chat exists: names of non-participants, photo content (faces, "
                             "screenshots, documents; use --no-media if you will share), exact timestamps, places and writing "
                             "style can still identify a person. The labels follow --lang (English by default; Turkish "
                             "labels Kişi N, Sohbet-N, [telefon] ... with --lang tr; see docs/language-support.md)",
                       "tr": "anonimleştirme (doğrudan tanımlayıcıların kaldırılması); varsayılan AÇIK, kapatmak için "
                             "--no-anonim. Kişi adları 'Kişi N', sohbet/klasör/dosya adı 'Sohbet-N' (N: bu çalıştırmadaki "
                             "sıra), telefon -> [telefon], e-posta -> [e-posta], IBAN -> [iban], T.C. kimlik no -> [tckn], "
                             "plaka -> [plaka], ticari ad (nakliyat/nakliye/lojistik/taşımacılık önündeki ad ya da "
                             "Ltd./Şti./A.Ş. biçimli ad, ilan imi gerekmeden; kargo/transport/şirketi ile kurulan ad ve küçük "
                             "harfli ad yalnız telefonlu ya da iletişim alanlı ilan mesajında; dışlananlar: genel niteleme "
                             "listesi ve ilan sözlüğü, yalnız yer adı, hitap öbeği; bkz. docs/tr/anonymization.md) ve nakliye alan adı -> "
                             "[firma], maskeli alan adlı bağlantının yolu -> [yol]; katılımcı adları (gönderenler ve sistem "
                             "satırlarındaki kişiler; ad-soyad, belirsiz değilse yalnız ad, 'Naime'ye' gibi ekli biçimler), ad "
                             "sözlüğündeki, hitaplı ve iletişim alanındaki ya da telefon yanındaki adlar mesaj metninde de "
                             "maskelenir; sohbet adı yalnız başlıkta, sistem satırlarında ve dosya adlarında. Gerçek ad <-> "
                             "etiket eşlemesi hiçbir yere (dosya, konsol) yazılmaz. Bu mod 'doğrudan tanımlayıcıların "
                             "kaldırılması'dır; KVKK açısından metinde/fotoğraflarda kimliği belli eden içerik kaldığı sürece "
                             "veya özgün sohbet durdukça anonim SAYILMAZ: katılımcı olmayan kişilerin adları, fotoğraf içeriği "
                             "(yüzler, ekran görüntüleri, belgeler; paylaşacaksan --medya-yok kullan), kesin zaman damgaları, "
                             "yerler ve yazım üslubu kişiyi yine belli edebilir"},
    "help_extra_names": {"en": 'NOT needed in a normal run (names are found automatically). Backup only: names you saw '
                               'in the review file are real, or names that are not in the dictionary, comma-separated '
                               '("First Last,Nickname") or @file (one name per line). Masked in every form like a participant. '
                               'A business or brand name is written company:NAME and gets the company label',
                         "tr": 'normal çalıştırmada GEREKMEZ (adlar otomatik bulunur). Yalnız yedek: inceleme dosyasında '
                               'gerçek ad olduğunu gördüğün ya da sözlükte olmayan adlar, virgülle ("Ad Soyad,Takma") veya '
                               '@dosya (satır başına bir ad). Katılımcı gibi her biçimiyle maskelenir. İşletme ya da marka '
                               'adı company:AD diye yazılır ve firma etiketini alır'},
    "help_review_dir": {"en": "folder for the suspect-remaining words file (default: the user state folder, e.g. "
                              "~/.local/state/wa2md/inceleme/<time>-<digest>; outside the output folder). The inside of a "
                              "git work tree is not accepted",
                        "tr": "şüpheli kalan sözcükler dosyasının klasörü (varsayılan: kullanıcı durum klasörü, ör. "
                              "~/.local/state/wa2md/inceleme/<zaman>-<özet>; çıktı klasörünün dışında). Git çalışma "
                              "ağacının içi kabul edilmez"},
    "help_no_dict": {"en": "run even if the name dictionary or place list (adlar/*.txt) is missing (not recommended: names "
                           "that the dictionary or honorifics would find are not masked). Without this option an "
                           "anonymized run fails when the dictionary is missing",
                     "tr": "ad sözlüğü ya da yer listesi (adlar/*.txt) eksikse yine de çalış (önerilmez: sözlük/hitapla "
                           "bulunacak adlar maskelenmez). Sözlük yokken bu seçenek olmadan anonim çalıştırma hata verir"},
    "help_web_description": {"en": "Exports WhatsApp Web chats to Markdown (read-only).",
                             "tr": "WhatsApp Web sohbetlerini Markdown'a aktarır (salt okunur)."},
    "help_max_messages": {"en": "newest N messages", "tr": "en yeni N mesaj"},
    "help_web_no_media": {"en": "do not download media / leave it out of the output; photos are not anonymized (faces, "
                                "screenshots, documents), recommended for output you will share",
                          "tr": "medya indirme / çıktıya koyma; fotoğraflar anonimleştirilmez (yüzler, ekran görüntüleri, "
                                "belgeler), paylaşılacak çıktı için önerilir"},
    "help_web_import_no_media": {"en": "leave media out of the output (photos in the bundle are not copied); photos are not "
                                       "anonymized (faces, screenshots, documents), recommended for output you will share",
                                 "tr": "medyayı çıktıya koyma (paketteki fotoğraflar kopyalanmaz); fotoğraflar anonimleştirilmez "
                                       "(yüzler, ekran görüntüleri, belgeler), paylaşılacak çıktı için önerilir"},
    "help_keep_bundles": {"en": "keep the bundle files after a successful conversion (default: they are deleted, "
                                "because they hold the unmasked chat)",
                          "tr": "başarılı dönüştürmeden sonra paket dosyalarını sakla (varsayılan: silinir, çünkü "
                                "maskelenmemiş sohbeti içerirler)"},
    "help_checkpoint_minutes": {"en": "write a checkpoint part with all rows collected so far every N minutes "
                                      "(default 10, 0 = off); an unfinished collection can be imported from it",
                                "tr": "her N dakikada bir o ana kadar toplanan tüm satırlarla bir ara kayıt parçası yaz "
                                      "(varsayılan 10, 0 = kapalı); bitmemiş bir toplama ondan içe aktarılabilir"},
    "help_older_from_phone": {"en": "at the start of the chat click the 'get older messages from your phone' button "
                                    "(default: do not click)",
                              "tr": "sohbet başında 'telefondaki eski mesajları al' düğmesine tıkla (varsayılan: tıklama)"},
    "help_user_data_dir": {"en": "(CDP) Chrome user data folder (DevToolsActivePort is looked up here)",
                           "tr": "(CDP) Chrome kullanıcı verisi klasörü (DevToolsActivePort burada aranır)"},
    "help_snippet": {"en": "print the ready-made JS to paste into the console / copy it to the clipboard",
                     "tr": "konsola yapıştırılacak hazır JS'yi yazdır/panoya kopyala"},
    "help_chats": {"en": 'comma-separated: "Ali Veli,Sample Group"', "tr": 'virgülle: "Ali Veli,Örnek Grup"'},
    "help_bundle_paths": {"en": "bundle files or a folder", "tr": "paket dosyaları veya klasör"},
    "help_import": {"en": "convert downloaded wa-bundle-*.json bundles to Markdown",
                    "tr": "indirilen wa-bundle-*.json paketlerini Markdown'a çevir"},
    "core_no_runtime": {
        "en": "the masking engine cannot start: the Python package 'wasmtime' is not installed. Install wa2md with pip "
              "(python -m pip install .) or install the package alone: python -m pip install wasmtime",
        "tr": "maskeleme motoru başlatılamıyor: 'wasmtime' Python paketi kurulu değil. wa2md'yi pip ile kurun "
              "(python -m pip install .) ya da yalnız paketi kurun: python -m pip install wasmtime"},
    "core_no_module": {
        "en": "the masking engine cannot start: wa2md_assets/wa2md_core.wasm is missing or damaged. Install wa2md again",
        "tr": "maskeleme motoru başlatılamıyor: wa2md_assets/wa2md_core.wasm yok ya da bozuk. wa2md'yi yeniden kurun"},
    "help_list": {"en": "(CDP, experimental) print the chat names (opens no chat)",
                  "tr": "(CDP, deneysel) sohbet adlarını yazdır (sohbet açmaz)"},
    "help_export": {"en": "(CDP, experimental) export the named chats straight to Markdown",
                    "tr": "(CDP, deneysel) adlı sohbetleri doğrudan Markdown'a aktar"},
}


# ---------------------------------------------------------------- language pack
# wa2md_lang is the ONE source of words, language-specific patterns and output labels (see docs/language-packs.md).
# The masking rules built from a pack live in the core (core/, issue #26): this module keeps the active pack object for
# what stays here (reading an export, the labels of the Markdown writer) and tells the core which pack state applies.
_HERE = os.path.dirname(os.path.abspath(__file__))
_P = wa2md_lang.load_pack(wa2md_lang.DEFAULT_PACK)     # active pack
_L = _P.labels                                         # its output labels
_LISTS = {}         # dictionary files found missing on disk (cache; cleared when the pack changes, tests clear it too)


def active_pack():
    """The language pack set in use (wa_web reads its export words here; they are the same in every pack set)."""
    return _P


# ---------------------------------------------------------------- pack selection (per chat) and output labels
# ONE rule, applied by the core for every chat (phone export and WhatsApp Web path), see select_packs():
#   packs  = --packs, else WA2MD_PACKS, else "auto": detect_packs() on the chat's own message texts;
#   labels = the label set of the message language (--lang, else WA2MD_LANG, else English), see output_labels().
# The export's own words (system lines, attachment markers) are always those of every shipped pack, whatever the
# selection: a Turkish chat exported from an English-language phone has English system lines and Turkish messages.
_PACKS = [None]     # set by init_lang() for one main() call; None = follow WA2MD_PACKS / auto
_PACKS_ENV_BAD = [None]     # invalid WA2MD_PACKS value seen by init_lang() (reported by check_packs_env)
_PINNED = [False]   # use_pack(<pack>) pins a pack for library callers and tests; use_pack(None) returns to select_packs
_PIN = [None]       # the pin as the core takes it: (set key, pack as JSON or None for a shipped pack set)
_ACTIVE_KEY = [None]    # pack set key ('tr+en@en') the core selected last; None after use_pack(None)
_SENT = [None]      # engine state the core has (see _sync)
_RESET = [False]    # use_pack(None) not yet passed on
_SET_KEYS = {}      # exported pack set as JSON text -> its key in the core


def _norm_packs(value):
    """'auto' -> 'auto'; 'tr', 'en,tr', 'EN TR' -> ('tr', 'en') (shipped order); unknown or empty -> None."""
    v = (value or "").strip().lower()
    if v == "auto":
        return "auto"
    codes = [c for c in re.split(r"[,+\s]+", v) if c]
    if not codes or any(c not in wa2md_lang.PACKS for c in codes):
        return None
    return tuple(c for c in wa2md_lang.PACKS if c in codes)


def current_packs():
    return _PACKS[0] or _norm_packs(os.environ.get("WA2MD_PACKS")) or "auto"


def output_labels():
    """The output label set: the pinned pack's labels, else the label set of the message language."""
    return _L if _PINNED[0] else wa2md_lang.load_pack(current_lang()).labels


def _set_pack(new):
    global _P, _L
    _P, _L = new, new.labels
    _LISTS.clear()
    _build_export()


def _pack_files(kind_files):
    return (kind_files,) if isinstance(kind_files, str) else tuple(kind_files)     # tuple: merged pack set


def _on_disk(fn):
    """Is this dictionary file of the pack readable next to the tool (adlar/)? The core carries its own copy of the
    shipped dictionaries; a file missing here is reported to it as missing, so a tool folder without dictionaries
    behaves as before (no dictionary names, see --no-dictionary)."""
    try:
        with open(os.path.join(_HERE, _P.dictionary_dir, fn), encoding="utf-8"):
            return True
    except OSError:
        return False


def missing_name_lists():
    """Dictionary files of the active pack set that are missing (anonymized runs treat this as an error, see
    --no-dictionary)."""
    if "missing" not in _LISTS:
        files = _P.dictionary_files
        _LISTS["missing"] = [fn for kind in ("given", "surname", "ambiguous", "places", "common")
                             for fn in _pack_files(files.get(kind, ())) if not _on_disk(fn)]
    return list(_LISTS["missing"])


def _engine_missing():
    """Missing dictionary files of every shipped pack and of the active one: the core's dictionary state."""
    if "engine" not in _LISTS:
        packs = [*(wa2md_lang.load_pack(c) for c in wa2md_lang.PACKS), _P]
        names = dict.fromkeys(fn for p in packs for kind in p.dictionary_files.values() for fn in _pack_files(kind))
        _LISTS["engine"] = tuple(sorted(fn for fn in names if not _on_disk(fn)))
    return _LISTS["engine"]


def _sync():
    """Give the core the engine state of this module before a request: message language, --packs, the pin, missing
    dictionaries. Sent only when it changed."""
    packs = current_packs()
    cfg = (wa2md_core.GENERATION[0], current_lang(), packs, _PIN[0][0] if _PINNED[0] else None, _engine_missing())
    if cfg == _SENT[0] and not _RESET[0]:
        return
    req = {"lang": cfg[1], "packs": packs if packs == "auto" else list(packs), "pinned": cfg[3], "missing": list(cfg[4]),
           "reset": _RESET[0] and not _PINNED[0]}
    if _PINNED[0] and _PIN[0][1] is not None:
        req["pack"] = _PIN[0][1]
    _SENT[0] = None
    wa2md_core.call("config", **req)
    _SENT[0], _RESET[0] = (wa2md_core.GENERATION[0], *cfg[1:]), False


def _unit(f, *a):
    """One pure function of the core on the current engine state."""
    _sync()
    return wa2md_core.unit(f, *a)


def _web(f, *a):
    """One function of the core's rows -> messages code (op `web`, core/src/web.rs) on the current engine state ->
    its reply dict. wa_web.py builds the messages of a WhatsApp Web bundle through it."""
    _sync()
    return wa2md_core.call("web", f=f, a=list(a))


def _jmsg(m):
    d = {"s": m.get("sender")}
    if "parts" in m:
        d["p"] = [[k, v] for k, v in m["parts"]]
    elif "lines" in m:
        d["l"] = list(m["lines"])
    if m.get("system"):
        d["sys"] = True
    return d


def _adopt(key):
    """The pack set the core selected for a chat becomes the active pack here too (labels, console line)."""
    if not _PINNED[0] and key != _ACTIVE_KEY[0]:
        codes, _, lang = key.partition("@")
        _set_pack(wa2md_lang.merge(tuple(codes.split("+")), labels=lang))
        _ACTIVE_KEY[0] = key


def pack_scores(msgs, available=None):
    """Selection evidence of a chat, one pass over the word tokens of its own messages (system lines and media markers
    excluded). -> (scores, votes): scores[i] = share of the tokens that are a stopword of pack i or contain one of its
    language-only letters; votes[i] = messages in which pack i has more hits than every other pack (ties: no vote)."""
    scores, votes = _unit("pack_scores", [_jmsg(m) for m in msgs], list(available) if available else None)
    return scores, votes


def detect_packs(msgs, available=None):
    """Chat-text packs for a chat (the "auto" rule, scores: pack_scores). Best score below the floor (no signal:
    very short, word-less or third-language chats): every pack (over-masking is the safe side). Otherwise every pack
    scoring at least the minimum and a share of the best score. In memory only."""
    return tuple(_unit("detect_packs", [_jmsg(m) for m in msgs], list(available) if available else None))


def _dominant(codes, votes):
    """The pack of codes whose language clearly dominates (message votes, see pack_scores), or None."""
    return _unit("_dominant", list(codes), list(votes))


def select_packs(msgs):
    """Apply the selection rule (see above) for one chat. -> the active pack set."""
    _sync()
    _adopt(wa2md_core.call("select_packs", msgs=[_jmsg(m) for m in msgs])["pack"])
    return _P


def _set_key(js):
    """Key of the shipped pack set equal to this pack (as JSON), or None: a pack of the caller's own."""
    if not _SET_KEYS:
        for key, v in wa2md_core.all_packs()["sets"].items():
            _SET_KEYS[json.dumps(v, sort_keys=True, ensure_ascii=False)] = key
    return _SET_KEYS.get(json.dumps(js, sort_keys=True, ensure_ascii=False))


def use_pack(pack):
    """Pin a language pack (code, LanguagePack, or a merged pack set) for the following runs, bypassing
    select_packs(); use_pack(None) removes the pin and returns to the import state (DEFAULT_PACK) until the next chat
    selects its packs. A pack the core refuses (a pattern that does not compile) leaves the previous pack active."""
    if pack is None:
        _PINNED[0], _PIN[0], _ACTIVE_KEY[0], _RESET[0] = False, None, None, True
        _set_pack(wa2md_lang.load_pack(wa2md_lang.DEFAULT_PACK))
        return _P
    new = wa2md_lang.load_pack(pack) if isinstance(pack, str) else pack
    wa2md_lang.check_pack(new)
    js = wa2md_core.pack_json(new)
    key = _set_key(js)
    old = (_PINNED[0], _PIN[0])
    _PINNED[0] = True
    _PIN[0] = (key, None) if key else ("custom:" + hashlib.sha256(
        json.dumps(js, sort_keys=True, ensure_ascii=False).encode("utf-8")).hexdigest()[:16], js)
    try:
        _sync()
    except Exception:
        _PINNED[0], _PIN[0] = old
        raise
    _set_pack(new)
    return _P


IMAGE_EXT = wa2md_masked.IMAGE_EXT
# yon isaretleri ve BOM silinir. Sifir genislikli karakterler ve yumusak tire metinde kalir (main gibi; ad
# eslesmesinde sozcuk siniridir); telefon kalibi rakamlar arasindakileri atlar (_ZWP). Bolunmus adlar kapsam disi.
INVISIBLE = re.compile("[\u200e\u200f\u202a-\u202e\ufeff]")

# day/month/year or month/day/year, or year first (then always month, day); . / or - between the numbers
DATE = r"(?:(\d{4})[./-](\d{1,2})[./-](\d{1,2})|(\d{1,2})[./-](\d{1,2})[./-](\d{2,4}))"


# A message that much older than the one before it is worth a warning: it can be a pasted line of the file's own
# format, which nothing tells apart from a message. A true export steps back less: a clock change is hours, and
# WhatsApp keeps a message it cannot deliver for up to 30 days (https://www.whatsapp.com/legal/privacy-policy).
BACK_LIMIT = dt.timedelta(days=30)


def _build_export():
    """Reading an export with the active pack: time markers of a message line, chat-name strip patterns (the words
    are the same in every pack set). Attachment and omitted-media markers are the core's (split_line)."""
    global TIME, ANDROID_RE, IOS_RE, STRIP_NAME, _PM
    # the day part stands after the time ("9:05 PM") or, group ap0, before it (Turkish, CLDR "a h:mm": "ÖS 1:05")
    TIME = (r"(?:(?P<ap0>" + _P.ampm + r")\s*)?(\d{1,2})[:.](\d{2})(?:[:.](\d{2}))?"
            r"(?(ap0)|(?:\s*(?P<ap>" + _P.ampm + "))?)")
    ANDROID_RE = re.compile(r"^" + DATE + r",?\s+" + TIME + r"\s+-\s+(?P<rest>.*)$")
    IOS_RE = re.compile(r"^\[" + DATE + r",?\s+" + TIME + r"\]\s*(?P<rest>.*)$")
    STRIP_NAME = list(_P.strip_name)
    _PM = re.compile(_P.pm)


_build_export()


RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1, 10)), *(f"LPT{i}" for i in range(1, 10))}


def nfc(s):
    return unicodedata.normalize("NFC", s)


def derive_name(stem):
    stem = nfc(stem).strip()
    for p in STRIP_NAME:
        stem = re.sub(p, "", stem, flags=re.I).strip()
    return stem


def sanitize(name):
    name = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", name).strip().rstrip(". ")
    if not name:
        name = _L.chat_fallback
    if name.split(".")[0].upper() in RESERVED:
        name = "_" + name
    return name


# ---------------------------------------------------------------- kaynaklar
class Export:
    """Bir dışa aktarım: sohbet txt + medya dosyalari (basename -> opener)."""

    def __init__(self, label, txt_name, txt_bytes, files):
        self.label = label          # zip/klasor adi (uzantisiz)
        self.txts = None            # what pick_txt did with the other .txt files of the input
        self.chat = None            # wa2md_json.Chat: the messages are read already, there is no txt
        self.jsons = 0              # exporter JSON files of the input that were not read
        self.read = set()           # the chat file itself (see report_unread)
        self.txt_name = txt_name
        self.txt_bytes = txt_bytes
        self.files = files          # {nfc(basename): (size, opener)}
        self.lower = {k.lower(): k for k in files}

    def find(self, name):
        name = nfc(os.path.basename(name.replace("\\", "/")))
        if name in self.files:
            return name
        return self.lower.get(name.lower())


class ChatFileError(ValueError):
    """The file named with --chat-file is not in the input. `red`: the text without names, for anonymous mode."""

    def __init__(self, name, path):
        super().__init__(t("chat_file_missing", name=name, path=path))
        self.red = t("chat_file_missing_red")


def line_shape(m):
    """The shape of a matched message line: its date and time with every number replaced by its length (2 for one or
    two digits) and AM/PM by one word, e.g. "2/2/2, 2:2 AP -". WhatsApp writes a whole export with one date format, so
    these are the same on every line of a file: Android or iOS, the separators of date and time, the comma, position
    and number of digits of the year, whether there are seconds and AM/PM. Not fixed, because they change with the
    value: one or two digits of day, month and hour, and which of AM and PM."""
    head = m.string[:m.start("rest")]
    part = "ap0" if m.group("ap0") else "ap"
    if m.group(part):
        head = head[:m.start(part)] + "AP" + head[m.end(part):]
    return re.sub(r"\d+", lambda n: str(max(2, len(n.group()))), " ".join(head.split()))


def match_lines(lines):
    """-> per line (match or None, is it a message line of this file). The export itself writes the first message
    line; a pasted line can only stand inside a message. So the first one fixes the shape for the file, and a line of
    any other shape is text."""
    shape, out = None, []
    for line in lines:
        m = ANDROID_RE.match(line) or IOS_RE.match(line)
        mine = line_shape(m) if m else None
        shape = shape or mine
        out.append((m, m is not None and mine == shape))
    return out


def scan_txt(text):
    """One .txt of an input -> (number of message lines, lower-case names of the .txt files it sends as attachments)."""
    lines = text.split("\n")
    count, sent = 0, set()
    for line, (m, own) in zip(lines, match_lines(lines)):
        count += own
        if ".txt" not in line.lower():
            continue
        for kind, val in split_line(_record(m)[2] if own else line):
            if kind == "file" and val.lower().endswith(".txt"):
                sent.add(nfc(os.path.basename(val.replace("\\", "/"))).lower())
    return count, sent


def pick_txt(files, wanted=None, path=""):
    """The chat among the .txt files of an input. files: {name: (size, opener)}.
    -> (name or None, rest). The chat is the .txt with the most message lines (then the larger file); a .txt that
    another chat sends as an attachment is not the chat. No message line anywhere: _chat.txt, else the largest.
    `wanted` (--chat-file) beats the rule. rest, when the input holds several .txt files: "read" (name, message lines,
    size), "chats" the other chats (same shape), "attached" the attachments of the chat read, "other" the rest."""
    txts = sorted(n for n in files if n.lower().endswith(".txt"))
    named = None
    if wanted:
        named = next((n for n in txts if n.lower() == nfc(os.path.basename(wanted)).lower()), None)
        if named is None:
            raise ChatFileError(wanted, path)
    if len(txts) <= 1:
        return (txts[0] if txts else None), None
    count, sent = {}, {}
    for n in txts:
        with files[n][1]() as fh:
            count[n], sent[n] = scan_txt(decode(fh.read()))
    attached = {a for n in txts if count[n] for a in sent[n] if a != n.lower()}
    like = [n for n in txts if count[n]]
    chats = [n for n in like if n.lower() not in attached] or like
    if named:
        txt = named
    elif chats:
        txt = max(chats, key=lambda n: (count[n], files[n][0]))
    else:
        txt = next((n for n in txts if n.lower() == "_chat.txt"), None) or max(txts, key=lambda n: files[n][0])
    rest = {"read": (txt, count[txt], files[txt][0]), "chats": [], "attached": [], "other": []}
    for n in txts:
        if n == txt:
            continue
        if n.lower() in sent[txt]:
            rest["attached"].append(n)
        elif n in chats:
            rest["chats"].append((n, count[n], files[n][0]))
        else:
            rest["other"].append(n)
    return txt, rest


def safe_zip_name(raw):
    """Guvenli degilse None; aksi halde basename."""
    p = raw.replace("\\", "/")
    if p.endswith("/") or p.startswith("/") or re.match(r"^[A-Za-z]:", p):
        return None
    parts = p.split("/")
    if ".." in parts or not parts[-1]:
        return None
    return parts[-1]


def _json_reader():
    """wa2md_json, loaded only when a JSON turns up. It imports this module: as a script, the running one."""
    sys.modules.setdefault("wa2md", sys.modules[__name__])
    import wa2md_json
    return wa2md_json


def find_jsons(entries):
    """The JSON files of WhatsApp-Chat-Exporter among the files of an input, told by their content -> (those to read,
    number of those left alone). entries as in split_chats. Where a .txt with message lines lies in the same folder or
    above, the input is a phone export: a JSON in it is an attachment or stands beside it."""
    found = [e for e in entries if e[1].lower().endswith(".json") and _json_reader().is_export(e[3])]
    if not found:
        return [], 0
    depth = lambda e: e[0].count("/") + 1 if e[0] else 0
    top = min(map(depth, found))
    if any(depth(e) <= top and has_messages(e) for e in entries):
        return [], len(found)
    read = [e for e in found if depth(e) == top]
    return read, len(found) - len(read)


def has_messages(entry):
    """Is this file a .txt with message lines?"""
    if not entry[1].lower().endswith(".txt"):
        return False
    with entry[3]() as fh:
        return scan_txt(decode(fh.read()))[0] > 0


def load_json(path, args, ref, zipped=None):
    """JSON of WhatsApp-Chat-Exporter -> [Export], one per chat with messages; says what was not read. zipped: see
    wa2md_json.read_json."""
    reader, red = _json_reader(), redact_console(args)
    who = ref if red else os.path.basename(path)

    def refuse(code):
        text = {"bad_json": lambda p: t("json_bad_json", path=p), "telegram": lambda p: t("json_telegram", path=p),
                "not_exporter": lambda p: t("json_not_exporter", path=p),
                "no_messages": lambda p: t("json_no_messages", path=p)}[code]
        e = ValueError(text(path))
        e.red = text(t("json_file"))
        return e

    try:
        r = reader.read_json(path, anonymize=getattr(args, "anonim", True), zipped=zipped)
    except reader.JsonInputError as e:
        raise refuse(e.code) from None
    if not r.chats:
        raise refuse("no_messages")
    print(f"[{who}] " + t("json_read", chats=len(r.chats), n=r.messages, empty=r.skipped_empty))
    unknown, fields = sum(r.unknown.values()), sum(r.unread_fields.values())
    for n, text in ((unknown, t("json_unsupported", n=unknown, kinds=", ".join(f"{k}: {v}" for k, v in sorted(r.unknown.items())))),
                    (fields, t("json_fields", n=fields, names="." if red else ": " + ", ".join(sorted(r.unread_fields)))),
                    (r.media_outside, t("json_media_outside", n=r.media_outside)),
                    (r.damaged, t("json_damaged", n=r.damaged)),
                    (r.no_time, t("json_no_time", n=r.no_time))):
        if n:
            print(f"{t('warn')} [{who}]: {text}", file=sys.stderr)
    for c in r.chats:
        c.export.chat = c
        c.export.read = r.read | {path if zipped else nfc(os.path.realpath(path))}
    return [c.export for c in r.chats]


def by_name(entries):
    """{name: (size, opener)} of the files of one chat; entries as in split_chats. The first file of a name counts, but a
    .txt without message lines never hides one with them."""
    files = {}
    for e in entries:
        if e[1] not in files or has_messages(e):
            files[e[1]] = e[2:]
    return files


def report_unread(who, entries, exports, args, root=None):
    """Names what looks like a chat in an input and was neither converted nor is an attachment of a chat that was:
    .txt files and JSON of the exporter (that one beside a phone export: see report_input). entries: as in split_chats;
    root: the folder they lie in, None for a zip."""
    read = set().union(*(x.read for x in exports), *({f[1] for f in x.files.values()} for x in exports))
    phone = any(x.chat is None for x in exports)
    chats, other = [], []
    for e in entries:
        name, ext = (e[0] + "/" + e[1]).lstrip("/"), os.path.splitext(e[1])[1].lower()
        if ext not in (".txt", ".json") or e[1].startswith("._") or e[3] in read:       # "._x": written by macOS
            continue
        if (nfc(os.path.realpath(os.path.join(root, name))) if root else name) in read:
            continue
        if ext == ".txt":
            try:
                chat = has_messages(e)
            except Exception:  # noqa: BLE001 - damaged or encrypted: it must not stop the chats that were read
                chat = False
            (chats if chat else other).append(name)
        elif not phone and _json_reader().is_export(e[3]):
            chats.append(name)
    shown = lambda names: "" if redact_console(args) else ": " + ", ".join(sorted(names))
    for names, text in ((chats, t("chats_unread", n=len(chats), names=shown(chats))),
                        (other, t("txt_other", n=len(other), names=shown(other)))):
        if names:
            print(f"{t('warn')} [{who}]: {text}", file=sys.stderr)


def split_chats(entries):
    """An input with several chats, each in a folder of its own -> [(folder, its files, files outside the chat
    folders)], else []. entries: [(folder, name, size, opener)]. A chat folder directly holds a .txt with message
    lines that no other chat sends as an attachment. Chat folders inside one another are several files of one export as
    far as anyone can tell: pick_txt then reads one and names the others - unless two of the files have the same name,
    which one export cannot hold."""
    txts = [e for e in entries if e[1].lower().endswith(".txt")]
    if len({e[0] for e in txts}) < 2:
        return []
    found, sent = [], set()
    for folder, name, _, opener in txts:
        with opener() as fh:
            count, names = scan_txt(decode(fh.read()))
        if count:
            found.append((folder, name.lower()))
            sent |= names - {name.lower()}
    found = [(d, n) for d, n in found if n not in sent or _is_plain_name(n)]
    folders = sorted({d for d, _ in found})
    inside = lambda d, top: d == top or not top or d.startswith(top + "/")
    nested = any(a != b and inside(a, b) for a in folders for b in folders)
    if len(folders) < 2 or (nested and len({n for _, n in found}) == len(found)):
        return []
    own = {}
    for e in entries:
        own.setdefault(max((f for f in folders if inside(e[0], f)), key=len, default=None), []).append(e)
    shared = by_name(e for e in own.get(None, []) if not e[1].lower().endswith(".txt") or e[1].lower() in sent)
    return [(d, by_name(own[d]), shared) for d in folders]


def make_exports(label, entries, args, path, missing):
    """The files of one input -> [Export], one per chat. missing: the error text when there is no .txt."""
    chat_file = getattr(args, "chat_file", None)
    parts = split_chats(entries)
    if parts and chat_file:         # "folder/file" names one of them, a file name all that have it
        want = nfc(chat_file).replace("\\", "/").strip("/").lower()
        named = lambda w: [p for p in parts if any(("/%s/%s" % (p[0], n)).lower().endswith("/" + w) for n in p[1])]
        parts = named(want) or named(want.split("/")[-1])
    exports = []
    for folder, own, shared in parts or [("", by_name(entries), {})]:
        txt, rest = pick_txt(own, chat_file, path)
        if txt is None:
            raise ValueError(missing)
        with own[txt][1]() as fh:
            data = fh.read()
        # a sent .txt is an attachment
        export = Export(folder.split("/")[-1] or label, txt, data, {k: v for k, v in {**shared, **own}.items() if k != txt})
        export.txts, export.read = rest, {own[txt][1]}
        exports.append(export)
    return exports


def load_files(label, entries, args, path, missing, load):
    """The files of a zip or folder -> [Export]. load: load_json for a file of it."""
    chat_file = getattr(args, "chat_file", None)
    jsons, left = ([], 0) if chat_file else find_jsons(entries)
    exports, errors = [], []
    for e in jsons:         # a damaged one does not cost the others
        try:
            exports += load((e[0] + "/" + e[1]).lstrip("/"))
        except ValueError as err:
            errors.append((err, e[3]))
    if errors and not exports:
        raise errors[0][0]
    for err, opener in errors:
        exports[0].read.add(opener)         # reported here, see report_unread
        print(f"{t('err')}: {getattr(err, 'red', '') if redact_console(args) else err}", file=sys.stderr)
    if not jsons:
        exports = make_exports(label, entries, args, path, missing)
        for x in exports:
            x.jsons = left
    return exports


def load_zip(path, args, ref):
    label = os.path.splitext(os.path.basename(path))[0]
    zf = zipfile.ZipFile(path)
    inner = {}
    for info in zf.infolist():
        base = safe_zip_name(info.filename)
        if base is None:
            continue
        folder = re.sub(r"^(?:\./)+|/(?=/)", "", nfc(info.filename).replace("\\", "/").rpartition("/")[0])
        inner[(folder + "/" + nfc(base)).lstrip("/")] = (folder, nfc(base), info.file_size, (lambda i=info: zf.open(i)))
    entries = list(inner.values())
    exports = load_files(label, entries, args, path, t("no_chat_in_zip", path=path),
                         lambda name: load_json(name, args, ref, {k: e[2:] for k, e in inner.items()}))
    if not getattr(args, "chat_file", None):
        report_unread(ref if redact_console(args) else os.path.basename(path), entries, exports, args)
    return exports


def walk_files(path):
    """Klasordeki tum dosyalar -> [(alt klasor, nfc(basename), size, opener)]."""
    entries = []
    for root, _, names in os.walk(path):
        folder = nfc(os.path.relpath(root, path)).replace(os.sep, "/")
        for n in names:
            full = os.path.join(root, n)
            entries.append(("" if folder == "." else folder, nfc(n), os.path.getsize(full), (lambda f=full: open(f, "rb"))))
    return entries


def scan_files(path):
    """Klasordeki tum dosyalar -> {nfc(basename): (size, opener)} (Export.files bicimi)."""
    files = {}
    for _, name, size, opener in walk_files(path):
        files.setdefault(name, (size, opener))
    return files


def load_dir(path, args, ref):
    label, entries = os.path.basename(os.path.normpath(path)), walk_files(path)
    exports = load_files(label, entries, args, path, t("no_chat_in_dir", path=path),
                         lambda name: load_json(os.path.join(path, name), args, ref))
    if not getattr(args, "chat_file", None):
        report_unread(ref if redact_console(args) else label, entries, exports, args, path)
    return exports


def report_rest(inputs, items, exports, args):
    """report_unread for the folders that discover took JSON of the exporter out of: it looks one level deep."""
    real = [(kind, os.path.realpath(p)) for kind, p in items]
    under = lambda p, folder: (p + os.sep).startswith(folder.rstrip(os.sep) + os.sep)
    for path in filter(os.path.isdir, inputs):
        top = os.path.realpath(path)
        first = next((n for n, (kind, p) in enumerate(real, 1) if kind == "json" and under(p, top)), None)
        if first:           # the items themselves are converted or reported already
            rest = [e for e in walk_files(path) if e[1].lower().endswith((".txt", ".json"))]
            rest = [e for e in rest if not any(under(os.path.realpath(os.path.join(path, e[0], e[1])), p) for _, p in real)]
            who = t("ref_input", n=first) if redact_console(args) else os.path.basename(os.path.normpath(path))
            report_unread(who, rest, [x for x in exports if x.chat], args, path)


def load_input(kind, path, args, ref):
    """One item of discover -> [Export]."""
    return {"zip": load_zip, "dir": load_dir, "json": load_json}[kind](path, args, ref)


def has_txt(path):
    return any(n.lower().endswith(".txt") for n in os.listdir(path))


def dir_jsons(path):
    """The exporter JSON files directly in a folder that is no phone export -> [path]."""
    entries = [("", n, 0, (lambda f=os.path.join(path, n): open(f, "rb"))) for n in sorted(os.listdir(path))
               if n.lower().endswith((".json", ".txt")) and os.path.isfile(os.path.join(path, n))]
    return [os.path.join(path, e[1]) for e in find_jsons(entries)[0]]


def discover(inputs):
    """-> [(kind, path)] ; kind in zip|dir|json. Hatalar icin ValueError/FileNotFoundError."""
    found = []
    for inp in inputs:
        if not os.path.exists(inp):
            raise FileNotFoundError(t("input_missing", path=inp))
        if os.path.isfile(inp):
            kind = os.path.splitext(inp)[1].lower()[1:]
            if kind not in ("zip", "json"):
                raise ValueError(t("input_not_zip", path=inp))
            found.append((kind, inp))
            continue
        jsons = dir_jsons(inp)
        if has_txt(inp) and not jsons:
            found.append(("dir", inp))
        else:
            sub = [("json", p) for p in jsons]
            for n in sorted(os.listdir(inp)):
                p = os.path.join(inp, n)
                if os.path.isfile(p) and n.lower().endswith(".zip"):
                    sub.append(("zip", p))
                elif os.path.isdir(p):
                    inner = dir_jsons(p)
                    sub.extend(("json", x) for x in inner)
                    # beside an exporter JSON lie its own media folders: only a folder with a chat in it counts there
                    if not inner and has_txt(p) and (not jsons or any(map(has_messages, walk_files(p)))):
                        sub.append(("dir", p))
            if not sub:
                raise ValueError(t("no_zip_or_dir", path=inp))
            found.extend(sub)
    return found


# ---------------------------------------------------------------- ayristirma
def decode(data):
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("utf-8", errors="replace")
    return INVISIBLE.sub("", text).replace("\r\n", "\n").replace("\r", "\n")


def _record(m):
    """A matched message line -> (raw, sender or None, the text of the message)."""
    year, month, day, a, b, y, ap0, H, M, S, ap, rest = m.groups()
    if year:
        a, b, y = month, day, year
    sender, body = None, rest
    if ": " in rest:
        n, t = rest.split(": ", 1)
        if len(n) <= 60:
            sender, body = n.strip(), t
    elif rest.endswith(":"):
        if len(rest) - 1 <= 60:
            sender, body = rest[:-1].strip(), ""
    return (int(a), int(b), int(y), int(H), int(M), int(S or 0), ap0 or ap), sender, body


WEB_OWNER = "You"            # the exporting person in a WhatsApp Web export (English; the Turkish word is not known)
# Anonymized, own messages get a word no message holds as their sender: a sender is learned as a name and masked
# wherever it stands in the text, and "You" would take every "you" with it. The output says "Person N" either way.
OWNER_MASKED = "wa2mdowner"


def _web_record(m):
    """_record for a line of a WhatsApp Web export: "- " in place of the sender marks a system row."""
    raw, sender, body = _record(m)
    rest = m.group("rest")
    return (raw, None, rest[2:]) if rest.startswith("- ") else (raw, sender, body)


def is_web_export(own, twin):
    """Was this file written by "Export chat" of WhatsApp Web / Desktop (issue #16)? own: its message lines.
    There "[date, time] - text" is a system row; in an iOS export, the only other one with brackets, every line has
    "sender: ". Such a row as the first line settles it, because the first line is never a pasted one. Further down it
    could be pasted into a phone chat: then only with twin (web_twin). When unsure: the phone rules, they mask more."""
    row = lambda m: m.re is IOS_RE and m["rest"].startswith("- ") and not re.search(r": |:$", m["rest"])
    return bool(own) and (row(own[0]) or (twin and any(map(row, own))))


# The words of WhatsApp's own English system rows. Every other word of such a row can be a name (web_row_names).
WEB_ROW_WORDS = frozenset(
    "a about account add added admin admins all allow allowed an and and/or anyone approval approve are as be blocked "
    "business by call calls change changed changes chat code community contact created deleted description "
    "disappearing encrypted end-to-end for from group group's has have icon in info invite invited is it join joined learn "
    "left link longer made make member members message messages missed more name new no not now number of off old on only "
    "out phone photo picture pinned removed request requested reset secured security send settings started subject tap "
    "that the their them these they this to turned unblocked updated using via video view voice was were who with you "
    "you're your".split())
# Some of them are names too ("Link"). As WhatsApp's own word they stand in lower case; these begin a
# sentence or a button. After a verb with a person (WEB_ROW_PERSON) only the words of WEB_ROW_NOBODY are no name.
WEB_ROW_CAPITAL = frozenset("Admins All Allow Calls Disappearing Group Learn Messages Missed Only Security Tap The These "
                            "This Video Voice You You're Your".split())
WEB_ROW_PERSON = frozenset("added removed invited by with".split())
WEB_ROW_NOBODY = frozenset("a all an and as from in the them this to using via you your".split())
# "can" and "will" are no name only right after these words ("Only admins can edit", "New messages will disappear").
WEB_ROW_PHRASE = {"can": frozenset("admins anyone calls members messages they who you".split()),
                  "will": frozenset("admins calls members messages they you".split())}


def web_row_names(line):
    """System row of a Web export or an exporter JSON with ": " in it, e.g. "X created group 'Trip: Part 2'". The phone
    rules take what stands before the colon for a sender and mask all of it; as a system row only the people the engine
    finds in it are masked. -> what else there may be a name, for the anonymizer: the words in any spelling that are none
    of WhatsApp's own, one by one and those next to each other; behind the colon only words with a capital letter, because
    a text can stand there. A number of one to three digits is none."""
    head, _, tail = line.partition(": ")
    head = head.rstrip(":")
    if head == line or len(head) > 60:
        return []
    names, run = [who for who, _ in system_people(line)], []
    capital = lambda w: re.sub(r"^\W+", "", w)[:1].isupper()
    before = None                               # the word before; None: the row begins, where WhatsApp writes no lower case
    people = False                              # inside "added X and Y"
    for word in [*head.split(), "", *(w if capital(w) else "" for w in tail.split()), ""]:
        opens, bare, closes = re.match(r"(\W*)(.*?)(['\u2019]s|\W*)$", word).groups()
        own = (bare in WEB_ROW_CAPITAL or word in WEB_ROW_CAPITAL if capital(word) or before is None
               else bool({bare, word} & WEB_ROW_WORDS) or before.lower() in WEB_ROW_PHRASE.get(word, ()))
        people = people or before in WEB_ROW_PERSON
        if people and bare != "and":
            own = bare in WEB_ROW_NOBODY
            people = not own                    # "to the group": the people are over
        name = bare and not own and not re.fullmatch(r"\d{1,3}", bare)
        if run and (opens or not name):         # a quote or bracket opens something new
            names.append(" ".join(run))
            run = []
        if name:
            names.append(bare)
            run.append(bare)
            if closes:                          # and one closes it; so does "'s"
                names.append(" ".join(run))
                run = []
        before = bare
    return names


def web_twin(export):
    """Do the files look like a Web export: `chat.txt` with `chat.md` beside it, and no direction mark in the text
    (an iOS export writes them)."""
    return (_is_plain_name(export.txt_name) and export.find("chat.md") is not None
            and "\u200e".encode("utf-8") not in export.txt_bytes)


def _is_plain_name(txt_name):
    """`_chat.txt` (iOS, Web) and `chat.txt` (Web) do not name the chat: the zip or folder does."""
    return os.path.splitext(txt_name)[0].lower() in ("_chat", "chat")


def split_inner(msgs):
    """Messages -> what the anonymizer reads: every message line that stands inside a message (m["inner"]) is a unit
    of its own with its sender, so that its sender is masked like one and the rules that look at neighbouring messages
    (a password or code asked for in one message and sent in the next) see it. render joins the units again."""
    units = []
    for m in msgs:
        lines, inner = m["lines"], m.get("inner", [])
        units.append(dict(m, lines=lines[:inner[0]]) if inner else m)
        for i, end in zip(inner, [*inner[1:], len(lines)]):
            hit = ANDROID_RE.match(lines[i]) or IOS_RE.match(lines[i])
            _, sender, body = _record(hit)
            units.append({"sender": sender, "lines": [body, *lines[i + 1:end]], "dt": m["dt"],
                          "tail": (lines[i][:hit.start("rest")], sender)})
    return units


def parse(text, notes=None, twin=False):
    """-> (messages, unparsed_lines). message = dict(raw=(a,b,y,H,M,S,ampm), sender, lines, dt, inner)
    Nothing is dropped: a line of another shape (match_lines) and a record with an invalid date are lines of the
    message they stand in; those and other lines before the first message become one line without a sender at the top.
    inner: the indexes of such lines that split_inner makes units. twin: see is_web_export. notes (dict), when given, gets what the user has to
    know."""
    notes = {} if notes is None else notes
    lines = text.split("\n")
    hits = match_lines(lines)
    own = [m for m, mine in hits if mine]
    web = is_web_export(own, twin)
    record = _web_record if web else _record
    year_first = bool(own and own[0].group(1))
    ap_first = bool(own and own[0].group("ap0"))
    mdy = detect_mdy([] if year_first else [_record(m)[0] for m in own], notes, not ap_first) or year_first
    msgs, unparsed, invalid, other = [], [], 0, 0
    top = cur = {"sender": None, "lines": []}
    for line, (m, mine) in zip(lines, hits):
        if mine:
            raw, sender, body = record(m)
            when = to_datetime(raw, mdy)
            if when is not None:
                cur = {"raw": raw, "sender": sender, "lines": [body], "dt": when}
                msgs.append(cur)
                continue
            invalid += 1
        elif m:
            other += 1
        elif cur is top and not invalid:
            if not line.strip():
                continue
            unparsed.append(line)
        # Pasted lines with a year-first date or with "-" in the date stay plain text: "2026-11-20 10:00 - wifi
        # password: ..." is a note or a log more often than a message, and as a unit its secret would lose its keyword.
        # The same for a day part before the time: it was text before that format was read.
        if mine or (m and not m.group(1) and not m.group("ap0") and "-" not in line[m.start(4):m.end(6)]):
            cur.setdefault("inner", []).append(len(cur["lines"]))
        cur["lines"].append(line)
    back = [b["dt"] for a, b in zip(msgs, msgs[1:]) if a["dt"] - b["dt"] > BACK_LIMIT]
    if msgs and top["lines"]:
        msgs.insert(0, dict(top, raw=msgs[0]["raw"], dt=msgs[0]["dt"]))
    notes.update(ios=bool(own and own[0].re is IOS_RE and not web), web=web, other_format=other, own=len(own), invalid=invalid, before=len(unparsed),
                 jumps_back=back)
    return msgs, unparsed


def _steps_back(raws, mdy):
    """How often the dates read in this order go back in time (an export is written in time order)."""
    n, prev = 0, None
    for raw in raws:
        d = to_datetime(raw, mdy)
        if d is None:
            continue
        n += prev is not None and d < prev
        prev = d
    return n


def detect_mdy(raws, notes=None, us_ampm=True):
    """raws: [(a, b, y, H, M, S, ampm)] -> True ise tarih AA/GG, degilse GG/AA.
    A number above 12 can only be the day: the dates are counted on both sides and the larger count wins. A tie (also
    none at all): the order in which the dates go back in time less often; still a tie: AM/PM means month/day, unless
    us_ampm is False (the day part stands before the time: the Turkish order, day first).
    The counts win over the time order, but notes["against_time"] says when it contradicts them (looking only at the
    dates that are valid both ways: the others exist in one order only)."""
    day_first = sum(1 for r in raws if r[0] > 12 >= r[1])
    month_first = sum(1 for r in raws if r[1] > 12 >= r[0])
    by_time = against = False
    if day_first != month_first:
        mdy = month_first > day_first
        both = [r for r in raws if r[0] <= 12 and r[1] <= 12]
        against = _steps_back(both, not mdy) < _steps_back(both, mdy)
    else:
        back = [_steps_back(raws, False), _steps_back(raws, True)]
        by_time = back[0] != back[1]
        mdy = back[1] < back[0] if by_time else us_ampm and any(r[6] for r in raws)
    if notes is not None:
        notes.update(day_first=day_first, month_first=month_first, mdy=mdy, by_time=by_time, against_time=against)
    return mdy


def to_datetime(raw, mdy):
    """Tek ham kaydi datetime'a cevirir; gecersizse None."""
    a, b, y, H, M, S, ap = raw
    day, mon = (b, a) if mdy else (a, b)
    if y < 100:
        y += 2000
    if ap:
        pm = bool(_PM.match(ap.lower()))
        H = H % 12 + (12 if pm else 0)
    try:
        return dt.datetime(y, mon, day, H, M, S)
    except ValueError:
        return None


def split_line(line):
    """Satiri parcalara ayirir: ('text', s) | ('file', name) | ('omitted', None)."""
    return [tuple(x) for x in _unit("split_line", line)]


# ---------------------------------------------------------------- anonimlestirme
# The masking engine is the core (core/src/engine, issue #26: one engine). What
# follows only passes requests to it: no pattern, word list or rule is defined in this file.
_ENGINE_VALUES = ("_PHONE", "_PHONE_Q", "_WA_MEDIA", "_SECTOR_W", "_WEB_KEYS", "_SEL_FLOOR")


def __getattr__(name):
    """Engine values the tests read by their historical name (pattern source text, word list, number)."""
    if name in _ENGINE_VALUES:
        return _unit("_value", name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")


def _key(s):
    """Comparison key of a word or name (case and accent folding of the active pack)."""
    return _unit("_key", s)


def _name_regex(name, cap=False):
    return _unit("_name_regex", name, cap)


def _first_alt(names):
    return _unit("_first_alt", list(names))


def _cred_like(tok, digits=False):
    return _unit("_cred_like", tok, digits)


def _next_line_value(line):
    return _unit("_next_line_value", line)


def name_lists():
    """(given names, surnames, names that are also ordinary words) as key sets of the active pack set."""
    g, f, a = _unit("name_lists")
    return set(g), set(f), set(a)


def system_people(body):
    """People named in a system line -> [(name, same person as | None)]."""
    return [tuple(x) for x in _unit("system_people", body)]


def is_group(msgs, chat=None):
    """Grup sohbeti mi; disa aktarimin kendisinden, TUM dosya uzerinden (tarih suzgecinden once) karar verilir, baslik
    sozcuklerinden degil. Grup: sohbet adi olmayan en az 2 ayri gonderen (bire bir sohbette gonderenler karsidaki kisi =
    sohbet adi ve disa aktaran kisidir), ya da yalniz grupta olan olay: Android'de gonderensiz sistem satiri, iOS'ta
    gonderen yerinde sohbet adiyla gelen tam satir olay. Aksi: bire bir."""
    return _unit("is_group", [_jmsg(m) for m in msgs], chat or "")


def mark_system_lines(chat, msgs, group=None):
    """iOS grup sohbeti: gonderen yerinde sohbet adiyla gelen satir, SATIR SATIR karar verilerek sistem satiri olur
    (sender None): yalniz grupta olan olay, ad bicimli katildi/ayrildi, kisisiz bildirim (sifreleme, guvenlik kodu);
    o gonderenin tum satirlari sistem bicimindeyse hepsi. Grup adiyla ayni adli uye (rehberde 'Annem') gercek mesajlarini
    yazmaya devam eder. Bire bir sohbette (group False; None ise is_group) hicbir satira dokunulmaz. Yeni liste dondurur."""
    senders = _unit("mark_system_lines", chat or "", [_jmsg(m) for m in msgs], group)
    hit = [s is None and m.get("sender") is not None for m, s in zip(msgs, senders)]
    return [dict(m, sender=None) if h else m for m, h in zip(msgs, hit)] if any(hit) else msgs


def marked_senders(text):
    """iOS export: the senders whose every line carries WhatsApp's direction mark right after the colon. System lines
    do; text a person typed does not. text: the export before decode() removes the marks."""
    marked = {}
    lines = re.split("\r\n|\r|\n", text)
    for line, (m, own) in zip(lines, match_lines([INVISIBLE.sub("", x) for x in lines])):
        sender = _record(m)[1] if own else None
        if sender:
            after = line.partition("]")[2].partition(": ")[2]
            marked[sender] = marked.get(sender, True) and after.startswith("\u200e")
    return {s for s, every in marked.items() if every}


def group_sender(chat, msgs, data):
    """iOS group export: system lines carry the group's name in place of a sender. -> that name when the lines show
    it and the title taken from the file name (`chat`) does not, else None. To be taken for the group, a sender needs
    an event only a group has and WhatsApp's mark on every line. Only in a file without any mark, with at least two
    other senders: it wrote the first line, more than one line, and every line of it is system-shaped."""
    own = {}
    for m in msgs:
        if m["sender"]:
            own.setdefault(m["sender"], []).append(m)
    text = data.decode("utf-8-sig", errors="replace")
    first = msgs[0]["sender"]
    if "\u200e" in text:
        like = marked_senders(text)
    elif len(own) > 2 and len(own.get(first, ())) > 1:
        like = {first} if all(x["sender"] is None for x in mark_system_lines(first, own[first], True)) else set()
    else:
        return None
    found = [s for s, mine in own.items() if s in like and is_group(mine, s)]
    if len(own) < 2 or len(found) != 1 or any(x["sender"] is None for x in mark_system_lines(chat, own[found[0]], True)):
        return None
    return found[0]


def pasted_people(units):
    """People of a pasted event of another iOS group ("Group: X added Y"): no sender names X and Y, so the anonymizer
    is told. One question per pasted sender first: most of them are people, not groups."""
    by = {}
    for u in units:
        if "tail" in u and u["sender"]:
            by.setdefault(u["sender"], {})[u["lines"][0]] = None
    event = lambda s, bodies: is_group([{"sender": s, "lines": [b]} for b in bodies], s)
    return [x for s, bodies in by.items() if event(s, bodies)
            for b in bodies if event(s, [b]) for x, _ in system_people(b)]


class Anonymizer:
    """Tek anonimlestirme noktasi (telefon ve web yolu write_chat uzerinden kullanir). Diske gercek ad yazmaz.
    Kisiler ilk gorunme sirasiyla 'Kişi N': once gonderenler, sonra sistem satirlarindaki kisiler (eklendi, katildi,
    ayrildi; numara olarak gorunenler dahil), sonra operatorun ek adlari (extra), sonra metinde ad sozlugu / hitapla
    bulunanlar. Sohbet 'Sohbet-<sira>' (kosudaki konumu; code ile degistirilebilir). Sohbet adi baslikta, sistem
    satirlarinda ve dosya adlarinda hep maskelenir (title=True); mesaj metninde yalniz bire bir sohbette (baslik
    karsidaki kisinin adidir, kisi gibi maskelenir) ya da baslikta kisi adi varsa (sozluk adi, katilimci ad parcasi,
    'Ailesi'); kurum/genel ifade olan grup adinin sozcukleri metinde dokunulmaz. Telefon, e-posta vb. maskelenir.
    group: grup sohbeti mi (None: msgs'ten is_group; process tarih suzgecinden ONCEKI tum mesajlarla verir).

    A thin handle of one anonymizer in the core: every rule and all of its state (labels, learned names, secrets)
    live there. A message is known to the core by its position in msgs; a message that is not in msgs is sent along
    with its first text."""

    def __init__(self, chat, msgs, chat_no=1, code=None, extra=None, group=None):
        msgs = list(msgs)
        self._id = None
        self.chat = nfc(chat)
        _sync()
        r = wa2md_core.call("anon_new", chat=self.chat, msgs=[_jmsg(m) for m in msgs], chat_no=chat_no, code=code,
                            extra=[nfc(x) for x in extra] if extra else None, group=group)
        _adopt(r["pack"])
        self._id, self._generation = r["id"], wa2md_core.GENERATION[0]
        self.code, self.group, self.title_in_text, self._dom = r["code"], r["group"], r["title_in_text"], r["dom"]
        self._ids = {id(m): i for i, m in enumerate(msgs)}
        self._keep = msgs                   # the messages stay alive: id() of a freed object can be reused
        self._state = None

    def _call(self, op, **kw):
        _sync()
        return wa2md_core.call(op, id=self._id, **kw)["r"]

    def _snapshot(self):
        if self._state is None:
            _sync()
            self._state = wa2md_core.call("anon_state", id=self._id)
        return self._state

    @property
    def labels(self):
        """real name -> label ('Kişi N'), in the order the people were met"""
        return dict(map(tuple, self._snapshot()["labels"]))

    @property
    def _people(self):
        """labels of the participants (not of the names found in the text)"""
        return set(self._snapshot()["people"])

    @property
    def stats(self):
        """category -> number of masked occurrences (counts only)"""
        s = self._snapshot()
        return {k: s["stats"][k] for k in s["order"]["stats"]}

    @property
    def review(self):
        """key -> [word, count, reason, examples]: possible names that stayed visible"""
        s = self._snapshot()
        return {k: s["review"][k] for k in s["order"]["review"]}

    def text(self, s, m=None, title=False, cred=True, count=False):
        """m: mesaj (parola kurallari icin durum: ayni mesajin sonraki satiri, anahtar kelimeden sonraki kisa mesaj).
        title: sohbet adi da maskelenir (sistem satiri, dosya adi); mesaj metninde False (sohbet adinin sozcukleri
        siradan cumlede kalir). cred=False: parola/kod algilama yok (ek basligi, dosya adi). count: ozet sayimi."""
        q = {"s": s, "m": None, "title": bool(title), "cred": bool(cred), "count": bool(count)}
        if m is not None:
            q["m"] = self._ids.get(id(m))
            if q["m"] is None:
                q["m"] = self._ids[id(m)] = len(self._ids) + 100000
                self._keep.append(m)
                q["mx"] = _jmsg(m)
        self._state = None
        return self._call("anon_text", **q)

    def sender(self, s):
        return self._call("anon_sender", s=s) if s else s

    def mask_chat(self, msgs, found=None, no_media=False):
        """Every masking call the Markdown of msgs needs, in ONE request (core op `mask_chat` on this anonymizer), in
        the order the writer walks the chat. found: per message the real name in the export of each of its file parts
        (None: not in the export). -> {"code", "people": [labels], "msgs": [{"s": label | None, "parts": [[kind,
        masked text or shown file name]], "fk": [kind id per file part]}], ...}; the counts stay on this anonymizer."""
        js = []
        for m in msgs:
            d = _jmsg(m)
            d["i"] = self._ids.get(id(m))
            if d["i"] is None:
                d["i"] = self._ids[id(m)] = len(self._ids) + 100000
                self._keep.append(m)
                d["mx"] = True
            js.append(d)
        self._state = None
        _sync()
        return wa2md_core.call("mask_chat", id=self._id, msgs=js, f=found, no_media=bool(no_media))

    def media_name(self, real):
        """Adinda ad/telefon/e-posta/sohbet adi varsa notr 'medya-N.uzanti' adi (sohbet icinde sirayla).
        Parola/kod algilama dosya adina uygulanmaz (ek adi parola sanilip degistirilmez)."""
        self._state = None
        return self._call("anon_media_name", s=real)

    def __del__(self):
        try:
            if self._id is not None:
                wa2md_core.release(self._id, self._generation)
        except Exception:  # noqa: BLE001 - interpreter shutdown, core already gone
            pass


def redact_console(args):
    """Anonim modda konsola gercek ad / girdi adi / mesaj icerigi hicbir kosulda yazilmaz (tani icin --no-anonim)."""
    return bool(getattr(args, "anonim", True))


def safe_error(e):
    """Icerik/ad tasimayan hata aciklamasi (OSError mesajlari dosya adi, JSON hatalari metin tasiyabilir)."""
    if isinstance(e, json.JSONDecodeError):
        return t("json_error", line=e.lineno, col=e.colno)
    return type(e).__name__


# ---------------------------------------------------------------- cikti
def message_parts(m):
    """Mesaj -> [(kind, val)]. kind: text | file | omitted | quote | note.
    Telefon disa aktarimi ham satirlar verir (lines); web kaziyici hazir parcalar (parts)."""
    if "parts" in m:
        return list(m["parts"])
    return [tuple(x) for x in _unit("message_parts", {"s": m.get("sender"), "l": list(m["lines"])})]


# ---- ekler: tur ve kopyalama politikasi (anonim modda anonimlestirilemeyen belge turleri varsayilan kopyalanmaz)
# tur kimlikleri dilden bagimsiz (media_kind: cekirdek); gosterilen ad dil paketinin etiketidir (_L.kinds)
COPY_KINDS = wa2md_masked.COPY_KINDS       # anonim modda varsayilan yalniz bunlar kopyalanir (izin listesi); digerleri
#                                            (kisi karti, PDF, ofis, arsiv, bilinmeyen/uzantisiz) --belgeleri-kopyala ile


def media_kind(name):
    """image | video | audio | contact | pdf | office | archive | other (by extension)."""
    return _unit("media_kind", name)


def is_title_line(val, file_names):
    """Metin satiri dosya basligi mi (parola algilama uygulanmaz). file_names: mesajin eklerinin adlari (yoksa bos).
    Baslik: ekin dosya adinin ta kendisi; ':'/'=' icermeyen, bilinen uzantili dosya adi olup (a) yalniz kucuk harfli
    siradan sozcuklerden olusan en az iki sozcuklu ad ('şifre listesi.pdf') ya da (b) ekli mesajda tek sozcuklu ad
    (belgenin ozgun adi) ya da parola anahtar kelimesi icermeyen ad. Ekli olmayan mesajda tek sozcuklu satir
    ('Kartal.zip') ve anahtar kelime + rakam/buyuk harf/simge iceren ad ('şifre Kartal2024.docx') baslik sayilmaz:
    parola kurallari uygulanir. Kucuk harfli tek sozcuk parolayi parola kurallari zaten maskelemez ('şifre kartal');
    uzantili hali de ayni kalir. Ekli mesajda anahtar kelimeli satirin ardindaki tek sozcuk Anonymizer.text'te maskelenir."""
    return _unit("is_title_line", val, sorted(file_names))


def render(title, msgs, export, media_dir_name="media", anon=None, no_media=False, copy_docs=False, manifest=None):
    """-> (md_text, [referenced existing files], missing_count). anon: Anonymizer or None.
    manifest (dict), when given, is filled per attachment: shown name -> (kind, status).

    The Markdown has ONE writer, wa2md_masked.render. This function only prepares its input: which file of the export
    each attachment names (export.find), and the parts of every message, masked by the core in one request
    (Anonymizer.mask_chat) or, without an anonymizer, as they are."""
    manifest = {} if manifest is None else manifest
    jm = [_jmsg(m) for m in msgs]
    found = None
    if anon is None or (export is not None and export.files):
        # the parts of every message as the core splits them; a part that is no text, quote, note or placeholder is a file
        plan = _unit("render_parts", jm)
        found = [[export.find(val) if export is not None else None for kind, val, _ in parts if kind not in _PLAIN_PARTS]
                 for parts in plan]
    if anon:
        r = anon.mask_chat(msgs, found, no_media)
        code, people, out = r["code"], r["people"], r["msgs"]
    else:
        code, people, out = title, [], []
        for m, parts, real in zip(msgs, plan, found):
            if m["sender"] and m["sender"] not in people:
                people.append(m["sender"])
            o = {"s": m["sender"], "parts": [], "fk": []}
            for kind, val, _ in parts:
                if kind not in _PLAIN_PARTS:
                    name = real[len(o["fk"])]
                    o["fk"].append(media_kind(val if no_media or name is None else name))
                    val = name or val
                o["parts"].append([kind, val])
            out.append(o)
    for i, (m, o) in enumerate(zip(msgs, out)):
        o["dt"] = f"{m['dt']:%Y-%m-%d}T{m['dt']:%H:%M}"
        if o.get("fk"):
            o["fr"] = found[i] if found else [None] * len(o["fk"])
    if any("tail" in m for m in msgs):
        out, people = _join_inner(msgs, out, people, anon)
    attach = {"masked": bool(anon), "no_media": no_media, "copy_docs": copy_docs, "manifest": manifest, "used": {}, "missing": 0}
    md = wa2md_masked.render({"code": code, "people": people, "msgs": out}, labels=_L, media_dir_name=media_dir_name,
                             attach=attach)
    return md, list(attach["used"]), attach["missing"]


_PLAIN_PARTS = ("text", "quote", "note", "omitted")


def _join_inner(units, out, people, anon):
    """The units of split_inner go back into the message they stand in: date and time as written, the sender as
    masked, then the text. -> (messages for the writer, participants: the senders of real messages)."""
    joined = []
    for m, o in zip(units, out):
        if "tail" not in m:
            joined.append(o)
            continue
        head, sender = m["tail"]
        if sender:      # o["s"] is None when the line turned out to be a system line under the chat's name
            name = o["s"] or (anon.text(sender, title=True, cred=False) if anon else sender)
            head += name + ": "
        parts = o["parts"]
        if parts and parts[0][0] == "text":
            parts = [["text", head + parts[0][1]], *parts[1:]]
        else:
            parts = [["text", head.rstrip()], *parts]
        into = joined[-1]
        into["parts"] += parts          # in place: a message can hold thousands of pasted lines
        for key in ("fk", "fr"):
            if o.get(key):
                into.setdefault(key, []).extend(o[key])
    senders = {o["s"] for o in joined}
    return joined, [p for p in people if p in senders]


def copy_media(export, names, dest, rename=None):
    os.makedirs(dest, exist_ok=True)
    copied = 0
    for n in names:
        size, opener = export.files[n]
        target = os.path.join(dest, rename(n) if rename else n)
        if os.path.isfile(target) and os.path.getsize(target) == size:
            continue
        with opener() as src, open(target, "wb") as dst:
            shutil.copyfileobj(src, dst)
        copied += 1
    return copied


def report_input(export, notes, who, red, found):
    """What reading the export did that the user has to know. Anonymous mode: counts and sizes, no names, no text."""
    def warn(text):
        print(f"{t('warn')} [{who}]: {text}", file=sys.stderr)

    rest = export.txts
    if rest:
        def item(name, lines, size):
            what = t("txt_size", lines=lines, kb=(size + 1023) // 1024)
            return what if red else f"{name} ({what})"

        def names(files):
            return "" if red else ": " + ", ".join(files)

        if rest["chats"]:
            warn(t("several_chats", n=len(rest["chats"]) + 1, read=item(*rest["read"]),
                   skipped="; ".join(item(*c) for c in rest["chats"])))
        if rest["attached"]:
            warn(t("txt_attached", n=len(rest["attached"]), names=names(rest["attached"])))
        if rest["other"]:
            warn(t("txt_other", n=len(rest["other"]), names=names(rest["other"])))
    if export.jsons:
        warn(t("json_beside_chat", n=export.jsons))
    if notes["other_format"] > notes["own"]:
        warn(t("not_read", n=notes["other_format"], own=notes["own"]))
    elif notes["other_format"]:
        warn(t("other_format", n=notes["other_format"]))
    order = t("month_day") if notes["mdy"] else t("day_month")
    if notes["day_first"] and notes["month_first"]:
        warn(t("dates_conflict", dmy=notes["day_first"], mdy=notes["month_first"], order=order))
    if notes["by_time"]:
        warn(t("dates_by_time", order=order))
    if notes["against_time"]:
        warn(t("dates_against_time", order=order))
    if notes["jumps_back"]:
        warn(t("jumps_back", n=len(notes["jumps_back"]), days=BACK_LIMIT.days, date=f"{notes['jumps_back'][0]:%Y-%m-%d}"))
    if notes["invalid"]:
        warn(t("dates_invalid_kept", n=notes["invalid"]) if found else t("dates_invalid", n=notes["invalid"]))
    if notes["before"] and found:
        warn(t("lines_before", n=notes["before"]))


COPY_MARK = re.compile(r"\s*\(\d+\)$")      # "WhatsApp Chat with X (1).zip": the second download of a file


def read_messages(export, chat, who, args, real):
    """The chat file of a phone or Web export -> (msgs, group, names to mask besides the senders, the group's name when
    the lines say another one than `chat`), or None when it holds no message (reported). real: the chat name of the
    export, which --name (`chat`) hides from the engine."""
    red = redact_console(args)
    notes = {}
    msgs, unparsed = parse(decode(export.txt_bytes), notes, web_twin(export))
    report_input(export, notes, who, red, bool(msgs))
    if not msgs:
        if red:  # yalniz sayi; ayrintili tani icin --no-anonim
            print(f"{t('err')} [{who}]: " + t("no_messages_count", n=len(unparsed)), file=sys.stderr)
            return None
        print(f"{t('err')} [{who}]: " + t("no_messages_lines"), file=sys.stderr)
        for l in unparsed[:3]:
            print(f"   > {l}", file=sys.stderr)
        if not unparsed and not notes["invalid"]:
            print(t("file_empty"), file=sys.stderr)
        return None
    msgs = split_inner(msgs)
    own = [m for m in msgs if "tail" not in m]      # pasted lines say nothing about the kind of this chat
    named = pasted_people(msgs)
    name = group_sender(chat, own, export.txt_bytes) if notes["ios"] else None
    if name:            # not a person, but masked as before; a group name the file name does not say
        named.append(name)
    group = is_group(own, name or chat)          # TUM dosyadan, tarih suzgecinden ONCE: --from olaylari/karsi tarafi disarida biraksa da
    if not group and is_group(msgs, name or chat):      # only pasted lines look like a group: the chat is none, but the
        for m, x in zip(msgs, mark_system_lines(name or chat, msgs, True)):     # people of its event lines stay masked
            if m["sender"] and x["sender"] is None:
                named.extend(who for who, _ in system_people(" ".join(m["lines"])))
    other = COPY_MARK.sub("", real)     # in a chat of two the other person, who may never have written
    if other != chat and not (group if real == chat else is_group(own, name or real)):
        named.append(other)
    marked = iter(mark_system_lines(name or chat, own, group))
    msgs = [m if "tail" in m else next(marked) for m in msgs]
    if notes["web"] and red:
        named.extend(x for m in own if m["sender"] is None for x in web_row_names(m["lines"][0]))
        msgs = [dict(m, sender=OWNER_MASKED) if m["sender"] == WEB_OWNER and "tail" not in m else m for m in msgs]
        for m in msgs:                  # behind the colon of a system row can stand the only text in a language: it
            if m["sender"] is None and "tail" not in m and ": " in m["lines"][0]:       # counts for the packs (process)
                m["said"] = m["lines"][0].partition(": ")[2]
    if notes["other_format"] and not any(m["sender"] and "tail" not in m for m in msgs):    # only a stray line was read
        print(f"{t('err')} [{who}]: " + t("no_sender"), file=sys.stderr)
        return None
    return msgs, group, named, name


# Only the Turkish pack reads these letters as one. The packs follow the messages, so in an English chat the engine does
# not know "YILDIRIMX" for the name "Y\u0131ld\u0131r\u0131mx".
DOTLESS = str.maketrans("\u0131\u0130\u015f\u015e\u011f\u011e", "iIsSgG")


def process(export, out_dir, args, chat_no=1, ref=None, taken=None):
    ref = ref or t("ref_input", n=1)
    given = export.chat         # read from a JSON: the messages and the name are there
    base = export.label if _is_plain_name(export.txt_name) else os.path.splitext(export.txt_name)[0]
    real = given.name if given else derive_name(base) or derive_name(export.label)
    chat = args.name or real
    if args.only:
        needles = [x.strip().lower() for x in args.only.split(",") if x.strip()]
        if not any(n in chat.lower() for n in needles):
            return None
    red = redact_console(args)
    who = ref if red else chat
    if given:
        msgs, name = given.msgs, given.name if args.name else None
        group = is_group(msgs, given.name) if given.group is None else given.group      # before the date filter
        named = given.extra_names + ([name] if name else [])        # --name hides the name of the chat from the engine
        named += [m["sender"] for m in msgs if m["sender"]]         # a sender outside --from/--to stays a known name
        named += [x for m in msgs if not m["sender"] for _, v in m["parts"] if v for x in web_row_names(v)]
    else:
        read = read_messages(export, chat, who, args, real)
        if read is None:
            return False
        msgs, group, named, name = read
    known = [*named, *(m["sender"] for m in msgs if m["sender"]), *([] if group else [chat])]
    named = [*named, *(x.translate(DOTLESS) for x in known if x.translate(DOTLESS) != x)]
    if args.date_from:
        msgs = [m for m in msgs if m["dt"].date() >= args.date_from]
    if args.date_to:
        msgs = [m for m in msgs if m["dt"].date() <= args.date_to]
    if not msgs:
        print(f"{t('warn')} [{who}]: " + t("empty_range"), file=sys.stderr)
        return False
    extra = (getattr(args, "extra_names", None) or []) + list(dict.fromkeys(named))
    said = [dict(m, sender="-", lines=[m["said"]]) for m in msgs if "said" in m]
    packs = _PACKS[0]
    if said and current_packs() == "auto" and not _PINNED[0]:
        select_packs(msgs + said)
        codes = _P.code.split("+")
        _PACKS[0] = _norm_packs(",".join(codes))        # for this chat; the engine would choose again without `said`
        print(t("packs_auto", codes=", ".join(codes), n=len(codes), total=len(wa2md_lang.PACKS)))
    try:
        write_chat(chat, msgs, export, out_dir, anonim=getattr(args, "anonim", True), chat_no=chat_no,
                   label=args.name, no_media=getattr(args, "no_media", False),
                   copy_docs=getattr(args, "copy_docs", False), extra_names=extra or None,
                   group=group, review_dir=getattr(args, "review_dir", None), no_dict=getattr(args, "no_dict", False),
                   group_name=name, taken=taken)
    finally:
        _PACKS[0] = packs
    days = [m["dt"].date().isoformat() for m in msgs]
    print(t("summary_days", first=min(days), last=max(days)))
    return True


REVIEW_DIR = "_inceleme"      # eski konum (<out>/_inceleme); artik varsayilan kullanici durum klasoru, bkz. default_review_dir
_STAT_ORDER = ["sender", "system_line", "extra_name", "dictionary", "honorific", "mention", "chat_name", "phone",
               "email", "username", "iban", "national_id", "plate", "password", "code", "place_unclear",
               "company", "contact", "signature"]      # the last three: former alphabetical tail, order kept
_RUN_STAMP = []


def _count_line(stats):
    return ", ".join(f"{t_stat(k)} {stats[k]}" for k in [*_STAT_ORDER, *sorted(set(stats) - set(_STAT_ORDER))] if stats.get(k))


def state_dir():
    """Kullanici duzeyi durum klasoru (paylasilan/commit edilen ciktinin DISINDA): Windows %LOCALAPPDATA%\\wa2md,
    macOS ~/Library/Application Support/wa2md, digerleri ~/.local/state/wa2md; $XDG_STATE_HOME verilmisse her yerde o."""
    if os.environ.get("XDG_STATE_HOME"):
        base = os.environ["XDG_STATE_HOME"]
    elif os.name == "nt":
        base = os.environ.get("LOCALAPPDATA") or os.path.join(os.path.expanduser("~"), "AppData", "Local")
    elif sys.platform == "darwin":
        base = os.path.join(os.path.expanduser("~"), "Library", "Application Support")
    else:
        base = os.environ.get("XDG_STATE_HOME") or os.path.join(os.path.expanduser("~"), ".local", "state")
    return os.path.join(base, "wa2md")


def default_review_dir(out_dir):
    """<durum>/inceleme/<calisma-zamani>-<cikti yolunun kisa ozeti>: her calisma ayri klasor (Sohbet-N konuma bagli)."""
    if not _RUN_STAMP:
        _RUN_STAMP.append(dt.datetime.now().strftime("%Y%m%d-%H%M%S"))
    h = hashlib.sha256(os.path.abspath(out_dir).encode("utf-8")).hexdigest()[:8]
    return os.path.join(state_dir(), "inceleme", f"{_RUN_STAMP[0]}-{h}")


def git_work_tree(path):
    """path (henuz yoksa bile) bir git calisma agacinin icindeyse o agacin koku, degilse None. Hem gercek yol
    (realpath: sembolik baglar cozulur, ornegin depoya isaret eden bag) hem mutlak yolun ust zinciri denetlenir."""
    for p in dict.fromkeys((os.path.realpath(path), os.path.abspath(path))):
        while True:
            if os.path.exists(os.path.join(p, ".git")):
                return p
            up = os.path.dirname(p)
            if up == p:
                break
            p = up
    return None


def writable_dir(path):
    """Klasor olusturulabilir ve icine yazilabilir mi (deneme dosyasiyla; sinama icin olusturulan bos klasorler geri
    silinir). -> None ya da hata turu (ad tasimaz)."""
    p = os.path.abspath(path)
    made, q = [], p
    while not os.path.isdir(q):
        made.append(q)
        up = os.path.dirname(q)
        if up == q:
            break
        q = up
    try:
        os.makedirs(p, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=p, prefix=".wa2md-yazma-sinamasi-"):
            pass
        return None
    except OSError as e:
        return type(e).__name__
    finally:
        for d in made:                    # en derinden yukari; yalniz bossa
            try:
                os.rmdir(d)
            except OSError:
                break


def anonim_preflight(args, out_dir):
    """Anonim calistirmanin on denetimi, HICBIR cikti yazilmadan once (wa2md ve wa_web ayni yol): ad sozlugu var mi
    (yoksa --sozluksuz gerekir), inceleme klasoru git calisma agacinin disinda ve yazilabilir mi. args.review_dir
    verilmemisse varsayilan konum atanir. -> None (devam) ya da cikis kodu 2 (Turkce mesaj stderr'de)."""
    miss = missing_name_lists()
    if miss and not getattr(args, "no_dict", False):
        print(f"{t('err')}: " + t("dict_missing", names=", ".join(miss), path=os.path.join(_HERE, "adlar")),
              file=sys.stderr)
        return 2
    args.review_dir = getattr(args, "review_dir", None) or default_review_dir(out_dir)
    if git_work_tree(args.review_dir):
        print(f"{t('err')}: " + t("review_in_git", path=args.review_dir), file=sys.stderr)
        return 2
    err = writable_dir(args.review_dir)
    if err:
        print(f"{t('err')}: " + t("review_unwritable", path=args.review_dir, err=err), file=sys.stderr)
        return 2
    return None


def write_manifest(folder, manifest, labels=None):
    """Sohbet-N/ekler.md: her ek (anonim ad), turu ve durumu. -> (kopyalanan Counter, kopyalanmayan Counter).
    labels: the label set to write with (default: the active one; the masked web path passes the payload's)."""
    L = labels or _L
    copied, skipped = {}, {}
    lines = list(L.manifest_head)
    for shown, (kind, status) in manifest.items():
        lines.append(f"| {shown.replace('|', '/')} | {kind} | {status} |")
        d = copied if status == L.status_copied else skipped
        d[kind] = d.get(kind, 0) + 1
    with open(os.path.join(folder, L.manifest_file), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    return copied, skipped


def write_review(review_dir, shown, review):
    """<review_dir>/<Sohbet-N>-supheli-adlar.txt: maskelenmeden kalan, ad olabilecek sozcukler (yalniz operator icin).
    review_dir varsayilan olarak cikti klasorunun disinda (default_review_dir); git agacinin icine yazilmaz."""
    if git_work_tree(review_dir):
        raise RuntimeError(t("review_in_git_exc"))
    path = os.path.join(review_dir, sanitize(shown) + _L.review_suffix)
    if not review:
        if os.path.isfile(path):
            os.remove(path)
        return None
    os.makedirs(os.path.dirname(path), exist_ok=True)
    prio = {"honorific": 0, "capitalized": 1, "lowercase": 2}
    rows = sorted(review.values(), key=lambda r: (prio.get(r[2], 3), -r[1], _key(r[0])))
    shown_why = {"honorific": t("why_honorific"), "capitalized": t("why_capitalized"), "lowercase": t("why_lowercase")}
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(t("review_head", shown=shown))
        for word, n, why, ex in rows:
            reason = shown_why.get(why, why)
            f.write(f"{word}\t{n}\t{reason}\t" + " | ".join(e.replace("\t", " ") for e in ex) + "\n")
    return path


def free_name(name, taken):
    """The folder name of a chat -> one that no other chat of this run has: "X", "X (2)", ... taken (a set, filled
    here): the names given out so far. None: the caller writes one chat only."""
    first, n = sanitize(name), 1
    folder = first
    while taken is not None and nfc(folder).casefold() in taken:
        n += 1
        folder = "%s (%d)" % (first, n)
    if taken is not None:
        taken.add(nfc(folder).casefold())
    return folder


def write_chat(chat, msgs, export, out_dir, anonim=False, chat_no=1, label=None, no_media=False, copy_docs=False,
               extra_names=None, group=None, review_dir=None, no_dict=False, group_name=None, taken=None):
    """Tek Markdown yazici: <out>/<chat>/<chat>.md + media/ + ekler.md. Telefon ve web yolu burayi kullanir.
    anonim=True: Anonymizer uygulanir, klasor/dosya 'Sohbet-<chat_no>' (label verilirse o); CLI'lar varsayilan True verir.
    Anonim modda gercek ad<->etiket iliskisi hicbir yere (dosya, konsol, log) yazilmaz; anonimlestirilemeyen belge
    turleri (COPY_KINDS disi) copy_docs olmadan kopyalanmaz; supheli kalan sozcukler review_dir'e (varsayilan:
    kullanici durum klasoru, cikti klasorunun disi) yazilir. Ad sozlugu (adlar/) yoksa no_dict olmadan hata.
    taken: the folder names of this run (free_name): two chats of one name never overwrite each other.
    group: grup sohbeti mi (None: msgs'ten). -> (md_path, mesaj_sayisi, kopyalanan_medya, eksik_medya)"""
    msgs = mark_system_lines(group_name or chat, msgs, group)
    select_packs(msgs)
    if anonim and missing_name_lists() and not no_dict:
        raise RuntimeError(t("dict_missing_exc"))
    anon = Anonymizer(chat, msgs, chat_no, label, extra=extra_names, group=group) if anonim else None
    shown = anon.code if anon else chat
    name = free_name(shown, taken)
    shown += name[len(sanitize(shown)):]        # the " (2)" of the folder
    folder = os.path.join(out_dir, name)
    os.makedirs(folder, exist_ok=True)
    manifest = {}
    md, used, missing = render(chat, msgs, export, anon=anon, no_media=no_media, copy_docs=copy_docs, manifest=manifest)
    copied = copy_media(export, used, os.path.join(folder, "media"), anon.media_name if anon else None) if used else 0
    md_path = os.path.join(folder, name + ".md")
    with open(md_path, "w", encoding="utf-8", newline="\n") as f:
        f.write(md)
    real = sum(1 for m in msgs if m["sender"] and "tail" not in m)
    print(t("summary", shown=shown, real=real, copied=copied, missing=missing, path=md_path))
    if not _PINNED[0] and current_packs() == "auto":      # an explicit --packs / WA2MD_PACKS needs no report
        codes = _P.code.split("+")
        print(t("packs_auto", codes=", ".join(codes), n=len(codes), total=len(wa2md_lang.PACKS)))
    if manifest:
        c, sk = write_manifest(folder, manifest)
        fmt = lambda d: ", ".join(f"{k} {v}" for k, v in sorted(d.items(), key=lambda x: -x[1])) or "-"
        print(t("attach_warn", c=sum(c.values()), cd=fmt(c), s=sum(sk.values()), sd=fmt(sk),
                path=os.path.join(folder, _L.manifest_file)))
    if anon:
        if copied:
            print(t("media_warn", n=copied))
        print(t("masked", counts=_count_line(anon.stats) or "-"))
        if missing_name_lists():
            print(t("no_dict_warn"))
        path = write_review(review_dir or default_review_dir(out_dir), shown, anon.review)
        if path:
            first = sum(1 for r in anon.review.values() if r[2] != "lowercase")
            print(t("review_summary", n=len(anon.review), first=first,
                    passes=sum(r[1] for r in anon.review.values()), path=path))
        else:
            print(t("review_zero"))
        print("   " + t("limit_note"))
    return md_path, real, copied, missing


def add_anonim_args(p):
    # English names are primary; the Turkish names are accepted aliases with identical behaviour (same dest, same default).
    # dest stays "anonim": it is an internal key read by wa2md.py, wa_web.py and the tests.
    p.add_argument("--anonymize", "--anonim", dest="anonim", action=argparse.BooleanOptionalAction, default=True,
                   help=t("help_anonymize"))
    p.add_argument("--extra-names", "--ek-adlar", dest="extra_names", type=parse_names, help=t("help_extra_names"))
    p.add_argument("--review-dir", "--inceleme-dizini", dest="review_dir", help=t("help_review_dir"))
    p.add_argument("--no-dictionary", "--sozluksuz", dest="no_dict", action="store_true", help=t("help_no_dict"))


def parse_names(s):
    """'Ad Soyad,Ad2' veya '@dosya' (satir basina bir ad, # aciklama) -> [ad]. 'company:<ad>' bir isletme adidir; hangi
    girdinin gecersiz oldugunu cekirdek soyler (core/src/engine/extra.rs)."""
    if s.startswith("@"):
        try:
            with open(s[1:], encoding="utf-8-sig") as f:
                items = [l.strip() for l in f if l.strip() and not l.lstrip().startswith("#")]
        except OSError as e:
            raise argparse.ArgumentTypeError(t("names_unreadable", kind=type(e).__name__))
    else:
        items = [x.strip() for x in s.split(",") if x.strip()]
    items = [nfc(x) for x in items]
    if items and not wa2md_core.available():        # without the engine check_packs_env stops the run
        for x in items:
            bad = wa2md_core.unit("extra_entry", x)
            if bad:
                raise argparse.ArgumentTypeError(t("extra_bad_kind") if bad == "kind" else t("extra_bad_name"))
    return items


def parse_date(s):
    try:
        return dt.date.fromisoformat(s)
    except ValueError:
        raise argparse.ArgumentTypeError(t("bad_date", value=s))


def build_parser():
    ap = argparse.ArgumentParser(description=t("help_description"))
    ap.add_argument("inputs", nargs="+", help=t("help_inputs"))
    ap.add_argument("--out", required=True, help=t("help_out"))
    ap.add_argument("--only", help=t("help_only"))
    ap.add_argument("--from", dest="date_from", type=parse_date, help="YYYY-MM-DD")
    ap.add_argument("--to", dest="date_to", type=parse_date, help="YYYY-MM-DD")
    ap.add_argument("--name", help=t("help_name"))
    ap.add_argument("--chat-file", "--sohbet-dosyasi", dest="chat_file", help=t("help_chat_file"))
    ap.add_argument("--no-media", "--medya-yok", dest="no_media", action="store_true", help=t("help_no_media"))
    ap.add_argument("--copy-documents", "--belgeleri-kopyala", dest="copy_docs", action="store_true",
                    help=t("help_copy_documents"))
    add_anonim_args(ap)
    add_lang_arg(ap)
    return ap


def main(argv=None):
    try:
        return _main(argv)
    finally:
        reset_lang()


def _main(argv):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    init_lang(argv)
    ap = build_parser()
    args = ap.parse_args(argv)
    check_packs_env(ap)
    if args.anonim:
        rc = anonim_preflight(args, args.out)
        if rc:
            return rc

    try:
        items = discover(args.inputs)
    except (FileNotFoundError, ValueError) as e:
        print(f"{t('err')}: {e}", file=sys.stderr)
        return 2
    done = failed = 0
    taken, read = set(), []
    red = redact_console(args)

    def guarded(ref, path, step, *a):
        """One step on one input -> its result; an error is reported and gives False."""
        try:
            return step(*a)
        except zipfile.BadZipFile:
            print(f"{t('err')}: " + t("not_a_zip", who=ref if red else repr(path)), file=sys.stderr)
        except ValueError as e:
            why = ref + ": " + getattr(e, "red", t("no_chat_in_input")) if red else e
            print(f"{t('err')}: {why}", file=sys.stderr)
        except Exception as e:  # noqa: BLE001 - anonimde iz/yol (ad icerir) yerine yalniz tur
            if not red:
                raise
            print(f"{t('err')} [{ref}]: " + t("unexpected", kind=type(e).__name__), file=sys.stderr)
        return False

    for idx, (kind, path) in enumerate(items, 1):
        ref = t("ref_input", n=idx)
        exports = guarded(ref, path, load_input, kind, path, args, ref)
        if exports is False:
            failed += 1
            continue
        read += exports
        for export in exports:      # one input can hold several chats
            r = guarded(ref, path, process, export, args.out, args, done + 1, ref, taken)
            if r is True:
                done += 1
            elif r is False:
                failed += 1
    report_rest(args.inputs, items, read, args)
    if done == 0 and failed == 0:
        print(t("no_match"), file=sys.stderr)
        return 1
    return 1 if failed and not done else 0


if __name__ == "__main__":
    sys.exit(main())
