"""Date order (DD/MM or MM/DD) of WhatsApp Web stamps: the order is decided from what the page shows, not assumed.

WhatsApp Web can write the message stamps as MM/DD/YYYY ('[09:55, 12/11/2026]' is 11 December). When no day above 12
appears, the old code assumed DD/MM, so a chat of 10-12 December was read as October/November. The day dividers
('Yesterday', 'Thursday', ...) name a real date; a stamp under one of them shows which reading is right. All data here
is invented."""
import datetime as dt
import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import wa2md  # noqa: E402
import wa_web  # noqa: E402

TODAY = dt.date(2026, 12, 12)  # a Saturday


def row(stamp_date, hm, divider, name="Ayse"):
    return {"id": "x" + hm + stamp_date, "stamp": f"[{hm}, {stamp_date}] {name}: ", "divider": divider, "meta": hm,
            "system": None, "out": False, "text": "hello", "media": []}


class DateOrderOfWebStamps(unittest.TestCase):
    def dates(self, rows, today=TODAY):
        return [d for d, _ in wa_web.resolve_when(rows, today)]

    def test_us_order_stamps_without_a_day_above_12_follow_the_dividers(self):
        rows = [row("12/9/2026", "21:00", "Wednesday"), row("12/10/2026", "09:55", "Thursday"),
                row("12/11/2026", "10:02", "Yesterday")]
        self.assertEqual(self.dates(rows), [dt.date(2026, 12, 9), dt.date(2026, 12, 10), dt.date(2026, 12, 11)])

    def test_us_order_messages_survive_the_from_filter(self):
        rows = [row("12/10/2026", "09:55", "Thursday"), row("12/11/2026", "10:02", "Yesterday")]
        msgs = wa_web.build_messages(rows, "Sohbet", TODAY)
        kept = wa_web.filter_messages(msgs, dt.date(2026, 12, 10), None, None)
        self.assertEqual([m["dt"].date() for m in kept], [dt.date(2026, 12, 10), dt.date(2026, 12, 11)])

    def test_day_month_order_stays_day_month(self):
        rows = [row("10/12/2026", "09:55", "Thursday"), row("11/12/2026", "10:02", "Yesterday")]
        self.assertEqual(self.dates(rows), [dt.date(2026, 12, 10), dt.date(2026, 12, 11)])

    def test_dotted_day_month_stamps_stay_day_month(self):
        rows = [row("10.12.2026", "09:55", "Thursday"), row("11.12.2026", "10:02", "Yesterday")]
        self.assertEqual(self.dates(rows), [dt.date(2026, 12, 10), dt.date(2026, 12, 11)])

    def test_a_day_above_12_still_decides_first(self):
        rows = [row("13/12/2026", "09:55", "Today"), row("10/12/2026", "09:56", "Today")]
        self.assertEqual(self.dates(rows, dt.date(2026, 12, 13)), [dt.date(2026, 12, 13), dt.date(2026, 12, 10)])

    def test_detect_mdy_uses_anchors_and_keeps_the_old_rules_without_them(self):
        raw = (12, 11, 2026, 9, 55, 0, None)
        self.assertFalse(wa2md.detect_mdy([raw]))                                        # no evidence: DD/MM as before
        self.assertTrue(wa2md.detect_mdy([raw], [(raw, dt.date(2026, 12, 11))]))          # anchor: 11 December
        self.assertFalse(wa2md.detect_mdy([raw], [(raw, dt.date(2026, 11, 12))]))         # anchor: 12 November
        same = (12, 12, 2026, 9, 55, 0, None)
        self.assertFalse(wa2md.detect_mdy([same], [(same, dt.date(2026, 12, 12))]))       # day == month tells nothing
        self.assertTrue(wa2md.detect_mdy([(11, 14, 2026, 9, 0, 0, None)]))               # day above 12 in the 2nd field

    def test_an_undecided_chat_is_reported_without_content(self):
        rows = [row("12/11/2026", "10:02", "11/6/2026")]  # a full-date divider names no date by itself
        report = {}
        wa_web.resolve_when(rows, TODAY, report)
        self.assertTrue(report.get("order_guessed"))
        rows = [row("12/11/2026", "10:02", "Yesterday")]
        report = {}
        wa_web.resolve_when(rows, TODAY, report)
        self.assertFalse(report.get("order_guessed"))


if __name__ == "__main__":
    unittest.main()
