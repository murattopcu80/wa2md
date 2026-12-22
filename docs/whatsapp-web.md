[README](../README.md) | **English** | [Türkçe](tr/whatsapp-web.md)

# 1. WhatsApp Web path (console path — the path that works today)

> **Important note (WhatsApp Web path):** This path only reads your own chats, in a browser tab that you logged in to yourself, and sends no data anywhere. Even so, automated collection from WhatsApp Web can conflict with WhatsApp's terms of service. The recommended path is WhatsApp's official "Export chat" feature ([phone export](phone-export.md)). Using the Web path is entirely at your own responsibility. Files that belong to this path: `wa_web.py`, `wa_collect.js`, `tests/test_wa_web.py`, `tests/test_browser_smoke.py` and `tests/fixtures/web/`.

The collection logic (finding the chat through the search box, scrolling to older messages, message parsing, photo blobs) is in a single file: `wa2md_assets/wa_collect.js`. No external connection to Chrome is needed; the code runs in your open WhatsApp Web tab.

## Setup (once)

Python 3.9 or later with the `wasmtime` package is enough (`pip install .` in the checkout installs it; it runs the masking engine; nothing else is needed for the console path). Only for the experimental CDP path and the browser tests: `python -m venv .venv` and `.venv\Scripts\pip install -r requirements.txt` (or `pip install ".[browser]"`).

## Steps

1. Generate the ready-made JS (it is also copied to the clipboard):

   ```
   python wa_web.py snippet --chats "Ali Veli,Sample Group"
   python wa_web.py snippet --chats "Ali Veli" --from 2026-01-01 --to 2026-11-14 --max-messages 500 --no-media
   ```

2. In the logged-in `web.whatsapp.com` tab in Chrome open **F12 → Console**, paste the code, press Enter. The first time, Chrome asks you to type `allow pasting` for safety: type it, press Enter, then paste again.
3. Watch the `[wa] ...` progress lines in the console and the counter in the green box at the top right of the page (do not put the computer to sleep; scrolling is done at human speed). Every 10 minutes (`--checkpoint-minutes N`, `0` = off) a checkpoint part with all messages collected so far is downloaded, so closing the tab or a crash no longer loses the whole collection: `import` converts the newest checkpoint and says that the collection is incomplete. To end early, press **Stop and save** in the green box (or run `__waCollect.stop()` in the console): scrolling stops and the final part is written with what was collected. **The bundles are sealed in the tab before they are downloaded**: the message text and the chat name are encrypted with a one-time key that `snippet` made and keeps in your user state folder (the same folder as the review file, outside Downloads and outside the output folder); the downloaded files hold no readable chat text and no chat name (`wa-bundle-sealed-<session>-001.json`). Photos are stored as before. When it finishes, the bundle(s) try to download automatically: `wa-bundle-sealed-<session>-001.json` appears in your **Downloads** folder. Chrome may block the download from the page (click **Allow** in the "download multiple files" prompt in the address bar) or the file may not download at all; click the **link in the green box** at the top right of the page. If that does not download either, press the **"Download in a new tab (backup)"** button in the same box: the file downloads with a random name (a GUID, no extension); `import` recognizes it from the header inside it, not from its name (pass the file directly as a path). Small chats are a single file; large ones are split into numbered parts of about 40 MB (`-001`, `-002`, ...).
4. Convert the bundles to Markdown (a folder or files can be given; all parts of the same chat are read together, and it tells you if a part is missing):

   ```
   python wa_web.py import C:\Users\user\Downloads --out C:\Users\user\wa-out
   python wa_web.py import wa-bundle-sealed-abc123-001.json wa-bundle-sealed-abc123-002.json --out C:\Users\user\wa-out
   ```

   A summary line is written for every chat: `[Name] N messages, M media copied, K media missing -> path`. `import` opens the sealed bundles in memory with the key from your user state folder, masks them with the same anonymizer as the phone path, and after a successful conversion deletes the bundle files of that chat once its collection is finished (checkpoints included; `--keep-bundles` keeps them) and, once every chat of the run has imported its final part, the key (the key file records how many chats the run asked for, and the final part of a chat carries, authenticated, how many chats the run actually started, so a stop or a chat that was not found does not keep the key for ever; the key also stays while the input still holds a sealed bundle of that run that was not converted, and when you import only some of the chats, and `import` says which case it is; if the run stopped between two chats or its last requested chat was not found, nothing records that, so delete the file in the `keys` folder of your user state folder by hand when no bundle of that run is left): a copy of a bundle left in a backup or a synced folder can no longer be opened. Import all bundles of one `snippet` run together (the folder), on the computer and user account where you ran `snippet`. The seal protects the files at rest; until `import` runs, someone who can read your user state folder can read the key. Bundles of a chat that failed stay where they are. `import` scans a folder as it is: if old bundles are still there, it converts them too. Parts of a collection that has no final part yet (only a checkpoint reached the folder) stay where they are, and so does the key: import again when the final part has been downloaded.

