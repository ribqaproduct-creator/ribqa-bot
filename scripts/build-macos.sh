#!/bin/bash
# Builds ribqa bot for macOS ON THE MAC: signed with the owner's Developer ID,
# notarized, stapled, as a DMG for first installs and a .app.tar.gz for the
# updater feed, then checked with codesign, spctl and stapler.
#
#   scripts/build-macos.sh [--testnet] [--unsigned] [--universal]
#                          [--version X.Y.Z --feed https://...]
#
#   (default)    release build, Developer ID signed and notarized
#   --testnet    the TESTNET app (tauri.testnet.conf.json); ad-hoc signed
#                unless APPLE_SIGNING_IDENTITY is set; never notarized,
#                never published, no updater archive
#   --unsigned   ad-hoc signed, not notarized: for a local test on this Mac
#                only (Gatekeeper blocks it on any other Mac)
#   --universal  Apple silicon and Intel in one app (needs the
#                x86_64-apple-darwin target; about twice the time and size)
#   --version V  update test only: build as version V instead of the one in
#                tauri.conf.json (an older number, to update from)
#   --feed URL   update test only: read this feed instead of
#                latest-macos.json. Never publish a build made with either.
#
# Credentials come only from the environment or the macOS keychain. The
# script never writes them to a file and never prints them; it does not use
# `set -x`. Read by the script:
#
#   APPLE_SIGNING_IDENTITY     optional. A Developer ID Application identity
#                              (its name or SHA-1). Unset: the one Developer
#                              ID Application identity in the keychain.
#   NOTARY_KEYCHAIN_PROFILE    notarization, option 1 (recommended): a profile
#                              stored once with
#                              `xcrun notarytool store-credentials <name>`
#                              (App Store Connect key or Apple ID with an
#                              app-specific password; the secret stays in the
#                              keychain).
#   APPLE_API_KEY_PATH         notarization, option 2: the App Store Connect
#   APPLE_API_KEY                API key file (.p8, mode 600), its key id and
#   APPLE_API_ISSUER             the issuer id.
#   TAURI_SIGNING_PRIVATE_KEY_PATH      optional. The updater (minisign) key.
#   TAURI_SIGNING_PRIVATE_KEY_PASSWORD    Unset: the archive is left for the
#                                         Windows PC to sign (printed below).
#   RIBQA_OUT_DIR              optional. Default ~/ribqa-release.
#   CARGO_TARGET_DIR           optional, as for cargo.
#
# Refuses to run on a dirty working tree, so every artifact matches a commit.

set -euo pipefail

die() { printf 'build-macos: %s\n' "$*" >&2; exit 1; }
step() { printf '\n== %s\n' "$*"; }
ok() { printf '   ok  %s\n' "$*"; }

MODE=release
UNIVERSAL=0
TEST_VERSION=""
TEST_FEED=""
while [ $# -gt 0 ]; do
  case "$1" in
    --testnet) MODE=testnet ;;
    --unsigned) MODE=unsigned ;;
    --universal) UNIVERSAL=1 ;;
    --version) [ $# -ge 2 ] || die "--version needs a value"; TEST_VERSION="$2"; shift ;;
    --feed) [ $# -ge 2 ] || die "--feed needs a value"; TEST_FEED="$2"; shift ;;
    -h|--help) sed -n '2,44p' "$0"; exit 0 ;;
    *) die "unknown option $1 (see --help)" ;;
  esac
  shift
done
case "$TEST_VERSION" in
  "") ;;
  *[!0-9.]*|.*|*.|*..*) die "--version takes X.Y.Z" ;;
esac
case "$TEST_FEED" in
  ""|https://*) ;;
  *) die "--feed must be an https URL (the updater refuses plain http)" ;;
esac
case "$TEST_FEED" in *[[:space:]]*|*\"*|*\'*|*\\*) die "--feed must not contain spaces, quotes or backslashes" ;; esac

