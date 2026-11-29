"""TLS entry point for local phBot development on a trusted LAN."""

import ipaddress
import ssl
from socketserver import ThreadingMixIn
from urllib.parse import urlsplit
from wsgiref.simple_server import WSGIRequestHandler, WSGIServer, make_server

from django.conf import settings
from django.core.management.base import BaseCommand

from sroster.wsgi import application


class ThreadedServer(ThreadingMixIn, WSGIServer):
    daemon_threads = True
    allowed_peer = None

    def verify_request(self, request, client_address):
        return self.allowed_peer is None or ipaddress.ip_address(client_address[0]) == self.allowed_peer


class QuietRequestHandler(WSGIRequestHandler):
    def log_message(self, format, *args):
        # Publisher diagnostics belong on the phBot instance; avoid logging
        # inbound headers, URLs or payloads on the workstation.
        pass


def publisher(environ, start_response):
    if environ["PATH_INFO"] != "/v1/report" or environ["REQUEST_METHOD"] != "POST":
        start_response("404 Not Found", [("Content-Length", "0")])
        return [b""]
    environ["HTTP_HOST"] = urlsplit(settings.PUBLIC_ORIGIN).netloc
    environ["wsgi.url_scheme"] = "https"
    return application(environ, start_response)


class Command(BaseCommand):
    help = "Serve the local plugin receiver over TLS on a development interface."

    def add_arguments(self, parser):
        parser.add_argument("--bind", type=ipaddress.IPv4Address, default=ipaddress.IPv4Address("127.0.0.1"))
        parser.add_argument("--allow-from", type=ipaddress.IPv4Address, help="Accept only this peer's IP address.")
        parser.add_argument("--cert", required=True)
        parser.add_argument("--key", required=True)
        parser.add_argument("--port", type=int, default=18443)

    def handle(self, *args, **options):
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        context.load_cert_chain(options["cert"], options["key"])
        with make_server(str(options["bind"]), options["port"], publisher, ThreadedServer, QuietRequestHandler) as server:
            server.allowed_peer = options["allow_from"]
            server.socket = context.wrap_socket(server.socket, server_side=True)
            self.stdout.write(f"Publisher listening on https://{options['bind']}:{server.server_port}/v1/report")
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass
