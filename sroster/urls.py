from django.http import JsonResponse
from django.urls import path

from . import friends, identity, roster, sharing


def health(request):
    return JsonResponse({"status": "ok"})


urlpatterns = [
    path("", roster.home, name="home"),
    path("settings/sharing", friends.settings_page, name="friends"),
    path("grants", friends.grant, name="grant-friend"),
    path("grants/<int:pk>/revoke", friends.revoke, name="revoke-friend"),
    path("shared/", sharing.public_page, name="public-character"),
    path("shared/profile", sharing.public_profile, name="public-profile"),
    path("characters/<int:pk>/links", sharing.issue, name="issue-public"),
    path("links/<int:pk>/revoke", sharing.revoke, name="revoke-public"),
    path("healthz", health),
    path("auth/login", identity.login, name="login"),
    path("auth/callback", identity.callback, name="callback"),
    path("auth/logout", identity.logout, name="logout"),
    path("roster/table", roster.roster_table, name="roster-table"),
    path("characters/<int:pk>/readings", roster.character, {"readings_only": True}, name="character-readings"),
    path("characters/<int:pk>", roster.character, name="character"),
    path("settings/installations", roster.installations, name="installations"),
    path("api/party", roster.roster, name="roster"),
    path("installations", roster.create_installation, name="create-installation"),
    path("installations/<int:pk>/revoke", roster.revoke_installation, name="revoke-installation"),
    path("v1/report", roster.ingest, name="ingest"),
]
