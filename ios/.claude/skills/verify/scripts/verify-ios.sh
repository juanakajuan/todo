#!/usr/bin/env bash
# Drive the real todo iOS app in a private simulator through the DriverTests XCUITest.
# See ../SKILL.md. Every command acts on the run named by $TODO_VERIFY_RUN (default "main").
set -euo pipefail

ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
RUN=${TODO_VERIFY_RUN:-main}
DIR=$ROOT/target/verify-ios/$RUN
DATA=$DIR/data
STATE=$DATA/state.env
DRIVE=$DATA/drive
DD=$ROOT/ios/build/verify # DerivedData, shared by runs; gitignored
SIM_NAME=todo-verify-$RUN
DEVICE_TYPE=${TODO_VERIFY_DEVICE:-iPhone 18 Pro}
BUNDLE=com.juanakajuan.todo
GROUP=group.com.juanakajuan.todo

die() { echo "verify-ios: $*" >&2; exit 1; }
alive() { [[ -n ${1:-} ]] && kill -0 "$1" 2>/dev/null; }
load_state() { [[ -f $STATE ]] || die "no run '$RUN' (start one with: verify-ios.sh up)"; source "$STATE"; }
sim_udid() { xcrun simctl list devices -j | jq -r --arg n "$SIM_NAME" '.devices[][] | select(.name == $n) | .udid' | head -1; }

# Sends one command to the driver and prints its answer. Exit 1 when the driver reports err.
send() {
  local timeout=${SEND_TIMEOUT:-60} IFS=$'\t'
  load_state
  alive "$XCB_PID" || die "driver is not running (xcodebuild pid $XCB_PID is gone; see $EVIDENCE/driver.log)"
  rm -f "$DRIVE/out"
  printf '%s' "$*" >"$DRIVE/cmd.tmp" && mv "$DRIVE/cmd.tmp" "$DRIVE/cmd"
  local waited=0
  until [[ -f $DRIVE/out ]]; do
    sleep 0.1
    waited=$((waited + 1))
    ((waited < timeout * 10)) || die "no answer from the driver after ${timeout}s"
  done
  local status body
  status=$(head -1 "$DRIVE/out")
  body=$(tail -n +2 "$DRIVE/out")
  rm -f "$DRIVE/out"
  echo "$body"
  [[ $status == ok ]]
}

store_path() {
  load_state
  local group
  group=$(xcrun simctl get_app_container "$UDID" "$BUNDLE" "$GROUP" 2>/dev/null) || die "app group container not found (app not installed?)"
  echo "$group/Library/Application Support/todo.store"
}

