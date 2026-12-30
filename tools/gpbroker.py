"""The broker, the one program that runs as root: sudo .venv/bin/python tools/gpbroker.py [--allow-flash-write]
The program is ../sdk/cli/h92_tools/gpbroker.py, which this runs, or stands for when it is imported."""
import sys
import _h92
from h92_tools import gpbroker
if __name__=='__main__': gpbroker.main(sys.argv[1:])
else: sys.modules[__name__]=gpbroker
