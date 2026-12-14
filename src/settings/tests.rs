use super::*;

#[test]
fn missing_fields_take_defaults() {
    let s: Settings = serde_json::from_str(r#"{ "compact": true }"#).unwrap();
    assert!(s.compact);
    assert_eq!(s.live_matches, 5);
    assert_eq!(s.live_queue, QueueFilter::Competitive);
}

#[test]
fn queue_filter() {
    assert!(QueueFilter::All.accepts("deathmatch"));
    assert!(QueueFilter::Competitive.accepts("competitive"));
    assert!(!QueueFilter::Competitive.accepts("unrated"));
    assert_eq!(QueueFilter::All.api_value(), None);
}
