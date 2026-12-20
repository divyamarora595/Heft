<p align="center"><img src="docs/logo.svg" width="64" alt=""></p>

<h1 align="center">Heft</h1>

<p align="center">Find the icons in a set whose stroke is heavier or lighter than the rest, measured from pixels.</p>

<p align="center"><img src="docs/report.png" width="880" alt="Heft report: 200 Lucide icons pile up at 1.98 px, six Heroicons and one hand-edited bell sit apart at 1.48 and 1.73 px"></p>

Products mix icons from several sets, and the sets disagree on weight. Lucide draws at 2 px, Heroicons at 1.5 px, and a hand-edited icon drifts somewhere between. Reviewers catch it by eye, when they catch it. Linters like svglint read the markup, so they miss an icon whose stroke was outlined into a filled path, or a glyph in an icon font.

Heft draws every icon as pixels, finds the centre line of each stroke, measures its width there, and flags any icon more than 10% from the median of the set.

```
$ heft examples/mixed
28 icons, median stroke 1.98 px at 24, tolerance 10%
  1.48    -25%  ink 11.4%  heroicons-arrow-down-left.svg  flagged
  1.48    -25%  ink 16.8%  heroicons-h2.svg  flagged
  1.48    -25%  ink 21.4%  heroicons-receipt-percent.svg  flagged
  1.73    -13%  ink 18.6%  bell-hand-edited-1.75px.svg  flagged
4 flagged
```

[`examples/mixed`](examples/mixed) is 24 Lucide icons, 3 Heroicons and one Lucide bell redrawn at 1.75 px. Try it after installing.

Exit code 1 when anything is flagged, so it can fail a CI step.

## Install

```
cargo install --git https://github.com/divyamarora595/build-day-11
```

One binary, no system libraries. SVG rendering is done by resvg.

## Use

```
heft icons/                       # a folder of SVG or PNG files, searched recursively
heft icons/ vendor/heroicons/     # several folders judged as one set
heft MyIcons.ttf                  # every glyph in an icon font
heft --tolerance 5 --all icons/   # tighter, and list every icon
heft --html report.html icons/    # the report page shown above
heft --json weights.json icons/   # every measurement, for your own checks
```

Strokes are reported in pixels at a 24 px icon size, whatever the source size, so sets drawn on different grids can be compared.

## Results

All numbers come from the two scripts in [`bench/`](bench), run on the npm packages `lucide-static` 1.94, `@tabler/icons` 3.60, `heroicons` 2 and `@phosphor-icons/core` 2.1. Raw results are in [`bench/real.json`](bench/real.json) and [`bench/planted.json`](bench/planted.json).

**Whole real sets.** A consistent set should come back nearly clean.

| Set | Icons | Median stroke | Flagged | Time |
|---|---:|---:|---:|---:|
| Lucide | 2,516 | 1.98 | 0 | 28.5 s |
| Tabler outline | 5,691 | 1.98 | 14 | 62.8 s |
| Heroicons outline | 322 | 1.48 | 1 | 2.8 s |
| Phosphor regular | 1,504 | 1.48 | 0 | 12.6 s |

The 14 Tabler flags are real visual weight, not markup errors: the `percentage-*` icons fill a pie wedge solid, and `password` and `brand-blackberry` pack strokes so close they merge. The Heroicons flag is `bold`, which is meant to look heavy. Icons made only of dots, such as `ellipsis`, have no centre line, so Heft names them and leaves them out.

**Real mixes.** 12 icons from a second set dropped into 200 from the first.

| Mix | Mixed-in icons caught | False flags |
|---|---:|---:|
| 200 Lucide + 12 Heroicons | 12 of 12 | 0 of 199 |
| 200 Lucide + 12 Phosphor | 12 of 12 | 0 of 200 |
| 200 Heroicons + 12 Lucide | 12 of 12 | 1 of 200 |
| 200 Lucide + 12 Tabler | 0 of 12 | 0 of 199 |

Lucide and Tabler both draw at 2 px, so mixing them should not flag anything, and it doesn't.

**Planted strokes.** 20 Lucide icons redrawn at a wrong stroke, hidden among 200 at 2 px, then measured as SVG and as 24 px and 16 px PNG exports.

| Planted stroke | Off by | SVG caught | SVG false flags | PNG 24 px caught | PNG 16 px false flags |
|---:|---:|---:|---:|---:|---:|
| 1.5 | 25% | 20 of 20 | 0 of 199 | 20 of 20 | 69 of 200 |
| 1.75 | 12.5% | 20 of 20 | 0 of 200 | 3 of 20 | 70 of 200 |
| 1.85 | 7.5% | 0 of 20 | 0 of 199 | 1 of 20 | 64 of 200 |
| 2.15 | 7.5% | 0 of 20 | 0 of 199 | 1 of 20 | 73 of 200 |
| 2.25 | 12.5% | 20 of 20 | 0 of 198 | 1 of 20 | 68 of 200 |
| 2.5 | 25% | 19 of 20 | 0 of 200 | 20 of 20 | 56 of 200 |

From vectors, Heft catches every icon that is more than the 10% tolerance off, with no false flags across 1,195 real icons. Planted strokes 7.5% off sit inside the tolerance and are left alone, as they should be. The measurement itself is tight: across all 2,516 Lucide icons, the 1st to 99th percentile spans 1.90 to 1.98 px, and `--tolerance 5` flags only 10 of them.

**Small PNGs are the weak spot.** At 24 px, a 25% error is still caught, but 12.5% is not. At 16 px, the pixel grid moves each stroke by up to a pixel, and about a third of correct icons get flagged. Measure SVGs, or PNGs exported at 48 px or more.

## How it works

1. Each icon is rendered at 576 px across its frame (24x for a 24 px icon), and small PNGs are upsampled bilinearly, so antialiased edges turn into sub-pixel edges.
2. An exact Euclidean distance transform gives every ink pixel its distance to the nearest empty pixel.
3. Zhang-Suen thinning reduces strokes to a one-pixel centre line.
4. Along that line, the distance is half the stroke width. Centre-line pixels near a junction or an end are skipped, because width bulges at joins and shrinks at round caps, and the median of the rest is the stroke.
5. Each icon is compared with the median of the whole set.

Ink weight, the share of the icon square covered, is reported next to the stroke for each icon but never flagged on its own: a calendar should carry more ink than a dot.

## Tests

`cargo test` checks the distance transform against brute force, measures straight lines from 1 to 3 px within 0.1 px, measures circles, checkmarks, crosses and grids with joins within 0.12 px, and checks that one 1.5 px icon among 2 px icons is the only one flagged.

## Limits

- Filled icon styles have no stroke, so Heft reports the thickness of their shapes instead, which is less meaningful.
- Small raster exports measure poorly, as above.
- The median is the reference, so a set where half the icons are wrong has no right answer to compare with.

MIT licence.
