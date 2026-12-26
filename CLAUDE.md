# Omarcity

An isometric city builder in Rust and raylib: the depth of the old SimCity, the restraint of
Omarchy. All art is generated in code. Read PLAN.md for the roadmap and what comes next.

## What we like

Decisions and taste, so we do not have to rediscover them. Add to this when Vlad approves or
rejects something, with the reason.

**Decided**
- Isometric like OpenTTD. Flat top-down was rejected as boring.
- Minimal like Omarchy: thin bar, single-key tools, no windows or toolbars.
- No electricity or water systems. Roads, traffic and land value carry the depth.
- Art is generated, never shipped as image files. AI-generated images are out too.
- Players can make their own buildings and styles with text files.

**Art style** (approved after part 1: "looks good")
- Sun from the left, dark right-hand walls, short hard shadows, a few clear light steps.
- Warm brick and plaster against green in Classic. Cool walls and lit windows in Tokyo Night.

**Learned from playing**
- The first city Vlad played was boring: it stalled at 330 people, lost money without saying why,
  and never changed its look. Growth must be visible, explained, and lead to new buildings within
  the first few minutes.
- Balance against real, loosely built towns, not only packed grids. The `replay` test in
  `demo.rs` continues a copy of any save.

**Wanted next** (planned as part 3)
- More buildings: government, theaters, parks.
- Services: schools, fire and police stations. Airports, and cities that connect to each other.

## Commands

Rust comes from mise. If `cargo` is not on the PATH, prefix with `mise exec --`.

```sh
cargo run --release                                    # continue your city, or start one
cargo run --release -- --demo                          # a ready-made town, never saved
cargo run --release -- --sandbox                       # every building, endless money, never saved
cargo run --release -- --demo --days 1080 --shot shots/later.png   # picture after three years
cargo test -p omarcity-sim balance -- --ignored --nocapture       # table for tuning the economy
cargo run -- --preview                                 # every building, reloads files on save
cargo run -- --demo --zoom 2 --shot shots/town.png     # picture without opening a window
cargo run --release -- --demo --time 4                 # report frame times
cargo test && cargo clippy --all-targets && cargo fmt
```

After changing art or drawing, take a `--shot` and look at it. Tests cannot judge looks.

## Conventions

- `crates/sim` has no dependencies and no graphics. Change the city only through `City::apply`;
  a refused command must change nothing.
- `crates/art` turns text into pixels and never touches raylib or the city.
- Only `crates/game` uses raylib. Build a list of `Item`s, then paint it.
- Space: one tile is 32 × 32 units, `z` is up, screen is `(x - y, (x + y) / 2 - z)`. One unit is
  one pixel along each axis.
- Buildings are cut into one sprite per tile, so drawing back to front is always right. Do not
  add special sorting for large buildings.
- Everything random comes from a seed. The same seed gives the same map and the same building.
- Sprites start on even pixels with even sizes, or gaps open at half zoom.
- Recipes and styles may come from strangers: data only, unknown fields refused, every number
  limited, mistakes explained and never a crash.
- Names over comments. Comments say why. Clippy stays clean.

## How the city works

- Two tiles from a road is close enough to build. Zoned land fills in by itself.
- Demand: people want jobs, shops want people, industry wants people and also sells elsewhere.
  Taxes above 7% push all demand down. All of it is in `crates/sim/src/growth.rs`.
- Density has three levels. It comes from how tall a recipe is, never from what the recipe claims,
  so shared recipes cannot break the economy.
- Aim of the balance: money is tight in the first year, comfortable by year three, and the city
  still grows after ten. Run the balance table after touching any number.
- The save is `~/.local/share/omarcity/city.txt`, plain text with a version number. When the format
  changes, raise `VERSION` in `save.rs` and keep reading the old ones. Loading trusts nothing.
- Never point tests or experiments at the real save. Set `XDG_DATA_HOME` to a temporary folder.

## Traffic and bridges

- Traffic (`crates/game/src/traffic.rs`) is only for show. It follows the size of the city, keeps to
  the right, queues and waits at crossings. The simulation does not know about it yet.
- A vehicle is drawn after the tile under its front, or the ground there would cover it.
- Bridges have no size of their own: `bridge_at` works it out from the map. Up to 2 tiles are flat,
  3 to 6 get an arch, 7 or more become a suspension bridge.
- A bridge is two sprites per tile, one behind the traffic and one in front of it.

## Adding a building

Add `buildings/<name>.toml` (built in) or `~/.config/omarcity/buildings/<name>.toml` (personal).
Start from `buildings/cottage.toml`. Keep the preview open and save to see changes.

- `shape`: box, gable, hip, pyramid, shed, cylinder, cone, dome, tree, pine
- `at`, `size`: place on the lot, 32 units per tile. `inset` shrinks, negative overhangs.
- `id` and `on`: stand one part on top of another. Without `size` it fills the part below.
- `height` in units or `floors`, either one number or `[low, high]`
- `material`, `top`, `wall`: see `MATERIALS` in `crates/art/src/style.rs`
- `windows`: none, grid, sparse, bands, tall, shopfront. `door`: left, right
- Variation: `chance`, `pick` (one of a group), `repeat = { count, step }`

## raylib bindings

raylib's Rust crate normally needs libclang to build. We keep its generated bindings in
`vendor/raylib_bindings.rs` instead (Linux x86_64). After upgrading raylib, remove the
`nobindgen` line from `crates/game/Cargo.toml`, build once with libclang installed, copy
`target/debug/build/raylib-sys/*/out/bindings.rs` over the vendored file, and restore the line.
Do not enable the crate's `wayland` feature: it wants a system GLFW. `GLFW_BUILD_WAYLAND` is enough.
