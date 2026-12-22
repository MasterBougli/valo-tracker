//! Fausses données pour prévisualiser l'interface (version debug uniquement) :
//! `$env:VALO_DEMO=1; cargo run`.

use super::*;

/// Fausses données pour prévisualiser l'interface (version debug uniquement) :
/// `$env:VALO_DEMO=1; cargo run`.
#[cfg(debug_assertions)]
pub fn demo_snapshot() -> Snapshot {
    use crate::advanced::{AdvancedLine, WeaponLine};
    use crate::history::Outcome;
    use crate::stats::MatchLine;

    // `results` : V/D de la plus récente à la plus ancienne ; une partie sur
    // trois sur Omen, le reste sur l'agent du joueur.
    let stats = |agent: &str, results: &str, kills: u32, deaths: u32, assists: u32, hs: u32, body: u32| {
        let n = results.len() as u32;
        if n == 0 {
            return Load::Ready(PlayerStats::default());
        }
        let recent = results
            .chars()
            .enumerate()
            .map(|(i, r)| {
                let off_agent = i % 3 == 2;
                let agent_id = if off_agent { "omen".to_string() } else { agent.to_lowercase() };
                // Moins bon hors de son agent, pour que la colonne « Sur l'agent » varie.
                let line = MatchLine {
                    kills: if off_agent { kills / n * 2 / 3 } else { kills / n },
                    deaths: deaths / n,
                    assists: assists / n,
                    score: kills / n * 230 + assists / n * 50,
                    rounds: 21,
                    damage: f64::from(kills / n) * 140.0,
                    headshots: hs / n,
                    bodyshots: body / n,
                    legshots: body / n / 10,
                    won: r == 'V',
                };
                (agent_id, line)
            })
            .collect();
        Load::Ready(PlayerStats::new(recent))
    };
    let rank = |tier: u32, rr: i64, peak: Option<u32>, previous: Option<u32>, career: Option<u32>| {
        let peak_hidden = peak.is_none() && tier > 0;
        Rank {
            tier,
            ranked_rating: rr,
            peak_tier: peak,
            peak_hidden,
            previous_tier: if peak_hidden { None } else { previous },
            career_peak: if peak_hidden { None } else { career },
        }
    };
    let row = |team: &str, agent: &str, name: Option<&str>, level: Option<u32>, r: Option<Rank>, stats| {
        let hidden = name.is_none();
        PlayerRow {
            puuid: format!("{agent}-{team}"),
            team: team.to_string(),
            agent: agent.to_string(),
            agent_id: agent.to_lowercase(),
            agent_locked: true,
            is_me: name == Some("Moi#EUW"),
            hidden,
            account_level: level,
            met: None,
            group: None,
            name: name.map_or(Load::Hidden, |n| Load::Ready(n.to_string())),
            rank: r.map_or(Load::Hidden, Load::Ready),
            stats: if hidden { Load::Hidden } else { stats },
        }
    };

    // 40 parties perso pseudo-aléatoires mais reproductibles : 5 ce soir
    // (la session en cours), les autres espacées sur plusieurs jours.
    let maps = ["Ascent", "Bind", "Haven", "Lotus", "Sunset"];
    let agents = ["jett", "sova", "omen", "killjoy", "raze"];
    let now = history::now_millis();
    let mut seed = 7u64;
    let mut next = |max: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % max.max(1)
    };
    // Un joueur Immortel : à ce niveau les RR s'accumulent au lieu de repartir
    // de 0 à chaque rang. Paliers pris pour la démo (en vrai, ils dépendent de la région).
    let tier = |total: i64| match total {
        ..100 => 24,
        100..200 => 25,
        _ => 26,
    };
    let mut rr_total: i64 = 230;
    let mut matches = Vec::new();
    for i in (0..40u64).rev() {
        let won = next(100) < 58;
        let competitive = next(100) < 75;
        let kills = 11 + next(15) as u32;
        let deaths = 11 + next(8) as u32;
        let earned = if won { 14 + next(10) as i64 } else { -(12 + next(9) as i64) };
        let before = rr_total;
        if competitive {
            rr_total = (rr_total + earned).max(0);
        }
        let (mine, theirs) = if won { (13, 5 + next(8) as u32) } else { (5 + next(8) as u32, 13) };
        let ago = if i < 5 { 1_200_000 + i * 2_700_000 } else { i * 18_000_000 };
        let clutches = next(4) as u32;
        let advanced = AdvancedLine {
            rounds: mine + theirs,
            first_kills: next(5) as u32,
            first_deaths: next(4) as u32,
            kast_rounds: (mine + theirs) * (60 + next(25) as u32) / 100,
            triple_kills: next(3) as u32,
            quadra_kills: u32::from(next(6) == 0),
            aces: u32::from(next(15) == 0),
            clutches,
            clutches_won: next(u64::from(clutches) + 1) as u32,
            plants: next(4) as u32,
            defuses: next(2) as u32,
            pistol_rounds: 2,
            pistol_won: next(3) as u32,
        };
        // Armes : 2 manches pistolet, puis surtout des fusils, quelques écos.
        let rounds = mine + theirs;
        let mut weapons = Vec::new();
        let mut left_rounds = rounds - 2;
        let mut left_kills = kills;
        let mut held = |id: &str, n: u32, kill_share: u32| {
            let n = n.min(left_rounds);
            left_rounds -= n;
            let k = (kills * kill_share / 100).min(left_kills);
            left_kills -= k;
            let won_part = if won { n * 6 / 10 } else { n * 4 / 10 };
            weapons.push(WeaponLine {
                id: id.to_string(),
                kills: k,
                rounds: n,
                headshots: n * (2 + (k % 3)),
                bodyshots: n * 7,
                legshots: n,
                buy_rounds: n,
                buy_won: won_part,
            });
        };
        held("vandal", rounds * 45 / 100, 50);
        held("phantom", rounds * 15 / 100, 15);
        held("spectre", rounds * 15 / 100, 12);
        held("sheriff", rounds * 10 / 100, 8);
        held("operator", 2, 5);
        held("classic", 99, 0);
        let ability_kills = left_kills;
        weapons.push(WeaponLine {
            id: "ghost".to_string(),
            kills: 0,
            rounds: 2,
            headshots: 4,
            bodyshots: 9,
            legshots: 2,
            buy_rounds: 0,
            buy_won: 0,
        });
        weapons.push(WeaponLine {
            id: crate::advanced::ABILITY.to_string(),
            kills: ability_kills,
            ..WeaponLine::default()
        });
        matches.push(OwnMatch {
            match_id: format!("demo-{i}"),
            start_millis: now - ago - next(600_000),
            length_millis: 2_100_000,
            queue_id: if competitive { "competitive" } else { "unrated" }.to_string(),
            custom: false,
            map_id: {
                let m = maps[next(maps.len() as u64) as usize];
                format!("/Game/Maps/{m}/{m}")
            },
            season_id: "demo-act".to_string(),
            agent_id: agents[next(agents.len() as u64) as usize].to_string(),
            outcome: if won { Outcome::Win } else { Outcome::Loss },
            score: Some((mine, theirs)),
            line: MatchLine {
                kills,
                deaths,
                assists: 2 + next(8) as u32,
                score: kills * 230,
                rounds: mine + theirs,
                damage: f64::from(kills) * 145.0,
                headshots: 9 + next(9) as u32,
                bodyshots: 30 + next(20) as u32,
                legshots: next(5) as u32,
                won,
            },
            rr: competitive.then(|| RrChange {
                tier_before: tier(before),
                tier_after: tier(rr_total),
                rr_before: before,
                rr_after: rr_total,
                earned,
            }),
            advanced: Some(advanced),
            weapons,
            details_version: history::DETAILS_VERSION,
        });
    }
    matches.sort_by_key(|m| Reverse(m.start_millis));
    let last = matches
        .iter()
        .find(|m| m.is_competitive())
        .cloned()
        .expect("au moins une partie classée");
    let baseline = history::baseline(&matches, &last, RECAP_BASELINE);
    let current = last.rr.expect("partie classée");
    let own_rank = Rank {
        tier: current.tier_after,
        ranked_rating: current.rr_after,
        peak_tier: matches.iter().filter_map(|m| m.rr).map(|r| r.tier_after).max(),
        peak_hidden: false,
        previous_tier: Some(25),
        career_peak: Some(27),
    };
    // Croisés : un coéquipier de ta partie d'avant, un adversaire d'il y a quelques jours.
    let met = |m: &OwnMatch, with: u32, against: u32, ally: bool, previous_game: bool| Met {
        with,
        against,
        last_ally: ally,
        last_millis: m.start_millis,
        last_match_id: m.match_id.clone(),
        last_map_id: m.map_id.clone(),
        previous_game,
    };
    let mut players = vec![
        row("Blue", "Jett", Some("Moi#EUW"), Some(287), Some(own_rank), stats("jett", "VVDVD", 96, 80, 24, 150, 380)),
        row("Blue", "Sova", Some("Coéquipier#1234"), Some(412), Some(rank(27, 583, None, None, None)), stats("sova", "VVVDD", 88, 74, 41, 140, 400)),
        row("Blue", "Omen", None, None, None, Load::Hidden),
        row("Blue", "Killjoy", Some("Nouveau#FR"), Some(153), Some(rank(0, 0, None, Some(24), Some(25))), stats("killjoy", "", 0, 0, 0, 0, 0)),
        row("Blue", "Sage", Some("Lent#EUW"), None, Some(rank(25, 145, Some(26), Some(25), Some(27))), Load::Pending),
        row("Red", "Raze", Some("Adversaire#EUW"), Some(301), Some(rank(27, 612, Some(27), Some(26), Some(27))), stats("raze", "DDDVV", 110, 72, 22, 170, 330)),
        row("Red", "Reyna", None, None, None, Load::Hidden),
        row("Red", "Cypher", Some("Fusée#EUW"), Some(18), Some(rank(20, 40, Some(20), None, Some(20))), stats("cypher", "VVVVV", 128, 55, 30, 190, 280)),
        row("Red", "Breach", Some("Erreur#EUW"), Some(140), Some(rank(26, 290, Some(27), Some(26), Some(27))), Load::Failed("historique : HTTP 503".to_string())),
        row("Red", "Viper", None, None, None, Load::Hidden),
    ];
    players[1].met = Some(met(&matches[0], 1, 0, true, true));
    players[5].met = Some(met(&matches[23], 1, 2, false, false));
    // Toi et Lent dans le même groupe ; deux adversaires groupés.
    players[0].group = Some(0);
    players[4].group = Some(0);
    players[5].group = Some(1);
    players[8].group = Some(1);

    // Tes comptes : le compte connecté, des comptes déjà lus (avec ou sans
    // sanction) et un compte trouvé sur le PC mais jamais lu.
    let accounts = {
        use crate::accounts::{Penalty, PenaltyKind, QueueScope};
        const DAY: u64 = 86_400_000;
        let penalty = |kind: PenaltyKind, ends_in_days: i64, reason: &str| Penalty {
            kind,
            expiry_millis: Some(now.saturating_add_signed(ends_in_days * DAY as i64 + 5 * 3_600_000)),
            issued_millis: Some(now - 6 * DAY),
            reason: Some(reason.to_string()),
        };
        let account = |id: &str, name: &str, level: Option<u32>, r: Rank, days_ago: u64, penalties: Vec<Penalty>| Account {
            puuid: id.to_string(),
            shard: "eu".to_string(),
            name: Some(name.to_string()),
            rank: Some(r),
            rank_at: Some(now),
            level,
            penalties,
            seen_at: level.map(|_| now - days_ago * DAY),
            last_played: Some(now - days_ago * DAY - 3_600_000),
            removed: false,
        };
        let list = vec![
            account("demo-moi", "Moi#EUW", Some(287), own_rank, 0, Vec::new()),
            account("demo-2", "MoiDeux#EUW", Some(64), rank(19, 48, Some(20), Some(18), Some(21)), 2, vec![
                penalty(PenaltyKind::QueueRestriction(QueueScope::Competitive), 3, "afk"),
            ]),
            account("demo-3", "Tilt#EUW", Some(143), rank(21, 20, Some(21), Some(22), Some(23)), 6, vec![
                penalty(PenaltyKind::QueueRestriction(QueueScope::All), 8, "comms"),
                penalty(PenaltyKind::Warning("TEXT_CHAT_BANNED_RANKED_BAN".to_string()), -6, "comms"),
            ]),
            account("demo-4", "Entrainement#FR", Some(31), rank(12, 12, Some(12), None, Some(12)), 12, Vec::new()),
            account("demo-5", "VieuxCompte#0001", Some(112), rank(0, 0, None, Some(16), Some(17)), 45, vec![
                penalty(PenaltyKind::Warning("AFK_WARNING".to_string()), -40, "afk"),
            ]),
            account("demo-6", "Detente#EUW", None, rank(11, 61, Some(12), Some(10), Some(13)), 210, Vec::new()),
        ];
        AccountsView {
            list: Arc::new(crate::accounts::visible(&list, Some("demo-moi"))),
            connected: Some("demo-moi".to_string()),
            login: demo_login("demo-moi").map(|login| ("demo-moi".to_string(), login)),
            removed: Vec::new(),
            loading: false,
            error: None,
            refreshed_at: Some(now - 120_000),
        }
    };

    Snapshot {
        status: t!("Partie en cours", "Live match").to_string(),
        error: None,
        game: Some(GameView {
            phase: Phase::InGame,
            match_id: "demo-live".to_string(),
            map_id: "/Game/Maps/Ascent/Ascent".to_string(),
            queue_id: "competitive".to_string(),
            map: "Ascent".to_string(),
            mode: t!("Compétition", "Competitive").to_string(),
            my_team: "Blue".to_string(),
            players,
        }),
        recap: Some(Recap {
            record: last,
            baseline,
        }),
        own: OwnView {
            loading: false,
            error: None,
            matches: Arc::new(matches),
            rank: Some(own_rank),
            act: Some("demo-act".to_string()),
        },
        accounts,
        content: Arc::new(Content::demo()),
        update: UpdateCheck::UpToDate { at: now - 600_000 },
        detail: None,
        images_version: 0,
    }
}

