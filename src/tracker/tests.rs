use super::*;
use super::update::is_newer;

fn tracker() -> (Tracker, Shared) {
    let shared = Shared::default();
    let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let tracker = Tracker::new(shared.clone(), Box::new(|| {}), rx, Settings::default()).unwrap();
    (tracker, shared)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn demo_snapshot_has_hidden_rows_without_data() {
    let snap = demo_snapshot();
    let game = snap.game.unwrap();
    for row in game.players.iter().filter(|r| r.hidden) {
        assert_eq!(row.name, Load::Hidden);
        assert_eq!(row.rank, Load::Hidden);
        assert_eq!(row.stats, Load::Hidden);
        assert_eq!(row.account_level, None);
        assert_eq!(row.met, None);
    }
}

#[test]
fn demo_agent_select_shows_only_my_team() {
    let mut snap = demo_snapshot();
    demo_agent_select(&mut snap);
    let game = snap.game.unwrap();
    assert_eq!(game.phase, Phase::AgentSelect);
    assert!(game.players.iter().all(|r| r.team == game.my_team));
}

#[test]
fn newer_versions() {
    assert!(is_newer("0.3.0", "0.2.0"));
    assert!(is_newer("1.10.0", "1.9.3"));
    assert!(!is_newer("0.3", "0.3.0"));
    assert!(!is_newer("0.2.0", "0.2.0"));
    assert!(!is_newer("0.1.9", "0.2.0"));
    assert!(!is_newer("0.3.0-beta", "0.3.0"));
}

#[test]
fn previous_match_prefers_the_most_recent_source() {
    let (mut tracker, _) = tracker();
    let mut own = demo_snapshot().own.matches.as_ref().clone();
    own.truncate(2);
    let latest_own = own[0].clone();
    tracker.own = own.into_iter().map(|m| (m.match_id.clone(), m)).collect();
    assert_eq!(tracker.previous_match_id("now").as_deref(), Some(latest_own.match_id.as_str()));
    // Une partie vue en direct après, dont le récap n'est pas encore arrivé.
    tracker.seen.record(encounters::SeenMatch {
        match_id: "just-played".to_string(),
        seen_millis: latest_own.start_millis + 3_600_000,
        map_id: String::new(),
        allies: vec!["p".to_string()],
        opponents: Vec::new(),
    });
    assert_eq!(tracker.previous_match_id("now").as_deref(), Some("just-played"));
    let met = tracker.met("p", "now", &HashSet::new(), Some("just-played")).unwrap();
    assert!(met.previous_game && met.last_ally);
    // Ton groupe n'est jamais signalé.
    let party: HashSet<String> = ["p".to_string()].into();
    assert_eq!(tracker.met("p", "now", &party, None), None);
}

/// Un cycle contre le vrai Riot Client : `cargo test -- --ignored --nocapture`.
/// N'affiche ni pseudos ni jetons, seulement l'état détecté.
#[test]
#[ignore]
fn live_cycle() {
    let (mut tracker, shared) = tracker();
    let result = runtime().block_on(tracker.cycle());
    let s = shared.lock().unwrap();
    println!("cycle: {:?}", result.map_err(|e| format!("{e:#}")));
    println!("statut: {}", s.status);
    if let Some(env) = &tracker.env {
        println!(
            "région: {} / shard: {} / version: {}",
            env.deployment.region, env.deployment.shard, env.client_version
        );
    }
    println!(
        "historique: {} parties · erreur: {:?}",
        s.own.matches.len(),
        s.own.error
    );
}

/// Ton groupe et la sélection d'agent : n'affiche que des nombres.
#[test]
#[ignore]
fn live_party_and_pregame() {
    runtime().block_on(async {
        let lock = Lockfile::read().unwrap().expect("Riot Client non lancé");
        let ent = LocalApi::new(&lock).unwrap().entitlements().await.unwrap();
        let log = local::read_shooter_log().expect("log VALORANT absent");
        let dep = Deployment::from_log(&log).expect("région absente du log");
        let version = local::client_version_from_log(&log).expect("version absente du log");
        let (tracker, _) = tracker();
        let api = RemoteApi::new(tracker.http.clone(), &dep, &version, &ent).unwrap();
        match api.party_members(&ent.subject).await {
            Ok(members) => println!(
                "groupe : {} membre(s), toi compris : {}",
                members.len(),
                members.contains(&ent.subject)
            ),
            Err(e) => println!("groupe : erreur {e:#}"),
        }
        match api.pregame_match_id(&ent.subject).await {
            Ok(Some(id)) => match api.pregame_match(&id).await {
                Ok(Some(pre)) => {
                    let team = pre.ally_team.as_ref();
                    println!(
                        "sélection d'agent : {} joueur(s) dans ton équipe, {} masqué(s), {} verrouillé(s)",
                        team.map_or(0, |t| t.players.len()),
                        team.map_or(0, |t| t.players.iter().filter(|p| p.is_incognito()).count()),
                        team.map_or(0, |t| t.players.iter().filter(|p| p.is_locked()).count()),
                    );
                }
                other => println!("sélection d'agent : {:?}", other.map(|p| p.is_some()).map_err(|e| format!("{e:#}"))),
            },
            Ok(None) => println!("sélection d'agent : aucune en cours"),
            Err(e) => println!("sélection d'agent : erreur {e:#}"),
        }
    });
}

/// Ton historique et ton rang, hors partie : vérifie les formats réels
/// des serveurs (historique, détails, RR, MMR) et le cache disque.
#[test]
#[ignore]
fn live_own_history() {
    runtime().block_on(async {
        let lock = Lockfile::read().unwrap().expect("Riot Client non lancé");
        let ent = LocalApi::new(&lock).unwrap().entitlements().await.unwrap();
        let log = local::read_shooter_log().expect("log VALORANT absent");
        let dep = Deployment::from_log(&log).expect("région absente du log");
        let version = local::client_version_from_log(&log).expect("version absente du log");
        let (mut tracker, shared) = tracker();
        let api = RemoteApi::new(tracker.http.clone(), &dep, &version, &ent).unwrap();
        tracker.ensure_account(&ent.subject);
        tracker.ensure_content().await;
        let started = Instant::now();
        tracker.refresh_own(&api, &ent.subject).await;
        let s = shared.lock().unwrap();
        let own = &s.own;
        println!("chargé en {:.1} s · erreur: {:?}", started.elapsed().as_secs_f32(), own.error);
        println!("{} parties en cache", own.matches.len());
        let with_rr = own.matches.iter().filter(|m| m.rr.is_some()).count();
        let competitive = own.matches.iter().filter(|m| m.is_competitive()).count();
        println!("{competitive} classées, dont {with_rr} avec RR");
        if let Some(r) = own.rank {
            println!(
                "rang: {} · meilleur: {:?} · acte précédent: {:?} · depuis 2022: {:?}",
                content::tier_name(r.tier),
                r.peak_tier.map(content::tier_name),
                r.previous_tier.map(content::tier_name),
                r.career_peak.map(content::tier_name)
            );
        }
        if let Some(acts) = &tracker.acts {
            println!("actes depuis 2022: {} · acte en cours connu: {}", acts.history.len(), acts.active.is_some());
        }
        let mut adv = crate::advanced::AdvancedLine::default();
        let with_adv: Vec<_> = own.matches.iter().filter_map(|m| m.advanced).collect();
        for a in &with_adv {
            adv.add(a);
        }
        println!(
            "stats avancées: {} parties · {} manches · FK {} / FD {} · KAST {:?} · clutchs {}/{} · 3K {} · spikes {}/{}",
            with_adv.len(), adv.rounds, adv.first_kills, adv.first_deaths,
            adv.kast_percent().map(|k| k.round()), adv.clutches_won, adv.clutches,
            adv.triple_kills, adv.plants, adv.defuses
        );
        // Armes et économie : noms d'armes seulement, rien sur les autres joueurs.
        let mut weapons = std::collections::BTreeMap::new();
        for m in own.matches.iter() {
            crate::advanced::merge_weapons(&mut weapons, &m.weapons);
        }
        let mut top: Vec<_> = weapons.values().collect();
        top.sort_by_key(|w| Reverse(w.kills));
        let names: Vec<String> = top
            .iter()
            .take(4)
            .map(|w| format!("{} {} K / {} manches", s.content.weapon_name(&w.id), w.kills, w.rounds))
            .collect();
        let buys: u32 = top.iter().map(|w| w.buy_rounds).sum();
        println!(
            "armes: {} parties avec armes · {} · pistolet {}/{} · manches d'achat classées {}",
            own.matches.iter().filter(|m| !m.weapons.is_empty()).count(),
            names.join(" · "),
            adv.pistol_won,
            adv.pistol_rounds,
            buys
        );
        let unknown: Vec<String> = top
            .iter()
            .filter(|w| s.content.weapon_category(&w.id).is_none())
            .map(|w| format!("« {} » ({} K, {} manches)", s.content.weapon_name(&w.id), w.kills, w.rounds))
            .collect();
        println!("sans catégorie d'arme ({} sur {}): {}", unknown.len(), top.len(), unknown.join(" · "));
        if let Some(goal) = history::rank_goal(&own.matches, own.rank.map_or(0, |r| r.tier), own.rank.map_or(0, |r| r.ranked_rating)) {
            println!("objectif: {} RR manquants · victoires nécessaires: {:?}", goal.rr_needed, goal.wins_needed);
        }
        if let Some(session) = history::session(&own.matches, history::now_millis()) {
            println!("session: {} parties", session.games);
        }
        let points = history::rr_curve(own.matches.iter(), own.act.as_deref());
        println!("courbe de RR: {} points sur l'acte", points.len());
        if let Some(m) = own.matches.first() {
            println!(
                "dernière: {} · {} · {:?} {:?} · {} K",
                s.content.map_name(&m.map_id),
                s.content.agent_name(&m.agent_id),
                m.outcome,
                m.score,
                m.line.kills
            );
        }
    });
}

/// Avec le Riot Client ouvert : `cargo test live_accounts -- --ignored --nocapture`.
/// N'affiche ni pseudo ni identifiant.
#[test]
#[ignore]
fn live_accounts() {
    let (mut tracker, shared) = tracker();
    tracker.load_accounts();
    let found = shared.lock().unwrap().accounts.list.len();
    println!("avant toute requête : {found} compte(s) trouvés sur ce PC");
    let result = runtime().block_on(tracker.cycle());
    assert!(result.is_ok(), "{result:?}");
    let snap = shared.lock().unwrap().clone();
    let view = &snap.accounts;
    println!("statut : {} ; erreur : {:?}", snap.status, view.error);
    assert!(view.connected.is_some(), "aucun compte connecté");
    let now = history::now_millis();
    for (i, a) in view.list.iter().enumerate() {
        let connected = view.connected.as_deref() == Some(a.puuid.as_str());
        let rank = a.rank.map(|r| format!("{} {} RR", content::tier_name(r.tier), r.ranked_rating));
        let active: Vec<String> = a.active_penalties(now).iter().map(|p| p.kind.label()).collect();
        println!(
            "compte {} : connecté = {connected} ; pseudo lu = {} ; niveau lu = {} ; rang = {rank:?} ; \
             sanctions lues = {} ({} connues, en cours : {active:?}) ; dernière utilisation = {:?}",
            i + 1,
            a.name.is_some(),
            a.level.is_some(),
            a.seen_at.is_some(),
            a.penalties.len(),
            a.last_played.map(|t| history::relative_time(t, now)),
        );
    }
    let me = view.list.iter().find(|a| view.connected.as_deref() == Some(a.puuid.as_str())).unwrap();
    assert!(me.level.is_some() && me.seen_at.is_some() && me.name.is_some() && me.rank.is_some());
}
