---
name: watch-photos
description: Watch the owner's Downloads folder for new photos airdropped from their phone, add the ones about the H92 camera to photos/ and tell the other sessions on this project. Use when the owner asks to watch for photos, or to start, restart or resume the photo watch.
---

# Watch for photos

1. Start the watch with the Monitor tool, `timeout_ms` 1800000, from the main folder:

   ```bash
   exec python3 -u .claude/skills/watch-photos/watch.py
   ```

   It prints `NEW <path> <bytes>` once for each finished file, and `ERROR ...` for a problem. The
   photos already reported are listed in `run/photos-seen.json` (not in git), so a new session is
   told of what arrived while nothing was watching. Without that list, it starts from the files
   present. Only one watch runs at a time: if it says that another has the lock, tell the owner.
2. Start it again at each expiry, for as long as the owner wants the watch. It stops with the
   session.

## For each new file

- Look at it: `sips -Z 1600 -s format jpeg <path> --out <scratchpad>/<name>.jpg`, then Read that.
- **About the H92** (its board, case, screen, box, a test on the bench): add it, under a name that
  says what it shows.

  ```bash
  .claude/skills/watch-photos/add.sh ~/Downloads/IMG_1234.HEIC short-description
  ```

  This writes `photos/short-description.jpg`, at most 2400 px, without the GPS position, and never
  replaces a file. Commit that file alone, and do not push. The original stays in Downloads.
- **Not about the H92**: leave it, and do not describe it to other sessions.
- **In doubt**, or a video about the H92: do not add it. Ask the owner, with PushNotification too.
  The owner's K27 and vision-print-cam cameras are look-alikes: the H92's board is marked
  `XNO-P84-H92-MAIN`.

## Tell the other sessions

ListAgents does not show folders. The sessions on this project are those whose `cwd`, in
`~/.claude/sessions/*.json`, is this folder or one of its worktrees. Send each, with SendMessage,
the full path, when the photo was taken and what it shows, and say that no reply is needed: they
decide whether to look. Do not write to the sessions of other projects.