Options: `--from` / `--to` date range, `--max-messages N` newest N messages, `--no-media` do not download media, `--checkpoint-minutes N` checkpoint interval (default 10, `0` = off), `--older-from-phone` click the "Click here to get older messages from your phone" button at the start of the chat (default: do not click; the phone must be on). `import` also accepts `--from/--to/--max-messages`; `import` and `export` also accept the same anonymization options as `wa2md.py` (`--extra-names`, `--review-dir`, `--no-dictionary`) with the same meaning.

## Experimental: connecting directly to Chrome (`list` / `export`) — connection not verified

```
.venv\Scripts\python wa_web.py list
.venv\Scripts\python wa_web.py export --chats "Ali Veli" --out C:\Users\user\wa-out
```

This runs the same `wa_collect.js` by attaching to a running Chrome with Playwright. **When anonymizing (the default), the chat is masked inside the WhatsApp Web tab**: the collector loads the masking engine (`wa2md_core.wasm`, the same module the Python tool runs) into the page, masks the collected rows there and hands over only the masked text, the labels and counts. The raw message text, the names, the numbers and the chat name never leave the tab; Python only formats the Markdown (see "Masked in the tab" below). With `--no-anonymize` the bundles go straight to the `import` code as before. If the collection fails or the tab is closed, what was collected so far (the newest checkpoint, itself masked in the tab) is written; **Stop and save** ends the whole run, not only the current chat. On `chrome://inspect/#remote-debugging` the box "Allow remote debugging for this browser instance" must be checked, and **Allow** must be clicked in the permission dialog that appears on the first connection. **A connection to a real Chrome has not been verified**: in the maintainer's test environment, with Chrome 157, the endpoint did not answer the WebSocket handshake (three attempts timed out). That the script works with its own temporary Chrome is shown by the tests. If it cannot connect, the command reports an error and recommends the console path.

## Masked in the tab (`export`, anonymizing)

What crosses from the tab to Python on this path: the masked message parts with their neutral labels (`Person N`, `[phone]`, ...), day and minute of each message, the direction (own / other), the media kinds, the counts of what was masked, the number of suspect words, and the boundary hashes of the last five messages (SHA-256 of row id, minute and text, and a short hash of the row id alone, also for up to ten messages above the five; used by incremental readers, not reversible to the text). Photos and other media are not text and are not masked on any path: with media requested their bytes leave the tab unchanged, under the names `media-<n>.<ext>` (the order of saving; no row id and no original file name in them). Media is held in the tab until the chat's masked text has passed the tab's own check: a chat that is refused (raw name or number still visible, count mismatch) or has no new message sends no media at all, and only the media of the returned messages is sent. The tab keeps a chat's media in memory until then. Status, console lines and part names carry counts and states only.

Differences from `import` that follow from this:

- The Markdown is byte for byte what `import --no-media` writes for the same messages; with media, the saved files of a message are referenced where that text has its placeholder, and a document, video or audio item that was not saved shows the placeholder `_(media not included)_` (its file name stays in the tab) instead of a "could not be downloaded" line.
- **The review list (suspect words) is not written**: it would contain unmasked words, so it stays in the tab; only its count is printed. `--review-dir` has no effect here. Use the console path (`snippet` + `import`) when you need the list.
- Before anything is handed over, the tab checks the masked text against the raw rows (sender names, the chat name, e-mail addresses, handles, digit runs). What is still visible is masked first: a long number also inside a link (`[number]`), the whole word that contains a participant's name (`[name]`) or a word of the chat name (`[title]`); a message that cannot be cleared this way is left out as `[hidden]`, and both counts are printed. Then the same check runs again: if something is left, **nothing is written for that chat** and the count is printed; the console path writes such a chat and its review list.
- The engine in the tab always has its dictionaries (they are embedded in the module), so `--no-dictionary` changes nothing on this path.
- The module is passed to the page as an argument over the DevTools connection (about 2.5 MB as base64); nothing is fetched from the network, and no `eval` is used: the page only needs `'wasm-unsafe-eval'` in its script policy, which WhatsApp Web sends.

