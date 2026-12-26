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

## The rows -> messages data is frozen as well
`tests/data/web.jsonl.gz` (3807 calls) was recorded by `core/tools/record_web.py` from the Python functions of
`wa_web.py` (`parse_pre_plain`, `fold`, `parse_divider`, `meta_time`, `resolve_when`, `build_messages`, `short_id`,
`doc_name`, `filter_messages`). Those functions were deleted in the single-code-path fix (review round 1 of #26):
`wa_web import` now calls the core (`wa_web.messages_from_rows`, `select_messages`, `core_web` -> op `web`). The
recorder was removed in the same commit (git history keeps it: `git log -- core/tools/record_web.py`);
`web.jsonl.gz` stays as golden data of tests/web_parity.rs.

`tests/data/tab.jsonl.gz` (115 rounds) was recorded at commit afc3471, when the rows -> messages code and the Markdown
writer of `import` were still Python. `core/tools/record_tab.py` and `reader_ref.py` stay and run on the core-backed
path: they rewrite the file byte for byte (checked after the fix). What they still prove independently of the core is
the reader's hash, boundary cut, header count and its leak check over the written FILE; the messages and the masking
they see now come from the core.

## The replays cannot pass empty
Every replay asserts the number of records it read against the recorded number and fails below it: parity (1573
anonymizers, 45186 calls, 32541 unit oracles, `skipped == 0`), web parity (3807), tab parity (115, and at least the
recorded number of every state), render parity (68, each with recorded Markdown), pyre diff (34589 cases, 3456
patterns), uni diff (1112064 code points, 13344819 checks). A filtered run (`PARITY_T`, `PARITY_F`) skips only the
count assertion of the filtered replay.

## Regex step budget (fail closed)
`pyre` counts steps per match attempt (one `match` / `fullmatch` / `search` call with all its start positions): one
per executed instruction and context switch, and one per character a single-character repeat consumes. An attempt
over the budget ends as "no match" and raises a flag; while the flag is up every attempt returns "no match" at once.
`api::call` (and `tab::op`) checks the flag after the request: when it is up, the reply is the fixed error
`regex step limit exceeded` with `reset: true`, nothing the request computed is returned, and the engine of the
thread is dropped (anonymizers and caches could hold results of the cut-short match). Hosts: `wa2md_core.call`
raises `CoreError` and starts from a fresh instance; in the tab `core.call` throws, the collector reports the fixed
text `wa2md core: regex step limit exceeded` and emits no chat and no media.
- Prefilters (issue #8): before `pyre` enters a sub-match (a start position of a search, an alternative of a branch,
  what follows a single-character repeat) it checks the first character that sub-match needs and a leading `(?<!x)`.
  A "no" costs one step and stands for the failed sub-match; results do not depend on it
  (`prefilters_change_no_result` compares random patterns with and without). A text therefore takes fewer steps than
  before; the budgets are unchanged. The largest numbers below were measured before the prefilters.
- The bit maps of the prefilters and classes (code points below 384) are put together from maps made once per instance
  (`low_facts`), not by asking the Unicode tables for every code point of every pattern (issue #42): that was four fifths
  of the building time of a chat's patterns. `low_maps_are_the_slow_answers` compares both ways.
- Two budgets: one for a MATCH ATTEMPT and one for the whole REQUEST. `find_iter` and `sub` start a new attempt for
  every match and a request runs many patterns, so the steps of all its attempts are summed as well (plus the
  characters the start filter of a search skips); an attempt gets at most what is left of the request. Running out of
  either ends the same way.
- Host budget: `pyre::DEFAULT_STEP_LIMIT` = 5,000,000,000; `config {regex_steps: n}` sets another one (0: the
  default).
- Tab budget: `tab_round` runs with a budget of its own, `tab::TAB_STEP_LIMIT` = 1,000,000,000 (about 20 times the
  measured maximum), or `opts.regex_steps` of the request; the host budget is back in force when the round returns.
  It is smaller because the round runs in the owner's live tab.
- Request budget: `pyre::REQUEST_ATTEMPTS` = 3 attempt budgets, so 3,000,000,000 for a tab round, whatever its length.
  A host request gets 2,000 steps per byte on top (`api::STEPS_PER_BYTE`): `mask_chat` masks a whole export in one
  request, and a long export must not fail for its length. Measured on synthetic chats of short lines (3,000 to 10,000
  messages, up to 1,000 participants): 137 to 346 steps per byte in Turkish and English. Largest request of the
  recorded data: parity corpus 111,099,641; tab records 1,369,071; web records 18,592.
- Measured maximum of one attempt (`cargo test --release -- --nocapture`, lines "pyre max steps"): parity corpus
  48,800,000; pyre diff 18,421,910; tab records 61,037; web records 251. The host default is 102 times the largest.
  The 48,800,000 belong to the engine's combined pattern of links, addresses and handles (`_special`; one
  alternation of about 9,900 characters of source) searching one text of 400,006 characters: about 122 steps per
  character, linear in the length. The next attempts in size are the same pattern on texts of about 200,000
  characters (22 to 33 million) and the token pattern of `_cred_like` on the 400,006-character text (23 million).
- Cost, measured (tests/api.rs `long_line_through_tab_round`; arm64 Linux build machine): a 200,000-character line
  of ordinary chat text goes through `tab_round` in 0.46 s natively and 1.2 s under wasmtime (largest attempt
  11,878,029 steps). A 200,000-character line built to make a pattern rescan (100,000 letters, then 50,000 times
  "1 ") runs out of the tab budget and fails closed after 11.3 s natively and 17.9 s under wasmtime (the committed
  module, Python binding); with the host budget of 5,000,000,000 the same text takes 56 s natively. Chrome's
  WebAssembly engine was not timed. Several such attempts in one round end at the request budget, after at most about
  three times as long.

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
  `render_parts` gives `render()` the parts of every message in one request (to look up the attachments in the
  export); `mask_chat` on the handle (`id`) then makes every masking call of the chat in one request.
- ONE Markdown writer: `wa2md_masked.render`. `wa2md.render` prepares its input (masked parts from `mask_chat`, or the
  parts as they are for `--no-anonymize`; which file of the export an attachment names) and the writer decides how an
  attachment is shown (copied, not copied, missing, `--no-media`) and fills the attachments list.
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

## Suffixes after a label (issue #38)
`suffix::fit` rewrites the Turkish suffix after a label to the form of the label. There is one call for masked text, at
the end of `Anonymizer::text` (after the masks of the engine and the readers are united; `masked` is the step before,
which `media_name` compares with), and one for the labels that the tab round's clearing step puts in. It reads the text
in its composed plain form (`crate::plain`) and replaces only the suffix. Grammar and generator are the same templates:
a template matches what any stem can give, `realize` writes what the label gives, so the output depends on the chain of
morphemes and the label alone. A new label shape goes into `Shapes`, a new suffix into the move tables, each with a
line in tests/suffix.rs. Words must not change: the apostrophe stands directly after the label, without one only after
a name label inside a token (`moves(_, true)`, a smaller grammar), and `WORDS` lists the chains that are everyday words (add one there when a
word is found to change). The recorded corpus and tab rounds are older than the rule and replay with
`suffix::off_for_test`; `tests/parity.rs` replays the corpus with the rule on as well and allows a difference in
suffixes after labels only, and only the runs listed in its `SUFFIX_RUNS` in a form that fits the label (`form_fits`) (a new one is a new suffix or a rewritten
word). `settle` drops empty templates (the third person possessive) first: what stands around them is read as
neighbours, so a stem with a buffer (`'sinimi`) and one without (`'inimi`) give one form.

## The name only a title shows (issue #40)
`patterns.rs` `name_before_title` (pack fields `honorific_name*`): a word of no list directly before `Bey` / `Hanım`.
Such a finding is marked `honorific_bare`: `learn` spreads it in capitalised forms only, the first scan learns it after
all other evidence (no label of the other rules changes its number), and it is no context for the word next to it. The
corpus is older than the rule and replays with `title_names_off_for_test`; `tests/parity.rs` replays it with the rule on
as well, allows new person labels only and prints every newly masked word.
The endings of `ordinary` do not count here ('Kristin', 'Jodi'). A word of `honorific_name_stop` keeps its endings:
`inflected_stop` tries every place where `honorific_name_ending` can begin (its look-behinds see the stem: length,
buffer letter, vowel harmony), with the soft last letter of `honorific_name_soft`. It reads the word as written in
Turkish lower case, not the key: in the key 'maçı' + 'de' is 'macide'. `honorific_name_lookalike` ('Sakine') is asked
first.
`honorific_name_unsure` (title + next word, 'beyin ameliyatı'): only a name with other evidence counts there.

## A new rule only adds masks (shared test)
Issue #61. A new masking rule must not make anything readable that the engine masks without it. `tests/only_adds.rs`
compares "rule off" with "rule on" for every rule in one way; the generator and the comparison are in
`tests/common/only_adds.rs`. A branch with a new rule does not write a comparison of its own.

**How a branch adds its line.** The rule gets a test hook as the others have (`pub fn ..._off_for_test(off: bool)`, a
thread-local switch, not reachable through `api::call`), and `tests/only_adds.rs` gets one test:
`only_adds("my rule (#n)", wa2md_core::engine::my_rule::off_for_test, Seeds::new(&["a text the rule acts on", "one with a slot {}"], TAGS));`
The shapes are texts the rule acts on; `{}` is a slot that a neighbour fills (a name between a keyword and a number).
`TAGS` says where else the rule acts (`MAP`, `TRACK`, `TITLE`, `SUFFIX`, `HIDDEN`, `PHONE07`, `NAME`, `NUMBER`, `LINK`,
`TYPED`, or 0): a control chat holds no shape and nothing with these tags. A rule that an entry switches instead of a hook
passes a hook that does nothing and `Seeds::extra_on` (the `extra` of the request, given with the rule on only).
`chats(n)` sets the size (default 900 chats; a call takes 15 to 45 seconds in CI, the whole of tests/only_adds.rs, seven
calls and the harness's own tests, 50 to 70 seconds).

**What it does.** Every generated chat runs with the rule off and on, each side on a thread of its own, on the file path
(`mask_chat`) and in the web round (`tab_round`), with the packs tr, en and tr+en. Findings:
- `opened`: a letter or digit of a message that is masked with the rule off and readable with it on, in any message of
  the chat (also the later ones: what the engine learned);
- `glued`: a digit of the text stands directly behind the number of a label (`Kişi 334`);
- `differs`: a control chat (no shape, no tag of the rule) whose whole reply is not identical on a path;
- `sent`: a web round that is refused with the rule off (`leak`, `mismatch`) and goes out with it on has no "before" of
  its own. It is read in two ways. By the lists of the chat (`shown_all`): no name token of a person of the generator
  (as written, without hidden characters, by its bare letters), no e-mail address or handle and no seven digits in a row
  of a digit run of ANY text of the chat (neighbours, the shapes of the rule, later forms) may be readable. And against
  the file path, which refuses nothing (`sent_against_the_file_path`): what the file path masks, with the rule off or
  on, must not be readable in the round. The second way sees a name in the rule's own shapes (`Zorvan Bey`) without a
  list; a name that no path masks is no finding;
- `unknown label`: an output holds a text in square brackets that is no label by the definition below and no text of
  the message. That message is not judged, and the call fails.

A hook that switches nothing (no output differs) is an error too, and so is a path on which too little is compared: per
path and pack selection the chats whose two sides both went out and were compared message by message are counted
(`pairs`, in the summary line), and `verdict` asks at least nine of ten chats on EACH path, the file path and the web
round (`least_pairs`). So up to a tenth of the chats of a path may be refused or fail on both sides and compare nothing;
the summary line prints how many did (`refused or failed on both sides`, per path and as a share of the comparisons).
At most ten cases are printed, one of each kind and
path first, each with packs, path, the chat and both outputs; `show_both` prints both sides for given messages (for
reducing a case).

**What a label is** (the comment block "THE DEFINITION of a label" above `labels_at` is the authority). The comparison
lets a label stand for any stretch of the message, so what it reads as a label is never compared. A label is exactly: a
mask or a cleared label of an ACTIVE pack of `data/packs.json` (`labels.masks`, `cleared_*`; with the packs `tr` the
English labels are no labels), a person or chat label of an active pack (`Kişi 3`, `Kişi-12`, `Kişi ?`, `Kişi [no]`,
`Sohbet-12`; one or two digits), such a label with an apostrophe and up to six letters behind it in the output with the
rule on (#38), and a label that the caller DECLARES. A rule under test that writes a label no pack has yet passes it in
its seeds: `Seeds::new(...).label("[kart]")`. Anything else in brackets is text and is compared as text; nothing is
guessed. (Until review round 2 letters in square brackets that did not stand in the message were taken for a label:
`[Zorvan Bey]` passed when the web round had dropped a hidden character beside the name.) "Stands in the message" is
decided in the harness's own plain reading on both sides (`plain_reading`: hidden characters and combining marks
ignored, a no-break space read as a blank; nothing of the engine is called), for a declared label too: a declared label
whose text stands in the message is text there.

**The generator** (the same seeds give the same chats). Beside a shape stands a neighbour by the plan of `turn_plan`:
every neighbour that is no phone gets a turn; of the phones (16 groupings x every separator, the largest part of the
neighbours) every grouping and every separator gets one, NOT every pair of them (at 900 chats about 180 of the pairs;
`only_adds` fails when the chats of a call are too few for this, `every_class_has_a_turn`). The neighbours: the phone
groupings of both packs with EVERY separator that a phone pattern of `data/packs.json` allows (read from the patterns at
test time, `separators`), ids, IBANs, card-like runs, plates, parts of numbers, e-mail addresses, handles, profile links,
links with tracking parameters (plain, full-width `？`, nested), map links, coordinates, typed labels (`Kişi 3`,
`Person 5550147`, `Kişi 234`, `Chat-12`, the label of a shared name `Kişi ?`), order and code words beside a phone
(`Sipariş`, `Kod`, `Order`, `Ref`), company and brand names, and ten invented people in every form: name, surname first,
lower and upper case, letter and mark apart, with a title (`Bey`, `Hanım`, `Sayın`, `Sn.`, `Mr`, `Mrs`, `Dr`, `Rev`, `Prof`,
`müdür`), with a suffix (with and without an apostrophe), contact line, signature, a long name between a keyword and a
number, glued by `_` or digits, beside a namesake (the same given name, the same surname), the short forms of a name of
three words, as a company with a legal form (`Ltd`, `A.Ş.`, `Ltd. Şti.`, `Inc`, `GmbH`), with an initial before the surname
(`z. Quell`, `Z. Quell`), as dotted initials (`Z.Q.`).
Places: before, after, in brackets, glued by `_`, a digit, `.`, `&`, `-` or nothing, across a line break, across the
quote boundary; numbers over two and three lines; a hidden character (U+200B, U+200C, U+200E, U+00AD, no-break space, a
combining mark) in the neighbour, in the shape or at the line break; then up to two later messages with the same person
and the same number in other forms, in either order; the person as a participant or not. Every fourth chat also gets
messages that belong together (`related`: a title teaches a name and a later message has a new title word or the name
alone; a title before a name after an asking word; a name between keyword and number in the quote with the rest of the
number in the text; a brand that begins with a filler word, a place name in a company name, a company name joined by a
dot). In every eighth chat without a quote the text of one message goes into the web round as the transcript of a voice
message (`transcript_at`; on the file path it stays a text). `the_generator_holds_...` in tests/only_adds.rs assert by
predicates that these shapes stand in the chats of a call.

**The comparison is its own.** `read` puts an output beside its input: a label stands for any stretch of the input, any
other character is a character of the input in order, was put in, or is gone. It uses no function of the engine
(`plain::subs`, the leak check, a pattern of a rule). With the rule off the output is read as generously as it allows;
with the rule on so that as few characters as possible count as opened: a finding is readable in every cheapest reading.
`the_reading_sees_what_a_rule_opens` and `the_reading_accepts_what_only_adds` hold the cases of the reviews;
`a_rule_that_takes_a_mask_away_fails_the_comparison` runs three test-only "rules" through the engine path and requires
that each is reported; `a_leak_only_in_the_web_round_is_reported_with_the_filters_active` does it for a rule that leaks
in the web round alone, with every named filter active. A label stands where something stood: a label that stands for
nothing costs a step, so a readable stretch keeps its place between the labels (`[x] 22 33 [y]` is not the `22 33` that
stood before everything). What counts as a label: see "What a label is" above.

**What it cannot see** (a reviewer still reviews; this test only takes the known class off the reviewer):
- anything outside the generator: other languages, real-life sentence shapes, attachments other than one voice message
  with a transcript, system lines, edited or deleted messages, more than one shape of the rule in a text, chats longer
  than seven messages, the chat title, names with an apostrophe inside, phone groupings that are not in `PHONES`, a phone
  grouping with a separator that had no turn (see the generator);
- what "off against on" cannot show by design: text that is readable on both sides, a label that is lost without
  anything becoming readable, an entry compared with another kind of entry (the "off" side runs without an entry), a
  rule that shares its hook with another rule (it is measured together with it);
- over-masking and wrong labels: it only asks whether something became readable;
- a rule without a way to switch it off (no hook on main: nothing to compare with);
- the same letters or digits readable elsewhere in the message: of several cheapest readings the most lenient one counts.
  A piece of ANY length that also stood readable elsewhere is missed when the true reading needs as many steps as the
  reading that takes the piece for the other one: when the rule also rewrites what stands around it (another separator,
  a line break put in). A label between the two places settles it (see above), text of the rule does not;
- a name of no list in the rule's own shapes in a round sent only with the rule, when the file path does not mask it
  either;
- letters behind an apostrophe directly behind a label (up to six): they are read as the suffix of the label;
- `Kişi 12` against `Kişi 1` and a typed `2`: a label number of one or two digits is taken as it stands;
- the sender labels, the people list, the statistics and the review words of a chat with a shape (only control chats
  are compared as whole replies);
- a round that both sides refuse, and what a refused round would have shown: up to a tenth of the chats of a path may
  pass like this before `verdict` fails (`least_pairs`); the summary line prints the share;
- the `sent` path on generated chats: on main NO generated round goes out only with a rule (`0 rounds sent only with the
  rule` in every call), so `shown_all`, `sent_against_the_file_path` and the filter of #63 are exercised by the
  hand-built tests only (tests/only_adds.rs, tests/only_adds_sent.rs);
- the filter of #63 on generated chats: its asserted list is empty on main (no generated chat hits it); its shape is
  tested by hand-built cases, and the first generated hit fails as NEW;
- most pairs of a phone grouping and a separator: every grouping and every separator has a turn beside a shape, not
  every pair (see the generator);
- a tie when a rule also rewrites separators: the reading takes the cheapest way, and where the rule puts in or changes
  a separator beside the piece it shows (a blank for a no-break space, a line break), a reading that takes the piece
  for the same characters standing readable elsewhere can cost the same, and then nothing is reported;
- which of two labels that stand next to each other stood for a character (`[telefon] [no]`): the filters therefore ask
  the stretch of labels as a whole (`Opened::off_cleared`), and a finding beside the mask of another rule is never left
  out by a filter. The one exception is the e-mail label in the filter of #68, whose issue is that label;
- a text in square brackets whose letters the engine CHANGED: it is no text of the message any more, so the call fails
  with `unknown label` instead of comparing it (a false red, never a silent pass);
- an unknown text in square brackets that is not made of letters, blanks and hyphens only, or is longer than 24
  characters: the check for `unknown label` does not see it, so an undeclared label like `[t.c.]` passes;
- speed, the module (this is a native test), the browser, the Python hosts.

**Known findings on main** (left out by a named filter in the call, each with its issue; remove the filter with the
fix). Each filter is one marked block in tests/common/only_adds.rs: it matches the SHAPE of its issue (which
characters opened, what stood over them with the rule off, what the rule took), and the SET of findings it leaves out
is asserted per call, finding by finding (`EXCLUDED_<issue>`: the list of `Finding::mark`, that is pack selection,
path, place of the chat in the generated list, message, kind and what opened). `compare_sets` compares: a finding that
is not in the list fails (NEW: a new finding hides behind the filter), an asserted one that is not found fails too
(MISSING: the issue may be fixed, or the generator changed), so one gained and one lost do not cancel; the failure
prints every finding the filter left out, marked new / asserted / missing, the full text of each new one and the list
as it stands. The lists hold the place of a chat, so a change of the generator (a new neighbour, another seed) moves
them: run once, look at every NEW line, pin the printed list. Pinned on main b435afe and unchanged on main 34a4532, where
#65 is fixed and has no filter (the call for the typed surnames has no filter and no finding). Two filters are left:
- #68, found on the merged main (web round: digits beside an e-mail label that took a part of their run
  stay readable, the e-mail label is not in `DIGIT_RUN_MASKS`; `digits_of_a_run_beside_an_email_label`): 6 findings in
  the call for the plain forms (2 chats x 3);
- #63 (a participant's name part in ASCII letters glued by `_` or a digit goes out readable in any chat;
  `bare_surname_glued_by_underscore`): 0 in the call for the plain forms.
