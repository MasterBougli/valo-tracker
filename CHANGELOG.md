# Notes de version

Chaque section devient le texte de la release GitHub du même numéro.

## [0.5.0] - 2026-12-16

- **Mes comptes** (nouvel onglet) : tous tes comptes qui ont joué sur ce PC, avec
  leur rang, leur meilleur rang, leur niveau et leurs sanctions en cours (files
  bloquées, classé bloqué, restriction de communication, avertissement…) avec
  le temps restant et le motif.
  - La liste vient des dossiers de réglages du jeu et du compte connecté, jamais
    d'un pseudo tapé. Aucun mot de passe ni session n'est lu.
  - Le jeu ne donne le niveau et les sanctions qu'au compte connecté : pour les
    autres, l'onglet affiche les dernières valeurs lues et leur date.
  - Bouton « Retirer » pour enlever un compte de la liste.

<details><summary>English</summary>

- **My accounts** (new tab): all your accounts that played on this PC, with
  their rank, peak rank, level and current penalties (queues blocked,
  competitive blocked, communication restriction, warning…) with the time left
  and the reason.
  - The list comes from the game's settings folders and the signed-in account,
    never from a typed name. No password or session is read.
  - The game only gives level and penalties to the signed-in account: for the
    others, the tab shows the last values read and their date.
  - "Remove" button to take an account off the list.

</details>

## [0.4.1] - 2026-12-14

- **Immortel et Radiant** : les noms de rang ne sont plus coupés à gauche de la
  courbe de RR, et le tableau de la partie en cours tient dans la fenêtre même
  avec des rangs longs.

<details><summary>English</summary>

- **Immortal and Radiant**: rank names are no longer cut off on the left of the
  RR curve, and the live match table fits in the window even with long ranks.

</details>

## [0.4.0] - 2026-12-14

- **Progression** : objectif de rang (« encore ~4 victoires pour Argent 2 »),
  courbes de ton K/D et de ton ACS sur tes 20 dernières parties, tes stats
  par arme, ton économie (manches pistolet, éco, force, achat complet) et tes
  résultats selon l'heure de la journée.
- **Sélection d'agent** : tes meilleurs agents sur la carte (au moins
  2 parties, triés par victoires).
- **Mes parties** : bouton « Manches » pour revoir une partie manche par
  manche. Seulement ta ligne, jamais celle des autres joueurs.
- **Images du jeu** : portraits des agents, insignes de rang, bandeau de la
  carte, silhouettes des armes et rôles de chaque équipe. Environ 2 Mo
  téléchargés une seule fois, désactivable dans Paramètres.
- **Plus visuel** : frise des manches gagnées et perdues, jauge de RR vers le
  prochain rang, répartition de tes tirs (tête, corps, jambes), petites barres
  dans les tableaux, liseré vert ou rouge dans Mes parties.
- **Mises à jour** : vérification au lancement puis toutes les 6 heures,
  état visible dans Paramètres et bouton « Vérifier maintenant ».
- **Journal d'erreurs local** (`%LOCALAPPDATA%\valo-tracker\valo-tracker.log`)
  pour comprendre un problème. Rien n'est envoyé, les identifiants sont masqués.
- **Interface en anglais** : Paramètres → Langue.
- Icône et numéro de version dans l'exe (Propriétés → Détails).

<details><summary>English</summary>

- **Progress**: rank goal ("about 4 more wins for Silver 2"), K/D and ACS
  trends over your last 20 matches, stats by weapon, economy (pistol, eco,
  force and full-buy rounds) and results by time of day.
- **Agent select**: your best agents on the map (at least 2 matches, sorted
  by win rate).
- **My matches**: a "Rounds" button to go through a match round by round.
  Only your own line, never other players'.
- **Game images**: agent portraits, rank badges, map banner, weapon
  silhouettes and each team's roles. About 2 MB downloaded once, can be turned
  off in Settings.
- **More visual**: strip of won and lost rounds, RR gauge toward the next rank,
  where your shots land (head, body, legs), small bars in tables, green or red
  edge in My matches.
- **Updates**: checked at launch then every 6 hours, status shown in
  Settings, plus a "Check now" button.
- **Local error log** (`%LOCALAPPDATA%\valo-tracker\valo-tracker.log`) to
  understand a problem. Nothing is sent, IDs are masked.
- **English interface**: Settings → Language.
- Icon and version number in the exe (Properties → Details).

</details>

## [0.3.0] - 2026-12-14

- **Sélection d'agent** : ton équipe seulement, tes stats sur la carte et avec
  ton agent, son et barre des tâches au début de la sélection.
- **Joueurs déjà croisés** (« était avec / contre toi »), jamais pour un joueur
  masqué.
- Rang de l'acte précédent et meilleur rang depuis 2022 (badge d'acte caché
  respecté). Pas de « smurf ? » pour un joueur qui revient de pause.
- Stats sur l'agent joué, série en cours, groupes probables.
- Bilan de session, stats avancées (premiers kills, KAST, clutchs,
  multi-kills, spikes).
- Raccourci global pour afficher ou cacher la fenêtre, avis de mise à jour
  depuis GitHub.

## [0.2.0] - 2026-12-14

- Onglets Partie en cours, Mes parties, Progression et Paramètres.
- Historique perso avec cache disque (seulement ta propre ligne).
- Courbe de RR de l'acte, meilleur rang, stats par agent et par carte.
- Récap de fin de partie comparé à ta moyenne.
- Colonnes Meilleur, ACS et Victoires, mode compact, nombre de parties et mode
  réglables.
- Indicateur « smurf ? » avec ses raisons (pas d'étiquette « cheater »).
- Zone de notification, instance unique, ouverture automatique avec VALORANT.

## [0.1.0] - 2026-12-13

- Première version : pendant une partie, le pseudo, le rang, le K/D/A moyen et
  le %HS des joueurs visibles. Les joueurs qui masquent leur nom restent
  masqués : aucune requête n'est faite à leur sujet.
