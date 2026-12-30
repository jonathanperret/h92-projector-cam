#!/usr/bin/env python3
"""Makes the icon of an app from a PNG file: python3 icon.py PICTURE.png ICON.565
The program is cli/h92_tools/icon.py, which this runs, or stands for when it is imported."""
import os,sys
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'cli'))
from h92_tools import icon
if __name__=='__main__': icon.main(sys.argv[1:])
else: sys.modules[__name__]=icon
