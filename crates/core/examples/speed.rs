//! How fast matches run: `cargo run --release -p segfight-core --example speed`.

use std::time::Instant;

use segfight_core::{Match, Rules, Setup, assemble};

fn main() {
    let rules = Rules::classic();
    // Neither can hurt the other's loop, so every match goes the full 80,000 turns.
    let one = assemble("spl 0\n mov 0, }5\n djn.f -1, <2000", &rules).expect("assembles");
    let two = assemble("imp mov imp, imp + 1", &rules).expect("assembles");
    let begun = Instant::now();
    let mut instructions = 0_u64;
    let matches = 200;
    for seed in 0..matches {
        let mut game = Match::new(&rules, &[&one, &two], &Setup::random(&rules, 2, seed));
        game.run();
        instructions += 2 * u64::from(game.turn());
    }
    let seconds = begun.elapsed().as_secs_f64();
    println!(
        "{:.2} ms a match, {:.0} million instructions a second",
        seconds * 1000.0 / matches as f64,
        instructions as f64 / seconds / 1e6
    );
}
