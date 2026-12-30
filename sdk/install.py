#!/usr/bin/env python3
"""Copies apps and their data files to a memory card: python3 install.py CARD FILE...
The program is cli/h92_tools/install.py, which this runs, or stands for when it is imported."""
import os,sys
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'cli'))
from h92_tools import install
if __name__=='__main__': install.main(sys.argv[1:])
else: sys.modules[__name__]=install
