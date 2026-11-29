from django.http import JsonResponse
from django.urls import path

from . import identity


def health(request):
    return JsonResponse({"status": "ok"})


urlpatterns = [
    path("", identity.home, name="home"),
    path("healthz", health),
    path("auth/login", identity.login, name="login"),
    path("auth/callback", identity.callback, name="callback"),
    path("auth/logout", identity.logout, name="logout"),
]
