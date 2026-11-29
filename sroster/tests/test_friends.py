from time import time

from django.test import Client, TestCase

from sroster.friends import accessible_characters
from sroster.models import Character, FriendGrant, Player


class FriendAccessTests(TestCase):
    def setUp(self):
        self.owner = self.player("Owner")
        self.reader = self.player("Reader")
        self.writer = self.player("Writer")
        self.stranger = self.player("Stranger")
        self.browser = self.sign_in(self.owner)
        self.credential = self.browser.post("/installations", {"name": "PC"}).context["token"]
        self.start = int(time())
        self.blade = self.report("Blade", 17)
        self.bard = self.report("Bard", 18)

    def player(self, name):
        return Player.objects.create(subject=name.lower(), issuer="https://example.org", display_name=name)

    def sign_in(self, player):
        client = Client()
        session = client.session
        session["player_id"] = player.pk
        session.save()
        return client

    def report(self, name, number, offset=0, server="Legion", token=None):
        body = {"name": name, "server": server, "level": 51, "at": self.start + offset, "version": 1}
        if number is not None:
            body["game_account_id"] = number
        res = self.client.post("/v1/report", body, content_type="application/json",
                               headers={"Authorization": "Bearer " + (token or self.credential)})
        self.assertEqual(res.status_code, 204)
        return Character.objects.get(owner=self.owner, server=server, name=name)

    def grant(self, target, friend, scope, access="read", browser=None):
        return (browser or self.browser).post("/grants", {
            "targets": [target.pk], "scope": scope, "access": access, "friend_code": str(friend.friend_code)
        })

    def test_account_sharing_includes_future_characters_but_scopes_by_server_and_owner(self):
        reader = self.sign_in(self.reader)
        self.assertEqual(self.grant(self.blade.account, self.reader, "account").status_code, 302)
        self.report("Future", 17)
        self.report("Another server", 17, server="Elsewhere")
        other = self.sign_in(self.stranger)
        other_token = other.post("/installations", {"name": "Other PC"}).context["token"]
        self.report("Blade", 17, token=other_token)
        rows = reader.get("/api/party").json()["members"]
        self.assertEqual(len(rows), 2)
        self.assertEqual({row["name"] for row in rows}, {"Blade", "Future"})
        for row in rows:
            self.assertNotIn("game_account_id", row)
        self.assertFalse(accessible_characters(self.reader, gameplay=True).exists())
        self.assertEqual(reader.get(f"/characters/{self.blade.pk}").status_code, 200)
        self.assertNotContains(reader.get(f"/characters/{self.blade.pk}"), "Public links")
        self.assertEqual(reader.get(f"/characters/{self.bard.pk}").status_code, 404)
        self.report("Future", None, 1)
        self.assertEqual([r["name"] for r in reader.get("/api/party").json()["members"]], ["Blade"])

    def test_direct_access_is_independent_and_revocation_rechecks_open_views(self):
        reader = self.sign_in(self.reader)
        writer = self.sign_in(self.writer)
        self.grant(self.blade, self.reader, "character")
        self.grant(self.blade, self.writer, "character", "play")
        self.assertEqual(list(accessible_characters(self.writer, gameplay=True)), [self.blade])
        self.assertFalse(accessible_characters(self.reader, gameplay=True).exists())
        self.assertEqual(self.grant(self.blade, self.stranger, "character", browser=writer).status_code, 404)
        self.assertEqual(writer.post(f"/characters/{self.blade.pk}/links", {"label": "bad"}).status_code, 404)
        shared = f"/characters/{self.blade.pk}/readings"
        self.assertContains(reader.get(shared), "Blade")
        record = FriendGrant.objects.get(grantee=self.reader)
        self.assertEqual(writer.post(f"/grants/{record.pk}/revoke").status_code, 404)
        self.assertEqual(self.browser.post(f"/grants/{record.pk}/revoke").status_code, 302)
        self.assertEqual(reader.get(shared).status_code, 404)
        self.assertNotContains(reader.get("/roster/table"), ">Blade<")
        self.assertEqual(writer.get(shared).status_code, 200)
        self.grant(self.blade, self.writer, "character", "read")
        self.assertFalse(accessible_characters(self.writer, gameplay=True).exists())

    def test_invalid_bulk_grant_is_atomic_and_friend_codes_are_private(self):
        res = self.browser.post("/grants", {"scope": "character", "access": "read", "targets": [self.blade.pk, 99999],
                                             "friend_code": str(self.reader.friend_code)})
        self.assertEqual(res.status_code, 404)
        self.assertFalse(FriendGrant.objects.exists())
        self.assertContains(self.browser.get("/settings/sharing"), str(self.owner.friend_code))
        self.assertNotContains(self.browser.get("/settings/sharing"), str(self.reader.friend_code))
        self.assertEqual(Client().get(f"/characters/{self.blade.pk}/readings").status_code, 401)
