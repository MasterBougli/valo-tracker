use super::*;

#[test]
fn parse_lockfile() {
    let lock = Lockfile::parse("Riot Client:12345:54321:s3cr3t:https\n").unwrap();
    assert_eq!(lock.port, 54321);
    assert_eq!(lock.password, "s3cr3t");
    assert!(Lockfile::parse("garbage").is_err());
}

#[test]
fn deployment_from_args() {
    let args = vec![
        "-ares-deployment=br".to_string(),
        "-config-endpoint=https://shared.na.a.pvp.net".to_string(),
    ];
    let dep = Deployment::from_launch_args(&args).unwrap();
    assert_eq!(dep.region, "br");
    assert_eq!(dep.shard, "na");
    assert_eq!(Deployment::from_launch_args(&[]), None);
}

#[test]
fn deployment_from_region_maps_shards() {
    assert_eq!(Deployment::from_region("latam").shard, "na");
    assert_eq!(Deployment::from_region("eu").shard, "eu");
}

#[test]
fn env_from_log() {
    let log = "[2026.12.13] LogShooter: CI server version: release-13.11-shipping-8-6022148\n\
               foo https://glz-eu-1.eu.a.pvp.net/session bar\n";
    assert_eq!(
        client_version_from_log(log).as_deref(),
        Some("release-13.11-shipping-8-6022148")
    );
    let dep = Deployment::from_log(log).unwrap();
    assert_eq!((dep.region.as_str(), dep.shard.as_str()), ("eu", "eu"));
}