cmd_up() {
  local sync=0
  [[ ${1:-} == --sync ]] && sync=1
  if [[ -f $STATE ]]; then
    source "$STATE"
    alive "${XCB_PID:-}" && die "run '$RUN' is already up (xcodebuild pid $XCB_PID). Use it, or run: verify-ios.sh down"
  fi
  rm -rf "$DATA"
  EVIDENCE=$DIR/$(date +%Y%m%d-%H%M%S) # fresh per launch; $DIR/latest points at it
  mkdir -p "$DRIVE" "$EVIDENCE"
  ln -sfn "$(basename "$EVIDENCE")" "$DIR/latest"

  # A leftover simulator from a crashed run would carry its database over: start clean.
  local stale
  stale=$(sim_udid)
  if [[ -n $stale ]]; then
    xcrun simctl shutdown "$stale" 2>/dev/null || true
    xcrun simctl delete "$stale"
  fi
  local udid
  udid=$(xcrun simctl create "$SIM_NAME" "$DEVICE_TYPE") || die "could not create a '$DEVICE_TYPE' simulator"
  echo "EVIDENCE=$EVIDENCE" >"$STATE"
  echo "UDID=$udid" >>"$STATE"
  xcrun simctl boot "$udid"
  xcrun simctl bootstatus "$udid" >/dev/null

  [[ $ROOT/ios/project.yml -nt $ROOT/ios/Todo.xcodeproj/project.pbxproj ]] &&
    echo "verify-ios: warning: ios/project.yml is newer than the Xcode project; run xcodegen in ios/" >&2
  echo "building (log: $EVIDENCE/build.log)..."
  xcodebuild build-for-testing -project "$ROOT/ios/Todo.xcodeproj" -scheme TodoUITests \
    -destination "id=$udid" -derivedDataPath "$DD" >"$EVIDENCE/build.log" 2>&1 ||
    die "build failed: tail $EVIDENCE/build.log"
  touch "$DATA/built" # doctor compares sources against this

  local url=""
  if ((sync)); then
    (cd "$ROOT" && cargo build -q -p server) || die "server build failed"
    local port
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    TODO_ADDR=127.0.0.1:$port TODO_DB=$DATA/server.sqlite \
      "$ROOT/target/debug/server" >"$EVIDENCE/server.log" 2>&1 &
    echo "SERVER_PID=$!" >>"$STATE"
    url=http://127.0.0.1:$port
    echo "SERVER_URL=$url" >>"$STATE"
    local i
    for i in $(seq 50); do [[ $(curl -fsS "$url/health" 2>/dev/null) == ok ]] && break; sleep 0.1; done
    [[ $(curl -fsS "$url/health" 2>/dev/null) == ok ]] || die "scratch server did not answer /health (see $EVIDENCE/server.log)"
  fi

  # TODO_SERVER_URL from the user's shell points at the real server: never let it through.
  env -u TODO_SERVER_URL \
    TEST_RUNNER_DRIVE_DIR="$DRIVE" TEST_RUNNER_TODO_SERVER_URL="$url" \
    xcodebuild test-without-building -project "$ROOT/ios/Todo.xcodeproj" -scheme TodoUITests \
    -destination "id=$udid" -derivedDataPath "$DD" \
    -only-testing:TodoUITests/DriverTests/testDrive \
    -resultBundlePath "$EVIDENCE/driver.xcresult" >"$EVIDENCE/driver.log" 2>&1 &
  echo "XCB_PID=$!" >>"$STATE"
  source "$STATE"

  local i
  for i in $(seq 600); do
    if [[ -f $DRIVE/ready ]]; then
      cat "$DRIVE/ready"; echo
      echo "ready: run '$RUN' on simulator $SIM_NAME ($udid)${url:+, scratch server $url}; evidence in $EVIDENCE"
      return
    fi
    alive "$XCB_PID" || die "driver exited before it was ready: tail $EVIDENCE/driver.log"
    sleep 0.5
  done
  die "driver not ready after 300s: tail $EVIDENCE/driver.log"
}

cmd_doctor() {
  load_state
  local bad=0
  ok() { echo "ok   $*"; }
  fail() { echo "FAIL $*"; bad=1; }
  [[ $(sim_udid) == "$UDID" ]] && ok "simulator $SIM_NAME is this run's ($UDID)" || fail "simulator $SIM_NAME is not $UDID"
  xcrun simctl list devices | grep -q "$UDID) (Booted)" && ok "simulator booted" || fail "simulator not booted"
  alive "$XCB_PID" && ok "driver xcodebuild alive (pid $XCB_PID)" || fail "driver xcodebuild gone (see $EVIDENCE/driver.log)"
  local ping
  if ping=$(SEND_TIMEOUT=10 send ping 2>&1); then
    ok "driver answers: $ping"
    [[ $ping == *state=4* ]] && ok "app running in foreground" || fail "app not in the foreground (state 4): $ping"
    [[ $ping == *"TODO_SERVER_URL=${SERVER_URL:-}" ]] && ok "app server URL is '${SERVER_URL:-}' (local-only when empty)" ||
      fail "app server URL is not this run's: $ping"
  else
    fail "driver does not answer: $ping"
  fi
  local newer
  newer=$(find "$ROOT/ios/Todo" "$ROOT/ios/Shared" "$ROOT/ios/TodoWidget" "$ROOT/ios/TodoUITests" -name '*.swift' -newer "$DATA/built" 2>/dev/null | head -3)
  [[ -f $DATA/built && -z $newer ]] && ok "build is newer than every Swift source" || fail "stale build (edited since up: ${newer:-?}); down, then up"
  if [[ -n ${SERVER_URL:-} ]]; then
    [[ $(curl -fsS "$SERVER_URL/health" 2>/dev/null) == ok ]] && ok "scratch server $SERVER_URL healthy" || fail "scratch server $SERVER_URL not healthy"
  fi
  return $bad
}

