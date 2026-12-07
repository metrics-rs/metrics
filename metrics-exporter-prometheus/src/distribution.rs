use std::convert::TryFrom;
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
    index: i128,
    summary: Summary,
}

/// A `RollingSummary` manages a list of [Summary] so that old results can be expired.
#[derive(Clone, Debug)]
pub struct RollingSummary {
    // Buckets are ordered with the latest buckets first.  There may be gaps in the bucket list.
    buckets: Vec<Bucket>,
    // Anchor for bucket indices.  Observations before the anchor have negative indices.
    bucket_origin: Option<Instant>,
    // Maximum number of buckets to track.
    max_buckets: usize,
    // Duration of values stored per bucket.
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
        let max_buckets = buckets.get() as usize;

        RollingSummary {
            buckets: Vec::with_capacity(max_buckets),
            bucket_origin: None,
            max_buckets,
            bucket_duration,
            count: 0,
        }
    }

    fn bucket_index(&self, origin: Instant, time: Instant) -> i128 {
        let width = self.bucket_duration.as_nanos();
        let (index, sign) = if time >= origin {
            ((time - origin).as_nanos() / width, 1)
        } else {
            // Round toward the earlier bucket when the sample precedes the anchor.
            ((origin - time).as_nanos().div_ceil(width), -1)
        };
        i128::try_from(index).expect("bucket index fits in i128") * sign
    }

    /// Add a sample `value` to the `RollingSummary` at the time `now`.
    pub fn add(&mut self, value: f64, now: Instant) {
        // The count is incremented even if this value is too old to be saved in any bucket.
        self.count += 1;

        let origin = *self.bucket_origin.get_or_insert(now);
        let mut bucket_index = self.bucket_index(origin, now);
        let max_buckets = self.max_buckets as i128;

        if let Some(newest) = self.buckets.first() {
            if bucket_index <= newest.index - max_buckets {
                return;
            }

            if bucket_index >= newest.index + max_buckets {
                // Start a new window if all the existing buckets have expired.
                self.buckets.clear();
                self.bucket_origin = Some(now);
                bucket_index = 0;
            } else if bucket_index > newest.index {
                let cutoff = bucket_index - max_buckets;
                self.buckets.retain(|bucket| bucket.index > cutoff);
            }
        }

        // Add to an existing bucket, or insert a new one in timestamp order.
        let mut insert_at = self.buckets.len();
        for (index, bucket) in self.buckets.iter_mut().enumerate() {
            if bucket.index == bucket_index {
                bucket.summary.add(value);
                return;
            }

            if bucket.index < bucket_index {
                insert_at = index;
                break;
            }
        }

        let mut summary = Summary::with_defaults();
        summary.add(value);
        self.buckets.insert(insert_at, Bucket { index: bucket_index, summary });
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
        let Some(origin) = self.bucket_origin else {
            return acc;
        };
        let cutoff = self.bucket_index(origin, now) - self.max_buckets as i128;
        for bucket in &self.buckets {
            if bucket.index <= cutoff {
                break;
            }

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
    fn add_value_ts_before_first_bucket() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(4));
        let newest = clock.now();
        mock.decrement(Duration::from_secs(1));
        let older = clock.now();

        let bucket_count = NonZeroU32::new(2).unwrap();
        let bucket_width = Duration::from_secs(5);

        let mut summary = RollingSummary::new(bucket_count, bucket_width);
        summary.add(100.0, newest);
        summary.add(7.0, older);

        let snapshot = summary.snapshot(newest);
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(7.0), snapshot.quantile(0.0));
        assert_eq!(Some(100.0), snapshot.quantile(1.0));

        let next_bucket = newest + bucket_width;
        summary.add(200.0, next_bucket);
        summary.add(1.0, older);

        let snapshot = summary.snapshot(next_bucket);
        assert_eq!(4, summary.count());
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(100.0), snapshot.quantile(0.0));
        assert_eq!(Some(200.0), snapshot.quantile(1.0));
        assert_eq!(0, summary.snapshot(next_bucket + bucket_width * 2).count());
    }

    #[test]
    fn add_value_ts_between_buckets() {
        let (clock, mock) = Clock::mock();
        mock.increment(Duration::from_secs(3600));
        let start = clock.now();
        let bucket_count = NonZeroU32::new(3).unwrap();
        let bucket_width = Duration::from_secs(20);

        let mut summary = RollingSummary::new(bucket_count, bucket_width);
        summary.add(10.0, start);
        summary.add(30.0, start + bucket_width * 2);
        summary.add(20.0, start + bucket_width);

        assert_eq!(3, summary.snapshot(start + bucket_width * 2).count());
        let snapshot = summary.snapshot(start + bucket_width * 3);
        assert_eq!(2, snapshot.count());
        assert_eq!(Some(20.0), snapshot.quantile(0.0));
    }
}
