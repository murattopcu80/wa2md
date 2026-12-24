"""tools/build_common_lists.py (#13): book list, fetch step, input record, reproducible output. Offline: the fetch
step gets a fake opener, the corpus is a few invented sentences."""
import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOL = os.path.join(HERE, "tools", "build_common_lists.py")
sys.path.insert(0, os.path.join(HERE, "tools"))
import build_common_lists as tool  # noqa: E402

LEXEMES = b"lem,c\r\nlamp,http://www.wikidata.org/entity/Q1084\r\nboat,http://www.wikidata.org/entity/Q1084\r\n"
BOOK = ("header words zebra\n*** START OF THE PROJECT GUTENBERG EBOOK X ***\nthe lamps and a boat\n"
        "*** END OF THE PROJECT GUTENBERG EBOOK X ***\nlicence words zebra\n")


def put(path, data):
    with open(path, "wb") as f:
        f.write(data if isinstance(data, bytes) else data.encode("utf-8"))


def get(path):
    with open(path, "rb") as f:
        return f.read()


class Base(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = tmp.name
        self.books = self.path("books.tsv")
        self.dl = self.path("dl")
        self.sums = self.path("inputs.sha256")
        put(self.books, "# invented\n901\tThe Lamp\t1900\n902\tThe Boat\t1901\n")
        put(self.path("given.txt"), "\n".join(sorted(tool.TR_WORDS)) + "\n")
        self.asked, self.pauses = [], []
        self.served = {"901": BOOK, "902": BOOK}

    def path(self, *parts):
        return os.path.join(self.tmp, *parts)

    def opener(self, request, timeout=None):
        self.asked.append(request)
        if "sparql" in request.full_url:
            return io.BytesIO(LEXEMES)
        return io.BytesIO(self.served[request.full_url.rsplit("/pg", 1)[1][:-4]].encode("utf-8"))

    def fetch(self, directory=None):
        return tool.fetch(tool.read_books([self.books]), directory or self.dl, self.sums, "2030-01-02",
                          opener=self.opener, sleep=self.pauses.append)

    def build(self, out, seed="0"):
        os.makedirs(self.path(out))
        r = subprocess.run([sys.executable, TOOL, "--books", self.books, "--corpus", self.dl, "--sums", self.sums,
                            "--given", self.path("given.txt"), "--out", self.path(out)],
                           capture_output=True, text=True, env=dict(os.environ, PYTHONHASHSEED=seed))
        self.assertEqual(r.returncode, 0, r.stderr)
        return r


class Fetch(Base):
    def test_fetches_the_listed_books_politely_from_the_mirror(self):
        self.assertEqual(self.fetch(), [])
        self.assertEqual(sorted(os.listdir(self.dl)), ["lexemes-en.csv", "pg901.txt", "pg902.txt"])
        self.assertEqual(len(self.asked), 3)
        self.assertEqual(len(self.pauses), 2)
        self.assertTrue(all(p >= 2 for p in self.pauses))
        for request in self.asked:
            self.assertNotIn("www.gutenberg.org", request.full_url)
            self.assertEqual(request.get_header("User-agent"), "wa2md-list-builder/1.0")
        record = get(self.sums).decode()
        for name in os.listdir(self.dl):
            self.assertIn("  " + name + "\n", record)
        self.assertIn("# retrieved: 2030-01-02\n", record)

    def test_a_file_that_is_there_is_not_fetched_again(self):
        self.fetch()
        del self.asked[:]
        self.fetch()
        self.assertEqual(self.asked, [])

    def test_an_input_that_changed_upstream_is_reported(self):
        self.fetch()
        self.served["902"] = BOOK.replace("boat", "lamp")
        self.assertEqual(self.fetch(self.path("again")), ["changed: pg902.txt"])


class Build(Base):
    def test_same_inputs_give_byte_identical_output(self):
        self.fetch()
        self.build("a", seed="1")
        r = self.build("b", seed="2")
        self.assertEqual(get(self.path("a", "en-common.txt")), get(self.path("b", "en-common.txt")))
        self.assertEqual(get(self.path("a", "tr-common.txt")), get(self.path("b", "tr-common.txt")))
        self.assertEqual(r.stderr, "")
        text = get(self.path("a", "en-common.txt")).decode()
        words = [w for w in text.splitlines() if not w.startswith("#")]
        self.assertIn("lamps", words)
        self.assertNotIn("zebra", words)
        self.assertIn("retrieved 2030-01-02", text)
        self.assertIn("901,902", text)

    def test_a_changed_input_is_reported(self):
        self.fetch()
        put(self.path("dl", "pg901.txt"), BOOK + "more\n")
        self.assertIn("changed: pg901.txt", self.build("a").stderr)

    def test_only_the_listed_books_are_read(self):
        self.fetch()
        put(self.path("dl", "pg999.txt"), BOOK)
        self.assertIn("2 books", self.build("a").stdout)

    def test_a_listed_book_that_is_missing_stops_the_build(self):
        self.fetch()
        os.remove(self.path("dl", "pg902.txt"))
        with self.assertRaises(AssertionError) as caught:
            self.build("a")
        self.assertIn("pg902.txt", str(caught.exception))


class Lists(unittest.TestCase):
    def test_the_book_lists_hold_the_54_books_of_the_committed_list(self):
        with open(os.path.join(HERE, "adlar", "en-common.txt"), encoding="utf-8") as f:
            header = next(ln for ln in f if "numbers:" in ln)
        committed = header.split("numbers:")[1].split(")")[0].strip().split(",")
        base = tool.read_books([os.path.join(HERE, "tools", "books_en.tsv")])
        self.assertEqual([str(b[0]) for b in base], committed)
        both = tool.read_books([os.path.join(HERE, "tools", n) for n in ("books_en.tsv", "books_en_more.tsv")])
        self.assertGreaterEqual(len(both), 140)


if __name__ == "__main__":
    unittest.main()
