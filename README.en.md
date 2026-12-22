# Valo Tracker

[![CI](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/valo-tracker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MasterBougli/valo-tracker)](https://github.com/MasterBougli/valo-tracker/releases/latest)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

[Français](README.md) · **English**

A small VALORANT tracker for Windows, written in Rust. It replaces the Overwolf app without
the resource cost: **a single `.exe` file, 0% CPU when idle**, no installation.

![Valo Tracker: live match, agent select, match history, progress, accounts](docs/en/demo.gif)

- **Live match**: rank (and last act's rank), peak rank, K/D/A, HS%, ACS, win rate and current
  streak for every visible player, their stats on the agent they play, likely parties, and a
  discreet "smurf?" indicator.
- **Agent select**: the same info for your team, your stats on the map and with your agent, your
  best agents on this map, and a sound when agent select starts.
- **Players you've met before**: "was with you" or "was against you" next to a player you have
  already met, for example in your previous match.
- **End-of-match recap**: your match compared to your average.
- **My matches**: your history, with the RR gained or lost, your session summary, and each match
  round by round.
- **Progress**: your RR curve, your rank goal ("~4 more wins"), your trends, your advanced stats
  (first kills, KAST, clutches), per weapon, your economy, and your stats per agent, per map and
  by time of day.
- **My accounts**: all your accounts that played on this PC, with their rank, level, current
  penalties and, if you want, their login and a note.
- **Game images**: agent portraits, rank badges, maps and weapons (can be turned off).
- **In English or French**, your choice in the settings.
- **Notification area**, **keyboard shortcut** and **auto-open** when VALORANT starts.

Players who turned on **"Hide my name"** stay masked: the app makes no request about them.

## Installation

1. Download `valo-tracker.exe` from the
   [latest release](https://github.com/MasterBougli/valo-tracker/releases/latest).
2. Run it. That's it: no installer, no account to create.

Windows may show "Windows protected your PC": the exe is not signed (a certificate is expensive
for a free project). Click *More info*, then *Run anyway*. You can also build it yourself (see
below).

**New version**: quit the old one first (right click on the red icon near the clock, *Quit*),
otherwise it is the one that shows up again. Then run the new exe. Your settings and data are not
in the exe: they are kept.

## The tabs

### Live match

![Live match](docs/en/live-match.png)

The whole match shows up as soon as it starts. At the top, the map banner and each team's roles
(duelists, initiators, controllers, sentinels).

| Column | Content |
|---|---|
| Rank | Current rank in the current act, with RR. For a player not ranked yet this act: their rank at the end of their last act ("before: Immortal 1") |
| Peak | Best rank reached this act, and "max" followed by the best rank since 2022 if it is higher. "hidden" if the player hides their act badge |
| K / D / A, K/D, HS%, ACS | Averages over their last matches |
| Wins | Win rate over those same matches, and the current streak from 3 on ("3 W", "4 L") |
| On agent | Their K/D with the agent they are playing, and over how many of those matches ("never" if they haven't played it) |

**Compact** mode (in Settings) only keeps Agent, Player, Rank, K/D and HS%. If the window is too
narrow for the full table, it scrolls sideways.

"Since 2022": acts from before the Ascendant rank was added (June 2022) are not counted, because
their rank numbers don't match anymore.

#### Likely parties

A purple "party 1", "party 2"... badge links players who were **in the same party in their last
match** and are on the same team: they are probably playing together. Hover the badge to see the
other members. Members of your own party get the "your party" badge.

This is a deduction: two friends who each play on their own are not spotted, and neither is a
party formed just before the match. Only visible players count: a masked player is never linked
to a party.

#### During agent select

Your team shows up as soon as agent select starts, with the same columns. The selected agent
updates every 2 seconds: in italics while it isn't locked, "…" if the player hasn't picked
anything yet. When the match starts, the info already loaded is reused: only the opponents are
left to load.

Above the table, your stats from your history in the same mode:

- **You on Ascent**: your matches on the map, your win rate, your K/D, your HS% and your ACS;
- **You with Jett**: the same with the agent you picked (hovered or locked).

When agent select starts, the app plays the Windows "information" sound and makes its taskbar
icon flash. The window doesn't come in front of the game. You can turn the sound off in the
settings.

![Agent select](docs/en/agent-select.png)

Opponents only show up when the match starts. The game doesn't give them out during agent
select, and looking up their stats before the match is what Riot calls "scouting": it is
forbidden.

#### Players you've met before

A blue badge shows next to a player you have already met:

- **"was with you · previous match"**: they were on your team in your previous match;
- **"was against you · yesterday"**: they were on the other team the last time you met.

Hover the badge for details: how many times with you and against you, the map, and your result
that day.

What counts:

- Only matches tracked by Valo Tracker count. Riot's server history is not used, because we
  wouldn't know who was hiding their name in it.
- A player who hides their name is **never** kept. And if they hide it in the current match,
  they are never compared: the app can't be used to recognize someone who hides their name.
- Members of your party are not flagged.
- Custom games, Deathmatch and the Range are not kept.

You can turn the badge off in the settings: unchecking it also stops keeping track.

### End-of-match recap

When a match ends, the tracker waits for the servers to publish it (with your RR in
Competitive), then compares it to your average.

![End-of-match recap](docs/en/recap.png)

### My matches

Your history, filterable by mode. Matches are kept in a cache on your PC: they are only
downloaded once.

At the top, your **session** summary: your matches played less than 3 hours apart, all modes
combined, with your wins, your losses and the RR gained or lost in Competitive. It also shows on
the waiting screen, as long as your last match is less than 6 hours old.

![My matches](docs/en/my-matches.png)

The edge on the left of each line is green for a win, red for a loss.

The **Rounds** button on a match opens its details, round by round: side, result and how it
ended, your kills and the weapon that killed you, your damage, your weapon and your loadout, and
the highlights (first kill, clutch, 3K, spike planted...). Only **your** line: in an old match,
we can't know anymore who was hiding their name, so no other player is shown. One request per
opened match. Above the table, a strip sums up the match: a green square per round won, a red one
per round lost.

![Match details](docs/en/match-details.png)

### Progress

Your RR curve for the current act (hover it to see each match), your peak rank this act, your
rank at the end of the previous act and your best rank since 2022.

The **rank goal** tells you how many RR you are missing for the next rank, and roughly how many
wins, based on your last 20 Competitive matches. It also shows on the waiting screen. A gauge
shows where you stand between your rank and the next one. The goal and the gauge stop at
Ascendant 3: from Immortal up, ranks are no longer 100 RR steps.

Below: your **trends** (K/D and ACS over your last 20 matches, with your average), your
**advanced stats**, your stats **per weapon** and your **economy**, your results **by time of
day** (morning, afternoon, evening, night), then your stats per agent and per map.

Advanced stats are computed round by round:

| Stat | Content |
|---|---|
| First kills / first deaths | Who opens the round: your kill, or your death (average per match) |
| KAST | Share of rounds where you get a kill, an assist, are alive at the end, or your death is traded within 5 seconds |
| Clutches won | Rounds where you were the last one alive on your team against at least one opponent, and how many you won |
| Multi-kills | Rounds with 3, 4 and 5 kills |
| Spikes | Spikes planted and defused |

Next to them, **where your shots land**: the share of your hits to the head, body and legs, on a
figure.

They come from the match details already downloaded for your history. After an update that adds
some (0.3, 0.4), your latest matches are read again once to fill them in. They only count modes
with a spike (not Deathmatch or Escalation).

- **Per weapon**: your kills with each weapon, and your HS% during the rounds where it was your
  main weapon (the game doesn't give shots weapon by weapon). Kills with an ability are listed
  separately.
- **Economy**: your round win rate in pistol rounds, eco (pistol only), force buy (SMG or
  shotgun) and full buy (rifle, sniper, machine gun), based on your main weapon. Competitive,
  Unrated and Premier only: other modes have a different economy.
- **By time of day**: the start time of the match, in your PC's time.

![Progress](docs/en/progress.png)

![Progress: trends, where your shots land, weapons, economy](docs/en/progress-bottom.png)

### My accounts

![My accounts](docs/en/my-accounts.png)

A summary of all your accounts, without signing in to each one to check.

- **Where the list comes from**: the game keeps one settings folder per account that played on
  this PC. The tracker only reads the **name** of those folders, and adds the account signed in
  to the Riot Client. You can't add an account by typing a name: the list isn't meant for
  following someone else.
- **Rank and peak rank**: updated for every account as soon as one of your accounts is signed
  in, then every 30 minutes (**Refresh** button).
- **Level and penalties**: the game only gives them to the **signed-in account**. For the
  others, the tracker shows the last values it read, and the *Last signed in* column says how
  old they are. "—" means never read: sign in to that account once with the tracker open.
- **Penalties**: the most serious current one and the time left ("Competitive blocked · 3 days
  left"). Hover the cell for details: end date, reason (AFK, communication…), and penalties that
  have ended. Known types: queues blocked, queue delay, RR penalty, communication restriction,
  Premier blocked, game ban, warning.
- **Login** (off by default): tick **Remember my logins** to see, under each name, the login
  (username) to sign in with. Click it to copy it. The Riot Client only gives the one of the
  **signed-in account**: sign in to each account once with the tracker open, and wait for its
  login to show up before moving on to the next one. Unticking erases the remembered logins.
- **Note**: one line of your own per account ("duo with friends", a login not read yet…). Click
  *add a note*, or the note itself to edit it. Enter or a click elsewhere saves it, Escape
  cancels. Empty it to erase it. Never write a password there.
- **Hide**: replaces logins and notes with dots, for a stream or a shared screen. Clicking the
  dots still copies the login, but notes cannot be edited.
- **Remove** (not shown for the signed-in account): takes an account off the list, a friend's who
  played at your place for example, and erases everything the tracker kept about it: rank,
  matches, players met, login and note. It only comes back if you sign in to it, or with *Show
  removed accounts again*.

The tracker doesn't switch accounts for you and reads no password or saved session.

### Settings

![Settings](docs/en/settings.png)

- **Sound when agent select starts**: see above.
- **Closing the window minimizes it to the notification area**: the red icon stays near the
  clock. Left click to show or hide the window, right click for *Quit*.
- **Shortcut to show or hide the window**: `Ctrl + Shift + F9` by default, usable in game
  (VALORANT in borderless fullscreen). While the app runs, the combination you pick no longer
  reaches other software: `Ctrl + Alt + V`, for example, would replace Office's paste special.
  If another program already took it, a message tells you: pick another one.
- **Open automatically when VALORANT starts**: a small program with no window starts with
  Windows (the "Run" key of your account, no need to be an administrator) and opens the tracker
  when the game starts. It does nothing else than look at the process list every 5 seconds,
  without any network. Unchecking the option stops it and removes it from startup. If you move
  the exe or change version, open it once: the option follows it, at the latest the next time
  Windows starts.
- **Language**: French or English. Windows' language by default.
- **Show game images**: agent portraits, rank badges, the map banner, weapon silhouettes and
  role icons. About 2 MB downloaded once, then kept on your PC. Untick it for a text-only
  display with no download at all.
- **Check for updates automatically**: one request to GitHub at launch, then every 6 hours while
  the app is open. The status is shown right below ("Up to date, checked 10 min ago"), with a
  **Check now** button. If a new version exists, a banner offers to download it. Nothing
  installs by itself.
- **Open the error log**: opens the folder of `valo-tracker.log`, useful if you report a
  problem. See *Privacy*.

## How many matches are the stats based on?

| Where | Matches used | Adjustable |
|---|---|---|
| Live match (each player) | Their last **5** Competitive matches | 5, 10 or 20 matches; Competitive, Unrated, Swiftplay or all modes |
| End-of-match recap | Your average over your **20** previous matches in the same mode | No |
| My matches, Progress | Your last **20** matches at each refresh, up to 500 kept on the PC | 20, 50 or 100 |
| Smurf indicator | Same as the live match, **3 minimum** | Follows the live match setting |
| On agent, current streak, likely parties | Same as the live match (the party comes from their last match) | Follows the live match setting |
| You on the map, you with the agent | Your matches kept on the PC, in the match's mode | No |
| Advanced stats | Your matches kept on the PC that have round details | The tab's mode filter |
| Players you've met before | Your last **300** matches tracked by the app | No |
| My accounts | No matches: each account's current rank | No |

More matches give more reliable stats, but the table takes longer to fill in (each match is a
request to Riot's servers).

## The "smurf?" indicator

An orange "smurf?" badge shows next to a player who plays **clearly above their rank**. Hover
the badge to see the reasons. The tracker counts these signals:

- K/D of at least 1.6;
- ACS of at least 270;
- HS% at least 12 points above the average for their rank;
- at least 75% wins over at least 4 matches;
- account level below 40 (only if the player doesn't hide their level).

It takes **at least 3 signals, including 2 related to gameplay**: a new account alone is not
enough. The badge never shows for you, for a masked player, for a player not ranked this act,
above Diamond, or with "All modes" (Deathmatch would skew the stats). It also doesn't show for a
player who finished the previous act at least 3 ranks higher: they are coming back after a
break, not a smurf. You can turn it off in the settings.

This is an **estimate over a few matches, not proof**: a player who ranks up fast, who comes
back after a break or who is on a good streak can trigger the badge.

### What about cheaters?

The tracker doesn't flag "cheaters", on purpose. Stats can't tell a cheater from a very good
player: a high HS% or a big K/D also show up with honest players. A "cheater" label would often
be wrong, and would push people to harass innocent players. If you suspect someone, use the
**in-game report**: Vanguard and Riot's anti-cheat team have access to data that no tracker
can see.

## Privacy

- **"Hide my name"**: the app only shows the agent and makes no request about that player (no
  name, no rank, no history). If the information is missing from the game's response, the player
  is treated as masked by default.
- **Hidden act badge**: neither the player's peak rank, nor their previous act rank, nor their
  best rank since 2022 is shown or used.
- **Hidden account level**: it is not used by the smurf indicator.
- **Agent select**: only your team is read, never the opponents.
- **Likely parties**: deduced from the matches already downloaded for the visible players'
  stats. No extra request, and a masked player never appears in them.
- **Updates**: one request to `api.github.com` at startup then every 6 hours, with
  "valo-tracker" as the only identifier. Nothing about you or your matches. Can be turned off in
  the settings.
- **Match details**: only your line, no other player.
- **My accounts**: the list comes from the names of the game's settings folders
  (`%LOCALAPPDATA%\VALORANT\Saved\Config`) and from the signed-in account, never from a typed
  name. The tracker doesn't read the Riot Client's saved sessions or any password. Level and
  penalties are only requested for the signed-in account. For your other accounts it only asks
  for the name and rank, as for a visible player in a match, and respects a hidden act badge.
  Everything is kept in `%LOCALAPPDATA%\valo-tracker\comptes.json`, on your PC.
- **Logins and notes**: the Riot Client is only asked for the login if you tick *Remember my
  logins*, and only for the signed-in account. Riot advises keeping it to yourself: logins and
  notes are encrypted by Windows for your Windows account, in
  `%LOCALAPPDATA%\valo-tracker\logins.dat`. Copied to another PC or opened from another Windows
  account, this file is normally unreadable. A program running on your account can read it.
  Nothing is sent, and no login appears in the error log. A login copied with a click does not stay in the
  clipboard history (`Win + V`), and Windows does not send it to your other devices.
- **If you reinstall Windows**, `logins.dat` becomes unreadable, even restored from a backup.
  Write your logins down somewhere else first.
- **Game images**: downloaded from `media.valorant-api.com`, fixed files unrelated to players.
  The whole list is fetched at once, a single time, so the requests say neither which map you
  play nor with which agents. They are kept in `%LOCALAPPDATA%\valo-tracker\images`.
- **Error log** (`%LOCALAPPDATA%\valo-tracker\valo-tracker.log`): errors and crashes, to help
  understand a problem. It stays on your PC, nothing is sent. It contains no player name, and
  IDs (players, matches) and tokens are masked before writing. It is limited to 512 KB (the old
  one is kept next to it).
- **Local cache** (`%LOCALAPPDATA%\valo-tracker`):
  - your history only contains **your** line of each match (your stats, your result, your RR);
  - for players you've met before, the app keeps, per match, the internal Riot ID of the
    players who weren't hiding their name, and whether they were with you or against you.
    Nothing else: no name, no stats. The file stays on your PC.

  The *Clear cache* button erases both. It leaves your accounts list, logins and notes alone:
  an account's *Remove* button erases everything about that account except its internal Riot ID
  and region, so that it does not come back to the list by itself.
- **"Private" tracker.gg profiles**: this setting only exists on tracker.gg and the game doesn't
  pass it on. The only privacy choice the app can see and respect is "Hide my name".

## Resource usage

Measured on a GTX 1060:

- **CPU**: 0% when idle. The window only redraws when the data changes or when you move the
  mouse over it. The background thread checks every 5 seconds whether a match is running, and
  every 2 seconds during agent select.
- **RAM**: 70 to 120 MB depending on the measurements, most of it coming from NVIDIA's OpenGL
  driver loaded in the process.
- **Exe**: 12 MB.
- **Auto-open**: the watcher program takes about 13 MB and makes no network request.

## Building

You need [Rust](https://rustup.rs) (2024 edition) on Windows, with the Visual Studio C++ build
tools (the Windows SDK provides `rc.exe`, which puts the icon and the version in the exe).

```powershell
cargo build --release
```

The exe is created in `target\release\valo-tracker.exe`.

```powershell
cargo test
```

Other tests, to run by hand, query the real Riot Client (it must be open and signed in). They
print no names, no logins and no tokens:

```powershell
cargo test live_ -- --ignored --nocapture
```

The exe icon (`assets/valo-tracker.ico`) is generated from the drawing in `src/icon.rs`:

```powershell
cargo test write_ico -- --ignored
```

Preview of the interface with fake data (debug build only). `VALO_DEMO` picks the view: `live`,
`pregame`, `recap`, `history`, `detail`, `progress`, `accounts` or `settings`, and
`VALO_DEMO_LANG="en"` switches it to English. The demo runs next to an already running Valo
Tracker, with its own settings: it doesn't touch yours.

```powershell
$env:VALO_DEMO="progress"; cargo run
```

Pushing a `v*` tag (for example `v0.4.0`) builds the exe on GitHub Actions and publishes a
release with it. Its text is the section with the same number in [CHANGELOG.md](CHANGELOG.md):
the tag fails right away if it is missing.

## How it works

| Step | Source |
|---|---|
| Session tokens | Riot Client local API (`127.0.0.1`, lockfile) |
| Region, game version | VALORANT launch arguments, otherwise `ShooterGame.log` |
| Agent select (your team only) | GLZ server (`pregame`) |
| Live match, agents, masked player or not | GLZ server (`core-game`) |
| Your party, so your friends aren't flagged | GLZ server (`parties`) |
| Names, ranks, history, match details, RR | PD server (`name-service`, `mmr`, `match-history`, `match-details`, `competitiveupdates`) |
| Act dates (previous act rank) | Shared server (`content-service`) |
| Your accounts seen on this PC | Folder names in `%LOCALAPPDATA%\VALORANT\Saved\Config` |
| Level and penalties of the signed-in account | PD server (`account-xp`, `restrictions`) |
| Login of the signed-in account (off by default) | Riot Client local API (`rso-auth/v1/authorization/userinfo`) |
| Agent, map and weapon names | valorant-api.com (static data, nothing about players) |
| Images of agents, ranks, maps, weapons and roles | media.valorant-api.com (once, can be turned off) |
| New version | api.github.com (at startup then every 6 hours, can be turned off) |

Match details are kept in memory during the session: teammates from the same party only download
them once. When rate-limited (HTTP 429), the app waits then retries. Your personal history
refreshes outside of matches, so it doesn't slow the table down.

## Limits

- **Unofficial API.** These endpoints are not documented by Riot and can change with every
  patch. Their use by a third-party app is not approved by Riot: it is a gray area of their
  terms of service, and your account carries the risk.
- **Windows only**, like VALORANT.
- **History limited by Riot**: the server only returns your recent matches. The local cache keeps
  the older ones over time.

## Structure

Each module keeps its tests in a separate file (`src/history/tests.rs`...).

```
src/
  main.rs          startup: window, single instance, --watch mode
  tracker/         background loop
    mod.rs           the cycle: what to load, when
    snapshot.rs      the state shared with the window
    live.rs          agent select and live match
    own.rs           your history, the recap, match details
    accounts.rs      refreshing your accounts list
    update.rs        new version on GitHub
    assets.rs        download of the game images
    demo.rs          fake data (screenshots)
  ui/              egui window
    mod.rs           tabs, banners, shortcut
    live.rs          player table, agent select card
    my_matches.rs    My matches
    detail.rs        one match round by round
    progress.rs      Progress
    accounts_tab.rs  My accounts
    login_lines.rs   login and note of each account
    insights.rs      rank goal, trends, weapons, economy, time of day
    chart.rs         RR curve, small curves, gauges and bars
    pictures.rs      game images (agents, ranks, maps, weapons, roles)
    settings_tab.rs  Settings
    badges.rs, recap.rs, widgets.rs
  i18n.rs          French or English (t!, tf!)
  images.rs        game images: file names, download
  journal.rs       local error log
  encounters.rs    players you've met before
  accounts.rs      your accounts: game folders, penalties, comptes.json file
  logins.rs        logins and notes, encrypted logins.dat file
  advanced.rs      round by round: first kills, KAST, clutches, weapons, economy
  stats.rs         KDA, HS%, ACS, wins, streaks, likely parties, ranks
  history.rs       your matches, RR curve, session, disk cache
  smurf.rs         "smurf?" indicator
  settings.rs      saved settings
  content.rs       names of agents, maps, ranks and modes
  platform.rs      Windows: single instance, processes, auto-start, shortcut, sound,
                   encryption, copying a login
  watcher.rs       --watch mode (open with VALORANT)
  tray.rs          notification area icon
  icon.rs          icon drawn by code
  riot/local.rs    lockfile, local API, game log
  riot/remote.rs   VALORANT servers (GLZ, PD, shared)
  riot/models.rs   response formats
```

## License

[MIT](LICENSE) for the code. Valo Tracker is not endorsed or supported by Riot Games. VALORANT
is a trademark of Riot Games, Inc. The game images (agents, ranks, maps, weapons) belong to Riot
Games: they are not in this repository, the app downloads them from valorant-api.com.
