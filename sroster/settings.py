import os
from pathlib import Path
from urllib.parse import urlsplit

from django.core.exceptions import ImproperlyConfigured

BASE_DIR = Path(__file__).resolve().parent.parent
SECRET_KEY = os.environ["SROSTER_SECRET_KEY"]
DEBUG = False
ROOT_URLCONF = "sroster.urls"
WSGI_APPLICATION = "sroster.wsgi.application"
DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"
USE_TZ = True
TIME_ZONE = "UTC"

PUBLIC_ORIGIN = os.environ.get("SROSTER_ORIGIN", "http://localhost:8000")
origin = urlsplit(PUBLIC_ORIGIN)
local_http = origin.scheme == "http" and origin.hostname in {"127.0.0.1", "localhost", "::1"}
if (not origin.hostname or origin.username or origin.password or origin.path
        or origin.query or origin.fragment or (origin.scheme != "https" and not local_http)):
    raise ImproperlyConfigured("Use an HTTPS origin or a loopback HTTP origin without a path.")
ALLOWED_HOSTS = [origin.hostname]
SESSION_COOKIE_SECURE = CSRF_COOKIE_SECURE = not local_http
SESSION_COOKIE_HTTPONLY = True
SESSION_COOKIE_SAMESITE = "Lax"
SESSION_COOKIE_AGE = 8 * 60 * 60
SECURE_REFERRER_POLICY = "same-origin"
SECURE_CONTENT_TYPE_NOSNIFF = True
X_FRAME_OPTIONS = "DENY"

INSTALLED_APPS = ["django.contrib.sessions", "sroster"]
MIDDLEWARE = [
    "django.middleware.security.SecurityMiddleware",
    "django.middleware.common.CommonMiddleware",
    "django.contrib.sessions.middleware.SessionMiddleware",
    "django.middleware.csrf.CsrfViewMiddleware",
    "django.middleware.clickjacking.XFrameOptionsMiddleware",
]
DATABASES = {"default": {
    "ENGINE": "django.db.backends.sqlite3",
    "NAME": os.environ.get("SROSTER_DB", BASE_DIR / "sroster.sqlite3"),
    "OPTIONS": {"timeout": 10, "transaction_mode": "IMMEDIATE"},
}}
TEMPLATES = [{"BACKEND": "django.template.backends.django.DjangoTemplates", "APP_DIRS": True}]

OIDC_ISSUER = "https://auth.cloud.fahrican.com"
OIDC_CLIENT_ID = os.environ.get("SROSTER_OIDC_CLIENT_ID")
OIDC_CLIENT_SECRET = os.environ.get("SROSTER_OIDC_CLIENT_SECRET")
OIDC_ORGANIZATION = os.environ.get("SROSTER_OIDC_ORG_ID")

# OIDC callback URLs contain a single-use authorization code and session state.
LOGGING = {
    "version": 1, "disable_existing_loggers": False,
    "filters": {"omit_query": {"()": "sroster.access_log.OmitQueryStrings"}},
    "loggers": {"django.server": {"handlers": ["console"], "filters": ["omit_query"],
                                   "level": "INFO", "propagate": False}},
    "handlers": {"console": {"class": "logging.StreamHandler"}},
}
