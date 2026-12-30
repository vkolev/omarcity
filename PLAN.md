# Omarcity: plan

An isometric city builder with the depth of the original SimCity and the restraint of Omarchy.
Buildings, roads and zones. No electricity or water systems.

## Decisions

| Topic | Decision | Why |
|---|---|---|
| Language | Rust | Fast simulation, one native binary |
| Graphics library | raylib, native Wayland | Small, no engine or editor |
| View | 2:1 isometric, 64×32 tiles, fixed angle | OpenTTD feel, still crisp 2D sprites |
| Art | Generated in code at startup | No image files, endless variety, themeable |
| Buildings | Text recipes (TOML), data only | Players can make and share their own safely |
| Depth | Roads and traffic, land value, pollution, taxes | Replaces power and water as the constraint |

## Architecture

```
crates/sim    The city. Commands in, fixed ticks forward. Knows nothing about graphics.
crates/art    Recipes and styles in, pixel sprites out. Knows nothing about raylib or the city.
crates/game   Window, camera, input, drawing. The only crate that uses raylib.
buildings/    Built-in building recipes, compiled into the binary.
styles/       Built-in styles (palette and materials), compiled into the binary.
```

Foundations that must be there from the start, because adding them later means a rewrite:

- the simulation is separate from the graphics
- terrain height is stored per tile corner, even while the land is flat
- built-in buildings use the same recipe format that players use
- save files carry a version number (part 2)

Player files live in `~/.config/omarcity/buildings/` and `~/.config/omarcity/styles/`.
A recipe sets looks, zone and size. The simulation decides jobs, residents and value.

## Part 1: the world

- [x] Isometric map with grass, water and trees
- [x] Pan, zoom, tile highlight
- [x] Roads that connect automatically, with bridges over water
- [x] Bulldozing
- [x] Sprite generator: 3D parts to shaded pixel sprites
- [x] Building recipes in text files, reloaded live on save
- [x] Placing buildings, including ones larger than one tile
- [x] Transparent buildings key
- [x] Preview screen showing every recipe in many variations

**Stop here and review the art style before continuing.**

## Part 2: the game

- [x] Residential, commercial and industrial zones
- [x] Growth driven by demand and road access
- [x] Money, taxes, running costs
- [x] Pause and game speeds
- [x] Versioned save and load
- [x] Statistics panel: people, jobs and money over time, monthly budget, demand, next goal, advice
- [x] Visible growth: numbers rising from new buildings, goals, faster pace

The game should be fun at this point. If it is not, fix that before adding more.

## Part 3: a living city

Asked for by Vlad after seeing parts 1 and 2. In this order:

**3a. Movement**
- [x] Moving cars and buses on the roads
- [x] Real bridges: raised decks, arches, pillars, suspension towers for long spans

**3b. Services that matter**
- [x] Schools, fire stations, police stations, hospitals
- [x] Each covers an area, shown on the map while placing it
- [x] Covered areas are more attractive and grow denser. Large cities need them to keep growing
- [x] Monthly costs, so services compete with roads for money

**3c. More to build**
- [x] Government: courthouse, library, city offices. Lets people accept higher taxes
- [x] Culture and leisure: theater, cinema, museum, stadium, a city park and a square. Culture brings
      visitors who keep the shops busy
- [x] More variety in homes, shops, offices and industry: 12 new designs

**3d. Connected cities**
- [x] Several saved cities in a region of 3 x 3, with a map to choose and found them (`m`)
- [x] Highway connections at the edge of the map: trade with neighbours raises demand
- [x] Neighbours are your own saved cities: what one has too much of, the other can use

## Part 4: menus

Asked for by Vlad: laid out like OpenTTD, because there are now too many things for keys alone.

- [x] Toolbar with drawn icons, tooltips with the key of each button
- [x] Window for choosing a building, with picture, price and what it does
- [x] Status bar and advice at the bottom

