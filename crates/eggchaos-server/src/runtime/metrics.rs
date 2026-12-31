use super::ControlState;
use eggchaos_core::FAULT_TYPE_NAMES;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex as StdMutex,
    },
};

fn escape_prometheus_label_value(value: &str) -> std::borrow::Cow<'_, str> {
    if value
        .bytes()
        .all(|byte| !matches!(byte, b'\\' | b'"' | b'\n'))
    {
        return std::borrow::Cow::Borrowed(value);
    }

    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            _ => escaped.push(character),
        }
    }
    std::borrow::Cow::Owned(escaped)
}

/// Low-cardinality native metrics counters.
#[derive(Debug, Default)]
pub struct MetricsCounters {
    /// Accepted connection total.
    pub accepted: AtomicU64,
    /// Completed connection total.
    pub completed: AtomicU64,
    /// Rejected connection total (admission limits).
    pub rejected: AtomicU64,
    /// Final outcomes by coarse class (`OUTCOME_CLASS_NAMES` order).
    pub outcomes: [AtomicU64; 8],
    /// Injected graceful termination requests observed at close.
    pub graceful_requests: AtomicU64,
    /// Injected hard-reset requests observed at close.
    pub hard_reset_requests: AtomicU64,
    /// Abortive closes applied at the TCP edge.
    pub reset_applied: AtomicU64,
    /// Abortive closes with no transport to act on.
    pub reset_unsupported: AtomicU64,
    /// Abortive closes attempted but failed.
    pub reset_failed: AtomicU64,
    /// Accepted bytes across all closed connections.
    pub bytes_accepted: AtomicU64,
    /// Forwarded bytes across all closed connections.
    pub bytes_forwarded: AtomicU64,
    /// Discarded bytes across all closed connections.
    pub bytes_discarded: AtomicU64,
    /// Completed live-policy transitions across all closed connections.
    pub transitions: AtomicU64,
    /// V2 schedule runs started (coarse total, no run/fingerprint labels).
    pub schedule_v2_runs: AtomicU64,
    /// V2 schedule events applied (coarse total).
    pub schedule_v2_events: AtomicU64,
    /// V2 schedule events applied after their deadline (`late_by_ns > 0`).
    pub schedule_v2_late_events: AtomicU64,
    /// Bounded per-proxy and activation tables.
    pub tables: StdMutex<MetricTables>,
}

/// Coarse final-outcome classes in counter order.
pub const OUTCOME_CLASS_NAMES: [&str; 8] = [
    "relay_completed",
    "connect_failed",
    "killed_by_operator",
    "service_shutdown",
    "proxy_removed",
    "graceful_termination",
    "hard_reset",
    "relay_error",
];

/// Maximum proxy names retained in metrics tables.
pub const MAX_METRIC_PROXIES: usize = 1024;
/// Maximum (proxy, direction, fault-type) activation series retained.
pub const MAX_METRIC_ACTIVATIONS: usize = 8192;

/// Per-proxy reconciling counters.
#[derive(Debug, Default)]
pub struct PerProxyMetrics {
    /// Connections accepted on this proxy.
    pub accepted: u64,
    /// Connections completed on this proxy.
    pub completed: u64,
    /// Byte counters per direction (0 = upstream, 1 = downstream) as
    /// (accepted, forwarded, discarded).
    pub bytes: [[u64; 3]; 2],
    /// Stream-loss evaluated chunks, dropped chunks, and discarded bytes per direction.
    pub stream_loss: [[u64; 3]; 2],
}

/// Bounded low-cardinality metric tables with overflow buckets, so metric
/// memory stays bounded even if proxy names are created in a loop.
#[derive(Debug, Default)]
pub struct MetricTables {
    pub(super) proxies: HashMap<String, PerProxyMetrics>,
    pub(super) overflow_proxy: PerProxyMetrics,
    pub(super) activations: HashMap<(String, String, String), u64>,
    pub(super) overflow_activations: u64,
}

