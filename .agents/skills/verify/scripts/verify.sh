#!/usr/bin/env bash
# Drive the real todo desktop app in a private, headless KWin session.
# See ../SKILL.md. Every command acts on the run named by $TODO_VERIFY_RUN (default "main").
set -euo pipefail

ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
RUN=${TODO_VERIFY_RUN:-main}
DIR=$ROOT/target/verify/$RUN
DATA=$DIR/data
STATE=$DATA/state.env
HERE=$(cd "$(dirname "$0")" && pwd)

die() { echo "verify: $*" >&2; exit 1; }
alive() { [[ -n ${1:-} ]] && kill -0 "$1" 2>/dev/null; }
load_state() { [[ -f $STATE ]] || die "no run '$RUN' (start one with: verify.sh up)"; source "$STATE"; }
load_session() {
  local host_display=${DISPLAY:-}
  unset DISPLAY XAUTHORITY
  load_state
  [[ -f $DATA/session.env ]] || die "session not started yet"
  source "$DATA/session.env"
  [[ -n ${DISPLAY:-} ]] || die "nested session has no DISPLAY; refusing to send input"
  [[ -z $host_display || $DISPLAY != "$host_display" ]] || die "refusing to target host DISPLAY=$host_display"
  export DISPLAY XAUTHORITY
}

cmd_up() {
  local sync=0
  [[ ${1:-} == --sync ]] && sync=1
  if [[ -f $STATE ]]; then
    source "$STATE"
    alive "${KWIN_PID:-}" && die "run '$RUN' is already up (kwin pid $KWIN_PID). Use it, or run: verify.sh down"
  fi
  (cd "$ROOT" && cargo build -q -p desktop -p server) || die "build failed"
  rm -rf "$DATA"
  EVIDENCE=$DIR/$(date +%Y%m%d-%H%M%S) # fresh per launch; $DIR/latest points at it
  mkdir -p "$DATA/appconfig" "$EVIDENCE"
  ln -sfn "$(basename "$EVIDENCE")" "$DIR/latest"
  echo "EVIDENCE=$EVIDENCE" >"$STATE"

  local url=""
  if ((sync)); then
    local port
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    TODO_ADDR=127.0.0.1:$port TODO_DB=$DATA/server.sqlite \
      setsid "$ROOT/target/debug/server" >"$DATA/server.log" 2>&1 &
    echo "SERVER_PID=$!" >>"$STATE"
    url=http://127.0.0.1:$port
    echo "SERVER_URL=$url" >>"$STATE"
    for _ in $(seq 50); do
      [[ $(curl -fsS "$url/health" 2>/dev/null) == ok ]] && break
      sleep 0.1
    done
    [[ $(curl -fsS "$url/health" 2>/dev/null) == ok ]] || die "scratch server did not answer /health (see $DATA/server.log)"
  fi

  local runtime_dir
  runtime_dir=$(mktemp -d "${TMPDIR:-/tmp}/todo-verify-${RUN}.XXXXXX")
  mkdir -p "$runtime_dir/run"
  chmod 700 "$runtime_dir/run"
  echo "RUNTIME_DIR=$runtime_dir" >>"$STATE"

  # Runs inside the nested session: it inherits kwin's DISPLAY, XAUTHORITY and private D-Bus.
  cat >"$DATA/session.sh" <<EOF
#!/usr/bin/env bash
printf 'DISPLAY=%q\nXAUTHORITY=%q\nNESTED_WAYLAND=%q\nNESTED_DBUS=%q\n' \
  "\$DISPLAY" "\${XAUTHORITY:-}" "\$WAYLAND_DISPLAY" "\$DBUS_SESSION_BUS_ADDRESS" >"$DATA/session.env.tmp"
dbus-monitor --session "interface='org.freedesktop.Notifications',member='Notify'" \
  >"$EVIDENCE/notifications.log" 2>&1 &
# Unset WAYLAND_DISPLAY so GPUI takes its X11 backend: XTEST input needs X11.
# Unset TODO_SERVER_URL and point XDG_CONFIG_HOME at an empty dir, so neither the
# variable nor ~/.config/todo/server-url can lead the app to the real sync server.
env -u WAYLAND_DISPLAY -u TODO_SERVER_URL XDG_CONFIG_HOME="$DATA/appconfig" TODO_LOCAL_DB="$DATA/local.sqlite" \
  ${url:+TODO_SERVER_URL=$url} "$ROOT/target/debug/desktop" >"$DATA/app.log" 2>&1 &
echo "APP_PID=\$!" >>"$STATE"
mv "$DATA/session.env.tmp" "$DATA/session.env"
wait \$!
EOF
  chmod +x "$DATA/session.sh"
  # Private dirs for nested KWin so it never touches real ~/.config, ~/.local/state or ~/.local/share
  # (KDE Bug 528567) and keeps XDG_RUNTIME_DIR short enough for the 108-byte Unix socket limit.
  mkdir -p "$DATA/home" "$DATA/config" "$DATA/state" "$DATA/data" "$DATA/cache"
  printf '[Xwayland]\nXwaylandEisNoPrompt=true\n' >"$DATA/config/kwinrc"
  env \
    -u DBUS_SESSION_BUS_ADDRESS \
    -u WAYLAND_DISPLAY \
    -u DISPLAY \
    -u KDE_FULL_SESSION \
    -u SESSION_MANAGER \
    -u DESKTOP_SESSION \
    HOME="$DATA/home" \
    XDG_CONFIG_HOME="$DATA/config" \
    XDG_STATE_HOME="$DATA/state" \
    XDG_DATA_HOME="$DATA/data" \
    XDG_CACHE_HOME="$DATA/cache" \
    XDG_RUNTIME_DIR="$runtime_dir/run" \
    setsid dbus-run-session -- kwin_wayland --virtual --xwayland --no-lockscreen \
    --socket "wl-todo-verify-$RUN" --width "${TODO_VERIFY_WIDTH:-900}" --height "${TODO_VERIFY_HEIGHT:-700}" \
    --exit-with-session "$DATA/session.sh" >"$DATA/kwin.log" 2>&1 &
  echo "KWIN_PID=$!" >>"$STATE"

  for _ in $(seq 150); do
    if [[ -f $DATA/session.env ]] && (load_session && python3 "$HERE/xinput.py" windows | grep -q .); then
      sleep 1 # first frame
      echo "ready: run '$RUN'${url:+, scratch server $url}; evidence in $EVIDENCE"
      return
    fi
    sleep 0.2
  done
  die "app window never appeared (see $DATA/kwin.log, $DATA/app.log)"
}

