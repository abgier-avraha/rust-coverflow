"""Report the stack a Windows executable reserves for its main thread.

    python3 scripts/pe_stack.py target/x86_64-pc-windows-gnu/release/rust-coverflow.exe

Exists because the mingw default of 2 MiB is not always enough for a Bevy
startup frame, and the only symptom is the process dying with "thread 'main' has
overflowed its stack" before any of the usual logging has run. The linker flag
that raises it lives in .cargo/config.toml.
"""

import struct
import sys

# Offsets within the PE headers. The stack reserve sits at the same place in the
# 32- and 64-bit optional headers, only wider in the latter.
PE_SIGNATURE = 0x3C
OPTIONAL_HEADER = 0x18
MAGIC32PLUS = 0x20B
STACK_RESERVE = 0x48


def stack_reserve(path: str) -> tuple[str, int]:
    with open(path, "rb") as handle:
        image = handle.read()

    pe = struct.unpack_from("<I", image, PE_SIGNATURE)[0]
    if image[pe:pe + 4] != b"PE\0\0":
        raise ValueError(f"{path} is not a PE executable")

    magic = struct.unpack_from("<H", image, pe + OPTIONAL_HEADER)[0]
    reserve = struct.unpack_from("<Q", image, pe + OPTIONAL_HEADER + STACK_RESERVE)[0]
    return ("PE32+" if magic == MAGIC32PLUS else "PE32"), reserve


def main() -> None:
    for path in sys.argv[1:]:
        try:
            kind, reserve = stack_reserve(path)
        except (OSError, ValueError, struct.error) as error:
            print(f"{path}: {error}")
            continue
        flag = "" if reserve >= 8 * 1024 * 1024 else "  <- small, see .cargo/config.toml"
        print(f"{path}: {kind}, main thread stack {reserve} bytes "
              f"({reserve / 1024 / 1024:.2f} MiB){flag}")


if __name__ == "__main__":
    main()