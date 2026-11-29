import uuid

from django.db import models


class Player(models.Model):
    friend_code = models.UUIDField(default=uuid.uuid4, unique=True, editable=False)
    issuer = models.URLField()
    subject = models.CharField(max_length=255)
    display_name = models.CharField(max_length=255)

    class Meta:
        constraints = [
            models.UniqueConstraint(fields=["issuer", "subject"], name="unique_oidc_identity"),
        ]


class Installation(models.Model):
    owner = models.ForeignKey(Player, on_delete=models.CASCADE, related_name="installations")
    name = models.CharField(max_length=100)
    credential_digest = models.CharField(max_length=64, unique=True)
    created_at = models.DateTimeField(auto_now_add=True)
    revoked_at = models.DateTimeField(null=True)


class GameAccount(models.Model):
    owner = models.ForeignKey(Player, on_delete=models.CASCADE, related_name="game_accounts")
    server = models.CharField(max_length=120)
    number = models.PositiveBigIntegerField()

    class Meta:
        constraints = [
            models.UniqueConstraint(fields=["owner", "server", "number"], name="unique_game_account"),
        ]


class Character(models.Model):
    account = models.ForeignKey(GameAccount, null=True, on_delete=models.SET_NULL, related_name="characters")
    owner = models.ForeignKey(Player, on_delete=models.CASCADE, related_name="characters")
    server = models.CharField(max_length=120)
    name = models.CharField(max_length=120)
    installation = models.ForeignKey(Installation, on_delete=models.PROTECT)
    reported_at = models.BigIntegerField()
    received_at = models.DateTimeField()
    latest = models.JSONField(default=dict)
    xp_samples = models.JSONField(default=list)

    class Meta:
        constraints = [
            models.UniqueConstraint(fields=["owner", "server", "name"], name="unique_owned_character"),
        ]


class PublicLink(models.Model):
    character = models.ForeignKey(Character, on_delete=models.CASCADE, related_name="public_links")
    digest = models.CharField(max_length=64, unique=True)
    label = models.CharField(max_length=80)
    sections = models.JSONField(default=list)
    created_at = models.DateTimeField(auto_now_add=True)
    revoked_at = models.DateTimeField(null=True)

class FriendGrant(models.Model):
    class Access(models.TextChoices):
        READ = "read", "Read only"
        PLAY = "play", "Full gameplay"

    grantee = models.ForeignKey(Player, on_delete=models.CASCADE, related_name="received_grants")
    character = models.ForeignKey(Character, null=True, on_delete=models.CASCADE, related_name="grants")
    account = models.ForeignKey(GameAccount, null=True, on_delete=models.CASCADE, related_name="grants")
    access = models.CharField(max_length=4, choices=Access.choices)

    class Meta:
        constraints = [
            models.CheckConstraint(
                condition=(models.Q(character__isnull=False, account__isnull=True)
                           | models.Q(character__isnull=True, account__isnull=False)),
                name="one_grant_target",
            ),
            models.UniqueConstraint(fields=["grantee", "character"], name="unique_character_grant"),
            models.UniqueConstraint(fields=["grantee", "account"], name="unique_account_grant"),
        ]
