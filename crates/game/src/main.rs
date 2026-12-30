mod advice;
#[cfg(target_os = "linux")]
mod app_id;
mod atlas;
mod boats;
mod camera;
mod canvas;
mod demo;
mod game;
mod icon;
mod library;
mod logo;
mod overview;
mod panel;
mod picture;
mod settings;
mod speaker;
mod store;
mod title;
mod toolbar;
mod traffic;
mod view;
mod window;

use game::{Game, Start};
use omarcity_sim::DisasterKind;
use raylib::core::audio::RaylibAudio;
use raylib::prelude::*;
use settings::Settings;
use speaker::Speaker;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const HELP: &str = "\
Omarcity

Usage: omarcity [options]

Starts on the title screen, where everything below can also be chosen.

  --continue        go straight back to the city you played last, or start one
  --new             start a city on a fresh map, in a region of its own
  --next-door       start a city beside the one played last
  --sandbox         every building and endless money, not saved
  --demo            a ready-made town, not saved
  --preview         start on the preview screen
  --region          start on the map of all your cities
  --style NAME      start with this style, for example classic or night
  --seed NUMBER     which map a new city gets
  --zoom NUMBER     0.5, 1, 2, 3 or 4
  --view NAME       colour the map: traffic, pollution, crime or value
  --transparent     start with see-through buildings
  --shot FILE.png   save one picture without opening a window, then quit
  --place KEY       hold a public building in the picture, by its key from 4 to 9
  --mouse XxY       where the mouse is in the picture
  --click XxY       click there before the picture, may be repeated
  --look XxY        put this tile in the middle
  --open KEY        open the window behind this key in the picture: r, 4, 8, 9, k, 0 or n
  --disaster NAME   a demo or sandbox with a drought, flood or tornado on its way
  --days NUMBER     let this many days pass before the picture
  --size WxH        window or picture size
  --icon FILE.png   write the icon of the game, then quit
  --icon-size SIZE  128, 256 and so on
  --logo FILE.png   write the name of the game as buildings, then quit
  --sounds FOLDER   write every sound as a file, then quit
  --version         which version this is
  --time SECONDS    run this long, then quit and report how long frames took
";

struct Options {
    start: Start,
    days: u32,
    disaster: Option<DisasterKind>,
    place: Option<usize>,
    mouse: Option<(i32, i32)>,
    clicks: Vec<(i32, i32)>,
    look: Option<(i32, i32)>,
    open: Option<toolbar::Shelf>,
    preview: bool,
    region: bool,
    transparent: bool,
    view: Option<view::View>,
    style: Option<String>,
    seed: Option<u32>,
    zoom: Option<f32>,
    shot: Option<String>,
    time: Option<f64>,
    icon: Option<String>,
    icon_size: i32,
    logo: Option<String>,
    sounds: Option<String>,
    size: (i32, i32),
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        start: Start::Title,
        days: 0,
        disaster: None,
        place: None,
        mouse: None,
        clicks: Vec::new(),
        look: None,
        open: None,
        preview: false,
        region: false,
        transparent: false,
        view: None,
        style: None,
        seed: None,
        zoom: None,
        shot: None,
        time: None,
        icon: None,
        icon_size: icon::SIDE,
        logo: None,
        sounds: None,
        size: (1280, 720),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let bad = |v: &str| format!("{arg} does not understand \"{v}\"");
        match arg.as_str() {
            "--continue" => o.start = Start::Continue,
            "--demo" => o.start = Start::Demo,
            "--new" => o.start = Start::Fresh,
            "--next-door" => o.start = Start::NextDoor,
            "--sandbox" => o.start = Start::Sandbox,
            "--days" => o.days = value().and_then(|v| v.parse().map_err(|_| bad(&v)))?,
            "--place" => {
                let v = value()?;
                o.place = Some(v.parse().ok().filter(|n| (4..=9).contains(n)).ok_or(bad(&v))?);
            }
            "--mouse" | "--click" | "--look" => {
                let v = value()?;
                let point = v.split_once('x').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                let point = point.ok_or(bad(&v))?;
                match arg.as_str() {
                    "--click" => o.clicks.push(point),
                    "--look" => o.look = Some(point),
                    _ => o.mouse = Some(point),
                }
            }
            "--open" => {
                let v = value()?;
                let shelves = toolbar::Shelf::ALL;
                o.open = Some(shelves.into_iter().find(|s| s.key().starts_with(&v)).ok_or(bad(&v))?);
            }
            "--disaster" => {
                let v = value()?;
                let named = |kind: &DisasterKind| game::disaster_name(*kind).eq_ignore_ascii_case(&v);
                o.disaster = Some(DisasterKind::ALL.into_iter().find(named).ok_or(bad(&v))?);
            }
            "--preview" => o.preview = true,
            "--region" => o.region = true,
            "--view" => {
                let v = value()?;
                let named = |view: &view::View| view.name().to_lowercase().ends_with(&v.to_lowercase());
                o.view = Some(view::View::ALL.into_iter().find(named).ok_or(bad(&v))?);
            }
            "--transparent" => o.transparent = true,
            "--style" => o.style = Some(value()?),
            "--shot" => o.shot = Some(value()?),
            "--seed" => o.seed = Some(value().and_then(|v| v.parse().map_err(|_| bad(&v)))?),
            "--zoom" => o.zoom = Some(value().and_then(|v| v.parse().map_err(|_| bad(&v)))?),
            "--time" => o.time = Some(value().and_then(|v| v.parse().map_err(|_| bad(&v)))?),
            "--icon" => o.icon = Some(value()?),
            "--icon-size" => o.icon_size = value().and_then(|v| v.parse().map_err(|_| bad(&v)))?,
            "--sounds" => o.sounds = Some(value()?),
            "--logo" => o.logo = Some(value()?),
            "--version" => {
                println!("omarcity {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--size" => {
                let v = value()?;
                o.size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|(w, h)| (320..=8192).contains(w) && (240..=8192).contains(h))
                    .ok_or(bad(&v))?;
            }
            "--help" | "-h" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            _ => return Err(format!("unknown option {arg}\n\n{HELP}")),
        }
    }
    Ok(o)
}

