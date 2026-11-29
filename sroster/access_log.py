from logging import Filter


class OmitQueryStrings(Filter):
    """Django's development server includes the raw request line in its access log."""

    def filter(self, record):
        if isinstance(record.args, tuple) and record.args and isinstance(record.args[0], str):
            request, query, remainder = record.args[0].partition("?")
            if query:
                # Preserve the request method, path, protocol, status and size.
                _, _, protocol = remainder.rpartition(" ")
                suffix = " " + protocol if protocol.startswith("HTTP/") else ""
                record.args = (request + suffix, *record.args[1:])
        return True
