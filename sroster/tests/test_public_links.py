from django.test import Client, TestCase
from django.utils.timezone import now

from sroster.models import Character, Installation, Player, PublicLink
from sroster.roster import digest


class PublicLinksTests(TestCase):
    def setUp(self):
        self.owner = Player.objects.create(issuer="https://example.org", subject="1", display_name="Owner")
        self.other = Player.objects.create(issuer="https://example.org", subject="2", display_name="Other")
        install = Installation.objects.create(owner=self.owner, name="PC", credential_digest="test-digest")
        self.character = Character.objects.create(
            owner=self.owner, installation=install, name="Blade", server="Legion",
            reported_at=int(now().timestamp()), received_at=now(),
            latest={"level": 51, "role": "Blade", "weapon": "Fixture sword", "zone": "Fixture field",
                    "profile": "private profile", "chat": "private message", "xp_rate": 123,
                    "inventory": [{"slot": 13, "name": "Fixture item", "quantity": 3, "account": "private user"}]},
        )
        self.owner_browser = self.sign_in(self.owner)
        self.other_browser = self.sign_in(self.other)
        self.create_url = f"/characters/{self.character.pk}/links"

    def sign_in(self, player):
        browser = Client()
        session = browser.session
        session["player_id"] = player.pk
        session.save()
        return browser

    def create_link(self, sections):
        response = self.owner_browser.post(self.create_url, {"label": "Test", "sections": sections})
        self.assertEqual(response.status_code, 201)
        prefix, token = response.context["share_url"].split("#")
        self.assertEqual(prefix, "http://localhost:8000/shared/")
        self.assertIn("no-store", response["Cache-Control"])
        self.assertEqual(PublicLink.objects.get(digest=digest(token)).sections, sorted(sections))
        return token

    def profile(self, token):
        return self.client.get("/shared/profile", headers={"Authorization": "Bearer " + token})

    def test_public_sections_are_opt_in_and_projected(self):
        basic = self.create_link([])
        response = self.profile(basic)
        self.assertContains(response, "Blade")
        self.assertNotContains(response, "Fixture")
        self.assertNotContains(response, "private")
        for section, marker in {"equipment": "Fixture sword", "location": "Fixture field",
                                "inventory": "Fixture item", "activity": "XP/min"}.items():
            with self.subTest(section=section):
                token = self.create_link([section])
                response = self.profile(token)
                self.assertContains(response, marker)
                self.assertNotContains(response, "private")
                self.assertNotContains(response, "<button")
                self.assertIn("no-store", response["Cache-Control"])
        self.assertNotContains(self.owner_browser.get(f"/characters/{self.character.pk}"), basic)
        self.assertEqual(self.client.get("/shared/")["X-Robots-Tag"], "noindex, nofollow")

    def test_only_owner_manages_links_and_revocation_affects_open_views(self):
        token = self.create_link([])
        revoke_url = f"/links/{PublicLink.objects.get().pk}/revoke"
        self.assertEqual(self.other_browser.post(self.create_url, {"label": "x"}).status_code, 404)
        self.assertEqual(self.client.post(self.create_url, {"label": "x"}).status_code, 401)
        self.assertEqual(self.other_browser.post(revoke_url).status_code, 404)
        self.assertEqual(self.owner_browser.post(self.create_url, {"label": "x", "sections": ["chat"]}).status_code, 400)
        self.assertEqual(self.profile(token).status_code, 200)
        self.assertEqual(self.owner_browser.post(revoke_url).status_code, 302)
        self.assertEqual(self.profile(token).status_code, 404)
        self.assertEqual(self.profile("wrong").status_code, 404)
        self.assertEqual(self.owner_browser.get("/shared/profile").status_code, 404)
