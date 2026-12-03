pub const ROWS: u8 = 5;
pub const WIDTH: f32 = 15.0;
pub const FN_KEY: u8 = 85;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Key {
    pub led: u8,
    pub row: u8,
    pub left: f32,
    pub width: f32,
}

impl Key {
    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width / 2.0, f32::from(self.row) + 0.5)
    }
}

const fn row<const N: usize>(row: u8, start: f32, keys: [(u8, f32); N]) -> [Key; N] {
    let mut out = [Key { led: 0, row: 0, left: 0.0, width: 0.0 }; N];
    let mut left = start;
    let mut at = 0;
    while at < N {
        out[at] = Key { led: keys[at].0, row, left, width: keys[at].1 };
        left += keys[at].1;
        at += 1;
    }
    out
}

const NUMBERS: [Key; 14] = row(
    0,
    0.0,
    [(0, 1.0), (9, 1.0), (17, 1.0), (25, 1.0), (33, 1.0), (41, 1.0), (49, 1.0), (57, 1.0), (65, 1.0), (73, 1.0), (81, 1.0), (89, 1.0), (97, 1.0), (105, 2.0)],
);
const TOP: [Key; 14] = row(
    1,
    0.0,
    [(2, 1.5), (10, 1.0), (18, 1.0), (26, 1.0), (34, 1.0), (42, 1.0), (50, 1.0), (58, 1.0), (66, 1.0), (74, 1.0), (82, 1.0), (90, 1.0), (98, 1.0), (106, 1.5)],
);
const HOME: [Key; 13] = row(
    2,
    0.0,
    [(3, 1.75), (11, 1.0), (19, 1.0), (27, 1.0), (35, 1.0), (43, 1.0), (51, 1.0), (59, 1.0), (67, 1.0), (75, 1.0), (83, 1.0), (91, 1.0), (107, 2.25)],
);
const BOTTOM: [Key; 12] =
    row(3, 0.0, [(4, 2.25), (20, 1.0), (28, 1.0), (36, 1.0), (44, 1.0), (52, 1.0), (60, 1.0), (68, 1.0), (76, 1.0), (84, 1.0), (92, 1.0), (108, 2.75)]);
const SPACE: [Key; 8] = row(4, 0.0, [(5, 1.25), (13, 1.25), (21, 1.25), (45, 6.25), (77, 1.25), (93, 1.25), (101, 1.25), (FN_KEY, 1.25)]);

pub const KEYS: [Key; 61] = {
    let mut out = [Key { led: 0, row: 0, left: 0.0, width: 0.0 }; 61];
    let mut at = 0;
    let mut copy = 0;
    while copy < 14 {
        out[at] = NUMBERS[copy];
        at += 1;
        copy += 1;
    }
    copy = 0;
    while copy < 14 {
        out[at] = TOP[copy];
        at += 1;
        copy += 1;
    }
    copy = 0;
    while copy < 13 {
        out[at] = HOME[copy];
        at += 1;
        copy += 1;
    }
    copy = 0;
    while copy < 12 {
        out[at] = BOTTOM[copy];
        at += 1;
        copy += 1;
    }
    copy = 0;
    while copy < 8 {
        out[at] = SPACE[copy];
        at += 1;
        copy += 1;
    }
    out
};

pub fn key(led: u8) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.led == led)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixty_one_keys_fill_five_rows_fifteen_units_wide_without_repeats() {
        for row in 0..ROWS {
            let width: f32 = KEYS.iter().filter(|key| key.row == row).map(|key| key.width).sum();
            assert!((width - WIDTH).abs() < 1e-4, "row {row} is {width} wide");
        }
        let mut seen = [false; 128];
        for key in &KEYS {
            assert!(!seen[usize::from(key.led)], "light {} twice", key.led);
            seen[usize::from(key.led)] = true;
        }
        assert_eq!(seen.iter().filter(|&&lit| lit).count(), 61);
    }

    #[test]
    fn the_camera_measured_keys_sit_where_the_layout_puts_them() {
        assert_eq!(key(0).unwrap().center(), (0.5, 0.5));
        assert_eq!(key(49).unwrap().center(), (6.5, 0.5));
        assert_eq!(key(57).unwrap().center(), (7.5, 0.5));
        assert_eq!(key(45).unwrap().width, 6.25);
        assert_eq!(key(FN_KEY).unwrap().center(), (14.375, 4.5));
        assert!(key(1).is_none() && key(71).is_none());
    }
}
