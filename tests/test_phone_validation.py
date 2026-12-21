"""Phone candidates are masked whatever their country code or length (issue #2, issue #26).

Every candidate of the phone pattern is masked: national shapes of the packs, '+<country> ...' and '00 <country> ...',
also when the country code is unknown or the length is impossible for that country (over-masking is the safe side).
The optional 'phonenumbers' validation, which left such impossible international candidates as text, was removed with
the move of the masking engine to the core (issue #26): the core has no such validation.
All numbers are invented or from reserved example ranges.
"""
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import wa2md  # noqa: E402,F401
import test_decision_table_en as T  # noqa: E402

ALWAYS = [
    ("call 07700 900123", "call [phone]"),
    ("ring 202-555-0147", "ring [phone]"),
    ("+44 7700 900123 today", "[phone] today"),
    ("+1 202 555 0147 ext. 12", "[phone]"),
    ("00 44 7700 900123", "[phone]"),
]
IMPOSSIBLE = [                      # unknown country code, impossible length: masked all the same
    "call +999 123 456 789",
    "call +1 202 555 01",
]


def out(line):
    lines, _ = T.run([(T.H, line)])
    return "\n".join(lines)


class EveryCandidate(unittest.TestCase):
    def test_every_candidate_is_masked(self):
        for line, exp in ALWAYS:
            self.assertEqual(out(line), exp)
        for line in IMPOSSIBLE:
            self.assertEqual(out(line), "call [phone]", line)

    def test_no_optional_validation_package_is_read(self):
        self.assertFalse(hasattr(wa2md, "_phonenumbers"))


if __name__ == "__main__":
    unittest.main()
