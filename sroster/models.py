from django.db import models


class Player(models.Model):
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


class Character(models.Model):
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