impl MetricTables {
    fn proxy_entry(&mut self, proxy: &str) -> &mut PerProxyMetrics {
        if self.proxies.contains_key(proxy) {
            return self.proxies.get_mut(proxy).expect("checked");
        }
        if self.proxies.len() >= MAX_METRIC_PROXIES {
            return &mut self.overflow_proxy;
        }
        self.proxies.entry(proxy.to_owned()).or_default()
    }
    /// Record an accepted connection on a proxy.
    pub fn record_accept(&mut self, proxy: &str) {
        self.proxy_entry(proxy).accepted += 1;
    }
    /// Record a completed connection with final byte counters.
    pub fn record_complete(&mut self, proxy: &str, upstream: [u64; 3], downstream: [u64; 3]) {
        let entry = self.proxy_entry(proxy);
        entry.completed += 1;
        for (slot, value) in entry.bytes[0].iter_mut().zip(upstream) {
            *slot = slot.saturating_add(value);
        }
        for (slot, value) in entry.bytes[1].iter_mut().zip(downstream) {
            *slot = slot.saturating_add(value);
        }
    }
    /// Record named stream-loss evidence once from final connection state.
    pub fn record_stream_loss(&mut self, proxy: &str, upstream: [u64; 3], downstream: [u64; 3]) {
        let entry = self.proxy_entry(proxy);
        for (slot, value) in entry.stream_loss[0].iter_mut().zip(upstream) {
            *slot = slot.saturating_add(value);
        }
        for (slot, value) in entry.stream_loss[1].iter_mut().zip(downstream) {
            *slot = slot.saturating_add(value);
        }
    }
    /// Record fault-type activations for one direction.
    pub fn record_activations(&mut self, proxy: &str, direction: &str, activations: [u64; 7]) {
        for (index, count) in activations.iter().enumerate() {
            if *count == 0 {
                continue;
            }
            let key = (
                proxy.to_owned(),
                direction.to_owned(),
                FAULT_TYPE_NAMES[index].to_owned(),
            );
            if let Some(slot) = self.activations.get_mut(&key) {
                *slot = slot.saturating_add(*count);
                continue;
            }
            if self.activations.len() >= MAX_METRIC_ACTIVATIONS {
                self.overflow_activations = self.overflow_activations.saturating_add(*count);
                continue;
            }
            self.activations.insert(key, *count);
        }
    }
}