cmd_doctor() {
  local bad=0
  ok() { echo "ok    $*"; }
  fail() { echo "FAIL  $*"; bad=1; }
  load_state
  alive "${KWIN_PID:-}" && ok "nested kwin pid $KWIN_PID" || fail "nested kwin is not running"
  if alive "${APP_PID:-}"; then
    local exe
    exe=$(readlink "/proc/$APP_PID/exe")
    [[ $exe == "$ROOT/target/debug/desktop" ]] && ok "app pid $APP_PID is $exe" || fail "app pid $APP_PID is $exe"
    local remote
    remote=$(tr '\0' '\n' <"/proc/$APP_PID/environ" | sed -n 's/^TODO_SERVER_URL=//p')
    [[ $remote == "${SERVER_URL:-}" ]] && ok "app syncs with: ${remote:-nothing (local-only)}" \
      || fail "app TODO_SERVER_URL=$remote is not this run's scratch server"
    local cfg
    cfg=$(tr '\0' '\n' <"/proc/$APP_PID/environ" | sed -n 's/^XDG_CONFIG_HOME=//p')
    [[ ! -e ${cfg:-$HOME/.config}/todo/server-url ]] && ok "no server-url file in ${cfg:-$HOME/.config}/todo" \
      || fail "app would read ${cfg:-$HOME/.config}/todo/server-url (the real server)"
  else
    fail "app is not running"
  fi
  local newer
  newer=$(find "$ROOT/crates/desktop/src" "$ROOT/crates/todo-core/src" "$ROOT/crates/todo-store/src" \
    -newer "$ROOT/target/debug/desktop" -name '*.rs' | head -1)
  [[ -z $newer ]] && ok "binary is newer than every source file" || fail "stale binary: $newer changed after the build; run down + up"
  (load_session && python3 "$HERE/xinput.py" windows | grep -q .) && ok "app window is mapped" || fail "no mapped app window"
  if [[ -n ${SERVER_URL:-} ]]; then
    [[ $(curl -fsS "$SERVER_URL/health" 2>/dev/null) == ok ]] && ok "scratch server $SERVER_URL healthy" \
      || fail "scratch server $SERVER_URL not healthy"
  fi
  return $bad
}

