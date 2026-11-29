import secrets

from django.conf import settings
from django.db import transaction
from django.http import HttpResponse
from django.shortcuts import get_object_or_404, redirect, render
from django.urls import reverse
from django.utils.timezone import now
from django.views.decorators.cache import never_cache
from django.views.decorators.http import require_GET, require_POST

from .identity import current_player
from .models import Character, PublicLink
from .roster import digest, display_measurement
from .telemetry import PUBLIC_SECTIONS, STALE_SECONDS

@never_cache
@require_POST
def issue(request, pk):
    owner = current_player(request)
    if owner is None:
        return HttpResponse(status=401)
    character = get_object_or_404(Character, pk=pk, owner=owner)
    label = request.POST.get("label", "").strip()
    sections = sorted(set(request.POST.getlist("sections")))
    if not 1 <= len(label) <= 80 or any(section not in PUBLIC_SECTIONS for section in sections):
        return HttpResponse("Enter a link name and valid sections.", status=400)
    token = secrets.token_urlsafe(32)
    link = PublicLink.objects.create(character=character, digest=digest(token), label=label, sections=sections)
    # The fragment stays in the viewer's browser. Its script sends the token in
    # a header to a fixed same-origin endpoint, keeping tokens out of access logs.
    url = settings.PUBLIC_ORIGIN + reverse("public-character") + "#" + token
    return render(request, "sroster/link_created.html", {"player": owner, "link": link, "share_url": url}, status=201)


@never_cache
@require_POST
def revoke(request, pk):
    owner = current_player(request)
    if owner is None:
        return HttpResponse(status=401)
    with transaction.atomic():
        link = get_object_or_404(PublicLink.objects.select_for_update(), pk=pk, character__owner=owner)
        if link.revoked_at is None:
            link.revoked_at = now()
            link.save(update_fields=["revoked_at"])
    return redirect("character", pk=link.character_id)


@never_cache
@require_GET
def public_page(request):
    response = render(request, "sroster/public.html")
    response["X-Robots-Tag"] = "noindex, nofollow"
    return response


def public_inventory(latest):
    # Project again at the public boundary, even for earlier persisted reports.
    return [
        {field: item[field] for field in ("slot", "name", "quantity", "plus", "durability") if field in item}
        for item in latest.get("inventory", []) if isinstance(item, dict)
    ]


@never_cache
@require_GET
def public_profile(request):
    scheme, _, token = request.headers.get("Authorization", "").partition(" ")
    if scheme != "Bearer" or len(token) != 43 or not token.isascii():
        return HttpResponse(status=404)
    link = get_object_or_404(PublicLink.objects.select_related("character"), digest=digest(token), revoked_at__isnull=True)
    character = link.character
    latest = character.latest
    groups = []
    for section, fields in PUBLIC_SECTIONS.items():
        if section in link.sections and section != "inventory":
            rows = [(label, display_measurement(latest.get(field))) for field, label in fields.items()]
            if section == "activity":
                fresh = (now() - character.received_at).total_seconds() <= STALE_SECONDS
                rows.append(("Report status", "Online" if fresh else "Stale"))
            groups.append((section.title(), rows))
    inventory_shared = "inventory" in link.sections
    context = {
        "name": character.name, "server": character.server, "level": latest.get("level"),
        "role": latest.get("role"), "groups": groups, "inventory_shared": inventory_shared,
        "inventory_reported": inventory_shared and "inventory" in latest,
        "inventory": public_inventory(latest) if inventory_shared else [],
    }
    return render(request, "sroster/public_profile.html", context)
