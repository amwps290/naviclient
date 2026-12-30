use super::*;
use crate::offline::OfflineOutbox;
use crate::test_support::http::{success, Server};
use serde_json::json;

#[tokio::test]
async fn only_confirmed_writes_are_removed_and_ambiguous_plays_are_not_repeated() {
    let dir = tempfile::tempdir().unwrap();
    let ok = success(json!({"subsonic-response": {"status": "ok"}}));
    let server = Server::new(vec![
        (502, "lost upstream".into()),
        ok.clone(),
        success(json!({"subsonic-response": {"status": "failed", "error": {"code": 40}}})),
        (200, "truncated".into()),
        ok,
    ]);
    let api = MusicSource::opensubsonic("a", &server.url(""), "user", "pass").unwrap();
    let source = api.id();
    let key = FavoriteKey::new(FavoriteKind::Song, "track");
    let mut outbox = OfflineOutbox::open(dir.path());
    outbox
        .push(PendingSyncOp::favorite(source.clone(), &key, false))
        .unwrap();
    outbox
        .push(PendingSyncOp::Scrobble {
            source: source.clone(),
            song_id: "track".into(),
        })
        .unwrap();
    for expected in [
        SyncOutcome::Retryable,
        SyncOutcome::Confirmed,
        SyncOutcome::Retryable,
        SyncOutcome::Uncertain,
    ] {
        let request = outbox.begin(source, false).unwrap().unwrap();
        let outcome = replay(&api, &request.op).await;
        assert_eq!(outcome, expected);
        outbox.finish(&request, outcome).unwrap();
        outbox = OfflineOutbox::open(dir.path());
    }
    assert!(outbox.begin(source, false).unwrap().is_none());
    assert_eq!(outbox.status(source).uncertain, 1);
    assert_eq!(server.requests().len(), 4);
    let retry = outbox.begin(source, true).unwrap().unwrap();
    outbox
        .finish(&retry, replay(&api, &retry.op).await)
        .unwrap();
    assert_eq!(outbox.status(source).uncertain, 0);
    let paths: Vec<_> = server
        .requests()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert_eq!(
        paths,
        [
            "/rest/unstar.view",
            "/rest/unstar.view",
            "/rest/scrobble.view",
            "/rest/scrobble.view",
            "/rest/scrobble.view"
        ]
    );
}
