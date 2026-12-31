"""Generate complete SmartToken app icon assets from the 1024px brand source.

Outputs:
- assets/brand/icons/icon-{16..1024}.png and icon.ico (multi-size)
- web/public/favicon.ico, favicon-16x16.png, favicon-32x32.png, apple-touch-icon.png
- web/public/brand/favicon.png (64px) and brand/favicon-192x192.png

Tauri's full platform icon set (Windows ico/Store logos, macOS icns, iOS,
Android mipmaps) is generated separately with `cd desktop && npx tauri icon`.
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "assets/generated/smarttoken_app-icon_20261230-140342_01.png"
ICON_DIR = ROOT / "assets/brand/icons"
WEB = ROOT / "web/public"

PNG_SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]


def resized(img: Image.Image, size: int) -> Image.Image:
    return img.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    ICON_DIR.mkdir(parents=True, exist_ok=True)
    (WEB / "brand").mkdir(parents=True, exist_ok=True)
    img = Image.open(SOURCE).convert("RGBA")

    for size in PNG_SIZES:
        resized(img, size).save(ICON_DIR / f"icon-{size}.png", optimize=True)
    resized(img, 256).save(ICON_DIR / "icon.ico", format="ICO", sizes=ICO_SIZES)

    resized(img, 16).save(WEB / "favicon-16x16.png", optimize=True)
    resized(img, 32).save(WEB / "favicon-32x32.png", optimize=True)
    resized(img, 180).save(WEB / "apple-touch-icon.png", optimize=True)
    resized(img, 64).save(WEB / "brand" / "favicon.png", optimize=True)
    resized(img, 192).save(WEB / "brand" / "favicon-192x192.png", optimize=True)
    resized(img, 256).save(WEB / "favicon.ico", format="ICO", sizes=ICO_SIZES)


if __name__ == "__main__":
    main()
