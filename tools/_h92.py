"""For the scripts beside it: makes the package h92_tools (../sdk/cli) importable, and gives the broker its socket in this folder's
repository, where GPBROKER_SOCK names no other."""
import os,sys
TOP=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0,TOP+'/sdk/cli')
os.environ['GPBROKER_SOCK']=os.environ.get('GPBROKER_SOCK') or TOP+'/gpbroker.sock'
from h92_tools import gpbroker
gpbroker.START='sudo .venv/bin/python tools/gpbroker.py'
