# Omarcity

An isometric city builder in Rust and raylib: the depth of the old SimCity, the restraint of
Omarchy. All art is generated in code. Read PLAN.md for the roadmap and what comes next.

## What we like

Decisions and taste, so we do not have to rediscover them. Add to this when Vlad approves or
rejects something, with the reason.

**Decided**
- Isometric like OpenTTD. Flat top-down was rejected as boring.
- Toolbar, windows and a status bar, laid out and behaving like OpenTTD's. This replaced "no windows or
  toolbars" once there were too many buildings for keys alone.
- The statistics are one window with tabs, not one window each. Asked for by Vlad.
- They look like Omarchy: flat, thin borders, colours of the style, no bevels. Every button has a key.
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
- A year lasts 144 seconds at normal speed. Vlad found 72 too short, above all for disasters. Before changing
  it, run `cargo test --release -p omarcity-sim first_goals -- --ignored --nocapture`: a new town should have
  150 people within half a minute.
- A new city joined the old region, and its advice asked for a road to a forgotten city that was in debt
  and could not build its half. Starting a city must offer a fresh map of its own or a place next to the
  last city. Edges to a neighbour show signs where a road connects.
- Debt is answered with a bank, not with looser rules: the mayor borrows and pays back. Vlad: "it gives more
  economics to the game".
- Balance against real, loosely built towns, not only packed grids. The `replay` test in
  `demo.rs` continues a copy of any save.

**Wanted next** (planned as part 3)
- GitHub and macOS are done. Tests and packages on GitHub's build machines can wait, Vlad said. Then transport like in Transport Tycoon: road types, buses, railways, ships and
  ports, airports. That needs planning first: "it is different economics".
- Hills that players can use as they are or shape themselves, and tunnels. The design is at the end of
  PLAN.md. All built.

## Commands

Rust comes from mise, and on macOS also cmake. If `cargo` is not on the PATH, prefix with `mise exec --`.

