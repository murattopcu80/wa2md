# Contributing to wa2md

Thank you for helping. wa2md converts WhatsApp chats to Markdown and masks personal data, so one rule comes before everything else.

## The one rule: invented data only

**Never put real chat content or real personal data into an issue, a pull request, a test, a fixture or a commit message.** This includes real names, phone numbers, e-mail addresses, IBANs, ID numbers, plates, addresses, screenshots and photos, and also text copied from a real chat that you "cleaned up" by hand.

Use invented data instead:

- people: invented names (the tests use made-up names such as `Velko Darsun` or `Brin Tamsel`);
- phone numbers: the `0500 000 xx xx` family (mobile) and `0322 000 00 xx` (landline); for foreign numbers `+44 7700 900123` (Ofcom drama range);
- e-mail and web addresses: `example.com`, `example.org`, `.example`, `.test`; where a rule needs a registrable `.com` / `.tr` name with a specific word in it, use an obviously invented name such as `ornekfirma-nakliyat.com.tr`;
- accounts and handles: `handle_one`, `example-org`.

All test data and fixtures in this repository are synthetic. A pull request that adds real-looking data will be asked to replace it.

## Running the tests

Python 3.9 or later and one package, `wasmtime`, are enough (`pip install -e .` installs it):

```
python -m unittest discover -s tests -v
```

The suite runs on the masking core as it is committed (`wa2md_assets/wa2md_core.wasm`); no Rust is needed for it.

To work on a checkout with the commands on your PATH use `pip install -e .`. The browser tests (`tests/test_browser_smoke.py`, `tests/test_browser_masked.py`) are skipped unless the optional `browser` extra (`pip install ".[browser]"`, Playwright) and a Chrome are installed; the rest of the suite does not need them. The suite must pass on Linux, Windows and macOS; the continuous integration runs it on all three.

## Reporting a missed or wrongly masked item

Use the "Anonymization miss or over-masking" issue form. Give the smallest invented example that shows the problem:

1. one or a few lines of an invented chat export (for example `14.11.2026 10:00 - Ali Veli: arayın 0500 000 11 22`);
2. the command you ran;
3. what you expected and what the output shows.

If personal data is left unmasked in a form that the README says is masked, treat it as a security problem and follow [SECURITY.md](SECURITY.md) instead of opening a public issue.

## Changing the masking engine

Every masking rule lives in the Rust crate `core/` (one engine). It is built to one module, `wa2md_assets/wa2md_core.wasm`,
which runs in two places: under `wasmtime` for `wa2md.py` and `wa_web.py import`, and inside the WhatsApp Web tab for
`wa2md-web export` (the collector `wa2md_assets/wa_collect.js` loads it; issue #26). The same crate turns the rows of a
WhatsApp Web bundle into messages (`core/src/web.rs`); the Markdown has one writer, `wa2md_masked.py`. `wa2md.py` and
`wa_web.py` only call them. You need Rust (`rustup`; the toolchain is pinned in `core/rust-toolchain.toml`) only to
change the engine, the language packs or the dictionaries:

Run these from the repository root (each line stands alone):

```
python core/tools/export_data.py            # after a change in wa2md_lang/: writes core/data/packs.json
(cd core && cargo test --release)           # unit tests and the replays of the recorded data (0 mismatches)
core/build.sh                               # builds wa2md_assets/wa2md_core.wasm; commit it with your change
python -m unittest discover -s tests
```

`cargo test` starts `python3` for one comparison (the Markdown writer on the core's payloads); set `PYTHON` to use
another interpreter. The replays fail when they read fewer records than were recorded.

CI rebuilds the module and compares it byte for byte with the committed one, so build it with `core/build.sh` and
nothing else. A behaviour change needs a test (a Rust test in `core/tests/` or a case in the Python suite); the
recorded data in `core/tests/data/` (`corpus.jsonl.gz`, `web.jsonl.gz`, the regex cases) is a frozen record of the
former Python code and is not re-recorded (see `core/NOTES-port.md`).

## Changing the code

- Keep a change small and focused, and add a test that fails without it. Tests that check masking go next to the existing ones in `tests/`; a masking rule that has a decision-table row in `tests/test_nakliye_karar_tablosu.py` gets a new row there.
- A new masking rule in `core/` gets a test hook and one line in `core/tests/only_adds.rs`: the shared comparison of "rule off" and "rule on" must show that the rule only adds masks (see `core/NOTES-port.md`, "A new rule only adds masks (shared test)").
- Behaviour that the README documents changes together with the README (`README.md`, `README.tr.md` and the topic pages in `docs/` and `docs/tr/`).
- The anonymizer's language-specific parts live in language packs (`wa2md_lang/`, issue #2); see [docs/language-packs.md](docs/language-packs.md) for the interface and how to add a language. Please talk to the maintainers in that issue before a large change to the detection code.

## Releasing (PyPI)

Nothing has been published yet. CI builds the sdist and the wheel on every push and checks them (`twine check --strict`,
`tools/check_dist.py`); no workflow uploads anything. The same check by hand, in a clean checkout:

```
python -m pip install build twine
python -m build
python -m twine check --strict dist/*
python tools/check_dist.py dist
```

Steps that a maintainer has to do in person before the first release (they need their own sign-in):

1. Create a PyPI account and turn on two-factor authentication.
2. In the account's "Publishing" page add a pending trusted publisher: project `wa2md`, owner `murattopcu80`,
   repository `wa2md`, workflow `release.yml`, environment `pypi`. A pending publisher does not reserve the name.
3. In the GitHub repository create the environment `pypi` with a required reviewer.

Then, in a pull request: add `.github/workflows/release.yml` (builds as above and uploads with the trusted publisher, no
token stored), set the version in `wa2md.__version__`, move the CHANGELOG entries under it, and change the install
instructions in both READMEs ("Nothing is published to PyPI").

## Commit style

Use [Conventional Commits](https://www.conventionalcommits.org/): `type(scope): summary`, for example `fix(anonymize): mask a number written with thin spaces` or `docs: explain --review-dir`. Types in use: `feat`, `fix`, `docs`, `test`, `refactor`, `chore`, `ci`. Write the message in English, one logical change per commit, and reference the issue (`refs #12` or `closes #12`).

## Pull requests

Describe what changed and why, and tick the checklist in the pull request template. By contributing you agree that your contribution is licensed under the MIT license of this repository (`LICENSE`).

## Conduct

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
