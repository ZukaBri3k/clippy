<div align="center">

<img src="src-tauri/icons/icon.svg" width="112" alt="">

# clippy

**Transforme une vidéo longue en clips verticaux sous-titrés, prêts pour TikTok, Reels et Shorts.**

[![Dernière version](https://img.shields.io/github/v/release/ZukaBri3k/clippy?label=version)](https://github.com/ZukaBri3k/clippy/releases/latest)
[![Tests](https://github.com/ZukaBri3k/clippy/actions/workflows/main.yml/badge.svg?branch=main)](https://github.com/ZukaBri3k/clippy/actions/workflows/main.yml)
![macOS et Linux](https://img.shields.io/badge/macOS%20%C2%B7%20Linux-333)

[Télécharger](https://github.com/ZukaBri3k/clippy/releases/latest) · [Guide d'utilisation](docs/guide.md) · [Développement](docs/developpement.md)

<img src="docs/images/apercu.webp" alt="Une vidéo de podcast en 16:9, et quatre clips verticaux : titre au début, écran partagé, cadrage sur la personne qui parle, mode gaming.">

</div>

Partez d'un fichier MP4 ou collez un lien YouTube. Vous indiquez les passages à garder, clippy les découpe, les recadre en 9:16, les sous-titre et les exporte en MP4 de 1080 × 1920. Le montage se fait entièrement sur votre ordinateur : aucune vidéo n'est envoyée en ligne.

## Fonctionnalités

- **Import direct** : déposez un MP4 dans la fenêtre, ou collez un lien YouTube et clippy télécharge la vidéo, en 1080p au maximum. Les fichiers MOV, MKV et WebM et l'adresse directe d'une vidéo fonctionnent aussi.
- **Cadrage automatique** : la zone suit la personne qui parle et change sur les coupes de la vidéo.
- **Écran partagé** : deux personnes à l'image, l'une au-dessus de l'autre.
- **Mode gaming** : la webcam est repérée et placée au-dessus du jeu.
- **Sous-titres** en français ou en anglais, transcrits sur place par Whisper, avec le mot prononcé surligné.
- **Titre au début du clip**, avec la police et la couleur de votre choix.
- **Génération par lot** : tous les clips en un clic, pendant que vous continuez à travailler.
- **Liste de clips en JSON**, à importer ou à exporter, par exemple préparée avec un LLM.

## En images

**L'import** : déposez un MP4, ou collez un lien YouTube.

![La fenêtre « Nouveau projet », avec une zone de dépôt et un champ pour un lien YouTube](docs/images/import.webp)

**Le projet** : les réglages en haut, le lecteur et son cadrage à gauche, les clips à droite.

![Un projet de podcast, avec trois clips en cours de génération](docs/images/projet.webp)

**L'édition des plans** : si le cadrage automatique se trompe, corrigez seulement le plan concerné.

![L'éditeur de plans, avec les deux zones d'un écran partagé](docs/images/plans.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/images/gaming.webp" alt="Le mode gaming, avec les cadres Cam et Jeu"></td>
    <td width="50%"><img src="docs/images/projets.webp" alt="La liste des projets"></td>
  </tr>
  <tr>
    <td align="center">Le mode gaming</td>
    <td align="center">Vos projets</td>
  </tr>
</table>

## Installation

### macOS (Apple Silicon)

1. Installez FFmpeg et whisper.cpp avec [Homebrew](https://brew.sh/fr/), et yt-dlp si vous voulez importer des vidéos YouTube :

   ```bash
   brew install ffmpeg-full yt-dlp
   ```

2. Téléchargez le DMG de la [dernière version](https://github.com/ZukaBri3k/clippy/releases/latest), puis glissez clippy dans Applications.
3. Ouvrez clippy. macOS bloque ce premier essai, car l'application n'est pas signée par un compte développeur Apple : autorisez-la dans Réglages Système > Confidentialité et sécurité.
4. Pour les sous-titres, cliquez sur « Télécharger le modèle » dans les réglages (574 Mo).

Les réglages indiquent ce qui manque et comment l'installer. Les versions suivantes s'installent depuis l'application.

### Linux (x86-64)

Un paquet `.deb` et une AppImage accompagnent chaque version. FFmpeg 8 ou plus, whisper.cpp et yt-dlp doivent être dans le `PATH`. Le cadrage automatique et le mode gaming, qui utilisent un composant de macOS, n'y sont pas disponibles. Les tests ne tournent que sur macOS.

## Utilisation

1. Créez un projet : déposez un MP4 dans la fenêtre, ou collez un lien YouTube.
2. Ajoutez vos clips, avec un titre, un début et une fin, ou importez-les en JSON.
3. Vérifiez le cadrage dans le lecteur.
4. Choisissez le dossier de destination, puis cliquez sur « Générer ».

Tout le détail est dans le [guide d'utilisation](docs/guide.md).

## Développement

clippy est construit avec [Tauri 2](https://tauri.app), Rust, React et TypeScript.

```bash
pnpm install
pnpm tauri dev
```

Les prérequis, les tests, l'organisation du code et la publication d'une version sont décrits dans [Développement](docs/developpement.md).

## Licence

Le code de clippy est distribué sous [licence MIT](LICENSE). La police Montserrat, fournie avec l'application, est sous [licence OFL](src-tauri/fonts/OFL.txt).

---

N'importez que des vidéos que vous avez le droit d'utiliser.

Les captures montrent une démonstration : les dialogues du podcast sont fictifs et lus par une voix de synthèse, sans lien avec les personnes filmées. Vidéos du podcast et du joueur : [Mixkit](https://mixkit.co/license/). Partie de SuperTuxKart : extrait recadré de [« SuperTuxKart 2.x GP »](https://www.youtube.com/watch?v=D1infmwrJhc), par kimden STK, sous [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Ces images ne sont pas couvertes par la licence MIT.
