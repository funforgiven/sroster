from uuid import UUID

from django.db import transaction
from django.db.models import Q
from django.http import HttpResponse
from django.shortcuts import get_object_or_404, redirect, render
from django.views.decorators.cache import never_cache
from django.views.decorators.http import require_GET, require_POST

from .identity import current_player
from .models import Character, FriendGrant, GameAccount, Player


def accessible_characters(player, gameplay=False):
    grants = FriendGrant.objects.filter(grantee=player)
    if gameplay:
        grants = grants.filter(access=FriendGrant.Access.PLAY)
    return Character.objects.filter(
        Q(owner=player) | Q(pk__in=grants.values("character_id")) | Q(account_id__in=grants.values("account_id"))
    )


def owned_grants(owner):
    return FriendGrant.objects.filter(Q(character__owner=owner) | Q(account__owner=owner))


@never_cache
@require_GET
def settings_page(request):
    player = current_player(request)
    if player is None:
        return redirect("login")
    return render(request, "sroster/friends.html", {
        "player": player, "active": "sharing", "accounts": player.game_accounts.prefetch_related("characters"),
        "characters": player.characters.order_by("server", "name"),
        "grants": owned_grants(player).select_related("account", "character", "grantee").prefetch_related("account__characters"),
    })


@never_cache
@require_POST
def grant(request):
    owner = current_player(request)
    if owner is None:
        return HttpResponse(status=401)
    scope = request.POST.get("scope")
    access = request.POST.get("access")
    if scope not in {"account", "character"} or access not in FriendGrant.Access.values:
        return HttpResponse("Choose a valid scope and access level.", status=400)
    try:
        friend_code = UUID(request.POST.get("friend_code", "").strip())
        ids = {int(value) for value in request.POST.getlist("targets")}
        if not ids or len(ids) > 100 or any(pk <= 0 or pk > 2**63 - 1 for pk in ids):
            raise ValueError
    except ValueError:
        return HttpResponse("Enter a valid friend code and select the characters or accounts to share.", status=400)
    with transaction.atomic():
        friend = get_object_or_404(Player, friend_code=friend_code)
        if friend == owner:
            return HttpResponse("Choose another player to share with.", status=400)
        model = Character if scope == "character" else GameAccount
        targets = list(model.objects.select_for_update().filter(owner=owner, pk__in=ids))
        if len(targets) != len(ids):
            return HttpResponse(status=404)
        for target in targets:
            FriendGrant.objects.update_or_create(grantee=friend, **{scope: target}, defaults={"access": access})
    return redirect("friends")


@require_POST
def revoke(request, pk):
    owner = current_player(request)
    if owner is None:
        return HttpResponse(status=401)
    with transaction.atomic():
        grant = get_object_or_404(owned_grants(owner).select_for_update(), pk=pk)
        grant.delete()
    return redirect("friends")
