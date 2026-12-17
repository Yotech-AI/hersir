#!/usr/bin/env bash
# Makes Hersir's own self-signed certificate for signing the macOS build (HT-128). Jeffrey runs it once, on their own
# computer (Linux or macOS, with openssl), never in CI and never an agent:
#
#   scripts/make-macos-signing-cert.sh <folder>
#
# Why: macOS ties a keychain item's "Always allow" to the app's designated requirement. An ad-hoc signature changes with
# every build, so after each update Hersir asked for the keychain password again. Release builds signs Hersir.app with
# this one certificate instead (.github/workflows/builds.yml), so the requirement stays the same from one release to the
# next. It is no Apple signature: Gatekeeper still knows nothing of it (docs/RELEASING.md, The macOS certificate).
#
# It makes, in <folder> (made if it isn't there, mode 0700; refused inside this repository or any other git checkout):
#   hersir-macos-signing.p12         the certificate and its private key (common name Hersir, code signing, 10 years)
#   hersir-macos-signing.p12.base64  the same .p12 in base64, which the secret MACOS_SIGNING_P12 gets
#   hersir-macos-signing.password    the .p12's random password, which the secret MACOS_SIGNING_PASSWORD gets
#   hersir-macos-signing.crt         the certificate alone, without its key
# each mode 0600. It never replaces a .p12 that is there: that would lose the key every Mac knows.
# It writes the requirement Release builds checks each build against, `designated => identifier "<bundle id>" and
# certificate leaf = H"<sha1 of the certificate>"`, into macos-signing-requirement at the repository's root, beside
# release-signers (HERSIR_SIGNING_REQUIREMENT: another file, for tests). Then it prints the two `gh secret set` commands
# and the commit, each on a line of its own that works in fish too.
# The .p12 uses 3DES and a SHA-1 MAC, which macOS's `security import` reads: OpenSSL 3's default (AES and PBKDF2)
# fails there with "MAC verification failed". It runs with macOS's own bash 3.2 and LibreSSL too.
set -euo pipefail

