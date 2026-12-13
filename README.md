# Valo Tracker

[![CI](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MasterBougli/valo-tracker)](https://github.com/MasterBougli/valo-tracker/releases/latest)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

Petit tracker VALORANT pour Windows, écrit en Rust. Il remplace l'app Overwolf sans sa
consommation : **un seul fichier `.exe`, 0 % de CPU au repos**, aucune installation.

![Partie en cours](docs/partie-en-cours.png)

- **Partie en cours** : rang, meilleur rang de l'acte, K/D/A, %HS, ACS et victoires de chaque
  joueur visible, avec un indicateur « smurf ? » discret.
- **Récap de fin de partie** : ta partie comparée à ta moyenne.
- **Mes parties** : ton historique, avec les RR gagnés ou perdus.
- **Progression** : ta courbe de RR sur l'acte, tes stats par agent et par carte.
- **Zone de notification** et **ouverture automatique** au lancement de VALORANT.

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

Les infos apparaissent dès que la partie commence (capture ci-dessus). Rien n'est affiché
pendant la sélection d'agent : regarder les stats des adversaires avant le match, c'est ce que
Riot appelle du « scouting », et c'est interdit.

| Colonne | Contenu |
|---|---|
| Rang | Rang actuel dans l'acte en cours, avec les RR |
| Meilleur | Meilleur rang atteint dans l'acte (« caché » si le joueur masque son badge d'acte) |
| K / D / A, K/D, %HS, ACS | Moyennes sur ses dernières parties |
| Victoires | Part de victoires sur ces mêmes parties |

Le mode **compact** (dans Paramètres) ne garde que Agent, Joueur, Rang, K/D et %HS.

### Récap de fin de partie

Quand une partie se termine, le tracker attend que les serveurs la publient (avec tes RR en
classé), puis la compare à ta moyenne.

![Récap de fin de partie](docs/recap.png)

### Mes parties

Ton historique, filtrable par mode. Les parties sont gardées dans un cache sur ton PC : elles ne
sont téléchargées qu'une fois.

![Mes parties](docs/mes-parties.png)

### Progression

Ta courbe de RR sur l'acte en cours (survole-la pour voir chaque partie), ton meilleur rang, et
tes stats par agent et par carte.

![Progression](docs/progression.png)

### Paramètres

![Paramètres](docs/parametres.png)

- **Fermer la fenêtre la réduit dans la zone de notification** : l'icône rouge reste près de
  l'horloge. Clic gauche pour afficher ou cacher la fenêtre, clic droit pour *Quitter*.
- **Ouvrir automatiquement quand VALORANT démarre** : un petit programme sans fenêtre se lance
  avec Windows (clé « Run » de ton compte, pas besoin d'être administrateur) et ouvre le
  tracker quand le jeu démarre. Il ne fait rien d'autre que regarder la liste des processus
  toutes les 5 secondes, sans réseau. Décocher l'option l'arrête et le retire du démarrage.
  Si tu déplaces l'exe, décoche puis recoche l'option : le chemin est enregistré dans le
  registre.

## Sur combien de parties sont calculées les stats ?

| Où | Parties utilisées | Réglable |
|---|---|---|
| Partie en cours (chaque joueur) | Ses **5** dernières parties en Compétition | 5, 10 ou 20 parties ; Compétition, Non classée, Swiftplay ou tous les modes |
| Récap de fin de partie | Ta moyenne sur tes **20** parties précédentes du même mode | Non |
| Mes parties, Progression | Tes **20** dernières parties à chaque mise à jour, jusqu'à 500 gardées sur le PC | 20, 50 ou 100 |
| Indicateur smurf | Les mêmes que la partie en cours, **3 au minimum** | Suit le réglage de la partie en cours |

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
au-dessus de Diamant, ni avec « Tous les modes » (le combat à mort fausserait les stats). Tu peux
le désactiver dans les paramètres.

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
- **Badge d'acte caché** : le meilleur rang du joueur n'est pas affiché.
- **Niveau du compte caché** : il n'est pas utilisé par l'indicateur smurf.
- **Cache local** : `%LOCALAPPDATA%\valo-tracker` ne contient que **ta** ligne de chaque partie
  (tes stats, ton résultat, tes RR). Rien sur les autres joueurs n'est écrit sur le disque.
  Le bouton *Vider le cache* l'efface.
- **Profils « privés » de tracker.gg** : ce réglage n'existe que chez tracker.gg et le jeu ne le
  transmet pas. Le seul choix de confidentialité que l'app peut voir et respecter est
  « Masquer mon nom ».

## Consommation

Mesurée sur une GTX 1060 :

- **CPU** : 0 % au repos. La fenêtre ne se redessine que quand les données changent ou quand
  tu bouges la souris dessus ; le fil de fond vérifie toutes les 5 secondes si une partie est
  en cours.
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

Deux tests manuels interrogent le vrai Riot Client (il doit être lancé). Ils n'affichent ni
pseudos ni jetons :

```powershell
cargo test -- --ignored --nocapture
```

Aperçu de l'interface avec de fausses données (version debug seulement). `VALO_DEMO` choisit
l'onglet : `live`, `recap`, `history`, `progress` ou `settings`.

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
| Partie en cours, agents, joueur masqué ou non | Serveur GLZ (`core-game`) |
| Pseudos, rangs, historique, détails des parties, RR | Serveur PD (`name-service`, `mmr`, `match-history`, `match-details`, `competitiveupdates`) |
| Noms des agents et des cartes | valorant-api.com (données statiques, rien sur les joueurs) |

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
  tracker.rs       boucle de fond : partie en cours, récap, historique perso
  ui.rs            onglets egui et courbe de RR
  stats.rs         KDA, %HS, ACS, victoires, rang et meilleur rang
  history.rs       tes parties, courbe de RR, cache disque
  smurf.rs         indicateur « smurf ? »
  settings.rs      réglages sauvegardés
  content.rs       noms d'agents, de cartes, de rangs et de modes
  platform.rs      Windows : instance unique, processus, démarrage automatique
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
