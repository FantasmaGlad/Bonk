#!/usr/bin/env bash
set -euo pipefail

TAG=$1
# A called workflow signs under its own name: the workflow the tag started is the build configuration.
BUILT_BY="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/.github/workflows/binaries.yml@refs/tags/$TAG"

test -s SHA256SUMS || { echo "SHA256SUMS lists no file" >&2; exit 1; }
while read -r _ file; do
  gh attestation verify "$file" --repo "$GITHUB_REPOSITORY" --signer-repo "$GITHUB_REPOSITORY" \
    --source-ref "refs/tags/$TAG" --format json \
    --jq '.[].verificationResult.signature.certificate.buildConfigURI' | grep -xF "$BUILT_BY" > /dev/null \
    || { echo "$file: no attestation from $BUILT_BY" >&2; exit 1; }
done < SHA256SUMS
