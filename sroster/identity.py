from authlib.integrations.base_client import OAuthError
from authlib.integrations.django_client import OAuth
from django.conf import settings
from django.http import HttpResponse, HttpResponseForbidden
from django.shortcuts import redirect, render
from django.urls import reverse
from django.views.decorators.cache import never_cache
from django.views.decorators.http import require_GET, require_POST
from joserfc.errors import JoseError
from requests import RequestException

from .models import Player


def oidc_client():
    if not all((settings.OIDC_CLIENT_ID, settings.OIDC_CLIENT_SECRET, settings.OIDC_ORGANIZATION)):
        return None
    return OAuth().register(
        "zitadel",
        client_id=settings.OIDC_CLIENT_ID,
        client_secret=settings.OIDC_CLIENT_SECRET,
        server_metadata_url=settings.OIDC_ISSUER + "/.well-known/openid-configuration",
        client_kwargs={
            "scope": "openid profile urn:zitadel:iam:user:resourceowner",
            "code_challenge_method": "S256",
            "token_endpoint_auth_method": "client_secret_basic",
        },
    )


def current_player(request):
    return Player.objects.filter(pk=request.session.get("player_id")).first()


@never_cache
@require_GET
def home(request):
    return render(request, "sroster/home.html", {"player": current_player(request)})


@never_cache
@require_GET
def login(request):
    client = oidc_client()
    if client is None:
        return HttpResponse("Configure the Sroster ZITADEL client to sign in.", status=503)
    callback_url = settings.PUBLIC_ORIGIN + reverse("callback")
    try:
        return client.authorize_redirect(request, callback_url)
    except (OAuthError, RequestException):
        return HttpResponse("The identity provider is unavailable.", status=503)


@never_cache
@require_GET
def callback(request):
    client = oidc_client()
    if client is None:
        return HttpResponse("Sign-in is unavailable.", status=503)
    try:
        # Authlib validates state, PKCE exchange, ID token signature, audience,
        # expiry and nonce before returning the parsed ID token as userinfo.
        token = client.authorize_access_token(request)
        claims = token.get("userinfo") if token.get("id_token") else None
    except (OAuthError, JoseError, ValueError):
        return HttpResponseForbidden("Sign-in could not be verified.")
    except RequestException:
        return HttpResponse("The identity provider is unavailable.", status=503)
    if not claims:
        return HttpResponseForbidden("Sign-in did not return a verified ID token.")
    subject = claims.get("sub")
    if (claims.get("iss") != settings.OIDC_ISSUER or not isinstance(subject, str)
            or not 0 < len(subject) <= 255
            or claims.get("urn:zitadel:iam:user:resourceowner:id") != settings.OIDC_ORGANIZATION):
        return HttpResponseForbidden("This identity is outside the provisioned organization.")
    display = claims.get("name") or claims.get("preferred_username") or "Player"
    player, _ = Player.objects.update_or_create(
        issuer=settings.OIDC_ISSUER, subject=subject, defaults={"display_name": str(display)[:255]},
    )
    request.session.flush()
    request.session["player_id"] = player.pk
    return redirect("home")


@never_cache
@require_POST
def logout(request):
    request.session.flush()
    return redirect("home")
