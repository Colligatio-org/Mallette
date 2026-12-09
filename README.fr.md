# Mallette

[English](README.md) · [简体中文](README.zh-CN.md) · **Français** · [Deutsch](README.de.md) · [日本語](README.ja.md)

Boîte à outils hors ligne pour Windows : JSON, regex, encodage/hachage et horodatages dans un seul exécutable natif d'environ 1,3 Mo. Version 1.0.0-rc2, licence GPL-3.0-or-later.


## Captures d'écran

Prises sous Windows 7 (build 7600), lors du test d'un document de 20 Mo :

| | |
| --- | --- |
| ![Import et formatage d'un JSON de 20 Mo](docs/win7-json.jpg) | ![À propos](docs/win7-about.jpg) |
| Import et formatage d'un JSON de 20 Mo | À propos : version et licence |
| ![SHA-256 du fichier de test](docs/win7-hash.jpg) | ![Conversion d'horodatage](docs/win7-timestamp.jpg) |
| Hachage : SHA-256 | Horodatage : local et UTC |
| ![Correspondance regex en direct](docs/win7-regex.jpg) | |
| Regex : correspondance en direct, 98 résultats visibles | |

## Contenu de l'archive

| Chemin | Description |
| --- | --- |
| `Mallette.exe` | L'application. Fichier unique, sans installateur ni runtime. |
| `README.md` | Ce document. |
| `README.zh-CN.md` | 简体中文 |
| `README.fr.md` | Français |
| `README.de.md` | Deutsch |
| `README.ja.md` | 日本語 |
| `LICENSE` | GNU General Public License v3, texte intégral. |
| `CHANGELOG.md` | Historique des versions. |
| `source/src/main.rs` | Tout le code de l'application (un seul fichier, aucun module). |
| `source/Cargo.toml` | Dépendances : `winapi` 0.3 (par features) et `regex` 1. |
| `source/Cargo.lock` | Versions verrouillées des dépendances. |
| `source/.cargo/config.toml` | Options de liaison CRT statique (`+crt-static`). |
| `source/build.ps1` | Empaquetage : compilation, remap de chemins, zip, SHA-256. |
| `source/build.rs` | Compile l'icône et la ressource de version avec windres. |
| `source/src/mallette.rc` | Définitions de l'icône et de VERSIONINFO. |
| `source/src/mallette.ico` | Icône de l'application, plusieurs résolutions. |

Le répertoire `source/` est inclus parce que la GPL exige que les destinataires du binaire puissent aussi obtenir les sources.

## Compiler depuis les sources

Prérequis : Rust stable et la chaîne GNU pour Windows.

```powershell
rustup target add x86_64-pc-windows-gnu
cd <dossier décompressé>\Mallette-1.0.0-rc2-win64\source
cargo build --release
```

Le dépôt fixe Rust 1.77.0 dans `rust-toolchain.toml`. Les versions plus récentes se lient aux API de Windows 10 et le binaire ne démarre plus sous Windows 7 ; ne changez pas cette version sans tester sur une machine Windows 7 réelle.

L'icône et le bloc VERSIONINFO sont compilés par `windres`, fourni avec GNU binutils. S'il n'est pas dans votre `PATH`, indiquez-le via `WINDRES` ou ajoutez le répertoire `bin` de MinGW ; sans lui, la compilation réussit quand même, mais l'exécutable n'a ni icône ni champs de version.

Résultat : `target\release\mallette.exe`. Passez par Cargo plutôt que par `rustc`, sinon les options de `.cargo/config.toml` sont ignorées.

Pour régénérer une archive distribuable :

```powershell
.\build.ps1
```

`build.ps1` ajoute `--remap-path-prefix=<votre profil>=/build` au moment de la compilation, afin que les chemins de dépendances intégrés au binaire ne contiennent aucun nom d'utilisateur, et refuse d'empaqueter si ce nom subsiste. Ne déplacez pas cette option dans `.cargo/config.toml` : ce fichier est livré avec les sources.

Profil release : `opt-level = "z"`, `lto = true`, `strip = true`, `panic = "abort"`, `codegen-units = 1`.

## Utilisation

Windows 7 x64 et versions ultérieures. Double-clic, rien à installer. Ni .NET, ni redistribuable VC++, ni WebView2. Le binaire ne lie que des DLL système et n'ouvre aucune connexion réseau.

Quatre espaces de travail se partagent une barre d'onglets ; chacun conserve son entrée, sa sortie et ses paramètres supplémentaires.

| Espace | Rôle |
| --- | --- |
| **JSON** | Formater (2 espaces) ou minifier, avec vue code colorée et vue **arborescente** repliable. |
| **Regex** | Correspondance en direct, surlignage rouge et compteur, anti-rebond de 150 ms. |
| **Encodage / Hachage** | Base64, URL, MD5 et SHA-256 — écrits à la main, sans bibliothèque cryptographique. |
| **Horodatage** | Secondes Unix ⇄ chaînes UTC / heure locale. |

Deux langues d'interface, chinois et anglais, commutables à chaud via le menu **Language**.

### JSON

Collez ou importez du JSON dans *Input*, puis **Execute**.

- *Extra* vide → formatage avec indentation de 2 espaces.
- `compact` (ou `压缩`) dans *Extra* → minification : tout l'espace blanc hors chaînes est supprimé.
- **Code** → **Tree** pour parcourir le document en arbre, construit jusqu'à 100 Ko d'entrée.

Le formatage réindente, il ne valide pas : une entrée malformée est quand même ré-agencée. La vue arborescente sert à vérifier que la structure s'analyse.

### Regex

Les rôles sont inversés : *Input* contient le motif, *Extra* le texte à tester (ou **Import**).

La correspondance s'exécute pendant la frappe avec un anti-rebond de 150 ms ; les occurrences sont peintes en rouge et comptées dans la barre d'état (`Live matches: N`), plafonnées à 10 000. **Execute** relance à la demande. Les erreurs de compilation s'affichent dans la barre d'état.

Le moteur est la crate Rust [`regex`](https://docs.rs/regex) : temps linéaire, sans retour arrière, donc ni références arrière ni lookaround.

### Encodage / Hachage

*Input* est le texte ; l'opération est choisie par une recherche de sous-chaîne insensible à la casse dans *Extra* :

| Dans *Extra* | Opération |
| --- | --- |
| `md5` | MD5 des octets → 32 hexadécimaux minuscules |
| `sha256` | SHA-256 des octets → 64 hexadécimaux minuscules |
| `b64d` ou `Base64解码` | Décodage Base64 |
| `urld` ou `URL解码` | Décodage URL |
| `url` | Encodage URL |
| *(vide)* | Encodage Base64 (par défaut) |

L'entrée est traitée comme de l'UTF-8 ; le décodage est avec perte (séquences invalides remplacées), donc cet espace vise le texte, pas les charges binaires.

### Horodatage

*Input* est un nombre ou une chaîne de date.

- **Nombre** → secondes Unix. Sortie `Local: …` et `UTC: …` ; `utc` ou `local` dans *Extra* n'en affiche qu'une.
- **Chaîne de date** (`YYYY-MM-DD HH:MM:SS`, `T` accepté) → secondes Unix, lue en UTC si *Extra* contient `utc` ou si la chaîne finit par `Z`, sinon en heure locale.

Les millisecondes ne sont pas détectées. L'heure locale suit le décalage actuel du fuseau Windows.

## Menus et raccourcis

| Emplacement | Commande | Effet |
| --- | --- | --- |
| File | Exit | Ferme la fenêtre |
| View | Always on Top | Bascule `WS_EX_TOPMOST`, mémorisé dans `Mallette.ini` |
| Language | 中文 / English | Change la langue de l'interface |
| Tools | Get Current Timestamp | Remplit *Input* avec les secondes epoch et affiche UTC et local |
| Help | Instructions | Aide-mémoire intégré |
| Help | About | Version, crédits, clause de non-garantie |

| Raccourci | Action |
| --- | --- |
| `Ctrl+Alt+L` | Afficher / masquer la fenêtre, où que vous soyez (global) |
| `Ctrl+Alt+T` | Basculer « toujours au premier plan » (global) |
| `Esc` | Masquer la fenêtre |

`Esc` et `Ctrl+Alt+L` masquent la fenêtre ; seule l'entrée **File → Exit** ou la croix de la barre de titre termine le processus.

## Configuration

`Mallette.ini` à côté de l'exécutable, créé au premier lancement :

```ini
[ui]
topmost=0
```

C'est tout le fichier. Langue, géométrie et état des onglets sont réinitialisés au lancement. Supprimez-le pour revenir aux défauts.

## Limitations connues

- **Le volet de sortie est une vue personnalisée en lecture seule** — ni sélection ni copie. Utilisez **Export**.
- Les lignes de plus de 1 024 octets sont coupées à l'affichage, et l'export suit cette vue : un JSON minifié très long peut gagner des sauts de ligne.
- **Le formatage JSON ne valide pas** ; la vue arborescente sert de contrôle structurel.
- L'analyseur d'arbre est minimal : les échappements `\uXXXX` ne sont pas décodés, et l'arbre est désactivé au-delà de 100 Ko.
- Les surlignages regex sont plafonnés à 10 000 occurrences (le compteur affiche `10000+`).
- Les horodatages sont en secondes uniquement.
- Le décodage Base64/URL est avec perte en UTF-8 ; pas d'aller-retour binaire.
- L'import lit les octets bruts en UTF-8 par blocs de 1 Mio : aucune détection GBK/UTF-16, aucun retrait de BOM. L'export est en UTF-8 sans BOM.
- Pas de glisser-déposer, pas d'icône de notification, pas de verrou mono-instance, pas de fichiers récents.
- Une seule pile de polices (`Microsoft YaHei` + `Consolas`) est supposée.

## Licence

Mallette est un logiciel libre : redistribuez et/ou modifiez-le selon les termes de la **GNU General Public License, version 3 ou toute version ultérieure** — texte intégral dans [LICENSE](LICENSE).

Distribué dans l'espoir qu'il sera utile, mais **SANS AUCUNE GARANTIE** ; sans même la garantie implicite de qualité marchande ou d'adéquation à un usage particulier.

## Crédits

Écrit en Rust avec les bindings [winapi](https://crates.io/crates/winapi) et le moteur [regex](https://crates.io/crates/regex). Aucun autre code tiers n'est lié.

© 2026 Colligatio.