fn main() {
    let options = options().unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let icon = options.icon.map(|file| icon::write(&file, options.icon_size));
    let sounds = options.sounds.as_ref().map(|folder| speaker::write_all(Path::new(folder)));
    if let Some(written) = icon.or(sounds).or_else(|| options.logo.map(|file| logo::write(&file))) {
        if let Err(why) = written {
            eprintln!("{why}");
            std::process::exit(1);
        }
        return;
    }
    // Every new city gets its own map. The demo always uses the one its town was made for.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
    let seed = options.seed.unwrap_or(now);
    // Before the window opens, so a damaged save is reported in the terminal and left alone.
    let game = Game::new(options.start, seed, options.shot.is_none()).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(1);
    });
    let mut builder = raylib::init();
    builder
        .size(options.size.0, options.size.1)
        .title("Omarcity")
        .log_level(TraceLogLevel::LOG_WARNING)
        .resizable();
    if options.shot.is_some() {
        builder.hidden();
    } else {
        builder.vsync();
    }
    let (mut rl, thread) = builder.build();
    // Declared again after the window, so that its textures are freed before the window closes.
    let mut game = game;
    // Escape puts the current tool away. It should not also close the game.
    rl.set_exit_key(None);

    // Not for pictures, and not while measuring.
    let is_played = options.shot.is_none() && options.time.is_none();
    // Pictures always look the same, whatever the player chose.
    let mut settings = if is_played { Settings::load() } else { Settings::default() };
    game.use_style(&settings.style);
    (game.muted, game.full_screen) = (settings.muted, settings.full_screen);
    if let Some(name) = &options.style
        && !game.use_style(name)
    {
        eprintln!("there is no style called \"{name}\"");
        std::process::exit(2);
    }
    if let Some(zoom) = options.zoom {
        game.camera.set_zoom(zoom);
    }
    game.preview = options.preview;
    if options.region {
        game.open_region();
    }
    game.transparent = options.transparent;
    game.view = options.view;

    let audio = is_played.then(|| RaylibAudio::init_audio_device().ok()).flatten();
    let mut speaker = audio.as_ref().and_then(Speaker::new);

    if let Some(kind) = options.disaster
        && let Err(why) = game.threaten(kind)
    {
        eprintln!("{why}");
        std::process::exit(2);
    }

    if let Some(file) = options.shot {
        let (width, height) = options.size;
        game.skip_days(options.days);
        game.look_at_disaster();
        if let Some(tile) = options.look {
            game.look_at(tile);
        }
        if let Some(key) = options.place {
            game.hold(game::PUBLIC[key - 4], options.size);
        }
        if let Some(shelf) = options.open {
            game.open_shelf(shelf, options.size);
        }
        for click in options.clicks {
            game.click_at(click, options.size);
        }
        if let Some(mouse) = options.mouse {
            game.point_at(mouse, options.size);
        }
        let items = game.frame(&mut rl, &thread, options.size);
        let mut target =
            rl.load_render_texture(&thread, width as u32, height as u32).expect("graphics memory");
        canvas::paint(
            &mut rl.begin_texture_mode(&thread, &mut target),
            &game.atlas,
            game.background(),
            &items,
        );
        let mut image = target.texture().load_image().expect("graphics memory");
        image.flip_vertical();
        // Colours painted over the map leave the picture see-through there. A window has no such thing.
        image.set_format(PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8);
        image.export_image(&file);
        return;
    }

    let (mut frames, mut worst, mut total) = (0, 0.0f64, 0.0);
    // Borderless and as large as the screen, which every desktop handles alike. The window stays resizable.
    let mut full_screen = false;
    let running = |rl: &RaylibHandle, game: &Game| {
        !rl.window_should_close() && !game.quit && options.time.is_none_or(|limit| rl.get_time() < limit)
    };
    while running(&rl, &game) {
        let started = Instant::now();
        if game.full_screen != full_screen {
            rl.toggle_borderless_windowed();
            full_screen = game.full_screen;
        }
        let screen = (rl.get_screen_width(), rl.get_screen_height());
        game.update(&mut rl, screen);
        let chosen = game.settings();
        if is_played && chosen != settings {
            chosen.save();
            settings = chosen;
        }
        let heard = game.listen();
        if let Some(speaker) = &mut speaker {
            let quiet = game.muted;
            if quiet {
                speaker.silence();
            } else {
                heard.into_iter().for_each(|sound| speaker.play(sound, rl.get_time()));
            }
            let around = if quiet { Default::default() } else { game.surroundings(screen) };
            speaker.surround(around, rl.get_frame_time());
        }
        let items = game.frame(&mut rl, &thread, screen);
        let mut d = rl.begin_drawing(&thread);
        canvas::paint(&mut d, &game.atlas, game.background(), &items);
        // Before the drawing handle is dropped, because that waits for the screen.
        let took = started.elapsed().as_secs_f64() * 1000.0;
        (frames, worst, total) = (frames + 1, worst.max(took), total + took);
    }
    if let Err(why) = game.save() {
        eprintln!("{why}");
    }
    if options.time.is_some() {
        println!("{frames} frames, {:.1} ms on average, {worst:.1} ms at worst", total / frames as f64);
    }
}
