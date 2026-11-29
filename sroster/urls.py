from django.http import JsonResponse
from django.urls import path

from . import identity, roster


def health(request):
    return JsonResponse({"status": "ok"})


urlpatterns = [
    path("", identity.home, name="home"),
    path("healthz", health),
    path("auth/login", identity.login, name="login"),
    path("auth/callback", identity.callback, name="callback"),
    path("auth/logout", identity.logout, name="logout"),
    path("api/party", roster.roster, name="roster"),
    path("installations", roster.create_installation, name="create-installation"),
    path("installations/<int:pk>/revoke", roster.revoke_installation, name="revoke-installation"),
    path("v1/report", roster.ingest, name="ingest"),
]
