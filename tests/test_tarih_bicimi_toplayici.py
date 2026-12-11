"""Collector side of the date order: the --from stop check must not read '12/10/2026' (10 December in MM/DD) as 12 October.

wa_collect.js runs in a bare node context (no page). All data here is invented."""
import json
import os
import shutil
import subprocess
import sys
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COLLECT_JS = os.path.join(HERE, "wa2md_assets", "wa_collect.js")

NODE = shutil.which("node")


@unittest.skipUnless(NODE, "node yok")
class CollectorDateOrder(unittest.TestCase):
    """The --from stop check without a page."""

    def call(self, expr):
        js = ("const fs=require('fs'),vm=require('vm');"
              "const ctx={console,setTimeout,clearTimeout,setInterval,clearInterval,MessageChannel,Date,TextEncoder,"
              "TextDecoder,URL,navigator:{language:'en-US'},document:{},location:{}};ctx.window=ctx;vm.createContext(ctx);"
              "vm.runInContext(fs.readFileSync(process.argv[1],'utf8'),ctx);"
              "const w=ctx.__waCollect;process.stdout.write(JSON.stringify(" + expr + "));")
        out = subprocess.run([NODE, "-e", js, COLLECT_JS], capture_output=True, text=True, timeout=60)
        self.assertEqual(out.returncode, 0, out.stderr[-300:])
        return json.loads(out.stdout)

    def test_ambiguous_stamp_is_read_as_the_latest_valid_day(self):
        # '12/10/2026' is 10 December or 12 October; unless one reading is proved, scrolling must not stop on it
        self.assertEqual(self.call("w.stampDay('[09:55, 12/10/2026] A: ', null, 20261212)"), 20261210)
        self.assertEqual(self.call("w.stampDay('[09:55, 12/10/2026] A: ', true, 20261212)"), 20261210)
        self.assertEqual(self.call("w.stampDay('[09:55, 12/10/2026] A: ', false, 20261212)"), 20261012)

    def test_a_future_reading_is_not_plausible(self):
        # on 12 November, '12/11/2026' cannot be 11 December
        self.assertEqual(self.call("w.stampDay('[09:55, 12/11/2026] A: ', null, 20261112)"), 20261112)

    def test_oldest_day_of_a_chat_uses_the_proved_order(self):
        us = ["[09:55, 12/10/2026] A: ", "[09:56, 12/11/2026] A: "]
        self.assertEqual(self.call("w.oldestStampDay(" + json.dumps(us) + ", 20261212)"), 20261210)
        proved_dmy = ["[09:55, 12/10/2026] A: ", "[09:56, 13/10/2026] A: "]
        self.assertEqual(self.call("w.oldestStampDay(" + json.dumps(proved_dmy) + ", 20261213)"), 20261012)
        proved_mdy = ["[09:55, 12/10/2026] A: ", "[09:56, 12/13/2026] A: "]
        self.assertEqual(self.call("w.oldestStampDay(" + json.dumps(proved_mdy) + ", 20261213)"), 20261210)


if __name__ == "__main__":
    unittest.main()
