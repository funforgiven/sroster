"""Resolve native Silkroad Online character, item, skill, effect and UI catalogs from Media textdata."""

from __future__ import annotations

from pathlib import PurePosixPath
from typing import Callable

from route_objects import client_path


TEXTDATA_ROOT = PurePosixPath("server_dep/silkroad/textdata")
MAX_TEXTDATA_BYTES = 16 * 1024 * 1024


def _decode_text(raw: bytes) -> str:
    if raw.startswith((b"\xff\xfe", b"\xfe\xff")):
        return raw.decode("utf-16", errors="replace")
    return raw.decode("cp949", errors="replace")


def _normalize_res_bsr(raw_path: str) -> str | None:
    val = raw_path.strip()
    if not val or val.lower() == "xxx" or val.lower() == "none":
        return None
    try:
        rel = client_path(val)
    except ValueError:
        return None
    if rel.suffix not in (".bsr", ".cpd"):
        return None
    if rel.parts[0] != "res":
        rel = PurePosixPath("res") / rel
    return rel.as_posix()


def _normalize_icon(raw_path: str, prefix: str = "icon") -> str | None:
    val = raw_path.strip()
    if not val or val.lower() in ("xxx", "none"):
        return None
    try:
        rel = client_path(val)
    except ValueError:
        return None
    if rel.suffix != ".ddj":
        return None
    if prefix and rel.parts[0] != prefix:
        rel = PurePosixPath(prefix) / rel
    return rel.as_posix()


def _slot_kind_from_tids(tid2: int, tid3: int, tid4: int, code: str) -> tuple[str | None, str | None]:
    """Map Silkroad item TypeID2/3/4 to equipment slot kind and weapon stance."""
    upper = code.upper()
    if tid2 != 1:
        return None, None
    # Armor / Garment / Protector / Heavy / Robe / Light (CH: tid3=1,2,3; EU: tid3=9,10,11)
    if tid3 in (1, 2, 3, 9, 10, 11):
        slot_map = {1: "head", 2: "shoulders", 3: "chest", 4: "legs", 5: "hands", 6: "feet"}
        return slot_map.get(tid4), None
    # Shield (CH: tid3=4; EU: tid3=4)
    if tid3 == 4:
        return "shield", None
    # Avatar (tid3=13)
    if tid3 == 13:
        if tid4 == 1:
            return "avatar_hat", None
        if tid4 == 2:
            return "avatar_dress", None
        if tid4 == 3:
            return "avatar_attach", None
        return "avatar_dress", None
    # Weapons (tid3=6)
    if tid3 == 6:
        weapon_by_tid4 = {
            2: "sword",       # CH Sword
            3: "blade",       # CH Blade
            4: "spear",       # CH Spear
            5: "glaive",      # CH Glaive
            6: "bow",         # CH Bow
            7: "onehand",     # EU One-hand sword
            8: "twohand",     # EU Two-hand sword
            9: "axe",         # EU Dual axe
            10: "warlock",    # EU Warlock rod
            11: "staff",      # EU Two-hand staff
            12: "crossbow",   # EU Crossbow
            13: "dagger",     # EU Dagger
            14: "harp",       # EU Harp
            15: "cleric",     # EU Cleric rod
        }
        wkind = weapon_by_tid4.get(tid4)
        if wkind is None:
            if "STAFF" in upper:
                wkind = "staff"
            elif "HARP" in upper:
                wkind = "harp"
            elif "SPEAR" in upper or "TBLADE" in upper:
                wkind = "spear"
            elif "BOW" in upper:
                wkind = "bow"
            elif "CROSSBOW" in upper:
                wkind = "crossbow"
            elif "DAGGER" in upper:
                wkind = "dagger"
            elif "AXE" in upper:
                wkind = "axe"
            elif "TSWORD" in upper:
                wkind = "twohand"
            elif "SWORD" in upper:
                wkind = "sword"
            elif "BLADE" in upper:
                wkind = "blade"
            else:
                wkind = "blade"
        return "weapon", wkind
    return None, None


def _character_kind(tid2: int, tid3: int, code: str) -> str:
    upper = code.upper()
    if tid2 == 1:
        return "player"
    if tid2 == 2:
        if tid3 == 1 or upper.startswith("MOB_"):
            return "monster"
        if tid3 == 2 or upper.startswith("NPC_"):
            return "npc"
        if tid3 == 3 or upper.startswith("COS_"):
            return "pet"
    if upper.startswith("STORE_") or "GATE" in upper:
        return "teleport"
    return "npc"


