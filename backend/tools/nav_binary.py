"""Bounds-checked reads for the exported client navigation formats."""


class Cursor:
    def __init__(self, raw, offset=0):
        self.raw = memoryview(raw)
        self.offset = offset

    def take(self, length):
        end = self.offset + length
        if end > len(self.raw):
            raise ValueError("truncated native navigation data")
        data = self.raw[self.offset:end]
        self.offset = end
        return data

    def read(self, layout):
        return layout.unpack(self.take(layout.size))

    def array(self, layout, count):
        return layout.iter_unpack(self.take(layout.size * count))
