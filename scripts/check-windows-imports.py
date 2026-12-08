#!/usr/bin/env python3
"""Fail if a Windows exe needs DLLs that a plain Windows PC may not have.

    check-windows-imports.py PATH-TO-EXE

The game must start on a fresh Windows 10 or 11 install. Microsoft's Visual
C++ runtime (VCRUNTIME140.dll, MSVCP140.dll) and the Universal C runtime's
api-ms-win-crt-* forwarders are not always there, and GitHub's runners have
them, so a smoke run there cannot notice. scripts/bundle-windows.ps1 links
the C runtime into the exe (+crt-static); this checks that it did, by reading
the exe's import table. Runs anywhere (it only reads the file).
"""
import struct
import sys

# Lower-case name prefixes of DLLs that come with the Visual C++
# Redistributable or the Universal C runtime, not with every Windows.
NOT_ON_EVERY_PC = ("vcruntime", "msvcp", "concrt", "vccorlib", "ucrtbase", "api-ms-win-crt-")


def imported_dlls(data):
    """The DLL names in a PE file's import directory."""
    (pe,) = struct.unpack_from("<I", data, 0x3C)
    if data[pe : pe + 4] != b"PE\0\0":
        raise ValueError("not a PE file")
    sections = struct.unpack_from("<H", data, pe + 6)[0]
    optional_size = struct.unpack_from("<H", data, pe + 20)[0]
    optional = pe + 24
    magic = struct.unpack_from("<H", data, optional)[0]
    # The data directories start after the fixed fields: 96 bytes for PE32,
    # 112 for PE32+ (64-bit). Entry 1 is the import directory.
    directories = optional + (112 if magic == 0x20B else 96)
    import_rva = struct.unpack_from("<I", data, directories + 8)[0]
    table = optional + optional_size

    def offset(rva):
        for i in range(sections):
            s = table + 40 * i
            vsize, vaddr, rsize, raw = struct.unpack_from("<IIII", data, s + 8)
            if vaddr <= rva < vaddr + max(vsize, rsize):
                return rva - vaddr + raw
        raise ValueError(f"address {rva:#x} is in no section")

    names = []
    at = offset(import_rva)
    while True:
        # Each 20-byte descriptor holds the name's address at byte 12; an
        # all-zero descriptor ends the list.
        name_rva = struct.unpack_from("<I", data, at + 12)[0]
        if name_rva == 0:
            return names
        start = offset(name_rva)
        names.append(data[start : data.index(b"\0", start)].decode("ascii"))
        at += 20


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as f:
        dlls = imported_dlls(f.read())
    bad = [d for d in dlls if d.lower().startswith(NOT_ON_EVERY_PC)]
    print(f"{sys.argv[1]} imports: {', '.join(dlls)}")
    if bad:
        print(
            f"error: it needs {', '.join(bad)}, which a Windows PC without the Visual C++ "
            "runtime lacks, so the game would not start there. Build with "
            "-C target-feature=+crt-static (scripts/bundle-windows.ps1)."
        )
        sys.exit(1)
    print("ok: only DLLs every Windows has")


if __name__ == "__main__":
    main()