cmd_input() { load_session; python3 "$HERE/xinput.py" "$@"; sleep 0.3; }

cmd_shot() {
  [[ -n ${1:-} ]] || die "usage: verify.sh shot NAME"
  load_session
  WAYLAND_DISPLAY=$NESTED_WAYLAND DBUS_SESSION_BUS_ADDRESS=$NESTED_DBUS XDG_RUNTIME_DIR="$RUNTIME_DIR/run" \
    spectacle -b -n -f -o "$EVIDENCE/$1.png" >/dev/null 2>&1
  [[ -s $EVIDENCE/$1.png ]] || die "screenshot failed"
  echo "$EVIDENCE/$1.png"
}

cmd_tasks() {
  load_state
  sqlite3 "$DATA/local.sqlite" \
    "select json_extract(body,'$.title'), json_extract(body,'$.done'), json_extract(body,'$.deleted'),
            json_extract(body,'$.due'), json_extract(body,'$.list_id') from tasks order by updated_at"
}

cmd_sql() { load_state; sqlite3 "$DATA/local.sqlite" "$@"; }

cmd_remote() {
  load_state
  [[ -n ${SERVER_URL:-} ]] || die "run '$RUN' has no scratch server (start it with: verify.sh up --sync)"
  curl -fsS "$SERVER_URL/sync"
}

cmd_down() {
  [[ -f $STATE ]] || { echo "run '$RUN' is not up"; return; }
  source "$STATE"
  if [[ -f $DATA/local.sqlite ]]; then
    sqlite3 "$DATA/local.sqlite" .dump >"$EVIDENCE/local.sql" 2>/dev/null || true
  fi
  cp "$DATA"/*.log "$EVIDENCE/" 2>/dev/null || true
  # setsid made each started process a group leader: kill exactly those groups.
  for pid in ${KWIN_PID:-} ${SERVER_PID:-}; do
    alive "$pid" && kill -TERM -- "-$pid" 2>/dev/null || true
  done
  # Wait for every process in those groups: KWin writes its config while it exits.
  group_alive() { for pid in ${KWIN_PID:-} ${SERVER_PID:-}; do pgrep -g "$pid" >/dev/null && return 0; done; return 1; }
  for _ in $(seq 50); do group_alive || break; sleep 0.1; done
  for pid in ${KWIN_PID:-} ${SERVER_PID:-}; do
    pgrep -g "$pid" >/dev/null && kill -KILL -- "-$pid" 2>/dev/null || true
  done
  for _ in $(seq 20); do group_alive || break; sleep 0.1; done
  rm -rf "$DATA" "${RUNTIME_DIR:-}"
  echo "down: run '$RUN' stopped; evidence kept in $EVIDENCE"
}

case ${1:-} in
  up) shift; cmd_up "$@" ;;
  doctor) cmd_doctor ;;
  key | type | click | rclick | windows) cmd_input "$@" ;;
  shot) shift; cmd_shot "$@" ;;
  tasks) cmd_tasks ;;
  sql) shift; cmd_sql "$@" ;;
  remote) cmd_remote ;;
  down) cmd_down ;;
  *) die "usage: verify.sh up [--sync] | doctor | key CHORD | type TEXT | click X Y [N] | windows | shot NAME | tasks | sql SQL | remote | down" ;;
esac
