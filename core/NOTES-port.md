# Port notes: masking engine, Python -> Rust (issue #26, step R3)

Reference: `wa2md.py` (Python 3.12). Proof: `cargo test --release` in `core/` (tests/parity.rs replays
`tests/data/corpus.jsonl.gz`, recorded by `tools/record_corpus.py`) and
`cargo build --release --target wasm32-unknown-unknown`.

## File map (wa2md.py -> core/src)
| Python | Rust |
|---|---|
| `str` methods, `re.escape`, `os.path.splitext/basename`, NFC | `pystr.rs` |
| `wa2md_lang` packs (via `data/packs.json`), `check_pack`, labels | `packs.rs` |
| `_read_list`, `name_lists`, `places`, `ilan_words`, `_pure_place` data | `lists.rs` |
| module constants (`_SEP` ... `_ROUTE_POST`), every `@_on_pack` builder, `_key`, `_name_regex`, `_alt`, `_first_alt`, `_windows`, `_part_combos`, `_concat_forms`, `_is_sector`, `_web_distinct`, `_inst`, `_ordinary` | `engine/patterns.rs` (`Statics`, `Active`) |
| `_cred_like`, `_mask_tok`, `_next_line_value`, `_cred_line` | `engine/secrets.rs` |
| `split_line`, `message_parts`, `system_people`, `group_only_event`, `title_event_line`, `title_senders`, `is_group`, `mark_system_lines` | `engine/system.rs` |
| `_tokens`, `_merge`, `_overlaps`, `_landmark`, `_ad_line`, `_route_adjacent`, `_route` | `engine/names.rs` |
| `Anonymizer.__init__`, `_compile`, `_learn`, `_strengthen`, `_ctx_label`, `_ctx`, `_pre_apply`, `_rx_sub`, `_web`, `_url_rest`, `_mask`, `_name_label`, `text`, `sender`, `media_name`, `_iban_valid` | `engine/anonymizer.rs` |
| `Anonymizer._special`, `_scan` (their closures are methods; shared locals in `Sp` / `Sc`) | `engine/scan.rs` |
| `pack_scores`, `_choose`, `detect_packs`, `_dominant`, `select_packs`, `use_pack`, `_activate`, `is_title_line`, `media_kind` | `engine/mod.rs` (`Engine`) |
| the only use of the `pyre` API | `engine/rx.rs` |
| ops (`config`, `anon_*`, `unit`, `mask_chat`), `call` | `api.rs`; C ABI in `lib.rs` |

## Rules kept
- Regex sources are built like the Python strings. Drift check: run the parity test with
  `SOURCES_OUT=<file>`; it writes the sources of all six pack sets; compare with the attributes of `wa2md` after
  `use_pack(merge(codes, labels=lang))`. Last result: 634 identical, 72 differ only in the order of alternatives
  that Python takes from a `set`, 0 different.
- Text that Python indexes is `&[char]`; offsets are code points. `id(m)` is the message index (`CtxKey::Msg`),
  a text without a message is `CtxKey::S(text)`.
- `_activate`: an `Active` (patterns + dictionaries + the lru caches) is built once per pack set and
  dictionary state and reused; this equals rebuilding because the builders are pure.
- An Anonymizer runs on the engine's CURRENT pack state at every call (`Engine::anon`), as the Python globals do.
- `_phone_ok` is always true (optional `phonenumbers` not ported).

## Traps
- `_WORD` is defined twice in wa2md.py; at run time `pack_scores` uses the SECOND one (letters only).
- `ad()` / `_ad_ctx()` sets `_ad_used`: the order and short-circuiting of every condition that calls it matters.
- `re` calls with `pos`: lookbehind sees the text before `pos`; with a slice (`text[a:b]`) it does not. Slices in
  Python are slices here (`_LM_HZ`, `_AS.search(chain)`, `_ROUTE_CONTACT_END`, `_JOIN_GAP.fullmatch`).
- `_rx_sub` may switch to a match of `_caprx`: group lookups by name must use the regex the match came from.
- `cfg.missing` of the corpus must be the engine's own state (`_LISTS["missing"]`): tests replace
  `wa2md.missing_name_lists` to simulate a missing dictionary while the lists stay loaded.

## `// py set order` spots (Python iterates a set; here: code point order, then stable by length)
- `patterns.rs` `sorted_len_desc`: `_alt`, sector keys, `_WEB_KEYS` (also the replace order in `_web_distinct`).
- `anonymizer.rs`: `sfx_names`, `names` / `cats` / `caps` in `_compile` (order of trie siblings of equal depth and of
  equal-length alternatives), `sorted(self._secrets, key=len)` in `text`.

## Not done / next
- A parity test for `mask_chat` against `render()` (self-test only: tests/api.rs).
- The C ABI is compiled for wasm32 but was not run in a wasm runtime here (none installed).
- `mask_chat` ignores a `files` field of a message: on this path `export` is absent, every attachment goes through
  `media_name(basename)`.
