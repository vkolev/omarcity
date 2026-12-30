<h1 align="center"><img src="docs/logo.png" alt="Omarcity" width="768"></h1>

An isometric city builder with the depth of the old SimCity and the restraint of
[Omarchy](https://omarchy.org). Written in Rust with [raylib](https://www.raylib.com).

![A city of 4,000 people with a stadium, towers and bridges](docs/town.png)

Every building, road, tree and icon is drawn by code when the game runs. There are no image files in it. Even the
logo above is eight buildings.

## What is in it

- **A city that grows by itself.** Zone land for homes, shops and industry near a road, and people move in
  when there is demand. Statistics and advice tell you what holds the city back.
- **Roads that matter.** People drive to work and to the shops. Jams, pollution, crime and land value follow
  from how you build. There are no power lines or water pipes to lay.
- **Services and culture.** Fire, police, schools and hospitals keep a city growing. Government buildings
  make people accept higher taxes, and theaters and stadiums bring visitors.
- **Landmarks to earn.** A lighthouse, an observatory, an opera house and more, one of each in a city.
- **Droughts, floods and tornados.** Rare, announced, and never the end of a city.
- **Hills, bridges and tunnels.** Use the land as it is, or shape it.
- **Regions of up to nine cities** that trade once a road reaches the sign on their shared edge. A new city
  starts on a fresh map, or next door to the last one.
- **A bank** to borrow from when money runs out, paid back over five years.
- **Sounds that follow the camera.** Birds over the woods, traffic downtown, all of it calculated as well.
- **Your own buildings and styles**, made with text files. Changes show up while the game runs.

## Screenshots

The same city in the Tokyo Night style:

![The same city at night with lit windows](docs/night.png)

| | |
|---|---|
| ![A town by the water below green hills](docs/hills.png) | ![Roads coloured from free to jammed, with see-through buildings](docs/traffic.png) |
| A town between hills and water | Where the traffic jams are |
| ![An opera house, a TV tower, a lighthouse and wide bridges](docs/landmarks.png) | ![A tornado leaving rubble and broken roads behind](docs/tornado.png) |
| Landmarks, highways and avenues | A tornado crossing the city |
| ![A window with a cinema, theater, museum and stadium and their prices](docs/culture.png) | ![Rows of apartments, bungalows and cottages, each one different](docs/preview.png) |
| Choosing what to build | Every copy of a building is a little different |

## Install

Omarcity runs on Linux (x86_64), on Wayland and X11, and on macOS 11 or later with Apple or Intel processors.
It is built from source.

**Arch and Omarchy**, as a package:

```sh
cd packaging/arch && makepkg -si
```

**For your user only**, in `~/.local`:

```sh
packaging/install            # run it again to update
packaging/install --remove   # your cities stay
```

This needs a current stable Rust, a C compiler, CMake, and the development files for Wayland, X11 and
OpenGL. `makedepends` in [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD) lists them by their Arch names.

**macOS**, as an app and a disk image in `target/macos`:

```sh
brew install cmake           # or let mise install it
packaging/macos/bundle --install   # also puts it in ~/Applications
packaging/macos/bundle --remove    # your cities stay
```

This needs a current stable Rust with rustup and the Xcode command line tools. The app is signed with a
Developer ID when your keychain has one, and notarized when there is a `notarytool` profile called `omarcity`.
Cities and your own buildings live in the same folders as on Linux.

**Without installing:**

```sh
cargo run --release              # the title screen
cargo run --release -- --continue # straight back into the last city
cargo run --release -- --demo    # look around a ready-made town
cargo run --release -- --sandbox # every building and endless money
```

`omarcity --help` lists all options.

## How to play

The title screen continues your last city, starts a new one on a fresh map or next door, or a sandbox with
every building and endless money. Options choose the style, sound and full screen. `Esc` in a city goes back there.

1. Press `r` and drag a road.
2. Press `1`, `2` or `3` and drag zones for homes, shops and industry beside it. Land up to two tiles from a
   road can be built on.
3. Watch the demand in the statistics (`g`), and zone more of what is missing.
4. Money is tight in the first year. Build services when people start to expect them, not before.

The city saves itself. Demo and sandbox cities are never saved.

| Key | |
|---|---|
| `r` `u` | road, tunnel. Press `r` again for an avenue or a highway |
| `1` `2` `3` | zone homes, shops and offices, industry |
| `4` `5` `6` `7` | fire, police, school, hospital |
| `8` `9` `0` | government, culture, parks. Press again for the next design |
| `,` `.` | turn the building in hand. On the map of your cities, go through your regions |
| `k` | landmarks |
| `h` `l` | raise land, lower land |
| `t` `b` | plant trees, bulldoze |
| `space` `f` | pause, speed |
| `g` `m` | statistics, all your cities |
| `[` `]` | lower taxes, raise taxes |
| `{` `}` | pay back, borrow from the bank |
| `o` `x` | map views for traffic, pollution, crime and land value, see through buildings |
| `q` | sound on or off |
| `e` | go to a fire, disaster or broken road |
| `y` | next style |
| `p` | preview of every building |
| `?` | all keys |

Move with the arrow keys, `w` `a` `s` `d` or by dragging with the right mouse button, and zoom with the
wheel. Every tool also has a button. `Esc` puts it away, and then a click on a building shows what
happens there.

## Make your own buildings

Put a text file in `~/.config/omarcity/buildings/`, for example `tiny_house.toml`:

```toml
name = "Tiny house"
zone = "residential"
size = [1, 1]

[[part]]
id = "house"
shape = "box"
at = [6, 8]
size = [18, 14]
floors = [1, 2]
material = "plaster"
windows = "sparse"
door = "left"

[[part]]
shape = "gable"
on = "house"
inset = -1
height = 9

[[part]]
shape = "tree"
at = [22, 23]
size = [8, 8]
height = [10, 14]
chance = 0.7
```

One tile is 32 units wide. Ranges and chances make every copy a little different. Open the preview with
`omarcity --preview` and keep it open: it reloads whenever you save, and explains mistakes.

The built-in [`buildings/`](buildings) use the same format and are good starting points. Styles work the same
way, in `~/.config/omarcity/styles/`: copy one from [`styles/`](styles) and change the colours. A file
with the name of a built-in one replaces it.

These files only describe looks. They hold no code, and prices and capacity belong to the game, so files
from other players are safe to try.

## Your files

| | |
|---|---|
| `~/.local/share/omarcity/` | your cities, one plain text file each |
| `~/.config/omarcity/` | your buildings and styles |

## Development

```
crates/sim    the city and its rules, without graphics or dependencies
crates/art    turns recipes and styles into pixels
crates/sound  calculates every sound
crates/game   window, input and drawing with raylib
```

```sh
cargo test && cargo clippy --all-targets && cargo fmt
```

[CLAUDE.md](CLAUDE.md) explains how everything works and the conventions, and [PLAN.md](PLAN.md) what comes
next: transport with buses, railways, ships and airports.

## License

[MIT](LICENSE). raylib, and the bindings to it in `vendor/`, are under the
[zlib license](https://github.com/raysan5/raylib/blob/master/LICENSE).
