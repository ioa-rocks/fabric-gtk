use super::*;
use crate::monitor::Health;
use serde_json::{from_value, json};

fn sample() -> Snapshot {
    Snapshot {
        node: Some(Ok(from_value(json!({
            "local":"desk","circle":"private-circle","agent":"test","nat":"unknown",
            "overlay":false,"dns":false,"queue_host":false,"relay":false,"listed":false,
            "vault":true,"astral":true,"members":[
                {"peer":"laptop","name":"private-device","expires_soon":false,"ip_conflict":false,
                 "links":[{"path":"direct","transport":"tcp","rtt_ms":1.2}]}
            ]
        }))
        .unwrap())),
        buckets: Some(Ok(from_value(json!([{
            "id":"private-id","name":"private-bucket","files":5,"held":3,"objects":5,
            "folder":"/private/path","participation":"pull",
            "peers":[{"peer_id":"laptop","name":"private-device","at":1,"mode":"full",
                "folder":false,"files":5,"held":5,"connected":true}]
        }]))
        .unwrap())),
        astral: Some(Ok(from_value(json!({
            "hosted":[{"name":"subject:private","delivery":"board","last_seq":1,"pending":0}],
            "outbox":0,"placements":[{"name":"subject:remote","host":"laptop","selected":true}]
        }))
        .unwrap())),
    }
}

#[test]
fn stable_samples_ignore_rtt_and_report_time_but_capture_changes() {
    let mut data = sample();
    let mut log = Diagnostics::default();
    for service in Service::ALL {
        log.record(&data, service, Duration::ZERO);
    }
    data.node.as_mut().unwrap().as_mut().unwrap().members[0].links[0].rtt_ms = Some(2.7);
    data.buckets.as_mut().unwrap().as_mut().unwrap()[0].peers[0].at += 1;
    for service in Service::ALL {
        log.record(&data, service, Duration::from_millis(13));
    }
    assert_eq!(log.recent.len(), 3);
    data.node.as_mut().unwrap().as_mut().unwrap().members[0]
        .links
        .clear();
    data.buckets.as_mut().unwrap().as_mut().unwrap()[0].held = 5;
    data.astral.as_mut().unwrap().as_mut().unwrap().hosted[0].last_seq = Some(2);
    for service in Service::ALL {
        log.record(&data, service, Duration::from_millis(2));
    }
    assert_eq!(log.recent.len(), 6);
    assert!(log.recent[0].detail.contains("2 posts"));
    assert!(log.recent[1].detail.contains("5 / 5 local"));
    assert!(log.recent[2].detail.contains("offline"));
    let summary = log.summary();
    assert!(summary.contains("2 posts"));
    assert!(summary.contains("5 / 5 local"));
    assert!(!summary.contains("private") && !summary.contains("laptop"));
}

#[test]
fn repeated_errors_and_disabled_services_do_not_create_a_stream_of_alarms() {
    let mut data = sample();
    let mut log = Diagnostics::default();
    let saved = data.astral.replace(Err("/private/path".into()));
    for _ in 0..3 {
        log.record(&data, Service::Astral, Duration::ZERO);
    }
    assert_eq!(log.recent.len(), 1);
    assert!(log.recent[0].warning);
    assert!(!log.summary().contains("private"));
    assert_eq!(data.health(), Health::Attention);
    data.astral = saved;
    log.record(&data, Service::Astral, Duration::ZERO);
    assert_eq!(log.recent[0].title, "Recovered");
    let n = data.node.as_mut().unwrap().as_mut().unwrap();
    n.vault = false;
    n.astral = Some(false);
    data.buckets = Some(Err("missing socket".into()));
    data.astral = Some(Err("missing socket".into()));
    for s in Service::ALL {
        log.record(&data, s, Duration::ZERO);
    }
    assert_eq!(data.health(), Health::Connected);
    assert_eq!(log.summary().matches("Disabled").count(), 2);
    assert!(!log.recent[0].warning);
}

#[test]
fn recent_history_is_bounded_and_keeps_the_latest_sample() {
    let mut data = sample();
    let mut log = Diagnostics::default();
    for n in 0..=LIMIT {
        data.astral.as_mut().unwrap().as_mut().unwrap().outbox = n as u64;
        log.record(&data, Service::Astral, Duration::ZERO);
    }
    assert_eq!(log.recent.len(), LIMIT);
    assert!(log.recent[0].detail.contains(&format!("{LIMIT} queued")));
}
