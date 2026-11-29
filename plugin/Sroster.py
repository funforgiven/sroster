"""Sroster phBot telemetry publisher. Configure Config/Sroster.json.

The field collection is adapted from PartyStats in funforgiven/infra.
MIT License

Copyright (c) 2026 funforgiven

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""

import json
import re
import ssl
import threading
import time
from pathlib import Path
from urllib import error, parse, request

from phBot import (
    get_active_skills,
    get_character_data,
    get_config_dir,
    get_inventory,
    get_mastery,
    get_monsters,
    get_party,
    get_profile,
    get_storage,
    get_training_area,
    get_zone_name,
    log,
)

CONFIG = Path(get_config_dir()) / "Sroster.json"
next_report = 0
worker = None
outcome = None
last_message = 0
WEAPONS = {
    "EU_SWORD": "Warrior",
    "EU_TSWORD": "Warrior",
    "EU_AXE": "Warrior",
    "EU_TSTAFF": "Wizard",
    "EU_STAFF": "Cleric",
    "EU_HARP": "Bard",
    "EU_DARKSTAFF": "Warlock",
    "EU_CROSSBOW": "Rogue",
    "EU_DAGGER": "Rogue",
    "CH_BLADE": "Blade",
    "CH_SWORD": "Sword",
    "CH_TBLADE": "Glaive",
    "CH_SPEAR": "Spear",
    "CH_BOW": "Bow",
}


def equipment(item):
    if item and item.get("name"):
        return item["name"] + (f" +{item['plus']}" if item.get("plus") else "")


def collect(me):
    bag = get_inventory() or {}
    slots = bag.get("items") or []
    weapon = slots[6] if len(slots) > 6 else None
    shield = slots[7] if len(slots) > 7 else None
    code = (weapon or {}).get("servername") or ""
    role = next(
        (
            role
            for family, role in WEAPONS.items()
            if code.startswith("ITEM_" + family + "_")
        ),
        None,
    )
    area = get_training_area() or {}
    party = {p["name"] for p in (get_party() or {}).values() if p.get("name")}
    data = {
        key: me.get(key)
        for key in (
            "name",
            "server",
            "level",
            "hp",
            "hp_max",
            "mp",
            "mp_max",
            "sp",
            "dead",
            "x",
            "y",
            "gold",
        )
    }
    # Keep the native account ID in the authenticated envelope. It is never
    # part of a character view; the receiver uses it for account-scoped grants.
    if type(me.get("account_id")) is int and 0 < me["account_id"] < 2**63:
        data["game_account_id"] = me["account_id"]
    data.update(
        version=1,
        at=int(time.time()),
        xp=me.get("current_exp"),
        max_xp=me.get("max_exp"),
        profile=get_profile(),
        camp=area.get("name"),
        radius=area.get("radius"),
        zone=get_zone_name(me["region"]),
        role=role,
        weapon=equipment(weapon),
        shield=equipment(shield),
        party_size=len(party | {me["name"]}),
        masteries={
            v["name"]: v["level"]
            for v in (get_mastery() or {}).values()
            if v.get("name") and v.get("level")
        },
        buffs=sorted(
            {v["name"] for v in (get_active_skills() or {}).values() if v.get("name")}
        ),
    )
    mobs = {}
    for mob in (get_monsters() or {}).values():
        name = (mob.get("name") or "").strip()
        if name:
            mobs[name] = mobs.get(name, 0) + 1
    data["mobs"] = sorted(mobs, key=mobs.get, reverse=True)[:4]
    if slots:
        capacity = bag.get("size") or len(slots)
        data["inventory"] = [
            {"slot": slot, "name": item["name"], "quantity": item.get("quantity"),
             "plus": item.get("plus"), "durability": item.get("durability")}
            for slot, item in enumerate(slots[13:capacity], start=13)
            if item and item.get("name")
        ]
        occupied = sum(1 for item in slots[13:capacity] if item and item.get("servername"))
        data["free_slots"] = max(0, capacity - 13 - occupied)
        data["durability"] = min(
            (
                i["durability"]
                for i in slots[:8]
                if i and isinstance(i.get("durability"), (int, float))
            ),
            default=None,
        )
        data["potions"] = {
            stat.lower(): sum(
                i.get("quantity", 0)
                for i in slots[13:]
                if i
                and re.match(
                    rf"^ITEM_(ETC_{stat}_POTION|(?:MALL|EVENT)_{stat}_SUPERSET)_",
                    i.get("servername") or "",
                )
            )
            for stat in ("HP", "MP")
        }
    storage = get_storage() or {}
    if storage.get("size") and storage.get("items"):
        data["bank_gold"] = storage.get("gold")
    return data


class NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def selected(config, me):
    # An omitted list enrolls every character on this installation. An empty
    # list pauses publishing, which also allows a staged rollout on a shared PC.
    if "characters" not in config:
        return True
    characters = config["characters"]
    return isinstance(characters, list) and any(
        isinstance(entry, dict)
        and entry.get("server") == me["server"]
        and entry.get("name") == me["name"]
        for entry in characters
    )


def send(config, data):
    global outcome
    try:
        endpoint = config["endpoint"]
        url = parse.urlsplit(endpoint)
        if (url.scheme != "https" or not url.hostname or url.username is not None
                or url.password is not None or url.query or url.fragment):
            raise ValueError("Expected an HTTPS report endpoint")
        token = (CONFIG.parent / config["token_file"]).read_text(encoding="ascii").strip()
        if not re.fullmatch(r"sroster_[A-Za-z0-9_-]{43}", token):
            raise ValueError("Invalid installation credential")
        ca_file = config.get("ca_file")
        context = ssl.create_default_context(cafile=str(CONFIG.parent / ca_file) if ca_file else None)
        client = request.build_opener(NoRedirect(), request.HTTPSHandler(context=context))
        report = request.Request(
            endpoint, json.dumps(data, allow_nan=False).encode("utf-8"),
            headers={"Content-Type": "application/json", "Authorization": "Bearer " + token},
            method="POST",
        )
        with client.open(report, timeout=8) as response:
            outcome = "sent" if response.status == 204 else "unexpected response"
    except error.HTTPError as exc:
        outcome = "HTTP " + str(exc.code)
        exc.close()
    except Exception as exc:
        # URLs, settings, and exception messages can contain private values.
        outcome = type(exc).__name__


def event_loop():
    global next_report, worker, last_message, outcome
    now = time.monotonic()
    if now < next_report or (worker and worker.is_alive()):
        return
    next_report = now + 20
    if outcome and outcome != "sent" and now - last_message >= 120:
        log("Sroster: report unavailable (" + outcome + ")")
        last_message = now
    try:
        if not CONFIG.is_file():
            return
        me = get_character_data() or {}
        if not (me.get("name") and me.get("server") and me.get("level")):
            return
        config = json.loads(CONFIG.read_text(encoding="utf-8-sig"))
        if not isinstance(config, dict):
            raise ValueError("Invalid configuration")
        if selected(config, me):
            payload = collect(me)
            worker = threading.Thread(target=send, args=(config, payload), daemon=True)
            worker.start()
    except Exception as exc:
        # Keep API/configuration failures isolated from the game loop.
        outcome = type(exc).__name__
