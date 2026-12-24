[README](../README.md) | **English** | [Türkçe](tr/options.md)

# Option names and console language

Every option has an English primary name. The old Turkish names are accepted as **aliases**: same destination, same default, same behaviour (existing commands keep working).

| English (primary) | Turkish alias | Meaning | Command |
|---|---|---|---|
| `--no-media` | `--medya-yok` | leave media out of the output | `wa2md.py`; `wa_web.py snippet/import/export` |
| `--chat-file` | `--sohbet-dosyasi` | name of the chat `.txt` to read when the input holds several, also as `Folder/_chat.txt` ([which one is read otherwise](phone-export.md)) | `wa2md.py` |
| `--copy-documents` | `--belgeleri-kopyala` | when anonymizing, also copy attachments other than image/video/audio | `wa2md.py` |
| `--extra-names` | `--ek-adlar` | backup name list (`"First Last,Nickname"` or `@file`); `company:NAME` marks a business or brand name ([below](#business-and-brand-names)) | `wa2md.py`; `wa_web.py import/export` |
| `--review-dir` | `--inceleme-dizini` | folder of the suspect-remaining words file | `wa2md.py`; `wa_web.py import/export` |
| `--no-dictionary` | `--sozluksuz` | run even if the name dictionary / place list is missing | `wa2md.py`; `wa_web.py import/export` |
| `--anonymize` / `--no-anonymize` | `--anonim` / `--no-anonim` | anonymization (default ON) | `wa2md.py`; `wa_web.py import/export` |
| `--lang en\|tr` | (new) | language of help, console messages and output labels | both (also accepted after a sub-command) |
| `--packs auto\|en\|tr\|en,tr` | (new) | language packs for finding names in the chat text (default `auto`) | both |

These were already English and did not change: `--out`, `--only`, `--from`, `--to`, `--name`, `--chats`, `--max-messages`, `--older-from-phone`, `--user-data-dir`.

## Business and brand names

An entry of `--extra-names` is a person's name unless it starts with the marker `company:` (the same word in every language), for example `--extra-names "company:Vexlund Lojistik,First Last"`; in an `@file` the marker stands on its line. Such a name gets the company label (`[company]`, Turkish `[firma]`) instead of a person number, and it is not listed among the people.

- The whole name is masked, in any case, with Turkish endings after it, and written as one word (`VexlundLojistik`, `vexlund.lojistik`).
- The name is looked for with the rules of a person entry: whatever the same entry without the marker masks is masked with the marker too (a word of the name, words joined by `&` or `-`, a surname the person rules take with it), only under the company label. The name is also found without the signs of its words (`Vexlund` for `Vex-lund`).
- There is one exception: a place that holds nothing but sector, legal and everyday words of the tool's lists, as they are written, stands alone and is not the whole name, stays readable: `Lojistik`, `Ltd`, `Uluslararası Lojistik`, `A.Ş.` stay, `Vexlund` does not. A generic word that is in none of these lists is masked, and so is a word with a sign in it (`Vex-lund`, `V&X`). Initials with dots are a name whatever word their letters spell (`D.R.`, `B.İ.Z.`); with dots only a legal form (`A.Ş.`) and listed words with a dot between them (`Ltd.Şti.`) count as such words. "Stands alone" means that no sign joins the word to something longer: an ending may follow it (`Lojistikten`, `Lojistik'ten`), but in the host of a link (`www.kargo.com/x` for `company:Vexlund Kargo`) or next to `&`, `-`, `_`, `/` it is masked as for a person entry (`www.[company].com/[path]`).
- A name or name part that a sender, a person of a system line or an entry without the marker has stays that person's label. Someone the tool only finds in the message text, and who shares a distinctive word with the business, is shown with the company label at that word.
- An unknown marker (any other single word before `:`) and a marker without a name stop the run with an argument error.

**Console language:** help text, console messages and error messages (and the header of the review file) are English by default. For Turkish use `--lang tr` or the environment variable `WA2MD_LANG=tr` (precedence: `--lang`, then `WA2MD_LANG`, then English; an unknown `WA2MD_LANG` value is ignored). The `[wa]` lines in the browser console and the green box use the same language (the language is baked into the snippet by `snippet`). Python's own `argparse` texts (`usage:`, `error:`) are not translated. The same switch selects the labels inside the output (see [Language support](language-support.md)). The console lines quoted in this README are the English messages.
