"""Apply the shared waypoint search to the walk graph of one cave."""

from collections import defaultdict
from functools import lru_cache

from route_search import CORNER_CLEARANCE, ItinerarySearch, portal_sites, site_at


class CaveRouteSearch(ItinerarySearch):
    def __init__(self, walking):
        super().__init__(())
        self.walking = walking
        self.incomplete = walking.incomplete

    def section(self, region):
        return self.walking if self.walking.region == region else None

    @lru_cache(maxsize=256)
    def portals_by_face(self, room):
        portals, unresolved = self.walking.portals(room)
        self.incomplete |= unresolved
        grouped = defaultdict(list)
        for portal in portals:
            grouped[portal.source].append(portal)
        return grouped

    @lru_cache(maxsize=8192)
    def connections(self, region, face):
        walking = self.section(region)
        hops = defaultdict(list)
        for portal in self.portals_by_face(face.placement).get(face, ()):
            for depart, arrive in portal_sites(walking, walking, portal):
                rooms = {depart.face.placement, arrive.face.placement}
                status = walking.handoff(rooms, depart.point.position, arrive.point.position)
                if status == "walkable":
                    hops[depart].append(arrive)
                elif status == "unavailable":
                    self.incomplete = True
        detours = tuple(site for obstacle in walking.obstacles[face.placement]
                       for point in obstacle.footprint(CORNER_CLEARANCE)
                       if (site := site_at(walking, face, point)) is not None)
        return hops, detours
