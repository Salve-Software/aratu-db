use std::hint;
use std::time::{Duration, Instant};

const TIME_TO_CLOSE: Duration = Duration::from_millis(2);

pub(crate) struct Samples(Vec<Duration>);

impl Samples {
    pub(crate) fn of(samples: Vec<Duration>) -> Self {
        Self(samples)
    }

    pub(crate) fn once(sample: Duration) -> Self {
        Self(vec![sample])
    }

    // The file that a round opened is closed before the next one begins. A processor that sleeps meanwhile takes up to four
    // times as long afterwards.
    pub(crate) fn apart(rounds: usize, mut work: impl FnMut() -> Duration) -> Self {
        let rounds = (0..rounds).map(|_| {
            let end = Instant::now() + TIME_TO_CLOSE;
            while Instant::now() < end {
                hint::spin_loop();
            }
            work()
        });
        Self(rounds.collect())
    }

    pub(crate) fn measure(rounds: usize, mut work: impl FnMut()) -> Self {
        let warm_up = rounds / 10;
        let samples = (0..rounds + warm_up).map(|_| time(&mut work));
        Self(samples.skip(warm_up).collect())
    }

    pub(crate) fn median_in_microseconds(mut self) -> f64 {
        self.0.sort_unstable();
        self.0[self.0.len() / 2].as_secs_f64() * 1e6
    }

    pub(crate) fn print(self, name: &str) {
        let median = self.median_in_microseconds();
        println!("{name:44} {:12} {median:9.2} µs", "");
    }
}

pub(crate) struct Pair {
    by_hand: Samples,
    typed: Samples,
}

impl Pair {
    pub(crate) fn new(by_hand: Samples, typed: Samples) -> Self {
        Self { by_hand, typed }
    }

    // The two take turns, so that other work of the computer slows both. The first rounds only fill the caches.
    pub(crate) fn measure(
        rounds: usize,
        mut by_hand: impl FnMut(),
        mut typed: impl FnMut(),
    ) -> Self {
        let warm_up = rounds / 10;
        let mut pair = Self {
            by_hand: Samples(Vec::with_capacity(rounds + warm_up)),
            typed: Samples(Vec::with_capacity(rounds + warm_up)),
        };
        for round in 0..rounds + warm_up {
            if round % 2 == 0 {
                pair.by_hand.0.push(time(&mut by_hand));
                pair.typed.0.push(time(&mut typed));
            } else {
                pair.typed.0.push(time(&mut typed));
                pair.by_hand.0.push(time(&mut by_hand));
            }
        }
        pair.by_hand.0.drain(..warm_up);
        pair.typed.0.drain(..warm_up);
        pair
    }

    pub(crate) fn print(self, name: &str) {
        let by_hand = self.by_hand.median_in_microseconds();
        let typed = self.typed.median_in_microseconds();
        let difference = (typed / by_hand - 1.0) * 100.0;
        println!("{name:44} {by_hand:9.2} µs {typed:9.2} µs {difference:+7.1}%");
    }
}

fn time(work: &mut impl FnMut()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}
