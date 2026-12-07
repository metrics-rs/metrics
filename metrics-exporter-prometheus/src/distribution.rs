use std::num::NonZeroU32;
use std::time::Duration;
use std::{collections::HashMap, sync::Arc};

use quanta::Instant;

use crate::common::Matcher;
use crate::native_histogram::{NativeHistogram, NativeHistogramConfig};

use metrics_util::{
    storage::{Histogram, Summary},
    Quantile,
};

const DEFAULT_SUMMARY_BUCKET_COUNT: NonZeroU32 = match NonZeroU32::new(3) {
    Some(v) => v,
    None => unreachable!(),
};
const DEFAULT_SUMMARY_BUCKET_DURATION: Duration = Duration::from_secs(20);

/// Distribution type.
#[derive(Clone, Debug)]
pub enum Distribution {
    /// A Prometheus histogram.
    ///
    /// Exposes "bucketed" values to Prometheus, counting the number of samples
    /// below a given threshold i.e. 100 requests faster than 20ms, 1000 requests
    /// faster than 50ms, etc.
    Histogram(Histogram),
    /// A Prometheus summary.
    ///
    /// Computes and exposes value quantiles directly to Prometheus i.e. 50% of
    /// requests were faster than 200ms, and 99% of requests were faster than
    /// 1000ms, etc.
    Summary(RollingSummary, Arc<Vec<Quantile>>, f64),
    /// A Prometheus native histogram.
    ///
    /// Uses exponential buckets to efficiently represent histogram data without
    /// requiring predefined bucket boundaries.
    NativeHistogram(NativeHistogram),
}

impl Distribution {
    /// Creates a histogram distribution.
    ///
    /// # Panics
    ///
    /// Panics if `buckets` is empty.
    pub fn new_histogram(buckets: &[f64]) -> Distribution {
        let hist = Histogram::new(buckets).expect("buckets should never be empty");
        Distribution::Histogram(hist)
    }

    /// Creates a summary distribution.
    pub fn new_summary(
        quantiles: Arc<Vec<Quantile>>,
        bucket_duration: Duration,
        bucket_count: NonZeroU32,
    ) -> Distribution {
        Distribution::Summary(RollingSummary::new(bucket_count, bucket_duration), quantiles, 0.0)
    }

    /// Creates a native histogram distribution.
    pub fn new_native_histogram(config: NativeHistogramConfig) -> Distribution {
        let hist = NativeHistogram::new(config);
        Distribution::NativeHistogram(hist)
    }

    /// Records the given `samples` in the current distribution.
    pub fn record_samples(&mut self, samples: &[(f64, Instant)]) {
        match self {
            Distribution::Histogram(hist) => {
                hist.record_many(samples.iter().map(|(sample, _ts)| sample));
            }
            Distribution::Summary(hist, _, sum) => {
                for (sample, ts) in samples {
                    hist.add(*sample, *ts);
                    *sum += *sample;
                }
            }
            Distribution::NativeHistogram(hist) => {
                for (sample, _ts) in samples {
                    hist.observe(*sample);
                }
            }
        }
    }
}

/// Builds distributions for metric names based on a set of configured overrides.
#[derive(Debug)]
pub struct DistributionBuilder {
    quantiles: Arc<Vec<Quantile>>,
    buckets: Option<Vec<f64>>,
    bucket_duration: Option<Duration>,
    bucket_count: Option<NonZeroU32>,
    bucket_overrides: Option<Vec<(Matcher, Vec<f64>)>>,
    native_histogram_overrides: Option<Vec<(Matcher, NativeHistogramConfig)>>,
}

impl DistributionBuilder {
    /// Creates a new instance of `DistributionBuilder`.
    pub fn new(
        quantiles: Vec<Quantile>,
        bucket_duration: Option<Duration>,
        buckets: Option<Vec<f64>>,
        bucket_count: Option<NonZeroU32>,
        bucket_overrides: Option<HashMap<Matcher, Vec<f64>>>,
        native_histogram_overrides: Option<HashMap<Matcher, NativeHistogramConfig>>,
    ) -> DistributionBuilder {
        DistributionBuilder {
            quantiles: Arc::new(quantiles),
            bucket_duration,
            buckets,
            bucket_count,
            bucket_overrides: bucket_overrides.map(|entries| {
                let mut matchers = entries.into_iter().collect::<Vec<_>>();
                matchers.sort_by(|a, b| a.0.cmp(&b.0));
                matchers
            }),
            native_histogram_overrides: native_histogram_overrides.map(|entries| {
                let mut matchers = entries.into_iter().collect::<Vec<_>>();
                matchers.sort_by(|a, b| a.0.cmp(&b.0));
                matchers
            }),
        }
    }

