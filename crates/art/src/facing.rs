//! Which way something looks on the map. Only walls facing south and east are ever seen.

/// A side of the map, clockwise as seen on screen: north lies to the upper right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    /// A quarter turn clockwise for each step, counter-clockwise when negative.
    pub fn turned(self, quarters: i32) -> Facing {
        Self::ALL[(self as i32 + quarters).rem_euclid(4) as usize]
    }

    /// Quarter turns clockwise from `from` to here.
    pub fn quarters_from(self, from: Facing) -> i32 {
        (self as i32 - from as i32).rem_euclid(4)
    }

    /// Whether a wall with this outward direction faces this way.
    pub(crate) fn is_normal(self, normal: [f32; 3]) -> bool {
        let (x, y) = match self {
            Facing::North => (0.0, -1.0),
            Facing::East => (1.0, 0.0),
            Facing::South => (0.0, 1.0),
            Facing::West => (-1.0, 0.0),
        };
        normal[0] * x + normal[1] * y > 0.99
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_go_round() {
        assert_eq!(Facing::North.turned(1), Facing::East);
        assert_eq!(Facing::North.turned(-1), Facing::West);
        assert_eq!(Facing::West.turned(6), Facing::East);
        for from in Facing::ALL {
            for to in Facing::ALL {
                assert_eq!(from.turned(to.quarters_from(from)), to);
            }
        }
    }
}
