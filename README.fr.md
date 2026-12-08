<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="Logo de HOLO Archiver" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**Un archiveur libre qui compresse, s'ouvre comme un dossier et se répare après un dommage. 100 % hors ligne.**

[![Version](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?label=version&color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![Licence AGPL-3.0](https://img.shields.io/badge/licence-AGPL--3.0-blue)](LICENSE)
![Plateformes](https://img.shields.io/badge/plateformes-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · [Español](README.es.md) · [العربية](README.ar.md) · **Français** · [বাংলা](README.bn.md) · [Português](README.md)

[Site web](https://pedrovitor-dev.github.io/HOLO-Archiver/fr/) · [Télécharger](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [Documentation](docs/README.md#français) · [Contribuer](CONTRIBUTING.md)

</div>

> Traduction automatique en attente de relecture par un locuteur natif. Le site web, la ligne de commande, HOLO Studio, le menu de l’Explorateur et les menus des jeux recompilés parlent français ; la documentation technique est en portugais. [Langues](docs/i18n.md)

## Ce qu'il fait

- **Réparation des dommages.** Chaque groupe de 2 Mio au plus porte des symboles de réparation RaptorQ. La protection *normale* reconstruit environ 10 % de chaque groupe, la *haute* environ 33 %. L'index est enregistré deux fois. `heal` écrit une copie réparée et `salvage` exporte tout ce qui est encore intact.
- **Intégrité vérifiée.** Chaque bloc d'un `.holo` est contrôlé par BLAKE3. HOLO rend les octets exacts de l'original ou signale un problème. Il ne livre jamais un fichier abîmé comme s'il était correct.
- **S'ouvre comme un dossier.** HOLO Studio pour Windows affiche l'archive avec une arborescence, des colonnes et un aperçu du texte, des photos, de la vidéo et de l'audio. Il ne lit que les blocs nécessaires, sans tout extraire.
- **Se monte comme un lecteur.** Ouvrez vidéos, documents et bases SQLite directement depuis un lecteur virtuel. Sous Windows, le Studio utilise WinFsp. La CLI permet des [montages modifiables](docs/cli.md#editar-pela-unidade) avec WinFsp ou FUSE.
- **Recherche dans l'archive.** Recherche de texte exact et recherche sémantique hors ligne, par concepts, avec un index facultatif enregistré dans le `.holo`.
- **Compression adaptative.** FastCDC et déduplication, deltas entre blocs proches, Zstd avec dictionnaires et un codeur arithmétique à prédicteur statistique. Le moteur choisit la meilleure voie pour chaque bloc.
- **Archives d'autres outils.** Ouvrez, parcourez, testez et extrayez ZIP, 7z, RAR et TAR.GZ dans le Studio. La CLI exporte aussi en ZIP et 7z, y compris en volumes. [Formats](docs/compatibilidade.md)
- **Historique dans la même archive.** Ajoutez des instantanés incrémentaux et restaurez d'anciennes versions sans garder une copie complète de chaque dossier. [Instantanés](docs/snapshots.md)
- **Intégré à Windows.** Le sous-menu **HOLO** de l'Explorateur propose une fenêtre de compression et une action rapide pour toute la sélection. Sous Windows 11, il se trouve dans **Afficher d'autres options**.

**À propos de la taille :** aujourd'hui, RAR produit encore des archives plus petites dans la plupart des familles mesurées. L'objectif est d'être au moins 25 % plus petit sur le texte, le code et les journaux, protection comprise. Toutes les mesures, défaites comprises, sont publiques dans [Desempenho contra o RAR](docs/desempenho-contra-rar.md).

## Démarrage rapide

Téléchargez `HOLO-Studio-Setup.exe` pour Windows, ou le paquet en ligne de commande `holo` pour Windows x64, Linux x64 ou macOS Apple Silicon. Chaque fichier publié a un `.sha256` pour vérifier le téléchargement. [Site web](https://pedrovitor-dev.github.io/HOLO-Archiver/fr/#download) · [Dernière version](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documents documents.holo        # compresse avec la protection normale
holo list documents.holo --long           # liste sans extraire
holo search documents.holo "facture"      # cherche dans l'archive
holo verify documents.holo                # vérifie l'intégrité
holo heal documents.holo repare.holo      # écrit une copie réparée
holo language set fr                      # messages de la CLI en français
```

Pour compiler depuis les sources, installez [Rust](https://rustup.rs) et lancez `cargo build --locked --release`.

## Analyse de binaires et portages de jeux

Le Reverse Engine inspecte binaires et conteneurs de jeux depuis la CLI ou le Studio, y compris des entrées d'un `.holo`. Sous Windows x64, l'assistant **Recompiler** crée des exécutables hors ligne pour **Game Boy Advance** et **Nintendo 64** avec votre ROM d'origine, avec menu personnalisable, commandes réassignables, avance rapide 4× avec le son et 12 emplacements de sauvegarde. [Reverse Engine](docs/REVERSE_ENGINE.md)

## Contribuer

Tester avec vos propres dossiers et rapporter la taille et la vitesse vaut autant que du code. Rust (moteur), C#/WPF (Studio), documentation, traduction et design sont les bienvenus. Si le français est votre langue maternelle, relire cette traduction et celle du site aide beaucoup. Commencez par le [guide de contribution](CONTRIBUTING.md) et l'étiquette [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue), et suivez le [code de conduite](CODE_OF_CONDUCT.md). Signalez les vulnérabilités en privé, comme l'indique la [politique de sécurité](SECURITY.md).

## Licence

[GNU Affero General Public License v3.0 only](LICENSE). Les versions modifiées distribuées ou proposées à d'autres personnes via un réseau doivent garder la même licence et publier leur code. Les versions jusqu'à la 1.1.2 ont été publiées sous GPL-3.0-only.
