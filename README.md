# clippy

Application de bureau pour macOS (Apple Silicon) qui produit des clips verticaux sous-titrés à partir d'une vidéo longue. Elle est construite avec Tauri 2, Rust, React et TypeScript.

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
- **Mise à jour** : voir [Mettre à jour l'application](#mettre-à-jour-lapplication), ou construisez un nouveau DMG et remplacez l'application dans Applications. Les projets sont conservés : ils sont enregistrés dans `~/Library/Application Support/fr.zukabriek.clippy`, en dehors de l'application. Ce dossier porte l'identifiant de l'application, qui ne doit donc pas changer d'une version à l'autre.
- **Signature** : l'application est signée localement (ad hoc), sans compte développeur Apple. Elle s'ouvre sur le Mac où elle a été construite ; un DMG téléchargé serait bloqué par macOS.

## Mettre à jour l'application

À son ouverture, clippy regarde si une [release](https://github.com/ZukaBri3k/clippy/releases) plus récente existe. Si oui, « Mettre à jour » apparaît en haut à droite : l'application télécharge la nouvelle version, l'installe et redémarre. Les réglages indiquent la version installée et permettent de relancer la recherche.

- La mise à jour attend la fin d'une génération, d'un import ou du téléchargement du modèle. Si vous en lancez un pendant le téléchargement, redémarrez vous-même clippy ensuite.
- Un fichier dont la signature ne correspond pas à la clé publique de `src-tauri/tauri.conf.json` est refusé, et la version en place est conservée.
- Les versions sans ce bouton, jusqu'à la 0.2.0, se remplacent une dernière fois à la main.
- Sous Linux, l'AppImage est remplacée sur place ; le paquet `.deb` demande le mot de passe administrateur.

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

## Gérer les projets

L'application s'ouvre sur « Mes projets », du dernier modifié au plus ancien. « Nouveau projet » en crée un à partir d'un fichier ou d'une adresse ; une vidéo déposée n'importe où dans la fenêtre fait de même. Un seul projet est ouvert à la fois.

Un projet porte le nom de sa vidéo jusqu'à ce que vous le renommiez. Le supprimer est définitif et arrête ce qu'il est en train de générer. Les clips déjà générés et votre vidéo restent en place. Seule une vidéo téléchargée par l'application est supprimée avec le projet, sauf si un autre l'utilise.

Si la vidéo d'un projet a été déplacée, le projet s'ouvre quand même et l'application le signale. « Retrouver la vidéo… » permet d'indiquer son nouvel emplacement, ou un autre fichier, qui est analysé avant d'être associé. Les clips sont conservés : ceux qui dépassent la durée du nouveau fichier sont signalés et doivent être modifiés avant d'être générés.

## Importer une vidéo depuis une adresse

Dans « Nouveau projet », collez l'adresse directe d'un fichier vidéo, en `https://`. Le fichier est téléchargé dans `~/Library/Application Support/fr.zukabriek.clippy/sources`, puis contrôlé comme une vidéo locale. L'import peut être annulé à tout moment ; annulé ou échoué, il ne laisse aucun fichier.

Un lien YouTube fonctionne aussi, si [yt-dlp](https://github.com/yt-dlp/yt-dlp) est installé (voir [Prérequis](#prérequis)). La vidéo est prise en H.264, donc en 1080p au maximum, et son lien est gardé comme référence du projet. Si les téléchargements se mettent à échouer, mettez yt-dlp à jour avec `brew upgrade yt-dlp` : il suit les changements de YouTube. N'importez que des vidéos que vous avez le droit d'utiliser.

## Importer et exporter des clips en JSON

Une liste de clips préparée ailleurs, par exemple avec un LLM, s'importe depuis un fichier ou en collant le texte. L'export utilise le même format :

```json
{
  "version": 1,
  "clips": [
    { "title": "L'accroche", "start": 12.5, "end": 48 }
  ]
}
```

`start` et `end` sont en secondes. `version` et `title` sont facultatifs, de même que `source`, un texte purement informatif. Les autres champs sont ignorés. À la moindre erreur, rien n'est importé et toutes les erreurs sont affichées.

## Générer les clips

Choisissez le dossier de destination du projet, cochez les clips voulus, puis cliquez sur « Générer ». Le bouton de chaque ligne ne lance que ce clip. Par défaut, tous les clips sont cochés, sauf ceux dont l'export correspond encore au clip et aux réglages. Tout est contrôlé avant le départ : si une définition, la destination ou FFmpeg pose problème, aucun clip n'est lancé et l'application explique pourquoi.

Les clips sont traités un par un, et vous pouvez continuer à les modifier : chacun est généré tel qu'il était au lancement. Si l'un échoue, les autres se terminent, et son journal technique est affiché sur sa ligne.

Chaque résultat est un MP4 vertical de 1080 × 1920 à 30 images/s, nommé d'après la position et le titre du clip : `001_l-accroche.mp4`. Un fichier existant n'est jamais remplacé : le nouveau reçoit un numéro (`001_l-accroche-2.mp4`), et l'application l'indique.

« Annuler » arrête un clip en attente ou en cours, et « Tout annuler » arrête tout ce qui n'est pas terminé. Les exports déjà terminés restent. « Relancer » génère de nouveau un clip avec les réglages actuels, dans un nouveau fichier.

Fermer l'application arrête FFmpeg. À la réouverture du projet, l'état de chaque clip est retrouvé, et ceux qui n'étaient pas terminés sont signalés comme interrompus : il suffit de les relancer.

Pendant le rendu, le fichier est écrit dans un dossier caché `.clippy-…` de la destination, supprimé à la fin. Si l'application s'arrête brutalement, il l'est à la prochaine ouverture du projet. Les dossiers laissés par une version plus ancienne peuvent être supprimés à la main.

En cadrage manuel, le lecteur montre la zone 9:16 conservée. Faites-la glisser sur l'image, ou utilisez le curseur « Position », pour recentrer le sujet. Chaque clip a son propre cadrage : cliquez sur le titre d'un clip dans la liste pour voir et régler le sien. Le réglage s'applique aux générations lancées ensuite, et un export qui n'y correspond plus est signalé. Il est désactivé quand l'image n'est pas plus large que le format 9:16.

Deux modes sont proposés pour chaque clip, et la liste indique lequel est choisi :

- **Manuel** : la zone reste à la position choisie, au centre au départ. « Cette position pour tous » passe tous les clips en manuel, à cette position.
- **Automatique**, par défaut pour un nouveau clip : à la génération, l'application cherche les visages avec Vision, le composant de macOS, sans rien installer ni envoyer sur Internet. La zone montre la personne qui parle, la suit en douceur et passe à une autre en coupe nette. Elle change aussi exactement sur les coupes de la vidéo. La personne qui parle est celle dont les lèvres bougent, surtout quand il y a du son ; entre deux cas proches, le plus grand visage l'emporte. Un cadrage dure au moins une seconde, sauf si le plan d'origine est plus court. Deux personnes assez proches pour tenir dans la zone sont montrées ensemble. La zone garde sa place quand le visage disparaît un instant. Les visages de moins de 9 % de la hauteur de l'image sont ignorés, et un plan sans visage utilise la position manuelle du clip. Un visage de profil ou flou, une bouche cachée ou un rire peuvent tromper ce choix.

En automatique, l'option **« Écran partagé quand deux personnes sont à l'image »** coupe l'image en deux moitiés superposées, avec une personne dans chacune, celle de gauche en haut. Chacune garde sa moitié pendant tout le plan, et personne n'apparaît dans les deux à la fois. S'il y a plus de deux personnes, les deux plus actives sont retenues. Le plan reste en plein écran quand une seule personne est visible, ou quand deux personnes sont trop proches pour être séparées. Un écran partagé demande au moins une seconde et demie à deux, sauf si le plan est plus court. Pendant l'écran partagé, les sous-titres sont centrés sur la séparation ; un groupe de mots garde la place de son début. Quand quelqu'un sort de l'image, sa moitié peut rester vide un instant, moins d'une seconde.

En automatique, le **« Mode gaming »** montre le joueur en haut (40 % de la hauteur) et le jeu en bas (60 %). Il s'active tout seul quand l'analyse repère une webcam incrustée pendant au moins la moitié du clip : un cadre immobile, avec un petit visage dedans. La case permet de le refuser, ou de l'imposer quand la webcam n'est pas repérée, par exemple si elle est ronde ou détourée ; il faut alors souvent régler les zones. La webcam est suivie quand le montage zoome sur toute l'image. Un passage sans webcam, comme une cinématique ou le joueur en plein écran, garde le cadrage habituel. La zone du jeu est au milieu de l'image, décalée si besoin pour ne pas montrer la webcam deux fois.

Une fois le clip analysé, faites glisser les cadres « Cam » et « Jeu » dans le lecteur, ou leur coin pour les agrandir ; au clavier, les flèches les déplacent, et Maj avec les flèches les agrandit. « Zones automatiques » revient au choix de l'application, et « Appliquer à tous » donne ces réglages à tous les clips du projet. Les sous-titres sont centrés sur la séparation.

Pour voir le cadrage automatique avant de générer, cliquez sur « Analyser ce clip » sous le lecteur ; l'analyse peut être annulée. Le lecteur montre ensuite, à l'arrêt comme en lecture, la zone que gardera l'export, ou les deux moitiés d'un écran partagé, repérées « Haut » et « Bas ». L'aperçu disparaît si la vidéo, le début ou la fin du clip changent : il suffit de relancer l'analyse.

Si l'automatique se trompe, corrigez seulement le plan concerné. « Éditer les plans » (les ciseaux), sur le clip ou sous le lecteur, agrandit le lecteur à la place de la liste des clips. La barre de lecture ne montre plus que le clip, avec un repère numéroté au début de chaque plan :

- **Cliquez sur un repère** pour ouvrir les réglages du plan à droite, et choisir ce qu'il doit montrer. La croix les ferme et rend sa largeur au lecteur.
- **Faites glisser un repère** pour que le plan commence plus tôt ou plus tard : l'un des deux plans voisins s'allonge, l'autre raccourcit, et chacun garde ce qu'il montre. Au clavier, les flèches le déplacent d'une image, et Maj avec les flèches de dix. Un plan garde au moins 0,2 seconde, et le premier repère ne bouge pas.

Un repère peut dépasser une coupe de la vidéo d'origine, qui reste visible à sa place. Le plan allongé montre alors, de l'autre côté de la coupe, la personne la plus proche de l'endroit cadré ; s'il n'y a personne, la zone ne bouge pas. Chaque changement est enregistré aussitôt, et « Terminer » ramène la liste des clips.

Chaque plan montre une seule chose, à choisir dans le panneau. Les réglages du choix s'ouvrent juste en dessous :

- **Automatique** : l'application choisit, selon les options du clip.
- **Cam et jeu** : le joueur au-dessus du jeu, même si le mode gaming du clip est désactivé. Faites glisser les deux zones dans le lecteur ; elles servent à tous les plans de ce type du clip.
- **Une personne** : les visages repérés sont encadrés dans le lecteur, qui va à l'image du plan où il y en a le plus. Cliquez sur la personne à montrer.
- **Deux personnes** : l'écran partagé, possible quand deux personnes assez éloignées l'une de l'autre sont visibles ensemble dans le plan, même un instant.
- **Cadre fixe** : faites glisser la zone dans le lecteur, ou utilisez le curseur.

Le lecteur montre aussitôt le résultat, le reste du clip ne change pas, et un export plus ancien est signalé. « Automatique » annule le choix fait pour un plan sans changer sa durée ; « Rétablir la durée d'origine » lui rend ensuite celle de l'analyse. Les corrections sont enregistrées avec le projet, dans le temps de la vidéo : elles restent après une nouvelle analyse, et la partie qui sort des limites du clip est gardée sans effet. Si, après un tel changement, il ne reste à côté d'une correction qu'un morceau de passage de moins d'une seconde, elle le recouvre, pour éviter un cadrage trop bref. En manuel, les corrections sont gardées sans effet.

« Appliquer à tous » donne à tous les clips le mode du clip sélectionné, avec son option, et chacun garde sa position manuelle et ses corrections. L'analyse est conservée avec les données de l'application : la génération réutilise celle de l'aperçu, et inversement, tant que la vidéo, le début et la fin n'ont pas changé.

L'application affiche le temps de la dernière génération de chaque clip, étape par étape, et le temps total du dernier lot, pour les comparer avec un montage manuel. Un clip lancé seul n'est pas un lot : il ne remplace pas ce total. Le temps passé dans la file d'attente n'est pas compté, et un clip en erreur est mesuré jusqu'à l'étape qui a échoué. Un clip annulé ou interrompu n'est pas mesuré. Ces temps sont conservés avec le projet. D'autres programmes actifs sur le Mac les allongent.

## Commencer par le titre

Sur la ligne « Intro » du projet, cochez la case pour que chaque clip commence par son titre. Pendant deux à cinq secondes, trois par défaut, l'image entière est affichée au centre, sur un fond flou, avec le titre du clip au-dessus dans une étiquette inclinée. Le clip passe ensuite à son cadrage. La police et la couleur de l'étiquette se choisissent sur la même ligne.

- Le titre passe à la ligne et rétrécit s'il est long. Au-delà de quatre lignes, la fin est remplacée par « … ».
- Pendant l'intro, les sous-titres sont en bas de l'image centrale. L'aperçu du cadrage ne montre pas l'intro.
- Un clip plus court que l'intro est affiché entièrement ainsi. Une vidéo déjà verticale remplit l'écran, sans fond flou.

## Sous-titrer les clips

Activez les sous-titres du projet et choisissez la langue parlée, français ou anglais. À la génération, le son du clip est transcrit sur le Mac par Whisper, puis le texte est incrusté par groupes de quatre mots au plus, sur deux lignes au maximum. Rien n'est envoyé sur Internet et rien n'est traduit.

- Deux styles sont proposés. « Groupes de mots », par défaut, fait apparaître les mots ensemble. « Mot surligné » affiche les mêmes groupes et change la couleur du mot prononcé, jaune par défaut : cliquez sur la pastille pour en choisir une autre.
- La police se choisit dans un menu. « Importer une police… » y ajoute un fichier TTF ou OTF, qui reste ensuite disponible dans tous les projets, même si le fichier d'origine est supprimé. Une police variable est refusée : importez le fichier d'une seule graisse.
- La voix est transcrite par [whisper.cpp](https://github.com/ggml-org/whisper.cpp), qui aligne chaque mot sur le son (option `--dtw`). Le surlignage demande un modèle qu'il sait aligner : `tiny`, `base`, `small`, `medium`, `large-v2`, `large-v3` ou `large-v3-turbo`, compressé ou non. Avec un autre modèle, l'application le signale et les groupes de mots restent possibles.
- Le texte est écrit en Montserrat ExtraBold, fournie avec l'application sous [licence OFL](src-tauri/fonts/OFL.txt).
- Un clip où personne ne parle est exporté sans texte, avec un avertissement.
- Si le filtre `ass` est indisponible, la génération est refusée tant que les sous-titres sont actifs. C'est aussi le cas si Whisper est indisponible ou si la vidéo n'a pas de son, sauf si un transcript couvre tous les clips lancés et que le style est « Groupes de mots ». Sans sous-titres, elle reste possible.

## Utiliser un transcript existant

Sur la ligne « Sous-titres » du projet, importez un fichier SRT ou collez un texte avec ses repères temporels, comme celui qu'affiche YouTube. Les repères s'écrivent `m:ss` ou `h:mm:ss`, sur la même ligne que le texte ou sur la ligne précédente :

```text
0:00 Bonjour à tous
0:04
Aujourd'hui, on parle des baleines
```

- Les lignes non comprises sont listées avec leur position ; le reste est importé. Le transcript est enregistré avec le projet et peut être remplacé ou retiré.
- Un **SRT** remplace la transcription dans tous les clips dont il couvre au moins une partie. Les autres clips sont transcrits par Whisper.
- Un **texte collé** n'est précis qu'à la seconde. Il ne sert que si la transcription est indisponible, et l'application prévient alors que les sous-titres peuvent être décalés.
- Le style « Mot surligné » n'utilise jamais le transcript, qui ne donne pas le temps de chaque mot : la voix est toujours transcrite.
- Un SRT ne donne pas le temps de chaque mot : à l'intérieur d'un passage, les mots sont répartis selon leur longueur.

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