    /// Returns a distribution for the given metric key.
    pub fn get_distribution(&self, name: &str) -> Distribution {
        // Check for native histogram overrides first (highest priority)
        if let Some(ref overrides) = self.native_histogram_overrides {
            for (matcher, config) in overrides {
                if matcher.matches(name) {
                    return Distribution::new_native_histogram(config.clone());
                }
            }
        }

        // Check for histogram bucket overrides
        if let Some(ref overrides) = self.bucket_overrides {
            for (matcher, buckets) in overrides {
                if matcher.matches(name) {
                    return Distribution::new_histogram(buckets);
                }
            }
        }

        // Check for global histogram buckets
        if let Some(ref buckets) = self.buckets {
            return Distribution::new_histogram(buckets);
        }

        // Default to summary
        let b_duration = self.bucket_duration.unwrap_or(DEFAULT_SUMMARY_BUCKET_DURATION);
        let b_count = self.bucket_count.unwrap_or(DEFAULT_SUMMARY_BUCKET_COUNT);

        Distribution::new_summary(self.quantiles.clone(), b_duration, b_count)
    }

    /// Returns the distribution type for the given metric key.
    pub fn get_distribution_type(&self, name: &str) -> &'static str {
        // Check for native histogram overrides first (highest priority)
        if let Some(ref overrides) = self.native_histogram_overrides {
            for (matcher, _) in overrides {
                if matcher.matches(name) {
                    return "native_histogram";
                }
            }
        }

        // Check for regular histogram buckets
        if self.buckets.is_some() {
            return "histogram";
        }

        if let Some(ref overrides) = self.bucket_overrides {
            for (matcher, _) in overrides {
                if matcher.matches(name) {
                    return "histogram";
                }
            }
        }

        "summary"
    }
}

#[derive(Clone, Debug)]
struct Bucket {
    slot: i128,
    summary: Summary,
}

/// A `RollingSummary` manages a list of [Summary] so that old results can be expired.
#[derive(Clone, Debug)]
pub struct RollingSummary {
    // Newest slot first. Missing slots do not require an empty bucket.
    buckets: Vec<Bucket>,
    // Slots are signed so a late sample can precede the first observation.
    origin: Option<Instant>,
    max_buckets: i128,
    bucket_duration: Duration,
    // Total samples since creation of this summary.  This is separate from the Summary since it is
    // never reset.
    count: usize,
}

impl Default for RollingSummary {
    fn default() -> Self {
        RollingSummary::new(DEFAULT_SUMMARY_BUCKET_COUNT, DEFAULT_SUMMARY_BUCKET_DURATION)
    }
}

impl RollingSummary {
    /// Create a new `RollingSummary` with the given number of `buckets` and `bucket-duration`.
    ///
    /// The summary will store quantiles over `buckets * bucket_duration` seconds.
    pub fn new(buckets: std::num::NonZeroU32, bucket_duration: Duration) -> RollingSummary {
        assert!(!bucket_duration.is_zero());
        RollingSummary {
            buckets: Vec::with_capacity(buckets.get() as usize),
            origin: None,
            max_buckets: i128::from(buckets.get()),
            bucket_duration,
            count: 0,
        }
    }

    fn slot(&self, origin: Instant, time: Instant) -> i128 {
        let offset = match time.checked_duration_since(origin) {
            Some(duration) => duration.as_nanos() as i128,
            None => -((origin - time).as_nanos() as i128),
        };
        offset.div_euclid(self.bucket_duration.as_nanos() as i128)
    }

    /// Add a sample `value` to the `RollingSummary` at the time `now`.
    pub fn add(&mut self, value: f64, now: Instant) {
        // The count is incremented even if this value is too old to be saved in any bucket.
        self.count += 1;

        let origin = *self.origin.get_or_insert(now);
        let mut slot = self.slot(origin, now);
        if let Some(latest) = self.buckets.first() {
            if slot - latest.slot >= self.max_buckets {
                // Re-anchor after a gap that expired every bucket.
                self.buckets.clear();
                self.origin = Some(now);
                slot = 0;
            } else if latest.slot - slot >= self.max_buckets {
                return;
            }
        }

        match self.buckets.binary_search_by(|bucket| slot.cmp(&bucket.slot)) {
            Ok(index) => self.buckets[index].summary.add(value),
            Err(index) => {
                let latest = self.buckets.first().map_or(slot, |bucket| bucket.slot.max(slot));
                let cutoff = latest - self.max_buckets;
                self.buckets.truncate(self.buckets.partition_point(|bucket| bucket.slot > cutoff));

                let mut summary = Summary::with_defaults();
                summary.add(value);
                self.buckets.insert(index, Bucket { slot, summary });
            }
        }
    }

