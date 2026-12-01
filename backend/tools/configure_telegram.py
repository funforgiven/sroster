#!/usr/bin/env python3
"""Verify the configured bot and register this Sroster deployment's webhook."""

import json
import os
import re
import sys
from urllib import error, parse, request


class NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, *_args, **_kwargs):
        return None


def main():
    token = os.environ.get("SROSTER_TELEGRAM_BOT_TOKEN", "")
    username = os.environ.get("SROSTER_TELEGRAM_BOT_USERNAME", "")
    secret = os.environ.get("SROSTER_TELEGRAM_WEBHOOK_SECRET", "")
    try:
        origin = parse.urlsplit(os.environ.get("SROSTER_ORIGIN", ""))
        valid_origin = (origin.scheme == "https" and origin.hostname and origin.port in (None, 443, 80, 88, 8443)
                        and origin.username is None and not (origin.query or origin.fragment)
                        and origin.path in ("", "/"))
    except ValueError:
        valid_origin = False
    if not valid_origin:
        raise SystemExit("SROSTER_ORIGIN must be the public HTTPS origin of this deployment.")
    if not (re.fullmatch(r"[0-9]+:[A-Za-z0-9_-]{20,128}", token)
            and re.fullmatch(r"[A-Za-z0-9_]{5,32}", username)
            and re.fullmatch(r"[A-Za-z0-9_-]{32,256}", secret)):
        raise SystemExit("Check the three SROSTER_TELEGRAM environment variables.")

    client = request.build_opener(NoRedirect())

    def api(method, payload):
        call = request.Request(f"https://api.telegram.org/bot{token}/{method}",
                               data=json.dumps(payload).encode(),
                               headers={"Content-Type": "application/json"})
        try:
            with client.open(call, timeout=10) as response:
                data = json.loads(response.read(65_537))
            if isinstance(data, dict) and data.get("ok") is True:
                return data.get("result")
        except (error.URLError, OSError, ValueError):
            pass
        # Telegram puts the credential in the URL. Keep it out of diagnostics.
        raise SystemExit(f"Telegram rejected {method} or returned an invalid response.")

    bot = api("getMe", {})
    if not isinstance(bot, dict) or bot.get("is_bot") is not True or str(bot.get("username")).lower() != username.lower():
        raise SystemExit("The configured Telegram username does not match the bot token.")
    webhook = f"https://{origin.netloc}/api/alerts/telegram/webhook"
    existing = api("getWebhookInfo", {})
    if not isinstance(existing, dict) or existing.get("url") not in ("", webhook):
        raise SystemExit("This bot has a webhook for a different deployment. Use a dedicated bot.")
    if api("setWebhook", {"url": webhook, "secret_token": secret, "allowed_updates": ["message"]}) is not True:
        raise SystemExit("Telegram did not register the webhook.")
    registered = api("getWebhookInfo", {})
    if not isinstance(registered, dict) or registered.get("url") != webhook:
        raise SystemExit("The registered Telegram webhook does not match this deployment.")
    sys.stdout.write("Telegram webhook registered and verified. Finish with a private linking and delivery test.\n")


if __name__ == "__main__":
    main()
