"""Validate plugin measurements and compute the legacy monitor's rolling XP rate."""

import math

STALE_SECONDS = 90
ROSTER_SECONDS = 24 * 60 * 60
XP_WINDOW_SECONDS = 330
NUMBERS = set("level hp mp hp_max mp_max xp max_xp sp scrolls durability x y gold bank_gold free_slots party_size radius".split())
TEXT = {"profile", "weapon", "shield", "zone", "camp", "role"}


def valid_number(value):
    return type(value) in (int, float) and abs(value) <= 10**16 and math.isfinite(value)


def valid_label(value):
    return isinstance(value, str) and len(value) <= 120


def clean_report(data, now):
    if not isinstance(data, dict) or type(data.get("version")) is not int or data["version"] != 1:
        raise ValueError("Unsupported report version.")
    timestamp = data.get("at")
    if type(timestamp) is not int or abs(now - timestamp) > 75:
        raise ValueError("Report clock outside the accepted window.")
    for field in ("server", "name"):
        value = data.get(field)
        if not valid_label(value) or not value.strip() or "\x00" in value:
            raise ValueError("Character name and server are required.")
    if type(data.get("level")) is not int or not 1 <= data["level"] <= 255:
        raise ValueError("Invalid character level.")
    clean = {field: data[field] for field in NUMBERS if valid_number(data.get(field))}
    clean.update({field: data[field] for field in TEXT if valid_label(data.get(field))})
    if type(data.get("dead")) is bool:
        clean["dead"] = data["dead"]
    for field in ("buffs", "mobs"):
        if isinstance(data.get(field), list):
            clean[field] = [entry for entry in data[field][:80] if valid_label(entry)]
    for field in ("potions", "masteries"):
        if isinstance(data.get(field), dict):
            clean[field] = {
                k: v for k, v in list(data[field].items())[:32] if valid_label(k) and valid_number(v)
            }
    return clean


def record_experience(samples, timestamp, report):
    """Keep at most 40 [timestamp, level, XP, threshold, cumulative gain] observations."""
    if "xp" not in report:
        return samples
    trail = [row for row in samples if timestamp - row[0] <= XP_WINDOW_SECONDS][-39:]
    level, xp = report["level"], report["xp"]
    total = 0
    if trail:
        _, old_level, old_xp, old_max, old_total = trail[-1]
        if level == old_level:
            gain = xp - old_xp
        elif level == old_level + 1 and old_max:
            gain = old_max - old_xp + xp
        else:
            gain = -1
        if gain < 0:
            trail.clear()
        else:
            total = old_total + gain
    trail.append([timestamp, level, xp, report.get("max_xp"), total])
    elapsed = timestamp - trail[0][0]
    if elapsed >= 60:
        report["xp_rate"] = (total - trail[0][4]) * 60 / elapsed
    return trail