    /// Return a merged Summary of all items that are valid at `now`.
    ///
    /// # Warning
    ///
    /// The snapshot `Summary::count()` contains the total number of values considered in the
    /// Snapshot, which is not the full count of the `RollingSummary`.  Use `RollingSummary::count()`
    /// instead.
    pub fn snapshot(&self, now: Instant) -> Summary {
        let mut acc = Summary::with_defaults();
        let Some(origin) = self.origin else {
            return acc;
        };
        let cutoff = self.slot(origin, now) - self.max_buckets;
        for bucket in self.buckets.iter().take_while(|bucket| bucket.slot > cutoff) {
            acc.merge(&bucket.summary).expect("merge can only fail if summary config inconsistent");
        }
        acc
    }

    /// Whether or not this summary is empty.
    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    /// Gets the totoal number of samples this summary has seen so far.
    pub fn count(&self) -> usize {
        self.count
    }

    #[cfg(test)]
    fn buckets(&self) -> &Vec<Bucket> {
        &self.buckets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use quanta::Clock;

    #[test]
    fn new_rolling_summary() {
        let summary = RollingSummary::default();

        assert_eq!(0, summary.buckets().len());
        assert_eq!(0, summary.count());
        assert!(summary.is_empty());
    }

    #[test]
    fn empty_snapshot() {
        let (clock, _mock) = Clock::mock();
        let summary = RollingSummary::default();
        let snapshot = summary.snapshot(clock.now());

        assert_eq!(0, snapshot.count());
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(f64::INFINITY, snapshot.min());
            assert_eq!(f64::NEG_INFINITY, snapshot.max());
        }
        assert_eq!(None, snapshot.quantile(0.5));
    }

    #[test]
    fn snapshot() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));

        let mut summary = RollingSummary::default();
        summary.add(42.0, clock.now());
        mock.increment(Duration::from_secs(20));
        summary.add(42.0, clock.now());
        mock.increment(Duration::from_secs(20));
        summary.add(42.0, clock.now());

        let snapshot = summary.snapshot(clock.now());

        #[allow(clippy::float_cmp)]
        {
            assert_eq!(42.0, snapshot.min());
            assert_eq!(42.0, snapshot.max());
        }
        // 42 +/- (42 * 0.0001)
        assert!(Some(41.9958) < snapshot.quantile(0.5));
        assert!(Some(42.0042) > snapshot.quantile(0.5));
    }

    #[test]
    fn add_first_value() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));

        let mut summary = RollingSummary::default();
        summary.add(42.0, clock.now());

        assert_eq!(1, summary.buckets().len());
        assert_eq!(1, summary.count());
        assert!(!summary.is_empty());
    }

    #[test]
    fn add_new_head() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));

        let mut summary = RollingSummary::default();
        summary.add(42.0, clock.now());
        mock.increment(Duration::from_secs(20));
        summary.add(42.0, clock.now());

        assert_eq!(2, summary.buckets().len());
    }

    #[test]
    fn truncate_old_buckets() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));

        let mut summary = RollingSummary::default();
        summary.add(42.0, clock.now());

        for _ in 0..3 {
            mock.increment(Duration::from_secs(20));
            summary.add(42.0, clock.now());
        }

        assert_eq!(3, summary.buckets().len());
    }

    #[test]
    fn retains_out_of_order_samples_in_the_rolling_window() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(4));
        let newest = clock.now();
        mock.decrement(Duration::from_secs(1));
        let older = clock.now();

        let mut summary = RollingSummary::new(NonZeroU32::new(2).unwrap(), Duration::from_secs(5));
        summary.add(100.0, newest);
        summary.add(7.0, older);

        let snapshot = summary.snapshot(newest);
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(7.0), snapshot.quantile(0.0));
        assert_eq!(Some(100.0), snapshot.quantile(1.0));

        let next_bucket = newest + Duration::from_secs(5);
        summary.add(200.0, next_bucket);
        summary.add(1.0, older);

        let snapshot = summary.snapshot(next_bucket);
        assert_eq!(4, summary.count());
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(100.0), snapshot.quantile(0.0));
        assert_eq!(Some(200.0), snapshot.quantile(1.0));
        assert_eq!(0, summary.snapshot(next_bucket + Duration::from_secs(10)).count());
    }

    #[test]
    fn inserts_missing_bucket_between_existing_buckets() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));
        let start = clock.now();
        let width = Duration::from_secs(20);
        let mut summary = RollingSummary::new(NonZeroU32::new(3).unwrap(), width);
        summary.add(10.0, start);
        summary.add(30.0, start + width * 2);
        summary.add(20.0, start + width);

        assert_eq!(3, summary.snapshot(start + width * 2).count());
        let snapshot = summary.snapshot(start + width * 3);
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(20.0), snapshot.quantile(0.0));
    }
}
