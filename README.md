# Valo Tracker

[![CI](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MasterBougli/valo-tracker)](https://github.com/MasterBougli/valo-tracker/releases/latest)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

Petit tracker VALORANT pour Windows, écrit en Rust. Il remplace l'app Overwolf sans sa
consommation : **un seul fichier `.exe`, 0 % de CPU au repos**, aucune installation.

![Partie en cours](docs/partie-en-cours.png)

- **Partie en cours** : rang (et celui de l'acte précédent), meilleur rang, K/D/A, %HS, ACS,
  victoires et série en cours de chaque joueur visible, ses stats sur l'agent qu'il joue, les
  groupes probables, et un indicateur « smurf ? » discret.
- **Sélection d'agent** : les mêmes infos pour ton équipe, tes stats sur la carte et avec ton
  agent, et un son quand la sélection commence.
- **Joueurs déjà croisés** : « était avec toi » ou « était contre toi » à côté d'un joueur que tu
  as déjà rencontré, par exemple dans ta partie d'avant.
- **Récap de fin de partie** : ta partie comparée à ta moyenne.
- **Mes parties** : ton historique, avec les RR gagnés ou perdus et le bilan de ta session.
- **Progression** : ta courbe de RR, tes stats avancées (premiers kills, KAST, clutchs,
  multi-kills) et tes stats par agent et par carte.
- **Zone de notification**, **raccourci clavier** et **ouverture automatique** au lancement de
  VALORANT.

Les joueurs qui ont activé **« Masquer mon nom »** restent masqués : l'app ne fait aucune
requête à leur sujet.

## Installation

1. Télécharge `valo-tracker.exe` depuis la
   [dernière release](https://github.com/MasterBougli/valo-tracker/releases/latest).
2. Lance-le. C'est tout : pas d'installateur, pas de compte à créer.

Windows peut afficher « Windows a protégé votre ordinateur » : l'exe n'est pas signé (un
certificat coûte cher pour un projet gratuit). Clique sur *Informations complémentaires*, puis
*Exécuter quand même*. Tu peux aussi le compiler toi-même (voir plus bas).

## Les onglets

### Partie en cours

Toute la partie apparaît dès qu'elle commence (capture ci-dessus).

| Colonne | Contenu |
|---|---|
| Rang | Rang actuel dans l'acte en cours, avec les RR. Pour un joueur pas encore classé dans l'acte : son rang à la fin de son dernier acte (« avant : Or 1 ») |
| Meilleur | Meilleur rang atteint dans l'acte, et « max » suivi du meilleur rang depuis 2022 s'il est plus haut. « caché » si le joueur masque son badge d'acte |
| K / D / A, K/D, %HS, ACS | Moyennes sur ses dernières parties |
| Victoires | Part de victoires sur ces mêmes parties, et la série en cours à partir de 3 (« 3 V », « 4 D ») |
| Sur l'agent | Son K/D avec l'agent qu'il joue, et sur combien de ces parties (« jamais » s'il ne l'a pas joué) |

Le mode **compact** (dans Paramètres) ne garde que Agent, Joueur, Rang, K/D et %HS. Si la fenêtre
est trop étroite pour le tableau complet, il défile de côté.

« Depuis 2022 » : les actes d'avant l'arrivée du rang Ascendant (juin 2022) ne sont pas comptés,
leurs numéros de rang ne correspondent plus.

#### Groupes probables

Un badge violet « groupe 1 », « groupe 2 »… relie les joueurs qui étaient **dans le même groupe
lors de leur dernière partie** et sont dans la même équipe : ils jouent sans doute ensemble.
Survoler le badge donne les autres membres. Les membres de ton propre groupe ont le badge « ton
groupe ».

C'est une déduction : deux amis qui jouent chacun de leur côté ne sont pas repérés, et un groupe
formé juste avant la partie non plus. Seuls les joueurs visibles comptent : un joueur masqué
n'est jamais rattaché à un groupe.

#### Pendant la sélection d'agent

Ton équipe s'affiche dès la sélection d'agent, avec les mêmes colonnes. L'agent choisi se met à
jour toutes les 2 secondes : en italique tant qu'il n'est pas verrouillé, « … » si le joueur n'a
encore rien choisi. Au début de la partie, les infos déjà chargées sont reprises : seuls les
adversaires restent à charger.

Au-dessus du tableau, tes stats tirées de ton historique dans le même mode :

- **Toi sur Ascent** : tes parties sur la carte, ta part de victoires, ton K/D, ton %HS et ton ACS ;
- **Toi avec Jett** : la même chose avec l'agent que tu as choisi (survolé ou verrouillé).

Quand la sélection commence, l'app joue le son « information » de Windows et fait clignoter son
icône dans la barre des tâches. La fenêtre ne passe pas devant le jeu. Tu peux couper le son dans
les paramètres.

![Sélection d'agent](docs/selection-agent.png)

Les adversaires n'apparaissent qu'au début de la partie. Le jeu ne les donne pas pendant la
sélection, et chercher leurs stats avant le match, c'est ce que Riot appelle du « scouting » :
c'est interdit.

#### Joueurs déjà croisés

Un badge bleu s'affiche à côté d'un joueur que tu as déjà rencontré :

- **« était avec toi · partie d'avant »** : il était dans ton équipe lors de ta partie
  précédente ;
- **« était contre toi · hier »** : il était en face, la dernière fois que tu l'as croisé.

Survoler le badge donne le détail : combien de fois avec toi et contre toi, la carte, et ton
résultat ce jour-là.

Ce qui compte :

- Seules les parties suivies par Valo Tracker comptent. L'historique des serveurs de Riot n'est
  pas utilisé, car on ne saurait pas qui y masquait son nom.
- Un joueur qui masque son nom n'est **jamais** retenu. Et s'il le masque dans la partie
  actuelle, il n'est jamais comparé : l'app ne peut pas servir à reconnaître quelqu'un qui cache
  son nom.
- Les membres de ton groupe ne sont pas signalés.
- Les parties personnalisées, le combat à mort et le champ de tir ne sont pas retenus.

Tu peux désactiver le badge dans les paramètres : décocher arrête aussi d'en retenir.

### Récap de fin de partie

Quand une partie se termine, le tracker attend que les serveurs la publient (avec tes RR en
classé), puis la compare à ta moyenne.

![Récap de fin de partie](docs/recap.png)

### Mes parties

Ton historique, filtrable par mode. Les parties sont gardées dans un cache sur ton PC : elles ne
sont téléchargées qu'une fois.

En haut, le bilan de ta **session** : tes parties jouées à moins de 3 heures l'une de l'autre,
tous modes confondus, avec tes victoires, tes défaites et les RR gagnés ou perdus en classé. Il
s'affiche aussi sur l'écran d'attente, tant que ta dernière partie date de moins de 6 heures.

![Mes parties](docs/mes-parties.png)

### Progression

Ta courbe de RR sur l'acte en cours (survole-la pour voir chaque partie), ton meilleur rang de
l'acte, ton rang à la fin de l'acte précédent et ton meilleur rang depuis 2022.

En dessous, tes **stats avancées**, calculées manche par manche, puis tes stats par agent et par
carte :

| Stat | Contenu |
|---|---|
| Premiers kills / premières morts | Qui ouvre la manche : ton kill, ou ta mort (moyenne par partie) |
| KAST | Part des manches où tu as un kill, une assist, où tu es en vie à la fin, ou où ta mort est vengée dans les 5 secondes |
| Clutchs gagnés | Manches où tu étais le dernier en vie de ton équipe face à au moins un adversaire, et combien tu en as gagné |
| Multi-kills | Manches à 3, 4 et 5 kills |
| Spikes | Spikes posées et désamorcées |

Elles sont tirées des détails des parties déjà téléchargés pour ton historique. Après la mise à
jour vers la 0.3, tes dernières parties sont relues une fois pour les remplir. Elles ne comptent
que les modes avec spike (pas le combat à mort ni l'escalade).

![Progression](docs/progression.png)

### Paramètres

![Paramètres](docs/parametres.png)

- **Son au début de la sélection d'agent** : voir plus haut.
- **Fermer la fenêtre la réduit dans la zone de notification** : l'icône rouge reste près de
  l'horloge. Clic gauche pour afficher ou cacher la fenêtre, clic droit pour *Quitter*.
- **Raccourci pour afficher ou cacher la fenêtre** : `Ctrl + Maj + F9` par défaut, utilisable en
  jeu (VALORANT en plein écran fenêtré). Tant que l'app tourne, la combinaison choisie n'arrive
  plus aux autres logiciels : `Ctrl + Alt + V`, par exemple, remplacerait le collage spécial
  d'Office. Si un autre logiciel l'a déjà prise, un message le dit : choisis-en une autre.
- **Ouvrir automatiquement quand VALORANT démarre** : un petit programme sans fenêtre se lance
  avec Windows (clé « Run » de ton compte, pas besoin d'être administrateur) et ouvre le
  tracker quand le jeu démarre. Il ne fait rien d'autre que regarder la liste des processus
  toutes les 5 secondes, sans réseau. Décocher l'option l'arrête et le retire du démarrage.
  Si tu déplaces l'exe, décoche puis recoche l'option : le chemin est enregistré dans le
  registre.
- **Vérifier les mises à jour au démarrage** : une requête à GitHub au lancement. Si une
  nouvelle version existe, un bandeau propose de la télécharger. Rien ne s'installe tout seul.

## Sur combien de parties sont calculées les stats ?

| Où | Parties utilisées | Réglable |
|---|---|---|
| Partie en cours (chaque joueur) | Ses **5** dernières parties en Compétition | 5, 10 ou 20 parties ; Compétition, Non classée, Swiftplay ou tous les modes |
| Récap de fin de partie | Ta moyenne sur tes **20** parties précédentes du même mode | Non |
| Mes parties, Progression | Tes **20** dernières parties à chaque mise à jour, jusqu'à 500 gardées sur le PC | 20, 50 ou 100 |
| Indicateur smurf | Les mêmes que la partie en cours, **3 au minimum** | Suit le réglage de la partie en cours |
| Sur l'agent, série en cours, groupes probables | Les mêmes que la partie en cours (le groupe vient de sa dernière partie) | Suit le réglage de la partie en cours |
| Toi sur la carte, toi avec l'agent | Tes parties gardées sur le PC, dans le mode de la partie | Non |
| Stats avancées | Tes parties gardées sur le PC qui ont le détail des manches | Filtre de mode de l'onglet |
| Joueurs déjà croisés | Tes **300** dernières parties suivies par l'app | Non |

Plus de parties donne des stats plus fiables, mais le tableau met plus longtemps à se remplir
(chaque partie est une requête aux serveurs de Riot).

## L'indicateur « smurf ? »

Un badge orange « smurf ? » s'affiche à côté d'un joueur qui joue **nettement au-dessus de son
rang**. Survoler le badge affiche les raisons. Le tracker compte ces signaux :

- K/D d'au moins 1,6 ;
- ACS d'au moins 270 ;
- %HS supérieur d'au moins 12 points à la moyenne de son rang ;
- au moins 75 % de victoires sur au moins 4 parties ;
- compte de niveau inférieur à 40 (seulement si le joueur ne cache pas son niveau).

Il faut **au moins 3 signaux, dont 2 liés au jeu** : un compte récent seul ne suffit pas. Le
badge ne s'affiche jamais pour toi, pour un joueur masqué, pour un joueur non classé dans l'acte,
au-dessus de Diamant, ni avec « Tous les modes » (le combat à mort fausserait les stats). Il ne
s'affiche pas non plus pour un joueur qui finissait l'acte précédent au moins 3 rangs plus haut :
il revient après une pause, ce n'est pas un smurf. Tu peux le désactiver dans les paramètres.

C'est une **estimation sur quelques parties, pas une preuve** : un joueur qui progresse vite, qui
revient après une pause ou qui a une bonne série peut déclencher le badge.

### Et les tricheurs ?

Le tracker ne signale pas de « cheaters », volontairement. Des stats ne permettent pas de
distinguer un tricheur d'un très bon joueur : un %HS élevé ou un gros K/D se voient aussi chez
des joueurs honnêtes. Une étiquette « cheater » se tromperait souvent, et pousserait à harceler
des joueurs innocents. Si tu soupçonnes quelqu'un, utilise le **signalement en jeu** : Vanguard
et l'équipe anti-triche de Riot ont accès à des données qu'aucun tracker ne voit.

## Confidentialité

- **« Masquer mon nom »** : l'app affiche seulement l'agent et ne fait aucune requête sur ce
  joueur (ni pseudo, ni rang, ni historique). Si l'information manque dans la réponse du jeu,
  le joueur est traité comme masqué par défaut.
- **Badge d'acte caché** : ni le meilleur rang du joueur, ni son rang de l'acte précédent, ni son
  meilleur rang depuis 2022 ne sont affichés ou utilisés.
- **Niveau du compte caché** : il n'est pas utilisé par l'indicateur smurf.
- **Sélection d'agent** : seule ton équipe est lue, jamais les adversaires.
- **Groupes probables** : déduits des parties déjà téléchargées pour les stats des joueurs
  visibles. Aucune requête en plus, et un joueur masqué n'y figure jamais.
- **Mises à jour** : une requête à `api.github.com` au démarrage, avec « valo-tracker » comme
  seul identifiant. Rien sur toi ni sur tes parties. Désactivable dans les paramètres.
- **Cache local** (`%LOCALAPPDATA%\valo-tracker`) :
  - ton historique ne contient que **ta** ligne de chaque partie (tes stats, ton résultat, tes RR) ;
  - pour les joueurs déjà croisés, l'app garde, par partie, l'identifiant interne Riot des
    joueurs qui ne masquaient pas leur nom, et s'ils étaient avec toi ou contre toi. Rien
    d'autre : ni pseudo, ni stats. Le fichier reste sur ton PC.

  Le bouton *Vider le cache* efface les deux.
- **Profils « privés » de tracker.gg** : ce réglage n'existe que chez tracker.gg et le jeu ne le
  transmet pas. Le seul choix de confidentialité que l'app peut voir et respecter est
  « Masquer mon nom ».

## Consommation

Mesurée sur une GTX 1060 :

- **CPU** : 0 % au repos. La fenêtre ne se redessine que quand les données changent ou quand
  tu bouges la souris dessus. Le fil de fond vérifie toutes les 5 secondes si une partie est en
  cours, et toutes les 2 secondes pendant la sélection d'agent.
- **RAM** : 70 à 120 Mo selon les mesures, dont l'essentiel vient du pilote OpenGL de NVIDIA
  chargé dans le processus.
- **Exe** : 10 Mo.
- **Ouverture automatique** : le programme de surveillance occupe environ 13 Mo et ne fait aucune
  requête réseau.

## Compiler

Il faut [Rust](https://rustup.rs) (édition 2024) sur Windows.

```powershell
cargo build --release
```

L'exe est créé dans `target\release\valo-tracker.exe`.

```powershell
cargo test
```

Trois tests manuels interrogent le vrai Riot Client (il doit être lancé). Ils n'affichent ni
pseudos ni jetons :

```powershell
cargo test -- --ignored --nocapture
```

Aperçu de l'interface avec de fausses données (version debug seulement). `VALO_DEMO` choisit
la vue : `live`, `pregame`, `recap`, `history`, `progress` ou `settings`. La démo tourne à côté
d'un Valo Tracker déjà lancé, avec ses propres réglages : elle ne touche pas aux tiens.

```powershell
$env:VALO_DEMO="progress"; cargo run
```

Pousser un tag `v*` (par exemple `v0.2.0`) compile l'exe sur GitHub Actions et publie une
release avec.

## Comment ça marche

| Étape | Source |
|---|---|
| Jetons de session | API locale du Riot Client (`127.0.0.1`, lockfile) |
| Région, version du jeu | Arguments de lancement de VALORANT, sinon `ShooterGame.log` |
| Sélection d'agent (ton équipe seulement) | Serveur GLZ (`pregame`) |
| Partie en cours, agents, joueur masqué ou non | Serveur GLZ (`core-game`) |
| Ton groupe, pour ne pas signaler tes amis | Serveur GLZ (`parties`) |
| Pseudos, rangs, historique, détails des parties, RR | Serveur PD (`name-service`, `mmr`, `match-history`, `match-details`, `competitiveupdates`) |
| Dates des actes (rang de l'acte précédent) | Serveur shared (`content-service`) |
| Noms des agents et des cartes | valorant-api.com (données statiques, rien sur les joueurs) |
| Nouvelle version | api.github.com (une requête au démarrage, désactivable) |

Les détails de partie sont gardés en mémoire pendant la session : des coéquipiers d'un même
groupe ne les téléchargent qu'une fois. En cas de limite de requêtes (HTTP 429), l'app attend puis
réessaie. L'historique perso se met à jour hors partie, pour ne pas ralentir le tableau.

## Limites

- **API non officielle.** Ces endpoints ne sont pas documentés par Riot et peuvent changer à
  chaque patch. Leur usage par une app tierce n'est pas approuvé par Riot : c'est une zone grise
  de leurs conditions d'utilisation, et c'est ton compte qui porte le risque.
- **Windows uniquement**, comme VALORANT.
- **Historique limité par Riot** : le serveur ne renvoie que tes parties récentes. Le cache local
  garde les plus anciennes au fil du temps.

## Structure

```
src/
  main.rs          démarrage : fenêtre, instance unique, mode --watch
  tracker.rs       boucle de fond : sélection d'agent, partie en cours, récap, historique perso
  encounters.rs    joueurs déjà croisés
  advanced.rs      stats avancées manche par manche (premiers kills, KAST, clutchs…)
  ui.rs            onglets egui et courbe de RR
  stats.rs         KDA, %HS, ACS, victoires, séries, groupes probables, rangs
  history.rs       tes parties, courbe de RR, session, cache disque
  smurf.rs         indicateur « smurf ? »
  settings.rs      réglages sauvegardés
  content.rs       noms d'agents, de cartes, de rangs et de modes
  platform.rs      Windows : instance unique, processus, démarrage auto, raccourci, son
  watcher.rs       mode --watch (ouverture avec VALORANT)
  tray.rs          icône de la zone de notification
  icon.rs          icône dessinée par le code
  riot/local.rs    lockfile, API locale, log du jeu
  riot/remote.rs   serveurs VALORANT (GLZ, PD, shared)
  riot/models.rs   formats des réponses
```

## Licence

[MIT](LICENSE). Valo Tracker n'est ni approuvé ni soutenu par Riot Games. VALORANT est une
marque de Riot Games, Inc.
