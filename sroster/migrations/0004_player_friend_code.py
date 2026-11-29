import uuid

from django.db import migrations, models


def assign_codes(apps, schema_editor):
    players = apps.get_model("sroster", "Player").objects.using(schema_editor.connection.alias)
    for player in players.filter(friend_code__isnull=True).iterator():
        players.filter(pk=player.pk).update(friend_code=uuid.uuid4())


class Migration(migrations.Migration):
    dependencies = [("sroster", "0003_public_character_links")]
    operations = [
        migrations.AddField(model_name="player", name="friend_code", field=models.UUIDField(null=True)),
        migrations.RunPython(assign_codes, migrations.RunPython.noop),
        migrations.AlterField(model_name="player", name="friend_code",
                              field=models.UUIDField(default=uuid.uuid4, editable=False, unique=True)),
    ]