impl ControlState {
    /// Render low-cardinality Prometheus text. Labels are bounded by
    /// construction: proxy names come from a capped table, directions and
    /// fault types are fixed vocabularies, and no connection ID, peer
    /// address, scenario run, or arbitrary fault ID ever becomes a label.
    #[allow(clippy::too_many_lines)]
    pub async fn metrics_text(&self) -> String {
        use std::fmt::Write as _;
        let mut text = format!(
            "# HELP eggchaos_config_generation Current configuration generation\n# TYPE eggchaos_config_generation gauge\neggchaos_config_generation {}\n# HELP eggchaos_connections_accepted_total Accepted connections\n# TYPE eggchaos_connections_accepted_total counter\neggchaos_connections_accepted_total {}\n# HELP eggchaos_connections_completed_total Completed connections\n# TYPE eggchaos_connections_completed_total counter\neggchaos_connections_completed_total {}\n# HELP eggchaos_connections_rejected_total Rejected connections\n# TYPE eggchaos_connections_rejected_total counter\neggchaos_connections_rejected_total {}\n# HELP eggchaos_connections_active Active connections\n# TYPE eggchaos_connections_active gauge\neggchaos_connections_active {}\n",
            self.generation(),
            self.runtime.metrics.accepted.load(Ordering::Relaxed),
            self.runtime.metrics.completed.load(Ordering::Relaxed),
            self.runtime.metrics.rejected.load(Ordering::Relaxed),
            self.runtime.active.load(Ordering::Relaxed),
        );
        for (index, name) in OUTCOME_CLASS_NAMES.iter().enumerate() {
            let outcome = escape_prometheus_label_value(name);
            let _ = writeln!(
                text,
                "eggchaos_connection_outcomes_total{{outcome=\"{outcome}\"}} {}",
                self.runtime.metrics.outcomes[index].load(Ordering::Relaxed),
            );
        }
        let request_graceful = escape_prometheus_label_value("graceful");
        let request_hard_reset = escape_prometheus_label_value("hard_reset");
        let result_applied = escape_prometheus_label_value("applied");
        let result_unsupported = escape_prometheus_label_value("unsupported");
        let result_failed = escape_prometheus_label_value("failed");
        let flow_accepted = escape_prometheus_label_value("accepted");
        let flow_forwarded = escape_prometheus_label_value("forwarded");
        let flow_discarded = escape_prometheus_label_value("discarded");
        let _ = writeln!(
            text,
            "# HELP eggchaos_termination_requests_total Injected termination requests observed at close\n# TYPE eggchaos_termination_requests_total counter\neggchaos_termination_requests_total{{request=\"{request_graceful}\"}} {}\neggchaos_termination_requests_total{{request=\"{request_hard_reset}\"}} {}\n# HELP eggchaos_reset_results_total Abortive-close outcomes at the TCP edge\n# TYPE eggchaos_reset_results_total counter\neggchaos_reset_results_total{{result=\"{result_applied}\"}} {}\neggchaos_reset_results_total{{result=\"{result_unsupported}\"}} {}\neggchaos_reset_results_total{{result=\"{result_failed}\"}} {}\n# HELP eggchaos_bytes_total Bytes by flow across closed connections\n# TYPE eggchaos_bytes_total counter\neggchaos_bytes_total{{flow=\"{flow_accepted}\"}} {}\neggchaos_bytes_total{{flow=\"{flow_forwarded}\"}} {}\neggchaos_bytes_total{{flow=\"{flow_discarded}\"}} {}\n# HELP eggchaos_policy_transitions_total Completed live-policy transitions\n# TYPE eggchaos_policy_transitions_total counter\neggchaos_policy_transitions_total {}\n# HELP eggchaos_schedule_v2_runs_total V2 schedule runs started\n# TYPE eggchaos_schedule_v2_runs_total counter\neggchaos_schedule_v2_runs_total {}\n# HELP eggchaos_schedule_v2_events_total V2 schedule events applied\n# TYPE eggchaos_schedule_v2_events_total counter\neggchaos_schedule_v2_events_total {}\n# HELP eggchaos_schedule_v2_late_events_total V2 schedule events applied after their deadline\n# TYPE eggchaos_schedule_v2_late_events_total counter\neggchaos_schedule_v2_late_events_total {}",
            self.runtime.metrics.graceful_requests.load(Ordering::Relaxed),
            self.runtime.metrics.hard_reset_requests.load(Ordering::Relaxed),
            self.runtime.metrics.reset_applied.load(Ordering::Relaxed),
            self.runtime.metrics.reset_unsupported.load(Ordering::Relaxed),
            self.runtime.metrics.reset_failed.load(Ordering::Relaxed),
            self.runtime.metrics.bytes_accepted.load(Ordering::Relaxed),
            self.runtime.metrics.bytes_forwarded.load(Ordering::Relaxed),
            self.runtime.metrics.bytes_discarded.load(Ordering::Relaxed),
            self.runtime.metrics.transitions.load(Ordering::Relaxed),
            self.runtime.metrics.schedule_v2_runs.load(Ordering::Relaxed),
            self.runtime.metrics.schedule_v2_events.load(Ordering::Relaxed),
            self.runtime
                .metrics
                .schedule_v2_late_events
                .load(Ordering::Relaxed),
            );
        text.push_str("# HELP eggchaos_stream_loss_chunks_evaluated_total Logical stream-loss chunks evaluated\n# TYPE eggchaos_stream_loss_chunks_evaluated_total counter\n# HELP eggchaos_stream_loss_chunks_dropped_total Logical stream-loss chunks dropped\n# TYPE eggchaos_stream_loss_chunks_dropped_total counter\n# HELP eggchaos_stream_loss_bytes_discarded_total Bytes discarded by stream-loss faults\n# TYPE eggchaos_stream_loss_bytes_discarded_total counter\n");
        let write_stream_loss_samples = |text: &mut String, proxy: &str, samples: [[u64; 3]; 2]| {
            let proxy = escape_prometheus_label_value(proxy);
            for (direction, index) in [("upstream", 0), ("downstream", 1)] {
                let direction = escape_prometheus_label_value(direction);
                for (metric, value) in [
                    (
                        "eggchaos_stream_loss_chunks_evaluated_total",
                        samples[index][0],
                    ),
                    (
                        "eggchaos_stream_loss_chunks_dropped_total",
                        samples[index][1],
                    ),
                    (
                        "eggchaos_stream_loss_bytes_discarded_total",
                        samples[index][2],
                    ),
                ] {
                    let _ = writeln!(
                        text,
                        "{metric}{{proxy=\"{proxy}\",direction=\"{direction}\"}} {value}",
                    );
                }
            }
        };
        {
            let tables = self
                .runtime
                .metrics
                .tables
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut proxies: Vec<_> = tables.proxies.iter().collect();
            proxies.sort_by_key(|(name, _)| *name);
            for (name, entry) in proxies {
                let proxy = escape_prometheus_label_value(name);
                let _ = writeln!(
                    text,
                    "eggchaos_proxy_connections_accepted_total{{proxy=\"{proxy}\"}} {}\neggchaos_proxy_connections_completed_total{{proxy=\"{proxy}\"}} {}",
                    entry.accepted, entry.completed,
                );
                for (direction, index) in [("upstream", 0), ("downstream", 1)] {
                    let direction = escape_prometheus_label_value(direction);
                    for (flow, value) in ["accepted", "forwarded", "discarded"]
                        .iter()
                        .zip(entry.bytes[index])
                    {
                        let flow = escape_prometheus_label_value(flow);
                        let _ = writeln!(
                            text,
                            "eggchaos_proxy_bytes_total{{proxy=\"{proxy}\",direction=\"{direction}\",flow=\"{flow}\"}} {value}",
                        );
                    }
                }
                write_stream_loss_samples(&mut text, name, entry.stream_loss);
            }
            if tables.overflow_proxy.accepted + tables.overflow_proxy.completed > 0 {
                let overflow_proxy = escape_prometheus_label_value("_overflow");
                let _ = writeln!(
                    text,
                    "eggchaos_proxy_connections_accepted_total{{proxy=\"{overflow_proxy}\"}} {}\neggchaos_proxy_connections_completed_total{{proxy=\"{overflow_proxy}\"}} {}",
                    tables.overflow_proxy.accepted, tables.overflow_proxy.completed,
                );
                write_stream_loss_samples(
                    &mut text,
                    &overflow_proxy,
                    tables.overflow_proxy.stream_loss,
                );
            }
            let mut activations: Vec<_> = tables.activations.iter().collect();
            activations.sort();
            for ((proxy, direction, fault_type), count) in activations {
                let proxy = escape_prometheus_label_value(proxy);
                let direction = escape_prometheus_label_value(direction);
                let fault_type = escape_prometheus_label_value(fault_type);
                let _ = writeln!(
                    text,
                    "eggchaos_fault_activations_total{{proxy=\"{proxy}\",direction=\"{direction}\",fault_type=\"{fault_type}\"}} {count}",
                );
            }
            if tables.overflow_activations > 0 {
                let overflow = escape_prometheus_label_value("_overflow");
                let _ = writeln!(
                    text,
                    "eggchaos_fault_activations_total{{proxy=\"{overflow}\",direction=\"{overflow}\",fault_type=\"{overflow}\"}} {}",
                    tables.overflow_activations,
                );
            }
        }
        // Live gauges read directly from policies: per-proxy active
        // connections, queued bytes summed from live evidence, and current
        // policy generations.
        let map = self.runtime.proxies.read().await;
        let evidence = self.runtime.evidence.read().await;
        let connections = self.runtime.connections.read().await;
        let mut names: Vec<_> = map.keys().collect();
        names.sort();
        let mut queued: HashMap<(&str, &str), u64> = HashMap::new();
        for snapshot in connections.values() {
            let Some(record) = evidence.get(&snapshot.id) else {
                continue;
            };
            for (handle, direction) in [
                (&record.upstream, "upstream"),
                (&record.downstream, "downstream"),
            ] {
                let (accepted, forwarded, discarded) = handle.byte_counts();
                let current = accepted.saturating_sub(forwarded.saturating_add(discarded));
                let slot = queued
                    .entry((snapshot.proxy.as_str(), direction))
                    .or_default();
                *slot = slot.saturating_add(current);
            }
        }
        for name in names {
            let entry = &map[name];
            let proxy = escape_prometheus_label_value(name);
            let upstream_direction = escape_prometheus_label_value("upstream");
            let downstream_direction = escape_prometheus_label_value("downstream");
            let upstream = entry.spec.upstream_policy.snapshot();
            let downstream = entry.spec.downstream_policy.snapshot();
            let _ = writeln!(
                text,
                "eggchaos_proxy_connections_active{{proxy=\"{proxy}\"}} {}\neggchaos_proxy_policy_generation{{proxy=\"{proxy}\",direction=\"{upstream_direction}\"}} {}\neggchaos_proxy_policy_generation{{proxy=\"{proxy}\",direction=\"{downstream_direction}\"}} {}\neggchaos_proxy_queue_bytes{{proxy=\"{proxy}\",direction=\"{upstream_direction}\"}} {}\neggchaos_proxy_queue_bytes{{proxy=\"{proxy}\",direction=\"{downstream_direction}\"}} {}",
                entry.active.load(Ordering::Relaxed),
                upstream.generation,
                downstream.generation,
                queued.get(&(name.as_str(), "upstream")).copied().unwrap_or(0),
                queued.get(&(name.as_str(), "downstream")).copied().unwrap_or(0),
            );
        }
        drop(connections);
        drop(evidence);
        drop(map);
        let datagram_proxies = self.runtime.datagrams.proxies().await;
        let datagram_evidence = self.runtime.datagrams.all_associations().await;
        text.push_str("# HELP eggchaos_datagram_associations_active Active UDP client associations\n# TYPE eggchaos_datagram_associations_active gauge\n");
        text.push_str("# HELP eggchaos_datagram_evidence Current plus retained association evidence; kind labels are fixed\n# TYPE eggchaos_datagram_evidence gauge\n");
        text.push_str("# HELP eggchaos_datagram_fault_activations Current plus retained datagram fault activations\n# TYPE eggchaos_datagram_fault_activations gauge\n");
        text.push_str("# HELP eggchaos_datagram_proxy_drops Proxy-level UDP admission/drop observations\n# TYPE eggchaos_datagram_proxy_drops gauge\n");
        text.push_str("# HELP eggchaos_datagram_administrative_discards Queued datagrams discarded by operator lifecycle actions\n# TYPE eggchaos_datagram_administrative_discards gauge\n");
        for proxy in &datagram_proxies {
            let proxy_name = escape_prometheus_label_value(&proxy.name);
            let _ = writeln!(
                text,
                "eggchaos_datagram_associations_active{{proxy=\"{proxy_name}\"}} {}",
                proxy.active_associations
            );
            for (kind, value) in [
                ("oversize", proxy.oversize_datagrams),
                ("capacity_rejection", proxy.association_capacity_rejections),
                ("ingress_queue_overflow", proxy.ingress_queue_overflow),
                (
                    "association_setup_failure",
                    proxy.association_setup_failures,
                ),
            ] {
                let kind = escape_prometheus_label_value(kind);
                let _ = writeln!(
                    text,
                    "eggchaos_datagram_proxy_drops{{proxy=\"{proxy_name}\",kind=\"{kind}\"}} {value}",
                );
            }
            let administrative_discards = datagram_evidence
                .iter()
                .filter(|association| association.proxy == proxy.name)
                .fold(0u64, |total, association| {
                    total.saturating_add(association.administrative_discards)
                });
            let _ = writeln!(text, "eggchaos_datagram_administrative_discards{{proxy=\"{proxy_name}\"}} {administrative_discards}");
            for direction in ["upstream", "downstream"] {
                let direction_label = escape_prometheus_label_value(direction);
                let mut totals = [0u64; 12];
                let mut activations = [0u64; 6];
                for association in datagram_evidence
                    .iter()
                    .filter(|association| association.proxy == proxy.name)
                {
                    let evidence = if direction == "upstream" {
                        &association.upstream_evidence
                    } else {
                        &association.downstream_evidence
                    };
                    totals[0] = totals[0].saturating_add(evidence.admitted_datagrams);
                    totals[1] = totals[1].saturating_add(evidence.admitted_bytes);
                    totals[2] = totals[2].saturating_add(evidence.emitted_datagrams);
                    totals[3] = totals[3].saturating_add(evidence.emitted_bytes);
                    totals[4] = totals[4].saturating_add(evidence.configured_loss);
                    totals[5] = totals[5].saturating_add(evidence.queue_overflow);
                    totals[6] = totals[6].saturating_add(evidence.duplicated_copies);
                    totals[7] = totals[7].saturating_add(evidence.corrupted_candidates);
                    totals[8] = totals[8].saturating_add(evidence.queued_datagrams);
                    totals[9] = totals[9].saturating_add(evidence.queued_bytes);
                    totals[10] = totals[10].saturating_add(evidence.high_water_datagrams);
                    totals[11] = totals[11].saturating_add(evidence.high_water_bytes);
                    for (slot, value) in activations.iter_mut().zip(evidence.fault_activations) {
                        *slot = slot.saturating_add(value);
                    }
                }
                for (kind, value) in [
                    "ingress_datagrams",
                    "ingress_bytes",
                    "egress_datagrams",
                    "egress_bytes",
                    "configured_loss",
                    "queue_overflow",
                    "duplicated_copies",
                    "corrupted_candidates",
                    "queued_datagrams",
                    "queued_bytes",
                    "high_water_datagrams",
                    "high_water_bytes",
                ]
                .into_iter()
                .zip(totals)
                {
                    let kind = escape_prometheus_label_value(kind);
                    let _ = writeln!(text, "eggchaos_datagram_evidence{{proxy=\"{proxy_name}\",direction=\"{direction_label}\",kind=\"{kind}\"}} {value}");
                }
                for (fault_type, value) in eggchaos_core::DATAGRAM_FAULT_TYPE_NAMES
                    .into_iter()
                    .zip(activations)
                {
                    let fault_type = escape_prometheus_label_value(fault_type);
                    let _ = writeln!(text, "eggchaos_datagram_fault_activations{{proxy=\"{proxy_name}\",direction=\"{direction_label}\",fault_type=\"{fault_type}\"}} {value}");
                }
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_loss_metrics_are_bounded_and_do_not_extend_legacy_activations() {
        let mut tables = MetricTables::default();
        tables.record_stream_loss("p", [0, 0, 0], [4, 0, 0]);
        tables.record_stream_loss("p", [0, 0, 0], [4, 4, 32 * 1024]);
        let proxy = &tables.proxies["p"];
        assert_eq!(proxy.stream_loss[1], [8, 4, 32 * 1024]);
        assert_eq!(proxy.stream_loss[0], [0; 3]);
        assert!(tables.activations.is_empty());

        for index in 0..=MAX_METRIC_PROXIES {
            tables.record_stream_loss(&format!("proxy-{index}"), [1, 1, 10], [2, 2, 20]);
        }
        assert_eq!(tables.proxies.len(), MAX_METRIC_PROXIES);
        assert_eq!(tables.overflow_proxy.stream_loss[0], [2, 2, 20]);
        assert_eq!(tables.overflow_proxy.stream_loss[1], [4, 4, 40]);
    }
}

#[cfg(test)]
mod prometheus_label_tests {
    use super::escape_prometheus_label_value;

    #[test]
    fn escapes_backslash_quote_and_newline_without_allocating_for_plain_values() {
        assert!(matches!(
            escape_prometheus_label_value("plain"),
            std::borrow::Cow::Borrowed("plain")
        ));
        assert_eq!(
            escape_prometheus_label_value("backslash\\ quote\" newline\n"),
            "backslash\\\\ quote\\\" newline\\n"
        );
    }
}
