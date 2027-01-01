"""Writes data/crisp-youtube.bin: the names of the fields in which YouTube lists the ads of a video.

WebKit's network process (patch 0062) changes the last letter of these names in YouTube's answers, so that the
player finds no ads. When YouTube uses new names, change FIELDS, run this, check with trial/run-youtube.ps1, sign
the file (scripts/sign-update.ps1 -YouTubeList data/crisp-youtube.bin) and upload it to the release "youtube-ads".

Format: "CRISPYTB", 1 and the number of names (4 bytes each), the time it was made (8 bytes), the names, one per line.
Crisp takes at most 32 names of 4 to 40 letters.

Usage: python scripts/youtube-fields.py
"""
import pathlib
import struct
import time

FIELDS = ["adPlacements", "adSlots", "playerAds", "adBreakHeartbeatParams"]

assert len(FIELDS) <= 32 and all(4 <= len(f) <= 40 and f.isascii() and f.isalpha() for f in FIELDS)
out = pathlib.Path(__file__).resolve().parent.parent / "data" / "crisp-youtube.bin"
out.parent.mkdir(exist_ok=True)
out.write_bytes(b"CRISPYTB" + struct.pack("<IIQ", 1, len(FIELDS), int(time.time())) + "".join(f + "\n" for f in FIELDS).encode())
print(f"{out.name}: {len(FIELDS)} names, {out.stat().st_size} bytes")
