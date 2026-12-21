# Security policy

## Supported versions

wa2md has no stable release yet. Security fixes are made on the `main` branch.

## What counts as a vulnerability here

wa2md handles private chats and its main purpose is to remove personal data from them. Besides the usual kinds of vulnerability (for example code execution or path traversal when reading a crafted export or bundle, or writing outside the output folder), **for this tool a vulnerability also includes personal data that is left unmasked contrary to the documented behaviour**: for example a phone number, e-mail address, IBAN, national ID number or a participant name in a form that the README says is masked, but that appears in the output; or a way to make the tool print or store the mapping between real names and labels.

Best-effort misses that the README and [docs/anonymization.md](docs/anonymization.md) list under "What this tool does not find automatically" are not vulnerabilities; please report them as an "Anonymization miss or over-masking" issue instead (that form is public, so use invented data only).

On the direct Chrome path (`wa2md-web export` when anonymizing, and `wa_web.tab_round`), the same module runs inside the WhatsApp Web tab and only its reply leaves the tab: masked text, neutral labels, times, direction, media kinds, counts and boundary hashes; media bytes leave unchanged under the names `media-<n>`, and only after the chat's masked text passed the tab's own check (a refused chat sends no media). A pattern of the engine that runs out of its step budget on some text ends the request with an error and no text (in the tab: no chat). Raw message text, a name, a number, the chat name, a row id or an original file name crossing from the tab to Python on that path is a vulnerability, as is a chat or any of its media handed over although the tab's own check found raw names or numbers in its masked text. The console path (`snippet` + `import`) and `export --no-anonymize` hand the rows to Python (sealed, [docs/whatsapp-web.md](docs/whatsapp-web.md)); that is their documented behaviour.

The masking engine is one WebAssembly module (`wa2md_assets/wa2md_core.wasm`, source in `core/`), run by the Python tool through `wasmtime`. The module has no imports: it cannot read files, the network, the clock or the environment, and it only sees the text handed to it. The committed module is rebuilt by CI from the source and compared byte for byte; a committed module that does not match its source is a vulnerability. `wasmtime` keeps a compiled copy of the module (code only, never chat text) in the user's cache folder.

## How to report

Report privately through GitHub's private vulnerability reporting: open the **Security** tab of this repository and choose **Report a vulnerability** ([direct link](../../security/advisories/new)). Please do not open a public issue for a vulnerability.

**Never send real chat content or real personal data**, not even in a private report. Reproduce the problem with invented data (invented names, numbers in the reserved `0500 000 xx xx` range, `example.com` / `.test` addresses) and describe the smallest input that shows it, for example one line of an invented chat export.

A report is most useful when it contains: the version or commit, the command that was run, the invented input line(s), the output you expected and the output you got.

## What to expect

Reports are handled by the maintainers on a best-effort basis. You will get an answer in the private report, and a fix and an advisory are published together when the problem is confirmed. Please keep the details private until then.
