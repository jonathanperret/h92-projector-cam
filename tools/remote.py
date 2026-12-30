"""Drives an app over the camera's USB link: .venv/bin/python tools/remote.py COMMAND [COMMAND ...]
The program is ../sdk/cli/h92_tools/remote.py, which this runs, or stands for when it is imported."""
import sys
import _h92
from h92_tools import remote
if __name__=='__main__': remote.main(sys.argv[1:])
else: sys.modules[__name__]=remote
