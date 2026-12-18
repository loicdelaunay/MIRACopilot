"""Sign the precise release version and each artifact digest. Run on the publish runner."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ("mira-client-windows-x64.zip", "mira-server-windows-x64.zip", "mira-server-linux-x64.tar.gz")


def sign(directory, version, private, public_hex):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Invalid version")
    key = Ed25519PrivateKey.from_private_bytes(private)
    if key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw).hex() != public_hex.strip():
        raise ValueError("Signing key does not match the client")
    hashes = {}
    for asset in ASSETS:
        path = directory / asset
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise ValueError("Missing or invalid asset " + asset)
        hashes[asset] = hashlib.sha256(path.read_bytes()).hexdigest()
    data = json.dumps({"version": version, "sha256": hashes}, sort_keys=True).encode()
    (directory / "update.json").write_bytes(data)
    (directory / "update.json.sig").write_bytes(key.sign(data))
    (directory / "SHA256SUMS").write_bytes("".join(
        f"{digest}  {asset}\n" for asset, digest in hashes.items()
    ).encode())


if __name__ == "__main__":
    sign(ROOT / "dist", os.environ["MIRA_RELEASE_VERSION"],
         base64.b64decode(os.environ["MIRA_UPDATE_KEY"], validate=True),
         (ROOT / "client/src/update-key.hex").read_text())
