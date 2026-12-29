"""Writes one word to the camera's RAM (FD2A), reads it back, puts the old one back. Disk mode, patched firmware, broker running.
The word is the reserved exception vector at 0x14: a `b .` that the processor never runs. Does not touch the flash."""
from gpmem import Cam
A,OLD,NEW=0x14,bytes.fromhex('feffffea'),bytes.fromhex('78563412')
c=Cam(); near=c.read(0,0x40)
assert near[A:A+4]==OLD,f'unexpected content {near[A:A+4].hex()}: nothing written'
try:
    c.write_word(A,NEW); got=c.read(0,0x40); print('written',NEW.hex(),'read back',got[A:A+4].hex())
    assert got==near[:A]+NEW+near[A+4:],'wrong word, or its neighbours changed'
finally: c.write_word(A,OLD)
assert c.read(0,0x40)==near; print('old word back, PASS'); c.c.close()
