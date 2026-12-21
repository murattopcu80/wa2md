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

## The regex test data is frozen too
`tests/data/pyre_cases.json` (every pattern the Python engine compiled, with CPython's results) was written by
`core/tools/pyre_cases.py`, which collected the patterns from the Python engine in `wa2md.py`. That engine is gone,
so the script was removed with the merge of the finished regex engine into the host branch (git history keeps it:
`git log -- core/tools/pyre_cases.py`). `pyre_cases.json` and `uni_expected.json` stay as golden data of
tests/pyre_diff.rs. A new pattern in the engine gets its cases as a Rust test with results taken from CPython.

## Build
`core/build.sh` builds `wa2md_assets/wa2md_core.wasm` (committed: users install without Rust). Reproducible: toolchain
pinned in `rust-toolchain.toml`, `--locked`, source paths remapped, release profile fixed in `Cargo.toml`
(opt-level 3, fat LTO, one codegen unit, panic=abort, stripped), 8 MB wasm stack, and `-C metadata` set from the
crate name and version by `tools/rustc-stable-metadata.sh` (cargo's own value names the host platform, which changed
the order of some functions between an x86_64 and an arm64 build machine). CI rebuilds and compares the bytes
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
- `mask_chat` against `render()`: covered through `tab_round` (tests/tab_parity.rs, Markdown byte for byte). The
  Python host does not use `mask_chat`; it makes the single calls of `render()` through the `Anonymizer` handle.
- The C ABI under a wasm runtime: tests/wasm_smoke.py (wasmtime, on the committed module), see "Tab round"; the
  Python suite runs on it as well.
- `mask_chat` ignores a `files` field of a message: on this path `export` is absent, every attachment goes through
  `media_name(basename)`.
- Speed (issue #8): `render()` still makes one core call per text part, sender line and attachment name. A
  50,000-line synthetic export of a low-masking chat takes about 24 s here (former Python engine: 5 s); the test
  suite takes 40 s (former: 87 s).

## Tab round (issue #26, step R5a)

What runs in the page so that Python never needs the raw rows. New files only; `api.rs` got two dispatch arms,
`with_engine` and the `raw` parameter of `mask_chat_with` (test hook, not reachable from an op).

| Python | Rust |
|---|---|
| `wa_web.py` `parse_pre_plain`, `fold`, `parse_divider`, `meta_time`, `resolve_when`, `build_messages`, `short_id`, `doc_name`, `_media_parts`, `filter_messages`; `wa2md.detect_mdy`, `to_datetime`, `output_labels` | `web.rs` (`Web` = the patterns of the active pack set, `WebLabels`, `Date` / `Dt`); op `web` |
| the reader round (`tools/reader_ref.py`): `msg_hash`, boundary cut, the `import --from --max-messages` selection, header count, `leak_input` / `leak_count` | `tab.rs`; op `tab_round` |
| `render()` for `--no-media`, from masked parts | `tab.rs` `render_md`; in Python `wa2md_masked.py` (package root) |
| categories Mn / Nd of `unicodedata` | `web_tables.rs` (generated: `tools/gen_web_tables.py`, `--check`) |

### `tab_round`
Request `{op, rows, chat, sid?, today, lang, packs: [codes]|null, boundary: {last5: [sha256 | {sha256}], last_iso}, opts: {md}}`
(more options: "Page wiring" below).
Reply: `state` = `none` (no new message: `n_new`, `boundary_kind`, `collected`, `last_iso` of the last collected
message) | `new` | `leak` | `mismatch`; then also `first_iso`, `last_iso` (of the new messages), `last5: [{iso, sha256}]`
(of all collected messages), `n_real`, `review_count`, `stats`, and `leak` (not for `mismatch`). Only `new` carries
`chat: {code, people, msgs: [{dt, s, own, mk, parts}]}` (and `md` with `opts.md`).
- `mismatch`: the masked chat has `n_real` messages with a sender, not `n_new` (the reader's count check, which comes
  before its leak check and ends the round with its error 6). Seen when rows are not in time order.
- The leak count runs over the Markdown of exactly the returned payload (`render_md`), with the tokens of ALL raw rows.
- `own` = the row's `out` flag (the collector's `isOut`: tail-out icon, else tail-in, else a tick in the footer, else
  bubble right of the scroller's middle). `mk` = media kinds of the row (`image gif video audio document`, anything
  else `other`).
- Errors are fixed texts; no row content goes into an error.

### Order and state (kept as in Python)
`config(lang, packs)` (= `init_lang`) -> `build_messages`, hashes, cut, `is_group`, `mark_system_lines` on the pack
state the previous round left (`active_pack()`) -> `select_packs` inside `mask_chat` -> labels of the new state for
the Markdown. tab_parity.rs therefore replays the records in recording order from a fresh engine.

### Decisions and traps
- `today` is required (the core has no clock); the chat name must not be empty (`chat`, else `sid`).
- Dates print as glibc `strftime` does: a year below 1000 is not zero-padded (only a 3-digit year in a stamp gets there).
- `_media_parts`: a media key is used once (Python moves the file; a second use of the key finds no file).
- `fold` uses NFKD of the `unicode-normalization` crate (Unicode 16) and Mn from Python 3.12 (Unicode 15.0).
- The reader's header regex also counts a text line that looks like a header; `n_real` counts messages. Not equal
  only for such a text line.
- The rows of tests/fixtures/web/*.html in the recorders are a transcript of what the CollectorDom tests assert
  (`tools/web_rows.py`): the collector needs a Chrome.

### Proof
`cargo test --release`: `web parity` (tools/record_web.py: the whole suite + the row sets), `tab parity` and
`render parity` (tools/record_tab.py; boundaries hash / one hash / time / none / all new, both label languages,
explicit packs, natural leaks, and rounds with an unmasking anonymizer = `raw`). `tests/wasm_smoke.py` (needs the
`wasmtime` Python package, the wasm build and `cargo build --release --example call`): replays the tab records under
wasmtime and compares one 200-message round with the native build.
Re-record after a change of wa_web.py / wa2md.py / the packs: `python core/tools/record_web.py`,
`python core/tools/record_tab.py` (TMPDIR outside any git work tree).
Both recorders run on the core-backed `wa2md.py` (they use public functions of `wa_web` / `wa2md` and the
`Anonymizer` handle): run after step R4 they wrote `web.jsonl.gz` and `tab.jsonl.gz` byte for byte as committed.
`tests/wasm_smoke.py` reads the committed `wa2md_assets/wa2md_core.wasm` (`WA2MD_WASM` names another file).

### Page wiring (step R5b)
Additions to `tab_round`, all optional (the reader records do not use them; tests/tab_options.rs):
- `select {from, to, max}` instead of a boundary: the selection of `wa_web import --from --to --max-messages` (an
  export). `boundary_kind` is `select`, `n_new` the real messages selected. tests/test_masked.py compares the Markdown
  with `import` byte for byte.
- `boundary.until_iso`: the new messages end before that minute (a window of the past); nothing after the last new
  message belongs to the round. `last5` / `last_iso` of a `none` reply still describe everything collected.
- `extra` (names) and `chat_no` go to the anonymizer; the reply names the pack set (`pack`, e.g. `tr+en@tr`).
- Per message `k`, the neutral join key `<position in the round>-<YYYYMMDDHHMM>-<media kinds joined by + | 0>`: two
  rounds over the same boundary give the same key to the same message (the earlier round's messages are a prefix of
  the later one's). With `opts.media`, `mf`: per media item the key the collector gave it, only if it has the form
  `media-<n>` (a key built from a row id, as outside mask mode, is dropped), else null.

Where it runs:
- `wa2md_assets/wa_collect.js`, `opts.mask` (mask mode): `loadCore` (the ONE browser loader; the sketch
  `tools/tab_loader.js` is gone) instantiates the module in the page; the bundler's row parts (final, checkpoint)
  carry `{masked: true, rowCount, round: <reply>}` instead of rows; media keys are `media-<n>` (order of saving; the
  id-based key stays in page memory for the retries). Results, status, console, errors and part names carry counts,
  states and fixed texts only (`errText`). No seal in this mode.
- `wa_web.py`: `read_core`, `tab_round(page, ...)` (injects with page.evaluate, the module as a base64 argument; the
  page queues the emitted parts and Python drains the queue by polling, so there is no exposed binding and no
  evaluate call open for the whole collection; a part with `rows`, `sealed` or `chat` is refused), `write_masked`
  (Markdown through `wa2md_masked.render`, the former `tools/render_masked.py`; no engine import), and `export`
  when anonymizing.
- Proof in a browser: tests/test_browser_masked.py (CI, ubuntu, the runner's Chrome; page served with
  `script-src 'self' blob: 'wasm-unsafe-eval'`, and a control page without `'wasm-unsafe-eval'` that must refuse the
  module). The collector yields one turn of the event loop before `loadCore`, so the module is compiled as page code
  under the page's policy and not inside the DevTools evaluation that started the run. Two traps met while writing
  the tests: a Playwright route handler that accepts two arguments receives the request as the second one, and a
  whole-chat round waits about a minute at the top of the chat unless a message limit stops the scrolling first.

Media: bytes leave unchanged in media parts as they are saved (bounded page memory), named `media-<n>`; Python keeps
only the files a returned message references (`mf`) and removes the others. Media of a round whose state is not
`new` is therefore dropped.

Still on the sealed raw path (#21): the console path (`snippet` + `import`, the bundle is downloaded and opened in
Python) and `export --no-anonymize`. The review list exists only there.

### Not done
- `tools/reader_ref.py` (parity oracle of the reader round) stays while tests/data/tab.jsonl.gz is re-recordable; it
  mirrors the private reader as it was before that reader moved to `wa_web.tab_round`.
- The real WhatsApp Web page: CSP of the logged-in page, the size of the base64 argument over the DevTools
  connection and the time to instantiate were tested only on the fake page in CI.
- A masked console path (the snippet would have to carry the module, about 2.5 MB of base64, through the clipboard).
