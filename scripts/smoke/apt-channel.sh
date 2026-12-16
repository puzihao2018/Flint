#!/usr/bin/env bash
# End-to-end check of Flint's apt channel, as root on a clean Ubuntu.
#
#   apt-channel.sh <flint .deb from release-desktop.py> <apt key, ASCII armoured>
#
# The .deb must have been built with that key and FLINT_APT_URL=$URL below.
# It checks both ways in: installing one .deb (which adds the apt source, so
# the next version arrives through apt), and the copy-paste setup from the
# README. It also checks that removing the package removes the source.
set -euo pipefail
NEW_DEB=$(realpath "$1")
KEY=$(realpath "$2")
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
URL=http://127.0.0.1:8080/apt
SOURCES=/etc/apt/sources.list.d/flint.sources
KEYRING=/usr/share/keyrings/flint-archive-keyring.gpg
WORK=$(mktemp -d)
export DEBIAN_FRONTEND=noninteractive
step() { echo "== $*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

step "The .deb carries the apt source and key"
dpkg-deb -c "$NEW_DEB" > "$WORK/contents"
# Members may be stored as "./etc/..." (dpkg-deb) or "etc/..." (Tauri).
in_deb() { grep -qE "( |\./)${1#/}\$" "$WORK/contents"; }
in_deb "$SOURCES" || fail "no $SOURCES in the .deb"
in_deb "$KEYRING" || fail "no $KEYRING in the .deb"
dpkg-deb --fsys-tarfile "$NEW_DEB" | tar -xO --wildcards "*${SOURCES#/}" | tee "$WORK/sources"
grep -qx "URIs: $URL" "$WORK/sources" || fail "the source does not point at $URL"
NEW_VERSION=$(dpkg-deb --field "$NEW_DEB" Version)
PACKAGE=$(dpkg-deb --field "$NEW_DEB" Package)

step "An older version of the same package"
OLD_VERSION="$NEW_VERSION~old"
dpkg-deb -R "$NEW_DEB" "$WORK/old"
sed -i "s/^Version: .*/Version: $OLD_VERSION/" "$WORK/old/DEBIAN/control"
mkdir "$WORK/debs"
dpkg-deb -b --root-owner-group "$WORK/old" "$WORK/debs/flint-old.deb" >/dev/null
cp "$NEW_DEB" "$WORK/debs/flint-new.deb"

step "Build and serve the signed repository"
APT_GPG_PRIVATE_KEY="$(cat "$KEY")" python3 "$ROOT/scripts/build-apt-repo.py" "$WORK/debs" "$WORK/site/apt"
python3 -m http.server 8080 --bind 127.0.0.1 --directory "$WORK/site" >"$WORK/http.log" 2>&1 &
SERVER=$!
trap 'kill $SERVER 2>/dev/null || true; rm -rf "$WORK"' EXIT
for _ in $(seq 20); do curl -fsS "$URL/dists/stable/InRelease" >/dev/null 2>&1 && break; sleep 0.5; done

step "Install one .deb: it adds the source, apt offers the next version"
apt-get install -y "$WORK/debs/flint-old.deb" >/dev/null
test "$(dpkg-query -W -f '${Version}' "$PACKAGE")" = "$OLD_VERSION" || fail "old version not installed"
test -f "$SOURCES" && test -f "$KEYRING" || fail "the package did not add the source and key"
dpkg -S "$SOURCES" | grep -q "^$PACKAGE:" || fail "$SOURCES is not owned by $PACKAGE"
apt-get update 2>&1 | tee "$WORK/update.log"
grep -q "127.0.0.1:8080/apt stable InRelease" "$WORK/update.log" || fail "apt did not read the Flint source"
if grep -qiE "^(W|E):" "$WORK/update.log"; then fail "apt update warned"; fi
apt-get install -y --only-upgrade "$PACKAGE" >/dev/null
test "$(dpkg-query -W -f '${Version}' "$PACKAGE")" = "$NEW_VERSION" || fail "apt did not upgrade to $NEW_VERSION"

step "Flint knows apt updates it"
flint --json doctor > "$WORK/doctor.json"
python3 - "$WORK/doctor.json" "$PACKAGE" <<'PY'
import json, sys
install = json.load(open(sys.argv[1]))["flint"]["install"]
assert install["kind"] == "deb", install
assert install["updatedBy"] == "apt", install
assert install["package"] == sys.argv[2], install
assert install["updateCommand"].endswith("--only-upgrade " + sys.argv[2]), install
print("flint doctor:", install)
PY

step "Removing the package removes the source and key"
apt-get remove -y "$PACKAGE" >/dev/null
test ! -e "$SOURCES" && test ! -e "$KEYRING" || fail "the source or key outlived the package"

step "The README way: add the key and source, then apt install"
wget -qO "$KEYRING" "$URL/flint.gpg"
printf 'Types: deb\nURIs: %s\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: %s\n' "$URL" "$KEYRING" > "$SOURCES"
apt-get update >/dev/null
apt-get install -y "$PACKAGE" 2>&1 | tee "$WORK/install.log" >/dev/null
test "$(dpkg-query -W -f '${Version}' "$PACKAGE")" = "$NEW_VERSION" || fail "apt install did not give $NEW_VERSION"
dpkg -S "$SOURCES" | grep -q "^$PACKAGE:" || fail "the package did not take over $SOURCES"
apt-get update 2>&1 | tee "$WORK/update.log" >/dev/null
if grep -qiE "^(W|E):" "$WORK/update.log"; then fail "apt update warned after install"; fi
apt-get purge -y "$PACKAGE" >/dev/null
echo "apt channel checks passed for $PACKAGE $OLD_VERSION -> $NEW_VERSION"
