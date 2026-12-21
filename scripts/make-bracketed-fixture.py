"""Generate a deterministic UTF-8 clipboard fixture for the bracket smoke.

The on-clipboard text uses CRLF. RustShell normalizes CRLF and lone LF to CR
before bracketed paste, so the expected normalized payload is exactly
--normalized-bytes bytes of repeated mixed-script lines plus an ASCII tail.
"""

import argparse
from pathlib import Path


def fnv1a64(data: bytes) -> int:
    value = 0xCBF29CE484222325
    for byte in data:
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("--normalized-bytes", type=int, default=16 * 1024 * 1024)
    args = parser.parse_args()
    if args.normalized_bytes < 2:
        raise SystemExit("--normalized-bytes must be at least 2")
    unit = "RustShell 括注粘贴 0123456789abcdef ~!@#$%^&*()_+{}[]<>?\r".encode("utf-8")
    count, remainder = divmod(args.normalized_bytes, len(unit))
    # The tail stays ASCII so the CR -> CRLF expansion below never splits a
    # multi-byte UTF-8 code point.
    normalized = unit * count + b"x" * remainder
    assert len(normalized) == args.normalized_bytes
    assert len(normalized.decode("utf-8").encode("utf-8")) == args.normalized_bytes
    clipboard_text = normalized.decode("utf-8").replace("\r", "\r\n")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_bytes(clipboard_text.encode("utf-8"))
    print(
        f"normalized_bytes={len(normalized)} clipboard_utf8_bytes={len(clipboard_text.encode('utf-8'))} "
        f"line_endings={count} fnv1a={fnv1a64(normalized):016x}"
    )


if __name__ == "__main__":
    main()