/// Les logins et les notes de démo : (compte, login, note). Le dernier compte n'a
/// ni l'un ni l'autre, comme un compte jamais connecté avec le tracker ouvert.
#[cfg(debug_assertions)]
fn demo_login_list() -> [(&'static str, &'static str, &'static str); 5] {
    [
        ("demo-moi", "moiprincipal", t!("Compte principal", "Main account")),
        ("demo-2", "moideux75", t!("Duo avec les potes", "Duo with friends")),
        ("demo-3", "tiltencore3", ""),
        ("demo-4", "echauffement1", t!("Pour s'échauffer avant les parties classées", "To warm up before ranked matches")),
        ("demo-5", "", t!("login : vieuxcompte21", "login: vieuxcompte21")),
    ]
}

#[cfg(debug_assertions)]
fn demo_login(puuid: &str) -> Option<Login> {
    demo_login_list().iter().find(|(id, ..)| *id == puuid).and_then(|(_, login, _)| Login::new(login))
}

/// Rangés en mémoire seulement : la démo ne lit ni n'écrit ton vrai fichier.
#[cfg(debug_assertions)]
pub fn demo_logins() -> crate::logins::Logins {
    let mut logins = crate::logins::Logins::default();
    logins.set_remember(true);
    for (id, _, note) in demo_login_list() {
        if let Some(login) = demo_login(id) {
            logins.set_login(id, &login);
        }
        logins.set_note(id, note);
    }
    logins
}

/// La démo pendant la sélection d'agent : ton équipe seulement, agents en cours de choix.
#[cfg(debug_assertions)]
pub fn demo_agent_select(snap: &mut Snapshot) {
    snap.status = t!("Sélection d'agent", "Agent select").to_string();
    if let Some(game) = snap.game.as_mut() {
        game.phase = Phase::AgentSelect;
        game.match_id = "demo-pregame".to_string();
        let my_team = game.my_team.clone();
        game.players.retain(|r| r.team == my_team);
        for (i, row) in game.players.iter_mut().enumerate() {
            match i {
                3 => row.agent_locked = false, // survole un agent
                4 => {
                    // N'a encore rien choisi.
                    row.agent.clear();
                    row.agent_id.clear();
                    row.agent_locked = false;
                }
                _ => {}
            }
        }
    }
}

/// Le détail de ta dernière partie de démo, manche par manche.
pub fn demo_detail(snap: &Snapshot) -> DetailView {
    use crate::advanced::{RoundEnd, RoundLine, Side};
    let m = &snap.own.matches[0];
    let (mine, theirs) = m.score.unwrap_or((13, 9));
    let total = mine + theirs;
    let mut seed = 11u64;
    let mut next = |max: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % max.max(1)
    };
    let (mut won_left, mut lost_left) = (mine, theirs);
    let weapons = ["vandal", "vandal", "phantom", "spectre", "operator"];
    let rounds = (1..=total)
        .map(|number| {
            // La dernière manche est toujours celle du vainqueur.
            let won = if number == total {
                mine > theirs
            } else if won_left == 0 {
                false
            } else if lost_left == 0 {
                true
            } else {
                next(u64::from(won_left + lost_left)) < u64::from(won_left)
            };
            if won { won_left -= 1 } else { lost_left -= 1 }
            let pistol = number == 1 || number == 13;
            let side = if number <= 12 { Side::Attack } else { Side::Defense };
            let kills_n = [0, 0, 1, 1, 1, 2, 2, 3][next(8) as usize] + u32::from(won && next(3) == 0);
            let weapon = if pistol { "ghost" } else { weapons[next(weapons.len() as u64) as usize] };
            let died = !won || next(3) == 0;
            let end = match (won, side, next(3)) {
                (_, _, 0) => RoundEnd::Elimination,
                (true, Side::Attack, _) | (false, Side::Defense, _) => RoundEnd::Detonated,
                (true, Side::Defense, _) | (false, Side::Attack, _) => RoundEnd::Defused,
            };
            RoundLine {
                number,
                won,
                side: Some(side),
                end,
                kills: (0..kills_n).map(|_| weapon.to_string()).collect(),
                killed_by: died.then(|| weapons[next(weapons.len() as u64) as usize].to_string()),
                assists: next(2) as u32,
                damage: kills_n * 140 + next(90) as u32,
                headshots: next(3) as u32,
                bodyshots: 2 + next(6) as u32,
                legshots: next(2) as u32,
                first_kill: kills_n > 0 && next(4) == 0,
                first_death: died && next(5) == 0,
                kast: kills_n > 0 || !died,
                clutch: (won && next(6) == 0).then(|| 1 + next(2) as u32),
                planted: side == Side::Attack && next(5) == 0,
                defused: side == Side::Defense && end == RoundEnd::Defused && next(2) == 0,
                loadout: if pistol { 800 } else { 2400 + next(16) as u32 * 100 },
                spent: if pistol { 800 } else { 1000 + next(30) as u32 * 100 },
                weapon: weapon.to_string(),
                pistol,
            }
        })
        .collect();
    DetailView {
        match_id: m.match_id.clone(),
        loading: false,
        error: None,
        rounds: Some(crate::advanced::Breakdown {
            rounds,
            standard_economy: true,
        }),
    }
}
