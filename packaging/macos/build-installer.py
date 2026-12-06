#!/usr/bin/env python3
"""Build the signed app's drag-to-Applications disk image without opening Finder."""

import argparse
from pathlib import Path


BACKGROUND = (
    Path(__file__).resolve().parents[2]
    / "apps/desktop-qt/resources/macos/InstallerBackground.tiff"
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("volume_name")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()

    app = args.app.resolve()
    icon = app / "Contents/Resources/Chaft.icns"
    if app.name != "Chaft.app" or not icon.is_file():
        parser.error("expected staged Chaft.app with its bundle icon")
    if not BACKGROUND.is_file():
        parser.error("missing Chaft installer artwork")

    from dmgbuild import build_dmg

    build_dmg(
        str(args.output),
        args.volume_name,
        settings={
            "format": "UDZO",
            "files": [str(app)],
            "symlinks": {"Applications": "/Applications"},
            "icon": str(icon),
            "background": str(BACKGROUND),
            "window_rect": ((120, 100), (600, 360)),
            "default_view": "icon-view",
            "grid_spacing": 80,
            "icon_size": 104,
            "text_size": 14,
            "icon_locations": {"Chaft.app": (160, 210), "Applications": (440, 210)},
        },
        lookForHiDPI=False,
        detach_retries=5,
    )


if __name__ == "__main__":
    main()