tests/only_adds.rs holds for each filter the shape of its issue and look-alikes that must be reported with every
filter active (`a_filter_leaves_out_the_shape_of_its_issue_and_nothing_else`, `the_filter_of_..._reports_what_only_looks_like_its_issue`).
A filter leaves out findings, not chats: every other finding of the same chat still counts.
One filter is wider than the shape of its issue. The filter of #68 also takes a case of the fixed part of #62 (another
label took a part of the run) when an e-mail label stands for a digit of the same run. Anything extra it matches is not
in the asserted list and fails as NEW, so a green result stays honest.
The call for the tracking removal has no filter and no finding since the fix of #64 and #67 (the web round reads the
text before the removal too, "Tracking parameters of links"): the filters of #64 (4 findings) and of #67 (21) went with
their self-tests, and so did the 3 findings of #68 in that call, whose run a removal had cut. Its hand-built shapes are
look-alikes in `a_filter_leaves_out_the_shape_of_its_issue_and_nothing_else` now: they must be reported.

## Surnames as they are typed (issue #58)
`Anonymizer::typed_surnames` is the last step of `text_as`, on the masked text: a surname directly after a person label goes
with the label, a family form (`-oğulları`) gets a label (`ctx_label`: named for this place, nothing is learned). It is not a
rule of `scan` on purpose. There a finding goes through `learn` and `merge`, so it changes what the first scan knows about
other words, and a label that covers the head of something else opens its tail; here words are only taken out of the text
that the engine shows without the rule. `Active::typed_surname` decides by the pack fields `surname_typed`, `surname_family`,
`surname_everyday` and the surname list of the packs with `lower_case_context` (`Lists::f_low`); `suffix::is_suffix` tells a
suffix from other letters, which go with the name. Three guards keep "only taken out" true (review round 1):
- The whole word goes, as the leak check of the tab round clears one: `plain::word` is the ONE definition of a word character
  (tab.rs uses it too), `plain::word_around` adds what the plain forms glue to it (look-alike letters). Text glued to the
  surname by `_`, marks or hidden characters would otherwise stay, readable, where the leak check cleared it before
  (it no longer finds the name). A word that starts before the surname is not touched.
