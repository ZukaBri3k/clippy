# clippy

Application de bureau pour macOS (Apple Silicon) qui produit des clips verticaux sous-titrés à partir d'une vidéo longue. Elle est construite avec Tauri 2, Rust, React et TypeScript.

## Prérequis

- [Rust](https://rustup.rs) et les outils en ligne de commande Xcode (`xcode-select --install`)
- [Node.js](https://nodejs.org) et [pnpm](https://pnpm.io/installation)
- FFmpeg 8 ou plus, avec libass et Whisper. La formule Homebrew `ffmpeg-full` contient tout :

  ```bash
  brew install ffmpeg-full
  ```

- Pour transcrire la voix, un [modèle Whisper](https://huggingface.co/ggerganov/whisper.cpp/tree/main) multilingue, par exemple `ggml-large-v3-turbo-q5_0.bin`. Placé dans le dossier `models/` du projet, ce fichier est utilisé par défaut ; un autre modèle se choisit dans l'application. Ce dossier n'est pas versionné, car GitHub refuse les fichiers de plus de 100 Mo.

Au démarrage, l'application vérifie ces éléments et explique comment installer ceux qui manquent.

## Installer les dépendances

```bash
pnpm install
```

Les dépendances Rust sont téléchargées à la première compilation.

## Lancer l'application

```bash
pnpm tauri dev
```

## Lancer les tests

Les tests passent par le moteur Rust et utilisent le vrai FFmpeg : sans `ffmpeg-full`, ceux qui en dépendent échouent avec un message explicite. Aucun modèle Whisper n'est nécessaire.

```bash
pnpm test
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
