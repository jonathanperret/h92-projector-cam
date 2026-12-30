"""Runs an app on the camera: python3 tools/run_app.py APP.elf [--look], or --download-mode
The program is ../sdk/cli/h92_tools/run_app.py, which this runs, or stands for when it is imported."""
import sys
import _h92
from h92_tools import run_app
if __name__=='__main__': run_app.main(sys.argv[1:])
else: sys.modules[__name__]=run_app
