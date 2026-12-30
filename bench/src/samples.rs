use std::time::{Duration, Instant};

pub(crate) struct Samples(Vec<Duration>);

impl Samples {
    pub(crate) fn once(sample: Duration) -> Self {
        Self(vec![sample])
    }

    pub(crate) fn measure(rounds: usize, mut work: impl FnMut()) -> Self {
        let warm_up = rounds / 10;
        let samples = (0..rounds + warm_up).map(|_| time(&mut work));
        Self(samples.skip(warm_up).collect())
    }

    fn median_in_microseconds(&mut self) -> f64 {
        self.0.sort_unstable();
        self.0[self.0.len() / 2].as_secs_f64() * 1e6
    }

    pub(crate) fn print(mut self, name: &str) {
        let median = self.median_in_microseconds();
        println!("{name:44} {median:9.2} µs");
    }
}

fn time(work: &mut impl FnMut()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}
