"""What the PyPI project page needs from README.md (issue #19). Offline and without a build; the built sdist and wheel
are checked by tools/check_dist.py in CI."""
import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO_FILE = "https://github.com/murattopcu80/wa2md/blob/main/"
TARGET = re.compile(r"\]\(\s*([^)\s]+)")        # the target of every Markdown link and image, also of a linked badge


def read(name):
    with open(os.path.join(ROOT, name), encoding="utf-8") as fh:
        return fh.read()


class ProjectPage(unittest.TestCase):
    """PyPI shows README.md outside the repository: a relative link or image is broken there."""

    def test_every_link_and_image_is_absolute(self):
        targets = TARGET.findall(read("README.md"))
        self.assertTrue(targets)
        self.assertEqual([t for t in targets if not t.startswith(("https://", "#"))], [])

    def test_links_into_the_repository_point_to_existing_files(self):
        for target in TARGET.findall(read("README.md")):
            if target.startswith(REPO_FILE):
                path = target[len(REPO_FILE):].split("#")[0]
                self.assertTrue(os.path.isfile(os.path.join(ROOT, path)), target)


if __name__ == "__main__":
    unittest.main()
