# Sync

The app keeps a full local copy and sends the whole snapshot with `PUT /sync`, then merges the answer last-write-wins, tombstones included. It syncs on launch, on return to the foreground, 1 s after an edit, every 30 s while active, and on pull-to-refresh. A failure only changes the status pill to "Offline". The server URL is typed in Settings (`id:serverURL`). Empty means local-only.

## Sub-features

- Push: a local edit reaches the server within about a second.
- Pull: an edit from another device (a list, a task, a tombstone) appears.
- The status pill: `Local only`, `Syncing…`, `Synced just now`, `Synced <n> min. ago`, `Offline`.
- Settings: the server field, and the note shown when `TODO_SERVER_URL` overrides it.

## How to get to it (user POV)

Sync is automatic. The status pill is at the bottom of the Lists screen. Settings is the gear at the top left.

## Driving it with verify-ios.sh

`up --sync` is required.

```bash
$V up --sync
# push
$V tap cell:Inbox; $V tap id:addTask; $V type id:quickAdd 'Buy milk\n'
sleep 3; $V remote | jq -c '.tasks[] | {title, done}'      # {"title":"Buy milk","done":false}
# pull: a second device writes a list and a task
source target/verify-ios/main/data/state.env
NOW=$(date -u +%Y-%m-%dT%H:%M:%S.000000Z); L=$(uuidgen | tr A-Z a-z); T=$(uuidgen | tr A-Z a-z)
curl -fsS -X PUT -H 'Content-Type: application/json' "$SERVER_URL/sync" -d "{\"lists\":[{\"id\":\"$L\",\"name\":\"Errands\",\"updated_at\":\"$NOW\",\"deleted\":false}],\"tasks\":[{\"id\":\"$T\",\"list_id\":\"$L\",\"title\":\"From phone two\",\"notes\":\"\",\"due\":null,\"priority\":\"high\",\"done\":false,\"updated_at\":\"$NOW\",\"deleted\":false}]}" >/dev/null
$V tap nav:BackButton
$V wait cell:Errands 40; $V tap cell:Errands
$V wait 'text:From phone two' 5; $V exists 'high priority'     # yes
$V shot sync-pull; $V lists
```

Proven 2026-12-07: the push of a new task and of a completed one, and the pull of a list with a high-priority task.

## Gotchas

- Give pushed rows a fresh `updated_at`. An older timestamp loses to the app's copy. That is correct behavior, not a bug.
- The pull lands on the next sync. Leaving the app and coming back (`home`, then `activate`) syncs at once.
- Pull-to-refresh is `swipe cell:Inbox down` on the Lists screen.
- The app talks to `127.0.0.1` on the Mac, because the simulator shares the host's loopback.
