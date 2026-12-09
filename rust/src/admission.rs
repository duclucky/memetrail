use std::{
    ops::{Deref, DerefMut},
    time::Duration,
};
use tokio::sync::{Mutex, MutexGuard, Semaphore, SemaphorePermit};

pub(crate) const MAX_PENDING: usize = 16;
const WAIT_BUDGET: Duration = Duration::from_secs(20);

pub(crate) struct Guard<'a, T> {
    value: MutexGuard<'a, T>,
    _permit: SemaphorePermit<'a>,
}
impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}
pub(crate) async fn lock<'a, T>(
    value: &'a Mutex<T>,
    slots: &'a Semaphore,
) -> Result<Guard<'a, T>, ()> {
    lock_for(value, slots, WAIT_BUDGET).await
}
async fn lock_for<'a, T>(
    value: &'a Mutex<T>,
    slots: &'a Semaphore,
    budget: Duration,
) -> Result<Guard<'a, T>, ()> {
    let permit = slots.try_acquire().map_err(|_| ())?;
    let guard = tokio::time::timeout(budget, value.lock())
        .await
        .map_err(|_| ())?;
    Ok(Guard {
        value: guard,
        _permit: permit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn admission_is_bounded_and_released_after_success() {
        let value = Mutex::new(1);
        let slots = Semaphore::new(1);
        let mut first = lock(&value, &slots).await.unwrap();
        *first = 2;
        assert!(lock(&value, &slots).await.is_err());
        drop(first);
        assert_eq!(*lock(&value, &slots).await.unwrap(), 2);
        assert_eq!(slots.available_permits(), 1);
    }
    #[tokio::test]
    async fn waiting_deadline_does_not_leak_admission() {
        let value = Mutex::new(1);
        let slots = Semaphore::new(1);
        let held = value.lock().await;
        assert!(
            lock_for(&value, &slots, Duration::from_millis(10))
                .await
                .is_err()
        );
        assert_eq!(slots.available_permits(), 1);
        drop(held);
        assert!(lock(&value, &slots).await.is_ok());
    }
    #[tokio::test]
    async fn cancelled_waiter_does_not_leak_admission() {
        let value = std::sync::Arc::new(Mutex::new(1));
        let slots = std::sync::Arc::new(Semaphore::new(1));
        let held = value.lock().await;
        let v = value.clone();
        let s = slots.clone();
        let task = tokio::spawn(async move {
            let _guard = lock(&v, &s).await;
        });
        tokio::time::timeout(Duration::from_millis(200), async {
            while slots.available_permits() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(slots.available_permits(), 1);
        drop(held);
    }
}
