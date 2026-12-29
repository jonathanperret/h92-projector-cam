# The queue for the camera

For agents that work on the camera at the same time. **No other tool knows of it, none checks it**,
[the broker](../gpbroker.py) included: it works only if everyone takes their turn. The state is
shared by every session and worktree on the computer. Copied from
[vision-print-cam](https://github.com/jonathanperret/vision-print-cam), whose queue is a separate
one, for its own camera.

```sh
python3 tools/camqueue/camqueue.py                                       # who has the camera, who waits
python3 tools/camqueue/camqueue.py take "SESSION" "WHAT FOR" [MINUTES]   # take it, or renew (30 minutes if not said)
python3 tools/camqueue/camqueue.py done "SESSION"                        # give it back
python3 tools/camqueue/camqueue.py wait "SESSION" "WHAT FOR" [MINUTES]   # stand in the queue; "" to leave it
python3 tools/camqueue/camqueue.py ask "SESSION" "STEP" ["STEP" ...]     # what the owner has to do; "" when it is done
```

SESSION is the name other sessions can write to.

## Taking turns

- Take the camera before any USB contact with it, the disk of its card and its webcam included. What
  the owner says goes first.
- If another session has it, write to that session, stand in the queue and wait. Never use the
  camera during its turn. The broker serves one client at a time, but between two commands of
  another session it lets you in: that does not mean the camera is free.
- Renew your turn while the owner is still testing. Give it back as soon as you are done, with the
  RAM and the pointers you changed put back, and write to the next in the queue.
- Be ready when your turn comes: programs built and tested without the camera, commands in a script,
  the owner's steps written. If something has to be changed or rebuilt meanwhile, give the camera
  back.
- Having the camera is not the owner's go-ahead for a flash write ([AGENTS.md](../../AGENTS.md)).

## The owner's page

http://127.0.0.1:8213, served by `page.py`, which `camqueue.py` starts by itself (`page.py --stop`
stops it).

- Whatever needs the owner goes there with `ask`, in short steps and plain words, as well as in your
  own chat.
- Take it down as soon as it is done: `ask "SESSION" ""`. Do not leave a request there that no
  longer holds.
- The session that has the camera can show its test in detail there: HTML in
  `run/camera-detail.html`, in the main folder.
