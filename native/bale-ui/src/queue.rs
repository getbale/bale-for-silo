//! The picture loader's work queue: the lowest priority number first, then the oldest; waiting jobs can be cancelled.

#[derive(Debug)]
pub struct Queue<T> {
    jobs: Vec<(u64, u32, T)>,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { jobs: Vec::new() }
    }
}

impl<T> Queue<T> {
    pub fn push(&mut self, id: u64, priority: u32, job: T) {
        self.jobs.push((id, priority, job));
    }

    pub fn cancel(&mut self, id: u64) {
        self.jobs.retain(|(other, _, _)| *other != id);
    }

    pub fn pop(&mut self) -> Option<(u64, T)> {
        let next = (0..self.jobs.len()).min_by_key(|&i| self.jobs[i].1)?;
        let (id, _, job) = self.jobs.remove(next);
        Some((id, job))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_most_urgent_then_the_oldest() {
        let mut queue = Queue::default();
        queue.push(1, 5, 'a');
        queue.push(2, 0, 'b');
        queue.push(3, 5, 'c');
        queue.push(4, 0, 'd');
        queue.cancel(4);
        queue.cancel(99);
        assert_eq!(queue.pop(), Some((2, 'b')));
        assert_eq!(queue.pop(), Some((1, 'a')));
        assert_eq!(queue.pop(), Some((3, 'c')));
        assert_eq!(queue.pop(), None);
    }
}
