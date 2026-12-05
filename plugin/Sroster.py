"""Sroster phBot publisher. Enroll with Config/Sroster.token.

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

import base64
import gzip
import hashlib
import ipaddress
import json
import math
import os
import re
import queue
import socket
import ssl
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from collections import Counter, deque, namedtuple
from copy import copy, deepcopy
from datetime import date
from functools import lru_cache, partial
from html.parser import HTMLParser
from http.client import HTTPSConnection
from importlib import util
from itertools import chain, islice
from pathlib import Path
from types import SimpleNamespace
from urllib import error, parse, request

import phBot
try:
    import QtBind
except ImportError:
    QtBind = None
from phBot import (
    get_character_data,
    get_config_dir,
    get_inventory,
    get_monsters,
    get_party,
    get_profile,
    get_training_area,
    get_zone_name,
    log,
    start_bot,
    stop_bot,
)

CONFIG = Path(get_config_dir()) / "Sroster.json"
DEFAULT_PUBLISHER_ENDPOINT = "https://sroster.fahrican.com/v1/report"
DEFAULT_CREDENTIAL_FILE = "Sroster.token"
publisher_dependencies = str(CONFIG.with_name("SrosterPublisher"))
sys.path.insert(0, publisher_dependencies)
try:
    import websocket
except ImportError:
    websocket = None
finally:
    sys.path.remove(publisher_dependencies)

# The durable report anchors the live streams. Native callbacks and changed readings
# have independent delivery, and a forced readback can advance the next report.
PUBLISHER_SNAPSHOT_SECONDS = 30
PUBLISHER_RETRY_SECONDS = 5
LIVE_MEASUREMENT_SECONDS = 1
LIVE_DETAIL_SECONDS = 3
LIVE_WORK_POLL_SECONDS = 2
NATIVE_ROUTE_COOLDOWN_SECONDS = 5
next_report = 0
last_snapshot_at = None
worker = None
outcome = None
last_message = 0
command_worker = None
pending = queue.Queue(maxsize=1)
next_poll = 0
route_worker = None
pending_route = queue.Queue(maxsize=1)
next_route_poll = 0
last_route_attempt = float("-inf")
next_reverse = 0
reverse_arrival = None
town_arrival = None
active_config = None
last_containers = None
last_social = None
last_quest_catalog = None
observed_guild_scope = None
event_buffer = deque(maxlen=1024)
WALLET_REPORT_EVENTS = {"gold_exchange_events": "exchange_gold", "storage_transfer_events": "storage_transfer"}
event_lock = threading.Lock()
# phBot can clear native character data before announcing a disconnect.
# These three values are owned by the native event thread.
game_loading = False
game_epoch = 0
gold_location_epoch = 0
PUBLISHER_SESSION = uuid.uuid4()
active_game_frame = None
lost_game_scope = None
last_confirmed_game_frame = None
disconnect_request = None
party_membership = None
native_transitions = {}
EVENT_TYPES = {
    0: "unique", 1: "hunter", 2: "thief", 3: "transport_death", 4: "attack", 5: "rare_drop",
    6: "drop", 7: "death", 8: "alchemy", 9: "gm", 10: "level_up",
}
LIVE_CALLBACK_KINDS = frozenset(EVENT_TYPES.values())
MAP_EVENT_TYPES = {"death", "drop", "rare_drop"}
MESSAGE_ARRIVAL_TYPES = {2: "private_message", 3: "gm_message"}
session_event_scope = None
session_events = {}
item_models = {}
item_catalog_cache = None
spawn_layout_cache = None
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


# Only explicitly selected gameplay scalars from the active saved profile may leave the PC.
PROTECTION_FIELDS = {
    "toggle": (
        "UseHP", "UseHPGrains", "Prefer HP Grains",
        "SitHP", "UseVigorHP", "UseMP",
        "UseMPGrains", "Prefer MP Grains", "SitMP",
        "UseVigorMP", "UseUni", "UsePurification",
        "UseInvisibleDetect", "UseRecoveryPet", "UseRecoveryHorse",
        "TransportCure", "HGP", "Socket Stone of Liberation",
        "Socket Stone of Stamina", "Socket Stone of Recovery", "Socket Stone of Magic Power",
        "Socket Stone of Block", "Socket Stone of Iron Wall", "Socket Stone of Concentration",
        "Socket Stone of Rapidity",
    ),
    "percent": (
        "HPUsePercent", "HPSitPercent", "VigorHPUsePercent",
        "MPUsePercent", "MPSitPercent", "VigorMPUsePercent",
        "RecoveryPetPercent", "RecoveryHorsePercent", "HGP At Amount",
        "Socket Stone of Stamina Percent", "Socket Stone of Recovery Percent", "Socket Stone of Magic Power Percent",
        "Socket Stone of Block Percent", "Socket Stone of Iron Wall Percent",
    ),
    "ms": (
        "HPUseDelay", "VigorHPDelay", "MPUseDelay",
        "VigorMPDelay", "UniversalDelay", "PurificationDelay",
    ),
}
# A null bound identifies a boolean. Integers have an inclusive maximum.
# Clock fields store the native 24-hour time without a date or offset.
PROTECTION_CLOCK = re.compile(r"(?:[01][0-9]|2[0-3]):[0-5][0-9]")
RETURN_FIELDS = {
    "HP": None,
    "HPReturnAmount": 1000,
    "MP": None,
    "Universal": None,
    "Vigor": None,
    "Arrows/Bolts": None,
    "Speed": None,
    "Inventory": None,
    "Weapon Durability": None,
    "Shield Durability": None,
    "Armor Durability": None,
    "Union Party Tickets": None,
    "Energy of Life": None,
    "ReturnBeforeNextHour": None,
    "ReturnBeforeNextHourMinutes": 59,
    "ReturnEvery": None,
    "ReturnEveryMinutes": 100000,
    "ReturnAt": None,
    "ReturnAtTime": "clock",
    "ReturnAtStop": None,
    "ReturnAndDisconnect": None,
    "ReturnAndDisconnectMinutes": 100000,
    "ReturnStyria": None,
    "ReturnStyriaTimeUTC": "clock",
    "ReturnStyriaStop": None,
    "ReturnPartyLessThan": None,
    "ReturnPartyLessThanAmount": 8,
    "Disconnect": None,
    "DisconnectMinutes": 100000,
    "Reset Play Time": None,
    "Reset Play Time Ratio": 100,
    "Death": None,
    "ReturnImmediatelyDeadOutsideTrainingArea": None,
    "ReturnIfNotAttackedWithin": None,
    "ReturnIfNotAttackedWithinMinutes": 100000,
    "Unique": None,
    "TransportDeath": None,
    "ReturnPinkStatus": None,
    "ReturnMurderStatus": None,
    "TeleportWait": 600000,
    "Pet Recovery": None,
    "Pet Revive": None,
    "Pet Feed": None,
    "Pet Abnormal State": None,
    "Transport Recovery": None,
    "Pick Pet Full": None,
}
STAT_FIELDS = {
    "Add": None,
    "Str": 1000,
    "Int": 1000,
}
ACTIVATION_MONSTER_FIELDS = {
    "Attacking": None,
    "Attacking Amount": 2_147_483_647,
    "Giant": None,
    "Party General": None,
    "Party Champion": None,
    "Party Giant": None,
    "Titan": None,
    "Elite": None,
    "Strong": None,
    "Event": None,
    "Unique": None,
    "Pillars": None,
}
PROTECTION_SCALAR_FIELDS = {
    "return.": RETURN_FIELDS,
    "revive.": {
        "ReturnIfNotResd": None,
        "ReturnIfNotResdMinutes": 100000,
        "UseResurrectionScroll": None,
        "UseResurrectionScrollDelay": 86400,
    },
    "berserk.": {**ACTIVATION_MONSTER_FIELDS, "Full": None, "Full Not Attacking": None, "Script": None},
    "spirit.": {**ACTIVATION_MONSTER_FIELDS, "Ready": None, "Ready Not Attacking": None},
    "stat.": STAT_FIELDS,
    "scroll.": {name: None for name in (
        "Accuracy", "Strength", "Intelligence", "Damage Increase", "Damage Absorption", "HP Increase", "MP Increase",
        "Subscription Card", "Skill Point", "Evasion", "EXP Increase", "SP EXP Increase", "Speed", "Trigger",
        "EXPTickets", "SPEXPTickets", "ScrollsBottingOnly", "ScrollsTracingOnly", "Premium",
    )},
    "town.": {"Switch Primary Weapon": None, "StopDeath": None, "StopDieAmount": 1000, "StopDeathJustice": None,
              "RemoveBerserk": None, "RemoveInvisible": None},
    "skills.": {"StopBotGreyBar50": None, "StopBotGreyBar": None},
    "loop.": {name: None for name in (
        "Respawn Job Transport", "DisconnectGMSpawn", "Disconnect Attacking", "Stop Thief Found", "Only Repair Equipped",
    )},
    "monster.": {"Priority": None},
    "target.": {"Attack Quest Monster": None},
}
last_profile_settings = {}
TRAINING_REVISION_KEY = os.urandom(32)
MAX_PROFILE_BYTES = 4_194_304


def read_native_profile(native, expected):
    if not isinstance(native, str) or not native:
        return None
    try:
        root = CONFIG.parent.resolve()
        path = Path(native).resolve(strict=True)
        if path.parent != root or path.name.casefold() != expected.casefold() or not path.is_file():
            return None
        # Bound the read even if phBot replaces its file between stat and open.
        with path.open("rb") as stream:
            raw = stream.read(MAX_PROFILE_BYTES + 1)
        if len(raw) > MAX_PROFILE_BYTES:
            return None
        profile = json.loads(raw.decode("utf-8-sig"))
        return profile if isinstance(profile, dict) else None
    except (OSError, ValueError, RuntimeError):
        return None


def protection_sections(profile):
    town = profile.get("Town")
    return {
        "": profile.get("AutoPotions"),
        "return.": town.get("Return") if isinstance(town, dict) else None,
        "revive.": profile.get("Auto Resurrect"),
        "berserk.": profile.get("Berserk"),
        "spirit.": profile.get("Devil's Spirit"),
        "stat.": profile.get("Stat Points"),
        "scroll.": profile.get("Scrolls"),
        "town.": town,
        "skills.": profile.get("Skills"),
        "loop.": profile.get("Loop"),
        "monster.": profile.get("Monster Priority"),
        "target.": profile if "Attack Quest Monster" in profile else None,
    }


def protection_fields(profile):
    if profile is None:
        return None
    values = {}
    sections = protection_sections(profile)
    potions = sections[""]
    if isinstance(potions, dict):
        for unit, fields in PROTECTION_FIELDS.items():
            for key in fields:
                v = potions.get(key)
                if ((unit == "toggle" and type(v) is bool)
                        or (unit == "percent" and type(v) in (int, float) and 0 <= v <= 100)
                        or (unit == "ms" and type(v) is int and 0 <= v <= 600000)):
                    values[key] = v
    for prefix, rules in PROTECTION_SCALAR_FIELDS.items():
        section = sections[prefix]
        if isinstance(section, dict):
            for key, rule in rules.items():
                v = section.get(key)
                if ((rule is None and type(v) is bool)
                        or (type(rule) is int and type(v) is int and 0 <= v <= rule)
                        or (rule == "clock" and isinstance(v, str) and PROTECTION_CLOCK.fullmatch(v))):
                    values[prefix + key] = v
    # Shared sections such as Loop and Skills can exist on profiles that lack Protection values.
    primary = ("", "return.", "berserk.", "spirit.", "stat.", "scroll.", "monster.")
    return values if values or any(isinstance(sections[key], dict) for key in primary) else None


def protection_revision(session, profile, values):
    return mastery_revision(session, "protection:" + profile, values)


def edit_protection(saved, current, changes):
    if not isinstance(changes, dict) or not changes or not changes.keys() <= current.keys():
        return None
    updated = deepcopy(saved)
    sections = protection_sections(updated)
    for key, value in changes.items():
        prefix, separator, name = key.partition(".")
        namespace = prefix + separator
        if namespace in PROTECTION_SCALAR_FIELDS:
            sections[namespace][name] = value
        else:
            sections[""][key] = value
    result = protection_fields(updated)
    # Reading the same native schema also validates each changed scalar's type and bounds.
    if result is None or result.keys() != current.keys() or result == current:
        return None
    return result, updated


def valid_label(name, limit=120):
    return (isinstance(name, str) and 0 < len(name) <= limit and bool(name.strip())
            and not any(ord(ch) < 32 or 127 <= ord(ch) <= 159 or 0xD800 <= ord(ch) <= 0xDFFF for ch in name))


ATTACK_SECTIONS = {"skills": "Skills", "revive": "Auto Resurrect", "town": "Town", "lure": "Lure"}
ATTACK_FIELDS = {
    "skills": {
        "CastInOrder": ("toggle", None),
        "PrioritizeTopSkills": ("toggle", None),
        "DontCastSkills": ("toggle", None),
        "ProtectPartyMembers": ("toggle", None),
        "AttackLowerMonsterFirst": ("toggle", None),
        "UseLowerSkills": ("toggle", None),
        "Switch After DOT": ("toggle", None),
        "KillSteal": ("toggle", None),
        "DOT Count": ("count", 100),
        "Ignore DOT Giants": ("toggle", None),
        "Slower Attack": ("toggle", None),
        "Lagtastic": ("toggle", None),
        "SelectNearbyUnique": ("toggle", None),
        "SelectNearbyTitans": ("toggle", None),
        "SelectNearbyPKPlayers": ("toggle", None),
        "Teleport Skills": ("toggle", None),
        "Imbue": ("skill_name", None),
        "ProtectPartyName": ("player_name", None),
        "ProtectPartyMembersList": ("player_names", None),
        "sNormal": ("ordered_names", None),
        "sChampion": ("ordered_names", None),
        "sGiant": ("ordered_names", None),
        "sStrong": ("ordered_names", None),
        "sElite": ("ordered_names", None),
        "sUnique": ("ordered_names", None),
        "sTitan": ("ordered_names", None),
        "sParty": ("ordered_names", None),
        "sPartyChampion": ("ordered_names", None),
        "sPartyGiant": ("ordered_names", None),
        "sBerserk": ("ordered_names", None),
        "sEmergency": ("ordered_names", None),
        "sEvent": ("ordered_names", None),
        "sLure": ("ordered_names", None),
        "CastBuffsWhileAttacking": ("toggle", None),
        "CastDevilSpirit": ("toggle", None),
        "DisableBuffWeaponSwitch": ("toggle", None),
        "CastMirrorReflect": ("toggle", None),
        "RecastAll2ndBuffs": ("toggle", None),
        "Bad Status": ("skill_name", None),
        "EmergencyBuffHPPercent": ("integer_percent", 100),
        "EmergencyBuffMPPercent": ("integer_percent", 100),
        "EmergencyBuffMonsters": ("count", 1000),
        "bNormal": ("ordered_names", None),
        "bChampion": ("ordered_names", None),
        "bGiant": ("ordered_names", None),
        "bStrong": ("ordered_names", None),
        "bElite": ("ordered_names", None),
        "bUnique": ("ordered_names", None),
        "bTitan": ("ordered_names", None),
        "bParty": ("ordered_names", None),
        "bPartyChampion": ("ordered_names", None),
        "bPartyGiant": ("ordered_names", None),
        "bBerserk": ("ordered_names", None),
        "bEmergency": ("ordered_names", None),
        "bPlayerNearby": ("ordered_names", None),
        "bPlayerNotNearby": ("ordered_names", None),
        "bRecast": ("ordered_names", None),
        "bScript": ("ordered_names", None),
        "Party Buffs": ("party_buffs", None),
        "PartyBuffingWalkBack": ("toggle", None),
        "PartyBuffingNearby": ("toggle", None),
        "StartPartyBuffNearby": ("toggle", None),
        "StopPartyBuffNearby": ("toggle", None),
        "PartyBuffRadius": ("distance", 10000),
        "StartStopPartyBuffList": ("player_names", None),
        "Resurrect": ("ordered_names", None),
        "HealParty": ("toggle", None),
        "HealAllParty": ("toggle", None),
        "HealSelf": ("toggle", None),
        "HealPartyHP": ("integer_percent", 100),
        "HealPartyMP": ("integer_percent", 100),
        "HealAllPartyHP": ("integer_percent", 100),
        "HealAllPartyMP": ("integer_percent", 100),
        "HealSelfHP": ("integer_percent", 100),
        "Healing": ("ordered_names", None),
    },
    "revive": {
        "ResurrectAllPartyMembers": ("toggle", None),
        "AutoResRadius": ("distance", 10000),
        "AutoResDelay": ("ms", 600000),
        "Resurrect Limit": ("toggle", None),
        "Resurrect Limit Count": ("count", 1000),
        "ResurrectList": ("player_names", None),
    },
    "town": {
        "AutoAcceptRes": ("toggle", None),
        "OnlyAcceptResParty": ("toggle", None),
    },
    "lure": {
        "LureWalk": ("toggle", None),
        "CastSkill": ("toggle", None),
        "CastSkillName": ("skill_name", None),
        "LureCastBuffEnd": ("toggle", None),
        "StopLurePartyDead": ("toggle", None),
        "StopLurePartyLessThan": ("toggle", None),
        "LureStopMonsters": ("toggle", None),
        "LureStopPartyGiant": ("toggle", None),
        "LureRandom": ("toggle", None),
        "LureSpawn": ("toggle", None),
        "LureSmart": ("toggle", None),
        "UseLureScript": ("toggle", None),
        "LureCastBuffScript": ("toggle", None),
        "StopLurePartyMembersNotNear": ("toggle", None),
        "LureWalkAmount": ("distance", 10000),
        "StopLurePartyDeadAmount": ("count", 8),
        "StopLurePartyLessThanAmount": ("count", 8),
        "LureStopMonstersAmount": ("count", 1000),
        "StopLurePartyGiantCount": ("count", 1000),
        "LureMonsterAttackCount": ("count", 9999),
        "LureWalkDelayEdge": ("ms", 600000),
        "LureWalkDelayCenter": ("ms", 600000),
        "LureWalkDelayHalf": ("ms", 600000),
        "StopLurePartyMembersNotNearList": ("player_names", None),
    },
}


ATTACK_SKILL_GROUPS = {
    "skills." + key: ("attack" if key.startswith("s") else "buff")
    for key, (unit, _) in ATTACK_FIELDS["skills"].items() if unit == "ordered_names" and key.startswith(("s", "b"))
}
ATTACK_SKILL_GROUPS.update({"skills.Healing": "healing", "skills.Resurrect": "resurrect"})


TOWN_SECTIONS = {"loop": "Loop", "town": "Town", "gold": "GoldStorage"}
TOWN_FIELDS = {
    "loop": {
        **{name: ("toggle", None) for name in (
            "Skip Town Script", "Only Repair Equipped", "Sell Excess Potions", "Sell Excess Arrows",
            "Drop Items Town", "Randomize Walk",
        )},
        "Randomize Walk Amount": ("count", 100),
    },
    "town": {
        **{name: ("toggle", None) for name in (
            "Guild Storage Skip Nearby", "Stop Bot Buy Full", "DontCastSpeedNoise", "SkipFreeTown",
            "Ignore Slots", "Smart Town Loop",
        )},
        "Guild Storage Enter Retry": ("count", 100),
        "Ignore Slots Count": ("count", 200),
    },
    "gold": {
        "GoldKeep": ("toggle", None),
        "GoldKeepAmount": ("count", 2**53 - 1),
        "TakeGoldStorage": ("toggle", None),
        "TakeGoldGuildStorage": ("toggle", None),
        "StoreGoldStorage": ("toggle", None),
        "GoldStorage": ("count", 2**53 - 1),
        "StoreGoldGuildStorage": ("toggle", None),
        "GoldGuildStorage": ("count", 2**53 - 1),
    },
}

PICK_FILTER_SECTIONS = {
    "options": "Pick",
    "store_blue": ("Pick", "Blues"),
    "sell_blue": ("Pick", "SellBlues"),
    "dismantle": ("Pick", "Dismantle"),
    "degree": ("Pick", "Dismantle Degree"),
}
PICK_BLUE_FIELDS = {name: ("toggle", None) for name in (
    "Armor Damage", "Assimilation Prevention", "Astral", "Attack Rate", "Avatar Int", "Avatar Str",
    "Block", "Critical", "CSMP Resist", "Damage Absorption", "Damage Increase", "Damage Reduction",
    "Damage to HP", "Damage to MP", "Destruction Boss EXP", "Destruction Monster EXP", "Disease Resist",
    "Dodge Fatal Damage", "Durability Decrease", "Durability Increase", "Evade Block", "Evade Critical",
    "Fear Resist", "Fire Resist", "Frostbite Resist", "HP", "HP Increase", "HP per Kill", "HP Recovery",
    "HP/MP Regeneration", "Ignore Monster Defense", "Immortal", "Int", "Item Reinforce", "Lightning Resist",
    "Luck", "Luck Increase", "Max Repair", "Movement Speed", "MP", "MP Increase", "MP per Kill", "MP Recovery",
    "Nasrun Block Rate", "Not Repairable", "Parry Ratio Increase", "Poison Resist", "Resist All",
    "Rune Magic Damage", "Rune Max HP", "Rune Max MP", "Rune Physical Damage", "Rune Skill Cooldown",
    "Self Party Damage Up", "Share Party Damage Up", "Sky Temple EXP", "Sleep Resist", "Steady", "Str",
    "Stun Resist", "Weapon Reflect Damage", "Zombie Resist",
)}
PICK_FILTER_FIELDS = {
    "options": {
        **{name: ("toggle", None) for name in (
            "PickFirst", "PickPet", "PickOtherPlayersItems", "PickPartyItems", "DontPickItems", "AllowSellingAll",
            "OnlyPickBlue", "OnlyStoreBlue", "StorePlus", "PickFull", "PickCharacterPetFull", "PickDoNotMove",
            "DoNotSellPlus", "OnlySellBlue", "SellBurned", "DoNotPickGreyBar",
        )},
        "StorePlusAbove": ("count", 2_147_483_647),
        "DoNotSellPlusValue": ("count", 2_147_483_647),
    },
    "store_blue": PICK_BLUE_FIELDS,
    "sell_blue": PICK_BLUE_FIELDS,
    "dismantle": {
        **{name: ("toggle", None) for name in (
            "White", "Plussed", "Blue", "Rare", "Blacksmith", "Grocery", "Herbalist", "Storage", "Guild Storage",
        )},
        "Plussed Value": ("count", 2_147_483_647),
    },
    "degree": {str(degree): ("toggle", None) for degree in range(1, 21)},
}

TRAINING_SECTIONS = {"loop": "Loop", "town": "Town", "potions": "AutoPotions"}
TRAINING_FIELDS = {
    "loop": {
        **{key: ("toggle", None) for key in (
            "Collision Detection", "Navigate Obstacles", "Navigate Drops", "Nav Disable Samarkand",
            "Nav Disable Alexandria", "Nav Disable Guide", "Nav Disable Takla", "Nav Ignore Level",
            "DontWalkAround", "Use Treasure Boxes", "Use Easter Egg NPC", "Equip Better Items",
            "Use Repair Hammer", "Use Berserker Regen", "Use Energy of Life", "Use Energy of Life Berserk Regeneration",
            "Use Reverse Return Dead", "Use Reverse Return Loop", "Monster Summon Scroll", "Monster Summon Scroll Wait",
            "StayInTrainingArea", "AttackStatueOfJustice", "DontSpawnHorse", "RetreatLowMP", "Monster Summon Maintain",
            "Skip Town Script", "RideFellowPet", "RemountFellowCaves", "TownLastRecall", "TownLastDeath",
            "ConditionExecuteDuringScript",
        )},
        "RetreatLowMPPercent": ("percent", 100),
        "Monster Summon Maintain Count": ("count", 100),
    },
    "town": {
        **{key: ("toggle", None) for key in (
            "ContinueTownScripts", "ReturnWhenCantContinueScript", "AStarAvoidStatueOfJustice",
            "UseScriptWalkDelay", "ScriptBackCoordinate", "ReturnIfStuck",
        )},
        "ScriptWalkDelay": ("ms", 600000),
        "ScriptBackCoordinateDelay": ("seconds", 3600),
        "ReturnIfStuckAfter": ("seconds", 3600),
    },
    "potions": {"UseSpeedDrug": ("toggle", None), "OnlyUseSpeedInScript": ("toggle", None)},
}

TRACE_SECTIONS = {"trace": "Trace"}
TRACE_FIELDS = {"trace": {
    "Attack Monsters": ("toggle", None),
    "Attack Monsters All": ("toggle", None),
    "Game": ("toggle", None),
    "Distance": ("distance", 1000),
    "Buffs": ("toggle", None),
    "Party Buffs": ("toggle", None),
    "Pick": ("toggle", None),
}}

AUTO_CONFIGURE_SECTIONS = {"options": None, "configure": "Auto Configure Options"}
AUTO_CONFIGURE_FIELDS = {
    "options": {
        "Auto Configure": ("toggle", None),
        "Shared Pick Filter": ("toggle", None),
    },
    "configure": {
        "Attacks And Buffs Only": ("toggle", None),
        "Script Buffs": ("toggle", None),
    },
}

BOT_NOTIFICATION_SECTIONS = {"notification": "Notification"}
BOT_NOTIFICATION_FIELDS = {
    "notification": {key: ("toggle", None) for key in (
        "Drop", "Death", "Level Up", "Disconnect", "Private Message", "GM Spawned",
        "Stall", "Rare Drop", "Quest Completed", "Select Character", "Alchemy Finished",
        "PvP Kill", "PvP Kill Notice", "PvP Kill Combine", "Joined", "Hide EXP Logs",
        "Hide Gold Logs", "Hide Walk Logs", "Hide Skill Logs", "Hide Return Reason",
        "Hide Condition Skill Logs", "Chat Logging", "Notification Logging",
    )},
}

QUEST_OPTION_SECTIONS = {"loop": "Loop"}
QUEST_OPTION_FIELDS = {
    "loop": {
        **{name: ("toggle", None) for name in (
            "Higher Quests", "SkipQuestEXPRatio", "QuestReturnWalk", "QuestWaitCompleted",
            "QuestScriptComplete", "QuestEvent", "Danger", "QuestChangeTraining",
        )},
        "Higher Quests Level": ("count", 255),
    },
}

TRADE_OPTION_SECTIONS = {"trade": "Trade"}
TRADE_OPTION_FIELDS = {"trade": {
    **{name: ("toggle", None) for name in (
        "Repeat Trade Loop", "Attack Thieves", "Use Return Scroll", "Skip Town Loop",
    )},
    "Repeat Trade Loop Count": ("count", 10000),
    "Attack Radius": ("count", 1000),
}}
TRADE_TRANSPORT_FLAGS = {
    "stay_on": "Stay On Transport",
    "stay_off": "Stay Off Transport",
    "remount": "Remount",
}
TRADE_TRANSPORT_MODE = "trade.transport_mode"

STALL_OPTION_SECTIONS = {"stall": "Stall"}
STALL_OPTION_FIELDS = {"stall": {
    **{name: ("toggle", None) for name in ("Automatic Stall", "Execute Script First", "Stall No Refill")},
    "Count": ("count", 1000),
    **{name: ("text", 255) for name in ("Title", "Greeting", "ChatMessage")},
}}
EXCHANGE_SECTIONS = {"inventory": "Inventory"}
EXCHANGE_FIELDS = {"inventory": {"Reject Exchange Requests": ("toggle", None)}}

ACADEMY_SECTIONS = {"academy": "Academy"}
ACADEMY_FIELDS = {"academy": {
    **{name: ("toggle", None) for name in (
        "Accept", "Invite", "Academy Refuse Invites", "Auto Graduate", "Matching Require Password",
        "Auto Form Matching", "Join By Name", "Join By Title",
    )},
    "Auto Graduate Level": ("level", 255),
    "Matching Title": ("text", 64),
    "Matching Join Title": ("text", 64),
    "Matching Player Name": ("player_name", None),
}}
ACADEMY_MODES = {
    "academy.accept_mode": (("Accept All Invites", "all"), ("Accept From List", "listed")),
    "academy.invite_mode": (("Invite All", "all"), ("Invite From List", "listed")),
    "academy.matching_role": (("Apprentice", "apprentice"), ("Assistant", "assistant")),
}
ACADEMY_JOIN_TARGETS = (
    ("academy.Join By Name", "academy.Matching Player Name"),
    ("academy.Join By Title", "academy.Matching Join Title"),
)
GUILD_SECTIONS = {"guild": "Guild"}
GUILD_FIELDS = {"guild": {
    **{key: ("toggle", None) for key in ("Invite All", "Accept All", "Decline All")},
    "Invite All Level": ("count", 2**31 - 1),
}}

PET_SECTIONS = {"attack": "Attack Pet", "fellow": "Fellow Pet"}
PET_FIELDS = {
    "attack": {
        **{name: ("toggle", None) for name in (
            "UseAttackPet", "AttackPetDontAttack", "AutoSummonAttackPet", "AutoSummonAttackPetTown",
            "AutoSummonAttackPetTrainingArea", "AutoReviveAttackPet", "AutoReviveAttackPetPotions",
            "ReturnWhenAttackPetDies", "ReturnAttackPetOnlyIfNoGrassOfLife", "Protect Attack Pet",
            "AutoRecallStuckAttackPet", "FellowPetSPRecall",
        )},
        "MaxGrassOfLife": ("count", 1000),
        "Attack Radius": ("count", 1000),
    },
    "fellow": {name: ("toggle", None) for name in ("Unique Skills", "Readied Skills", "Use Growth Potion")},
}

PARTY_SECTIONS = {"party": "Party", "taxi": "Taxi", "union": "Union Party"}
PARTY_FIELDS = {
    "party": {
        "AutoAcceptParty": ("toggle", None),
        "AutoInviteParty": ("toggle", None),
        "Accept Delay": ("seconds", 3600),
        "PartyAcceptNearTrainingArea": ("toggle", None),
        "PartySelectOnSpawn": ("toggle", None),
        "PartyAllowInvite": ("toggle", None),
        "PartyRefuseInvites": ("toggle", None),
        "InviteList": ("invite_rules", None),
        "Party Leader Names": ("player_names", None),
        "AutoFormParty": ("toggle", None),
        "DoNotRemoveMatching": ("toggle", None),
        "MatchingTitle": ("text", 64),
        "matchingStartLvl": ("level", 255),
        "matchingEndLvl": ("level", 255),
        "Join By Name": ("toggle", None),
        "Join By Title": ("toggle", None),
        "Matching Player Name": ("player_name", None),
        "Matching Join Title": ("text", 64),
        "Block Players": ("toggle", None),
        "Require Password": ("toggle", None),
        "Accept FGW": ("toggle", None),
        "Taxi Exchange Message": ("text", 200),
        "Taxi Kick Message": ("text", 200),
        "Taxi Kick Delay": ("minutes", 1440),
    },
    "taxi": {
        "Cost": ("count", 100_000_000_000),
        "Kick": ("toggle", None),
        "Auto Add": ("toggle", None),
        "Auto Blacklist": ("toggle", None),
        "Blacklist After": ("count", 1000),
        "Blacklist": ("player_names", None),
    },
    "union": {
        "AcceptUnionPartyInvites": ("toggle", None),
        "AutoUnionPartyInvite": ("toggle", None),
        "UnionPartyInvite": ("invite_rules", None),
        "UnionPartyAccept": ("invite_rules", None),
    },
}
PARTY_MODES = {
    "party.accept_mode": (("Accept All Invites", "all"), ("Accept Invites From List", "listed")),
    "party.invite_mode": (("Invite All Players", "all"), ("Invite From List", "listed")),
    "party.leave_mode": (("LeaveIfLeaderNotInList", "unlisted_leader"),
                         ("LeaveIfLeaderIsInTrainingArea", "training_area")),
}
PARTY_MATCHING_LEVELS = ("party.matchingStartLvl", "party.matchingEndLvl")
PARTY_DISTRIBUTION = "party.distribution"
# vSRO party setup uses bit 0 for experience share and bit 1 for item share.
# phBot saves the invitation policy separately as PartyAllowInvite.
PARTY_VSRO_DISTRIBUTIONS = {
    0: "exp_distribution_items_distribution",
    1: "exp_share_items_distribution",
    2: "exp_distribution_items_share",
    3: "exp_share_items_share",
}
PARTY_VSRO_DISTRIBUTION_CODES = {choice: code for code, choice in PARTY_VSRO_DISTRIBUTIONS.items()}
# The matching vSRO profile and reference panel identify this value. Other ordinals need native fixtures.
UNION_PARTY_VSRO_DISTRIBUTIONS = {0: "exp_free_items_random"}


def valid_profile_value(value, unit, maximum):
    if unit == "toggle":
        return type(value) is bool
    if unit in ("ordered_names", "invite_rules", "player_names"):
        return isinstance(value, list) and len(value) <= 48 and all(valid_label(name) for name in value)
    if unit == "party_buffs":
        return (isinstance(value, dict) and len(value) <= 64
                and all(valid_label(skill) and valid_profile_value(names, "player_names", None)
                        for skill, names in value.items()))
    if unit in ("player_name", "skill_name"):
        return value == "" or valid_label(value)
    if unit == "text":
        return value == "" or (valid_label(value, maximum) and len(value.encode("utf-16-le")) <= maximum * 2)
    if unit == "level":
        return type(value) is int and 1 <= value <= maximum
    if unit in ("distance", "percent"):
        return type(value) in (int, float) and 0 <= value <= maximum
    return type(value) is int and 0 <= value <= maximum


def profile_section(profile, path):
    if path is None:
        return profile
    names = (path,) if isinstance(path, str) else path
    for name in names:
        if not isinstance(profile, dict):
            return None
        profile = profile.get(name)
    return profile


def read_profile_fields(profile, sections, catalog):
    if not isinstance(profile, dict):
        return None
    values = {}
    for prefix, fields in catalog.items():
        section = profile_section(profile, sections[prefix])
        if isinstance(section, dict):
            for name, (unit, maximum) in fields.items():
                value = section.get(name)
                if valid_profile_value(value, unit, maximum):
                    values[prefix + "." + name] = value
    return values or None


def attack_fields(profile):
    return read_profile_fields(profile, ATTACK_SECTIONS, ATTACK_FIELDS)


def town_fields(profile):
    return read_profile_fields(profile, TOWN_SECTIONS, TOWN_FIELDS)


def pick_filter_fields(profile):
    return read_profile_fields(profile, PICK_FILTER_SECTIONS, PICK_FILTER_FIELDS)


def training_fields(profile):
    return read_profile_fields(profile, TRAINING_SECTIONS, TRAINING_FIELDS)


def trace_fields(profile):
    values = read_profile_fields(profile, TRACE_SECTIONS, TRACE_FIELDS)
    if values is not None:
        distance = values.get("trace.Distance")
        if type(distance) is float and distance.is_integer():
            values["trace.Distance"] = int(distance)
    return values


def auto_configure_fields(profile):
    return read_profile_fields(profile, AUTO_CONFIGURE_SECTIONS, AUTO_CONFIGURE_FIELDS)


def bot_notification_fields(profile):
    return read_profile_fields(profile, BOT_NOTIFICATION_SECTIONS, BOT_NOTIFICATION_FIELDS)


def pet_fields(profile):
    return read_profile_fields(profile, PET_SECTIONS, PET_FIELDS)


def quest_option_fields(profile):
    return read_profile_fields(profile, QUEST_OPTION_SECTIONS, QUEST_OPTION_FIELDS)


def trade_option_fields(profile):
    values = read_profile_fields(profile, TRADE_OPTION_SECTIONS, TRADE_OPTION_FIELDS) or {}
    native = profile_section(profile, "Trade")
    if isinstance(native, dict):
        flags = {mode: native.get(key) for mode, key in TRADE_TRANSPORT_FLAGS.items()}
        if all(type(flag) is bool for flag in flags.values()) and sum(flags.values()) == 1:
            values[TRADE_TRANSPORT_MODE] = next(mode for mode, flag in flags.items() if flag)
    return values or None


def stall_option_fields(profile):
    return read_profile_fields(profile, STALL_OPTION_SECTIONS, STALL_OPTION_FIELDS)


def exchange_fields(profile):
    return read_profile_fields(profile, EXCHANGE_SECTIONS, EXCHANGE_FIELDS)


def guild_fields(profile):
    return read_profile_fields(profile, GUILD_SECTIONS, GUILD_FIELDS)


def native_option_modes(native, modes):
    values = {}
    for key, ((first_flag, first_value), (second_flag, second_value)) in modes.items():
        flags = native.get(first_flag), native.get(second_flag)
        if all(type(flag) is bool for flag in flags):
            values[key] = {
                (True, False): first_value, (False, True): second_value,
                (False, False): "unset", (True, True): "conflict",
            }[flags]
    return values


def academy_fields(profile):
    native = profile_section(profile, ACADEMY_SECTIONS["academy"])
    if not isinstance(native, dict):
        return None
    values = read_profile_fields(profile, ACADEMY_SECTIONS, ACADEMY_FIELDS) or {}
    values.update(native_option_modes(native, ACADEMY_MODES))
    password = native.get("Matching Password")
    if "academy.Matching Require Password" in values and isinstance(password, str):
        values["academy.password_status"] = "configured" if password else "missing"
    rules = native.get("Accept/Invite List")
    if isinstance(rules, list):
        values["academy.list_status"] = "native" if rules else "empty"
    return values or None


def party_fields(profile):
    values = read_profile_fields(profile, PARTY_SECTIONS, PARTY_FIELDS) or {}
    native = profile_section(profile, PARTY_SECTIONS["party"])
    if isinstance(native, dict):
        values.update(native_option_modes(native, PARTY_MODES))
        distribution = native.get("PartyInviteType")
        if type(distribution) is int:
            label = PARTY_VSRO_DISTRIBUTIONS.get(distribution) if optional_read("get_locale") == VSRO else None
            values[PARTY_DISTRIBUTION] = label or "unrecognized"
        password = native.get("Password")
        if "party.Require Password" in values and isinstance(password, str):
            values["party.password_status"] = "configured" if password else "missing"
    union = profile_section(profile, PARTY_SECTIONS["union"])
    if isinstance(union, dict):
        distribution = union.get("UnionPartyType")
        if type(distribution) is int:
            label = UNION_PARTY_VSRO_DISTRIBUTIONS.get(distribution) if optional_read("get_locale") == VSRO else None
            values["union.distribution"] = label or "unrecognized"
    return values or None


def attack_revision(session, profile, values):
    return mastery_revision(session, "attack:" + profile, values)


def town_revision(session, profile, values):
    return mastery_revision(session, "town:" + profile, values)


def pick_filter_revision(session, profile, values):
    return mastery_revision(session, "pick_filter:" + profile, values)


def party_settings_revision(session, profile, values):
    return mastery_revision(session, "party:" + profile, values)


def training_revision(session, profile, values):
    return mastery_revision(session, "training:" + profile, values)


def trace_revision(session, profile, values):
    return mastery_revision(session, "trace:" + profile, values)


def auto_configure_revision(session, profile, values):
    return mastery_revision(session, "auto_configure:" + profile, values)


def bot_notification_revision(session, profile, values):
    return mastery_revision(session, "bot_notifications:" + profile, values)


def pet_revision(session, profile, values):
    return mastery_revision(session, "pet:" + profile, values)


def quest_option_revision(session, profile, values):
    return mastery_revision(session, "quest_options:" + profile, values)


def trade_option_revision(session, profile, values):
    return mastery_revision(session, "trade_options:" + profile, values)


def stall_option_revision(session, profile, values):
    return mastery_revision(session, "stall_options:" + profile, values)


def exchange_revision(session, profile, values):
    return mastery_revision(session, "exchange:" + profile, values)


def academy_revision(session, profile, values):
    return mastery_revision(session, "academy:" + profile, values)


MATCHING_PASSWORD_FIELDS = {
    "party": ("Party", "Password", "Require Password"),
    "academy": ("Academy", "Matching Password", "Matching Require Password"),
}


def matching_password_state(saved, panel):
    section, password_field, require_field = MATCHING_PASSWORD_FIELDS[panel]
    native = profile_section(saved, section)
    if isinstance(native, dict) and isinstance(native.get(password_field), str) and type(native.get(require_field)) is bool:
        return native[password_field], native[require_field]


def matching_password_revision(session, profile, panel, saved):
    state = matching_password_state(saved, panel)
    if state is not None:
        return mastery_revision(session, "matching-password:" + panel + ":" + profile, state)


def prepare_matching_password(command, saved, session):
    params = command["parameters"]
    panel = command["action"][4:]
    profile = params["profile"]
    state = matching_password_state(saved, panel)
    if state is None or params["expected_revision"] != matching_password_revision(session, profile, panel, saved):
        return None
    value = command.get("matching_password")
    if not isinstance(value, str) or len(value.encode("utf-16-le")) > 128:
        return None
    if params["password_change"] != ("replace" if value else "clear") or (not value and state[1]):
        return None
    if (value and not value.strip()) or any(ord(char) < 32 or 127 <= ord(char) <= 159 for char in value):
        return None
    updated = deepcopy(saved)
    section, password_field, _ = MATCHING_PASSWORD_FIELDS[panel]
    updated[section][password_field] = value
    return matching_password_revision(session, profile, panel, updated), updated


def guild_revision(session, profile, values):
    return mastery_revision(session, "guild:" + profile, values)


def valid_member_list_edit(previous, desired, unit):
    old = Counter(previous)
    pattern = r"\^[A-Za-z0-9_]{1,64}\$" if unit == "invite_rules" else r"[A-Za-z0-9_]{1,64}"
    return all(count <= old[name] if name in old else count == 1 and re.fullmatch(pattern, name)
               for name, count in Counter(desired).items())


def patch_profile_fields(updated, current, changes, sections, catalog, skill_choices=None):
    for key, value in changes.items():
        prefix, name = key.split(".", 1)
        unit, maximum = catalog[prefix][name]
        if not valid_profile_value(value, unit, maximum):
            return False
        if unit == "ordered_names":
            if skill_choices is not None and key in skill_choices:
                old = Counter(current[key])
                if any(count > (old[name] or int(name in skill_choices[key])) for name, count in Counter(value).items()):
                    return False
            elif sorted(value) != sorted(current[key]):
                return False
        if unit in ("invite_rules", "player_names") and not valid_member_list_edit(current[key], value, unit):
            return False
        if unit == "player_name" and value and not re.fullmatch(r"[A-Za-z0-9_]{1,64}", value):
            return False
        if unit == "party_buffs":
            previous = current[key]
            if (not value or not value.keys() <= previous.keys()
                    or any(not valid_member_list_edit(previous[skill], names, "player_names")
                           for skill, names in value.items())):
                return False
            value = {**previous, **value}
        section = profile_section(updated, sections[prefix])
        if not isinstance(section, dict):
            return False
        section[name] = value
    return True


def edit_profile_fields(saved, current, changes, sections, catalog, skill_choices=None):
    if not isinstance(changes, dict) or not changes or not changes.keys() <= current.keys():
        return None
    updated = deepcopy(saved)
    if not patch_profile_fields(updated, current, changes, sections, catalog, skill_choices):
        return None
    result = read_profile_fields(updated, sections, catalog)
    return (result, updated) if result != current else None


def edit_attack(saved, current, changes, *, config=None, me=None):
    if not isinstance(changes, dict):
        return None
    keys = ATTACK_SKILL_GROUPS.keys() & changes.keys()
    imbue = changes.get("skills.Imbue")
    cast_choices = [changes[key] for key in ("lure.CastSkillName", "skills.Bad Status")
                    if changes.get(key) and changes[key] != current.get(key)]
    choose_imbue = bool(imbue) and imbue != current.get("skills.Imbue")
    native = optional_read("get_skills") if keys or cast_choices or choose_imbue else None
    if any(not known_cast_skill(name, native) for name in cast_choices):
        return None
    kinds = {}
    if config is not None and (choose_imbue or "skills.Resurrect" in keys):
        me = me or {}
        if me.get("locale") == VSRO or optional_read("get_locale") == VSRO:
            catalog = read_mastery_catalog(config, me.get("server"), learned_mastery_ids(native), native)
            if catalog is not None:
                kinds = catalog[3] or {}
    if choose_imbue and not any(
            "imbue" in groups and native[skill_id].get("name") == imbue
            for skill_id, groups in kinds.items()):
        return None
    choices = None
    if keys and config is not None:
        choices = {key: set() for key in keys}
        if isinstance(native, dict) and len(native) <= 512:
            for skill_id, row in native.items():
                if social_int(skill_id, 1, 2**32 - 1) is None or not isinstance(row, dict) or not valid_label(row.get("name")):
                    continue
                for key in keys:
                    group = ATTACK_SKILL_GROUPS[key]
                    if (group == "attack" and native_normal_attack(skill_id, row)
                            or social_int(row.get("mastery"), 1, 2**32 - 1) is not None
                            and (group != "resurrect" or group in kinds.get(skill_id, []))):
                        choices[key].add(row["name"])
    return edit_profile_fields(saved, current, changes, ATTACK_SECTIONS, ATTACK_FIELDS, choices)


def known_cast_skill(name, skills):
    return (valid_label(name) and isinstance(skills, dict) and len(skills) <= 512
            and any(social_int(skill_id, 1, 2**32 - 1) is not None and isinstance(row, dict)
                    and row.get("name") == name and social_int(row.get("mastery"), 1, 2**32 - 1) is not None
                    for skill_id, row in skills.items()))


def edit_town(saved, current, changes):
    return edit_profile_fields(saved, current, changes, TOWN_SECTIONS, TOWN_FIELDS)


def edit_pick_filter(saved, current, changes):
    return edit_profile_fields(saved, current, changes, PICK_FILTER_SECTIONS, PICK_FILTER_FIELDS)


def edit_training(saved, current, changes):
    return edit_profile_fields(saved, current, changes, TRAINING_SECTIONS, TRAINING_FIELDS)


def edit_trace(saved, current, changes):
    if not isinstance(changes, dict) or ("trace.Distance" in changes and type(changes["trace.Distance"]) is not int):
        return None
    result = edit_profile_fields(saved, current, changes, TRACE_SECTIONS, TRACE_FIELDS)
    if result is None:
        return None
    _, updated = result
    return trace_fields(updated), updated


def edit_auto_configure(saved, current, changes):
    return edit_profile_fields(saved, current, changes, AUTO_CONFIGURE_SECTIONS, AUTO_CONFIGURE_FIELDS)


def edit_bot_notifications(saved, current, changes):
    return edit_profile_fields(saved, current, changes, BOT_NOTIFICATION_SECTIONS, BOT_NOTIFICATION_FIELDS)


def edit_pet(saved, current, changes):
    return edit_profile_fields(saved, current, changes, PET_SECTIONS, PET_FIELDS)


def edit_quest_options(saved, current, changes):
    return edit_profile_fields(saved, current, changes, QUEST_OPTION_SECTIONS, QUEST_OPTION_FIELDS)


def edit_trade_options(saved, current, changes):
    if not isinstance(changes, dict) or not changes or not changes.keys() <= current.keys():
        return None
    updated = deepcopy(saved)
    ordinary = {key: value for key, value in changes.items() if key != TRADE_TRANSPORT_MODE}
    if not patch_profile_fields(updated, current, ordinary, TRADE_OPTION_SECTIONS, TRADE_OPTION_FIELDS):
        return None
    if TRADE_TRANSPORT_MODE in changes:
        mode = changes[TRADE_TRANSPORT_MODE]
        if not isinstance(mode, str) or mode not in TRADE_TRANSPORT_FLAGS:
            return None
        updated["Trade"].update({key: candidate == mode for candidate, key in TRADE_TRANSPORT_FLAGS.items()})
    result = trade_option_fields(updated)
    return (result, updated) if result != current else None


def edit_stall_options(saved, current, changes):
    return edit_profile_fields(saved, current, changes, STALL_OPTION_SECTIONS, STALL_OPTION_FIELDS)


def edit_exchange(saved, current, changes):
    return edit_profile_fields(saved, current, changes, EXCHANGE_SECTIONS, EXCHANGE_FIELDS)


def edit_guild(saved, current, changes):
    return edit_profile_fields(saved, current, changes, GUILD_SECTIONS, GUILD_FIELDS)


def edit_academy(saved, current, changes):
    if (not isinstance(changes, dict) or not changes or not changes.keys() <= current.keys()
            or {"academy.password_status", "academy.list_status"}.intersection(changes)):
        return None
    if changes.get("academy.Matching Require Password") is True and current.get("academy.password_status") != "configured":
        return None
    updated = deepcopy(saved)
    ordinary = {key: value for key, value in changes.items() if key not in ACADEMY_MODES}
    if not patch_profile_fields(updated, current, ordinary, ACADEMY_SECTIONS, ACADEMY_FIELDS):
        return None
    for key, value in changes.items():
        if key in ACADEMY_MODES:
            ((first_flag, first_value), (second_flag, second_value)) = ACADEMY_MODES[key]
            if value not in (first_value, second_value):
                return None
            updated["Academy"].update({first_flag: value == first_value, second_flag: value == second_value})
    result = academy_fields(updated)
    if any((switch in changes or target in changes) and result.get(switch) is True
           and not result.get(target, "").strip() for switch, target in ACADEMY_JOIN_TARGETS):
        return None
    return (result, updated) if result != current else None


def edit_party(saved, current, changes):
    if (not isinstance(changes, dict) or not changes or not changes.keys() <= current.keys()
            or {"union.distribution", "party.password_status"}.intersection(changes)):
        return None
    if changes.get("party.Require Password") is True and current.get("party.password_status") != "configured":
        return None
    if any(key in changes for key in PARTY_MATCHING_LEVELS):
        lower, upper = (changes.get(key, current.get(key)) for key in PARTY_MATCHING_LEVELS)
        if type(lower) is not int or type(upper) is not int or lower > upper:
            return None
    updated = deepcopy(saved)
    ordinary = {}
    for key, value in changes.items():
        if key == PARTY_DISTRIBUTION:
            party = updated.get("Party")
            native = party.get("PartyInviteType") if isinstance(party, dict) else None
            if (optional_read("get_locale") != VSRO or type(native) is not int or native not in PARTY_VSRO_DISTRIBUTIONS
                    or not isinstance(value, str) or value not in PARTY_VSRO_DISTRIBUTION_CODES):
                return None
            party["PartyInviteType"] = PARTY_VSRO_DISTRIBUTION_CODES[value]
            continue
        mode = PARTY_MODES.get(key)
        if mode is None:
            ordinary[key] = value
        else:
            (first_flag, first_value), (second_flag, second_value) = mode
            if value not in (first_value, second_value):
                return None
            updated["Party"][first_flag] = value == first_value
            updated["Party"][second_flag] = value == second_value
    if not patch_profile_fields(updated, current, ordinary, PARTY_SECTIONS, PARTY_FIELDS):
        return None
    result = party_fields(updated)
    return (result, updated) if result != current else None


def party_distribution_upload(values):
    choice = (values or {}).get(PARTY_DISTRIBUTION)
    if choice not in PARTY_VSRO_DISTRIBUTION_CODES:
        return values, {}
    # Receivers with only the legacy field still understand a shared or unknown value.
    legacy = choice if choice == PARTY_VSRO_DISTRIBUTIONS[3] else "unrecognized"
    return {**values, PARTY_DISTRIBUTION: legacy}, {"party_distribution": choice}


def training_geometry(area):
    region = area.get("region")
    if type(region) is not int or not -32768 <= region <= 65535:
        return None
    geometry = {"region": region % 65536}
    for key, minimum, maximum in (("x", -1e6, 1e6), ("y", -1e6, 1e6), ("z", -1e6, 1e6),
                                  ("radius", 0, 1e16), ("pick_radius", 0, 1e16)):
        value = area.get(key)
        if value is None and key in ("z", "pick_radius"):
            continue
        if type(value) not in (float, int) or not minimum <= value <= maximum:
            return None
        geometry[key] = float(value)
    return geometry


def training_snapshot(profile, area):
    if not valid_profile_name(profile):
        return None
    if area is None:
        return {"profile": profile, "camp": None}
    if not isinstance(area, dict) or not valid_label(area.get("name")):
        return None
    geometry = training_geometry(area)
    return {"profile": profile, "camp": area["name"], **geometry} if geometry is not None else None


def saved_training_definitions(profile):
    loop = profile.get("Loop") if isinstance(profile, dict) else None
    return loop.get("Script") if isinstance(loop, dict) else None


def radius_training_area(source):
    return type(source.get("Type")) is int and source["Type"] == 0 and source.get("Polygon") == []


def training_area_has_script(source):
    path, lines = source.get("Path"), source.get("Data", [])
    if isinstance(path, str) and isinstance(lines, list) and all(isinstance(line, str) for line in lines):
        return bool(path.strip() or lines)
    return None


def saved_training_areas(profile):
    definitions = saved_training_definitions(profile)
    if not isinstance(definitions, dict) or len(definitions) > 128:
        return None
    areas = []
    for name, source in definitions.items():
        if not valid_label(name) or not isinstance(source, dict) or type(source.get("Enabled")) is not bool:
            return None
        area = {"name": name, "enabled": source["Enabled"]}
        region = source.get("Region")
        if type(region) is int and -32768 <= region <= 65535:
            area["region"] = region % 65536
        for field, key, minimum, maximum in (("x", "X", -1e6, 1e6), ("y", "Y", -1e6, 1e6),
                                               ("z", "Z", -1e6, 1e6), ("radius", "Radius", 0, 1e16),
                                               ("pick_radius", "Pick Radius", 0, 1e16)):
            value = source.get(key)
            if type(value) in (int, float) and minimum <= value <= maximum:
                area[field] = float(value)
        has_script = training_area_has_script(source)
        if has_script is not None:
            area["has_script"] = has_script
        if radius_training_area(source):
            area["radius_based"] = True
        areas.append(area)
    return sorted(areas, key=lambda area: area["name"])


def identify_training_area(area, saved):
    if not isinstance(area, dict) or area.get("name") not in (None, ""):
        return area
    # Some phBot versions expose live geometry without the saved area name.
    geometry = training_geometry(area)
    if geometry is None:
        return area
    matches = [row for row in saved_training_areas(saved) or ()
               if row["enabled"] and all(row.get(field) == value for field, value in geometry.items())]
    return dict(area, name=matches[0]["name"]) if len(matches) == 1 else area


def read_training_profile(me, profile):
    if not valid_profile_name(profile) or not all(me.get(key) and valid_profile_name(me[key]) for key in ("server", "name")):
        return None
    return read_native_profile(optional_read("get_config_path"), profile_filename(me, profile))


def current_training_area(me):
    profile, area = get_profile(), get_training_area()
    if isinstance(area, dict) and area.get("name") in (None, ""):
        area = identify_training_area(area, read_training_profile(me, profile))
    return profile, area


def editable_training_areas(profile):
    if saved_training_areas(profile) is None:
        return None
    definitions = saved_training_definitions(profile)
    loop = profile["Loop"]
    rules = loop.get("Conditions")
    targets = []
    other = [
        {key: value for key, value in profile.items() if key != "Loop"},
        {key: value for key, value in loop.items() if key not in ("Script", "Conditions")},
        *definitions.values(),
    ]
    if isinstance(rules, list) and len(rules) <= 128:
        for row, projected in zip(rules, project_training_conditions((definitions, rules))):
            name = projected.get("area")
            targets.append(name)
            other.append(row if name is None else {key: value for key, value in row.items()
                                                    if key not in ("Name", "Type", "Value")})
    else:
        other.append(rules)
    # Opaque condition types and other configuration may name an area. An exact
    # match there is kept local and prevents us from rewriting the wrong field.
    names = {name.lower() for name in definitions}
    unresolved = set()
    while names and other:
        node = other.pop()
        if isinstance(node, dict):
            other.extend(node.keys())
            other.extend(node.values())
        elif isinstance(node, list):
            other.extend(node)
        elif isinstance(node, str) and node.lower() in names:
            unresolved.add(node.lower())
    return definitions, rules, targets, sorted(unresolved)


def training_area_edit_revision(session, profile, state):
    return mastery_revision(session, "training-area-edit:" + profile, state)


def training_condition_state(profile):
    loop = profile.get("Loop") if isinstance(profile, dict) else None
    rules = loop.get("Conditions") if isinstance(loop, dict) else None
    areas = saved_training_areas(profile)
    if isinstance(rules, list) and len(rules) <= 128 and areas is not None:
        return [area["name"] for area in areas], rules
    return None


def project_training_conditions(state):
    if state is None:
        return None
    names, rules = state
    projected = []
    for row in rules:
        if isinstance(row, dict) and type(row.get("Type")) is int and row["Type"] == 0:
            area, value = row.get("Name"), row.get("Value")
            if area in names and isinstance(value, str) and re.fullmatch(r"[0-9]{1,3}", value):
                level = int(value)
                if 1 <= level <= 255:
                    projected.append({"kind": "level", "area": area, "level": level})
                    continue
        projected.append({"kind": "unsupported"})
    return projected


def training_condition_revision(session, profile, state):
    return mastery_revision(session, "training-condition-edit:" + profile, state)


def standalone_condition_state(profile):
    rules = profile.get("Conditions") if isinstance(profile, dict) else None
    return rules if isinstance(rules, list) and len(rules) <= 128 else None


def standalone_condition_revision(session, profile, state):
    return mastery_revision(session, "standalone-conditions:" + profile, state)


STANDALONE_STATE_PREDICATES = {52: "job_suit_not_equipped", 58: "not_botting", 59: "not_tracing"}
STANDALONE_STATE_IDS = {kind: native for native, kind in STANDALONE_STATE_PREDICATES.items()}


def standalone_predicate(row, *, job_suit=False):
    if isinstance(row, dict) and type(row.get("if")) is int and type(row.get("op")) is int:
        native, op = row["if"], row["op"]
        first, second = row.get("value_1"), row.get("value_2")
        if op == 2 and first == second == "":
            if 75 <= native <= 81:
                return {"kind": "weekday", "day": native - 75}
            if native in (58, 59) or (native == 52 and job_suit and set(row) == {"if", "op", "value_1", "value_2"}):
                return {"kind": STANDALONE_STATE_PREDICATES[native]}
        if native == 47 and op in (1, 4) and second == "" and isinstance(first, str):
            if re.fullmatch(r"(?:[01][0-9]|2[0-3]):[0-5][0-9]", first):
                return {"kind": "time", "clock": first, "comparison": "at_or_after" if op == 1 else "at_or_before"}
        if native == 21 and op == 0 and (item := social_label(first)) is not None:
            if isinstance(second, str) and re.fullmatch(r"[0-9]{1,10}", second) and int(second) < 2**32:
                return {"kind": "item_count", "item": item, "count": int(second)}
    return {"kind": "unsupported"}


def standalone_action(row):
    if isinstance(row, dict) and type(row.get("then")) is int and row.get("value_2") == "":
        value = row.get("value")
        if row["then"] == 74 and value == "":
            return "disable_all"
        if isinstance(value, str) and value:
            return {17: "local_python", 34: "script"}.get(row["then"], "unsupported")
    return "unsupported"


def standalone_condition_frame(rules, revision, *, job_suit=False):
    projected = []
    for rule in rules:
        enabled = rule.get("Enabled") if isinstance(rule, dict) else None
        predicates = rule.get("if") if isinstance(rule, dict) else None
        actions = rule.get("then") if isinstance(rule, dict) else None
        projected.append({
            "enabled": enabled if type(enabled) is bool else None,
            "predicates": ([standalone_predicate(row, job_suit=job_suit) for row in predicates] if isinstance(predicates, list)
                           and len(predicates) <= 32 else [{"kind": "unsupported"}]),
            "actions": ([standalone_action(row) for row in actions] if isinstance(actions, list)
                        and len(actions) <= 32 else ["unsupported"]),
        })
    frame = {"revision": revision, "rules": projected}
    if len(payload_bytes(frame)) > 96 * 1024:
        for rule in projected:
            rule.update(predicates=[{"kind": "unsupported"}], actions=["unsupported"])
    return frame


def native_standalone_predicate(step):
    if not isinstance(step, dict):
        return None
    kind = step.get("kind")
    native, operator, value = None, 2, ""
    if kind == "weekday" and set(step) == {"kind", "day"} and (day := social_int(step["day"], 0, 6)) is not None:
        native = 75 + day
    elif kind == "time" and set(step) == {"kind", "clock", "comparison"}:
        clock, comparison = step["clock"], step["comparison"]
        if (comparison in ("at_or_after", "at_or_before") and isinstance(clock, str)
                and re.fullmatch(r"(?:[01][0-9]|2[0-3]):[0-5][0-9]", clock)):
            native, operator, value = 47, 1 if comparison == "at_or_after" else 4, clock
    elif isinstance(kind, str) and kind in STANDALONE_STATE_IDS and set(step) == {"kind"}:
        native = STANDALONE_STATE_IDS[kind]
    if native is not None:
        return {"if": native, "op": operator, "value_1": value, "value_2": ""}


def native_standalone_draft(draft, paths, functions):
    if (not isinstance(draft, dict) or set(draft) != {"predicates", "actions"}
            or any(not isinstance(draft[key], list) or not 1 <= len(draft[key]) <= 32 for key in draft)):
        return None
    predicates = [native_standalone_predicate(step) for step in draft["predicates"]]
    if None in predicates:
        return None
    actions = []
    for step in draft["actions"]:
        if step == {"kind": "disable_all"}:
            actions.append({"then": 74, "value": "", "value_2": ""})
        else:
            if not isinstance(step, dict):
                return None
            kind = step.get("kind")
            if kind == "script":
                field, native, choices = "script_id", 34, paths
            elif kind == "local_python":
                field, native, choices = "function_id", 17, functions
            else:
                return None
            token = step.get(field)
            if set(step) != {"kind", field} or not isinstance(token, str) or token not in choices:
                return None
            actions.append({"then": native, "value": str(choices[token]), "value_2": ""})
    return {"Enabled": False, "if": predicates, "then": actions}


def editable_standalone_rule(rule, script_ids, function_ids, *, job_suit=False):
    if (not isinstance(rule, dict) or set(rule) != {"Enabled", "if", "then"} or type(rule["Enabled"]) is not bool
            or any(not isinstance(rule[key], list) or not 1 <= len(rule[key]) <= 32 for key in ("if", "then"))):
        return None
    predicates = [standalone_predicate(row, job_suit=job_suit) for row in rule["if"]]
    roundtrip = [native_standalone_predicate(row) for row in predicates]
    if None in roundtrip or roundtrip != rule["if"]:
        return None
    actions = []
    for row in rule["then"]:
        if not isinstance(row, dict) or set(row) != {"then", "value", "value_2"}:
            return None
        kind = standalone_action(row)
        if kind == "disable_all":
            actions.append({"kind": kind})
        elif kind == "script" and (token := script_ids.get(Path(row["value"]))) is not None:
            actions.append({"kind": kind, "script_id": token})
        elif kind == "local_python" and (token := function_ids.get(row["value"])) is not None:
            actions.append({"kind": kind, "function_id": token})
        else:
            return None
    return {"predicates": predicates, "actions": actions}


def standalone_condition_builder(rules, frame, scripts, functions=(), *, job_suit=False):
    script_ids = {path: token for token, _, path in scripts}
    function_ids = {name: token for token, _, name in functions}
    builder = {
        "scripts": [{"id": token, "label": label} for token, label, _ in scripts],
        "editable_rules": [editable_standalone_rule(rule, script_ids, function_ids, job_suit=job_suit)
                           if summary["predicates"] != [{"kind": "unsupported"}]
                           else None for rule, summary in zip(rules, frame["rules"])],
    }
    if functions:
        builder["functions"] = [{"id": token, "label": label} for token, label, _ in functions]
    if job_suit:
        builder["job_suit_predicate"] = True
    if len(payload_bytes(builder)) + len(payload_bytes(frame)) > 120 * 1024:
        builder["editable_rules"] = [None] * len(rules)
    return builder


def standalone_condition_edit(command):
    return command.get("action") == "set_training" and isinstance(command.get("parameters"), dict) and (
        "standalone_change" in command["parameters"])


def prepare_standalone_condition(config, me, command, saved, session):
    params = command["parameters"]
    change = params["standalone_change"]
    current = standalone_condition_state(saved)
    if current is None or params["expected_revision"] != standalone_condition_revision(session, params["profile"], current):
        return None
    if not isinstance(change, dict):
        return None
    operation = change.get("operation")
    index = social_int(change.get("index"), 0, len(current) - 1)
    row = current[index] if index is not None and isinstance(current[index], dict) else None
    updated = deepcopy(saved)
    rules = updated["Conditions"]
    if operation in ("disable", "remove"):
        if set(change) != {"operation", "index"} or row is None or type(row.get("Enabled")) is not bool:
            return None
        if operation == "remove":
            del rules[index]
        elif row["Enabled"]:
            rules[index]["Enabled"] = False
        else:
            return None
    else:
        if operation not in ("add", "replace", "enable"):
            return None
        scripts = list(local_condition_scripts(config, me, session, params["profile"]))
        functions = list(local_condition_functions(config, me, session, params["profile"]))
        if operation == "add":
            if set(change) != {"operation", "rule"} or len(rules) >= 128:
                return None
        else:
            expected_field = "script_ids" if operation == "enable" else "previous_script_ids"
            expected = change.get(expected_field)
            fields = {"operation", "index", expected_field} | ({"rule"} if operation == "replace" else set())
            if set(change) != fields or row is None or row.get("Enabled") is not False:
                return None
            draft = editable_standalone_rule(row, {path: token for token, _, path in scripts},
                                             {name: token for token, _, name in functions}, job_suit=True)
            if draft is None or expected != [step.get("script_id", step.get("function_id"))
                                             for step in draft["actions"] if step["kind"] != "disable_all"]:
                return None
        if operation == "enable":
            rules[index]["Enabled"] = True
        else:
            desired = native_standalone_draft(change["rule"], {token: path for token, _, path in scripts},
                                              {token: name for token, _, name in functions})
            if desired is None:
                return None
            if operation == "add":
                rules.append(desired)
            elif rules[index] != desired:
                rules[index] = desired
            else:
                return None
    return rules, updated


FLOWER_SLOT_COUNT = 5
FLOWER_ITEM_CODES = {"", *("ITEM_ETC_SUMMON_FLOWER_%02d" % index for index in range(1, 6))}


def training_flower_choices():
    if not callable(getattr(phBot, "get_item_string", None)):
        return None
    choices = []
    for code in sorted(FLOWER_ITEM_CODES - {""}):
        native = optional_read("get_item_string", code)
        if isinstance(native, dict) and native.get("servername") == code:
            choices.append({"value": code, "label": social_label(native.get("name")) or code})
    return choices


def training_flower_state(profile):
    town = profile_section(profile, "Town")
    if not isinstance(town, dict):
        return None
    enabled, slots = town.get("SummonFlower"), town.get("Flower Slots")
    enabled = enabled if type(enabled) is bool else None
    slots = slots if isinstance(slots, list) and len(slots) == FLOWER_SLOT_COUNT else None
    return (enabled, slots) if enabled is not None or slots is not None else None


def project_flower_slot(slot):
    if not isinstance(slot, dict) or type(slot.get("Enabled")) is not bool or not isinstance(slot.get("Item"), str):
        return None
    region, x, y = (slot.get(key) for key in ("Region", "X", "Y"))
    if (type(region) is not int or not -32768 <= region <= 65535
            or any(type(value) not in (int, float) or not -1e6 <= value <= 1e6 for value in (x, y))
            or (region == 0 and (x != 0 or y != 0))):
        return None
    return {
        "enabled": slot["Enabled"],
        "item": slot["Item"] if slot["Item"] in FLOWER_ITEM_CODES else None,
        "position": {"region": region % 65536, "x": x, "y": y} if region else None,
    }


def project_training_flowers(state):
    if state is None:
        return None
    enabled, slots = state
    return {"enabled": enabled, "slots": [project_flower_slot(slot) for slot in slots] if slots is not None else None}


def training_flower_revision(session, profile, state):
    return mastery_revision(session, "training-flowers-edit:" + profile, state)


def edit_training_flowers(saved, current, changes, choices=None):
    if not isinstance(changes, dict) or not changes or not changes.keys() <= {"enabled", "slots"}:
        return None
    projection = project_training_flowers(current)
    updated = deepcopy(saved)
    town = updated["Town"]
    if "enabled" in changes:
        if projection["enabled"] is None or type(changes["enabled"]) is not bool:
            return None
        town["SummonFlower"] = changes["enabled"]
    edits = changes.get("slots", [])
    if not isinstance(edits, list) or len(edits) > FLOWER_SLOT_COUNT or (edits and projection["slots"] is None):
        return None
    available = FLOWER_ITEM_CODES if choices is None else {"", *(choice["value"] for choice in choices)}
    seen = set()
    for change in edits:
        if not isinstance(change, dict) or not 2 <= len(change) <= 4 or not change.keys() <= {"slot", "enabled", "item", "spot"}:
            return None
        index = change.get("slot")
        if (type(index) is not int or not 1 <= index <= FLOWER_SLOT_COUNT
                or index in seen or projection["slots"][index - 1] is None):
            return None
        seen.add(index)
        slot = town["Flower Slots"][index - 1]
        if "enabled" in change:
            if type(change["enabled"]) is not bool:
                return None
            slot["Enabled"] = change["enabled"]
        if "item" in change:
            item = change["item"]
            if (not isinstance(item, str) or item not in FLOWER_ITEM_CODES
                    or (item != slot["Item"] and item not in available)):
                return None
            slot["Item"] = item
        if "spot" in change:
            spot = change["spot"]
            if not isinstance(spot, dict):
                return None
            if spot == {"kind": "clear"}:
                slot.update(Region=0, X=0, Y=0)
                continue
            if spot.keys() != {"kind", "region", "x", "y"} or spot["kind"] != "set":
                return None
            region, x, y = (spot[key] for key in ("region", "x", "y"))
            if (type(region) is not int or not 1 <= region <= 65535
                    or any(type(value) not in (int, float) or not -1e6 <= value <= 1e6 for value in (x, y))):
                return None
            if slot["Region"] % 65536 != region:
                slot["Region"] = region
            slot.update(X=x, Y=y)
    result = training_flower_state(updated)
    return (result, updated) if result != current else None


def edit_training_condition(saved, current, changes):
    if not isinstance(changes, dict):
        return None
    operation = changes.get("operation")
    names, rules = current
    projection = project_training_conditions(current)
    updated = deepcopy(saved)
    entries = updated["Loop"]["Conditions"]
    if operation == "clear":
        if changes.keys() != {"operation"} or not entries or any(row["kind"] != "level" for row in projection):
            return None
        entries.clear()
    elif operation == "remove":
        index = changes.get("index")
        if (changes.keys() != {"operation", "index"} or type(index) is not int
                or not 0 <= index < len(rules) or projection[index]["kind"] != "level"):
            return None
        del entries[index]
    elif operation in ("add", "replace"):
        area, level, index = changes.get("area"), changes.get("level"), changes.get("index")
        if not isinstance(area, str) or area not in names or type(level) is not int or not 1 <= level <= 255:
            return None
        rule = {"kind": "level", "area": area, "level": level}
        if rule in projection:
            return None
        if operation == "add":
            if changes.keys() != {"operation", "area", "level"} or len(entries) >= 128:
                return None
            entries.append({"Name": area, "Type": 0, "Value": str(level)})
        else:
            if (changes.keys() != {"operation", "index", "area", "level"} or type(index) is not int
                    or not 0 <= index < len(rules) or projection[index]["kind"] != "level"):
                return None
            entries[index].update(Name=area, Value=str(level))
    else:
        return None
    return training_condition_state(updated), updated


def edit_training_area(saved, current, changes):
    if not isinstance(changes, dict):
        return None
    operation, name = changes.get("operation"), changes.get("name")
    fields = changes.keys() - {"operation", "name"}
    if operation in ("rename", "delete"):
        return manage_training_area(saved, current, operation, name, fields, changes)
    original = current[0]
    if not valid_label(name) or not fields or not fields <= {"position", "radius", "pick_radius"}:
        return None
    if operation == "create":
        if (fields != {"position", "radius", "pick_radius"} or name.strip() != name
                or len(original) >= 128 or any(existing.lower() == name.lower() for existing in original)):
            return None
    elif operation != "update" or name not in original or not radius_training_area(original[name]):
        return None
    updated = deepcopy(saved)
    definitions = saved_training_definitions(updated)
    if operation == "create":
        definitions[name] = {"Enabled": False, "Type": 0, "Data": [], "Polygon": [], "Path": ""}
    area = definitions[name]
    for key, native in (("radius", "Radius"), ("pick_radius", "Pick Radius")):
        if key in fields:
            value = changes[key]
            if type(value) not in (int, float) or not 0 <= value <= 1e16 or (key == "radius" and value == 0):
                return None
            area[native] = value
    if "position" in fields:
        position = changes["position"]
        if not isinstance(position, dict) or position.keys() != {"region", "x", "y", "z"}:
            return None
        region = position["region"]
        coords = [position[axis] for axis in ("x", "y", "z")]
        if (type(region) is not int or not 1 <= region <= 65535
                or any(type(value) not in (int, float) or not -1e6 <= value <= 1e6 for value in coords)):
            return None
        old_region = area.get("Region")
        if type(old_region) is not int or old_region % 65536 != region:
            area["Region"] = region
        area["X"], area["Y"], area["Z"] = coords
    return (editable_training_areas(updated), updated) if definitions != original else None


def manage_training_area(saved, current, operation, name, fields, changes):
    definitions, _, targets, unresolved = current
    if not valid_label(name) or name not in definitions or name.lower() in unresolved:
        return None
    if operation == "rename":
        new_name = changes.get("new_name")
        if (fields != {"new_name"} or not valid_label(new_name) or new_name.strip() != new_name or new_name == name
                or any(existing != name and existing.lower() == new_name.lower() for existing in definitions)):
            return None
    elif (fields - {"remove_linked_conditions"} or len(definitions) < 2 or definitions[name]["Enabled"]
          or ("remove_linked_conditions" in changes and type(changes["remove_linked_conditions"]) is not bool)
          or (name in targets and changes.get("remove_linked_conditions") is not True)):
        return None

    updated = deepcopy(saved)
    loop = updated["Loop"]
    if operation == "rename":
        loop["Script"] = {new_name if key == name else key: area for key, area in loop["Script"].items()}
        for index, target in enumerate(targets):
            if target == name:
                loop["Conditions"][index]["Name"] = new_name
    else:
        del loop["Script"][name]
        if name in targets:
            loop["Conditions"] = [row for row, target in zip(loop["Conditions"], targets) if target != name]
    return editable_training_areas(updated), updated


def training_choices(profile, snapshot):
    scripts = saved_training_definitions(profile)
    if not isinstance(scripts, dict) or not 1 <= len(scripts) <= 128:
        return None
    areas = {name: definition for name, definition in scripts.items()
             if valid_label(name) and isinstance(definition, dict)
             and type(definition.get("Enabled")) is bool}
    if not areas or (snapshot["camp"] is not None and snapshot["camp"] not in areas):
        return None
    # Bind the choice to both the live camp and the saved definitions. The
    # opaque revision reveals no script path or native profile file contents.
    try:
        encoded = json.dumps([snapshot, areas], sort_keys=True, separators=(",", ":"), allow_nan=False).encode()
    except (ValueError, RecursionError):
        return None
    revision = hashlib.blake2s(encoded, key=TRAINING_REVISION_KEY).hexdigest()
    return {"training_area_options": sorted(areas), "training_area_revision": revision}


def training_script_target(profile, area):
    snapshot = training_snapshot(profile, area)
    path = area.get("path") if isinstance(area, dict) else None
    if snapshot and snapshot["camp"] is not None and isinstance(path, str) and "\0" not in path:
        return snapshot, path
    return None


def training_script_revision(session, profile, target):
    if target is None:
        return None
    snapshot, path = target
    choices = training_choices(profile, snapshot)
    if choices is None:
        return None
    return mastery_revision(session, "training-script:" + snapshot["profile"],
                            [choices["training_area_revision"], path])


def lure_script_path(profile):
    source = profile_section(profile, "Lure")
    path = source.get("AutoLureScript") if isinstance(source, dict) else None
    return path if path == "" or valid_label(path, 1024) else None


def lure_script_revision(session, profile, path):
    return mastery_revision(session, "lure-script:" + profile, path)


def equipment(item):
    if item and item.get("name"):
        return item["name"] + (f" +{item['plus']}" if item.get("plus") else "")


def item_model(model):
    key = (game_epoch, model)
    if key in item_models:
        return item_models[key]
    native = optional_read("get_item", model)
    if not isinstance(native, dict) or not native:
        return {}
    known = {field: value for field in ("tid1", "tid2", "tid3")
             if (value := social_int(native.get(field), 0, 255)) is not None}
    code = native.get("servername")
    if valid_label(code, 128):
        known["code"] = code
    native_name = native.get("name")
    name = social_label(native_name.strip()[:120]) if isinstance(native_name, str) else None
    if name is not None:
        known["name"] = name
    facts = {field: value for field, low, high in (("level", 0, 255), ("max_stack", 1, 2**32 - 1))
             if (value := social_int(native.get(field), low, high)) is not None}
    if type(native.get("cash_item")) is bool:
        facts["cash_item"] = native["cash_item"]
    if facts:
        known["facts"] = facts
    if not known:
        return known
    if len(item_models) >= 2048:
        item_models.clear()
    item_models[key] = known
    return known


def item_facts(model, native_model, native_code, catalog):
    facts = native_model.get("facts", {})
    if catalog is None or not isinstance(native_code, str):
        return facts
    facts = dict(facts)
    key = (model, native_code)
    rarity = catalog.rarities.get(key)
    if rarity is not None:
        facts["rare"] = rarity
    quality = catalog.quality
    if quality is not None:
        if degree := quality.degrees.get(key):
            facts["degree"] = degree
        if requirements := (quality.requirements or {}).get(key):
            facts["requirements"] = requirements
        if rarity is True and (grade := (quality.seal_grades or {}).get(key)):
            facts["seal_grade"] = grade
    combat = catalog.combat.get(key)
    if combat is not None and (stats := base_equipment_stats(*combat)):
        facts["base_stats"] = stats
    return facts


def slot_item(slot, item, catalog=None):
    if not isinstance(item, dict):
        return None
    name = item.get("name")
    if not isinstance(name, str) or not name.strip() or len(name) > 120 or not name.isprintable():
        return None
    row = {"slot": slot, "name": name}
    for field, limit in (("quantity", 2**64 - 1), ("plus", 65535), ("durability", 2**64 - 1)):
        value = item.get(field)
        if type(value) is int and 0 <= value <= limit:
            row[field] = value
    model = item.get("model")
    if type(model) is int and 0 < model <= 2**32 - 1:
        row["model"] = model
        native = item_model(model)
        if native.get("tid1") == 1 and native.get("tid2") == SPIRIT_ITEM_FAMILY:
            row.pop("durability", None)
        facts = item_facts(model, native, item.get("servername"), catalog)
        if facts:
            row["facts"] = facts
    return row


def container(slots, size, *, allow_empty=False, catalog=None):
    if not isinstance(slots, list) or type(size) is not int or not 0 < size <= 2048:
        return None
    if not slots and not allow_empty:
        return None
    items = []
    for slot, item in enumerate(slots[:size]):
        row = slot_item(slot, item, catalog)
        if row is not None:
            items.append(row)
    return {"size": size, "items": items}


def native_container(data, *, allow_empty=False, catalog=None):
    if isinstance(data, dict):
        slots = data.get("items")
        if isinstance(slots, list):
            return container(slots, data.get("size", len(slots)), allow_empty=allow_empty, catalog=catalog)
    return None


def optional_read(name, *args):
    reader = getattr(phBot, name, None)
    if reader:
        try:
            return reader(*args)
        except Exception:
            return None


@lru_cache(maxsize=2048)
def native_model_record(_scope, method, model):
    record = optional_read(method, model)
    return deepcopy(record) if isinstance(record, dict) else record


def social_label(value, limit=120):
    if isinstance(value, str):
        text = value.strip()
        if 0 < len(text) <= limit and text.isprintable():
            return text
    return None


def social_int(value, minimum, maximum):
    return value if type(value) is int and minimum <= value <= maximum else None


def social_flag(value):
    return bool(value) if type(value) is bool or social_int(value, 0, 1) is not None else None


def social_region(value):
    return value % 65536 if social_int(value, -32768, 65535) is not None else None


def native_zone_name(raw_region, region):
    name = social_label(optional_read("get_zone_name", raw_region))
    if name is None and raw_region != region:
        name = social_label(optional_read("get_zone_name", region))
    return name


def social_rows(native, maximum, project):
    if isinstance(native, dict):
        native = native.values()
    elif not isinstance(native, (list, tuple)):
        return None
    rows = {}
    for member in native:
        if not isinstance(member, dict):
            continue
        name = social_label(member.get("name"))
        if name is not None and name.casefold() not in rows:
            rows[name.casefold()] = dict(project(member), name=name)
            if len(rows) == maximum:
                break
    return [rows[key] for key in sorted(rows)]


def party_member(native, me, zones, remote_region=None):
    player = social_int(native.get("player_id"), 0, 2**32 - 1)
    nearby = None if player is None else player > 0
    x, y = native.get("x"), native.get("y")
    result = {
        "guild": social_label(native.get("guild")), "level": social_int(native.get("level"), 1, 255),
        "hp": social_int(native.get("hp_percent"), 0, 10), "mp": social_int(native.get("mp_percent"), 0, 10),
        "leader": social_flag(native.get("leader")), "nearby": nearby, "position": None,
    }
    if nearby and all(type(v) in (float, int) and abs(v) <= 1_000_000 for v in (x, y)):
        ours = social_region(me.get("region"))
        our_x, our_y = me.get("x"), me.get("y")
        raw_region = native.get("region")
        region = social_region(raw_region)
        # A verified outdoor section allows the same grid as the world map.
        outdoor = bool(ours) and outdoor_map_region(our_x, our_y) == ours
        member_section = outdoor_map_region(x, y) if outdoor else None
        if raw_region is None and member_section is not None:
            raw_region = region = member_section
        result["position"] = {"region": region, "x": x, "y": y}
        if region:
            if region not in zones:
                zones[region] = native_zone_name(raw_region, region)
            if zones[region] is not None:
                result["zone"] = zones[region]
            if ((region == ours or region == member_section)
                    and all(type(v) in (float, int) and abs(v) <= 1_000_000 for v in (our_x, our_y))):
                result["distance"] = round(math.hypot(x - our_x, y - our_y), 1)
    elif nearby is False and remote_region:
        result["remote_region"] = remote_region
        if remote_region not in zones:
            raw_region = remote_region - 65536 if remote_region >= 0x8000 else remote_region
            zones[remote_region] = native_zone_name(raw_region, remote_region)
        if zones[remote_region] is not None:
            result["zone"] = zones[remote_region]
    return result


def party_roster(native, observer, session=None):
    zones = {}
    members, leader = party_observation.match_members(session, native)

    def project(row):
        member_id, packet = members.get(id(row), (None, None))
        observed = party_member(row, observer, zones, packet.region if packet is not None else None)
        if packet is not None:
            if observed["hp"] is None:
                observed["hp"] = packet.hp
            if observed["mp"] is None:
                observed["mp"] = packet.mp
        if leader is not None:
            observed["leader"] = member_id == leader if member_id is not None else None
        return observed

    return social_rows(native, PARTY_MEMBER_LIMIT, project)


def guild_member(native, zones):
    online = social_flag(native.get("online"))
    raw_region = native.get("region")
    region = social_region(raw_region) if online else None
    zone = None
    if region:
        if region not in zones:
            zones[region] = native_zone_name(raw_region, region)
        zone = zones[region]
    return {
        "level": social_int(native.get("level"), 1, 255), "online": online,
        "region": region or None,
        **({"zone": zone} if zone is not None else {}),
        "donated_gp": social_int(native.get("donated_gp"), 0, 2**32 - 1),
        "authority": social_int(native.get("authority"), 0, 2**32 - 1),
    }


def nearby_party_players(me, party):
    if not isinstance(party, dict):
        return None
    if not party:
        return []
    x, y = me.get("x"), me.get("y")
    if not all(type(v) in (int, float) and abs(v) <= 1_000_000 for v in (x, y)):
        return None
    ours = me.get("region")
    nearby = []
    for player in party.values():
        if not isinstance(player, dict) or social_int(player.get("player_id"), 1, 2**32 - 1) is None:
            continue
        region = player.get("region")
        if type(ours) is int and type(region) is int and (ours & 65535) != (region & 65535):
            continue
        px, py = player.get("x"), player.get("y")
        if (all(type(v) in (int, float) and abs(v) <= 1_000_000 for v in (px, py))
                and (px, py) != (0, 0) and math.hypot(px - x, py - y) < 75):
            nearby.append(player)
    return nearby


def nearby_player(member, native):
    gear = None
    if native and isinstance(member.get("items"), (list, tuple)):
        items = member["items"]
        slots = []
        for item in items[:32]:
            name = social_label(item.get("name")) if isinstance(item, dict) else None
            if name is not None:
                slots.append({
                    "name": name, "model": social_int(item.get("model"), 1, 2**32 - 1),
                    "level": social_int(item.get("level"), 0, 255),
                    "degree": social_int(item.get("degree"), 0, 32), "plus": social_int(item.get("plus"), 0, 255),
                })
        gear = slots if slots or not items else None
    x, y = member.get("x"), member.get("y")
    position = None
    if all(type(v) in (int, float) and abs(v) <= 1_000_000 for v in (x, y)):
        position = {"region": social_region(member.get("region")), "x": x, "y": y}
        if member.get("_spawn_position_estimated") is True:
            position["estimated"] = True
    return {
        "guild": social_label(member.get("guild")), "level": social_int(member.get("level"), 1, 255),
        "position": position, "gear": gear,
    }


UNREAD_PLAYERS = object()


def players_observation(me, party, native=UNREAD_PLAYERS, source="nearby"):
    ours = (social_label(me.get("name")) or "").casefold()

    def other(row):
        name = social_label(row.get("name")) if isinstance(row, dict) else None
        return name is not None and name.casefold() != ours

    if native is UNREAD_PLAYERS:
        native = optional_read("get_players")
    native_available = False
    if isinstance(native, dict):
        observed = [row for player_id, row in native.items() if type(player_id) is int and player_id > 0
                    and isinstance(row, dict) and social_label(row.get("name")) is not None]
        native_available = bool(observed) or not native
        visible = [row for row in observed if other(row)]
        if visible:
            return {"source": source, "rows": social_rows(visible, 128, lambda row: nearby_player(row, True))}
    fallback = nearby_party_players(me, party)
    if fallback is not None:
        peers = [row for row in fallback if other(row)]
        if peers or not native_available:
            return {"source": "party", "rows": social_rows(peers, 128, lambda row: nearby_player(row, False))}
    if native_available:
        return {"source": source, "rows": []}
    return None


def taxi_passengers(native):
    if not isinstance(native, dict):
        return None
    rows = [dict(row, name=name) for name, row in native.items()
            if social_label(name) is not None and isinstance(row, dict)]
    if native and not rows:
        return None
    return social_rows(rows, 64, lambda row: {
        "level": social_int(row.get("level"), 1, 255),
        "remaining": social_int(row.get("remaining"), -(2**31), 2**31 - 1),
        "party": social_flag(row.get("party")), "exchanging": social_flag(row.get("exchanging")),
        "dead": social_flag(row.get("dead")),
    })


def guild_observations(me, locale):
    joined_guild = me.get("guild") != ""
    guild = optional_read("get_guild") if joined_guild else {}
    union = optional_read("get_guild_union") if joined_guild else {}
    zones = {}
    members = social_rows(guild, 256, lambda row: guild_member(row, zones))
    unions = social_rows(union, 64, lambda row: {
        "level": social_int(row.get("level"), 1, 255), "count": social_int(row.get("count"), 0, 65535),
        "master": social_label(row.get("master")),
    })
    if locale == VSRO and (ranks := guild_ranks.for_roster(me, guild)) is not None:
        for member in members:
            member["member_class"] = ranks[member["name"]]
    return {"guild": members, "guild_union": unions}


def live_guild_observation(me, bound_guild):
    raw_name = me.get("guild")
    name = social_label(raw_name)
    if raw_name != "" and name is None:
        return None
    if name != bound_guild:
        return {"name": name}
    locale = native_pick_locale(me)
    observations = guild_observations(me, locale)
    if name is not None:
        rows = observations["guild"]
        if rows is not None and not any(row["name"] == me["name"] for row in rows):
            observations["guild"] = None
        union = observations["guild_union"]
        if union and not any(guild["name"] == name for guild in union):
            observations["guild_union"] = None
    return {"name": name, "observations": dict(observations, game_locale=locale)}


def academy_observations(me, locale, *, require_membership=False):
    academy = optional_read("get_academy")
    rows = social_rows(academy, 64, lambda row: {
        "level": social_int(row.get("level"), 1, 255), "online": social_flag(row.get("online")),
        "member_type": social_int(row.get("type"), 0, 255),
    })
    if require_membership and academy and not any(member["name"] == me.get("name") for member in rows or []):
        rows = None
    observations = {"academy": rows}
    if locale == VSRO and (notice := academy_notice.for_member(me, academy, rows)) is not None:
        observations["academy_notice"] = notice
    return observations


def social_snapshot(me, party, native_players=UNREAD_PLAYERS, *, player_source="nearby", party_session=None):
    locale = native_pick_locale(me)
    observations = {
        "party": party_roster(party, me, party_session),
        **guild_observations(me, locale),
        **academy_observations(me, locale),
        "players": players_observation(me, party, native_players, player_source),
        "taxi": taxi_passengers(optional_read("get_taxi")),
    }
    if locale is not None and (observations["guild"] or observations["academy"]):
        observations["game_locale"] = locale
    return observations


def guild_container(me, native, catalog=None):
    global observed_guild_scope
    contents = native_container(native, catalog=catalog)
    guild = me.get("guild")
    if contents is None or not isinstance(guild, str) or not guild.strip():
        observed_guild_scope = None
        return contents
    scope = (game_epoch, me.get("server"), me.get("name"), me.get("account_id"), guild)
    gold = native.get("gold")
    if type(gold) is int and 0 <= gold <= 2**53 - 1:
        contents["gold"] = gold
    # Some clients return a sized array of empty slots before the first visit.
    # Such an array alone cannot establish that the guild store is empty.
    if contents["items"] or contents.get("gold", 0) > 0:
        observed_guild_scope = scope
    elif observed_guild_scope != scope:
        observed_guild_scope = None
    if observed_guild_scope == scope:
        contents["observed"] = True
    return contents


PET_KINDS = ("attack", "wolf", "horse", "transport", "pick", "fellow")
MAX_CARGO_UNITS = 2**53 - 1
JOB_GOODS_CONTAINERS = {"pouch_units": "job_pouch", "transport_units": "transport"}


def cargo_units(native, *, trade_transport=False, complete=False):
    if not isinstance(native, dict) or not isinstance(native.get("items"), list):
        return None
    items = native["items"]
    size = native.get("size", len(items) if trade_transport else None)
    if type(size) is not int or not 0 <= len(items) <= size <= 2048:
        return None
    if complete and len(items) != size and (trade_transport or items):
        return None
    units = 0
    for item in items:
        if empty_inventory_slot(item):
            continue
        if not isinstance(item, dict):
            return None
        if trade_transport:
            code = social_label(item.get("servername"))
            if code is None:
                return None
            if not re.fullmatch(r"ITEM_ETC_TRADE_[A-Z]+_[0-9]+", code):
                continue
        quantity = social_int(item.get("quantity"), 1, MAX_CARGO_UNITS)
        if quantity is None or units + quantity > MAX_CARGO_UNITS:
            return None
        units += quantity
    return units


def transport_goods_units(pets, *, complete=False):
    if not isinstance(pets, dict):
        return None
    total = 0
    for pet in pets.values():
        if not isinstance(pet, dict) or pet.get("type") not in PET_KINDS:
            return None
        if pet["type"] == "transport":
            units = cargo_units(pet, trade_transport=True, complete=complete)
            if units is None or total + units > MAX_CARGO_UNITS:
                return None
            total += units
    return total


def empty_inventory_slot(item):
    # phBot Testing 35.1.3 can return an empty mapping for an empty slot.
    return item is None or isinstance(item, dict) and not item


def equipment_snapshot(slots, catalog=None):
    equipment = container(slots[:BAG_START], min(len(slots), BAG_START), catalog=catalog)
    if equipment is None or len(slots) < BAG_START or optional_read("get_locale") != VSRO:
        return equipment
    worn = slots[JOB_SLOT]
    if empty_inventory_slot(worn) or (job_suit_item(worn) is not None
                                     and any(row["slot"] == JOB_SLOT for row in equipment["items"])):
        equipment["job_slot_observed"] = True
    return equipment


def carried_items(slots, capacity, catalog=None):
    items = []
    for slot, item in enumerate(slots[BAG_START:capacity], start=BAG_START):
        row = slot_item(slot, item, catalog)
        if row is None:
            continue
        identity = item_identity(item)
        if identity is not None and valid_label(identity[1]):
            row["code"] = identity[1]
        items.append(row)
    return items


def live_inventory_snapshot(config, server, bag):
    if not isinstance(bag, dict) or not isinstance(slots := bag.get("items"), list):
        return None
    capacity = social_int(bag.get("size", len(slots)), BAG_START, 256)
    if capacity is None or len(slots) < capacity:
        return None
    catalog = read_item_catalog(config, server)
    carried = carried_items(slots, capacity, catalog)
    equipment = equipment_snapshot(slots, catalog)
    if (equipment is None or len(carried) + len(equipment["items"])
            != sum(not empty_inventory_slot(item) for item in slots[:capacity])):
        return None
    return {"carried": {"size": capacity, "items": carried}, "equipment": equipment}


def live_cargo_snapshot(config, server, pets, job_pouch):
    catalog = read_item_catalog(config, server)

    def read(native, allow_empty=False):
        contents = native_container(native, allow_empty=allow_empty, catalog=catalog)
        if contents is None:
            return None
        slots = native["items"]
        if len(slots) != contents["size"] and not (allow_empty and not slots):
            return None
        if len(contents["items"]) != sum(not empty_inventory_slot(item) for item in slots):
            return None
        for row in contents["items"]:
            identity = item_identity(slots[row["slot"]])
            if identity is not None and valid_label(identity[1]):
                row["code"] = identity[1]
        return contents

    def for_pet(kind):
        candidates = [pet for pet in pets.values() if pet["type"] == kind]
        return read(candidates[0]) if len(candidates) == 1 else None

    known_pets = isinstance(pets, dict) and all(
        isinstance(pet, dict) and pet.get("type") in PET_KINDS for pet in pets.values())
    containers = {"job_pouch": read(job_pouch, allow_empty=True),
                  "pickup_pet": for_pet("pick") if known_pets else None,
                  "transport": for_pet("transport") if known_pets else None}
    goods = {"pouch_units": cargo_units(job_pouch, complete=True) if containers["job_pouch"] is not None else None,
             "transport_units": transport_goods_units(pets, complete=True)}
    return containers, goods


def collect_containers(me, slots, storage, pets, job_pouch, catalog):
    by_type = {p.get("type"): p for p in pets.values() if isinstance(p, dict)
               and p.get("type") in ("pick", "transport")} if isinstance(pets, dict) else {}
    return {
        "equipment": equipment_snapshot(slots, catalog),
        "job_pouch": native_container(job_pouch, allow_empty=True, catalog=catalog),
        "storage": storage,
        "guild": guild_container(me, optional_read("get_guild_storage"), catalog),
        "pickup_pet": native_container(by_type.get("pick"), catalog=catalog),
        "transport": native_container(by_type.get("transport"), catalog=catalog),
    }


def quest_npc_model_name(scope, model):
    record = native_model_record(scope, "get_monster", model)
    if isinstance(record, dict) and social_label(record.get("servername")) is not None:
        return social_label(record.get("name"))
    return None


def quest_objectives(native):
    if not isinstance(native, (list, tuple)) or len(native) > 16:
        return None
    seen, rows = set(), []
    for objective in native:
        if not isinstance(objective, dict):
            return None
        identifier = social_int(objective.get("id"), 0, 2**32 - 1)
        code = social_label(objective.get("servername"))
        if identifier is None or (identifier, code) in seen:
            return None
        seen.add((identifier, code))
        rows.append({"id": identifier, "code": code, "notice": social_label(objective.get("notice"), 300),
                     "progress": social_int(objective.get("progress"), 0, 2**32 - 1),
                     "completed": social_flag(objective.get("completed"))})
    return rows


def quest_observations(native, nearby_npcs, server, *, objectives=False):
    if not isinstance(native, dict) or len(native) > 128:
        return None
    scope = server, game_epoch
    nearby_npcs = nearby_npcs.values() if isinstance(nearby_npcs, dict) else ()
    names = {}
    for npc in nearby_npcs:
        if (isinstance(npc, dict) and (model := social_int(npc.get("model"), 1, 2**32 - 1)) is not None
                and (name := social_label(npc.get("name")))):
            if names.setdefault(model, name) != name:
                names[model] = None
    rows = []
    for quest_id, quest in native.items():
        if social_int(quest_id, 1, 2**32 - 1) is None or not isinstance(quest, dict):
            continue
        code = social_label(quest.get("servername"))
        name = social_label(quest.get("name"), 200) or code
        if name is None:
            continue
        npcs = quest.get("npc")
        candidates = npcs[:32] if isinstance(npcs, (list, tuple)) else ()
        models = sorted({model for model in candidates if social_int(model, 1, 2**32 - 1) is not None})[:16]
        rows.append({
            "id": quest_id, "name": name, "code": code,
            "npcs": [{"model": model, "name": names.get(model) or quest_npc_model_name(scope, model)}
                     for model in models],
            "objectives_completed": social_flag(quest.get("objectives_completed")),
            "completed": social_flag(quest.get("completed")),
        })
        if objectives and (details := quest_objectives(quest.get("objectives"))) is not None:
            rows[-1]["objectives"] = details
    return sorted(rows, key=lambda quest: quest["id"]) if rows or not native else None


def pet_observations(native):
    if not isinstance(native, dict) or len(native) > 16:
        return None
    rows = []
    for pet in native.values():
        if not isinstance(pet, dict):
            return None
        kind = pet.get("type")
        if kind not in PET_KINDS:
            kind = "unknown"
        hp = social_int(pet.get("hp"), 0, 2**32 - 1)
        hp_max = social_int(pet.get("hp_max"), 1, 2**32 - 1)
        if (kind == "pick" and hp == 0 and hp_max is None) or (hp is not None and hp_max is not None and hp > hp_max):
            hp = None
        rows.append({
            "kind": kind, "name": social_label(pet.get("name")), "code": social_label(pet.get("servername")),
            "model": social_int(pet.get("model"), 1, 2**32 - 1), "hp": hp, "hp_max": hp_max,
            "level": social_int(pet.get("level"), 1, 255), "mounted": social_flag(pet.get("mounted")),
        })
    return sorted(rows, key=lambda pet: (pet["kind"], pet["model"] or 0, pet["name"] or "")) if rows or not native else None


AUTO_MASTERY_FIELDS = {"gap": "Gap", "masteries": "Mastery", "skills": "Skill"}
MASTERY_KEY = os.urandom(32)
mastery_catalog_cache = None
quest_catalog_cache = None


def mastery_settings(values, unique=False):
    if not isinstance(values, dict) or set(values) != set(AUTO_MASTERY_FIELDS):
        return None
    if social_int(values["gap"], 0, 9) is None:
        return None
    for key, limit in (("masteries", 32), ("skills", 256)):
        rows = values[key]
        if not isinstance(rows, list) or len(rows) > limit or not all(valid_label(name) for name in rows):
            return None
        if unique and len(set(rows)) != len(rows):
            return None
    return values


def saved_mastery(profile):
    part = profile.get("Auto Mastery") if isinstance(profile, dict) else None
    if isinstance(part, dict):
        return mastery_settings({key: part.get(native) for key, native in AUTO_MASTERY_FIELDS.items()})
    return None


def mastery_revision(session, profile, settings):
    raw = json.dumps([session, profile, settings], sort_keys=True, ensure_ascii=True, separators=(",", ":"))
    return hashlib.blake2s(raw.encode("ascii"), key=MASTERY_KEY).hexdigest()


TRADE_LOOP_EDIT_LIMIT = 128


def saved_trade_loop(saved):
    trade = profile_section(saved, "Trade")
    if isinstance(trade, dict) and isinstance(runs := trade.get("Loop"), list):
        return runs


def trade_loop_snapshot(saved, profile, session):
    if not valid_profile_name(profile) or not isinstance(session, str) or not re.fullmatch(r"[a-f0-9]{32}", session):
        return None
    if (runs := saved_trade_loop(saved)) is not None:
        return {"runs": len(runs), "revision": mastery_revision(session, "trade-loop:" + profile, runs)}


def native_catalog_path(config, key, server):
    if not isinstance(config, dict):
        return None
    if key in config:
        sources = config[key]
        filename = sources.get(server) if isinstance(sources, dict) else None
    else:
        filename = server + ".db3" if isinstance(server, str) else None
    if not isinstance(filename, str) or not re.fullmatch(r"[a-zA-Z0-9_. -]{1,120}\.db3", filename):
        return None
    root = (CONFIG.parent.resolve().parent / "Data").resolve(strict=True)
    path = (root / filename).resolve(strict=True)
    return path if path.parent == root and path.is_file() else None


ItemCatalog = namedtuple("ItemCatalog", "rarities magic_options combat quality magic_modifiers trade_transports",
                         defaults=(None, None, None))
ItemQuality = namedtuple("ItemQuality", "degrees options ranges hit_rate_increments seal_grades requirements",
                         defaults=(None, None))
MAX_ITEM_ATTRIBUTES = 32
MAX_ITEM_QUALITY_BYTES = 4 * 1024 * 1024
# vSRO: the native item type for trade transport summon items.
TRADE_TRANSPORT_TYPE = (3, 3, 2)
MAX_TRADE_TRANSPORTS = 128

# Zero-based positions in the 43-field vSRO items.combat column. Attack
# and weapon reinforcement use the outer bounds of two native pairs.
WEAPON_BASE_STATS = (
    ("physical_attack", 0, 3, 1), ("magical_attack", 5, 8, 1),
    ("physical_reinforcement", 10, 13, 10), ("magical_reinforcement", 14, 17, 10),
    ("attack_rate", 18, 19, 1), ("critical", 20, 21, 1),
    ("durability_capacity", 34, 35, 1), ("attack_distance", 36, 36, 10),
)
ARMOR_BASE_STATS = (
    ("physical_defense", 22, 23, 1), ("magical_defense", 25, 26, 1),
    ("physical_reinforcement", 10, 11, 10), ("magical_reinforcement", 14, 15, 10),
    ("parry_rate", 28, 29, 1), ("durability_capacity", 34, 35, 1),
)
ACCESSORY_BASE_STATS = (("physical_absorption", 37, 38, 1), ("magical_absorption", 40, 41, 1))
EQUIPMENT_BASE_STATS = {
    **dict.fromkeys((1, 2, 3, 9, 10, 11), ARMOR_BASE_STATS),
    4: ARMOR_BASE_STATS + (("block_rate", 31, 32, 1),),
    5: ACCESSORY_BASE_STATS, 6: WEAPON_BASE_STATS, 12: ACCESSORY_BASE_STATS,
}


# Each tuple names the five-bit group, the independent bound pairs, and
# the increment column. Weapon hit rate uses the client-only HRInc field.
DURABILITY_VALUE = ("durability_capacity", 0, ((34, 35),), None)
ARMOR_REINFORCEMENT_VALUES = (
    ("physical_reinforcement", 1, ((10, 11),), None),
    ("magical_reinforcement", 2, ((14, 15),), None),
)
WEAPON_VALUE_STATS = (
    ("physical_attack", 4, ((0, 1), (2, 3)), 4), ("magical_attack", 5, ((5, 6), (7, 8)), 9),
    ("physical_reinforcement", 1, ((10, 11), (12, 13)), None),
    ("magical_reinforcement", 2, ((14, 15), (16, 17)), None),
    ("attack_rate", 3, ((18, 19),), None), ("critical", 6, ((20, 21),), None),
    DURABILITY_VALUE,
)
ARMOR_VALUE_STATS = (
    ("physical_defense", 3, ((22, 23),), 24), ("magical_defense", 4, ((25, 26),), 27),
    *ARMOR_REINFORCEMENT_VALUES, ("parry_rate", 5, ((28, 29),), 30), DURABILITY_VALUE,
)
SHIELD_VALUE_STATS = (
    ("physical_defense", 4, ((22, 23),), 24), ("magical_defense", 5, ((25, 26),), 27),
    *ARMOR_REINFORCEMENT_VALUES, ("block_rate", 3, ((31, 32),), None), DURABILITY_VALUE,
)
ACCESSORY_VALUE_STATS = (("physical_absorption", 0, ((37, 38),), 39), ("magical_absorption", 1, ((40, 41),), 42))
EQUIPMENT_VALUE_STATS = {
    **dict.fromkeys((1, 2, 3, 9, 10, 11), ARMOR_VALUE_STATS),
    4: SHIELD_VALUE_STATS, 5: ACCESSORY_VALUE_STATS, 6: WEAPON_VALUE_STATS, 12: ACCESSORY_VALUE_STATS,
}
FRACTIONAL_ITEM_STATS = frozenset(("physical_defense", "magical_defense", "physical_reinforcement", "magical_reinforcement",
                                   "physical_absorption", "magical_absorption"))


@lru_cache(maxsize=2048)
def equipment_combat_values(raw):
    if len(raw) > 1024 or raw.count(",") != 42:
        return
    try:
        values = tuple(float(field) for field in raw.split(","))
    except ValueError:
        return
    if all(0 <= value <= 10**9 for value in values):
        return values


@lru_cache(maxsize=2048)
def base_equipment_stats(family, raw):
    mapped = EQUIPMENT_BASE_STATS.get(family)
    values = equipment_combat_values(raw)
    if mapped is None or values is None:
        return {}
    return {key: [round(values[low] / divisor, 4), round(values[high] / divisor, 4)]
            for key, low, high, divisor in mapped if 0 <= values[low] <= values[high] and values[high] > 0}


def read_magic_options(db):
    columns = {row[1] for row in db.execute("PRAGMA table_info(magicoption)")}
    detail = "name,inc_dec,param3" if {"name", "inc_dec", "param3"} <= columns else "NULL,NULL,NULL"
    options, modifiers = {}, {}
    seen = set()
    for index, (option_id, display, template, name, direction, param3) in enumerate(db.execute(
        f"SELECT id,display,line,{detail} FROM magicoption LIMIT 4097"
    )):
        if index == 4096 or option_id in seen:
            return {}, {}
        if social_int(option_id, 1, 2**32 - 1) is None:
            continue
        seen.add(option_id)
        display = social_label(display)
        if display is not None:
            options[option_id] = (display, social_label(template, 128))
        if valid_label(name, 96) and type(direction) is int:
            modifiers[option_id] = (name, direction, param3)
    return options, modifiers


def item_quality_file(path):
    try:
        source = path.with_suffix(".item-quality.json").resolve(strict=True)
        details = source.stat()
        if source.parent == path.parent and stat.S_ISREG(details.st_mode) and details.st_size <= MAX_ITEM_QUALITY_BYTES:
            return source, details.st_ino, details.st_mtime_ns, details.st_size
    except (OSError, RuntimeError):
        pass


def item_requirement_values(values):
    if not isinstance(values, dict):
        return {}
    result = {}
    for key, allowed in (("race", ("chinese", "european")), ("gender", ("female", "male"))):
        if values.get(key) in allowed:
            result[key] = values[key]
    if level := social_int(values.get("level"), 1, 255):
        result["level"] = level
    native = values.get("masteries")
    if isinstance(native, list) and len(native) <= 4:
        masteries = {}
        for row in native:
            if not isinstance(row, dict):
                continue
            kind = social_int(row.get("id"), 2, 65535)
            name = social_label(row.get("name"))
            level = social_int(row.get("level"), 1, 255)
            if kind is not None and name is not None and level is not None:
                choice = {"id": kind, "name": name, "level": level}
                if masteries.setdefault(kind, choice) != choice:
                    masteries[kind] = None
        choices = [row for row in masteries.values() if row is not None]
        if choices:
            result["masteries"] = choices
    return result


def read_item_quality(source, catalog_path, rarities):
    if source is None:
        return None
    try:
        with source[0].open("rb") as stream:
            raw = stream.read(MAX_ITEM_QUALITY_BYTES + 1)
        manifest = json.loads(raw) if len(raw) <= MAX_ITEM_QUALITY_BYTES else None
        if not isinstance(manifest, dict) or manifest.get("version") != 1:
            return None
        digest = hashlib.sha256()
        with catalog_path.open("rb") as stream:
            for part in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(part)
        if digest.hexdigest() != manifest.get("catalog_sha256"):
            return None
        degrees, options, ranges = {}, {}, {}
        for model, code, degree in manifest["items"]:
            if ((model, code) in rarities and social_int(model, 1, 2**32 - 1) is not None
                    and social_int(degree, 1, 30) is not None):
                if (model, code) in degrees:
                    return None
                degrees[(model, code)] = degree
        for option, name, degree, low, high in manifest["options"]:
            if (social_int(option, 1, 2**32 - 1) is None or not valid_label(name, 96)
                    or social_int(degree, 1, 30) is None or social_int(low, 1, 65535) is None
                    or social_int(high, low, 65535) is None or option in options):
                return None
            bounds = (low, high)
            options[option] = (name, degree, bounds)
            key = (name, degree)
            if ranges.setdefault(key, bounds) != bounds:
                ranges[key] = None
        hit_rate_increments = {}
        for model, code, increment in manifest.get("hit_rate_increments", []):
            if ((model, code) in degrees and type(increment) in (int, float) and 0 <= increment <= 10**9):
                if (model, code) in hit_rate_increments:
                    return None
                hit_rate_increments[(model, code)] = increment
        seal_grades = {}
        for model, code, grade in manifest.get("seal_grades", []):
            key = (model, code)
            if key in degrees and rarities.get(key) is True and valid_label(grade, 48):
                if key in seal_grades:
                    return None
                seal_grades[key] = grade
        requirements = {}
        for model, code, raw in manifest.get("requirements", []):
            key = (model, code)
            if key in degrees and (values := item_requirement_values(raw)):
                if key in requirements:
                    return None
                requirements[key] = values
        return ItemQuality(degrees, options, ranges, hit_rate_increments, seal_grades, requirements)
    except (OSError, ValueError, TypeError, KeyError, RecursionError):
        return None


def read_item_catalog(config, server):
    global item_catalog_cache
    if optional_read("get_locale") != VSRO:
        return None
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        path = native_catalog_path(config, "item_catalogs", server)
        if path is None:
            return None
        before = path.stat()
        quality_source = item_quality_file(path)
        signature = (server, path, before.st_ino, before.st_mtime_ns, before.st_size, quality_source)
        if item_catalog_cache is not None and item_catalog_cache[0] == signature:
            return item_catalog_cache[1]
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        try:
            columns = db.execute("PRAGMA table_info(items)").fetchall()
            if [row[1] for row in columns if row[5]] != ["id"]:
                return None
            column_names = {row[1] for row in columns}
            has_combat = {"tid1", "tid2", "combat"} <= column_names
            combat_columns = "tid1,tid2,combat" if has_combat else "NULL,NULL,NULL"
            rarities = {}
            combat = {}
            for index, (model, code, rare, kind, family, raw) in enumerate(db.execute(
                f"SELECT id,servername,rare,{combat_columns} FROM items LIMIT 40001"
            )):
                if index == 40000:
                    return None
                if social_int(model, 1, 2**32 - 1) is None or not valid_label(code, 128):
                    continue
                if social_int(rare, 0, 1) is not None:
                    rarities[(model, code)] = bool(rare)
                if kind == 1 and family in EQUIPMENT_BASE_STATS and isinstance(raw, str) and 0 < len(raw) <= 1024:
                    combat[(model, code)] = (family, raw)
            trade_transports = None
            if {"tid1", "tid2", "tid3"} <= column_names:
                rows = db.execute("SELECT id,servername FROM items WHERE tid1=? AND tid2=? AND tid3=? ORDER BY id LIMIT ?",
                                  (*TRADE_TRANSPORT_TYPE, MAX_TRADE_TRANSPORTS + 1)).fetchall()
                if len(rows) <= MAX_TRADE_TRANSPORTS and all(
                        social_int(model, 1, 2**32 - 1) is not None and valid_label(code, 128) for model, code in rows):
                    trade_transports = tuple(rows)
            try:
                magic_options, modifiers = read_magic_options(db)
            except sqlite3.Error:
                magic_options, modifiers = {}, {}
        finally:
            db.close()
        quality = read_item_quality(quality_source, path, rarities)
        after = path.stat()
        if (after.st_ino, after.st_mtime_ns, after.st_size, item_quality_file(path)) != signature[2:]:
            return None
        catalog = ItemCatalog(rarities, magic_options, combat, quality, modifiers, trade_transports)
        item_catalog_cache = signature, catalog
        return catalog
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None


def trade_transport_choices(catalog):
    if catalog is None or catalog.trade_transports is None:
        return None
    choices = []
    for model, code in catalog.trade_transports:
        native = item_model(model)
        native_type = tuple(native.get(field) for field in ("tid1", "tid2", "tid3"))
        if native.get("code") != code or native_type != TRADE_TRANSPORT_TYPE or not (name := native.get("name")):
            return None
        choices.append({"model": model, "name": name})
    return choices


def native_magic_attributes(catalog, model, code, records):
    if not records or catalog is None or (model, code) not in catalog.rarities:
        return []
    attributes = []
    for option_id, value in records:
        option = catalog.magic_options.get(option_id)
        if option is not None:
            display, template = option
            if template is not None:
                percent = blue_quality(catalog.quality, (model, code), option_id, value) if "%2" in template else None
                if percent is None:
                    template = template.replace(" (+%2%)", "")
                else:
                    template = re.sub(r"%2(?!\d)", str(percent), template)
                rendered = re.sub(r"%1(?!\d)", str(value), template)
                if valid_label(rendered) and not re.search(r"%\d", rendered):
                    display = rendered
            attributes.append({"id": option_id, "label": display})
    return attributes


def blue_quality(quality, model_key, option_id, value):
    if quality is None or model_key not in quality.degrees or option_id not in quality.options:
        return None
    degree = quality.degrees[model_key]
    name, source_degree, bounds = quality.options[option_id]
    if source_degree != degree:
        bounds = quality.ranges.get((name, degree))
    if bounds is not None:
        low, high = bounds
        if low <= value <= high:
            return 0 if low == high else (value - low) * 100 // (high - low)


def combat_option_modifiers(item, catalog):
    if item.blue_options != len(item.blue_records):
        return None
    result = Counter()
    known = catalog.magic_modifiers or {}
    for option, value in item.blue_records:
        if option not in known:
            return None
        name, direction, param3 = known[option]
        if (name, direction) == ("MATTR_DUR", 1):
            result["durability_capacity"] += value
        elif (name, direction) == ("MATTR_DEC_MAXDUR", -1):
            result["durability_capacity"] -= value
        elif (name, direction) == ("MATTR_NOT_REPARABLE", -1):
            if social_int(param3, 0, 65535) is None:
                return None
            result["durability_capacity"] += param3
        elif (name, direction) == ("MATTR_HR", 1):
            result["attack_rate"] += value
        elif (name, direction) == ("MATTR_ER", 1):
            result["parry_rate"] += value
    return result


def equipment_stat_values(item, catalog):
    if catalog is None or item.effective_plus is None or item.family not in EQUIPMENT_VALUE_STATS:
        return {}
    specs = EQUIPMENT_VALUE_STATS[item.family]
    key = (item.model, item.code)
    model = catalog.combat.get(key)
    if (model is None or model[0] != item.family or item.variance >> (5 * len(specs))
            or (values := equipment_combat_values(model[1])) is None):
        return {}
    modifiers = combat_option_modifiers(item, catalog)
    stats = {}
    for stat_name, group, pairs, increment_column in specs:
        if stat_name in ("durability_capacity", "attack_rate", "parry_rate") and modifiers is None:
            continue
        increment = values[increment_column] if increment_column is not None else 0
        if stat_name == "attack_rate" and item.effective_plus:
            increment = catalog.quality.hit_rate_increments.get(key) if catalog.quality else None
            if increment is None:
                continue
        if not all(values[low] <= values[high] for low, high in pairs):
            continue
        ratio = ((item.variance >> (5 * group)) & 31) / 31
        bonus = increment * item.effective_plus
        if stat_name in FRACTIONAL_ITEM_STATS:
            unit = 10 if stat_name.endswith("reinforcement") else 1
            observed = [math.floor(((values[high] - values[low]) * ratio + values[low] + bonus) * 10 / unit + 0.5) / 10
                        for low, high in pairs]
        else:
            percent = modifiers.get(stat_name, 0) if modifiers is not None else 0
            base = [math.floor((values[high] - values[low]) * ratio + values[low] + int(bonus) + 0.5)
                    for low, high in pairs]
            observed = [max(1, value + math.trunc(value * percent / 100)) if value and percent else value for value in base]
        if 0 <= observed[0] <= observed[-1] <= 10**9 and observed[-1] > 0:
            stats[stat_name] = [observed[0], observed[-1]]
    return stats


def equipment_instance_source(item, catalog, *, include_expiry=False):
    source = {"family": item.family, "blue_options": item.blue_options}
    if include_expiry and item.expires_at is not None:
        source["expires_at"] = item.expires_at
    if item.family in ROLL_ITEM_FAMILIES:
        source["variance"] = item.variance
        if (values := equipment_stat_values(item, catalog)):
            source["stat_values"] = values
    attributes = native_magic_attributes(catalog, item.model, item.code, item.blue_records)
    if attributes:
        source["blue_attributes"] = attributes
    return source


def native_normal_attack(skill_id, row):
    return (skill_id == 1 and type(row.get("mastery")) is int and row["mastery"] == 0
            and row.get("servername") == "SKILL_PUNCH_01")


def learned_mastery_ids(skills):
    if not isinstance(skills, dict) or len(skills) > 512:
        return []
    return sorted({mastery for row in skills.values() if isinstance(row, dict)
                   and (mastery := social_int(row.get("mastery"), 1, 2**32 - 1)) is not None})


def read_skill_groups(db, learned):
    # The verified vSRO skill rows distinguish debuffs, healing, resurrection and imbues.
    columns = {row[1] for row in db.execute("PRAGMA table_info(skills)")}
    if not {"attack_type", "attack_hits", "target_required", "duration", "attributes"} <= columns:
        return None
    if not learned:
        return {}
    bindings = ",".join("?" for _ in learned)
    rows = db.execute("SELECT id,mastery,servername,attack_type,attack_hits,target_required,duration,attributes "
                      "FROM skills WHERE id IN (" + bindings + ")", tuple(learned))
    kinds = {}
    for skill_id, mastery, code, attack, hits, target, duration, attributes in rows:
        if learned.get(skill_id) != (mastery, code):
            continue
        tags = set(attributes.split(",")) if isinstance(attributes, str) else set()
        group = []
        if ((attack in (5, 6) and target == 1 and social_int(hits, 1, 2**32 - 1) is not None)
                or (attack == 0 and "1886876788" in tags)):
            group.append("attack")
        if attack == 0 and social_int(duration, 1, 2**32 - 1) is not None:
            group.append("buff")
        if "1836542056" in tags:
            group.append("healing")
        if "1919251317" in tags:
            group.append("resurrect")
        if (attack == 8 and target == 0 and code.startswith(("SKILL_CH_", "SKILL_EU_ROG_"))
                and social_int(hits, 1, 2**32 - 1) is not None
                and social_int(duration, 1, 2**32 - 1) is not None):
            group.append("imbue")
        if group:
            kinds[skill_id] = group
    return kinds


def spawn_skill_layouts(db):
    columns = list(db.execute("PRAGMA table_info(skills)"))
    if ([column[1] for column in columns if column[5]] != ["id"]
            or not {"servername", "attributes"} <= {column[1] for column in columns}):
        return {}
    layouts = {}
    for index, (skill_id, code, attributes) in enumerate(db.execute(
        "SELECT id,servername,attributes FROM skills LIMIT 65537"
    )):
        if index == 65536:
            return {}
        if (social_int(skill_id, 1, 2**32 - 1) is None or not valid_label(code, 128)
                or not isinstance(attributes, str) or len(attributes) > 4096
                or not re.fullmatch(r"[0-9]+(?:,[0-9]+)*", attributes)):
            continue
        # Native atfe (auto transfer effect) adds the spawn's creator flag.
        layouts[skill_id] = (code, "1701213281" in attributes.split(","))
    return layouts if any(creator for _, creator in layouts.values()) else {}


def spawn_actor_layouts(db):
    columns = list(db.execute("PRAGMA table_info(monsters)"))
    if ([column[1] for column in columns if column[5]] != ["id"]
            or not {"servername", "tid1", "tid2", "tid3"} <= {column[1] for column in columns}):
        return {}
    layouts = {}
    rows = db.execute(
        "SELECT id,servername,tid1,tid2,tid3 FROM monsters WHERE (tid1=1 AND tid2=0 AND tid3=0)"
        " OR (tid1=2 AND ((tid2=1 AND tid3 BETWEEN 1 AND 5) OR (tid2=2 AND tid3 IN (0,1))"
        " OR (tid2=3 AND tid3 BETWEEN 1 AND 8) OR (tid2=4 AND tid3 BETWEEN 1 AND 4)"
        " OR (tid2=5 AND tid3 BETWEEN 1 AND 6))) LIMIT 65537"
    )
    for index, (model, code, kind, family, subtype) in enumerate(rows):
        if index == 65536:
            return {}
        if (social_int(model, 1, 2**32 - 1) is not None and valid_label(code, 128)
                and all(type(value) is int for value in (kind, family, subtype))):
            layouts[model] = (code, (kind, family, subtype))
    return layouts


def spawn_portal_models(db):
    if "model" not in {row[1] for row in db.execute("PRAGMA table_info(teleport)")}:
        return set()
    models = set()
    for index, (model,) in enumerate(db.execute("SELECT DISTINCT model FROM teleport LIMIT 16385")):
        if index == 16384:
            return set()
        if social_int(model, 1, 2**32 - 1) is not None:
            models.add(model)
    return models


def read_spawn_layouts(config, server):
    global spawn_layout_cache
    unavailable = {}, {}, set()
    try:
        import sqlite3
    except ImportError:
        return unavailable
    try:
        path = native_catalog_path(config, "mastery_catalogs", server)
        if path is None:
            return unavailable
        before = path.stat()
        signature = (server, path, before.st_ino, before.st_mtime_ns, before.st_size)
        if spawn_layout_cache is not None and spawn_layout_cache[0] == signature:
            return spawn_layout_cache[1]
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        try:
            db.execute("BEGIN")
            layouts = spawn_skill_layouts(db), spawn_actor_layouts(db), spawn_portal_models(db)
        finally:
            db.close()
        after = path.stat()
        if (after.st_ino, after.st_mtime_ns, after.st_size) != signature[2:]:
            return unavailable
        spawn_layout_cache = signature, layouts
        return layouts
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return unavailable


def read_mastery_catalog(config, server, ids, native_skills):
    global mastery_catalog_cache
    if not ids:
        return None
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        path = native_catalog_path(config, "mastery_catalogs", server)
        if path is None:
            return None
        info = path.stat()
        known = []
        if isinstance(native_skills, dict) and len(native_skills) <= 512:
            for skill_id, skill in native_skills.items():
                if (social_int(skill_id, 1, 2**32 - 1) is not None and isinstance(skill, dict)
                        and skill.get("mastery") in ids and valid_label(skill.get("servername"))):
                    known.append((skill_id, skill["mastery"], skill["servername"]))
        known.sort()
        signature = (path, info.st_mtime_ns, info.st_size, tuple(ids), tuple(known))
        if mastery_catalog_cache is not None and mastery_catalog_cache[0] == signature:
            return mastery_catalog_cache[1]
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        try:
            db.execute("BEGIN")
            for skill_id, mastery, code in known[:12]:
                if db.execute("SELECT mastery,servername FROM skills WHERE id=?", (skill_id,)).fetchone() != (mastery, code):
                    return None
            binds = ",".join("?" for _ in ids)
            categories = dict(db.execute("SELECT id,type FROM mastery WHERE id IN (" + binds + ")", ids))
            books = {}
            linked = {}
            learned = {skill_id: (mastery, code) for skill_id, mastery, code in known}
            ranks = db.execute(
                "SELECT id,servername,group_id,mastery,skillgroup,name,level FROM skills WHERE mastery IN (" + binds + ")"
                " AND level BETWEEN 1 AND 255 AND group_id>0"
                " ORDER BY (skillgroup BETWEEN 0 AND 65535) DESC,level,id LIMIT 25001", ids
            )
            for index, (skill_id, code, group, mastery, series, name, level) in enumerate(ranks):
                if index == 25000:
                    return None
                if social_int(group, 1, 2**32 - 1) is None or not valid_label(name):
                    continue
                key = (mastery, group)
                series = social_int(series, 0, 65535)
                if key not in books:
                    books[key] = {"id": group, "mastery": mastery, "series": series, "name": name, "required_level": level}
                    if len(books) > 768:
                        return None
                elif series is not None and books[key]["series"] != series:
                    books[key]["series"] = None
                if learned.get(skill_id) == (mastery, code):
                    linked[skill_id] = group
            result = categories, list(books.values()), linked, read_skill_groups(db, learned)
        finally:
            db.close()
        after = path.stat()
        if (after.st_mtime_ns, after.st_size) != signature[1:3]:
            return None
        mastery_catalog_cache = signature, result
        return result
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None


def quest_target_codes(value):
    return (code for part in value.split(",") if (code := social_label(part))) if isinstance(value, str) else ()


class QuestNoticeParser(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []

    def handle_starttag(self, tag, attrs):
        if tag == "br":
            self.parts.append("\n")

    def handle_data(self, data):
        self.parts.append(data.replace("\r", " ").replace("\n", " "))


def quest_notices(db):
    columns = {row[1] for row in db.execute("PRAGMA table_info(quest_speech)")}
    if not {"quest_servername", "servername", "notice"} <= columns:
        return {}
    notices = {}
    for code, markup in db.execute("""SELECT quest_servername, notice FROM quest_speech
        WHERE servername='SN_PAYCON_'||quest_servername GROUP BY quest_servername
        HAVING count(*)=1 AND length(notice) BETWEEN 1 AND 16384 ORDER BY quest_servername LIMIT 8193"""):
        if not isinstance(markup, str):
            continue
        parser = QuestNoticeParser()
        parser.feed(markup)
        parser.close()
        lines = [" ".join(line.split()) for line in "".join(parser.parts).split("\n")]
        notice = "\n".join(lines).strip()
        if 0 < len(notice) <= 4096 and all(not line or line.isprintable() for line in lines):
            notices[code] = notice
    return notices


def catalog_quests(db):
    records = db.execute("SELECT id,quest_servername,quest_name,npc_start,npc_end,level FROM quest ORDER BY id LIMIT 8193").fetchall()
    if len(records) > 8192:
        return None
    names = {}
    for code, name in db.execute("SELECT servername,name FROM monsters ORDER BY id LIMIT 100001"):
        if social_label(code) and social_label(name):
            names.setdefault(code, social_label(name))
    mob_codes = {}
    for quest, value in db.execute("SELECT quest_servername,location FROM quest_monsters ORDER BY quest_servername,location LIMIT 32769"):
        codes = mob_codes.setdefault(quest, {})
        for code in quest_target_codes(value):
            if len(codes) < 32 and code.startswith("MOB_"):
                codes[code] = None

    def targets(codes):
        return [{"code": code, "name": names.get(code)} for code in codes]

    notices = quest_notices(db)
    rows = []
    ids = {}
    for quest_id, raw_code, raw_name, start, end, level in records:
        code = social_label(raw_code)
        if social_int(quest_id, 0, 2**32 - 1) is None or code is None:
            continue
        if quest_id in ids:
            return None
        ids[quest_id] = code
        npcs = list(dict.fromkeys((*quest_target_codes(start), *quest_target_codes(end))))[:16]
        row = {"id": quest_id, "code": code, "name": social_label(raw_name, 200) or code,
               "level": social_int(level, 0, 255), "npcs": targets(npcs), "monsters": targets(mob_codes.get(raw_code, ()))}
        if notice := notices.get(raw_code):
            row["notice"] = notice
        rows.append(row)
    if records and not rows:
        return None
    encoded = payload_bytes(rows)
    if len(encoded) > 4 * 1024 * 1024 - 2048 and notices:
        for row in rows:
            row.pop("notice", None)
        encoded = payload_bytes(rows)
    if len(encoded) > 4 * 1024 * 1024 - 2048:
        return None
    return hashlib.sha256(encoded).hexdigest(), rows, ids, frozenset(ids.values())


def read_quest_catalog(config, server, active):
    global quest_catalog_cache
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        path = native_catalog_path(config, "quest_catalogs", server)
        if path is None:
            return None
        info = path.stat()
        signature = (path, info.st_mtime_ns, info.st_size)
        if quest_catalog_cache is None or quest_catalog_cache[0] != signature:
            db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.2)
            try:
                db.execute("BEGIN")
                result = catalog_quests(db)
            finally:
                db.close()
            after = path.stat()
            if (after.st_mtime_ns, after.st_size) != signature[1:] or result is None:
                return None
            quest_catalog_cache = signature, result
        revision, rows, ids, codes = quest_catalog_cache[1]
        for quest in active or ():
            code = quest.get("code")
            quest_id = quest["id"]
            if code is not None and (quest_id in ids or code in codes) and ids.get(quest_id) != code:
                return None
        return revision, rows
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None


PICK_RULE_LIMIT = 40_000
CHARACTER_RULE_BYTES = 8 * 1024 * 1024
PICK_RULE_BATCH_SIZE = 100
PICK_RULE_QUANTITY_LIMIT = 100_000
PICK_RULE_SOUND_BYTES = 16 * 1024 * 1024
PICK_RULE_EZ_COLUMNS = ("pick", "pet_pick", "sell", "store", "store_guild")
PICK_RULE_COLUMNS = {
    "pick": "pick", "pet_pick": "pet", "sell": "sell", "store": "store", "store_guild": "storeguild",
    "drop": "drop_item", "take_storage": "takestorage", "take_guild": "takeguildstorage",
}
PICK_RULE_QUANTITIES = {"take_quantity": "take_quantity", "pick_quantity": "quantity"}
PICK_RULE_EDIT_COLUMNS = {**PICK_RULE_COLUMNS, **PICK_RULE_QUANTITIES}
PICK_RULE_EZ_GROUPS = {"armor", "weapons", "hp", "mp", "vigors", "universal", "purification",
                       "elixirs", "materials", "elements", "tablets", "stones", "quest"}


def pick_rule_ez_group(tid1, tid2, tid3, code):
    # phBot's native types are broad for consumables and tablets. Use the item code family there.
    if tid1 == 1:
        if tid2 == 6:
            return "weapons"
        if tid2 in (1, 2, 3, 9, 10, 11):
            return "armor"
    if tid1 != 3:
        return None
    code = code or ""
    if tid2 == 1 and tid3 in (1, 2, 3):
        family, group = {
            1: ("ITEM_ETC_HP_POTION_", "hp"),
            2: ("ITEM_ETC_MP_POTION_", "mp"),
            3: ("ITEM_ETC_ALL_POTION_", "vigors"),
        }[tid3]
        return group if code.startswith(family) else None
    if (tid2, tid3) == (2, 6) and code.startswith("ITEM_ETC_CURE_ALL_"):
        return "universal"
    if (tid2, tid3) == (2, 1) and code.startswith("ITEM_ETC_CURE_RANDOM_"):
        return "purification"
    if (tid2, tid3) == (9, 0):
        return "quest"
    if tid2 == 10 and tid3 in (1, 4):
        return "elixirs"
    if tid2 == 11:
        if tid3 in (1, 2, 7):
            return "stones"
        if tid3 == 3 and (code.startswith("ITEM_MALL_DSTAB_")
                          or code.startswith("ITEM_ETC_ARCHEMY_") and "TABLET_" in code):
            return "tablets"
        if tid3 == 4:
            return "materials"
        if tid3 == 5 and code and not code.startswith("ITEM_MALL_DSTAB_ELEMENT_"):
            return "elements"
    return None


def character_db_path(server, name):
    if not server or not name or not valid_profile_name(server) or not valid_profile_name(name):
        return None
    root = CONFIG.parent.resolve(strict=True)
    source = root / (server + "_" + name + ".db3")
    if source.is_symlink() or not source.is_file() or source.resolve(strict=True).parent != root:
        return None
    return source


def read_character_rules(server, name, project):
    try:
        return read_rule_database(character_db_path(server, name), project)
    except (OSError, ValueError, RuntimeError):
        return None


def read_rule_database(source, project):
    if source is None:
        return None
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        db = sqlite3.connect(source.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        try:
            return project(db)
        finally:
            db.close()
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None


def read_pick_rules(server, name):
    return read_character_rules(server, name, project_pick_rules)


def native_pick_locale(me):
    return (social_int(me.get("locale"), 1, 255)
            or social_int(optional_read("get_locale"), 1, 255))


def pick_rule_source(config, me, saved, locale):
    shared = saved.get("Shared Pick Filter") if isinstance(saved, dict) else None
    try:
        personal = character_db_path(me["server"], me["name"])
    except (OSError, ValueError, RuntimeError):
        personal = None
    if shared is not True:
        return ("personal" if shared is False else "unconfirmed"), personal, shared is False
    sources = config.get("shared_pick_rules")
    entry = sources.get(str(locale)) if locale is not None and isinstance(sources, dict) else None
    file = entry.get("file") if isinstance(entry, dict) else None
    if not isinstance(file, str) or not re.fullmatch(r"(?:Config|Data)/[A-Za-z0-9_. -]{1,120}\.(?:db3|sqlite3?)", file):
        return "locale_shared", None, False
    try:
        config_dir = CONFIG.parent.resolve(strict=True)
        directory, name = file.split("/")
        root = config_dir if directory == "Config" else (config_dir.parent / "Data").resolve(strict=True)
        candidate = root / name
        path = candidate.resolve(strict=True)
        if candidate.is_symlink() or path.parent != root or not path.is_file() or path == personal:
            return "locale_shared", None, False
        if personal is not None and path.samefile(personal):
            return "locale_shared", None, False
        return "locale_shared", path, entry.get("edit") is True
    except (OSError, ValueError, RuntimeError):
        return "locale_shared", None, False


class PickRuleRows(list):
    # The local digest binds edits to exact saved sounds while the wire list reports presence.
    sound_digest = None


def project_pick_rules(db):
    if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='pickfilter'").fetchone() is None:
        return None
    schema = {column[1] for column in db.execute("PRAGMA table_info(pickfilter)")}
    optional = {key: column for key, column in PICK_RULE_EDIT_COLUMNS.items()
                if key not in PICK_RULE_EZ_COLUMNS and column in schema}
    sounds = "sound" in schema
    if sounds:
        optional["has_sound"] = "CASE WHEN typeof(sound)='text' AND length(sound)<=512 THEN sound END"
    projection = ",".join(["id", "CASE WHEN length(name)<=120 THEN name END",
                           "CASE WHEN length(type)<=120 THEN type END",
                           "level", "tid1", "tid2", "tid3", "rare", "pick", "pet", "sell", "store", "storeguild",
                           *optional.values()])
    records = db.execute(
        f"SELECT {projection} FROM pickfilter ORDER BY id LIMIT ?", (PICK_RULE_LIMIT + 1,),
    ).fetchall()
    if len(records) > PICK_RULE_LIMIT:
        return None
    rows = PickRuleRows()
    sound_digest = hashlib.sha256() if sounds else None
    previous = 0
    for item_id, label, code, level, tid1, tid2, tid3, rare, pick, pet, sell, store, guild, *extra in records:
        if social_int(item_id, previous + 1, 2**32 - 1) is None:
            return None
        previous = item_id
        row = {"id": item_id, "name": social_label(label), "code": social_label(code),
                     "level": social_int(level, 0, 255), "tid1": social_int(tid1, 0, 255),
                     "tid2": social_int(tid2, 0, 255), "tid3": social_int(tid3, 0, 255),
                     "rare": social_flag(rare), "pick": social_flag(pick), "pet_pick": social_flag(pet),
                     "sell": social_flag(sell), "store": social_flag(store), "store_guild": social_flag(guild)}
        group = pick_rule_ez_group(row["tid1"], row["tid2"], row["tid3"], row["code"])
        if group is not None:
            row["ez_group"] = group
        for key, value in zip(optional, extra):
            if key == "has_sound":
                decoded = bool(value) if isinstance(value, str) else None
                if decoded:
                    sound_digest.update(payload_bytes([item_id, value]))
            else:
                decoded = social_int(value, 0, 2**32 - 1) if key in PICK_RULE_QUANTITIES else social_flag(value)
            if decoded is not None:
                row[key] = decoded
        rows.append(row)
    if optional and len(payload_bytes(rows)) > CHARACTER_RULE_BYTES - 2048:
        # Keep the existing item catalog within its wire limit when the optional fields do not fit.
        for row in rows:
            for key in optional:
                row.pop(key, None)
    elif sound_digest is not None:
        rows.sound_digest = sound_digest.hexdigest()
    return rows


def character_rules_revision(session, route, rows, source=None):
    encoded = payload_bytes(rows) if rows is not None else b""
    if encoded and len(encoded) <= CHARACTER_RULE_BYTES - 2048:
        digest = hashlib.sha256(encoded).hexdigest()
        private_sound = getattr(rows, "sound_digest", None)
        values = [digest, private_sound] if private_sound is not None else digest
        return mastery_revision(session, route, [source, values] if source is not None else values)
    return None


def pick_rule_access(config, me):
    if not selected(config, me):
        return "off"
    overrides = config.get("pick_rule_access", [])
    if not isinstance(overrides, list):
        return "off"
    for entry in overrides:
        if matches([entry], me):
            mode = entry.get("mode")
            if mode == "edit" and not gameplay_writes_enabled(config, me):
                return "read_only"
            return mode if mode in ("edit", "read_only", "off") else "off"
    if "pick_rule_characters" in config:
        # Preserve configured allowlists and read-only installs from earlier publishers.
        if not matches(config["pick_rule_characters"], me):
            return "off"
        if "command_characters" not in config or not setting_enabled(config, me, "pick_rules", "get_config_path"):
            return "read_only"
    return "edit" if gameplay_writes_enabled(config, me) else "read_only"


def can_edit_pick_rules(config, me, saved):
    return (isinstance(saved, dict) and type(saved.get("Shared Pick Filter")) is bool
            and callable(getattr(phBot, "get_config_path", None)) and pick_rule_access(config, me) == "edit")


def pick_rule_edit_groups(groups):
    if not isinstance(groups, dict) or not groups or not groups.keys() <= PICK_RULE_EZ_GROUPS:
        return None
    edits = {}
    for group, flags in groups.items():
        columns = PICK_RULE_EZ_COLUMNS[:3] if group == "quest" else PICK_RULE_EZ_COLUMNS
        if (not isinstance(flags, list) or not flags or any(flag not in columns for flag in flags)
                or len(set(flags)) != len(flags)):
            return None
        edits[group] = tuple((column, column in flags) for column in columns)
    return edits


def pick_rule_batches(rows, params, sound_path=None):
    if "groups" in params:
        groups = pick_rule_edit_groups(params["groups"])
        if groups is None:
            return None
        observed = {group: [] for group in groups}
        for row in rows:
            group = row.get("ez_group")
            if group in observed:
                observed[group].append(row)
        selected = [(observed[group], changes) for group, changes in groups.items()]
    else:
        ids, changes = params["item_ids"], params.get("changes", {})
        if (not isinstance(ids, list) or not 1 <= len(ids) <= PICK_RULE_LIMIT
                or any(social_int(item, 1, 2**32 - 1) is None for item in ids) or len(set(ids)) != len(ids)
                or not isinstance(changes, dict) or not (changes or sound_path is not None)
                or not changes.keys() <= PICK_RULE_EDIT_COLUMNS.keys()
                or any((social_int(value, 0, PICK_RULE_QUANTITY_LIMIT) is None if key in PICK_RULE_QUANTITIES
                        else type(value) is not bool) for key, value in changes.items())):
            return None
        wanted = set(ids)
        matching = [row for row in rows if row["id"] in wanted]
        if len(matching) != len(ids):
            return None
        selected = [(matching, tuple(changes.items()))]
    batches = []
    for matching, changes in selected:
        if not matching or any(row.get(key) is None for row in matching for key, _ in changes):
            return None
        if sound_path is not None and any(row.get("has_sound") is None for row in matching):
            return None
        ids = [row["id"] for row in matching if any(row[key] != value for key, value in changes)
               or sound_path is not None and (sound_path or row["has_sound"])]
        if ids:
            if sound_path is not None:
                changes += (("sound", sound_path),)
            batches.append((ids, changes))
    return batches


def save_pick_rules(source, session, params, sound_path=None, revision_source=None):
    if ("sound" in params) != (sound_path is not None) or ("groups" in params and sound_path is not None):
        return False
    try:
        import sqlite3
    except ImportError:
        return False
    db = sqlite3.connect(source.as_uri() + "?mode=rw", uri=True, timeout=0.2)
    try:
        with db:
            db.execute("BEGIN IMMEDIATE")
            if db.execute("SELECT 1 FROM sqlite_master WHERE type='trigger' AND tbl_name='pickfilter'").fetchone():
                return False
            rows = project_pick_rules(db)
            revision = character_rules_revision(session, "pick-rules", rows, revision_source)
            if rows is None or revision is None or revision != params["expected_revision"]:
                return False
            batches = pick_rule_batches(rows, params, sound_path)
            if not batches:
                return False
            for ids, changes in batches:
                names = ["sound" if key == "sound" else PICK_RULE_EDIT_COLUMNS[key] for key, _ in changes]
                assignments = ",".join(name + "=?" for name in names)
                values = tuple(value if key == "sound" else int(value) for key, value in changes)
                for start in range(0, len(ids), PICK_RULE_BATCH_SIZE):
                    page = tuple(ids[start:start + PICK_RULE_BATCH_SIZE])
                    markers = ",".join("?" for _ in page)
                    changed = db.execute(f"UPDATE pickfilter SET {assignments} WHERE id IN ({markers})", values + page)
                    readback = db.execute(f"SELECT {','.join(names)} FROM pickfilter WHERE id IN ({markers})", page)
                    if changed.rowcount != len(page) or readback.fetchall() != [values] * len(page):
                        db.rollback()
                        return False
        return True
    finally:
        db.close()


TOWN_BUY_LIMIT = 40_000
TOWN_BUY_MAX = 100_000
TOWN_BUY_COUNTS = {"quantity", "from_level"}
TOWN_BUY_FLAGS = {"enabled", "buy_once"}


def read_town_buy(server, name):
    return read_character_rules(server, name, project_town_buy)


def project_town_buy(db):
    if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='town'").fetchone() is None:
        return None
    levels_available = {"id", "type", "level"} <= {column[1] for column in db.execute("PRAGMA table_info(pickfilter)")}
    level = ("(SELECT CASE WHEN count(*)=1 THEN max(p.level) END FROM pickfilter p "
             "WHERE p.id=t.id AND p.type=t.item_servername)" if levels_available else "NULL")
    records = db.execute(
        f"""SELECT t.id, CASE WHEN length(t.item_name)<=120 THEN t.item_name END,
                   CASE WHEN length(t.item_servername)<=120 THEN t.item_servername END,
                   {level}, t.enabled, t.quantity, t.from_level, t.buy_once
            FROM town t ORDER BY t.id LIMIT ?""",
        (TOWN_BUY_LIMIT + 1,),
    ).fetchall()
    if len(records) > TOWN_BUY_LIMIT:
        return None
    items = []
    previous = 0
    for item_id, name, code, required_level, enabled, quantity, from_level, buy_once in records:
        if social_int(item_id, previous + 1, 2**32 - 1) is None:
            return None
        previous = item_id
        items.append({
            "id": item_id, "name": social_label(name), "code": social_label(code),
            "level": social_int(required_level, 0, 255), "enabled": social_flag(enabled),
            "quantity": social_int(quantity, 0, TOWN_BUY_MAX), "from_level": social_int(from_level, 0, TOWN_BUY_MAX),
            "buy_once": social_flag(buy_once),
        })
    return items


def can_edit_town_buy(config, me, _saved=None):
    return (reports_character(config, me, "town_buy_characters")
            and setting_enabled(config, me, "town_buy", "get_config_path"))


def save_town_buy(source, session, params):
    try:
        import sqlite3
    except ImportError:
        return False
    item_id, changes = params["item_id"], params["changes"]
    if (social_int(item_id, 1, 2**32 - 1) is None or not isinstance(changes, dict) or not changes
            or not changes.keys() <= (TOWN_BUY_COUNTS | TOWN_BUY_FLAGS)
            or any(type(value) is not bool if key in TOWN_BUY_FLAGS
                   else social_int(value, 0, TOWN_BUY_MAX) is None for key, value in changes.items())):
        return False
    db = sqlite3.connect(source.as_uri() + "?mode=rw", uri=True, timeout=0.2)
    try:
        with db:
            db.execute("BEGIN IMMEDIATE")
            if db.execute("SELECT 1 FROM sqlite_master WHERE type='trigger' AND tbl_name='town'").fetchone():
                return False
            items = project_town_buy(db)
            revision = character_rules_revision(session, "town-buy", items)
            if items is None or revision is None or revision != params["expected_revision"]:
                return False
            item = next((item for item in items if item["id"] == item_id), None)
            if item is None or any(item[field] is None for field in changes):
                return False
            if all(item[field] == value for field, value in changes.items()):
                return False
            assignments = ", ".join(field + "=?" for field in changes)
            values = tuple(int(value) for value in changes.values())
            written = db.execute(f"UPDATE town SET {assignments} WHERE id=?", (*values, item_id))
            observed = db.execute(f"SELECT {','.join(changes)} FROM town WHERE id=?", (item_id,)).fetchone()
            if written.rowcount != 1 or observed != values:
                db.rollback()
                return False
        return True
    finally:
        db.close()


class CharacterRulePublisher:
    def __init__(self, route, config_key, payload_key, read, can_edit):
        self.route = route
        self.config_key = config_key
        self.payload_key = payload_key
        self.read = read
        self.can_edit = can_edit
        prefix = route.replace("-", "_")
        self.revision_field = prefix + "_revision"
        self.edit_field = prefix + "_edit"
        self.dirty = threading.Event()
        self.reset(None)

    def reset(self, identity):
        self.identity = identity
        self.next_read = 0
        self.snapshot = None
        self.delivered = None

    def observe(self, config, data, scope, saved, *, read_args=None, revision_source=None, enabled=None, editable=None):
        data.pop(self.revision_field, None)
        data.pop(self.edit_field, None)
        session = data.get("game_session")
        if enabled is None:
            enabled = reports_character(config, data, self.config_key)
        if not session or not enabled:
            if self.identity is not None:
                self.reset(None)
            return
        args = (data["server"], data["name"]) if read_args is None else read_args
        identity = (scope, session, args, revision_source)
        if self.identity != identity:
            self.reset(identity)
        now = time.monotonic()
        if now >= self.next_read or self.dirty.is_set():
            self.dirty.clear()
            self.next_read = now + 60
            rows = self.read(*args)
            revision = character_rules_revision(session, self.route, rows, revision_source)
            if revision is not None:
                self.snapshot = revision, rows
            else:
                self.next_read = now + 20
                self.snapshot = None
                self.delivered = None
        if self.snapshot is not None:
            data[self.revision_field] = self.snapshot[0]
            profile = data.get("profile")
            if editable is None:
                editable = data.get("bot_controls") is True
            if (editable and valid_profile_name(profile)
                    and profile.casefold() != PROFILE_HOLD.casefold() and self.can_edit(config, data, saved)):
                data[self.edit_field] = True

    def send(self, config, envelope, credential, extra=None, *, route=None):
        if self.snapshot is None:
            return
        revision, rows = self.snapshot
        identity = (revision, extra)
        now = time.monotonic()
        if self.delivered is not None and identity == self.delivered[0] and now < self.delivered[1]:
            return
        try:
            post(config, dict(envelope, revision=revision, **{self.payload_key: rows}, **(extra or {})), route or self.route, credential)
            self.delivered = identity, now + 300
        except (OSError, ValueError):
            self.delivered = None


QUEST_RULE_FLAGS = {"enabled", "return_scroll"}
QUEST_RULE_LIMIT = 8192


def project_quest_rules(db):
    rows = []
    for quest_id, code, enabled, turn_in, script in db.execute(
        """SELECT id,quest_servername,enabled,return_scroll,
           CASE WHEN typeof(script)='text' THEN length(script)>0 END
           FROM quest ORDER BY id LIMIT ?""", (QUEST_RULE_LIMIT + 1,),
    ):
        if social_int(quest_id, 0, 2**32 - 1) is None or not valid_label(code):
            return None
        rows.append({"id": quest_id, "code": code, "enabled": social_flag(enabled),
                     "return_scroll": social_flag(turn_in), "has_script": social_flag(script)})
    return rows if len(rows) <= QUEST_RULE_LIMIT else None


def read_quest_rules(server, name):
    return read_character_rules(server, name, project_quest_rules)


def can_edit_quest_rules(config, me, _saved=None):
    return (reports_character(config, me, "quest_rule_characters")
            and setting_enabled(config, me, "quest_rules", "get_config_path"))


def save_quest_rules(source, session, params, script_path=None):
    try:
        import sqlite3
    except ImportError:
        return False
    targets, changes = params["quests"], params["changes"]
    if (not isinstance(targets, list) or not 1 <= len(targets) <= QUEST_RULE_LIMIT
            or any(not isinstance(target, dict) or target.keys() != {"id", "code"}
                   or social_int(target["id"], 0, 2**32 - 1) is None or not valid_label(target["code"])
                   for target in targets)
            or not isinstance(changes, dict) or (not changes and script_path is None) or not changes.keys() <= QUEST_RULE_FLAGS
            or any(type(value) is not bool for value in changes.values())):
        return False
    wanted = {target["id"]: target["code"] for target in targets}
    if len(wanted) != len(targets):
        return False
    db = sqlite3.connect(source.as_uri() + "?mode=rw", uri=True, timeout=0.2)
    try:
        with db:
            db.execute("BEGIN IMMEDIATE")
            if db.execute("SELECT 1 FROM sqlite_master WHERE type='trigger' AND tbl_name='quest'").fetchone():
                return False
            rows = project_quest_rules(db)
            revision = character_rules_revision(session, "quest-rules", rows)
            if revision is None or revision != params["expected_revision"]:
                return False
            selected = [row for row in rows if row["id"] in wanted]
            if (len(selected) != len(wanted) or any(row["code"] != wanted[row["id"]] for row in selected)
                    or any(row[key] is None for row in selected for key in changes)
                    or (script_path is not None and any(row["has_script"] is None for row in selected))):
                return False
            differs = any(row[key] != value for row in selected for key, value in changes.items())
            native_changes = {key: int(value) for key, value in changes.items()}
            if script_path is not None:
                native_changes["script"] = script_path
                differs |= any(db.execute("SELECT script FROM quest WHERE id=? AND quest_servername=?", (quest_id, code)).fetchone()
                               != (script_path,) for quest_id, code in wanted.items())
            if not differs:
                return False
            assignments = ",".join(key + "=?" for key in native_changes)
            values = tuple(native_changes.values())
            fields = ",".join(native_changes)
            for quest_id, code in wanted.items():
                where = (quest_id, code)
                changed = db.execute(f"UPDATE quest SET {assignments} WHERE id=? AND quest_servername=?", values + where)
                observed = db.execute(f"SELECT {fields} FROM quest WHERE id=? AND quest_servername=?", where).fetchone()
                if changed.rowcount != 1 or observed != values:
                    db.rollback()
                    return False
        return True
    finally:
        db.close()


TRADE_ITEM_LIMIT = 1024
TRADE_QUANTITY_MAX = 2**31 - 1


def project_trade_items(db):
    rows = []
    previous = 0
    for item_id, code, name, enabled, quantity in db.execute(
        """SELECT id,CASE WHEN length(servername)<=255 THEN servername END,CASE WHEN length(name)<=255 THEN name END,
                  enabled,quantity FROM trade ORDER BY id LIMIT ?""", (TRADE_ITEM_LIMIT + 1,),
    ):
        if social_int(item_id, previous + 1, 2**32 - 1) is None:
            return None
        previous = item_id
        rows.append({"id": item_id, "code": code if valid_label(code, 255) else None, "name": social_label(name, 255),
                     "enabled": social_flag(enabled), "quantity": social_int(quantity, 0, TRADE_QUANTITY_MAX)})
    return rows if len(rows) <= TRADE_ITEM_LIMIT else None


def read_trade_items(server, name):
    return read_character_rules(server, name, project_trade_items)


def can_edit_trade_items(config, me, _saved=None):
    return (reports_character(config, me, "trade_item_characters")
            and setting_enabled(config, me, "trade_items", "get_config_path"))


def save_trade_items(source, session, params):
    try:
        import sqlite3
    except ImportError:
        return False
    ids, changes = params["item_ids"], params["changes"]
    if (not isinstance(ids, list) or not 1 <= len(ids) <= TRADE_ITEM_LIMIT
            or any(social_int(item_id, 1, 2**32 - 1) is None for item_id in ids) or len(set(ids)) != len(ids)
            or not isinstance(changes, dict) or not changes or not changes.keys() <= {"enabled", "quantity"}
            or any(type(value) is not bool if key == "enabled" else social_int(value, 0, TRADE_QUANTITY_MAX) is None
                   for key, value in changes.items())):
        return False
    db = sqlite3.connect(source.as_uri() + "?mode=rw", uri=True, timeout=0.2)
    try:
        with db:
            db.execute("BEGIN IMMEDIATE")
            if db.execute("SELECT 1 FROM sqlite_schema WHERE type='trigger' AND tbl_name='trade'").fetchone():
                return False
            rows = project_trade_items(db)
            revision = character_rules_revision(session, "trade-items", rows)
            if revision is None or revision != params["expected_revision"]:
                return False
            selected = {row["id"]: row for row in rows}
            if any(item_id not in selected or selected[item_id]["code"] is None
                   or any(selected[item_id][field] is None for field in changes) for item_id in ids):
                return False
            if all(selected[item_id][field] == value for item_id in ids for field, value in changes.items()):
                return False
            assignments = ",".join(field + "=?" for field in changes)
            columns = ",".join(changes)
            values = tuple(int(value) for value in changes.values())
            for item_id in ids:
                target = (item_id, selected[item_id]["code"])
                changed = db.execute(f"UPDATE trade SET {assignments} WHERE id=? AND servername=?", values + target)
                observed = db.execute(f"SELECT {columns} FROM trade WHERE id=? AND servername=?", target).fetchone()
                if changed.rowcount != 1 or observed != values:
                    db.rollback()
                    return False
        return True
    finally:
        db.close()


STALL_RULE_LIMIT = 40_000
STALL_RULE_FLAGS = {"stall", "consignment"}
STALL_RULE_PRICES = {"stall_price", "consignment_price"}


def stall_rule_price(value):
    return str(value) if social_int(value, 0, 2**63 - 1) is not None else None


def project_stall_rules(db):
    has_item_types = db.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='pickfilter'"
    ).fetchone() is not None
    types = "p.tid1,p.tid2,p.tid3" if has_item_types else "NULL,NULL,NULL"
    join = "LEFT JOIN pickfilter p ON p.id=s.id AND p.type=s.servername COLLATE BINARY" if has_item_types else ""
    records = db.execute(
        f"""SELECT s.id,CASE WHEN length(s.servername)<=120 THEN s.servername END,
                   CASE WHEN length(s.name)<=120 THEN s.name END,s.level,s.rare,
                   {types},s.stall,s.stall_price,s.consignment,s.consignment_price,s.quantity
            FROM stall s {join} ORDER BY s.id LIMIT ?""", (STALL_RULE_LIMIT + 1,),
    ).fetchall()
    if len(records) > STALL_RULE_LIMIT:
        return None
    rows = []
    previous = 0
    for record in records:
        (item_id, code, name, level, rare, tid1, tid2, tid3,
         stall, stall_price, consignment, consignment_price, quantity) = record
        if social_int(item_id, previous + 1, 2**32 - 1) is None:
            return None
        previous = item_id
        type_ids = [social_int(tid, 0, 255) for tid in (tid1, tid2, tid3)]
        rows.append({
            "id": item_id, "code": code if valid_label(code) else None, "name": social_label(name),
            "level": social_int(level, 0, 255), "rare": social_flag(rare),
            "type_ids": type_ids if None not in type_ids else None,
            "stall": social_flag(stall), "stall_price": stall_rule_price(stall_price),
            "consignment": social_flag(consignment), "consignment_price": stall_rule_price(consignment_price),
            "quantity": social_int(quantity, 0, 2**31 - 1),
        })
    return rows


def read_stall_rules(server, name):
    return read_character_rules(server, name, project_stall_rules)


def can_edit_stall_rules(config, me, _saved=None):
    return (reports_character(config, me, "stall_rule_characters")
            and setting_enabled(config, me, "stall_rules", "get_config_path"))


def save_stall_rules(source, session, params):
    try:
        import sqlite3
    except ImportError:
        return False
    ids, changes = params["item_ids"], params["changes"]
    if (not isinstance(ids, list) or not 1 <= len(ids) <= STALL_RULE_LIMIT
            or any(social_int(item_id, 1, 2**32 - 1) is None for item_id in ids) or len(set(ids)) != len(ids)
            or not isinstance(changes, dict) or not changes
            or not changes.keys() <= STALL_RULE_FLAGS | STALL_RULE_PRICES | {"quantity"}):
        return False
    encoded = []
    for field, value in changes.items():
        if field in STALL_RULE_FLAGS:
            if type(value) is not bool:
                return False
        elif field in STALL_RULE_PRICES:
            if (not isinstance(value, str) or not re.fullmatch(r"0|[1-9][0-9]{0,18}", value)
                    or int(value) > 2**63 - 1):
                return False
        elif social_int(value, 0, 2**31 - 1) is None:
            return False
        encoded.append(int(value))
    values = tuple(encoded)
    db = sqlite3.connect(source.as_uri() + "?mode=rw", uri=True, timeout=0.2)
    try:
        with db:
            db.execute("BEGIN IMMEDIATE")
            if db.execute("SELECT 1 FROM sqlite_master WHERE type='trigger' AND tbl_name='stall'").fetchone():
                return False
            rows = project_stall_rules(db)
            revision = character_rules_revision(session, "stall-rules", rows)
            if revision is None or revision != params["expected_revision"]:
                return False
            selected = {row["id"]: row for row in rows}
            if any(item_id not in selected or selected[item_id]["code"] is None
                   or any(selected[item_id][field] is None for field in changes) for item_id in ids):
                return False
            targets = {item_id: selected[item_id]["code"] for item_id in ids
                       if any(selected[item_id][field] != value for field, value in changes.items())}
            if not targets:
                return False
            assignments = ",".join(field + "=?" for field in changes)
            updates = (values + target for target in targets.items())
            written = db.executemany(f"UPDATE stall SET {assignments} WHERE id=? AND servername=? COLLATE BINARY", updates)
            columns = ",".join(changes)
            observed = {item_id for item_id, code, *fields in db.execute(f"SELECT id,servername,{columns} FROM stall")
                        if item_id in targets and targets[item_id] == code and tuple(fields) == values}
            if written.rowcount != len(targets) or observed != targets.keys():
                db.rollback()
                return False
        return True
    finally:
        db.close()


pick_rules = CharacterRulePublisher("pick-rules", "pick_rule_characters", "rows", read_rule_database, can_edit_pick_rules)
town_buy = CharacterRulePublisher("town-buy", "town_buy_characters", "items", read_town_buy, can_edit_town_buy)
trade_items = CharacterRulePublisher("trade-items", "trade_item_characters", "items", read_trade_items, can_edit_trade_items)
stall_rules = CharacterRulePublisher("stall-rules", "stall_rule_characters", "rows", read_stall_rules, can_edit_stall_rules)
quest_rules = CharacterRulePublisher("quest-rules", "quest_rule_characters", "rows", read_quest_rules, can_edit_quest_rules)


# Legion vSRO names these learned families differently from their saved Party Buffs keys.
PARTY_BUFF_ALIASES = {
    516: ((re.compile(r"SKILL_EU_WARLOCK_SOULA_STUNLINK_B_[0-9]+"), "Mask of Nightmare"),),
    518: (
        (re.compile(r"SKILL_EU_CLERIC_BLESSA_STR_[AB]_[0-9]+"), "Str"),
        (re.compile(r"SKILL_EU_CLERIC_BLESSA_INT_[AB]_[0-9]+"), "Int"),
        (re.compile(r"SKILL_EU_CLERIC_BLESSA_PHYSICAL_[ABC]_[0-9]+"), "Physical Buff"),
        (re.compile(r"SKILL_EU_CLERIC_BLESSA_MAGICAL_[AB]_[0-9]+"), "Magical Buff"),
    ),
}


def mastery_observation(config, me, native_masteries, native_skills):
    disciplines = None
    if isinstance(native_masteries, dict) and len(native_masteries) <= 32:
        disciplines = [{"id": key, "name": row["name"], "level": social_int(row.get("level"), 0, 255)}
                       for key, row in sorted(native_masteries.items(), key=lambda pair: str(pair[0]))
                       if social_int(key, 1, 2**32 - 1) is not None and isinstance(row, dict) and valid_label(row.get("name"))]
    learned = None
    if isinstance(native_skills, dict) and len(native_skills) <= 512:
        learned = [{"id": key, "name": row["name"], "mastery": social_int(row.get("mastery"), 1, 2**32 - 1),
                    "level": social_int(row.get("level"), 0, 255), "active": social_flag(row.get("active")),
                    "can_cast": social_flag(row.get("can_cast"))}
                   for key, row in native_skills.items()
                   if social_int(key, 1, 2**32 - 1) is not None and isinstance(row, dict) and valid_label(row.get("name"))]
    catalog = read_mastery_catalog(config, me["server"], [row["id"] for row in disciplines or []], native_skills)
    vsro = me.get("locale") == VSRO or optional_read("get_locale") == VSRO
    books = None
    kinds = None
    if catalog is not None:
        categories, books, linked, groups = catalog
        if vsro:
            kinds = groups
        for row in disciplines:
            row["category"] = social_label(categories.get(row["id"]))
        for row in learned or []:
            if row["id"] in linked:
                row["book"] = linked[row["id"]]
    for row in learned or []:
        native = native_skills[row["id"]]
        if native_normal_attack(row["id"], native):
            row["skill_groups"] = ["attack"]
        elif kinds is not None and row["id"] in kinds:
            row["skill_groups"] = kinds[row["id"]]
        code = native.get("servername")
        if vsro and isinstance(code, str):
            for pattern, key in PARTY_BUFF_ALIASES.get(row["mastery"], ()):
                if pattern.fullmatch(code):
                    row["party_buff_key"] = key
                    break
    bot_activity.learn(me, learned if vsro else None)
    result = {"disciplines": disciplines, "skills": learned, "catalog": books}
    if kinds is not None and learned is not None:
        result["skill_groups_available"] = True
    return result


@lru_cache(maxsize=512)
def native_monster_level(_epoch, model):
    native = optional_read("get_monster", model)
    return social_int(native.get("level"), 1, 255) if isinstance(native, dict) else None


def outdoor_map_region(x, y):
    if not all(type(value) in (float, int) and abs(value) <= 1_000_000 for value in (x, y)):
        return None
    column = math.floor(x / 192) + 135
    row = math.floor(y / 192) + 92
    if 0 <= column <= 255 and 0 <= row <= 127:
        return ((row << 8) | column) or None
    return None


def map_markers(objects, me, *, fallback_region=None, monsters=False, drops=False):
    if not isinstance(objects, dict):
        return None
    outdoors = fallback_region is not None and outdoor_map_region(me.get("x"), me.get("y")) == fallback_region
    markers = []
    for entry in objects.values():
        if not isinstance(entry, dict):
            continue
        name, region = entry.get("name"), entry.get("region")
        x, y = entry.get("x"), entry.get("y")
        if not isinstance(name, str) or not name.strip() or len(name) > 120 or not name.isprintable():
            continue
        if region is None:
            region = (outdoor_map_region(x, y) if outdoors else None) or fallback_region
        else:
            region = social_region(region)
        if region is None:
            continue
        if not all(type(n) in (float, int) and abs(n) <= 1_000_000 for n in (x, y)):
            continue
        marker = {"name": name, "region": region, "x": x, "y": y}
        if entry.get("_spawn_position_estimated") is True:
            marker["estimated"] = True
        if monsters:
            level = social_int(entry.get("level"), 1, 255)
            model = social_int(entry.get("model"), 1, 2**32 - 1)
            if model is not None:
                marker["model"] = model
            if level is None and model is not None:
                level = native_monster_level(game_epoch, model)
            if level is not None:
                marker["level"] = level
            z = entry.get("z")
            if type(z) in (float, int) and abs(z) <= 1_000_000:
                marker["z"] = z
        elif drops:
            for field, low, high in (("model", 1, 2**32 - 1), ("plus", 0, 65535)):
                value = social_int(entry.get(field), low, high)
                if value is not None:
                    marker[field] = value
            for field in ("blue", "can_pick"):
                if type(entry.get(field)) is bool:
                    marker[field] = entry[field]
        markers.append(marker)
    # Keep the closest observations when the native list exceeds the wire limit.
    if len(markers) > 128 and all(type(n) in (int, float) and abs(n) <= 1_000_000 for n in (me.get("x"), me.get("y"))):
        markers.sort(key=lambda m: (m["x"] - me["x"])**2 + (m["y"] - me["y"])**2)
    return markers[:128]


def map_actor_layers(me, party, players):
    region = social_region(me.get("region"))
    if region is None:
        return {"party": None, "players": None}
    own_name = (social_label(me.get("name")) or "").casefold()
    party_names = set()
    party_rows = None
    if isinstance(party, dict):
        party_rows = {}
        for row in party.values():
            name = social_label(row.get("name")) if isinstance(row, dict) else None
            if name is None or name.casefold() == own_name:
                continue
            key = name.casefold()
            party_names.add(key)
            spawned = social_int(row.get("player_id"), 1, 2**32 - 1) is not None
            if spawned and (row.get("x"), row.get("y")) != (0, 0):
                party_rows[key] = dict(row, name=name)
    player_rows = None
    if isinstance(players, dict):
        player_rows = {}
        for player_id, row in players.items():
            if social_int(player_id, 1, 2**32 - 1) is None or not isinstance(row, dict):
                continue
            name = social_label(row.get("name"))
            if name is not None and name.casefold() != own_name and name.casefold() not in party_names:
                player_rows[name.casefold()] = dict(row, name=name)
    return {"party": map_markers(party_rows, me, fallback_region=region),
            "players": map_markers(player_rows, me, fallback_region=region)}


def nearby_npc_distances(npcs, me):
    region, x, y = (me.get(key) for key in ("region", "x", "y"))
    if (not isinstance(npcs, dict) or type(region) is not int or not -32768 <= region <= 65535
            or not all(type(n) in (int, float) and abs(n) <= 1_000_000 for n in (x, y))):
        return None
    region %= 65536
    candidates = []
    for npc_id, npc in npcs.items():
        if type(npc_id) is not int or not 0 < npc_id < 2**32 or not isinstance(npc, dict):
            continue
        npc_region, model, nx, ny = (npc.get(key) for key in ("region", "model", "x", "y"))
        if (type(npc_region) is not int or not -32768 <= npc_region <= 65535 or npc_region % 65536 != region
                or type(model) is not int or not 0 < model < 2**32
                or not all(type(n) in (int, float) and abs(n) <= 1_000_000 for n in (nx, ny))):
            continue
        distance = (nx - x)**2 + (ny - y)**2
        candidates.append((distance, npc_id, model))
    return sorted(candidates)


NPC_GOODS_UNAVAILABLE = object()


def cached_npc_goods():
    native = getattr(phBot, "get_npc_goods", None)
    if not callable(native):
        return None
    cache = {}

    def read(model):
        if model not in cache:
            try:
                cache[model] = native(model)
            except Exception:
                cache[model] = NPC_GOODS_UNAVAILABLE
        return cache[model]

    return read


def gold_merchant(npcs, me, goods=None):
    """Identify a nearby merchant for a balance estimate from successive reports."""
    if any(me.get(state) is True for state in ("trading", "exchanging")):
        return None
    goods = goods or cached_npc_goods()
    candidates = nearby_npc_distances(npcs, me)
    if goods is None or candidates is None:
        return None
    for distance, npc_id, model in candidates[:6]:
        if distance > 24**2:
            break
        pages = goods(model)
        if isinstance(pages, dict) and any(
            isinstance(item, dict) and type(item.get("model")) is int and item["model"] > 0
            for page in pages.values() if isinstance(page, dict)
            for item in page.values()
        ):
            tag = f"{game_session_id(game_epoch)}:{gold_location_epoch}:{me['region'] % 65536}:{npc_id}:{model}"
            return hashlib.sha256(tag.encode("ascii")).hexdigest()[:32]


def shop_items(pages):
    if not isinstance(pages, dict):
        return
    for page in sorted(index for index in pages if social_int(index, 0, 65535) is not None):
        slots = pages[page]
        if not isinstance(slots, dict):
            continue
        for slot in sorted(index for index in slots if social_int(index, 0, 65535) is not None):
            item = slots[slot]
            if isinstance(item, dict):
                model = social_int(item.get("model"), 1, 2**32 - 1)
                name = social_label(item.get("name"))
                if model is not None and name is not None:
                    yield {"page": page, "slot": slot, "model": model, "name": name}


def town_shops(npcs, me, goods):
    candidates = nearby_npc_distances(npcs, me)
    if goods is None or candidates is None:
        return None
    merchants = {}
    for _, npc_id, model in candidates:
        name = social_label(npcs[npc_id].get("name"))
        if name is not None:
            merchants.setdefault(model, name)
    limited = len(merchants) > 8
    shops, remaining = [], 96
    lookup_failed = False
    for model, name in list(merchants.items())[:8]:
        pages = goods(model)
        if pages is NPC_GOODS_UNAVAILABLE:
            lookup_failed = True
            continue
        stock = []
        for item in shop_items(pages):
            if remaining == 0:
                limited = True
                break
            stock.append(item)
            remaining -= 1
        if stock:
            shops.append({"model": model, "name": name, "items": stock})
    if not shops and lookup_failed:
        return None
    return {"shops": shops, "limited": limited or lookup_failed}


def fit_live_town_shops(core, frame, limit):
    if frame["rows"] is None:
        return frame
    shops = []
    bounded = {"rows": {"shops": shops, "limited": True}}
    for shop in frame["rows"]["shops"]:
        items = []
        shops.append(dict(shop, items=items))
        for item in shop["items"]:
            items.append(item)
            if len(payload_bytes(dict(core, town_shops=bounded))) > limit:
                items.pop()
                if not items:
                    shops.pop()
                return bounded
    return bounded


UNREAD_PETS = object()


def nearby_snapshot(me, party, players, monsters, npcs):
    layers = {
        "monsters": map_markers(monsters, me, monsters=True),
        "npcs": map_markers(npcs, me),
        "drops": map_markers(optional_read("get_drops"), me, drops=True),
        **map_actor_layers(me, party, players),
    }
    if isinstance(monsters, dict):
        layers["monster_models"] = True
    return layers


class BotActivity:
    """Prefer phBot's own status; qualify the most recent local action on coarse-status builds."""

    def __init__(self):
        self.actor = self.epoch = self.recent = self.locale = None
        self.groups = {}

    def learn(self, me, skills):
        self.bind(me)
        self.groups = {row["id"]: row["skill_groups"] for row in skills or () if row.get("skill_groups")}

    def bind(self, me):
        self.locale = me.get("locale")
        actor = social_int(me.get("player_id"), 1, 2**32 - 1)
        if (self.epoch, self.actor) != (game_epoch, actor):
            self.epoch, self.actor, self.recent, self.groups = game_epoch, actor, None, {}

    def cast(self, data):
        if (self.epoch != game_epoch or self.actor is None or len(data) < 15 or data[0] != 1
                or int.from_bytes(data[7:11], "little") != self.actor):
            return
        cast = read_combat_cast(COMBAT_CAST_START, data)
        if cast is None or cast.cancelled:
            return
        groups = self.groups.get(int.from_bytes(data[3:7], "little"), ())
        if "attack" in groups or any(hit.amount for hit in cast.hits or ()):
            self.observe("attack")
        elif "buff" in groups or "imbue" in groups:
            self.observe("buffs")

    def observe(self, action):
        if self.epoch == game_epoch and self.actor is not None:
            self.recent = time.monotonic(), action

    def read(self, me):
        self.bind(me)
        status = social_label(optional_read("get_status"), 96)
        if me.get("botting") is False:
            self.recent = None
        if status and status.casefold() != "botting":
            return status
        if ((me.get("botting") is True or (status or "").casefold() == "botting") and me.get("botting") is not False
                and self.recent is not None
                and time.monotonic() - self.recent[0] <= 2):
            return "botting (" + self.recent[1] + ")"
        return status


bot_activity = BotActivity()


def native_stat_measurements(me):
    values = {state: me[state] for state in ("botting", "tracing", "trading") if type(me.get(state)) is bool}
    if (status := bot_activity.read(me)) is not None:
        values["bot_activity"] = status
        if "botting" not in values:
            if re.fullmatch(r"botting(?:\s*\([^)]+\))?", status, re.I):
                values["botting"] = True
            elif status.casefold() == "stopped":
                values["botting"] = False
    exp_ratio = me.get("exp_ratio")
    if type(exp_ratio) in (int, float) and 0 <= exp_ratio <= 100:
        values["exp_ratio"] = exp_ratio
    gold_per_loop = social_int(me.get("gold_per_loop"), -(2**53 - 1), 2**53 - 1)
    if gold_per_loop is not None:
        values["gold_per_loop"] = gold_per_loop
    native_sp = {}
    for key, field in (("sp_minute", "per_minute"), ("sp_hour", "per_hour"), ("sp_gained", "gained")):
        value = me.get(key)
        if type(value) in (int, float) and abs(value) <= 2**53 - 1:
            native_sp[field] = value
    if native_sp:
        values["native_sp"] = native_sp
    return values


def party_member_names(party):
    return {name for row in party.values() if isinstance(row, dict)
            and (name := social_label(row.get("name"))) is not None} if isinstance(party, dict) else set()


def active_buff_names(skills):
    if not isinstance(skills, dict) or len(skills) > 80:
        return None
    names = set()
    for row in skills.values():
        if not isinstance(row, dict):
            return None
        name = social_label(row.get("name")) or social_label(row.get("servername"))
        if name is None:
            return None
        names.add(name)
    return sorted(names)


def nearby_monster_names(monsters):
    if not isinstance(monsters, dict):
        return None
    counts = {}
    for row in monsters.values():
        name = social_label(row.get("name")) if isinstance(row, dict) else None
        if name is not None:
            counts[name] = counts.get(name, 0) + 1
    if monsters and not counts:
        return None
    return sorted(counts, key=counts.get, reverse=True)[:4]


ORDINARY_RETURN_SCROLL = "ITEM_ETC_SCROLL_RETURN_01"


def carried_item_code(item):
    code = item.get("servername")
    if not valid_label(code, 128) and (model := social_int(item.get("model"), 1, 2**32 - 1)) is not None:
        code = item_model(model).get("code")
    return code if valid_label(code, 128) else None


def carried_supplies(slots, capacity, locale=None):
    durability = None
    if len(slots) > OFF_HAND_SLOT:
        durability = min(
            (value for item in slots[:OFF_HAND_SLOT + 1] if isinstance(item, dict)
             and type(value := item.get("durability")) in (int, float)
             and 0 <= value <= 2**53 - 1),
            default=None,
        )
    reports_extra_supplies = locale == VSRO
    supplies = {"free_slots": None, "durability": durability, "potions": None}
    if reports_extra_supplies:
        supplies["scrolls"] = None
    if social_int(capacity, BAG_START, 256) is None or len(slots) < capacity:
        return supplies
    occupied = [item for item in slots[BAG_START:capacity] if not empty_inventory_slot(item)]
    if any(not isinstance(item, dict) for item in occupied):
        return supplies
    supplies["free_slots"] = capacity - BAG_START - len(occupied)
    counts = {"hp": 0, "mp": 0}
    if reports_extra_supplies:
        counts.update(vigor=0, scrolls=0)
    for item in occupied:
        code = carried_item_code(item)
        if code is None:
            return supplies
        potion = re.match(r"^ITEM_(?:ETC_(HP|MP)_POTION|(?:MALL|EVENT)_(HP|MP)_SUPERSET)_", code)
        if potion is not None:
            key = (potion[1] or potion[2]).lower()
        elif reports_extra_supplies and code.startswith("ITEM_ETC_ALL_POTION_"):
            key = "vigor"
        elif reports_extra_supplies and code == ORDINARY_RETURN_SCROLL:
            key = "scrolls"
        else:
            continue
        units = social_int(item.get("quantity"), 1, 2**32 - 1)
        previous = counts[key]
        counts[key] = previous + units if previous is not None and units is not None else None
    if reports_extra_supplies:
        supplies["scrolls"] = counts.pop("scrolls")
    supplies["potions"] = {key: count for key, count in counts.items() if count is not None}
    return supplies


def collect(me, containers=None, nearby=None, *, training_area=None, native_pets=UNREAD_PETS,
            social=None, publisher_config=None):
    bag = get_inventory() or {}
    slots = bag.get("items") or []
    catalog = read_item_catalog(publisher_config, me.get("server"))
    weapon = slots[WEAPON_SLOT] if len(slots) > WEAPON_SLOT else None
    shield = slots[OFF_HAND_SLOT] if len(slots) > OFF_HAND_SLOT else None
    code = (weapon or {}).get("servername") or ""
    role = next(
        (
            role
            for family, role in WEAPONS.items()
            if code.startswith("ITEM_" + family + "_")
        ),
        None,
    )
    profile, area = current_training_area(me) if training_area is None else training_area
    area = area or {}
    camp = area.get("name")
    native_party = get_party()
    native_players, player_source = None, "nearby"
    if nearby is not None or social is not None:
        native_players, player_source = nearby_player_source(publisher_config, me)
    native_masteries = optional_read("get_mastery")
    party = party_member_names(native_party)
    if social is not None:
        party_session = None
        if publisher_config and party_observation.record is not None and native_pick_locale(me) == VSRO:
            party_session = event_scope(publisher_config, me["server"], me["name"], me.get("account_id")), game_epoch
        social.update(social_snapshot(me, native_party, native_players, player_source=player_source, party_session=party_session))
    data = {
        key: me.get(key)
        for key in (
            "name",
            "server",
            "guild",
            "level",
            "hp",
            "hp_max",
            "mp",
            "mp_max",
            "sp",
            "dead",
            "region",
            "x",
            "y",
            "z",
            "gold",
            "model",
            "job_level",
            "job_name",
            "job_type",
            "kill_count",
        )
    }
    data.update(native_stat_measurements(me))
    if (position := native_position()) is not None:
        data["region"], data["x"], data["y"], data["z"] = position
    if (locale := native_pick_locale(me)) is not None:
        data["game_locale"] = locale
    if locale == VSRO and (choices := trade_transport_choices(catalog)) is not None:
        data["trade_transport_choices"] = choices
    data["game_session"] = game_session_id(game_epoch)
    # Keep the native account ID in the authenticated envelope. It is never
    # part of a character view; the receiver uses it for account-scoped grants.
    if type(me.get("account_id")) is int and 0 < me["account_id"] < 2**63:
        data["game_account_id"] = me["account_id"]
    data.update(
        version=1,
        at=int(time.time()),
        xp=me.get("current_exp"),
        max_xp=me.get("max_exp"),
        job_xp=me.get("job_current_exp"),
        job_max_xp=me.get("job_max_exp"),
        profile=profile,
        camp=camp if valid_label(camp) else None,
        camp_region=area.get("region"),
        camp_x=area.get("x"),
        camp_y=area.get("y"),
        camp_z=area.get("z"),
        radius=area.get("radius"),
        pick_radius=area.get("pick_radius"),
        zone=get_zone_name(me["region"]),
        role=role,
        weapon=equipment(weapon),
        shield=equipment(shield),
        party_size=len(party | {me["name"]}),
        buffs=active_buff_names(optional_read("get_active_skills")),
    )
    if isinstance(native_masteries, dict):
        data["masteries"] = {
            v["name"]: v["level"]
            for v in native_masteries.values()
            if isinstance(v, dict) and valid_label(v.get("name"))
            and social_int(v.get("level"), 1, 255) is not None
        }
    monsters = get_monsters()
    npcs = optional_read("get_npcs") if nearby is not None else None
    npc_goods = cached_npc_goods() if isinstance(npcs, dict) else None
    if nearby is not None:
        observer = dict(me, region=position[0], x=position[1], y=position[2], z=position[3]) if position is not None else me
        nearby.update(nearby_snapshot(observer, native_party, native_players, monsters, npcs))
        merchant = gold_merchant(npcs, me, npc_goods)
        if merchant is not None:
            data["gold_merchant"] = merchant
    data["mobs"] = nearby_monster_names(monsters)
    if slots:
        capacity = bag.get("size", len(slots))
        listed_capacity = social_int(capacity, BAG_START, 256) or len(slots)
        data["inventory"] = carried_items(slots, listed_capacity, catalog)
        data.update(carried_supplies(slots, capacity, locale))
    storage = character_inventory.snapshot_personal_storage(me, optional_read("get_storage"), catalog)
    if storage is not None and (balance := storage["bank_gold"]) is not None:
        data["bank_gold"] = balance
    if containers is not None:
        pets = optional_read("get_pets") if native_pets is UNREAD_PETS else native_pets
        job_pouch = optional_read("get_job_pouch")
        containers.update(collect_containers(me, slots, storage, pets, job_pouch, catalog))
        goods = {source: count for source, count in (
            ("pouch_units", cargo_units(job_pouch)),
            ("transport_units", transport_goods_units(pets)),
        ) if count is not None}
        if goods:
            data["job_goods"] = goods
        quest_npcs = npcs if nearby is not None else optional_read("get_npcs")
        data["activity"] = {"quests": quest_observations(optional_read("get_quests"), quest_npcs, me["server"]),
                            "pets": pet_observations(pets)}
        shops = town_shops(npcs, me, npc_goods)
        if shops is not None:
            data["activity"]["town_shops"] = shops
        if publisher_config is not None:
            data["activity"]["mastery"] = mastery_observation(publisher_config, me, native_masteries, optional_read("get_skills"))
    return data


class NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


class PublisherNetworkUnavailable(OSError):
    pass


NetworkSource = namedtuple("NetworkSource", "interface address")
WINSOCK_UNICAST_IF = 31
NETWORK_PAUSED = "selected network unavailable"


def network_preferences_path():
    return CONFIG.with_name("SrosterNetwork.json")


def network_source(interface, address):
    if type(interface) is not int or not 1 <= interface <= 0xffffffff:
        raise ValueError("Invalid network interface")
    if not isinstance(address, str) or "%" in address:
        raise ValueError("Invalid network address")
    ip = ipaddress.ip_address(address)
    if ip.is_unspecified or ip.is_multicast or str(ip) == "255.255.255.255" or getattr(ip, "ipv4_mapped", None):
        raise ValueError("Expected a unicast address")
    return NetworkSource(interface, str(ip))


def read_network_source():
    try:
        value = json.loads(network_preferences_path().read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        return None
    if value is None:
        return None
    if not isinstance(value, dict) or value.keys() != {"interface", "address"}:
        raise ValueError("Invalid network preference")
    return network_source(value["interface"], value["address"])


def connect_from_source(source, target, timeout, _source_address=None):
    if sys.platform != "win32":
        raise PublisherNetworkUnavailable("Explicit adapter selection requires Windows")
    ip = ipaddress.ip_address(source.address)
    ipv6 = ip.version == 6
    family = socket.AF_INET6 if ipv6 else socket.AF_INET
    level = socket.IPPROTO_IPV6 if ipv6 else socket.IPPROTO_IP
    index = source.interface.to_bytes(4, sys.byteorder if ipv6 else "big")
    local = (source.address, 0, 0, source.interface if ip.is_link_local else 0) if ipv6 else (source.address, 0)
    try:
        addresses = socket.getaddrinfo(*target, family, socket.SOCK_STREAM, socket.IPPROTO_TCP)
    except OSError as exc:
        raise PublisherNetworkUnavailable("Receiver resolution failed on the selected network") from exc
    for _, kind, protocol, _, remote in addresses:
        try:
            sock = socket.socket(family, kind, protocol)
        except OSError as exc:
            raise PublisherNetworkUnavailable("Cannot open a socket for the selected network") from exc
        try:
            sock.settimeout(timeout)
            sock.setsockopt(level, WINSOCK_UNICAST_IF, index)
            sock.bind(local)
        except OSError as exc:
            sock.close()
            raise PublisherNetworkUnavailable("The selected adapter or address is unavailable") from exc
        try:
            sock.connect(remote)
            return sock
        except OSError:
            sock.close()
    raise PublisherNetworkUnavailable("The selected network cannot reach the receiver")


class SourceHTTPSConnection(HTTPSConnection):
    def __init__(self, source, *args, **kwargs):
        super().__init__(*args, **kwargs)
        # Keep the standard HTTP and TLS handshake after choosing a bound TCP socket.
        self._create_connection = partial(connect_from_source, source)


class SourceHTTPSHandler(request.HTTPSHandler):
    def __init__(self, source, context):
        super().__init__(context=context)
        self.source = source

    def https_open(self, req):
        return self.do_open(partial(SourceHTTPSConnection, self.source), req, context=self._context)


@lru_cache(maxsize=1)
def system_tls_context():
    return ssl.create_default_context()


def publisher_tls_context(ca_path):
    return ssl.create_default_context(cafile=str(ca_path)) if ca_path else system_tls_context()


def publisher_client(context):
    source = read_network_source()
    if source is None:
        return request.build_opener(NoRedirect(), request.HTTPSHandler(context=context))
    # An environment proxy could send the request through a different network.
    return request.build_opener(request.ProxyHandler({}), NoRedirect(), SourceHTTPSHandler(source, context))


def selected(config, me):
    # An omitted list enrolls every character on this installation. An empty
    # list pauses publishing, which also allows a staged rollout on a shared PC.
    if "characters" not in config:
        return True
    return matches(config["characters"], me)


def matches(characters, me):
    return isinstance(characters, list) and any(
        isinstance(entry, dict)
        and entry.get("server") == me.get("server")
        and entry.get("name") == me.get("name")
        for entry in characters
    )


def any_reporters_allowed(config, key):
    return bool(config) and all(
        field not in config or (isinstance(config[field], list) and config[field])
        for field in ("characters", key)
    )


def reports_character(config, me, key):
    return selected(config, me) and (key not in config or matches(config[key], me))


def payload_bytes(data):
    return json.dumps(data, allow_nan=False, ensure_ascii=False).encode("utf-8")


def without_inventory_source_fields(rows, *fields):
    trimmed = []
    for row in rows:
        source = row.get("roll_source") or {}
        if any(field in source for field in fields):
            row = dict(row, roll_source={key: value for key, value in source.items() if key not in fields})
        trimmed.append(row)
    return trimmed


def without_item_facts(rows, *fields):
    trimmed = []
    for row in rows:
        facts = row.get("facts") or {}
        if any(field in facts for field in fields):
            row = dict(row, facts={key: value for key, value in facts.items() if key not in fields})
        trimmed.append(row)
    return trimmed


def trim_inventory_details(container):
    if not container:
        return container
    rows = without_item_facts(container["items"], "requirements", "degree")
    return dict(container, items=without_inventory_source_fields(rows, "blue_attributes", "stat_values"))


PUBLISHER_SOCKET_KINDS = {
    "telemetry/live": "measurements", "telemetry/inventory": "inventory", "telemetry/console": "console",
    "telemetry/combat": "combat",
}
# These event routes use the negotiated generic envelope on compatible receivers.
PUBLISHER_SOCKET_EVENTS = {"events", "chat/messages", "telemetry/consignment", "telemetry/stall"}


class PublisherSocket:
    def __init__(self):
        self.lock = threading.Lock()
        self.connection = None
        self.scope = None
        self.retry_at = 0
        self.reported = False
        self.accepted = False
        self.snapshots = False

    def close(self):
        if self.connection is not None:
            self.connection.shutdown()
            self.connection = None
        self.snapshots = False

    def upload(self, config, url, token, route, body):
        kind = PUBLISHER_SOCKET_KINDS.get(route)
        if websocket is None or (kind is None and route not in PUBLISHER_SOCKET_EVENTS):
            return None
        limit = ({"telemetry/inventory": 262144, "telemetry/combat": 65536}.get(route, 32 * 1024)
                 if kind is not None else 262144)
        if len(body) > limit:
            return None
        if not self.lock.acquire(timeout=0.25):
            return None
        try:
            ca_file = config.get("ca_file")
            ca_path = CONFIG.parent / ca_file if ca_file else None
            source = read_network_source()
            endpoint = url._replace(scheme="wss", path=url.path[:-len("report")] + "telemetry/socket").geturl()
            scope = endpoint, hashlib.sha256(token.encode()).digest(), source, ca_path, ca_path.stat().st_mtime_ns if ca_path else None
            if scope != self.scope:
                self.close()
                self.scope = scope
                self.retry_at = 0
            if self.connection is None and time.monotonic() < self.retry_at:
                return None
            try:
                if self.connection is None:
                    self.connection = self.connect(endpoint, url, token, ca_path, source)
                    self.snapshots = (self.connection.getheaders() or {}).get("x-sroster-socket-snapshots") == "1"
                if kind is None:
                    if not self.snapshots:
                        return None
                    prefix = b'{"kind":"snapshot","route":' + payload_bytes(route)
                else:
                    prefix = b'{"kind":' + payload_bytes(kind)
                envelope = prefix + b',"payload":' + body + b'}'
                self.connection.send(envelope)
                raw = self.connection.recv()
                response = json.loads(raw) if isinstance(raw, str) and len(raw) <= 2048 else None
                status = response.get("status") if isinstance(response, dict) else None
                if type(status) is not int or not (status == 204 or 400 <= status <= 599):
                    raise ValueError("Invalid publisher acknowledgement")
                if status in (401, 403):
                    self.close()
                    self.retry_at = time.monotonic() + 15
                if status == 204:
                    self.accepted = True
                return response
            except (websocket.WebSocketException, OSError, ValueError):
                # The existing endpoint accepts an identical retry after a lost reply.
                self.close()
                self.retry_at = time.monotonic() + 15
                return None
        finally:
            self.lock.release()

    @staticmethod
    def connect(endpoint, url, token, ca_path, source):
        context = ssl.create_default_context(cafile=str(ca_path) if ca_path else None)
        options = {"sslopt": {"context": context}}
        stream = None
        if source is not None:
            tcp = connect_from_source(source, (url.hostname, url.port or 443), 2)
            try:
                stream = context.wrap_socket(tcp, server_hostname=url.hostname)
            except BaseException:
                tcp.close()
                raise
            options["socket"] = stream
        try:
            connection = websocket.create_connection(endpoint, timeout=2, redirect_limit=0, suppress_origin=True,
                                                     header={"Authorization": "Bearer " + token}, **options)
            if connection.getstatus() != 101:
                connection.shutdown()
                raise ValueError("Publisher WebSocket upgrade was not accepted")
            return connection
        except BaseException:
            if stream is not None:
                stream.close()
            raise


publisher_socket = PublisherSocket()


class ReportCapabilities(SimpleNamespace):
    @classmethod
    def from_response(cls, response):
        return cls.from_headers(response.getheader)

    @classmethod
    def from_headers(cls, get_header):
        # phBot's embedded loader rejects the generated constructor of a
        # namedtuple with this many fields.
        return cls(
            console=get_header("X-Sroster-Native-Console") == "1",
            stall_sales=get_header("X-Sroster-Live-Stall-Sales") == "1",
            cargo=get_header("X-Sroster-Live-Cargo") == "1",
            inventory_renewal=get_header("X-Sroster-Inventory-Renewal") == "1",
            guild=get_header("X-Sroster-Live-Guild") == "1",
            academy=get_header("X-Sroster-Live-Academy") == "1",
            quests=get_header("X-Sroster-Live-Quests") == "1",
            players=get_header("X-Sroster-Live-Players") == "1",
            party_regions=get_header("X-Sroster-Party-Regions") == "1",
            level_ups=get_header("X-Sroster-Live-Level-Ups") == "1",
            alchemy_attempts=get_header("X-Sroster-Live-Alchemy-Attempts") == "1",
            combat=get_header("X-Sroster-Live-Combat") == "1",
            combat_archive=get_header("X-Sroster-Live-Combat-Archive") == "1",
            combat_hit_metrics=get_header("X-Sroster-Live-Combat-Hit-Metrics") == "1",
            combat_target=get_header("X-Sroster-Live-Combat-Target") == "1",
            direct_dps=get_header("X-Sroster-Live-Direct-DPS") == "1",
            town_shops=get_header("X-Sroster-Live-Town-Shops") == "1",
            console_navigation=get_header("X-Sroster-Console-Navigation") == "1",
            storage=get_header("X-Sroster-Live-Storage") == "1",
            storage_same_second=get_header("X-Sroster-Live-Storage-Same-Second") == "1",
            avatar=get_header("X-Sroster-Live-Avatar") == "1",
            condition_functions=get_header("X-Sroster-Condition-Functions") == "1",
            condition_job_suit=get_header("X-Sroster-Condition-Job-Suit") == "1",
            training_script_assignments=get_header("X-Sroster-Training-Script-Assignments") == "1",
            quest_objectives=get_header("X-Sroster-Quest-Objectives") == "1",
            console_script_teleport=get_header("X-Sroster-Console-Script-Teleport") == "1",
        )


def post(config, data, route="report", expected_credential=None, *, query=""):
    endpoint = config["endpoint"]
    url = parse.urlsplit(endpoint)
    if (url.scheme != "https" or not url.hostname or url.username is not None
            or url.password is not None or url.query or url.fragment):
        raise ValueError("Expected an HTTPS report endpoint")
    if route != "report":
        if not url.path.endswith("/v1/report"):
            raise ValueError("Expected a versioned publisher endpoint")
        endpoint = endpoint[:-len("report")] + route
        if query:
            endpoint += "?" + query
    token = (CONFIG.parent / config["token_file"]).read_text(encoding="ascii").strip()
    if not re.fullmatch(r"sroster_[A-Za-z0-9_-]{43}", token):
        raise ValueError("Invalid installation credential")
    if expected_credential is not None and hashlib.sha256(token.encode()).digest() != expected_credential:
        raise ValueError("Installation changed")
    body = payload_bytes(data)
    if route == "training" and len(body) > 256 * 1024 and "standalone_builder" in data:
        body = payload_bytes({key: value for key, value in data.items() if key != "standalone_builder"})
    if route == "training" and len(body) > 256 * 1024 and "standalone" in data:
        body = payload_bytes({key: value for key, value in data.items() if key not in ("standalone", "standalone_builder")})
    if route == "report" and len(body) > 65536 and "consignment_details" in data:
        # The same complete revision can travel on the standalone upload.
        data = {**data, "consignment_revision": 0}
        data.pop("consignment_details")
        data.pop("consignment", None)
        body = payload_bytes(data)
    if route == "telemetry/consignment" and len(body) > 262144 and "details" in data:
        details = without_item_facts(data["details"], "requirements", "base_stats")
        body = payload_bytes(dict(data, details=without_inventory_source_fields(details, "blue_attributes", "stat_values")))
        if len(body) > 262144:
            body = payload_bytes({key: value for key, value in data.items() if key != "details"})
    if route == "telemetry/live" and len(body) > 32 * 1024:
        optional_fields = ("town_shops", "nearby", "nearby_objects", "pets", "taxi", "guild", "academy", "quests", "players")
        core = {key: value for key, value in data.items() if key not in optional_fields}
        body = payload_bytes(core)
        if len(body) > 32 * 1024 and "trace_targets" in core.get("values", {}):
            # Keep core observations and withdraw an over-budget choice list as a whole.
            values = dict(core["values"], trace_targets=None)
            values.pop("trace_targets_source", None)
            core["values"] = values
            body = payload_bytes(core)
        for field in optional_fields:
            if field in data:
                value = data[field]
                candidate = payload_bytes({**core, field: value})
                if field == "town_shops" and len(candidate) > 32 * 1024:
                    value = fit_live_town_shops(core, value, 32 * 1024)
                    candidate = payload_bytes(dict(core, town_shops=value))
                if field == "quests" and len(candidate) > 32 * 1024 and value["rows"] is not None:
                    value = {"rows": [{key: entry for key, entry in row.items() if key != "objectives"}
                                      for row in value["rows"]]}
                    candidate = payload_bytes(dict(core, quests=value))
                if len(candidate) <= 32 * 1024:
                    core[field] = value
                    body = candidate
        if "map_observer" in core and not core.keys() & {"party", "nearby", "nearby_objects"}:
            del core["map_observer"]
            body = payload_bytes(core)
    if route == "report" and len(body) > 65536 and "stall_item_details" in data:
        if data.get("stall_stock_revision"):
            # Let the standalone update carry a complete revision with its item details.
            data = {**data, "stall_stock_revision": 0}
            data.pop("stall_item_details")
            data.pop("stall_stock", None)
            body = payload_bytes(data)
        else:
            data = {**data, "stall_item_details": without_inventory_source_fields(data["stall_item_details"], "blue_attributes", "stat_values")}
            body = payload_bytes(data)
            if len(body) > 65536:
                data.pop("stall_item_details")
                body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and isinstance(data.get("avatar"), dict):
        avatar = data["avatar"]
        trimmed = without_inventory_source_fields(avatar["items"], "blue_attributes")
        data = {**data, "avatar": dict(avatar, items=trimmed)}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and any(
        any(field in row.get("roll_source", {}) for field in ("blue_attributes", "stat_values"))
        for row in data.get("inventory", [])
    ):
        data = {**data, "inventory": without_inventory_source_fields(data["inventory"], "blue_attributes", "stat_values")}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and data.get("inventory"):
        for fields in (("requirements", "degree"), ("base_stats",), ("seal_grade",)):
            inventory = without_item_facts(data["inventory"], *fields)
            data = {**data, "inventory": inventory}
            body = payload_bytes(data)
            if len(body) <= 65536:
                break
    if route == "report" and len(body) > 65536 and any("roll_source" in row for row in data.get("inventory", [])):
        inventory = [{key: value for key, value in row.items() if key != "roll_source"} for row in data["inventory"]]
        data = {**data, "inventory": inventory}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and "activity" in data:
        # Keep the existing report limit and roster delivery even with a large quest dictionary.
        activity = {**data["activity"]}
        if isinstance(activity.get("mastery"), dict):
            activity["mastery"] = {**activity["mastery"], "catalog": None}
            data = {**data, "activity": activity}
            body = payload_bytes(data)
        if len(body) > 65536 and "town_shops" in activity:
            activity.pop("town_shops")
            data = {**data, "activity": activity}
            body = payload_bytes(data)
        if len(body) > 65536:
            data = {**data, "activity": {**activity, "quests": None}}
            body = payload_bytes(data)
        if len(body) > 65536:
            data = {key: value for key, value in data.items() if key != "activity"}
            body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and "native_log" in data:
        data = {key: value for key, value in data.items() if key not in ("activity", "native_log")}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and any("code" in row for row in data.get("inventory", [])):
        # Keep the carried slots when the optional catalog codes exceed the report budget.
        inventory = [{key: value for key, value in row.items() if key != "code"} for row in data["inventory"]]
        data = {**data, "inventory": inventory}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and "consignment" in data:
        # The standalone upload can carry the complete list without blocking roster delivery.
        data = {**data, "consignment_revision": 0}
        data.pop("consignment")
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and "storage_transfer_events" in data:
        # A partial batch cannot establish the whole personal bank movement.
        data["storage_transfer_events"].clear()
        data = {key: value for key, value in data.items() if key != "storage_transfer_events"}
        body = payload_bytes(data)
    if route == "report" and len(body) > 65536 and "gold_exchange_events" in data:
        # Trim the caller's sampled list so only receipts actually sent can be acknowledged.
        exchanges = data["gold_exchange_events"]
        while exchanges and len(body) > 65536:
            exchanges.pop()
            body = payload_bytes(data)
        if not exchanges:
            body = payload_bytes({key: value for key, value in data.items() if key != "gold_exchange_events"})
    if route == "social" and len(body) > 262144 and data["observations"].get("players") is not None:
        observations = data["observations"]
        players = observations["players"]
        reduced = {**players, "rows": [dict(row, gear=None) for row in players["rows"]]}
        body = payload_bytes(dict(data, observations=dict(observations, players=reduced)))
        if len(body) > 262144:
            body = payload_bytes(dict(data, observations=dict(observations, players=None)))
    # A compact renewal may refer only to the complete inventory frame accepted on the wire.
    complete_inventory = len(body) <= 262144 if route == "telemetry/inventory" else None
    if complete_inventory is False:
        frame = {key: value for key, value in data.items() if key not in ("containers", "job_goods")}
        for kind in ("carried", "equipment"):
            if kind in frame:
                frame[kind] = trim_inventory_details(frame[kind])
        body = payload_bytes(frame)
        cargo = {}
        goods = data.get("job_goods", {})
        for kind, container in data.get("containers", {}).items():
            candidate = {**cargo, kind: trim_inventory_details(container)}
            counts = {field: units for field, units in goods.items() if JOB_GOODS_CONTAINERS[field] in candidate}
            encoded = payload_bytes({**frame, "containers": candidate, "job_goods": counts})
            if len(encoded) <= 262144:
                cargo, body = candidate, encoded
        if not cargo and "carried" not in frame:
            return False  # A complete oversized source can still use the regular container report.
    if route == "containers" and len(body) > 1_048_576:
        trimmed = {kind: trim_inventory_details(value) for kind, value in data["containers"].items()}
        body = payload_bytes(dict(data, containers=trimmed))
    receipt = publisher_socket.upload(config, url, token, route, body)
    if receipt is not None:
        if receipt["status"] != 204:
            raise error.HTTPError(endpoint, receipt["status"], "Publisher rejected the frame", {}, None)
        return complete_inventory
    ca_file = config.get("ca_file")
    context = publisher_tls_context(CONFIG.parent / ca_file if ca_file else None)
    client = publisher_client(context)
    req_headers = {"Content-Type": "application/json", "Authorization": "Bearer " + token}
    wire_body = body
    if route == "3d/assets/results" and len(body) > 1024:
        wire_body = gzip.compress(body, compresslevel=1)
        req_headers["Content-Encoding"] = "gzip"
    req = request.Request(endpoint, wire_body, headers=req_headers, method="POST")
    timeout = {
        "telemetry/live": 2,
        "telemetry/console": 2,
        "social": 3,
        "3d/assets/result": 20,
        "3d/assets/results": 45,
    }.get(route, 8)
    with client.open(req, timeout=timeout) as response:
        if response.status == 204:
            if route == "report":
                return ReportCapabilities.from_response(response)
            return complete_inventory
        if response.status == 200 and route in ("commands/next", "routes/next", "chat/binding", "chat/send/next",
                                                "native-assets/next", "map/radar/next", "3d/live/next",
                                                "3d/assets/next", "3d/assets/results"):
            # A stall filter command can contain up to 40,000 exact unsigned item IDs.
            limit = {"commands/next": 512 * 1024, "native-assets/next": 24 * 1024,
                     "3d/assets/next": 64 * 1024, "3d/assets/results": 4096}.get(route, 4096)
            raw = response.read(limit + 1)
            if len(raw) <= limit:
                return json.loads(raw)
        raise ValueError("Unexpected publisher response")


def send(config, data, expected_credential=None):
    global outcome
    try:
        capabilities = post(config, data, expected_credential=expected_credential)
        outcome = "sent"
        return capabilities
    except error.HTTPError as exc:
        outcome = "HTTP " + str(exc.code)
        exc.close()
    except error.URLError as exc:
        outcome = NETWORK_PAUSED if isinstance(exc.reason, PublisherNetworkUnavailable) else "URLError"
    except Exception as exc:
        # URLs, settings, and exception messages can contain private values.
        outcome = type(exc).__name__


def event_scope(config, server, name, account):
    credential = (CONFIG.parent / config["token_file"]).read_bytes().strip()
    account = account if type(account) is int and 0 < account < 2**63 else None
    return (server, name, account, config["endpoint"], hashlib.sha256(credential).digest())


ChatReport = namedtuple("ChatReport", "config target session key_file")
ChatPairing = namedtuple("ChatPairing", "session key_id binding cipher authorize_dispatch")
CHAT_AUTHORIZATION_SECONDS = 5
CHAT_SEND_METHODS = {
    "all": "All", "private": "Private", "party": "Party", "guild": "Guild",
    "union": "Union", "stall": "Stall", "note": "Note", "global": "Global",
}
CHAT_TARGETED = {"private", "note"}


def chat_entry(config, target):
    if not selected(config, target):
        return None
    if "chat_characters" not in config:
        server, name = target.get("server"), target.get("name")
        if not all(part and valid_profile_name(part) for part in (server, name)):
            return None
        key = Path("SrosterChat") / server / (name + ".key")
        if (CONFIG.parent / key).is_file():
            return {"key_file": str(key), "send_channels": list(CHAT_SEND_METHODS)}
        return None
    entries = config["chat_characters"]
    if not isinstance(entries, list):
        return None
    candidates = [entry for entry in entries if matches([entry], target)]
    if len(candidates) == 1:
        return candidates[0]
    return None


def chat_key_file(config, target):
    path = (chat_entry(config, target) or {}).get("key_file")
    return CONFIG.parent / path if isinstance(path, str) and path else None


def configured_chat_sends(config, target):
    entry = chat_entry(config, target) or {}
    channels = entry.get("send_channels")
    if isinstance(channels, list):
        return [channel for channel in CHAT_SEND_METHODS if channel in channels]
    return []


def native_chat_sends(config, target):
    channels = configured_chat_sends(config, target)
    if not channels:
        return {}
    try:
        import phBotChat
    except ImportError:
        return {}
    methods = {channel: getattr(phBotChat, CHAT_SEND_METHODS[channel], None) for channel in channels}
    return {channel: send for channel, send in methods.items() if callable(send)}


def chat_b64(value):
    return base64.urlsafe_b64encode(value).rstrip(b"=").decode("ascii")


def read_chat_key(path):
    if not path.is_file():
        return None
    with path.open("rb") as stream:
        token = stream.read(80).strip()
        if stream.read(1):
            return None
    match = re.fullmatch(rb"sroster-chat-v1\.([A-Za-z0-9_-]{43})", token)
    if not match:
        return None
    encoded = match[1]
    raw = base64.urlsafe_b64decode(encoded + b"=")
    if len(raw) != 32 or chat_b64(raw).encode("ascii") != encoded:
        return None
    return raw


class WindowsChatCipher:
    """AES-256-GCM via Windows CNG, with the same wire format as Web Crypto."""

    def __init__(self, key):
        self.key = key
        self.api, self.auth_info = windows_chat_crypto()

    def encrypt(self, nonce, data, aad):
        return self.crypt(nonce, data, aad)

    def decrypt(self, nonce, data, aad):
        return self.crypt(nonce, data, aad, decrypt=True)

    def crypt(self, nonce, data, aad, decrypt=False):
        import ctypes

        if len(nonce) != 12 or (decrypt and len(data) < 16):
            raise ValueError("Invalid sealed chat.")
        data, tag = (data[:-16], data[-16:]) if decrypt else (data, bytes(16))
        tag_buffer = ctypes.create_string_buffer(tag, 16)
        info = self.auth_info()
        info.size = ctypes.sizeof(info)
        info.version = 1
        info.nonce, info.nonce_size = nonce, len(nonce)
        info.aad, info.aad_size = aad, len(aad)
        info.tag, info.tag_size = ctypes.cast(tag_buffer, ctypes.c_void_p), len(tag)
        output = ctypes.create_string_buffer(max(1, len(data)))
        written = ctypes.c_ulong()
        algorithm = ctypes.c_void_p()
        key = ctypes.c_void_p()
        api = self.api

        def check(status):
            if status:
                raise ValueError("Windows chat encryption failed.")

        check(api.BCryptOpenAlgorithmProvider(ctypes.byref(algorithm), "AES", None, 0))
        try:
            mode = ctypes.create_unicode_buffer("ChainingModeGCM")
            check(api.BCryptSetProperty(algorithm, "ChainingMode", ctypes.byref(mode), ctypes.sizeof(mode), 0))
            # Current Windows versions allocate and clear the key object for this handle.
            check(api.BCryptGenerateSymmetricKey(algorithm, ctypes.byref(key), None, 0, self.key, len(self.key), 0))
            try:
                operation = api.BCryptDecrypt if decrypt else api.BCryptEncrypt
                check(operation(key, data, len(data), ctypes.byref(info), None, 0,
                                output, len(output), ctypes.byref(written), 0))
                if written.value != len(data):
                    raise ValueError("Invalid sealed chat length.")
                return output.raw[:written.value] + (b"" if decrypt else tag_buffer.raw)
            finally:
                api.BCryptDestroyKey(key)
        finally:
            api.BCryptCloseAlgorithmProvider(algorithm, 0)


@lru_cache(maxsize=1)
def windows_chat_crypto():
    import ctypes

    pointer, handle, length = ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p), ctypes.c_ulong
    string = ctypes.c_wchar_p

    class AuthInfo(ctypes.Structure):
        # BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO uses the process's native pointer size.
        _fields_ = [
            ("size", length), ("version", length),
            ("nonce", ctypes.c_char_p), ("nonce_size", length),
            ("aad", ctypes.c_char_p), ("aad_size", length),
            ("tag", pointer), ("tag_size", length),
            ("mac_context", pointer), ("mac_context_size", length),
            ("aad_processed", length), ("data_processed", ctypes.c_ulonglong), ("flags", length),
        ]

    # Search System32 only, including when phBot's working directory changes.
    api = ctypes.WinDLL("bcrypt.dll", winmode=0x800)
    operation = [pointer, pointer, length, ctypes.POINTER(AuthInfo), pointer, length,
                 pointer, length, ctypes.POINTER(length), length]
    signatures = {
        "BCryptOpenAlgorithmProvider": [handle, string, string, length],
        "BCryptSetProperty": [pointer, string, pointer, length, length],
        "BCryptGenerateSymmetricKey": [pointer, handle, pointer, length, pointer, length, length],
        "BCryptEncrypt": operation,
        "BCryptDecrypt": operation,
        "BCryptDestroyKey": [pointer],
        "BCryptCloseAlgorithmProvider": [pointer, length],
    }
    for name, arguments in signatures.items():
        function = getattr(api, name)
        function.argtypes = arguments
        function.restype = ctypes.c_long
    return api, AuthInfo


def chat_cipher(key):
    if len(key) != 32:
        raise ValueError("Invalid chat key.")
    if sys.platform == "win32":
        try:
            return WindowsChatCipher(key)
        except (ImportError, OSError):
            pass
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
    return AESGCM(key)


def chat_session():
    frame = active_game_frame
    if not game_loading and frame is not None:
        return frame[0], game_epoch
    return None


def game_session_id(epoch):
    return uuid.uuid5(PUBLISHER_SESSION, str(epoch)).hex


def read_sealed_chat(value, minimum, maximum):
    if not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9_-]+", value):
        raise ValueError("Invalid sealed chat.")
    if len(value) > (maximum * 4 + 2) // 3:
        raise ValueError("Invalid sealed chat.")
    raw = base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))
    if not minimum <= len(raw) <= maximum or chat_b64(raw) != value:
        raise ValueError("Invalid sealed chat.")
    return raw


def open_chat_send(pairing, message):
    nonce = read_sealed_chat(message["nonce"], 12, 12)
    ciphertext = read_sealed_chat(message["ciphertext"], 17, 1024)
    aad = f"sroster-chat-v1\nsend\n{pairing.binding}\n{message['id']}\n{message['session']}".encode()
    content = json.loads(pairing.cipher.decrypt(nonce, ciphertext, aad).decode("utf-8"))
    if not isinstance(content, dict) or set(content) != {"channel", "target", "text"}:
        raise ValueError("Invalid chat send.")
    channel, target, text = content["channel"], content["target"], content["text"]
    if not isinstance(channel, str) or channel not in CHAT_SEND_METHODS:
        raise ValueError("Invalid chat channel.")
    if channel in CHAT_TARGETED:
        if not valid_label(target, 64) or target != target.strip():
            raise ValueError("Invalid chat target.")
    elif target is not None:
        raise ValueError("Invalid chat target.")
    if (not isinstance(text, str) or not text.strip() or len(text.encode("utf-8")) > 512
            or any(ord(ch) < 32 or 127 <= ord(ch) <= 159 for ch in text)):
        raise ValueError("Invalid chat text.")
    return channel, target, text


def acknowledge_chat_send(report, message, success):
    data = {key: report.target[key] for key in ("server", "name")}
    data.update(binding=message["binding"], session=message["session"], success=success)
    for _ in range(2):
        try:
            post(report.config, data, "chat/send/" + message["id"] + "/ack",
                 expected_credential=report.session[0][-1])
            return
        except (OSError, ValueError):
            continue


class ChatCapture:
    def __init__(self):
        self.lock = threading.Lock()
        self.report = None
        self.probed = None
        self.pairing = None
        self.packets = deque(maxlen=128)
        self.pending_send = queue.Queue(maxsize=1)
        self.worker = None
        self.next_tick = 0

    def clear_pairing(self):
        self.probed = None
        self.pairing = None
        self.packets.clear()
        try:
            self.pending_send.get_nowait()
        except queue.Empty:
            pass

    def reset(self):
        with self.lock:
            self.report = None
            self.clear_pairing()

    def accept_report(self, config, target, session):
        key_file = chat_key_file(config, target)
        with self.lock:
            if chat_session() != session:
                return
            if key_file is None:
                self.report = None
                self.clear_pairing()
                return
            prior = self.report
            if prior is None or (prior.config, prior.session, prior.key_file) != (config, session, key_file):
                self.clear_pairing()
            self.report = ChatReport(config, target, session, key_file)

    def tick(self, config, now):
        with self.lock:
            report = self.report
            if report is None:
                return
            if (report.config != config or report.session != chat_session()
                    or abs(time.time() - report.target["at"]) > 70):
                self.report = None
                self.clear_pairing()
                return
            send_enabled = (self.pairing is not None and self.pairing.authorize_dispatch
                            and bool(configured_chat_sends(report.config, report.target)))
            if (now < self.next_tick or (self.worker and self.worker.is_alive())
                    or (self.probed is report and not self.packets
                        and (self.pairing is None or not send_enabled))):
                return
            self.next_tick = now + 2
            self.worker = threading.Thread(target=self.transfer, args=(report,), daemon=True)
        self.worker.start()

    def use_key(self, report, raw):
        key_id = hashlib.sha256(raw).hexdigest()
        with self.lock:
            if self.report is not report or chat_session() != report.session:
                return
            active = self.pairing
            if self.probed is report and active is not None and active.key_id == key_id:
                return active
            if active is not None and active.key_id != key_id:
                self.clear_pairing()
                active = None
        try:
            cipher = active.cipher if active is not None else chat_cipher(raw)
        except (ImportError, OSError, ValueError, RuntimeError):
            self.invalidate(report)
            return
        probe = post(report.config, {"target": report.target, "key_id": key_id},
                     "chat/binding", expected_credential=report.session[0][-1])
        binding = probe.get("binding") if isinstance(probe, dict) else None
        authorize_dispatch = isinstance(probe, dict) and probe.get("authorize_dispatch") is True
        if (not isinstance(binding, str)
                or not re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}", binding)):
            binding = None
        with self.lock:
            if self.report is not report or chat_session() != report.session:
                return
            if binding is None:
                self.clear_pairing()
            elif (self.pairing is None or self.pairing[:3] != (report.session, key_id, binding)
                  or self.pairing.authorize_dispatch != authorize_dispatch):
                self.clear_pairing()
                self.pairing = ChatPairing(report.session, key_id, binding, cipher, authorize_dispatch)
            self.probed = report
            return self.pairing

    def transfer(self, report):
        try:
            raw = read_chat_key(report.key_file) if read_config() == report.config else None
        except (OSError, ValueError, TypeError):
            raw = None
        if raw is None:
            self.invalidate(report)
            return
        try:
            pairing = self.use_key(report, raw)
            if pairing is None:
                return
            if (pairing.authorize_dispatch and configured_chat_sends(report.config, report.target)
                    and self.pending_send.empty()):
                self.poll_send(report, pairing)
            cutoff = int(time.time()) - 590
            with self.lock:
                if self.report is not report or self.pairing is not pairing or chat_session() != report.session:
                    return
                self.packets = deque((packet for packet in self.packets if packet["at"] > cutoff), maxlen=128)
                batch = list(self.packets)[:12]
            if not batch:
                return
            post(report.config, {"target": report.target, "binding": pairing.binding, "messages": batch},
                 "chat/messages", expected_credential=report.session[0][-1])
            sent = {packet["id"] for packet in batch}
            with self.lock:
                if self.pairing is pairing:
                    self.packets = deque((packet for packet in self.packets if packet["id"] not in sent), maxlen=128)
        except error.HTTPError as exc:
            status = exc.code
            exc.close()
            if status in (401, 403):
                self.invalidate(report)
            elif status == 409:
                with self.lock:
                    if self.report is report:
                        self.probed = None
        except (OSError, ValueError, TypeError, RuntimeError):
            # Temporary transport failures keep the sealed packets. The next
            # current binding check handles local opt-out, key changes and expiry.
            return

    def invalidate(self, report):
        with self.lock:
            if self.report is report:
                self.clear_pairing()
                self.probed = report

    def advertise_send(self, config, me, payload):
        with self.lock:
            pairing = self.pairing
            if (pairing is None or not pairing.authorize_dispatch or pairing.session != chat_session()
                    or self.report is None or self.report.config != config):
                return
        channels = native_chat_sends(config, me)
        if channels:
            payload.update(chat_send_binding=pairing.binding, chat_send_channels=list(channels),
                           chat_send_authorization=True)

    def poll_send(self, report, pairing):
        session = game_session_id(report.session[1])
        response = post(report.config, {"target": report.target, "binding": pairing.binding, "session": session,
                                        "authorize_dispatch": True},
                        "chat/send/next", expected_credential=report.session[0][-1])
        message = response.get("message") if isinstance(response, dict) else None
        if (not isinstance(message, dict) or message.get("authorize_dispatch") is not True
                or message.get("binding") != pairing.binding or message.get("session") != session):
            return
        id = message.get("id")
        expires = message.get("expires")
        if (not isinstance(id, str) or not re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}", id)
                or type(expires) is not int or time.time() >= expires):
            return
        with self.lock:
            if self.pairing is not pairing or chat_session() != report.session or not self.pending_send.empty():
                return
        dispatch_until = time.monotonic() + CHAT_AUTHORIZATION_SECONDS
        body = {key: report.target[key] for key in ("server", "name")}
        body.update(binding=pairing.binding, session=session)
        try:
            post(report.config, body, "chat/send/" + id + "/authorize", expected_credential=report.session[0][-1])
        except error.HTTPError as exc:
            exc.close()
            return
        except (OSError, ValueError):
            return
        with self.lock:
            if (self.pairing is pairing and chat_session() == report.session and self.pending_send.empty()
                    and time.monotonic() < dispatch_until and time.time() < expires):
                self.pending_send.put_nowait((report, pairing, message, dispatch_until))

    def dispatch_send(self):
        try:
            report, pairing, message, dispatch_until = self.pending_send.get_nowait()
        except queue.Empty:
            return
        with self.lock:
            if (self.pairing is not pairing or chat_session() != report.session
                    or time.time() >= message["expires"] or time.monotonic() >= dispatch_until):
                return
        try:
            me = get_character_data() or {}
            config = read_config()
            if config != report.config or event_scope(config, me["server"], me["name"], me.get("account_id")) != report.session[0]:
                return
            raw = read_chat_key(report.key_file)
            if raw is None or hashlib.sha256(raw).hexdigest() != pairing.key_id:
                return
            channel, target, text = open_chat_send(pairing, message)
            sender = native_chat_sends(config, me).get(channel)
            with self.lock:
                if (self.pairing is not pairing or chat_session() != report.session
                        or time.time() >= message["expires"] or time.monotonic() >= dispatch_until):
                    return
            # The native message API runs once on phBot's event thread.
            success = sender is not None and (sender(text) if target is None else sender(target, text)) is True
        except Exception:
            success = False
        threading.Thread(target=acknowledge_chat_send, args=(report, message, success), daemon=True).start()

    def capture(self, kind, sender, message):
        with self.lock:
            pairing = self.pairing
            if pairing is None or pairing.session != chat_session():
                return
        me = get_character_data() or {}
        server, name, expected_account = pairing.session[0][:3]
        account = me.get("account_id")
        account = account if type(account) is int and 0 < account < 2**63 else None
        if (me.get("server"), me.get("name"), account) != (server, name, expected_account):
            return
        if type(kind) is not int or not 0 <= kind <= 65535:
            return
        if sender in ("", None):
            sender = None
        elif not valid_label(sender):
            return
        if not isinstance(message, str) or not message.strip() or len(message) > 3056:
            return
        payload = json.dumps({"type": kind, "sender": sender, "text": message},
                             separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        if len(payload) > 3056:
            return
        packet_id = str(uuid.uuid4())
        at = int(time.time())
        nonce = os.urandom(12)
        aad = f"sroster-chat-v1\nreceived\n{pairing.binding}\n{packet_id}\n{at}".encode("utf-8")
        sealed = pairing.cipher.encrypt(nonce, payload, aad)
        packet = {"id": packet_id, "at": at, "nonce": chat_b64(nonce), "ciphertext": chat_b64(sealed)}
        with self.lock:
            if self.pairing is pairing and chat_session() == pairing.session:
                self.packets.append(packet)


chat_capture = ChatCapture()


def handle_chat(t, player, msg):
    try:
        chat_capture.capture(t, player, msg)
    except Exception:
        # Callback failures never include the native message or the key in logs.
        pass
    if type(t) is int and t in MESSAGE_ARRIVAL_TYPES and isinstance(msg, str) and msg.strip():
        record_message_arrival(t, player)


class GoldStorageMoves:
    # A vSRO success reply carries the operation and an unsigned gold amount.
    kinds = {0x0B: "storage_withdrawal", 0x0C: "storage_deposit",
             0x20: "guild_storage_deposit", 0x21: "guild_storage_withdrawal"}

    def __init__(self):
        self.lock = threading.Lock()
        self.previous = None
        self.observed = set()

    def capture(self, session, data, report_at=None):
        if not isinstance(data, (bytes, bytearray)) or len(data) < 2 or data[0] != 1:
            return
        kind = self.kinds.get(data[1])
        if kind is not None:
            with self.lock:
                prior = self.previous
                if prior is None or prior[0] != session:
                    return
                self.observed.add(kind)
            if len(data) == 10:
                amount = social_int(int.from_bytes(data[2:], "little"), 1, 2**53 - 1)
                if amount is not None:
                    receipt = connection_event("storage_transfer")
                    anchor = prior[2] if report_at is None else max(prior[2], report_at)
                    receipt.update(session=game_session_id(session[1]), movement=kind, amount=amount, from_at=anchor)
                    buffer_event(session[0], receipt)

    def sample(self, session, report, locale, guild):
        identity = report.get("guild")
        gold = social_int(guild.get("gold"), 0, 2**53 - 1) if identity and guild and guild.get("observed") is True else None
        at = report["at"]
        frame = (session, identity, at, gold) if locale == VSRO and session[0][2] is not None else None
        with self.lock:
            prior, observed = self.previous, self.observed
            self.previous = frame
            self.observed = set()
        if frame is None or prior is None or prior[:2] != (session, identity) or not 0 < at - prior[2] <= 90 or not observed:
            return None
        evidence = {"from_at": prior[2], "kinds": sorted(observed)}
        if identity and gold is not None and prior[3] is not None and observed.intersection(
                ("guild_storage_deposit", "guild_storage_withdrawal")):
            evidence["guild_change"] = gold - prior[3]
        return evidence


gold_storage_moves = GoldStorageMoves()


STALL_OPCODES = {0xB0B1, 0xB0B2, 0xB0B3, 0xB0BA, 0x30B7, 0x30B9}
STALL_VISITOR_OPCODES = {0xB0B1, 0xB0B3, 0xB0B4, 0xB0B5, 0xB0BA, 0x30B7, 0x30B9}
STALL_SLOTS = 10
CONSIGNMENT_BUY_RESULT = 0xB50A
VSRO_RENT_PAYLOAD_BYTES = {0: 0, 1: 10, 2: 8, 3: 16}


def read_vsro_listing_item(data, offset):
    result = read_vsro_item_record(data, offset)
    if result is not None:
        end, item = result
        return end, {key: item[key] for key in ("model", "name", "tid1", "tid2")}


def read_vsro_item_record(data, offset, *, character_data=False, equipment_options=False):
    if offset + 8 > len(data):
        return None
    rent = int.from_bytes(data[offset:offset + 4], "little")
    if rent:
        rent_bytes = VSRO_RENT_PAYLOAD_BYTES.get(rent) if character_data else None
        if rent_bytes is None:
            return None
        offset += rent_bytes
        if offset + 8 > len(data):
            return None
    model = int.from_bytes(data[offset + 4:offset + 8], "little")
    native = optional_read("get_item", model) if model else None
    if not isinstance(native, dict):
        return None
    offset += 8
    kind = social_int(native.get("tid1"), 1, 5 if character_data else 3)
    family = social_int(native.get("tid2"), 1, 255)
    variant = social_int(native.get("tid3"), 0, 255)
    item = {"model": model, "name": social_label(native.get("name")), "tid1": kind, "tid2": family}
    if kind == 1 and (avatar_kind := native_avatar_kind(family, variant)) is not None:
        item["avatar_kind"] = avatar_kind
    if kind == 1 or (character_data and kind in (4, 5)):
        # Plus, variance and the family-specific data word, then the option arrays.
        if offset + 13 > len(data):
            return None
        item["plus"] = data[offset]
        word = int.from_bytes(data[offset + 9:offset + 13], "little")
        if kind != 1 or family != SPIRIT_ITEM_FAMILY:
            item["durability"] = word
        elif character_data and word != 0xFFFFFFFF and word & 0x80000000:
            remaining = word & 0x7FFFFFFF
            item["expires_at"] = int(time.time()) + remaining if remaining else 0
        if (character_data or equipment_options) and kind == 1:
            item["variance"] = int.from_bytes(data[offset + 1:offset + 9], "little")
            item["code"] = social_label(native.get("servername"), 128)
        offset += 13
        for tag, width in ((None, 8), (1, 9), (2, 9)):
            if tag is not None:
                if offset >= len(data) or data[offset] != tag:
                    return None
                offset += 1
            if offset >= len(data):
                return None
            count = data[offset]
            end = offset + 1 + count * width
            if (character_data or equipment_options) and kind == 1 and tag is None:
                item["blue_options"] = count
                if 0 < count <= MAX_ITEM_ATTRIBUTES and end <= len(data):
                    item["blue_records"] = list(struct.iter_unpack("<II", data[offset + 1:end]))
            if (character_data or equipment_options) and kind == 1 and tag == 2 and end <= len(data):
                # The low byte of each type-2 entry's value contributes to effective enhancement.
                enhanced = item["plus"] + sum(data[index] for index in range(offset + 6, end, width))
                if enhanced <= 255:
                    item["effective_plus"] = enhanced
            offset = end
    elif kind == 3:
        if family is None:
            return None
        # Trading specialties carry either a 32-bit box quantity or an
        # attributed 16-bit stack. Other stackable records start with u16.
        if character_data and family == 8 and variant is None:
            return None
        offset += 4 if character_data and family == 8 and variant == 3 else 2
        if family in (11, 14):
            if variant is None:
                return None
            if family == 11 and variant in (1, 2):
                offset += 1
            elif family == 14 and variant == 2:
                if offset >= len(data):
                    return None
                offset += 1 + data[offset] * 8
        if character_data and family == 8:
            offset = skip_vsro_string(data, offset)
    elif character_data and kind == 2 and family in (1, 2, 3):
        offset = skip_vsro_cos(data, offset, family, variant)
    else:
        return None
    if offset is None or offset > len(data):
        return None
    return offset, item


def skip_vsro_string(data, offset):
    if offset + 2 <= len(data):
        length = int.from_bytes(data[offset:offset + 2], "little")
        if offset + 2 + length <= len(data):
            return offset + 2 + length


GUILD_BLOCK_BEGIN, GUILD_BLOCK_PART, GUILD_BLOCK_END = 0x34B3, 0x3101, 0x34B4
GUILD_CREATED, GUILD_UPDATED = 0xB0F0, 0x38F5
GUILD_RANK_OPCODES = (GUILD_BLOCK_BEGIN, GUILD_BLOCK_PART, GUILD_BLOCK_END, GUILD_CREATED, GUILD_UPDATED)
GUILD_BLOCK_LIMIT = 64 * 1024
GUILD_MEMBER_LIMIT = 255  # The native block and batch update use a one-byte row count.


def guild_wire_name(data, offset, encoding):
    end = skip_vsro_string(data, offset)
    name = social_label(data[offset + 2:end].decode(encoding)) if end is not None else None
    if name is None:
        raise ValueError("Invalid native guild name.")
    return end, name


def guild_rank_record(data, offset, encoding):
    member_id, = struct.unpack_from("<I", data, offset)
    offset, name = guild_wire_name(data, offset + 4, encoding)
    # Class and level, then five u32 counters/flags, grant name and six trailing bytes.
    member_class, = struct.unpack_from("<B", data, offset)
    end = skip_vsro_string(data, offset + 22)
    if not member_id or end is None or end + 6 > len(data):
        raise ValueError("Invalid native guild member.")
    return end + 6, member_id, (name, member_class)


def guild_rank_block(data, encoding):
    guild_id, = struct.unpack_from("<I", data)
    offset, guild = guild_wire_name(data, 4, encoding)
    title_end = skip_vsro_string(data, offset + 5)  # Level and guild points.
    body_end = skip_vsro_string(data, title_end) if title_end is not None else None
    if not guild_id or body_end is None:
        raise ValueError("Invalid native guild header.")
    count, = struct.unpack_from("<B", data, body_end + 5)  # Crest revision and soldier flags.
    offset = body_end + 6
    members = {}
    for _ in range(count):
        offset, member_id, member = guild_rank_record(data, offset, encoding)
        if member_id in members:
            raise ValueError("Duplicate native guild member.")
        members[member_id] = member
    votes, = struct.unpack_from("<B", data, offset)
    if len(data) != offset + 1 + 9 * votes:
        raise ValueError("Invalid native guild block length.")
    return guild, members


def update_guild_ranks(data, members, encoding):
    kind, = struct.unpack_from("<B", data)
    if kind == 2:
        end, member_id, member = guild_rank_record(data, 1, encoding)
        if end != len(data) or (len(members) >= GUILD_MEMBER_LIMIT and member_id not in members):
            raise ValueError("Invalid guild member addition.")
        members[member_id] = member
    elif kind == 3:
        member_id, reason = struct.unpack("<IB", data[1:])
        if reason not in (1, 2):
            raise ValueError("Invalid guild departure.")
        members.pop(member_id, None)
    elif kind in (6, 0x16):
        if kind == 6:
            mask, = struct.unpack_from("<B", data, 5)
            count, offset = 1, 1
        else:
            count, mask = struct.unpack_from("<BB", data, 1)
            offset = 3
        if not mask & 0x24:  # Only class and name changes affect the rank observation.
            return
        if mask & 0x80:
            raise ValueError("Unknown guild member update field.")
        seen = set()
        for _ in range(count):
            member_id, = struct.unpack_from("<I", data, offset)
            if member_id in seen or member_id not in members:
                raise ValueError("Invalid guild member update identity.")
            seen.add(member_id)
            name, member_class = members[member_id]
            offset += 5 if kind == 6 else 4
            offset += bool(mask & 1) + bool(mask & 2)  # Level and offline state.
            if mask & 4:
                member_class, = struct.unpack_from("<B", data, offset)
                offset += 1
            offset += 4 * (bool(mask & 8) + bool(mask & 0x10))  # GP and authority.
            if mask & 0x20:
                offset, name = guild_wire_name(data, offset, encoding)
            offset += bool(mask & 0x40)  # Siege role.
            members[member_id] = name, member_class
        if offset != len(data):
            raise ValueError("Invalid guild member update length.")


class GuildRanks:
    def __init__(self):
        self.reset()

    def reset(self):
        self.block = None
        self.record = None

    def capture(self, opcode, data):
        if not isinstance(data, (bytes, bytearray)):
            return
        if opcode == GUILD_BLOCK_BEGIN:
            self.reset()
            self.block = bytearray() if not data else None
        elif opcode == GUILD_BLOCK_PART:
            if self.block is not None:
                if 0 < len(data) <= 0x1000 and len(self.block) + len(data) <= GUILD_BLOCK_LIMIT:
                    self.block.extend(data)
                else:
                    self.reset()
        elif opcode == GUILD_BLOCK_END:
            block, self.block = self.block, None
            if block is not None and not data:
                self.parse_block(block)
        elif opcode == GUILD_CREATED and data[:1] == b"\x01":
            self.reset()
            self.parse_block(data[1:])
        elif opcode == GUILD_UPDATED and data:
            if data[0] == 1 or (data[0] == 5 and (len(data) < 2 or data[1] & 2)):
                self.reset()  # Disbanded or the guild name changed.
            elif data[0] in (2, 3, 6, 0x16) and self.record is not None:
                guild, members = self.record
                updated = members.copy()
                try:
                    update_guild_ranks(data, updated, optional_read("get_encoding") or "ascii")
                except (ValueError, TypeError, LookupError, struct.error):
                    self.reset()
                else:
                    self.record = guild, updated

    def parse_block(self, block):
        if len(block) <= GUILD_BLOCK_LIMIT:
            try:
                self.record = guild_rank_block(block, optional_read("get_encoding") or "ascii")
            except (ValueError, TypeError, LookupError, struct.error):
                self.reset()

    def for_roster(self, me, native):
        record = self.record
        if record is None or not isinstance(native, dict):
            return None
        guild, members = record
        if me.get("guild") != guild or len(native) != len(members) or any(type(key) is not int for key in native):
            return None
        ranks = {}
        names = set()
        for member_id, (name, member_class) in members.items():
            row = native.get(member_id)
            if (not isinstance(row, dict) or row.get("name") != name
                    or name.casefold() in names):
                return None
            ranks[name] = member_class
            names.add(name.casefold())
        if me.get("name") in ranks and list(ranks.values()).count(0) == 1:
            return ranks


guild_ranks = GuildRanks()


ACADEMY_CAMP, ACADEMY_UPDATE, ACADEMY_FORMED = 0x3C81, 0x3C80, 0xB470
ACADEMY_NOTICE_LIMITS = (128, 2048)  # Title and body in native encoded bytes.


def academy_notice_at(data, offset):
    fields = []
    encoding = optional_read("get_encoding") or "ascii"
    try:
        for limit in ACADEMY_NOTICE_LIMITS:
            end = skip_vsro_string(data, offset)
            if end is None or end - offset - 2 > limit:
                return None
            fields.append(data[offset + 2:end].decode(encoding))
            offset = end
    except (LookupError, TypeError, UnicodeError):
        return None
    title, body = fields
    if all(char.isprintable() for char in title) and all(char.isprintable() or char in "\n\r\t" for char in body):
        return offset, {"title": title, "body": body}


def academy_camp_notice(data):
    # CampInfo has an ID, a 16-byte timestamp and a one-byte honor rank.
    camp = int.from_bytes(data[:4], "little")
    if not camp or len(data) <= 21 or (header := academy_notice_at(data, 21)) is None:
        return None
    offset, notice = header
    if offset >= len(data) or not 1 <= data[offset] <= 8:
        return None
    count = data[offset]
    offset += 1
    for _ in range(count):
        if int.from_bytes(data[offset:offset + 4], "little") != camp:
            return None
        # Three IDs precede the member name. The fixed fields after it occupy
        # 37 bytes (class, joined/current/max level, date, honor, state and position).
        name_end = skip_vsro_string(data, offset + 12)
        if name_end is None or (offset := skip_vsro_string(data, name_end + 37)) is None:
            return None
    if offset == len(data):
        return camp, notice


def native_academy_id(roster):
    return social_int(roster.get("id"), 1, 2**32 - 1) if isinstance(roster, dict) else None


class AcademyNotice:
    def __init__(self):
        self.reset()

    def reset(self):
        self.record = None

    def capture(self, opcode, data):
        if not isinstance(data, (bytes, bytearray)):
            return
        if opcode == ACADEMY_CAMP:
            self.record = academy_camp_notice(data)
        elif opcode == ACADEMY_FORMED and data[:1] == b"\x01":
            self.record = academy_camp_notice(data[1:])
        elif opcode == ACADEMY_UPDATE and data[:2] == b"\x0a\x01":
            self.record = academy_camp_notice(data[2:])
        elif opcode == ACADEMY_UPDATE and data == b"\x01":
            self.reset()
        elif opcode == ACADEMY_UPDATE and data[:1] == b"\x07":
            parsed = academy_notice_at(data, 1)
            camp = native_academy_id(optional_read("get_academy"))
            self.record = (camp, parsed[1]) if camp and parsed and parsed[0] == len(data) else None

    def for_member(self, me, roster, rows):
        if self.record is None or not isinstance(roster, dict):
            return None
        camp, notice = self.record
        if native_academy_id(roster) != camp:
            self.reset()
            return None
        if any(member["name"] == me.get("name") for member in rows or []):
            return notice


academy_notice = AcademyNotice()


def skip_vsro_cos(data, offset, family, variant):
    if family in (2, 3):
        return offset + 4  # Transformation model or magic cube count.
    if offset >= len(data) or data[offset] not in (1, 2, 3, 4):
        return None
    if data[offset] == 1:
        return offset + 1
    if variant not in (1, 2, 3) or (offset := skip_vsro_string(data, offset + 5)) is None:
        return None
    if variant == 2:
        offset += 4  # Active ability pet's remaining rental time.
    if offset >= len(data):
        return None
    count = data[offset]
    offset += 1
    for _ in range(count):
        if offset >= len(data) or data[offset] not in (0, 5, 6, 20):
            return None
        offset += 14 if data[offset] == 5 else 9
    return offset


CHARACTER_DATA_BEGIN, CHARACTER_DATA_PART, CHARACTER_DATA_END = 0x34A5, 0x3013, 0x34A6
AVATAR_SLOTS = 5
SPIRIT_ITEM_FAMILY = 14
AVATAR_ITEM_FAMILIES = (13, SPIRIT_ITEM_FAMILY)
AVATAR_WEARABLE_KINDS = {1: "hat", 2: "dress", 3: "attachment", 4: "flag"}
ROLL_ITEM_FAMILIES = frozenset((1, 2, 3, 4, 5, 6, 9, 10, 11, 12))
RolledItem = namedtuple("RolledItem", "model plus family variance code blue_options blue_records effective_plus expires_at", defaults=(None,))
AvatarItem = namedtuple("AvatarItem", "model name plus kind instance")
InventoryRolls = namedtuple("InventoryRolls", "player pet chests")
PetInventoryRolls = namedtuple("PetInventoryRolls", "uid model slots")
ChestInventoryRolls = namedtuple("ChestInventoryRolls", "target capacity slots empty opened")
ChestDataBlock = namedtuple("ChestDataBlock", "target data deadline")
PET_DATA, PET_UPDATE = 0x30C8, 0x30C9
PET_SLOT_MOVE, PET_DROP, PET_BUY, PET_SELL, PET_DELETE = 0x10, 0x12, 0x13, 0x14, 0x16
PET_TO_PLAYER, PLAYER_TO_PET = 0x1A, 0x1B
CHEST_DATA_OPCODES = {
    0x3047: ("storage", "begin"), 0x3049: ("storage", "part"), 0x3048: ("storage", "end"),
    0x3253: ("guild", "begin"), 0x3255: ("guild", "part"), 0x3254: ("guild", "end"),
}
CHEST_MOVES = {
    0x01: ("storage", "within"), 0x02: ("storage", "deposit"), 0x03: ("storage", "withdraw"),
    0x1D: ("guild", "within"), 0x1E: ("guild", "deposit"), 0x1F: ("guild", "withdraw"),
}
NPC_CLOSE_RESULT = 0xB04B
CHEST_FRAME_SECONDS = 15
BAG_TO_AVATAR, AVATAR_TO_BAG = 0x24, 0x23
AVATAR_OPTION_RESULT = 0x34AA
AVATAR_SPIRIT_PERIOD = 0x3078


def native_avatar_kind(family, variant):
    if family == 13:
        return AVATAR_WEARABLE_KINDS.get(variant)
    if family == SPIRIT_ITEM_FAMILY:
        return "spirit"


def equipment_observation(item):
    if item and item["tid1"] == 1 and "variance" in item:
        return RolledItem(item["model"], item["plus"], item["tid2"], item["variance"],
                          item.get("code"), item["blue_options"], tuple(item.get("blue_records", ())), item.get("effective_plus"),
                          item.get("expires_at"))


def rolled_item(item):
    if item and (item["tid2"] in ROLL_ITEM_FAMILIES or item["tid2"] in AVATAR_ITEM_FAMILIES):
        return equipment_observation(item)


def active_pickup_pet(pets, uid):
    pet = pets.get(uid) if isinstance(pets, dict) else None
    if isinstance(pet, dict) and pet.get("type") == "pick":
        return pet


def read_inventory_rolls(data, offset, minimum_size=0):
    if offset + 2 > len(data):
        return None
    size, count = data[offset:offset + 2]
    if size < minimum_size or count > size:
        return None
    offset += 2
    seen = set()
    rolls = {}
    for _ in range(count):
        if offset >= len(data) or data[offset] >= size or data[offset] in seen:
            return None
        slot = data[offset]
        seen.add(slot)
        row = read_vsro_item_record(data, offset + 1, character_data=True)
        if row is None:
            return None
        offset, item = row
        if (roll := rolled_item(item)) is not None:
            rolls[slot] = roll
    return offset, rolls


def vsro_character_inventory(data):
    # vSRO 1.188's fixed character header precedes the variable-length bag.
    parsed = read_inventory_rolls(data, 60, BAG_START)
    if parsed is None or not (model := int.from_bytes(data[4:8], "little")):
        return None
    offset, rolls = parsed
    if offset + 2 > len(data) or data[offset] != AVATAR_SLOTS or data[offset + 1] > AVATAR_SLOTS:
        return None
    count = data[offset + 1]
    offset += 2
    avatar = {}
    for _ in range(count):
        if offset >= len(data) or data[offset] >= AVATAR_SLOTS or data[offset] in avatar:
            return None
        slot = data[offset]
        row = read_vsro_item_record(data, offset + 1, character_data=True)
        if row is None:
            return None
        offset, item = row
        if item["tid1"] != 1 or item["tid2"] not in AVATAR_ITEM_FAMILIES or item["name"] is None:
            return None
        avatar[slot] = AvatarItem(item["model"], item["name"], item["plus"],
                                  item.get("avatar_kind"), equipment_observation(item))
    return (model, avatar, rolls) if offset < len(data) else None


def avatar_moves(data):
    if len(data) < 7 or data[4:6] != b"\0\0" or len(data) != 7 + data[6] * 5:
        return None
    operation = data[1]
    source, destination = data[2:4]
    if operation == BAG_TO_AVATAR:
        if data[6] == 0 and BAG_START <= source < 0xFE and destination < AVATAR_SLOTS:
            return [(source, destination)]
        return None
    if operation != AVATAR_TO_BAG:
        return None
    moves = [(source, destination)]
    for tag, source, destination, quantity in struct.iter_unpack("<BBBH", data[7:]):
        if tag != AVATAR_TO_BAG or quantity:
            return None
        moves.append((source, destination))
    if (len({source for source, _ in moves}) == len(moves)
            and len({destination for _, destination in moves}) == len(moves)
            and all(source < AVATAR_SLOTS and BAG_START <= destination < 0xFE for source, destination in moves)):
        return moves


def player_inventory_moves(data):
    # The final flag introduces a second ordinary move, for example when equipping ammo.
    if (len(data) == 7 and data[6] == 0) or (len(data) == 12 and data[6:8] == b"\x01\x00"):
        offsets = (2, 8) if len(data) == 12 else (2,)
        return [struct.unpack_from("<BBH", data, offset) for offset in offsets]


class CharacterInventory:
    def __init__(self):
        self.reset()

    def reset(self):
        self.epoch = None
        self.login = None
        self.model = None
        self.scope = None
        self.login_publisher = None
        self.slots = None
        self.pending_equip = None
        self.roll_state = None
        self.roll_publisher = None
        self.roll_scope = None
        self.chest_blocks = {}
        self.observed_storage = None

    def capture_login(self, opcode, data):
        if opcode == CHARACTER_DATA_BEGIN:
            self.reset()
            if not game_loading and not data and optional_read("get_locale") == VSRO:
                try:
                    config = read_config()
                    roll_allowed = any_reporters_allowed(config, "equipment_roll_characters")
                    if roll_allowed or any_reporters_allowed(config, "avatar_characters"):
                        self.login_publisher = event_scope(config, None, None, None)[3:]
                        self.roll_publisher = self.login_publisher if roll_allowed else None
                        self.epoch, self.login = game_epoch, bytearray()
                except (OSError, ValueError, KeyError):
                    pass
        elif self.epoch == game_epoch and self.login is not None:
            if opcode == CHARACTER_DATA_PART and isinstance(data, (bytes, bytearray)):
                if len(self.login) + len(data) <= 65536:
                    self.login.extend(data)
                    return
            if opcode == CHARACTER_DATA_END and not data:
                decoded = vsro_character_inventory(self.login)
                if decoded is not None:
                    self.model, self.slots, rolls = decoded
                    if self.roll_publisher is not None:
                        self.roll_state = InventoryRolls(rolls, None, {})
            self.login = None

    def bag_item(self, source):
        bag = optional_read("get_inventory")
        items = bag.get("items") if isinstance(bag, dict) else None
        item = items[source] if isinstance(items, list) and BAG_START <= source < len(items) else None
        model = social_int(item.get("model"), 1, 2**32 - 1) if isinstance(item, dict) else None
        native = item_model(model) if model else {}
        if native.get("tid1") != 1 or native.get("tid2") not in AVATAR_ITEM_FAMILIES or native.get("name") is None:
            return None
        plus = social_int(item.get("plus"), 0, 255)
        observed = (self.rolls or {}).get(source)
        instance = observed if observed is not None and self.matches_roll_item(item, observed) else None
        return AvatarItem(model, native["name"], plus, native_avatar_kind(native["tid2"], native.get("tid3")), instance)

    def capture_equip_request(self, data):
        if (self.epoch == game_epoch and self.slots is not None and isinstance(data, (bytes, bytearray))
                and len(data) == 3 and data[0] == BAG_TO_AVATAR):
            source = data[1]
            self.pending_equip = (source, time.monotonic(), self.bag_item(source))

    def capture_spirit_expiry(self, data):
        if (self.epoch != game_epoch or self.slots is None or not isinstance(data, (bytes, bytearray))
                or len(data) != 2 or data[0] != 3):
            return
        slot = data[1]
        item = self.slots.get(slot)
        if item is not None and item.kind == "spirit" and item.instance is not None:
            self.slots = {**self.slots, slot: item._replace(instance=item.instance._replace(expires_at=0))}

    def capture_move(self, data):
        if (self.epoch != game_epoch or self.slots is None or not isinstance(data, (bytes, bytearray))
                or len(data) < 2):
            return
        pending, self.pending_equip = self.pending_equip, None
        if data[0] != 1 or data[1] not in (AVATAR_TO_BAG, BAG_TO_AVATAR):
            return
        moves = avatar_moves(data)
        if moves is None:
            self.slots = None
            return
        slots = self.slots.copy()
        if data[1] == AVATAR_TO_BAG:
            carried = {}
            for source, destination in moves:
                item = slots.pop(source, None)
                if item is None:
                    self.slots = None
                    return
                if item.instance is not None:
                    carried[destination] = item.instance
            self.slots = slots
            return carried
        else:
            source, destination = moves[0]
            item = (pending[2] if pending and pending[0] == source
                    and time.monotonic() - pending[1] <= 15 else None) or self.bag_item(source)
            if destination in slots or item is None:
                self.slots = None
                return
            if item.instance is not (self.rolls or {}).get(source):
                item = item._replace(instance=None)
            slots[destination] = item
        self.slots = slots

    def snapshot(self, config, me, scope, locale):
        if (self.epoch != game_epoch or self.slots is None or me.get("model") != self.model
                or scope[2] is None or locale != VSRO or not reports_character(config, me, "avatar_characters")
                or self.login_publisher != scope[3:]
                or (self.scope is not None and self.scope != scope)):
            return None
        self.scope = scope
        observed = self.slots
        detail_allowed = (self.roll_publisher == scope[3:] and (self.roll_scope is None or self.roll_scope == scope)
                          and reports_character(config, me, "equipment_roll_characters"))
        catalog = read_item_catalog(config, scope[0]) if detail_allowed and any(
            item.instance is not None for item in observed.values()
        ) else None
        rows = []
        for slot, item in observed.items():
            row = {"slot": slot, "model": item.model, "name": item.name, "quantity": 1}
            if item.plus is not None:
                row["plus"] = item.plus
            if item.kind is not None:
                row["avatar_kind"] = item.kind
            instance = item.instance
            if detail_allowed and instance is not None:
                row["roll_source"] = equipment_instance_source(instance, catalog, include_expiry=True)
                if instance.code is not None:
                    row["code"] = instance.code
                facts = item_facts(item.model, item_model(item.model), instance.code, catalog)
                if facts:
                    row["facts"] = facts
            elif instance is not None and instance.expires_at is not None:
                row["roll_source"] = {"family": instance.family, "expires_at": instance.expires_at}
            rows.append(row)
        if self.slots is observed:
            return {"size": AVATAR_SLOTS, "items": rows}

    @property
    def rolls(self):
        state = self.roll_state
        return state.player if state is not None else None

    def project_rolls(self, config, me, scope, locale, observed, *groups, complete=False):
        if self.rolls is None or self.epoch != game_epoch:
            return
        if (me.get("model") != self.model or scope[2] is None or locale != VSRO
                or self.roll_publisher != scope[3:] or (self.roll_scope is not None and self.roll_scope != scope)
                or not reports_character(config, me, "equipment_roll_characters")):
            self.roll_state = None
            self.chest_blocks.clear()
            return
        self.roll_scope = scope
        state = self.roll_state
        if state is None or observed is not state.player or not observed:
            return
        matched, kept = self.match_rolls(observed, groups, complete)
        updates = self.roll_sources(config, scope[0], matched)
        if self.roll_state is state:
            if kept != observed:
                self.roll_state = state._replace(player=kept)
            self.add_roll_sources(updates)

    @staticmethod
    def match_rolls(observed, groups, complete):
        updates = []
        kept = {} if complete else observed.copy()
        for rows in groups:
            for row in rows:
                slot = row["slot"]
                if (roll := observed.get(slot)) is None:
                    continue
                if CharacterInventory.matches_roll_item(row, roll):
                    kept[slot] = roll
                    updates.append((row, roll))
                else:
                    kept.pop(slot, None)
        return updates, kept

    @staticmethod
    def roll_sources(config, server, matched):
        catalog = read_item_catalog(config, server) if matched else None
        return [(row, equipment_instance_source(roll, catalog, include_expiry=True)) for row, roll in matched]

    @staticmethod
    def add_roll_sources(updates):
        for row, source in updates:
            row["roll_source"] = source

    def project_pickup_pet_rolls(self, config, scope, observed, pets, contents):
        state = self.roll_state
        if (state is None or self.epoch != game_epoch or self.roll_scope != scope
                or observed is None or state.pet is not observed or not isinstance(pets, dict)):
            return
        pet = active_pickup_pet(pets, observed.uid)
        if pet is None or pet.get("model") != observed.model:
            if self.roll_state is state:
                self.roll_state = state._replace(pet=None)
            return
        # The ordinary Pet container selects one pickup pet. Project only when
        # the native reporter has a single such source and identifies its bag.
        if contents is None or sum(active_pickup_pet(pets, uid) is not None for uid in pets) != 1:
            return
        slots = pet.get("items")
        complete = isinstance(slots, list) and len(slots) == contents["size"]
        matched, kept = self.match_rolls(observed.slots, (contents["items"],), complete)
        updates = self.roll_sources(config, scope[0], matched)
        if self.roll_state is state:
            if kept != observed.slots:
                self.roll_state = state._replace(pet=observed._replace(slots=kept))
            self.add_roll_sources(updates)

    @staticmethod
    def storage_target(me):
        server = me.get("server")
        name = me.get("name")
        account = social_int(me.get("account_id"), 1, 2**63 - 1)
        if valid_label(server) and valid_label(name) and account is not None:
            return game_epoch, server, name, account

    def snapshot_personal_storage(self, me, native, catalog=None):
        target = self.storage_target(me)
        if self.observed_storage is not None and self.observed_storage[0] != target:
            self.observed_storage = None
        contents = native_container(native, allow_empty=True, catalog=catalog)
        if contents is None:
            return None
        slots = native["items"]
        occupied = sum(not empty_inventory_slot(item) for item in slots)
        if len(contents["items"]) != occupied:
            return None
        capacity = contents["size"]
        if occupied:
            if target is not None:
                self.observed_storage = target, capacity
        elif self.observed_storage != (target, capacity) or (slots and len(slots) != capacity):
            # phBot may return a sized, empty array before storage has been opened.
            return None
        contents["bank_gold"] = social_int(native.get("gold"), 0, 2**53 - 1)
        return contents

    def chest_target(self, me, kind):
        target = self.storage_target(me)
        if target is None:
            return None
        reporter = target[1:]
        if (me.get("model") != self.model
                or (self.roll_scope is not None and reporter != self.roll_scope[:3])):
            return None
        guild = social_label(me.get("guild")) if kind == "guild" else None
        if kind != "guild" or guild is not None:
            return reporter, guild

    @staticmethod
    def read_native_chest(kind):
        return optional_read("get_guild_storage" if kind == "guild" else "get_storage")

    def project_chest_rolls(self, config, me, scope, observed, containers):
        state = self.roll_state
        if state is None or self.epoch != game_epoch or self.roll_scope != scope:
            return
        chests = state.chests.copy()
        matched = []
        for kind, chest in observed.items():
            if state.chests.get(kind) is not chest:
                continue
            if chest.target != self.chest_target(me, kind):
                chests.pop(kind, None)
                continue
            contents = containers.get(kind)
            if kind == "guild" and contents is None and chest.empty:
                # phBot can use an empty list for a visited, completely empty chest.
                native = self.read_native_chest(kind)
                if isinstance(native, dict) and native.get("size") == chest.capacity and native.get("items") == []:
                    contents = {"size": chest.capacity, "items": []}
                    if kind == "guild" and (gold := social_int(native.get("gold"), 0, 2**53 - 1)) is not None:
                        contents["gold"] = gold
                    containers[kind] = contents
            if contents is None or contents["size"] != chest.capacity:
                continue
            if kind == "guild" and chest.empty and not contents["items"]:
                contents["observed"] = True
            matches, kept = self.match_rolls(chest.slots, (contents["items"],), True)
            matched.extend(matches)
            if kept != chest.slots:
                chests[kind] = chest._replace(slots=kept)
        updates = self.roll_sources(config, scope[0], matched)
        if self.roll_state is state:
            if chests != state.chests:
                self.roll_state = state._replace(chests=chests)
            self.add_roll_sources(updates)

    def close_chests(self):
        self.chest_blocks.clear()
        state = self.roll_state
        if state is not None and any(chest.opened for chest in state.chests.values()):
            self.roll_state = state._replace(chests={
                kind: chest._replace(opened=False) for kind, chest in state.chests.items()
            })

    def chest_frame_target(self, me, kind):
        if kind == "storage":
            return self.storage_target(me) if native_pick_locale(me) == VSRO else None
        if self.roll_state is not None and self.epoch == game_epoch:
            return self.chest_target(me, kind)

    def capture_chest_frame(self, opcode, data):
        kind, phase = CHEST_DATA_OPCODES[opcode]
        if not isinstance(data, (bytes, bytearray)):
            self.chest_blocks.pop(kind, None)
            return
        now = time.monotonic()
        if phase == "begin":
            self.close_chests()
            state = self.roll_state
            if state is not None and kind in state.chests:
                self.roll_state = state._replace(chests={key: chest for key, chest in state.chests.items() if key != kind})
            me = optional_read("get_character_data") or {}
            target = self.chest_frame_target(me, kind)
            if target is not None and len(data) == 8:
                self.chest_blocks[kind] = ChestDataBlock(target, bytearray(), now + CHEST_FRAME_SECONDS)
            return
        block = self.chest_blocks.get(kind)
        if block is None:
            return
        if phase == "part" and now <= block.deadline and len(block.data) + len(data) <= 65536:
            block.data.extend(data)
            return
        self.chest_blocks.pop(kind, None)
        if phase != "end" or data or now > block.deadline:
            return
        me = optional_read("get_character_data") or {}
        if self.chest_frame_target(me, kind) != block.target:
            return
        epoch = game_epoch
        state = self.roll_state
        parsed = read_inventory_rolls(block.data, 0, 1)
        if parsed is None or parsed[0] != len(block.data) or epoch != game_epoch:
            return
        capacity, count = block.data[:2]
        if kind == "storage":
            # A populated native frame can arrive before phBot replaces its old slot list.
            self.observed_storage = (block.target, capacity) if count == 0 else None
        if (state is not None and self.roll_state is state and self.epoch == epoch
                and (target := self.chest_target(me, kind)) is not None):
            chest = ChestInventoryRolls(target, capacity, parsed[1], count == 0, True)
            self.roll_state = state._replace(chests={**state.chests, kind: chest})
        return True

    def chest_move(self, data, player, chests):
        kind, direction = CHEST_MOVES[data[1]]
        self.chest_blocks.pop(kind, None)
        chest = chests.get(kind)
        me = (optional_read("get_character_data") or {}) if chest is not None else {}
        current = chest is not None and chest.opened and self.chest_target(me, kind) == chest.target
        slots = chest.slots.copy() if current else {}
        if direction == "within":
            exact = len(data) == 6
            if exact and current:
                source, destination, amount = struct.unpack_from("<BBH", data, 2)
                exact = max(source, destination) < chest.capacity
                if exact:
                    def native_slots():
                        native = self.read_native_chest(kind)
                        return native.get("items") if isinstance(native, dict) else None

                    self.move_slot_rolls(slots, source, destination, amount, native_slots)
        else:
            withdraw = direction == "withdraw"
            player_index, chest_index = (3, 2) if withdraw else (2, 3)
            player_slot = data[player_index] if len(data) > player_index else None
            player_roll = player.pop(player_slot, None)
            if player_slot is None:
                player.clear()
            exact = len(data) == 4 and BAG_START <= player_slot < 0xFE
            if exact and current:
                chest_slot = data[chest_index]
                exact = chest_slot < chest.capacity
                if exact:
                    chest_roll = slots.pop(chest_slot, None)
                    if withdraw and chest_roll is not None:
                        player[player_slot] = chest_roll
                    elif not withdraw and player_roll is not None:
                        slots[chest_slot] = player_roll
        if chest is None:
            return chests
        if exact and current:
            return {**chests, kind: chest._replace(slots=slots, empty=False)}
        return {key: value for key, value in chests.items() if key != kind}

    def capture_pet_roll_frame(self, opcode, data):
        state = self.roll_state
        if (state is None or self.epoch != game_epoch or not isinstance(data, (bytes, bytearray))
                or not 4 <= len(data) <= 65536):
            return
        uid = int.from_bytes(data[:4], "little")
        prior = state.pet
        matching = prior is not None and prior.uid == uid
        pet = prior
        if opcode == PET_DATA:
            if matching:
                pet = None
            # UID, model, HP, max HP, settings and a length-prefixed name.
            offset = skip_vsro_string(data, 20)
            me = optional_read("get_character_data") or {}
            owner = social_int(me.get("player_id"), 1, 2**32 - 1)
            if uid and offset is not None and owner is not None and me.get("model") == self.model:
                pets = optional_read("get_pets")
                native = pets.get(uid) if isinstance(pets, dict) else None
                parsed = read_inventory_rolls(data, offset) if native is None or active_pickup_pet(pets, uid) else None
                if parsed is not None:
                    end, slots = parsed
                    model = int.from_bytes(data[4:8], "little")
                    if model and end + 5 == len(data) and int.from_bytes(data[end:end + 4], "little") == owner:
                        pet = PetInventoryRolls(uid, model, slots)
        elif opcode == PET_UPDATE:
            action = data[4] if len(data) > 4 else None
            if action == 2:
                native = active_pickup_pet(optional_read("get_pets"), uid)
                model = social_int(native.get("model"), 1, 2**32 - 1) if native is not None else None
                parsed = read_inventory_rolls(data, 5) if model is not None else None
                if parsed is not None and parsed[0] == len(data):
                    pet = PetInventoryRolls(uid, model, parsed[1])
                elif matching:
                    pet = None
            elif matching and action != 5:  # A name change leaves the inventory intact.
                pet = None
        elif matching and opcode == ENTITY_DESPAWN and len(data) == 4:
            pet = None
        if self.roll_state is state and pet is not prior:
            self.roll_state = state._replace(pet=pet)

    @staticmethod
    def matches_roll_item(item, roll):
        return (isinstance(item, dict) and item.get("model") == roll.model
                and item.get("plus") is not None and item["plus"] in (roll.plus, roll.effective_plus)
                and item.get("quantity") == 1)

    @staticmethod
    def move_rolls(rolls, data):
        moves = player_inventory_moves(data)
        if moves is None:
            rolls.clear()
            return
        for source, destination, amount in moves:
            CharacterInventory.move_slot_rolls(rolls, source, destination, amount, inventory_slots)

    @staticmethod
    def move_slot_rolls(rolls, source, destination, amount, read_slots):
        if source == destination:
            return
        original, replaced = rolls.pop(source, None), rolls.pop(destination, None)
        distinct = original and replaced and original.model != replaced.model
        # Identical stackable items can merge. Carry same-model evidence only for a whole
        # unit of native single-stack equipment.
        single = original or replaced
        single_stack = single and item_model(single.model).get("facts", {}).get("max_stack") == 1
        empty_side = False
        if amount == 0 and single_stack and not (original and replaced):
            slots = read_slots()
            if isinstance(slots, list) and max(source, destination) < len(slots):
                left, right = slots[source], slots[destination]
                matches = CharacterInventory.matches_roll_item
                empty_side = ((empty_inventory_slot(left) and matches(right, single))
                              or (empty_inventory_slot(right) and matches(left, single)))
        if (amount <= 1 and distinct) or (single_stack and (amount == 1 or empty_side)):
            if original is not None:
                rolls[destination] = original
            if replaced is not None:
                rolls[source] = replaced

    def pet_inventory_move(self, data, player, prior, pickup, pick_pet):
        operation = data[1]
        pet_to_player = operation == PET_TO_PLAYER
        transfer = pet_to_player or operation == PLAYER_TO_PET
        if len(data) < 6:
            if transfer:
                player.clear()
            return None
        uid = int.from_bytes(data[2:6], "little")
        known = prior is not None and uid == prior.uid
        if transfer and len(data) != 8:
            player_offset = 7 if pet_to_player else 6
            if len(data) > player_offset:
                player.pop(data[player_offset], None)
            else:
                player.clear()
            return None if known else prior
        if operation != PICKUP_TO_PET:
            pick_pet = active_pickup_pet(optional_read("get_pets"), uid)
        model = social_int(pick_pet.get("model"), 1, 2**32 - 1) if uid and pick_pet is not None else None
        slots = prior.slots.copy() if known and model == prior.model else {}
        if transfer:
            player_slot, pet_slot = (data[7], data[6]) if pet_to_player else (data[6], data[7])
            player_roll = player.pop(player_slot, None)
            pet_roll = slots.pop(pet_slot, None)
            if model is not None and BAG_START <= player_slot < 0xFE and pet_slot < 0xFE:
                if pet_to_player and pet_roll is not None:
                    player[player_slot] = pet_roll
                elif not pet_to_player and player_roll is not None:
                    slots[pet_slot] = player_roll
        elif operation == PICKUP_TO_PET and len(data) > 6:
            slot = data[6]
            slots.pop(slot, None)
            if (roll := rolled_item(pickup)) is not None:
                slots[slot] = roll
        elif operation == PET_SLOT_MOVE and len(data) == 10 and known:
            source, destination, amount = struct.unpack_from("<BBH", data, 6)
            if model is not None:
                self.move_slot_rolls(slots, source, destination, amount, lambda: pick_pet.get("items"))
        elif operation in (PET_DROP, PET_SELL, PET_DELETE) and len(data) > 6:
            slots.pop(data[6], None)
        else:
            slots.clear()
        if model is not None and (slots or known):
            return PetInventoryRolls(uid, model, slots)
        return None if known else prior

    @staticmethod
    def refresh_fused_item(rolls, data):
        if (len(data) == 3 and data[0] == 2) or data == b"\x01\x01":
            return rolls
        if len(data) < 4 or data[:2] != b"\x01\x02" or data[2] not in (0, 1) or not BAG_START <= data[3] < 0xFE:
            return {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
        slot = data[3]
        rolls.pop(slot, None)
        # A failed fuse carries a destruction flag before any replacement item record.
        success = data[2] == 1
        if success or data[4:5] == b"\0":
            record = read_vsro_item_record(data, 4 if success else 5, character_data=True)
            if record is not None and record[0] == len(data) and (roll := rolled_item(record[1])) is not None:
                rolls[slot] = roll
        return rolls

    def rolls_match_reporter(self, scope, me):
        return (self.model == me.get("model") and self.roll_publisher == scope[3:]
                and self.roll_scope in (None, scope))

    @staticmethod
    def apply_consignment_transfer(rolls, opcode, transfers):
        if transfers is None:
            return {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
        if opcode == CONSIGNMENT_REGISTER:
            for slot, _, _, _, _ in transfers:
                rolls.pop(slot, None)
        else:
            destinations = Counter(slot for _, slot, _ in transfers)
            for _, slot, item in transfers:
                rolls.pop(slot, None)
                if destinations[slot] == 1 and (roll := rolled_item(item)) is not None:
                    rolls[slot] = roll
        return rolls

    def capture_rolls(self, opcode, data, pickup=None, pick_pet=None, unequipped=None, *,
                      consignment_item=None, consignment_transfers=None):
        state = self.roll_state
        if state is None or self.epoch != game_epoch or not isinstance(data, (bytes, bytearray)):
            return
        rolls, pet, chests = state.player.copy(), state.pet, state.chests
        if opcode == 0xB034:
            if len(data) < 2 or data[0] != 1:
                return
            operation = data[1]
            if operation == 0:
                self.move_rolls(rolls, data)
            elif operation in CHEST_MOVES:
                chests = self.chest_move(data, rolls, chests)
            elif operation in PET_INVENTORY_OPERATIONS:
                pet = self.pet_inventory_move(data, rolls, pet, pickup, pick_pet)
            elif operation in (PICKUP_TO_BAG, PARTY_PICKUP_TO_BAG):
                offset = 2 if operation == PICKUP_TO_BAG else 6
                if len(data) <= offset:
                    rolls.clear()
                else:
                    slot = data[offset]
                    rolls.pop(slot, None)
                    if (roll := rolled_item(pickup)) is not None:
                        rolls[slot] = roll
            elif operation == SERVER_ADD_ITEM:
                if len(data) < 3 or data[2] >= 0xFE:
                    rolls.clear()
                else:
                    slot = data[2]
                    rolls.pop(slot, None)
                    # The slot is followed by an opaque byte and a complete inventory item.
                    record = read_vsro_item_record(data, 4, character_data=True)
                    if record is not None and record[0] == len(data) and (roll := rolled_item(record[1])) is not None:
                        rolls[slot] = roll
            elif operation in (NPC_BUY, NPC_BUYBACK, NPC_TOKEN_BUY, ITEM_MALL_BUY):
                destinations = shop_purchase_slots(data)
                if destinations is None:
                    rolls = {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
                else:
                    for slot in destinations[0]:
                        rolls.pop(slot, None)
            elif operation in (AVATAR_TO_BAG, BAG_TO_AVATAR):
                moves = avatar_moves(data)
                if moves is None:
                    rolls.clear()
                elif operation == AVATAR_TO_BAG:
                    for _, slot in moves:
                        rolls.pop(slot, None)
                    if unequipped:
                        rolls.update(unequipped)
                else:
                    rolls.pop(moves[0][0], None)
            elif (offset := INVENTORY_ROLL_MOVE_OFFSETS.get(operation)) is not None:
                if len(data) <= offset:
                    rolls.clear()
                else:
                    rolls.pop(data[offset], None)
            elif operation not in NON_PLAYER_INVENTORY_MOVES:
                rolls.clear()
                pet = None
                chests = {}
                self.chest_blocks.clear()
        elif opcode == 0x3040 and len(data) == 3:
            rolls.pop(data[0], None)  # Slot and remaining quantity.
        elif opcode == 0xB04C and len(data) >= 2 and data[0] == 1:
            rolls.pop(data[1], None)  # Successful item use carries the consumed slot.
        elif opcode in INVENTORY_FUSE_RESULTS:
            rolls = self.refresh_fused_item(rolls, data)
        elif opcode == AVATAR_OPTION_RESULT and data[:1] == b"\x01":
            if len(data) < 3 or data[1] != 1 or not BAG_START <= data[2] < 0xFE:
                rolls = {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
            else:
                slot = data[2]
                rolls.pop(slot, None)
                record = read_vsro_item_record(data, 3, character_data=True)
                if record is not None and record[0] == len(data) and record[1]["tid2"] in AVATAR_ITEM_FAMILIES:
                    if (observed := equipment_observation(record[1])) is not None:
                        rolls[slot] = observed
        elif opcode == CONSIGNMENT_BUY_RESULT and data[:1] == b"\x01":
            if len(data) < 6 or not BAG_START <= data[5] < 0xFE:
                rolls = {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
            else:
                slot = data[5]
                rolls.pop(slot, None)
                if (roll := rolled_item(consignment_item)) is not None:
                    rolls[slot] = roll
        elif opcode in (CONSIGNMENT_REGISTER, CONSIGNMENT_RETURN) and data[:1] == b"\x01":
            rolls = self.apply_consignment_transfer(rolls, opcode, consignment_transfers)
        elif opcode in INVENTORY_ROLL_BAG_CHANGES and (opcode != 0xB0B4 or data[:1] == b"\x01"):
            rolls = {slot: roll for slot, roll in rolls.items() if slot < BAG_START}
        else:
            return
        if self.roll_state is state:
            if rolls == state.player:
                rolls = state.player
            if pet == state.pet:
                pet = state.pet
            if rolls is not state.player or pet is not state.pet or chests != state.chests:
                self.roll_state = InventoryRolls(rolls, pet, chests)


# Successful vSRO 0xB034 operations with exactly one affected player slot.
INVENTORY_ROLL_MOVE_OFFSETS = {
    0x07: 2, 0x09: 2, 0x0F: 2,  # Drop, NPC sale, server deletion.
    0x2F: 2, 0x30: 3,  # Player to/from Job equipment.
}
# Own and other inventories can change independently. These operations affect
# only gold or the chest, pet, specialty bag or Job transport.
NON_PLAYER_INVENTORY_MOVES = frozenset((0x0A, 0x0B, 0x0C, 0x0D, 0x20, 0x21, 0x2C, 0x2E, 0x33))
# Exchange, stall purchase and alchemy can replace a carried
# instance without changing the model or enhancement seen by get_inventory.
INVENTORY_ROLL_BAG_CHANGES = frozenset((0x3087, 0xB0B4, 0xB152))
INVENTORY_FUSE_RESULTS = frozenset((0xB150, 0xB151))
INVENTORY_ROLL_OPCODES = INVENTORY_ROLL_BAG_CHANGES | INVENTORY_FUSE_RESULTS | {0x3040, 0xB04C, AVATAR_OPTION_RESULT}


character_inventory = CharacterInventory()


ISRO = 18
# The Global/iSRO 0x3013 header has a leading VIP byte and then the expiry
# word after the common 60-byte character prefix.
VIP_EXPIRY_OFFSET = 61
VIP_PREFIX_SIZE = VIP_EXPIRY_OFFSET + 4
EARLIEST_VIP_UNIX = 946684800  # 2000-01-01, before Silkroad's launch.


class NativeVip:
    def __init__(self):
        self.reset()

    def reset(self):
        self.epoch = self.prefix = self.observation = self.scope = None

    def capture_login(self, opcode, data):
        if opcode == CHARACTER_DATA_BEGIN:
            self.reset()
            if game_loading or data or optional_read("get_locale") != ISRO:
                return
            try:
                config = read_config()
                if any_reporters_allowed(config, "vip_login_unix_characters"):
                    self.epoch, self.prefix = game_epoch, bytearray()
            except (OSError, ValueError):
                pass
        elif self.epoch == game_epoch and self.prefix is not None:
            if opcode == CHARACTER_DATA_PART and isinstance(data, (bytes, bytearray)):
                self.prefix.extend(data[:VIP_PREFIX_SIZE - len(self.prefix)])
                return
            prefix, self.prefix = self.prefix, None
            if opcode == CHARACTER_DATA_END and not data and len(prefix) == VIP_PREFIX_SIZE:
                model = struct.unpack_from("<I", prefix, 4)[0]
                expires = struct.unpack_from("<I", prefix, VIP_EXPIRY_OFFSET)[0]
                if model and (expires == 0 or EARLIEST_VIP_UNIX <= expires < 2**32 - 1):
                    self.observation = model, expires or None, int(time.time())

    def sample(self, config, me, scope, locale):
        reading = self.observation
        if (reading is None or self.epoch != game_epoch or locale != ISRO or scope[2] is None
                or reading[0] != me.get("model") or not reports_character(config, me, "vip_login_unix_characters")
                or (self.scope is not None and self.scope != scope)):
            return None
        self.scope = scope
        return {"game_session": game_session_id(self.epoch), "observed_at": reading[2],
                "period_ends_at": reading[1], "source": "isro_login_unix"}


native_vip = NativeVip()


GAME_LOGIN_REPLY = 0xA102
GAME_PING_TIMEOUT_MS = 1000
GAME_PING_SAMPLE_SECONDS = 2
GAME_PING_MAX_AGE_SECONDS = 2 * GAME_PING_SAMPLE_SECONDS
TCP_OWNER_ROW = struct.Struct("<6I")


def vsro_agent_address(data):
    if not isinstance(data, (bytes, bytearray)) or len(data) < 9 or data[0] != 1:
        return None
    length = int.from_bytes(data[5:7], "little")
    if not 7 <= length <= 15 or len(data) != 9 + length:
        return None
    try:
        address = ipaddress.IPv4Address(data[7:7 + length].decode("ascii"))
    except (UnicodeDecodeError, ValueError):
        return None
    port = int.from_bytes(data[-2:], "little")
    if (not port or address.is_unspecified or address.is_loopback or address.is_multicast
            or address.is_link_local or address.is_reserved):
        return None
    return int.from_bytes(address.packed, "little"), port


def game_tcp_source(rows, pid, destination):
    address, port = destination
    sources = [local for state, local, _, remote, remote_port, owner in rows
               if state == 5 and owner == pid and local and remote == address
               and socket.ntohs(remote_port & 0xffff) == port]
    return sources[0] if len(sources) == 1 else None


@lru_cache(maxsize=1)
def windows_game_network():
    import ctypes
    from ctypes import wintypes

    ip = ctypes.WinDLL("iphlpapi")
    pointer = ctypes.c_void_p
    dword = wintypes.DWORD
    ip.GetExtendedTcpTable.argtypes = [pointer, ctypes.POINTER(dword), wintypes.BOOL, dword, ctypes.c_int, dword]
    ip.GetExtendedTcpTable.restype = dword
    ip.IcmpCreateFile.argtypes = []
    ip.IcmpCreateFile.restype = wintypes.HANDLE
    ip.IcmpCloseHandle.argtypes = [wintypes.HANDLE]
    ip.IcmpCloseHandle.restype = wintypes.BOOL
    ip.IcmpSendEcho2Ex.argtypes = [wintypes.HANDLE, wintypes.HANDLE, pointer, pointer, dword, dword,
                                 pointer, wintypes.WORD, pointer, pointer, dword, dword]
    ip.IcmpSendEcho2Ex.restype = dword
    return ctypes, dword, ip


def windows_game_ping(destination):
    if os.name != "nt":
        return None
    try:
        ctypes, dword, ip = windows_game_network()
        size = dword()
        # AF_INET and TCP_TABLE_OWNER_PID_CONNECTIONS. Read the owning process's
        # socket tuple before sending any echo and use the socket's local address.
        def query_table(buffer):
            return ip.GetExtendedTcpTable(buffer, ctypes.byref(size), False, socket.AF_INET, 4, 0)

        status = query_table(None)
        for _ in range(2):
            if status != 122 or not 4 <= size.value <= 1024 * 1024:
                return None
            table = ctypes.create_string_buffer(size.value)
            status = query_table(table)
            if status == 0:
                break
        else:
            return None
        count = struct.unpack_from("<I", table)[0]
        end = 4 + count * TCP_OWNER_ROW.size
        if end > len(table):
            return None
        local = game_tcp_source(TCP_OWNER_ROW.iter_unpack(memoryview(table)[4:end]), os.getpid(), destination)
        if local is None:
            return None
        handle = ip.IcmpCreateFile()
        if not handle or handle == ctypes.c_void_p(-1).value:
            return None
        try:
            address = destination[0]
            request_data = ctypes.create_string_buffer(b"\x00", 1)
            reply = ctypes.create_string_buffer(256)
            replies = ip.IcmpSendEcho2Ex(handle, None, None, None, local, address,
                                        request_data, 1, None, reply, len(reply), GAME_PING_TIMEOUT_MS)
            if replies == 1:
                host, status, millis = struct.unpack_from("<III", reply)
                if host == address and status == 0 and millis <= GAME_PING_TIMEOUT_MS:
                    return millis
        finally:
            ip.IcmpCloseHandle(handle)
    except (AttributeError, OSError, ValueError):
        return None


class GamePing:
    def __init__(self):
        self.pending = None
        self.target = None
        self.next_probe = 0
        self.worker = None
        self.lock = threading.Lock()
        self.result = None

    def capture_login(self, data):
        self.pending = None
        address = vsro_agent_address(data)
        if address is None or optional_read("get_locale") != VSRO:
            return
        try:
            config = read_config()
            if any_reporters_allowed(config, "game_ping_characters"):
                # Keep the address for the Gateway → Agent handoff and discard
                # the login token and the rest of the packet.
                self.pending = address, time.monotonic() + 90
        except (OSError, ValueError):
            pass

    def joined(self):
        pending, self.pending = self.pending, None
        self.set_target((game_epoch, pending[0]) if pending and time.monotonic() <= pending[1] else None)

    def set_target(self, target):
        with self.lock:
            self.target = target
            self.result = None
        self.next_probe = 0

    def source(self, config, frame):
        target = self.target
        if not config or frame is None or game_loading or target is None or target[0] != game_epoch:
            return None
        scope = frame[0]
        server, name, account = scope[:3]
        if account is not None and reports_character(config, {"server": server, "name": name}, "game_ping_characters"):
            return scope, target

    def tick(self, config, frame, now):
        if now < self.next_probe or (self.worker and self.worker.is_alive()):
            return
        source = self.source(config, frame)
        if source is None:
            return
        self.next_probe = now + GAME_PING_SAMPLE_SECONDS
        self.worker = threading.Thread(target=self.probe, args=(source,), daemon=True)
        try:
            self.worker.start()
        except RuntimeError:
            self.worker = None

    def probe(self, source):
        scope, target = source
        millis = windows_game_ping(target[1])
        with self.lock:
            frame = active_game_frame
            if frame is not None and frame[0] == scope and self.target == target and game_epoch == target[0]:
                self.result = source, time.monotonic(), millis

    def take(self, config, report, scope):
        frame = (scope, report["at"])
        with self.lock:
            source = self.source(config, frame)
            if active_game_frame != frame or source is None or self.result is None or self.result[0] != source:
                return None
            _, observed, millis = self.result
            self.result = None
            if millis is not None and time.monotonic() - observed <= GAME_PING_MAX_AGE_SECONDS:
                return {"ms": millis, "source": "game_host_icmp"}


game_ping = GamePing()


def stall_listing_rows(data, *, visitor_tail=False, owned=False):
    # vSRO stall lists use full item records, followed by bag slot, count
    # and whole-stack gold. Resolve record types against the live phBot catalog.
    rows = {}
    offset = 0
    while offset < len(data):
        slot = data[offset]
        offset += 1
        if slot == 0xFF:
            if visitor_tail:
                if offset >= len(data):
                    return None
                offset += 1 + data[offset] * 4
            return rows if offset == len(data) else None
        if slot >= STALL_SLOTS or slot in rows:
            return None
        read = read_vsro_item_record(data, offset, equipment_options=True) if owned else read_vsro_listing_item(data, offset)
        if read is None:
            return None
        offset, item = read
        if offset + 11 > len(data) or data[offset] < BAG_START:
            return None
        quantity = int.from_bytes(data[offset + 1:offset + 3], "little")
        total = int.from_bytes(data[offset + 3:offset + 11], "little")
        if not quantity or total >= 2**63:
            return None
        row = {key: item[key] for key in ("model", "name", "tid1", "tid2")}
        row.update(quantity=quantity, total_gold=total)
        if owned and quantity == 1 and (equipment := equipment_observation(item)) is not None:
            row["equipment"] = equipment, item.get("durability")
        rows[slot] = row
        offset += 11
    return None


class StallSales:
    def __init__(self):
        self.stock_revision = 0
        self.open = None
        self.reset()

    def reset(self):
        self.frame = None
        self.sales_enabled = self.stock_enabled = False
        self.close(observed=False)

    def close(self, observed=True):
        open_state = False if observed else None
        changed = self.open is not open_state
        self.owned = False
        self.open = open_state
        self.listings = None
        self.sold = set()
        if changed:
            self.stock_revision += 1

    def sample(self, session, config, me, locale):
        sales = reports_character(config, me, "stall_sale_characters")
        stock = reports_character(config, me, "stall_stock_characters")
        player = social_int(me.get("player_id"), 1, 2**32 - 1)
        frame = ((session, player) if player and session[0][2] is not None and locale == VSRO
                 and (sales or stock) else None)
        if frame != self.frame:
            self.close(observed=False)
            self.frame = frame
        self.sales_enabled = sales and frame is not None
        self.stock_enabled = stock and frame is not None
        return self.sales_enabled

    def stock(self):
        return self.stock_report()[0]

    def publisher_state(self):
        session = self.frame[0] if self.stock_enabled and self.frame else None
        return session, self.stock_revision

    def publisher_frame(self, config, server):
        state = self.publisher_state()
        stock, details = self.stock_report(config, server)
        if self.publisher_state() != state:
            return 0, {"stock": None}
        fields = {"stock": stock}
        if details:
            fields["details"] = details
        return state[1], fields

    def stock_report(self, config=None, server=None):
        if not self.stock_enabled or self.open is None:
            return None, []
        if not self.open:
            return {"open": False, "items": []}, []
        listings = self.listings
        if listings is None or any(item["name"] is None for item in listings.values()):
            return None, []
        items, details = [], []
        catalog = read_item_catalog(config, server) if server and any("equipment" in row for row in listings.values()) else None
        for slot, row in sorted(listings.items()):
            items.append({"slot": slot, **{key: value for key, value in row.items() if key != "equipment"}})
            if server and (observed := row.get("equipment")) is not None:
                item, durability = observed
                detail = {"slot": slot, "model": item.model, "plus": item.plus,
                          "roll_source": equipment_instance_source(item, catalog)}
                if durability is not None:
                    detail["durability"] = durability
                if item.code is not None:
                    detail["code"] = item.code
                facts = item_facts(item.model, item_model(item.model), item.code, catalog)
                if facts:
                    detail["facts"] = facts
                details.append(detail)
        if not self.open or self.listings is not listings:
            return None, []
        return {"open": True, "items": items}, details

    def capture(self, session, opcode, data):
        if not self.frame or self.frame[0] != session or not isinstance(data, (bytes, bytearray)):
            return
        if opcode == 0xB0B1 and data == b"\x01":
            self.close()
            self.owned = True
            self.listings = {}
        elif ((opcode == 0xB0B2 and data == b"\x01") or (opcode == 0xB0B3 and data[:1] == b"\x01")
              or (opcode == 0x30B9 and len(data) == 6 and int.from_bytes(data[:4], "little") == self.frame[1])):
            self.close()
        elif self.owned and opcode == 0xB0BA and len(data) >= 2 and data[0] == 1:
            kind = data[1]
            if kind in (2, 3):
                self.listings = stall_listing_rows(data[4:], owned=True)
                if kind == 2 and self.listings is not None:
                    self.sold.difference_update(self.listings)
            elif kind == 1 and self.listings is not None:
                listing = self.listings.get(data[2]) if len(data) == 15 else None
                updated = self.repriced_listing(data[3:13], listing) if listing is not None else None
                if updated is None:
                    self.listings = None
                else:
                    self.listings = {**self.listings, data[2]: updated}
            elif kind == 5:
                self.open = bool(data[2]) if len(data) == 5 and data[2] in (0, 1) else None
            else:
                return
            self.stock_revision += 1
        elif self.owned and opcode == 0x30B7 and data[:1] == b"\x03":
            previous = self.listings
            receipt = self.receipt(data)
            if self.listings is not previous:
                self.stock_revision += 1
            return receipt

    @staticmethod
    def repriced_listing(data, listing):
        quantity = int.from_bytes(data[:2], "little")
        total = int.from_bytes(data[2:], "little")
        if quantity != listing["quantity"] or total >= 2**63:
            return None
        return {**listing, "total_gold": total}

    def receipt(self, data):
        if len(data) < 6:
            self.listings = None
            return None
        slot = data[1]
        end = 4 + int.from_bytes(data[2:4], "little")
        if slot >= STALL_SLOTS or not 4 < end < len(data) or data[-1] != 0xFF:
            self.listings = None
            return None
        if slot in self.sold:
            return None
        previous = (self.listings or {}).get(slot)
        self.listings = stall_listing_rows(data[end:], owned=True)
        if self.listings is not None and slot in self.listings:
            self.listings = None
            return None
        self.sold.add(slot)
        if not self.sales_enabled:
            return None
        try:
            encoding = optional_read("get_encoding")
            buyer = social_label(data[4:end].decode(encoding if isinstance(encoding, str) else "ascii"))
        except (LookupError, UnicodeDecodeError):
            return None
        if buyer is None:
            return None
        listing = ({key: previous[key] for key in ("model", "name", "quantity", "total_gold")}
                   if previous is not None and self.listings is not None else None)
        return {"slot": slot, "buyer": buyer, "listing": listing}


stall_sales = StallSales()


class StallPurchases:
    def __init__(self):
        self.reset()

    def reset(self):
        self.session = self.owner = self.listings = None
        self.open = False

    def enter(self, session, data):
        self.reset()
        if data[:1] != b"\x01" or (end := skip_vsro_string(data, 5)) is None:
            return
        owner = int.from_bytes(data[1:5], "little")
        if owner and end + 2 < len(data) and data[end] in (0, 1):
            self.session, self.owner, self.open = session, owner, bool(data[end])
            self.listings = stall_listing_rows(data[end + 2:], visitor_tail=True)

    def capture(self, session, opcode, data):
        if self.session != session:
            self.reset()
        if not isinstance(data, (bytes, bytearray)):
            return None
        if opcode == 0xB0B3:
            self.enter(session, data)
        elif self.session is not None:
            if ((opcode in (0xB0B1, 0xB0B5) and data == b"\x01")
                    or (opcode == 0x30B9 and len(data) == 6 and int.from_bytes(data[:4], "little") == self.owner)):
                self.reset()
            elif opcode == 0xB0BA and data[:1] == b"\x01":
                self.update(data)
            elif opcode == 0x30B7 and data[:1] == b"\x03":
                self.sold(data)
            elif opcode == 0xB0B4 and data[:1] == b"\x01":
                return self.purchased(data)

    def update(self, data):
        if data[1:2] in (b"\x02", b"\x03"):
            self.listings = stall_listing_rows(data[4:]) if data[2:4] == b"\x00\x00" else None
        elif data[1:2] == b"\x05":
            self.open = len(data) == 5 and data[2] == 1 and data[3:] == b"\x00\x00"

    def sold(self, data):
        end = skip_vsro_string(data, 2)
        if end is None or end <= 4 or data[1] >= STALL_SLOTS:
            self.listings = None
        elif end < len(data):
            self.listings = stall_listing_rows(data[end:])
            if self.listings is not None and data[1] in self.listings:
                self.listings = None
        elif self.listings is not None:
            self.listings.pop(data[1], None)

    def purchased(self, data):
        if len(data) != 2 or data[1] >= STALL_SLOTS:
            self.listings = None
        elif self.listings is not None:
            listing = self.listings.pop(data[1], None)
            if self.open and listing is not None and listing["name"] is not None:
                return listing["model"], listing["name"]


stall_purchases = StallPurchases()


CONSIGNMENT_LIST = 0xB50E
CONSIGNMENT_REGISTER_REQUEST = 0x7508
CONSIGNMENT_REGISTER = 0xB508
CONSIGNMENT_RETURN = 0xB509
CONSIGNMENT_SETTLE = 0xB50B
CONSIGNMENT_UPDATE = 0x350D
CONSIGNMENT_OPCODES = {CONSIGNMENT_LIST, CONSIGNMENT_REGISTER, CONSIGNMENT_RETURN,
                       CONSIGNMENT_SETTLE, CONSIGNMENT_UPDATE}
CONSIGNMENT_LIST_ROW = struct.Struct("<IBIIQ16xI")
CONSIGNMENT_REQUEST_ROW = struct.Struct("<BHHI4xQ")
CONSIGNMENT_REGISTER_ROW = struct.Struct("<BBII16xI")
CONSIGNMENT_QUOTE_SECONDS = 10
CONSIGNMENT_SETTLE_ROW = struct.Struct("<I")
CONSIGNMENT_UPDATE_ROW = struct.Struct("<IIB4x")


def consignment_records(data, start, row):
    if len(data) < start or len(data) != start + data[start - 1] * row.size:
        return None
    return row.iter_unpack(memoryview(data)[start:])


def consignment_registrations(data):
    records = consignment_records(data, 2, CONSIGNMENT_REGISTER_ROW)
    if records is None:
        return None
    rows = list(records)
    if (len({listing for _, _, listing, _, _ in rows}) == len(rows)
            and all(BAG_START <= slot < 0xFE and model for slot, _, _, model, _ in rows)):
        return rows


def consignment_returns(data):
    if len(data) < 2:
        return None
    offset = 2
    rows = []
    listings = set()
    for _ in range(data[1]):
        if offset + 5 > len(data) or not BAG_START <= (slot := data[offset + 4]) < 0xFE:
            return None
        listing = int.from_bytes(data[offset:offset + 4], "little")
        if listing in listings:
            return None
        read = read_vsro_item_record(data, offset + 5, equipment_options=True)
        if read is None:
            return None
        offset, item = read
        listings.add(listing)
        rows.append((listing, slot, item))
    return rows if offset == len(data) else None


class ConsignmentObserver:
    def __init__(self):
        self.revision = 0
        self.observation = None
        self.reset()

    def reset(self):
        self.session = None
        if self.observation is not None and self.observation[2] is not None:
            self.observe(None)
        self.registration_outstanding = 0
        self.registration_quote = None

    def sample(self, session, config, me, locale):
        selected_session = (session if session[0][2] is not None and locale == VSRO
                            and reports_character(config, me, "consignment_characters") else None)
        if self.session != selected_session:
            self.reset()
            self.session = selected_session
        return self.session is not None

    def observe(self, rows):
        self.revision += 1
        self.observation = self.revision, int(time.time()), rows

    def report(self, catalog=None):
        session, observation = self.session, self.observation
        if session is None or observation is None:
            return 0, None, []
        revision, at, rows = observation
        items, details = [], []
        for listing, item in sorted((rows or {}).items()):
            model = item["model"]
            native = item_model(model)
            record = {key: value for key, value in item.items() if key != "registered_gear"}
            items.append({"id": listing, **record, "name": native.get("name")})
            code = native.get("code")
            if not code:
                continue
            detail = {"id": listing, "model": model, "code": code,
                      **{key: native[key] for key in ("tid1", "tid2") if key in native}}
            if facts := item_facts(model, native, code, catalog):
                detail["facts"] = facts
            gear = item.get("registered_gear")
            if gear is not None and gear.code == code and gear.family == native.get("tid2") and native.get("tid1") == 1:
                detail["plus"] = gear.effective_plus if gear.effective_plus is not None else gear.plus
                detail["roll_source"] = equipment_instance_source(gear, catalog)
            details.append(detail)
        frame = None if rows is None else {"game_session": game_session_id(session[1]), "observed_at": at, "items": items}
        if self.session != session or self.observation is not observation:
            return 0, None, []
        return revision, frame, details

    def snapshot(self):
        return self.report()[1]

    def publisher_state(self):
        observation = self.observation
        return self.session, observation[0] if observation is not None else 0

    def publisher_frame(self, config, server):
        revision, observation, details = self.report(read_item_catalog(config, server))
        return revision, {"observation": observation, **({"details": details} if details else {})}

    def register_request(self, session, data):
        if self.session is None or self.session != session:
            return
        self.registration_outstanding += 1
        self.registration_quote = None
        # Overlapping requests stay unattributed even if one is later refused.
        if self.registration_outstanding != 1 or not isinstance(data, (bytes, bytearray)):
            return
        records = consignment_records(data, 1, CONSIGNMENT_REQUEST_ROW)
        if records is None or not 1 <= data[0] <= 8:
            return
        quotes = {}
        for slot, quantity, reserved, model, price in records:
            if not BAG_START <= slot < 0xFE or slot in quotes or not quantity or reserved != 0 or not model:
                return
            quotes[slot] = (model, quantity, str(price))
        self.registration_quote = (quotes, time.monotonic() + CONSIGNMENT_QUOTE_SECONDS)

    def capture(self, session, opcode, data, transfers=None, source_gear=None):
        if self.session is None or self.session != session or not isinstance(data, (bytes, bytearray)):
            return
        quote = None
        if opcode == CONSIGNMENT_REGISTER and self.registration_outstanding:
            quote = self.registration_quote
            self.registration_quote = None
            self.registration_outstanding -= 1
        if opcode != CONSIGNMENT_UPDATE and data[:1] != b"\x01":
            return  # A refused request leaves the last successful observation in place.
        if opcode == CONSIGNMENT_LIST:
            previous = self.observation[2] if self.observation is not None else None
            rows = self.listed(data)
            if rows is not None and previous:
                for listing, item in rows.items():
                    remembered = previous.get(listing)
                    if (remembered is not None and remembered["model"] == item["model"] and item["quantity"] == 1
                            and remembered["expires_at"] == item["expires_at"]
                            and "registered_gear" in remembered):
                        item["registered_gear"] = remembered["registered_gear"]
            self.observe(rows)
        elif self.observation is not None and (rows := self.observation[2]) is not None:
            self.observe(self.changed(rows, opcode, data, quote, transfers, source_gear))

    @staticmethod
    def listed(data):
        records = consignment_records(data, 2, CONSIGNMENT_LIST_ROW)
        if records is None:
            return None
        rows = {}
        for listing, state, model, quantity, price, expires in records:
            if listing in rows or model == 0:
                return None
            rows[listing] = {"model": model, "quantity": quantity, "price": str(price),
                             "state": state, "expires_at": expires or None}
        return rows

    def changed(self, rows, opcode, data, quote, transfers, source_gear):
        rows = rows.copy()
        if opcode == CONSIGNMENT_REGISTER:
            if transfers is None:
                return None
            quoted = {}
            if quote is not None and time.monotonic() < quote[1]:
                asked = {slot: model for slot, (model, _, _) in quote[0].items()}
                accepted = {slot: model for slot, _, _, model, _ in transfers}
                if len(accepted) == len(transfers) and accepted == asked:
                    quoted = quote[0]
            for slot, state, listing, model, expires in transfers:
                if listing in rows and rows[listing]["model"] != model:
                    return None
                _, quantity, price = quoted.get(slot, (None, None, None))
                item = {"model": model, "state": state, "quantity": quantity, "price": price, "expires_at": expires or None}
                if quantity == 1 and (gear := (source_gear or {}).get(slot)) is not None and gear.model == model:
                    item["registered_gear"] = gear
                rows.setdefault(listing, item)
            return rows if len(rows) <= 255 else None
        if opcode == CONSIGNMENT_SETTLE:
            records = consignment_records(data, 2, CONSIGNMENT_SETTLE_ROW)
            if records is None:
                return None
            for (listing,) in records:
                rows.pop(listing, None)
            return rows
        if opcode == CONSIGNMENT_RETURN:
            if transfers is None:
                return None
            records = ((listing, item["model"], 0xFF) for listing, _, item in transfers)
        else:
            records = consignment_records(data, 1, CONSIGNMENT_UPDATE_ROW)
        if records is None:
            return None
        for listing, model, state in records:
            item = rows.get(listing)
            if item is None:
                continue
            if item["model"] != model:
                return None
            if state == 0xFF:
                rows.pop(listing)
            else:
                rows[listing] = {**item, "state": state}
        return rows


consignment = ConsignmentObserver()


def consignment_purchase_item(data):
    if len(data) < 6 or not BAG_START <= data[5] < 0xFE:
        return None
    # Success, listing ID, destination bag slot, then a complete native item.
    record = read_vsro_item_record(data, 6, character_data=True)
    if record is not None and record[0] == len(data) and record[1]["tid1"] in (1, 2, 3):
        return record[1]


class ConsignmentPurchases:
    def __init__(self):
        self.session = None
        self.recent = deque(maxlen=64)

    def accept(self, session, listing, model):
        if session != self.session:
            self.session = session
            self.recent.clear()
        receipt = (listing, model)
        if receipt in self.recent:
            return False
        self.recent.append(receipt)
        return True


consignment_purchases = ConsignmentPurchases()


class NativeStockPublisher:
    def __init__(self, route, observer):
        self.route = route
        self.observer = observer
        self.worker = None
        self.sent = None
        self.retry_at = 0

    def tick(self, config, now):
        confirmed = last_confirmed_game_frame
        session, revision = self.observer.publisher_state()
        if (not confirmed or active_game_frame != confirmed or session != (confirmed[0], game_epoch)
                or not revision or self.sent == (session, revision)
                or now < self.retry_at or (self.worker and self.worker.is_alive())):
            return
        scope, report_at = confirmed
        projected_revision, fields = self.observer.publisher_frame(config, scope[0])
        if projected_revision != revision or self.observer.publisher_state() != (session, revision) or active_game_frame != confirmed:
            return
        body = {"name": scope[1], "server": scope[0], "at": report_at, "game_session": game_session_id(session[1]),
                "revision": revision, **fields}
        self.worker = threading.Thread(target=self.send, args=(config, body, session), daemon=True)
        self.worker.start()

    def send(self, config, body, session):
        try:
            post(config, body, self.route, session[0][-1])
            self.sent = (session, body["revision"])
        except error.HTTPError as exc:
            backoff = {404: 30, 409: 1}.get(exc.code, 2)
            exc.close()
            self.retry_at = time.monotonic() + backoff
        except (OSError, ValueError):
            self.retry_at = time.monotonic() + 2


consignment_publisher = NativeStockPublisher("telemetry/consignment", consignment)
stall_stock_publisher = NativeStockPublisher("telemetry/stall", stall_sales)


EXCHANGE_ACCEPTED = 0xB081
EXCHANGE_STARTED = 0x3085
EXCHANGE_OFFER = 0x308C
EXCHANGE_COMPLETED = 0x3087
EXCHANGE_GOLD_OFFER = 0x3089
EXCHANGE_PARTNER_CONFIRMED = 0x3086
EXCHANGE_SELF_CONFIRMED = 0xB082
EXCHANGE_SELF_GOLD = b"\x01\x0d"
EXCHANGE_OPCODES = {EXCHANGE_ACCEPTED, EXCHANGE_STARTED, EXCHANGE_OFFER, EXCHANGE_COMPLETED,
                    EXCHANGE_GOLD_OFFER, EXCHANGE_PARTNER_CONFIRMED, EXCHANGE_SELF_CONFIRMED, 0x3088, 0xB084}
MAX_EXCHANGE_GOLD = 2**53 - 1
EXCHANGE_SLOTS = 12
SERVER_ADD_ITEM = 0x0E
PICKUP_TO_BAG = 0x06
PICKUP_TO_PET = 0x11
PARTY_PICKUP_TO_BAG = 0x1C
PICKUP_OPERATIONS = {PICKUP_TO_BAG, PICKUP_TO_PET, PARTY_PICKUP_TO_BAG}
PET_INVENTORY_OPERATIONS = {
    PET_SLOT_MOVE, PICKUP_TO_PET, PET_DROP, PET_BUY, PET_SELL, PET_DELETE, PET_TO_PLAYER, PLAYER_TO_PET,
}
NPC_BUY = 0x08
NPC_BUYBACK = 0x22
NPC_TOKEN_BUY = 0x2B
ITEM_MALL_BUY = 0x18
SHOP_PURCHASE_BUFFER = 64
SHOP_PURCHASE_READBACK_SECONDS = 2
# These replies can change a confirmed destination before phBot is sampled.
SHOP_PURCHASE_INTERRUPTS = {0x3040, 0xB04C, 0x3087, 0xB0B4, 0xB508, 0xB509}
ShopPurchase = namedtuple("ShopPurchase", "session slots quantity at deadline")


def item_watch_enabled(config, me, locale):
    return (locale == VSRO and social_int(me.get("account_id"), 1, 2**63 - 1) is not None
            and reports_character(config, me, "item_watch_characters"))


def inventory_pickup(data, pick_pet=None):
    operation = data[1]
    offset = 2 if operation == PICKUP_TO_BAG else 6
    if len(data) <= offset:
        return None
    slot = data[offset]
    if slot >= 0xFE or (operation != PICKUP_TO_PET and slot < BAG_START):
        return None
    picker = int.from_bytes(data[2:6], "little") if offset == 6 else None
    if picker == 0:
        return None
    read = read_vsro_item_record(data, offset + 1, character_data=True)
    if read is None:
        return None
    end, item = read
    if end != len(data) or item["tid1"] not in (1, 2, 3):
        return None
    if operation == PICKUP_TO_PET and pick_pet is None:
        return None
    return item


DROP_PICKUP_QUIET_SECONDS = 1
DROP_PICKUP_GROUP_LIMIT = 64


class DropPickupGroup:
    def __init__(self):
        self.deadline = 0
        self.callbacks = []
        self.pickups = []
        self.ambiguous = False

    def publish(self, session, qualified):
        if qualified and len(self.callbacks) == 1 and len(self.pickups) == 1:
            observed = self.pickups[0]
            event = self.callbacks[0]
            event["drop_pickup"] = {
                "session": game_session_id(session[1]), "blue_options": observed["blue_options"],
            }
            if "blue_attributes" in observed:
                event["drop_attributes"] = observed["blue_attributes"]
            if "variance" in observed and (event.get("drop_item") or {}).get("tid2") == observed["family"]:
                event["drop_variance"] = observed["variance"]
                if "stat_values" in observed:
                    event["drop_stat_values"] = observed["stat_values"]
        for event in self.callbacks:
            buffer_event(session[0], event)
        self.callbacks.clear()


class DropPickups:
    def __init__(self):
        self.lock = threading.Lock()
        self.groups = {}

    def observe(self, session, model, *, event=None, pickup=None):
        # The callback carries a model only. Repeated observations of that
        # model in a burst cannot bind the item instance to a callback.
        key = (session, model)
        with self.lock:
            now = time.monotonic()
            group = self.groups.get(key)
            if group is not None and group.deadline <= now:
                group.publish(session, qualified=not group.ambiguous)
                group = None
            if group is None:
                if key not in self.groups and len(self.groups) >= DROP_PICKUP_GROUP_LIMIT:
                    oldest = min(self.groups, key=lambda candidate: self.groups[candidate].deadline)
                    self.groups.pop(oldest).publish(oldest[0], qualified=False)
                group = self.groups[key] = DropPickupGroup()
            group.deadline = now + DROP_PICKUP_QUIET_SECONDS
            if group.ambiguous:
                if event is not None:
                    buffer_event(session[0], event)
                return
            if event is not None:
                group.callbacks.append(event)
            else:
                group.pickups.append(pickup)
            if len(group.callbacks) > 1 or len(group.pickups) > 1:
                group.ambiguous = True
                group.publish(session, qualified=False)

    def flush(self, session):
        with self.lock:
            now = time.monotonic()
            for key, group in tuple(self.groups.items()):
                if key[0] != session or group.deadline <= now:
                    del self.groups[key]
                    group.publish(key[0], qualified=key[0] == session and not group.ambiguous)


drop_pickups = DropPickups()


def shop_purchase_slots(data):
    if len(data) < 2:
        return None
    operation = data[1]
    if operation in (NPC_BUY, NPC_TOKEN_BUY) and len(data) >= 8:
        end = 5 + data[4]
        slots = tuple(data[5:end])
        quantity = int.from_bytes(data[end:end + 2], "little")
        tail = data[end + 2:]
        if operation == NPC_BUY and tail != bytes(4):
            return None
        if operation == NPC_TOKEN_BUY and (len(tail) != 8 or not BAG_START <= tail[1] < 0xFE or tail[1] in slots):
            return None
    elif operation == NPC_BUYBACK and len(data) == 6 and data[3] != 0xFF:
        slots, quantity = (data[2],), int.from_bytes(data[4:], "little")
    elif operation == ITEM_MALL_BUY and len(data) >= 10:
        end = 8 + data[7]
        if end + 2 > len(data):
            return None
        slots = tuple(data[8:end])
        quantity = int.from_bytes(data[end:end + 2], "little") or 1
        offset = end + 2
        for _ in slots:
            if offset + 4 > len(data):
                return None
            rent = VSRO_RENT_PAYLOAD_BYTES.get(int.from_bytes(data[offset:offset + 4], "little"))
            if rent is None:
                return None
            offset += 4 + rent
        if offset != len(data):
            return None
    else:
        return None
    if slots and quantity and len(set(slots)) == len(slots) and all(BAG_START <= slot < 0xFE for slot in slots):
        return slots, quantity


class ShopPurchases:
    def __init__(self):
        self.lock = threading.Lock()
        self.pending = ()

    def reset(self):
        with self.lock:
            self.pending = ()

    def capture(self, frame, data):
        if not isinstance(data, (bytes, bytearray)) or data[:1] != b"\x01":
            return
        destinations = shop_purchase_slots(data)
        session = item_watch_session(frame) if destinations is not None else None
        if session is None:
            if self.pending:
                self.reset()
            return
        slots, quantity = destinations
        now = time.monotonic()
        with self.lock:
            pending = tuple(entry for entry in self.pending if entry.session == session and entry.deadline > now)
            entry = ShopPurchase(session, slots, quantity, int(time.time()), now + SHOP_PURCHASE_READBACK_SECONDS)
            self.pending = (*pending[-(SHOP_PURCHASE_BUFFER - 1):], entry)

    def flush(self):
        pending = self.pending
        if not pending:
            return
        session = None if game_loading else item_watch_session(active_game_frame)
        now = time.monotonic()
        waiting, confirmed = [], []
        if session == pending[0].session and any(entry.deadline > now for entry in pending):
            bag = inventory_slots()
            for entry in pending:
                if entry.deadline > now:
                    item = self.readback(bag, entry)
                    if item is None:
                        waiting.append(entry)
                    else:
                        confirmed.append((entry.at, item))
        with self.lock:
            # A newer inventory reply may have invalidated this readback.
            if self.pending is not pending:
                return
            self.pending = tuple(waiting)
            for at, item in confirmed:
                record_item_acquisition(session, "item_purchase", *item, at=at)

    @staticmethod
    def readback(bag, entry):
        model = None
        total = 0
        names = set()
        for slot in entry.slots:
            item = bag[slot] if slot < len(bag) else None
            if not isinstance(item, dict):
                return None
            item_model_id = social_int(item.get("model"), 1, 2**32 - 1)
            quantity = social_int(item.get("quantity"), 1, 2**32 - 1)
            if item_model_id is None or quantity is None or (model is not None and item_model_id != model):
                return None
            model = item_model_id
            total += quantity
            if (name := social_label(item.get("name"))) is not None:
                names.add(name)
        if total < entry.quantity:
            return None
        name = item_model(model).get("name")
        if name is None and len(names) == 1:
            name = names.pop()
        if name is not None:
            return model, name


shop_purchases = ShopPurchases()


class ExchangeAcquisitions:
    def __init__(self):
        self.reset()

    def reset(self):
        self.session = None
        self.partner = None
        self.offer = ()
        self.incoming_gold = None
        self.outgoing_gold = 0
        self.own_reviewed = False
        self.partner_reviewed = False

    def capture(self, session, opcode, data, *, collect_items):
        if session != self.session or opcode in (EXCHANGE_ACCEPTED, EXCHANGE_STARTED):
            self.reset()
        if not collect_items:
            self.offer = ()
        if not isinstance(data, (bytes, bytearray)):
            self.reset()
            return (), None
        if ((opcode == EXCHANGE_ACCEPTED and len(data) == 5 and data[0] == 1)
                or (opcode == EXCHANGE_STARTED and len(data) == 4)):
            partner = int.from_bytes(data[-4:], "little")
            if partner:
                self.session, self.partner = session, partner
        elif self.session is None:
            return (), None
        elif opcode == EXCHANGE_OFFER and collect_items:
            if len(data) < 4:
                self.offer = ()
            elif int.from_bytes(data[:4], "little") == self.partner:
                self.offer = self.read_offer(data)
        elif opcode == 0xB034 and data[:2] == EXCHANGE_SELF_GOLD:
            self.outgoing_gold = self.read_gold(data[2:])
            self.own_reviewed = False
        elif opcode == EXCHANGE_GOLD_OFFER and data[:1] != b"\x01":
            self.incoming_gold = self.read_gold(data[1:]) if data[:1] == b"\x02" else None
            self.partner_reviewed = False
        elif opcode == EXCHANGE_PARTNER_CONFIRMED:
            self.partner_reviewed = not data
        elif opcode == EXCHANGE_SELF_CONFIRMED:
            self.own_reviewed = data == b"\x01"
        elif opcode in (EXCHANGE_COMPLETED, 0x3088, 0xB084):
            items = self.offer if opcode == EXCHANGE_COMPLETED and not data else ()
            gold = None
            if (opcode == EXCHANGE_COMPLETED and not data and self.own_reviewed and self.partner_reviewed
                    and self.incoming_gold is not None and self.outgoing_gold is not None):
                gold = self.incoming_gold - self.outgoing_gold
            self.reset()
            return items, gold
        return (), None

    @staticmethod
    def read_gold(data):
        if len(data) == 8:
            return social_int(int.from_bytes(data, "little"), 0, MAX_EXCHANGE_GOLD)

    @staticmethod
    def read_offer(data):
        if len(data) < 5 or data[4] > EXCHANGE_SLOTS:
            return ()
        offset = 5
        slots = set()
        items = {}
        for _ in range(data[4]):
            if offset >= len(data) or data[offset] >= EXCHANGE_SLOTS or data[offset] in slots:
                return ()
            slots.add(data[offset])
            read = read_vsro_item_record(data, offset + 1)
            if read is None:
                return ()
            offset, item = read
            if item["name"] is not None:
                items[item["model"]] = item["name"]
        return tuple(items.items()) if offset == len(data) else ()


exchange_acquisitions = ExchangeAcquisitions()


PREMIUM_OPCODE = 0x3206


class PremiumObserver:
    def __init__(self):
        self.reset()

    def reset(self):
        self.session = None
        self.observation = None

    def sample(self, session, config, me, locale):
        selected_session = (session if session[0][2] is not None and locale == VSRO
                            and reports_character(config, me, "premium_characters") else None)
        if self.session != selected_session:
            self.reset()
            self.session = selected_session
        return self.observation

    def capture(self, session, data):
        if self.session is None or self.session != session or not isinstance(data, (bytes, bytearray)):
            return
        if data[:2] != b"\x03\x01" or len(data) not in (14, 15):
            return
        model, period, quotas = struct.unpack_from("<III", data, 2)
        if not model or (len(data) == 14 and (period or quotas)) or (len(data) == 15 and data[14] not in (0, 1)):
            return
        if not period and not quotas and self.observation and self.observation["model"] != model:
            return
        native = optional_read("get_item", model)
        if isinstance(native, dict):
            # phBot's tid1..3 omit the leading item kind in native refs.
            kind = tuple(native.get(field) for field in ("tid1", "tid2", "tid3"))
            if None not in kind and kind != (3, 13, 4):
                return
        self.observation = {
            "game_session": game_session_id(session[1]), "observed_at": int(time.time()),
            "model": model, "name": social_label(native.get("name")) if isinstance(native, dict) else None,
            "period_seconds": period, "quota_seconds": (quotas >> 16) + (quotas & 0xFFFF),
            "paused": len(data) == 15 and data[14] == 1,
        }


premium = PremiumObserver()


PARTY_LOOT_OPCODE = 0x3068


def party_loot_enabled(config, me, locale):
    return (locale == VSRO and social_int(me.get("account_id"), 1, 2**63 - 1) is not None
            and matches(config.get("party_loot_characters"), me))


def party_loot_receipt(config, me, data):
    if not isinstance(data, (bytes, bytearray)) or len(data) not in (8, 9, 10):
        return None
    recipient_id, model = struct.unpack_from("<II", data)
    if not recipient_id or not model:
        return None
    party = optional_read("get_party")
    if not isinstance(party, dict):
        return None
    member = party.get(recipient_id)
    recipient = social_label(member.get("name")) if isinstance(member, dict) else None
    if recipient is None or recipient == me["name"]:
        return None
    # This notice reaches everyone except the recipient. Use the first configured
    # witness in the current party who can receive it, without merging equal items.
    members = {name for row in party.values() if isinstance(row, dict)
               and (name := social_label(row.get("name"))) is not None}
    members.add(me["name"])
    for witness in config["party_loot_characters"]:
        name = witness.get("name") if isinstance(witness, dict) else None
        if (not isinstance(name, str) or name == recipient or name not in members
                or witness.get("server") != me["server"] or not selected(config, witness)):
            continue
        if name != me["name"]:
            return None
        break
    else:
        return None

    item = item_model(model)
    kind = item.get("tid1")
    expected = {1: 9, 2: 8, 3: 10}.get(kind)
    if expected is not None and len(data) != expected:
        return None
    loot = {"recipient": recipient}
    if kind == 1:
        loot["plus"] = data[8]
        loot.update({key: item[key] for key in ("tid1", "tid2") if key in item})
    elif kind == 3:
        quantity = struct.unpack_from("<H", data, 8)[0]
        if not quantity:
            return None
        loot["quantity"] = quantity
    return {"label": item.get("name"), "amount": model, "party_loot": loot}


ENTITY_SPAWN, ENTITY_DESPAWN = 0x3015, 0x3016
ENTITY_GROUP_BEGIN, ENTITY_GROUP_END, ENTITY_GROUP_DATA = 0x3017, 0x3018, 0x3019
ENTITY_MOVE, ENTITY_STOP = 0xB021, 0xB023
ENTITY_STATE, ENTITY_SPEED, ENTITY_RIDE = 0x30BF, 0x30D0, 0xB0CB
ENTITY_EQUIP, ENTITY_UNEQUIP = 0x3038, 0x3039
SPAWN_SKILL_ZONE = 0xFFFFFFFF
PLAYER_MODELS = ("CHAR_CH_MAN_", "CHAR_CH_WOMAN_", "CHAR_EU_MAN_", "CHAR_EU_WOMAN_")
MAX_ENTITY_GROUP_BYTES, MAX_ENTITY_GROUP_ROWS, MAX_SPAWN_ACTORS = 262144, 1024, 512
SpawnPoint = namedtuple("SpawnPoint", "region x y")
SpawnLeg = namedtuple("SpawnLeg", "destination duration started")
SpawnMotion = namedtuple("SpawnMotion", "position speeds running leg")
SpawnPlayer = namedtuple("SpawnPlayer", "name guild gear mount life_state guildless")
SpawnGear = namedtuple("SpawnGear", "model slot avatar display")
UNKNOWN_SPAWN_MOTION = SpawnMotion(None, (None, None), None, None)


def spawn_gear_slot(native):
    kind, family = native.get("tid1"), native.get("tid2")
    if (kind, family) == (3, 4):
        return 7  # Arrows and bolts share the offhand slot.
    if kind != 1:
        return None
    subtype = native.get("tid3")
    if family in (1, 2, 3, 9, 10, 11) and social_int(subtype, 1, 6) is not None:
        return (0, 2, 1, 4, 3, 5)[subtype - 1]  # Armor type order differs from the slots.
    if family == 4 and social_int(subtype, 1, 2) is not None:
        return 7
    if family == 6:
        return 6
    if family == 7:
        return 8


def spawn_gear(model, native, plus, *, avatar):
    name = social_label(native.get("name"))
    display = {"model": model, "name": name, "level": native.get("level"),
               "degree": native.get("degree"), "plus": plus} if name is not None else None
    return SpawnGear(model, None if avatar else spawn_gear_slot(native), avatar, display)


class NativePacketReader:
    def __init__(self, data, offset):
        self.data = data
        self.offset = offset

    def take(self, size):
        start = self.offset
        self.offset += size
        if self.offset > len(self.data):
            raise ValueError("Incomplete native packet")
        return self.data[start:self.offset]

    def unpack(self, fmt):
        return struct.unpack("<" + fmt, self.take(struct.calcsize("<" + fmt)))

    def text(self, *, decode=False):
        size, = self.unpack("H")
        raw = self.take(size)
        if decode:
            encoding = optional_read("get_encoding")
            return raw.decode(encoding if isinstance(encoding, str) and encoding else "ascii")


COMBAT_CAST_START, COMBAT_CAST_RESOLVE = 0xB070, 0xB071
COMBAT_SELECT_RESULT = 0xB045
NO_MONSTER_SELECTION = (0, 0)
MAX_COMBAT_HP = 2**53 - 1
COMBAT_EVIDENCE_SECONDS = 60
COMBAT_EVIDENCE_CAST_LIMIT = 2048
COMBAT_EVIDENCE_ENCOUNTER_LIMIT = 64
COMBAT_ARCHIVE_BATCH = 16
CombatHit = namedtuple("CombatHit", "target kind amount fatal critical", defaults=(False,))
CombatCast = namedtuple("CombatCast", "id hits cancelled")


def read_combat_cast(opcode, data):
    """Decode one supported vSRO action result without retaining packet bytes."""
    reader = NativePacketReader(data, 0)
    try:
        result, = reader.unpack("B")
        if opcode == COMBAT_CAST_RESOLVE and result == 2:
            _, cast = reader.unpack("HI")
            if cast and reader.offset == len(data):
                return CombatCast(cast, None, True)
            return None
        if result != 1:
            return None
        if opcode == COMBAT_CAST_START:
            reader.take(10)  # Action kind, skill model and caster UID.
        elif opcode != COMBAT_CAST_RESOLVE:
            return None
        cast, _, flags = reader.unpack("IIB")
        if not cast or flags not in (0, 1, 2, 3, 8, 9):
            return None
        hits = None
        if flags & 1:
            hits_per_target, targets = reader.unpack("BB")
            hits = []
            for _ in range(targets):
                target, = reader.unpack("I")
                if not target:
                    return None
                for _ in range(hits_per_target):
                    raw_kind, = reader.unpack("B")
                    kind = raw_kind & 0x7F
                    amount = 0
                    critical = False
                    if kind in (0, 4, 5, 7):
                        packed, = reader.unpack("I")
                        amount = packed >> 8
                        critical = bool(packed & 0x02)
                        reader.take(18 if kind in (4, 5) else 4)  # Status and optional displacement, or wall vitals.
                    elif kind not in (2, 6, 8):
                        return None
                    hits.append(CombatHit(target, kind, amount, bool(raw_kind & 0x80), critical))
        if flags & 0x0A:
            reader.take(14)  # The caster's move is independent of each hit.
        if reader.offset == len(data):
            return CombatCast(cast, hits, False)
    except (ValueError, struct.error):
        return None


class CombatEvidence:
    """Observed direct player hits for the local diagnostic or private measurements."""

    def __init__(self, publish=False):
        self.publish = publish
        self.scope = None
        self.actor = None
        self.started = 0
        self.deadline = 0
        self.motion = None
        self.casts = {}
        self.counts = None
        self.encounters = []
        self.visible_encounters = {}
        self.selected_monster = None
        self.despawn_group = None
        self.unmatched_hits = 0
        self.omitted_hits = 0
        self.encounter_sequence = 0
        self.run = None
        self.archive_sequence = 0
        self.pending_encounters = {}
        self.rate_hits = deque()

    def bind(self, scope, actor, now):
        self.scope = scope
        self.actor = actor
        self.started = now
        self.deadline = now + COMBAT_EVIDENCE_SECONDS
        self.motion = None
        self.casts.clear()
        self.counts = dict(instant=0, delayed=0, hits=0, damage=0, unsupported=0, truncated=False)
        self.reset_rate(now)
        self.hit_metrics = dict(highest_hit=0, critical_hits=0, blocked_attacks=0)
        self.encounters.clear()
        self.visible_encounters.clear()
        self.selected_monster = None
        self.despawn_group = None
        self.unmatched_hits = 0
        self.omitted_hits = 0
        self.encounter_sequence = 0
        self.run = uuid.uuid4().hex if self.publish else None
        self.archive_sequence = 0
        self.pending_encounters = {}

    def current(self, scope, now):
        return scope == self.scope and self.actor is not None and (self.publish or now < self.deadline)

    def reset_rate(self, now):
        self.rate_started = now
        self.rate_start_damage = self.counts["damage"]
        self.rate_hits.clear()
        self.rate_damage_10s = 0

    def age_rate_hits(self, elapsed_ms):
        # Keep the half-open window (elapsed_ms - 10 seconds, elapsed_ms].
        while self.rate_hits and self.rate_hits[0][0] <= elapsed_ms - 10000:
            _, damage = self.rate_hits.popleft()
            self.rate_damage_10s -= damage

    def record_rate_hit(self, damage, now):
        elapsed_ms = max(0, int((now - self.rate_started) * 1000))
        self.age_rate_hits(elapsed_ms)
        if self.rate_hits and self.rate_hits[-1][0] == elapsed_ms:
            _, same_instant = self.rate_hits.pop()
            self.rate_hits.append((elapsed_ms, same_instant + damage))
        else:
            self.rate_hits.append((elapsed_ms, damage))
        self.rate_damage_10s += damage

    def snapshot(self, scope, *, include_hit_metrics=False, include_target=False, rate_at=None):
        if scope != self.scope or self.actor is None:
            return None
        encounters = [row.copy() for row in self.encounters]
        omitted = self.counts["hits"] - self.unmatched_hits - sum(row["hits"] for row in encounters)
        reading = {"hits": self.counts["hits"], "damage": self.counts["damage"], "unmatched_hits": self.unmatched_hits,
                   "omitted_hits": omitted, "encounters": encounters}
        if include_hit_metrics:
            reading["hit_metrics"] = self.hit_metrics.copy()
        if include_target and (target := self.target_snapshot()) is not None:
            reading["target"] = target
        if rate_at is not None:
            elapsed_ms = max(0, int((rate_at - self.rate_started) * 1000))
            self.age_rate_hits(elapsed_ms)
            reading["direct_rate_window"] = {
                "elapsed_ms": elapsed_ms, "login_damage": self.counts["damage"] - self.rate_start_damage,
                "damage_10s": self.rate_damage_10s,
            }
        return reading

    def capture_selection(self, scope, motion, opcode, data, now):
        if not self.current(scope, now) or not isinstance(data, (bytes, bytearray)):
            return
        self.set_motion(motion, now)
        if opcode == NPC_CLOSE_RESULT:
            if data[:1] == b"\x01":
                self.selected_monster = NO_MONSTER_SELECTION
            return
        self.selected_monster = None
        if data[:1] != b"\x01" or len(data) < 5:
            return
        uid, = struct.unpack_from("<I", data, 1)
        if uid == 0:
            self.selected_monster = NO_MONSTER_SELECTION
            return
        monsters = optional_read("get_monsters")
        if isinstance(monsters, dict):
            monster = monsters.get(uid)
            if monster is None:
                self.selected_monster = NO_MONSTER_SELECTION
            elif isinstance(monster, dict) and (model := social_int(monster.get("model"), 1, 2**32 - 1)) is not None:
                self.selected_monster = uid, model

    def target_snapshot(self):
        selection = self.selected_monster
        if selection is None:
            return None
        if selection == NO_MONSTER_SELECTION:
            return {"state": "none"}
        uid, model = selection
        monsters = optional_read("get_monsters")
        if not isinstance(monsters, dict):
            return None
        monster = monsters.get(uid)
        native_model = social_int(monster.get("model"), 1, 2**32 - 1) if isinstance(monster, dict) else None
        if monster is None or (native_model is not None and native_model != model):
            self.selected_monster = NO_MONSTER_SELECTION
            return {"state": "none"}
        if native_model is None:
            return None
        hp = social_int(monster.get("hp"), 0, MAX_COMBAT_HP)
        maximum = social_int(monster.get("max_hp"), 1, MAX_COMBAT_HP)
        if hp is not None and maximum is not None and hp > maximum:
            hp = None
        return {"state": "monster", "model": model, "name": social_label(monster.get("name")),
                "hp": hp, "max_hp": maximum}

    def seal(self, encounter, outcome, end_ms):
        if encounter["outcome"] is not None:
            return
        encounter.update(outcome=outcome, end_ms=end_ms)
        if self.publish:
            self.archive_sequence += 1
            self.pending_encounters[self.archive_sequence] = encounter.copy()

    def end_encounter(self, uid, outcome, now):
        if self.selected_monster is not None and self.selected_monster[0] == uid:
            self.selected_monster = NO_MONSTER_SELECTION
        encounter = self.visible_encounters.pop(uid, None)
        if encounter is not None:
            self.seal(encounter, outcome, round((now - self.started) * 1000))

    def end_visible(self, outcome, now):
        for uid in tuple(self.visible_encounters):
            self.end_encounter(uid, outcome, now)

    def set_motion(self, motion, now):
        if self.motion != motion:
            self.casts.clear()
            self.end_visible("scene_changed", now)
            self.selected_monster = None
            self.despawn_group = None
            self.motion = motion

    def observe_encounters(self, hits, now):
        if not hits:
            return
        native = optional_read("get_monsters")
        if not isinstance(native, dict):
            self.unmatched_hits += len(hits)
            return
        for uid in self.visible_encounters.keys() - native.keys():
            self.end_encounter(uid, "left_view", now)
        by_target = {}
        for hit in hits:
            by_target.setdefault(hit.target, []).append(hit)

        elapsed_ms = round((now - self.started) * 1000)
        for uid, target_hits in by_target.items():
            monster = native.get(uid)
            model = social_int(monster.get("model"), 1, 2**32 - 1) if isinstance(monster, dict) else None
            if model is None:
                self.unmatched_hits += len(target_hits)
                continue
            encounter = self.visible_encounters.get(uid)
            if encounter is not None and encounter["model"] != model:
                self.end_encounter(uid, "model_changed", now)
                encounter = None
            if encounter is None:
                if len(self.encounters) >= COMBAT_EVIDENCE_ENCOUNTER_LIMIT:
                    if not self.publish:
                        self.omitted_hits += len(target_hits)
                        continue
                    self.encounters.pop(0)
                encounter = dict(model=model, first_hit_ms=elapsed_ms, last_hit_ms=elapsed_ms, end_ms=None,
                                 hits=0, damage=0, outcome=None)
                if self.publish:
                    self.encounter_sequence += 1
                    encounter.update(id=self.encounter_sequence, name=social_label(monster.get("name")))
                self.encounters.append(encounter)
                self.visible_encounters[uid] = encounter
            if encounter["outcome"] is not None:
                # Wait for a native departure or a new identity before reusing a UID.
                self.unmatched_hits += len(target_hits)
                continue
            encounter["hits"] += len(target_hits)
            encounter["damage"] += sum(hit.amount for hit in target_hits)
            encounter["last_hit_ms"] = elapsed_ms
            if any(hit.fatal for hit in target_hits):
                self.seal(encounter, "fatal_hit", elapsed_ms)

    def observe_departures(self, scope, motion, opcode, data, now):
        if not self.current(scope, now) or not isinstance(data, (bytes, bytearray)):
            return
        self.set_motion(motion, now)
        if opcode == ENTITY_DESPAWN and len(data) == 4:
            self.end_encounter(int.from_bytes(data, "little"), "despawned", now)
        elif opcode == ENTITY_GROUP_BEGIN:
            count = int.from_bytes(data[1:], "little") if data[:1] == b"\x02" and len(data) == 3 else 0
            self.despawn_group = ((count, bytearray())
                                  if self.despawn_group is None and 0 < count <= MAX_ENTITY_GROUP_ROWS else None)
        elif opcode == ENTITY_GROUP_DATA and self.despawn_group is not None:
            count, payload = self.despawn_group
            if len(payload) + len(data) <= count * 4:
                payload.extend(data)
            else:
                self.despawn_group = None
        elif opcode == ENTITY_GROUP_END and self.despawn_group is not None:
            count, payload = self.despawn_group
            self.despawn_group = None
            if not data and len(payload) == count * 4:
                for uid, in struct.iter_unpack("<I", payload):
                    self.end_encounter(uid, "despawned", now)

    def capture(self, scope, motion, opcode, data, now):
        if not self.current(scope, now) or not isinstance(data, (bytes, bytearray)):
            return
        self.set_motion(motion, now)
        start = opcode == COMBAT_CAST_START
        if start:
            if len(data) < 15 or data[0] != 1 or int.from_bytes(data[7:11], "little") != self.actor:
                return
            cast_id = int.from_bytes(data[11:15], "little")
            if cast_id in self.casts:
                return
            if len(self.casts) >= COMBAT_EVIDENCE_CAST_LIMIT:
                if not self.publish:
                    self.counts["truncated"] = True
                    return
                self.casts.pop(next(iter(self.casts)))
        else:
            if len(data) < 5 or data[0] not in (1, 2):
                return
            offset = 1 if data[0] == 1 else 3
            if len(data) < offset + 4:
                return
            cast_id = int.from_bytes(data[offset:offset + 4], "little")
            if self.casts.get(cast_id) != "pending":
                return
        cast = read_combat_cast(opcode, data)
        self.casts[cast_id] = "resolved"
        if cast is None:
            self.counts["unsupported"] += 1
        elif start and not cast.cancelled and cast.hits is None:
            self.casts[cast_id] = "pending"
        elif cast.hits is not None:
            self.counts["instant" if start else "delayed"] += 1
            damage_hits = [hit for hit in cast.hits if hit.kind in (0, 4, 5) and hit.amount]
            self.counts["hits"] += len(damage_hits)
            damage = sum(hit.amount for hit in damage_hits)
            self.counts["damage"] += damage
            if self.publish and damage:
                self.record_rate_hit(damage, now)
            self.hit_metrics["blocked_attacks"] += sum(hit.kind == 2 for hit in cast.hits)
            self.hit_metrics["critical_hits"] += sum(hit.critical for hit in damage_hits)
            if damage_hits:
                self.hit_metrics["highest_hit"] = max(self.hit_metrics["highest_hit"], max(hit.amount for hit in damage_hits))
            self.observe_encounters(damage_hits, now)

    def tick(self, config, frame, now):
        if self.publish and frame is None and config:
            self.end_visible("login_changed", now)
            self.actor = self.despawn_group = None
            self.selected_monster = None
            self.casts.clear()
            return
        reporter = {"server": frame[0][0], "name": frame[0][1]} if frame is not None else None
        allowed = False
        if config and reporter is not None:
            if self.publish:
                allowed = combat_damage_enabled(config, reporter)
            else:
                allowed = selected(config, reporter) and matches(config.get("combat_evidence_characters"), reporter)
        if not allowed:
            self.scope = self.actor = None
            self.selected_monster = None
            return
        scope = (frame[0], game_epoch)
        if scope != self.scope or self.publish and self.actor is None:
            me = optional_read("get_character_data")
            if not isinstance(me, dict):
                return
            actor = social_int(me.get("player_id"), 1, 2**32 - 1)
            account = social_int(me.get("account_id"), 1, 2**63 - 1)
            if (actor is None or native_pick_locale(me) != VSRO
                    or self.publish and account is None
                    or (me.get("server"), me.get("name"), account) != frame[0][:3]):
                return
            if self.publish and self.scope is not None and self.scope[0] == scope[0]:
                self.end_visible("login_changed", now)
                self.casts.clear()
                self.despawn_group = None
                self.selected_monster = None
                self.scope, self.actor = scope, actor
                self.reset_rate(now)
            else:
                self.bind(scope, actor, now)
        if self.actor is None:
            return
        if self.publish or now < self.deadline:
            self.set_motion(gold_location_epoch, now)
            return
        self.actor = None
        self.casts.clear()
        self.end_visible("sample_ended", self.deadline)
        self.despawn_group = None
        result = {"totals": self.counts, "hit_metrics": self.hit_metrics, "monsters": self.encounters, "unmatched_hits": self.unmatched_hits,
                  "omitted_hits": self.omitted_hits}
        log("Sroster: " + publisher_text("combat_evidence", PUBLISHER_LOCALE) + " " + json.dumps(result))


combat_evidence = CombatEvidence()
combat_damage = CombatEvidence(publish=True)


def combat_damage_enabled(config, me):
    return (reports_character(config, me, "combat_damage_characters")
            and reports_character(config, me, "live_measurement_characters"))


class CombatPublisher:
    def __init__(self):
        self.frame = None
        self.archive_frame = None
        self.hit_metrics_frame = None
        self.target_frame = None
        self.direct_dps_frame = None
        self.worker = None
        self.last = None
        self.next_refresh = 0
        self.retry_after = 0
        self.sequence = 0

    def tick(self, config, now):
        frame = self.frame
        if (frame is None or frame != active_game_frame or frame != last_confirmed_game_frame
                or now < self.retry_after or (self.worker and self.worker.is_alive())):
            return
        scope, at = frame
        direct_dps = frame == self.direct_dps_frame
        reading = combat_damage.snapshot((scope, game_epoch), include_hit_metrics=frame == self.hit_metrics_frame,
                                         include_target=frame == self.target_frame, rate_at=now if direct_dps else None)
        if reading is None:
            return
        session = game_session_id(game_epoch)
        identity = frame, session, {key: value for key, value in reading.items() if key != "direct_rate_window"}
        archived = []
        if frame == self.archive_frame and combat_damage.run is not None:
            archived = [dict(sequence=sequence, encounter=row)
                        for sequence, row in islice(combat_damage.pending_encounters.items(), COMBAT_ARCHIVE_BATCH)]
        if not archived and identity == self.last and now < self.next_refresh:
            return
        self.last = identity
        self.next_refresh = now + (1 if direct_dps else 3)
        self.sequence += 1
        body = dict(server=scope[0], name=scope[1], at=at, game_session=session, observed_at=int(time.time()),
                    sequence=self.sequence, reading=reading)
        if archived:
            body["archive"] = dict(run=combat_damage.run, rows=archived)
        self.worker = threading.Thread(target=self.send, args=(config, body, scope[-1]), daemon=True)
        self.worker.start()

    def send(self, config, body, credential):
        try:
            post(config, body, "telemetry/combat", credential)
        except error.HTTPError as exc:
            self.retry_after = time.monotonic() + {404: 30, 409: 0}.get(exc.code, 2)
            self.last = None
            exc.close()
        except (OSError, ValueError):
            self.retry_after = time.monotonic() + 2
            self.last = None
        else:
            archive = body.get("archive")
            pending = combat_damage.pending_encounters
            if archive and archive["run"] == combat_damage.run:
                for row in archive["rows"]:
                    pending.pop(row["sequence"], None)


combat_publisher = CombatPublisher()


PARTY_MATCHED, PARTY_CREATED, PARTY_UPDATED = 0x3065, 0x3865, 0x3864
PARTY_OBSERVATION_OPCODES = (PARTY_MATCHED, PARTY_CREATED, PARTY_UPDATED)
PARTY_OPTIONS, PARTY_MEMBER_LIST = 0x01, 0x02
PARTY_MEMBER_NAME, PARTY_MEMBER_VITALS, PARTY_MEMBER_ID, PARTY_MEMBER_POSITION = 0x01, 0x04, 0x10, 0x20
PARTY_MEMBER_LIMIT = 32
PartyPacketMember = namedtuple("PartyPacketMember", "name region hp mp")


def read_party_member(reader, expected_id=None):
    flags, = reader.unpack("B")
    member_id = reader.unpack("I")[0] if flags & PARTY_MEMBER_ID else expected_id
    if not member_id or (expected_id is not None and member_id != expected_id):
        raise ValueError("Invalid native party member ID.")
    name = None
    if flags & PARTY_MEMBER_NAME:
        name = social_label(reader.text(decode=True))
        if name is None:
            raise ValueError("Invalid native party member name.")
        reader.take(4)  # Character model.
    reader.take(bool(flags & 0x02))  # Level.
    hp, mp = None, None
    if flags & PARTY_MEMBER_VITALS:
        vitals, = reader.unpack("B")
        hp, mp = social_int(vitals & 0x0F, 0, 10), social_int(vitals >> 4, 0, 10)
    region = None
    if flags & PARTY_MEMBER_POSITION:
        region, = reader.unpack("H")
        # Skip X, Z, Y (signed shorts outdoors or signed ints in cave regions), world and layer.
        reader.take(16 if region & 0x8000 else 10)
    if flags & 0x40:
        reader.text()  # Guild.
    reader.take(bool(flags & 0x80) + 8 * bool(flags & 0x08))  # Job state and two masteries.
    return flags, member_id, PartyPacketMember(name, region, hp, mp)


def read_party_snapshot(reader):
    header, party_id = reader.unpack("BI")
    if header not in (PARTY_OPTIONS, PARTY_MEMBER_LIST, PARTY_OPTIONS | PARTY_MEMBER_LIST, 0xFF) or not party_id:
        raise ValueError("Unsupported native party snapshot.")
    leader = None
    if header & PARTY_OPTIONS:
        leader, _ = reader.unpack("IB")
    if not (header & PARTY_MEMBER_LIST):
        return header, party_id, leader, None
    count, = reader.unpack("B")
    if count > PARTY_MEMBER_LIMIT:
        raise ValueError("Too many native party members.")
    rows = {}
    for _ in range(count):
        _, member_id, member = read_party_member(reader)
        if member.name is None or member_id in rows:
            raise ValueError("Invalid native party membership.")
        rows[member_id] = member
    return header, party_id, leader, rows


PartyPacketRoster = namedtuple("PartyPacketRoster", "session party_id leader members")


class PartyObservation:
    def __init__(self):
        self.record = None
        self.revision_epoch = 0
        self.formation_epoch = 0

    def reset(self):
        self.record = None
        self.revision_epoch += 1

    def formed(self):
        self.formation_epoch += 1
        self.reset()

    def match_members(self, session, roster):
        record = self.record
        if session is None or record is None or record.session != session or not isinstance(roster, dict):
            return {}, None
        members = {}
        leader = None
        for member_id, row in roster.items():
            observed = record.members.get(member_id)
            if observed is not None and isinstance(row, dict) and social_label(row.get("name")) == observed.name:
                members[id(row)] = member_id, observed
                if member_id == record.leader:
                    leader = member_id
        return members, leader if len(members) == len(roster) else None

    def capture(self, session, reporter, opcode, data):
        if not isinstance(data, (bytes, bytearray)) or len(data) > 16_384:
            return
        if opcode == PARTY_CREATED:
            self.formed()
            return
        if opcode == PARTY_UPDATED and data[:1] == b"\x01":
            self.reset()
            return
        record = self.record
        if record is None or record.session != session:
            record = PartyPacketRoster(session, None, None, {})
        party_id, leader, rows = record.party_id, record.leader, record.members.copy()
        reader = NativePacketReader(data, 0)
        try:
            if opcode == PARTY_MATCHED:
                header, party_id, packet_leader, packet_rows = read_party_snapshot(reader)
                same_party = party_id == record.party_id
                if packet_rows is not None:
                    rows = packet_rows
                elif not same_party:
                    rows = {}
                if header & PARTY_OPTIONS:
                    leader = packet_leader if packet_leader and (packet_rows is None or packet_leader in rows) else None
                else:
                    prior = record.members.get(leader)
                    current = rows.get(leader)
                    if not same_party or current is None or (prior is not None and prior.name != current.name):
                        leader = None
            else:
                kind, = reader.unpack("B")
                if kind == 2:  # Joined member snapshot.
                    _, member_id, member = read_party_member(reader)
                    if member.name is None or (len(rows) >= PARTY_MEMBER_LIMIT and member_id not in rows):
                        raise ValueError("Invalid native party join.")
                    if member_id == leader and member_id in rows and rows[member_id].name != member.name:
                        leader = None
                    rows[member_id] = member
                elif kind == 3:
                    member_id, _ = reader.unpack("IB")
                    removed = rows.pop(member_id, None)
                    if removed is not None and removed.name == reporter:
                        self.reset()
                        return
                    if member_id == leader:
                        leader = None
                elif kind == 6 and len(data) >= 6 and data[5] & (PARTY_MEMBER_NAME | PARTY_MEMBER_POSITION | PARTY_MEMBER_VITALS):
                    expected_id, = reader.unpack("I")
                    flags, member_id, current = read_party_member(reader, expected_id)
                    prior = rows.get(member_id)
                    name = current.name
                    if name is None:
                        party = optional_read("get_party")
                        member = party.get(member_id) if isinstance(party, dict) else None
                        name = prior.name if prior is not None else None
                        if isinstance(member, dict):
                            name = social_label(member.get("name"))
                        if prior is not None and name != prior.name:
                            del rows[member_id]
                            if member_id == leader:
                                leader = None
                            name = None
                    if name is not None and (member_id in rows or len(rows) < PARTY_MEMBER_LIMIT):
                        if prior is None or prior.name != name:
                            if prior is not None and member_id == leader:
                                leader = None
                            prior = PartyPacketMember(name, None, None, None)
                        rows[member_id] = PartyPacketMember(
                            name, current.region if flags & PARTY_MEMBER_POSITION else prior.region,
                            current.hp if flags & PARTY_MEMBER_VITALS else prior.hp,
                            current.mp if flags & PARTY_MEMBER_VITALS else prior.mp,
                        )
                elif kind == 9:
                    leader, = reader.unpack("I")
                    if not leader:
                        raise ValueError("Invalid native party leader.")
                else:
                    return
            if reader.offset != len(data):
                raise ValueError("Trailing native party data.")
        except (ValueError, struct.error, LookupError):
            self.reset()
        else:
            if opcode == PARTY_MATCHED and party_id != record.party_id:
                self.formed()
            self.record = PartyPacketRoster(session, party_id, leader, rows)


party_observation = PartyObservation()


class PlayerSpawnReader(NativePacketReader):
    def gear(self, *, avatars=False):
        size, count = self.unpack("BB")
        if not size or count > min(size, 5 if avatars else 9):
            raise ValueError("Unsupported equipment layout")
        items = []
        wearing_job_suit = False
        for _ in range(count):
            model, = self.unpack("I")
            native = native_model_record(game_epoch, "get_item", model) if model else None
            if not isinstance(native, dict):
                raise ValueError("Unknown spawn equipment model")
            kind, family = native.get("tid1"), native.get("tid2")
            if avatars and (kind != 1 or family not in AVATAR_ITEM_FAMILIES):
                raise ValueError("Unsupported avatar layout")
            if kind not in (1, 3) or (kind == 3 and family != 4):
                raise ValueError("Unsupported worn item layout")
            plus = self.unpack("B")[0] if kind == 1 else None
            wearing_job_suit |= kind == 1 and family == 7
            items.append(spawn_gear(model, native, plus, avatar=avatars))
        return items, wearing_job_suit


def spawn_point(region, local_x, local_y):
    if not region or not math.isfinite(local_x) or not math.isfinite(local_y):
        return None
    column, row = region & 255, region >> 8
    if region & 0x8000:
        # phBot anchors cave coordinates on the two region bytes, at 128.
        x = (column - 128) * 192 + local_x / 10
        y = (row - 128) * 192 + local_y / 10
        if abs(x) <= 1_000_000 and abs(y) <= 1_000_000:
            return SpawnPoint(region, x, y)
    elif 0 <= local_x < 1920 and 0 <= local_y < 1920:
        x = (column - 135) * 192 + local_x / 10
        y = (row - 92) * 192 + local_y / 10
        if outdoor_map_region(x, y) == region:
            return SpawnPoint(region, x, y)


def spawn_destination(reader):
    region, = reader.unpack("H")
    local_x, _, local_y = reader.unpack("iii" if region & 0x8000 else "hhh")
    # Cave destination coordinates need a matching move-source calibration.
    return None if region & 0x8000 else spawn_point(region, local_x, local_y)


def start_spawn_leg(origin, destination, speed, now):
    if origin is None or destination is None or speed is None or (origin.region | destination.region) & 0x8000:
        return None
    if (abs((origin.region & 255) - (destination.region & 255)) > 1
            or abs((origin.region >> 8) - (destination.region >> 8)) > 1):
        return None
    duration = math.hypot(destination.x - origin.x, destination.y - origin.y) / speed
    return SpawnLeg(destination, duration, now)


def current_spawn_point(motion, now):
    start, leg = motion.position, motion.leg
    if leg is None:
        return start
    elapsed = max(0, now - leg.started)
    if elapsed >= leg.duration:
        return leg.destination
    fraction = elapsed / leg.duration
    x = start.x + (leg.destination.x - start.x) * fraction
    y = start.y + (leg.destination.y - start.y) * fraction
    if (region := outdoor_map_region(x, y)) is not None:
        return SpawnPoint(region, x, y)


def spawn_speeds(walk, run):
    return tuple(speed / 10 if math.isfinite(speed) and speed > 0 else None for speed in (walk, run))


def current_spawn_speed(motion):
    if motion.running in (0, 1):
        return motion.speeds[motion.running]


def spawn_motion(reader, now, buff_uses_creator):
    uid, region, local_x, _, local_y, _, has_destination, running = reader.unpack("IHfffHBB")
    if not uid or not region or has_destination not in (0, 1):
        raise ValueError("Unsupported mover header")
    destination = None
    if has_destination:
        destination = spawn_destination(reader)
        moving = True
    else:
        command, _ = reader.unpack("BH")
        moving = bool(command & 1)
    life_state, _, _, _ = reader.unpack("BBBB")
    walk, run, _ = reader.unpack("fff")
    speeds = spawn_speeds(walk, run)
    count, = reader.unpack("B")
    for _ in range(count):
        skill, _ = reader.unpack("II")
        creator = buff_uses_creator(skill)
        if creator is None:
            raise ValueError("Unknown inline buff layout")
        if creator and reader.unpack("B")[0] not in (0, 1):
            raise ValueError("Invalid inline buff creator flag")
    point = spawn_point(region, local_x, local_y)
    motion = SpawnMotion(point, speeds, running, None)
    leg = start_spawn_leg(point, destination, current_spawn_speed(motion), now)
    return uid, motion._replace(position=point if not moving or leg is not None else None, leg=leg), life_state


def read_spawn_move(data):
    reader = PlayerSpawnReader(data, 4)
    try:
        kind, = reader.unpack("B")
        if kind == 1:
            destination = spawn_destination(reader)
            moving = True
        elif kind == 0:
            command, _ = reader.unpack("BH")
            destination = None
            moving = bool(command & 1)
        else:
            return None
        flag, = reader.unpack("B")
        source = None
        if flag == 1:
            region, = reader.unpack("H")
            if region & 0x8000:
                reader.take(12)
            else:
                x, height, y = reader.unpack("HfH")
                if math.isfinite(height):
                    source = spawn_point(region, x / 10, y / 10)
        elif flag != 0 or kind == 0:
            return None
        if reader.offset == len(data):
            return moving, destination, flag, source
    except (ValueError, struct.error):
        return None


def skip_spawn_flags(reader, allowed):
    flags, = reader.unpack("B")
    if flags & ~allowed:
        raise ValueError("Unsupported actor spawn flags")
    if flags & 1:
        reader.text()
    if flags & 2:
        count, = reader.unpack("B")
        reader.take(count)
    if flags & 4:
        reader.take(5)


def read_cos_spawn(reader, now, buff_uses_creator, subtype):
    uid, motion, _ = spawn_motion(reader, now, buff_uses_creator)
    skip_spawn_flags(reader, 3)
    if subtype in (3, 4):
        reader.text()  # Pet name.
    if 2 <= subtype <= 6:
        reader.text()  # Owner name.
    if 2 <= subtype <= 5:
        reader.take(1)  # Owner job.
    if subtype in (2, 3, 5):
        reader.take(1)  # Owner PvP state.
    if subtype == 5:
        reader.take(4)  # Guild ID.
    if subtype != 1:
        reader.take(4)  # Owner UID.
    return uid, motion


def read_npc_spawn(reader, now, buff_uses_creator, layout):
    _, family, subtype = layout
    if family == 3:
        uid, motion = read_cos_spawn(reader, now, buff_uses_creator, subtype)
        return uid, motion if subtype in (1, 2) else None
    if family == 5:
        reader.take(10)  # Fortress structure HP, event structure ID and state.
    uid, _, _ = spawn_motion(reader, now, buff_uses_creator)
    skip_spawn_flags(reader, 7 if family == 2 else 2)
    if family == 1:
        reader.take(2 if subtype in (2, 3) else 1)  # Rarity and optional job appearance.
    elif family == 4:
        reader.take(4)  # Fortress COS guild ID.
        reader.text()
    return uid, None


def static_spawn_id(reader):
    uid, region, x, height, y, _ = reader.unpack("IHfffH")
    if not uid or not region or not all(map(math.isfinite, (x, height, y))):
        raise ValueError("Invalid static spawn position")
    return uid


def skip_portal_spawn(reader):
    uid = static_spawn_id(reader)
    _, store, _, kind = reader.unpack("BBBB")
    if kind == 1:
        reader.take(8)  # Regular gate's two native words.
    elif kind == 6:
        reader.text()  # Dimensional portal owner.
        reader.take(4)
    elif kind != 0:
        raise ValueError("Unknown portal spawn kind")
    if store == 1:
        reader.take(5)  # Event store suffix.
    return uid


def skip_drop_spawn(reader, item):
    kind = social_int(item.get("tid1"), 1, 3) if isinstance(item, dict) else None
    if kind is None or not valid_label(item.get("servername"), 128):
        raise ValueError("Unknown drop model")
    if kind == 1:
        reader.take(1)  # Enhancement.
    elif kind == 3:
        family = social_int(item.get("tid2"), 0, 255)
        subtype = social_int(item.get("tid3"), 0, 255)
        if family is None or subtype is None:
            raise ValueError("Unknown drop layout")
        if (family, subtype) == (5, 0):
            reader.take(4)  # Gold amount.
        elif family in (8, 9):
            reader.text()  # Trade or quest owner's name.
    uid = static_spawn_id(reader)
    has_owner, = reader.unpack("B")
    if has_owner not in (0, 1):
        raise ValueError("Invalid drop spawn owner flag")
    if has_owner:
        reader.take(4)  # Owner's native join ID.
    reader.take(1)  # Rarity.
    return uid


def skip_player_mask(reader, observer):
    flag, = reader.unpack("B")
    if flag == 0:
        return
    if flag != 1:
        raise ValueError("Unsupported player mask flag")
    model, = reader.unpack("I")
    native = native_model_record(game_epoch, "get_monster", model) if model else None
    code = native.get("servername") if isinstance(native, dict) else None
    if not isinstance(code, str):
        raise ValueError("Unknown player mask model")
    layout = observer.actor_layout(model, code)
    if layout is None and not code.startswith(PLAYER_MODELS):
        raise ValueError("Unknown player mask layout")
    if layout is None or layout[0] == 1:
        _, count = reader.unpack("BB")  # Clone scale and appearance item count.
        reader.take(4 * count)


def read_spawn_record(data, offset, now, observer, *, group=False):
    reader = PlayerSpawnReader(data, offset)
    try:
        model, = reader.unpack("I")
        if not model:
            return None
        if model == SPAWN_SKILL_ZONE:
            if not group:
                return None
            reader.take(6)  # Native zone descriptor and skill reference ID.
            uid = static_spawn_id(reader)
            return reader.offset, uid, None, None
        native = native_model_record(game_epoch, "get_monster", model)
        if native is None and group:
            item = native_model_record(game_epoch, "get_item", model)
            if observer.is_portal_model(model):
                if item is not None:
                    return None  # Both widths are plausible for an overlapping native model ID.
                uid = skip_portal_spawn(reader)
            else:
                uid = skip_drop_spawn(reader, item)
            return reader.offset, uid, None, None
        code = native.get("servername") if isinstance(native, dict) else None
        if not isinstance(code, str):
            return None
        if code.startswith(("COS_C_", "COS_T_")):
            subtype = 2 if code.startswith("COS_T_") else 1
            uid, motion = read_cos_spawn(reader, now, observer.buff_uses_creator, subtype)
            return reader.offset, uid, None, motion
        if not code.startswith(PLAYER_MODELS):
            layout = observer.actor_layout(model, code)
            if layout is None:
                return None
            if layout[0] == 2:
                if not group:
                    return None
                uid, motion = read_npc_spawn(reader, now, observer.buff_uses_creator, layout)
                return reader.offset, uid, None, motion
        reader.take(4)  # Scale, title, cape and automatic EXP investment.
        gear, in_job = reader.gear()
        avatars, _ = reader.gear(avatars=True)
        skip_player_mask(reader, observer)
        uid, motion, life_state = spawn_motion(reader, now, observer.buff_uses_creator)
        name = social_label(reader.text(decode=True))
        _, _, _, riding, _ = reader.unpack("BBBBB")
        mount = reader.unpack("I")[0] if riding == 1 else None
        if riding not in (0, 1) or mount in (0, uid):
            return None
        _, interaction, _ = reader.unpack("BBB")
        guild_name = reader.text(decode=True)
        guild = social_label(guild_name)
        guildless = False
        if not in_job:
            guild_id, = reader.unpack("I")
            guildless = guild_name == "" and guild_id == 0
            # Nickname, crest/union fields and flags.
            reader.text()
            reader.take(14)
        if interaction == 4:
            reader.text()
            reader.take(4)
        reader.take(2)  # Timer and team.
        if name is None:
            return None
        return reader.offset, uid, SpawnPlayer(name, guild, gear + avatars, mount, life_state, guildless), motion
    except (ValueError, struct.error, LookupError, TypeError):
        return None


class NearbySpawns:
    def __init__(self):
        self.reset()

    def reset(self):
        self.enabled = None
        self.reporter = None
        self.config = {}
        self.clear_observations()

    def clear_observations(self):
        self.spawn_layouts = None
        self.players = {}
        self.player_motion = {}
        self.vehicle_motion = {}
        self.riders = {}
        self.group = None
        self.observed = False

    def arm(self, config):
        self.config = config if isinstance(config, dict) else {}
        self.enabled = any_reporters_allowed(self.config, "nearby_spawn_characters")
        if not self.enabled:
            self.reporter = None
            self.clear_observations()
        elif self.reporter is not None and self.spawn_layouts is not None:
            self.spawn_layouts = read_spawn_layouts(self.config, self.reporter[0])

    def native_layouts(self):
        if self.spawn_layouts is None:
            self.spawn_layouts = read_spawn_layouts(self.config, self.reporter[0])
        return self.spawn_layouts

    def buff_uses_creator(self, skill):
        skills, _, _ = self.native_layouts()
        layout = skills.get(skill)
        if layout is not None:
            native = native_model_record(game_epoch, "get_skill", skill)
            if isinstance(native, dict) and native.get("servername") == layout[0]:
                return layout[1]

    def actor_layout(self, model, code):
        _, actors, _ = self.native_layouts()
        layout = actors.get(model)
        if layout is not None and layout[0] == code:
            return layout[1]

    def is_portal_model(self, model):
        _, _, portals = self.native_layouts()
        return model in portals

    def target(self, me):
        if (me.get("server") and me.get("name") and native_pick_locale(me) == VSRO
                and reports_character(self.config, me, "nearby_spawn_characters")):
            return (me.get("server"), me.get("name"), me.get("account_id"), game_epoch)

    def snapshot(self, config, me, *, positions_only=False):
        if not isinstance(config, dict):
            return None
        self.arm(config)
        current = self.target(me)
        if self.reporter is not None and self.reporter != current:
            self.reporter = current
            self.clear_observations()
        if self.observed and current is not None:
            now = time.monotonic()
            region = social_region(me.get("region"))
            rows = {}
            for uid, player in self.players.copy().items():
                row = {"name": player.name, "_spawn_life_state": player.life_state}
                if not positions_only:
                    row.update(guild=player.guild, _spawn_guildless=player.guildless,
                               _spawn_job_suit=any(piece.slot == JOB_SLOT for piece in player.gear),
                               items=[piece.display for piece in player.gear if piece.display is not None])
                motion = self.active_motion(uid, player)
                position = current_spawn_point(motion, now)
                if position is not None and (position.region < 0x8000 or position.region == region):
                    row.update(position._asdict())
                    if motion.leg is not None:
                        row["_spawn_position_estimated"] = True
                rows[uid] = row
            return rows

    def active_motion(self, uid, player):
        if player.mount is None:
            return self.player_motion.get(uid, UNKNOWN_SPAWN_MOTION)
        if self.riders.get(player.mount) == uid:
            return self.vehicle_motion.get(player.mount, UNKNOWN_SPAWN_MOTION)
        return UNKNOWN_SPAWN_MOTION

    def unlink(self, uid, mount):
        if self.riders.get(mount) == uid:
            self.riders.pop(mount)

    def forget(self, uid):
        player = self.players.pop(uid, None)
        if player is not None:
            self.unlink(uid, player.mount)
            self.player_motion.pop(uid, None)
        self.vehicle_motion.pop(uid, None)
        self.riders.pop(uid, None)

    def remember_vehicle(self, uid, motion):
        self.vehicle_motion.pop(uid, None)
        if len(self.vehicle_motion) >= MAX_SPAWN_ACTORS:
            self.vehicle_motion.pop(next(iter(self.vehicle_motion)))
        self.vehicle_motion[uid] = motion

    def remember(self, uid, player, motion):
        if player is None:
            if uid not in self.players:
                self.remember_vehicle(uid, motion)
            return
        self.forget(uid)
        if len(self.players) >= MAX_SPAWN_ACTORS:
            self.forget(next(iter(self.players)))
        self.players[uid] = player
        if player.mount is None:
            self.player_motion[uid] = motion
        else:
            self.player_motion[uid] = UNKNOWN_SPAWN_MOTION._replace(running=motion.running)
            if player.mount not in self.players:
                self.riders[player.mount] = uid
                self.remember_vehicle(player.mount, motion)
        self.observed = True

    def set_ride(self, data):
        if len(data) != 10 or data[0] != 1:
            return
        uid, mounted, mount = struct.unpack_from("<IBI", data, 1)
        player = self.players.get(uid)
        if player is None or mounted not in (0, 1) or not mount:
            return
        foot = self.player_motion[uid]
        if mounted == 1:
            if player.mount == mount or mount in self.players:
                return
            self.unlink(uid, player.mount)
            self.players[uid] = player._replace(mount=mount)
            self.riders[mount] = uid
            self.player_motion[uid] = UNKNOWN_SPAWN_MOTION._replace(running=foot.running)
            vehicle = self.vehicle_motion.get(mount, UNKNOWN_SPAWN_MOTION)
            self.remember_vehicle(mount, vehicle._replace(
                position=vehicle.position if vehicle.leg is None else None,
                running=foot.running, leg=None))
        elif player.mount == mount:
            self.unlink(uid, mount)
            self.players[uid] = player._replace(mount=None)

    def rebase_pace(self, motion, **change):
        changed = motion._replace(**change)
        speed = current_spawn_speed(changed)
        if motion.leg is not None and speed != current_spawn_speed(motion):
            now = time.monotonic()
            point = current_spawn_point(motion, now)
            leg = start_spawn_leg(point, motion.leg.destination, speed, now)
            return changed._replace(position=point if leg is not None else None, leg=leg)
        return changed

    def update_speeds(self, data):
        if len(data) != 12:
            return
        uid, walk, run = struct.unpack("<Iff", data)
        speeds = spawn_speeds(walk, run)
        if uid in self.player_motion:
            self.player_motion[uid] = self.rebase_pace(self.player_motion[uid], speeds=speeds)
        elif uid in self.vehicle_motion or uid in self.riders:
            current = self.vehicle_motion.get(uid, UNKNOWN_SPAWN_MOTION)
            self.remember_vehicle(uid, self.rebase_pace(current, speeds=speeds))

    def update_state(self, data):
        if len(data) != 6:
            return
        uid, kind, value = struct.unpack("<IBB", data)
        if kind == 0:
            if (player := self.players.get(uid)) is not None:
                self.players[uid] = player._replace(life_state=value)
            return
        if kind != 1 or value not in (2, 3):
            return
        running = value - 2
        if uid in self.players:
            self.player_motion[uid] = self.rebase_pace(self.player_motion[uid], running=running)
            mount = self.players[uid].mount
            uid = mount if self.riders.get(mount) == uid else None
        elif (rider := self.riders.get(uid)) is not None:
            self.player_motion[rider] = self.rebase_pace(self.player_motion[rider], running=running)
        if uid in self.vehicle_motion or uid in self.riders:
            current = self.vehicle_motion.get(uid, UNKNOWN_SPAWN_MOTION)
            self.remember_vehicle(uid, self.rebase_pace(current, running=running))

    def update_gear(self, opcode, data):
        if len(data) not in (9, 10):
            return
        uid, slot, model = struct.unpack_from("<IBI", data)
        player = self.players.get(uid)
        if player is None or not model:
            return
        native = native_model_record(game_epoch, "get_item", model)
        if not isinstance(native, dict):
            return
        equip = opcode == ENTITY_EQUIP
        has_plus = equip and native.get("tid1") == 1
        if len(data) != (10 if has_plus else 9):
            return
        avatar = native.get("tid1") == 1 and native.get("tid2") in AVATAR_ITEM_FAMILIES
        piece = spawn_gear(model, native, data[9] if has_plus else None, avatar=avatar)
        if not avatar and (piece.slot is None or piece.slot != slot):
            return
        gear = [old for old in player.gear if old.model != model]
        if equip:
            if not avatar:
                gear = [old for old in gear if old.slot != slot]
            if sum(old.avatar == avatar for old in gear) >= (5 if avatar else 9):
                return
            gear.append(piece)
            gear.sort(key=lambda old: old.slot if old.slot is not None else 9)
        self.players[uid] = player._replace(gear=gear)

    def movement(self, opcode, data):
        if len(data) <= 4:
            return
        uid = int.from_bytes(data[:4], "little")
        player = self.players.get(uid)
        vehicle = uid in self.vehicle_motion or uid in self.riders
        if vehicle:
            motion = self.vehicle_motion.get(uid, UNKNOWN_SPAWN_MOTION)
        elif player is not None and player.mount is None:
            motion = self.player_motion[uid]
        else:
            return
        point, leg = None, None
        if opcode == ENTITY_STOP and len(data) == 20:
            region, x, height, y, _ = struct.unpack_from("<HfffH", data, 4)
            if math.isfinite(height):
                point = spawn_point(region, x, y)
        elif opcode == ENTITY_MOVE and (movement := read_spawn_move(data)) is not None:
            moving, destination, has_source, observed = movement
            now = time.monotonic()
            if not moving:
                point = observed
            else:
                origin = observed if has_source else current_spawn_point(motion, now)
                leg = start_spawn_leg(origin, destination, current_spawn_speed(motion), now)
                if leg is not None:
                    point = origin
        moved = motion._replace(position=point, leg=leg)
        if vehicle:
            self.remember_vehicle(uid, moved)
        else:
            self.player_motion[uid] = moved

    def capture(self, opcode, data):
        if self.enabled is None:
            try:
                self.arm(read_config())
            except (OSError, ValueError):
                self.arm(None)
        if not self.enabled or not isinstance(data, (bytes, bytearray)):
            return
        if self.reporter is None and opcode in (ENTITY_SPAWN, ENTITY_GROUP_BEGIN):
            self.reporter = self.target(optional_read("get_character_data") or {})
        if self.reporter is None:
            return
        if opcode == ENTITY_SPAWN:
            result = read_spawn_record(data, 0, time.monotonic(), self)
            if result and result[0] + 1 == len(data) and data[-1] not in (5, 6):
                self.remember(*result[1:])
        elif opcode == ENTITY_DESPAWN and len(data) == 4:
            self.forget(int.from_bytes(data, "little"))
        elif opcode in (ENTITY_MOVE, ENTITY_STOP):
            self.movement(opcode, data)
        elif opcode == ENTITY_RIDE:
            self.set_ride(data)
        elif opcode == ENTITY_SPEED:
            self.update_speeds(data)
        elif opcode == ENTITY_STATE:
            self.update_state(data)
        elif opcode in (ENTITY_EQUIP, ENTITY_UNEQUIP):
            self.update_gear(opcode, data)
        elif opcode == ENTITY_GROUP_BEGIN:
            count = int.from_bytes(data[1:], "little") if len(data) == 3 else 0
            self.group = ((data[0], count, bytearray())
                          if self.group is None and 0 < count <= MAX_ENTITY_GROUP_ROWS and data[0] in (1, 2) else None)
        elif opcode == ENTITY_GROUP_DATA and self.group is not None:
            buffer = self.group[2]
            if len(buffer) + len(data) > MAX_ENTITY_GROUP_BYTES:
                self.group = None
            else:
                buffer.extend(data)
        elif opcode == ENTITY_GROUP_END:
            group, self.group = self.group, None
            if group is not None and not data:
                self.finish_group(*group)

    def finish_group(self, group_type, count, data):
        if group_type == 2:
            if len(data) == 4 * count:
                for uid, in struct.iter_unpack("<I", data):
                    self.forget(uid)
            return
        offset, actors = 0, {}
        now = time.monotonic()
        for _ in range(count):
            if offset == len(data):
                return
            result = read_spawn_record(data, offset, now, self, group=True)
            if result is None:
                # Keep supported leading records. An unknown actor's width
                # cannot be used to find the next record.
                break
            offset, uid, player, motion = result
            if uid in actors:
                return
            actors[uid] = (player, motion)
        else:
            if offset != len(data):
                return
        for uid, (player, motion) in actors.items():
            if motion is not None:
                self.remember(uid, player, motion)


nearby_spawns = NearbySpawns()


def nearby_player_source(config, me, *, positions_only=False):
    native = optional_read("get_players")
    if isinstance(native, dict):
        return native, "nearby"
    return nearby_spawns.snapshot(config, me, positions_only=positions_only), "spawns"


def nearby_player_identities(me, players, source, party):
    """Match actor IDs and exact names across the current native observations."""
    if not isinstance(players, dict) and party is None:
        return None
    own_name = me["name"].casefold()
    actors, ids_by_name = {}, {}
    native_rows = players.items() if isinstance(players, dict) else ()
    party_rows = ((player["player_id"], player) for player in party or ())
    for origin, rows in ((source, native_rows), ("party", party_rows)):
        for uid, row in rows:
            if social_int(uid, 1, 2**32 - 1) is None or not isinstance(row, dict):
                continue
            name = row.get("name")
            if not valid_label(name, 64) or name != name.strip() or name.casefold() == own_name:
                continue
            actors.setdefault(uid, {}).setdefault(name, []).append((origin, row))
            ids_by_name.setdefault(name.casefold(), set()).add(uid)

    result = {}
    for uid, names in actors.items():
        if len(names) != 1:
            continue
        name, observations = next(iter(names.items()))
        if len(ids_by_name[name.casefold()]) != 1:
            continue
        # State 1 is alive in the supported vSRO spawn layout. A contradictory
        # party or API observation also leaves the actor ineligible.
        if any(row.get("dead") is True or row.get("hp_percent") == 0
               or (origin == "spawns" and row.get("_spawn_life_state") != 1) for origin, row in observations):
            continue
        result[name] = (uid, observations)
    return result


def nearby_spawn_distance(me, player):
    region, other = social_region(me.get("region")), social_region(player.get("region"))
    if not region or not other:
        return None
    x, y, px, py = me.get("x"), me.get("y"), player.get("x"), player.get("y")
    if not all(type(value) in (int, float) and abs(value) <= 1_000_000 for value in (x, y, px, py)):
        return None
    if (region | other) & 0x8000:
        if region != other:
            return None
    elif outdoor_map_region(x, y) != region or outdoor_map_region(px, py) != other:
        return None
    return math.hypot(px - x, py - y)


STONE_REQUESTS, STONE_RESULT = (0x7150, 0x7151), 0xB151
STONE_OPERATIONS = {4: ("magic", (1, 7)), 5: ("attribute", (2,))}
STONE_RESULT_SECONDS = 10


def stone_scope():
    try:
        config = read_config()
        me = optional_read("get_character_data") or {}
        if (active_game_frame is None or not config or native_pick_locale(me) != VSRO
                or not reports_character(config, me, "alchemy_stone_characters")):
            return None
        scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
        if scope[2] is not None and scope == active_game_frame[0]:
            return scope, game_epoch
    except (OSError, KeyError, ValueError, TypeError):
        return None


class StoneAttempts:
    def __init__(self):
        self.reset()

    def reset(self):
        self.pending = None
        self.until = 0

    def request(self, data):
        if not isinstance(data, (bytes, bytearray)) or not data:
            return
        now = time.monotonic()
        if now < self.until:
            # Another request or cancellation leaves an unaddressed result ambiguous.
            self.pending = None
            self.until = now + STONE_RESULT_SECONDS
            return
        self.reset()
        if len(data) != 5 or data[0] != 2 or data[2] != 2 or data[1] not in STONE_OPERATIONS:
            return
        slot, material_slot = data[3:]
        if not (BAG_START <= slot <= 111 and BAG_START <= material_slot <= 111 and slot != material_slot):
            return
        session = stone_scope()
        if session is None:
            return
        slots = inventory_slots()
        if max(slot, material_slot) >= len(slots):
            return
        gear, material = slots[slot], slots[material_slot]
        if not isinstance(gear, dict) or not isinstance(material, dict):
            return
        model = social_int(gear.get("model"), 1, 2**32 - 1)
        stone_model = social_int(material.get("model"), 1, 2**32 - 1)
        gear_data = optional_read("get_item", model) if model is not None else None
        stone_data = optional_read("get_item", stone_model) if stone_model is not None else None
        kind, variants = STONE_OPERATIONS[data[1]]
        if (not isinstance(gear_data, dict) or gear_data.get("tid1") != 1 or not isinstance(stone_data, dict)
                or (stone_data.get("tid1"), stone_data.get("tid2")) != (3, 11)
                or stone_data.get("tid3") not in variants):
            return
        stone = {"kind": kind, "model": stone_model,
                 "name": social_label(stone_data.get("name")) or social_label(material.get("name"))}
        self.until = now + STONE_RESULT_SECONDS
        name = social_label(gear_data.get("name")) or social_label(gear.get("name"))
        self.pending = (session, slot, model, name, stone)

    def result(self, data):
        if self.pending is None:
            return
        pending, deadline = self.pending, self.until
        self.reset()
        session, slot, model, label, stone = pending
        if (time.monotonic() >= deadline or stone_scope() != session
                or not isinstance(data, (bytes, bytearray))):
            return
        if data == b"\x02\x23\x54":
            slots = inventory_slots()
            gear = slots[slot] if slot < len(slots) else None
            if not isinstance(gear, dict) or gear.get("model") != model:
                return
            success, plus = False, None
        elif data[:4] == bytes((1, 2, 1, slot)):
            record = read_vsro_item_record(data, 4)
            if record is None or record[0] != len(data) or record[1]["model"] != model or record[1]["tid1"] != 1:
                return
            success, plus = True, record[1].get("plus")
        else:
            return
        buffer_event(session[0], {**connection_event("alchemy_attempt"), "label": label, "amount": plus,
                     "alchemy_session": game_session_id(session[1]),
                     "alchemy_attempt": {"slot": slot, "success": success, "model": model, "stone": stone}})


stone_attempts = StoneAttempts()


def handle_silkroad(opcode, data):
    if opcode == 0x7034 and not game_loading:
        character_inventory.capture_equip_request(data)
    elif opcode == GUILD_DONATE and not game_loading:
        guild_donation.client_request(data)
    elif opcode == GUILD_INVITE and not game_loading:
        guild_invite.client_request(data)
    elif opcode == CONSIGNMENT_REGISTER_REQUEST and not game_loading:
        session = consignment_packet_session(opcode, data, active_game_frame)
        if session is not None:
            consignment.register_request(session, data)
    elif opcode in STONE_REQUESTS and not game_loading:
        stone_attempts.request(data)
    return True


def handle_joymax(opcode, data):
    if opcode == GAME_LOGIN_REPLY:
        game_ping.capture_login(data)
        return True
    if opcode in (CHARACTER_DATA_BEGIN, CHARACTER_DATA_PART, CHARACTER_DATA_END):
        character_inventory.capture_login(opcode, data)
        native_vip.capture_login(opcode, data)
        return True
    if opcode in GUILD_RANK_OPCODES:
        if native_pick_locale(optional_read("get_character_data") or {}) == VSRO:
            guild_ranks.capture(opcode, data)
            live_measurements.next_guild_read = 0
        return True
    if game_loading:
        return True
    if opcode == AVATAR_SPIRIT_PERIOD:
        character_inventory.capture_spirit_expiry(data)
        live_measurements.next_detail = 0
        return True
    if shop_purchases.pending and opcode in SHOP_PURCHASE_INTERRUPTS:
        shop_purchases.reset()
    if opcode in INVENTORY_ROLL_OPCODES:
        character_inventory.capture_rolls(opcode, data)
        live_measurements.next_detail = 0
    if opcode in (PET_DATA, PET_UPDATE, ENTITY_DESPAWN):
        previous_rolls = character_inventory.roll_state
        character_inventory.capture_pet_roll_frame(opcode, data)
        if character_inventory.roll_state is not previous_rolls:
            live_measurements.next_detail = 0
    if opcode in CHEST_DATA_OPCODES:
        if character_inventory.capture_chest_frame(opcode, data):
            live_measurements.next_storage_read = 0
    elif opcode == NPC_CLOSE_RESULT and isinstance(data, (bytes, bytearray)) and data[:1] == b"\x01":
        character_inventory.close_chests()
        live_measurements.next_storage_read = 0
    frame = active_game_frame
    if opcode in WORLD3D_COMBAT_OPCODES:
        world3d_combat.capture(opcode, data)
    if frame is not None and opcode == COMBAT_CAST_START and bot_activity.locale == VSRO:
        bot_activity.cast(data)
    if frame is not None and opcode in (COMBAT_SELECT_RESULT, NPC_CLOSE_RESULT):
        combat_damage.capture_selection((frame[0], game_epoch), gold_location_epoch, opcode, data, time.monotonic())
    if frame is not None and opcode in (COMBAT_CAST_START, COMBAT_CAST_RESOLVE, ENTITY_DESPAWN,
                                        ENTITY_GROUP_BEGIN, ENTITY_GROUP_DATA, ENTITY_GROUP_END):
        for capture in (combat_evidence, combat_damage):
            if capture.actor is not None:
                if opcode in (COMBAT_CAST_START, COMBAT_CAST_RESOLVE):
                    capture.capture((frame[0], game_epoch), gold_location_epoch, opcode, data, time.monotonic())
                else:
                    capture.observe_departures((frame[0], game_epoch), gold_location_epoch, opcode, data, time.monotonic())
    if opcode == 0xB04C and town_arrival is not None:
        observe_town_scroll_use(frame, data)
    if opcode in ALCHEMY_INVENTORY_CHANGES:
        remote_alchemy.inventory_changed(frame, opcode, data)
    if opcode in (ENTITY_STATE, ENTITY_DESPAWN) and frame is not None:
        pet_deaths.packet(frame, opcode, data)
    if opcode in PARTY_OBSERVATION_OPCODES:
        observe_party_membership(opcode, data, frame)
        live_measurements.next_detail = 0
    elif opcode in (ENTITY_SPAWN, ENTITY_DESPAWN, ENTITY_GROUP_BEGIN, ENTITY_GROUP_END, ENTITY_GROUP_DATA,
                  ENTITY_MOVE, ENTITY_STOP, ENTITY_STATE, ENTITY_SPEED, ENTITY_RIDE, ENTITY_EQUIP, ENTITY_UNEQUIP):
        nearby_spawns.capture(opcode, data)
    elif opcode in (ACADEMY_CAMP, ACADEMY_UPDATE, ACADEMY_FORMED):
        if native_pick_locale(optional_read("get_character_data") or {}) == VSRO:
            academy_notice.capture(opcode, data)
    elif opcode == 0xB034:
        if isinstance(data, (bytes, bytearray)) and len(data) >= 2 and data[0] == 1:
            live_measurements.next_detail = 0
            if data[1] in CHEST_MOVES:
                live_measurements.next_storage_read = 0
        unequipped = character_inventory.capture_move(data)
        pickup, context, pick_pet = None, None, None
        if (isinstance(data, (bytes, bytearray)) and len(data) >= 2
                and data[0] == 1 and data[1] in PICKUP_OPERATIONS):
            if frame is not None:
                context = item_watch_context(frame)
            if context is not None or character_inventory.roll_state is not None:
                if data[1] == PICKUP_TO_PET and len(data) >= 6:
                    pet_id = int.from_bytes(data[2:6], "little")
                    pick_pet = active_pickup_pet(optional_read("get_pets"), pet_id)
                pickup = inventory_pickup(data, pick_pet)
        character_inventory.capture_rolls(opcode, data, pickup, pick_pet, unequipped)
        if shop_purchases.pending or any_reporters_allowed(active_config, "item_watch_characters"):
            shop_purchases.capture(frame, data)
        if frame is not None:
            gold_storage_moves.capture((frame[0], game_epoch), data, frame[1])
            if isinstance(data, (bytes, bytearray)) and data[:2] == EXCHANGE_SELF_GOLD:
                observe_exchange_acquisitions(opcode, data, frame)
        if context is not None and pickup is not None:
            bot_activity.observe("pick")
            session, config = context
            if pickup["tid1"] == 1:
                catalog = read_item_catalog(config, session[0][0])
                source = equipment_instance_source(equipment_observation(pickup), catalog)
                drop_pickups.observe(session, pickup["model"], pickup=source)
            elif pickup["name"] is not None:
                record_item_acquisition(session, "item_pickup", pickup["model"], pickup["name"])
    elif opcode == GUILD_DONATE_RESULT:
        guild_donation.result(data)
    elif opcode == GUILD_INVITE_RESULT:
        guild_invite.result(data)
    elif opcode == STONE_RESULT:
        stone_attempts.result(data)
    elif opcode in STALL_OPCODES or opcode in STALL_VISITOR_OPCODES:
        if opcode in STALL_OPCODES:
            session = stall_packet_session(opcode, data, frame)
            if session is not None and (receipt := stall_sales.capture(session, opcode, data)) is not None:
                buffer_event(session[0], {**connection_event("stall_sale"), "stall_sale": receipt,
                                          "sale_session": game_session_id(session[1]),
                                          "balance_from_at": frame[1] if frame is not None else None})
        if opcode in STALL_VISITOR_OPCODES:
            session = item_watch_session(frame)
            if session is None:
                stall_purchases.reset()
            elif (purchase := stall_purchases.capture(session, opcode, data)) is not None:
                record_item_acquisition(session, "item_purchase", *purchase)
    elif opcode == CONSIGNMENT_BUY_RESULT:
        observe_consignment_purchase(data, frame)
    elif opcode in CONSIGNMENT_OPCODES:
        observe_consignment(opcode, data, frame)
    elif opcode in EXCHANGE_OPCODES:
        observe_exchange_acquisitions(opcode, data, frame)
    elif opcode == PREMIUM_OPCODE and isinstance(data, (bytes, bytearray)) and data[:2] == b"\x03\x01":
        session = premium_packet_session(frame)
        if session is not None:
            premium.capture(session, data)
    elif opcode == PARTY_LOOT_OPCODE and frame is not None:
        # Ignore the opcode entirely for publishers without the opt-in.
        if active_config and active_config.get("party_loot_characters"):
            native = native_economy_session()
            if native is not None:
                session, config, me = native
                if (session[0] == frame[0] and party_loot_enabled(config, me, native_pick_locale(me))
                        and (receipt := party_loot_receipt(config, me, data)) is not None):
                    buffer_event(session[0], {**connection_event("party_loot"), **receipt,
                                              "party_loot_session": game_session_id(session[1])})
    return True


def stall_packet_session(opcode, data, frame):
    if frame is not None:
        return frame[0], game_epoch
    observed = stall_sales.frame
    if observed is not None and observed[0][1] == game_epoch:
        return observed[0]
    if opcode != 0xB0B1 or data != b"\x01":
        return None
    # Automatic stalling can begin after joining and before the first report.
    native = native_economy_session()
    if native is not None:
        session, config, me = native
        stall_sales.sample(session, config, me, native_pick_locale(me))
        return session


def consignment_packet_session(opcode, data, frame):
    if frame is not None:
        return frame[0], game_epoch
    if consignment.session is not None and consignment.session[1] == game_epoch:
        return consignment.session
    if opcode == CONSIGNMENT_LIST and isinstance(data, (bytes, bytearray)) and data[:1] == b"\x01":
        native = native_economy_session()
        if native is not None:
            session, config, me = native
            if consignment.sample(session, config, me, native_pick_locale(me)):
                return session


def observe_consignment(opcode, data, frame):
    if not isinstance(data, (bytes, bytearray)):
        return
    session = consignment_packet_session(opcode, data, frame)
    observe_list = session is not None and session == consignment.session
    transfers = None
    source_gear = None
    if opcode in (CONSIGNMENT_REGISTER, CONSIGNMENT_RETURN) and data[:1] == b"\x01":
        update_bag = False
        native = native_economy_session() if character_inventory.roll_state is not None else None
        if native is not None:
            native_session, config, me = native
            scope, _ = native_session
            update_bag = (scope[2] is not None and native_pick_locale(me) == VSRO
                          and reports_character(config, me, "equipment_roll_characters")
                          and (frame is None or frame[0] == scope)
                          and character_inventory.rolls_match_reporter(scope, me))
        if observe_list or update_bag:
            transfers = (consignment_registrations(data) if opcode == CONSIGNMENT_REGISTER
                         else consignment_returns(data))
        if update_bag:
            if (observe_list and opcode == CONSIGNMENT_REGISTER and native_session == session
                    and character_inventory.epoch == game_epoch and character_inventory.roll_state is not None):
                source_gear = character_inventory.roll_state.player
            character_inventory.capture_rolls(opcode, data, consignment_transfers=transfers)
    if observe_list:
        consignment.capture(session, opcode, data, transfers, source_gear)


def item_watch_context(frame):
    native = (native_economy_session()
              if frame is not None and any_reporters_allowed(active_config, "item_watch_characters") else None)
    if native is not None:
        session, config, me = native
        if session[0] == frame[0] and item_watch_enabled(config, me, native_pick_locale(me)):
            return session, config


def item_watch_session(frame):
    context = item_watch_context(frame)
    return context[0] if context is not None else None


def record_item_acquisition(session, kind, model, name, *, at=None):
    event = connection_event(kind)
    if at is not None:
        event["at"] = at
    event.update(amount=model, label=name, acquisition_session=game_session_id(session[1]))
    buffer_event(session[0], event)


def observe_exchange_acquisitions(opcode, data, frame):
    native = native_economy_session() if frame is not None else None
    if native is None:
        exchange_acquisitions.reset()
        return
    session, config, me = native
    locale = native_pick_locale(me)
    if session[0] != frame[0] or locale != VSRO or social_int(me.get("account_id"), 1, 2**53 - 1) is None:
        exchange_acquisitions.reset()
        return
    watch = item_watch_enabled(config, me, locale)
    items, gold = exchange_acquisitions.capture(session, opcode, data, collect_items=watch)
    if watch:
        for model, name in items:
            record_item_acquisition(session, "item_trade", model, name)
    if gold:
        event = connection_event("exchange_gold")
        event.update(session=game_session_id(session[1]), amount=gold, from_at=frame[1])
        buffer_event(session[0], event)


def observe_consignment_purchase(data, frame):
    if not isinstance(data, (bytes, bytearray)) or data[:1] != b"\x01":
        return
    if frame is None and character_inventory.roll_state is None:
        return
    native = native_economy_session()
    if native is None:
        return
    session, config, me = native
    locale = native_pick_locale(me)
    if locale != VSRO or (frame is not None and frame[0] != session[0]):
        return
    item = consignment_purchase_item(data)
    if item is not None:
        listing = int.from_bytes(data[1:5], "little")
        if not consignment_purchases.accept(session, listing, item["model"]):
            return
    shop_purchases.reset()
    if character_inventory.rolls_match_reporter(session[0], me):
        character_inventory.capture_rolls(CONSIGNMENT_BUY_RESULT, data, consignment_item=item)
    if (item is not None and item["name"] is not None and frame is not None
            and item_watch_enabled(config, me, locale)):
        record_item_acquisition(session, "item_purchase", item["model"], item["name"])


def observe_party_membership(opcode, data, frame):
    global next_report
    if frame is None:
        native = native_economy_session()
        if native is None:
            return
        session, _, me = native
    else:
        me = optional_read("get_character_data") or {}
        account = social_int(me.get("account_id"), 1, 2**63 - 1)
        if frame[0][:3] != (me.get("server"), me.get("name"), account):
            return
        session = frame[0], game_epoch
    if native_pick_locale(me) == VSRO:
        revision_epoch = party_observation.revision_epoch
        party_observation.capture(session, me["name"], opcode, data)
        if party_observation.revision_epoch != revision_epoch:
            next_report = min(next_report, time.monotonic() + 1)


def premium_packet_session(frame):
    if frame is not None:
        return frame[0], game_epoch
    if premium.session is not None and premium.session[1] == game_epoch:
        return premium.session
    native = native_economy_session()
    if native is not None:
        session, config, me = native
        premium.sample(session, config, me, native_pick_locale(me))
        return session


def native_economy_session():
    try:
        config = read_config()
        me = get_character_data() or {}
        if config and me.get("server") and valid_label(me.get("name")) and selected(config, me):
            scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
            return (scope, game_epoch), config, me
    except (OSError, ValueError, TypeError, KeyError):
        return None


def message_arrivals_enabled(config, me):
    if not reports_character(config, me, "message_alert_characters"):
        return False
    locale = me.get("locale")
    return (locale if type(locale) is int else optional_read("get_locale")) == VSRO


def record_message_arrival(native_type, player):
    if game_loading:
        return
    try:
        config = read_config()
        me = get_character_data() or {}
        if (not config or not me.get("server") or not valid_label(me.get("name"))
                or not selected(config, me) or not message_arrivals_enabled(config, me)):
            return
        if isinstance(player, str) and player.strip().casefold() == me["name"].casefold():
            return
        scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
        event = connection_event(MESSAGE_ARRIVAL_TYPES[native_type])
        event["message_session"] = game_session_id(game_epoch)
        buffer_event(scope, event)
    except (OSError, ValueError, TypeError, KeyError):
        return


def finished():
    chat_capture.reset()


def buffer_event(scope, event, report_at=None):
    with event_lock:
        event_buffer.append((scope, event, report_at))


def connection_event(kind):
    return {"kind": kind, "at": int(time.time()), "id": str(uuid.uuid4())}


PetLifeReading = namedtuple("PetLifeReading", "kind model code name hp")
PET_LIFE_WINDOW = 3
PET_HEALTH_TYPES = ("attack", "wolf", "fellow")


class PetDeathObserver:
    def __init__(self):
        self.reset()

    def reset(self):
        self.context = None
        self.rows = {}
        self.reported = {}
        self.read_at = None
        self.locale = None

    def current(self, frame):
        return self.context == (frame[0], game_epoch, gold_location_epoch)

    def bind(self, frame):
        if not self.current(frame):
            self.reset()
            self.context = (frame[0], game_epoch, gold_location_epoch)

    def observe(self, frame, pets, locale, now):
        self.bind(frame)
        previous = self.rows if self.read_at is not None and now - self.read_at <= PET_LIFE_WINDOW else {}
        self.read_at = now
        self.locale = locale
        self.rows = {}
        if isinstance(pets, dict) and len(pets) <= 16:
            for uid, pet in pets.items():
                if social_int(uid, 1, 2**32 - 1) is None or not isinstance(pet, dict):
                    continue
                kind = pet.get("type")
                model = social_int(pet.get("model"), 1, 2**32 - 1)
                if kind not in PET_KINDS or model is None:
                    continue
                hp = social_int(pet.get("hp"), 0, 2**32 - 1)
                maximum = social_int(pet.get("hp_max"), 1, 2**32 - 1)
                if hp is not None and maximum is not None and hp > maximum:
                    hp = None
                row = PetLifeReading(kind, model, social_label(pet.get("servername")), social_label(pet.get("name")), hp)
                prior = previous.get(uid)
                if prior is not None and prior[:2] != row[:2]:
                    self.reported.pop(uid, None)
                    prior = None
                if prior is not None and hp is not None and hp > 0 and prior.hp == 0:
                    self.reported.pop(uid, None)
                self.rows[uid] = row
                if kind in PET_HEALTH_TYPES and hp == 0 and prior is not None and prior.hp is not None and prior.hp > 0:
                    self.record(frame, uid, row, now)
        self.prune(now)

    def packet(self, frame, opcode, data):
        if not self.current(frame) or self.locale != VSRO or not isinstance(data, (bytes, bytearray)):
            return
        if opcode == ENTITY_DESPAWN and len(data) == 4:
            self.rows.pop(int.from_bytes(data, "little"), None)
        elif opcode == ENTITY_STATE and len(data) == 6:
            uid, kind, value = struct.unpack("<IBB", data)
            now = time.monotonic()
            row = self.rows.get(uid)
            if kind != 0 or row is None or now - self.read_at > PET_LIFE_WINDOW:
                return
            if value == 1:
                self.reported.pop(uid, None)
                self.rows[uid] = row._replace(hp=None)
            elif value == 2 and row.kind not in ("horse", "transport"):
                self.record(frame, uid, row, now)
            elif value == 3:
                self.rows.pop(uid, None)

    def transport_callback(self, frame, uid):
        self.bind(frame)
        now = time.monotonic()
        self.prune(now)
        self.record(frame, uid, self.rows.get(uid), now)

    def prune(self, now):
        if self.read_at is not None and now - self.read_at > PET_LIFE_WINDOW:
            self.rows.clear()
        self.reported = {uid: at for uid, at in self.reported.items() if uid in self.rows or now - at <= PET_LIFE_WINDOW}

    def record(self, frame, uid, row, now):
        if uid in self.reported:
            return
        self.reported[uid] = now
        event = connection_event("transport_death")
        event["pet_session"] = game_session_id(game_epoch)
        name = row.name if row is not None else None
        if name is None and row is not None and row.code is not None:
            model = optional_read("get_monster", row.model)
            if isinstance(model, dict) and model.get("servername") == row.code:
                name = social_label(model.get("name"))
        if name is not None:
            event["label"] = name
        buffer_event(frame[0], event)


pet_deaths = PetDeathObserver()


def disconnected():
    global active_game_frame, lost_game_scope, game_loading, next_report, game_epoch
    global disconnect_request
    waiting, disconnect_request = disconnect_request, None
    if waiting is not None:
        config, target, command_id, expires, scope, epoch = waiting
        if active_game_frame and active_game_frame[0] == scope and epoch == game_epoch and time.time() < expires:
            threading.Thread(target=acknowledge, args=(config, target, command_id, True),
                             kwargs={"expected_credential": scope[-1]}, daemon=True).start()
    disconnected_epoch = game_epoch
    game_epoch += 1
    game_loading = True
    drop_pickups.flush(None)
    shop_purchases.reset()
    chat_capture.reset()
    character_inventory.reset()
    native_vip.reset()
    game_ping.set_target(None)
    guild_donation.reset()
    guild_invite.reset()
    guild_ranks.reset()
    party_observation.reset()
    academy_notice.reset()
    stone_attempts.reset()
    nearby_spawns.reset()
    world3d_combat.reset()
    pet_deaths.reset()
    if active_game_frame is not None:
        lost_game_scope, at = active_game_frame
        active_game_frame = None
        event = connection_event("game_disconnect")
        event["disconnect_session"] = game_session_id(disconnected_epoch)
        buffer_event(lost_game_scope, event, at)
        next_report = 0


def connected():
    global game_loading, active_game_frame, game_epoch
    global disconnect_request
    disconnect_request = None
    game_epoch += 1
    game_loading = True
    drop_pickups.flush(None)
    shop_purchases.reset()
    chat_capture.reset()
    character_inventory.reset()
    native_vip.reset()
    game_ping.set_target(None)
    guild_donation.reset()
    guild_invite.reset()
    guild_ranks.reset()
    party_observation.reset()
    academy_notice.reset()
    stone_attempts.reset()
    nearby_spawns.reset()
    world3d_combat.reset()
    pet_deaths.reset()
    active_game_frame = None


def joined_game():
    global game_loading, active_game_frame, next_report, game_epoch
    global disconnect_request
    disconnect_request = None
    game_epoch += 1
    drop_pickups.flush(None)
    shop_purchases.reset()
    chat_capture.reset()
    character_inventory.reset()
    native_vip.reset()
    game_ping.joined()
    guild_donation.reset()
    guild_invite.reset()
    guild_ranks.reset()
    party_observation.reset()
    academy_notice.reset()
    stone_attempts.reset()
    nearby_spawns.reset()
    world3d_combat.reset()
    pet_deaths.reset()
    # A selected character has no native data yet. Wait for its first sample.
    active_game_frame = None
    game_loading = False
    next_report = 0


def teleported():
    global gold_location_epoch, next_report
    gold_location_epoch += 1
    frame = active_game_frame
    if frame is not None:
        now = time.monotonic()
        for capture in (combat_evidence, combat_damage):
            if capture.current((frame[0], game_epoch), now):
                capture.set_motion(gold_location_epoch, now)
    next_report = 0
    stall_sales.close()
    stall_purchases.reset()
    drop_pickups.flush(None)
    shop_purchases.reset()
    exchange_acquisitions.reset()
    nearby_spawns.reset()
    world3d_combat.reset()
    pet_deaths.reset()
    character_inventory.close_chests()


def observed_session_events(scope, at):
    global session_event_scope, session_events
    if scope != session_event_scope or at < session_events.get("started_at", at):
        session_event_scope = scope
        session_events = {"started_at": at, "deaths": 0, "drops": 0, "rare_drops": 0}
    return session_events


def observe_game_frame(config, report):
    global active_game_frame, lost_game_scope
    scope = event_scope(config, report["server"], report["name"], report.get("game_account_id"))
    report["session_events"] = observed_session_events(scope, report["at"]).copy()
    active_game_frame = (scope, report["at"])
    if lost_game_scope == scope:
        event = connection_event("back_in_game")
        event["reconnect_session"] = report["game_session"]
        buffer_event(scope, event)
    lost_game_scope = None


def handle_event(t, data):
    kind = EVENT_TYPES.get(t)
    if not kind or game_loading:
        return
    if kind == "death":
        stall_sales.close()
        stall_purchases.reset()
    try:
        me = get_character_data() or {}
        config = read_config()
        if not config or not me.get("name") or not me.get("server") or not selected(config, me):
            return
        event = {"id": str(uuid.uuid4()), "at": int(time.time()), "kind": kind}
        if kind in MAP_EVENT_TYPES:
            raw_region = me.get("region")
            region = social_region(raw_region)
            x, y = me.get("x"), me.get("y")
            position = native_position()
            if position is not None:
                region, x, y, z = position
                event["position_z"] = z
                if social_region(raw_region) != region:
                    raw_region = region
            if region is not None and all(type(n) in (float, int) and -1_000_000 <= n <= 1_000_000 for n in (x, y)):
                event["position"] = {"region": region, "x": x, "y": y}
                name = native_zone_name(raw_region, region)
                if name is not None:
                    event["position_zone"] = name
        if kind in ("drop", "rare_drop"):
            model = int(data)
            if not 0 < model < 2**32:
                return
            event["amount"] = model
            item = item_model(model)
            # phBot callbacks 5 and 6 identify equippable drops even when the
            # current game's item database cannot resolve the model.
            drop = {"source": "equipment", **{key: item[key] for key in ("tid1", "tid2") if key in item}}
            facts = item_facts(model, item, item.get("code"), read_item_catalog(config, me["server"]))
            if facts:
                drop["facts"] = facts
            event["drop_item"] = drop
            data = item.get("name")
        if kind in ("unique","attack","gm","hunter","thief","drop","rare_drop") and isinstance(data,str):
            name = data.strip()[:120]
            if name and name.isprintable():
                event["label"] = name
        scope = event_scope(config,me["server"],me["name"],me.get("account_id"))
        frame = active_game_frame
        if (kind == "transport_death" and frame is not None and frame[0] == scope
                and isinstance(data, str) and re.fullmatch(r"[0-9]{1,10}", data)
                and 0 < (uid := int(data)) < 2**32):
            pet_deaths.transport_callback(frame, uid)
            return
        if kind == "level_up":
            capable = live_game_events.level_frame
            level = social_int(int(data), 1, 255)
            if (level is None or frame is None or frame[0] != scope
                    or capable is None or capable[0] != scope):
                return
            event.update(amount=level, level_session=game_session_id(game_epoch))
        if kind == "alchemy" and active_game_frame and active_game_frame[0] == scope:
            remote_alchemy.finished(scope)
        if kind in MAP_EVENT_TYPES:
            counts = observed_session_events(scope, event["at"])
            if kind == "death":
                counts["deaths"] += 1
            else:
                counts["drops"] += 1
                if kind == "rare_drop" or drop.get("facts", {}).get("rare") is True:
                    counts["rare_drops"] += 1
        if (kind in ("drop", "rare_drop") and drop.get("tid1") == 1 and frame is not None
                and frame[0] == scope and item_watch_enabled(config, me, native_pick_locale(me))):
            drop_pickups.observe((scope, game_epoch), model, event=event)
            return
        buffer_event(scope, event)
    except (OSError, ValueError, TypeError, KeyError):
        return


def alchemy_update(slot, success, plus):
    if game_loading or social_int(slot, BAG_START, 255) is None or social_flag(success) is None:
        return
    try:
        config = read_config()
        me = get_character_data() or {}
        if not config or not me.get("name") or not me.get("server") or not selected(config, me):
            return
        scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
        if not active_game_frame or active_game_frame[0] != scope:
            return
        live_measurements.next_detail = 0
        slots = inventory_slots()
        item = slots[slot] if slot < len(slots) and isinstance(slots[slot], dict) else {}
        if remote_alchemy.displaced_during_run(scope, slot):
            item = {}
        result = social_int(plus, 0, 255)
        tracked = remote_alchemy.attempt(scope, slot, slots, item, result)
        attempt = {"slot": slot, "success": bool(success)}
        model = tracked.identity[0] if tracked else social_int(item.get("model"), 1, 2**32 - 1)
        if model is not None:
            attempt["model"] = model
        event = {**connection_event("alchemy_attempt"), "alchemy_session": game_session_id(game_epoch),
                 "label": tracked.name if tracked else social_label(item.get("name")), "amount": result,
                 "alchemy_attempt": attempt}
        buffer_event(scope, event)
    except (OSError, ValueError, TypeError, KeyError):
        return


def deliver_events(config, target, report_at, batch):
    envelope = {"server": target[0], "name": target[1], "at": report_at}
    try:
        post(config, dict(envelope, events=batch), "events", expected_credential=target[-1])
    except error.HTTPError as exc:
        code = exc.code
        exc.close()
        # The last native sample can have failed to reach the API. Fall back
        # only to a confirmed report for this exact installation and character.
        confirmed = last_confirmed_game_frame
        if (code != 409 or confirmed is None or confirmed[0] != target
                or confirmed[1] == report_at or any(e["kind"] != "game_disconnect" for e in batch)):
            return False
        try:
            post(config, dict(envelope, at=confirmed[1], events=batch), "events", expected_credential=target[-1])
        except (OSError, ValueError):
            return False
    except (OSError, ValueError):
        return False
    delivered = {e["id"] for e in batch}
    with event_lock:
        kept = [entry for entry in event_buffer if entry[1]["id"] not in delivered]
        event_buffer.clear()
        event_buffer.extend(kept)
    return True


def sample_stall_sales(scope, report):
    at = report["at"]
    with event_lock:
        return [{key: value for key, value in event.items() if key != "kind"}
                for target, event, _ in event_buffer
                if target == scope and event.get("sale_session") == report["game_session"]
                and at - 86400 <= event["at"] <= at][:128]


def sample_wallet_events(scope, report, kind):
    with event_lock:
        return [{key: value for key, value in event.items() if key != "kind"}
                for target, event, _ in event_buffer
                if target == scope and event["kind"] == kind and event["session"] == report["game_session"]
                and report["at"] - 86400 <= event["at"] <= report["at"] and event["from_at"] < report["at"]][:64]


def sized_event_batch(scope, at, events):
    budget = 128 * 1024 - len(payload_bytes({"server": scope[0], "name": scope[1], "at": at, "events": []}))
    batch = []
    for event in events:
        size = len(payload_bytes(event)) + (2 if batch else 0)
        if size > budget or len(batch) == 128:
            break
        batch.append(event)
        budget -= size
    return batch


def event_within_retention(event, now):
    age = 600 if "message_session" in event else 86400
    return now - age <= event["at"] <= now + 75


def event_reporter_selected(config, scope):
    return scope[3] == config.get("endpoint") and selected(config, {"server": scope[0], "name": scope[1]})


def allows_alchemy_attempt(config, scope, session, event):
    if session is None or event.get("alchemy_session") != session:
        return False
    if event["alchemy_attempt"].get("stone") is None:
        return True
    return reports_character(config, {"server": scope[0], "name": scope[1]}, "alchemy_stone_characters")


def publish_events(config, report=None, target=None):
    now = int(time.time())
    settled = {event["id"] for field in WALLET_REPORT_EVENTS for event in (report or {}).get(field, ())}
    with event_lock:
        entries = [entry for entry in event_buffer if entry[1]["id"] not in settled and event_within_retention(entry[1], now)]
        event_buffer.clear()
        event_buffer.extend(entries)
    if not entries:
        return
    if report is not None and target is None:
        try:
            target = event_scope(config, report["server"], report["name"], report.get("game_account_id"))
        except (OSError, ValueError, KeyError):
            return
    stall_ids = {event["id"] for event in (report or {}).get("stall_sale_events", ())}
    frame = (target, report["at"]) if report is not None else None
    session = (report or {}).get("game_session")
    batches = {}
    for scope, event, anchor in entries:
        if event["kind"] in WALLET_REPORT_EVENTS.values():
            continue
        if event["kind"] == "stall_sale" and event["id"] not in stall_ids:
            continue
        if ((event["kind"] == "level_up" or "pet_session" in event)
                and (scope != target or not live_game_events.allows_callback(event, frame, session))):
            continue
        if "alchemy_session" in event and (scope != target or not allows_alchemy_attempt(config, scope, session, event)):
            continue
        if ("reconnect_session" in event
                and (scope != target or event["reconnect_session"] != session or session != game_session_id(game_epoch))):
            continue
        if scope == target:
            at = report["at"]
        elif anchor is not None and event_reporter_selected(config, scope):
            # The last report still identifies the character while it is offline.
            at = anchor
        else:
            continue
        batch = batches.setdefault((scope, at), [])
        if len(batch) < 128:
            batch.append(event)
    for (scope, at), events in batches.items():
        batch = sized_event_batch(scope, at, events)
        if batch:
            deliver_events(config, scope, at, batch)


class LiveGameEvents:
    def __init__(self):
        self.worker = None
        self.next_attempt = 0
        self.disconnect_worker = None
        self.next_disconnect_attempt = 0
        self.stall_sale_frame = None
        self.level_frame = None
        self.alchemy_frame = None
        self.scoped_frame = None

    def tick_disconnects(self, config, now):
        if not event_buffer:
            return
        token_file = (config or {}).get("token_file")
        if not isinstance(token_file, str) or not token_file or now < self.next_disconnect_attempt:
            return
        if self.disconnect_worker and self.disconnect_worker.is_alive():
            return
        wall_time = int(time.time())
        with event_lock:
            pending = any(anchor is not None and event_within_retention(event, wall_time)
                          and event_reporter_selected(config, scope) for scope, event, anchor in event_buffer)
        if not pending:
            return
        self.next_disconnect_attempt = now + 1
        self.disconnect_worker = threading.Thread(target=publish_events, args=(config,), daemon=True)
        self.disconnect_worker.start()

    def accept_report(self, frame, report):
        fields = ("item_watch_observation", "party_loot_observation", "message_alerts")
        self.scoped_frame = frame, report.get("game_session"), frozenset(key for key in fields if report.get(key) is True)

    def scoped_event_fields(self, config, frame, session):
        accepted = self.scoped_frame
        if accepted is None or accepted[:2] != (frame, session):
            return {}
        (server, name, *_), _ = frame
        reporter = {"server": server, "name": name}
        enabled = accepted[2]
        fields = {}
        if "item_watch_observation" in enabled and reports_character(config, reporter, "item_watch_characters"):
            fields.update(dict.fromkeys(("item_pickup", "item_purchase", "item_trade"), "acquisition_session"))
        if "party_loot_observation" in enabled and matches(config.get("party_loot_characters"), reporter):
            fields["party_loot"] = "party_loot_session"
        if "message_alerts" in enabled and reports_character(config, reporter, "message_alert_characters"):
            fields.update(dict.fromkeys(MESSAGE_ARRIVAL_TYPES.values(), "message_session"))
        return fields

    def allows_callback(self, event, frame, session):
        if "pet_session" in event:
            return frame is not None and session is not None and event["pet_session"] == session
        if event["kind"] != "level_up":
            return True
        return frame is not None and self.level_frame == frame and session is not None and event.get("level_session") == session

    def allows_live_event(self, config, event, frame, session, scoped_fields):
        kind = event["kind"]
        if kind in LIVE_CALLBACK_KINDS:
            return self.allows_callback(event, frame, session)
        if kind == "stall_sale":
            return self.stall_sale_frame == frame and event.get("sale_session") == session
        if kind == "alchemy_attempt":
            return self.alchemy_frame == frame and allows_alchemy_attempt(config, frame[0], session, event)
        if kind == "back_in_game":
            return event.get("reconnect_session") == session
        field = scoped_fields.get(kind)
        return field is not None and event.get(field) == session

    def tick(self, config, now):
        if not event_buffer or game_loading or now < self.next_attempt or (self.worker and self.worker.is_alive()):
            return
        frame = last_confirmed_game_frame
        if frame is None or frame != active_game_frame:
            return
        scope, at = frame
        if not event_reporter_selected(config, scope):
            return
        wall_time = int(time.time())
        session = game_session_id(game_epoch)
        scoped_fields = self.scoped_event_fields(config, frame, session)
        with event_lock:
            events = [event for target, event, _ in event_buffer
                      if target == scope and event_within_retention(event, wall_time)
                      and self.allows_live_event(config, event, frame, session, scoped_fields)]
        if not events:
            return
        batch = sized_event_batch(scope, at, events)
        if batch:
            self.next_attempt = now + 1
            self.worker = threading.Thread(target=self.send, args=(config, frame, game_epoch, batch), daemon=True)
            self.worker.start()

    def send(self, config, frame, epoch, batch):
        if not game_loading and epoch == game_epoch and frame == active_game_frame == last_confirmed_game_frame:
            scope, at = frame
            if deliver_events(config, scope, at, batch):
                self.next_attempt = 0


live_game_events = LiveGameEvents()


def console_observed_name(raw, names):
    try:
        name = social_label(raw.decode("utf-8"))
    except UnicodeDecodeError:
        return None
    return name if name and name in names else None


def console_skill_name(report, raw, mastery=False):
    if mastery:
        names = report.get("masteries", {})
    else:
        activity = report.get("activity") or {}
        learned = (activity.get("mastery") or {}).get("skills") or []
        names = (row.get("name") for row in learned)
    return console_observed_name(raw, names)


def console_plugin_name(raw, configured):
    name = raw.decode("ascii")
    if isinstance(configured, list) and name in configured:
        return name
    # Disk plugins can expose their filenames. Embedded plugin labels may require explicit approval.
    directory = CONFIG.parent.parent / "Plugins"
    path = directory / (name + ".py")
    try:
        if (not directory.is_symlink() and not path.is_symlink() and path.is_file()
                and path.resolve(strict=True).parent == directory.resolve(strict=True)):
            return name
    except (OSError, RuntimeError):
        pass
    return None


def coordinator_return(report):
    # LegionOvernightParty writes a member heartbeat, local action receipt, and shared job.
    # Correlate all three before attributing a plugin request to a party or a reason.
    name, at = report.get("name"), report.get("at")
    if (report.get("profile") != "LegionOvernight" or not isinstance(at, (float, int))
            or not isinstance(name, str) or not re.fullmatch(r"[\w-]{1,120}", name)):
        return None
    directory = CONFIG.parent.parent / "LegionControl" / "OvernightParty"

    def read(filename):
        path = directory / filename
        if path.resolve(strict=True) != path or not path.is_file():
            return {}
        with path.open("rb") as stream:
            content = stream.read(256 * 1024 + 1)
        if len(content) > 256 * 1024:
            return {}
        data = json.loads(content.decode("utf-8-sig"))
        return data if isinstance(data, dict) else {}

    def fresh(stamp, window):
        return type(stamp) in (float, int) and -2 <= at - stamp <= window

    try:
        member = read("member-" + name + ".json")
        if member.get("name") != name or member.get("writer") != os.getpid() or not fresh(member.get("at"), 35):
            return None
        local = read("native-" + name + ".json")
        plan = read("plan.json")
        job = plan.get("bank")
        action = local.get("city_action")
        if (not isinstance(job, dict) or not isinstance(action, list) or len(action) != 2
                or action[1] != "return" or not fresh(local.get("city_at"), 90)
                or type(action[0]) not in (float, int) or job.get("id") != action[0]):
            return None
        orders = (job.get("shoppers") or {}).values()
        if any("repair" in order for order in orders if isinstance(order, dict)):
            return "party_repair"
        if any(any(key in order for key in ("hp", "mp", "return")) for order in orders if isinstance(order, dict)):
            return "party_supplies"
        if job.get("incident"):
            return "party_regroup"
        if job.get("visit"):
            return "party_quest"
        reason = plan.get("reason")
        if reason == "shared equipment upgrade":
            return "party_upgrade"
        if reason == "all six bags are nearly full; shared town return":
            return "party_inventory"
        return "party_return"
    except (OSError, RuntimeError, ValueError, TypeError, AttributeError):
        return None


class GoldLog:
    """Tail the active character's log for typed gold evidence and optional Console entries."""
    timestamp = rb"\[(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d\] "
    deposit = re.compile(timestamp + rb"Storage: Storing \[([1-9]\d{0,15})\] gold")
    pickup = re.compile(timestamp + rb"Picked ([1-9]\d{0,15}) gold")
    walk = re.compile(timestamp + rb"Script: Walking to (-?\d{1,7}), (-?\d{1,7})")
    movement_obstacle = re.compile(timestamp + rb"Stuck: Attempting to move out of obstacle")
    script_teleport = re.compile(timestamp + rb"Script: Teleporting")
    decimal = rb"(0|[1-9]\d{0,2}(?:,\d{3}){1,5}|[1-9]\d{0,15})"
    bracketed_name = rb"\[([^\[\]\r\n]{1,480})\]"
    experience = re.compile(timestamp + rb"Gained " + decimal + rb" experience and " + decimal + rb" SP experience")
    level = re.compile(timestamp + rb"You leveled up!")
    mastery = re.compile(timestamp + bracketed_name + rb" mastery leveled up to \[([1-9]\d{0,2})\]")
    skill = re.compile(timestamp + bracketed_name + rb" has been leveled up")
    return_plugin = re.compile(timestamp + rb"Returning to town due to plugin")
    return_native = re.compile(timestamp + rb"Returning to town due to (?!plugin\b)[^\x00-\x1f\x7f]{1,120}")
    town_loaded = re.compile(timestamp + rb"Town: Loaded")
    blacksmith_enter = re.compile(timestamp + rb"Blacksmith: Entering NPC")
    repair_item = re.compile(timestamp + rb"Blacksmith: Repairing " + bracketed_name)
    storage_enter = re.compile(timestamp + rb"Storage: Entering NPC")
    store_item = re.compile(timestamp + rb"Storage: Storing item " + bracketed_name)
    plugin_prefix = timestamp + rb"Plugin: \[([A-Za-z][A-Za-z0-9 ._-]{0,62}[A-Za-z0-9]|[A-Za-z])\] "
    plugin_version = rb"(\d{1,5}(?:\.\d{1,5}){1,3})"
    plugin_loaded = re.compile(plugin_prefix + rb"v" + plugin_version + rb" loaded \(Python v?" + plugin_version + rb"\)")
    plugin_connected = re.compile(plugin_prefix + rb"Connected for ([^/\r\n]{1,480})/([^/\r\n]{1,480})")
    limit = 128 * 1024
    max_console_batch = 64
    max_console_amount = (1 << 53) - 1

    def __init__(self):
        self.source = None
        self.offset = 0
        self.marker = b""
        self.skip_fragment = False
        self.at = 0
        self.console = False

    def checkpoint(self, stream, offset):
        stream.seek(max(0, offset - 64))
        return hashlib.sha256(stream.read(min(64, offset))).digest()

    def gameplay_line(self, line, report, plugin_names, containers, navigation=False, script_teleport=False):
        match = self.walk.fullmatch(line)
        if match:
            x, y = map(int, match.groups())
            if abs(x) <= 1_000_000 and abs(y) <= 1_000_000:
                return {"kind": "walk", "x": x, "y": y}
        if navigation and self.movement_obstacle.fullmatch(line):
            return {"kind": "movement_obstacle"}
        if script_teleport and self.script_teleport.fullmatch(line):
            return {"kind": "script_teleport"}
        match = self.experience.fullmatch(line)
        if match:
            amount, sp = (int(field.replace(b",", b"")) for field in match.groups())
            if max(amount, sp) <= self.max_console_amount:
                return {"kind": "experience_gain", "amount": amount, "sp": sp}
        if self.level.fullmatch(line):
            return {"kind": "character_level_up"}
        match = self.mastery.fullmatch(line)
        if match:
            level = int(match.group(2))
            if level <= 255:
                return {"kind": "mastery_level_up", "amount": level,
                        "label": console_skill_name(report, match.group(1), mastery=True)}
        match = self.skill.fullmatch(line)
        if match:
            return {"kind": "skill_level_up", "label": console_skill_name(report, match.group(1))}
        if self.return_plugin.fullmatch(line):
            reason = coordinator_return(report)
            return {"kind": "return_to_town_plugin", **({"label": reason} if reason else {})}
        if self.return_native.fullmatch(line):
            return {"kind": "return_to_town_native"}
        if self.town_loaded.fullmatch(line):
            return {"kind": "town_loaded"}
        if self.blacksmith_enter.fullmatch(line):
            return {"kind": "blacksmith_enter"}
        if match := self.repair_item.fullmatch(line):
            worn = (containers.get("equipment") or {}).get("items", ())
            return {"kind": "repair_item",
                    "label": console_observed_name(match[1], (item["name"] for item in worn))}
        if self.storage_enter.fullmatch(line):
            return {"kind": "storage_enter"}
        if match := self.store_item.fullmatch(line):
            stored = (containers.get("storage") or {}).get("items", ())
            names = (item["name"] for items in (report.get("inventory", ()), stored) for item in items)
            return {"kind": "store_item", "label": console_observed_name(match[1], names)}
        match = self.plugin_loaded.fullmatch(line)
        if match:
            name, version, python = match.groups()
            return {"kind": "plugin_loaded", "label": console_plugin_name(name, plugin_names),
                    "version": version.decode("ascii"), "python_version": python.decode("ascii")}
        match = self.plugin_connected.fullmatch(line)
        if match:
            name, server, character = match.groups()
            try:
                reporter = (server.decode("utf-8").casefold(), character.decode("utf-8").casefold())
            except UnicodeDecodeError:
                return None
            if reporter == (report["server"].casefold(), report["name"].casefold()):
                return {"kind": "plugin_connected", "label": console_plugin_name(name, plugin_names)}
        return None

    def read(self, directory, scope, epoch, report, console=False, plugin_names=None, containers=None,
             navigation=False, script_teleport=False):
        server, name = report["server"], report["name"]
        at = report["at"]
        capture = console and self.console
        self.console = console
        if not directory or any(not isinstance(s, str) or not s or len(s) > 120 or
                                not s.isprintable() or any(c in '<>:"/\\|?*' for c in s) for s in (server, name)):
            self.source = None
            return None
        try:
            root = Path(directory).resolve(strict=True)
            if root != (CONFIG.parent.parent / "Log").resolve(strict=True):
                self.source = None
                return None
            path = root / (server + "_" + name + "_Log.txt")
            if path.resolve(strict=True) != path:
                self.source = None
                return None
            with path.open("rb") as stream:
                stat = os.fstat(stream.fileno())
                source = (scope, epoch, path, stat.st_dev, stat.st_ino)
                previous_at = self.at
                self.at = at
                if (self.source != source or not 0 < at - previous_at <= 90 or
                        not self.offset <= stat.st_size <= self.offset + self.limit or
                        self.marker != self.checkpoint(stream, self.offset)):
                    # Enrollment, file replacement, overflow or reconnect starts at EOF.
                    self.source = source
                    self.offset = stat.st_size
                    stream.seek(max(0, self.offset - 1))
                    self.skip_fragment = self.offset > 0 and stream.read(1) != b"\n"
                    self.marker = self.checkpoint(stream, self.offset)
                    return None
                stream.seek(self.offset)
                chunk = stream.read(stat.st_size - self.offset)
                consumed = chunk.rfind(b"\n") + 1
                if not consumed:
                    return None
                lines = chunk[:consumed].split(b"\n")
                self.offset += consumed
                self.marker = self.checkpoint(stream, self.offset)
                if self.skip_fragment:
                    lines = lines[1:]
                    self.skip_fragment = False
                deposit = 0
                pickup = 0
                entries = deque(maxlen=self.max_console_batch) if capture else None
                last_return = None
                for line in lines:
                    line = line.rstrip(b"\r")
                    match = self.deposit.fullmatch(line)
                    if match:
                        amount = int(match.group(1))
                        deposit += amount
                        if entries is not None and amount <= self.max_console_amount:
                            entries.append({"kind": "gold_deposit", "amount": amount})
                        continue
                    match = self.pickup.fullmatch(line)
                    if match:
                        amount = int(match.group(1))
                        pickup += amount
                        if entries is not None and amount <= self.max_console_amount:
                            entries.append({"kind": "gold_pickup", "amount": amount})
                    elif entries is not None:
                        entry = self.gameplay_line(line, report, plugin_names, containers or {}, navigation, script_teleport)
                        if entry is not None:
                            entries.append(entry)
                            if entry["kind"] in ("return_to_town_plugin", "return_to_town_native"):
                                last_return = entry
                if last_return is not None and not any(row is last_return for row in entries):
                    entries.pop()
                    entries.appendleft(last_return)
                result = {}
                if 0 < deposit <= 10**16:
                    result["storage_deposit"] = {"from_at": previous_at, "amount": deposit}
                if 0 < pickup <= 10**16:
                    result["gold_pickup"] = {"from_at": previous_at, "amount": pickup}
                if entries:
                    result["native_log"] = list(entries)
                return result or None
        except (OSError, ValueError, TypeError, RuntimeError):
            self.source = None
        return None


gold_log = GoldLog()


ConsoleFrame = namedtuple("ConsoleFrame", "scope source report containers capture navigation script_teleport")


class ConsoleCapture:
    def __init__(self):
        # Continue from the checkpoint already consumed by the full report.
        self.reader = copy(gold_log)
        self.pending = None


class NativeConsolePublisher:
    def __init__(self):
        self.frame = None
        self.worker = None
        self.next_read = 0

    def active(self, scope, source):
        frame = self.frame
        return frame is not None and frame.scope == scope and frame.source == source

    def accept(self, scope, source, report, containers, enabled, navigation=False, script_teleport=False):
        if not enabled or source is None or not source[0] or not report.get("game_session"):
            self.frame = None
            return
        capture = self.frame.capture if self.active(scope, source) else ConsoleCapture()
        self.frame = ConsoleFrame(scope, source, report, containers, capture, navigation, script_teleport)

    def current(self, frame):
        return (self.frame is frame and frame.source[1] == game_epoch
                and active_game_frame == last_confirmed_game_frame == (frame.scope, frame.report["at"]))

    def tick(self, config, now):
        frame = self.frame
        if (frame is None or not self.current(frame) or now < self.next_read
                or (self.worker and self.worker.is_alive())
                or not reports_character(config, frame.report, "native_log_characters")):
            return
        self.next_read = now + 1
        self.worker = threading.Thread(target=self.publish, args=(config, frame), daemon=True)
        self.worker.start()

    def publish(self, config, frame):
        if not self.current(frame):
            return
        capture = frame.capture
        now = time.monotonic()
        if capture.pending and now >= capture.pending[0]:
            capture.pending = None
        if capture.pending is None:
            at = int(time.time())
            if at == capture.reader.at:
                return
            evidence = capture.reader.read(frame.source[0], frame.scope, frame.source[1], dict(frame.report, at=at),
                                           console=True, plugin_names=config.get("native_log_plugin_names"),
                                           containers=frame.containers, navigation=frame.navigation,
                                           script_teleport=frame.script_teleport)
            entries = (evidence or {}).get("native_log")
            if not entries:
                return
            capture.pending = (now + 75, uuid.uuid4().hex, entries)
        if not self.current(frame):
            return
        _, batch_id, entries = capture.pending
        entries = [entry for entry in entries
                   if (frame.navigation or entry["kind"] != "movement_obstacle")
                   and (frame.script_teleport or entry["kind"] != "script_teleport")]
        if not entries:
            capture.pending = None
            return
        body = {key: frame.report[key] for key in ("server", "name", "at", "game_session")}
        body.update(batch_id=batch_id, entries=entries)
        try:
            post(config, body, "telemetry/console", frame.scope[-1])
        except error.HTTPError as exc:
            code = exc.code
            exc.close()
            if code in (400, 413, 422):
                capture.pending = None
        except (OSError, ValueError):
            pass
        else:
            capture.pending = None


native_console = NativeConsolePublisher()


@lru_cache(maxsize=2)
def asset_worker_module(script, modified):
    spec = util.spec_from_file_location("sroster_native_asset_worker", script)
    module = util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class NativeAssetSupply:
    def __init__(self):
        self.confirmed = None
        self.worker = None
        self.next_poll = 0
        self.world3d_worker = None
        self.next_world3d_poll = 0
        self._daemon = None
        self._daemon_key = None
        self._daemon_lock = threading.Lock()

    def _close_daemon(self):
        proc = self._daemon
        self._daemon = None
        self._daemon_key = None
        if proc is not None:
            try:
                if proc.stdin:
                    proc.stdin.close()
            except OSError:
                pass
            try:
                proc.terminate()
                proc.wait(timeout=1.5)
            except (OSError, subprocess.SubprocessError):
                try:
                    proc.kill()
                except OSError:
                    pass

    def _query_daemon(self, request_obj, runtime, script):
        """Query persistent native_asset_worker --daemon keeping PK2 archives warm across batches."""
        try:
            key = (str(runtime), str(script), script.stat().st_mtime_ns)
        except OSError:
            return None
        with self._daemon_lock:
            if self._daemon is None or self._daemon.poll() is not None or self._daemon_key != key:
                self._close_daemon()
                try:
                    self._daemon = subprocess.Popen(
                        [str(runtime), str(script), "--daemon"],
                        stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.DEVNULL,
                        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
                    )
                    self._daemon_key = key
                except OSError:
                    self._daemon = None
                    self._daemon_key = None
                    return None
            proc = self._daemon
            try:
                line = (json.dumps(request_obj, separators=(",", ":")) + "\n").encode("utf-8")
                proc.stdin.write(line)
                proc.stdin.flush()
                raw = proc.stdout.readline()
                if not raw:
                    self._close_daemon()
                    return None
                reply = json.loads(raw)
                if reply.get("ok"):
                    return reply.get("data")
                return None
            except (OSError, ValueError):
                self._close_daemon()
                return None

    def source(self, server, discovery):
        if discovery is None:
            return None
        locale, client_path = discovery
        folder = CONFIG.parent / "SrosterAssets"
        script = folder / "native_asset_worker.py"
        runtime = folder / ("python/python.exe" if os.name == "nt" else "python/bin/python")
        try:
            if not runtime.is_file():
                return None
            module = asset_worker_module(script, script.stat().st_mtime_ns)
            source = module.discover(CONFIG.parent.parent, server, locale, client_path)
            return (source, runtime, script) if source else None
        except (OSError, ValueError, ImportError):
            return None

    def tick(self, frame, epoch):
        confirmed = self.confirmed
        if not confirmed or not frame or (frame[0], epoch) != confirmed[0]:
            return
        now = time.monotonic()
        if now >= self.next_poll and (self.worker is None or not self.worker.is_alive()):
            self.next_poll = now + 5
            self.worker = threading.Thread(target=self.transfer, args=(confirmed,), daemon=True)
            self.worker.start()
        if now >= self.next_world3d_poll and (self.world3d_worker is None or not self.world3d_worker.is_alive()):
            self.next_world3d_poll = now + 5
            self.world3d_worker = threading.Thread(target=self.transfer_world3d, args=(confirmed,), daemon=True)
            self.world3d_worker.start()

    def matching_source(self, confirmed):
        session, _, _, _, local = confirmed
        current = self.confirmed
        if current and current[0] == session and current[4][0]["build"] == local[0]["build"]:
            return current
        return None

    def transfer(self, confirmed):
        current = self.matching_source(confirmed)
        if current is None:
            return
        _, config, envelope, installation, local = current
        source, runtime, script = local
        try:
            jobs = post(config, envelope, "native-assets/next", installation)
            if jobs and self.matching_source(confirmed) is not None:
                payload = payload_bytes({"source": source, "jobs": jobs})
                command = subprocess.run([str(runtime), str(script)], input=payload, stdout=subprocess.PIPE,
                                         stderr=subprocess.DEVNULL, timeout=70, check=True,
                                         creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
                for result in json.loads(command.stdout):
                    current = self.matching_source(confirmed)
                    if current is None:
                        break
                    try:
                        post(current[1], dict(current[2], **result), "native-assets/result", current[3])
                    except error.HTTPError as exc:
                        exc.close()
                        if exc.code != 409:
                            break
        except (OSError, ValueError, subprocess.SubprocessError):
            # Archive paths and transport errors can contain private data. The
            # API leases expire and another report can pick up remaining work.
            return

    def transfer_world3d(self, confirmed):
        try:
            # Long-poll on the first claim so browser demand wakes the publisher in <5ms,
            # then drain all remaining queued batches back-to-back without sleeping.
            if self._transfer_world3d_batch(confirmed, query="wait=4"):
                while self._transfer_world3d_batch(confirmed, query=""):
                    pass
                self.next_world3d_poll = min(self.next_world3d_poll, time.monotonic() + 0.15)
        except (OSError, ValueError, subprocess.SubprocessError):
            return

    def _transfer_world3d_batch(self, confirmed, *, query=""):
        current = self.matching_source(confirmed)
        if current is None:
            return False
        _, config, envelope, installation, local = current
        source, runtime, script = local
        jobs3d = post(config, envelope, "3d/assets/next", installation, query=query)
        if not jobs3d or self.matching_source(confirmed) is None:
            return False
        batch = self._query_daemon(
            {"mode": "world3d", "source": source, "jobs": jobs3d, "include_extras": True},
            runtime,
            script,
        )
        if isinstance(batch, dict) and "results" in batch:
            results3d = batch.get("results") or []
            extras3d = batch.get("extras") or []
        else:
            payload3d = payload_bytes({"mode": "world3d", "source": source, "jobs": jobs3d, "include_extras": True})
            command3d = subprocess.run(
                [str(runtime), str(script)], input=payload3d, stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL, timeout=70, check=True,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )
            decoded = json.loads(command3d.stdout)
            if isinstance(decoded, dict) and "results" in decoded:
                results3d = decoded.get("results") or []
                extras3d = decoded.get("extras") or []
            else:
                results3d = decoded if isinstance(decoded, list) else []
                extras3d = []

        current = self.matching_source(confirmed)
        if current is None or not results3d:
            return False
        bulk_ok = False
        try:
            post(
                current[1],
                dict(current[2], results=results3d, extras=extras3d),
                "3d/assets/results",
                current[3],
            )
            bulk_ok = True
        except error.HTTPError as exc:
            code = exc.code
            exc.close()
            if code not in (404, 405):
                bulk_ok = True
        if not bulk_ok:
            for result in results3d:
                current = self.matching_source(confirmed)
                if current is None:
                    return False
                try:
                    post(current[1], dict(current[2], **result), "3d/assets/result", current[3])
                except error.HTTPError as exc:
                    exc.close()
                    if exc.code != 409:
                        return False
        return True


native_assets = NativeAssetSupply()


def publish(config, data, containers, nearby=None, protection=None, log_source=None, training=None, social=None,
            script_target=None, pick_rules_locale=None, asset_discovery=None, flower_choices=None):
    global last_containers, last_social, last_quest_catalog, last_confirmed_game_frame, outcome
    try:
        scope = event_scope(config, data["server"], data["name"], data.get("game_account_id"))
    except (OSError, ValueError, KeyError) as exc:
        outcome = type(exc).__name__
        return
    console_log = log_source is not None and reports_character(config, data, "native_log_characters")
    if log_source is not None:
        legacy_console = console_log and not native_console.active(scope, log_source)
        evidence = gold_log.read(log_source[0], scope, log_source[1], data, console=legacy_console,
                                 plugin_names=config.get("native_log_plugin_names"), containers=containers)
        if evidence is not None:
            data.update(evidence)
    catalog = read_quest_catalog(config, data["server"], data.get("activity", {}).get("quests"))
    if catalog is not None:
        data["quest_catalog_revision"] = catalog[0]
    else:
        data.pop("quest_catalog_revision", None)
        last_quest_catalog = None
    training_read = training is not None and protection is not None
    profile = read_native_profile(*protection) if protection is not None else None
    data.pop("stall_empty_item_maps", None)
    stall = profile_section(profile, "Stall")
    if isinstance(stall, dict):
        empty = [key.casefold() for key in ("Items", "Consignment") if stall.get(key) == {}]
        if empty:
            data["stall_empty_item_maps"] = empty
    data.pop("pick_rules_source", None)
    pick_mode, pick_path, pick_edit = "unconfirmed", None, False
    pick_access = pick_rule_access(config, data)
    if pick_access != "off":
        pick_mode, pick_path, pick_edit = pick_rule_source(config, data, profile, pick_rules_locale)
        data["pick_rules_source"] = pick_mode
    revision_source = (pick_rules_locale, str(pick_path)) if pick_mode == "locale_shared" else None
    pick_rules.observe(config, data, scope, profile, read_args=(pick_path, project_pick_rules),
                       revision_source=revision_source, enabled=pick_access != "off", editable=pick_edit)
    data.pop("pick_rules_bulk_edit", None)
    if data.get("pick_rules_edit") is True:
        data["pick_rules_bulk_edit"] = True
    data.pop("pick_rules_sound_edit", None)
    pick_frame = {"source": "locale_shared"} if pick_mode == "locale_shared" else {}
    if data.get("pick_rules_edit") is True and any("has_sound" in row for row in pick_rules.snapshot[1]):
        data["pick_rules_sound_edit"] = True
        choices = [{"id": token, "label": label} for token, label, _ in
                   local_pick_sounds(config, data, data["game_session"], data["profile"])]
        pick_frame["sound_catalog"] = {"profile": data["profile"], "choices": choices}
    data.pop("pick_rules_ez", None)
    if pick_rules_locale == VSRO and "pick_rules_revision" in data:
        data["pick_rules_ez"] = True
    town_buy.observe(config, data, scope, profile)
    trade_items.observe(config, data, scope, profile)
    stall_rules.observe(config, data, scope, profile)
    quest_rules.observe(config, data, scope, profile)
    data.pop("quest_rules_bulk", None)
    if catalog is not None and data.get("quest_rules_edit") is True:
        data["quest_rules_bulk"] = True
    if training_read:
        data.update(training_choices(profile, training) or {})
    active_profile = data.get("profile")
    writable_profile = valid_profile_name(active_profile) and active_profile.casefold() != PROFILE_HOLD.casefold()
    data.pop("trade_loop", None)
    data.pop("trade_loop_edit", None)
    if (loop := trade_loop_snapshot(profile, active_profile, data.get("game_session"))) is not None:
        data["trade_loop"] = loop
        if (writable_profile and 1 <= loop["runs"] <= TRADE_LOOP_EDIT_LIMIT and data.get("bot_controls") is True
                and setting_enabled(config, data, "trade_options", "set_profile")):
            data["trade_loop_edit"] = True
    data.pop("lure_script_revision", None)
    lure_script = None
    lure_path = lure_script_path(profile)
    if lure_path is not None:
        lure_script = {"assigned": bool(lure_path)}
        if writable_profile and data.get("bot_controls") is True and setting_enabled(config, data, "lure_script", "set_profile"):
            session = data["game_session"]
            revision = lure_script_revision(session, active_profile, lure_path)
            data["lure_script_revision"] = lure_script["revision"] = revision
            lure_script["local_scripts"] = [{"id": token, "label": label} for token, label, _ in
                                           local_lure_scripts(config, data, session, active_profile)]
    data.pop("profile_backups", None)
    if (profile is not None and writable_profile and data.get("bot_controls") is True
            and setting_enabled(config, data, "profile_restore", "set_profile")):
        session = data["game_session"]
        data["profile_backups"] = {
            "revision": profile_restore_revision(session, active_profile, profile),
            "choices": [entry for entry, _ in profile_backups(data, session)],
        }
    if script_target is not None and writable_profile:
        script_revision = training_script_revision(data["game_session"], profile, script_target)
        if script_revision:
            data["training_script_revision"] = script_revision
    areas = saved_training_areas(profile)
    condition_state = training_condition_state(profile) if areas is not None else None
    conditions = project_training_conditions(condition_state)
    condition_revision = None
    if (condition_state is not None and writable_profile and data.get("bot_controls") is True
            and setting_enabled(config, data, "training_conditions", "set_profile")):
        condition_revision = training_condition_revision(data["game_session"], active_profile, condition_state)
        data["training_conditions_edit_revision"] = condition_revision
    data.pop("standalone_conditions_revision", None)
    standalone_revision = None
    rules = standalone_condition_state(profile)
    if (rules is not None and writable_profile and data.get("bot_controls") is True
            and setting_enabled(config, data, "standalone_conditions", "set_profile")):
        standalone_revision = standalone_condition_revision(data["game_session"], active_profile, rules)
        data["standalone_conditions_revision"] = standalone_revision
    flower_state = training_flower_state(profile)
    flowers = project_training_flowers(flower_state)
    if flowers is None or flowers["slots"] is None:
        flower_choices = None
    flower_revision = None
    if (flowers is not None and (flowers["enabled"] is not None or any(flowers["slots"] or []))
            and writable_profile and data.get("bot_controls") is True
            and setting_enabled(config, data, "training_flowers", "set_profile")):
        flower_revision = training_flower_revision(data["game_session"], active_profile, flower_state)
        data["training_flowers_edit_revision"] = flower_revision
    area_revision = None
    script_definitions = None
    if areas is not None and writable_profile and data.get("bot_controls") is True:
        edit_areas = setting_enabled(config, data, "training_area_edit", "set_profile")
        edit_script = (any("has_script" in area for area in areas)
                       and setting_enabled(config, data, "training_script", "set_profile"))
        if edit_areas or edit_script:
            area_state = editable_training_areas(profile)
            area_revision = training_area_edit_revision(data["game_session"], active_profile, area_state)
            if edit_areas:
                _, _, targets, unresolved = area_state
                for area in areas:
                    area["management"] = {"linked_conditions": targets.count(area["name"]),
                                          "unresolved_reference": area["name"].lower() in unresolved}
                data["training_area_edit_revision"] = area_revision
            if edit_script:
                data["saved_training_script_revision"] = area_revision
                data["training_named_gates"] = True
                script_definitions = area_state[0]
    mastery = data.get("activity", {}).get("mastery")
    if mastery is not None and valid_profile_name(active_profile):
        settings = saved_mastery(profile)
        mastery.update(profile=active_profile, auto=settings)
        if settings is not None and writable_profile and setting_enabled(config, data, "auto_mastery", "set_profile"):
            revision = mastery_revision(data["game_session"], active_profile, settings)
            mastery["edit_revision"] = data["mastery_edit_revision"] = revision
    data.pop("party_distribution_edit", None)
    frames = {}
    for panel, reader, fingerprint in (("protection", protection_fields, protection_revision),
                                        ("attack", attack_fields, attack_revision),
                                        ("town", town_fields, town_revision),
                                        ("pick_filter", pick_filter_fields, pick_filter_revision),
                                        ("party", party_fields, party_settings_revision),
                                        ("training", training_fields, training_revision),
                                        ("trace", trace_fields, trace_revision),
                                        ("auto_configure", auto_configure_fields, auto_configure_revision),
                                        ("bot_notifications", bot_notification_fields, bot_notification_revision),
                                        ("pet", pet_fields, pet_revision),
                                        ("quest_options", quest_option_fields, quest_option_revision),
                                        ("trade_options", trade_option_fields, trade_option_revision),
                                        ("stall_options", stall_option_fields, stall_option_revision),
                                        ("academy", academy_fields, academy_revision),
                                        ("guild", guild_fields, guild_revision),
                                        ("exchange", exchange_fields, exchange_revision)):
        values = reader(profile)
        revision = None
        if (values and writable_profile and data.get("bot_controls") is True
                and setting_enabled(config, data, panel, "set_profile")):
            revision = fingerprint(data["game_session"], active_profile, values)
            data[panel + "_edit_revision"] = revision
            data[panel + "_edit_keys"] = sorted(values)
            if panel == "party" and values.get(PARTY_DISTRIBUTION) in PARTY_VSRO_DISTRIBUTION_CODES:
                data["party_distribution_edit"] = True
            if panel in MATCHING_PASSWORD_FIELDS:
                secret_revision = matching_password_revision(data["game_session"], active_profile, panel, profile)
                if secret_revision is not None:
                    data[panel + "_password_revision"] = secret_revision
            if panel == "attack":
                data["attack_player_list_edit"] = True
                data["attack_skill_list_edit"] = True
                data["attack_lure_member_edit"] = True
                data["attack_nearby_buff_member_edit"] = True
        frames[panel] = (values, revision)
    ping = game_ping.take(config, data, scope)
    if ping is not None:
        data["ping"] = ping
    asset_source = native_assets.source(data["server"], asset_discovery)
    if asset_source is not None:
        data["native_asset_build"] = asset_source[0]["build"]
    if (reports_character(config, data, "live_measurement_characters")
            and all(callable(getattr(phBot, name, None)) for name in ("get_npcs", "get_npc_goods"))):
        data["town_shops_live"] = True
    capabilities = send(config, data, scope[-1])
    if outcome != "sent":
        last_containers = None
        return
    local_scripts = None
    saved_area_scripts = None
    if script_definitions is not None:
        session = data["game_session"]
        configured = list(local_training_scripts(config, data, session, active_profile))
        saved_scripts = native_training_script_choices(script_definitions, session, active_profile)
        assignments = isinstance(capabilities, ReportCapabilities) and capabilities.training_script_assignments
        local_scripts = [{"id": token, "label": name} for token, name, _ in configured]
        saved_area_scripts = project_saved_area_scripts(saved_scripts, configured, include_assignments=assignments)
    job_suit_predicate = isinstance(capabilities, ReportCapabilities) and capabilities.condition_job_suit
    standalone_conditions = (standalone_condition_frame(rules, standalone_revision, job_suit=job_suit_predicate)
                             if rules is not None else None)
    standalone_builder = None
    if standalone_conditions is not None and standalone_revision is not None:
        scripts = list(local_condition_scripts(config, data, data["game_session"], active_profile))
        functions = []
        if isinstance(capabilities, ReportCapabilities) and capabilities.condition_functions:
            functions = list(local_condition_functions(config, data, data["game_session"], active_profile))
        standalone_builder = standalone_condition_builder(rules, standalone_conditions, scripts, functions,
                                                           job_suit=job_suit_predicate)
    confirmed = (scope, data["at"])
    live_stall_sales = isinstance(capabilities, ReportCapabilities) and capabilities.stall_sales
    live_game_events.stall_sale_frame = confirmed if live_stall_sales and data.get("stall_sale_observation") is True else None
    live_game_events.level_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.level_ups else None
    live_game_events.alchemy_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.alchemy_attempts else None
    live_game_events.accept_report(confirmed, data)
    live_measurements.inventory_renewal_frame = confirmed if getattr(capabilities, "inventory_renewal", False) is True else None
    live_measurements.cargo_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.cargo else None
    live_measurements.storage_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.storage else None
    live_measurements.storage_same_second = getattr(capabilities, "storage_same_second", False)
    live_measurements.avatar_frame = (confirmed if isinstance(capabilities, ReportCapabilities)
                                      and capabilities.avatar and "avatar" in data else None)
    live_measurements.guild_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.guild else None
    live_measurements.guild_name = social_label(data.get("guild"))
    live_measurements.academy_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.academy else None
    live_measurements.quests_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.quests else None
    live_measurements.quest_objectives_frame = (confirmed if isinstance(capabilities, ReportCapabilities)
                                                and capabilities.quest_objectives else None)
    live_measurements.town_shops_frame = (confirmed if isinstance(capabilities, ReportCapabilities)
                                          and capabilities.town_shops and data.get("town_shops_live") is True else None)
    live_measurements.players_frame = confirmed if isinstance(capabilities, ReportCapabilities) and capabilities.players else None
    party_regions = isinstance(capabilities, ReportCapabilities) and capabilities.party_regions
    live_measurements.party_region_frame = confirmed if party_regions else None
    combat_publisher.frame = (confirmed if isinstance(capabilities, ReportCapabilities)
                              and getattr(capabilities, "combat", False) and data.get("combat_live") is True else None)
    combat_publisher.archive_frame = (combat_publisher.frame if isinstance(capabilities, ReportCapabilities)
                                      and getattr(capabilities, "combat_archive", False) and data.get("combat_run") else None)
    combat_publisher.hit_metrics_frame = (combat_publisher.frame if isinstance(capabilities, ReportCapabilities)
                                          and getattr(capabilities, "combat_hit_metrics", False) else None)
    combat_publisher.target_frame = (combat_publisher.frame if isinstance(capabilities, ReportCapabilities)
                                     and getattr(capabilities, "combat_target", False) else None)
    combat_publisher.direct_dps_frame = (combat_publisher.frame if isinstance(capabilities, ReportCapabilities)
                                         and getattr(capabilities, "direct_dps", False) else None)
    last_confirmed_game_frame = confirmed
    live_console = isinstance(capabilities, ReportCapabilities) and capabilities.console
    native_console.accept(scope, log_source, data, containers, console_log and live_console,
                          navigation=live_console and capabilities.console_navigation,
                          script_teleport=live_console and capabilities.console_script_teleport)
    envelope = {k: data[k] for k in ("server", "name", "at")}
    native_assets.confirmed = ((scope, log_source[1]), config, envelope, scope[-1], asset_source) if asset_source and log_source is not None else None
    if log_source is not None:
        chat_capture.accept_report(config, envelope, (scope, log_source[1]))
    publish_events(config, data, scope)
    if catalog is not None:
        revision, quests = catalog
        identity = (scope, revision)
        now = time.monotonic()
        if last_quest_catalog is None or last_quest_catalog[0] != identity or now >= last_quest_catalog[1]:
            try:
                post(config, dict(envelope, revision=revision, quests=quests), "quest-catalog", scope[-1])
                last_quest_catalog = (identity, now + 300)
            except (OSError, ValueError):
                last_quest_catalog = None
    pick_rules.send(config, envelope, scope[-1], pick_frame or None,
                    route="pick-rules/shared" if pick_mode == "locale_shared" else None)
    town_buy.send(config, envelope, scope[-1])
    trade_items.send(config, envelope, scope[-1])
    stall_rules.send(config, envelope, scope[-1])
    script_catalog = None
    if catalog is not None and data.get("quest_rules_edit") is True:
        choices = [{"id": token, "label": label} for token, label, _ in
                   local_quest_scripts(config, data, data["game_session"], active_profile)]
        script_catalog = {"script_catalog": {"profile": active_profile, "choices": choices}}
    quest_rules.send(config, envelope, scope[-1], script_catalog)
    if social is not None:
        if not party_regions and social.get("party"):
            rows = [{key: value for key, value in row.items() if key not in ("remote_region", "zone")}
                    if "remote_region" in row else row for row in social["party"]]
            social = dict(social, party=rows)
        snapshot = (scope, data["game_session"], data.get("guild"), social)
        now = time.monotonic()
        if last_social is None or last_social[0] != snapshot or now >= last_social[1]:
            try:
                post(config, dict(envelope, game_session=data["game_session"], observations=social), "social", scope[-1])
                last_social = (snapshot, now + 60)
            except (OSError, ValueError):
                last_social = None
    if nearby is not None:
        try:
            post(config, dict(envelope, layers=nearby), "map", scope[-1])
        except (OSError, ValueError):
            # The next report replaces this frame. Inventory can still publish.
            pass
    identity = (data["server"], data["name"], data.get("game_account_id"), data.get("guild"), config,
                data.get("game_session"), scope[-1])
    now = time.monotonic()
    prior = {}
    if last_containers and last_containers[0] == identity and now < last_containers[1]:
        prior = last_containers[2]
    if protection is not None:
        for panel, (values, revision) in frames.items():
            extra = {"areas": areas, "area_revision": area_revision,
                     "local_scripts": local_scripts,
                     "saved_area_scripts": saved_area_scripts,
                     "conditions": conditions, "condition_revision": condition_revision,
                     "standalone": standalone_conditions,
                     "standalone_builder": standalone_builder,
                     "flowers": flowers, "flower_revision": flower_revision,
                     "flower_choices": flower_choices} if panel == "training" else {}
            if panel == "attack" and lure_script is not None:
                extra["lure_script"] = lure_script
            if panel == "party":
                values, extra = party_distribution_upload(values)
            sample = (identity, data.get("game_session"), active_profile, values, revision, extra, scope[-1])
            prior_frame = last_profile_settings.get(panel)
            if (panel != "protection" and values is None and extra.get("areas") is None
                    and extra.get("standalone") is None and extra.get("flowers") is None
                    and extra.get("lure_script") is None and prior_frame is None):
                continue
            if prior_frame is None or sample != prior_frame[0] or now >= prior_frame[1]:
                try:
                    post(config, dict(envelope, profile=active_profile, values=values, revision=revision, **extra),
                         panel, scope[-1])
                    last_profile_settings[panel] = (sample, now + 300)
                except (OSError, ValueError):
                    last_profile_settings.pop(panel, None)
    changed = {k: v for k, v in containers.items() if k not in prior or prior[k] != v}
    if not changed:
        return
    try:
        # Large storage snapshots travel separately from the time-sensitive roster.
        if len(json.dumps(changed, ensure_ascii=False).encode("utf-8")) > 900_000:
            for kind, value in changed.items():
                post(config, dict(envelope, containers={kind:value}), "containers", expected_credential=scope[-1])
        else:
            post(config, dict(envelope, containers=changed), "containers", expected_credential=scope[-1])
    except (OSError, ValueError):
        last_containers = None
        return
    deadline = last_containers[1] if prior else now + 300
    last_containers = (identity, deadline, containers)


def read_config():
    if not CONFIG.is_file():
        if (CONFIG.parent / DEFAULT_CREDENTIAL_FILE).is_file():
            return {"endpoint": DEFAULT_PUBLISHER_ENDPOINT, "token_file": DEFAULT_CREDENTIAL_FILE}
        return None
    cfg = json.loads(CONFIG.read_text(encoding="utf-8-sig"))
    if not isinstance(cfg, dict):
        raise ValueError("Invalid configuration")
    return cfg


def poll_command(config, target, session):
    try:
        claim = dict(target, game_session=game_session_id(session[1]), authorize_dispatch=True)
        response = post(config, claim, "commands/next", expected_credential=session[0][-1])
        command = response.get("command")
        if command is not None and isinstance(command, dict):
            command["_local_session"] = session
            pending.put_nowait((config, target, command))
    except (OSError, ValueError, AttributeError, queue.Full):
        # Polling resumes on the next tick. Never log credentials or response bodies.
        pass


COMMAND_AUTHORIZATION_SECONDS = 5


def authorize_command(config, target, command):
    scope, epoch = command["_local_session"]
    until = time.monotonic() + COMMAND_AUTHORIZATION_SECONDS
    body = dict(target, game_session=game_session_id(epoch))
    try:
        post(config, body, "commands/" + command["id"] + "/authorize", expected_credential=scope[-1])
        pending.put_nowait((config, target, {**command, "_dispatch_until": until}))
    except (OSError, ValueError, queue.Full):
        # A denial, timeout or lost response cannot authorize execution.
        pass


def acknowledge(config, target, command_id, success, expected_credential=None, *, arrival_observed=False):
    payload = dict(target, success=success)
    if arrival_observed:
        payload["arrival_observed"] = True
    for attempt in range(2):
        try:
            post(config, payload, "commands/" + command_id + "/ack", expected_credential=expected_credential)
            return
        except (OSError, ValueError):
            if attempt == 0:
                time.sleep(1)


ROUTE_CALLS = {"walking": "generate_path", "allow_teleports": "generate_script"}


def route_enabled(config, me, mode):
    return reports_character(config, me, "route_characters") and callable(getattr(phBot, ROUTE_CALLS[mode], None))


def poll_route(config, target, session):
    try:
        response = post(config, target, "routes/next", expected_credential=session[0][-1])
        job = response.get("route")
        if isinstance(job, dict):
            pending_route.put_nowait((config, target, session, job))
    except (OSError, ValueError, AttributeError, queue.Full):
        pass


def native_route_script(job, me, position=None):
    destination = job.get("destination")
    if not isinstance(destination, dict):
        return "unavailable", None
    region, x, y, z = (destination.get(key) for key in ("region", "x", "y", "z"))
    if type(region) is not int or not 0 <= region <= 65535 or not all(
            type(n) in (int, float) and math.isfinite(n) and abs(n) <= 1_000_000 for n in (x, y, z)):
        return "unavailable", None
    walking = job["mode"] == "walking"
    crosses_section = False
    if walking:
        current, start_x, start_y = (position[:3] if position is not None
                                     else (social_region(me.get("region")), me.get("x"), me.get("y")))
        if current is None:
            return "unavailable", None
        crosses_section = current != region
        if crosses_section and (outdoor_map_region(start_x, start_y) != current
                                or outdoor_map_region(x, y) != region):
            return "unavailable", None
        values = phBot.generate_path(x, y)
    else:
        values = phBot.generate_script(region, x, y, z)
    if values is None or values == []:
        return "no_path", None
    if not isinstance(values, list) or len(values) > 1024:
        return "unavailable", None
    regional_walk = walking and (region >= 0x8000 or any(isinstance(point, (tuple, list)) and len(point) == 3 for point in values))
    lines = []
    for value in values:
        if walking:
            if not isinstance(value, (list, tuple)) or len(value) not in (2, 3):
                return "unavailable", None
            if len(value) == 3 and (crosses_section or social_region(value[0]) != region):
                return "unavailable", None
            walk_x, walk_y = value[-2:]
            if not all(type(n) in (int, float) and math.isfinite(n) and abs(n) <= 1_000_000
                       for n in (walk_x, walk_y)):
                return "unavailable", None
            if crosses_section and outdoor_map_region(walk_x, walk_y) is None:
                return "unavailable", None
            if regional_walk:
                lines.append("walk,{},{},{},{}".format(region, walk_x, walk_y, z))
            else:
                lines.append("walk,{},{},{}".format(walk_x, walk_y, z))
        else:
            if (not isinstance(value, str) or len(value) > 256 or any(ord(ch) < 32 for ch in value)
                    or value.split(",", 1)[0].strip().lower() not in ("walk", "wait", "teleport")):
                return "unavailable", None
            lines.append(value)
    script = "\n".join(lines)
    if len(script.encode("utf-8")) > 64 * 1024:
        return "unavailable", None
    return "ready", script


def route_teleport_fares(config, me, script):
    if not script:
        return None
    locale = me.get("locale")
    if (optional_read("get_locale") if locale is None else locale) != VSRO:
        return None
    hops = []
    for line in script.split("\n"):
        fields = [part.strip() for part in line.split(",")]
        if len(fields) == 3 and fields[0].lower() == "teleport":
            hops.append((fields[1], fields[2]))
    if not hops:
        return None
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        path = native_catalog_path(config, "teleport_catalogs", me["server"])
        if path is None:
            return None
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        known = {}
        try:
            db.execute("BEGIN")
            for origin, destination in list(dict.fromkeys(hops))[:64]:
                ids = optional_read("get_teleport_data", origin, destination)
                if (not isinstance(ids, (list, tuple)) or len(ids) != 2
                        or any(social_int(gate, 1, 2**32 - 1) is None for gate in ids)):
                    continue
                # The first row describes the directed edge. The destination's
                # outgoing rows repeat its identity and can have different fees.
                rows = db.execute(
                    "SELECT DISTINCT origin.gold,origin.name,target.name FROM teleport origin "
                    "JOIN teleport target ON target.id=origin.destination "
                    "WHERE origin.id=? AND target.id=? "
                    "AND (origin.servername COLLATE BINARY=?3 OR origin.name COLLATE BINARY=?3) "
                    "AND (target.servername COLLATE BINARY=?4 OR target.name COLLATE BINARY=?4) LIMIT 2",
                    (*ids, origin, destination),
                ).fetchall()
                if len(rows) == 1 and (gold := social_int(rows[0][0], 0, 2**32 - 1)) is not None:
                    names = {field: label for field, value in zip(("source_name", "destination_name"), rows[0][1:])
                             if (label := social_label(value)) not in (None, "xxx")}
                    fare = {"gold": gold, **names}
                    reverse_ids = optional_read("get_teleport_data", destination, origin)
                    if (isinstance(reverse_ids, (list, tuple)) and all(type(gate) is int for gate in reverse_ids)
                            and tuple(reverse_ids) == (ids[1], ids[0])):
                        reverse = db.execute("SELECT DISTINCT gold FROM teleport WHERE id=? AND destination=? LIMIT 2",
                                             reverse_ids).fetchall()
                        if len(reverse) == 1 and (amount := social_int(reverse[0][0], 0, 2**32 - 1)) is not None:
                            fare["reverse_gold"] = amount
                    known[(origin, destination)] = fare
        finally:
            db.close()
        return [known.get(pair) for pair in hops] if known else None
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None


def send_route(config, target, key, job_id, status, script, *, teleport_fares=None, origin=None):
    for attempt in range(2):
        try:
            body = dict(target, status=status, script=script)
            if origin is not None:
                body["origin"] = origin
            if teleport_fares is not None:
                body["teleport_fares"] = [{key: value for key, value in fare.items() if key != "reverse_gold"}
                                          if fare is not None else None for fare in teleport_fares]
                reverse_gold = [fare.get("reverse_gold") if fare is not None else None for fare in teleport_fares]
                if any(gold is not None for gold in reverse_gold):
                    body["reverse_teleport_gold"] = reverse_gold
            post(config, body, "routes/" + job_id + "/result", expected_credential=key)
            return
        except error.HTTPError as exc:
            code = exc.code
            exc.close()
            if code == 400 and status == "ready":
                status, script, teleport_fares = "unavailable", None, None
            elif code < 500:
                return
        except (OSError, ValueError):
            if attempt == 0:
                time.sleep(1)


def handle_route():
    global route_worker, last_route_attempt
    try:
        config, target, session, job = pending_route.get_nowait()
    except queue.Empty:
        return
    job_id = job.get("id")
    if not isinstance(job_id, str) or not re.fullmatch(r"[a-f0-9-]{36}", job_id):
        return
    status, script = "unavailable", None
    fares = None
    origin = None
    try:
        live = get_character_data() or {}
        mode = job.get("mode")
        if (not game_loading and read_config() == config and selected(config, live) and mode in ROUTE_CALLS
                and route_enabled(config, live, mode) and type(job.get("expires")) is int
                and time.time() < job["expires"] and
                all(target[k] == job.get(k) == live.get(k) for k in ("server", "name"))):
            scope = event_scope(config, live["server"], live["name"], live.get("account_id"))
            now = time.monotonic()
            if (active_game_frame and active_game_frame[0] == scope
                    and session == (scope, game_epoch) and now - last_route_attempt >= 5):
                last_route_attempt = now
                position = native_position()
                if position is not None:
                    region, x, y, z = position
                    if region >= 0x8000 or outdoor_map_region(x, y) == region:
                        origin = {"game_session": game_session_id(game_epoch), "report_at": active_game_frame[1],
                                  "sequence": live_measurements.sequence,
                                  "position": {"region": region, "x": x, "y": y, "z": z}}
                status, script = native_route_script(job, live, position)
                if status == "ready" and mode == "allow_teleports":
                    fares = route_teleport_fares(config, live, script)
    except (ValueError, TypeError, OSError, OverflowError, RuntimeError):
        pass
    route_worker = threading.Thread(target=send_route, args=(config, target, session[0][-1], job_id, status, script),
                                    kwargs={"teleport_fares": fares, "origin": origin}, daemon=True)
    route_worker.start()


def radar_enabled(config, me):
    return reports_character(config, me, "radar_characters")


class RadarPublisher:
    def __init__(self):
        self.next_poll = 0
        self.worker = None
        self.pending = queue.Queue(maxsize=1)

    def poll(self, config, target, session):
        try:
            response = post(config, target, "map/radar/next", expected_credential=session[0][-1])
            claim = response.get("claim")
            if type(claim) is int and claim > 0:
                self.pending.put_nowait((config, target, session, claim))
        except error.HTTPError as exc:
            exc.close()
        except (OSError, ValueError, AttributeError, queue.Full):
            pass

    def send(self, config, body, credential):
        try:
            post(config, body, "map/radar/result", expected_credential=credential)
        except error.HTTPError as exc:
            exc.close()
        except (OSError, ValueError):
            pass

    def tick(self, config, now):
        if (game_loading or not any_reporters_allowed(config, "radar_characters")
                or (self.worker and self.worker.is_alive())
                or (self.pending.empty() and now < self.next_poll)):
            return
        try:
            job = self.pending.get_nowait()
        except queue.Empty:
            job = None
        self.next_poll = now + LIVE_WORK_POLL_SECONDS
        me = get_character_data() or {}
        if not me.get("name") or not me.get("server") or not radar_enabled(config, me):
            return
        scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
        confirmed = last_confirmed_game_frame
        if not confirmed or confirmed[0] != scope or active_game_frame != confirmed:
            return
        target = {"server": me["server"], "name": me["name"], "at": confirmed[1]}
        session = (scope, game_epoch)
        if job is None:
            self.worker = threading.Thread(target=self.poll, args=(config, target, session), daemon=True)
        else:
            proposed_config, proposed_target, proposed_session, claim = job
            if (config, target, session) != (proposed_config, proposed_target, proposed_session) or read_config() != config:
                return
            position = native_position()
            if position is not None:
                me = dict(me, region=position[0], x=position[1], y=position[2], z=position[3])
            players, _ = nearby_player_source(config, me)
            layers = nearby_snapshot(me, optional_read("get_party"), players,
                                     optional_read("get_monsters"), optional_read("get_npcs"))
            body = dict(target, claim=claim, layers=layers)
            if position is not None:
                body["observer"] = dict(zip(("region", "x", "y", "z"), position))
            self.worker = threading.Thread(target=self.send, args=(config, body, session[0][-1]), daemon=True)
        self.worker.start()


radar_publisher = RadarPublisher()


LIVE_PARTY_LIMIT = 16


def live_nearby_actors(observer, players, monsters):
    region, x, y = social_region(observer.get("region")), observer.get("x"), observer.get("y")
    if not region or not all(type(n) in (int, float) and abs(n) <= 1_000_000 for n in (x, y)):
        return None
    result = {"region": region, "x": x, "y": y}
    for kind, markers in (("players", players), ("monsters", map_markers(monsters, observer, monsters=True))):
        if markers is None:
            continue
        nearby = [marker for marker in markers if marker["region"] and (not marker.get("estimated")
                  or kind == "players" and outdoor_map_region(marker["x"], marker["y"]) == marker["region"])]
        nearby.sort(key=lambda marker: ((marker["x"] - x)**2 + (marker["y"] - y)**2,
                                        marker["name"].casefold(), marker["region"], marker["x"], marker["y"]))
        result[kind] = nearby
    if "players" in result or "monsters" in result:
        return result


def live_nearby_objects(observer, npcs):
    result = {}
    for kind, native in (("npcs", npcs), ("drops", optional_read("get_drops"))):
        markers = map_markers(native, observer, drops=kind == "drops")
        if markers is not None:
            result[kind] = sorted(
                (marker for marker in markers if marker["region"] and not marker.get("estimated")),
                key=lambda marker: (marker["region"], marker["x"], marker["y"], marker["name"], marker.get("model", 0),
                                    marker.get("plus", -1), marker.get("blue", -1), marker.get("can_pick", -1)),
            )
    return result or None


class LiveMeasurementPublisher:
    def __init__(self):
        self.worker = None
        self.last = None
        self.next_refresh = 0
        self.retry_after = 0
        self.sequence = 0
        self.sample_frame = None
        self.next_sample = 0
        self.detail_scope = None
        self.next_detail = 0
        self.details = {}
        self.zone = None
        self.party = None
        self.party_members = None
        self.party_region_frame = None
        self.nearby = None
        self.nearby_objects = None
        self.map_observer = None
        self.pets = None
        self.taxi = None
        self.guild = None
        self.guild_frame = None
        self.guild_name = None
        self.guild_scope = None
        self.next_guild_read = 0
        self.sent_guild = None
        self.next_guild_refresh = 0
        self.academy_frame = None
        self.academy = None
        self.sent_academy = None
        self.next_academy_refresh = 0
        self.quests_frame = None
        self.quest_objectives_frame = None
        self.quests = None
        self.sent_quests = None
        self.next_quests_refresh = 0
        self.town_shops_frame = None
        self.town_shops = None
        self.sent_town_shops = None
        self.next_town_shops_refresh = 0
        self.players_frame = None
        self.players = None
        self.sent_players = None
        self.next_players_refresh = 0
        self.inventory = None
        self.cargo_frame = None
        self.avatar_frame = None
        self.inventory_observed_at = None
        self.inventory_worker = None
        self.last_inventory = None
        self.inventory_renewal_frame = None
        self.acknowledged_inventory = None
        self.next_inventory = 0
        self.inventory_retry = 0
        self.inventory_sequence = 0
        self.storage_frame = None
        self.storage_same_second = False
        self.storage_worker = None
        self.last_storage = None
        self.next_storage_read = 0

    def read_details(self, name, bag, party, locale):
        details = {}
        if isinstance(party, dict):
            details["party_size"] = len(party_member_names(party) | {name})
        details["buffs"] = active_buff_names(optional_read("get_active_skills"))
        slots = bag.get("items") if isinstance(bag, dict) else None
        if isinstance(slots, list):
            details.update(carried_supplies(slots, bag.get("size", len(slots)), locale))
        else:
            details.update(carried_supplies([], 0, locale))
        return details

    def tick(self, config, now):
        confirmed = last_confirmed_game_frame
        if (not confirmed or active_game_frame != confirmed
                or not any_reporters_allowed(config, "live_measurement_characters")):
            return
        if self.sample_frame == confirmed and now < self.next_sample:
            return
        self.sample_frame = confirmed
        self.next_sample = now + LIVE_MEASUREMENT_SECONDS
        scope, report_at = confirmed
        me = optional_read("get_character_data") or {}
        account = social_int(me.get("account_id"), 1, 2**63 - 1)
        target = (me.get("server"), me.get("name"), account, config.get("endpoint"))
        if target != scope[:4] or not reports_character(config, me, "live_measurement_characters"):
            return
        session = game_session_id(game_epoch)
        self.publish_storage(config, me, confirmed, session, now)
        guild_scope = confirmed, session, me.get("guild")
        if self.guild_frame == confirmed and (self.guild_scope != guild_scope or now >= self.next_guild_read):
            self.guild_scope = guild_scope
            self.next_guild_read = now + 2
            self.guild = live_guild_observation(me, self.guild_name)
        position = native_position()
        region = position[0] if position is not None else social_region(me.get("region"))
        trace_allowed = action_enabled(config, me, "start_trace")
        reverse_entry = action_entry(config, me, "reverse_return")
        suit_actions = enabled_job_suit_actions(config, me)
        detail_scope = (confirmed, session, gold_location_epoch, region, position is not None, trace_allowed,
                        reverse_entry, suit_actions, "suit" in native_transitions)
        if self.detail_scope != detail_scope or now >= self.next_detail:
            self.detail_scope = detail_scope
            self.next_detail = now + LIVE_DETAIL_SECONDS
            native_region = me.get("region")
            if social_region(native_region) != region:
                native_region = region
            self.zone = native_zone_name(native_region, region) if position is not None else None
            observed_rolls = character_inventory.rolls
            inventory_observed_at = int(time.time())
            bag = optional_read("get_inventory")
            party = optional_read("get_party")
            pets = optional_read("get_pets")
            self.pets = pet_observations(pets)
            self.taxi = taxi_passengers(optional_read("get_taxi"))
            npcs = optional_read("get_npcs") if position is not None or self.quests_frame == confirmed else None
            if self.quests_frame == confirmed:
                self.quests = {"rows": quest_observations(optional_read("get_quests"), npcs, me["server"],
                                                         objectives=self.quest_objectives_frame == confirmed)}
            locale = native_pick_locale(me)
            pet_deaths.observe(confirmed, pets, locale, now)
            if self.academy_frame == confirmed:
                self.academy = dict(academy_observations(me, locale, require_membership=True), game_locale=locale)
            self.details = self.read_details(me["name"], bag, party, locale)
            if reverse_entry is not None:
                reverse, _ = reverse_state(reverse_entry, me, now, bag=bag, party=party)
                self.details.update(reverse)
            if suit_actions and locale == VSRO:
                suit, _ = job_suit_options(me, (scope, game_epoch), complete_inventory_slots(bag), suit_actions)
                self.details.update(suit)
            observer = me if position is None else dict(me, region=region, x=position[1], y=position[2])
            if self.town_shops_frame == confirmed:
                shops = town_shops(npcs, observer, cached_npc_goods()) if position is not None else None
                self.town_shops = {"rows": shops}
            party_session = (scope, game_epoch) if self.party_region_frame == confirmed and locale == VSRO else None
            rows = party_roster(party, observer, party_session)
            # An incomplete list cannot confirm that a previously shown member left.
            self.party_members = rows if rows is not None and len(rows) == len(party) else None
            include_players = self.players_frame == confirmed
            players, source = (nearby_player_source(config, observer, positions_only=not include_players)
                               if region or include_players or trace_allowed else (None, None))
            if trace_allowed:
                choices, trace_source = qualified_trace_targets(observer, players, source, party)
                self.details["trace_targets"] = choices
                if trace_source is not None:
                    self.details["trace_targets_source"] = trace_source
            if include_players:
                self.players = players_observation(observer, party, players, source)
            actors = map_actor_layers(observer, party, players)
            markers = actors["party"] if region else None
            self.party = None if markers is None else sorted(
                (marker for marker in markers if marker["region"]), key=lambda marker: marker["name"].casefold(),
            )[:LIVE_PARTY_LIMIT]
            monsters = optional_read("get_monsters")
            self.details["mobs"] = nearby_monster_names(monsters)
            self.nearby = live_nearby_actors(observer, actors["players"], monsters) if region else None
            self.nearby_objects = live_nearby_objects(observer, npcs) if position is not None else None
            self.map_observer = position if position is not None and region >= 0x8000 and any(
                layer is not None for layer in (self.party, self.nearby, self.nearby_objects)
            ) else None
            self.inventory = live_inventory_snapshot(config, target[0], bag)
            self.inventory_observed_at = inventory_observed_at
            if self.inventory is not None:
                worn = {row["slot"]: row for row in self.inventory["equipment"]["items"]}
                self.details.update(weapon=equipment(worn.get(WEAPON_SLOT)),
                                    shield=equipment(worn.get(OFF_HAND_SLOT)))
                character_inventory.project_rolls(config, me, scope, locale, observed_rolls,
                                                  self.inventory["carried"]["items"], self.inventory["equipment"]["items"],
                                                  complete=True)
            if self.cargo_frame == confirmed:
                cargo, goods = live_cargo_snapshot(config, target[0], pets, optional_read("get_job_pouch"))
                state = character_inventory.roll_state
                character_inventory.project_pickup_pet_rolls(config, scope, state.pet if state is not None else None,
                                                            pets, cargo["pickup_pet"])
                self.inventory = {**(self.inventory or {}), "containers": cargo, "job_goods": goods}
            if self.avatar_frame == confirmed and locale == VSRO and account is not None and inventory_observed_at > report_at:
                inventory = self.inventory or {}
                avatar = character_inventory.snapshot(config, me, scope, locale)
                self.inventory = dict(inventory, containers=dict(inventory.get("containers", {}), avatar=avatar))
        self.publish_inventory(config, confirmed, session, now)
        if now < self.retry_after or (self.worker and self.worker.is_alive()):
            return
        values = native_stat_measurements(me)
        # Explicit absence replaces the last full report's optional native readings.
        for field in ("bot_activity", "exp_ratio", "gold_per_loop", "native_sp"):
            values.setdefault(field, None)
        if (level := social_int(me.get("level"), 1, 255)) is not None:
            values["level"] = level
        values["job_level"] = social_int(me.get("job_level"), 1, 255)
        values["job_type"] = social_label(me.get("job_type"))
        values["job_name"] = social_label(me.get("job_name"))
        # An incomplete pair cannot inherit a denominator or a total from the full report.
        for field, native in (("xp", "current_exp"), ("max_xp", "max_exp"),
                              ("job_xp", "job_current_exp"), ("job_max_xp", "job_max_exp")):
            values[field] = social_int(me.get(native), 0, 2**53 - 1)
        for field in ("hp", "hp_max", "mp", "mp_max", "gold", "sp", "kill_count"):
            if (value := social_int(me.get(field), 0, 2**53 - 1)) is not None:
                values[field] = value
        if type(me.get("dead")) is bool:
            values["dead"] = me["dead"]
        values.update(self.details)
        if self.zone is not None:
            values["zone"] = self.zone
        if session_event_scope == scope and "started_at" in session_events:
            values["session_events"] = session_events.copy()
        if (position is None and not values and self.party is None and self.party_members is None
                and self.nearby is None and self.town_shops_frame != confirmed):
            return
        identity = (confirmed, session, gold_location_epoch, position, values,
                    self.party, self.party_members, self.nearby, self.nearby_objects, self.map_observer, self.pets, self.taxi)
        guild_identity = confirmed, session, self.guild
        send_guild = (self.guild_frame == confirmed and self.guild is not None
                      and (self.sent_guild != guild_identity or now >= self.next_guild_refresh))
        academy_identity = confirmed, session, self.academy
        send_academy = (self.academy_frame == confirmed and self.academy is not None
                        and (self.sent_academy != academy_identity or now >= self.next_academy_refresh))
        quest_identity = confirmed, session, self.quests
        send_quests = (self.quests_frame == confirmed and self.quests is not None
                       and (self.sent_quests != quest_identity or now >= self.next_quests_refresh))
        town_shops_identity = confirmed, session, gold_location_epoch, region, self.town_shops
        send_town_shops = (self.town_shops_frame == confirmed and self.town_shops is not None
                           and (self.sent_town_shops != town_shops_identity or now >= self.next_town_shops_refresh))
        player_identity = confirmed, session, gold_location_epoch, self.players
        send_players = (self.players_frame == confirmed
                        and (self.sent_players != player_identity or now >= self.next_players_refresh))
        if (not (send_guild or send_academy or send_quests or send_town_shops or send_players)
                and identity == self.last and now < self.next_refresh):
            return
        self.last = identity
        self.next_refresh = now + 3
        self.sequence += 1
        body = {"server": target[0], "name": target[1], "at": report_at, "game_session": session,
                "sequence": self.sequence, "teleport": gold_location_epoch, "observed_at": int(time.time()),
                "values": values, "pets": {"rows": self.pets}, "taxi": {"rows": self.taxi}}
        if send_guild:
            self.sent_guild = guild_identity
            self.next_guild_refresh = now + 3
            body["guild"] = self.guild
        if send_academy:
            self.sent_academy = academy_identity
            self.next_academy_refresh = now + 3
            body["academy"] = self.academy
        if send_quests:
            self.sent_quests = quest_identity
            self.next_quests_refresh = now + 3
            body["quests"] = self.quests
        if send_town_shops:
            self.sent_town_shops = town_shops_identity
            self.next_town_shops_refresh = now + 3
            body["town_shops"] = self.town_shops
        if send_players:
            self.sent_players = player_identity
            self.next_players_refresh = now + 3
            body["players"] = {"players": self.players}
        if position is not None:
            body["position"] = dict(zip(("region", "x", "y", "z"), position))
        if self.party is not None:
            body["party"] = self.party
        if self.party_members is not None:
            body["party_members"] = self.party_members
        if self.nearby is not None:
            body["nearby"] = self.nearby
        if self.nearby_objects is not None:
            body["nearby_objects"] = self.nearby_objects
        if self.map_observer is not None:
            body["map_observer"] = dict(zip(("region", "x", "y", "z"), self.map_observer))
        self.worker = threading.Thread(target=self.send, args=(config, body, scope[-1]), daemon=True)
        self.worker.start()

    def send(self, config, body, credential):
        try:
            post(config, body, "telemetry/live", credential)
            return
        except error.HTTPError as exc:
            retry = {404: 30, 409: 0}.get(exc.code, 2)
            exc.close()
            self.retry_after = time.monotonic() + retry
        except (OSError, ValueError):
            self.retry_after = time.monotonic() + 2
        self.last = None
        if "guild" in body:
            self.sent_guild = None
        if "academy" in body:
            self.sent_academy = None
        if "quests" in body:
            self.sent_quests = None
        if "town_shops" in body:
            self.sent_town_shops = None
        if "players" in body:
            self.sent_players = None

    def publish_inventory(self, config, confirmed, session, now):
        negotiated = self.inventory_renewal_frame == confirmed
        if self.inventory is None:
            if negotiated:
                self.acknowledged_inventory = self.last_inventory = None
            return
        if now < self.inventory_retry or (self.inventory_worker and self.inventory_worker.is_alive()):
            return
        scope, at = confirmed
        observed = self.inventory_observed_at
        if negotiated and (observed is None or observed < at or not 0 <= int(time.time()) - observed <= LIVE_DETAIL_SECONDS):
            return
        identity = confirmed, session, self.inventory
        if identity == self.last_inventory and now < self.next_inventory:
            return
        baseline = self.acknowledged_inventory
        eligible = negotiated and "carried" in self.inventory and "equipment" in self.inventory
        unchanged = eligible and baseline is not None and baseline[0] == identity
        if unchanged and observed <= baseline[2]:
            return  # A timer tick without a new native observation cannot renew a lease.
        self.last_inventory = identity
        self.next_inventory = now + 3
        self.inventory_sequence += 1
        body = dict(server=scope[0], name=scope[1], at=at, game_session=session,
                    sequence=self.inventory_sequence, observed_at=observed)
        if unchanged:
            body["renew_sequence"] = baseline[1]
        else:
            body.update(self.inventory)
        self.inventory_worker = threading.Thread(target=self.send_inventory,
                                                 args=(config, body, scope[-1], identity if eligible else None), daemon=True)
        self.inventory_worker.start()

    def send_inventory(self, config, body, credential, identity):
        try:
            complete = post(config, body, "telemetry/inventory", credential)
        except error.HTTPError as exc:
            retry = {404: 30, 409: 0}.get(exc.code, 2)
            exc.close()
        except (OSError, ValueError):
            retry = 2
        else:
            if complete is True and identity is not None and identity is self.last_inventory:
                self.acknowledged_inventory = identity, body["sequence"], body["observed_at"]
                return
            self.acknowledged_inventory = None
            if identity is None or (complete is False and "renew_sequence" not in body):
                return  # A size-limited or legacy upload can still deliver its contents normally.
            retry = 0
        self.acknowledged_inventory = self.last_inventory = None
        self.inventory_retry = time.monotonic() + (0 if "renew_sequence" in body else retry)

    def publish_storage(self, config, me, confirmed, session, now):
        if (self.storage_frame != confirmed or now < self.next_storage_read
                or (self.storage_worker and self.storage_worker.is_alive())):
            return
        scope, report_at = confirmed
        observed_at = int(time.time())
        if observed_at < report_at or observed_at == report_at and not self.storage_same_second:
            return
        self.next_storage_read = now + LIVE_DETAIL_SECONDS
        catalog = read_item_catalog(config, scope[0])
        state = character_inventory.roll_state
        observed = state.chests.copy() if state is not None else {}
        storage = character_inventory.snapshot_personal_storage(me, optional_read("get_storage"), catalog)
        containers = {"storage": storage}
        guild = social_label(me.get("guild"))
        if guild is not None and guild == self.guild_name:
            containers["guild"] = guild_container(me, optional_read("get_guild_storage"), catalog)
        else:
            guild = None
            observed.pop("guild", None)
        character_inventory.project_chest_rolls(config, me, scope, observed, containers)
        identity = scope, session, guild, containers
        if identity == self.last_storage:
            return
        self.last_storage = identity
        body = {"server": scope[0], "name": scope[1], "at": report_at, "containers": containers,
                "storage_observation": {"at": observed_at, "game_session": session, "guild": guild}}
        self.storage_worker = threading.Thread(target=self.send_storage, args=(config, confirmed, game_epoch, body), daemon=True)
        self.storage_worker.start()

    def send_storage(self, config, confirmed, epoch, body):
        try:
            if not game_loading and game_epoch == epoch and active_game_frame == last_confirmed_game_frame == confirmed:
                post(config, body, "containers", confirmed[0][-1])
                return
        except error.HTTPError as exc:
            exc.close()
        except (OSError, ValueError):
            pass
        self.last_storage = None


live_measurements = LiveMeasurementPublisher()


def gameplay_writes_enabled(config, me):
    read_only = config.get("read_only_characters", [])
    return (config.get("gameplay_writes", True) is True and isinstance(read_only, list)
            and not matches(read_only, me))


def command_enabled(config, me):
    return gameplay_writes_enabled(config, me) and reports_character(config, me, "command_characters")


WORLD3D_COMBAT_OPCODES = (0xB045, 0xB070, 0xB072, 0xB0BD)
WORLD3D_MONSTER_RANKS = {
    0: "normal",
    1: "champion",
    3: "unique",
    4: "giant",
    5: "titan",
    6: "elite",
    7: "strong",
    8: "unique",
    16: "party",
    17: "party_champion",
    20: "party_giant",
    26: "normal",
}


def _world3d_skill_element(name, servername=""):
    text = f"{servername} {name}".lower()
    if any(k in text for k in ("fire", "flame", "burn", "meteor", "phoenix", "inferno")):
        return "fire"
    if any(k in text for k in ("cold", "ice", "frost", "snow", "blizzard", "freeze")):
        return "cold"
    if any(k in text for k in ("light", "thunder", "bolt", "shock", "piercing", "lion")):
        return "lightning"
    if any(k in text for k in ("heal", "holy", "bless", "recovery", "cleric", "force", "resurrect")):
        return "heal"
    if any(k in text for k in ("poison", "curse", "warlock", "vampir", "dark", "daze", "sleep")):
        return "dark"
    if any(k in text for k in ("bard", "march", "noise", "mana", "tambour", "rhythm")):
        return "bard"
    return "generic"


class World3dCombatObserver:
    """Passive, bounded vSRO combat, damage, buff-start, target, and heading observer for live 3D scenes."""

    def __init__(self):
        self.reset()

    def reset(self):
        self.raw_events = deque(maxlen=36)
        self.selected_uid = None
        self.buff_started = {}
        self.entity_buffs = {}
        self.cast_meta = {}
        self.last_cast_by_uid = {}
        self.entity_motion = {}
        self.last_self_pos = None
        self.heading = 0.0
        self.moving = False
        self.skill_cache = {}
        self.event_seq = 0

    @staticmethod
    def _parse_vsro_hits(buf, offset):
        """Parse bounded vSRO action hit records starting at the hit-count byte; returns [(target_uid, dmg, crit, blocked)]."""
        hits = []
        if offset + 2 > len(buf):
            return hits
        hit_count = buf[offset]
        target_count = buf[offset + 1]
        if not (1 <= hit_count <= 8 and 1 <= target_count <= 8):
            return hits
        pos = offset + 2
        for _ in range(target_count):
            if pos + 4 > len(buf):
                break
            t_uid = int.from_bytes(buf[pos:pos + 4], "little")
            pos += 4
            for _ in range(hit_count):
                if pos >= len(buf):
                    break
                hflag = buf[pos]
                pos += 1
                if hflag == 0x04 or hflag == 0x20:
                    # Knockback / miss / dodge without damage payload
                    continue
                if pos + 4 > len(buf):
                    break
                raw_dmg = int.from_bytes(buf[pos:pos + 4], "little")
                pos += 4
                # In vSRO, damage is stored in bits 0..27; crit flag can appear in hflag (0x02) or upper bits
                dmg = raw_dmg & 0x0FFFFFFF
                crit = bool(hflag & 0x02)
                blocked = bool(hflag & 0x01)
                if pos + 4 <= len(buf):
                    pos += 4  # effect flags u32
                if 0 < dmg < 10_000_000:
                    hits.append((t_uid, dmg, crit, blocked))
        return hits

    def capture(self, opcode, data):
        if not isinstance(data, (bytes, bytearray)):
            return
        now = time.time()
        try:
            if opcode == 0xB045 and len(data) >= 5 and data[0] == 1:
                uid = int.from_bytes(data[1:5], "little")
                self.selected_uid = uid if uid > 0 else None
            elif opcode == 0xB070 and len(data) >= 19 and data[0] == 1 and data[1] == 0x02:
                skill_id = int.from_bytes(data[3:7], "little")
                caster_uid = int.from_bytes(data[7:11], "little")
                cast_id = int.from_bytes(data[11:15], "little")
                target_uid = int.from_bytes(data[15:19], "little")
                if skill_id > 0:
                    if len(self.cast_meta) >= 128:
                        self.cast_meta.clear()
                    if cast_id > 0:
                        self.cast_meta[cast_id] = (skill_id, caster_uid, target_uid, now)
                    if caster_uid > 0:
                        if len(self.last_cast_by_uid) >= 128:
                            self.last_cast_by_uid.clear()
                        self.last_cast_by_uid[caster_uid] = (skill_id, now)
                    damage = None
                    crit = None
                    blocked = None
                    if len(data) >= 26 and data[19] == 1:
                        parsed_hits = self._parse_vsro_hits(data, 20)
                        if parsed_hits:
                            t_uid, dmg, is_crit, is_blk = parsed_hits[0]
                            if target_uid == 0 and t_uid > 0:
                                target_uid = t_uid
                            damage = dmg
                            crit = is_crit
                            blocked = is_blk
                    self.event_seq += 1
                    self.raw_events.append((now, self.event_seq, cast_id, skill_id, caster_uid, target_uid, "skill", damage, crit, blocked))
            elif opcode == 0xB071 and len(data) >= 10 and data[0] == 1:
                cast_id = int.from_bytes(data[1:5], "little")
                meta = self.cast_meta.get(cast_id)
                if meta is not None:
                    skill_id, caster_uid, default_target, _ = meta
                    parsed_hits = self._parse_vsro_hits(data, 9) if len(data) >= 16 else []
                    if parsed_hits:
                        for t_uid, dmg, is_crit, is_blk in parsed_hits[:4]:
                            self.event_seq += 1
                            self.raw_events.append((now, self.event_seq, cast_id, skill_id, caster_uid, t_uid or default_target, "hit", dmg, is_crit, is_blk))
            elif opcode == 0xB021 and len(data) >= 5:
                uid = int.from_bytes(data[0:4], "little")
                if uid > 0:
                    prev = self.entity_motion.get(uid)
                    if prev is not None:
                        self.entity_motion[uid] = (prev[0], prev[1], prev[2], True, now)
            elif opcode == 0xB0BD and len(data) >= 12:
                target_uid = int.from_bytes(data[0:4], "little")
                skill_id = int.from_bytes(data[4:8], "little")
                if skill_id > 0:
                    if len(self.buff_started) >= 128:
                        self.buff_started.clear()
                    self.buff_started[skill_id] = now
                    if target_uid > 0:
                        if len(self.entity_buffs) >= 64:
                            self.entity_buffs.clear()
                        eb = self.entity_buffs.setdefault(target_uid, {})
                        if len(eb) < 24:
                            eb[skill_id] = now
                    self.event_seq += 1
                    self.raw_events.append((now, self.event_seq, 0, skill_id, target_uid, target_uid, "buff", None, None, None))
            elif opcode == 0xB072 and len(data) >= 6 and data[0] == 1:
                skill_id = int.from_bytes(data[2:6], "little")
                self.buff_started.pop(skill_id, None)
                for eb in self.entity_buffs.values():
                    eb.pop(skill_id, None)
        except (IndexError, ValueError, TypeError):
            pass

    def observe_entity(self, uid, x, y, now):
        """Track heading and moving state for any nearby entity across frames."""
        if not (isinstance(uid, int) and uid > 0 and isinstance(x, (int, float)) and isinstance(y, (int, float))):
            return None, False
        if not (math.isfinite(x) and math.isfinite(y)):
            return None, False
        prev = self.entity_motion.get(uid)
        heading = prev[2] if prev is not None else 0.0
        moving = False
        if prev is not None:
            px, py, phead, pmov, pat = prev
            dx, dy = float(x) - px, float(y) - py
            dist = math.hypot(dx, dy)
            dt = max(0.05, now - pat)
            if 0.08 < dist < 80.0:
                heading = round(math.atan2(dx, dy), 4)
                moving = (dist / dt) > 0.2
            elif pmov and (now - pat) < 1.2:
                moving = True
        if len(self.entity_motion) >= 256 and uid not in self.entity_motion:
            self.entity_motion.clear()
        self.entity_motion[uid] = (float(x), float(y), heading, moving, now)
        return heading, moving

    def recent_active_skill(self, uid, now):
        rec = self.last_cast_by_uid.get(uid)
        if rec is not None and (now - rec[1]) <= 2.2:
            return rec[0]
        return None

    def observed_buffs_for(self, uid, now):
        eb = self.entity_buffs.get(uid)
        if not eb:
            return []
        out = []
        for sid, started in list(eb.items()):
            if now - started > 600.0:
                eb.pop(sid, None)
                continue
            name, element = self._skill_info(sid)
            out.append({"id": int(sid), "name": name, "element": element})
        return out[:24]

    def observe_self(self, x, y, now):
        if not (isinstance(x, (int, float)) and isinstance(y, (int, float)) and math.isfinite(x) and math.isfinite(y)):
            return self.heading, False
        if self.last_self_pos is not None:
            px, py, pat = self.last_self_pos
            dx, dy = float(x) - px, float(y) - py
            dist = math.hypot(dx, dy)
            dt = max(0.05, now - pat)
            if 0.08 < dist < 80.0:
                self.heading = round(math.atan2(dx, dy), 4)
                self.moving = (dist / dt) > 0.25
            else:
                self.moving = False
        self.last_self_pos = (float(x), float(y), now)
        return self.heading, self.moving

    def _skill_info(self, skill_id):
        cached = self.skill_cache.get(skill_id)
        if cached is not None:
            return cached
        info = optional_read("get_skill", skill_id)
        name = None
        servername = ""
        if isinstance(info, dict):
            raw_name = info.get("name")
            if isinstance(raw_name, str) and raw_name.strip():
                name = raw_name.strip()[:120]
            servername = str(info.get("servername") or "")
        if name is None:
            name = f"Skill #{skill_id}"
        result = (name, _world3d_skill_element(name, servername))
        if len(self.skill_cache) >= 256:
            self.skill_cache.clear()
        self.skill_cache[skill_id] = result
        return result

    def recent_effects(self, entity_coords, now):
        out = []
        cutoff = now - 6.0
        for ev in list(self.raw_events):
            ev_at, seq, cast_id, skill_id, caster_uid, target_uid, kind, damage, crit, blocked = ev
            if ev_at < cutoff:
                continue
            src = entity_coords.get(caster_uid)
            if src is None:
                continue
            tgt = entity_coords.get(target_uid)
            name, element = self._skill_info(skill_id)
            entry = {
                "id": f"{kind}-{cast_id or seq}-{skill_id}",
                "at": int(ev_at),
                "skill_id": int(skill_id),
                "source_uid": int(caster_uid) if caster_uid > 0 else None,
                "target_uid": int(target_uid) if target_uid > 0 else None,
                "name": name,
                "kind": kind,
                "element": element,
                "source_x": float(src[0]),
                "source_y": float(src[1]),
                "source_z": float(src[2]) if src[2] is not None else None,
            }
            if tgt is not None:
                entry["target_x"] = float(tgt[0])
                entry["target_y"] = float(tgt[1])
                entry["target_z"] = float(tgt[2]) if tgt[2] is not None else None
            if isinstance(damage, int) and damage > 0:
                entry["damage"] = damage
            if crit is True:
                entry["critical"] = True
            if blocked is True:
                entry["blocked"] = True
            out.append(entry)
        return out[-32:]


world3d_combat = World3dCombatObserver()


def _world3d_teleport_destinations(config, me, npc):
    """Resolve real teleport destinations & fares from phBot's read-only server teleport catalog."""
    servername = str(npc.get("servername") or "").strip()
    npc_name = str(npc.get("name") or "").strip()
    if not servername and not npc_name:
        return None, []
    try:
        import sqlite3
    except ImportError:
        return None, []
    try:
        path = native_catalog_path(config, "teleport_catalogs", me.get("server"))
        if path is None:
            return None, []
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.15)
        try:
            rows = db.execute(
                "SELECT DISTINCT origin.id, target.id, target.name, origin.gold "
                "FROM teleport origin "
                "JOIN teleport target ON target.id=origin.destination "
                "WHERE origin.servername COLLATE BINARY=?1 OR origin.name COLLATE BINARY=?2 "
                "LIMIT 32",
                (servername, npc_name),
            ).fetchall()
        finally:
            db.close()
        if not rows:
            return None, []
        source_id = int(rows[0][0]) if isinstance(rows[0][0], int) and rows[0][0] > 0 else None
        dests = []
        seen = set()
        for _src_id, dest_id, dest_name, gold in rows:
            if not (isinstance(dest_id, int) and dest_id > 0) or dest_id in seen:
                continue
            label_text = social_label(dest_name)
            if not label_text or label_text == "xxx":
                continue
            seen.add(dest_id)
            opt = {"id": dest_id, "name": label_text[:120]}
            if isinstance(gold, int) and gold >= 0:
                opt["gold"] = gold
            dests.append(opt)
        return source_id, dests
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None, []


def world3d_snapshot(config, me):
    """Build a bounded live 3D actor, buff, target, pet, effect and usable-teleport frame from phBot readers."""
    now = time.time()
    pos = optional_read("get_position") or {}
    region = pos.get("region", me.get("region"))
    if isinstance(region, int) and -32768 <= region < 0:
        region = region & 0xFFFF
    sx = pos.get("x", me.get("x"))
    sy = pos.get("y", me.get("y"))
    sz = pos.get("z", me.get("z"))
    heading, moving = world3d_combat.observe_self(sx, sy, now)
    self_uid = me.get("player_id")
    berserk_raw = me.get("berserk") if isinstance(me.get("berserk"), int) else me.get("zerk")
    scene = {
        "x": sx,
        "y": sy,
        "z": sz,
        "region": region if isinstance(region, int) and 0 <= region <= 65535 else None,
        "heading": heading,
        "moving": moving,
        "model": me.get("model") if isinstance(me.get("model"), int) and me["model"] > 0 else None,
        "sp": int(me["sp"]) if isinstance(me.get("sp"), int) and me["sp"] >= 0 else None,
        "berserk": max(0, min(5, int(berserk_raw))) if isinstance(berserk_raw, int) else None,
        "gold": int(me["gold"]) if isinstance(me.get("gold"), int) and me["gold"] >= 0 else None,
        "active_skill": world3d_combat.recent_active_skill(self_uid, now) if isinstance(self_uid, int) and self_uid > 0 else None,
        "buffs": [],
        "party": [],
        "players": [],
        "monsters": [],
        "npcs": [],
        "pets": [],
        "teleports": [],
        "effects": [],
    }

    entity_coords = {}
    if isinstance(self_uid, int) and self_uid > 0 and isinstance(sx, (int, float)) and isinstance(sy, (int, float)):
        entity_coords[self_uid] = (float(sx), float(sy), float(sz) if isinstance(sz, (int, float)) else None)

    raw_buffs = optional_read("get_active_skills") or {}
    if isinstance(raw_buffs, dict):
        for sid, info in list(raw_buffs.items())[:64]:
            if isinstance(info, dict) and isinstance(info.get("name"), str) and info["name"].strip():
                bname = info["name"].strip()[:120]
                entry = {"name": bname, "element": _world3d_skill_element(bname, str(info.get("servername") or ""))}
                if isinstance(sid, int) and sid > 0:
                    entry["id"] = sid
                dur = info.get("duration")
                if not isinstance(dur, (int, float)):
                    dur = info.get("time")
                if isinstance(dur, (int, float)) and math.isfinite(dur) and 0 < dur <= 864000:
                    started = world3d_combat.buff_started.get(sid) if isinstance(sid, int) else None
                    rem = max(0.0, float(dur) - max(0.0, now - started)) if started else float(dur)
                    entry["remaining_seconds"] = round(rem, 1)
                scene["buffs"].append(entry)

    raw_party = optional_read("get_party") or {}
    raw_monsters = optional_read("get_monsters") or {}
    raw_npcs = optional_read("get_npcs") or {}
    players_raw, _ = nearby_player_source(config, me)
    layers = nearby_snapshot(me, raw_party, players_raw, raw_monsters, raw_npcs)

    # Build lookup indexes from raw phBot dicts to enrich normalized layer records with uid, hp, rank, guild.
    monster_by_pos = {}
    if isinstance(raw_monsters, dict):
        for uid, m in raw_monsters.items():
            if not isinstance(m, dict):
                continue
            mx, my = m.get("x"), m.get("y")
            if isinstance(uid, int) and uid > 0 and isinstance(mx, (int, float)) and isinstance(my, (int, float)):
                mz = float(m["z"]) if isinstance(m.get("z"), (int, float)) else None
                entity_coords[uid] = (float(mx), float(my), mz)
                monster_by_pos[(m.get("name"), round(float(mx), 1), round(float(my), 1))] = (uid, m)

    npc_by_pos = {}
    if isinstance(raw_npcs, dict):
        for uid, n in raw_npcs.items():
            if not isinstance(n, dict):
                continue
            nx, ny = n.get("x"), n.get("y")
            if isinstance(uid, int) and uid > 0 and isinstance(nx, (int, float)) and isinstance(ny, (int, float)):
                nz = float(n["z"]) if isinstance(n.get("z"), (int, float)) else None
                entity_coords[uid] = (float(nx), float(ny), nz)
                npc_by_pos[(n.get("name"), round(float(nx), 1), round(float(ny), 1))] = (uid, n)

    player_by_name = {}
    if isinstance(players_raw, dict):
        for uid, p in players_raw.items():
            if not isinstance(p, dict) or not isinstance(p.get("name"), str):
                continue
            px, py = p.get("x"), p.get("y")
            if isinstance(uid, int) and uid > 0 and isinstance(px, (int, float)) and isinstance(py, (int, float)):
                pz = float(p["z"]) if isinstance(p.get("z"), (int, float)) else None
                entity_coords[uid] = (float(px), float(py), pz)
            player_by_name[p["name"].lower()] = (uid if isinstance(uid, int) and uid > 0 else None, p)

    party_by_name = {}
    if isinstance(raw_party, dict):
        for pid, p in raw_party.items():
            if isinstance(p, dict) and isinstance(p.get("name"), str):
                party_by_name[p["name"].lower()] = (pid if isinstance(pid, int) and pid > 0 else None, p)

    for key in ("party", "players", "monsters", "npcs"):
        for item in (layers.get(key) or [])[:128]:
            entry = {
                "name": item["name"],
                "region": item["region"],
                "x": item["x"],
                "y": item["y"],
            }
            for opt in ("z", "level", "model", "estimated"):
                if opt in item and item[opt] is not None:
                    entry[opt] = item[opt]
            if key == "monsters":
                match = monster_by_pos.get((item["name"], round(float(item["x"]), 1), round(float(item["y"]), 1)))
                if match is not None:
                    uid, raw_m = match
                    entry["uid"] = uid
                    if "model" not in entry and isinstance(raw_m.get("model"), int) and raw_m["model"] > 0:
                        entry["model"] = raw_m["model"]
                    if isinstance(raw_m.get("hp"), (int, float)) and raw_m["hp"] >= 0:
                        entry["hp"] = float(raw_m["hp"])
                    m_max = raw_m.get("max_hp") if isinstance(raw_m.get("max_hp"), (int, float)) else raw_m.get("hp_max")
                    if isinstance(m_max, (int, float)) and m_max > 0:
                        entry["hp_max"] = float(m_max)
                    mtype = raw_m.get("type")
                    if isinstance(mtype, int) and mtype in WORLD3D_MONSTER_RANKS:
                        entry["kind"] = WORLD3D_MONSTER_RANKS[mtype]
            elif key == "npcs":
                match = npc_by_pos.get((item["name"], round(float(item["x"]), 1), round(float(item["y"]), 1)))
                if match is not None:
                    entry["uid"] = match[0]
                    raw_n = match[1]
                    if "model" not in entry and isinstance(raw_n.get("model"), int) and raw_n["model"] > 0:
                        entry["model"] = raw_n["model"]
            elif key in ("party", "players"):
                low = item["name"].lower()
                pm = player_by_name.get(low)
                if pm is not None:
                    uid, raw_p = pm
                    if uid is not None:
                        entry["uid"] = uid
                    if isinstance(raw_p.get("guild"), str) and raw_p["guild"].strip():
                        entry["guild"] = raw_p["guild"].strip()[:120]
                    if isinstance(raw_p.get("model"), int) and raw_p["model"] > 0:
                        entry["model"] = raw_p["model"]
                if key == "party" and low in party_by_name:
                    _, raw_pt = party_by_name[low]
                    if "guild" not in entry and isinstance(raw_pt.get("guild"), str) and raw_pt["guild"].strip():
                        entry["guild"] = raw_pt["guild"].strip()[:120]
                    if "level" not in entry and isinstance(raw_pt.get("level"), int) and raw_pt["level"] > 0:
                        entry["level"] = raw_pt["level"]
                    hp_pct = raw_pt.get("hp_percent")
                    if isinstance(hp_pct, (int, float)) and 0 <= hp_pct <= 100:
                        # phBot reports party hp_percent in tenths (0..10); scale to 0..100%.
                        scaled = float(hp_pct) * 10.0 if hp_pct <= 10 else float(hp_pct)
                        entry.setdefault("hp", scaled)
                        entry.setdefault("hp_max", 100.0)
                    mp_pct = raw_pt.get("mp_percent")
                    if isinstance(mp_pct, (int, float)) and 0 <= mp_pct <= 100:
                        scaled_mp = float(mp_pct) * 10.0 if mp_pct <= 10 else float(mp_pct)
                        entry.setdefault("mp", scaled_mp)
                        entry.setdefault("mp_max", 100.0)
            uid_val = entry.get("uid")
            if isinstance(uid_val, int) and uid_val > 0:
                e_head, e_mov = world3d_combat.observe_entity(uid_val, entry["x"], entry["y"], now)
                if e_head is not None:
                    entry["heading"] = e_head
                if e_mov:
                    entry["moving"] = True
                active_sk = world3d_combat.recent_active_skill(uid_val, now)
                if active_sk is not None:
                    entry["active_skill"] = active_sk
                if key in ("party", "players"):
                    obs_buffs = world3d_combat.observed_buffs_for(uid_val, now)
                    if obs_buffs:
                        entry["buffs"] = obs_buffs
            scene[key].append(entry)

    # Resolve currently selected target when observed via 0xB045.
    sel_uid = world3d_combat.selected_uid
    if isinstance(sel_uid, int) and sel_uid > 0:
        if isinstance(raw_monsters, dict) and isinstance(raw_monsters.get(sel_uid), dict):
            tm = raw_monsters[sel_uid]
            tname = social_label(tm.get("name"))
            if tname:
                mtype = tm.get("type")
                t_max = tm.get("max_hp") if isinstance(tm.get("max_hp"), (int, float)) else tm.get("hp_max")
                scene["target"] = {
                    "uid": sel_uid,
                    "name": tname[:120],
                    "kind": WORLD3D_MONSTER_RANKS.get(mtype, "normal") if isinstance(mtype, int) else "monster",
                    "level": int(tm["level"]) if isinstance(tm.get("level"), int) and tm["level"] > 0 else None,
                    "hp": float(tm["hp"]) if isinstance(tm.get("hp"), (int, float)) and tm["hp"] >= 0 else None,
                    "hp_max": float(t_max) if isinstance(t_max, (int, float)) and t_max > 0 else None,
                }
        elif isinstance(raw_npcs, dict) and isinstance(raw_npcs.get(sel_uid), dict):
            tn = raw_npcs[sel_uid]
            tname = social_label(tn.get("name"))
            if tname:
                scene["target"] = {"uid": sel_uid, "name": tname[:120], "kind": "npc"}
        elif isinstance(players_raw, dict) and isinstance(players_raw.get(sel_uid), dict):
            tp = players_raw[sel_uid]
            tname = social_label(tp.get("name"))
            if tname:
                scene["target"] = {"uid": sel_uid, "name": tname[:120], "kind": "player"}

    if isinstance(raw_npcs, dict) and callable(getattr(phBot, "get_teleport_data", None)):
        for uid, npc in list(raw_npcs.items())[:64]:
            if not isinstance(npc, dict):
                continue
            model = npc.get("model")
            name = npc.get("name")
            if not (isinstance(model, int) and model > 0 and isinstance(name, str) and name.strip()):
                continue
            servername = str(npc.get("servername") or "")
            if "GATE" not in servername.upper() and "TELEPORT" not in servername.upper() and "PORTAL" not in servername.upper():
                continue
            nx, ny = npc.get("x"), npc.get("y")
            nreg = npc.get("region", scene["region"])
            if isinstance(nreg, int) and -32768 <= nreg < 0:
                nreg = nreg & 0xFFFF
            if isinstance(nx, (int, float)) and isinstance(ny, (int, float)) and isinstance(nreg, int):
                cat_src_id, dests = _world3d_teleport_destinations(config, me, npc)
                source_id = cat_src_id if cat_src_id else (int(uid) if isinstance(uid, int) and uid > 0 else model)
                scene["teleports"].append({
                    "source_id": source_id,
                    "name": name.strip()[:120],
                    "region": nreg,
                    "x": float(nx),
                    "y": float(ny),
                    "z": float(npc["z"]) if isinstance(npc.get("z"), (int, float)) else None,
                    "destinations": dests,
                })

    raw_pets = optional_read("get_pets") or {}
    if isinstance(raw_pets, dict):
        for uid, pet in list(raw_pets.items())[:16]:
            if isinstance(pet, dict) and isinstance(pet.get("name"), str) and pet["name"].strip():
                px = pet.get("x", scene["x"])
                py = pet.get("y", scene["y"])
                if isinstance(px, (int, float)) and isinstance(py, (int, float)) and scene["region"] is not None:
                    pentry = {
                        "uid": int(uid) if isinstance(uid, int) and uid > 0 else None,
                        "name": pet["name"].strip()[:120],
                        "kind": str(pet.get("type") or "pick")[:40],
                        "region": scene["region"],
                        "x": float(px),
                        "y": float(py),
                        "z": float(pet["z"]) if isinstance(pet.get("z"), (int, float)) else scene["z"],
                        "hp": float(pet["hp"]) if isinstance(pet.get("hp"), (int, float)) else None,
                        "hp_max": float(pet["hp_max"]) if isinstance(pet.get("hp_max"), (int, float)) else None,
                    }
                    if isinstance(pet.get("model"), int) and pet["model"] > 0:
                        pentry["model"] = pet["model"]
                    scene["pets"].append(pentry)

    scene["effects"] = world3d_combat.recent_effects(entity_coords, now)
    return scene


class World3dLivePublisher:
    def __init__(self):
        self.next_poll = 0
        self.worker = None
        self.pending = queue.Queue(maxsize=1)
        self.last_claim_monotonic = 0.0

    def poll(self, config, target, session):
        try:
            response = post(config, target, "3d/live/next", expected_credential=session[0][-1])
            claim = response.get("claim")
            if type(claim) is int and claim > 0:
                self.last_claim_monotonic = time.monotonic()
                self.pending.put_nowait((config, target, session, claim))
        except error.HTTPError as exc:
            exc.close()
        except (OSError, ValueError, AttributeError, queue.Full):
            pass

    def send(self, config, body, credential):
        try:
            post(config, body, "3d/frame", expected_credential=credential)
        except error.HTTPError as exc:
            exc.close()
        except (OSError, ValueError):
            pass

    def tick(self, config, now):
        if (game_loading or (self.worker and self.worker.is_alive())
                or (self.pending.empty() and now < self.next_poll)):
            return
        try:
            job = self.pending.get_nowait()
        except queue.Empty:
            job = None
        self.next_poll = now + 1
        me = get_character_data() or {}
        if not selected(config, me):
            return
        scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
        confirmed = last_confirmed_game_frame
        if not confirmed or confirmed[0] != scope or active_game_frame != confirmed:
            return
        target = {"server": me["server"], "name": me["name"], "at": confirmed[1]}
        session = (scope, game_epoch)
        if job is None:
            self.worker = threading.Thread(target=self.poll, args=(config, target, session), daemon=True)
        else:
            proposed_config, proposed_target, proposed_session, claim = job
            if (config, target, session) != (proposed_config, proposed_target, proposed_session) or read_config() != config:
                return
            body = dict(target, claim=claim, scene=world3d_snapshot(config, me))
            self.worker = threading.Thread(target=self.send, args=(config, body, session[0][-1]), daemon=True)
        self.worker.start()


world3d_publisher = World3dLivePublisher()


def execute_walk_to(cfg, me, cmd):
    if not action_enabled(cfg, me, "walk_to"):
        return False
    params = cmd.get("parameters")
    if not isinstance(params, dict):
        return False
    scope = event_scope(cfg, me["server"], me["name"], me.get("account_id"))
    if not active_game_frame or active_game_frame[0] != scope or cmd.get("_local_session") != (scope, game_epoch):
        return False
    # Click-to-walk is strictly permitted only while the bot is stopped and alive.
    if callable(getattr(phBot, "get_status", None)) and phBot.get_status() == "botting":
        return False
    if me.get("dead") is True or (isinstance(me.get("hp"), (int, float)) and me["hp"] <= 0):
        return False
    x, y = params.get("x"), params.get("y")
    z = params.get("z", me.get("z", 0.0))
    expected_region = params.get("expected_region")
    if not (isinstance(x, (int, float)) and isinstance(y, (int, float)) and isinstance(expected_region, int)):
        return False
    if not (math.isfinite(x) and math.isfinite(y) and (z is None or (isinstance(z, (int, float)) and math.isfinite(z)))):
        return False
    pos = optional_read("get_position") or me
    cur_x, cur_y = pos.get("x"), pos.get("y")
    if isinstance(cur_x, (int, float)) and isinstance(cur_y, (int, float)) and math.hypot(x - cur_x, y - cur_y) > 500.0:
        return False
    cur_reg = pos.get("region", me.get("region"))
    if isinstance(cur_reg, int) and -32768 <= cur_reg < 0:
        cur_reg = cur_reg & 0xFFFF
    if cur_reg is not None and (cur_reg >= 0x8000 or expected_region >= 0x8000) and cur_reg != expected_region:
        return False
    phBot.move_to(float(x), float(y), float(z or 0.0))
    return True


def execute_use_teleport(cfg, me, cmd):
    if not action_enabled(cfg, me, "use_teleport"):
        return False
    params = cmd.get("parameters")
    if not isinstance(params, dict):
        return False
    scope = event_scope(cfg, me["server"], me["name"], me.get("account_id"))
    if not active_game_frame or active_game_frame[0] != scope or cmd.get("_local_session") != (scope, game_epoch):
        return False
    if me.get("dead") is True or (isinstance(me.get("hp"), (int, float)) and me["hp"] <= 0):
        return False
    source_id = params.get("source_id")
    destination_id = params.get("destination_id")
    if not (type(source_id) is int and source_id > 0 and type(destination_id) is int and destination_id > 0):
        return False
    result = phBot.use_teleport(source_id, destination_id)
    return result is not False


def setting_enabled(config, me, setting, native):
    if not callable(getattr(phBot, native, None)) or not command_enabled(config, me):
        return False
    if "command_characters" not in config:
        return True
    return any(
        matches([entry], me) and isinstance(entry.get("settings"), list)
        and setting in entry["settings"]
        for entry in (config.get("command_characters") or [])
    )


def radius_enabled(config, me):
    return setting_enabled(config, me, "training_radius", "set_training_radius")


NATIVE_ACTIONS = {
    "return_to_town": "use_return_scroll",
    "disconnect": "disconnect",
    "sort_inventory": "sort_inventory",
    "start_trace": "start_trace",
    "stop_trace": "stop_trace",
    "start_trade": "start_trade",
    "stop_trade": "stop_trade",
    "add_alchemy_plus": "add_alchemy",
    "start_alchemy": "start_alchemy",
    "stop_alchemy": "stop_alchemy",
    "clear_alchemy_queue": "reset_alchemy",
    "reverse_return": "reverse_return",
    "leave_party": "inject_joymax",
    "job_suit_on": "inject_joymax",
    "job_suit_off": "inject_joymax",
    "donate_guild_gp": "inject_joymax",
    "invite_guild_member": "inject_joymax",
    "walk_to": "move_to",
    "use_teleport": "use_teleport",
}


def action_entry(config, me, action):
    if not command_enabled(config, me) or not callable(getattr(phBot, NATIVE_ACTIONS[action], None)):
        return None
    if "command_characters" not in config:
        return {"reverse_party": True} if action == "reverse_return" else {}
    characters = config["command_characters"]
    if not isinstance(characters, list):
        return None
    return next((
        entry for entry in characters
        if matches([entry], me) and isinstance(entry.get("actions"), list) and action in entry["actions"]
    ), None)


def action_enabled(config, me, action):
    return action_entry(config, me, action) is not None


# phBot's reverse API takes these native modes and exact party or place names.
REVERSE_MODES = {"last_return": 0, "last_death": 1, "party_member": 2, "place": 3}
REVERSE_SCROLL = "ITEM_MALL_REVERSE_RETURN_SCROLL"
REVERSE_SCROLL_TYPE = (3, 3, 3)
REVERSE_WAIT = 90
REVERSE_ARRIVAL_WAIT = 12
UNREAD_REVERSE_INPUT = object()
ReversePartyTarget = namedtuple("ReversePartyTarget", "member name player party_epoch")
ReverseArrival = namedtuple("ReverseArrival", "config entry command session deadline teleport_epoch origin point party scrolls")


def reverse_destination_point(raw_region, raw_x, raw_y, raw_z):
    try:
        region = social_region(int(raw_region))
        x, y, z = float(raw_x), float(raw_y), float(raw_z) / 10
    except ValueError:
        return None
    point = spawn_point(region, x, y)
    return (*point, z) if point is not None and abs(z) <= 1_000_000 else None


def reverse_place_rules(path):
    if path.name.lower() != "refoptionalteleport.txt" or not path.is_absolute() or not path.is_file():
        return None
    max_bytes = 1024 * 1024
    with path.open("rb") as source:
        raw = source.read(max_bytes + 1)
    if len(raw) > max_bytes:
        return None
    encoding = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
    rules = {}
    for line in raw.decode(encoding).splitlines():
        if not line.strip() or line.lstrip().startswith("//"):
            continue
        # vSRO Media RefOptionalTeleport. Position is X, height, Y.
        (service, raw_id, _object, zone, region, x, z, y, world, _region_group,
         _map_point, low, high, param1, _desc1, param2, _desc2, param3, _desc3) = line.split("\t")
        native_id, minimum, maximum = int(raw_id), int(low), int(high)
        if (not 0 < native_id < 2**32 or native_id in rules or not valid_label(zone, 64)
                or zone.strip() != zone or not (0 <= minimum <= 65535 and 0 <= maximum <= 65535)
                or (maximum > 0 and minimum > maximum)):
            return None
        enabled = service == "1" and world == "1" and (param1, param2, param3) == ("-1", "-1", "-1")
        point = reverse_destination_point(region, x, y, z) if enabled else None
        rules[native_id] = (zone, enabled, minimum, maximum, point)
    return rules


def native_reverse_places(config, me):
    server = me["server"]
    sources = config.get("reverse_place_files")
    source = sources.get(server) if isinstance(sources, dict) else None
    if "reverse_place_files" not in config and server and valid_profile_name(server):
        source = str(CONFIG.parent.resolve() / "SrosterReverse" / server / "refoptionalteleport.txt")
    level = social_int(me.get("level"), 1, 255)
    if not isinstance(source, str) or level is None:
        return None
    locale = me.get("locale")
    if (optional_read("get_locale") if type(locale) is not int else locale) != VSRO:
        return None
    try:
        import sqlite3
    except ImportError:
        return None
    try:
        database = native_catalog_path(config, "teleport_catalogs", server)
        if database is None:
            return None
        rules = reverse_place_rules(Path(source))
        if rules is None:
            return None
        db = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True, timeout=0.2)
        try:
            columns = db.execute("PRAGMA table_info(reverseteleport)").fetchall()
            if [column[1] for column in columns if column[5]] != ["id"]:
                return None
            rows = db.execute("SELECT id,zone,name FROM reverseteleport ORDER BY id LIMIT 2049").fetchall()
        finally:
            db.close()
    except (OSError, ValueError, RuntimeError, sqlite3.Error):
        return None
    if len(rows) > 2048:
        return None

    # phBot dispatches by name. Exclude names whose match could be ambiguous
    # even when one of the corresponding targets is currently unavailable.
    name_counts = Counter(name.casefold() for _, _, name in rows if isinstance(name, str))
    matched = False
    places = {}
    for native_id, zone, name in rows:
        rule = rules.get(native_id) if type(native_id) is int else None
        if rule is None or zone != rule[0]:
            continue
        matched = True
        _, enabled, minimum, maximum, point = rule
        if (enabled and minimum <= level and (not maximum or level <= maximum)
                and valid_label(name, 64) and name.strip() == name and name_counts[name.casefold()] == 1):
            places[name] = point
    if not matched and rows:
        return None
    return dict(list(places.items())[:128])


def reverse_scroll_count(entry, bag=UNREAD_REVERSE_INPUT):
    if bag is UNREAD_REVERSE_INPUT:
        bag = optional_read("get_inventory")
    slots = complete_inventory_slots(bag)
    if not slots:
        return None

    extra_codes = entry.get("reverse_scroll_codes", [])
    if not isinstance(extra_codes, list) or not all(
        valid_label(code, 128) and code == code.strip() for code in extra_codes
    ):
        return None
    codes = {REVERSE_SCROLL}
    for code in set(extra_codes) - codes:
        # The publisher config records phBot acceptance separately. The type
        # triplet is a catalog consistency check shared by other consumables.
        native = optional_read("get_item_string", code)
        if (not isinstance(native, dict) or native.get("servername") != code
                or tuple(social_int(native.get(field), 0, 255) for field in ("tid1", "tid2", "tid3")) != REVERSE_SCROLL_TYPE):
            return None
        codes.add(code)

    count = 0
    for item in slots[BAG_START:]:
        if empty_inventory_slot(item):
            continue
        if not isinstance(item, dict):
            return None
        code = carried_item_code(item)
        if code is None:
            return None
        if code not in codes:
            continue
        quantity = social_int(item.get("quantity"), 1, 2**32 - 1)
        if quantity is None:
            return None
        count += quantity
    return social_int(count, 0, 2**32 - 1)


def reverse_party_members(me, native=UNREAD_REVERSE_INPUT):
    if native is UNREAD_REVERSE_INPUT:
        native = optional_read("get_party")
    if not isinstance(native, dict):
        return None
    members = [(member, row) for key, row in native.items() if isinstance(row, dict)
               and (member := social_int(key, 1, 2**32 - 1)) is not None
               and valid_label(row.get("name"), 64) and row["name"].strip() == row["name"]]
    reporter = me["name"].casefold()
    names = Counter(row["name"].casefold() for _, row in members)
    return dict(sorted((row["name"], (member, row)) for member, row in members
                       if names[row["name"].casefold()] == 1 and row["name"].casefold() != reporter
                       and row.get("hp_percent") != 0)[:128])


def reverse_state(entry, me, now, *, bag=UNREAD_REVERSE_INPUT, party=UNREAD_REVERSE_INPUT):
    count = reverse_scroll_count(entry, bag)
    if count is None:
        return {}, {}
    result = {"reverse_scrolls": count, "reverse_busy": now < next_reverse}
    members = reverse_party_members(me, party) if entry.get("reverse_party") is True else None
    if members is not None:
        result["reverse_party_targets"] = list(members)
    return result, members or {}


def reverse_frame(config, me):
    entry = action_entry(config, me, "reverse_return")
    if entry is None:
        return {}, {}, {}
    result, members = reverse_state(entry, me, time.monotonic())
    if not result:
        return {}, {}, {}
    points = {}
    if "reverse_places" in entry:
        places = entry["reverse_places"]
        if isinstance(places, list) and len(places) <= 128 and all(
            valid_label(place) and place == place.strip() for place in places
        ):
            result["reverse_places"] = sorted(set(places))
    elif (places := native_reverse_places(config, me)) is not None:
        result["reverse_places"] = list(places)
        points = places
    return result, points, members


def reverse_options(config, me):
    return reverse_frame(config, me)[0]


def native_position():
    native = optional_read("get_position")
    if not isinstance(native, dict) or not (region := social_region(native.get("region"))):
        return None
    coords = tuple(native.get(axis) for axis in ("x", "y", "z"))
    return (region, *coords) if all(type(v) in (int, float) and abs(v) <= 1_000_000 for v in coords) else None


def near_travel_position(position, point):
    return (position is not None and position[0] == point[0]
            and math.hypot(position[1] - point[1], position[2] - point[2]) <= 6
            and abs(position[3] - point[3]) <= 3)


def near_reverse_party_member(position, member):
    if position is None or social_int(member.get("player_id"), 1, 2**32 - 1) is None:
        return False
    region, x, y, z = position
    px, py, pz = member.get("x"), member.get("y"), member.get("z")
    member_region = member.get("region")
    return (outdoor_map_region(x, y) == region and outdoor_map_region(px, py) == region
            and (px, py) != (0, 0) and (member_region is None or social_region(member_region) == region)
            and math.hypot(x - px, y - py) <= 6
            and (pz is None or type(pz) in (int, float) and abs(z - pz) <= 3))


def arrived_at_reverse_party_member(me, position, waiting):
    target = waiting.party
    if (position is None or waiting.origin is None or party_observation.revision_epoch != target.party_epoch
            or (position[0] == waiting.origin[0]
                and math.hypot(position[1] - waiting.origin[1], position[2] - waiting.origin[2]) <= 6)):
        return False
    row = (reverse_party_members(me) or {}).get(target.name)
    return (row is not None and row[0] == target.member
            and (target.player is None or row[1].get("player_id") == target.player)
            and near_reverse_party_member(position, row[1]))


def use_reverse(config, me, cmd):
    global next_reverse, next_report, reverse_arrival
    parameters = cmd.get("parameters")
    if not isinstance(parameters, dict) or me.get("dead") is True or town_arrival is not None:
        return False
    mode = parameters.get("mode")
    if not isinstance(mode, str) or mode not in REVERSE_MODES:
        return False
    target_key = {"party_member": "reverse_party_targets", "place": "reverse_places"}.get(mode)
    keys = {"mode", "expected_scrolls"}
    if target_key is not None:
        keys.add("target")
    expected = parameters.get("expected_scrolls")
    if set(parameters) != keys or type(expected) is not int or expected <= 0:
        return False
    current, points, members = reverse_frame(config, me)
    if (current.get("reverse_busy") is not False or current.get("reverse_scrolls") != expected
            or not same_game_session(config, me, cmd)):
        return False
    target = parameters.get("target", "")
    if target_key is not None and target not in current.get(target_key, []):
        return False
    point = points.get(target) if mode == "place" else None
    party = None
    observe_party = (mode == "party_member" and cmd.get("observe_party_reverse_arrival") is True
                     and native_pick_locale(me) == VSRO)
    party_member = members.get(target) if observe_party else None
    origin = native_position() if point is not None or party_member is not None else None
    if party_member is not None and origin is not None and not near_reverse_party_member(origin, party_member[1]):
        member, row = party_member
        party = ReversePartyTarget(member, target, social_int(row.get("player_id"), 1, 2**32 - 1), party_observation.revision_epoch)
    teleport_epoch = gold_location_epoch
    now = time.monotonic()
    # An accepted or uncertain native call can spend a scroll before inventory catches up.
    next_reverse = now + REVERSE_WAIT
    next_report = now + 1
    result = phBot.reverse_return(REVERSE_MODES[mode], target)
    if result is False:
        next_reverse = 0
    if result is not True:
        return False
    if party is not None or (point is not None and origin is not None and not near_travel_position(origin, point)):
        wait = min(REVERSE_ARRIVAL_WAIT, cmd["expires"] - time.time() - 2)
        if wait > 0:
            entry = action_entry(config, me, "reverse_return")
            reverse_arrival = ReverseArrival(config, entry, cmd["id"], cmd["_local_session"],
                                             time.monotonic() + wait, teleport_epoch, origin, point, party, expected)
            return None
    return True


def check_reverse_arrival():
    global reverse_arrival, next_report
    waiting = reverse_arrival
    if waiting is None:
        return
    if game_loading or active_game_frame is None or (active_game_frame[0], game_epoch) != waiting.session:
        reverse_arrival = None
        return
    expired = time.monotonic() >= waiting.deadline
    teleports = gold_location_epoch - waiting.teleport_epoch
    if not expired and teleports == 0:
        return
    me = optional_read("get_character_data")
    if not isinstance(me, dict) or not me.get("name") or not me.get("server"):
        if expired:
            reverse_arrival = None
        return
    try:
        scope = event_scope(waiting.config, me["server"], me["name"], me.get("account_id"))
    except (OSError, ValueError):
        reverse_arrival = None
        return
    if scope != waiting.session[0]:
        reverse_arrival = None
        return
    arrived = False
    if not expired and teleports == 1:
        position = native_position()
        matched = (arrived_at_reverse_party_member(me, position, waiting) if waiting.party is not None
                   else near_travel_position(position, waiting.point))
        arrived = matched and reverse_scroll_count(waiting.entry) == waiting.scrolls - 1
    if arrived or expired or teleports > 1:
        reverse_arrival = None
        next_report = time.monotonic() + 1
        target = {"server": scope[0], "name": scope[1]}
        threading.Thread(target=acknowledge, args=(waiting.config, target, waiting.command, True),
                         kwargs={"expected_credential": scope[-1], "arrival_observed": arrived}, daemon=True).start()


TOWN_ARRIVAL_WAIT = 25
TownArrival = namedtuple("TownArrival", "config command session deadline teleport_epoch origin stacks uses")


def ordinary_return_stacks():
    bag = optional_read("get_inventory")
    if not isinstance(bag, dict):
        return None
    slots = bag.get("items")
    capacity = social_int(bag.get("size"), BAG_START, 256)
    if not isinstance(slots, list) or capacity is None or len(slots) < capacity:
        return None
    stacks = {}
    for slot in range(BAG_START, capacity):
        item = slots[slot]
        if empty_inventory_slot(item):
            continue
        code = carried_item_code(item) if isinstance(item, dict) else None
        if code is None:
            return None
        if code == ORDINARY_RETURN_SCROLL:
            count = social_int(item.get("quantity"), 1, 65535)
            if count is None:
                return None
            stacks[slot] = count
    return stacks


def use_town_return(config, me, cmd):
    global town_arrival
    if town_arrival is not None or reverse_arrival is not None:
        return False
    wait = min(TOWN_ARRIVAL_WAIT, cmd["expires"] - time.time() - 2)
    if (cmd.get("observe_return_arrival") is True and native_pick_locale(me) == VSRO and wait > 0
            and (stacks := ordinary_return_stacks()) and (origin := native_position()) is not None):
        town_arrival = TownArrival(config, cmd["id"], cmd["_local_session"], time.monotonic() + wait,
                                   gold_location_epoch, origin, stacks, 0)
    try:
        accepted = phBot.use_return_scroll() is True
    except Exception:
        town_arrival = None
        raise
    if not accepted:
        town_arrival = None
        return False
    return None if town_arrival is not None else True


def observe_town_scroll_use(frame, data):
    global town_arrival
    waiting = town_arrival
    if (waiting is None or frame is None or waiting.session != (frame[0], game_epoch) or time.monotonic() >= waiting.deadline
            or not isinstance(data, (bytes, bytearray)) or len(data) != 6 or data[0] != 1):
        return
    count = waiting.stacks.get(data[1])
    if count is not None and int.from_bytes(data[2:4], "little") == count - 1:
        town_arrival = waiting._replace(uses=waiting.uses + 1)


def check_town_arrival():
    global town_arrival, next_report
    waiting = town_arrival
    if waiting is None:
        return
    if game_loading or active_game_frame is None or (active_game_frame[0], game_epoch) != waiting.session:
        town_arrival = None
        return
    expired = time.monotonic() >= waiting.deadline
    teleports = gold_location_epoch - waiting.teleport_epoch
    paired = teleports == 1 and waiting.uses == 1
    ambiguous = teleports > 1 or waiting.uses > 1
    if not expired and not paired and not ambiguous:
        return
    me = optional_read("get_character_data") or {}
    scope = waiting.session[0]
    account = social_int(me.get("account_id"), 1, 2**63 - 1)
    if scope[:3] != (me.get("server"), me.get("name"), account):
        if expired:
            town_arrival = None
        return
    position = native_position() if not expired and paired else None
    arrived = False
    if position is not None and not near_travel_position(position, waiting.origin):
        stacks = ordinary_return_stacks()
        arrived = stacks is not None and sum(stacks.values()) == sum(waiting.stacks.values()) - 1
    if arrived or expired or ambiguous:
        town_arrival = None
        next_report = time.monotonic() + 1
        target = {"server": scope[0], "name": scope[1]}
        threading.Thread(target=acknowledge, args=(waiting.config, target, waiting.command, True),
                         kwargs={"expected_credential": scope[-1], "arrival_observed": arrived}, daemon=True).start()


# The vSRO client uses an empty party-leave request and an inventory-slot move
# between the job equipment slot and carried bag. Never accept packet data from HTTP.
PARTY_LEAVE = 0x7061
INVENTORY_MOVE = 0x7034
WEAPON_SLOT = 6
OFF_HAND_SLOT = 7
JOB_SLOT = 8
BAG_START = 13
VSRO = 22
JOB_ACTIONS = ("job_suit_on", "job_suit_off")
TRANSITION_ACTIONS = ("leave_party", *JOB_ACTIONS)
NativeTransition = namedtuple("NativeTransition", "config target command deadline session revision move party_formation")
SuitMove = namedtuple("SuitMove", "source destination model code")


def party_revision(me, session):
    global party_membership
    epoch = party_observation.revision_epoch
    roster = optional_read("get_party")
    if epoch != party_observation.revision_epoch:
        return None
    if not isinstance(roster, dict) or not roster or len(roster) > 32:
        party_membership = None
        return "" if roster == {} else None
    peers = {
        (key, name) for key, member in roster.items()
        if social_int(key, 1, 2**32 - 1) is not None and isinstance(member, dict)
        and (name := social_label(member.get("name"))) not in (None, me["name"])
    }
    if not peers:
        party_membership = None
        return None
    previous_scope, previous_epoch, previous_peers, revision = party_membership or (None, None, set(), "")
    if previous_scope != session or previous_epoch != epoch or peers.isdisjoint(previous_peers):
        revision = hashlib.sha256(uuid.uuid4().bytes).hexdigest()
    party_membership = (session, epoch, peers, revision)
    return revision


def complete_inventory_slots(bag):
    if isinstance(bag, dict) and isinstance(bag.get("items"), list):
        size = social_int(bag.get("size"), BAG_START, 256)
        slots = bag["items"]
        if size is not None and len(slots) >= size:
            return slots[:size]
    return []


def inventory_slots():
    return complete_inventory_slots(optional_read("get_inventory"))


def item_identity(item):
    if isinstance(item, dict) and social_int(item.get("model"), 1, 2**32 - 1) is not None:
        code = item.get("servername")
        if isinstance(code, str) and 0 < len(code) <= 128 and code.isascii():
            return item["model"], code
    return None


def job_suit_item(item):
    identity = item_identity(item)
    read_model = getattr(phBot, "get_item", None)
    if identity is None or not callable(read_model):
        return None
    try:
        model = read_model(identity[0])
    except Exception:
        return None
    if (isinstance(model, dict) and model.get("tid1") == 1 and model.get("tid2") == 7
            and model.get("servername", identity[1]) == identity[1]):
        return identity
    return None


def suit_in_slot(move, occupied, empty):
    slots = inventory_slots()
    return (len(slots) > max(occupied, empty) and empty_inventory_slot(slots[empty])
            and item_identity(slots[occupied]) == (move.model, move.code))


ALCHEMY_ACTIONS = ("add_alchemy_plus", "start_alchemy", "stop_alchemy", "clear_alchemy_queue")
ALCHEMY_KEY = os.urandom(32)
ALCHEMY_THRESHOLDS = {
    "powder_from": "powder", "astral_from": "astral", "steady_from": "steady",
    "immortal_from": "immortal", "lucky_from": "lucky",
}
ALCHEMY_INVENTORY_CHANGES = INVENTORY_ROLL_BAG_CHANGES | {
    0xB034, 0x3040, 0xB04C, CONSIGNMENT_BUY_RESULT, CONSIGNMENT_REGISTER, CONSIGNMENT_RETURN,
}
AlchemyItem = namedtuple("AlchemyItem", "identity name target revision slot_version")


def alchemy_revision(value):
    encoded = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode("ascii")
    return hashlib.blake2s(encoded, key=ALCHEMY_KEY).hexdigest()


def alchemy_item(slots, slot, epoch, slot_version):
    item = slots[slot] if BAG_START <= slot < len(slots) else None
    identity = item_identity(item)
    if identity is None or social_label(item.get("name")) is None:
        return None
    plus = social_int(item.get("plus"), 0, 255)
    if plus is None or item.get("quantity") != 1:
        return None
    return alchemy_revision((game_session_id(epoch), slot, slot_version, identity, item["name"], plus,
                             social_int(item.get("durability"), 0, 2**32 - 1)))


def alchemy_changed_slots(opcode, data):
    # None means the acknowledgement cannot identify the affected carried slots.
    if not isinstance(data, (bytes, bytearray)):
        return ()
    if opcode == 0x3040:
        return (data[0],) if len(data) == 3 else None
    if opcode in (EXCHANGE_COMPLETED, 0xB152):
        return None
    if not data or data[0] != 1:
        return ()
    if opcode == 0xB04C:
        return (data[1],) if len(data) >= 2 else None
    if opcode == CONSIGNMENT_BUY_RESULT:
        return (data[5],) if len(data) >= 6 and BAG_START <= data[5] < 0xFE else None
    if opcode in (CONSIGNMENT_REGISTER, CONSIGNMENT_RETURN):
        if opcode == CONSIGNMENT_REGISTER:
            transfers = consignment_registrations(data)
            return None if transfers is None else tuple(transfer[0] for transfer in transfers)
        transfers = consignment_returns(data)
        return None if transfers is None else tuple(transfer[1] for transfer in transfers)
    if opcode != 0xB034 or len(data) < 2:
        return None
    operation = data[1]
    if operation == 0:
        moves = player_inventory_moves(data)
        return None if moves is None else tuple(
            slot for source, target, _ in moves if source != target for slot in (source, target)
        )
    if operation in CHEST_MOVES:
        direction = CHEST_MOVES[operation][1]
        if direction == "within":
            return ()
        return (data[3 if direction == "withdraw" else 2],) if len(data) == 4 else None
    if operation in (PET_TO_PLAYER, PLAYER_TO_PET):
        return (data[7 if operation == PET_TO_PLAYER else 6],) if len(data) == 8 else None
    if operation in (BAG_TO_AVATAR, AVATAR_TO_BAG):
        moves = avatar_moves(data)
        return None if moves is None else tuple(source if operation == BAG_TO_AVATAR else target for source, target in moves)
    if operation in (NPC_BUY, NPC_BUYBACK, NPC_TOKEN_BUY, ITEM_MALL_BUY):
        purchase = shop_purchase_slots(data)
        return None if purchase is None else purchase[0]
    if operation in NON_PLAYER_INVENTORY_MOVES or operation in PET_INVENTORY_OPERATIONS:
        return ()
    offset = {PICKUP_TO_BAG: 2, PARTY_PICKUP_TO_BAG: 6, SERVER_ADD_ITEM: 2}.get(operation)
    if offset is None:
        offset = INVENTORY_ROLL_MOVE_OFFSETS.get(operation)
    return (data[offset],) if offset is not None and len(data) > offset and data[offset] < 0xFE else None


def plus_gear(item):
    try:
        model = phBot.get_item(item["model"])
    except Exception:
        return False
    return isinstance(model, dict) and model.get("tid1") == 1 and model.get("tid2") in (1, 2, 3, 4, 5, 6, 9, 10, 11, 12)


def native_plus(parameters):
    if not isinstance(parameters, dict) or set(parameters) != {
        "slot", "expected_revision", "target", "success_ms", "failure_ms", "attempts",
        "skip_failure", "stop_destroyed", *ALCHEMY_THRESHOLDS,
    }:
        return None
    for name, minimum, maximum in (("slot", BAG_START, 255), ("target", 1, 255),
                                   ("success_ms", 0, 600000), ("failure_ms", 0, 600000), ("attempts", 1, 10000)):
        if social_int(parameters[name], minimum, maximum) is None:
            return None
    if any(type(parameters[name]) is not bool for name in ("skip_failure", "stop_destroyed")):
        return None
    native = {}
    for field, key in ALCHEMY_THRESHOLDS.items():
        level = parameters[field]
        if level is not None and social_int(level, 0, 255) is None:
            return None
        native[key] = -1 if level is None else level
    native.update(type="plus", slot=parameters["slot"], stop=parameters["target"],
                  success=parameters["success_ms"], failure=parameters["failure_ms"], stop_attempt=parameters["attempts"],
                  skip_fail=int(parameters["skip_failure"]), stop_destroyed=int(parameters["stop_destroyed"]))
    return native


class RemoteAlchemy:
    def __init__(self):
        self.session = None
        self.queue = {}
        self.running = None
        self.revision = 0
        self.observe_slots = False
        self.bag_version = 0
        self.slot_versions = Counter()
        self.plus_slots = set()

    def bind(self, session):
        if session != self.session:
            self.session = session
            self.queue.clear()
            self.running = None
            self.revision = 0
            self.observe_slots = False
            self.bag_version = 0
            self.slot_versions.clear()
            self.plus_slots.clear()

    def slot_version(self, slot):
        return self.bag_version, self.slot_versions[slot]

    def item_revision(self, slots, slot):
        return alchemy_item(slots, slot, self.session[1], self.slot_version(slot))

    def inventory_changed(self, frame, opcode, data):
        global next_report
        if not self.observe_slots or frame is None or self.session != (frame[0], game_epoch):
            return
        changed = alchemy_changed_slots(opcode, data)
        if changed is None:
            self.bag_version += 1
            self.slot_versions.clear()
            review_changed = bool(self.queue or self.plus_slots)
        else:
            changed = {slot for slot in changed if BAG_START <= slot <= 255}
            self.slot_versions.update(changed)
            review_changed = not changed.isdisjoint(self.queue) or not changed.isdisjoint(self.plus_slots)
        if review_changed:
            next_report = min(next_report, time.monotonic() + 1)

    def tracked(self, slots):
        return [{"slot": slot, "name": row.name, "target": row.target,
                 "ready": row.revision == self.item_revision(slots, slot)}
                for slot, row in self.queue.items()]

    def start_revision(self, slots, profile):
        if self.running is True or not valid_profile_name(profile) or not all(row["ready"] for row in self.tracked(slots)):
            return None
        return alchemy_revision((game_session_id(self.session[1]), "start", self.revision, profile, list(self.queue.items())))

    def clear_revision(self):
        return alchemy_revision((game_session_id(self.session[1]), "clear", self.revision))

    def report(self, config, me, session):
        self.bind(session)
        self.plus_slots.clear()
        actions = {action for action in ALCHEMY_ACTIONS if action_enabled(config, me, action)}
        if not self.observe_slots and actions and native_pick_locale(me) == VSRO:
            self.observe_slots = True
            self.bag_version += 1
        if not actions:
            return {}
        slots = inventory_slots()
        report = {
            "alchemy_queue": self.tracked(slots), "alchemy_running": self.running,
            "stop_alchemy_controls": "stop_alchemy" in actions,
        }
        if "clear_alchemy_queue" in actions and self.running is not True:
            report["alchemy_clear_revision"] = self.clear_revision()
        if me.get("dead") is True:
            return report
        if "add_alchemy_plus" in actions:
            choices = {}
            if callable(getattr(phBot, "get_item", None)) and self.running is not True and len(self.queue) < 32:
                for slot in range(BAG_START, len(slots)):
                    if slot in self.queue:
                        continue
                    revision = self.item_revision(slots, slot)
                    if revision is not None and plus_gear(slots[slot]):
                        choices[str(slot)] = revision
                        self.plus_slots.add(slot)
            report["alchemy_plus_items"] = choices
        if "start_alchemy" in actions:
            revision = self.start_revision(slots, get_profile())
            if revision is not None:
                report["alchemy_start_revision"] = revision
        return report

    def execute(self, config, me, command):
        action = command["action"]
        if not action_enabled(config, me, action) or not same_game_session(config, me, command):
            return False
        self.bind(command["_local_session"])
        parameters = command.get("parameters")
        if action == "add_alchemy_plus":
            native = native_plus(parameters)
            if native is None or self.running is True or me.get("dead") is True or len(self.queue) >= 32:
                return False
            slots = inventory_slots()
            slot = native["slot"]
            revision = self.item_revision(slots, slot)
            if (slot in self.queue or revision is None or revision != parameters["expected_revision"]
                    or native["stop"] <= slots[slot]["plus"] or not plus_gear(slots[slot])):
                return False
            item = slots[slot]
            tracked = AlchemyItem(item_identity(item), social_label(item["name"]), native["stop"], revision, self.slot_version(slot))
            if self.item_revision(inventory_slots(), slot) != revision or phBot.add_alchemy(native) is not True:
                return False
            self.queue[slot] = tracked
            self.revision += 1
            return True
        if action == "start_alchemy":
            revision = self.start_revision(inventory_slots(), get_profile())
            before = self.revision
            if (me.get("dead") is True or revision is None or parameters != {"expected_revision": revision}
                    or phBot.start_alchemy() is not True):
                return False
            if self.revision == before:
                self.running = True
                self.revision += 1
            return True
        if action == "stop_alchemy" and parameters == {} and phBot.stop_alchemy() is True:
            self.running = False
            self.revision += 1
            return True
        if (action == "clear_alchemy_queue" and self.running is not True
                and parameters == {"expected_revision": self.clear_revision()} and phBot.reset_alchemy() is True):
            self.queue.clear()
            self.running = False
            self.revision += 1
            return True
        return False

    def finished(self, scope):
        global next_report
        if self.session == (scope, game_epoch):
            self.queue.clear()
            self.running = False
            self.revision += 1
            next_report = time.monotonic() + 1

    def displaced_during_run(self, scope, slot):
        pending = self.queue.get(slot)
        return (self.session == (scope, game_epoch) and self.running is True and pending is not None
                and pending.slot_version != self.slot_version(slot))

    def attempt(self, scope, slot, slots, item, result):
        if self.session != (scope, game_epoch) or slot not in self.queue:
            return None
        pending = self.queue[slot]
        if pending.slot_version != self.slot_version(slot):
            return None
        if not item:
            return pending if self.running is True else None
        if item_identity(item) != pending.identity:
            return None
        revision = self.item_revision(slots, slot)
        if revision is not None and result is not None and item.get("plus") == result:
            self.queue[slot] = pending._replace(revision=revision)
        return pending


remote_alchemy = RemoteAlchemy()


def enabled_job_suit_actions(config, me):
    return tuple(action for action in JOB_ACTIONS if action_enabled(config, me, action))


def job_suit_state(slots):
    if not slots:
        return {}, None
    worn = slots[JOB_SLOT]
    if not empty_inventory_slot(worn):
        suit = job_suit_item(worn)
        if suit is None:
            return {}, None
        empty = next((i for i in range(BAG_START, len(slots)) if empty_inventory_slot(slots[i])), None)
        move = None if empty is None else SuitMove(JOB_SLOT, empty, *suit)
        return {"job_suit_worn": True, "job_suit_name": social_label(worn.get("name"))}, move
    for slot in range(BAG_START, len(slots)):
        item = slots[slot]
        suit = job_suit_item(item)
        if suit is not None:
            return {"job_suit_worn": False, "job_suit_name": social_label(item.get("name"))}, SuitMove(slot, JOB_SLOT, *suit)
    return {"job_suit_worn": False}, None


def job_suit_options(me, session, slots, actions):
    fields, move = job_suit_state(slots)
    if move is not None and "suit" not in native_transitions and me.get("dead") is not True:
        action = "job_suit_off" if fields["job_suit_worn"] else "job_suit_on"
        if action in actions:
            revision = json.dumps((game_session_id(session[1]), action, move), separators=(",", ":"))
            fields[action + "_revision"] = hashlib.sha256(revision.encode("ascii")).hexdigest()
    return fields, move


def transition_options(config, me, session):
    leave = action_enabled(config, me, "leave_party")
    suit_actions = enabled_job_suit_actions(config, me)
    if not (leave or suit_actions):
        return {}, None
    if native_pick_locale(me) != VSRO:
        return {}, None
    party = party_revision(me, session) if leave else None
    fields, move = job_suit_options(me, session, inventory_slots(), suit_actions) if suit_actions else ({}, None)
    if party is not None:
        fields["party_joined"] = bool(party)
    if party and "party" not in native_transitions:
        fields["leave_party_revision"] = party
    return fields, move


def start_native_transition(config, target, me, cmd):
    global next_report
    action = cmd["action"]
    if not same_game_session(config, me, cmd):
        return False
    session = cmd["_local_session"]
    fields, move = transition_options(config, me, session)
    expected = fields.get(action + "_revision")
    if expected is None or cmd.get("parameters") != {"expected_revision": expected}:
        return False
    party_formation = None
    if action == "leave_party":
        party_formation = party_observation.formation_epoch
        if party_revision(me, session) != expected:
            return False
        kind, opcode, packet, move = "party", PARTY_LEAVE, b"", None
    else:
        if not suit_in_slot(move, move.source, move.destination):
            return False
        kind, opcode = "suit", INVENTORY_MOVE
        packet = bytes((0, move.source, move.destination, 0, 0))
    native_transitions[kind] = NativeTransition(
        config, target, cmd["id"], cmd["expires"], session, expected, move, party_formation,
    )
    next_report = time.monotonic() + 1
    try:
        sent = phBot.inject_joymax(opcode, packet, False)
    except Exception:
        return None  # Submission may have reached the game. Wait for the readback instead of retrying.
    if sent is False:
        del native_transitions[kind]
        return False
    return None


def check_native_transitions():
    global next_report, party_membership
    if game_loading or not active_game_frame:
        native_transitions.clear()
        party_membership = None
        return
    session = (active_game_frame[0], game_epoch)
    if not native_transitions and not (active_config and party_membership):
        return
    me = optional_read("get_character_data") or {}
    if any(me.get(field) != value for field, value in zip(("server", "name"), session[0][:2])):
        return
    party = party_revision(me, session) if party_membership is not None or "party" in native_transitions else None
    for kind, waiting in list(native_transitions.items()):
        if waiting.session != session or time.time() >= waiting.deadline:
            del native_transitions[kind]
            continue
        try:
            if event_scope(waiting.config, me["server"], me["name"], me.get("account_id")) != session[0]:
                del native_transitions[kind]
                continue
        except (OSError, ValueError):
            continue
        if kind == "party":
            if waiting.party_formation != party_observation.formation_epoch or (party and party != waiting.revision):
                del native_transitions[kind]
                continue
            confirmed = party == ""
        else:
            move = waiting.move
            confirmed = suit_in_slot(move, move.destination, move.source)
        if confirmed:
            del native_transitions[kind]
            next_report = time.monotonic() + 1
            threading.Thread(target=acknowledge, args=(waiting.config, waiting.target, waiting.command, True),
                             kwargs={"expected_credential": session[0][-1]}, daemon=True).start()


GUILD_DONATE, GUILD_DONATE_RESULT = 0x7258, 0xB258
GuildDonationReceipt = namedtuple("GuildDonationReceipt", "config target command deadline session guild amount")


class GuildDonation:
    def __init__(self):
        self.reset()

    def reset(self):
        self.waiting = None
        self.used_revision = None
        self.local_requests = 0

    def observation(self, config, me, session):
        if (self.waiting or self.local_requests or session[0][2] is None
                or me.get("dead") is not False or native_pick_locale(me) != VSRO
                or not action_enabled(config, me, "donate_guild_gp")):
            return None
        guild = social_label(me.get("guild"))
        sp = social_int(me.get("sp"), 1, 2**32 - 1)
        if guild is None or sp is None:
            return None
        native = optional_read("get_guild")
        if not isinstance(native, dict):
            return None
        matches_self = [(member, social_int(row.get("donated_gp"), 0, 2**32 - 1))
                        for member, row in native.items() if isinstance(row, dict)
                        and row.get("name") == me["name"] and social_int(member, 1, 2**32 - 1)]
        if len(matches_self) != 1 or matches_self[0][1] is None:
            return None
        revision = mastery_revision(game_session_id(session[1]), "guild-donation", [guild, matches_self[0]])
        if revision == self.used_revision:
            return None
        return {"guild": guild, "available_sp": sp, "revision": revision}

    def start(self, config, target, me, command):
        global next_report
        if not same_game_session(config, me, command):
            return False
        session = command["_local_session"]
        observation = self.observation(config, me, session)
        params = command.get("parameters")
        if observation is None or not isinstance(params, dict) or set(params) != {"guild", "expected_revision", "skill_points"}:
            return False
        amount = social_int(params.get("skill_points"), 1, observation["available_sp"])
        if amount is None or params["guild"] != observation["guild"] or params["expected_revision"] != observation["revision"]:
            return False
        waiting = GuildDonationReceipt(config, target, command["id"], command["expires"], session, observation["guild"], amount)
        self.waiting = waiting
        self.used_revision = observation["revision"]
        next_report = time.monotonic() + 1
        try:
            sent = phBot.inject_joymax(GUILD_DONATE, struct.pack("<I", amount), False)
        except Exception:
            return None  # The game may already have accepted the request.
        if sent is False and self.waiting is waiting:
            self.waiting = self.used_revision = None
            return False
        return None

    def client_request(self, data):
        if isinstance(data, (bytes, bytearray)) and len(data) == 4 and any(data):
            self.local_requests += 1
            if self.waiting is not None:
                # Without a wire request ID, overlapping replies cannot prove
                # which request spent SP. Drain both before accepting another.
                self.local_requests += 1
                self.waiting = None

    def result(self, data):
        global next_report
        if not isinstance(data, (bytes, bytearray)) or not data:
            return
        accepted = data[0] == 1 and len(data) == 5
        rejected = data[0] == 2 and len(data) == 3
        if not (accepted or rejected):
            return
        if self.local_requests:
            self.local_requests -= 1
            return
        waiting = self.waiting
        if waiting is None or (accepted and struct.unpack_from("<I", data, 1)[0] != waiting.amount):
            return
        self.waiting = None
        next_report = time.monotonic() + 1
        config, target, receipt, deadline, session, guild, _ = waiting
        if not active_game_frame or (active_game_frame[0], game_epoch) != session or time.time() >= deadline:
            return
        try:
            me = get_character_data() or {}
            if social_label(me.get("guild")) != guild or event_scope(
                    config, me["server"], me["name"], me.get("account_id")) != session[0]:
                return
        except (OSError, KeyError, ValueError):
            return
        if rejected:
            self.used_revision = None
        threading.Thread(target=acknowledge, args=(config, target, receipt, accepted),
                         kwargs={"expected_credential": session[0][-1]}, daemon=True).start()


guild_donation = GuildDonation()


GUILD_INVITE, GUILD_INVITE_RESULT = 0x70F3, 0xB0F3
GUILD_INVITE_AUTHORITY = 0x01
GUILD_INVITE_RANGE = 60  # The native 600-unit 3D reach is expressed in tenths.
GUILD_INVITE_WAIT = 31  # Native invitations expire at 30 seconds.
GuildInvitation = namedtuple("GuildInvitation", "config target command deadline session guild player")


def guild_invite_bit(authority):
    value = social_int(authority, 0, 2**32 - 1)
    return bool(value & GUILD_INVITE_AUTHORITY) if value is not None else None


def guild_member_context(me):
    guild = social_label(me.get("guild"))
    roster = optional_read("get_guild") if guild is not None else None
    if not isinstance(roster, dict):
        return None
    own_rows = [(key, row) for key, row in roster.items()
                if social_int(key, 1, 2**32 - 1) and isinstance(row, dict) and row.get("name") == me["name"]]
    if len(own_rows) != 1:
        return None
    key, own = own_rows[0]
    members = {name for member, row in roster.items() if social_int(member, 1, 2**32 - 1)
               and isinstance(row, dict) and (name := social_label(row.get("name"))) is not None}
    return guild, key, guild_invite_bit(own.get("authority")), members


def guild_manual_invites(me):
    name = optional_read("get_profile")
    if not valid_profile_name(name):
        return False
    profile = read_native_profile(optional_read("get_config_path"), profile_filename(me, name))
    return (guild_fields(profile) or {}).get("guild.Invite All") is False


def guild_invite_targets(config, me, members):
    players, source = nearby_player_source(config, me)
    party = nearby_party_players(me, optional_read("get_party"))
    region = social_region(me.get("region"))
    if not region:
        party = None
    elif party is not None:
        party = [row for row in party if social_region(row.get("region")) == region]
    identities = nearby_player_identities(me, players, source, party)
    if identities is None:
        return None
    excluded = {name.casefold() for name in members}
    targets = {}
    for name, (uid, observations) in sorted(identities.items(), key=lambda row: row[0].casefold()):
        if name.casefold() in excluded or any(row.get("guild") for _, row in observations):
            continue
        spawn = next((row for origin, row in observations if origin == "spawns"), None)
        if spawn is not None:
            distance = nearby_spawn_distance(me, spawn)
            if (spawn.get("_spawn_guildless") is not True or spawn.get("_spawn_job_suit") is not False
                    or distance is None or distance > GUILD_INVITE_RANGE):
                continue
        targets[name] = uid
    return targets


class GuildInvite:
    def __init__(self):
        self.reset()

    def reset(self):
        self.waiting = None
        self.busy_until = 0

    def observation(self, config, me, session):
        if (self.waiting is not None or time.monotonic() < self.busy_until
                or session[0][2] is None or me.get("dead") is not False or native_pick_locale(me) != VSRO
                or not action_enabled(config, me, "invite_guild_member") or not guild_manual_invites(me)):
            return None
        context = guild_member_context(me)
        if context is None or context[2] is not True:
            return None
        guild, member, _, members = context
        targets = guild_invite_targets(config, me, members)
        if targets is None:
            return None
        return guild, {
            player: (uid, mastery_revision(game_session_id(session[1]), "guild-invite", [guild, member, player, uid]))
            for player, uid in list(targets.items())[:128]
        }

    def start(self, config, target, me, command):
        global next_report
        if not same_game_session(config, me, command):
            return False
        session = command["_local_session"]
        frame = self.observation(config, me, session)
        params = command.get("parameters")
        if frame is None or not isinstance(params, dict) or set(params) != {"guild", "player", "expected_revision"}:
            return False
        guild, targets = frame
        player = params["player"]
        choice = targets.get(player) if isinstance(player, str) else None
        if choice is None or params["guild"] != guild or params["expected_revision"] != choice[1]:
            return False
        waiting = GuildInvitation(config, target, command["id"], command["expires"], session, guild, player)
        self.waiting = waiting
        self.busy_until = time.monotonic() + GUILD_INVITE_WAIT
        next_report = time.monotonic() + 1
        try:
            sent = phBot.inject_joymax(GUILD_INVITE, struct.pack("<I", choice[0]), False)
        except Exception:
            return None  # Native delivery may already have occurred.
        if sent is False and self.waiting is waiting:
            self.reset()
            return False
        return None

    def client_request(self, data):
        if isinstance(data, (bytes, bytearray)) and len(data) == 4 and any(data):
            self.waiting = None
            self.busy_until = time.monotonic() + GUILD_INVITE_WAIT

    def tick(self):
        self.check(rejected=False)

    def result(self, data):
        # B0F3 success alone is not a membership receipt.
        if isinstance(data, (bytes, bytearray)) and len(data) == 3 and data[0] == 2:
            self.check(rejected=True)

    def check(self, rejected):
        global next_report
        waiting = self.waiting
        if waiting is None:
            return
        config, target, receipt, deadline, session, guild, player = waiting
        if (not active_game_frame or (active_game_frame[0], game_epoch) != session
                or time.monotonic() >= self.busy_until or time.time() >= deadline):
            self.waiting = None
            return
        try:
            me = optional_read("get_character_data") or {}
            if social_label(me.get("guild")) != guild or event_scope(
                    config, me["server"], me["name"], me.get("account_id")) != session[0]:
                self.waiting = None
                return
            members = guild_member_context(me)
            if members is None:
                return
            joined = player in members[3]
            if not joined and (not rejected or not guild_manual_invites(me)):
                return
        except (OSError, KeyError, ValueError):
            return
        self.reset()
        next_report = time.monotonic() + 1
        threading.Thread(target=acknowledge, args=(config, target, receipt, joined),
                         kwargs={"expected_credential": session[0][-1]}, daemon=True).start()


guild_invite = GuildInvite()


def trace_targets(config, me):
    position = native_position()
    observer = me if position is None else dict(me, region=position[0], x=position[1], y=position[2])
    players, source = nearby_player_source(config, observer, positions_only=True)
    return qualified_trace_targets(observer, players, source, optional_read("get_party"))


def qualified_trace_targets(me, players, source, native_party):
    party = nearby_party_players(me, native_party)
    identities = nearby_player_identities(me, players, source, party)
    if identities is None:
        return None, None
    choices = {}
    for name, (_, observations) in identities.items():
        for origin, row in observations:
            if origin == "spawns" and ((distance := nearby_spawn_distance(me, row)) is None or distance >= 75):
                continue
            choices[name] = origin
            break
    names = sorted(choices)[:128]
    origins = {choices[name] for name in names}
    available = source if isinstance(players, dict) else "party"
    return names, source if source in origins else "party" if origins else available


def change_trace(config, me, cmd):
    global next_report
    action = cmd["action"]
    if not action_enabled(config, me, action) or not same_game_session(config, me, cmd):
        return False
    parameters = cmd.get("parameters")
    if action == "start_trace":
        if not isinstance(parameters, dict) or set(parameters) != {"player"} or me.get("dead") is True:
            return False
        target = parameters["player"]
        if not valid_label(target, 64) or target not in (trace_targets(config, me)[0] or ()):
            return False
        changed = phBot.start_trace(target)
    else:
        if parameters != {}:
            return False
        changed = phBot.stop_trace()
    if changed is not True:
        return False
    next_report = time.monotonic() + 1
    return True


def change_trade(config, me, cmd):
    global next_report
    action = cmd["action"]
    if not action_enabled(config, me, action) or not same_game_session(config, me, cmd):
        return False
    parameters = cmd.get("parameters")
    if action == "start_trade":
        profile = get_profile()
        if (not valid_profile_name(profile) or not isinstance(parameters, dict)
                or parameters.keys() - {"expected_profile", "expected_loop_revision"}
                or parameters.get("expected_profile") != profile
                or me.get("dead") is True or me.get("trading") is True):
            return False
        saved = read_native_profile(optional_read("get_config_path"), profile_filename(me, profile))
        loop = trade_loop_snapshot(saved, profile, game_session_id(game_epoch))
        if loop is not None and loop["runs"] == 0:
            return False
        if "expected_loop_revision" in parameters and (loop is None or parameters["expected_loop_revision"] != loop["revision"]):
            return False
        if get_profile() != profile or not same_game_session(config, me, cmd):
            return False
        changed = phBot.start_trade()
    else:
        if parameters != {} or me.get("trading") is False:
            return False
        changed = phBot.stop_trade()
    if changed is not True:
        return False
    next_report = time.monotonic() + 1
    return True


def valid_profile_name(name):
    return (isinstance(name, str) and len(name) <= 120 and not name.endswith((" ", "."))
            and not any(ord(ch) < 32 or 127 <= ord(ch) <= 159 or ch in '<>:"/\\|?*' for ch in name))


def profile_filename(me, profile):
    return me["server"] + "_" + me["name"] + ("." + profile if profile else "") + ".json"


PROFILE_BACKUP_LIMIT = 32


def profile_restore_revision(session, profile, saved):
    return mastery_revision(session, "profile-restore:" + profile, saved)


def profile_backups(me, session):
    if not all(valid_profile_name(me.get(key)) and me[key] for key in ("name", "server")):
        return
    try:
        root = CONFIG.parent.resolve(strict=True)
        directory = root / "Backup"
        if directory.is_symlink() or directory.resolve(strict=True) != directory:
            return
        stem = re.escape(profile_filename(me, "")[:-5])
        pattern = re.compile(stem + r"(?:\.(.+))?_([0-9]{4}-[0-9]{2}-[0-9]{2})\.json", re.IGNORECASE)
        candidates = []
        with os.scandir(directory) as entries:
            for entry in entries:
                matched = pattern.fullmatch(entry.name)
                if not matched or not entry.is_file(follow_symlinks=False):
                    continue
                profile, day = matched.group(1) or "", matched.group(2)
                if not valid_profile_name(profile) or profile.casefold() == PROFILE_HOLD.casefold():
                    continue
                try:
                    date.fromisoformat(day)
                except ValueError:
                    continue
                candidates.append((day, entry.name, profile))
        for day, filename, profile in sorted(candidates, reverse=True)[:PROFILE_BACKUP_LIMIT]:
            source = directory / filename
            try:
                if source.is_symlink() or not source.is_file() or source.resolve(strict=True).parent != directory:
                    continue
                with source.open("rb") as stream:
                    raw = stream.read(MAX_PROFILE_BYTES + 1)
                if len(raw) > MAX_PROFILE_BYTES:
                    continue
                saved = json.loads(raw.decode("utf-8-sig"))
                if not isinstance(saved, dict) or not saved:
                    continue
                # A strict JSON writer must be able to persist this backup unchanged in meaning.
                json.dumps(saved, allow_nan=False)
                identity = mastery_revision(session, "profile-backup", [filename, hashlib.sha256(raw).hexdigest()])
                yield {"id": identity, "profile": profile, "date": day}, saved
            except (OSError, ValueError, RuntimeError):
                continue
    except (OSError, ValueError, RuntimeError):
        return


def available_profiles(config, me, current):
    if not setting_enabled(config, me, "profile", "set_profile"):
        return []
    if not valid_profile_name(current) or current == PROFILE_HOLD:
        return []
    stem = me["server"] + "_" + me["name"]
    if not stem or any(ch in '<>:"/\\|?*' for ch in stem):
        return []
    native = optional_read("get_config_path")
    if not isinstance(native, str) or not native:
        return []
    try:
        root = CONFIG.parent.resolve(strict=True)
        active = Path(native).resolve(strict=True)
        expected = profile_filename(me, current)
        if active.parent != root or active.name.casefold() != expected.casefold():
            return []
        options = {current}
        prefix = stem + "."
        with os.scandir(root) as entries:
            for entry in entries:
                name = entry.name
                if not name.casefold().endswith(".json") or not entry.is_file(follow_symlinks=False):
                    continue
                if name.casefold() == (stem + ".json").casefold():
                    options.add("")
                elif name[:len(prefix)].casefold() == prefix.casefold():
                    profile = name[len(prefix):-5]
                    if profile and profile.casefold() != PROFILE_HOLD.casefold() and valid_profile_name(profile):
                        options.add(profile)
                if len(options) > 128:
                    return []
        return sorted(options)
    except (OSError, ValueError, RuntimeError):
        return []


def same_game_session(config, me, cmd):
    scope = event_scope(config, me["server"], me["name"], me.get("account_id"))
    return active_game_frame and active_game_frame[0] == scope and cmd.get("_local_session") == (scope, game_epoch)


def change_pick_rules(config, me, cmd):
    global next_report
    params = cmd.get("parameters")
    if not isinstance(params, dict) or not same_game_session(config, me, cmd):
        return False
    locale = native_pick_locale(me)
    keys = params.keys() - {"scope"}
    if "groups" in params:
        if keys != {"profile", "expected_revision", "groups"} or locale != VSRO:
            return False
    elif (not {"profile", "expected_revision", "item_ids"} <= keys
          or not keys <= {"profile", "expected_revision", "item_ids", "changes", "sound"}
          or not ("changes" in params or "sound" in params)):
        return False
    profile = params["profile"]
    if not valid_profile_name(profile) or profile.casefold() == PROFILE_HOLD.casefold() or get_profile() != profile:
        return False
    saved = read_native_profile(optional_read("get_config_path"), profile_filename(me, profile))
    if not can_edit_pick_rules(config, me, saved):
        return False
    mode, source, editable = pick_rule_source(config, me, saved, locale)
    if not editable or source is None or mode != params.get("scope", "personal"):
        return False
    session = game_session_id(game_epoch)
    sound_path = None
    if "sound" in params:
        sound = params["sound"]
        if sound == {"kind": "clear"}:
            sound_path = ""
        elif (isinstance(sound, dict) and sound.keys() == {"kind", "id"} and sound["kind"] == "assign"
              and isinstance(sound["id"], str) and re.fullmatch(r"[a-f0-9]{64}", sound["id"])):
            sound_path = next((str(path) for token, _, path in local_pick_sounds(config, me, session, profile)
                               if token == sound["id"]), None)
        if sound_path is None:
            return False
    revision_source = (locale, str(source)) if mode == "locale_shared" else None
    if not save_pick_rules(source, session, params, sound_path, revision_source):
        return False
    pick_rules.dirty.set()
    next_report = 0
    return True


def change_town_buy(config, me, cmd):
    global next_report
    params = cmd.get("parameters")
    if (not isinstance(params, dict) or params.keys() != {"expected_revision", "item_id", "changes"}
            or not same_game_session(config, me, cmd) or not can_edit_town_buy(config, me)):
        return False
    source = character_db_path(me["server"], me["name"])
    if source is None or not save_town_buy(source, game_session_id(game_epoch), params):
        return False
    town_buy.dirty.set()
    next_report = 0
    return True


def change_trade_items(config, me, cmd):
    global next_report
    params = cmd.get("parameters")
    if (not isinstance(params, dict) or params.keys() != {"expected_revision", "item_ids", "changes"}
            or not same_game_session(config, me, cmd) or not can_edit_trade_items(config, me)):
        return False
    source = character_db_path(me["server"], me["name"])
    if source is None or not save_trade_items(source, game_session_id(game_epoch), params):
        return False
    trade_items.dirty.set()
    next_report = 0
    return True


def change_stall_rules(config, me, cmd):
    global next_report
    params = cmd.get("parameters")
    if (not isinstance(params, dict) or params.keys() != {"expected_revision", "item_ids", "changes"}
            or not same_game_session(config, me, cmd) or not can_edit_stall_rules(config, me)):
        return False
    profile = get_profile()
    if not valid_profile_name(profile) or profile.casefold() == PROFILE_HOLD.casefold():
        return False
    source = character_db_path(me["server"], me["name"])
    if source is None or not save_stall_rules(source, game_session_id(game_epoch), params):
        return False
    stall_rules.dirty.set()
    next_report = 0
    return True


def change_quest_rules(config, me, cmd):
    global next_report
    params = cmd.get("parameters")
    if (not isinstance(params, dict)
            or params.keys() - {"script", "quests", "quest_ids"} != {"profile", "catalog_revision", "expected_revision", "changes"}
            or ("quests" in params) == ("quest_ids" in params)
            or not same_game_session(config, me, cmd) or not can_edit_quest_rules(config, me)
            or not valid_profile_name(params["profile"]) or get_profile() != params["profile"]
            or params["profile"].casefold() == PROFILE_HOLD.casefold()):
        return False
    catalog = read_quest_catalog(config, me["server"], None)
    if catalog is None or catalog[0] != params["catalog_revision"]:
        return False
    if "quest_ids" in params:
        ids = params["quest_ids"]
        codes = {row["id"]: row["code"] for row in catalog[1]}
        if (not isinstance(ids, list) or not 1 <= len(ids) <= QUEST_RULE_LIMIT
                or any(type(quest_id) is not int or quest_id not in codes for quest_id in ids)):
            return False
        params = {**params, "quests": [{"id": quest_id, "code": codes[quest_id]} for quest_id in ids]}
    session = game_session_id(game_epoch)
    script_path = None
    if "script" in params:
        script = params["script"]
        if script == {"kind": "clear"}:
            script_path = ""
        elif isinstance(script, dict) and script.keys() == {"kind", "id"} and script["kind"] == "local":
            selected = next((path for token, _, path in local_quest_scripts(config, me, session, params["profile"])
                             if token == script["id"]), None)
            if selected is None:
                return False
            script_path = str(selected)
        else:
            return False
    source = character_db_path(me["server"], me["name"])
    if source is None or not save_quest_rules(source, session, params, script_path):
        return False
    quest_rules.dirty.set()
    next_report = 0
    return True


# Retain the native name so earlier versions' interrupted handoffs can recover.
PROFILE_HOLD = "SrosterMasteryWrite"
PROFILE_WRITES = {
    "restore_profile_backup": ("profile_restore", "backup_id"),
    "set_auto_mastery": ("auto_mastery", "settings"),
    "set_protection": ("protection", "changes"),
    "set_attack": ("attack", "changes"),
    "set_town": ("town", "changes"),
    "set_pick_filter": ("pick_filter", "changes"),
    "set_party": ("party", "changes"),
    "set_training": ("training", "changes"),
    "set_trace": ("trace", "changes"),
    "set_auto_configure": ("auto_configure", "changes"),
    "set_bot_notifications": ("bot_notifications", "changes"),
    "set_pet": ("pet", "changes"),
    "set_quest_options": ("quest_options", "changes"),
    "set_trade_options": ("trade_options", "changes"),
    "set_stall_options": ("stall_options", "changes"),
    "set_exchange": ("exchange", "changes"),
    "set_academy": ("academy", "changes"),
    "set_guild": ("guild", "changes"),
    "edit_training_area": ("training_area_edit", "changes"),
    "edit_training_condition": ("training_conditions", "changes"),
    "edit_training_flowers": ("training_flowers", "changes"),
    "assign_training_script": ("training_script", "scope", "camp", "script_id"),
}


def profile_write_spec(command):
    params = command.get("parameters")
    if standalone_condition_edit(command):
        return "standalone_conditions", "standalone_change"
    if trade_loop_edit(command):
        return "trade_options", "loop_order"
    if (command["action"] == "assign_training_script" and isinstance(params, dict)
            and params.get("scope") == "lure"):
        return "lure_script", "scope", "script_id"
    return PROFILE_WRITES[command["action"]]


def trade_loop_edit(command):
    params = command.get("parameters")
    return command.get("action") == "set_trade_options" and isinstance(params, dict) and "loop_order" in params


def prepare_trade_loop_edit(me, params, saved, session):
    if me.get("trading") is not False:
        return None
    runs = saved_trade_loop(saved)
    snapshot = trade_loop_snapshot(saved, params["profile"], session)
    order = params["loop_order"]
    if (runs is None or snapshot is None or snapshot["revision"] != params["expected_revision"]
            or not 1 <= len(runs) <= TRADE_LOOP_EDIT_LIMIT or not isinstance(order, list) or len(order) > len(runs)
            or not all(type(index) is int and 0 <= index < len(runs) for index in order)
            or len(set(order)) != len(order) or order == list(range(len(runs)))):
        return None
    updated = deepcopy(saved)
    original = updated["Trade"]["Loop"]
    updated["Trade"]["Loop"] = [original[index] for index in order]
    desired = trade_loop_snapshot(updated, params["profile"], session)["revision"]
    return (desired, updated) if desired != snapshot["revision"] else None


def matching_password_edit(command):
    return (command.get("action") in ("set_party", "set_academy")
            and isinstance(command.get("parameters"), dict)
            and command["parameters"].get("password_change") in ("replace", "clear"))


PROFILE_FIELD_WRITES = {
    "set_protection": (protection_fields, protection_revision, edit_protection),
    "set_attack": (attack_fields, attack_revision, edit_attack),
    "set_town": (town_fields, town_revision, edit_town),
    "set_pick_filter": (pick_filter_fields, pick_filter_revision, edit_pick_filter),
    "set_party": (party_fields, party_settings_revision, edit_party),
    "set_training": (training_fields, training_revision, edit_training),
    "set_trace": (trace_fields, trace_revision, edit_trace),
    "set_auto_configure": (auto_configure_fields, auto_configure_revision, edit_auto_configure),
    "set_bot_notifications": (bot_notification_fields, bot_notification_revision, edit_bot_notifications),
    "set_pet": (pet_fields, pet_revision, edit_pet),
    "set_quest_options": (quest_option_fields, quest_option_revision, edit_quest_options),
    "set_trade_options": (trade_option_fields, trade_option_revision, edit_trade_options),
    "set_stall_options": (stall_option_fields, stall_option_revision, edit_stall_options),
    "set_exchange": (exchange_fields, exchange_revision, edit_exchange),
    "set_academy": (academy_fields, academy_revision, edit_academy),
    "set_guild": (guild_fields, guild_revision, edit_guild),
    "edit_training_area": (editable_training_areas, training_area_edit_revision, edit_training_area),
    "edit_training_condition": (training_condition_state, training_condition_revision, edit_training_condition),
    "edit_training_flowers": (training_flower_state, training_flower_revision, edit_training_flowers),
}


def profile_write_files(me, profile):
    root = CONFIG.parent.resolve()
    base = root / profile_filename(me, profile)
    hold = root / profile_filename(me, PROFILE_HOLD)
    if base.parent != root or hold.parent != root or base == hold or not base.is_file() or base.is_symlink():
        return None
    return base, hold, hold.with_suffix(".sroster-recovery")


def active_profile_is(profile, path):
    native = optional_read("get_config_path")
    return get_profile() == profile and isinstance(native, str) and not path.is_symlink() and Path(native).resolve() == path


def replace_json(path, value):
    handle, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=".sroster-", suffix=".tmp")
    try:
        with os.fdopen(handle, "w", encoding="utf-8") as stream:
            json.dump(value, stream, ensure_ascii=False, allow_nan=False)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)


def profile_recovery_marker(path, me):
    try:
        if path.is_symlink() or not path.is_file() or path.stat().st_size > 2048:
            return None
        record = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(record, dict) or any(record.get(key) != me.get(key) for key in ("server", "name", "account_id")):
        return None
    profile = record.get("profile")
    return profile if valid_profile_name(profile) and profile.casefold() != PROFILE_HOLD.casefold() else None


def mastery_saved_options(config, me, desired, current):
    snapshot = mastery_observation(config, me, optional_read("get_mastery"), optional_read("get_skills"))
    for field, rows in (("masteries", snapshot["disciplines"] or []),
                        ("skills", (snapshot["skills"] or []) + (snapshot["catalog"] or []))):
        known = {row["name"] for row in rows} | set(current[field])
        if not set(desired[field]).issubset(known):
            return False
    return True


def prepare_profile_edit(config, me, command, saved):
    params = command["parameters"]
    profile = params["profile"]
    session = game_session_id(game_epoch)
    expected = params["expected_revision"]
    if standalone_condition_edit(command):
        return prepare_standalone_condition(config, me, command, saved, session)
    if trade_loop_edit(command):
        return prepare_trade_loop_edit(me, params, saved, session)
    if matching_password_edit(command):
        return prepare_matching_password(command, saved, session)
    if command["action"] == "assign_training_script":
        if params.get("scope") == "lure":
            return prepare_lure_script(config, me, command, saved, session)
        return prepare_saved_training_script(config, me, command, saved, session)
    if command["action"] == "restore_profile_backup":
        if saved is None or expected != profile_restore_revision(session, profile, saved):
            return None
        wanted = params["backup_id"]
        for choice, backup in profile_backups(me, session):
            if choice["id"] == wanted:
                return profile_restore_revision(session, profile, backup), backup
        return None
    field_write = PROFILE_FIELD_WRITES.get(command["action"])
    if field_write is not None:
        reader, fingerprint, edit = field_write
        current = reader(saved)
        if current is not None and expected == fingerprint(session, profile, current):
            if command["action"] == "set_attack":
                return edit(saved, current, params["changes"], config=config, me=me)
            if command["action"] == "edit_training_flowers":
                return edit(saved, current, params["changes"], choices=training_flower_choices())
            return edit(saved, current, params["changes"])
        return None
    current = saved_mastery(saved)
    desired = mastery_settings(params["settings"], unique=True)
    if (desired is None or current is None or current == desired or expected != mastery_revision(session, profile, current)
            or not mastery_saved_options(config, me, desired, current)):
        return None
    updated = deepcopy(saved)
    updated["Auto Mastery"].update({field: desired[key] for key, field in AUTO_MASTERY_FIELDS.items()})
    return desired, updated


class ProfileWriter:
    def __init__(self):
        self.job = None
        self.next_restore = 0
        self.recover_until = None

    def start(self, config, target, me, command):
        setting, *arguments = profile_write_spec(command)
        if self.job or not setting_enabled(config, me, setting, "set_profile") or not same_game_session(config, me, command):
            return False
        parameters = command.get("parameters")
        required = {"profile", "expected_revision", *arguments}
        if not isinstance(parameters, dict):
            return False
        if matching_password_edit(command):
            required = {"profile", "expected_revision", "password_change"}
        if command["action"] == "assign_training_script" and "local_script_id" in parameters:
            required.add("local_script_id")
        if set(parameters) != required:
            return False
        profile = parameters["profile"]
        if not valid_profile_name(profile) or profile.casefold() == PROFILE_HOLD.casefold():
            return False
        paths = profile_write_files(me, profile)
        if paths is None or not active_profile_is(profile, paths[0]):
            return False
        base, hold, marker = paths
        saved = read_native_profile(str(base), base.name)
        if command["action"] == "edit_training_area":
            changes = parameters["changes"]
            if isinstance(changes, dict) and changes.get("operation") == "delete":
                current = identify_training_area(get_training_area(), saved)
                if current is not None:
                    name = current.get("name") if isinstance(current, dict) else None
                    if not valid_label(name) or name == changes.get("name"):
                        return False
        edit = prepare_profile_edit(config, me, command, saved)
        if edit is None:
            return False
        if ((command["action"] == "restore_profile_backup" and edit[0] == parameters["expected_revision"])
                or ((command["action"] == "assign_training_script" or matching_password_edit(command)) and edit[1] == saved)):
            return True
        if marker.exists() and profile_recovery_marker(marker, me) is not None:
            self.cleanup(hold, marker)
        if hold.exists() or hold.is_symlink() or marker.exists() or marker.is_symlink():
            return False
        with marker.open("x", encoding="utf-8") as stream:
            json.dump({**target, "account_id": me.get("account_id"), "profile": profile}, stream)
        created = False
        try:
            with hold.open("x", encoding="utf-8") as stream:
                created = True
                temporary = dict(saved, Conditions=[]) if standalone_condition_edit(command) else saved
                json.dump(temporary, stream, ensure_ascii=False, allow_nan=False)
        except (OSError, ValueError):
            if created:
                hold.unlink(missing_ok=True)
            marker.unlink()
            raise
        self.job = {"config": config, "target": target, "command": command, "profile": profile, "base": base, "hold": hold,
                    "marker": marker, "stage": "hold", "desired": None, "until": time.monotonic() + 15}
        try:
            phBot.set_profile(PROFILE_HOLD)
        except Exception:
            pass  # Use the observed profile to decide whether the handoff happened.
        return None

    def cleanup(self, hold, marker):
        if not hold.is_symlink() and not marker.is_symlink():
            hold.unlink(missing_ok=True)
            marker.unlink(missing_ok=True)

    def patch(self, job, me):
        config = read_config()
        command = job["command"]
        setting = profile_write_spec(command)[0]
        if (config != job["config"] or time.time() >= command["expires"] or not same_game_session(config, me, command)
                or not setting_enabled(config, me, setting, "set_profile")):
            return None
        base = job["base"]
        saved = read_native_profile(str(base), base.name)
        edit = prepare_profile_edit(config, me, command, saved)
        if edit is None:
            return None
        desired, updated = edit
        replace_json(base.with_suffix(base.suffix + ".sroster.bak"), saved)
        latest = read_native_profile(str(base), base.name)
        unchanged = latest == saved
        if command["action"] == "restore_profile_backup":
            unchanged = (latest is not None and profile_restore_revision(game_session_id(game_epoch), job["profile"], latest)
                         == command["parameters"]["expected_revision"])
        if (not unchanged or not active_profile_is(PROFILE_HOLD, job["hold"])
                or time.time() >= command["expires"]):
            return None
        replace_json(base, updated)
        return desired

    def restore(self, profile):
        now = time.monotonic()
        if now >= self.next_restore:
            self.next_restore = now + 2
            try:
                phBot.set_profile(profile)
            except Exception:
                pass

    def tick(self):
        global next_report
        job = self.job
        if game_loading:
            self.job = None
            return False
        if job is None:
            if get_profile() != PROFILE_HOLD:
                self.recover_until = None
                return False
            me = optional_read("get_character_data") or {}
            if not me.get("server") or not me.get("name"):
                return False
            hold = CONFIG.parent.resolve() / profile_filename(me, PROFILE_HOLD)
            if hold.parent != CONFIG.parent.resolve() or not active_profile_is(PROFILE_HOLD, hold):
                return False
            profile = profile_recovery_marker(hold.with_suffix(".sroster-recovery"), me)
            if profile is not None and profile_write_files(me, profile) is not None:
                if self.recover_until is None:
                    self.recover_until = time.monotonic() + 15
                self.restore(profile)
                return time.monotonic() < self.recover_until
            return False
        me = optional_read("get_character_data") or {}
        if not me.get("server") or not me.get("name") or not same_game_session(job["config"], me, job["command"]):
            self.job = None
            return False
        if active_profile_is(PROFILE_HOLD, job["hold"]):
            if job["stage"] == "hold":
                if time.monotonic() < job["until"]:
                    try:
                        job["desired"] = self.patch(job, me)
                    except (OSError, ValueError, RuntimeError):
                        pass
                job["command"].pop("matching_password", None)
                job["stage"] = "restore"
                job["until"] = time.monotonic() + 15
            self.restore(job["profile"])
            if time.monotonic() >= job["until"]:
                self.job = None  # The marker allows recovery on a later tick or reload.
            return True
        original_active = active_profile_is(job["profile"], job["base"])
        current = get_profile()
        if (job["stage"] == "hold" and current in (None, job["profile"], PROFILE_HOLD)
                and time.monotonic() < job["until"]):
            return True
        if not original_active and current in (None, PROFILE_HOLD):
            if time.monotonic() >= job["until"]:
                self.job = None
            return True
        self.job = None
        self.cleanup(job["hold"], job["marker"])
        command = job["command"]
        saved = read_native_profile(str(job["base"]), job["base"].name) if original_active else None
        if command["action"] == "restore_profile_backup":
            observed = profile_restore_revision(game_session_id(game_epoch), job["profile"], saved) if saved is not None else None
        elif standalone_condition_edit(command):
            observed = standalone_condition_state(saved)
        elif trade_loop_edit(command):
            loop = trade_loop_snapshot(saved, job["profile"], game_session_id(game_epoch))
            observed = loop["revision"] if loop is not None else None
        elif command["action"] == "assign_training_script":
            observed = (lure_script_path(saved) if command["parameters"].get("scope") == "lure"
                        else editable_training_areas(saved))
        elif matching_password_edit(command):
            observed = matching_password_revision(game_session_id(game_epoch), job["profile"], command["action"][4:], saved)
        else:
            field_write = PROFILE_FIELD_WRITES.get(command["action"])
            reader = field_write[0] if field_write is not None else saved_mastery
            observed = reader(saved) if original_active else None
        success = job["desired"] is not None and observed == job["desired"]
        next_report = 0
        if time.time() >= command["expires"]:
            return False
        threading.Thread(target=acknowledge, args=(job["config"], job["target"], command["id"], success),
                         kwargs={"expected_credential": command["_local_session"][0][-1]}, daemon=True).start()
        return False


profile_writer = ProfileWriter()


def change_profile(config, me, cmd):
    global next_report
    parameters = cmd.get("parameters")
    if not isinstance(parameters, dict) or set(parameters) != {"expected_profile", "profile"}:
        return False
    current, desired = get_profile(), parameters["profile"]
    if (current != parameters["expected_profile"] or desired == current
            or not same_game_session(config, me, cmd)
            or desired not in available_profiles(config, me, current)):
        return False
    if phBot.set_profile(desired) is not True:
        return False
    next_report = time.monotonic() + 1
    return True


def change_training_area(config, me, cmd):
    global next_report
    parameters = cmd.get("parameters")
    if (not setting_enabled(config, me, "training_area", "set_training_area")
            or not same_game_session(config, me, cmd)
            or not isinstance(parameters, dict)
            or set(parameters) != {"expected_profile", "expected_camp", "revision", "area"}):
        return False
    profile = get_profile()
    desired = parameters["area"]
    if profile != parameters["expected_profile"] or not valid_label(desired):
        return False
    saved = read_training_profile(me, profile)
    snapshot = training_snapshot(profile, identify_training_area(get_training_area(), saved))
    if snapshot is None or snapshot["camp"] != parameters["expected_camp"] or desired == snapshot["camp"]:
        return False
    choices = training_choices(saved, snapshot)
    if (not choices or choices["training_area_revision"] != parameters["revision"]
            or desired not in choices["training_area_options"]):
        return False
    if phBot.set_training_area(desired) is not True:
        return False
    next_report = time.monotonic() + 1
    return True


def native_route_integer(value, minimum, maximum):
    pattern = r"\+?[0-9]+" if minimum >= 0 else r"[+-]?[0-9]+"
    try:
        return re.fullmatch(pattern, value) is not None and minimum <= int(value) <= maximum
    except ValueError:
        return False


def native_route_coordinate(value):
    return (re.fullmatch(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?", value) is not None
            and abs(float(value)) <= 1e6)


def valid_quest_script_step(operation, args):
    if operation == "quest":
        return (len(args) in (2, 3) and all(valid_label(name, 200) for name in args[:2])
                and (len(args) == 2 or args[2] in ("safe", "danger")))
    if operation == "cast":
        return len(args) == 1 and valid_label(args[0], 200)
    if operation == "mount":
        return not args or args in (["fellow"], ["transport"])
    return operation == "dismount" and not args


def native_training_gate(value):
    return valid_label(value, 120) and not any(ch in value for ch in "|\u2028\u2029\ufeff")


def training_script_bytes(script, quest=False, *, native_gate_names=False):
    use_names = quest or native_gate_names
    if (not isinstance(script, str) or (not use_names and not script.isascii())
            or len(script) > 65536 or not script.endswith("\n")):
        return None
    lines = script[:-1].split("\n")
    if not 1 <= len(lines) <= 1024:
        return None
    walked = False
    for line in lines:
        operation, *args = line.split(",")
        if operation == "wait" and len(args) == 1 and native_route_integer(args[0], 0, 2**32 - 1):
            continue
        if operation == "teleport" and len(args) == 2 and all(
                native_training_gate(gate) if use_names else re.fullmatch(r"[A-Za-z0-9_-]{1,120}", gate) for gate in args):
            continue
        if quest and valid_quest_script_step(operation, args):
            continue
        if operation != "walk" or not 3 <= len(args) <= 5 or not all(native_route_coordinate(value) for value in args[-3:]):
            return None
        if len(args) == 4 and not native_route_integer(args[0], -32768, 65535):
            return None
        if len(args) == 5 and not all(native_route_integer(value, 0, 255) for value in args[:2]):
            return None
        walked = True
    return script.encode("utf-8" if use_names else "ascii") if walked else None


def materialize_training_script(payload):
    directory = CONFIG.parent.resolve(strict=True) / "SrosterTrainingScripts"
    directory.mkdir(exist_ok=True)
    if directory.is_symlink() or directory.resolve(strict=True) != directory:
        return None
    path = directory / (hashlib.sha256(payload).hexdigest() + ".txt")
    if path.is_symlink():
        return None
    if path.exists():
        if not path.is_file() or path.stat().st_size != len(payload):
            return None
        with path.open("rb") as stream:
            return path if stream.read(len(payload) + 1) == payload else None
    handle, temporary = tempfile.mkstemp(dir=str(directory), prefix=".sroster-", suffix=".tmp")
    try:
        with os.fdopen(handle, "wb") as stream:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)
    return path


def configured_pc_path(filename):
    if (not isinstance(filename, str) or not 1 <= len(filename) <= 1024 or "\0" in filename
            or filename.startswith(("//", "\\\\"))):
        return None
    path = Path(filename)
    if path.drive and not path.is_absolute():
        return None
    return CONFIG.parent / path


def configured_local_path(filename, suffix):
    path = configured_pc_path(filename)
    if path is None or path.suffix.lower() != suffix or not stat.S_ISREG(path.lstat().st_mode):
        return None
    path = path.resolve(strict=True)
    return None if str(path).startswith(("//", "\\\\")) else path


def is_reparse_point(info):
    return getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT != 0


def read_local_training_script(filename, quest=False, lure=False, *, directory=None):
    try:
        path = configured_local_path(filename, ".txt")
        if path is None or (directory is not None and path.parent != directory):
            return None
        with path.open("rb") as source:
            info = os.fstat(source.fileno())
            if not stat.S_ISREG(info.st_mode) or not 1 <= info.st_size <= 65536:
                return None
            if directory is not None:
                current = path.lstat()
                if (not stat.S_ISREG(current.st_mode) or is_reparse_point(current)
                        or not os.path.samestat(info, current) or directory.resolve(strict=True) != directory):
                    return None
            raw = source.read(65537)
        if len(raw) > 65536:
            return None
        encoding = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
        text = raw.decode(encoding)
        if (lure or directory is not None) and any(
                (ord(ch) < 32 and ch not in "\t\r\n") or 127 <= ord(ch) <= 159 for ch in text):
            return None
        if lure:
            # The operator approves these PC-local files. phBot interprets the original native commands.
            rows = text.splitlines()
            if len(rows) > 1024 or not any(row.strip() and not row.lstrip().startswith("#") for row in rows):
                return None
            return path, hashlib.sha256(raw).hexdigest()
        lines = []
        for line in text.splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                operation, *args = (part.strip() for part in line.split(","))
                lines.append(",".join([operation if quest or directory is not None else operation.lower(), *args]))
        if training_script_bytes("\n".join(lines) + "\n", quest, native_gate_names=True) is None:
            return None
        return path, hashlib.sha256(raw).hexdigest()
    except (OSError, RuntimeError, ValueError):
        return None


def configured_local_choices(config, me, setting, files_key):
    choices = {}
    for entry in config.get("command_characters") or []:
        if not matches([entry], me) or not isinstance(entry.get("settings"), list) or setting not in entry["settings"]:
            continue
        files = entry.get(files_key)
        if not isinstance(files, dict):
            continue
        for label, filename in files.items():
            if len(choices) == 64:
                break
            if valid_label(label) and label.strip() == label:
                choices.setdefault(label, filename)
    return sorted(choices.items(), key=lambda item: item[0].casefold())


SCRIPT_DIRECTORY_LIMIT = 8
SCRIPT_DIRECTORY_ENTRIES = 256
DISCOVERED_SCRIPT_CANDIDATES = 128


def local_directory_members(path, suffix):
    try:
        root = configured_pc_path(path)
        if root is None:
            return ()
        info = root.lstat()
        if not stat.S_ISDIR(info.st_mode) or is_reparse_point(info):
            return ()
        root = root.resolve(strict=True)
        if str(root).startswith(("//", "\\\\")):
            return ()
        with os.scandir(root) as entries:
            members = list(islice(entries, SCRIPT_DIRECTORY_ENTRIES + 1))
        if len(members) > SCRIPT_DIRECTORY_ENTRIES:
            return ()
        return sorted(
            (root / entry.name for entry in members if not entry.name.startswith(".")
             and entry.name.lower().endswith(suffix) and entry.is_file(follow_symlinks=False)),
            key=lambda file: (file.name.casefold(), file.name),
        )
    except (OSError, RuntimeError, ValueError):
        return ()


def discovered_script_files(config, me, setting, directories_key):
    if command_enabled(config, me) and "command_characters" not in config:
        for file in local_directory_members("SrosterScripts", ".txt"):
            if valid_label(file.stem) and file.stem.strip() == file.stem:
                yield file.stem, str(file), file.parent
        return
    directories = configured_local_choices(config, me, setting, directories_key)[:SCRIPT_DIRECTORY_LIMIT] if directories_key else ()
    for label, directory in directories:
        for file in local_directory_members(directory, ".txt"):
            choice = f"{label} / {file.stem}"
            if valid_label(choice) and choice.strip() == choice:
                yield choice, str(file), file.parent


def local_script_choices(config, me, session, profile, setting, files_key, quest=False, lure=False, *, directories_key=None):
    configured = ((label, filename, None) for label, filename in configured_local_choices(config, me, setting, files_key))
    discovered = islice(discovered_script_files(config, me, setting, directories_key), DISCOVERED_SCRIPT_CANDIDATES)
    chosen_paths = set()
    chosen_labels = set()
    count = 0
    purpose = "local-quest-script:" if quest else "local-" + setting.replace("_", "-") + ":"
    for label, filename, directory in chain(configured, discovered):
        selected = read_local_training_script(filename, quest, lure, directory=directory)
        if selected is None:
            continue
        path, digest = selected
        if (quest and len(str(path)) > 1024) or (lure and not valid_label(str(path), 1024)):
            continue
        key = label.casefold()
        if directory is not None and (path in chosen_paths or key in chosen_labels):
            continue
        chosen_paths.add(path)
        chosen_labels.add(key)
        token = mastery_revision(session, purpose + profile, [label, str(path), digest])
        yield token, label, path
        count += 1
        if count == 64:
            return


def local_training_scripts(config, me, session, profile):
    return local_script_choices(config, me, session, profile, "training_script", "training_script_files",
                                directories_key="training_script_directories")


def local_condition_scripts(config, me, session, profile):
    seen = set()
    for token, label, path in local_script_choices(config, me, session, profile, "standalone_conditions",
                                                  "condition_script_files", directories_key="condition_script_directories"):
        if path not in seen and valid_label(str(path), 1024):
            seen.add(path)
            yield token, label, path


def local_condition_functions(config, me, session, profile):
    seen = set()
    for label, name in configured_local_choices(config, me, "standalone_conditions", "condition_python_functions"):
        if isinstance(name, str) and re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]{0,119}", name) and name not in seen:
            seen.add(name)
            yield mastery_revision(session, "condition-python:" + profile, [label, name]), label, name


def native_training_script_choices(definitions, session, profile):
    for name, area in sorted(definitions.items()):
        if not training_area_has_script(area):
            continue
        path, lines = area["Path"], area.get("Data", [])
        if path.strip():
            if lines or not Path(path).is_absolute():
                continue
            source = read_local_training_script(path)
            if source is None:
                continue
            file, digest = source
            path = str(file)
            fingerprint = ["file", path, digest]
        else:
            if not lines or any("\r" in line or "\n" in line for line in lines):
                continue
            payload = training_script_bytes("\n".join(lines) + "\n", native_gate_names=True)
            if payload is None:
                continue
            path = ""
            fingerprint = ["inline", hashlib.sha256(payload).hexdigest()]
        token = mastery_revision(session, "saved-area-script:" + profile, [name, fingerprint])
        yield token, name, path, lines


def project_saved_area_scripts(saved, configured, *, include_assignments):
    approved = {}
    if include_assignments:
        for token, _, path in configured:
            approved.setdefault(path, token)
    choices = []
    for token, name, path, _ in saved:
        choice = {"id": token, "label": name}
        if include_assignments:
            if not path:
                choice["assignment"] = {"kind": "inline"}
            elif (local := approved.get(Path(path))) is not None:
                choice["assignment"] = {"kind": "local", "id": local}
        choices.append(choice)
    return choices


def local_quest_scripts(config, me, session, profile):
    return local_script_choices(config, me, session, profile, "quest_rules", "quest_script_files", quest=True,
                                directories_key="quest_script_directories")


def local_lure_scripts(config, me, session, profile):
    return local_script_choices(config, me, session, profile, "lure_script", "lure_script_files", lure=True)


def valid_wave_file(raw):
    if len(raw) < 44 or raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        return False
    end = int.from_bytes(raw[4:8], "little") + 8
    if end > len(raw):
        return False
    offset = 12
    fmt, data = False, False
    while offset + 8 <= end:
        chunk = raw[offset:offset + 4]
        size = int.from_bytes(raw[offset + 4:offset + 8], "little")
        offset += 8
        if size > end - offset:
            return False
        fmt |= chunk == b"fmt " and size >= 16
        data |= chunk == b"data" and size > 0
        if fmt and data:
            return True
        offset += size + size % 2
    return False


def local_pick_sounds(config, me, session, profile):
    choices = configured_local_choices(config, me, "pick_rules", "pick_rule_sound_files")
    if "command_characters" not in config and pick_rule_access(config, me) == "edit":
        candidates = local_directory_members("SrosterSounds", ".wav")
        choices = [(file.stem, str(file)) for file in candidates
                   if valid_label(file.stem) and file.stem.strip() == file.stem][:64]
    for label, filename in choices:
        try:
            path = configured_local_path(filename, ".wav")
            if path is None or not valid_label(str(path), 512):
                continue
            with path.open("rb") as source:
                info = os.fstat(source.fileno())
                if not stat.S_ISREG(info.st_mode) or not 1 <= info.st_size <= PICK_RULE_SOUND_BYTES:
                    continue
                raw = source.read(PICK_RULE_SOUND_BYTES + 1)
            if len(raw) > PICK_RULE_SOUND_BYTES or not valid_wave_file(raw):
                continue
        except (OSError, ValueError, RuntimeError):
            continue
        token = mastery_revision(session, "local-pick-sound:" + profile,
                                 [label, str(path), hashlib.sha256(raw).hexdigest()])
        yield token, label, path


def prepare_lure_script(config, me, command, saved, session):
    params = command["parameters"]
    profile = params["profile"]
    if ("script_id" not in params or params["script_id"] is not None or "camp" in params
            or command.get("script") is not None):
        return None
    current = lure_script_path(saved)
    if current is None or params["expected_revision"] != lure_script_revision(session, profile, current):
        return None
    desired = ""
    if "local_script_id" in params:
        local_id = params["local_script_id"]
        if not isinstance(local_id, str) or re.fullmatch(r"[a-f0-9]{64}", local_id) is None:
            return None
        match = next((path for token, _, path in local_lure_scripts(config, me, session, profile)
                      if token == local_id), None)
        if match is None:
            return None
        desired = str(match)
    elif not current:
        return None
    updated = deepcopy(saved)
    updated["Lure"]["AutoLureScript"] = desired
    return desired, updated


def prepare_saved_training_script(config, me, command, saved, session):
    params = command["parameters"]
    camp = params.get("camp")
    if (not command_enabled(config, me) or params.get("scope") != "saved"
            or "script_id" not in params or not valid_label(camp)):
        return None
    current = editable_training_areas(saved)
    if (current is None or params["expected_revision"] != training_area_edit_revision(session, params["profile"], current)
            or camp not in current[0]):
        return None
    has_script = training_area_has_script(current[0][camp])
    if has_script is None:
        return None
    script_id = params["script_id"]
    path = ""
    if "local_script_id" in params:
        local_id = params["local_script_id"]
        if (not isinstance(local_id, str) or re.fullmatch(r"[a-f0-9]{64}", local_id) is None
                or script_id is not None or command.get("script") is not None):
            return None
        found = next((file for token, _, file in local_training_scripts(config, me, session, params["profile"])
                      if token == local_id), None)
        if found is not None:
            path, lines = str(found), []
        else:
            source = next(((file, rows) for token, name, file, rows in
                           native_training_script_choices(current[0], session, params["profile"])
                           if token == local_id and name != camp), None)
            if source is None:
                return None
            path, lines = source
    elif script_id is None:
        if command.get("script") is not None or not has_script:
            return None
        lines = []
    else:
        if type(script_id) is not int or script_id <= 0:
            return None
        script = command.get("script")
        payload = training_script_bytes(script, native_gate_names=True)
        if payload is None or len(payload) > 65536:
            return None
        lines = script[:-1].split("\n")

    updated = deepcopy(saved)
    area = updated["Loop"]["Script"][camp]
    area["Path"] = path
    if lines or "Data" in area:
        area["Data"] = lines.copy()
    return editable_training_areas(updated), updated


def same_training_script(path, expected):
    return bool(path) and Path(path).resolve() == expected


def assign_training_script(config, me, cmd):
    global next_report
    if (not setting_enabled(config, me, "training_script", "set_training_script")
            or not same_game_session(config, me, cmd)):
        return False
    parameters = cmd.get("parameters")
    if (not isinstance(parameters, dict) or parameters.keys() != {"profile", "camp", "script_id", "expected_revision"}
            or type(parameters["script_id"]) is not int or parameters["script_id"] <= 0):
        return False
    profile = get_profile()
    if not valid_profile_name(profile) or profile.casefold() == PROFILE_HOLD.casefold() or parameters["profile"] != profile:
        return False
    saved = read_training_profile(me, profile)
    target = training_script_target(profile, identify_training_area(get_training_area(), saved))
    if target is None or target[0]["camp"] != parameters["camp"]:
        return False
    revision = training_script_revision(game_session_id(game_epoch), saved, target)
    if revision is None or revision != parameters["expected_revision"]:
        return False
    payload = training_script_bytes(cmd.get("script"))
    path = materialize_training_script(payload) if payload is not None else None
    if path is None or time.time() >= cmd["expires"] or not same_game_session(config, me, cmd):
        return False
    if get_profile() != profile:
        return False
    saved = read_training_profile(me, profile)
    if (training_script_target(profile, identify_training_area(get_training_area(), saved)) != target
            or training_script_revision(game_session_id(game_epoch), saved, target) != revision):
        return False
    if same_training_script(target[1], path):
        return True
    changed = phBot.set_training_script(str(path))
    next_report = 0
    active_profile, active_area = current_training_area(me)
    after = training_script_target(active_profile, active_area)
    return changed is True and after is not None and after[0] == target[0] and same_training_script(after[1], path)


def change_radius(config, me, parameters):
    if not radius_enabled(config, me) or not isinstance(parameters, dict):
        return False
    if set(parameters) != {"expected", "radius"}:
        return False
    expected, radius = parameters["expected"], parameters["radius"]
    if type(radius) not in (int, float) or not math.isfinite(radius) or not 0 < radius <= 3.402824e38:
        return False
    profile, area = current_training_area(me)
    area = area or {}
    region = area.get("region")
    if type(region) is not int or not -32768 <= region <= 65535:
        return False
    current = {"profile": profile, "camp": area.get("name") or None, "camp_region": region % 65536,
               "camp_x": area.get("x"), "camp_y": area.get("y"), "radius": area.get("radius")}
    if expected != current:
        return False
    return bool(phBot.set_training_radius(float(radius)))


def handle_command():
    global command_worker, disconnect_request, next_report
    try:
        config, target, cmd = pending.get_nowait()
    except queue.Empty:
        return
    command_id = cmd.get("id")
    if not isinstance(command_id, str) or not re.fullmatch(r"[a-f0-9-]{36}", command_id):
        return
    success = False
    try:
        me = get_character_data() or {}
        cfg = read_config()
        same_character = all(target[k] == cmd.get(k) == me.get(k) for k in ("server", "name"))
        actions = {"start_bot": start_bot, "stop_bot": stop_bot}
        name = cmd.get("action")
        action = actions.get(name)
        dispatch_until = cmd.get("_dispatch_until")
        if (not game_loading and cfg == config and same_character and selected(cfg, me)
                and type(cmd.get("expires")) is int and time.time() < cmd["expires"]
                and (dispatch_until is None or time.monotonic() < dispatch_until)
                and same_game_session(cfg, me, cmd)
                and (pick_rule_access(cfg, me) == "edit" if name == "edit_pick_rules"
                     else command_enabled(cfg, me))):
            if cmd.get("authorize_dispatch") is True and dispatch_until is None:
                command_worker = threading.Thread(target=authorize_command, args=(config, target, cmd), daemon=True)
                command_worker.start()
                return
            # phBot's native API must run on the plugin's event thread.
            if cmd.get("action") == "set_training_radius":
                success = change_radius(cfg, me, cmd.get("parameters"))
            elif cmd.get("action") == "set_training_area":
                success = change_training_area(cfg, me, cmd)
            elif (cmd.get("action") == "assign_training_script" and isinstance(cmd.get("parameters"), dict)
                  and "scope" not in cmd["parameters"]):
                success = assign_training_script(cfg, me, cmd)
            elif cmd.get("action") == "set_profile":
                success = change_profile(cfg, me, cmd)
            elif cmd.get("action") == "edit_pick_rules":
                success = change_pick_rules(cfg, me, cmd)
            elif cmd.get("action") == "edit_town_buy":
                success = change_town_buy(cfg, me, cmd)
            elif cmd.get("action") == "edit_trade_items":
                success = change_trade_items(cfg, me, cmd)
            elif cmd.get("action") == "edit_stall_rules":
                success = change_stall_rules(cfg, me, cmd)
            elif cmd.get("action") == "edit_quest_rules":
                success = change_quest_rules(cfg, me, cmd)
            elif cmd.get("action") in PROFILE_WRITES:
                success = profile_writer.start(cfg, target, me, cmd)
                if success is None:
                    return
            elif cmd.get("action") in ("start_trace", "stop_trace"):
                success = change_trace(cfg, me, cmd)
            elif cmd.get("action") in ("start_trade", "stop_trade"):
                success = change_trade(cfg, me, cmd)
            elif cmd.get("action") == "donate_guild_gp":
                success = guild_donation.start(cfg, target, me, cmd)
                if success is None:
                    return
            elif cmd.get("action") == "invite_guild_member":
                success = guild_invite.start(cfg, target, me, cmd)
                if success is None:
                    return
            elif cmd.get("action") in ALCHEMY_ACTIONS:
                success = remote_alchemy.execute(cfg, me, cmd)
                if success:
                    next_report = time.monotonic() + 1
            elif cmd.get("action") == "reverse_return":
                success = use_reverse(cfg, me, cmd)
                if success is None:
                    return
            elif cmd.get("action") in TRANSITION_ACTIONS:
                success = start_native_transition(cfg, target, me, cmd)
                if success is None:
                    return
            elif cmd.get("action") == "walk_to":
                success = execute_walk_to(cfg, me, cmd)
            elif cmd.get("action") == "use_teleport":
                success = execute_use_teleport(cfg, me, cmd)
            elif cmd.get("parameters", {}) == {}:
                if action:
                    success = bool(action())
                elif name in NATIVE_ACTIONS and action_enabled(cfg, me, name):
                    if name == "sort_inventory":
                        # phBot acknowledges the request before its sorting worker finishes.
                        success = phBot.sort_inventory() is True
                    elif name == "return_to_town":
                        success = use_town_return(cfg, me, cmd)
                        if success is None:
                            return
                    elif name == "disconnect" and disconnect_request is None:
                        # The native call returns None. Only the scoped disconnect callback confirms it.
                        scope, epoch = cmd["_local_session"]
                        disconnect_request = (cfg, target, command_id, cmd["expires"], scope, epoch)
                        try:
                            phBot.disconnect()
                        except Exception:
                            if disconnect_request is None:
                                return  # A synchronous callback already acknowledged the command.
                            disconnect_request = None
                            raise
                        return
    except Exception:
        success = False
    ack_options = {}
    if cmd.get("_local_session"):
        ack_options["expected_credential"] = cmd["_local_session"][0][-1]
    threading.Thread(target=acknowledge, args=(config, target, command_id, success),
                     kwargs=ack_options, daemon=True).start()


def event_loop():
    global next_report, worker, last_message, outcome, active_config, next_poll, command_worker
    global last_snapshot_at
    if publisher_socket.accepted and not publisher_socket.reported:
        log("Sroster: " + publisher_text("socket_confirmed", PUBLISHER_LOCALE))
        publisher_socket.reported = True
    global active_game_frame, lost_game_scope, disconnect_request
    global next_route_poll, route_worker
    # Native disconnects can arrive while the full report and live upload workers are still busy.
    live_game_events.tick_disconnects(active_config, time.monotonic())
    if network_panel is not None:
        network_panel.update()
    if disconnect_request is not None and time.time() >= disconnect_request[3]:
        disconnect_request = None
    check_native_transitions()
    check_reverse_arrival()
    check_town_arrival()
    guild_invite.tick()
    frame = active_game_frame
    native_assets.tick(frame, game_epoch)
    drop_pickups.flush((frame[0], game_epoch) if frame is not None else None)
    shop_purchases.flush()
    try:
        if profile_writer.tick():
            return
    except (OSError, ValueError, RuntimeError):
        if profile_writer.job is not None:
            profile_writer.job = None
            return
    handle_command()
    if profile_writer.job:
        return
    handle_route()
    chat_capture.dispatch_send()
    now = time.monotonic()
    wall_time = int(time.time())
    if (active_game_frame is not None and active_game_frame != last_confirmed_game_frame
            and worker and not worker.is_alive()):
        next_report = min(next_report, now + PUBLISHER_RETRY_SECONDS)
    if (now >= next_report and not (worker and worker.is_alive())
            and (last_snapshot_at is None or wall_time > last_snapshot_at)):
        # Check enrollment and incomplete logins cheaply until a full sample is possible.
        next_report = now + PUBLISHER_RETRY_SECONDS
        if outcome and outcome != "sent" and now - last_message >= 120:
            log("Sroster: " + publisher_text("report_diagnostic", PUBLISHER_LOCALE, code=outcome))
            last_message = now
        try:
            active_config = read_config()
            if active_config:
                me = {} if game_loading else get_character_data() or {}
                if me.get("name") and me.get("server") and me.get("level") and selected(active_config, me):
                    containers = {}
                    nearby = {}
                    social = {}
                    training_area = current_training_area(me)
                    roll_state = character_inventory.roll_state
                    pets = optional_read("get_pets")
                    payload = collect(me, containers, nearby, training_area=training_area, social=social,
                                      native_pets=pets, publisher_config=active_config)
                    payload["continuous_snapshot"] = True
                    last_snapshot_at = payload["at"]
                    observe_game_frame(active_config, payload)
                    chat_capture.advertise_send(active_config, me, payload)
                    payload["message_alerts"] = message_arrivals_enabled(active_config, me)
                    payload["bot_controls"] = command_enabled(active_config, me)
                    payload["radius_controls"] = radius_enabled(active_config, me)
                    payload["return_controls"] = action_enabled(active_config, me, "return_to_town")
                    payload["disconnect_controls"] = action_enabled(active_config, me, "disconnect")
                    payload["sort_controls"] = action_enabled(active_config, me, "sort_inventory")
                    payload["stop_trace_controls"] = action_enabled(active_config, me, "stop_trace")
                    payload["start_trade_controls"] = action_enabled(active_config, me, "start_trade")
                    payload["stop_trade_controls"] = action_enabled(active_config, me, "stop_trade")
                    payload["walk_controls"] = action_enabled(active_config, me, "walk_to")
                    payload["teleport_controls"] = action_enabled(active_config, me, "use_teleport")
                    if action_enabled(active_config, me, "start_trace"):
                        if reports_character(active_config, me, "live_measurement_characters"):
                            payload["trace_targets_live"] = True
                        choices, source = trace_targets(active_config, me)
                        if choices is not None:
                            payload.update(trace_targets=choices, trace_targets_source=source)
                    payload.update(reverse_options(active_config, me))
                    if (action_enabled(active_config, me, "reverse_return")
                            and reports_character(active_config, me, "live_measurement_characters")):
                        payload["reverse_controls_live"] = True
                    session = (active_game_frame[0], game_epoch)
                    locale = me.get("locale")
                    if type(locale) is not int:
                        locale = optional_read("get_locale")
                    if (locale == VSRO and social_int(me.get("account_id"), 1, 2**63 - 1) is not None
                            and combat_damage_enabled(active_config, me)):
                        combat_damage.tick(active_config, active_game_frame, now)
                        if combat_damage.scope == session and combat_damage.actor is not None:
                            payload.update(combat_live=True, combat_run=combat_damage.run)
                    pet_deaths.observe(active_game_frame, pets, locale, now)
                    if locale == VSRO and reports_character(active_config, me, "avatar_characters"):
                        payload["avatar"] = character_inventory.snapshot(active_config, me, session[0], locale)
                    else:
                        character_inventory.slots = None
                    character_inventory.project_rolls(active_config, me, session[0], locale,
                                                      roll_state.player if roll_state is not None else None,
                                                      payload.get("inventory", ()),
                                                      (containers.get("equipment") or {}).get("items", ()))
                    if roll_state is not None:
                        character_inventory.project_pickup_pet_rolls(active_config, session[0], roll_state.pet, pets,
                                                                    containers.get("pickup_pet"))
                        character_inventory.project_chest_rolls(active_config, me, session[0], roll_state.chests, containers)
                    if party_loot_enabled(active_config, me, locale):
                        payload["party_loot_observation"] = True
                    if item_watch_enabled(active_config, me, locale):
                        payload["item_watch_observation"] = True
                    else:
                        exchange_acquisitions.offer = ()
                        stall_purchases.reset()
                    premium_timer = premium.sample(session, active_config, me, locale)
                    if premium_timer is not None:
                        payload["premium"] = premium_timer
                    if locale == ISRO and reports_character(active_config, me, "vip_login_unix_characters"):
                        vip = native_vip.sample(active_config, me, session[0], locale)
                        if vip is not None:
                            payload["vip"] = vip
                    else:
                        native_vip.reset()
                    payload["consignment_observation"] = consignment.sample(session, active_config, me, locale)
                    if payload["consignment_observation"]:
                        revision, consignment_stock, details = consignment.report(read_item_catalog(active_config, me["server"]))
                        if consignment_stock is not None and consignment_stock["observed_at"] > payload["at"]:
                            revision, consignment_stock = 0, None
                        payload["consignment_revision"] = revision
                        if consignment_stock is not None:
                            payload["consignment"] = consignment_stock
                            if details:
                                payload["consignment_details"] = details
                    payload["stall_sale_observation"] = stall_sales.sample(session, active_config, me, locale)
                    payload["stall_stock_observation"] = stall_sales.stock_enabled
                    if stall_sales.stock_enabled:
                        revision, stock_frame = stall_sales.publisher_frame(active_config, me["server"])
                        payload["stall_stock_revision"] = revision
                        if stock_frame["stock"] is not None:
                            payload["stall_stock"] = stock_frame["stock"]
                            if "details" in stock_frame:
                                payload["stall_item_details"] = stock_frame["details"]
                    if payload["stall_sale_observation"]:
                        sales = sample_stall_sales(session[0], payload)
                        if sales:
                            payload["stall_sale_events"] = sales
                    if locale == VSRO:
                        for field, kind in WALLET_REPORT_EVENTS.items():
                            receipts = sample_wallet_events(session[0], payload, kind)
                            if receipts:
                                payload[field] = receipts
                    storage_movement = gold_storage_moves.sample(session, payload, locale, containers.get("guild"))
                    if storage_movement is not None:
                        payload["storage_movement"] = storage_movement
                    payload.update(remote_alchemy.report(active_config, me, session))
                    transition_fields, _ = transition_options(active_config, me, session)
                    payload.update(transition_fields)
                    if (locale == VSRO and enabled_job_suit_actions(active_config, me)
                            and reports_character(active_config, me, "live_measurement_characters")):
                        payload["job_suit_live"] = True
                    donation = guild_donation.observation(active_config, me, session)
                    if donation is not None:
                        payload["guild_donation"] = donation
                    if locale == VSRO:
                        own = next((row for row in social.get("guild") or [] if row["name"] == me["name"]), None)
                        if own is not None and (authority := guild_invite_bit(own.get("authority"))) is not None:
                            payload["guild_can_invite"] = authority
                    invitation = guild_invite.observation(active_config, me, session)
                    if invitation is not None:
                        guild, choices = invitation
                        payload["guild_invite"] = {"guild": guild, "choices": [
                            {"player": player, "expected_revision": rev} for player, (_, rev) in choices.items()
                        ]}
                    payload["route_walk"] = route_enabled(active_config, me, "walking")
                    if payload["route_walk"]:
                        payload["route_walk_world"] = True
                    payload["route_teleports"] = route_enabled(active_config, me, "allow_teleports")
                    payload["radar_sampling"] = radar_enabled(active_config, me)
                    protection = None
                    training = None
                    script_target = None
                    if isinstance(payload.get("profile"), str):
                        profile, native_area = training_area
                        profiles = available_profiles(active_config, me, profile)
                        if profiles:
                            payload["available_profiles"] = profiles
                        protection = (optional_read("get_config_path"), profile_filename(me, profile))
                        if setting_enabled(active_config, me, "training_area", "set_training_area"):
                            training = training_snapshot(profile, native_area)
                        if setting_enabled(active_config, me, "training_script", "set_training_script"):
                            script_target = training_script_target(profile, native_area)
                    log_source = (optional_read("get_log_dir"), game_epoch)
                    asset_discovery = None
                    if (CONFIG.parent / "SrosterAssets" / "native_asset_worker.py").is_file():
                        client = optional_read("get_client")
                        path = client.get("path") if isinstance(client, dict) else None
                        asset_discovery = (optional_read("get_locale"), path if isinstance(path, str) else None)
                    worker = threading.Thread(target=publish,
                                              args=(active_config, payload, containers, nearby, protection, log_source, training, social),
                                              kwargs={"script_target": script_target,
                                                      "pick_rules_locale": native_pick_locale(me),
                                                      "asset_discovery": asset_discovery,
                                                      "flower_choices": training_flower_choices() if protection is not None else None},
                                              daemon=True)
                    next_report = now + PUBLISHER_SNAPSHOT_SECONDS
                    worker.start()
                else:
                    gold_log.source = None
                    stall_sales.reset()
                    consignment.reset()
                    premium.reset()
                    if me.get("name") and me.get("server"):
                        active_game_frame = lost_game_scope = None
            else:
                gold_log.source = None
                stall_sales.reset()
                consignment.reset()
                premium.reset()
        except Exception as exc:
            gold_log.source = None
            stall_sales.reset()
            consignment.reset()
            premium.reset()
            active_config = None
            outcome = type(exc).__name__
    game_ping.tick(active_config, active_game_frame, time.monotonic())
    chat_capture.tick(active_config, now)
    combat_evidence.tick(active_config, None if game_loading else active_game_frame, now)
    combat_damage.tick(active_config, None if game_loading else active_game_frame, now)
    if game_loading or not active_config:
        return
    try:
        radar_publisher.tick(active_config, now)
    except (OSError, ValueError, TypeError, RuntimeError):
        pass
    try:
        world3d_publisher.tick(active_config, now)
    except (OSError, ValueError, TypeError, RuntimeError):
        pass
    # Native reads stay on the phBot thread. Live uploads use their own worker.
    live_measurements.tick(active_config, now)
    combat_publisher.tick(active_config, now)
    consignment_publisher.tick(active_config, now)
    stall_stock_publisher.tick(active_config, now)
    native_console.tick(active_config, now)
    live_game_events.tick(active_config, now)
    check_commands = (active_config.get("gameplay_writes", True) is True and now >= next_poll
                      and (any_reporters_allowed(active_config, "command_characters") or pick_rules.snapshot is not None)
                      and not (command_worker and command_worker.is_alive()) and pending.empty())
    check_routes = (any_reporters_allowed(active_config, "route_characters")
                    and now >= next_route_poll and now - last_route_attempt >= NATIVE_ROUTE_COOLDOWN_SECONDS
                    and not (route_worker and route_worker.is_alive()) and pending_route.empty())
    if not (check_commands or check_routes):
        return
    if check_commands:
        next_poll = now + LIVE_WORK_POLL_SECONDS
    if check_routes:
        next_route_poll = now + LIVE_WORK_POLL_SECONDS
    try:
        me = get_character_data() or {}
        if me.get("name") and me.get("server") and selected(active_config, me):
            target = {"name": me["name"], "server": me["server"]}
            scope = event_scope(active_config, me["server"], me["name"], me.get("account_id"))
            session = (scope, game_epoch)
            if check_commands and (command_enabled(active_config, me)
                                   or (pick_rules.snapshot is not None and pick_rule_access(active_config, me) == "edit")):
                command_worker = threading.Thread(target=poll_command, args=(active_config, target, session), daemon=True)
                command_worker.start()
            if check_routes and any(route_enabled(active_config, me, mode) for mode in ROUTE_CALLS):
                route_worker = threading.Thread(target=poll_route, args=(active_config, target, session), daemon=True)
                route_worker.start()
    except Exception as exc:
        outcome = type(exc).__name__


PUBLISHER_LANGUAGES = ("en", "tr", "de", "es", "pt-BR")
PUBLISHER_COPY = {
    "source": ("Send from", "Gönderim kaynağı", "Senden über", "Enviar desde", "Enviar por"),
    "refresh": ("Refresh networks", "Ağları yenile", "Netzwerke aktualisieren", "Actualizar redes", "Atualizar redes"),
    "save": ("Save network", "Ağı kaydet", "Netzwerk speichern", "Guardar red", "Salvar rede"),
    "automatic": ("Automatic", "Otomatik", "Automatisch", "Automática", "Automática"),
    "interface": ("Interface {id}", "Ağ arabirimi {id}", "Schnittstelle {id}", "Interfaz {id}", "Interface {id}"),
    "adapter": ("Adapter {id} · {address}", "Bağdaştırıcı {id} · {address}", "Adapter {id} · {address}",
                "Adaptador {id} · {address}", "Adaptador {id} · {address}"),
    "saved": ("Saved: {network}", "Kayıtlı: {network}", "Gespeichert: {network}",
              "Red guardada: {network}", "Rede salva: {network}"),
    "preference_unreadable": (
        "Saved network preference is unreadable. Choose a network and save it.",
        "Kayıtlı ağ ayarı okunamadı. Bir ağ seçip kaydet.",
        "Die gespeicherte Netzwerkeinstellung ist nicht lesbar. Wähle und speichere ein Netzwerk.",
        "No se puede leer la red guardada. Elige una red y guárdala.",
        "Não foi possível ler a rede salva. Escolha uma rede e salve.",
    ),
    "checking": ("Checking available networks…", "Kullanılabilir ağlar denetleniyor…",
                 "Verfügbare Netzwerke werden geprüft…", "Comprobando redes disponibles…", "Verificando redes disponíveis…"),
    "save_failed": ("Could not save the network preference. Try again.", "Ağ ayarı kaydedilemedi. Yeniden dene.",
                    "Die Netzwerkeinstellung konnte nicht gespeichert werden. Versuche es erneut.",
                    "No se pudo guardar la red. Inténtalo de nuevo.", "Não foi possível salvar a rede. Tente novamente."),
    "list_unavailable": ("Network list unavailable.", "Ağ listesi kullanılamıyor.", "Netzwerkliste nicht verfügbar.",
                         "Lista de redes no disponible.", "Lista de redes indisponível."),
    "paused": ("Sending paused. Refresh networks or choose Automatic.",
               "Gönderim duraklatıldı. Ağları yenile veya Otomatik seç.",
               "Übertragung pausiert. Aktualisiere die Netzwerke oder wähle Automatisch.",
               "Envío en pausa. Actualiza las redes o elige Automática.",
               "Envio pausado. Atualize as redes ou escolha Automática."),
    "sent": ("Live.", "Canlı.", "Live.", "En directo.", "Ao vivo."),
    "report_unavailable": ("Updates unavailable.", "Güncellemeler alınamıyor.", "Aktualisierungen nicht verfügbar.",
                           "Actualizaciones no disponibles.", "Atualizações indisponíveis."),
    "waiting": ("Waiting to connect.", "Bağlantı bekleniyor.", "Warte auf Verbindung.",
                "Esperando conexión.", "Aguardando conexão."),
    "socket_confirmed": ("Live publisher WebSocket confirmed.", "Canlı eklentinin WebSocket bağlantısı doğrulandı.",
                         "WebSocket-Verbindung des Plugins bestätigt.", "WebSocket del complemento en directo confirmado.",
                         "WebSocket do plugin ao vivo confirmado."),
    "report_diagnostic": ("Report unavailable ({code})", "Rapor kullanılamıyor ({code})",
                          "Bericht nicht verfügbar ({code})", "Informe no disponible ({code})",
                          "Relatório indisponível ({code})"),
    "combat_evidence": ("Native combat sample", "Oyun içi savaş örneği", "Native Kampfstichprobe",
                        "Muestra de combate del juego", "Amostra de combate do jogo"),
}


def read_publisher_locale():
    try:
        value = (read_config() or {}).get("interface_language")
    except (OSError, ValueError):
        return "en"
    if isinstance(value, str):
        requested = value.strip().replace("_", "-").casefold()
        for code in PUBLISHER_LANGUAGES:
            if code.casefold() == requested:
                return code
    return "en"


def publisher_text(key, locale, **values):
    return PUBLISHER_COPY[key][PUBLISHER_LANGUAGES.index(locale)].format(**values)


def parse_network_choices(raw, locale="en"):
    rows = json.loads(raw)
    if not isinstance(rows, list):
        raise ValueError("Invalid adapter listing")
    choices = {}
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get("IPAddress"), str):
            continue
        try:
            source = network_source(row.get("InterfaceIndex"), row["IPAddress"].split("%", 1)[0])
        except ValueError:
            continue
        name = social_label(row.get("InterfaceAlias"), 80) or publisher_text("interface", locale, id=source.interface)
        choices[source] = f"{name} · {source.address}"
    return dict(sorted(choices.items(), key=lambda item: (item[1].casefold(), item[0])))


def windows_network_choices(locale="en"):
    if sys.platform != "win32":
        return {}
    powershell = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    script = (
        "$ErrorActionPreference = 'Stop'; "
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); "
        "$addresses = @(Get-NetIPAddress -AddressState Preferred | "
        "Select-Object InterfaceIndex, InterfaceAlias, IPAddress); "
        "ConvertTo-Json -InputObject $addresses -Compress"
    )
    result = subprocess.run([str(powershell), "-NoProfile", "-NonInteractive", "-Command", script],
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True, timeout=6,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    return parse_network_choices(result.stdout.decode("utf-8-sig"), locale)


class NetworkPanel:
    def __init__(self, gui, locale="en", *, controls=True):
        self.gui = gui
        self.locale = locale
        self.controls = controls
        self.discovered = {}
        self.choices = []
        self.result = queue.SimpleQueue()
        self.scanning = False
        self.last_outcome = None
        if controls:
            QtBind.createLabel(gui, self.text("source"), 12, 16)
            self.selector = QtBind.createCombobox(gui, 120, 12, 315, 25)
            QtBind.createButton(gui, "sroster_refresh_networks", self.text("refresh"), 12, 48)
            QtBind.createButton(gui, "sroster_save_network", self.text("save"), 196, 48)
            self.saved = QtBind.createLabel(gui, "", 12, 83)
            self.render()
        self.report = QtBind.createLabel(gui, self.text("waiting"), 12, 110 if controls else 16)

    def text(self, key, **values):
        return publisher_text(key, self.locale, **values)

    def render(self, discovery_unavailable=False):
        options = {None: self.text("automatic"), **self.discovered}
        try:
            source = read_network_source()
        except (OSError, ValueError):
            self.choices = list(options)
            message = self.text("preference_unreadable")
        else:
            if source not in options:
                options[source] = self.text("adapter", id=source.interface, address=source.address)
            # The first combo entry is selected by Qt when the list is rebuilt.
            self.choices = [source, *(key for key in options if key != source)]
            message = self.text("saved", network=options[source])
        QtBind.clear(self.gui, self.selector)
        for option in self.choices:
            QtBind.append(self.gui, self.selector, options[option])
        self.show_saved(message + (" · " + self.text("list_unavailable") if discovery_unavailable else ""))

    def show_saved(self, message):
        QtBind.setText(self.gui, self.saved, message)

    def refresh(self):
        if not self.controls or self.scanning:
            return
        self.scanning = True
        self.show_saved(self.text("checking"))
        threading.Thread(target=self.scan, daemon=True).start()

    def scan(self):
        try:
            self.result.put(windows_network_choices(self.locale))
        except (OSError, ValueError, subprocess.SubprocessError):
            self.result.put(None)

    def save(self):
        if not self.controls:
            return
        index = QtBind.currentIndex(self.gui, self.selector)
        if self.scanning or not 0 <= index < len(self.choices):
            return
        source = self.choices[index]
        try:
            replace_json(network_preferences_path(), source._asdict() if source else None)
        except OSError:
            self.show_saved(self.text("save_failed"))
            return
        self.render()

    def update(self):
        try:
            discovered = self.result.get_nowait()
        except queue.Empty:
            pass
        else:
            self.scanning = False
            self.discovered = discovered or {}
            self.render(discovered is None)
        if outcome == self.last_outcome:
            return
        self.last_outcome = outcome
        if outcome == NETWORK_PAUSED:
            message = self.text("paused" if self.controls else "report_unavailable")
        elif outcome == "sent":
            message = self.text("sent")
        else:
            message = self.text("report_unavailable" if outcome else "waiting")
        QtBind.setText(self.gui, self.report, message)


def sroster_refresh_networks():
    if network_panel is not None:
        network_panel.refresh()


def sroster_save_network():
    if network_panel is not None:
        network_panel.save()


PUBLISHER_LOCALE = read_publisher_locale()
network_panel = None
if QtBind is not None:
    network_panel = NetworkPanel(QtBind.init(__name__, "Sroster"), PUBLISHER_LOCALE, controls=CONFIG.is_file())
    network_panel.refresh()
