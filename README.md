# Valo Tracker

Petit tracker VALORANT en Rust, pensé pour remplacer l'app Overwolf sans sa consommation.
Pendant une partie, il affiche pour chaque joueur **visible** :

- son pseudo et son rang de l'acte en cours (avec les RR) ;
- son K / D / A moyen, son K/D et son %HS sur ses 5 dernières parties classées.

Les joueurs qui ont activé **« Masquer mon nom »** restent masqués : l'app n'affiche que leur
agent et ne fait **aucune requête** à leur sujet (ni pseudo, ni rang, ni historique). Si cette
information manque dans la réponse du jeu, le joueur est traité comme masqué par défaut.

## Utilisation

1. Lance VALORANT normalement.
2. Lance `valo-tracker.exe` (dans `target\release\` après compilation).
3. Les infos apparaissent dès que la partie commence. Rien n'est affiché pendant la
   sélection d'agent : les stats des adversaires avant le match, c'est ce que Riot
   considère comme du « scouting ».

Consommation mesurée sur une GTX 1060 : 0 % de CPU au repos (la fenêtre ne se redessine
que quand les données changent). Environ 120 Mo de RAM, dont ~100 Mo pour le pilote
OpenGL de NVIDIA ; l'exécutable seul pèse 8,7 Mo.

## Compiler

```powershell
cargo build --release
```

Tests : `cargo test`. Deux tests manuels interrogent le vrai Riot Client (il doit être lancé) :

```powershell
cargo test -- --ignored --nocapture
```

Aperçu de l'interface avec de faux joueurs (version debug uniquement) :

```powershell
$env:VALO_DEMO=1; cargo run
```

## Comment ça marche

| Étape | Source |
|---|---|
| Jetons de session | API locale du Riot Client (`127.0.0.1`, lockfile) |
| Région, version du jeu | Arguments de lancement de VALORANT, sinon `ShooterGame.log` |
| Partie en cours, agents, joueur masqué ou non | Serveur GLZ (`core-game`) |
| Pseudos, rangs, historique, détails des parties | Serveur PD (`name-service`, `mmr`, `match-history`, `match-details`) |
| Noms des agents et des cartes | valorant-api.com (données statiques, rien sur les joueurs) |

La boucle vérifie toutes les 5 secondes si une partie est en cours. Les détails de partie
sont mis en cache : des coéquipiers d'un même groupe ne les téléchargent qu'une fois.
En cas de limite de requêtes (HTTP 429), l'app attend puis réessaie.

## Limites

- **API non officielle.** Ces endpoints ne sont pas documentés par Riot et peuvent changer
  à chaque patch. Leur usage par une app tierce n'est pas approuvé par Riot : c'est une zone
  grise de leurs conditions d'utilisation, et c'est ton compte qui porte le risque.
- **Profils « privés » de tracker.gg.** Ce réglage n'existe que chez tracker.gg ; le jeu
  ne le transmet pas. Le seul choix de confidentialité que l'app peut voir et respecter
  est « Masquer mon nom ».
- **Classées uniquement.** K/D/A et %HS viennent des parties classées. Un joueur sans
  partie classée récente affiche « aucune partie classée ».

## Structure

```
src/
  main.rs          fenêtre eframe + thread de fond
  tracker.rs       boucle de détection et chargement des joueurs
  stats.rs         KDA, %HS, rang de l'acte en cours
  content.rs       noms d'agents, de cartes, de rangs et de modes
  ui.rs            tableau egui
  riot/local.rs    lockfile, API locale, log du jeu
  riot/remote.rs   serveurs VALORANT (GLZ, PD, shared)
  riot/models.rs   formats des réponses
```
