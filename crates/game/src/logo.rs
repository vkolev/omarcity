//! The name of the game as a row of buildings, for the title screen and the README. Each letter is an ordinary recipe,
//! put together here from a small drawing and painted by the same code as every town.

use crate::library::Library;
use crate::picture::Picture;
use omarcity_art::{self as art, Edge, Recipe, Sprite, Style};

/// Every letter stands on a lot of 2 x 1 tiles, which is this wide on screen.
const LOT: i32 = 96;
const HEIGHT: i32 = 124;
/// The whole picture, in pixels.
pub const SIZE: (i32, i32) = (LOT * NAME.len() as i32, HEIGHT);
/// Where the top corner of the first lot goes.
const CORNER: (i32, i32) = (32, 56);
/// Side of one block of a letter, in units.
const BLOCK: i32 = 10;

/// The rows from top to bottom, the material of the walls, and that of the roof.
type Letter = ([&'static str; 7], &'static str, &'static str);

const NAME: [Letter; 8] = [
    ([".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."], "brick", "grass"),
    (["#...#", "##.##", "#####", "#.#.#", "#...#", "#...#", "#...#"], "plaster", "red"),
    ([".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"], "blue", "concrete"),
    (["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"], "brick", "concrete"),
    ([".####", "#....", "#....", "#....", "#....", "#....", ".####"], "white", "grass"),
    (["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####"], "red", "concrete"),
    (["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."], "blue", "grass"),
    (["#...#", "#...#", "##.##", ".###.", "..#..", "..#..", "..#.."], "plaster", "red"),
];

/// First column and length of every unbroken piece of a row.
fn runs(row: &str) -> Vec<(i32, i32)> {
    let mut runs: Vec<(i32, i32)> = Vec::new();
    for (column, _) in row.char_indices().filter(|(_, c)| *c == '#') {
        match runs.last_mut() {
            Some((from, length)) if *from + *length == column as i32 => *length += 1,
            _ => runs.push((column as i32, 1)),
        }
    }
    runs
}

fn recipe((rows, wall, roof): &Letter) -> Recipe {
    let mut text = String::from("name = \"Letter\"\nzone = \"civic\"\nsize = [2, 1]\nmirror = false\n");
    let mut below = None;
    for (floor, row) in rows.iter().rev().enumerate() {
        let runs = runs(row);
        for &(column, length) in &runs {
            // Everything on a floor starts at the same height, so any piece below can carry it.
            let place = match below {
                Some(first) => format!("on = \"{}\"\nat = [{}, 0]", floor - 1, (column - first) * BLOCK),
                None => format!("at = [{}, 5]", 7 + column * BLOCK),
            };
            text += &format!(
                "[[part]]\nid = \"{floor}\"\nshape = \"box\"\n{place}\nsize = [{}, 12]\nfloors = 1\n\
                 material = \"{wall}\"\ntop = \"{roof}\"\nwindows = \"grid\"\n",
                length * BLOCK
            );
        }
        // The last piece with a name is the one that others stand on.
        below = runs.last().map(|(column, _)| *column);
    }
    for (x, size) in [(3, 7), (14, 6), (45, 6), (54, 7)] {
        text += &format!(
            "[[part]]\nshape = \"tree\"\nat = [{x}, 23]\nsize = [{size}, {size}]\nheight = [7, 10]\nchance = 0.8\n"
        );
    }
    Recipe::parse(&text).expect("letters are valid recipes")
}

fn paint(style: &Style) -> Picture {
    let mut picture = Picture::new(SIZE.0, SIZE.1);
    for (i, letter) in NAME.iter().enumerate() {
        let corner = (CORNER.0 + i as i32 * LOT, CORNER.1);
        for slice in art::render_building(&recipe(letter), style, i as u32, None) {
            picture.put(&slice.sprite, (slice.x, slice.y), corner);
        }
        for x in 0..2 {
            picture.put(&art::edge(style, Edge::South, false, (0, 0)), (x, 0), corner);
        }
        picture.put(&art::edge(style, Edge::East, false, (0, 0)), (1, 0), corner);
    }
    picture
}

pub fn write(file: &str) -> Result<(), String> {
    paint(&Library::built_in().styles["classic"]).write(file, 2)
}

/// In the colours of the style, with its top left corner where the sprite is put.
pub fn sprite(style: &Style) -> Sprite {
    let picture = paint(style);
    Sprite { width: picture.width, height: picture.height, left: 0, top: 0, pixels: picture.into_pixels() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_fits_into_the_picture() {
        let picture = paint(&Library::built_in().styles["classic"]);
        assert!((0..picture.width).all(|x| !picture.is_solid(x, 0) && !picture.is_solid(x, HEIGHT - 1)));
        for i in 0..NAME.len() as i32 {
            let highest = (0..HEIGHT).find(|y| (i * LOT..(i + 1) * LOT).any(|x| picture.is_solid(x, *y)));
            assert!(highest.is_some_and(|y| y < CORNER.1 - 20), "letter {i} stands up");
        }
    }
}
