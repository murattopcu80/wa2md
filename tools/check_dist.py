"""Compare a built sdist and wheel with the files git tracks (issue #19). Run after `python -m build`, in a checkout:

    python tools/check_dist.py dist

The wheel holds exactly the run-time files (top-level modules, dictionaries, language packs, collector, core module)
and the two licence files. The sdist holds tracked files and packaging metadata only, and everything needed to test
and to rebuild. Nothing is uploaded."""
import glob
import os
import subprocess
import sys
import tarfile
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PACKAGES = ("adlar/", "wa2md_assets/", "wa2md_lang/")
SOURCE = PACKAGES + ("core/", "docs/", "tests/", "tools/")
LICENCES = ("LICENSE", "DATA-LICENSES.md")
METADATA = ("METADATA", "WHEEL", "RECORD", "entry_points.txt", "top_level.txt")


def tracked():
    out = subprocess.check_output(["git", "-C", ROOT, "ls-files", "-z"])
    return {name for name in out.decode("utf-8").split("\0") if name}


def only(pattern):
    found = glob.glob(pattern)
    if len(found) != 1:
        sys.exit("expected exactly one %s, found %d" % (pattern, len(found)))
    return found[0]


def main(dist):
    files = tracked()
    runtime = {f for f in files if f.startswith(PACKAGES) or ("/" not in f and f.endswith(".py"))}

    with zipfile.ZipFile(only(os.path.join(dist, "*.whl"))) as whl:
        names = set(whl.namelist())
    info = sorted(n for n in names if n.split("/")[0].endswith(".dist-info"))
    prefix = info[0].split("/")[0] + "/" if info else "?.dist-info/"
    wheel = runtime | {prefix + n for n in METADATA} | {prefix + "licenses/" + n for n in LICENCES}

    with tarfile.open(only(os.path.join(dist, "*.tar.gz"))) as tar:
        sdist = {m.name.split("/", 1)[1] for m in tar.getmembers() if m.isfile()}
    generated = {n for n in sdist if n in ("PKG-INFO", "setup.cfg") or n.startswith("wa2md.egg-info/")}
    wanted = runtime | {f for f in files if f.startswith(SOURCE)} | set(LICENCES) | {"pyproject.toml", "README.md"}

    problems = (["wheel lacks " + n for n in sorted(wheel - names)] +
                ["wheel has extra " + n for n in sorted(names - wheel)] +
                ["sdist lacks " + n for n in sorted(wanted - sdist)] +
                ["sdist has extra " + n for n in sorted(sdist - generated - files)])
    for line in problems:
        print(line)
    print("wheel %d files, sdist %d files, %d problems" % (len(names), len(sdist), len(problems)))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "dist")))
