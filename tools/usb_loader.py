"""The computer's half of the H92 SDK's own loader, to import: ../sdk/cli/h92_tools/usb_loader.py."""
import sys
import _h92
from h92_tools import usb_loader
sys.modules[__name__]=usb_loader
