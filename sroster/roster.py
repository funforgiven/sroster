import hashlib
import json
import secrets
from datetime import timedelta

from django.core.exceptions import RequestDataTooBig
from django.db import transaction
from django.http import HttpResponse, JsonResponse
from django.shortcuts import get_object_or_404, redirect, render
from django.utils.timezone import now as current_time
from django.views.decorators.cache import never_cache
from django.views.decorators.csrf import csrf_exempt
from django.views.decorators.http import require_GET, require_POST

from .identity import current_player
from .friends import accessible_characters
from .models import Character, GameAccount, Installation
from .telemetry import PUBLIC_SECTIONS, ROSTER_SECONDS, STALE_SECONDS, clean_report, record_experience


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def current_roster(player, now):
    members = accessible_characters(player).filter(
        received_at__gte=now - timedelta(seconds=ROSTER_SECONDS)
    ).order_by("server", "name")
    return [
        {
            **member.latest,
            "id": member.pk,
            "name": member.name,
            "server": member.server,
            "received_at": int(member.received_at.timestamp()),
            "online": (now - member.received_at).total_seconds() <= STALE_SECONDS,
        }
        for member in members
    ]


def table_context(player):
    now = current_time()
    members = current_roster(player, now)
    for member in members:
        member.setdefault("hp", None)
        member.setdefault("hp_max", None)
        member["age"] = max(0, int(now.timestamp()) - member["received_at"])
    online_count = sum(member["online"] for member in members)
    rates = [member["xp_rate"] for member in members if member["online"] and "xp_rate" in member]
    return {
        "members": members, "online": online_count,
        "mean_rate": sum(rates) / online_count if rates and len(rates) == online_count else None,
    }


@never_cache
@require_GET
def home(request):
    player = current_player(request)
    context = table_context(player) if player else {}
    return render(request, "sroster/home.html", {"player": player, "active": "roster", **context})


@never_cache
@require_GET
def roster_table(request):
    player = current_player(request)
    if player is None:
        return HttpResponse(status=401)
    return render(request, "sroster/roster_table.html", table_context(player))


def display_measurement(value):
    if isinstance(value, dict):
        return ", ".join(f"{label} {amount}" for label, amount in value.items()) or "—"
    if isinstance(value, list):
        return ", ".join(value) or "—"
    if isinstance(value, bool):
        return "Yes" if value else "No"
    if isinstance(value, (int, float)):
        return f"{value:,.1f}".removesuffix(".0")
    return value


@never_cache
@require_GET
def character(request, pk, readings_only=False):
    player = current_player(request)
    if player is None:
        return HttpResponse(status=401)
    member = get_object_or_404(accessible_characters(player), pk=pk)
    sections = {
        "Character": {"level": "Level", "hp": "HP", "hp_max": "Max HP", "mp": "MP", "mp_max": "Max MP",
                      "dead": "Dead", "xp": "XP", "max_xp": "Next level", "xp_rate": "XP/min", "sp": "SP"},
        "Equipment and skills": {"weapon": "Weapon", "shield": "Shield", "durability": "Lowest durability",
                                 "masteries": "Masteries", "buffs": "Active buffs"},
        "Training": {"profile": "Profile", "zone": "Zone", "x": "X", "y": "Y", "camp": "Camp",
                     "radius": "Radius", "party_size": "Party size", "mobs": "Nearby monsters"},
        "Supplies": {"gold": "Gold", "bank_gold": "Storage gold", "free_slots": "Free slots",
                     "potions": "Potions", "scrolls": "Scrolls"},
    }
    groups = [(heading, [(label, display_measurement(member.latest.get(field))) for field, label in fields.items()])
              for heading, fields in sections.items()]
    online = (current_time() - member.received_at).total_seconds() <= STALE_SECONDS
    template = "sroster/character_readings.html" if readings_only else "sroster/character.html"
    return render(request, template, {
        "inventory_reported": "inventory" in member.latest, "is_owner": member.owner_id == player.pk, "public_sections": PUBLIC_SECTIONS,
        "player": player, "active": "roster", "member": member, "online": online, "groups": groups,
    })


@never_cache
@require_GET
def installations(request):
    player = current_player(request)
    if player is None:
        return redirect("login")
    return render(request, "sroster/installations.html", {"player": player, "active": "installations"})


@never_cache
@require_GET
def roster(request):
    player = current_player(request)
    if player is None:
        return HttpResponse(status=401)
    now = current_time()
    return JsonResponse({"now": int(now.timestamp()), "members": current_roster(player, now)})


@never_cache
@require_POST
def create_installation(request):
    player = current_player(request)
    if player is None:
        return HttpResponse(status=401)
    name = request.POST.get("name", "").strip()
    if not 1 <= len(name) <= 100:
        return HttpResponse("Enter an installation name (1 to 100 characters).", status=400)
    token = "sroster_" + secrets.token_urlsafe(32)
    installation = Installation.objects.create(owner=player, name=name, credential_digest=digest(token))
    return render(request, "sroster/credential.html", {"player": player, "active": "installations", "installation": installation, "token": token}, status=201)


@require_POST
def revoke_installation(request, pk):
    player = current_player(request)
    if player is None:
        return HttpResponse(status=401)
    with transaction.atomic():
        installation = get_object_or_404(Installation.objects.select_for_update(), owner=player, pk=pk)
        if installation.revoked_at is None:
            installation.revoked_at = current_time()
            installation.save(update_fields=["revoked_at"])
    return redirect("installations")


@csrf_exempt
@require_POST
def ingest(request):
    # This endpoint accepts only installation credentials; browser cookies
    # carry no authority to publish a report.
    scheme, _, token = request.headers.get("Authorization", "").partition(" ")
    if scheme.lower() != "bearer" or not token.startswith("sroster_") or len(token) > 128:
        return HttpResponse(status=401)
    if request.content_type != "application/json":
        return HttpResponse(status=415)
    try:
        if int(request.META.get("CONTENT_LENGTH") or 0) > 65536:
            return HttpResponse(status=413)
        body = request.body
        if len(body) > 65536:
            return HttpResponse(status=413)
        now = current_time()
        data = json.loads(body)
        report = clean_report(data, now.timestamp())
        account_number = data.get("game_account_id")
        if account_number is not None and (type(account_number) is not int or not 0 < account_number < 2**63):
            raise ValueError("Invalid game account")
    except RequestDataTooBig:
        return HttpResponse(status=413)
    except (ValueError, RecursionError):
        return HttpResponse(status=400)
    with transaction.atomic():
        installation = Installation.objects.select_for_update().filter(
            credential_digest=digest(token), revoked_at__isnull=True
        ).first()
        if installation is None:
            return HttpResponse(status=401)
        timestamp = data["at"]
        character, created = Character.objects.select_for_update().get_or_create(
            owner_id=installation.owner_id, server=data["server"], name=data["name"],
            defaults={"installation": installation, "reported_at": timestamp, "received_at": now},
        )
        if not created and timestamp <= character.reported_at:
            return HttpResponse(status=204 if timestamp == character.reported_at else 409)
        if account_number is None:
            character.account = None
        else:
            character.account, _ = GameAccount.objects.get_or_create(
                owner_id=installation.owner_id, server=character.server, number=account_number
            )
        samples = character.xp_samples
        if (now - character.received_at).total_seconds() > STALE_SECONDS:
            samples = []
        character.xp_samples = record_experience(samples, timestamp, report)
        character.installation = installation
        character.reported_at = timestamp
        character.received_at = now
        character.latest = report
        character.save()
    return HttpResponse(status=204)
