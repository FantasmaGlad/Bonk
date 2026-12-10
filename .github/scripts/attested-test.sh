#!/usr/bin/env bash
set -euo pipefail

SCRIPT=$(realpath "$(dirname "$0")/attested.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin"
# Stands in for gh: answers for the file that `gh attestation verify` names, from the configurations recorded.
cat > "$work/bin/gh" <<'GH'
#!/usr/bin/env bash
cat "$ATTESTATIONS/$3" 2>/dev/null || { echo "$3: no attestation" >&2; exit 1; }
GH
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" GITHUB_SERVER_URL=https://github.com GITHUB_REPOSITORY=owner/bonk
BINARIES="https://github.com/owner/bonk/.github/workflows/binaries.yml@refs/tags/v1.0.0"
failures=0

# Each case: its name, whether the signature may follow, then file=recorded configurations.
check() {
  local name=$1 expected=$2 release
  shift 2
  release=$(mktemp -d "$work/case.XXXX")
  export ATTESTATIONS="$release/.attestations"
  mkdir "$ATTESTATIONS"
  : > "$release/SHA256SUMS"
  for entry in "$@"; do
    local file=${entry%%=*}
    echo "0000  $file" >> "$release/SHA256SUMS"
    if [ "$file" != "$entry" ]; then
      printf '%b\n' "${entry#*=}" > "$ATTESTATIONS/$file"
    fi
  done
  local outcome=refused
  if (cd "$release" && "$SCRIPT" v1.0.0 2> /dev/null); then
    outcome=signed
  fi
  if [ "$outcome" = "$expected" ]; then
    echo "OK $name"
  else
    echo "ERROR $name: $outcome, expected $expected"
    failures=$((failures + 1))
  fi
}

check "every file attested by binaries.yml at the tag" signed "bonk.tar.gz=$BINARIES" "bonk.zip=$BINARIES"
check "one attestation of several fits" signed "bonk.zip=${BINARIES/binaries/ci}\n$BINARIES"
check "a file without attestation" refused "bonk.tar.gz=$BINARIES" "bonk.zip"
check "a file attested by another workflow" refused "bonk.tar.gz=$BINARIES" "bonk.zip=${BINARIES/binaries/packages}"
check "a file attested at another tag" refused "bonk.zip=${BINARIES/v1.0.0/v0.9.0}"
check "a configuration that only starts like the expected one" refused "bonk.zip=${BINARIES}.1"
check "an empty list" refused
[ "$failures" -eq 0 ]
