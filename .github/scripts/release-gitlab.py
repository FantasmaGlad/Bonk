#!/usr/bin/env python3
"""Usage: release-gitlab.py <tag vX.Y.Z> <directory of the signed release files>"""
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

PROJECT = "FantasmaGlad/Bonk"
API = "https://gitlab.com/api/v4/projects/" + urllib.parse.quote(PROJECT, safe="")
TAG_ATTEMPTS = 20


def call(method: str, url: str, data: bytes | None = None, content_type: str = "application/json"):
    request = urllib.request.Request(url, data=data, method=method, headers={
        "PRIVATE-TOKEN": os.environ["GITLAB_TOKEN"], "Content-Type": content_type})
    with urllib.request.urlopen(request, timeout=600) as response:
        return json.loads(response.read() or b"null")


def exists(url: str) -> bool:
    try:
        call("GET", url)
        return True
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return False
        raise


# The mirror workflow copies the tag when it is pushed; it may still be running.
def wait_for_tag(tag: str) -> None:
    for _ in range(TAG_ATTEMPTS):
        if exists(f"{API}/repository/tags/{tag}"):
            return
        time.sleep(30)
    sys.exit(f"ERROR: tag {tag} is not on GitLab")


def notes(tag: str, fingerprint: str, body: str) -> str:
    changes = body.split("## Download")[0].strip()
    return f"""{changes}

Mirror of https://github.com/{PROJECT}/releases/tag/{tag}, same files.

## Verify
`SHA256SUMS` covers the binaries built by the CI, `SHA256SUMS-distribution` the package manifests. Both are
signed by the Bonk release signing key, fingerprint `{fingerprint}`, given as `bonk-release-key.asc`.

```
gpg --import bonk-release-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
gpg --verify SHA256SUMS-distribution.asc SHA256SUMS-distribution
sha256sum --check SHA256SUMS SHA256SUMS-distribution
```

Provenance of the binaries, as built on GitHub: `gh attestation verify <file> --repo {PROJECT}`.
"""


def main() -> None:
    tag, folder = sys.argv[1], Path(sys.argv[2])
    version = tag.removeprefix("v")
    if exists(f"{API}/releases/{tag}"):
        sys.exit(f"ERROR: release {tag} already exists on GitLab")
    wait_for_tag(tag)
    links = []
    for file in sorted(folder.iterdir()):
        url = f"{API}/packages/generic/bonk/{version}/{file.name}"
        call("PUT", url, file.read_bytes(), "application/octet-stream")
        links.append({"name": file.name, "url": url, "link_type": "package"})
        print("uploaded", file.name)
    release = call("POST", f"{API}/releases", json.dumps({
        "tag_name": tag, "name": os.environ["TITLE"],
        "description": notes(tag, os.environ["FINGERPRINT"], os.environ["NOTES"]),
        "assets": {"links": links}}).encode())
    print("release", release["tag_name"], release["_links"]["self"], len(release["assets"]["links"]), "files")


if __name__ == "__main__":
    main()
