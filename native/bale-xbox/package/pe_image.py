"""What a Windows library or program imports and exports, read from the file: this machine may have no dumpbin."""

import struct

EXPORTS, IMPORTS = 0, 1


class PeImage:
    """A 64-bit image. The offsets are those of Microsoft's "PE Format"."""

    def __init__(self, content: bytes):
        self.content = content
        header = self.number("<I", 0x3C)
        if content[:2] != b"MZ" or content[header : header + 4] != b"PE\0\0":
            raise ValueError("not a Windows library or program")
        count, optional_size = self.number("<H", header + 6), self.number("<H", header + 20)
        optional = header + 24
        if self.number("<H", optional) != 0x20B:
            raise ValueError("not a 64-bit library or program")
        self.directories = optional + 112
        self.sections = [
            struct.unpack_from("<IIII", content, optional + optional_size + 40 * each + 8) for each in range(count)
        ]

    def number(self, layout: str, offset: int) -> int:
        return struct.unpack_from(layout, self.content, offset)[0]

    def offset(self, address: int) -> int:
        """Where the file has what lies at an address of the loaded image."""
        for size, start, raw_size, raw in self.sections:
            if start <= address < start + max(size, raw_size):
                return address - start + raw
        raise ValueError(f"no section holds address {address:#x}")

    def text(self, address: int) -> str:
        start = self.offset(address)
        return self.content[start : self.content.index(0, start)].decode("ascii")

    def imports(self) -> list[str]:
        """The libraries that Windows loads with this one."""
        address = self.number("<I", self.directories + 8 * IMPORTS)
        names = []
        while address and (name := self.number("<I", self.offset(address) + 12)):
            names.append(self.text(name))
            address += 20
        return names

    def exports(self) -> list[str]:
        address = self.number("<I", self.directories + 8 * EXPORTS)
        if not address:
            return []
        table = self.offset(address)
        count, names = self.number("<I", table + 24), self.offset(self.number("<I", table + 32))
        return [self.text(self.number("<I", names + 4 * each)) for each in range(count)]