def _character_race_gender(code: str, gender_col: str) -> tuple[str, str]:
    upper = code.upper()
    race = "european" if ("_EU_" in upper or "EUROPE" in upper) else "chinese"
    if "_WOMAN" in upper or "_W_" in upper or gender_col == "0":
        gender = "female"
    else:
        gender = "male"
    return race, gender


def _skill_element(code: str, efp: str | None) -> str:
    s = f"{code} {efp or ''}".lower()
    if any(k in s for k in ("fire", "flame", "meteor", "burn", "blaze")):
        return "fire"
    if any(k in s for k in ("cold", "ice", "frost", "snow", "blizzard")):
        return "cold"
    if any(k in s for k in ("light", "thunder", "lightning", "pierc", "walk", "wind")):
        return "lightning"
    if any(k in s for k in ("holy", "heal", "bless", "cleric", "recovery", "reverse", "innocent", "miracle", "angel", "soul", "body")):
        return "holy"
    if any(k in s for k in ("warlock", "dark", "curse", "vampir", "blood", "daze", "poison")):
        return "dark"
    if any(k in s for k in ("bard", "harp", "tambour", "mana", "noise", "march", "rhythm")):
        return "bard"
    return "generic"


class MediaCatalog:
    """Lazy parser for Media.pk2 Silkroad character, item, skill, effect and UI catalogs."""

    def __init__(self, read_media: Callable[[PurePosixPath, int], bytes]):
        self._read = read_media
        self._chars_by_id: dict[int, dict] | None = None
        self._chars_by_code: dict[str, dict] | None = None
        self._items_by_id: dict[int, dict] | None = None
        self._items_by_code: dict[str, dict] | None = None
        self._rare_effects: dict[str, dict] | None = None
        self._skills_by_id: dict[int, dict] | None = None
        self._skilleffects: dict[str, dict] | None = None

    def _try_read(self, path: PurePosixPath, limit: int) -> bytes | None:
        try:
            return self._read(path, limit)
        except (OSError, ValueError, KeyError, LookupError):
            return None

    def _read_list(self, index_file: str) -> list[str]:
        raw = self._try_read(TEXTDATA_ROOT / index_file, 256 * 1024)
        if not raw:
            return []
        return [line.strip() for line in _decode_text(raw).splitlines() if line.strip() and not line.startswith("//")]

    def _load_characters(self) -> None:
        if self._chars_by_id is not None:
            return
        by_id: dict[int, dict] = {}
        by_code: dict[str, dict] = {}
        pending_parents: list[tuple[int, str]] = []
        for filename in self._read_list("characterdata.txt"):
            raw = self._try_read(TEXTDATA_ROOT / filename.lower(), MAX_TEXTDATA_BYTES)
            if not raw:
                continue
            for line in _decode_text(raw).splitlines():
                if not line.strip() or line.startswith("//"):
                    continue
                cols = line.split("\t")
                if len(cols) < 58 or cols[0].strip() != "1":
                    continue
                try:
                    model_id = int(cols[1])
                    tid2 = int(cols[10])
                    tid3 = int(cols[11])
                except ValueError:
                    continue
                code = cols[2].strip()
                parent_code = cols[4].strip()
                bsr = _normalize_res_bsr(cols[52])
                kind = _character_kind(tid2, tid3, code)
                race, gender = _character_race_gender(code, cols[58].strip() if len(cols) > 58 else "")
                variant = 1 if "_CLON" in code.upper() else 0
                entry: dict = {
                    "model": model_id,
                    "code": code,
                    "kind": kind,
                    "bsr": bsr,
                    "variant": variant,
                }
                if kind == "player":
                    entry["race"] = race
                    entry["gender"] = gender
                by_id[model_id] = entry
                by_code[code] = entry
                if bsr is None and parent_code and parent_code.lower() != "xxx":
                    pending_parents.append((model_id, parent_code))
        for model_id, parent_code in pending_parents:
            parent = by_code.get(parent_code)
            if parent and parent.get("bsr"):
                by_id[model_id]["bsr"] = parent["bsr"]
        self._chars_by_id = by_id
        self._chars_by_code = by_code

    def _load_rare_effects(self) -> dict[str, dict]:
        if self._rare_effects is not None:
            return self._rare_effects
        rare: dict[str, dict] = {}
        raw = self._try_read(TEXTDATA_ROOT / "itemrare.txt", 4 * 1024 * 1024)
        if raw:
            for line in _decode_text(raw).splitlines():
                if not line.strip() or line.startswith("//"):
                    continue
                cols = line.split("\t")
                if len(cols) < 4:
                    continue
                code = cols[0].strip()
                efp_raw = cols[1].strip()
                bone = cols[3].strip() if len(cols) > 3 else "ai_end"
                if code and efp_raw and efp_raw.lower() != "none":
                    try:
                        rare[code] = {
                            "efp": client_path(efp_raw).as_posix(),
                            "bone": bone if bone.lower() != "none" else "ai_end",
                        }
                    except ValueError:
                        pass
        self._rare_effects = rare
        return rare

    def _load_items(self) -> None:
        if self._items_by_id is not None:
            return
        rare_map = self._load_rare_effects()
        by_id: dict[int, dict] = {}
        by_code: dict[str, dict] = {}
        for filename in self._read_list("itemdata.txt"):
            raw = self._try_read(TEXTDATA_ROOT / filename.lower(), MAX_TEXTDATA_BYTES)
            if not raw:
                continue
            for line in _decode_text(raw).splitlines():
                if not line.strip() or line.startswith("//"):
                    continue
                cols = line.split("\t")
                if len(cols) < 56 or cols[0].strip() != "1":
                    continue
                try:
                    model_id = int(cols[1])
                    tid2 = int(cols[10])
                    tid3 = int(cols[11])
                    tid4 = int(cols[12])
                except ValueError:
                    continue
                code = cols[2].strip()
                bsr = _normalize_res_bsr(cols[52])
                drop_bsr = _normalize_res_bsr(cols[53])
                icon = _normalize_icon(cols[54], "icon")
                bsr_alt = _normalize_res_bsr(cols[55]) if len(cols) > 55 else None
                slot_kind, weapon_kind = _slot_kind_from_tids(tid2, tid3, tid4, code)
                if bsr is None and drop_bsr is None and slot_kind is None and icon is None:
                    continue
                entry: dict = {
                    "model": model_id,
                    "code": code,
                    "bsr": bsr,
                    "drop_bsr": drop_bsr,
                    "icon": icon,
                    "slot_kind": slot_kind,
                    "weapon_kind": weapon_kind,
                    "rare": "_RARE" in code.upper(),
                }
                if bsr_alt and bsr_alt != bsr:
                    entry["bsr_alt"] = bsr_alt
                if code in rare_map:
                    entry["rare_efp"] = rare_map[code]["efp"]
                    entry["rare_bone"] = rare_map[code]["bone"]
                by_id[model_id] = entry
                by_code[code] = entry
        self._items_by_id = by_id
        self._items_by_code = by_code

    def _load_skilleffects(self) -> dict[str, dict]:
        if self._skilleffects is not None:
            return self._skilleffects
        effects: dict[str, dict] = {}
        raw = self._try_read(TEXTDATA_ROOT / "skilleffect.txt", MAX_TEXTDATA_BYTES)
        if not raw:
            self._skilleffects = effects
            return effects
        section = ""
        last_group = ""
        for line in _decode_text(raw).splitlines():
            stripped = line.strip()
            if not stripped or stripped.startswith("//"):
                continue
            if stripped.startswith("#section"):
                parts = stripped.split()
                section = parts[1].lower() if len(parts) > 1 else ""
                continue
            cols = line.split("\t")
            if section == "skillaniset2" and len(cols) >= 15:
                group = cols[2].strip()
                if not group or group == "-":
                    continue
                rec = effects.setdefault(group, {})
                anim = cols[9].strip()
                if anim and anim.lower() != "none" and "anim" not in rec:
                    rec["anim"] = anim
                hit_efp = cols[14].strip()
                if hit_efp and hit_efp.lower() != "none" and "efp_hit" not in rec:
                    try:
                        rec["efp_hit"] = client_path(hit_efp).as_posix()
                    except ValueError:
                        pass
            elif section == "skilleffectset" and len(cols) >= 19:
                group = cols[1].strip()
                if group and group != "-":
                    last_group = group
                else:
                    group = last_group
                if not group:
                    continue
                phase = cols[2].strip().upper()
                folder = cols[17].strip().strip("\\/")
                fname = cols[18].strip().strip("\\/")
                if not fname or fname.lower() == "none" or not fname.lower().endswith(".efp"):
                    continue
                raw_efp = f"{folder}/{fname}" if folder and folder.lower() != "none" else fname
                try:
                    efp_path = client_path(raw_efp).as_posix()
                except ValueError:
                    continue
                rec = effects.setdefault(group, {})
                if phase in ("ACT_OL", "ACT_L", "KEEP", "LOOP") or "AT_LOOP" in line:
                    rec.setdefault("efp_keep", efp_path)
                elif phase in ("SHOT", "ACT", "CAST", "READY"):
                    rec.setdefault("efp_cast", efp_path)
                else:
                    rec.setdefault("efp_hit", efp_path)
        self._skilleffects = effects
        return effects

    def _load_skills(self) -> None:
        if self._skills_by_id is not None:
            return
        se_map = self._load_skilleffects()
        by_id: dict[int, dict] = {}
        # Prefer plain skilldata_*.txt files (encrypted *enc.txt are skipped unless plain is absent)
        candidates = [
            f"skilldata_{n}.txt"
            for n in (5000, 10000, 15000, 20000, 25000, 30000, 35000, 40000, 45000)
        ] + ["skilldata_virtual.txt"]
        for filename in candidates:
            raw = self._try_read(TEXTDATA_ROOT / filename, MAX_TEXTDATA_BYTES)
            if not raw:
                continue
            for line in _decode_text(raw).splitlines():
                if not line.strip() or line.startswith("//"):
                    continue
                cols = line.split("\t")
                if len(cols) < 62 or cols[0].strip() != "1":
                    continue
                try:
                    skill_id = int(cols[1])
                except ValueError:
                    continue
                code = cols[3].strip()
                group = cols[5].strip()
                icon = _normalize_icon(cols[61], "icon")
                eff = se_map.get(group) or se_map.get(code) or {}
                efp_primary = eff.get("efp_keep") or eff.get("efp_cast") or eff.get("efp_hit")
                entry: dict = {
                    "id": skill_id,
                    "code": code,
                    "group": group,
                    "icon": icon,
                    "element": _skill_element(group or code, efp_primary),
                }
                for key in ("efp_cast", "efp_hit", "efp_keep", "anim"):
                    if key in eff:
                        entry[key] = eff[key]
                by_id[skill_id] = entry
        self._skills_by_id = by_id

    def character(self, model_id: int) -> dict | None:
        self._load_characters()
        return self._chars_by_id.get(model_id) if self._chars_by_id else None

    def item(self, model_id: int) -> dict | None:
        self._load_items()
        return self._items_by_id.get(model_id) if self._items_by_id else None

    def item_by_code(self, code: str) -> dict | None:
        self._load_items()
        return self._items_by_code.get(code) if self._items_by_code else None

    def skill(self, skill_id: int) -> dict | None:
        self._load_skills()
        return self._skills_by_id.get(skill_id) if self._skills_by_id else None

    def defaults(self) -> dict:
        """Return default native Degree-1 character & starter gear BSRs and HUD artwork paths."""
        self._load_characters()
        self._load_items()
        ch_m = (self._chars_by_code or {}).get("CHAR_CH_MAN_FIGHTER") or next(
            (v for k, v in (self._chars_by_code or {}).items() if k.startswith("CHAR_CH_MAN_") and v.get("bsr")),
            None,
        )
        ch_f = (self._chars_by_code or {}).get("CHAR_CH_WOMAN_FIGHTER") or next(
            (v for k, v in (self._chars_by_code or {}).items() if k.startswith("CHAR_CH_WOMAN_") and v.get("bsr")),
            None,
        )
        eu_m = (self._chars_by_code or {}).get("CHAR_EU_MAN_NOBLE") or next(
            (v for k, v in (self._chars_by_code or {}).items() if k.startswith("CHAR_EU_MAN_") and v.get("bsr")),
            None,
        )
        eu_f = (self._chars_by_code or {}).get("CHAR_EU_WOMAN_NOBLE") or next(
            (v for k, v in (self._chars_by_code or {}).items() if k.startswith("CHAR_EU_WOMAN_") and v.get("bsr")),
            None,
        )

        def starter_armor(prefix: str) -> dict[str, str]:
            out = {}
            for slot, suffix in (("chest", "BA"), ("legs", "LA"), ("hands", "AA"), ("feet", "FA"), ("shoulders", "SA")):
                it = (self._items_by_code or {}).get(f"{prefix}_{suffix}_A")
                if it and it.get("bsr"):
                    out[slot] = it["bsr"]
            return out

        def starter_weapon(code: str) -> str | None:
            it = (self._items_by_code or {}).get(code)
            return it["bsr"] if it and it.get("bsr") else None

        return {
            "format": "sroster-world3d-defaults",
            "version": 2,
            "bodies": {
                "chinese_male": ch_m["bsr"] if ch_m else "res/char/china/chinaman_fighter.bsr",
                "chinese_female": ch_f["bsr"] if ch_f else "res/char/china/chinawoman_fighter.bsr",
                "european_male": eu_m["bsr"] if eu_m else "res/char/europe/europeman_noble.bsr",
                "european_female": eu_f["bsr"] if eu_f else "res/char/europe/europewoman_noble.bsr",
            },
            "starter_armor": {
                "chinese_male": starter_armor("ITEM_CH_M_CLOTHES_01"),
                "chinese_female": starter_armor("ITEM_CH_W_CLOTHES_01"),
                "european_male": starter_armor("ITEM_EU_M_CLOTHES_01"),
                "european_female": starter_armor("ITEM_EU_W_CLOTHES_01"),
            },
            "starter_weapons": {
                "blade": starter_weapon("ITEM_CH_BLADE_01_A"),
                "sword": starter_weapon("ITEM_CH_SWORD_01_A"),
                "spear": starter_weapon("ITEM_CH_SPEAR_01_A"),
                "glaive": starter_weapon("ITEM_CH_TBLADE_01_A"),
                "bow": starter_weapon("ITEM_CH_BOW_01_A"),
                "staff": starter_weapon("ITEM_EU_TSTAFF_01_A") or starter_weapon("ITEM_EU_STAFF_01_A"),
                "harp": starter_weapon("ITEM_EU_HARP_01_A"),
                "cleric": starter_weapon("ITEM_EU_STAFF_01_A"),
                "warlock": starter_weapon("ITEM_EU_DARKSTAFF_01_A"),
                "onehand": starter_weapon("ITEM_EU_SWORD_01_A"),
                "twohand": starter_weapon("ITEM_EU_TSWORD_01_A"),
                "axe": starter_weapon("ITEM_EU_AXE_01_A"),
                "dagger": starter_weapon("ITEM_EU_DAGGER_01_A"),
                "crossbow": starter_weapon("ITEM_EU_CROSSBOW_01_A"),
                "shield_ch": starter_weapon("ITEM_CH_SHIELD_01_A"),
                "shield_eu": starter_weapon("ITEM_EU_SHIELD_01_A"),
            },
            "drop_meshes": {
                "chinese": "res/item/etc/drop_ch_equip.bsr",
                "chinese_rare": "res/item/etc/drop_ch_equip_rare.bsr",
                "european": "res/item/etc/drop_eu_equip.bsr",
                "european_rare": "res/item/etc/drop_eu_equip_rare.bsr",
            },
            "ui": {
                "hud": {
                    "window": "interface/playerminiinfo/pmi_window.ddj",
                    "face": "interface/playerminiinfo/pmi_face.ddj",
                    "hp": "interface/playerminiinfo/pmi_hp.ddj",
                    "mp": "interface/playerminiinfo/pmi_mp.ddj",
                    "berserk_orb": "interface/playerminiinfo/pmi_jahwan.ddj",
                    "berserk_burn": "interface/playerminiinfo/pmi_jahwan_burn.ddj",
                    "pet_face": "interface/playerminiinfo/pmi_pet_face.ddj",
                    "pet_hp": "interface/playerminiinfo/pmi_pet_hp.ddj",
                    "pet_hgp": "interface/playerminiinfo/pmi_pet_hgp.ddj",
                },
                "party": {
                    "box": "interface/party/pt_box.ddj",
                    "box2": "interface/party/pt_box_02.ddj",
                    "face": "interface/party/pt_face.ddj",
                    "hp": "interface/party/pt_hp.ddj",
                    "mp": "interface/party/pt_mp.ddj",
                    "icon_frame": "interface/party/pt_icon_frame.ddj",
                },
                "target": {
                    "type1": "interface/targetwindow/tw_type1.ddj",
                    "type2": "interface/targetwindow/tw_type2.ddj",
                    "type3": "interface/targetwindow/tw_type3.ddj",
                    "type4": "interface/targetwindow/tw_type4.ddj",
                    "hp": "interface/targetwindow/tw_hp.ddj",
                    "mp": "interface/targetwindow/tw_mp.ddj",
                },
                "underbar": {
                    "mainbar2": "interface/underbar/ub_new_mainbar2.ddj",
                    "mainbar3": "interface/underbar/ub_new_mainbar3.ddj",
                    "exp_bar": "interface/underbar/ub_new_exp_bar.ddj",
                    "sp_bar": "interface/underbar/ub_new_sp_bar.ddj",
                    "deco_left": "interface/underbar/ub_new_deco_left.ddj",
                    "deco_right": "interface/underbar/ub_new_deco_right.ddj",
                    "inventory": "interface/underbar/ub_new_inventory.ddj",
                    "character": "interface/underbar/ub_new_character.ddj",
                    "pet": "interface/underbar/ub_new_pet.ddj",
                    "skill": "interface/underbar/ub_new_skill.ddj",
                    "menu": "interface/underbar/ub_new_menu.ddj",
                },
                "minimap": {
                    "window": "interface/minimap/mm_window.ddj",
                    "dungeonfloor": "interface/minimap/mm_dungeonfloor.ddj",
                    "sign_character": "interface/minimap/mm_sign_character.ddj",
                    "sign_party": "interface/minimap/mm_sign_party.ddj",
                    "sign_monster": "interface/minimap/mm_sign_monster.ddj",
                    "sign_npc": "interface/minimap/mm_sign_npc.ddj",
                    "sign_unique": "interface/minimap/mm_sign_unique.ddj",
                    "zoomin": "interface/minimap/mm_zoomin.ddj",
                    "zoomout": "interface/minimap/mm_zoomout.ddj",
                    "map_button": "interface/minimap/mm_map_button.ddj",
                },
                "inventory": {
                    "left_up": "interface/inventory/int_window_left_up.ddj",
                    "mid_up": "interface/inventory/int_window_mid_up.ddj",
                    "right_up": "interface/inventory/int_window_right_up.ddj",
                    "left_side": "interface/inventory/int_window_left_side.ddj",
                    "right_side": "interface/inventory/int_window_right_side.ddj",
                    "left_down": "interface/inventory/int_window_left_down.ddj",
                    "mid_down": "interface/inventory/int_window_mid_down.ddj",
                    "right_down": "interface/inventory/int_window_right_down.ddj",
                    "downbox": "interface/inventory/int_window_downbox.ddj",
                    "gold_icon": "interface/messagebox/msgbox_gold_icon.ddj",
                    "close": "interface/ifcommon/com_d_windowclose.ddj",
                    "button": "interface/ifcommon/com_button.ddj",
                },
                "equipment": {
                    "left_up": "interface/equipment/equip_window_left_up.ddj",
                    "mid_up": "interface/equipment/equip_window_mid_up.ddj",
                    "right_up": "interface/equipment/equip_window_right_up.ddj",
                    "left_side": "interface/equipment/equip_window_left_side.ddj",
                    "right_side": "interface/equipment/equip_window_right_side.ddj",
                    "left_down": "interface/equipment/equip_window_left_down.ddj",
                    "mid_down": "interface/equipment/equip_window_mid_down.ddj",
                    "right_down": "interface/equipment/equip_window_right_down.ddj",
                    "slot_head": "interface/equipment/equip_slot_helm.ddj",
                    "slot_chest": "interface/equipment/equip_slot_mail.ddj",
                    "slot_shoulders": "interface/equipment/equip_slot_shoulderguard.ddj",
                    "slot_hands": "interface/equipment/equip_slot_gauntlet.ddj",
                    "slot_legs": "interface/equipment/equip_slot_pants.ddj",
                    "slot_feet": "interface/equipment/equip_slot_boots.ddj",
                    "slot_weapon": "interface/equipment/equip_slot_weapon.ddj",
                    "slot_shield": "interface/equipment/equip_slot_shield.ddj",
                    "slot_earring": "interface/equipment/equip_slot_earring.ddj",
                    "slot_necklace": "interface/equipment/equip_slot_necklace.ddj",
                    "slot_l_ring": "interface/equipment/equip_slot_l_ring.ddj",
                    "slot_r_ring": "interface/equipment/equip_slot_r_ring.ddj",
                    "slot_pet": "interface/equipment/equip_slot_pet.ddj",
                    "rotate_left": "interface/equipment/equip_rotate_left_button.ddj",
                    "rotate_right": "interface/equipment/equip_rotate_right_button.ddj",
                    "rotate_reset": "interface/equipment/equip_rotate_reset_button.ddj",
                    "tab_equip": "interface/equipment/equip_slot_equipment_button.ddj",
                    "tab_avatar": "interface/equipment/equip_slot_avata_button.ddj",
                    "tab_job": "interface/equipment/equip_slot_job_button.ddj",
                },
                "pet": {
                    "box_3d": "interface/pet/pet_3d_box.ddj",
                    "hp": "interface/pet/pt_hp.ddj",
                    "mp": "interface/pet/pt_mp.ddj",
                    "hgp": "interface/pet/pt_hgp.ddj",
                },
                "loading": {
                    "default": "interface/loading/loading_default.ddj",
                    "donwhang_cave": "interface/loading/loading_dungeons_donwhang.ddj",
                    "jangan": "interface/loading/loading_zangan.ddj",
                    "donwhang": "interface/loading/loading_dunwhang.ddj",
                    "hotan": "interface/loading/loading_hotan.ddj",
                    "constantinople": "interface/loading/loading_constantinople.ddj",
                    "samarkand": "interface/loading/loading_samarkand.ddj",
                    "alexandria": "interface/loading/loading_alex.ddj",
                    "china": "interface/loading/loading_china_1.ddj",
                    "europe": "interface/loading/loading_europe_1.ddj",
                    "gauge": "interface/loading/gauge_loading.ddj",
                },
                "hitcount": {
                    "digits": [f"interface/hitcount/hitcount_{d}.ddj" for d in range(10)],
                    "enemy": [f"interface/hitcount/hitcount_enemy_{d}.ddj" for d in range(10)],
                    "player": [f"interface/hitcount/hitcount_player_{d}.ddj" for d in range(10)],
                    "critical": "interface/hitcount/critical.ddj",
                    "blocking": "interface/hitcount/blocking.ddj",
                    "miss": "interface/hitcount/miss_enemy.ddj",
                },
                "portraits": {
                    "chinese_male": "interface/character/char_ch_man3.ddj",
                    "chinese_female": "interface/character/char_ch_woman3.ddj",
                    "european_male": "interface/character/char_eu_man1.ddj",
                    "european_female": "interface/character/char_eu_woman1.ddj",
                },
                "ranks": {
                    "normal": "interface/targetwindow/tw_icon_normal.ddj",
                    "champion": "interface/targetwindow/tw_icon_champion.ddj",
                    "giant": "interface/targetwindow/tw_icon_giant.ddj",
                    "elite": "interface/targetwindow/tw_icon_elite.ddj",
                    "titan": "interface/targetwindow/tw_icon_titan.ddj",
                    "unique": "interface/targetwindow/tw_icon_unique.ddj",
                },
                "gems": {
                    "player": "interface/targetwindow/tw_gem_player.ddj",
                    "npc": "interface/targetwindow/tw_gem_npc.ddj",
                    "animal": "interface/targetwindow/tw_gem_animal.ddj",
                    "monster": "interface/targetwindow/tw_gem_normal.ddj",
                    "strong1": "interface/targetwindow/tw_gem_strong1.ddj",
                    "strong2": "interface/targetwindow/tw_gem_strong2.ddj",
                    "weak1": "interface/targetwindow/tw_gem_weak1.ddj",
                    "weak2": "interface/targetwindow/tw_gem_weak2.ddj",
                },
                "sky": {
                    "cloud": "skybox/cloud1.ddj",
                    "glow": "skybox/glow.ddj",
                    "moon": "sun/moon01.ddj",
                    "lens": ["sun/lens1.ddj", "sun/lens2.ddj", "sun/lens3.ddj"],
                    "water": "water/water101.ddj",
                },
            },
        }


def resolve_catalog_key(catalog: MediaCatalog, key: str) -> dict | None:
    """Resolve an AssetKind::Catalog key such as 'defaults', 'char-1909', 'item-4085', or 'skill-11302'."""
    if key == "defaults":
        return catalog.defaults()
    if key.startswith("char-") and key[5:].isdecimal():
        return catalog.character(int(key[5:]))
    if key.startswith("item-") and key[5:].isdecimal():
        return catalog.item(int(key[5:]))
    if key.startswith("skill-") and key[6:].isdecimal():
        return catalog.skill(int(key[6:]))
    return None
