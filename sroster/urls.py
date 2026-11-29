from django.http import JsonResponse
from django.urls import path

from . import identity, roster


def health(request):
    return JsonResponse({"status": "ok"})


urlpatterns = [
    path("", roster.home, name="home"),
    path("healthz", health),
    path("auth/login", identity.login, name="login"),
    path("auth/callback", identity.callback, name="callback"),
    path("auth/logout", identity.logout, name="logout"),
    path("roster/table", roster.roster_table, name="roster-table"),
    path("characters/<int:pk>", roster.character, name="character"),
    path("settings/installations", roster.installations, name="installations"),
    path("api/party", roster.roster, name="roster"),
    path("installations", roster.create_installation, name="create-installation"),
    path("installations/<int:pk>/revoke", roster.revoke_installation, name="revoke-installation"),
    path("v1/report", roster.ingest, name="ingest"),
]