cd "$(dirname "$0")/.."
ROOT="$(pwd)"

# ---------------------------------------------------------------- checks
step "Checks"
[ "$(uname -s)" = Darwin ] || die "run this on the Mac"
command -v git >/dev/null || die "git is missing"
if [ -n "$(git status --porcelain --untracked-files=normal)" ]; then
  git status --short >&2
  die "the working tree is dirty: commit or stash first, so the build matches a commit"
fi
COMMIT="$(git rev-parse --short=12 HEAD)"
ok "clean tree at $COMMIT"

xcode-select -p >/dev/null 2>&1 || die "Xcode Command Line Tools missing: xcode-select --install"
for tool in codesign hdiutil ditto shasum; do
  command -v "$tool" >/dev/null || die "$tool is missing"
done
xcrun --find stapler >/dev/null 2>&1 || die "stapler missing: install Xcode or the Command Line Tools"
if [ "$MODE" = release ]; then
  xcrun notarytool --version >/dev/null 2>&1 || die "notarytool missing: install Xcode (Settings, Locations, Command Line Tools)"
fi
ok "Xcode tools at $(xcode-select -p)"

command -v rustup >/dev/null || die "rustup is missing: https://rustup.rs"
command -v cargo >/dev/null || die "cargo is missing"
INSTALLED_TARGETS="$(rustup target list --installed)"
has_target() { case "
$INSTALLED_TARGETS
" in *"
$1
"*) return 0 ;; esac; return 1; }
has_target aarch64-apple-darwin || die "rustup target add aarch64-apple-darwin"
TARGET_ARGS=()
ARCH=aarch64
if [ "$UNIVERSAL" = 1 ]; then
  has_target x86_64-apple-darwin || die "rustup target add x86_64-apple-darwin"
  TARGET_ARGS=(--target universal-apple-darwin)
  ARCH=universal
fi
ok "$(rustc --version)"

command -v node >/dev/null || die "Node is missing (Node 22 LTS)"
NODE_MAJOR="$(node -p 'process.versions.node.split(".")[0]')"
[ "$NODE_MAJOR" -ge 22 ] || die "Node 22 or later needed, found $(node --version)"
ok "node $(node --version), npm $(npm --version)"

VERSION="$(node -p 'require("./src-tauri/tauri.conf.json").version')"
if [ "$MODE" = testnet ]; then
  PRODUCT="ribqa bot TESTNET"
  CONFIG_ARGS=(--config src-tauri/tauri.testnet.conf.json)
else
  PRODUCT="ribqa bot"
  CONFIG_ARGS=()
fi
SUFFIX=""
if [ -n "$TEST_VERSION" ]; then
  VERSION="$TEST_VERSION"
  CONFIG_ARGS+=(--config "{\"version\":\"$TEST_VERSION\"}")
  SUFFIX="-updatetest"
fi
if [ -n "$TEST_FEED" ]; then
  CONFIG_ARGS+=(--config "{\"plugins\":{\"updater\":{\"endpoints\":[\"$TEST_FEED\"]}}}")
  SUFFIX="-updatetest"
fi
ok "$PRODUCT $VERSION ($MODE, $ARCH)${SUFFIX:+, UPDATE TEST BUILD: do not publish}"

# Signing identity: from the environment, else the keychain. Only the count
# and the kind are printed; the name carries the owner's name and team id.
if [ "$MODE" = release ]; then
  if [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
    IDS="$(security find-identity -v -p codesigning | grep '"Developer ID Application' || true)"
    COUNT="$(printf '%s' "$IDS" | grep -c . || true)"
    [ "$COUNT" = 1 ] || die "found $COUNT Developer ID Application identities in the keychain; set APPLE_SIGNING_IDENTITY to the one to use"
    APPLE_SIGNING_IDENTITY="$(printf '%s' "$IDS" | awk '{print $2}')"
  fi
  ok "Developer ID Application identity: set"
  # Over SSH the login keychain is often locked, or codesign may not use the
  # key without a dialog nobody can see. A test signature finds out now
  # instead of after a 20-minute build.
  PROBE_DIR="$(mktemp -d)"
  cp /bin/echo "$PROBE_DIR/probe"
  if ! codesign --force --sign "$APPLE_SIGNING_IDENTITY" --timestamp=none "$PROBE_DIR/probe" >/dev/null 2>&1; then
    rm -rf "$PROBE_DIR"
    die "codesign cannot use the signing key (keychain locked, or no key access over SSH). Run once, in your own Terminal: security unlock-keychain login.keychain-db; security set-key-partition-list -S apple-tool:,apple: -s login.keychain-db"
  fi
  rm -rf "$PROBE_DIR"
  ok "codesign can use the key"
  if [ -n "${NOTARY_KEYCHAIN_PROFILE:-}" ]; then
    NOTARY_ARGS=(--keychain-profile "$NOTARY_KEYCHAIN_PROFILE")
    ok "notarization: keychain profile"
  elif [ -n "${APPLE_API_KEY_PATH:-}" ] && [ -n "${APPLE_API_KEY:-}" ] && [ -n "${APPLE_API_ISSUER:-}" ]; then
    [ -f "$APPLE_API_KEY_PATH" ] || die "APPLE_API_KEY_PATH is not a file"
    PERM="$(stat -f %Lp "$APPLE_API_KEY_PATH")"
    case "$PERM" in
      600|400) ;;
      *) die "the API key file is readable by others (mode $PERM): chmod 600 it" ;;
    esac
    NOTARY_ARGS=(--key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")
    ok "notarization: App Store Connect API key"
  else
    die "no notarization credentials: set NOTARY_KEYCHAIN_PROFILE, or APPLE_API_KEY_PATH, APPLE_API_KEY and APPLE_API_ISSUER"
  fi
else
  # Ad-hoc ("-") unless an identity is given; Apple silicon runs no unsigned code.
  APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
  ok "signing: $( [ "$APPLE_SIGNING_IDENTITY" = - ] && echo ad-hoc || echo 'identity from the environment' )"
fi

OUT_ROOT="${RIBQA_OUT_DIR:-$HOME/ribqa-release}"
OUT="$OUT_ROOT/$VERSION-$COMMIT-$MODE-$ARCH$SUFFIX"
[ ! -e "$OUT" ] || die "$OUT already exists: remove it or set RIBQA_OUT_DIR"

# ---------------------------------------------------------------- build
step "JS dependencies (npm ci, from package-lock.json)"
npm ci --no-audit --no-fund

step "Tests (cargo test --locked, vitest, locale parity)"
npm run check:i18n
npm test
(cd src-tauri && cargo test --locked)

step "tauri build (.app, signed, not yet notarized)"
# Tauri notarizes by itself when it sees the APPLE_* notarization variables;
# they are removed for this one command so notarization runs once, below,
# after which the DMG is made from the stapled app.
env -u APPLE_ID -u APPLE_PASSWORD -u APPLE_TEAM_ID -u APPLE_API_KEY -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH \
  -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PATH -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
  APPLE_SIGNING_IDENTITY="$APPLE_SIGNING_IDENTITY" \
  npm run tauri:release -- --bundles app ${TARGET_ARGS[@]+"${TARGET_ARGS[@]}"} ${CONFIG_ARGS[@]+"${CONFIG_ARGS[@]}"}
# tauri:release (scripts/tauri-release.cjs) remaps the builder's home folder
# out of the binary; the check below fails the build if a path is left.

TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/src-tauri/target}"
case "$TARGET_DIR" in /*) ;; *) TARGET_DIR="$ROOT/src-tauri/$TARGET_DIR" ;; esac
if [ "$UNIVERSAL" = 1 ]; then
  BUNDLE_DIR="$TARGET_DIR/universal-apple-darwin/release/bundle/macos"
else
  BUNDLE_DIR="$TARGET_DIR/release/bundle/macos"
fi
APP_SRC="$BUNDLE_DIR/$PRODUCT.app"
[ -d "$APP_SRC" ] || die "no app at $APP_SRC"
node scripts/check-no-home-paths.cjs "$APP_SRC/Contents/MacOS" || die "the app binary names the home folder"

mkdir -p "$OUT"
APP="$OUT/$PRODUCT.app"
ditto "$APP_SRC" "$APP"
ok "app copied to $OUT"

notarize() {
  # $1: file to submit (.zip or .dmg). Fails unless Apple answers Accepted.
  local file="$1" json id status
  json="$(xcrun notarytool submit "$file" "${NOTARY_ARGS[@]}" --wait --output-format json)" || true
  id="$(printf '%s' "$json" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{console.log(JSON.parse(s).id||"")}catch{console.log("")}})')"
  status="$(printf '%s' "$json" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{console.log(JSON.parse(s).status||"")}catch{console.log("")}})')"
  if [ "$status" != Accepted ]; then
    [ -n "$id" ] && xcrun notarytool log "$id" "${NOTARY_ARGS[@]}" >&2 || true
    die "notarization of $(basename "$file") ended with status '${status:-no answer}' (id ${id:-none})"
  fi
  ok "notarized $(basename "$file") (id $id)"
}

if [ "$MODE" = release ]; then
  step "Notarize and staple the app"
  ZIP="$OUT/notarize-app.zip"
  ditto -c -k --keepParent "$APP" "$ZIP"
  notarize "$ZIP"
  rm -f "$ZIP"
  xcrun stapler staple "$APP"
fi

step "DMG (first installs: drag to Applications)"
DMG="$OUT/${PRODUCT}_${VERSION}_${ARCH}.dmg"
STAGE="$(mktemp -d)"
ditto "$APP" "$STAGE/$PRODUCT.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "$PRODUCT" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"
if [ "$MODE" = release ]; then
  codesign --sign "$APPLE_SIGNING_IDENTITY" --timestamp "$DMG"
  notarize "$DMG"
  xcrun stapler staple "$DMG"
fi
ok "$(basename "$DMG")"

ARCHIVE=""
if [ "$MODE" = release ]; then
  step "Updater archive"
  # One top folder "<product>.app": the updater drops the first path
  # component. COPYFILE_DISABLE keeps AppleDouble ._ files out; they would
  # break the code signature seal.
  ARCHIVE="$OUT/${PRODUCT}_${VERSION}_${ARCH}.app.tar.gz"
  COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$OUT" "$PRODUCT.app"
  ok "$(basename "$ARCHIVE")"
  if [ -n "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]; then
    # The password, when the key has one, is read from
    # TAURI_SIGNING_PRIVATE_KEY_PASSWORD by the CLI itself.
    npx tauri signer sign --app-version "$VERSION" "$ARCHIVE" >/dev/null
    ok "updater signature $(basename "$ARCHIVE").sig"
  else
    printf '   --  not signed for the updater: copy the archive to the Windows PC and run\n'
    printf '       npx tauri signer sign -f %%USERPROFILE%%\\.tauri\\aleph-edge-updater.key --app-version %s "%s"\n' "$VERSION" "$(basename "$ARCHIVE")"
  fi
fi

# ---------------------------------------------------------------- verify
step "Verify"
INFO="$APP/Contents/Info.plist"
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$INFO"; }
WANT_ID=com.sentinelaleph.edge
[ "$MODE" = testnet ] && WANT_ID=com.sentinelaleph.edge.testnet
[ "$(plist CFBundleIdentifier)" = "$WANT_ID" ] || die "bundle identifier is $(plist CFBundleIdentifier), expected $WANT_ID"
[ "$(plist CFBundleShortVersionString)" = "$VERSION" ] || die "bundle version differs from $VERSION"
[ "$(plist LSMinimumSystemVersion)" = 13.0 ] || die "LSMinimumSystemVersion is not 13.0"
[ "$(plist LSAppNapIsDisabled)" = true ] || die "LSAppNapIsDisabled missing"
[ "$(plist NSAppSleepDisabled)" = true ] || die "NSAppSleepDisabled missing"
ok "Info.plist: $WANT_ID $VERSION, macOS 13.0+, App Nap off"

codesign --verify --deep --strict --verbose=2 "$APP"
ok "codesign --verify (app)"
if [ "$MODE" = release ]; then
  case "$(codesign -d --verbose=4 "$APP" 2>&1 || true)" in *"flags="*"runtime"*) ;; *) die "hardened runtime flag missing" ;; esac
  ok "hardened runtime"
  SPCTL="$(spctl -a -vv -t exec "$APP" 2>&1 || true)"
  printf '%s
' "$SPCTL" | sed 's/^/       /'
  case "$SPCTL" in *"source=Notarized Developer ID"*) ;; *) die "spctl does not see a notarized Developer ID app" ;; esac
  ok "spctl (app): Notarized Developer ID"
  SPCTL="$(spctl -a -t open --context context:primary-signature -vv "$DMG" 2>&1 || true)"
  printf '%s
' "$SPCTL" | sed 's/^/       /'
  case "$SPCTL" in *"source=Notarized Developer ID"*) ;; *) die "spctl does not accept the DMG" ;; esac
  ok "spctl (dmg)"
  xcrun stapler validate "$APP"
  xcrun stapler validate "$DMG"
  ok "stapler validate (app, dmg)"
  # The archive must carry the same sealed app.
  CHECK="$(mktemp -d)"
  tar -xzf "$ARCHIVE" -C "$CHECK"
  [ "$(ls "$CHECK")" = "$PRODUCT.app" ] || die "the archive's top folder is not $PRODUCT.app"
  codesign --verify --deep --strict "$CHECK/$PRODUCT.app" || die "the app inside the archive fails codesign --verify"
  rm -rf "$CHECK"
  ok "updater archive: one top folder, signature intact"
fi

# ---------------------------------------------------------------- report
step "Artifacts ($OUT)"
FEED_URL_BASE="https://ribqa.com/downloads/aleph-edge"
for f in "$DMG" "$ARCHIVE" "${ARCHIVE:+$ARCHIVE.sig}"; do
  [ -n "$f" ] && [ -f "$f" ] || continue
  printf '%s  %12s B  %s\n' "$(shasum -a 256 "$f" | awk '{print $1}')" "$(stat -f %z "$f")" "$(basename "$f")"
done | tee "$OUT/CHECKSUMS.txt"

if [ "$MODE" = release ]; then
  # Draft of latest-macos.json (pub_date and notes are set at publish).
  SIG=SIGN_ON_WINDOWS
  [ -f "$ARCHIVE.sig" ] && SIG="$(cat "$ARCHIVE.sig")"
  VERSION="$VERSION" ARCH="$ARCH" SIG="$SIG" BASE="$FEED_URL_BASE" NAME="$(basename "$ARCHIVE")" node -e '
    const e = process.env;
    const url = `${e.BASE}/${encodeURIComponent(e.NAME)}`;
    const entry = { signature: e.SIG, url };
    const platforms = e.ARCH === "universal" ? { "darwin-aarch64": entry, "darwin-x86_64": entry } : { "darwin-aarch64": entry };
    const feed = { version: e.VERSION, notes: "SET_AT_PUBLISH", pub_date: "SET_AT_PUBLISH", platforms };
    process.stdout.write(JSON.stringify(feed, null, 2) + "\n");
  ' > "$OUT/latest-macos.json.draft"
  ok "latest-macos.json.draft"
fi
printf '\nDone: %s %s (%s) from %s\n' "$PRODUCT" "$VERSION" "$MODE" "$COMMIT"
