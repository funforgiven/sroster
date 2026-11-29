from django.db import models


class Player(models.Model):
    issuer = models.URLField()
    subject = models.CharField(max_length=255)
    display_name = models.CharField(max_length=255)

    class Meta:
        constraints = [
            models.UniqueConstraint(fields=["issuer", "subject"], name="unique_oidc_identity"),
        ]
