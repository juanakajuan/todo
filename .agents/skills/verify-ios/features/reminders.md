# Reminders

The app plans a local notification at 09:00 on each live, undone task's due date, with the same rules as the desktop. A task already due after 09:00 notifies at once. The first time a task has a due date, iOS asks for permission. Each (task id, due date) pair notifies once and is recorded in the `reminderLedger` default, so changing the date re-arms it. Banners also show while the app is in the foreground.

## Sub-features

- The permission prompt ("“Todo” Would Like to Send You Notifications").
- An immediate banner for a task due today after 09:00. The title is the task title; the body is "<list> · due today".
- A scheduled 09:00 trigger for future dates.
- The ledger in UserDefaults.
- Completing or deleting the task removes its pending reminder.

## How to get to it (user POV)

Give an undone task a due date (see `due-dates.md`).

## Driving it with verify-ios.sh

```bash
$V tap cell:Inbox; $V tap id:addTask; $V type id:quickAdd 'Water plants\n'
$V reveal 'cell:Water plants' trailing; $V tap button:Due; $V tap button:Today
$V wait sb:Allow 15; $V shot reminder-prompt; $V tap sb:Allow
sleep 3; $V banners         # TODO, now, Water plants, Inbox · due today
$V shot reminder-banner
$V defaults                 # reminderLedger => { "<task id>.2026-12-07" => ... }
```

Proven 2026-12-07 (after 09:00): the prompt, the banner text, and the ledger entry.

## Gotchas

- Before 09:00, a task due today schedules a 09:00 trigger instead of a banner. Report the banner journey as not verified, and check that the ledger has no entry yet.
- `simctl privacy` cannot grant notifications. Tap the real alert.
- Banners disappear after a few seconds. Run `banners` right after the action.
- A task set due while done plans nothing and asks nothing.
