"""The masking core as shipped (issue #26): the committed module loads under wasmtime and answers; the pack data it
embeds is the export of wa2md_lang/ (no drift); wa2md.py holds no masking rule of its own."""
import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
import wa2md  # noqa: E402
import wa2md_core  # noqa: E402


class Module(unittest.TestCase):
    def test_committed_module_loads_and_answers(self):
        self.assertTrue(os.path.isfile(wa2md_core.WASM))
        with open(wa2md_core.WASM, "rb") as f:
            data = f.read()
        self.assertEqual(data[:4], b"\0asm")
        self.assertIsNone(wa2md_core.available())
        self.assertEqual(wa2md_core.unit("_iban_valid", "GB82 WEST 1234 5698 7654 32"), True)
        self.assertEqual(wa2md_core.unit("_iban_valid", "GB82 WEST 1234 5698 7654 33"), False)

    def test_module_has_no_imports(self):
        """Nothing is handed to the core: no file, network, clock or environment access exists for it."""
        import wasmtime
        module = wasmtime.Module.from_file(wasmtime.Engine(), wa2md_core.WASM)
        self.assertEqual(list(module.imports), [])
        self.assertEqual(sorted(e.name for e in module.exports),
                         ["memory", "wa2md_alloc", "wa2md_call", "wa2md_call_keep", "wa2md_free"])

    def test_a_refused_request_is_an_error_without_stopping_the_core(self):
        with self.assertRaises(wa2md_core.CoreError):
            wa2md_core.call("no_such_op")
        with self.assertRaises(wa2md_core.CoreError):
            wa2md_core.unit("no_such_function")
        self.assertEqual(wa2md._key("ÇELİK"), wa2md_core.unit("_key", "ÇELİK"))

    def test_a_request_larger_than_the_request_buffer(self):
        big = "merhaba " * 40000                       # 320 kB: the kept request buffer grows
        self.assertEqual(wa2md_core.unit("split_line", big), [["text", big.strip()]])
        self.assertEqual(wa2md_core.unit("split_line", "kısa"), [["text", "kısa"]])

    def test_pack_data_in_the_core_is_the_export_of_the_packs(self):
        r = subprocess.run([sys.executable, os.path.join(ROOT, "core", "tools", "export_data.py"), "--check"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_host_keeps_message_identity(self):
        """A message is known to the core by its position; one that is not in msgs is sent along once."""
        tr = wa2md.use_pack("tr")
        try:
            msgs = [{"sender": "Naime Xandor", "lines": ["şifre"]}, {"sender": "Naime Xandor", "lines": ["Kartal.2024"]}]
            a = wa2md.Anonymizer("Deneme", msgs, group=True)
            self.assertEqual(a.text("şifre", msgs[0]), "şifre")
            self.assertEqual(a.text("Kartal.2024", msgs[1]), tr.labels.masks["password"])
            other = {"sender": "Naime Xandor", "lines": ["parola:", "Zorlu61"]}
            self.assertEqual(a.text("parola:", other), "parola:")
            self.assertEqual(a.text("Zorlu61", other), tr.labels.masks["password"])
            self.assertEqual(a.sender("Naime Xandor"), a.labels["Naime Xandor"])
            self.assertIn(a.labels["Naime Xandor"], a._people)
        finally:
            wa2md.use_pack(None)


class NoRulesInTheHost(unittest.TestCase):
    def test_a_collected_anonymizer_does_not_touch_a_request_in_progress(self):
        """The garbage collector may run Anonymizer.__del__ between the steps of another request."""
        msgs, _ = wa2md.parse("11/14/26, 9:00 AM - Ali Veli: selam\n11/14/26, 9:01 AM - Brin Tamsel: tamam\n")

        class Memory:
            """The memory of the module; drops the last handle right after the step `when`."""
            def write(self, store, data, at):
                memory.write(store, data, at)
                if when == "write":
                    dropped.clear()

            def read(self, *a):
                return memory.read(*a)

        def run_and_drop(*a):
            packed = run(*a)
            if when == "run":
                dropped.clear()
            return packed

        text = "Ali Veli bugün geldi, tamam mı?"
        for when in ("write", "run"):
            with self.subTest(after=when):
                kept = wa2md.Anonymizer("Deneme", msgs, 1, None, group=False)
                expected = kept.text(text)
                dropped = [wa2md.Anonymizer("Deneme", msgs, 1, None, group=False)]
                gone = dropped[0]._id
                core = wa2md_core._CORE[0]
                memory, run = core[1], core[4]
                core[1], core[4] = Memory(), run_and_drop
                try:
                    self.assertEqual(kept.text(text), expected)
                finally:
                    core[1], core[4] = memory, run
                self.assertEqual(dropped, [])
                self.assertEqual(kept.text(text), expected)
                with self.assertRaises(wa2md_core.CoreError):       # the handle is freed by the next request
                    wa2md_core.call("anon_state", id=gone)

    def test_wa2md_py_defines_no_engine(self):
        with open(os.path.join(ROOT, "wa2md.py"), encoding="utf-8") as f:
            src = f.read()
        for gone in ("def _scan", "def _special", "def _learn", "_PHONE_UNIVERSAL", "_on_pack", "import phonenumbers",
                     "def _cred_line", "def _tokens"):
            self.assertNotIn(gone, src, gone)


if __name__ == "__main__":
    unittest.main()
