# RayEtch

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center"><img src="assets/rayetch-workspace.png" alt="Espace de travail de RayEtch" width="100%"></p>

⬇️ **[Télécharger la dernière version](https://github.com/areax99/RayEtch/releases)** · [Site web](https://areax99.github.io/RayEtch/)

RayEtch est une application de bureau pour la découpe et la gravure laser, avec un flux de travail similaire à celui de LightBurn : dessiner, organiser les calques, définir les paramètres d'usinage, prévisualiser le travail et l'envoyer à un laser compatible.

Développée en **Rust**.

## Fonctionnalités

- **Dessin et édition :** formes vectorielles, texte, redimensionnement, rotation, symétrie, alignement, répartition, groupement et annuler/rétablir.
- **Outils de formes :** combinaison de formes, création de contours décalés et mesure des distances.
- **Traitement par calques :** 30 calques de traitement et deux calques d'outils exclus de la sortie, avec réglage de la vitesse, de la puissance, des passes et de l'intervalle de balayage.
- **Découpe et gravure :** modes Ligne, Remplissage, Remplissage décalé et Image ; traitement des images par seuillage, tramage et niveaux de gris.
- **Importation :** SVG, DXF, formats d'image courants et autres formats vectoriels, de projet, 3D et PCB, avec des niveaux de prise en charge variables.
- **xTool et LightBurn :** importez les formes vectorielles des projets xTool (`.xs`, `.xcs`). Ouvrez les projets LightBurn (`.lbrn`, `.lbrn2`) avec leurs groupes et leurs paramètres de calque.
- **Projets et exportation :** enregistrement et ouverture des projets `.rayetch` ; exportation SVG et G-code.
- **Aperçu du travail :** parcours animés, déplacements sans gravure, visualisation de la puissance et estimation des temps de traitement.
- **Commande du laser :** connexion série aux contrôleurs GRBL, GRBL-M3 et grblHAL ; détection des périphériques, configuration manuelle, déplacements manuels, cadrage, démarrage, pause et arrêt du travail.
- **Outils de calibrage :** grilles de test des matériaux et tests de l'intervalle de balayage.
- **Langues :** anglais, italien, espagnol, français, allemand et chinois simplifié.

## Compiler depuis les sources

Vous souhaitez compiler RayEtch vous-même ? Consultez le [guide de compilation](RELEASE-GUIDE.md) pour installer Rust et suivre les instructions pour macOS, Windows et Linux.

## Avertissement de Windows au téléchargement

RayEtch n'a pas encore de signature numérique : Windows peut donc signaler que le fichier *n'est pas fréquemment téléchargé*. Cela signifie que le fichier est récent et peu diffusé, pas qu'un virus a été trouvé.

1. **Dans Edge :** ouvrez la liste des téléchargements, survolez le fichier et choisissez **… → Conserver**, puis **Afficher plus → Conserver quand même**.
2. **Au lancement,** si *« Windows a protégé votre ordinateur »* apparaît, choisissez **Informations complémentaires → Exécuter quand même**.

Faites-le uniquement pour les fichiers de la [page officielle des versions](https://github.com/areax99/RayEtch/releases). Si Windows indique le nom d'un virus, n'ouvrez pas le fichier et [prévenez-nous](https://github.com/areax99/RayEtch/issues).

## Ouvrir RayEtch sur macOS

L'application macOS n'est pas notariée par Apple : macOS peut donc la bloquer à la première ouverture. Téléchargez-la depuis la [page officielle des versions](https://github.com/areax99/RayEtch/releases) ; la version Universal est compatible avec les Mac Apple Silicon et Intel.

1. Décompressez le fichier ZIP et déplacez **RayEtch.app** dans **Applications**.
2. Double-cliquez sur l'application. Si macOS la bloque, fermez l'alerte.
3. Ouvrez **Réglages Système → Confidentialité et sécurité**, faites défiler jusqu'à **Sécurité**, puis cliquez sur **Ouvrir quand même** à côté du message concernant RayEtch.
4. Authentifiez-vous si nécessaire et confirmez avec **Ouvrir**.

Le bouton reste disponible environ une heure après la tentative bloquée ; s'il a disparu, essayez à nouveau d'ouvrir l'application. Une fois autorisée, elle pourra normalement être ouverte par un double-clic. Si macOS signale un logiciel malveillant ou une application endommagée, ne contournez pas l'alerte : vérifiez le téléchargement et contactez le développeur. Consultez l'[assistance Apple](https://support.apple.com/fr-fr/102445).

## Flux de travail type

1. Créez un dessin avec les outils de dessin ou importez un fichier existant.
2. Organisez les formes en calques et définissez les paramètres de découpe ou de gravure de chaque calque.
3. Vérifiez les parcours et la durée estimée dans l'aperçu, puis connectez un laser compatible pour cadrer ou lancer le travail.

## Version bêta et compatibilité

RayEtch est en version bêta. Les fonctionnalités peuvent évoluer, des erreurs peuvent survenir et l'importation peut ne pas conserver tous les éléments ou réglages. La compatibilité complète avec les projets, les fonctionnalités ou le matériel pris en charge par LightBurn n'est pas garantie. Les temps de traitement sont des estimations.

## Sécurité

Vérifiez toujours l'aperçu, la zone de travail, la vitesse et la puissance avant de lancer un travail. Utilisez une protection oculaire et une ventilation adaptées, respectez les consignes de sécurité de votre machine et ne laissez jamais un laser en fonctionnement sans surveillance.

LightBurn est une marque de son titulaire respectif. RayEtch n'est ni affilié à LightBurn ni approuvé par celui-ci.

## Licence

Copyright 2026 servimmagine. RayEtch est distribué sous la [licence Apache 2.0](LICENSE) ; voir également [NOTICE](NOTICE). Les composants tiers restent soumis à leurs licences respectives.
