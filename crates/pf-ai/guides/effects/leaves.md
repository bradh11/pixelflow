# Autumn Leaves

Warm autumn leaves flutter down a matrix, build a pile from the bottom, and blow away when full, then start again.

## What it draws

On a matrix or narrow pillar, individual red, orange, gold, and brown leaves tumble down and settle. The pile rises until it reaches its chosen height, holds for half a second, then a gust lifts and scatters the leaves off one side. There is a short empty pause before the cycle repeats. Everything between leaves is clear for a layer below.

On a tree the pile climbs from the wide base toward the tip, then scatters around the cone. On a string or arch there is only one row: flecks appear along the run, without a readable falling pile. On the whole house the leaves occupy a single grid across the layout, so gaps between props hide some of the fall. Prefer separate effects on each pillar or matrix for a clear pile on every prop.

## Settings

- `fillTime`: seconds from empty to full, including the first leaves falling. 12 gives time to watch a pile grow; 4 makes a quick seasonal accent.
- `blowTime`: seconds for the gust to clear the pile. 2 to 4 lets the leaves lift and tumble visibly.
- `pileHeight`: percent of the prop to fill before the gust. 100 fills the pillar; 30 makes a low heap at its foot.
- `size`: leaf size in pixels. 2 to 3 suits a 12-column pillar; 4 to 6 reveals lobes and stems on larger panels. A one-pixel leaf reads as a fleck.
- `speed`: trips down the prop per second. It changes the time in the air; the pile still becomes full at the chosen fill time.
- `flutter`: sideways sway while falling, from 0 (straight down) to 1 (broad flutter).
- `wind`: `left` or `right`, the side the full pile blows toward.
- `usePalette`: use the palette instead of the built-in autumn colors. Off gives a seasonal look even with a white palette.

## When to use it

Use it on pillar matrices for autumn or Thanksgiving, or as a quiet instrumental scene. A dim amber `on` below it gives a warm background. Mirror the wind direction on a pair of pillars to blow both heaps outward. Give it at least one full cycle: the defaults take 16.25 seconds including the pause. A shorter effect ends mid-cycle. It does not follow the beat or flash.

## Looks

```look
{"name": "Autumn leaves filling a pillar", "suits": ["matrix"],
 "note": "Small warm leaves settle up the pillar, then a gust carries the full pile right.",
 "effect": {"kind": "leaves", "settings": {"fillTime": 12, "size": 2, "pileHeight": 100}}}
```

```look
{"name": "A low golden heap", "suits": ["matrix", "tree"],
 "note": "Gold and orange leaves collect near the base, then drift away to the left.",
 "effect": {"kind": "leaves", "settings": {"fillTime": 6, "pileHeight": 30, "wind": "left", "usePalette": true}, "colors": ["#ffb300", "#ff5d08"]}}
```
