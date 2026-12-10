//! Id generation of SPEC 4.2: a prefix and 4 random base-36 characters.

use rand::Rng;

const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn random_chars(n: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..n)
        .map(|_| ALPHABET[rng.gen_range(0..36)] as char)
        .collect()
}

/// Draws an id that is not in `used`, trying 4 characters five times, then 5.
pub fn new_id(prefix: &str, used: &[String]) -> String {
    for _ in 0..5 {
        let id = format!("{prefix}{}", random_chars(4));
        if !used.iter().any(|u| u == &id) {
            return id;
        }
    }
    loop {
        let id = format!("{prefix}{}", random_chars(5));
        if !used.iter().any(|u| u == &id) {
            return id;
        }
    }
}

pub fn task(used: &[String]) -> String {
    new_id("t-", used)
}

pub fn decision(used: &[String]) -> String {
    new_id("d-", used)
}

pub fn process(used: &[String]) -> String {
    new_id("p-", used)
}

pub fn session(used: &[String]) -> String {
    new_id("s-", used)
}

pub fn project_id() -> String {
    format!("j-{}", random_chars(12))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_have_the_prefix_and_four_base36_characters() {
        let id = task(&[]);
        assert!(id.starts_with("t-"));
        assert_eq!(id.len(), 6);
        assert!(id[2..]
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
    }

    #[test]
    fn a_collision_draws_again() {
        let mut used = Vec::new();
        for _ in 0..200 {
            let id = task(&used);
            assert!(!used.contains(&id));
            used.push(id);
        }
    }

    #[test]
    fn project_id_is_j_plus_twelve_characters() {
        let id = project_id();
        assert!(id.starts_with("j-"));
        assert_eq!(id.len(), 14);
    }
}
