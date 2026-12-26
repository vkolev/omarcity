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
- [ ] Schools, fire stations, police stations, hospitals
- [ ] Each covers an area, shown on the map while placing it
- [ ] Covered areas are more attractive and grow denser. Large cities need them to keep growing
- [ ] Monthly costs, so services compete with roads for money

**3c. More to build**
- [ ] Government: courthouse, library, city offices
- [ ] Culture and leisure: theaters, cinema, museum, stadium, larger parks and squares
- [ ] More variety in homes, shops, offices and industry

**3d. Connected cities**
- [ ] Several saved cities, and a way to choose between them (today there is one save)
- [ ] Highway connections at the edge of the map: trade with neighbours raises demand
- [ ] Airport: needs a large city, brings visitors for shops and trade for industry, but is noisy.
      Needs lots larger than today's limit of 4 x 4 tiles, and planes taking off and landing
- [ ] Neighbours can be your own saved cities: what one has too much of, the other can use

## Later

1. Traffic jams, pollution and land value, with map overlays
2. Fires and crime, once there are services to answer them
3. Hills and slopes
4. Live Omarchy theming, night windows, command palette
5. In-game building editor, shareable packs
6. Sound, disasters, landmarks
7. Packaging: app launcher entry, window class for Hyprland rules, crisp art at fractional scaling
