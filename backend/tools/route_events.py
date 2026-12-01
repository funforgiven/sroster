"""Interpret vSRO walk-on event names and tagged mesh boundaries."""

import re

from route_objects import CELL_EVENTS, NO_CELL
from route_terrain import LOCAL


GATE_CODE = re.compile(r"GATE_[A-Za-z0-9]+(?:[_-][A-Za-z0-9]+)*")
EVENT_INDEX = 0x3F
ON_ENTER = 0x40
EVENT_FLAGS = 0xC0
CELL_ENTRY_AND_EXIT = 0xC0


def tagged_gate(mesh, tag, event_flags):
    if tag is None or tag & EVENT_FLAGS != event_flags:
        return None
    index = tag & EVENT_INDEX
    if index >= len(mesh.events):
        return None
    name = mesh.events[index]
    return index if name.isascii() and GATE_CODE.fullmatch(name.upper()) else None


def gate_entries(mesh):
    if not mesh.events:
        return
    cells = ()
    if mesh.flags & CELL_EVENTS:
        cells = tuple(tagged_gate(mesh, cell.event, CELL_ENTRY_AND_EXIT) if cell.flags == 0 else None
                      for cell in mesh.triangles)
    for edge in mesh.inline:
        source, target = edge.cells
        if not edge.flags & LOCAL or target == NO_CELL or source == target:
            continue
        index = tagged_gate(mesh, edge.event, ON_ENTER)
        if index is not None:
            yield edge, (index,)
        elif cells and cells[source] != cells[target]:
            # Boundaries come from the change in cell membership. A seam
            # within one tagged room pad does not enter the event again.
            yield edge, tuple(index for index in (cells[source], cells[target]) if index is not None)
