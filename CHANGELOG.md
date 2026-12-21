# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project intends to follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it has a stable release.

## [Unreleased]

### Added

- WhatsApp Web collector: the message text and the chat name are sealed (encrypted) in the tab before a bundle is downloaded, with a one-time key kept in the user state folder; `import` opens them in memory, masks them with the one anonymizer and deletes the key after a successful run, so no readable chat text reaches the disk ([#21](../../issues/21)). In-browser masking was not built (reasons in #21).
- WhatsApp Web collector: checkpoint parts every 10 minutes (`--checkpoint-minutes`) and a **Stop and save** button; `import` converts an unfinished collection from its newest checkpoint ([#20](../../issues/20)).

- Initial public release: converts WhatsApp chat exports (phone export zip or folder, and the WhatsApp Web collector path through `wa_web.py`) to Markdown with media; anonymization of direct identifiers is on by default (person names, phone numbers, e-mail addresses, IBAN, national ID numbers, plates, trade names, domain names, usernames, passwords and one-time codes), with an offline name and place dictionary built from Wikidata (CC0 1.0).
- English as the primary language ([#1](../../issues/1)): English `README.md` and Turkish `README.tr.md`; English option names with the Turkish names kept as aliases (`--no-media`/`--medya-yok`, `--copy-documents`/`--belgeleri-kopyala`, `--extra-names`/`--ek-adlar`, `--review-dir`/`--inceleme-dizini`, `--no-dictionary`/`--sozluksuz`, `--anonymize`/`--anonim`); English console and help messages by default, Turkish with `--lang tr` or `WA2MD_LANG=tr`; a console warning when media is copied in anonymous mode.
- Community files: security policy, contributing guide, code of conduct, issue forms and a pull request template.
- Language packs ([#2](../../issues/2)): the engine reads every language-specific word, pattern and label from a pack (`wa2md_lang/`); Turkish (`tr`) and English (`en`) packs ship.
- English pack: English given names (Wikidata, CC0), US surnames (US Census 2010, public domain), English names that are also ordinary words (masked only with context), titles (`Mr`, `Mrs`, `Dr`, ...), contact words, English trade names and legal forms (`Ltd`, `Inc`, `LLC`, ...), password and one-time-code words, UK/Irish IBAN, month and day names, a place list; `tools/build_en_lists.py` rebuilds the lists. Not yet included: US/UK national ids and card numbers.
- Phones: UK and US/Canada national shapes in the English pack (ungrouped and space-only shapes only after a phone word), extensions, guards against dates, times, prices, measures, versions, coordinates, tracking and card-like numbers.
- Given names of more origins (`adlar/en-given-more.txt`, Wikidata, CC0) and ordinary-word lists per pack (`adlar/en-common.txt`: Wikidata Lexemes (CC0) and public-domain Project Gutenberg word counts; `adlar/tr-common.txt`: hand-compiled for this project; no share-alike data) for the cross-pack rule: with several packs, a given name of one pack that is an ordinary word of another is a word-name (`ben`, `kim` stay in a Turkish sentence; `Ben called` is masked).
- A console line per chat with the automatically selected packs.
- `--packs auto|en|tr|en,tr` and `WA2MD_PACKS`: packs used to find names in the chat text; `auto` (default) chooses per chat from the chat's own messages. The export's system lines and markers are always read with every pack.

- Review of a65d79e ([#2](../../issues/2)): automatic selection counts only language-only evidence and selects every pack below a 10 % score (third-language chats); in a chat one language clearly dominates, a name of the other pack that is an ordinary word of the dominant language needs strong evidence; surnames after an English given name in short and multi-name lines, possessives, hyphenated/apostrophe surnames, an initial before a listed surname, `Limited` alone and two-line signatures are masked; Turkish mobile numbers are masked with every selection; an IBAN of any country is masked whole as `[iban]` (mod-97 check); an invalid `WA2MD_PACKS` value is a usage error.

### Changed

- **The masking engine is now one Rust core compiled to WebAssembly** (`core/`, built to `wa2md_assets/wa2md_core.wasm`, which is committed: no Rust is needed to use wa2md). `wa2md.py` no longer contains masking rules; `Anonymizer` and the functions around it (`is_group`, `mark_system_lines`, `detect_packs`, ...) keep their signatures and call the core through the new module `wa2md_core.py`. The masking output is unchanged: the core replays every anonymizer call recorded from the former Python engine over the whole test suite with zero differences, and the Python test suite runs on the core. The language packs stay in `wa2md_lang/` and are exported to the core (`core/tools/export_data.py`); the module embeds that export and the dictionaries of `adlar/`, so **a change to a pack or to a dictionary file takes effect after `core/build.sh`** (before, an edited dictionary file was read at the next run). CI rebuilds the module and compares it byte for byte ([#26](../../issues/26)).
- **wa2md now has one runtime dependency: `wasmtime`** (Apache-2.0; wheels for Windows, Linux and macOS, Python 3.9 and later). It runs the masking engine (next item). `pip install .` installs it; from a checkout without installing run `python -m pip install "wasmtime>=51"` first. Before this, wa2md used the Python standard library only ([#26](../../issues/26)).
- `wa_web.py import` deletes the bundle files of every chat it converted successfully, because they hold the unmasked chat; `--keep-bundles` keeps them ([#20](../../issues/20), stop-gap for [#21](../../issues/21)). Bundle format 2: snapshot parts and `mediaParts`; format 1 bundles are still read. A session without a final part (only checkpoints arrived) keeps its files until the final part has been imported. On the CDP path a failed collection is converted from its checkpoints and **Stop and save** ends the whole run.
- **Output labels are English by default** and follow `--lang` / `WA2MD_LANG`: `Chat-N`, `Person N`, `[phone]`, `[company]`, `[path]`, `[email]`, `[user]`, `[password]`, `[code]`, `Participants:`, `attachments.md`, `Chat-N-suspect-names.txt`. **To keep the previous Turkish labels (`Sohbet-N`, `Kişi N`, `[telefon]`, ...) use `--lang tr` or `WA2MD_LANG=tr`**; with `--packs tr --lang tr` the Markdown output is byte-identical to the previous version except that an IBAN of any country is now masked whole as `[iban]`.
- Internal statistics and review-reason ids are English (`dictionary`, `honorific`, `place_unclear`, ...); the console shows them in the selected language as before.
- Test data uses reserved example numbers and names only.
- Documentation: `README.md` and `README.tr.md` are short entry pages; the long sections moved unchanged in substance to topic pages in `docs/` (English) and `docs/tr/` (Turkish, same file names): `whatsapp-web.md`, `phone-export.md`, `anonymization.md`, `language-support.md`, `options.md`, `blind-run.md`, `output-format.md`, `data-sources.md`. Help texts that pointed at the README now point at these pages; the source distribution includes `docs/`.

### Removed

- The optional `phonenumbers` validation of `+`/`00` phone candidates and the `phone` extra (`pip install "wa2md[phone]"`): the masking core has no such validation, so every candidate of the phone pattern is masked, also one with an unknown country code or an impossible length ([#26](../../issues/26)).

### Fixed

- Turkish: a surname that is also an everyday word (`Açık`, `Beyaz`, `Kısa`, ...; 44 words in the word-name list `adlar/sozcuk-adlar.txt`) that was learned from an honorific (`Açık Bey`) or a mention (`@Açık`) is now masked in its capitalised forms, apostrophe suffixes included (`Açık'a`, `dün Açık geldi`, as before), but no longer in the all-lower-case ordinary word (`kapı açık`). Other names, real surnames and given names that are words are masked in every form as before ([#22](../../issues/22)).

[Unreleased]: ../../commits/main
