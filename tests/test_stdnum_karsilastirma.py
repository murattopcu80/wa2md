"""Cross-check of the masking core with python-stdnum (issue #12). stdnum is NOT a dependency of wa2md: nothing may
use it to reject a candidate (when in doubt mask), so it only serves as a second opinion in this test.

The table holds invented or published example numbers with the verdict stdnum gives for the number without separators.
Without stdnum the table still runs against the core: its one check digit rule (IBAN mod-97) must give the same
verdict (one listed exception), and numbers that are masked today stay masked. With stdnum installed the column itself is checked. Only the
offline is_valid functions are called.
"""
import importlib
import importlib.util
import os
import re
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, ROOT)
import wa2md  # noqa: E402,F401
import wa2md_core  # noqa: E402
import test_decision_table_en as T  # noqa: E402

# (stdnum module, number, stdnum's verdict)
IBANS = [("iban", n, ok) for ok, n in (
    (True, "TR330006100519786457841326"), (False, "TR340006100519786457841326"),
    (True, "GB29NWBK60161331926819"), (False, "GB30NWBK60161331926819"),
    (True, "IE29AIBK93115212345678"), (False, "IE30AIBK93115212345678"),
    (True, "DE89370400440532013000"), (False, "DE90370400440532013000"),
    (True, "FR1420041010050500013M02606"), (False, "FR1520041010050500013M02606"),
    (True, "NL91ABNA0417164300"), (False, "NL92ABNA0417164300"),
    (True, "ES9121000418450200051332"), (False, "ES9221000418450200051332"),
    (True, "IT60X0542811101000000123456"), (False, "IT61X0542811101000000123456"),
    (True, "CH9300762011623852957"), (False, "CH9400762011623852957"),
    (False, "BE69539007547034"),
    (True, "AT611904300234573201"), (False, "AT621904300234573201"),
    (True, "NO9386011117947"), (False, "NO9486011117947"),
    (True, "PL61109010140000071219812874"), (False, "PL62109010140000071219812874"),
    (True, "AE070331234567890123456"), (False, "AE080331234567890123456"),
    (True, "SA0380000000608010167519"), (False, "SA0480000000608010167519"),
)]
# The one difference: the published Belgian example has right check digits, but stdnum also looks up the bank code and
# rejects it. The core masks it; a validator that rejects would have left it readable.
CORE_ONLY = "BE68539007547034"
OTHERS = [
    ("iban", CORE_ONLY, False),
    ("tr.tckimlik", "10000000078", True), ("tr.tckimlik", "10000000071", False),
    ("tr.vkn", "1234567890", True), ("tr.vkn", "1234567891", False),
    ("us.ssn", "123-45-6789", True), ("us.ssn", "000-45-6789", False),
    ("us.ein", "12-3456789", True), ("us.ein", "07-3456789", False),
    ("us.itin", "912-70-1234", True),
    ("gb.utr", "2234567890", True), ("gb.utr", "3234567890", False),
    ("gb.vat", "GB123456727", True), ("gb.vat", "GB123456721", False),
    ("luhn", "4111111111111111", True), ("luhn", "4111111111111112", False),
    ("eu.vat", "DE136695976", True), ("eu.vat", "DE136695971", False),
]

# masked today with the English pack (by the IBAN rules or another one); no change may make them visible
MASKED = ["IBAN: %s" % n for _, n, ok in IBANS if ok] + [
    "IBAN: " + CORE_ONLY,
    "IBAN: TR33 0006 1005 1978 6457 8413 26",
    "IBAN: TR33-0006-1005-1978-6457-8413-26",     # not by an IBAN rule: the password rule takes it
]

# functions of stdnum that send a number to a web service (written in two parts so that this file does not name them)
ONLINE = tuple(a + b for a, b in (
    ("check_", "kps"), ("check_", "vies"), ("check_", "uid"), ("check_", "dgii"), ("search_", "dgii"),
    ("check_", "nalog"), ("check_", "offeneregister"), ("get_soap_", "client")))


class Core(unittest.TestCase):
    def test_iban_check_digits_give_the_verdict_of_the_table(self):
        for _, number, ok in IBANS:
            self.assertEqual(wa2md_core.unit("_iban_valid", number), ok, number)
        self.assertTrue(wa2md_core.unit("_iban_valid", CORE_ONLY))

    def test_masked_numbers_stay_masked(self):
        for line in MASKED:
            lines, _ = T.run([(T.H, line)])
            self.assertRegex("\n".join(lines), r"^IBAN: \[[a-z\-]+\]$", line)     # one label, nothing of the number

    def test_no_code_names_an_online_function_of_stdnum(self):
        rx = re.compile("|".join(ONLINE))
        read = 0
        for folder, dirs, files in os.walk(ROOT):
            dirs[:] = [d for d in dirs if d not in (".git", "target", "build", "dist")    # nor a venv: it may hold stdnum
                       and not os.path.isfile(os.path.join(folder, d, "pyvenv.cfg"))]
            for name in files:
                if name.endswith((".py", ".rs", ".js")):
                    with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as fh:
                        self.assertIsNone(rx.search(fh.read()), os.path.join(folder, name))
                    read += 1
        self.assertGreater(read, 10)


@unittest.skipUnless(importlib.util.find_spec("stdnum"), "python-stdnum is not installed (optional, this test only)")
class Stdnum(unittest.TestCase):
    def test_the_verdict_column_is_stdnums(self):
        for module, number, ok in IBANS + OTHERS:
            check = importlib.import_module("stdnum." + module).is_valid
            self.assertEqual(bool(check(re.sub(r"[ -]", "", number))), ok, (module, number))


if __name__ == "__main__":
    unittest.main()