- A word that holds a decimal digit, as written or in a plain form, is not touched (issue #65; the closure `whole`): the
  surname stays as without the rule. Review round 1 let the digits go with the word, because a label that ends before
  them reads as another person (`Kişi 3` + `34`); but glued digits can be the head of a digit run of the leak check
  (`zorvanoğulları12 34567`, the rest also on the next line or under a quote: `DIGIT_RUN` crosses both), and with the head
  in the label the rest was too short to be a run and stayed readable. A person label is no label of `digit_labels`, and
  must not become one: `beside` would then clear digits beside every person label (the over-masking that the review of
  #62 took out). So the rule gives way and the check is unchanged. The rule reads the masked text: digits that the
  engine masked itself (a phone glued to the form behind a hidden character -> `demiroğullarından[telefon]`) are a label
  of `digit_labels` by then, no digit of the word, and the form is taken as before. tests/surname_only_adds.rs has the class, the miss
  (output equal to the rule off) and generated chats with glued digits and runs behind them.
- A line with a link (`Active::link_lines`, the reading of `tracking`, as written and in plain form) is not touched at all,
  not only the link: the masked text does not tell where a link was (`https://<name>/s?igsh=abc-<name> <surname>`), a mask
  that grows over the end of a tracking value keeps the parameter, and a label with its blank inside a link ends the link
  for the second run of the removal.
- The pieces of a word that `glued` masks on their own are not looked at: they have no line.
- In a text with a label that somebody typed (`Kişi 3 demiroğlu`) no word goes with a label: there the word would go
  without a replacement, and `plain::unite` glued two labels when another reader masked a part of that place.
- A text with a combining mark is not touched (review round 2), by the engine's pass and by the readers (`piece`): the word
  that goes takes its mark along, and the leak check of the tab round reads names by their bare letters (`Form::Bare`)
  only in a text with a mark, so with the last mark gone it no longer saw `solen_a` beside a participant `Şölen`. The
  marks of the output are therefore those of the output without the rule. Miss: a surname with an accent of its own or in
  decomposed letters stays, as without the rule. Not changed: the check itself. It decides on the masked text whether it
  reads bare letters, so a mask of the engine that takes the last mark switches that reading off as before (open, also
  without this rule: with the participants `Naime Yılmaz` and `Veli Şölen`, `dün yılmaz` + U+0301 + ` geldi, solen_a burada`
  goes out as `dün Kişi 2 geldi, solen_a burada`); deciding on the raw rows, or always, would change such rounds, which
  have no surname form of this rule.
- The number of a label and the number behind it (review round 2; `tab.rs` `unnumbered`): `Kişi 3 12345678 [telefon]`
  read as the run `312345678`, which is no part of the raw run (the phone mask took its rest) and does not hold it, so
  eight raw digits stayed readable. That is not the rule's doing alone (`Selin 12345678 0532 000 00 00` gave the same
  without it), but the rule puts a label number before digits where a word stood (`Ayşe demiroğlu 12345678 …`, also at
  the end of the line above the number, which the rule cannot see: a line is a text of its own). So the check reads
  digit runs a second time with the numbers of the person labels cut out, and the time of a message as well (the line
  above its text in what the check reads: `10:02` above `123 45 67 [telefon]` was the run `021234567`; the generated
  rounds of the test found it in a round that goes out only with the rule). The count takes the second reading where the
  first one shows no number, the clearing step clears the runs of both. Nothing is taken from the first reading, so a
  typed `Kişi 5550147000` is found as before, and a text in which the first reading finds a number has the count it had.
The corpus is older than the rule and replays with `typed_surnames_off_for_test`; `tests/parity.rs` replays it with the rule
on as well, allows only such words to be gone and prints them. tests/surname_only_adds.rs compares generated chats on / off,
through `mask_chat` and through `tab_round`; for web rounds also: the whole reply is equal without a surname form, and a
round that goes out only with the rule is read by a check of the test's own (`readable`: names, addresses, digits).

## A participant's name glued to `_` or digits (issue #66)
The name pattern ends at `(?!\w)`, and `_`, a digit and a letter are `\w`: `demiroglu_a`, `demiroğlu34`, `a_demiroglu`,
`34demiroğlu` beside a participant `Demiroğlu` were no match, and with the English pack alone the engine does not know the
spelling without the Turkish letters at all. In a web round the leak check clears the word in the name's own spelling; the
file path has no check. The rule is no second matcher beside the pattern: it is one more find of the LAST step of `text_as`,
`Anonymizer::typed_surnames` (#58), for the reasons that made #58 a last step (a find of `scan` is learned and merged, and
a label that takes the head of something else opens its tail). It uses that step's closure `whole` with all its guards
(the whole word of `plain::word_around`, a line with a link, a piece of `glued`, a text with a combining mark).
- Two paths, one rule, one question (review round 1, class 12 of the reviews). On the file path this is the last thing
  that happens to the text: the whole word goes, so words are only taken out of what the engine shows without the rule,
  and the rule gives way nowhere. In a web round the leak check reads the text AFTER the engine, and it clears a find as
  a whole. A find can be longer than the word: a full name or a chat title is searched as ONE phrase (`tab::leak_input`),
  with parts of one or two letters or of digits that are never searched alone (`_Ayşe Er_`, `34şölen öz`, `m
  demiroğlu34`, `a_demiroğlu 34`, title `Demiroğlu Su`); a handle of a raw row is a search term with its `@`, and the
  word on both sides of the `@` goes (`zelvo@demiroglu_a`, `5551234@demiroglu_a`); an e-mail address; a digit run. A
  person label over one word of such a find breaks it, and the rest stays readable in the round (the REJECT of round 1:
  `Kişi 2 Er_`, `m Kişi 2`, `zelvo@Kişi 2`). So the engine does not guess shapes: `tab::round` hands its check to the
  engine for the time of `mask_chat_with` (`tab::Checked`, a thread-local that is empty outside a round), and the rule
  asks `tab::finds_of_round` for the finds of that check in the text, which are THE finds of the clearing step
  (`leak_spans`: no copy of the search). It gives way when a find reaches over an end of the word (`inside`: one pass
  over the finds, then two look-ups per word). A find inside the word is no reason: the whole word goes either way, so a
  participant's name typed without its marks (`demiroglu_a`, no find of the check on main) still gets its label in a
  round. `finds_of_round` differs from the step in one thing that only adds finds: the bare names (`LeakInput::bare`)
  are searched in every reading, because the check reads them when a word of the MESSAGE holds a mark and the engine
  sees one text at a time. Cost in a round: where the check has a longer find by the bare spelling but does not read it
  (no mark in the message), the word stays readable as on main (`m demiroglu34` beside `M Demiroğlu`).
- A word that reads differently in a plain form (`Demiroglu_velmor<U+200B>34567`, a look-alike letter) is left alone too
  in a round (fix round 2). The reader of that form has the rule as well and masks the word after its other rules, as on
  main. With a label here both masks stood over one place, `plain::unite` kept `Kişi ?` (it names no fewer people), and a
  digit beside the word, which the check clears beside the mask of the other rule (`[no] [parola]`), was readable. On the
  file path nothing clears that digit with or without the rule, so the label stays there.
- What a find is (`Anonymizer::glued_name`): a word (`plain::word`) that holds `_` or a decimal digit, in which a run of
  letters IS a name part and has `_`, a digit or the end of the word on each side. Name parts (`name_parts`, made once in
  `as_is`): the runs of three letters or more (`GLUED_MIN`) of every name known from the start (`labels`: senders, people
  of system lines, extra names, the other side of a chat of two), compared as the leak check compares a name (`tab::norm`,
  the one definition, now `pub(crate)`), in their own spelling and without their marks (`plain::bare_name`). So the rule
  needs no pack and runs with every pack selection. The label is the person's; a part that two people share has the label
  of a shared name (`Kişi ?`), as `by_key` gives it for a name alone. Nothing is learned, no label is made.
- The mask of another rule is glue too (fix round 2). The step reads the MASKED text of the pass, so what it sees
  depends on the rules before it: `07700 900 123Kowalczyk` is a name glued to digits while the digits stand, and
  `[telefon]Kowalczyk` once a phone rule took them. The shared comparison found this in the call of issue #6
  (`phone_rest_6`: masked with that rule off, readable with it on; main shows the name in both). So a mask of the engine
  directly before or behind the word (`label_shapes().marks`, the one list of label shapes that `plain::tokens`,
  `drop_tracking` and `count_label` read; no second label parser) counts as glue in `glued_name` (`label`), and the
  letters decide as before (the whole run between the mask, `_`, digits and the ends of the word IS a name part:
  `[telefon]sensin` is none). A hidden character inside the word or between mask and word is the readers' case, as for
  the digits (#37: the plain form has `[telefon]Kowalczyk`). What stands there is a mask that `text_as` wrote (the
  location label, the suffix fit and the tracking removal come after this step) or one that somebody typed; the rule
  does not ask which, a name beside either is masked. In a web round nothing else changes:
  a word that only a mask glues has no digit of its own (`runs_on` is false), and the give-way to a longer find of the
  check holds
  (`07700 900 123ayşe er` beside `Ayşe Er` is left to the check). `Kişi 2[telefon]` is no digit run for the check: the
  number of a person label that the engine wrote is no digit beside a label (`LeakRx::beside`, `engine_number`).
  `tests/parity.rs` (`glued_gone`) allows a word directly beside a mask to become a person label, like one with `_` or
  a digit.
- Equality with the whole run of letters, not a search inside it, keeps `insan_1`, `uygulama_a`, `customer_1` (a short name
  inside another word) and `demiroglunun_a`, `xdemiroglu_a` (a miss: suffix or letters glued). A name alone is never a
  find here, so a short name typed without its marks stays the everyday word it is (`sen`, `cam`, `gul`). The web rule of
  #63 (not on main) reads a short bare name the same way (glued to `_` or a digit, no letter beside it) and a long one
  anywhere in a word. On the file path this rule only takes words out. In a web round that was NOT enough to say that
  it only adds masks (review round 1): a label changes what the check finds beside the word; see "Two paths" above.
- Digits (issue #65 must stay closed). The surname rule leaves every word with a digit alone; here the digits are the
  find. A person label over `demiroglu12` in `demiroglu12 34567` takes the head of a run that the leak check of a web
  round clears as a whole, and the rest is too short to be a run. A person label must not be a label of `digit_labels`
  (the over-masking the review of #62 took out), and a new label that is one would be a new word in the texts that can
  hold a name of the round (`[name]` beside a participant `Nam`: the refusals of the reviews of #63). So IN A WEB ROUND
  the rule gives way there and the check is unchanged: `runs_on` asks whether the last (first) digit of the word is
  followed (preceded) by another digit across what a run crosses (blanks, line breaks, `().-/`; hidden characters and
  marks count as nothing), in the text as written and in each plain form, or whether the text ends (begins) there and the
  text below (above) begins (ends) with a digit (`Anonymizer::beside`, the reading of #59: in a web round a quote and a
  text are texts of their own). Then the word stays as without the rule and the round clears it with the run as before.
  `runs_on` is wider than a run of the check (`DIGIT_RUN` needs eight characters, a find seven digits): ANY digit that
  runs on counts, so `demiroglu34 5 kişi` gives way in a round. It is not tightened to the check's definition, because
  the run can go on in another text of the message, behind the time line and behind a label of the finished round
  (`LeakRx::beside`, `unnumbered`), none of which the engine sees; the cost is a word that the check does not know
  (typed without its marks, or of a person who sent nothing) staying readable in a round as on main. ON THE FILE PATH
  the question is not asked (review round 1, remark): no check reads a run there, `demiroğlu34 5 kişi` is `Kişi 2 5
  kişi` and `demiroglu12 34567` is `Kişi 2 34567` (on main both were readable in full). Everywhere the label covers the
  whole word with its digits, so no digit stands directly behind a label number.
- `Selin yılmaz34` (the comment of the issue): the surname step still stops at the digit; the word is then a find of
  this rule when `Yılmaz` is a name part of the chat (`Kişi 3 Kişi 3 geldi`). A listed surname of nobody in the chat with
  a glued digit stays as #65 left it.
- Cost: an everyday word that is a name part of somebody in the chat is masked when `_` or a digit is glued to it
  (`deniz_1`, `gul34`); a file name typed in a text loses that word (`demiroglu_34.pdf` -> `Kişi 2.pdf`). Not tested: the
  name of an attachment with such a word (`media_name` asks whether the masking changes the name).
- Not done: `demiroglu` alone with the English pack only (readable, as the table of the issue says; no glue, so no find
  of this rule), a name part with a hidden character inside (the readers of #37 find it in the plain form), a word with a
  combining mark, a link line.
Test hook `patterns::glued_names_off_for_test` (off = the engine as it was). The corpus is older than the rule and replays
with the hook; `tests/parity.rs` replays it with the rule on as well (`the_glued_name_rule_only_masks_words_with_a_name`),
allows only whole words with `_` or a digit to become a person label and prints them. tests/glued_name.rs holds the rows
of the issue, the guards, the web round with digits that run on (same line, next line, quote, hidden character), the
same rows masked on the file path, and the phrases of review round 1 (`PHRASES`: in a round the reply is the reply without
the rule, byte for byte; on the file path the word is masked), and the rows of fix round 2 (`BESIDE_A_LABEL`: the name
beside the mask of a phone, on both paths; the guard `letters_beside_a_mask_that_are_no_name_part_stay`);
tests/only_adds.rs has the call `glued_names_66` (no filter; its seeds hold the name glued to a phone number). The generator had no name part under three letters, no title of the rule's own and no head before an `@`, so
the call could not see class 12: `Seeds::cast` gives a call further participants (`Ayşe Er`, `Şölen Öz`, `M Demiroğlu`,
`Demiroğlu 34`, `Su Quell`, `Zorvan K 7`) and chat titles (`Demiroğlu Su`, `Quell 7`, `Er Zorvan 34 A`) by a dice of
its own, so the chats of every other call are what they were (no asserted list of a filter changed); the other calls
still run without such a cast.
- A round with a mark on a letter (review round 2; `tamám` with the accent as a character of its own). The count reads the
  WHOLE round by bare letters there, and the leave-out step (issue #35) hides every message with a participant's name
  typed without its marks, and the message with the mark. A label over the glued name alone took that find away: beside
  `Şölen Öz`, `solen_1 ve öz geldi` was shown as `Kişi 2 ve öz geldi` where main shows `[gizlendi]`. So the rule is off in
  a round of which a raw text has a `Form::Bare` reading (`tab::round_reads_bare`), and its reply is the reply without
  the rule. Cost: a glued name that the check does not know stays readable there as on main.
  tests/glued_name.rs `a_round_with_a_mark_on_a_letter_is_the_round_without_the_rule`; mark shapes in `glued_names_66`.

## `// py set order` spots (Python iterates a set; here: code point order, then stable by length)
- `patterns.rs` `sorted_len_desc`: `_alt`, sector keys, `_WEB_KEYS` (also the replace order in `_web_distinct`).
- `anonymizer.rs`: `sfx_names`, `names` / `cats` / `caps` in `_compile` (order of trie siblings of equal depth and of
  equal-length alternatives), `sorted(self._secrets, key=len)` in `text`.

## Not done / next
- `mask_chat` is what both paths mask a chat with: `tab_round` in the tab and `wa2md.render` in Python (on the
  host's `Anonymizer` handle, request field `id`). Covered by tests/tab_parity.rs, tests/api.rs and the Python suite
  (every fixture through `write_chat`).
- The C ABI under a wasm runtime: tests/wasm_smoke.py (wasmtime, on the committed module), see "Tab round"; the
  Python suite runs on it as well.
- `mask_chat` takes the export's file names from the host (`f`: per message the real name of each file part, or
  null); without `f` every attachment goes through `media_name(basename)`. It returns the kind of each (`fk`).
- Speed (issue #8): `render()` makes two requests per chat (`render_parts`, `mask_chat`) instead of one per part; the
  test suite takes 22 s (before: 40 s; former Python engine: 87 s). Where the time of a long chat went, measured per
  pattern: the combined pattern of all names, phones and links entered each alternative at each character. With the
  prefilters `mask_chat` on 50,000 invented lines takes 192 million steps instead of 531 (Turkish) and 345 instead of
  1,036 (English); tests/api.rs `ordinary_text_stays_cheap` holds the steps per byte.
- `resolve_when` differs from the port below the last dated row (issue #55): the clock is compared with the row above, and one that went back means today; `unsure_days` names the messages whose day is not proved.
- Two short date functions exist on both sides: `wa2md.detect_mdy` / `to_datetime` read the dates of a phone export
  (`parse`), `web.rs` has the same rules for the rows of the tab. The phone export is parsed in Python and never
  reaches `web.rs`; not unified in this fix.
- Since #25 `wa2md.detect_mdy` counts both sides and then uses the time order; `web.rs` `detect_mdy` keeps "first number above 12 wins" (tab stamps have no pasted lines), and the year-first and `-` dates are phone-export only.

## Tab round (issue #26, step R5a)

What runs in the page so that Python never needs the raw rows. New files only; `api.rs` got two dispatch arms,
`with_engine` and the `raw` parameter of `mask_chat_with` (test hook, not reachable from an op).

| Python | Rust |
|---|---|
| `wa_web.py` `parse_pre_plain`, `fold`, `parse_divider`, `meta_time`, `resolve_when`, `build_messages`, `short_id`, `doc_name`, `_media_parts`, `filter_messages`; `wa2md.detect_mdy`, `to_datetime`, `output_labels` | `web.rs` (`Web` = the patterns of the active pack set, `WebLabels`, `Date` / `Dt`); op `web` |
| the reader round (`tools/reader_ref.py`): `msg_hash`, boundary cut, the `import --from --max-messages` selection, header count, `leak_input` / `leak_count` | `tab.rs`; op `tab_round` |
| `render()` | no Rust counterpart: the one writer is `wa2md_masked.py` (package root); the core returns parts |
| categories Mn / Nd of `unicodedata` | `web_tables.rs` (generated: `tools/gen_web_tables.py`, `--check`) |

### `tab_round`
Request `{op, rows, chat, sid?, today, lang, packs: [codes]|null, boundary: {last5: [sha256 | {iso, sha256, rid, above}], last_iso}, opts: {media}}`
(more options: "Page wiring" below).
Reply: `state` = `none` (no new message: `n_new`, `boundary_kind`, `collected`, `last_iso` of the last collected
message) | `new` | `leak` | `mismatch`; then also `first_iso`, `last_iso` (of the new messages), `last5: [{iso, sha256, rid}]`
(of all collected messages; `rid`, `above`: "Known and late messages" below), `n_real`, `review_count`, `stats`, and `leak` (not for `mismatch`). Only `new` carries
`chat: {code, people, msgs: [{dt, s, own, mk, parts}]}`. An `opts.md` in a request is ignored (the core wrote its
own Markdown until review round 1; the recorded requests still carry the option).
- `mismatch` with `reason` `count`: the masked chat has `n_real` messages with a sender, not `n_new` (the reader's count
  check, which comes before its leak check and ends the round with its error 6).
- `mismatch` with another `reason` (issue #36; then `gaps`, `order_back`, no `n_real`): the rows may miss messages, checked
  before anything else, also when nothing looks new. `gap`: the request's `gaps` > 0 (the collector could not see two
  runs of rows side by side; also when the chat went away before the start was reached, wa_collect.js, issue #46). `order`: a message stands 60 minutes or more before a newer one above it. Smaller steps
  back are messages that arrived late: they are put in time order (stable), those after a known boundary message stay
  new. `order_back` = number of steps back. Messages without a stamp of their own (their
  date is borrowed) do not count in the check. Sorting, the time boundary and `until_iso` use one time per message
  (`order_times`): the minute of its stamp; without one, its borrowed time held between the messages above and below it.
  `undated`: no row has a date (only photos, no day heading on the page), so not one message can be placed. Rows that
  give no message anyway (a system notice, nothing at all) are still `none`.
  `shrunk` is set by the collector (`complete` in wa_collect.js): a later pass has a smaller `n_dated` (new messages with
  a stamp of their own; in the reply only when the request has `gaps`).
- Known and late messages. `sha256` of a `last5` entry changes when the message is edited; `rid` does not: the first 16 hex
  digits of a SHA-256 over a fixed prefix and the row id. The first entry also has `above`: the `rid` of up to ten messages
  above the five, the oldest first. The round starts after the last known message that is unchanged, so an edit of the newest one still comes again;
  without a stamp the row hash alone decides (its date is borrowed and can move). When all five are edited it starts after
  the last of them, when all are gone after the last one of `above`. An unknown message above that point is late, so it is
  new, when it stands below the oldest one of `above` and `last5` that is still there. When all of `above` (or there was
  none) and the oldest of the five are gone, everything below the last message older than the gone entries is new:
  messages of the same minute can come again, rather twice than never. When all are gone (`boundary_kind` `time` although
  a `last5` was given) everything not older than the five is new; a photo without a stamp counts by its borrowed and by its
  held time. Not seen: a late message above the oldest known one that is still there and, when all known ones are gone, a
  late one with an older time than the five or a photo whose day no heading shows.
  A boundary without `rid` (kept by an older version) works as before: an unknown message between the known ones is new,
  unless an entry of the same minute (`iso`) is missing (that one was edited); without `iso` every unknown one is new.
  tests/tab_property.rs follows random chats over several rounds and checks that nothing is lost or repeated.
- The start day given to `filter_messages` is the earliest day of the new messages: a photo after midnight can stand above
  a late text of the day before.
- The leak count runs over the strings of exactly the returned payload (`leak_text`, see "Leak check"), with the
  tokens of ALL raw rows.
- `own` = the row's `out` flag (the collector's `isOut`: tail-out icon, else tail-in, else a tick in the footer, else
  bubble right of the scroller's middle). `mk` = media kinds of the row (`image gif video audio document`, anything
  else `other`).
- Errors are fixed texts; no row content goes into an error.
- Attachments (issue #34): with `opts.attachments` every message has `mx` (extension per media item, from a fixed list:
  `extension`) and `mr` (reason a missing item was not saved, one of `SKIP_REASONS`, else `failed`; null when saved).
  `transcripts {k: {item number: text}}` adds text taken from an attachment: masked as further text lines of its message,
  returned as one part `["transcript", text, item number]`. Its numbers and addresses are inputs of the leak check too.
  With attachments `k` (`join_key`) ends in a hash of the row id, so a transcript finds its message when positions
  change; a `k` or item number that is not in the round is an error, also when nothing is new. Invisible characters are
  taken out of a transcript as out of every message text.

### Leak check
The reader counted raw names, e-mails, handles and digit runs in the Markdown FILE. The core has no Markdown any more
(one writer, in Python), so the round counts in `leak_text`: one string per line, in the order of the file: the
writer's header labels, the chat code, the people, and per message its day, sender label, time, parts (the
placeholder label where media is left out) and media keys. A line with U+0000 separates strings between which the
file has text that a digit run cannot cross (heading marks, `**`, `_`, the dash of a system line); strings between
which the file has only white space (time and first part, part and part) follow each other directly, so a number
split over two parts is one run in both.
- Result on the records: the count equals the reader's count over the file for all 115 rounds (15 of them leaks, 4 and
  2 hits of them only because the chat is named like a word of the placeholder label). `record_tab.py` computes the
  reference count over the written file with the Python check, so the equality is checked again whenever it runs.
- Where the two can differ (none of the records does). Stricter here: the lines of a quote follow each other without
  the `> ` mark, so a number split over two quote lines is one run. Not seen here although a check over the file
  would count it: a match made partly of the writer's own marks, which the payload does not contain: a raw name that
  equals text across a mark (for example a label, `, ` and the next label of the people line), and an e-mail shape
  completed by the `_` around a note or a system line (text ending in `x@y.`). Such a match contains no raw text
  beyond what the payload already shows next to the mark; where the choice was free the stricter reading was taken
  (labels and days are in the text, the placeholder stands at every left-out media item).

### Masking what the check counted (issue #35; deliberate difference from the reader)
The check above is unchanged and decides alone. When it counts something, `clear_leaks` first masks in the messages
exactly what it counts: e-mails, digit runs (also inside links and over several lines), and the whole word around a name, a handle or a word
of the chat title (labels `cleared_*` of the pack). A message that still has a hit of its own (a title word that is also in the label) keeps its place and media, its text becomes `cleared_message`. Then
the same check runs again over the whole payload without the output's own fixed strings (`payload_text`: header labels,
placeholder, day lines, the code `Sohbet-<n>`), which show nothing of the chat but made a participant "Ali" or a file name
with a date refuse every round; any hit left (for example a title word that is part of the sender
labels) is `leak` as before. The reply of such a round has `cleared` (replacements) and `hidden` (messages left out); a
round without a hit has neither field and is unchanged. `tab::round_uncleared_for_test` is the check alone: the recorded
rounds are compared with it, and the full round may differ from it only where the check counted something.

### Leaving more messages out instead of refusing the round (issue #35, the follow-up)
A refused round is read again by the reader and refused again: a chat could stand still. When the last count is not 0
after `clear_leaks`, `round` now calls `leave_out_more` (tab.rs) before it answers `leak`: more messages are left out
until the SAME count is 0, and only then the round goes out; when that cannot be, the reply is the one of before.
Nothing new is in the reply and the host does nothing new: a message left out here is written by `left_out`, the one
function that also writes the left-out message of `clear_leaks` (text, quote, caption, notes and transcript parts go,
media placeholders stay, the marker `cleared_message` is the last part), it is counted in `hidden`, and `cleared` no
longer counts its replacements.

**Why such a round exists** (the only way known, and what every refused round of the generated runs below is). The
count reads the payload as written and in its plain forms, and `Form::Bare` exists only for a payload that holds a mark
written as a character of its own in a word with letters (`plain::plain`, `spelled_out`); in that reading the names
count by their bare letters too (`LeakInput::bare`: `Ozvex` for `Özvex`), and EVERY word with a mark of its own is read
without its marks, also one whose mark stands on a digit (a keycap glued to a word: `1️⃣Özvex` is `1Ozvex`).
`clear_leaks` reads ONE message at a time (`hits`), so a mark in one message and such a word in another are a find of
the whole round that no message has alone. The same holds for the two other payloads of a round with a removal of
tracking parameters (#64): the mark can stand only in the text before the removal, or only in what main's round shows.

**The count that decides** (`leave_out_more`, its closure `count`) is the one `round` takes: the count of this round's
payload and, in a round with a removal, of the payloads of main's round and of the round without the removal
(`Stepped::others`: the messages of those rounds that are not this round's, kept by `clear_leaks`), each with the same
messages left out; a message that is left out has the one left-out form in all three. A message that this round leaves
out already while one of the other two rounds shows it can be "left out" in that payload too (that round would leave it
out with this step; what goes out does not change by it).

**The reading of the step is fixed** (`leak_count_read` with `among_marks`; review round 1, finding 1). Whether a
payload has the `Bare` reading is decided from its WHOLE text, so it flips when the message with the mark is left out.
Until review round 1 the step rebuilt that reading from what was left (`count_as_refused`: the `Composed` form with the
bare names), which is the `Bare` reading only when no mark is left at all: with the message of the accent left out,
`1️⃣Özvex toplantisi` in the chat `Ozvex Grubu` (and `Özvex1` + U+0301, and `1️⃣Cèlik` for a sender `Deniz Celik`)
was no longer read by its bare letters and went out, although that word had refused the round. Now:
- `leak_count_read(rx, text, input, among_marks)` is THE count of a text in its readings. `leak_count_with`, the count
  of every round, is `leak_count_read(.., false)`, unchanged. The step calls it with `true`: the `Bare` reading is
  always taken, with `plain::bare_among_marks`, which is `plain::plain` itself (one function, `plain::read`) with its
  two conditions on the whole text switched off (plain.rs:151 and :247).
- `bare_among_marks(t)` is the `Bare` form that `t` has inside any text with a mark on a letter in another line
  (tests/tab_leave_out.rs `the_reading_of_the_step_is_the_bare_form_of_a_text_among_marks`). So the step finds in the
  text that is sent whatever the count of a round with such a mark finds in it, and its count is never lower than
  `leak_count_with` of the same text.
- The reading is a constant argument. It is not computed from the refused round and not from what is left of it, so
  there is nothing that leaving a message out could change. This is stricter than "the reading of the refused round":
  a refused round WITHOUT a mark on a letter is read so in the step as well. Chosen over a value computed once from
  the refused round because the oracle of the review (below) adds a mark to every round: with a value from the round,
  a word like `Ozvex` (chat `Özvex Grubu`) would go out of a rescued round without a mark, where main refuses the
  same rows as soon as one message with a mark is among them. A round goes out only if the count is 0 in every
  reading that the count of the refused round used, and in the `Bare` reading in any case, over the reply as sent.
What follows from it:
- a message that holds a find has a find of its OWN in this reading (`leave_out_more`, `own`: the count of the payload
  of that one message, the question `clear_leaks` asks with `hits`); the message with the mark is not found in its
  place;
- a find stands in ONE message for this count: `payload_text` puts a cut (U+0000) between two messages, which no digit
  run and no token crosses, so two neighbouring messages never make one find and a neighbour is not left out for
  being a neighbour;
- where the find is no message's, nothing helps and the round is refused as before: a sender label, the people line,
  a media key, and the marker itself. The marker is a find when the chat title or a sender has a word that reads
  `gizlendi` / `hidden`: as it is written (`Gizlendi Başlık`: refused on main whenever a message is left out), or by
  its bare letters (`Gîzlendi Başlık`, `Hîdden Title`) in a round that the step reads. In the second case the
  unchanged count alone would pass the round with the message of the mark left out; the reading of the step refuses
  it (tests/tab_leave_out.rs `a_round_whose_marker_is_a_find_is_refused_as_before`).

**Everything else the count decides from the whole round** (looked at for the same flaw: can it get less strict when
messages are left out?):
- The `Composed` reading (plain.rs:147 `read`): it is None only when it is the text itself, which is counted anyway
  with the same names. A word is read by its own characters; the neighbours that the reading looks at (a hidden
  character between two characters, plain.rs:184; a keycap that stands alone, plain.rs:165) end at a line break, and
  the cut line stands between two messages. Cannot flip.
- The second reading of the digit runs (`unnumbered`, tab.rs:448): it is counted only where the first reading of the
  whole payload shows no number. The count is 0 only when BOTH show nothing, so leaving a message out can only switch
  the second reading on. Cannot flip towards less.
- The label numbers that are no digits of the chat (`label_number`, `engine_number`, tab.rs:268, :278): they read
  `LeakInput::person`, `label_count` and `typed`, which `round` sets once from the raw rows and the engine's labels
  before the first count (`labelled`, tab.rs:1694). The step gets the same `LeakInput` by reference and sets nothing.
  Pinned to the round as it came.
- Person numbers: the engine gave them before the count; a left-out message keeps its sender label (`left_out`,
  tab.rs:965), and `people` is not touched. Nothing is renumbered.
- `LeakRx::beside` and `digit_labels` (tab.rs:123): read by the clearing step only (`clear_texts`, tab.rs:577), over the
  texts of ONE message; the count does not use them and the step does not clear again. The texts of the messages
  that stay are those `clear_leaks` wrote.
- A column of amounts (`amounts`, tab.rs:206): the lines that one digit run covers; a run does not cross the cut, so
  they are lines of one message.
- The three payloads of #64 (`Stepped::others`, tab.rs:956): which messages main's round and the round without the
  removal show differently is fixed by `clear_leaks` on the refused round and not read again. The step counts each of
  the two whenever it shows a message that this round does not (more often than `clear_leaks`, which skips a round
  that would not have counted again). The first counts (`found`, the one of the round without the removal) are taken
  before the step and only `clear_leaks` reads them.

**The message with the mark goes too** (`leave_out_more`, `marked`; decided by the coordinator, when in doubt mask).
The find of the other message was a find because of that mark, so both messages of it are left out: every message
whose own text gives a payload the `Bare` form (`plain_str` of `Form::Bare` over the payload of that one message, the
question the count asks of the whole payload), as this round shows it or as one of the two other rounds of #64 does.
The cost is one more message per mark; what such a message holds beside the mark does not go out in a round that main
refused (the shared comparison, tests/only_adds.rs `leave_out_35`, found two texts there that the engine does not
mask in any round: the name of somebody who is no participant, and a phone number written with `∙` between its
groups).

**Which messages** (`to_leave_out`; it asks "is the count 0 with this set left out", and an answer is a count of the
whole round, or "no" without a count when a message of `own` would be shown):
1. all messages with text left out: not 0 means that no choice helps: nothing is tried, the reply is the refusal of
   before (same state, count, fields).
2. the messages of `own` left out: 0 means that they are the set; nothing is searched. Each of them is needed (shown,
   it is counted), so this is the smallest set. Every round known ends here.
3. otherwise `Halving::least` looks among the other messages, with `own` left out, for a smallest set that is enough
   (a find that no message has alone; no round is known that has one, the made-up counts of
   tests/tab_leave_out.rs reach it). A half that is enough alone is searched alone; when neither half is, the part of
   the second half that is needed with the whole first half out is found first, then the part of the first half
   needed with it.
4. the count with that set left out (a guard: `least` returns only sets that were counted as 0).
Then `leave_out_more` adds the messages with a mark, leaves the set out in the chat and counts the chat AS IT GOES OUT
once more, not from the answers of the search: only 0 hands the round over, anything else puts the chat back and
refuses as before.

**Invariants, and why they hold by construction.**
- Never more readable. `leave_out_more` changes nothing but `chat.msgs[i]` of the chosen messages, each by `left_out`.
  The masking ran before, so person numbers, labels, statistics, review count, `people`, `last5` and the dates are
  those of the refused round; the text of every message that is shown is what `clear_leaks` wrote for it. A test
  compares every round that goes out only now with the refused round itself, reply field by reply field and message
  by message (`tab::round_refused_for_test` returns the chat of a refused round, which otherwise never leaves `round`).
  Main showed nothing of such a round, so every shown message is new to the host: each is the message of the refused
  round, and nothing in it is a find in a reading of the count, the `Bare` reading included.
- The oracle of review round 1 (tests/tab_leave_out.rs `oracle`, `shows_no_find`), which uses nothing of the step: the
  rows of a round that went out, the left-out ones replaced by an ordinary word, plus one message with a mark, through
  the round with the step off; main must send that round. It is asked of every round of that file that goes out only
  with the step. On f737a15 it failed on the rows of the review and on the first generated round.
- Out only at 0: the last count is taken over the chat that is sent, with `leak_count_read` over the same
  `payload_text`, the other two payloads with it. `round` sets `leak` to 0 only from that result.
- No raw text of a left-out message: `left_out` drops every part that is a string. A quote of a left-out message in
  ANOTHER message is text of that other message, as for the left-out messages of `clear_leaks`: it was masked and
  cleared with that message, and when it holds the word that message holds a find and goes too.
  Errors are the fixed texts of before; a refused round has no chat.
- Bounded work: every message is counted once alone (`own`, as `clear_leaks` counts each with `hits`), and the round
  three times when `own` is enough (all left out, `own` left out, the round as it goes out). The halving of step 3
  keeps its limit: `count_limit(n)` = 16 x 2 x ceil(log2 n) questions, at most 16 x 18 + 3 = 291 counts of the round
  for 500 messages; at the limit a range not searched yet is left out as a whole. Asked sets are remembered.
  Measured through `tab_round` (tests/tab_leave_out.rs prints it; native build, CPU time of the thread, a shared
  machine): the round of the review's remark, 500 messages of 457 characters, 46 of them with the word and one with a
  mark, takes 0.77 s with the step and 0.64 s refused (3 counts of the round, 47 messages left out;
  f737a15: 289 counts, 91 messages left out, 7.87 s against 0.65 s). The test asserts less than twice the time of the
  refusal. 500 short messages with 1, 2, 10 and 499 that hold the word: 3 counts each. The module under wasmtime
  (the probe of the review, wall clock): that round 1.70 s with the step, 1.29 s refused on main (f737a15: 12.7 s
  against 1.1 s in the review); with one such message 1.64 s against 1.36 s, with all 500 1.54 s against 1.33 s, and
  a round that stays refused (a find in the sender labels) 1.64 s against 1.49 s. This is the worst case measured.
- As few as possible: exactly the messages that hold a find and the messages with a mark, however many they are (46 of
  500 and 499 of 500 in the tests). A find of the only kind known therefore costs two messages, the word's and the
  mark's.
- A round that goes out without the step is byte for byte the round of before: the step runs only when `leak > 0`
  after the unchanged code. `tab::leave_out_off_for_test` switches it off (exactly the round of before).
The step limit of the regex engine: the counts of this step book their steps on the request like every match. When a
pattern runs out of steps INSIDE this step, the step is dropped and the round is refused with the reply it had before
the step (`round` takes the flag before and after, `pyre::set_exhausted` puts back a flag of the round up to there);
the patterns of the count are `LeakRx`'s own, no engine state is touched.

**Cost, accepted.** A message with a bare name is left out as a whole although only the word is the find, and the
message with the mark with it although it is often an ordinary sentence; one mark in a round with many messages that
hold a bare name loses all of them. Because the reading of the step is fixed, a round that is refused WITHOUT a mark
on a letter also loses every message with a name by its bare letters (`Ozvex` in the chat `Özvex Grubu`; a short
name can be a common word, as `sen` for a sender `Şen`) when the step rescues it. This follows from `leak_count_read`;
no such round is known to test it through `tab_round` (every generated round that the step rescues holds U+0301 or
U+0308). The time of a refused round grows
by one count per message alone and three counts of the round; a round that goes out anyway pays nothing.
**Not changed by this:** a round that goes out WITHOUT the step is read as before, on main and here: without a mark on
a letter the count does not read the names by their bare letters at all (`Ozvex toplantisi` goes out in the chat
`Özvex Grubu`, `1️⃣Özvex toplantisi` in the chat `Ozvex Grubu`).
**Still refused every time** (the host shows the refusal again whenever it reads the round): a find in the marker word
itself or in a sender label (tests/tab_leave_out.rs: the titles `Gizlendi …`, `Gîzlendi …`, `Kişi Listesi`); by reading
also in the people line or a media key (`payload_text` holds them for every choice of messages). No choice of messages
helps there. `wa_web.py` `export` prints `web_masked_leak` with the count for that chat and writes nothing for it.
**Not done:** clearing the bare name in place instead of leaving its message out (the clearing step would have to
read each message in the readings of the whole round); it would lose no message.

Tests: tests/tab_leave_out.rs (the cases of the issue, the marker as a find, the round against the refused round, hook
off, quotes, captions, transcripts, the readings of #64, the search on made-up counts with and without `own`, the
long rounds and their time, the step limit, the rows of review round 1, the reading among marks, generated rounds with
marks on letters and on digits, the oracle); tests/only_adds.rs `leave_out_35` (the shared comparison; its rounds are
read as `sent`); tests/tracking_glued.rs `a_round_that_either_round_refuses_is_refused` compares the state with the
step off and asserts the round with it.

### A column of amounts is no number (issue #54; deliberate difference from the reader)
The digit pattern of the check crosses line breaks, so that a number split over lines is one run. Three amounts under each
other (`120`, `150`, `180`) were therefore one number of nine digits: counted, and replaced by the number label. `amounts`
(tab.rs) takes such a run out for the raw rows, the count and the clearing step alike (`LeakRx::finds`, the one reading of a
digit run). A run is a column only when every line it covers holds one number of at most four ASCII digits without a leading
zero and nothing else, and then: under ten digits in all unless pieces next to each other anywhere in the column are those of
a short number (`SPLIT_SHAPES`: 3-2-2, 3-4, 3-1-3, 3-2-4; so `150` above `1800` is masked too); with ten digits or more only
when every piece has three digits, there are at least three and none starts with 90. The
minutes of the time line above a message are no piece of the column. Everything else is one run as before: a piece with a
leading zero or a plus sign, a line with a second group or a dot, pieces of different length with ten digits or more (so four
amounts of two, three, three and three digits are still masked: they cannot be told from an identity number). Known cost,
one bare piece per line each: a number of seven to nine digits in other pieces (4-4, 3-3-3, 4-3) and a number of twelve
digits or more in threes only without a plus sign (a country code other than 90) are read as amounts. `tools/reader_ref.py` does not
know the rule; none of the recorded rounds has such a column (tab parity is unchanged), a new record with one would differ.
tests/tab_options.rs: `short_numbers_on_separate_lines_stay`, `a_number_split_over_lines_is_still_masked`.

### Plain form (issue #37; deliberate difference from the Python engine)
`plain.rs`: characters that show nothing, combining marks and NFKC look-alikes inside or next to a word are left out or
resolved for the comparison only. A chat in which a text, a sender or the title has such characters gets a second engine
(`Reader`) that is built from the whole chat in its plain form, that is the chat as a person reads it, with the language
packs that this form selects. `Anonymizer::text`
masks with the engine itself (exactly the behaviour before, it never sees a plain form) and with the readers, reads the
replaced places off each result (`plain::subs`, Myers' diff over words and labels; a replacement keeps labels and
punctuation only, never a word) and unites them in the original text. So what the engine masked before stays masked, what
it masks in the plain text is masked too, and everything else keeps its characters. The readers' person labels are
translated to those of the engine (`own_labels`). `Anonymizer::glued` joins the pieces of a run that hidden characters split
and glue at once. Two forms: `Composed` (letter + mark is the composed letter) and, only in a chat with marks, `Bare` (all
letters of a word with a mark of its own without marks). A chat without such characters has no reader and no extra cost.
The leak check takes the higher count of the forms, and `clear_leaks` masks the finds of all of them. Message hashes and
`visible` are unchanged (boundaries stay valid).
Limits: letters of another script that only look alike (Cyrillic `а`) are not resolved; ZWNJ and ZWJ between letters of a
script that spells with them (Arabic, Indic) stay; a run of more than 12 pieces is compared as a whole only (the leak
check of the tab round still sees a participant's name in it). A single keycap emoji is no plain form.
A word with a decoration mark that also composes with its letter (an acute on the `i` of `şifre`) is read as `şífre` and as
`sifre`, not as `şifre`: a keyword of the password rule is then not seen, as before. Of two masks
over one place the longer one names it, of two equally long ones the one with fewer numbered labels (`unite`). Two limits: a
reader that is made by a text that comes after the start does not know names learned from other late texts; and of two
senders who differ only in an accent, one whose own name holds a hidden character can get the label of the other. The frozen corpus replays its records with such characters without the
readers (`plain_forms_off_for_test`); tests/hidden.rs covers them and compares both.

### Shared locations (issue #56; `engine/location.rs`)
Map links and pairs of coordinates become the `location` mask. The rule only finds places: `Anonymizer::masked` reads them
off the text as written (and its plain forms) and unites them with what the other rules mask without it (`plain::unite`).
No other rule sees the label, so the rule can add a mask and never take one away; a label written into the text before the
other rules would cut a phone, an e-mail address or a link in two and leave the rest readable. A place covers the whole
digit run it takes a part of (`widened`, the run of the tab round's leak check), because that check clears a run as one
number (one pass over places, runs and masks: the round runs in the owner's tab). A mask of another rule that overlaps a
place is one with it under the location label (`location::joined`), whichever is longer.
The leak check of a tab round is not monotone by itself: a label where digits stood ends a run that the check cleared as
one number without the rule, also over the lines of a message (a line is a part of its own for the engine). So the check
itself reads a location label as digits: `LeakRx::beside` (tab.rs) takes every run of `LeakRx::finds` that holds a label,
in the text as written and in its plain forms, and `clear_texts` clears the digits of that run outside the label with the
other finds. There is no second step; a number that somebody typed behind the word of a person label (`Person 5550147`)
is cleared next to a location, the number of a label the engine gave stays (since #62, see below); the minutes of `18:30`
before a link and a column of amounts under one go too (the label does not say whether digits stood at its end). The count
(`leak_count`) is unchanged: such digits are no hit of a round, they are found by the clearing step, which runs for a
message with a location label as it does for one with a hit. tests/location.rs compares rule off and on through the phone
path and the tab round (`nothing_new_is_readable_*`: no letter or digit is readable with the rule that is masked without).
The frozen corpus has one line with coordinates; it replays with `location::off_for_test`, and `tests/parity.rs`
replays it with the rule on as well and allows the location label only. tests/location.rs holds the rule, the ordinary
lines that stay and the comparison of rule off and on.

#### The labels the leak check reads as digits (issue #62; `tab::digit_labels`)
ONE list, read by `LeakRx::beside` (and by the tracking removal, below): `digit_labels(pack)` gives the labels of the pack's `masks` that
a rule writes over digits and so over a PART of a raw digit run. A message that holds one goes through `clear_texts`
like a message with a hit, and the digits of a run of `finds` outside the label are cleared with the number label.

| mask | in the list | why |
|---|---|---|
| `location` | yes (#56) | coordinates, the number of a link |
| `phone` | yes | a number; the shapes of #6 (`phone_rest`) take the UK-shaped part of a run: `07700 900123 0532` gave `[telefon] 0532`, before #6 `[no]` |
| `national_id` | yes | eleven digits out of a longer run |
| `iban` | yes | its groups of digits, with more behind or under them |
| `plate` | yes | begins and ends in digits (`34 ABC 123 2019`: `123 2019` is a run of seven) |
| `code` | yes | the digits after a code word |
| `password` | yes | a token between blanks, which can be digits alone and then the first piece of a run: `şifre: 4821 123456` gave `[parola] 123456` |
| `email`, `user`, `company`, `path` | no | an address, a handle, a name, a path; no case is known in which one takes a piece of a digit run (not proven for digits at the edge of an address) |

A new rule whose label takes the place of digits adds its mask key to `DIGIT_RUN_MASKS` (or its label to `digit_labels`)
and nowhere else; the branch of #57 brings its number labels into the same function. The removal of tracking parameters
reads the same list without the location label (`tab::digit_run_labels`): it does not bring a digit next to such a label,
the `?` or `&` of the removed parameter stays between them as it does between two numbers (#47), on the file path too.
`random_texts_are_masked_as_before_outside_the_parameters` (tests/tracking.rs) needs this; it only keeps signs, so it
brings no digits together. Beside a location no sign is left: the round clears the digits there as it did before #62, and
the sign would end the run and show them (`…/ilan/48213?fbclid=abc 41.0082, 28.9784` gives `…/ilan/[no] [konum]`; review
round 2). What the list cannot see: text that a rule takes OUT without a label (the tracking removal: `…?igsh=12 34567`
gives `… 34567`). For that the check reads the text before the removal as well (issues #64 and #67, "Tracking parameters
of links" below).

**The number of a person label is no digit of the chat when the engine gave it** (review round 1 of #62: a list of
contacts, `Pelin 0532 111 22 33`, must keep `Kişi 2 [telefon]`). One definition of a label number, `label_number`
(tab.rs): the digits directly behind the label word of a person with its separator (`Kişi `, `Kişi-`); `unnumbered`
(#58) and `LeakRx::beside` both read it. `beside` leaves such a number out of the run only when `engine_number` holds:
ASCII digits without a leading zero, a value from 1 to the number of person labels the engine gave in this round
(`Anonymizer::label_count`; the engine numbers from 1 without a gap), and no raw row holds that number behind the label
word (`LeakInput::typed`). Everything else behind the label word is a number of the chat and is cleared beside a label
of the list as before: `Person 5550147`, `Kişi 07`, `Kişi 99` in a chat of five, and `Kişi 3` wherever a row has a typed
`Kişi 3` (then the engine's own `Kişi 3` loses its number beside a phone too: the output does not say which is which).
This holds for the location label as well: there main cleared the number of the engine's label (`Kişi [no] [konum]`),
now it stays; no digit of a row becomes readable by it. The number of a CHAT label is not exempt: `label_number` knows the
label word of a person only, so an engine `Sohbet-1` beside a phone becomes `Sohbet-[no]`.

Cost, accepted (when in doubt mask): digits that only blanks, line breaks or `( ) . - /` part from such a label are the
rest of its run for the check, whatever they were: a short amount directly behind a phone (`0532 111 22 33 150` gives
`[telefon] [no]`), a column of amounts under one in the same message, the position of a list (`1. [telefon]` gives
`[no]. [telefon]`), the minutes of a time typed directly before one (`18:30 [telefon]` gives `18:[no] [telefon]`).
A letter between them ends the run (`[telefon] hemen ara, 150 TL geldi`, `3 koli [telefon]`), and so do the time line
of the message and the end of the message (a column of amounts in the next message stays). A round
without such a label is byte for byte what it was; `amounts` (#54) is not touched. tests/beside_labels.rs holds the lines
of the issue, what stays and the cost; tests/tab_parity.rs allows this one difference between the full round and the
check alone for a recorded chat without a hit (`only_digits_beside_a_label`) and prints how many rounds took it.

### Tracking parameters of links (issue #10, after the port; `engine/tracking.rs`)
`Anonymizer::text` takes them out of its result as the last step, after the masks of the readers are united and the
suffixes fitted. The engine sees the text as written, so learned names, label numbers, `pend`, `pre`/`quiet` are those of
the masking alone, and the result is its text with characters missing: no mask can be lost, whatever a cut joins. The
places are found in the text as written (one pass) and carried over with `plain::changes`, the edit script that the
readers use; a parameter with a mask over one of its ends stays. Labels inside a removed place are taken back from the
statistics (`count_label`); the review words are not. Message hashes, boundaries and `raw` renders read the raw text and
do not change. Test hook: `tracking::off_for_test` (tests/tracking.rs compares random texts with the masking alone).

Issue #47, two things the removal keeps true. A second run over its result removes nothing: `drop_tracking` runs the one
pass (`drop_once`) again on its own result until nothing more goes, at most 8 times (`AGAIN`; nine passes in all, so a
line that nests more than that keeps the rest: the bound keeps the time linear). What shows only then: a `?` behind
a removed value opens the next query, a value with other text goes once the parameters behind it have gone, and a label
with a blank ends the link. A label that starts in a value and goes on behind it (the mask of the first pass) keeps the
parameter as the mask did. And a cut never makes one number of two: where a digit would follow a digit across it (with
only what a digit run of the leak check crosses in between), the `?` or `&` of the parameter stays, else `clear_leaks`
of the tab round masks both. A line break is one of the characters crossed: an export masks a message as a whole, so the
sign also stays before a number on the next line. Open: a tab round masks line by line, so there the pass cannot see a
number that the next line starts with. The check is one pass over the text from each side (the digit before is carried
along, the digit behind each cut is computed from right to left), not a scan per cut. The random test checks both things,
that no ordinary parameter or path is deleted, and runs the same texts through `tab_round`.

Issues #64 and #67, a find of the web round that a removal cuts. A value ends at the first character that is none of
such a value (`in_value`: ASCII letters and digits, `-_.=%+`), and that can be in the middle of a word or of a number:
`igsh=abc125DENİZ` has the value `abc125DEN`, `igsh=12 34567` the value `12`. The head goes with the parameter and the
rest stays (`İZ`, ` 34567`). No mask is lost by that: the engine had none there (a name glued to letters or digits is no
name for it, five digits no number), and on the file path the output is the masking alone with characters taken out. The
lost cover was the leak check's: with the removal off the web round clears the whole word around a participant's name
or a title word (`plain::word`) and the whole digit run, and the rest is neither.
The first cure (review round 1: REJECT) moved the cut: the glued word went with the value. Any cut inside a find opens
something (digits glued behind a name, a second word of two letters that the check knows only through the full name, a
title with digits, text of the link that main had cleared with the rest). It is taken back; `tracking.rs` removes what
it removed before, and the file path is unchanged.
The second cure (review round 2: REJECT) read each message a second time as it was before the removal, inside
`clear_texts`, joined the finds of both readings and asked the round without the removal alone whether to leave the
message out. A joined find has the label of its longest part, so a label of main's reading could be replaced (`[başlık]`
by `[no]`); main leaves a message out when that label itself holds a title word, and that decision was lost: an unknown
name and digits that main hid went out.
The cure now: a round from which a removal took something is THE STRICTER OF TWO ROUNDS, main's round (the texts as
they go out) and the round without the removal (the texts before it), at each level at which a round decides. `tab.rs`
is main's but for this.
- `drop_tracking` returns what it took out as `tracking::Before` (the masked text before the removal, and for every
  character that is left its place in that text; the places of the later passes are carried through the earlier ones).
  `Anonymizer::text` keeps it in `Anonymizer::before`, `api::mask_chat_with` collects it per message and part in
  `Engine::last_before` (as `last_label_count`: no part of a reply), `tab::round` takes it and joins the lines of a
  transcript (`joined_before`).
- `clear_leaks` has ONE step for a message (`step`: the body of main's loop as it is: the hits, `clear_texts`, the
  suffix fit, the hits again). In such a round it runs on a message twice: as main's round has it, with main's first
  count (`found`), and as the round without the removal has it (`text_before`; with the first count of that payload,
  which `round` takes with the same `leak_count`). A message that both rounds have alike is stepped once.
- Text: `clear_texts` says which pieces it replaced (`Piece`). The pieces of main's step stay as they are, place and
  label. Of every piece of the other step, what the removal left of it (`carried`) is replaced as well, between main's
  pieces and under its own label (`united`); an added part that touches a piece with the same label is one label with
  it (`[ad]`, not `[ad][ad]`). When the other step adds nothing, the message is main's message byte for byte.
- Message: left out as a whole when main's step or the other step leaves it out, or when the united text has a hit.
- Round: `clear_leaks` counts the payload that main's round would send and the one that the round without the removal
  would send (each when it is not this round's payload and that round would count again), and `round` refuses on the
  highest of the three counts.
Why no label and no decision of main's reading can be lost, without a list of shapes: nothing reads main's result and
changes it. Main's pieces are written as main writes them and the other pieces only fill the text between them, so
every label of main stands where main puts it, and a character goes out only when it lies in no piece of either step,
that is when both rounds show it (the removal only takes characters out, so every character that goes out stands in
the text before the removal). Main's decision for a message is taken by main's own step on main's own text before
anything is united, and it is one side of an OR; main's decision for the round is main's own count of main's own
payload, one side of a maximum. The same holds for the round without the removal. Only what follows a label can
differ: the suffix fit runs on the united text (`'e` / `'a` behind a new label).
A rest without a letter or digit is a rest like any other (review round 2, finding 3): with a participant `Ada🌸🌸`,
`igsh=xAda🌸🌸` leaves `🌸🌸`, which main shows and the round now clears (`[ad]`).
Places that do not fit (review round 2, finding 2): `carried` uses `Before::at` only when it names every character of
the text that goes out, in rising order, as the character it is in the text before the removal. It always does. If it
ever did not, a piece anywhere in the text before the removal takes the whole text, and a text without one stays
(`places_that_do_not_fit_take_the_whole_text` forces it with `tracking::before_places_off_for_test`, prints the output
and runs every row of its file that way).
Cost, accepted (when in doubt mask), each against main's round:
- More is cleared. The rest of a word or run goes also when it is ordinary text: digits behind a value that ends in
  digits are one run with them, and the raw rows hold that run (`…?si=abC12 18.30 5` gives `…[no]`, main showed
  `18.30 5`; `what_the_second_reading_costs`). The count `cleared` of a reply can be higher.
- A message is left out as a whole where main sent it, when the round without the removal leaves it out: a name, a
  title word or a number inside the removed value that the clearing cannot take away there (`igsh=grubu` in the chat
  `Başlık Grubu` with Turkish labels: the label `[başlık]` holds a title word itself), or a label written in a message
  that had none on main, in a chat in which that label holds a token of the round.
- A round is refused where main sent it, when the round without the removal is refused
  (`a_round_that_either_round_refuses_is_refused`: a mark in the removed value makes the count read the whole payload
  by its letters alone, and a row says `Ozvex` in the chat `Özvex Grubu`). No generated round was refused or lost a
  message that both rounds send (tests below).
- Steps. A round with a removal costs one more count of a payload (the first count of the round without the removal); a
  message in which the two rounds differ is stepped twice, and each of the two other payloads is counted once more when
  it differs. Measured on one message with one word of n letters (seconds at 0.8 core; main, now): a word behind the
  link, glued to the value or the value itself, no find, n = 32,000: 1.9 / 1.9, 3.9 / 5.7, 1.8 / 1.9; a name glued to
  the value and to the word (`igsh=abc125DENİZaaa…`, a find that the removal cuts), n = 32,000: 3.6 / 8.9. The word
  of 32,000 letters that stopped at the step limit under the second cure goes out as on main in each of these
  (`a_long_word_behind_a_removed_parameter_goes_out`); at 40,000 the three shapes without a find go out on both, at
  48,000 both stop, also without a link. Not measured: where between 32,000 and 48,000 the shape with a cut find
  stops. A round that reaches the limit is refused (fails closed).
Not cured, because the round without the removal shows it too: a name that only the removal makes by bringing two
pieces together is found by main's step as before; the file path (`…İZ` stays in a converted export, where no rule had
masked the word).
Test hooks: `tracking::off_for_test` (the masking alone), `tracking::before_off_for_test` (no text before the removal
reaches the round: exactly main's round), `tracking::before_places_off_for_test` (the places come in falling order).
tests/tracking_glued.rs has the rows of the issues and of both reviews; tests/tracking_glued_only_less.rs compares
generated chats on both paths with the masking alone and with main: every letter and digit, the decision to leave a
message out and the state of the round against BOTH (titles whose word the label holds, `Başlık Grubu` / `Title Fight`,
and titles with the word of the left-out label, `Gizlendi Başlık` / `Hidden Title`: each round leaves messages out
alone, main's round refuses alone; a round that only the round without the removal refuses is in tracking_glued.rs),
the file path byte for byte with main; the tracking call of tests/only_adds.rs has no filter.
What these tests cannot see: a text with a label that somebody typed (`Kişi 3`) is compared with the label words of the
other side counted as text, because main's removal can cut the typed word (`igsh=abKişi 3` gives `şi 3`); the suffix
behind an apostrophe is not compared (the fit rewrites it behind a label); attachments and transcripts are in the
shared comparison only (8 of 100 chats there); a piece of a find that goes on in another text of the message and of
which the removal left only signs has no row (the code replaces it: every piece the other step replaces is carried).

### Order and state (kept as in Python)
`config(lang, packs)` (= `init_lang`) -> `build_messages`, hashes, cut, `is_group`, `mark_system_lines` on the pack
state the previous round left (`active_pack()`) -> `select_packs` inside `mask_chat` -> labels of the new state for
the leak check (and, in Python, for the writer). tab_parity.rs therefore replays the records in recording order from a fresh engine.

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
`cargo test --release`: `web parity` (the frozen record of the former Python functions: the whole suite + the row sets), `tab parity` and
`render parity` (tools/record_tab.py; boundaries hash / one hash / time / none / all new, both label languages,
explicit packs, natural leaks, and rounds with an unmasking anonymizer = `raw`). `tests/wasm_smoke.py` (needs the
`wasmtime` Python package, the wasm build and `cargo build --release --example call`): replays the tab records under
wasmtime and compares one 200-message round with the native build.
`python core/tools/record_tab.py` (TMPDIR outside any git work tree) rewrites `tab.jsonl.gz` byte for byte as
committed; `web.jsonl.gz` is frozen (see "The rows -> messages data is frozen as well").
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
- An album with pictures that have no tile (issue #44): the core knows nothing of it. The collector (`withAlbums`) gives the
  first such item a media key for the time of the call, finds the message by it in `mf`, takes the key out again and adds
  `album` {expected, fetched, sure} and the reason `album_rest` in `mr` (the core itself would say `failed`).

Where it runs:
- `wa2md_assets/wa_collect.js`, `opts.mask` (mask mode): `loadCore` (the ONE browser loader; the sketch
  `tools/tab_loader.js` is gone) instantiates the module in the page; the bundler's row parts (final, checkpoint)
  carry `{masked: true, rowCount, round: <reply>}` instead of rows; media keys are `media-<n>` (order of saving; the
  id-based key stays in page memory for the retries). Results, status, console, errors and part names carry counts,
  states and fixed texts only (`errText`). No seal in this mode.
- `wa_web.py`: `read_core`, `tab_round(page, ...)` (injects with page.evaluate, the module as a base64 argument; the
  page queues the emitted parts and Python drains the queue by polling, so there is no exposed binding and no
  evaluate call open for the whole collection; a part with `rows`, `sealed` or `chat` is refused), `write_masked`
  (Markdown through `wa2md_masked.render`, the one writer; no engine is loaded for it), and `export` when anonymizing.
- Proof in a browser: tests/test_browser_masked.py (CI, ubuntu, the runner's Chrome; page served with
  `script-src 'self' blob: 'wasm-unsafe-eval'`, and a control page without `'wasm-unsafe-eval'` that must refuse the
  module). The collector yields one turn of the event loop before `loadCore`, so the module is compiled as page code
  under the page's policy and not inside the DevTools evaluation that started the run. Two traps met while writing
  the tests: a Playwright route handler that accepts two arguments receives the request as the second one, and a
  whole-chat round waits about a minute at the top of the chat unless a message limit stops the scrolling first.

Media: held in the page in mask mode. The final masked part goes out first, alone; when its reply is `new`, the
media that the returned messages reference (`mf`) follows in parts of `maxPartMb`, bytes unchanged, named
`media-<n>`. A round that ends as leak, mismatch or none, an error or a closed tab sends no media, and checkpoints
carry none (a payload salvaged from a checkpoint is written without media). `wa_web.tab_round` writes no media file
before it has seen a `new` final reply (media arriving earlier waits in memory and is dropped otherwise). Cost: the page holds the media of the chat (base64) until the
round ends.

Still on the sealed raw path (#21): the console path (`snippet` + `import`, the bundle is downloaded and opened in
Python) and `export --no-anonymize`. The review list exists only there.

### Not done
- `tools/reader_ref.py` (parity oracle of the reader round) stays while tests/data/tab.jsonl.gz is re-recordable; it
  mirrors the private reader as it was before that reader moved to `wa_web.tab_round` (what it still proves: see
  "The rows -> messages data is frozen as well").
- The real WhatsApp Web page: CSP of the logged-in page, the size of the base64 argument over the DevTools
  connection and the time to instantiate were tested only on the fake page in CI.
- A masked console path (the snippet would have to carry the module, about 2.5 MB of base64, through the clipboard).