cmd_down() {
  [[ -f $STATE ]] || { echo "run '$RUN' is not up"; return; }
  source "$STATE"
  if alive "${XCB_PID:-}"; then SEND_TIMEOUT=10 send quit >/dev/null 2>&1 || true; fi
  local store
  if store=$(store_path 2>/dev/null) && [[ -f $store ]]; then
    sqlite3 "$store" .dump >"$EVIDENCE/local.sql" 2>/dev/null || true
  fi
  prefs >"$EVIDENCE/defaults.txt" 2>/dev/null || true
  local i
  for i in $(seq 50); do alive "${XCB_PID:-}" || break; sleep 0.2; done
  alive "${XCB_PID:-}" && kill "$XCB_PID" 2>/dev/null || true
  alive "${SERVER_PID:-}" && kill "$SERVER_PID" 2>/dev/null || true
  # Only the simulator this run created; the user's own simulators are never touched.
  if [[ $(sim_udid) == "$UDID" ]]; then
    xcrun simctl shutdown "$UDID" 2>/dev/null || true
    xcrun simctl delete "$UDID"
  fi
  rm -rf "$DATA"
  echo "down: run '$RUN'; evidence kept in $EVIDENCE"
}

cmd_shot() {
  load_state
  local name=${1:?usage: shot NAME}
  xcrun simctl io "$UDID" screenshot "$EVIDENCE/$name.png" >/dev/null 2>&1
  echo "$EVIDENCE/$name.png"
}

cmd_tasks() {
  sqlite3 -separator '|' "$(store_path)" \
    "select ZTITLE, ZDONE, ZDELETED, coalesce(ZDUETEXT,''), ZPRIORITYRAW, lower(hex(ZLISTID)) from ZTASKITEM order by ZUPDATEDATNANOS"
}

cmd_lists() {
  sqlite3 -separator '|' "$(store_path)" "select ZNAME, ZDELETED, lower(hex(ZID)) from ZTASKLIST order by ZUPDATEDATNANOS"
}

# The app's UserDefaults (serverURL, reminderLedger) as stored on disk.
prefs() {
  load_state
  local data
  data=$(xcrun simctl get_app_container "$UDID" "$BUNDLE" data) || die "app not installed"
  local plist="$data/Library/Preferences/$BUNDLE.plist"
  [[ -f $plist ]] || { echo "(no defaults written yet)"; return; }
  plutil -p "$plist"
}

cmd_remote() {
  load_state
  [[ -n ${SERVER_URL:-} ]] || die "run '$RUN' has no scratch server (start it with: verify-ios.sh up --sync)"
  curl -fsS "$SERVER_URL/sync"
  echo
}

cmd=${1:-}
shift || true
case $cmd in
  up) cmd_up "$@" ;;
  down) cmd_down ;;
  doctor) cmd_doctor ;;
  shot) cmd_shot "$@" ;;
  tasks) cmd_tasks ;;
  lists) cmd_lists ;;
  sql) sqlite3 "$(store_path)" "$@" ;;
  defaults) prefs ;;
  remote) cmd_remote ;;
  env) load_state; cat "$STATE" ;;
  ping | tree | sbtree | banners | tap | longpress | type | clear | reveal | swipe | wait | gone | exists | read | home | activate | relaunch)
    send "$cmd" "$@" ;;
  *)
    cat >&2 <<'EOF'
usage: verify-ios.sh COMMAND
  up [--sync] | doctor | down | env
  tap Q | longpress Q [SECS] | type Q TEXT | clear Q | reveal Q [trailing|leading] | swipe Q DIR
  wait Q [SECS] | gone Q [SECS] | exists Q | read Q | tree | sbtree | banners | home | activate | relaunch
  shot NAME | tasks | lists | sql "SQL" | defaults | remote
Q is KIND:VALUE (id, label, button, field, text, cell, nav, sb), chained with " > ".
EOF
    exit 2 ;;
esac
