#!/usr/bin/env python3
"""Print a line for each new photo or video in ~/Downloads. See SKILL.md."""
import fcntl
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
DOWNLOADS = os.path.expanduser("~/Downloads")
TYPES = (".heic", ".heif", ".jpg", ".jpeg", ".png", ".dng", ".webp", ".mov", ".mp4")


def main_folder():
    """The main folder of the repository, from a worktree too."""
    git = ["git", "-C", HERE, "rev-parse", "--path-format=absolute", "--git-common-dir"]
    return os.path.dirname(subprocess.check_output(git, text=True).strip())


def listing():
    files = {}
    for entry in os.scandir(DOWNLOADS):
        if entry.name.lower().endswith(TYPES) and not entry.name.startswith("."):
            try:
                stat = entry.stat()
            except OSError:  # renamed or deleted meanwhile
                continue
            files[entry.name] = [stat.st_size, stat.st_mtime]
    return files


def save(seen, path):
    with open(path + ".new", "w") as f:
        json.dump(seen, f)
    os.replace(path + ".new", path)


run = os.path.join(main_folder(), "run")
os.makedirs(run, exist_ok=True)
seen_path = os.path.join(run, "photos-seen.json")
lock = open(os.path.join(run, "photos-watch.lock"), "w")
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except BlockingIOError:
    sys.exit(print("ERROR another photo watch has the lock"))

if os.path.exists(seen_path):
    with open(seen_path) as f:
        seen = json.load(f)
else:
    seen = listing()
    save(seen, seen_path)

previous = {}
while True:
    try:
        current = listing()
        for name, state in sorted(current.items()):
            # Unchanged for a second: the transfer is over.
            if seen.get(name) != state and previous.get(name) == state and state[0] > 0:
                print("NEW", os.path.join(DOWNLOADS, name), state[0], flush=True)
                seen[name] = state
                save(seen, seen_path)
        previous = current
    except OSError as error:
        print("ERROR", error, flush=True)
        time.sleep(30)
    time.sleep(1)
