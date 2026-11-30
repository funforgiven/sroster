"""Update a staged Sroster.py on a Windows phBot PC over pinned SSH."""

import argparse
import base64
import hashlib
import json
import subprocess
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ssh-config", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--phbot-dir", required=True)
    parser.add_argument("--expected-sha256", required=True, help="Digest of the previously deployed Sroster.py")
    args = parser.parse_args()
    source = Path(__file__).with_name("Sroster.py").read_bytes()
    digest = hashlib.sha256(source).hexdigest()
    payload = json.dumps({"root": args.phbot_dir, "old": args.expected_sha256, "new": digest,
                          "source": base64.b64encode(source).decode()}).encode()
    script = r"""
$ErrorActionPreference = 'Stop'
$d = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('PAYLOAD')) | ConvertFrom-Json
$path = Join-Path $d.root 'Plugins\Sroster.py'
$before = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
if ($before -eq $d.new) { 'Sroster verified'; return }
if ($before -ne $d.old) { throw 'Previously installed version differs' }
$tmp = $path + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
$backup = $tmp + '.previous'
try {
    [IO.File]::WriteAllBytes($tmp,[Convert]::FromBase64String($d.source))
    if ((Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash -ne $d.new) { throw 'Transfer failed' }
    [IO.File]::Replace($tmp,$path,$backup)
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $d.new) { throw 'Verification failed' }
    'Sroster verified'
} finally {
    [IO.File]::Delete($tmp)
    [IO.File]::Delete($backup)
}
""".replace("PAYLOAD", base64.b64encode(payload).decode())
    result = subprocess.run(
        ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-F", args.ssh_config,
         args.host, "powershell.exe", "-NoProfile", "-NonInteractive", "-Command", "-"],
        text=True, capture_output=True, timeout=45,
        input="& {\ntry {\n" + script + "\n} catch { exit 1 }\n}\n\n",
    )
    if result.returncode or "Sroster verified" not in result.stdout:
        raise SystemExit("Update failed. Check the expected revision and the supplied phBot directory.")
    print("Sroster.py verified at SHA-256 " + digest)


if __name__ == "__main__":
    main()
