# Port notes: masking engine, Python -> Rust (issue #26, steps R3 and R4)

The engine was ported from `wa2md.py` (Python 3.12) as it stood in commit 9cd3b4b; the file map below names the Python
functions of that commit. Since step R4 `wa2md.py` holds no masking rule: it is a host that calls this crate's module
(`wa2md_core.py`, `wasmtime`). Proof: `cargo test --release` in `core/` (tests/parity.rs replays
`tests/data/corpus.jsonl.gz`) and the Python suite (`python -m unittest discover -s tests`) running on the module.

## The parity corpus is frozen
`tests/data/corpus.jsonl.gz` was recorded from the Python engine by `core/tools/record_corpus.py` (every Anonymizer
construction and call of the Python test suite, plus unit oracles). That engine no longer exists, so the recorder was
removed in the commit that removed the Python rules (git history keeps both). The corpus stays as the golden record:
the replay must keep `mismatches=0`. A deliberate behaviour change is made in the engine with a test of its own
(Rust test or Python suite) and, where it changes a recorded result, by editing that record with the reason in the
commit message.

## Build
`core/build.sh` builds `wa2md_assets/wa2md_core.wasm` (committed: users install without Rust). Reproducible: toolchain
pinned in `rust-toolchain.toml`, `--locked`, source paths remapped, release profile fixed in `Cargo.toml`
(opt-level 3, fat LTO, one codegen unit, panic=abort, stripped), 8 MB wasm stack. CI rebuilds and compares the bytes
(`core/build.sh --check`). The module has no imports. It embeds `data/packs.json` and the dictionaries of `adlar/`:
after a change to `wa2md_lang/` run `python core/tools/export_data.py`, after any change here or in `adlar/` run
`core/build.sh`, and commit the module with the change.

## Host contract (wa2md.py, wa2md_core.py)
- Engine state of the host goes to the core with `config` before a request, only when it changed: message language,
  `--packs`, the pin (`use_pack`: key of a shipped set, or `custom:<hash>` plus the pack as JSON), dictionary files
  missing on disk. `reset: true` is `use_pack(None)`.
- `anon_new` selects the packs of the chat; its reply names the set (`tr+en@en`), which the host adopts for the
  labels of the Markdown writer.
- Message identity: `id(m)` of the host is the index in `msgs`; a message not in `msgs` is sent once as `mx` with an
  index from 100000 (as the recorder did).
- `anon_state` also returns `order` (insertion order of stats / review), `labels` as pairs and `people`: a JSON object
  does not keep the order of a Python dict.
- `unit` functions added for the host: `_first_alt`, `message_parts`, `is_title_line`, `media_kind`, `pack_scores`,
  `_dominant`, `name_lists`, `_value` (a pattern source, word list or number by its Python name), and the building
  blocks of a pack's phone shapes (`_blocks`, `_dl`, `_after_words`), which `wa2md_core.pack_json` uses to export a pack.
- A custom pack can only name dictionary files that the module embeds (`src/lists.rs`).
- `wa2md_call_keep` (lib.rs) is `wa2md_call` with the reply kept by the module until the next request: the host
  keeps one request buffer and makes one call into the module per request (a call costs about 40 microseconds under
  wasmtime's Python binding, the former four calls per request were most of the run time of a large chat).
  `render_parts` gives `render()` the parts and title-line decisions of every message in one request.
- A panic is a trap (`panic=abort`): the host drops the instance and loads a fresh one on the next call; handles of
  the old instance are gone.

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
- `_phone_ok` is always true: the optional `phonenumbers` validation was not ported and is removed from the tool.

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
- A parity test for `mask_chat` against `render()` (self-test only: tests/api.rs). The Python host does not use
  `mask_chat`; it makes the single calls of `render()` through the `Anonymizer` handle.
- `mask_chat` ignores a `files` field of a message: on this path `export` is absent, every attachment goes through
  `media_name(basename)`.
- Speed (issue #8): `render()` still makes one core call per text part, sender line and attachment name. A
  50,000-line synthetic export of a low-masking chat takes about 24 s here (former Python engine: 5 s); the test
  suite takes 40 s (former: 87 s).
