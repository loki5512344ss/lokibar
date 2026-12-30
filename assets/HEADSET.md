# headset.png

Turntable sheet of the Logitech G435 (black and neon yellow): 8 columns x 6 rows,
48 frames of 240 px, transparent background. Frame 0 is the three-quarter
product view; each next frame turns the headset 7.5 degrees counter-clockwise
seen from above.

## Source model

Logitech's own AR model from the G435 product page on logitechg.com:

- model: https://www.logitechg.com/content/dam/gaming/en/ar-models/g435/g435-black-hexa.glb
- page: https://www.logitechg.com/en-us/products/gaming-audio/g435-wireless-bluetooth-gaming-headset.981-001049.html

The model is (c) Logitech. It is published for the site's 3D/AR viewer, with no
open licence. It is not stored in this repository; only the rendered sheet is.

## Rebuild

```sh
curl -LO https://www.logitechg.com/content/dam/gaming/en/ar-models/g435/g435-black-hexa.glb
nix shell nixpkgs#blender -c blender -b --factory-startup -P assets/headset.py -- \
    g435-black-hexa.glb assets/headset.png
```

Optional arguments after the output path: frame size, frame count, columns.
`HEADSET_START` sets the yaw of frame 0 in degrees; `HEADSET_ANGLES=0,90,180`
renders only those angles, for quick checks.