```sh
cargo run --release                                    # the title screen
cargo run --release -- --continue                      # straight into the last city, or start one
cargo run --release -- --region --shot shots/region.png   # picture of all your cities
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
- `crates/sound` calculates every sound as samples. No dependencies, no sound files.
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
- Saves are `~/.local/share/omarcity/city*.txt`, one per city, plain text with a version number. When the format
  changes, raise `VERSION` in `save.rs` and keep reading the old ones. Loading trusts nothing.
- Never point tests or experiments at the real saves. Set `XDG_DATA_HOME` to a temporary folder.

## Services

- All rules and prices are in `crates/sim/src/service.rs`. People expect fire (300), police (500),
  school (700) and hospital (1,500), each at that size of the city.
- A place that misses one is less attractive and never gets a tower. Low coverage also lowers the
  demand for homes, but only to -0.1: a city without services stops growing, it does not collapse.
- A recipe becomes a station with `service = "fire"` (or police, school, hospital, government,
  culture) in a civic building. Reach, price and upkeep belong to the game, not to the recipe.
- No red cross on hospitals: the emblem is legally protected. Ours is blue.
- `--place 4 --shot x.png` pictures the area a station covers. `OMARCITY_STATIONS=2` makes the
  `replay` test buy stations first.

## City life

- Rules are in `crates/sim/src/life.rs`, fires in `fire.rs`. All but the fires follows from the map, so it is
  never saved. It is kept in `City::life` and worked out again by `refresh` when `stale` is set: whatever
  changes what stands on the map must set it. The game refreshes once per frame, `tick` once per day.
- Half the residents drive to the nearest work and a fifth to the nearest shops, in six waves that avoid
  roads already full. Without the waves a second road would not help against a jam.
- `appeal` combines all of it, and land value is made from `appeal`. Taxes are 0.6 to 1.4 of the normal
  rate by land value.
- Jams lower demand at most to -0.1, like missing services: a jammed city stops growing, it does not collapse.
- Public buildings never burn. A city of 7,000 has about three fires a year, and loses most that no station reaches.
- After touching a number run `cargo test -p omarcity-sim life_balance -- --ignored --nocapture`, and
  `replay` on a copy of a large save.
- `o` goes through the map views (`crates/game/src/view.rs`), `--view traffic --shot x.png` pictures one.

## Government and culture

- Rules are in `crates/sim/src/growth.rs`. Only government changes which taxes people accept. Culture
  brings visitors who shop, nothing more. Above the accepted rate demand falls for everything.
- Vlad's second city went into debt at 900 people: two stations of each kind cost more than it paid, the
  advice said to raise taxes, and people left. Advice (`advice.rs`) never suggests taxes above the accepted
  rate. When money runs short it names the largest cost instead. At 7% such a city grows into its stations.
- Each government building makes people accept 1% more, one for every 1,000 people, at most three.
- Culture has 10 seats per tile and level. Visitors shop like residents do, and there are never more
  than an eighth as many as residents. Small numbers matter here: three times as many seats made cities
  57% larger instead of 27%. After changing them run
  `cargo test -p omarcity-sim culture_balance -- --ignored --nocapture`.
- `OMARCITY_BUILD=stadium,theater` makes the `replay` test build those first.
- Keys: 4 to 7 services, 8 government, 9 culture, k landmarks, 0 parks. Pressing again shows the next design.

## Roads

- Three sizes, in `crates/sim/src/road.rs`: street, avenue, highway. `Command::Road` also widens a smaller road
  where it lies. It never narrows one, so a street dragged across an avenue leaves it alone.
- `City::traffic` is how full a road is for its own size, so 1 is a jam on any of them.
- Drivers take the quickest way, and highways are twice as quick. Homes dislike highways nearby.
- Aim: widening the jammed roads pays for itself, avenues everywhere cost more than they bring, highways
  everywhere ruin a city. Check with
  `cargo test --release -p omarcity-sim road_and_landmark -- --ignored --nocapture`.
- The road button opens a window like those for buildings (`Shelf::Roads`), with a street in hand at once.
  `r` goes through the sizes. Vlad preferred this to one button for each size.
- `RoadTile` in `crates/art` knows the size of the roads it joins, so a wide road narrows towards a small one.
- The cars use both lanes of wide roads (`LANES` in `traffic.rs`), and one where a street or a tunnel begins.
  They change lanes only on straight roads. Two cars may drive side by side only if both stay in their lane.

## Bank

- Rules are in `crates/sim/src/bank.rs`. One loan at a time, raised in steps of 1,000 with `}` and paid back with `{`
  or the buttons on the Money tab. `Command::Borrow` and `Command::Repay` go through `City::apply` like the rest.
- The bank lends a year of taxes, but never less than 10,000, so no city is stuck for good. 3% a year on what is
  owed, paid back over 5 years. Vlad found 5% too high. Borrowing more starts the 5 years again.
- The monthly payment is `Stats::loan`, part of the balance. If it cannot be paid, money goes below zero, as with upkeep.
- A city in debt may still bulldoze, into negative money. Nothing else is allowed.

## Landmarks

- Rules are in `crates/sim/src/landmark.rs`: one of each per city, earned by how it is run (`Wish`), then paid
  for. Once built it stays, whatever happens to the city.
- They raise land value within 14 tiles. Several close together do not add up.
- A recipe becomes one with `landmark = "opera"` in a civic building: lighthouse, observatory, palm_house,
  opera, trade_hall, tv_tower, memorial. It only gives the looks. The rest belongs to the game.
- Invented ones, not famous real buildings.
- A sandbox calls `grant_landmarks`, but the lighthouse still needs water and the observatory a hill.
- The ignored test `landmark_town` in `demo.rs` writes a town with all of them and every road, for pictures.

## Disasters

- Rules are in `crates/sim/src/disaster.rs`. Any city from 1,000 people, at random, but never within 10 years
  of the last one or of its founding. Decided by Vlad, and there is no switch.
- Always 60 days of warning, at most about 5% of the people and jobs, and the zones stay. After changing a
  number run `cargo test --release -p omarcity-sim disaster_balance -- --ignored --nocapture`: cities should
  recover within a year.
- Drought makes fires break out and spread more (`DRY`, used in `fire.rs`). A flood covers land at height 0
  near water, and raised land stops it like a dike. Nothing helps against a tornado.
- Floods break roads on land, tornados also bridges, at most a twentieth of all (`MOST_BROKEN`). Vlad wants this:
  buildings come back by themselves, so roads are what the player rebuilds, for half the price.
- A tornado wanders (`Disaster::path`), and hits everything once, on the day it is closest. Rolling every day broke
  roads after it had passed, which Vlad noticed at once.
- A shadow that covers several tiles is laid on each tile (`draw_storm_shadow`), or the land in front hides it.
- `City::ruin` is the rubble left on a tile. Whatever is built there clears it (`set_cover`).
- Vlad found the first tornado, a smooth striped cone, very ugly. Anything new on the map must be made of
  `Solid`s through `Scene`, with the same light as the buildings.
- Public buildings are never lost. They close for repairs, so ask `is_open` before counting what one does.
- `--demo --disaster flood --days 85 --shot x.png` pictures one. The camera goes there by itself.

## Sound

- `Sound` in `crates/sound` is the list, `Sound::samples` how each is made. No music for now.
- The game says what happened with `hear`, and `speaker.rs` plays it. Each sound is heard once per frame, however
  many tiles changed. Pictures, `--time` and computers without sound hardware stay silent.
- `Background` is what repeats: traffic, birds, water, industry and the storm of a tornado. `Game::surroundings`
  says how loud each is, from what is on screen. The storm is never silent while a tornado is there.
- Keep sounds above 150 Hz and longer than a blink. Vlad missed the first thunder, which was too deep for small
  speakers, and found the first sounds too short.
- `q` mutes. `settings.txt` beside the saves remembers it (`settings.rs`).
- `--sounds FOLDER` writes them all as files. Claude cannot hear them: ask Vlad to judge.

## Regions

- A player has any number of regions, each of up to 3 x 3 cities (`REGION`). Rules are in `crates/sim/src/neighbour.rs`,
  files in `store.rs` (`Regions`), the region screen in `overview.rs`. Each save knows its region and place; older
  saves lie in region 1 and get a free place.
- A new city starts on a fresh map, in the first region without a city, or next door: beside the city played last
  (`Regions::next_door`). `--new` and `--next-door` do the same from the command line.
- `,` and `.` on the region screen go through the regions, and one empty one after them to start a city in.
- Two cities connect only through the sign on their shared edge (`City::sign`): a road has to leave the map exactly
  there in both cities, and reach a building. The first city to meet the other picks the place: where a road of
  either already leaves the edge, so old connections keep working, or else free land near the middle. The other
  one takes it over when it meets it, and the neighbour's place always wins. Both save it as a `sign` line.
- A short piece of highway is laid under the sign on free land, for free, and cannot be bulldozed (`Refused::Border`).
  The gantry over it (`crates/art/src/sign.rs`) is light while waiting, and in the accent colour once linked.
- A connected neighbour adds what it lacks to demand here, and pays trade by the size of the smaller
  city. It never lowers demand, so connecting is never a mistake.
- Only the open city lives. The others wait and are seen as they were last left.
- A new city is not written until something is built, so looking at free land leaves no files.
- All saves stay in one folder, whatever region they belong to: deleting it must be all it takes to start afresh.

## Buttons and windows

- `toolbar.rs` places the buttons and `window.rs` the windows. `game/windows.rs` decides what is open,
  what a click does and what is in them. `panel.rs` draws the statistics. `advice.rs` says what the
  city needs. Positions are plain functions, so tests can click without a window.
- Icons are drawn in `crates/art/src/icon.rs`: things in the city as small scenes, the rest as signs.
- The map lies between the two bars. Anything over the map must be part of `on_interface`, or clicks
  fall through it.
- `Game::windows` is ordered from back to front, with at most one window of each kind.
- `--open 9 --mouse 600x200 --shot x.png` pictures a window with the mouse on it. `--click 400x450`
  clicks first, and may be repeated.

## Title screen

- Asked for by Vlad: on macOS nobody starts a game from the terminal, so everything a player needs is on it:
  continue, new city, your cities, sandbox, building preview, options and quit. Every choice has a key.
- Positions and keys are in `title.rs`, the rest in `game/title_screen.rs`. `Game::title` is the page while it
  is shown. `Game::begin` starts every kind of game, for the command line and the title screen alike.
- Like OpenTTD, the demo town lives behind it, never saved, with the camera drifting slowly. Its sounds are
  quieter, and its fires and news are not the player's (`tell`, `listen`).
- The region and the preview can be opened from it. Those then only take `m`, `p`, `y`, `,` and `.`.
- New city asks for a fresh map or next door (`Page::New`), unless there is no city to be next to.
- Esc, once nothing else is left to close, saves the city and goes there. So does the button at the left of
  the toolbar. On the title screen Esc and Enter continue.
- Options are style, sound and full screen, kept in `settings.txt`. It replaced the file `muted`, which is read
  once. Pictures and `--time` ignore the settings, so they always look the same.
- Full screen is raylib's borderless window, which behaves alike on macOS, Wayland and X11.
- `--shot x.png` without a start option pictures it, `--click` chooses something on it.

## Hills

- Heights belong to corners, in steps of 8 units (`STEP`). Rules are in `crates/sim/src/land.rs`: corners
  beside each other differ by at most one, water is at 0, and land under roads and buildings stays put.
- `City::corners` is the land, `City::surface` what stands on it. They differ where there is a foundation.
- A road takes the shape that joins most roads around it (`road_surface`). Use `road_mask` to follow
  roads, never `is_road` on the next tile: roads side by side can lie at different heights.
- Homes like a view: up to +20% at 8 steps (`VIEW`). A foundation costs less than levelling the land.
- `Slope` in `crates/art/src/slope.rs` is the shape of one tile. Land never hides other land, because a
  step is low. A higher `STEP` would break that, and finding the tile under the mouse.
- In the game use `Game::place` for sprites on a tile and `Game::tile_under` for the mouse, not the
  camera directly, or things end up at the height of the sea.
- `--sandbox --seed 14 --look 78x40 --zoom 1 --shot x.png` pictures hills. The ignored test `hill_town`
  in `demo.rs` writes a town on a hill for pictures.

## Tunnels

- Rules are in `crates/sim/src/tunnel.rs`. `City::tunnels` lies beside the tiles: only the two entrances are
  roads, and the hill between them can be used like any land.
- An entrance is a tile that climbs straight ahead, cut in at its lower edge. The other end is the first
  slope that comes down to the same height, at most 20 tiles away.
- To follow a road use `road_beyond`, not the next tile: from an entrance it leads to the other one.
- Land above may rise, but not sink into the tunnel. Tunnels at the same height cannot cross.
- A car inside has negative `driven` and is not drawn. The hill in front hides entrances on the far side.

## Traffic, boats and bridges

- The cars (`crates/game/src/traffic.rs`) are only for show. They prefer the roads that the simulation says
  are busy, keep to the right, queue and wait at crossings, but nothing depends on them.
- Boats (`crates/game/src/boats.rs`) are for show as well. Each owns the tile it leaves and the one it
  enters, so they never touch. Cargo ships come with industry and need wide water. Only fishing boats
  fit below bridges, and only below high ones.
- A vehicle is drawn after the tile under its front, or the ground there would cover it.
- Bridges have no size of their own: `bridge_at` works it out from the map. Up to 2 tiles are flat,
  3 to 6 get an arch, 7 or more become a suspension bridge.
- A bridge is two sprites per tile, one behind the traffic and one in front of it.

## Turning buildings

- `Facing` (in `lib.rs` of the sim, and again in `crates/art`, in the same order) is where the front of a building
  looks. Only fronts facing south and east show. A building without a facing, from saves before version 11, stands
  as its recipe draws it.
- The front of a recipe is its first door, or else the lower left wall (`Recipe::front`). The art turns the finished
  solids (`Solid::turned`), so light, roofs and doors stay right. A door that ends up facing away is not drawn.
- A lot that is not square lies across when turned a quarter: `Facing::lot` gives its size. A lot that does not fit
  its recipe, turned as it is, is drawn as a box, so saves from strangers cannot break the picture.
- Grown buildings look at the nearest road straight ahead (`facing_road` in `growth.rs`), and long lots lie along it.
  The player turns the building in hand with `,` and `.`. The preview shows every recipe turned the same way.
- The ignored test `turned_town` in `demo.rs` writes rows of buildings facing every way, for pictures.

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

## Packaging

- `packaging/install` builds and installs for one user in `~/.local`, `--remove` undoes it. Run it again after
  a change, or the launcher keeps starting the old version. The package in `packaging/arch` uses it too.
- `omarcity` is the name of the binary, launcher entry, icon and window class alike.
- raylib cannot set the window class, so `app_id.rs` steps in at link time (`--wrap` in `build.rs`).
- The icon is painted by `icon.rs` while installing (`--icon FILE.png`), never kept as a file.
- `packaging/macos/bundle` makes `target/macos/Omarcity.app` and a `.dmg` for Apple and Intel processors in
  one binary. It signs with the first Developer ID in the keychain (several certificates share one name, so
  it picks by fingerprint) and notarizes with the `notarytool` profile `omarcity`. Vlad's certificate runs
  out on 1 February 2027. Without either it still builds, and others get a warning when they open it.
- The bundle identifier `io.github.vkolev.omarcity` must never change, or macOS sees another app.
- On macOS, saves and personal buildings stay in the Linux folders: easier to find than `~/Library`.
- `docs/` holds pictures for the README only, the game never reads them. The logo is made of recipes in `logo.rs`:
  `--logo docs/logo.png` writes it again. The others are `--shot`s: of `--demo --days 1080`, and of the towns that
  `hill_town` and `landmark_town` write. Take them again when the looks change.

## raylib bindings

raylib's Rust crate normally needs libclang to build. We keep its generated bindings in
`vendor/raylib_bindings.rs` instead. They were made on Linux x86_64 and serve macOS too: the only difference,
`va_list`, belongs to raylib's log callback, which the game never sets. After upgrading raylib, remove the
`nobindgen` line from `crates/game/Cargo.toml`, build once with libclang installed, copy
`target/debug/build/raylib-sys/*/out/bindings.rs` over the vendored file, and restore the line.
Do not enable the crate's `wayland` feature: it wants a system GLFW. `GLFW_BUILD_WAYLAND` is enough.
