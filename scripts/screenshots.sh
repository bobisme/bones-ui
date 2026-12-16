#!/usr/bin/env bash
# Regenerate the README screenshots in docs/screenshots/.
#
# Builds a throwaway demo project, opens bones-ui on it once per shot with its
# own settings, captures the window and saves it as WebP. Your real projects
# and ~/.config/bones-ui are never touched.
#
# Needs: the niri compositor (window capture), bn, ImageMagick (magick).
# Usage: scripts/screenshots.sh [--debug]
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$ROOT/docs/screenshots
PROFILE=release
[[ ${1:-} == --debug ]] && PROFILE=debug
WIDTH=1440
HEIGHT=900
SETTLE=3 # seconds to let the window lay out and load after it appears

for tool in niri bn magick python3; do
    command -v "$tool" >/dev/null || { echo "screenshots: $tool not found" >&2; exit 1; }
done

WORK=$(mktemp -d)
DEMO_PARENT=/tmp/bones-ui-demo
OWN_DEMO=
APP_PID=
cleanup() {
    [[ -n $APP_PID ]] && kill "$APP_PID" 2>/dev/null || true
    rm -rf "$WORK"
    [[ -n $OWN_DEMO ]] && rm -rf "$DEMO_PARENT"
    return 0
}
trap cleanup EXIT

echo "building ($PROFILE)…"
if [[ $PROFILE == release ]]; then
    cargo build --release --quiet --manifest-path "$ROOT/Cargo.toml"
else
    cargo build --quiet --manifest-path "$ROOT/Cargo.toml"
fi
BIN=$ROOT/target/$PROFILE/bones-ui

# ---------------------------------------------------------------- demo project
# A fixed, short path, because the sidebar shows it under the project name.
mkdir "$DEMO_PARENT" || { echo "screenshots: remove $DEMO_PARENT first" >&2; exit 1; }
OWN_DEMO=1
DEMO=$DEMO_PARENT/acme-notes
mkdir "$DEMO"
export BONES_AGENT=demo
(
    cd "$DEMO"
    git init -q
    bn init -q >/dev/null
    mk() { bn create --format json --force "$@" | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])'; }

    G1=$(mk -t "Ship the 1.0 release" -k goal -l release \
        -d "Everything needed to tag 1.0: docs, packaging and a demo. Cut the release once the children are done.")
    T1=$(mk -t "Write the install guide" --parent "$G1" -s s -l docs)
    T2=$(mk -t "Package for Homebrew and AUR" --parent "$G1" -s m -u urgent -l release)
    T3=$(mk -t "Record the demo video" --parent "$G1" -s s -l docs)
    mk -t "Release script skips the changelog" -k bug --parent "$G1" -s xs -l release >/dev/null
    T4=$(mk -t "Draft the launch post" --parent "$G1" -s s -l docs)

    G2=$(mk -t "Sync across devices" -k goal -l sync \
        -d "Notes edited on one machine show up on the others within a few seconds.")
    T5=$(mk -t "Design the sync protocol" --parent "$G2" -s m -l sync)
    T6=$(mk -t "Conflict resolution for offline edits" --parent "$G2" -s l -l sync)
    T7=$(mk -t "End-to-end encryption for synced notes" --parent "$G2" -s xl -l sync -l security)
    B2=$(mk -t "Sync stalls after the laptop wakes" -k bug --parent "$G2" -s s -u urgent -l sync)

    B3=$(mk -t "Search panics on an empty query" -k bug -s xs -u urgent -l search)
    mk -t "Fuzzy matching in quick open" -s m -l search >/dev/null
    T9=$(mk -t "Keyboard shortcut cheat sheet" -s xs -l docs)
    mk -t "Tidy the README" -u punt -l docs >/dev/null
    mk -t "Theme editor" -s l -u punt -l ui >/dev/null
    B4=$(mk -t "Dark mode flickers on startup" -k bug -s xs -l ui)

    bn "done" "$T1" "$T5" "$B3" >/dev/null
    bn "do" "$T2" "$G2" "$T6" "$B2" >/dev/null
    bn triage dep add "$T2" --blocks "$T3" >/dev/null
    bn triage dep add "$T6" --blocks "$T7" >/dev/null
    bn triage dep add "$T1" --blocks "$T4" >/dev/null
    bn triage dep add "$T2" --blocks "$T4" >/dev/null
    bn triage dep add "$T3" --blocks "$T4" >/dev/null
    bn triage dep add "$T5" --blocks "$T6" >/dev/null
    bn triage dep add "$T6" --relates "$B2" >/dev/null
    bn triage dep add "$B4" --relates "$T9" >/dev/null
    bn comment add "$G1" "Homebrew is the long pole; the rest can land in parallel." >/dev/null
    bn comment add "$G1" "Demo video waits on the packages so it can show a real install." >/dev/null
    echo "$G1" >"$WORK/select"
    echo "$T3" >"$WORK/select-graph"
)
SELECT=$(cat "$WORK/select")
SELECT_GRAPH=$(cat "$WORK/select-graph")

# ---------------------------------------------------------------------- shots
window_id() {
    niri msg -j windows | python3 -c "
import json, sys
pid = int(sys.argv[1])
ids = [w['id'] for w in json.load(sys.stdin) if w.get('pid') == pid]
print(ids[0] if ids else '')" "$APP_PID"
}

# shot NAME SETTINGS_JSON [bones-ui args...]
shot() {
    local name=$1 settings=$2
    shift 2
    local cfg=$WORK/config-$name
    mkdir -p "$cfg/bones-ui"
    printf '%s\n' "$settings" >"$cfg/bones-ui/settings.json"

    XDG_CONFIG_HOME=$cfg "$BIN" "$DEMO" --no-semantic "$@" >"$WORK/$name.log" 2>&1 &
    APP_PID=$!

    local id=''
    for _ in $(seq 100); do
        id=$(window_id)
        [[ -n $id ]] && break
        kill -0 "$APP_PID" 2>/dev/null || { cat "$WORK/$name.log" >&2; exit 1; }
        sleep 0.1
    done
    [[ -n $id ]] || { echo "screenshots: no window for $name" >&2; exit 1; }

    # Float the window so it gets the same size on any monitor and layout.
    if ! niri msg -j windows | python3 -c "
import json, sys
sys.exit(0 if any(w['id'] == int(sys.argv[1]) and w.get('is_floating') for w in json.load(sys.stdin)) else 1)" "$id"; then
        niri msg action toggle-window-floating --id "$id"
    fi
    niri msg action set-window-width --id "$id" "$WIDTH"
    niri msg action set-window-height --id "$id" "$HEIGHT"
    sleep "$SETTLE"

    niri msg action screenshot-window --id "$id" --show-pointer false --path "$WORK/$name.png" >/dev/null
    for _ in $(seq 50); do [[ -s $WORK/$name.png ]] && break; sleep 0.1; done
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
    APP_PID=

    mkdir -p "$OUT"
    magick "$WORK/$name.png" -quality 90 -define webp:method=6 "$OUT/$name.webp"
    echo "  $OUT/$name.webp ($(du -h "$OUT/$name.webp" | cut -f1))"
}

echo "capturing…"
shot main '{"show_details": true, "show_labels": true}' --dark --select "$SELECT"
shot light '{"show_details": false, "show_labels": true}' --light
shot graph '{"graph": true, "show_details": false}' --dark --done --select "$SELECT_GRAPH"
