use seeding::Seeding;
use seeding::rand::RngExt;

pub fn record(seeding: &mut Seeding) -> u32 {
    seeding.random()
}

pub fn records(seeding: &mut Seeding) -> Vec<u32> {
    let count = seeding.random_range(1..=6);
    (0..count).map(|_| record(seeding)).collect()
}

pub fn nul_padding(seeding: &mut Seeding) -> Vec<u8> {
    vec![b'\0'; seeding.random_range(1..=8)]
}

pub fn byte_other_than_a_newline(seeding: &mut Seeding) -> u8 {
    let drawn: u8 = seeding.random_range(0..=254);
    if drawn >= b'\n' { drawn + 1 } else { drawn }
}

pub fn version(seeding: &mut Seeding) -> u32 {
    seeding.random_range(2..=99)
}