- [x] Several windows at once, each can be dragged
- [x] The statistics are one window with tabs: city, money, graphs. Taxes can be clicked
- [x] Clicking a building opens its window: who is there, and what keeps it from growing

## Part 5: city life

- [x] Trips to work and to shops fill the roads, drivers avoid full ones, jams hold the city back
- [x] Pollution from industry and traffic, filtered by trees and parks
- [x] Crime in crowded places, held down by police, costs shops money
- [x] Land value, which decides how much tax a building pays
- [x] Fires that spread where no fire station reaches
- [x] Map views (`o`), a tab for all of it, and advice

## Part 5b: roads, landmarks and disasters

Asked for by Vlad, before disasters: they give the city variety, and something worth rebuilding.

- [x] Avenues and highways. Dragging one over a smaller road widens it
- [x] Landmarks, each earned in its own way and only one of each
- [x] Droughts, floods and tornados: at random, at least ten years apart, announced, with limited damage
- [x] Floods break roads on land and tornados also bridges. They are rebuilt for half the price
- [x] A seventh landmark, the memorial, for recovering from one
- [x] Cars that use both lanes of wide roads

## Part 6: packaging (next, asked for by Vlad)

- [x] Linux: app launcher entry, icon, window class for Hyprland rules, `packaging/install`, Arch package
- [x] On GitHub, with a README and a licence
- [ ] Tests on every push and packages for each release, on GitHub's build machines. Later, Vlad said
- [x] macOS: a signed and notarized app and disk image for Apple and Intel processors, `packaging/macos/bundle`.
      The vendored raylib bindings work there unchanged
- [ ] Crisp art at fractional scaling, and on Retina screens, where macOS enlarges the window's picture
- [x] A title screen over the living demo town: continue, new city, your cities, sandbox, building preview and
      options for style, sound and full screen. Players on macOS never need the terminal

## Part 7: from Vlad's last game

Vlad started a new city and got advice about Goldford, an old city he had forgotten: new cities always
join the one region. Goldford was in debt, so it could not build the road the advice asked for, and
Oakham's road waited for nothing. These are the decisions. Rotation comes first, the rest after it.

- [x] **Rotating buildings.** The player turns a building before placing it with `,` and `.`. Grown homes,
      shops and factories face their road by themselves
- [x] **New city: fresh or next door.** Starting a city offers a completely new map in a region of its
      own, or a place next to the last city. A fresh city has no neighbours and no advice about others
- [x] **Signs for neighbours.** Each edge that borders a neighbour shows a sign where a road must lead to
      connect. This lets players prepare connections, and later serves multiplayer and computer players
- [x] **A bank.** The mayor can borrow money to get out of debt, and pays it back. More economics, and
      no city is stuck for good. A city in debt may still bulldoze

Settled:

- Signs: the road must reach the edge exactly at the sign, in both cities. Where a road already leaves the edge,
  the sign goes there, so old connections keep working. Otherwise on free land near the middle. A piece of
  highway lies under a gantry there.
- Bank: one loan, up to a year of taxes and at least 10,000, 3% a year, paid back over 5 years. A payment that
  cannot be made pushes money below zero, as upkeep does.
- Regions: a line in every save, all in the one folder, so deleting it starts everything afresh. `,` and `.`
  on the region screen go from one region to the next.

## Later

1. Transport, asked for by Vlad and to be planned together first, because it is a different kind of
   economy: buses and bus stations, railways and stations, ships and ports,
   airports. An airport needs lots larger than today's limit of 4 x 4 tiles
2. Hills, shaping the land and tunnels: done, designed below
3. Live Omarchy theming, night windows, command palette
4. In-game building editor, shareable packs
5. ~~Sound~~, done, described below

## Sound

Generated in code, like the art, in a crate that knows nothing about raylib. No music for now.

- [x] Short sounds for what the player does, goals, fires and disasters, and a key to mute
- [x] Background that follows the camera: traffic, birds, water, industry, and the wind of a tornado
- [x] Vlad listened: "This is great now"