say() { printf '%s\n' "$*"; }
fail() { printf '%s\n' "$*" >&2; exit 1; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
REPO=Yotech-AI/hersir
NAME=hersir-macos-signing
REQUIREMENT="${HERSIR_SIGNING_REQUIREMENT:-$ROOT/macos-signing-requirement}"

[ $# -eq 1 ] && [ -n "$1" ] ||
  fail "Usage: scripts/make-macos-signing-cert.sh <folder>: the folder outside this repository the certificate goes in, kept safe like the release key."
command -v openssl >/dev/null 2>&1 || fail "openssl is missing: install it, then run this again."

# The bundle id, which the signature's identifier is: src-tauri/tauri.conf.json's top-level "identifier".
BUNDLE_ID="$(sed -n 's/^  "identifier": *"\([^"]*\)".*/\1/p' "$ROOT/src-tauri/tauri.conf.json" | head -n 1)"
[ -n "$BUNDLE_ID" ] || fail "Could not read the bundle id (\"identifier\") from $ROOT/src-tauri/tauri.conf.json."

# The folder by its real path, made only once it is known to be outside every git checkout.
if [ -d "$1" ]; then
  DIR="$(cd "$1" && pwd -P)"
else
  parent="$(dirname -- "$1")"
  [ -d "$parent" ] || fail "$parent isn't there: make it first, or name another folder."
  DIR="$(cd "$parent" && pwd -P)/$(basename -- "$1")"
fi
case "$DIR" in
  *"'"* | *'
'*) fail "$DIR has a quote or a line break in its name: name another folder." ;;
esac
case "$DIR/" in
  "$ROOT/"*) fail "$DIR is inside this repository ($ROOT): name a folder outside it, so the key is never committed." ;;
esac
# the folder, or its parent when it isn't there yet, for git
if [ -d "$DIR" ]; then probe="$DIR"; else probe="$(dirname -- "$DIR")"; fi
if command -v git >/dev/null 2>&1 && top="$(git -C "$probe" rev-parse --show-toplevel 2>/dev/null)" && [ -n "$top" ]; then
  fail "$DIR is inside the git checkout $top: name a folder outside every repository, so the key is never committed."
fi
P12="$DIR/$NAME.p12"
[ ! -e "$P12" ] || fail "$P12 is there already: that is Hersir's certificate, keep it. To make a new one (only when it is lost), name another folder."

umask 077
mkdir -p "$DIR"
chmod 700 "$DIR"

# The key is made in the folder itself, never in a shared temporary folder, and what isn't kept goes at the end.
work="$(mktemp -d "$DIR/.making.XXXXXX")"
trap 'rm -rf "$work"' EXIT

cat > "$work/openssl.cnf" <<'CNF'
[ req ]
distinguished_name = dn
prompt = no
x509_extensions = codesign

# Only a common name: with an organization, codesign's designated requirement would name the certificate as the root
# (certificate root = H"..."), not the leaf.
[ dn ]
CN = Hersir

[ codesign ]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
CNF

openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -out "$work/key.pem" 2>"$work/error" ||
  fail "openssl couldn't make the key: $(head -n 3 "$work/error")"
openssl req -x509 -new -key "$work/key.pem" -sha256 -days 3650 -config "$work/openssl.cnf" -out "$work/cert.pem" 2>"$work/error" ||
  fail "openssl couldn't make the certificate: $(head -n 3 "$work/error")"

HERSIR_P12_PASSWORD="$(openssl rand -hex 24)"
export HERSIR_P12_PASSWORD
openssl pkcs12 -export -name Hersir -inkey "$work/key.pem" -in "$work/cert.pem" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
  -passout env:HERSIR_P12_PASSWORD -out "$work/$NAME.p12" 2>"$work/error" ||
  fail "openssl couldn't make the .p12: $(head -n 3 "$work/error")"
# It must read back with its password, as the job reads it.
openssl pkcs12 -in "$work/$NAME.p12" -passin env:HERSIR_P12_PASSWORD -nokeys -out /dev/null 2>"$work/error" ||
  fail "The .p12 doesn't read back with its password: $(head -n 3 "$work/error")"

printf '%s' "$HERSIR_P12_PASSWORD" > "$work/$NAME.password"
openssl base64 -A -in "$work/$NAME.p12" -out "$work/$NAME.p12.base64"
cp "$work/cert.pem" "$work/$NAME.crt"

# The certificate's SHA-1 over its DER, in lowercase hex: the leaf hash codesign's designated requirement names.
leaf="$(openssl x509 -in "$work/cert.pem" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g' | tr 'A-F' 'a-f')"
[[ "$leaf" =~ ^[0-9a-f]{40}$ ]] || fail "openssl gave no SHA-1 for the certificate (got $leaf)."
until="$(openssl x509 -in "$work/cert.pem" -noout -enddate | sed 's/^notAfter=//')"

for f in "$NAME.p12" "$NAME.p12.base64" "$NAME.password" "$NAME.crt"; do
  chmod 600 "$work/$f"
  mv "$work/$f" "$DIR/$f"
done

line="designated => identifier \"$BUNDLE_ID\" and certificate leaf = H\"$leaf\""
had=""
if [ -f "$REQUIREMENT" ]; then had="$(cat "$REQUIREMENT")"; fi
printf '%s\n' "$line" > "$REQUIREMENT.new.$$"
chmod 644 "$REQUIREMENT.new.$$"
mv -f "$REQUIREMENT.new.$$" "$REQUIREMENT"

say "Made Hersir's macOS signing certificate (common name Hersir, code signing, valid until $until) in $DIR:"
say "  $NAME.p12         the certificate and its private key"
say "  $NAME.p12.base64  the same, in base64, for the secret MACOS_SIGNING_P12"
say "  $NAME.password    its password, for the secret MACOS_SIGNING_PASSWORD"
say "  $NAME.crt         the certificate alone"
say ""
say "Wrote the requirement each macOS build must have to $REQUIREMENT:"
say "  $line"
if [ -n "$had" ] && [ "$had" != "$line" ]; then
  say "It replaces another certificate's: after the next update every Mac asks for the keychain password once more."
fi
say ""
say "Set the two secrets, then commit the requirement and push it with the branch (each line works in fish too):"
say "gh secret set MACOS_SIGNING_P12 --repo $REPO < '$DIR/$NAME.p12.base64'"
say "gh secret set MACOS_SIGNING_PASSWORD --repo $REPO < '$DIR/$NAME.password'"
if [ -z "${HERSIR_SIGNING_REQUIREMENT:-}" ]; then
  say "git -C '$ROOT' add macos-signing-requirement"
  say "git -C '$ROOT' commit -m \"The macOS build is signed with Hersir's own certificate: its requirement\""
fi
say ""
say "Keep $DIR safe, like the release key: in your password manager too, and never in a repository, on GitHub (but for"
say "the two secrets), in CI or with an agent. Lost: make a new one with this script, set the secrets again and commit"
say "the new requirement; after that update every Mac asks for the keychain password once more."