The console path (`snippet` + `import`) and `export --no-anonymize` still use the sealed bundle of [#21](../../issues/21): the rows leave the tab encrypted and are opened and masked in Python.

For callers that hold a Playwright page themselves, `wa_web.tab_round(page, chat, boundary=...)` runs one masked round (also incremental: only the messages after a boundary) and `wa_web.write_masked(payload, out_dir)` writes it; `write_masked` needs neither `wasmtime` nor the engine.

### All attachments (`tab_round` only, off by default)

`wa_web.tab_round(page, chat, media_dir=..., attachments={"max_mb": 25, "kinds": ["document", "audio"], "wait_seconds": 60})` also reads documents, voice messages, audio, video and stickers (all three keys are optional; `{}` = every kind, up to 80 MB per file).

- An attachment that is not loaded yet is fetched with WhatsApp Web's own **Download** item in the message menu. Only an item whose text is exactly `Download` / `İndir` is clicked; nothing is played or opened, and the file is taken inside the tab, so no browser download starts; one that arrives after its wait is held back too: during the whole round, and for 10 minutes after such a wait, the tab starts no file download at all, also none you ask for yourself. A video that is not on this computer yet gets its own download button pressed first. [V] for documents, [U] for voice, audio and video.
- Files are named `media-<n>.<ext>`. `<ext>` comes from a fixed list of known extensions (else from the media type, else `bin`), because a free ending can itself be a name. **The original file name never leaves the tab.**
- Every message then has `mx` (extension per item) and `mr` (why an item was not saved: `too_large`, `not_on_server`: the menu offers no download, `failed`, `off`: not asked for; `null` when saved). The Markdown shows one line per item: `[document: pdf] [media-3.pdf](media/media-3.pdf)`.
- A message with several attachments that are not photos keeps those that are not loaded as `failed`: the menu belongs to the whole message. For 10 minutes after a download that did not arrive in time, also in the next round, only photos, attachments that are already loaded and documents (by their name) are still read (the rest is `failed`; ask again later); after three the round tries no more. One round keeps at most 400 MB: what is over that is `too_large`. Only one round with `attachments` runs in a tab at a time; a second one ends with an error.
- **The files themselves are not anonymized.** Text taken from them later (speech to text, PDF text) goes back in with `transcripts={k: {"<item number from 0>": text}}` in a second round over the same boundary (with `until_iso`, and `attachments` given again, so that the join keys `k` are the same: with `attachments` a key carries a hash that belongs to its message): it is masked with its message, passes the same leak check and comes back as a part of kind `transcript`. When the message of a `k` is not in the round, the round ends with an error.

### Albums with more pictures than tiles

WhatsApp Web draws at most four pictures of an album; the fourth tile then shows `+N` (N counts that tile's own picture: `+3` = 6 pictures). After the messages are collected, the collector opens such an album in the media viewer and goes through it with the viewer's own **Next**, from picture 1 to the last and not further. The viewer's counter (`2 of 6`) decides: a picture is saved only while the counter shows its place, and the walk ends when the counter is gone, shows another total or jumps, because the viewer goes on into the pictures of the next message.

- Every such message has `album`: `{"expected": 9, "fetched": 4, "sure": true}`. `expected` is the number the viewer's counter showed (`sure: true`), else the one the tile says (`sure: false`), or `null` when the tile has no number. `collect.albums` has the sums (`messages`, `expected`, `fetched`, `unsure`). Messages without a `+N` tile have no such field.
- A picture that was not fetched stays a media item without a file, counts in `collect.missing`, and with `attachments` has the reason `album_rest` in `mr`. `export` and `import` print a warning. The order is that of the album, the first four keep their place and name.
- A picture of any album (also of two to four pictures) whose tile did not load is fetched the same way: the viewer always opens at picture 1, so without the counter such a picture stays missing. Two places of an album that show the same address in the tab are not both saved: the second one is missing.
- The number of items comes from the tile. Only when the counter shows another total does it change; the join key `k`, which holds the media kinds, then differs from that of a round without media.
- Only albums whose message the round returns are opened, newest first, each for at most 90 seconds and all together, the scrolling back to them included, for at most 10 minutes. What is left, or what **Stop and save** cut off, is missing.
- To read an old album again, ask for its minutes: `boundary={"last5": [], "last_iso": "<a minute before it>", "until_iso": "<a minute after it>"}`.
- [V] for the English page (one album). [U]: the Turkish labels and counter, a video in an album (it is not fetched). In any other language nothing is pressed and the rest is missing.

### Why the scrolling ended, and whether the asked start was reached

`collect.end` (also in the bundle of the console path) is one fixed word:

| `end` | Meaning |
|---|---|
| `from` | a message older than the start day was read |
| `boundary` | the boundary of the round was already reached, and nothing older came at the top |
| `max` | as many messages as `max_messages` were read |
| `chat_start` | the chat begins here: WhatsApp's own first line (the encryption notice) stands on top, and nothing came above it. [U]: this line was never seen on the real page; without it the start of a chat is never claimed |
| `waited` | nothing older came within the wait; this can be the start of the chat, or a page that did not load |
| `phone` | WhatsApp Web offers older messages only from the phone (`--older-from-phone`) |
| `stopped` | **Stop and save** |
| `gap` | rows were jumped over (the round is refused, see below) |
| `lost` | the chat was closed, or another one was opened. A masked round that had not reached its start is then refused as `gap` |
| `limit` | the limit of scroll steps |

`collect.oldest` is the oldest day read, `collect.gaps` the number of gaps. **`collect.complete` is true only when the round reaches back to the asked start**: a message older than the start day was read (`date_from`), or a known message of the boundary was found (or one older than all of its times), or, without a boundary, `max_messages` messages are there, or `chat_start`. In a round with a boundary `max_messages` only ends the scrolling: then it is not complete.

- With `complete: false` the `state` stays `new` or `none`, because a short chat that really begins there looks the same: the caller can go on. But older messages may be missing. **`none` with `complete: false` does not mean that there is nothing new: read the range again.** After `new` with `complete: false` keep the old boundary, or ask again for the time before the first message returned; with the boundary of the new reply the missing ones never come.
- When a second round ends as `waited` at the same `oldest` day, the chat probably begins there (not certain).
- `export` and `import` print a warning. An export without `--from` and `--max-messages` asks for the whole chat, so it warns unless the first line was seen.
- At the top the collector waits for up to 180 seconds after the last new row, with a small movement of the list down and up between the waits; it goes on as soon as rows come and ends at once with **Stop and save**. A pass to the real start of a chat takes about 2 minutes longer than before (before: about 65 seconds of waiting). It stays at 65 seconds when the boundary is already reached or older messages are only on the phone. A round that ends at its start day does not wait there.

### A round that may miss messages is refused

The round ends as `mismatch` with a `reason` (no chat, no media) when completeness is not certain:

- `gap`: while scrolling, WhatsApp Web jumped over rows and scrolling back did not show both sides together (`gaps` = how many places), or the chat went away before the asked start was reached (`collect.end` is `lost`).
- `order`: rows are not in date order, a message stands an hour or more before a newer one above it (`order_back` = number of steps back). Messages that arrived a few minutes late are put in time order.
- `undated`: no message on the page has a date (only photos, and no day heading was seen). Scrolling further up (an earlier start date) brings a heading or a text message into the round.
- `count`: the masked chat does not have the expected number of messages (`n_real`, `n_new`).
- `shrunk`: the final pass found fewer new dated messages than an earlier checkpoint of the same run (`n_dated`, `n_before`).

Two counts tell how many listed rows give no message; both are reported (`export` and `import` print a warning), not refused:

- `collect.emptyRows`: rows WhatsApp Web listed but did not draw even after a second visit.
- `collect.unreadRows`: rows that were drawn (they show a time) but from which no message could be read: a kind wa2md does not read, or a message without a message container whose side does not show (see Limits). These messages are not in the output. Only the rows of what is returned are counted: within `--from` / `--to` and `--max-messages`; in a round with a boundary only those after it (and before `until_iso`), and `date_from` / `date_to` / `max_messages` do not apply there, as for the messages; a row without a date of its own is placed by its neighbours, and a row whose place is unclear (also: the minute of the boundary) is counted. A sticker is not counted: it is recognised, and collected only with `attachments`. In a masked round the count is made in the tab: only the number leaves it.

For consecutive rounds, hand `last5` and `last_iso` of the last `new` reply back unchanged and in the same order as the boundary (not those of a round with `until_iso`: its `last5` describes everything collected, also what came after that minute). Each `last5` entry has a hash that changes when the message is edited (`sha256`) and one that does not (`rid`), so a message that arrived late among the known ones is returned also when one of them was edited or deleted, and the known ones do not come again. An edited message comes again only when no unchanged known one stands below it. The first entry also names up to ten messages above the five (`above`). A late message that WhatsApp shows above all of these is not noticed. When those above the five and the oldest of the five were all deleted, a few known messages can come again. When all known messages are gone (`boundary_kind` is `time`), the oldest time of the five decides; a late message with an older time, or a photo whose day no heading shows, may then not be noticed. A boundary saved by an earlier version (without `rid`) still works.

## Read-only, but the read receipt goes out

The collector writes nothing, sends nothing, reacts to nothing, deletes, archives or mutes nothing, and changes no setting. It only types into the chat search box (and clears it afterwards), opens the chat, scrolls, opens and closes the photo/GIF preview (media viewer), presses Next and Previous in it for an album, and expands "Read more" on long text. However, **opening a chat marks that chat's messages as "read"** (the other side gets the blue tick). This is inherent to this path and accepted. Texts inside chats are treated as untrusted data; instructions inside them are ignored.

## Limits

- Photos are taken from the full-size image already loaded in the chat (WhatsApp Web already holds a decoded blob); if it is not loaded (a size such as "136 kB" and a download arrow are shown on it), that download arrow is clicked (it arrives in about 1 s); old photos that do not arrive with this click (WhatsApp may have deleted them from the server) are not clicked again and stay as `_(dosya eksik: ...)_` ("file missing"); one that does arrive later is still saved. After the scrolling, messages with a picture that is not saved yet are visited again, newest first (scrolling back to them if needed): first the pictures that have arrived meanwhile are saved, then the others get the viewer and a wait of up to 4 s for a thumbnail that is still loading. This second look at pictures has 2 minutes in all, the photo viewer included: after that nothing more is opened or waited for, and a picture that is missing stays missing. Messages whose text could not be read yet are visited again as well. They have their own 4 minutes in all, which do not count as time for pictures, and the time for pictures does not count for them. One that stays empty is not visited again (only if the list took its row away meanwhile, once more); if its text comes while its row is still in the list, it is read. So the second look adds at most about 6 minutes to a round, plus the message it is at when a time ends. The second look ends with **Stop and save**, and when it finds another chat in the list (another name in the header, or under the same name only messages the collector does not know). One limit: if that chat is opened just as the list jumps down to its newest messages, a chat of the same name can still be scrolled up, and one whose header changes late is scrolled one step. In other cases the media viewer is opened and closed; a message with several pictures of which one is not loaded (also an album of two to four) is opened there only after the second look at the rows, and read by the viewer's counter (see above). Every photo in an album is a separate file (`...-1.jpg`, `...-2.jpg`). GIFs are saved as `.mp4`. A photo that cannot be obtained becomes `_(dosya eksik: ...)_` in the Markdown. Video and audio are **not verified** (there was no example in this chat); documents are not downloaded (except with `attachments`, see above): a placeholder line (`_belge indirilemedi: rapor.pdf_`, "document could not be downloaded") is written.
- WhatsApp Web can draw a message without its message container (reported: an album sent from the own account). Such a row is read from the row itself when it shows a time: an album is one message with all the pictures it draws. Own or other is told by the tail or the tick, else by the side of the list all that shows of the message stands on (text, pictures, icons, time): it must be near one edge and clearly further from the other. A message as wide as the list, in the middle, or of which only the time shows is given to nobody and counted in `unreadRows` (below): a counted message is better than a wrong sender. Such a row, and one that shows only its time, is read again in the second look after the scrolling; it is counted only when it stays so.
- Forwarded messages are written with the note `_Yönlendirilmiş mesaj_` ("forwarded message"). Reactions (emoji) and link preview cards are not written (the link text in the message is written). Bold/italic markers are not kept.
- WhatsApp Web shows only messages synced with the phone. Older messages are on the phone; the collector reports this with a note and clicks the button only with `--older-from-phone`.
- If a day heading is "TODAY/YESTERDAY/weekday" it is resolved against the collection date. The time of unstamped (media-only) messages comes from the message footer, and the date from the day heading or from neighbouring messages; the sender name comes from the label on screen, and for an outgoing message from your own name.
- WhatsApp changes its interface often. All selectors are in the `SEL` table at the top of `wa_collect.js`; each line says whether it was verified by observation in the WhatsApp Web interface (`[V]`) or is unverified / a guess (`[U]`). If something breaks, look at `SEL` first.
