//! Awaits several futures at the same time.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

pub(crate) async fn together<F: Future>(
    most: usize,
    futures: impl IntoIterator<Item = F>,
) -> Vec<F::Output> {
    let mut waiting = futures.into_iter().enumerate();
    let mut running: Vec<(usize, Pin<Box<F>>)> = Vec::new();
    let mut results = Vec::new();
    poll_fn(|cx| {
        loop {
            while running.len() < most
                && let Some((place, future)) = waiting.next()
            {
                running.push((place, Box::pin(future)));
            }
            let before = results.len();
            running.retain_mut(|(place, future)| match future.as_mut().poll(cx) {
                Poll::Ready(result) => {
                    results.push((*place, result));
                    false
                }
                Poll::Pending => true,
            });
            if results.len() == before {
                break;
            }
        }
        if running.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    results.sort_by_key(|(place, _)| *place);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use aratu::{Headless, column, sleep, spawn};

    use super::*;

    #[test]
    fn results_have_the_order_of_the_futures_and_only_some_run_at_once() {
        let mut app = Headless::new(100.0, 100.0, 1.0, column);
        let (running, most) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let results = Rc::new(Cell::new(Vec::new()));
        let (result, seen) = (Rc::clone(&results), Rc::clone(&most));
        spawn(async move {
            let futures = (0..5_u64).map(|number| {
                let (running, seen) = (Rc::clone(&running), Rc::clone(&seen));
                async move {
                    running.set(running.get() + 1);
                    seen.set(seen.get().max(running.get()));
                    sleep(Duration::from_millis(50 - 10 * number)).await;
                    running.set(running.get() - 1);
                    number
                }
            });
            result.set(together(2, futures).await);
        });
        app.advance(1.0);
        assert_eq!(results.take(), [0, 1, 2, 3, 4]);
        assert_eq!(most.get(), 2);
    }

    #[test]
    fn nothing_to_do_is_done_at_once() {
        let mut app = Headless::new(100.0, 100.0, 1.0, column);
        let is_done = Rc::new(Cell::new(false));
        let done = Rc::clone(&is_done);
        spawn(async move {
            let none: Vec<std::future::Ready<()>> = Vec::new();
            done.set(together(4, none).await.is_empty());
        });
        app.settle();
        assert!(is_done.get());
    }
}
