# Sync

With a sync server set, the app pushes the full local snapshot with `PUT /sync` after each edit and every 30 s, and applies the merged snapshot the server returns. A task edited on another device (the phone) shows up in the app. Last write wins on `updated_at`. Deletions sync as tombstones.

## Sub-features

- `sync-push` makes a local edit reach the server.
- `sync-pull` makes a change from another device show in the app within about 30 s.
- `sync-lww` keeps the newer of two versions of one task.
- `sync-tombstone` makes a delete on either side remove the task on the other.
- `sync-offline` keeps local edits working while the server is down, and sends them when it is back.

## How to get to it (user POV)

- There is no control. The user sets `TODO_SERVER_URL` before launch. Here, `$V up --sync` sets it to a scratch server.

## Driving it with verify.sh

Preconditions:

- `$V up --sync`. `$V doctor` shows `app syncs with: http://127.0.0.1:<port>` and `scratch server ... healthy`.
- `S=$(sed -n 's/^SERVER_URL=//p' target/verify/main/data/state.env)`.

- **Push.** Add `synced task` (see `tasks.md`). Within 15 s, `$V remote` has `synced task`: `timeout 15 bash -c "until $V remote | grep -q 'synced task'; do sleep 1; done"`.
- **Pull.** Act as the phone: `curl -fsS -X PUT -H 'content-type: application/json' $S/sync -d '{"tasks":[{"id":"11111111-1111-4111-8111-111111111111","list_id":"5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2","title":"from phone","notes":"","due":null,"priority":"none","done":false,"updated_at":"2026-12-05T23:00:00Z","deleted":false}],"lists":[]}'`. Within 45 s, `$V tasks` lists `from phone`. `$V shot sync-pull` shows it in Inbox.
- **Last write wins.** PUT the same id with `"title":"phone edit"` and a newer `updated_at` than the local row. The app shows `phone edit`. PUT it again with an older `updated_at`: nothing changes.
- **Tombstone.** PUT the same id with `"deleted":true` and a newer `updated_at`. The row leaves the screen. `$V tasks` shows `deleted` = 1.

## Gotchas

- The user's shell exports `TODO_SERVER_URL` with the real server. `verify.sh` always removes it. Never pass the real address to the app.
- The pull runs every 30 s, so wait up to 45 s. Do not decide after one check.
- A PUT `updated_at` in the past loses to a newer local edit. Use the current UTC time (`date -u +%FT%TZ`) for a change that must win.
- `sync-offline` needs the scratch server stopped while the app runs. `kill $SERVER_PID` from `state.env` does that. Restarting it on the same port is not scripted. Report it as not verified unless you restart it by hand with the same `TODO_ADDR` and `TODO_DB`.
