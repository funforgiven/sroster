"""Search between outdoor sections and native caves on one route."""

from functools import lru_cache

from route_cave_search import CaveRouteSearch
from route_cave_walk import WalkingDungeon
from route_dungeon import CAVE_BIT
from route_search import ItinerarySearch


class RegionalRouteSearch(ItinerarySearch):
    def __init__(self, outdoor, catalog, read_cave, teleports, *, incomplete=False):
        super().__init__(teleports)
        self.outdoor = outdoor
        self.catalog = catalog
        self.read_cave = read_cave
        self.incomplete = incomplete

    @lru_cache(maxsize=8)
    def cave(self, region):
        try:
            return CaveRouteSearch(WalkingDungeon(self.read_cave(region), self.catalog))
        except (OSError, ValueError):
            self.incomplete = True
            return None

    def graph(self, region):
        return self.cave(region) if region >= CAVE_BIT else self.outdoor

    def section(self, region):
        graph = self.graph(region)
        if graph is None:
            return None
        section = graph.section(region)
        self.incomplete |= graph.incomplete
        return section

    def connections(self, region, face):
        graph = self.graph(region)
        if graph is None:
            return {}, ()
        result = graph.connections(region, face)
        self.incomplete |= graph.incomplete
        return result