## Hills, shaping the land and tunnels: design

All four steps are built. New maps come with hills. Players use them as they are, reshape them, or build their own.

**Rules of the land**
- Height belongs to tile corners (`City::corners`, already there). One step is 8 units, a quarter of
  what a tile is tall on screen, so even a slope facing away from the viewer stays visible.
- Neighbouring corners differ by at most one step. That leaves 19 shapes of tile: flat, 14 slopes and
  4 steep ones.
- Land beside water is always at height 0, so shores and bridges stay as they are.
- Most of a new map stays flat enough to build on. Old cities start flat, and can be given hills by hand.

**Shaping the land**
- `h` raises and `l` lowers. A click moves one tile by one step. Dragging an area raises its lowest
  corners first, or lowers its highest, so doing it again makes the area level.
- The land around follows where it must, to keep the one-step rule. While pointing, every corner that
  would move is marked, with the total price. Each corner costs money for each step it moves.
- Land under a building, road or tunnel does not move, and neither does a shore. If any corner that
  has to move is held like this, the whole command is refused and says what is in the way.
- Trees and zones stay on the land. Nothing goes below height 0, and digging makes no lakes.

**Building on them**
- A building stands level, at its highest corner, on a stone foundation that shows on its front sides.
  Its lot may span two steps. Steeper lots are refused, with a reason.
- A road goes over any land. It climbs in its own direction, each side as high as its higher corner, with
  a foundation where the land leans sideways. So a straight road is always in one piece. Two roads
  connect only where their edges meet at the same height, so side streets need a level tile.
- Foundations cost extra. Homes like a view: height raises their appeal. So hills are the expensive,
  pretty part of town, and valleys are for industry. Levelling first is the other choice, so its price
  has to be more than a foundation.

**Tunnels**
- `u` is the tunnel tool. Point at a slope that climbs straight ahead: it shows the way through to the
  first matching slope on the other side, at the same height, and the price. Click to dig.
- Always straight and level, at most 20 tiles, with a road entrance at both ends. Dearer than a bridge
  of the same length, in price and upkeep.
- The land above is free to build on. It may be raised, but not lowered into the tunnel. Tunnels at the
  same height cannot cross.
- Only the entrances count as roads for the land beside them. Nobody can live off a road underground.
- Bulldozing either entrance removes the whole tunnel.

**What has to change**
- `sim`: hills in `generate`, slopes in `check_place`, `cost`, `appeal` and `road_mask`, and corner
  heights in the save (a new version, older saves are flat). New commands `Shape` and `Tunnel`.
- `sim`: tunnels are a list beside the tiles, because a tile can hold a house with a tunnel below it.
  Everything that follows roads by stepping to the next tile has to jump from one entrance to the
  other: the search for a way to a neighbour in `neighbour.rs`, and the vehicles in `traffic.rs`.
- `art`: grass, trees, roads and markers for each shape, lit by their slope, plus foundations
  and tunnel entrances. Today
  `tile_scene` and `pixel_on_ground` assume the ground is at 0.
- `game`: `to_screen` takes a height. `tile_at` can no longer be a formula: it has to look from the
  front to the back for the tile really under the mouse. The map edge gets as deep as the land is high.
  Traffic follows the slope, for which `Sight::up` already exists, and is unseen inside a tunnel. The
  region models show hills.
- An entrance on the far side of a hill faces away from the viewer and cannot be seen. Pointing at
  either entrance marks both.
- Drawing back to front stays right, because each tile still only holds what stands on it.

**Order of work.** Each step can be played and pictured by itself:
1. **Done.** Hills and shaping them: heights, sloped grass and trees, the mouse, the map edge, `h` and `l`.
   Building on flat land only. Stop here and review the look.
2. **Done.** Roads and traffic on slopes.
3. **Done.** Foundations, their cost, and the view.
4. **Done.** Tunnels.

**Decided by Vlad:** players can raise and lower land themselves, and dig tunnels. The first version of
this design left both out.
