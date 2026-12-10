# Lists

The Lists screen shows Today (a virtual view of every task due today or earlier, with a calendar icon of today's day number), Inbox, then the user's lists by name with their open counts. The user creates a list with `+`, renames it from the long-press menu, and deletes it (and its tasks) with a trailing swipe and a confirmation. Inbox can be neither renamed nor deleted.

## Sub-features

- Create: `id:addList` opens the "New List" alert, with `field:Name` and `button:Create`.
- Open: tap the row. The task list's large title is the list name.
- Rename: long-press the row, tap `Rename`, edit `field:Name`, then tap `button:Rename`.
- Delete: `reveal` trailing, `Delete`, then `Delete List and Tasks`. The list and its tasks become tombstones. If the list is open, its task list closes.

## How to get to it (user POV)

The app opens on Today; Back reaches this screen, titled "Lists".

## Driving it with verify-ios.sh

```bash
$V tap id:addList; $V type field:Name Groceries; $V tap button:Create
$V wait cell:Groceries 5
$V longpress cell:Groceries; $V tap button:Rename
$V clear field:Name; $V type field:Name Food; $V tap button:Rename
$V wait cell:Food 5; $V shot list-renamed
$V reveal cell:Food trailing; $V tap button:Delete; $V tap 'button:Delete List and Tasks'
$V gone cell:Food 5
$V lists            # Food|1|<id>   (deleted = 1)
```

Proven 2026-12-07: create, rename, delete, and the tombstone in the store.

## Gotchas

- A 1 s long-press opens the list instead of the menu. `longpress` defaults to 1.5 s.
- Both the menu item and the alert's confirm button are labeled `Rename`. The second `tap button:Rename` hits the alert's.
- `cell:` rows report an empty label. Query them by the text they contain.
