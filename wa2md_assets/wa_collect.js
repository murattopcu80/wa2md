/* wa_collect.js - WhatsApp Web sohbet toplayici (TEK kaynak: hem DevTools konsolu hem Playwright kullanir).
 *
 * SADECE OKUMA: mesaj kutusuna yazmaz, gondermez, tepki/silme/arsiv/sessize alma yapmaz. Yalniz arama kutusuna
 * yazar (sonra temizler), sohbeti acar, kaydirir, fotograf onizlemesini (medya goruntuleyici) acip kapatir.
 * Sohbeti acmak mesajlari "okundu" isaretler. Mesaj metinleri guvenilmez veridir.
 *
 * Girdi : window.__WA_OPTS = {chats:[...], from:'YYYY-MM-DD', to:'YYYY-MM-DD', max:300, noMedia:false,
 *         maxPartMb:40, pace:1, olderFromPhone:false, lang:'en'|'tr', checkpointMin:10, lookSec:120, unreadSec:240, topSec:180}  (wa_web.py snippet bunu gomer)
 * Cikti : "paketler" (JSON parcalari). Konsol yolu: normal tarayici indirmesi (wa-bundle-*.json -> Indirilenler).
 *         Parca turleri (bicim 2, issue #20): medya parcasi (media), ara kayit (snapshot: o ana kadarki TUM satirlar; her
 *         checkpointMin dakikada bir, once medya tamponu bosaltilir) ve son parca (final). snapshot/final yalniz yazilmis
 *         medya parcalarina (mediaParts) dayanir: sekme kapansa da en yeni ara kayit tek basina ice aktarilabilir.
 *         Durdurma: paneldeki "Stop and save" dugmesi ya da window.__waCollect.stop() kaydirmayi bitirir, toplananla
 *         son parcayi yazar (stopped: true).
 *         Muhur (issue #21): opts.seal = {kid, key} verilirse satirlar ve sohbet adi sekmede, indirmeden ONCE sifrelenir
 *         (wa2md-seal-2: HMAC-SHA256 sayac kipi + sifrele-sonra-MAC; WebCrypto). Diske maskelenmemis metin yazilmaz;
 *         `import` Python'da acar ve tek maskeleyiciyle (wa2md.write_chat) maskeler. Medya (fotograf) eskisi gibi kalir.
 *         Playwright yolu: opts.emit = window.waEmit (Python parcalari alir). Ikisi de ayni parcalari uretir;
 *         `wa_web.py import` Markdown'a cevirir (tek yazici wa2md.write_chat).
 *         Mask mode (issue #26): opts.mask = {core: <base64 | ArrayBuffer | Uint8Array of wa2md_core.wasm>, lang, packs,
 *         today, boundary: {last5, last_iso, until_iso}, extra, chatNo}. The rows stay in page memory; the masking core
 *         runs IN THE PAGE (loadCore below: WebAssembly.instantiate, no eval, no network) and only its reply leaves
 *         through emit: one part {masked: true, round: <tab_round reply>} with no rows, no chat name and no row id. Media
 *         items are named media-<n> (the order of saving) and leave only after the final reply is "new" (makeBundler). Without mask.boundary the round selects like `import`
 *         (opts.from / to / max). Checkpoints are masked snapshots. Status, console and file names carry counts and
 *         states only. No seal in this mode (nothing unmasked is emitted).
 * Dosya ASCII'dir (Windows panosu icin): Turkce karakterler \u kacislaridir.
 */
