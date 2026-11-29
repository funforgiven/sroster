import time
from unittest.mock import patch
from urllib.parse import parse_qs, urlsplit

from authlib.integrations.django_client.apps import DjangoOAuth2App
from django.conf import settings
from django.test import Client, TestCase, override_settings
from joserfc import jwt
from joserfc.jwk import RSAKey

from sroster.models import Player


@override_settings(OIDC_CLIENT_ID="sroster-test", OIDC_CLIENT_SECRET="test-only", OIDC_ORGANIZATION="players")
class IdentityTests(TestCase):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.key = RSAKey.generate_key(2048)

    def begin(self):
        metadata = {
            "issuer": settings.OIDC_ISSUER,
            "authorization_endpoint": settings.OIDC_ISSUER + "/oauth/v2/authorize",
            "id_token_signing_alg_values_supported": ["RS256"],
        }
        with patch.object(DjangoOAuth2App, "load_server_metadata", return_value=metadata):
            response = self.client.get("/auth/login")
        params = parse_qs(urlsplit(response.url).query)
        self.assertEqual(params["code_challenge_method"], ["S256"])
        self.assertEqual(params["redirect_uri"], [settings.PUBLIC_ORIGIN + "/auth/callback"])
        self.assertNotIn("code_verifier", params)
        return params, metadata

    def finish(self, **overrides):
        params, metadata = self.begin()
        now = int(time.time())
        claims = {
            "iss": settings.OIDC_ISSUER, "aud": settings.OIDC_CLIENT_ID, "sub": "player-1",
            "urn:zitadel:iam:user:resourceowner:id": "players", "name": "Blade",
            "nonce": params["nonce"][0], "iat": now, "exp": now + 600, **overrides,
        }
        token = jwt.encode({"alg": "RS256"}, claims, self.key)
        with (
            patch.object(DjangoOAuth2App, "load_server_metadata", return_value=metadata),
            patch.object(DjangoOAuth2App, "fetch_jwk_set", return_value={"keys": [self.key.as_dict(private=False)]}),
            patch.object(DjangoOAuth2App, "fetch_access_token", return_value={"access_token": "fixture", "id_token": token}) as exchange,
        ):
            response = self.client.get("/auth/callback", {"code": "fixture", "state": params["state"][0]})
            self.assertTrue(exchange.call_args.kwargs["code_verifier"])
        return response

    def test_profile_and_session_lifecycle(self):
        self.assertEqual(self.finish().status_code, 302)
        player = Player.objects.get()
        self.assertEqual(self.client.session["player_id"], player.pk)
        self.assertContains(self.client.get("/"), "Blade")
        self.assertEqual(self.client.get("/auth/logout").status_code, 405)
        self.assertEqual(self.client.post("/auth/logout").status_code, 302)
        self.assertNotIn("player_id", self.client.session)
        self.assertEqual(self.finish(name="Changed").status_code, 302)
        self.assertEqual(Player.objects.get().display_name, "Changed")

    def test_rejects_untrusted_identity_and_invalid_claims(self):
        for fields in (
            {"iss": "https://unrelated.example"}, {"aud": "unrelated"},
            {"nonce": "different"}, {"exp": int(time.time()) - 300},
            {"urn:zitadel:iam:user:resourceowner:id": "unrelated"},
        ):
            with self.subTest(fields=fields):
                self.assertEqual(self.finish(**fields).status_code, 403)
                self.assertNotIn("player_id", self.client.session)
        self.assertFalse(Player.objects.exists())

    def test_unknown_state_and_csrf(self):
        self.assertEqual(self.client.get("/auth/callback", {"code": "x", "state": "unknown"}).status_code, 403)
        self.assertEqual(Client(enforce_csrf_checks=True).post("/auth/logout").status_code, 403)

    def test_callback_query_is_absent_from_server_access_log(self):
        import logging
        from sroster.access_log import OmitQueryStrings

        record = logging.LogRecord("django.server", logging.INFO, "", 0, '"%s" %s %s',
                                   ("GET /auth/callback?code=private&state=private HTTP/1.1", "302", "0"), None)
        OmitQueryStrings().filter(record)
        self.assertEqual(record.getMessage(), '"GET /auth/callback HTTP/1.1" 302 0')
