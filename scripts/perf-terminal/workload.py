#!/usr/bin/env python3
"""Generate identical mixed-text terminal input for the host and VM probes."""
import argparse
import random
import string
from pathlib import Path


FORMATS = (
    "\x1b[32m{0:06d}\x1b[0m  Voyager7 log    ASCII0123456789 report summary sample",
    "\x1b[33m{0:06d}\x1b[0m  Station café naïve  UTF-8 中 日  elapsed 010 ms",
    "\x1b[31;1m{0:06d}\x1b[0m  Record Ω λ   totals 0123456789 and verified entries",
    "\x1b[36;4m{0:06d}\x1b[0m  State grüß Ελληνικά  step complete and still valid",
)


def generate_entropy(directory):
    directory.mkdir(parents=True, exist_ok=True)
    rng = random.Random(177)
    alphabet = string.ascii_letters + string.digits + "éΩ中日"
    with (directory / "entropy.bin").open("wb") as output:
        for _ in range(100000):
            color = ";".join(str(rng.randrange(256)) for _ in range(3))
            line = "".join(rng.choices(alphabet, k=72))
            output.write(f"\x1b[38;2;{color}m{line}\x1b[0m\r\n".encode())
    return directory / "entropy.bin"


SUITE_BLOCKS = {
    "ascii": "Voyager7 ASCII streaming test 0123456789 report summary sample\r\n",
    "cursor": "".join(
        f"\x1b[{row};1H\x1b[3{row % 8}mVoyager7 color and cursor paint pass {row:02d}\x1b[0m"
        for row in range(1, 25)
    ),
}


def generate_suite(directory):
    directory.mkdir(parents=True, exist_ok=True)
    for filename, name in (("history", "ascii"), ("burst", "cursor")):
        block = SUITE_BLOCKS[name].encode()
        count = 10_000_000 // len(block)
        (directory / (filename + ".bin")).write_bytes(block * count)
        print(filename, len(block) * count)


def generate(directory):
    directory.mkdir(parents=True, exist_ok=True)
    block = [
        (FORMATS[index % len(FORMATS)].format(index) + "\r\n").encode()
        for index in range(10000)
    ]
    for name, count in (("history", 100_000), ("burst", None)):
        with (directory / (name + ".bin")).open("wb") as output:
            if count:
                output.write(b"".join(block) * (count // len(block)))
                continue
            total = 0
            repeat = b"".join(block)
            while total + len(repeat) <= 50_000_000:
                output.write(repeat)
                total += len(repeat)
            for line in block:
                if total + len(line) > 50_000_000:
                    break
                output.write(line)
                total += len(line)
    for path in directory.glob("*.bin"):
        print(path.name, path.stat().st_size)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--entropy", action="store_true")
    args = parser.parse_args()
    if args.entropy:
        print(generate_entropy(args.directory))
    else:
        generate(args.directory)
