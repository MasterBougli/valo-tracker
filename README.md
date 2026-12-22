# Valo Tracker

[![CI](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MasterBougli/valo-tracker)](https://github.com/MasterBougli/valo-tracker/releases/latest)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

**Français** · [English](README.en.md)

Petit tracker VALORANT pour Windows, écrit en Rust. Il remplace l'app Overwolf sans sa
consommation : **un seul fichier `.exe`, 0 % de CPU au repos**, aucune installation.

![Valo Tracker : partie en cours, sélection d'agent, historique, progression, comptes](docs/demo.gif)

- **Partie en cours** : rang (et celui de l'acte précédent), meilleur rang, K/D/A, %HS, ACS,
  victoires et série en cours de chaque joueur visible, ses stats sur l'agent qu'il joue, les
  groupes probables, et un indicateur « smurf ? » discret.
- **Sélection d'agent** : les mêmes infos pour ton équipe, tes stats sur la carte et avec ton
  agent, tes meilleurs agents sur cette carte, et un son quand la sélection commence.
- **Joueurs déjà croisés** : « était avec toi » ou « était contre toi » à côté d'un joueur que tu
  as déjà rencontré, par exemple dans ta partie d'avant.
- **Récap de fin de partie** : ta partie comparée à ta moyenne.
- **Mes parties** : ton historique, avec les RR gagnés ou perdus, le bilan de ta session, et
  chaque partie manche par manche.
- **Progression** : ta courbe de RR, ton objectif de rang (« encore ~4 victoires »), tes
  tendances, tes stats avancées (premiers kills, KAST, clutchs), par arme, ton économie, et tes
  stats par agent, par carte et selon l'heure.
- **Mes comptes** : tous tes comptes qui ont joué sur ce PC, avec leur rang, leur niveau, leurs
  sanctions en cours et, si tu veux, leur login et une note.
- **Images du jeu** : portraits des agents, insignes de rang, cartes et armes (désactivable).
- **En français ou en anglais**, au choix dans les paramètres.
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

**Nouvelle version** : quitte d'abord l'ancienne (clic droit sur l'icône rouge près de l'horloge,
*Quitter*), sinon c'est elle qui se réaffiche. Puis lance le nouvel exe. Tes réglages et tes
données ne sont pas dans l'exe : tu les retrouves.

## Les onglets

### Partie en cours

![Partie en cours](docs/partie-en-cours.png)

Toute la partie apparaît dès qu'elle commence. En haut, le bandeau de la carte et les rôles de
chaque équipe (duellistes, initiateurs, contrôleurs, sentinelles).

| Colonne | Contenu |
|---|---|
| Rang | Rang actuel dans l'acte en cours, avec les RR. Pour un joueur pas encore classé dans l'acte : son rang à la fin de son dernier acte (« avant : Immortel 1 ») |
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

Le liseré à gauche de chaque ligne est vert pour une victoire, rouge pour une défaite.

Le bouton **Manches** d'une partie ouvre son détail, manche par manche : côté, résultat et façon
dont elle s'est terminée, tes kills et l'arme qui t'a tué, tes dégâts, ton arme et ton
équipement, et les moments forts (premier kill, clutch, 3K, spike posée…). Seulement **ta**
ligne : dans une ancienne partie, on ne sait plus qui masquait son nom, donc aucun autre joueur
n'est affiché. Une requête par partie ouverte. Au-dessus du tableau, une frise résume la partie :
un carré vert par manche gagnée, rouge par manche perdue.

![Détail d'une partie](docs/detail-partie.png)

### Progression

Ta courbe de RR sur l'acte en cours (survole-la pour voir chaque partie), ton meilleur rang de
l'acte, ton rang à la fin de l'acte précédent et ton meilleur rang depuis 2022.

L'**objectif de rang** dit combien de RR il te manque pour le rang suivant, et à peu près combien
de victoires, d'après tes 20 dernières parties classées. Il s'affiche aussi sur l'écran
d'attente. Une jauge montre où tu en es entre ton rang et le suivant. L'objectif et la jauge
s'arrêtent à Ascendant 3 : à partir d'Immortel, les rangs ne se jouent plus par paliers de
100 RR.

En dessous : tes **tendances** (K/D et ACS de tes 20 dernières parties, avec ta moyenne), tes
**stats avancées**, tes stats **par arme** et ton **économie**, tes résultats **selon l'heure**
(matin, après-midi, soir, nuit), puis tes stats par agent et par carte.

Les stats avancées sont calculées manche par manche :

| Stat | Contenu |
|---|---|
| Premiers kills / premières morts | Qui ouvre la manche : ton kill, ou ta mort (moyenne par partie) |
| KAST | Part des manches où tu as un kill, une assist, où tu es en vie à la fin, ou où ta mort est vengée dans les 5 secondes |
| Clutchs gagnés | Manches où tu étais le dernier en vie de ton équipe face à au moins un adversaire, et combien tu en as gagné |
| Multi-kills | Manches à 3, 4 et 5 kills |
| Spikes | Spikes posées et désamorcées |

À côté, la **répartition de tes tirs** : la part de tes tirs touchés à la tête, au corps et dans
les jambes, sur une silhouette.

Elles sont tirées des détails des parties déjà téléchargés pour ton historique. Après une mise à
jour qui en ajoute (0.3, 0.4), tes dernières parties sont relues une fois pour les remplir. Elles
ne comptent que les modes avec spike (pas le combat à mort ni l'escalade).

- **Par arme** : tes kills avec chaque arme, et ton %HS pendant les manches où c'était ton arme
  principale (le jeu ne donne pas les tirs arme par arme). Les kills avec une compétence sont à
  part.
- **Économie** : ta part de manches gagnées en manche pistolet, en éco (pistolet seulement), en
  force (pistolet-mitrailleur ou fusil à pompe) et en achat complet (fusil, sniper,
  mitrailleuse), d'après ton arme principale. Compétition, non classée et Premier seulement :
  les autres modes ont une économie différente.
- **Selon l'heure** : l'heure de début de la partie, à l'heure de ton PC.

![Progression](docs/progression.png)

![Progression : tendances, répartition des tirs, armes, économie](docs/progression-bas.png)

### Mes comptes

![Mes comptes](docs/mes-comptes.png)

Un résumé de tous tes comptes, sans avoir à te connecter à chacun pour vérifier.

- **D'où vient la liste** : le jeu garde un dossier de réglages par compte qui a joué sur ce PC.
  Le tracker lit seulement le **nom** de ces dossiers, et ajoute le compte connecté au Riot
  Client. Impossible d'ajouter un compte en tapant un pseudo : la liste ne sert pas à suivre
  quelqu'un d'autre.
- **Rang et meilleur rang** : mis à jour pour tous les comptes dès qu'un de tes comptes est
  connecté, puis toutes les 30 minutes (bouton **Rafraîchir**).
- **Niveau et sanctions** : le jeu ne les donne qu'au **compte connecté**. Pour les autres,
  le tracker affiche les dernières valeurs lues, et la colonne *Vu connecté* dit de quand elles
  datent. « — » veut dire jamais lu : connecte-toi une fois à ce compte avec le tracker ouvert.
- **Sanctions** : la plus grave en cours et le temps restant (« Classé bloqué · encore 3 j »).
  Survole la cellule pour le détail : date de fin, motif (AFK, communication…), et les sanctions
  terminées. Types reconnus : files bloquées, attente avant de relancer, pénalité de RR,
  restriction de communication, Premier bloqué, ban du jeu, avertissement.
- **Login** (à activer) : coche **Retenir mes logins** pour voir, sous chaque pseudo, le login
  (nom d'utilisateur) avec lequel te connecter. Un clic dessus le copie. Le Riot Client ne donne
  que celui du **compte connecté** : connecte-toi une fois à chaque compte avec le tracker
  ouvert, et attends que son login s'affiche avant de passer au suivant. Décocher efface les
  logins retenus.
- **Note** : une ligne à toi par compte (« duo avec les potes », un login pas encore lu…). Clique
  sur *ajouter une note*, ou sur la note pour la modifier. Entrée ou un clic ailleurs
  l'enregistre, Échap annule. Vide-la pour l'effacer. N'y mets jamais un mot de passe.
- **Masquer** : remplace les logins et les notes par des points, pour un stream ou un partage
  d'écran. Un clic sur les points copie quand même le login, mais les notes ne se modifient pas.
- **Retirer** (absent pour le compte connecté) : enlève un compte de la liste, celui d'un ami qui a
  joué chez toi par exemple, et efface tout ce que le tracker en gardait : rang, parties, joueurs
  croisés, login et note. Il ne revient que si tu t'y connectes, ou avec *Réafficher les comptes
  retirés*.

Le tracker ne change pas de compte à ta place et ne lit ni mot de passe ni session enregistrée.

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
  Si tu déplaces l'exe ou changes de version, ouvre-le une fois : l'option le suit, au plus tard
  au prochain démarrage de Windows.
- **Langue** : français ou anglais. Par défaut, celle de Windows.
- **Afficher les images du jeu** : portraits des agents, insignes de rang, bandeau de la carte,
  silhouettes des armes et icônes de rôle. Environ 2 Mo téléchargés une seule fois, puis gardés
  sur ton PC. Décoche pour un affichage en texte seul, sans aucun téléchargement.
- **Vérifier les mises à jour automatiquement** : une requête à GitHub au lancement, puis toutes
  les 6 heures tant que l'app est ouverte. L'état est affiché juste en dessous (« À jour,
  vérifié il y a 10 min »), avec un bouton **Vérifier maintenant**. Si une nouvelle version
  existe, un bandeau propose de la télécharger. Rien ne s'installe tout seul.
- **Ouvrir le journal d'erreurs** : ouvre le dossier de `valo-tracker.log`, utile si tu
  signales un problème. Voir *Confidentialité*.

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
| Mes comptes | Aucune partie : le rang actuel de chaque compte | Non |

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
- **Mises à jour** : une requête à `api.github.com` au démarrage puis toutes les 6 heures, avec
  « valo-tracker » comme seul identifiant. Rien sur toi ni sur tes parties. Désactivable dans
  les paramètres.
- **Détail d'une partie** : seulement ta ligne, aucun autre joueur.
- **Mes comptes** : la liste vient des noms des dossiers de réglages du jeu
  (`%LOCALAPPDATA%\VALORANT\Saved\Config`) et du compte connecté, jamais d'un pseudo tapé. Le
  tracker ne lit pas les sessions enregistrées du Riot Client ni aucun mot de passe. Le niveau et
  les sanctions ne sont demandés que pour le compte connecté. Pour tes autres comptes, il demande
  seulement le pseudo et le rang, comme pour un joueur visible d'une partie, et respecte le badge
  d'acte caché. Tout est gardé dans `%LOCALAPPDATA%\valo-tracker\comptes.json`, sur ton PC.
- **Logins et notes** : le login n'est demandé au Riot Client que si tu coches *Retenir mes
  logins*, et seulement pour le compte connecté. Riot conseille de le garder pour toi : logins et
  notes sont chiffrés par Windows pour ton compte Windows, dans
  `%LOCALAPPDATA%\valo-tracker\logins.dat`. Copié sur un autre PC ou ouvert depuis un autre compte
  Windows, ce fichier est normalement illisible. Un programme lancé sur ton compte peut le lire.
  Rien n'est envoyé, et aucun login n'apparaît dans le journal d'erreurs. Un login copié d'un clic
  ne reste pas dans l'historique du presse-papiers (`Win + V`), et Windows ne l'envoie pas à tes
  autres appareils.
- **Si tu réinstalles Windows**, `logins.dat` devient illisible, même remis depuis une sauvegarde.
  Note tes logins ailleurs avant.
- **Images du jeu** : téléchargées depuis `media.valorant-api.com`, des fichiers fixes sans
  rapport avec les joueurs. Toute la liste est prise d'un coup, une seule fois : les requêtes ne
  disent donc ni quelle carte tu joues, ni avec quels agents. Elles sont gardées dans
  `%LOCALAPPDATA%\valo-tracker\images`.
- **Journal d'erreurs** (`%LOCALAPPDATA%\valo-tracker\valo-tracker.log`) : les erreurs et
  les plantages, pour comprendre un problème. Il reste sur ton PC, rien n'est envoyé. Il ne
  contient aucun pseudo, et les identifiants (joueurs, parties) et jetons sont masqués avant
  d'écrire. Il est limité à 512 Ko (l'ancien est gardé à côté).
- **Cache local** (`%LOCALAPPDATA%\valo-tracker`) :
  - ton historique ne contient que **ta** ligne de chaque partie (tes stats, ton résultat, tes RR) ;
  - pour les joueurs déjà croisés, l'app garde, par partie, l'identifiant interne Riot des
    joueurs qui ne masquaient pas leur nom, et s'ils étaient avec toi ou contre toi. Rien
    d'autre : ni pseudo, ni stats. Le fichier reste sur ton PC.

  Le bouton *Vider le cache* efface les deux. Il ne touche ni à la liste de tes comptes, ni à
  leurs logins et leurs notes. Le bouton *Retirer* d'un compte efface tout ce qui le concerne, sauf
  son identifiant interne Riot et sa région, pour qu'il ne revienne pas tout seul dans la liste.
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
- **Exe** : 12 Mo.
- **Ouverture automatique** : le programme de surveillance occupe environ 13 Mo et ne fait aucune
  requête réseau.

## Compiler

Il faut [Rust](https://rustup.rs) (édition 2024) sur Windows, avec les outils de compilation
C++ de Visual Studio (le kit Windows fournit `rc.exe`, qui met l'icône et la version dans l'exe).

```powershell
cargo build --release
```

L'exe est créé dans `target\release\valo-tracker.exe`.

```powershell
cargo test
```

D'autres tests, à lancer à la main, interrogent le vrai Riot Client (il doit être ouvert, et
connecté). Ils n'affichent ni pseudos, ni logins, ni jetons :

```powershell
cargo test live_ -- --ignored --nocapture
```

L'icône de l'exe (`assets/valo-tracker.ico`) est générée à partir du dessin de `src/icon.rs` :

```powershell
cargo test write_ico -- --ignored
```

Aperçu de l'interface avec de fausses données (version debug seulement). `VALO_DEMO` choisit
la vue : `live`, `pregame`, `recap`, `history`, `detail`, `progress`, `accounts` ou `settings`, et
`VALO_DEMO_LANG="en"` la met en anglais. La démo tourne à côté d'un Valo Tracker déjà lancé,
avec ses propres réglages : elle ne touche pas aux tiens.

```powershell
$env:VALO_DEMO="progress"; cargo run
```

Pousser un tag `v*` (par exemple `v0.4.0`) compile l'exe sur GitHub Actions et publie une
release avec. Son texte est la section du même numéro dans [CHANGELOG.md](CHANGELOG.md) : le
tag échoue tout de suite si elle manque.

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
| Tes comptes vus sur ce PC | Noms des dossiers de `%LOCALAPPDATA%\VALORANT\Saved\Config` |
| Niveau et sanctions du compte connecté | Serveur PD (`account-xp`, `restrictions`) |
| Login du compte connecté (désactivé par défaut) | API locale du Riot Client (`rso-auth/v1/authorization/userinfo`) |
| Noms des agents, des cartes et des armes | valorant-api.com (données statiques, rien sur les joueurs) |
| Images des agents, rangs, cartes, armes et rôles | media.valorant-api.com (une seule fois, désactivable) |
| Nouvelle version | api.github.com (au démarrage puis toutes les 6 heures, désactivable) |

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

Chaque module garde ses tests dans un fichier à part (`src/history/tests.rs`…).

```
src/
  main.rs          démarrage : fenêtre, instance unique, mode --watch
  tracker/         boucle de fond
    mod.rs           le cycle : quoi charger, quand
    snapshot.rs      l'état partagé avec la fenêtre
    live.rs          sélection d'agent et partie en cours
    own.rs           ton historique, le récap, le détail d'une partie
    accounts.rs      mise à jour de la liste de tes comptes
    update.rs        nouvelle version sur GitHub
    assets.rs        téléchargement des images du jeu
    demo.rs          fausses données (captures d'écran)
  ui/              fenêtre egui
    mod.rs           onglets, bandeaux, raccourci
    live.rs          tableau des joueurs, carte de la sélection d'agent
    my_matches.rs    Mes parties
    detail.rs        une partie manche par manche
    progress.rs      Progression
    accounts_tab.rs  Mes comptes
    login_lines.rs   login et note de chaque compte
    insights.rs      objectif de rang, tendances, armes, économie, heure
    chart.rs         courbe de RR, petites courbes, jauges et barres
    pictures.rs      images du jeu (agents, rangs, cartes, armes, rôles)
    settings_tab.rs  Paramètres
    badges.rs, recap.rs, widgets.rs
  i18n.rs          français ou anglais (t!, tf!)
  images.rs        images du jeu : noms de fichiers, téléchargement
  journal.rs       journal d'erreurs local
  encounters.rs    joueurs déjà croisés
  accounts.rs      tes comptes : dossiers du jeu, sanctions, fichier comptes.json
  logins.rs        logins et notes, fichier chiffré logins.dat
  advanced.rs      manche par manche : premiers kills, KAST, clutchs, armes, économie
  stats.rs         KDA, %HS, ACS, victoires, séries, groupes probables, rangs
  history.rs       tes parties, courbe de RR, session, cache disque
  smurf.rs         indicateur « smurf ? »
  settings.rs      réglages sauvegardés
  content.rs       noms d'agents, de cartes, de rangs et de modes
  platform.rs      Windows : instance unique, processus, démarrage auto, raccourci, son,
                   chiffrement, copie d'un login
  watcher.rs       mode --watch (ouverture avec VALORANT)
  tray.rs          icône de la zone de notification
  icon.rs          icône dessinée par le code
  riot/local.rs    lockfile, API locale, log du jeu
  riot/remote.rs   serveurs VALORANT (GLZ, PD, shared)
  riot/models.rs   formats des réponses
```

## Licence

[MIT](LICENSE) pour le code. Valo Tracker n'est ni approuvé ni soutenu par Riot Games. VALORANT
est une marque de Riot Games, Inc. Les images du jeu (agents, rangs, cartes, armes) appartiennent
à Riot Games : elles ne sont pas dans ce dépôt, l'app les télécharge depuis valorant-api.com.