(() => {
  "use strict";

  // ------------------------------------------------------------------ SELECTORS (TEK TABLO)
  // [V] = WhatsApp Web arayuzunde gozlemlenerek dogrulandi;
  // [U] = dogrulanmadi (sistem satiri, silinmis mesaj, gif/video/ses gibi ornegi gorulmeyenler ya da tahmin).
  // Her anahtar yedek listesidir (ilk bulunan kazanir). WhatsApp DOM'unu sik degistirir: duzeltme yeri burasi.
  const SEL = {
    search_input: ['[data-testid="chat-list-search-container"] input', 'input[role="textbox"]'], // [V]
    chat_list_scroller: ["#pane-side"], // [V]
    chat_list_row: ['#pane-side [role="row"]', '#pane-side [role="listitem"]'], // [V]
    chat_list_title: ['[data-testid="cell-frame-title"] span[title]', "span[title][dir]", "span[title]"], // [V]
    chat_list_cell: ['[role="gridcell"]'], // [V] tiklanacak oge
    header_title: ['[data-testid="conversation-info-header-chat-title"]', "header span[dir]"], // [V]
    msg_scroller: ['[data-testid="conversation-panel-messages"]'], // [V] kaydirilan oge
    row: ['[role="row"]'], // [V]
    row_id_attr: "data-id", // [V] satir > div[data-id] (kimlik; "true_/false_" oneki YOK, sadece karma)
    container: ['[data-testid="msg-container"]'], // [V] sanallastirilmis (bos) satirda yok; kendi albumu de onsuz cizilebilir (issue #41: meta)
    system: ['[data-testid="msg-notification-container"]'], // [U] (sifreleme notu/uye katildi; bu sohbette hic gorulmedi)
    pre_plain: ['.copyable-text[data-pre-plain-text^="["]'], // [V] '[17:17, 14.11.2026] Ad: ' (liste ogelerinde "1. " var: '[' ile baslayani al)
    selectable_text: [".selectable-text"], // [V] data-testid "selectable-text" veya "image-caption selectable-text"
    meta: ['[data-testid="msg-meta"]'], // [V] saat (+ giden mesajda tik: span[aria-label])
    addon: ['[data-testid="addon-bubble-container"]'], // [V] (issue #41: mesajin altindaki tepki kabi)
    tick: ["span[aria-label]"], // [V] yalniz giden mesajlarin msg-meta'sinda
    tail_out: ['[data-icon="tail-out"]'], // [V] giden balon kuyrugu (serinin ilk mesaji)
    tail_in: ['[data-icon="tail-in"]'], // [V]
    author: ['span[aria-label$=":"]'], // [V] gelen: 'Ad:' ; giden: 'Sen:' (dile bagli, giden icin kullanilmaz)
    quote: ['[data-testid="quoted-message"]'], // [V]
    forwarded: ['[data-testid="forwarded-header"]'], // [V]
    link_preview: ['[data-testid="link-preview-container"]'], // [V] (metin sayilmaz)
    read_more: ['[data-testid="caption-read-more-button"]'], // [V] uzun metni acar
    deleted: ['[data-testid="recalled-msg"]', '[data-icon="recalled"]', '[data-icon="status-recalled"]'], // [U]
    image_thumb: ['[data-testid="image-thumb"]'], // [V] role=button; albumde birden fazla
    image_blob: ['img[src^="blob:"]'], // [V] yuklenmis tam boy gorsel
    image_blur: ['img[src^="data:"]'], // [V] bulanik 30px onizleme (kaydedilmez)
    gif_thumb: ['[data-testid="image-thumb-gif"]'], // [U] (ornek sohbette gif gorulmedi) role=button; ici yalniz bulanik arka plan, video goruntuleyicide
    download_btn: ['[data-testid="media-state-download"]', '[data-icon="media-download"]'], // [V] media-state-download: henuz inmemis fotograf (ustunde '136 kB'); tiklayinca ~1 sn'de blob gelir ve kucuk resim ogesi yeniden olusur. media-download: [U]
    media_pending: ['[data-testid="media-state-pending"]'], // [V] the picture is on its way; a rough preview (a blob too) can stand there already
    viewer: ['[data-testid="media-viewer-modal"]'], // [V]
    viewer_img: ['[data-testid="media-image"] img', 'img[data-testid="media-image"]'], // [V] goruntuleyicideki buyuk gorsel (yanindaki kucuk img degil)
    viewer_next: ['[aria-label="Next"]', '[aria-label="\u0130leri"]'], // [V] Next, \u0130leri: the whole label, as "\u0130let" (forward) stands beside it
    viewer_prev: ['[aria-label="Previous"]', '[aria-label="\u00d6nceki"]'], // [V] both
    viewer_close: ['[aria-label="Close"]', '[aria-label="Kapat"]'], // [V] both (without it: Escape, once)
    viewer_caption: ['[data-testid="media-caption"]'], // [V]
    album_more: ['[data-testid="media-album-overflow-count-container"]'], // [V] '+3' on the last tile = 6 pictures: that tile's own is counted too
    album_video: ['[data-testid="media-album-grid-cell"] [data-testid="video-content"]'], // [V] a video in an album: a button, no thumbnail, img or video element
    viewer_video: ['[data-testid="media-gif"] video', "video"], // [U] gif; [V] a video of an album: media-video > video
    video: ["video", '[data-icon="media-play"]', '[data-testid="video-content"]'], // [U]
    audio: ["audio", '[data-icon="audio-play"]', '[data-testid="audio-play"]', '[data-icon="ptt-status"]',
      '[data-testid="ptt_audio_body"]', '[data-testid="ptt-message-waveform"]'], // [U] the last two: a voice message as recorded on the real page [V] (issue #50): no audio element, no audio-play icon
    document: ['[data-testid="document-thumb"]'], // [V] (title=dosya adi + ayrintilar)
    document_icon: ['[data-icon^="document-"]'], // [U] 'document-PDF-icon': the type of a document
    msg_menu_btn: ['[data-testid="icon-down-context"]'], // [V] satirin baglam menusu oku (fareyle uzerine gelince gorunur)
    menu_item: ['[role=application] li', '[role=menu] li', '[role=menuitem]'], // [V] baglam menusu ogeleri (Cevapla, Indir, Ilet, Sil...)
    reaction: ['[data-testid="reaction-bubble"]'], // [V] (yok sayilir)
  };
  // Tarih ayiraci (gun basligi): Python tarafi sert eler (wa_web.parse_divider).
  const DIVIDER_RE = /^(\d{1,2}[./]\d{1,2}[./]\d{2,4}|[^\s\d]{3,12})$/; // [V] ('Sal\u0131' gibi tek kelime)
  // "Telefonunuzdaki eski mesajlari almak icin buraya tiklayin." dugmesi [V] (varligi gorulde, tiklanmadi)
  const OLDER_RE = /(telefon\w*\s.*(eski|ge\u00e7mi)|eski\s.*telefon|older messages.*phone|get older messages|load older)/i;
  // The encryption notice, WhatsApp's own first line of a chat [U: its row was never seen on the real page]
  const FIRST_LINE_RE = /end-to-end encrypted|u\u00e7tan uca \u015fifreli/i;
  const BLOB_MAX = 80 * 1024 * 1024;
  const HELD_MAX = 400 * 1024 * 1024; // all attachments: bytes one run keeps in the page until the final reply is "new"
  // A caller that asks for files over BLOB_MAX: a file over this size is held as a Blob (the browser keeps its bytes, on disk when it is
  // big), never as text in the page, and the caller reads it in pieces after the final reply (bigPiece).
  const BIG_MIN = 1024 * 1024;

  // ------------------------------------------------------------------ yardimcilar
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  // Esitleme noktasi: setTimeout yerine MessageChannel (arka plan sekmesinde zamanlayici kisitlamasindan etkilenmez).
  const yieldNow = () => new Promise((r) => { const mc = new MessageChannel(); mc.port1.onmessage = () => r(); mc.port2.postMessage(0); });
  // Kalp atisi: window.__waStatus.heartbeat = son ILERLEME (satir/adim/paket); .alive = olay dongusu canli (setInterval).
  // Asili kalma ile yavas ilerleme boyle ayirt edilir (yalniz sayilar, icerik yok).
  let status = null;
  const beat = (patch) => { if (status) { status.heartbeat = Date.now(); if (patch) Object.assign(status, patch); } };
  const rnd = (lo, hi) => lo + Math.random() * (hi - lo);
  // Message language (opts.lang, set by wa_web.py --lang / WA2MD_LANG; default English). ASCII only: Turkish characters are \u escapes.
  const MSG = {
    panel_title: { en: "WhatsApp export bundles are ready. If the file did not download, click the link:", tr: "WhatsApp aktar\u0131m paketleri haz\u0131r. Dosya inmediyse ba\u011flant\u0131ya t\u0131kla:" },
    panel_backup: { en: "Download in a new tab (backup)", tr: "Yeni sekmede indir (yedek)" },
    panel_close: { en: "Close", tr: "Kapat" },
    err_list: { en: "WhatsApp Web chat list did not appear (are you logged in?).", tr: "WhatsApp Web sohbet listesi g\u00f6r\u00fcnmedi (giri\u015f yap\u0131ld\u0131 m\u0131?)." },
    err_search: { en: "Search box not found (SEL.search_input).", tr: "Arama kutusu bulunamad\u0131 (SEL.search_input)." },
    err_scroller: { en: "Message list not found (SEL.msg_scroller).", tr: "Mesaj listesi bulunamad\u0131 (SEL.msg_scroller)." },
    err_header: { en: "Chat could not be opened (header did not match).", tr: "Sohbet a\u00e7\u0131lamad\u0131 (ba\u015fl\u0131k e\u015fle\u015fmedi)." },
    err_none: { en: "No chat with this name was found.", tr: "Bu ada sahip sohbet bulunamad\u0131." },
    err_ambiguous: { en: "More than one chat matched (", tr: "Birden fazla sohbet e\u015fle\u015fti (" },
    err_ambiguous_end: { en: " candidates); skipped.", tr: " aday); atland\u0131." },
    err_collect: { en: "Collection error: ", tr: "Toplama hatas\u0131: " },
    log_bundle: { en: "bundle: ", tr: "paket: " },
    log_bundle_end: { en: " - if it did not download, click it in the green box on the page", tr: " - inmediyse sayfadaki ye\u015fil kutudan t\u0131kla" },
    log_collected: { en: " messages collected", tr: " mesaj topland\u0131" },
    log_chat: { en: "chat: ", tr: "sohbet: " },
    log_done: { en: "done: ", tr: "bitti: " },
    log_error: { en: " ERROR: ", tr: " HATA: " },
    log_checkpoint: { en: "checkpoint saved: ", tr: "ara kay\u0131t yaz\u0131ld\u0131: " },
    log_stopped: { en: "stopped by the user; saving what was collected", tr: "kullan\u0131c\u0131 durdurdu; toplananlar kaydediliyor" },
    panel_running: { en: "wa2md is collecting. Do not close this tab. Messages so far: ", tr: "wa2md topluyor. Bu sekmeyi kapatma. \u015eu ana kadarki mesaj: " },
    panel_parts: { en: "Parts written so far (checkpoints included):", tr: "\u015eu ana kadar yaz\u0131lan par\u00e7alar (ara kay\u0131tlar dahil):" },
    panel_stop: { en: "Stop and save", tr: "Durdur ve kaydet" },
    panel_stopping: { en: "Stopping: saving what was collected...", tr: "Duruyor: toplananlar kaydediliyor..." },
  };
  let LANG = "en";
  const T = (k) => MSG[k][LANG];
  const state = { pace: 1, log: (m) => console.log("[wa] " + m), att: null };
  const pause = (lo = 0.5, hi = 1.2) => sleep(rnd(lo, hi) * 1000 * state.pace);
  // Durdurma istegi (issue #20): kaydirma dongusu her adimda bakar; toplanan satirlarla son parca yazilir.
  let stopRequested = false;
  function stop() {
    stopRequested = true;
    if (status) status.stopRequested = true;
    renderPanel();
  }

  function qa(root, key) {
    const sels = SEL[key];
    for (const s of sels) {
      const r = [...root.querySelectorAll(s)];
      if (r.length) return r;
    }
    return [];
  }
  const qf = (root, key) => qa(root, key)[0] || null;
  const has = (root, key) => SEL[key].some((s) => root.querySelector(s));
  // Tiklama: WhatsApp sohbet satirlari yalniz tam gosterge (pointer) dizisine yanit verir [V]
  // (yalniz click/mousedown+mouseup sohbeti ACMADI; pointerdown..click dizisi, baslik span'ina verilince acti).
  const click = (el) => {
    const o = { bubbles: true, cancelable: true, view: window, button: 0, buttons: 1, pointerType: "mouse", isPrimary: true };
    el.dispatchEvent(new PointerEvent("pointerdown", o));
    el.dispatchEvent(new MouseEvent("mousedown", o));
    el.dispatchEvent(new PointerEvent("pointerup", o));
    el.dispatchEvent(new MouseEvent("mouseup", o));
    el.dispatchEvent(new MouseEvent("click", o));
  };

  // Baslik normallestirme: hem arama/liste basligina hem acilan sohbetin baslik metnine uygulanir.
  // WhatsApp emojiyi baslikta <img alt> olarak cizebilir (textContent'te yok), liste title ozelliginde ise karakter olarak vardir:
  // bu yuzden emoji/piktograf/varyasyon secici/ZWJ/gorunmez karakterler atilir.
  const STRIP_RE = /[\p{Extended_Pictographic}\p{Emoji_Presentation}\p{Emoji_Modifier}\p{Regional_Indicator}\u200b-\u200f\u202a-\u202e\u2060-\u206f\u00ad\ufe0e\ufe0f\u20e3\ufeff\u{e0020}-\u{e007f}]/gu;
  function fold(s) {
    return String(s).normalize("NFC").replace(STRIP_RE, "")
      .replace(/[\u0130Ii\u0131]/g, "i") // Turkce: I, i, I-noktali, noktasiz-i hepsi 'i' (aramada ayrim gereksiz)
      .toLowerCase().normalize("NFKD").replace(/[\u0300-\u036f]/g, "") // ASCII katlama: s/g/u/o/c
      .replace(/\s+/g, " ").trim();
  }
  const normName = (s) => fold(String(s).replace(/\s*\((siz|you)\)\s*$/i, ""));
  const squash = (s) => normName(s).replace(/[^\p{L}\p{N}]+/gu, ""); // bosluk/noktalama da yok: "Nakliye Merkezi" == "NakliyeMerkezi"

  /** Kademeler: tam normallesmis eslesme, tam sikistirilmis eslesme, tekil normallesmis alt dize, tekil sikistirilmis alt dize.
   * Bir kademede birden fazla aday -> {status:"ambiguous", count} (adlar dondurulmez). */
  function pickChat(query, titles) {
    const uniq = [...new Set(titles)];
    for (const key of [normName, squash]) {
      const q = key(query);
      if (!q) continue;
      const exact = uniq.filter((t) => key(t) === q);
      if (exact.length === 1) return { status: "ok", title: exact[0] };
      if (exact.length > 1) return { status: "ambiguous", count: exact.length };
      const hit = uniq.filter((t) => key(t).includes(q));
      if (hit.length === 1) return { status: "ok", title: hit[0] };
      if (hit.length > 1) return { status: "ambiguous", count: hit.length };
    }
    return { status: "none" };
  }

  function shortId(id) {
    const tail = String(id).split("_").pop();
    const t = tail.length >= 6 ? tail : String(id);
    return t.replace(/[^A-Za-z0-9]/g, "").slice(-8) || "x";
  }

  // ------------------------------------------------------------------ metin
  /** Metin: emoji <img alt>, <br> ve liste ogeleri satir olur; skip(el) true ise alt agac atlanir. */
  function textOf(root, skip) {
    let out = "";
    const nl = () => { if (out && !out.endsWith("\n")) out += "\n"; };
    (function walk(n) {
      for (const c of n.childNodes) {
        if (c.nodeType === 3) out += c.nodeValue;
        else if (c.nodeType === 1) {
          if (skip && skip(c)) continue;
          const t = c.tagName;
          if (t === "BR") out += "\n";
          else if (t === "IMG") out += c.getAttribute("alt") || "";
          else if (t === "SVG" || t === "svg" || t === "STYLE" || t === "SCRIPT") continue;
          else if (t === "LI") {
            nl();
            const own = c.querySelector("[data-pre-plain-text]"); // liste isareti: '1. '
            out += own ? own.getAttribute("data-pre-plain-text") : (c.parentElement && c.parentElement.tagName === "OL" ? c.value + ". " : "- ");
            walk(c);
          } else walk(c);
        }
      }
    })(root);
    return out.replace(/[ \t]+\n/g, "\n").trim();
  }

  /** Alinti: yaprak parcalar; birden cok parca varsa ilki yazar -> 'Yazar: metin'. */
  function quoteText(q) {
    const pieces = [];
    for (const n of [q, ...q.querySelectorAll("*")]) {
      if ([...n.children].some((c) => c.tagName !== "IMG" && c.tagName !== "BR" && c.tagName !== "svg")) continue;
      if (n.closest("svg")) continue;
      const t = textOf(n);
      if (t) pieces.push(t);
    }
    if (!pieces.length) return null;
    return pieces.length > 1 ? pieces[0] + ": " + pieces.slice(1).join(" ") : pieces[0];
  }

  // ------------------------------------------------------------------ satir ayristirma
  /** What shows of a row: its text and media outside the reaction holder, as [{el, node, time}] (time: inside msg-meta). */
  function shown(root) {
    const parts = [], add = (el, node) => { if (!el.closest(SEL.addon[0])) parts.push({ el, node, time: !!el.closest(SEL.meta[0]) }); };
    const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n; (n = texts.nextNode());) if (n.nodeValue.trim()) add(n.parentElement, n);
    const media = ["image_thumb", "gif_thumb", "video", "audio", "document"].flatMap((k) => SEL[k]);
    for (const el of root.querySelectorAll(["img", "video", "canvas", "svg", ...media].join(","))) add(el, el);
    return parts;
  }

  // The side of a row without msg-container (issue #41), from all that shows of it: text, pictures, icons and, along with
  // them, the msg-meta. Its content element can be as wide as the list and the time alone stands right of the middle in a
  // wide message of either side. A side is named only when what shows stands near one edge of the list and clearly further
  // from the other; else (as wide as the list, in the middle, away from both edges, only the time) null: not guessed. A
  // wrong sender is worse than a message that is counted as not read.
  function sideOf(root, scroller) {
    const s = scroller.getBoundingClientRect(), width = scroller.clientWidth, content = [], time = [];
    const range = document.createRange();
    for (const p of shown(root)) {
      if (p.node.nodeType === 3) range.selectNodeContents(p.node);
      const rects = p.node.nodeType === 3 ? range.getClientRects() : [p.node.getBoundingClientRect()];
      for (const b of rects) if (b.width > 1 && b.height > 1 && b.right > s.left && b.left < s.left + width) (p.time ? time : content).push(b);
    }
    if (!content.length) return null;
    const all = content.concat(time);
    const left = Math.min(...all.map((b) => b.left)) - s.left;
    const right = s.left + width - Math.max(...all.map((b) => b.right));
    if (Math.min(left, right) > width * 0.15 || Math.abs(left - right) < Math.max(32, width * 0.08)) return null;
    return right < left;
  }

  // Own or other: the tail, the tick, else the side the message stands on. bare: a row drawn without msg-container.
  function isOut(mc, scroller, bare) {
    if (has(mc, "tail_out")) return true;
    if (has(mc, "tail_in")) return false;
    if (qa(mc, "meta").some((m) => qf(m, "tick"))) return true; // tik yalniz giden mesajda
    if (bare) return sideOf(mc, scroller);
    const b = mc.getBoundingClientRect(), s = scroller.getBoundingClientRect();
    return (b.left + b.right) / 2 > (s.left + s.right) / 2; // son care: sag hizali = giden
  }

  /** Open a long message (issue #53): the page can open it in steps, with the button there again, so it is pressed until it is gone
   * or the text grows no more. -> {rowEl: the row as it is drawn now, cut: the end of the message does not show}. After a press
   * (wasCut: in an earlier look) an ellipsis at the end counts as cut too, in case the page offers the rest in another way (a text can really end so: rather one
   * warning too many). */
  async function openText(rowEl, id, scroller, wasCut) {
    const again = () => { const e = document.querySelector("[" + SEL.row_id_attr + '="' + CSS.escape(id) + '"]'); return (e && e.closest(SEL.row[0])) || rowEl; };
    let pressed = 0, b;
    for (; (b = qf(rowEl, "read_more")) && pressed < 100 && !stopRequested; pressed++) {
      const before = rowEl.textContent.length;
      click(b);
      let grown = false;
      for (const end = Date.now() + 3000; !grown && Date.now() < end && !stopRequested;) {      // the page's time: not shortened by pace
        await sleep(50);
        beat();
        rowEl = again();
        grown = !qf(rowEl, "read_more") || rowEl.textContent.length > before;
      }
      if (!grown) break;
    }
    const got = pressed || wasCut ? parseRow(rowEl, scroller) : null;
    return { rowEl, cut: !!b || (/(?:\u2026|\.\.\.)\s*$/.test(got ? got.row.text : "")) };
  }

  /** The page has drawn this row (a virtualized row has none of these). */
  const isDrawn = (rowEl) => ["container", "system", "meta"].some((k) => has(rowEl, k));
  /** A drawn message of which nothing was read (a kind the collector does not know): the core leaves it out. */
  const givesNothing = (r) => r.system === null && !r.text && !r.media.length && !r.quote && !r.forwarded && !r.deleted;
  /** One that gives nothing and is no sticker: a sticker is recognised also where it is not collected. */
  const notRead = (r) => givesNothing(r) && !r.sticker;

  // What kind a row is that gives nothing (issue #50): the data-testid / data-icon names found in it, sorted, joined by commas. Only
  // plain names count (lower case letters, hyphen, underscore: an id or a label has capitals or digits), at most KIND_NAMES of
  // them: no text and no other attribute value leaves a row through this. The element that carries the row's id is left out.
  const KIND_NAME = /^[a-z][a-z_-]{1,38}[a-z]$/, KIND_NAMES = 8, KIND_SIGS = 10;
  function kindsOf(rowEl, idEl) {
    const names = new Set();
    for (const el of rowEl.querySelectorAll("[data-testid],[data-icon]")) {
      if (el === idEl) continue;
      for (const a of ["data-testid", "data-icon"]) for (const n of (el.getAttribute(a) || "").split(/\s+/)) if (KIND_NAME.test(n)) names.add(n);
    }
    return [...names].sort().slice(0, KIND_NAMES).join(",");
  }
  /** Signatures -> {signature: rows}: the KIND_SIGS biggest (ties: by name), "-" for a row with no name, "+" for the rows of the others. */
  function kindCounts(sigs) {
    const n = new Map();
    for (const s of sigs) n.set(s || "-", (n.get(s || "-") || 0) + 1);
    const out = {};
    let more = 0;
    [...n].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).forEach(([k, c], i) => { if (i < KIND_SIGS) out[k] = c; else more += c; });
    if (more) out["+"] = more;
    return out;
  }

  /** Bir satir ogesi -> {row, items} | null (sanallastirilmis/bos satir: icerik yok).
   * row: JSON'a girer; items: DOM ogeleri (medya kaydi icin), JSON'a girmez. */
  function parseRow(rowEl, scroller) {
    const idEl = rowEl.querySelector("[" + SEL.row_id_attr + "]");
    if (!idEl) return null;
    const id = idEl.getAttribute(SEL.row_id_attr);
    const r = { id, system: null, out: null, stamp: null, meta: null, author: null, text: "", quote: null,
      deleted: false, forwarded: false, media: [] };
    const sysEl = qf(rowEl, "system");
    if (sysEl) { r.system = textOf(sysEl); return { row: r, items: [] }; }
    // msg-container; WhatsApp Web can draw a message without it (issue #41): then the row's own content element
    const mc = qf(rowEl, "container") || (has(rowEl, "meta") ? idEl : null);
    if (!mc) return null;
    const quotes = qa(mc, "quote");
    const inQuote = (el) => quotes.some((q) => q.contains(el));
    const previews = qa(mc, "link_preview");
    const skipEl = (el) => quotes.includes(el) || previews.includes(el);
    const pre = qa(mc, "pre_plain").find((n) => !inQuote(n));
    if (pre) r.stamp = pre.getAttribute("data-pre-plain-text");
    // metin: en ust duzey .selectable-text ogeleri (alinti ve baglanti onizlemesi disinda)
    const sel = qa(mc, "selectable_text").filter((n) => !inQuote(n) && !previews.some((p) => p.contains(n)) &&
      !n.parentElement.closest(".selectable-text"));
    r.text = sel.map((n) => textOf(n, skipEl)).filter(Boolean).join("\n");
    const meta = qf(mc, "meta");
    if (meta) r.meta = textOf(meta);
    r.out = isOut(mc, scroller, mc === idEl);
    if (!r.out) {
      const au = qa(rowEl, "author").find((n) => !inQuote(n));
      if (au) r.author = (au.getAttribute("aria-label") || "").replace(/:\s*$/, "").trim() || null;
    }
    if (quotes.length) r.quote = quoteText(quotes[0]);
    r.forwarded = has(mc, "forwarded");
    r.deleted = SEL.deleted.some((s) => mc.querySelector(s));
    // medya (alintidaki gorsel sayilmaz)
    const items = [];
    const add = (kind, el, label) => { items.push({ kind, el, label: label || "" }); r.media.push({ kind, key: null, mime: null, label: label || "" }); };
    // all attachments (issue #34): a thumbnail with a play mark is a video, not a picture
    const looksVideo = (n) => !!state.att && SEL.video.some((s) => n.matches(s) || n.querySelector(s));
    for (const t of qa(mc, "image_thumb").filter((n) => !inQuote(n))) add(looksVideo(t) ? "video" : "image", t);
    for (const g of qa(mc, "gif_thumb").filter((n) => !inQuote(n) && !items.some((i) => i.el.contains(n) || n.contains(i.el)))) add("gif", g);
    // a video of an album has no thumbnail (issue #44); after the pictures and gifs, whose places and file names stay
    for (const v of qa(mc, "album_video").filter((n) => !inQuote(n) && !items.some((i) => i.el.contains(n) || n.contains(i.el)))) add("video", v);
    for (const d of qa(mc, "document").filter((n) => !inQuote(n))) add("document", d, (d.getAttribute("title") || "").trim());
    if (!items.length) {
      const v = qa(mc, "video").find((n) => !inQuote(n));
      if (v) add("video", v);
      else { const a = qa(mc, "audio").find((n) => !inQuote(n)); if (a) add("audio", a); }
    }
    if (!items.length) { // sticker [U]: the one loaded picture of a bubble that is none of the kinds above
      const s = qa(mc, "image_blob").filter((n) => !inQuote(n) && !previews.some((p) => p.contains(n))).pop();     // the last: see blobOf
      if (s && state.att) add("sticker", s);
      else if (s) r.sticker = true;   // collected only with attachments (issue #34)
    }
    const more = qf(mc, "album_more");
    if (more && items.length && !inQuote(more)) addHidden(r, more);
    if (state.att) for (const m of r.media) { const e = extOf(m.label); if (e) m.ext = e; }
    if (notRead(r) || r.out === null) r.kinds = kindsOf(rowEl, idEl);   // a row that may be counted as unread (a pending one: out is null)
    return { row: r, items };
  }

  // ------------------------------------------------------------------ what a downloaded file is (issue #39)
  const extOf = (label) => { const e = /\.([a-z0-9]{1,5})(?![a-z0-9])[^.]*$/i.exec(label); return e ? e[1].toLowerCase() : ""; };
  /** The type the page shows for a document: the extension in its name, else the word of its icon; "" when it shows none. */
  function typeShown(item) {
    const icon = qf(item.el, "document_icon");
    const word = icon && /^document-([a-z0-9]+)-icon$/i.exec(icon.getAttribute("data-icon"));
    return extOf(item.label) || (word ? word[1].toLowerCase() : "");
  }
  /** The format the first bytes of a file say, "" when they say nothing. */
  function formatOf(u) {
    const at = (i, s) => [...s].every((c, j) => u[i + j] === c.charCodeAt(0));
    if (at(0, "%PDF")) return "pdf";
    if (at(0, "PK\x03\x04") || at(0, "PK\x05\x06")) return "zip";
    if (at(0, "\xd0\xcf\x11\xe0")) return "ole";          // office files before docx, and those with a password
    if (at(0, "Rar!")) return "rar";
    if (at(0, "7z\xbc\xaf")) return "7z";
    if (at(0, "\x1f\x8b\x08")) return "gz";
    if (at(0, "OggS")) return "ogg";
    if (at(4, "ftyp")) return at(8, "M4A ") || at(8, "M4B ") ? "m4a" : ["hei", "hev", "mif1", "msf1", "avi"].some((b) => at(8, b)) ? "heic" : "mp4";
    if (u[0] === 0 && (at(4, "moov") || at(4, "mdat") || at(4, "wide"))) return "mp4";      // old QuickTime
    if (at(0, "\x1a\x45\xdf\xa3")) return "webm";
    if (at(0, "RIFF")) return at(8, "WEBP") ? "webp" : at(8, "WAVE") ? "wav" : at(8, "AVI ") ? "avi" : "";
    if (at(0, "\xff\xd8\xff")) return "jpeg";
    if (at(0, "\x89PNG")) return "png";
    if (at(0, "GIF8")) return "gif";
    if (at(0, "ID3")) return "mp3";
    if (at(0, "#!AMR")) return "amr";
    if (at(0, "fLaC")) return "flac";
    if (at(0, "\xff\xf1") || at(0, "\xff\xf9")) return "aac";
    // an MPEG audio frame without a tag (FF FE is the mark of a UTF-16 text)
    const mpeg = u[0] === 0xff && (u[1] & 0xe0) === 0xe0 && u[1] !== 0xfe && (u[1] & 0x18) !== 0x08 && (u[1] & 0x06) !== 0 && (u[2] & 0xf0) !== 0xf0 && (u[2] & 0x0c) !== 0x0c;
    return mpeg ? "mp3" : "";
  }
  const SOUND = ["ogg", "mp3", "m4a", "mp4", "aac", "amr", "wav", "flac", "webm"];
  const MOVIE = ["mp4", "webm", "avi"];
  const PICTURE = ["jpeg", "png", "webp", "gif", "heic"];
  // awaited kind -> [the formats that fit, the declared types (before the '/') that go with them]
  const FITS = { audio: [SOUND, ["audio"]], video: [MOVIE, ["video"]], gif: [MOVIE.concat("gif"), ["video", "image"]],
    image: [PICTURE, ["image"]], sticker: [PICTURE, ["image"]] };
  // the type the page shows for a document -> the formats such a file can have; a type not listed here is not checked
  const DOC_FITS = [["pdf", ["pdf"]], ["doc docx xls xlsx xlsm ppt pptx odt ods odp", ["zip", "ole"]], ["zip apk jar epub", ["zip"]],
    ["rar", ["rar"]], ["7z", ["7z"]], ["gz", ["gz"]], ["jpg jpeg png webp gif heic", PICTURE],
    ["mp3 m4a aac ogg opus wav amr flac mp4 m4v mov 3gp mkv webm avi", SOUND.concat("avi")], ["txt csv vcf", []]];
  /** Can a downloaded file be the attachment that is waited for? The first bytes (head) decide over the declared mime.
   * type: what the page shows as the type of an awaited document (typeShown). A document can be a picture, a video or a
   * sound, so only a clear mismatch with that type refuses it. Of the other kinds, bytes that say nothing need a mime
   * of that kind. */
  function fitsKind(kind, type, mime, head) {
    const format = formatOf(head);
    if (kind === "document") {
      const row = DOC_FITS.find(([types]) => types.split(" ").includes(type));
      return !format || !row || row[1].includes(format);
    }
    const [formats, majors] = FITS[kind];
    const major = String(mime || "").split("/")[0].toLowerCase();
    if (!format) return majors.includes(major);
    if (!formats.includes(format)) return false;
    // mp4 and webm hold a sound as well as a video: there the declared type tells them apart
    return !((format === "mp4" || format === "webm") && (major === "audio" || major === "video") && !majors.includes(major));
  }

  // ------------------------------------------------------------------ medya
  const readDataUrl = (b) => new Promise((res, rej) => {
    const fr = new FileReader();
    fr.onload = () => res(fr.result);
    fr.onerror = () => rej(fr.error);
    fr.readAsDataURL(b);
  });
  // Base64'e PARCA PARCA cevir (3'un kati bayt = birlestirilince gecerli base64): tek seferde 80 MB'lik dataURL + slice kopyalari
  // (~5x bellek) yerine en fazla 3 MB'lik dilimler; her dilim arasinda olay dongusune birakir. Ardisik calisir (bir kerede tek blob).
  async function blobToB64(b) {
    const CH = 3 * 1024 * 1024, out = [];
    for (let o = 0; o < b.size; o += CH) {
      const d = await readDataUrl(b.slice(o, o + CH));
      out.push(d.slice(d.indexOf(",") + 1));
      await yieldNow();
    }
    return out.join("");
  }
  // key -> Blob: big files of the messages a "new" reply returned, until the caller has read them. On the window: every round injects
  // this script anew, and the files of a round that was cut off must go with the next one.
  const bigFiles = window.__waBigFiles || (window.__waBigFiles = new Map());
  /** One piece of a big file as base64; null when there is no such file. end: the caller has it all, the page lets it go. */
  async function bigPiece(key, from, bytes, end) {
    const b = bigFiles.get(key);
    if (end) bigFiles.delete(key);
    return b && !end ? blobToB64(b.slice(from, from + bytes)) : null;
  }
  /** A progressive JPEG that ends before its last scans: the rough preview of a fresh picture (issue #52) is only the first one [V].
   * Its last scan leaves low bits open (Al, the last half byte of the scan header); in a whole picture that is 0. */
  function unfinished(u) {
    let progressive = false, low = 0;
    if (u[0] !== 0xff || u[1] !== 0xd8) return false;
    for (let i = 2; i + 3 < u.length;) {
      const c = u[i + 1];
      if (u[i] !== 0xff || c === 0 || c === 0xff || (c >= 0xd0 && c <= 0xd7)) { i += u[i] === 0xff && c !== 0xff ? 2 : 1; continue; }     // the data of a scan
      if (c === 0xd9) break;
      const len = (u[i + 2] << 8) | u[i + 3];
      if (c === 0xc2) progressive = true;
      if (c === 0xda) low = u[i + 1 + len] & 15;
      i += 2 + len;
    }
    return progressive && low > 0;
  }
  /** picture: a photo of the page or the viewer, not a file somebody sent: that one is kept as it is.
   * fits(mime, first bytes): asked before anything is kept of the file; false -> {misfit: true}. */
  async function fetchBlob(url, picture, fits) {
    try {
      const resp = await fetch(url);
      const b = await resp.blob();
      if (fits && !fits(b.type || "", new Uint8Array(await b.slice(0, 16).arrayBuffer()))) return { misfit: true };
      if (picture && unfinished(new Uint8Array(await b.arrayBuffer()))) return null;
      if (state.att && (b.size > state.att.maxBytes || state.att.held + b.size > state.att.total)) return { skip: "too_large" };
      const big = !!state.att && state.att.big;
      if (b.size > BLOB_MAX && !big) return null;
      if (state.att) state.att.held += b.size;
      if (big && b.size > BIG_MIN) return { mime: b.type || "", blob: b, size: b.size };
      return { mime: b.type || "", b64: await blobToB64(b), size: b.size };
    } catch (e) { return null; }
  }

  // A fresh picture is built up from several img elements, all blobs of the full width and height, and none is taken out again
  // [V] (issue #52): a rough preview first, the picture last. So only the last one counts, and none while the tile is loading.
  const lastPic = (imgs, width) => { const i = imgs[imgs.length - 1]; return i && i.src.startsWith("blob:") && i.complete && i.naturalWidth > width ? i : null; };
  const blobOf = (el) => (qf(el, "media_pending") || qf(el, "download_btn") ? null : lastPic(qa(el, "image_blob"), 64));
  /** The picture the viewer shows, by the same rule | null. */
  const viewerPic = (v) => (qf(v, "media_pending") ? null : lastPic(qa(v, "viewer_img"), 200));

  /** A video in the viewer starts by itself, with sound [V]. Until the returned function is called, every video element of the
   * page is muted as soon as it is there, and again when it starts or is unmuted. */
  function muteVideos() {
    const mute = (el) => { if (el instanceof HTMLVideoElement && !el.muted) el.muted = true; };
    const on = (e) => mute(e.target), events = ["loadstart", "play", "playing", "volumechange"];      // they do not bubble: capture
    const added = new MutationObserver(() => document.querySelectorAll("video").forEach(mute));
    events.forEach((t) => document.addEventListener(t, on, true));
    added.observe(document.body, { childList: true, subtree: true });
    return () => { added.disconnect(); events.forEach((t) => document.removeEventListener(t, on, true)); };
  }
  /** The one way into the viewer: click the tile, run fn while the viewer is open, close it on every way out. A viewer that was
   * open before is not ours: it is closed first; when it does not close, nothing is taken (null). */
  async function inViewer(el, waitMs, fn) {
    if (qf(document, "viewer")) await closeViewer();
    if (stopRequested || qf(document, "viewer")) return null;
    const from = Date.now();
    let open = false;
    const unmute = muteVideos();
    try {
      click(el);
      while (!(open = !!qf(document, "viewer")) && !stopRequested && Date.now() < from + waitMs) { await sleep(100); beat(); }
      return open && !stopRequested ? await fn() : null;
    } finally {
      while (!open && stopRequested && !qf(document, "viewer") && Date.now() < from + 1500) await sleep(50);   // Stop right after the click: it may still come
      await closeViewer();
      unmute();
    }
  }
  /** The one picture (gif, video) of a message that is not loaded: the viewer loads it. Only for a message with a single one: of
   * an album the viewer may show another picture than that of the tile (readAlbum). */
  async function viewerFetch(thumbEl, kind) {
    return inViewer(thumbEl, Math.max(400, 9000 * state.pace), async () => {
      let last = null;
      for (const end = Date.now() + Math.max(1500, 9000 * state.pace); Date.now() < end && !stopRequested; await sleep(200)) {
        const v = qf(document, "viewer"), c = viewerCount(null);
        if (!v || (c && c.at !== 1)) return null;    // an album after all, and not at its first picture
        const got = kind === "image" ? viewerPic(v) : qa(v, "viewer_video").find((x) => x.src);
        if (got && got.src.startsWith("blob:") && (kind !== "image" || got.src === last)) return fetchBlob(got.src, kind === "image");     // a picture: the same in two looks
        last = got && got.src;
      }
      return null;
    });
  }
  /** Close the viewer with its own button; Escape only without one, and once: an Escape while nothing is open (the viewer may be on
   * its way out) closes the chat [V, seen once] (issue #46). Then wait until it is gone. */
  async function closeViewer() {
    const v = qf(document, "viewer");
    if (!v) return;
    if (!viewerPress("viewer_close")) {
      for (const t of ["keydown", "keyup"]) v.dispatchEvent(new KeyboardEvent(t, { key: "Escape", code: "Escape", keyCode: 27, which: 27, bubbles: true, cancelable: true }));
    }
    const end = Date.now() + 3000;
    await sleep(500);
    while (qf(document, "viewer") && Date.now() < end) await sleep(100);
  }

  /** Bir satirin tek medya ogesini kaydet -> {mime, b64} | null (henuz hazir degil / indirilemedi). */
  // Indirme dugmesine tiklayinca blob gelmeyen medya (sunucudan silinmis / telefon gerekli): bir daha denenmez
  // (yoksa her deneme ~15 sn kaybettirir ve eski bir sohbette saatler surer).
  const dead = new Set();
  const lateOf = (kind) => state.att.late[kind] || 0;      // waits in vain, per kind
  /** Press the download button of a thumbnail and wait until it is gone -> the item with its new element | null. */
  async function loadThumb(item, button) {
    const rowEl = item.el.closest(SEL.row[0]);
    const idEl = rowEl && rowEl.querySelector("[" + SEL.row_id_attr + "]");
    const rid = idEl ? idEl.getAttribute(SEL.row_id_attr) : null;
    const sel = rowEl && ["image_thumb", "gif_thumb", "video"].find((s) => qa(rowEl, s).includes(item.el));
    const idx = sel ? qa(rowEl, sel).indexOf(item.el) : -1;
    if (lateOf(item.kind) >= 3) { item.why = "given_up"; return null; }   // three waits in vain for this kind: no more
    click(button);
    for (const end = Date.now() + state.att.waitMs; Date.now() < end;) {
      await sleep(250);
      const e2 = rid && document.querySelector("[" + SEL.row_id_attr + '="' + CSS.escape(rid) + '"]');
      const r2 = e2 && e2.closest(SEL.row[0]);
      const el = item.el.isConnected ? item.el : (r2 && idx >= 0 ? qa(r2, sel)[idx] : null);   // the page draws it anew
      if (el && !qf(el, "download_btn")) return Object.assign({}, item, { el });
    }
    state.att.late[item.kind] = lateOf(item.kind) + 1;
    item.why = "never_came";
    return null;
  }
  // readyOnly: a picture only if it is there already (nothing is clicked, opened or waited for). Attachments of other
  // kinds take no notice of it: their download is started once, then the key is dead.
  async function saveItem(item, scroller, allowViewer, key, alone, readyOnly) {
    if (state.att && item.kind !== "image") {
      // already loaded: take the blob; else WhatsApp's own Download item. Nothing is opened or played (a played voice
      // message tells its sender). The menu belongs to the message: with several attachments it is not used.
      // (a picture inside a document or video is its preview, not the file)
      const el = [item.el, ...item.el.querySelectorAll("*")].find((n) => String(n.src || "").startsWith("blob:") && (n.tagName !== "IMG" || item.kind === "sticker"));
      if (el) return fetchBlob(el.src);
      // one of several: the menu belongs to the message; a video of an album is read in the viewer (readAlbums)
      if (!alone && item.kind === "video") return null;
      if (key && dead.has(key)) return null;
      // a video that is not on this computer yet: its download button first (as for a photo), then the file as above
      const asked = item, button = item.kind !== "document" && qf(item.el, "download_btn");
      if (button) {
        item = await loadThumb(item, button);
        const v = item && [item.el, ...item.el.querySelectorAll("*")].find((n) => n.tagName !== "IMG" && String(n.src || "").startsWith("blob:"));
        if (v) return fetchBlob(v.src);
      }
      let res = item && alone ? await menuFetch(item) : null;
      for (let i = 0; button && res && res.skip === "not_on_server" && i < 3; i++) { await sleep(2000); res = await menuFetch(item); }  // still loading
      if (key && !res && (item || asked).why) state.att.why.set(key, (item || asked).why);
      if (key && (!res || res.skip)) dead.add(key);
      return res;
    }
    if (item.kind === "image") {
      const b = blobOf(item.el);
      if (b) return fetchBlob(b.src, true);
      // a dead one is not clicked again; a picture that arrives late is still read above
      if (readyOnly || (key && dead.has(key)) || qf(item.el, "media_pending")) return null;     // on its way: the second look waits for it
      const dl = qf(item.el, "download_btn");
      if (dl) {
        // Tiklayinca WhatsApp kucuk resim ogesini yeniden olusturur (eski oge DOM'dan duser): satiri kimlikle, ogeyi sirayla yeniden bul.
        const rowEl = item.el.closest(SEL.row[0]);
        const idEl = rowEl && rowEl.querySelector("[" + SEL.row_id_attr + "]");
        const rid = idEl ? idEl.getAttribute(SEL.row_id_attr) : null;
        const idx = rowEl ? qa(rowEl, "image_thumb").indexOf(item.el) : -1;
        click(dl);
        // blob normalde ~1 sn'de gelir; sure pace'ten bagimsiz (ag beklemesi). Issue #48: the arrow back after a spinner, with no
        // picture, is WhatsApp giving up; a spinner that still runs after the wait is left to the second look.
        const until = Date.now() + 4000;
        let spun = false;
        while (Date.now() < until) {
          await sleep(250);
          let th = item.el.isConnected ? item.el : null;
          if (!th && rid && idx >= 0) {
            const e2 = document.querySelector("[" + SEL.row_id_attr + '="' + CSS.escape(rid) + '"]');
            const r2 = e2 && e2.closest(SEL.row[0]);
            th = r2 ? qa(r2, "image_thumb")[idx] || null : null;
          }
          const b2 = th && blobOf(th);
          if (b2) return fetchBlob(b2.src, true);
          if (!th) continue;                                       // the page draws the tile anew: look again
          if (qf(th, "media_pending")) spun = true;
          else if (spun && qf(th, "download_btn")) { if (state.att && key) state.att.why.set(key, "not_available"); break; }
          else spun = false;
        }
        if (key) dead.add(key);
        return null;
      }
      return allowViewer && alone ? viewerFetch(item.el, "image") : null;   // several: readAlbums, by the viewer's counter
    }
    if (item.kind === "gif" || item.kind === "video") {
      const el = item.el.matches("video") ? item.el : item.el.querySelector("video[src^='blob:']");
      if (el && el.src && el.src.startsWith("blob:")) return fetchBlob(el.src);
      return allowViewer && alone ? viewerFetch(item.el, item.kind) : null;
    }
    if (item.kind === "audio") {
      const el = item.el.matches("audio") ? item.el : item.el.querySelector("audio[src^='blob:']");
      if (el && el.src && el.src.startsWith("blob:")) return fetchBlob(el.src);
    }
    return null; // belge: indirilmez (tarayici indirmesi tetiklenir); yer tutucu satir yazilir
  }

  // Belge, ses, video (issue #34): balona tiklamak belgeyi indirmez [V]; WhatsApp Web'in kendi yolu satirin baglam
  // menusundeki "Indir" ogesidir [V: belge; U: ses, video]. YALNIZ metni tam "Indir"/"Download" olan oge tiklanir (Sil vb. asla).
  // Sayfa blob'lu bir <a download> tiklar: bu tiklama yakalanir (tarayici indirmesi baslamaz, dosya diske ham adiyla inmez).
  // The state is on window, one per page: another injection of this file shares it. run: the run that reads attachments
  // now {want(name), take(url)}; owed: downloads that were started and did not come in time {kind, label, until}. Which of
  // them a late file is cannot be told for certain, so while anything is owed every file is held back, also after the run
  // and also one the owner asks for; an entry ends only by its time, then the hook goes.
  const DOWNLOAD_ITEM_RE = /^(\u0130ndir|Indir|Download)$/i;
  const OWED_MS = 600000;
  const owedNow = (D) => (D.owed = D.owed.filter((o) => o.until > Date.now()));
  const fileName = (s) => String(s || "").replace(/[\\/:*?"<>|~]/g, "_");       // a browser or page may replace these in a file name
  const names = (label, name) => !!name && fileName(label).includes(fileName(name));
  function hookDownloads() {
    const D = window.__waHeldFiles || (window.__waHeldFiles = { run: null, owed: [], off: null });
    if (D.run) throw ownErr("attachments: another run is still active");
    const me = D.run = { waiting: null };
    if (!D.off) {
      const proto = HTMLAnchorElement.prototype, click0 = proto.click, dispatch0 = proto.dispatchEvent;
      const grab = (a) => {
        if (!a.hasAttribute("download") || !String(a.href).startsWith("blob:")) return false;
        const name = a.getAttribute("download") || "", w = D.run && D.run.waiting;
        if (w && w.want(name)) { w.take(name, a.href); return true; }      // the slot stays open: menuFetch closes it
        return !!D.run || owedNow(D).length > 0;
      };
      proto.click = function () { if (!grab(this)) return click0.apply(this, arguments); };
      proto.dispatchEvent = function (ev) { return ev && ev.type === "click" && grab(this) ? true : dispatch0.apply(this, arguments); };
      D.off = () => { proto.click = click0; proto.dispatchEvent = dispatch0; D.off = null; };
    }
    const release = () => {
      if (D.run || !D.off) return;
      if (owedNow(D).length) setTimeout(release, 5000); else D.off();
    };
    return () => { if (D.run === me) D.run = null; release(); };
  }
  const menuOpen = () => qa(document, "menu_item").length > 0;
  // Escape only while a menu is open: with nothing open it closes the chat [V, seen once] (issue #46)
  const escape = () => { if (menuOpen()) document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, which: 27, bubbles: true })); };
  /** The words of a menu entry without the name its icon carries (<svg><title>, "ic-download") [V]. */
  function words(el) {
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let s = "";
    while (walk.nextNode()) if (!walk.currentNode.parentElement.closest("svg")) s += walk.currentNode.data;
    return s.trim();
  }
  /** -> the file | {skip} | null; then item.why says at which step it ended (collect.failed: counts only). */
  async function menuFetch(item) {
    item.why = "given_up";
    const rowEl = item.el.closest(SEL.row[0]);
    const D = window.__waHeldFiles;
    if (!rowEl || !D || !D.run || lateOf(item.kind) >= 3) return null;
    // after a download that never came, a late file could be taken for this one: only a document can be told by its name
    const named = (o) => o.kind === "document" && !!o.label;
    if (owedNow(D).length && !(named(item) && D.owed.every((o) => o.kind !== "document" || (named(o) && o.label !== item.label)))) { item.why = "held_back"; return null; }
    const mc = qf(rowEl, "container") || rowEl;
    const wait = async (ms, fn) => { for (const end = Date.now() + ms; Date.now() < end;) { const x = fn(); if (x) return x; await sleep(150); } return null; };
    if (state.att.lateMenu) { escape(); await wait(1000, () => !menuOpen()); }   // one that opened after its wait: of another message
    state.att.lateMenu = false;
    const btn = await wait(2500, () => { // the arrow exists only while the mouse is over the message
      for (const t of ["pointerover", "mouseover", "pointermove", "mousemove"]) mc.dispatchEvent(new MouseEvent(t, { bubbles: true, view: window, relatedTarget: document.body }));
      return qf(rowEl, "msg_menu_btn");
    });
    item.why = "no_menu";
    if (!btn) return null;
    click(btn);
    if (!await wait(3000, menuOpen)) { state.att.lateMenu = true; return null; }
    const dl = await wait(600, () => qa(document, "menu_item").find((li) => DOWNLOAD_ITEM_RE.test(words(li))));
    if (!dl) { escape(); return { skip: "not_on_server" }; } // the menu is there and offers no download
    const mine = D.run, type = typeShown(item), taken = [];
    let misfit = false;
    const came = new Promise((res) => {
      mine.waiting = {
        want: (name) => !(named(item) && name && !names(item.label, name)) && !(D.owed.length && (!name || D.owed.some((o) => named(o) && names(o.label, name)))),
        // Read at once: the page revokes the address. A file of another kind (one the user downloads by hand, issue #39) is
        // dropped and the wait goes on; it ends as soon as a file fits, before that one is read to its end. A document that
        // comes under its own name is the awaited one, whatever it holds: files with a wrong extension are common.
        take: (name, url) => {
          let p = null;
          const end = () => res({ name, p });
          p = fetchBlob(url, false, (mime, head) => ((named(item) && name) || fitsKind(item.kind, type, mime, head)) && (end(), true));
          taken.push({ name, p });
          p.then((r) => { if (r && r.misfit) misfit = true; else end(); });
        },
      };
    });
    click(dl);                                                         // once: a second click would bring a second file
    let got = await Promise.race([came, sleep(state.att.waitMs).then(() => null)]);
    mine.waiting = null;
    for (const x of got ? [] : taken) if (!((await x.p) || {}).misfit) { got = x; break; }     // it came in time and was still being read
    item.why = got ? "not_read" : misfit ? "wrong_kind" : "never_came";
    if (got) {
      const r = await got.p;
      const e = /\.([a-z0-9]{1,5})$/i.exec(got.name);
      return r ? Object.assign(r, e ? { ext: e[1].toLowerCase() } : {}) : null;
    }
    D.owed.push({ kind: item.kind, label: item.label || "", until: Date.now() + OWED_MS });
    state.att.late[item.kind] = lateOf(item.kind) + 1;
    escape();
    return null;
  }

  // ------------------------------------------------------------------ muhur (issue #21)
  // wa2md-seal-2 (Python karsiligi: wa_web.seal / wa_web.unseal; ayni belirtim, bilinen cevap testi ikisini karsilastirir):
  //   kEnc = HMAC(K, "wa2md-seal-2 enc"), kMac = HMAC(K, "wa2md-seal-2 mac"); blok i = HMAC(kEnc, nonce16 || be32(i));
  //   ct = utf8(JSON) XOR anahtar akisi; tag = HMAC(kMac, "wa2md-seal-2\0" || kid || "\0" || aad || "\0" || nonce || ct).
  //   aad = session \0 parca no \0 final(0|1) \0 snapshot(0|1) \0 medya parcalari (virgullu) = parca basliginin dogrulanan
  //   alanlari (wa_web.header_aad): eski bir ara kayit basligi degistirilerek "tam" parca gibi acilamaz. Son parcada
  //   runChats (kosuda baslayan sohbet sayisi) varsa \0 runChats eklenir; yoksa eklenmez (runChats'siz eski parcalar acilir).
  const utf8 = new TextEncoder();
  const unhex = (h) => new Uint8Array(String(h).match(/../g).map((x) => parseInt(x, 16)));
  function b64of(u8) {
    let s = "";
    for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000));
    return btoa(s);
  }
  const hmacKey = (raw) => crypto.subtle.importKey("raw", raw, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const hmac = async (key, data) => new Uint8Array(await crypto.subtle.sign("HMAC", key, data));
  function headerAad(part) {
    const a = [part.session, part.part, part.final ? 1 : 0, part.snapshot ? 1 : 0, (part.mediaParts || []).join(",")];
    if (part.runChats != null) a.push(part.runChats);
    return a.join("\0");
  }
  async function seal(obj, cfg, nonce, aad) {
    const master = await hmacKey(unhex(cfg.key));
    const kEnc = await hmacKey(await hmac(master, utf8.encode("wa2md-seal-2 enc")));
    const kMac = await hmacKey(await hmac(master, utf8.encode("wa2md-seal-2 mac")));
    const iv = nonce ? Uint8Array.from(nonce) : crypto.getRandomValues(new Uint8Array(16));
    const pt = utf8.encode(JSON.stringify(obj));
    const ct = new Uint8Array(pt.length);
    const blocks = Math.ceil(pt.length / 32), BATCH = 2048;
    for (let b0 = 0; b0 < blocks; b0 += BATCH) {
      const jobs = [];
      for (let b = b0; b < Math.min(blocks, b0 + BATCH); b++) {
        const ctr = new Uint8Array(20);
        ctr.set(iv);
        new DataView(ctr.buffer).setUint32(16, b);
        jobs.push(hmac(kEnc, ctr));
      }
      (await Promise.all(jobs)).forEach((ks, j) => {
        const off = (b0 + j) * 32;
        for (let i = 0; i < 32 && off + i < pt.length; i++) ct[off + i] = pt[off + i] ^ ks[i];
      });
      await yieldNow();
    }
    const head = utf8.encode("wa2md-seal-2\0" + cfg.kid + "\0" + (aad || "") + "\0");
    const macIn = new Uint8Array(head.length + iv.length + ct.length);
    macIn.set(head); macIn.set(iv, head.length); macIn.set(ct, head.length + iv.length);
    return { alg: "wa2md-seal-2", kid: cfg.kid, nonce: b64of(iv), ct: b64of(ct), tag: b64of(await hmac(kMac, macIn)) };
  }

  // ------------------------------------------------------------------ mask mode: the core in the page (issue #26)
  // The ONE loader of wa2md_core.wasm for a browser. The module imports nothing and exports `memory` and the C ABI of
  // core/src/lib.rs: wa2md_alloc(len) -> ptr, wa2md_free(ptr, len), wa2md_call(ptr, len) -> (ptr << 32 | len) as i64;
  // requests and replies are UTF-8 JSON (core/tests/wasm_smoke.py drives the same ABI under wasmtime). No eval, no
  // new Function, no network: the caller hands in the bytes. The page needs 'wasm-unsafe-eval' in its script-src (WhatsApp
  // Web has it). `call` throws when the core reports an error (fixed texts, no row content) or traps; after a trap the
  // instance is unusable. A lone surrogate in a string becomes U+FFFD (TextEncoder).
  function coreBytes(c) {
    if (typeof c === "string") {
      const bin = atob(c), u8 = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
      return u8;
    }
    return c instanceof ArrayBuffer ? new Uint8Array(c) : c;
  }
  async function loadCore(bytes) {
    const { instance } = await WebAssembly.instantiate(coreBytes(bytes), {});
    const x = instance.exports;
    const enc = new TextEncoder();
    const dec = new TextDecoder("utf-8", { fatal: true });
    let dead = false;
    function call(obj) {
      if (dead) throw new Error("wa2md core: instance is unusable after a trap");
      const req = enc.encode(JSON.stringify(obj));
      let text;
      try {
        const ptr = x.wa2md_alloc(req.length);
        // take the view after the allocation: growing the memory detaches older views
        new Uint8Array(x.memory.buffer, ptr, req.length).set(req);
        const packed = BigInt.asUintN(64, x.wa2md_call(ptr, req.length));
        x.wa2md_free(ptr, req.length);
        const rptr = Number(packed >> 32n);
        const rlen = Number(packed & 0xffffffffn);
        text = dec.decode(new Uint8Array(x.memory.buffer, rptr, rlen));
        x.wa2md_free(rptr, rlen);
      } catch (e) {
        dead = true;
        throw new Error("wa2md core: stopped (" + (e && e.name || "Error") + ")");
      }
      const reply = JSON.parse(text);
      if (reply && typeof reply.error === "string") throw new Error("wa2md core: " + reply.error);
      return reply;
    }
    return { call };
  }
  /** The tab_round request of one chat: a boundary (incremental round) or, without one, the selection of `import`. */
  function maskRequest(mask, title, rows, opts, chatNo, gaps) {
    const q = { op: "tab_round", rows, chat: title, today: mask.today || new Date().toLocaleDateString("sv-SE"),
      lang: mask.lang || LANG, packs: mask.packs || null, extra: mask.extra || null, chat_no: chatNo, gaps,
      transcripts: mask.transcripts || null,
      opts: { media: !opts.noMedia || rows.some((r) => r.album), attachments: !!state.att, regex_steps: mask.regexSteps || null } };   // null: the core's budget for a tab round
    if (mask.boundary) q.boundary = mask.boundary;
    else q.select = { from: opts.from || null, to: opts.to || null, max: opts.max || null };
    return q;
  }
  // An error text that may leave the page in mask mode: the collector's own fixed texts and the core's fixed texts; of
  // anything else (a browser exception whose message could quote page content) only the type name.
  let maskMode = false;
  const OWN_ERR = new Set();
  const ownErr = (text) => { OWN_ERR.add(text); return new Error(text); };
  function errText(e) {
    const m = String(e && e.message || e);
    if (!maskMode) return m;
    return OWN_ERR.has(m) || m.startsWith("wa2md core: ") ? m : (e && e.name) || "Error";
  }

  // ------------------------------------------------------------------ paketleme
  // run: {asked, index, started} of the whole run (run()); the final part of a sealed chat carries runChats = the number of
  // chats the run started (known once no further chat will start: stop pressed or the last requested chat), else the number
  // requested (an upper bound). `import` uses it to know when every session of the run is imported (issue #21).
  // maskFn (mask mode, issue #26): rows -> the core's tab_round reply. With it the row parts (checkpoint, final) carry that
  // reply under `round` and neither rows nor the chat name; the file name says "masked". Media is HELD in the page in this
  // mode: no media part is emitted before the final round has answered "new" (its leak check passed), and then only the
  // media that the returned messages reference (`mf`). A round that ends as leak, mismatch or none, an error or a closed
  // tab emits no media at all; a checkpoint carries none either (page memory holds the chat's media until the end).
  function makeBundler(emit, chat, maxPartMb, sealCfg, run, maskFn, factsFn) {
    const session = Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
    // muhurlu pakette dosya adinda da sohbet adi yok
    const slug = maskFn ? "masked" : sealCfg ? "sealed" : (fold(chat).replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 24) || "sohbet");
    let n = 0, buf = [], size = 0, this_reply = null;
    const mediaParts = []; // medya tasiyan parca numaralari: snapshot/final yalniz bunlara dayanir (eski ara kayitlar gerekmez)
    const limit = maxPartMb * 1024 * 1024;
    // mask mode: a later pass over more rows never finds fewer new messages (issue #36); if it does, the round is refused
    let mostNew = 0;
    const complete = (reply) => {
      const n1 = (reply && reply.n_dated) || 0;   // messages with a stamp of their own: the others can move to another day
      if (n1 < mostNew && (reply.state === "new" || reply.state === "none")) {
        return { state: "mismatch", reason: "shrunk", n_new: reply.n_new, n_dated: n1, n_before: mostNew, boundary_kind: reply.boundary_kind, collected: reply.collected, last_iso: reply.last_iso };
      }
      if (!(reply && reply.reason && reply.reason !== "count")) mostNew = Math.max(mostNew, n1);   // the count of a pass with a gap says nothing
      return reply;
    };
    const emitPart = async (part) => {
      n += 1;
      if (part.media && part.media.length) mediaParts.push(n);
      const name = `wa-bundle-${slug}-${session}-${String(n).padStart(3, "0")}.json`;
      let body = Object.assign({}, part, part.rows ? { mediaParts: mediaParts.slice() } : {});
      if (n === 1 && run) run.started += 1;   // the chat has a session from its first part on
      if (maskFn) {
        if (body.rows) { // the rows never leave: the core masks them here and only its reply goes into the part
          const rowCount = body.rows.length;
          this_reply = complete(maskFn(body.rows, body.gaps || 0));
          const facts = factsFn ? factsFn(body.rows, this_reply) : { unreadRows: 0, unreadKinds: {}, cutRows: 0, unsureDays: 0 };   // after the round: the core has its language then
          delete body.rows;
          body = Object.assign(body, { masked: true, rowCount, round: this_reply }, facts);
        }
      } else if (sealCfg) { // satirlar + sohbet adi yalniz muhurlu yukte; baslikta ad yok
        if (body.rows) {
          if (body.final && run) body.runChats = stopRequested || run.index >= run.asked ? run.started : run.asked;
          const aad = headerAad(Object.assign({ session, part: n }, body));
          const sealed = await seal({ chat, rows: body.rows }, sealCfg, null, aad);
          delete body.rows;
          body.sealed = sealed;
        }
      } else body = Object.assign({ chat }, body);
      await emit(Object.assign({ format: "wa-web-bundle", version: 2, session, part: n }, body), name);
      return name;
    };
    /** Mask mode, after the final part: the held media of the messages a "new" reply returned, in parts of maxPartMb. */
    const releaseMedia = async (reply) => {
      const held = buf; buf = []; size = 0;
      if (!reply || reply.state !== "new") return;
      const used = new Set();
      for (const m of (reply.chat && reply.chat.msgs) || []) for (const k of m.mf || []) if (k) used.add(k);
      let items = [], sz = 0;
      for (const it of held) {
        if (!used.has(it.key)) continue;
        if (it.blob) { bigFiles.set(it.key, it.blob); items.push({ key: it.key, mime: it.mime, size: it.blob.size }); continue; }
        items.push(it); sz += it.b64.length;
        if (sz >= limit) { await emitPart({ final: false, media: items }); items = []; sz = 0; }
      }
      if (items.length) await emitPart({ final: false, media: items });
    };
    return {
      count: () => n,
      reply: () => this_reply,   // mask mode: the reply of the newest row part
      async addMedia(key, mime, b64, blob) {
        buf.push(blob ? { key, mime, blob } : { key, mime, b64 });
        size += blob ? 0 : b64.length;
        if (size >= limit) await this.flush();
      },
      async flush() {
        if (maskFn || !buf.length) return;   // mask mode: held until the final round answers "new" (releaseMedia)
        const items = buf; buf = []; size = 0;
        await emitPart({ final: false, media: items });
      },
      /** Ara kayit: once medya tamponu (snapshot yalniz yazilmis medyaya dayansin), sonra o ana kadarki tum satirlar. */
      async checkpoint(rows, info) {
        await this.flush();
        return emitPart(Object.assign({ final: false, snapshot: true, rows, media: [] }, info));
      },
      async finish(rows, info) {
        // artakalan medya son parcaya girer: kucuk sohbet = TEK dosya (Chrome ikinci otomatik indirmeyi sorar)
        if (maskFn) {   // the masked reply first, alone; media follows only when that reply is "new"
          await emitPart(Object.assign({ final: true, total: n + 1, rows, media: [] }, info));
          await releaseMedia(this_reply);
          return n;
        }
        const items = buf; buf = []; size = 0;
        const total = n + 1;
        await emitPart(Object.assign({ final: true, total, rows, media: items }, info));
        return total;
      },
    };
  }

  // Chrome, kullanici etkilesimi olmadan ikinci otomatik indirmeyi engeller (adres cubugunda izin sorar). Bu yuzden
  // her paket hem otomatik indirilmeye calisilir hem de sayfada tiklanabilir baglanti olarak gosterilir
  // (kullanici tiklamasi indirmeyi her zaman baslatir). Baglantilar sayfa yenilenene kadar kalir.
  const downloads = (window.__waDownloads = window.__waDownloads || []);
  const running = () => !!(status && status.state === "running");
  /** Toplama surerken: durum satiri (yalniz sayi, ad yok) + "Stop and save" dugmesi; parca yazildikca baglantilar. */
  function renderPanel() {
    let p = document.getElementById("wa-collect-panel");
    if (!p) {
      p = document.createElement("div");
      p.id = "wa-collect-panel";
      p.style.cssText = "position:fixed;top:8px;right:8px;z-index:2147483647;background:#fff;color:#111;border:2px solid #25d366;" +
        "border-radius:8px;padding:10px 12px;font:13px system-ui,sans-serif;max-width:380px;box-shadow:0 2px 12px rgba(0,0,0,.4)";
      document.body.appendChild(p);
    }
    p.textContent = "";
    const h = document.createElement("div");
    h.style.fontWeight = "600";
    if (running()) {
      h.id = "wa-collect-status";
      h.textContent = stopRequested ? T("panel_stopping") : T("panel_running") + (status.messages || 0);
      p.appendChild(h);
      if (!stopRequested) {
        const s = document.createElement("button");
        s.dataset.wa = "stop";
        s.textContent = T("panel_stop");
        s.style.cssText = "margin-top:6px;font-weight:600";
        s.onclick = () => stop();
        p.appendChild(s);
      }
      if (downloads.length) {
        const ph = document.createElement("div");
        ph.style.marginTop = "6px";
        ph.textContent = T("panel_parts");
        p.appendChild(ph);
      }
    } else if (!downloads.length) {
      p.remove(); // bitti ve indirilecek parca yok (CDP yolu ya da hata): panel kalmaz
      return;
    } else {
      h.textContent = T("panel_title");
      p.appendChild(h);
    }
    for (const d of downloads) {
      const a = document.createElement("a");
      a.href = d.url; a.download = d.name;
      a.style.cssText = "display:block;margin-top:6px;color:#075e54;word-break:break-all";
      a.textContent = d.name + " (" + Math.round(d.size / 1024) + " KB)";
      p.appendChild(a);
      // Yedek: Chrome sayfadan indirmeyi engellerse yeni sekmede acilan blob indirme olarak iner (dosya adi rastgele olur;
      // `import` paketi icerigindeki basliktan tanir).
      const b = document.createElement("button");
      b.textContent = T("panel_backup");
      b.style.cssText = "margin-top:2px";
      b.onclick = () => window.open(URL.createObjectURL(d.blob.slice(0, d.blob.size, "application/octet-stream")), "_blank");
      p.appendChild(b);
    }
    if (!running()) {
      const x = document.createElement("button");
      x.textContent = T("panel_close");
      x.style.cssText = "margin-top:8px";
      x.onclick = () => p.remove();
      p.appendChild(x);
    }
  }
  const showCount = (n) => {
    const h = document.getElementById("wa-collect-status");
    if (h && running() && !stopRequested) h.textContent = T("panel_running") + n;
  };

  // Paket JSON'u: tek dev JSON.stringify dizgisi yerine Blob parcalari (medya ogesi basina bir dizgi) -> en yuksek bellek ~yarisi.
  // Cikti, JSON.stringify(part) ile ayni JSON'dur (undefined alanlar atlanir).
  function partBlob(part) {
    const pieces = ["{"];
    let first = true;
    for (const k of Object.keys(part)) {
      if (part[k] === undefined) continue;
      if (!first) pieces.push(",");
      first = false;
      pieces.push(JSON.stringify(k) + ":");
      if (k === "media" && Array.isArray(part.media)) {
        pieces.push("[");
        part.media.forEach((m, i) => { if (i) pieces.push(","); pieces.push(JSON.stringify(m)); });
        pieces.push("]");
      } else pieces.push(JSON.stringify(part[k]));
    }
    pieces.push("}");
    return new Blob(pieces, { type: "application/json" });
  }

  async function downloadEmit(part, name) {
    const blob = partBlob(part);
    const url = URL.createObjectURL(blob);
    downloads.push({ name, url, size: blob.size, blob });
    const a = document.createElement("a");
    a.href = url; a.download = name;
    document.body.appendChild(a); a.click(); a.remove();
    await sleep(1200);
    renderPanel();
    state.log(T("log_bundle") + name + " (" + Math.round(blob.size / 1024) + " KB)" + T("log_bundle_end"));
  }
  function setInput(inp, v) {
    const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    inp.focus();
    d.set.call(inp, v);
    inp.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function listRows() {
    let rows = [];
    for (const s of SEL.chat_list_row) { rows = [...document.querySelectorAll(s)]; if (rows.length) break; }
    return rows.map((el) => {
      let t = null;
      for (const s of SEL.chat_list_title) { t = el.querySelector(s); if (t) break; }
      return { el, title: t ? (t.getAttribute("title") || t.textContent || "").trim() : null };
    }).filter((x) => x.title);
  }

  async function waitReady(timeout = 60000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      if (SEL.chat_list_scroller.some((s) => document.querySelector(s))) return;
      await sleep(500);
    }
    throw ownErr(T("err_list"));
  }

  async function listChats() {
    await waitReady();
    const sc = document.querySelector(SEL.chat_list_scroller[0]);
    const names = [];
    sc.scrollTop = 0;
    await pause();
    for (let stale = 0; stale < 4;) {
      const before = names.length;
      for (const r of listRows()) if (!names.includes(r.title)) names.push(r.title);
      stale = names.length === before ? stale + 1 : 0;
      const top = sc.scrollTop;
      sc.scrollBy({ top: sc.clientHeight * 0.8 });
      await pause(0.3, 0.7);
      if (sc.scrollTop === top) stale += 1;
    }
    sc.scrollTop = 0;
    return names;
  }

  const titleSig = () => listRows().map((r) => r.title).join("\n");
  /** Arama sonuclari oturana kadar bekler: liste imzasi stableMs boyunca degismedi VE yazmadan onceki listeden farkli
   * (ya da 3 sn gecti: sonuc zaten ayniysa/bossa). En fazla maxMs. Sabit 1.8 sn beklemenin yerine. */
  async function settleSearch(before, maxMs = 8000, stableMs = 500, minMs = 900) {
    const t0 = Date.now();
    let sig = null, since = t0;
    while (Date.now() - t0 < maxMs) {
      await sleep(150);
      beat();
      const cur = titleSig();
      if (cur !== sig) { sig = cur; since = Date.now(); }
      const age = Date.now() - t0;
      if (age >= minMs && Date.now() - since >= stableMs && (cur !== before || age >= 3000)) return true;
    }
    return false;
  }

  async function openChat(query) {
    await waitReady();
    const inp = qf(document, "search_input");
    if (!inp) throw ownErr(T("err_search"));
    try {
      let pick = { status: "none" };
      let rows = [];
      for (let attempt = 0; attempt < 2; attempt++) {
        if (attempt) { setInput(inp, ""); await sleep(800); }
        const before = titleSig();
        // 2. denemede emoji/fazla bosluk atilmis sorgu (WhatsApp aramasi bunlarda takilabilir)
        const typed = attempt ? (String(query).replace(STRIP_RE, "").replace(/\s+/g, " ").trim() || query) : query;
        setInput(inp, typed); // arama kutusuna yazmak serbest; mesaj kutusuna asla yazilmaz
        await settleSearch(before);
        rows = listRows();
        pick = pickChat(query, rows.map((r) => r.title));
        if (pick.status !== "none") break;
      }
      if (pick.status !== "ok") return pick;
      const row = rows.find((r) => r.title === pick.title);
      let cell = null; // tiklanacak oge: baslik span'i (dogrulandi); yoksa hucre/satir
      for (const t of SEL.chat_list_title) { cell = row.el.querySelector(t); if (cell) break; }
      cell = cell || qf(row.el, "chat_list_cell") || row.el;
      const want = normName(pick.title), wantSq = squash(pick.title);
      const headerMatches = () => SEL.header_title.some((s) => [...document.querySelectorAll(s)].some((h) => {
        const n = normName(h.textContent);
        return n && (n === want || squash(h.textContent) === wantSq);
      }));
      for (let attempt = 0; attempt < 2 && !headerMatches(); attempt++) {
        click(cell);
        const end = Date.now() + 10000;
        while (Date.now() < end && !headerMatches()) { await sleep(300); beat(); }
      }
      if (!headerMatches()) return { status: "error", message: T("err_header") };
      return pick;
    } finally {
      setInput(inp, ""); // arama kutusu her durumda temizlenir
    }
  }

  // ------------------------------------------------------------------ toplama
  const STAMP_RE = /^\[[^\]]*?(\d{1,2})[./](\d{1,2})[./](\d{2,4})[^\]]*\]/;
  function stampDay(stamp, mdy) {
    const m = STAMP_RE.exec(stamp || "");
    if (!m) return null;
    let a = +m[1], b = +m[2], y = +m[3];
    if (y < 100) y += 2000;
    const [d, mo] = mdy ? [b, a] : [a, b];
    return y * 10000 + mo * 100 + d;
  }
  const TOP_ROWS = 5;     // so many topmost messages with a stamp say how far the rows reach back (issue #46)
  const isoNum = (s) => (s ? +s.replace(/-/g, "") : null);

  // The row's content is there. Without msg-container (issue #41) the time alone is not it: such a row is still filling.
  const hasContent = (rowEl) => has(rowEl, "container") || has(rowEl, "system") || (has(rowEl, "meta") && shown(rowEl).some((p) => !p.time));
  function viewportRows(sc) {
    const r = sc.getBoundingClientRect();
    return [...sc.querySelectorAll(SEL.row[0])].filter((el) => {
      const b = el.getBoundingClientRect();
      return b.bottom > r.top && b.top < r.bottom;
    });
  }

  /** Gorunur satirlarin icerigi (sanal liste) olusana kadar bekler. matters(id): only these rows are waited for. */
  async function settle(sc, maxMs = 3500, matters = () => true) {
    await sleep(250 * state.pace);
    const end = Date.now() + maxMs * state.pace;
    while (Date.now() < end) {
      const rows = viewportRows(sc);
      if (rows.every((el) => {
        if (hasContent(el)) return true;
        const idEl = el.querySelector("[" + SEL.row_id_attr + "]");
        return !idEl || !matters(idEl.getAttribute(SEL.row_id_attr));
      })) return true;
      await sleep(150);
    }
    return false;
  }

  /** DOM sirasi (kaydirmali sanal liste) goruntulerini tek siraya birlestirir. */
  function mergeOrder(order, snapIds) {
    const known = new Set(order);
    let anchor = null;
    snapIds.forEach((x, i) => {
      if (known.has(x)) { anchor = order.indexOf(x); return; }
      if (anchor !== null) { order.splice(anchor + 1, 0, x); anchor += 1; }
      else {
        const later = snapIds.slice(i + 1).find((y) => known.has(y));
        if (later !== undefined) { order.splice(order.indexOf(later), 0, x); anchor = order.indexOf(x); }
        else { order.push(x); anchor = order.length - 1; }
      }
      known.add(x);
    });
  }

  /** Runs of rows that are known to be neighbours, oldest first (issue #36). The rows on the page are one run: it joins every
   * run it shares a row with. One that shares none was reached by a jump; the collector scrolls up, so it goes before the
   * run of the previous call (segs.cur), and the gap between them stays open until some page shows both sides. */
  function mergeSegments(segs, ids) {
    if (!ids.length) return;
    const first = (s) => { const own = new Set(s); return ids.findIndex((x) => own.has(x)); };
    const hit = segs.map((s) => ({ s, i: first(s) })).filter((h) => h.i >= 0);
    let run;
    if (!hit.length) {
      run = ids.slice();
      segs.splice(Math.max(0, segs.indexOf(segs.cur)), 0, run);
    } else {
      const at = segs.indexOf(hit[0].s);
      run = hit.sort((a, b) => a.i - b.i).flatMap((h) => h.s);
      for (const h of hit) segs.splice(segs.indexOf(h.s), 1);
      mergeOrder(run, ids);
      segs.splice(at, 0, run);
    }
    segs.cur = run;
  }

  /** A media item that was read: its key and type on the item, its bytes to the bundler. k: its name outside mask mode. */
  async function keepMedia(st, opts, bundler, m, k, res) {
    if (!res) return;
    if (res.skip) { m.skip = res.skip; return; }
    if (res.ext) m.ext = res.ext;
    // mask mode: the key that leaves the page is media-<n> (the order of saving); k (built from the row id) stays here
    const outKey = opts.mask ? "media-" + (st.seq += 1) : k;
    m.key = outKey; m.mime = res.mime;
    delete m.skip;
    await bundler.addMedia(outKey, res.mime, res.b64, res.blob);
  }

  // ------------------------------------------------------------------ albums with more pictures than tiles (issue #44)
  // The page draws four tiles and '+N' on the last one; N counts the picture of that tile too [V, one album: '+3' = 6].
  // row.album = {tiles, more: N | null (no number), total: the number the viewer's own counter showed}. The pictures without
  // a tile are media items with skip "album_rest" (the reason of their own) until they are fetched. They are made from the
  // tile alone, so a round without media has the same number of items (join key `k`).
  function addHidden(r, el) {
    const m = /^\D*(\d{1,3})\D*$/.exec(el.textContent || ""), more = m ? +m[1] : 0;
    r.album = { tiles: r.media.length, more: more || null };
    fitAlbum(r, r.media.length + (more ? more - 1 : 1));
  }
  const hidden = (m) => !m.key && m.skip === "album_rest";
  /** A picture or video still to be fetched, with or without a tile. */
  const wanted = (m) => hidden(m) || ((m.kind === "image" || m.kind === "video") && !m.key && !m.skip);
  /** The messages that are read in the viewer by its counter: '+N', or several items of which a video or a picture that did not
   * load in its tile is missing. */
  const isAlbum = (r, noMedia) => !!r.album || (!noMedia && r.media.length > 1 && r.media.some(wanted));
  function fitAlbum(r, total) {
    while (r.media.length < total) r.media.push({ kind: "image", key: null, mime: null, label: "", skip: "album_rest" });
    while (r.media.length > total && hidden(r.media[r.media.length - 1])) r.media.pop();
  }
  /** What leaves the page of an album: expected (null: no number on the tile), fetched, sure: the viewer's counter showed that number. */
  const albumOf = (r) => ({ tiles: r.album.tiles, expected: r.album.total || (r.album.more ? r.album.tiles + r.album.more - 1 : null),
    fetched: r.media.filter((m) => m.key).length, sure: !!r.album.total, stuck: !!r.album.stuck });
  /** Mask mode: the core returns neither row ids nor these counts. One item of every album gets a media key for the time of the
   * call; it leads from a message of the reply back to its row. isNew(row id): called for every album in the reply. */
  function withAlbums(rows, noMedia, call, isNew) {
    const at = new Map(), spot = (r) => (r.album ? Math.min(r.album.tiles, r.media.length - 1) : r.media.findIndex(wanted));
    let n = Math.max(0, ...rows.flatMap((r) => r.media.map((m) => +String(m.key || "").replace("media-", "") || 0)));
    const reply = call(rows.map((r) => {
      if (!isAlbum(r, noMedia)) return r;
      const i = spot(r);
      const key = r.media[i].key || "media-" + (n += 1);
      at.set(key, r);
      // behind: a video without a tile. The core gets 'image' as before the viewer, so the join key `k`, which holds the kinds, is
      // the same in every round; the reply names it (below)
      return Object.assign({}, r, { media: r.media.map((m, j) => Object.assign({}, m, j === i ? { key } : null, m.behind ? { kind: "image" } : null)) });
    }));
    for (const m of at.size && reply && reply.chat ? reply.chat.msgs : []) {
      const r = at.get((m.mf || []).find((k) => at.has(k)));
      if (r) {
        const i = spot(r);
        if (r.album) m.album = { expected: r.album.expected, fetched: r.album.fetched, sure: r.album.sure };
        if (!r.media[i].key) { m.mf[i] = null; if (m.mx) m.mx[i] = null; }
        if (m.mk) r.media.forEach((x, j) => { if (x.behind) m.mk[j] = "video"; });
        if (m.mr) r.media.forEach((x, j) => { if (hidden(x)) m.mr[j] = r.album && r.album.stuck ? "viewer_stuck" : x.skip; else if (j === i && !x.key) m.mr[j] = x.skip || "failed"; });
        if (isNew) isNew(r.id);
      }
      if (noMedia) delete m.mf;
    }
    return reply;
  }

  // The viewer shows '2 of 6' for a picture of an album; it goes on into the next message, where the counter is gone or another
  // one. Only the whole text of exactly one element without children counts. The page writes it into the caption element [V],
  // where a text of a person can stand too: there, and in the form with a slash (not verified, a date looks like it), it is taken
  // only when its total is the one the tile says. An element outside the caption comes first. expected null (a single picture):
  // ' of ' counts anywhere, as a sign that this is an album. No text leaves here.
  function viewerCount(expected) {
    const v = qf(document, "viewer"), out = [], inside = [];
    for (const n of v ? v.querySelectorAll("*") : []) {
      if (n.childElementCount) continue;
      const caption = !!n.closest(SEL.viewer_caption[0]);
      const m = /^(\d{1,3})( of | ?\/ ?)(\d{1,3})$/.exec((n.textContent || "").replace(/[\u200e\u200f]/g, "").trim());
      if (m && (+m[3] === expected || (m[2] === " of " && (!caption || expected === null)))) (caption ? inside : out).push({ at: +m[1], total: +m[3], caption });
    }
    const found = out.length ? out : inside;
    return found.length === 1 && found[0].at >= 1 && found[0].at <= found[0].total ? found[0] : null;
  }
  /** Press the viewer's own button, known by its exact label alone -> done. Any other language: nothing is pressed. */
  function viewerPress(key) {
    const v = qf(document, "viewer"), b = v ? qa(v, key).filter((n) => n.matches('button, [role="button"]')) : [];
    if (b.length !== 1 || b[0].disabled || b[0].getAttribute("aria-disabled") === "true") return false;
    click(b[0]);
    return true;
  }
  /** Wait until the counter has gone from `was` to `at` -> {src} of the loaded picture (another one than `old`), {} when it did
   * not load in time, {video: true} for a video, null: stop here (Stop, time, viewer closed, counter gone, another total, a jump).
   * Network waits: not shortened by pace. */
  async function viewerStep(was, at, total, old, end, wantPicture) {
    let last = null, odd = 0;
    for (const from = Date.now(); Date.now() < from + 9000;) {
      await sleep(100);
      beat();
      const v = qf(document, "viewer");
      if (stopRequested || Date.now() >= end || !v) return null;
      const c = viewerCount(total);
      if (c && c.total === total && c.at === was) { if (Date.now() > from + 3000) return null; continue; }
      if (!c || c.total !== total || c.at !== at) { if ((odd += 1) > 3) return null; continue; }   // it may be drawn anew: a moment
      odd = 0;
      const img = viewerPic(v);
      if (!wantPicture) return {};
      if (!qf(v, "viewer_img") && qf(v, "viewer_video")) return { video: true };
      if (img && img.src !== old && img.src === last) return { src: img.src };
      last = img && img.src;
    }
    return {};
  }

  const VIDEO_MS = 20000;      // what one video adds to the time of its album
  /** The video the viewer shows at place `at`. It plays from an https address; a blob: one was seen only when the viewer came back to
   * it, never while it stayed open [V, one album]. -> {src: its address | null (none in waitMs), sec: its length | NaN, el} once
   * both are there, or after waitMs | null: stop here. used: address -> the place it was first seen at. */
  async function viewerVideo(at, total, used, end, waitMs) {
    for (const until = Math.min(end, Date.now() + waitMs); ; await sleep(200)) {
      beat();
      const v = qf(document, "viewer"), c = viewerCount(total);
      if (stopRequested || !v || (c && (c.at !== at || c.total !== total))) return null;
      const x = qf(v, "viewer_video");
      // length and address from the same look; an address seen before at another place is the old video's
      const sec = x && x.duration > 0 ? x.duration : NaN;
      const src = c && x && /^(blob|https):/.test(x.src) && (used.get(x.src) || at) === at ? x.src : null;
      if (src) used.set(src, at);
      if ((src && sec > 0) || Date.now() >= until) return { src: sec > 0 ? src : null, sec, el: x };
    }
  }
  /** A whole MP4: its boxes fill the file to the last byte, and the index and the data are among them. */
  async function wholeMovie(file) {
    const seen = new Set();
    let at = 0;
    for (let n = 0; at + 8 <= file.size && n < 10000; n++) {
      const h = new DataView(await file.slice(at, at + 16).arrayBuffer());
      let size = h.getUint32(0);
      if (size === 1 && h.byteLength === 16) size = h.getUint32(8) * 4294967296 + h.getUint32(12);
      if (size < 8) return false;          // also 0, 'to the end': a part of such a file cannot be told from the whole
      seen.add(String.fromCharCode(h.getUint8(4), h.getUint8(5), h.getUint8(6), h.getUint8(7)));
      at += size;
    }
    return at === file.size && ["ftyp", "moov", "mdat"].every((t) => seen.has(t));
  }
  /** The file behind the address a video of the viewer plays from -> as fetchBlob. An https address is read as the video element
   * reads it, by ranges (web.whatsapp.com/stream
   * answers with pieces of 1.5 MiB, also without a range [V]), within waitMs; only every byte of a whole MP4 is taken. */
  async function readVideo(url, waitMs) {
    const fits = (mime, head) => fitsKind("video", "", mime, head);
    if (url.startsWith("blob:")) return fetchBlob(url, false, fits);
    const ctl = new AbortController(), timer = setTimeout(() => ctl.abort(), Math.max(0, waitMs));
    try {
      const parts = [];
      let have = 0, total = Infinity;
      while (have < total) {
        if (stopRequested) return null;
        const resp = await fetch(url, { headers: { Range: "bytes=" + have + "-" }, signal: ctl.signal });
        const range = resp.status === 206 && /^bytes (\d+)-(\d+)\/(\d+)$/.exec(resp.headers.get("content-range") || "");
        if (range ? +range[1] !== have || (total !== Infinity && +range[3] !== total) : resp.status !== 200 || have) return null;
        if (range && +range[3] > (state.att ? Math.min(state.att.maxBytes, state.att.total - state.att.held) : BLOB_MAX)) return state.att ? { skip: "too_large" } : null;
        const b = await resp.blob();
        if (range && (!b.size || b.size !== +range[2] - have + 1)) return null;
        parts.push(b);
        have += b.size;
        total = range ? +range[3] : have;
        beat();
      }
      const file = new Blob(parts, { type: "video/mp4" });
      if (!await wholeMovie(file)) return { misfit: true };
      const own = URL.createObjectURL(file);
      try { return await fetchBlob(own, false, fits); } finally { URL.revokeObjectURL(own); }
    } catch (e) { return null; } finally { clearTimeout(timer); }
  }
  /** The length the tile of a video shows ('1:05'), in seconds | null. */
  function tileSeconds(tile) {
    for (const n of (tile.closest('[data-testid="media-album-grid-cell"]') || tile).querySelectorAll("*")) {
      const m = !n.childElementCount && !n.closest(SEL.meta[0]) && /^(?:(\d{1,2}):)?(\d{1,2}):(\d\d)$/.exec((n.textContent || "").trim());
      if (m) return (+m[1] || 0) * 3600 + +m[2] * 60 + +m[3];
    }
    return null;
  }

  /** The pictures and videos of one message through the viewer: from picture 1 on with its own buttons, never beyond the last. A picture is
   * saved only while the counter shows its place and the total, and only when no other place has the same address (then the
   * step did not work): a wrong picture in a place would be worse than a missing one. order: the items of the tiles in page
   * order, srcs: the addresses per tile (null: not loaded), secs: the length per video tile (null: none), all taken before the
   * viewer opened: the page can draw a tile anew at any time. why(item, reason): where a video ended that was not saved.
   * end: the album's time; a video without a tile adds to it, never beyond limit. */
  async function readAlbum(row, order, srcs, secs, end, limit, save, why) {
    const a = row.album, expected = a ? albumOf(row).expected : row.media.length;
    let c = null;
    for (const from = Date.now(); !c && Date.now() < from + 3000;) {
      if (stopRequested || Date.now() >= end) return;
      if (!(c = viewerCount(expected || 0))) await sleep(100);   // 0: a tile without a number vouches for no counter in the caption
    }
    if (!c || c.total < order.length || (!a && c.total !== expected)) return;
    if (c.at !== 1) return;      // the tile that was clicked opens picture 1 (readAlbums): another place is not this album, or a person's text
    const total = c.total;
    if (a) { a.total = total; fitAlbum(row, total); }          // the viewer's number has the last word over the tile's
    const seen = new Set();
    // the viewer counts in the order of the page; the items of a message have the gifs after the pictures (file names hang on it)
    const place = order.slice();
    for (let i = place.length; i < row.media.length; i++) place.push(i);
    let old = null, proven = false;
    const held = [];
    // In some albums the counter runs up with "next", in others with "previous", and the other button leaves the album at
    // picture 1 [V]. So the first step tries one, comes back to picture 1 when that was wrong, and takes the other.
    const way = ["viewer_next", "viewer_prev"];
    const step = async (at) => {
      let pressed = 0;
      const press = () => !stopRequested && Date.now() < end && viewerPress(way[0]) && !!(pressed += 1);
      const go = () => (press() ? viewerStep(at - 1, at, total, old, end, true) : null);
      const p = await go();
      if (p || at !== 2 || stopRequested || Date.now() >= end) return p;
      way.reverse();
      const v = qf(document, "viewer"), now = viewerCount(total), img = v && viewerPic(v);
      if (!now || now.at !== 1 || now.total !== total || (old && (!img || img.src !== old))) {
        const back = press() && await viewerStep(0, 1, total, null, end, true);
        if (!back || (old && back.src !== old)) return null;
      }
      const q = await go(), c2 = viewerCount(total);
      if (!q && a && pressed > 1 && !stopRequested && Date.now() < end && c2 && c2.at === 1 && c2.total === total) a.stuck = true;   // no button moves it [V, one album]
      return q;
    };
    // The counter alone does not prove the way: the neighbour message can say the same ("2 of 2", or a caption a person typed).
    // A loaded tile after the first does, when its place shows its address, and a video tile when its place shows a video of its
    // length. Until then what is read is held; without one only picture 1, where the viewer opened, is taken.
    const last = place.slice(1).some((i) => srcs[i] || secs[i] > 0) ? total : 1;
    const used = new Map(), late = new Set();       // late: places of videos that were not read yet
    const keep = async (at, i, res) => { if (at === 1 || proven) await save(i, res); else held.push([i, res]); };
    /** The video at place `at`, item i -> false: stop here. */
    const video = async (at, i, lookMs, back) => {
      const m = row.media[i];
      if (i >= order.length && hidden(m)) {         // without a tile: only the viewer says that it is a video
        m.kind = "video";
        m.behind = true;
        if (state.att && !state.att.kinds.has("video")) m.skip = "off"; else { delete m.skip; end = Math.min(limit, end + VIDEO_MS); }
      }
      if (m.kind !== "video" || (!wanted(m) && secs[i] == null)) {      // nothing to read and nothing to prove
        const x = qf(document, "viewer") && qf(qf(document, "viewer"), "viewer_video");
        if (x && x.src && !used.has(x.src)) used.set(x.src, at);
        return true;
      }
      const got = await viewerVideo(at, total, used, end, Math.min(wanted(m) ? 30000 : 5000, lookMs));
      if (!got) return false;
      if (secs[i] != null && got.sec > 0) {
        if (Math.abs(got.sec - secs[i]) >= 1.5) return false;      // not the video of the tile: not this album, or not its order
        if (at > 1) proven = true;
      }
      while (proven && held.length) await save(...held.shift());
      if (!wanted(m)) return true;
      if (!got.src) { late.add(at); if (back && Date.now() < end) why(i, "never_came"); return true; }      // else: not_loaded
      const res = await readVideo(got.src, Math.min(waitMs, end - Date.now()));
      const now = viewerCount(total), x = qf(document, "viewer") && qf(qf(document, "viewer"), "viewer_video");
      // the address is still the one read, or the same element turned from https to blob: meanwhile
      const same = x && (x.src === got.src || (x === got.el && got.src.startsWith("https:") && x.src.startsWith("blob:")));
      if (!now || now.at !== at || now.total !== total || !same) return false;
      if (stopRequested) return false;
      if (!res || res.misfit) { late.add(at); why(i, res ? "wrong_kind" : "not_read"); return true; }      // once more, on the way back
      late.delete(at);
      await keep(at, i, res);
      return true;
    };
    const waitMs = state.att ? state.att.waitMs : 30000;
    let at = 1;
    for (; at <= last && (held.length || place.slice(at - 1).some((i) => wanted(row.media[i]))); at++) {
      const i = place[at - 1], m = row.media[i];
      const p = at > 1 ? await step(at) : await viewerStep(0, 1, total, null, end, true);
      if (!p) return;
      if (p.video) { if (!await video(at, i, Math.min(10000, waitMs))) return; continue; }
      if (!p.src) continue;
      if (i < order.length && m.kind === "video") return;      // a picture where the tile is a video
      if (i >= order.length && hidden(m) && state.att && !state.att.kinds.has("image")) m.skip = "off";
      if (srcs[i] && !srcs[i].includes(p.src)) return;      // not the picture of the tile: not this album, or not its order
      if (at > 1 && srcs[i]) proven = true;
      while (proven && held.length) await save(...held.shift());
      const twice = seen.has(p.src) || srcs.some((s, j) => s && s.includes(p.src) && j !== i);
      seen.add(old = p.src);
      if (twice || !wanted(m)) continue;
      const res = await fetchBlob(p.src, true), now = viewerCount(total), img = qf(document, "viewer") && viewerPic(qf(document, "viewer"));
      if (!now || now.at !== at || now.total !== total || !img || img.src !== p.src) return;
      await keep(at, i, res);
    }
    // The videos that were not read: the viewer comes back to each, from the far end (then the address can be a blob: one).
    let cur = at - 1;
    const move = async (to) => {
      for (let d; cur !== to; cur += d) {
        d = to > cur ? 1 : -1;
        if (stopRequested || Date.now() >= end || !viewerPress(way[d > 0 ? 0 : 1]) || !await viewerStep(cur, cur + d, total, null, end, false)) return false;
      }
      return true;
    };
    for (const to of [...late].sort((a, b) => b - a)) {
      if (to === cur) {                             // it has to be left first
        if (cur > 1) { if (!await move(cur - 1)) return; }
        else { if (!await step(2)) return; cur = 2; }      // step: from picture 1 the way on is not known yet
      }
      if (!await move(to) || !await video(to, place[to - 1], Math.min(30000, waitMs), true)) return;
    }
  }

  /** All albums of the round, newest first, after everything else. fresh(): the row ids whose message this round returns | null
   * (all). An album has opts.albumSec (90) in the viewer, all together, the way to them included, opts.albumsSec (600); what is
   * left stays missing. */
  async function readAlbums(st, opts, bundler, fresh) {
    const sc = document.querySelector(SEL.msg_scroller[0]);
    // (a tile whose download failed is not a reason to go: it is dead)
    let ids = st.order.filter((id) => {
      const r = st.rows.get(id);
      return r && isAlbum(r, opts.noMedia) && r.media.some((m, i) => hidden(m) || (wanted(m) && !dead.has(shortId(id) + "-" + (i + 1))));
    });
    if (opts.noMedia || !ids.length || stopRequested) return;
    const only = fresh();
    if (only) ids = ids.filter((id) => only.has(id));
    const roundEnd = Date.now() + (+opts.albumsSec || 600) * 1000;
    for (const id of ids.reverse()) {
      if (stopRequested || Date.now() >= roundEnd) break;
      beat({ phase: "albums", albums: ids.length });
      const row = st.rows.get(id), tileCount = row.album ? row.album.tiles : row.media.length;
      let rowEl = await st.goTo(id, roundEnd), tiles = [];
      for (const end = Date.now() + 4000; rowEl && !stopRequested;) {   // a row fetched back may still be filling
        const got = parseRow(rowEl, sc);
        tiles = got && got.items.every((x, i) => row.media[i] && x.kind === row.media[i].kind) ? got.items.map((x) => x.el) : [];
        if (tiles.length === tileCount || Date.now() >= end) break;
        await sleep(200);
        rowEl = st.rowAt(id);
      }
      if (!rowEl || stopRequested || tiles.length !== tileCount) continue;
      // the page order, read in one go with the tiles, while all of them are in the row (later one can be drawn anew)
      const drawn = [...rowEl.querySelectorAll("*")], at = tiles.map((t) => drawn.indexOf(t));
      if (!rowEl.isConnected || at.includes(-1)) continue;
      const order = tiles.map((_, i) => i).sort((x, y) => at[x] - at[y]), srcs = tiles.map((t) => (blobOf(t) ? qa(t, "image_blob").map((b) => b.src) : null));
      const secs = tiles.map((t, j) => (row.media[j].kind === "video" ? tileSeconds(t) : null)), videos = row.media.filter((m) => m.kind === "video").length;
      const y = rowEl.getBoundingClientRect().top, top = sc.scrollTop;
      const end = Math.min(roundEnd, Date.now() + (+opts.albumSec || 90) * 1000 + videos * VIDEO_MS);      // a video is waited for
      try {
        // the '+N' tile opens picture 1 [V: both kinds of album]; without one the first tile
        await inViewer(tiles[order[row.album ? order.length - 1 : 0]], Math.max(1500, Math.min(9000, end - Date.now())), () => readAlbum(row, order, srcs, secs, end, roundEnd,
          (i, res) => keepMedia(st, opts, bundler, row.media[i], shortId(id) + "-" + (i + 1), res),
          (i, reason) => state.att && state.att.why.set(shortId(id) + "-" + (i + 1), reason)));
      } finally {
        const el = st.rowAt(id);
        if (el) sc.scrollTop += el.getBoundingClientRect().top - y; else sc.scrollTop = top;      // the list stands where it was
      }
    }
  }

  /** ask.startShown(st) (a round with a boundary): the rows collected so far reach back to it. ask.counted(st) (a boundary with
   * until_iso): how many of the messages stand before that minute; ask.after(st, id, first): this row
   * stands at it or later; the core dates it among all rows known so far (first: ids that stand before st.order). */
  async function collectChat(title, opts, bundler, ask) {
    let sc = document.querySelector(SEL.msg_scroller[0]);
    if (!sc) throw ownErr(T("err_scroller"));
    const st = { order: [], segs: [], rows: new Map(), pending: new Map(), divBefore: new Map(), divFar: new Map(), saved: new Set(), tries: new Map(), olderPrompt: false, seq: 0, end: null };
    const fromNum = isoNum(opts.from);
    let mdy = false;
    let lookUntil = Infinity;   // the end of the second look's time budget (or of its present part)

    /** The ids of the drawn rows that are not in the list yet: while scrolling up they are older than all others. */
    const drawnFirst = () => {
      const known = new Set(st.order);
      return [...sc.querySelectorAll("[" + SEL.row_id_attr + "]")].map((e) => e.getAttribute(SEL.row_id_attr)).filter((x) => st.rows.has(x) && !known.has(x));
    };
    // Bir satiri ayristir/kaydet; medya henuz yuklenmediyse sonraki ziyarette tekrar dener.
    // last=true: son tarama (goruntuleyici dahil, deneme siniri yukseltilir).
    // readyOnly=true: only what is there already (no viewer); such a look does not count as a try.
    const handleRow = async (rowEl, last, readyOnly) => {
      const idEl = rowEl.querySelector("[" + SEL.row_id_attr + "]");
      if (!idEl) return;
      const id = idEl.getAttribute(SEL.row_id_attr);
      let row = st.rows.get(id);
      // Bilinen, medyasiz (ya da sistem) satir bir daha degismez: her kaydirma adiminda yeniden ayristirmak gereksiz is
      // (sanal listede ayni ~50 satir adim basina tekrar tekrar gorunur).
      const open = !row || notRead(row) || (row.cut && last && !readyOnly);
      if (row && !(open && row.cut) && (row.system !== null || (row.media.length === 0 && opts.noMedia && !notRead(row)) || (row.media.length === 0 && row.text !== ""))) return;
      let cut = false;
      if (open) {
        if (row && row.cut) st.tries.set("text " + id, (st.tries.get("text " + id) || 0) + 1);
        ({ rowEl, cut } = await openText(rowEl, id, sc, !!(row || st.pending.get(id) || {}).cut));
      }
      const got = parseRow(rowEl, sc);
      if (!got) return;
      if (cut) got.row.cut = true;
      if (row && row.cut && open && got.row.text.length >= row.text.length) { row.text = got.row.text; row.cut = cut; }     // the second look
      // a side once seen is kept: a later look that does not show it (pictures as wide as the list) does not take it away
      const before = row || st.pending.get(id);
      if (before && before.out !== null && got.row.out === null) Object.assign(got.row, { out: before.out }, before.out ? { author: null } : {});
      // Not collected, and read again by a later look: a message whose side does not show (it is given to nobody), and a row
      // without msg-container from which nothing was read yet (it may still be filling). Counted when it stays so.
      if (!row && got.row.system === null && (got.row.out === null || (notRead(got.row) && !has(rowEl, "container")))) { st.pending.set(id, got.row); return; }
      if (!row || (notRead(row) && !notRead(got.row))) {
        row = got.row;
        st.rows.set(id, row);
        const m = STAMP_RE.exec(row.stamp || "");
        if (m && +m[2] > 12) mdy = true;
        if (m && +m[1] > 12) mdy = false;
      } else if (got.row.media.length > row.media.length) {
        row.media.push(...got.row.media.slice(row.media.length)); // albumun gec yuklenen kucuk resimleri
      }
      if (got.row.album && row !== got.row) {   // '+N' came or changed after the first look (issue #44)
        row.album = got.row.album;
        for (const m of row.media.slice(0, row.album.tiles)) if (m.skip === "album_rest") delete m.skip;
      }
      if (state.att) for (const m of row.media) if (opts.noMedia || !(state.att.kinds.has(m.kind) || (hidden(m) && state.att.kinds.has("video")))) m.skip = "off";
      if (opts.noMedia) return;
      for (let i = 0; i < row.media.length; i++) {
        const m = row.media[i], it = got.items[i];
        if (m.key || m.skip || !it) continue;
        if (state.att && m.kind !== "image" && ask.after && ask.after(st, id, last ? null : drawnFirst())) continue;     // the round does not return it
        const k = shortId(id) + "-" + (i + 1);
        const tries = st.tries.get(k) || 0;
        if (tries >= (last ? 8 : 4)) continue;
        if (last && stopRequested) break;   // second look: no further viewer or click
        const quick = readyOnly || (last && m.kind === "image" && Date.now() >= lookUntil);
        if (!quick) st.tries.set(k, tries + 1);
        const res = await saveItem(it, sc, !quick && (tries >= 1 || last), k, row.media.length === 1, quick);
        await keepMedia(st, opts, bundler, m, k, res);
      }
    };

    const snapshot = async () => {
      const ids = [];
      let cur = null, n = 0, far = 0;      // far: rows since the heading `cur`
      const nodes = [...sc.querySelectorAll(SEL.row[0] + ", span")];
      for (const el of nodes) {
        if (++n % 200 === 0) { beat(); await yieldNow(); } // uzun senkron dongu olay dongusunu (ve sekmeyi) kilitlemesin
        if (el.matches(SEL.row[0])) {
          const idEl = el.querySelector("[" + SEL.row_id_attr + "]");
          if (!idEl) continue;
          const id = idEl.getAttribute(SEL.row_id_attr);
          ids.push(id);
          // the heading nearest above a row counts: one that is drawn late replaces the one further up (issue #55)
          if (cur && isDrawn(el) && !(st.divFar.get(id) <= far)) { st.divBefore.set(id, cur); st.divFar.set(id, far); }
          far += 1;
          await handleRow(el);
        } else if (el.children.length === 0 && !el.closest(SEL.row[0])) {
          const t = (el.textContent || "").trim();
          if (t && t.length < 40 && DIVIDER_RE.test(t)) { cur = t; far = 0; }
        }
      }
      mergeSegments(st.segs, ids);
      st.order = st.segs.flat();
      return ids.length;
    };

    const realCount = () => [...st.rows.values()].filter((r) => r.system === null && !notRead(r)).length;
    // The day the rows reach back to: the newest among the topmost five that have a stamp. Not the oldest of all: a message
    // that came late has the time it was sent and stands lower, among newer ones (issue #46). null with fewer than five (pictures
    // without text have no stamp): then the date says nothing yet.
    const reachDay = () => {
      const days = [], core = ask.days ? ask.days(st) : null;     // with the core it decides the order of day and month (issue #55)
      for (const id of st.order) {
        const r = st.rows.get(id), d = r && r.stamp && (core ? core.get(id) : stampDay(r.stamp, mdy));
        if (d && days.push(d) >= TOP_ROWS) break;
      }
      return days.length >= TOP_ROWS ? Math.max(...days) : null;
    };

    const headTitle = () => { const h = qf(document, "header_title"); return h ? h.textContent : ""; };
    const head = headTitle();
    // The list of this chat is gone: the chat was closed, or another one is open. An element that is no longer in the page has
    // scrollTop 0 for ever, which looks like the top of the chat (issue #46). Drawn anew, it is taken up again.
    const gone = async () => {
      for (const end = Date.now() + 3000; ; await sleep(200)) {
        if (headTitle() === head) {
          if (sc.isConnected) return false;
          const again = document.querySelector(SEL.msg_scroller[0]);
          if (again) { sc = again; return false; }
        }
        if (stopRequested || Date.now() >= end) return true;
      }
    };
    // One wait for older rows at the top (issue #46) -> why the scrolling ends here | null: go on (rows came, Stop, or the time
    // is not over). Older rows come from the local database or the phone, sometimes late and sometimes only after the list
    // was moved, so every wait but the first starts with a movement down and up. The whole time since the last new row is
    // limited, not shortened by pace: topSec; 65 s when older messages are only on the phone or the boundary is reached.
    const TOP = (+opts.topSec || 180) * 1000, TOP_SHORT = Math.min(65000, TOP);
    let still = null;
    const atTop = async () => {
      if (!still || still.row !== st.order[0]) still = { row: st.order[0], since: Date.now(), tries: 0, clicked: 0, reached: null };
      const older = [...sc.querySelectorAll("button, [role='button']")].find((e) => OLDER_RE.test((e.textContent || "").trim()));
      if (older) {
        st.olderPrompt = true;
        if (opts.olderFromPhone && Date.now() - still.clicked > 20000) { click(older); still.clicked = Date.now(); await pause(2.0, 3.0); }
      }
      const topRow = () => { const e = sc.querySelector("[" + SEL.row_id_attr + "]"); return e ? e.getAttribute(SEL.row_id_attr) : null; };
      const height = sc.scrollHeight;
      const came = () => { const id = topRow(); return !sc.isConnected || (id !== null && !st.order.includes(id)) || (sc.scrollTop > 5 && sc.scrollHeight > height); };
      const rest = async (until) => { while (Date.now() < until && !stopRequested && !came()) { await sleep(150); beat(); } };
      if (still.tries > 0) {
        const y = Math.min(150 * 2 ** ((still.tries - 1) % 3), sc.clientHeight);
        sc.scrollBy({ top: y });
        await sleep(400);
      }
      sc.scrollTop = 0;
      still.tries += 1;
      const limit = () => still.since + (still.reached === false && !(older && !opts.olderFromPhone) ? TOP : TOP_SHORT);
      await rest(Math.min(limit(), Date.now() + 5000 * 2 ** ((still.tries - 1) % 3)));       // 5, 10, 20 s, again
      if (stopRequested || came() || Date.now() < limit()) return null;
      if (still.reached === null) { still.reached = !!ask.startShown && ask.startShown(st); if (Date.now() < limit()) return null; }
      if (still.reached) return "boundary";
      if (older) return "phone";
      const first = st.rows.get(st.order[0]);
      return first && first.system !== null && FIRST_LINE_RE.test(first.system) && topRow() === st.order[0] ? "chat_start" : "waited";
    };

    sc.scrollTop = sc.scrollHeight;
    await pause(1.0, 1.6);
    await settle(sc);
    let steps = 0, back = 0, backEnd = 0;
    // sayac kosulari O(satir sayisi): her 5 adimda bir hesaplanir, aradakilerde yalniz kalp atisi yenilenir
    const report = () => {
      if (steps % 5 !== 1) return beat({ phase: "collect", steps });
      beat({ phase: "collect", steps, messages: realCount(), oldest: reachDay(), partCount: bundler.count(),
        mediaSaved: [...st.rows.values()].reduce((a, r) => a + r.media.filter((m) => m.key).length, 0) });
      showCount(status ? status.messages : 0);
    };
    // Ara kayit (issue #20): her checkpointMin dakikada bir, yeni satir varsa o ana kadarki tum satirlar yazilir.
    // none in a round with transcripts: their keys are positions among all rows of the round
    const cpEvery = opts.mask && opts.mask.transcripts ? 0 : (+opts.checkpointMin || 0) * 60000;
    let cpAt = Date.now(), cpRows = 0;
    const checkpoint = async () => {
      if (!cpEvery || Date.now() - cpAt < cpEvery || st.rows.size <= cpRows) return;
      cpRows = st.rows.size;
      const name = await bundler.checkpoint(rowsOf(st), infoOf(st, opts, { snapshot: true }));
      cpAt = Date.now();
      state.log(T("log_checkpoint") + realCount() + T("log_collected") + " (" + name.replace(/^.*-(\d{3})\.json$/, "$1") + ")");
    };
    while (steps < 20000) {
      steps += 1;
      if (!stopRequested && await gone() && !stopRequested) { st.end = "lost"; break; }
      await snapshot();
      report();
      if (stopRequested) { st.end = "stopped"; state.log(T("log_stopped")); break; }
      await checkpoint();
      if (st.segs.length > 1 && !back) backEnd = Date.now() + 10000;
      if (st.segs.length > 1 && (back < 40 || Date.now() < backEnd)) { // rows were jumped over: go back down until both sides are seen together
        back += 1;
        sc.scrollBy({ top: sc.clientHeight * 0.6 });
        await settle(sc);
        if (back > 40) await sleep(200);      // the page loads the rows in its own time: that wait is not shortened by pace (issue #43)
        await yieldNow();
        continue;
      }
      if (st.segs.length > 1 && opts.mask) { st.end = "gap"; break; }   // not closed: the core refuses the round (reason "gap")
      if (st.segs.length === 1) back = 0;
      // with until_iso the messages after it do not count; the core knows their time, so it is asked, but only once there are enough
      if (opts.max && realCount() >= opts.max && (!ask.counted || ((steps % 3 === 0 || sc.scrollTop <= 5) && ask.counted(st) >= opts.max))) { st.end = "max"; break; }
      if (fromNum && (steps % 3 === 0 || sc.scrollTop <= 5)) { const d = reachDay(); if (d !== null && d < fromNum) { st.end = "from"; break; } }
      if (sc.scrollTop <= 5) {
        st.end = await atTop();
        if (st.end) break;
        if (sc.scrollTop <= 5) { await yieldNow(); continue; }     // nothing new yet: look at the rows again, then the next wait
        await pause(0.8, 1.5);
      }
      sc.scrollBy({ top: -sc.clientHeight * 0.6 });
      await settle(sc);
      await pause(0.3, 0.8);
      if (steps % 30 === 0) state.log(realCount() + T("log_collected"));
      await yieldNow();
      if (opts.debug) state.log("adim " + steps + " ust=" + (sc.scrollTop | 0) + " yuk=" + sc.scrollHeight + " sira=" + st.order.length);
    }
    st.end = st.end || "limit";
    // icerigi eksik (sanal) satirlari ve medyasi eksik satirlari tek tek ziyaret et
    // (a picture marked dead is visited too: it may have arrived since)
    const needRows = () => st.order.filter((id) => {
      const r = st.rows.get(id);
      return !r || (r.cut && (st.tries.get("text " + id) || 0) < 2) || (!opts.noMedia && r.media.some((m, i) => !m.key && !m.skip && !(state.att && m.kind !== "image" && ask.after && ask.after(st, id)) && (m.kind === "image" || !dead.has(shortId(id) + "-" + (i + 1))) && (st.tries.get(shortId(id) + "-" + (i + 1)) || 0) < 8));
    });
    const unsavedPicture = (id) => !opts.noMedia && !!st.rows.has(id) && st.rows.get(id).media.some((m) => m.kind === "image" && !m.key && !m.skip);
    const rowAt = (id) => { const el = sc.querySelector("[" + SEL.row_id_attr + '="' + CSS.escape(id) + '"]'); return el && el.closest(SEL.row[0]); };
    // The second look (issue #28) has three parts, each with an end on the clock (lookUntil: no viewer after it):
    //   1. messages never read whose row is drawn now: one visit each                      unreadMs
    //   2. pictures not saved yet                                                          lookSec, starts after part 1
    //   3. messages still not read: what has come meanwhile, then one visit to the others  what part 1 left of unreadMs
    // So neither can use up the time of the other, and the whole look ends after lookSec + unreadSec + the visit under way.
    let unreadMs = (+opts.unreadSec || 240) * 1000;
    let left = st.end === "lost";   // the list shows another chat now, or is gone: nothing is scrolled any more
    const drawnIds = () => [...sc.querySelectorAll("[" + SEL.row_id_attr + "]")].map((el) => el.getAttribute(SEL.row_id_attr));
    let seen = new Set(drawnIds());   // the rows of the last look that was at this chat
    // newest first: the end of a burst is what the first look misses
    const unread = () => st.order.filter((id) => !st.rows.has(id)).reverse();
    const here = new Set(unread().filter((id) => seen.has(id)));   // unread rows drawn where the first look ended
    const hereFromEnd = sc.scrollHeight - sc.scrollTop;
    // a row that stays empty is waited for at its own visit only, not whenever it is in view
    const settleFor = (id) => settle(sc, 2500, (x) => !stopRequested && (x === id || st.rows.has(x)));
    // The list may keep only the rows around the visible part: scroll until the row is drawn again. The direction comes
    // from the drawn rows the collector knows (a message that arrived during the round is not one). A row below them is
    // reached from the newest rows upwards; one of `here` with one jump back to about where it was drawn.
    const reach = async (id, until) => {
      const at = st.order.indexOf(id);
      let dir = 0, jumped = false, back = here.has(id);
      for (let step = 0, stuck = 0; step < 300 && stuck < 3 && !stopRequested && Date.now() < until && !rowAt(id); step++) {
        const drawn = drawnIds();
        const known = drawn.map((x) => st.order.indexOf(x)).filter((i) => i >= 0);
        if (headTitle() !== head) left = true;
        else if (known.length) dir = at > Math.max(...known) ? 1 : at < Math.min(...known) ? -1 : 0;
        // only unknown rows: newer messages of this chat (go up to the known ones) if the list was just sent to its end or
        // still draws a row of the last look; else it is another chat (same name, or the header has not changed yet)
        else if (drawn.length) { if (head && (jumped || drawn.some((x) => seen.has(x)))) dir = -1; else left = true; }
        if (left || !dir) break;
        if (drawn.length) seen = new Set(drawn);
        const top = sc.scrollTop;
        jumped = dir > 0;
        if (jumped) sc.scrollTop = sc.scrollHeight;
        else {
          // one screen below the old place: the heights may have changed, and the way on is up
          const far = back ? top - (sc.scrollHeight - hereFromEnd + sc.clientHeight) : 0;
          back = false;
          sc.scrollBy({ top: -Math.max(far, sc.clientHeight * 0.6) });
        }
        await settleFor(id);
        await pause(0.3, 0.8);
        stuck = sc.scrollTop === top ? stuck + 1 : 0;
        if (stuck) await sleep(200);
        beat();
      }
      return rowAt(id);
    };
    // quick: read the text and take what is loaded; no viewer, no wait for a picture
    const visit = async (id, quick, until) => {
      beat();
      // other media (attachments) only where the row is drawn: no scrolling for them
      const rowEl = unsavedPicture(id) || !st.rows.has(id) || st.rows.get(id).cut ? await reach(id, until) : rowAt(id);
      if (!rowEl) return;
      rowEl.scrollIntoView({ block: "center" });
      await settleFor(id);
      await handleRow(rowEl, true, quick);
      if (quick || !unsavedPicture(id)) return;
      // still loading (no blob yet): wait for it; a network wait, so pace does not shorten it
      const loading = () => { const el = rowAt(id); return !!el && qa(el, "image_thumb").some((t) => !blobOf(t)); };
      for (const end = Math.min(lookUntil, Date.now() + 4000); Date.now() < end && !stopRequested && loading();) { await sleep(250); beat(); }
      const again = rowAt(id);
      if (again) await handleRow(again, true);
    };
    const visitAll = async (ids, quick, until = lookUntil) => {
      for (const id of ids) {
        if (left || stopRequested || Date.now() >= until) break;
        await visit(id, quick, until);
      }
    };
    const first = needRows();
    if (first.length) beat({ phase: "revisit", revisit: first.length });

    // 1.
    let from = Date.now();
    lookUntil = from + unreadMs;
    await visitAll(here, true);
    unreadMs -= Date.now() - from;

    // 2. Pass 0 takes the pictures that have arrived already, in at most half of the time, so a few newest pictures that
    // never load cannot keep older ones out; passes 1 and 2 give the rest the viewer and the wait.
    const budget = (+opts.lookSec || 120) * 1000;
    from = Date.now();
    lookUntil = from + budget;
    for (let pass = 0; pass < 3 && !left && !stopRequested; pass++) {
      const quick = pass === 0;
      const need = needRows().reverse().filter((id) => st.rows.has(id) && (!quick || unsavedPicture(id)));
      await visitAll(need, quick, quick ? from + budget / 2 : lookUntil);
    }

    // 3. The rows of `here` come first: one that the list dropped during part 2 is fetched back, one still drawn only has
    // to be read once its content is there (up to 15 s for all of them together).
    const late = new Set(unread());
    from = Date.now();
    lookUntil = from + unreadMs;
    await visitAll([...here].filter((id) => late.has(id) && !rowAt(id)), true);
    for (const end = Math.min(lookUntil, Date.now() + 15000); late.size && !left && !stopRequested && headTitle() === head;) {
      const drawn = [...here].filter((id) => !st.rows.has(id)).map(rowAt).filter(Boolean);
      for (const el of drawn) if (hasContent(el)) await handleRow(el, true, true);
      if (Date.now() >= end || drawn.every(hasContent)) break;
      await sleep(250);
      beat();
    }
    // the others, and the pictures of the messages read just now
    const rest = needRows().reverse().filter((id) => late.has(id) && (st.rows.has(id) || !here.has(id)));
    await visitAll(rest.sort((x, y) => st.rows.has(y) - st.rows.has(x)), false);
    // for the albums (issue #44): the row of a message in the middle of the list, fetched back when the list has dropped it
    st.rowAt = rowAt;
    st.goTo = async (id, until) => {
      const el = left ? null : await reach(id, until);
      if (!el) return null;
      el.scrollIntoView({ block: "center" });
      await settleFor(id);
      return rowAt(id);
    };
    return st;
  }

  // ------------------------------------------------------------------ calistir
  /** Satirlar (DOM sirasi, gun basligi ekli): son parca ve ara kayit ayni bicimi kullanir. */
  // A row that was drawn and not read is marked `unread` (issue #41); of a pending one only what dates it goes along, so
  // the core makes no message of it.
  function rowsOf(st, ids = st.order) {
    return ids.map((id) => {
      const r = st.rows.get(id), lost = r ? null : st.pending.get(id);
      if (!r && !lost) return null;
      const row = r ? Object.assign({}, r) : Object.assign({}, lost, { author: null, text: "", quote: null, deleted: false,
        forwarded: false, media: [] });
      if (lost) delete row.cut;      // not in the output: counted as unread alone
      if (lost ? !lost.sticker : notRead(r)) { row.unread = true; if (typeof row.kinds !== "string") row.kinds = ""; }
      // a pending row is one unread message and nothing else: its pictures are not counted again
      return Object.assign(row, { divider: st.divBefore.get(id) || null, album: r && r.album ? albumOf(r) : undefined });
    }).filter(Boolean);
  }
  // Mask mode: how many unread rows (issue #41; mark: "cut": messages cut short, issue #53) stand in what the round returns, counted here so that nothing of a single
  // row leaves the page. The core dates them (a row without a date of its own takes its neighbours'); a row whose place is
  // unclear counts: no day, or no time on the day of a limit, or the minute of the limit. The rows are those of the
  // messages: with a boundary the ones after it (before until_iso), from / to / max do not apply then; without one from / to,
  // and with a binding max none older than the oldest message returned. (`import` has the same rule: wa_web.unread_in_range.)
  // mark "day" (issue #55): messages whose day the page did not prove, by the oldest and the newest day they can stand
  // on (the core's unsure_days): one that was given the wrong one of them must not fall out of the count for that.
  function markedRows(mark, core, rows, today, reply, boundary, opts) {
    const days = mark === "day" ? core.call({ op: "web", f: "unsure_days", a: [rows, today] }).r : null;
    if (!(days || rows.map((r) => r[mark])).some(Boolean)) return [];
    const when = core.call({ op: "web", f: "resolve_when", a: [rows, today] }).r;
    const kept = ((reply && reply.chat && reply.chat.msgs) || []).filter((m) => m.s).map((m) => m.dt).sort();
    const low = boundary ? null : opts.from, high = boundary ? null : opts.to;
    const floor = boundary ? boundary.last_iso : opts.max && kept.length >= opts.max ? kept[0] : null;
    const until = boundary && boundary.until_iso;
    const two = (n) => String(n).padStart(2, "0");
    return rows.filter((row, i) => {
      const [day, hm] = when[i];
      if (!(days ? days[i] : row[mark])) return false;
      if (!day) return true;
      const [first, last] = days ? days[i] : [day, day], at = hm && first === last ? day + "T" + two(hm[0]) + ":" + two(hm[1]) : null;
      if (floor && (at ? at < floor : last < floor.slice(0, 10))) return false;
      if (until && (at ? at >= until : first > until.slice(0, 10))) return false;
      return !(low && last < low) && !(high && first > high);
    });
  }
  const countMarked = (...a) => markedRows(...a).length;
  /** The minute of every row as the core dates it ('YYYY-MM-DDTHH:MM'; without a time the end of its day) | null. */
  function whenOf(core, rows, today) {
    const two = (n) => String(n).padStart(2, "0");
    return core.call({ op: "web", f: "resolve_when", a: [rows, today] }).r.map(([day, hm]) => day && day + "T" + (hm ? two(hm[0]) + ":" + two(hm[1]) : "23:59"));
  }
  /** Mask mode: what the round can say about its start (issue #46) -> {oldest: the day the rows reach back to (null: fewer than TOP_ROWS stamps), startReached}. With a
   * boundary: a known message was found (the core's boundary_kind "hash": whatever came after it is in the round, or the
   * gap would refuse it), or the topmost rows (TOP_ROWS) are older than every time of the boundary. `date_from` limits the scrolling by the caller's
   * wish and counts too. Without a boundary also: as many messages as asked for. Or the chat begins here. */
  function startFacts(core, rows, today, reply, boundary, opts, end) {
    const top = whenOf(core, rows, today).filter((t, i) => t && rows[i].stamp).slice(0, TOP_ROWS).sort();
    const oldest = top.length >= TOP_ROWS ? top[top.length - 1] : null, r = reply || {};
    const asked = boundary && [boundary.last_iso].concat((boundary.last5 || []).map((x) => x && x.iso)).filter((x) => typeof x === "string").sort()[0];
    return { oldest: oldest && oldest.slice(0, 10), startReached: end === "chat_start" || (!!boundary && r.boundary_kind === "hash") ||
      (!!oldest && ((!!asked && oldest < asked) || (!!opts.from && oldest.slice(0, 10) < opts.from))) ||
      (!boundary && !!opts.max && r.n_new >= opts.max) };
  }
  /** Rows the page listed and never drew. */
  const neverDrawn = (st) => st.order.filter((id) => !st.rows.has(id) && !st.pending.has(id)).length;
  function infoOf(st, opts, extra) {
    return Object.assign({ exportedAt: new Date().toISOString(), today: new Date().toLocaleDateString("sv-SE"),
      opts: { from: opts.from, to: opts.to, max: opts.max, noMedia: opts.noMedia },
      gaps: Math.max(0, st.segs.length - 1), olderOnPhone: st.olderPrompt, emptyRows: neverDrawn(st), end: st.end }, extra || {});
  }

  async function exportChat(name, opts, emit, run) {
    const pick = await openChat(name);
    const who = opts.mask ? {} : { chat: name };   // mask mode: a result carries counts and states only
    if (pick.status === "none") return Object.assign(who, { error: T("err_none") });
    if (pick.status === "ambiguous") return Object.assign(who, { error: T("err_ambiguous") + pick.count + T("err_ambiguous_end") });
    if (pick.status === "error") return Object.assign(who, { error: pick.message });
    const title = pick.title;
    beat({ phase: "opened" });
    await pause(1.0, 2.0);
    const chatNo = opts.mask ? (+opts.mask.chatNo || 1) + run.written : 0;
    let returned = null;   // mask mode: the row ids of the albums in the newest reply
    const maskFn = opts.mask ? (rows, gaps) => {
      returned = new Set();
      const ask = (n) => withAlbums(rows, opts.noMedia, (sent) => run.core.call(maskRequest(opts.mask, title, sent, opts, chatNo, n)), (id) => returned.add(id));
      const r = ask(gaps);
      // the chat went away before the start was reached: what is missing below the start is a gap, and another round can get it
      return st && st.end === "lost" && !gaps && !facts(rows, r, "lost").startReached ? ask(1) : r;
    } : null;
    const today = () => opts.mask.today || new Date().toLocaleDateString("sv-SE");
    const facts = (rows, reply, end) => startFacts(run.core, rows, today(), reply, opts.mask.boundary, opts, end);
    let st = null;
    const factsFn = maskFn ? (rows, reply) => {
      const unread = markedRows("unread", run.core, rows, today(), reply, opts.mask.boundary, opts);
      // unreadKinds (issue #50): the kinds of these rows by names only, counted here like the rows themselves
      return Object.assign({ unreadRows: unread.length, unreadKinds: kindCounts(unread.map((r) => r.kinds)),
        cutRows: countMarked("cut", run.core, rows, today(), reply, opts.mask.boundary, opts),
        unsureDays: countMarked("day", run.core, rows, today(), reply, opts.mask.boundary, opts) }, facts(rows, reply, st && st.end));
    } : null;
    // asked once, before the long wait at the top of a chat; an error of the core shows at the final reply
    const startShown = maskFn && opts.mask.boundary ? (s) => {
      try { const rows = rowsOf(s); return facts(rows, maskFn(rows, Math.max(0, s.segs.length - 1)), null).startReached; } catch (e) { return false; }
    } : null;
    const until = maskFn && opts.mask.boundary && opts.mask.boundary.until_iso;
    const counted = until ? (s) => {
      const rows = rowsOf(s).filter((r) => r.system === null && !r.unread);
      return whenOf(run.core, rows, today()).filter((t) => t && t < until).length;
    } : null;
    let exact = null, of = "";
    const minutes = (rows) => new Map(run.core.call({ op: "web", f: "resolve_when", a: [rows, today()] }).r
      .map(([day, hm], i) => [rows[i].id, day && hm ? day + "T" + hm.map((n) => String(n).padStart(2, "0")).join(":") : ""]));
    let dayMap = null, dayKey = "";
    const days = maskFn ? (s) => {
      const key = s.rows.size + ":" + s.order.length;
      if (dayKey !== key) {
        dayKey = key;
        const rows = rowsOf(s).filter(Boolean);
        // an error of the core shows at the final reply; until then the rows are dated as without it
        try { dayMap = new Map(whenOf(run.core, rows, today()).map((t, i) => [rows[i].id, t ? isoNum(t.slice(0, 10)) : null])); } catch (e) { dayMap = null; }
      }
      return dayMap;
    } : null;
    const after = until ? (s, id, first) => {
      const key = s.rows.size + (first ? "+" + first.length : "");
      if (of !== key) { of = key; exact = minutes(rowsOf(s, (first || []).concat(s.order))); }
      return !!exact.get(id) && exact.get(id) >= until;
    } : null;
    const bundler = makeBundler(emit, title, opts.maxPartMb, !maskFn && opts.seal && opts.seal.kid && opts.seal.key ? opts.seal : null, run, maskFn, factsFn);
    st = await collectChat(title, opts, bundler, { startShown, counted, after, days });
    await readAlbums(st, opts, bundler, () => {
      if (maskFn) maskFn(rowsOf(st), Math.max(0, st.segs.length - 1));
      return returned;
    });
    const rows = rowsOf(st);
    const empty = neverDrawn(st);
    const media = rows.reduce((n, r) => n + r.media.filter((m) => m.key).length, 0);
    const stopped = stopRequested;
    const parts = await bundler.finish(rows, infoOf(st, opts, stopped ? { stopped: true } : {}));
    // an album the round does not return (known from an earlier one) was not opened: its pictures are not missing
    const known = (r, m) => !!returned && isAlbum(r, opts.noMedia) && wanted(m) && !returned.has(r.id);
    const missing = rows.reduce((n, r) => n + r.media.filter((m) => !m.key && !known(r, m) && !(state.att && m.kind !== "image" && after && after(st, r.id)) && (state.att ? m.skip !== "off" : m.kind !== "document")).length, 0);
    if (maskFn) {
      const failed = {};       // attachments without a file and without a reason of their own, by the step at which they ended
      if (state.att) for (const r of rows) r.media.forEach((m, i) => {
        if (m.key || m.skip || known(r, m) || (m.kind !== "image" && after && after(st, r.id))) return;
        const why = state.att.why.get(shortId(r.id) + "-" + (i + 1)) || "not_loaded";
        failed[why] = (failed[why] || 0) + 1;
      });
      const r = bundler.reply() || {};
      if (r.state === "new") run.written += 1;
      return { rows: rows.length, media, missing, parts, emptyRows: empty, olderOnPhone: st.olderPrompt, stopped, end: st.end, failed,
        round: r.state || null, newCount: r.n_new || 0 };
    }
    return { chat: title, rows: rows.length, media, missing, parts, emptyRows: empty, olderOnPhone: st.olderPrompt, stopped, end: st.end };
  }

  async function run(options) {
    const opts = Object.assign({ chats: [], from: null, to: null, max: 0, noMedia: false, maxPartMb: 40, pace: 1,
      olderFromPhone: false, lang: "en", checkpointMin: 10, emit: null, log: null }, options || {});
    stopRequested = false;
    state.pace = opts.pace;
    LANG = opts.lang === "tr" ? "tr" : "en";
    state.log = opts.log || ((m) => console.log("[wa] " + m));
    maskMode = !!opts.mask;
    // all attachments {maxMb, kinds: [...] | null, waitSec} (issue #34): only in mask mode, where no file name leaves the page
    const a = opts.mask && opts.attachments;
    bigFiles.clear();
    state.att = a ? { maxBytes: Math.min(+a.maxMb > 0 ? a.maxMb * 1024 * 1024 : BLOB_MAX, a.pieces ? Infinity : BLOB_MAX), big: !!a.pieces,
      total: +a.totalMb > 0 ? a.totalMb * 1024 * 1024 : HELD_MAX, held: 0, late: {}, why: new Map(),
      waitMs: (+a.waitSec > 0 ? +a.waitSec : 60) * 1000, kinds: new Set(a.kinds || ["image", "gif", "video", "audio", "document", "sticker"]) } : null;
    let unhook = null;
    const rawEmit = opts.emit || downloadEmit;
    status = window.__waStatus = { state: "running", results: [], startedAt: Date.now(), heartbeat: Date.now(), alive: Date.now(),
      phase: "start", chatIndex: 0, parts: [] };
    const emit = async (part, name) => {
      beat({ phase: "emit" });
      await rawEmit(part, name);
      const d = downloads[downloads.length - 1];
      status.parts.push({ name, final: !!part.final, media: (part.media || []).length, size: d && d.name === name ? d.size : null });
      beat();
    };
    // olay dongusu canli mi: asili kalmada alive de durur; yavas ilerlemede alive akar, heartbeat gec kalir
    const alive = setInterval(() => { status.alive = Date.now(); }, 2000);
    renderPanel();
    const runInfo = { asked: opts.chats.length, index: 0, started: 0, written: 0, core: null };
    try {
      if (opts.mask) { // load the core first: a page that refuses WebAssembly fails here, before anything is collected
        // One turn of the event loop first: the module is then compiled as page code under the page's own script policy,
        // never inside the DevTools evaluation that started this run (which may be exempt from that policy).
        await yieldNow();
        if (state.att && !opts.noMedia) unhook = hookDownloads();       // refuses while another run reads attachments
        try { runInfo.core = await loadCore(opts.mask.core); } catch (e) { throw new Error("wa2md core: cannot load (" + (e && e.name || "Error") + ")"); }
        opts.mask = Object.assign({}, opts.mask, { core: null });
      }
      await waitReady();
      for (const name of opts.chats) {
        if (stopRequested) break; // durdurma: kalan sohbetlere gecilmez
        status.chatIndex += 1;
        runInfo.index = status.chatIndex;
        state.log(T("log_chat") + (opts.mask ? "#" + status.chatIndex : name));   // mask mode: no name on the console
        try {
          status.results.push(await exportChat(name, opts, emit, runInfo));
        } catch (e) {
          status.results.push(Object.assign(opts.mask ? {} : { chat: name }, { error: T("err_collect") + errText(e).slice(0, 200) }));
        }
        await pause(1.5, 3.0);
        if (state.att && state.att.lateMenu) { escape(); state.att.lateMenu = false; }     // a menu that opened after its wait
      }
      status.state = "done";
      if (stopRequested) status.stopped = true;
    } catch (e) {
      status.state = "error";
      status.error = errText(e);
    } finally {
      if (unhook) unhook();
      clearInterval(alive);
      beat({ phase: "end" });
      renderPanel();
    }
    state.log(T("log_done") + JSON.stringify(status.results) + (status.error ? T("log_error") + status.error : ""));
    return status;
  }

  window.__waCollect = { SEL, run, stop, loadCore, hookDownloads, stopped: () => stopRequested, seal, headerAad, listChats, openChat, parseRow, pickChat, normName, squash, partBlob, fitsKind, blobToB64, bigPiece, textOf, quoteText, shortId, mergeOrder, mergeSegments, makeBundler, stampDay, countMarked, kindCounts, startFacts };
  if (window.__WA_OPTS) {
    const o = window.__WA_OPTS;
    delete window.__WA_OPTS;
    run(o);
  }
})();
