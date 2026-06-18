use dashmap::DashMap;
use governor::{
    clock::DefaultClock,
    state::{InMemoryState, NotKeyed},
    Quota, RateLimiter as GovernorRateLimiter,
};
use nonzero_ext::nonzero;
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::sync::Arc;

type IpRateLimiter = GovernorRateLimiter<NotKeyed, InMemoryState, DefaultClock>;

pub struct RateLimiter {
    limiters: DashMap<IpAddr, Arc<IpRateLimiter>>,
    requests_per_second: u64,
}

impl RateLimiter {
    pub fn new(requests_per_second: u64) -> Self {
        Self {
            limiters: DashMap::new(),
            requests_per_second,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.requests_per_second > 0
    }

    pub fn check(&self, ip: IpAddr) -> bool {
        if !self.is_enabled() {
            return true;
        }

        let rps = self.requests_per_second.min(u32::MAX as u64) as u32;
        let quota = Quota::per_second(NonZeroU32::new(rps).unwrap_or(nonzero!(1u32)));

        let limiter = self
            .limiters
            .entry(ip)
            .or_insert_with(|| Arc::new(GovernorRateLimiter::direct(quota)))
            .clone();

        limiter.check().is_ok()
    }
}
