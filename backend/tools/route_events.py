"""Interpret vSRO walk-on event names and inline edge tags."""

import re

from route_terrain import LOCAL


GATE_CODE = re.compile(r"GATE_[A-Za-z0-9]+(?:[_-][A-Za-z0-9]+)*")
EVENT_INDEX = 0x3F
ON_ENTER = 0x40
EVENT_FLAGS = 0xC0


def gate_entry_index(mesh, edge):
    tag = edge.event
    if tag is None or tag & EVENT_FLAGS != ON_ENTER or not edge.flags & LOCAL:
        return None
    index = tag & EVENT_INDEX
    if index >= len(mesh.events):
        return None
    name = mesh.events[index]
    return index if name.isascii() and GATE_CODE.fullmatch(name.upper()) else None
