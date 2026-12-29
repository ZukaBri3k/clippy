# Développement

Construire clippy depuis le code, le tester et publier une version. Pour l'utiliser, voir le [guide](guide.md).

- [Prérequis](#prérequis)
- [Installer les dépendances](#installer-les-dépendances)
- [Lancer l'application](#lancer-lapplication)
- [Installer l'application sur le Mac](#installer-lapplication-sur-le-mac)
- [Lancer les tests](#lancer-les-tests)
- [Organisation du code](#organisation-du-code)
- [Publier une version](#publier-une-version)

## Prérequis

- [Rust](https://rustup.rs) et les outils en ligne de commande Xcode (`xcode-select --install`)
- [Node.js](https://nodejs.org) et [pnpm](https://pnpm.io/installation)
- FFmpeg 8 ou plus, avec libass, et whisper.cpp. La formule Homebrew `ffmpeg-full` installe les deux :

  ```bash
  brew install ffmpeg-full
  ```

- Pour transcrire la voix, un modèle Whisper multilingue. S'il manque, le bouton « Télécharger le modèle » des réglages installe `ggml-large-v3-turbo-q5_0.bin` (574 Mo), pris sur [Hugging Face](https://huggingface.co/ggerganov/whisper.cpp/tree/main), dans les données de l'application. Placé dans le dossier `models/` du projet, le même fichier est utilisé par défaut, sans téléchargement ; un autre modèle se choisit dans l'application. Ce dossier n'est pas versionné, car GitHub refuse les fichiers de plus de 100 Mo.

- Pour télécharger des vidéos YouTube, yt-dlp :

  ```bash
  brew install yt-dlp
  ```

Au démarrage, l'application vérifie ces éléments. S'il en manque un, elle s'ouvre sur les réglages, qui expliquent comment l'installer. Les réglages s'ouvrent aussi avec la roue crantée, en haut à droite ; on y choisit l'apparence claire, sombre ou celle de macOS.

## Installer les dépendances

```bash
pnpm install
```

Les dépendances Rust sont téléchargées à la première compilation.

## Lancer l'application

```bash
pnpm tauri dev
```

## Installer l'application sur le Mac

```bash
pnpm tauri build
```

Cette commande construit l'application et un DMG pour Apple Silicon, dans `src-tauri/target/release/bundle/dmg/`. Ouvrez le DMG, glissez clippy dans le dossier Applications, puis lancez-la depuis le Finder.

- **FFmpeg, whisper.cpp et le modèle Whisper s'installent à part** (voir [Prérequis](#prérequis)) : le DMG ne les contient pas. L'application trouve elle-même les programmes installés par Homebrew. Elle utilise par défaut le modèle du dossier `models/` du projet, à l'emplacement que celui-ci avait lors de la construction ; si vous déplacez le projet, choisissez le modèle dans l'application.
- **Mise à jour** : voir [Mettre à jour l'application](guide.md#mettre-à-jour-lapplication), ou construisez un nouveau DMG et remplacez l'application dans Applications. Les projets sont conservés : ils sont enregistrés dans `~/Library/Application Support/fr.zukabriek.clippy`, en dehors de l'application. Ce dossier porte l'identifiant de l'application, qui ne doit donc pas changer d'une version à l'autre.
- **Signature** : l'application est signée localement (ad hoc), sans compte développeur Apple. Elle s'ouvre sur le Mac où elle a été construite ; un DMG téléchargé serait bloqué par macOS.

## Lancer les tests

Les tests passent par le moteur Rust, sans accès à Internet, et utilisent le vrai FFmpeg : sans `ffmpeg-full`, ceux qui en dépendent échouent avec un message explicite. Aucun modèle Whisper n'est nécessaire.

```bash
pnpm test
```

Un test du vrai yt-dlp se lance à la demande, avec un accès à Internet :

```bash
pnpm test --test url_import -- --ignored
```

Un test du vrai modèle Whisper se lance aussi à la demande. Il utilise la voix française de macOS et le modèle du dossier `models/`, ou celui qu'indique `CLIPPY_WHISPER_MODEL` :

```bash
pnpm test --test subtitles -- --ignored
```

Le vrai téléchargement du modèle, de 574 Mo, se lance de même :

```bash
pnpm test --test model_download -- --ignored
```

Un test du vrai Vision se lance aussi à la demande, sur une vidéo locale et un extrait en secondes. Il affiche l'emplacement du clip produit, pour le regarder :

```bash
CLIPPY_FACES_VIDEO=video.mp4 CLIPPY_FACES_CLIP=12-20 pnpm test --test automatic_framing -- --ignored --nocapture
```

Vérification des types et construction de l'interface :

```bash
pnpm build
```

## Organisation du code

- `src-tauri/src/engine` : le moteur, qui contient toutes les règles et ne dépend pas de Tauri
- `src-tauri/src/commands.rs` : les commandes Tauri, qui relient l'interface au moteur
- `src-tauri/tests` : les tests automatisés, écrits à travers le moteur
- `src` : l'interface React

## Publier une version

Fusionnez `dev` dans `main`. GitHub lance les tests puis, s'ils passent :

1. [release-please](https://github.com/googleapis/release-please) choisit le numéro de version et complète `CHANGELOG.md`, dans une PR fusionnée aussitôt dans `main` ;
2. l'application est construite pour macOS (DMG, Apple Silicon) et Linux (`.deb` et AppImage, x86-64) ;
3. la [release](https://github.com/ZukaBri3k/clippy/releases) est publiée avec ces fichiers, leurs signatures et `latest.json`, que lisent les applications installées. Elle reste un brouillon si une construction échoue : relancez alors les tâches en échec dans l'onglet Actions.

Le numéro et le changelog viennent des messages de commit, qui doivent suivre la convention [Conventional Commits](https://www.conventionalcommits.org/fr/) :

| Message | Version |
| --- | --- |
| `feat: ajouter…` | 0.1.0 → 0.2.0 |
| `fix: corriger…`, et les autres types : `perf`, `refactor`, `docs`, `test`, `ci`, `chore`… | 0.1.0 → 0.1.1 |
| `feat!: …`, un changement incompatible | 0.1.0 → 0.2.0 avant la version 1, puis 1.0.0 → 2.0.0 |

Sans aucun message de ce type, il n'y a pas de release, et les fichiers se téléchargent pendant 30 jours sur la page de l'exécution. Pour imposer un numéro, par exemple la version 1, ajoutez `Release-As: 1.0.0` à la fin d'un message de commit.

Dans l'onglet Actions, « Run workflow » construit aussi l'application depuis une autre branche, sans créer de release.

La signature utilise deux secrets GitHub, `TAURI_SIGNING_PRIVATE_KEY` et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Gardez une copie de la clé privée hors du dépôt : sans elle, les applications déjà installées refuseraient toute nouvelle version.

À propos de ces versions :

- **Modèle Whisper** : ces versions n'en ont pas par défaut. Choisissez le fichier dans les réglages.
- **macOS** bloque le DMG téléchargé, qui n'est pas signé par un compte développeur Apple. Après un premier essai d'ouverture, autorisez clippy dans Réglages Système > Confidentialité et sécurité.
- **Linux** : le cadrage automatique et le mode gaming sont indisponibles, car ils utilisent Vision, le composant de macOS. Passez les clips en cadrage manuel. Seule la police Montserrat est proposée, avec celles que vous importez. FFmpeg 8, whisper.cpp et yt-dlp sont cherchés dans le `PATH`. Les tests ne tournent que sur macOS.
