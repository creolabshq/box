# Box pour Expo

[Aperçu du démarrage](previews/screens.png) · [Aperçu des icônes](previews/icons.png)

## Intégration avec Expo Prebuild

1. Copie le dossier [box](assets/box) dans `assets/` du projet Expo en conservant
   son nom. Les images doivent se trouver dans `assets/box/`.
2. À la racine du projet, lance `npx expo install expo-splash-screen expo-system-ui`.
3. Fusionne [app-icons.json](app-icons.json) avec ton `app.json` ou la configuration
   exportée par `app.config.ts`. Reprends `icon`, `ios.icon`, `android.icon` et le bloc
   `android.adaptiveIcon` entier. Dans `plugins`, ajoute ou remplace l’entrée
   `expo-splash-screen` en conservant les autres plugins.
4. Avec `userInterfaceStyle` réglé sur `automatic`, toute l’app suit le
   [thème du téléphone](https://docs.expo.dev/develop/user-interface/color-themes/).
   Garde ton réglage si l’app impose déjà un thème.
5. Teste le démarrage en mode clair et sombre avec un [build de prévisualisation](https://docs.expo.dev/develop/user-interface/splash-screen-and-app-icon/).
   Expo Go et les builds de développement peuvent afficher leur propre écran.

## Écran de démarrage

| Thème | Fond natif | PNG transparent pour Expo | Source du symbole | Écran complet |
| --- | --- | --- | --- | --- |
| Clair | `#F7F6F1` | [splash.png](assets/box/splash.png) | [SVG](svg/splash.svg) | [SVG clair](previews/screen-light.svg) |
| Sombre | `#1B1B1B` | [splash-dark.png](assets/box/splash-dark.png) | [SVG](svg/splash-dark.svg) | [SVG sombre](previews/screen-dark.svg) |

[Expo](https://docs.expo.dev/versions/latest/sdk/splash-screen/) centre le PNG de
1 024 × 1 024 px et remplit le reste de l’écran avec la couleur du thème. Avec
`imageWidth` à 128, le symbole mesure environ 104 × 80 pt sur iOS et 104 × 80 dp
sur Android. Les marges préservent le dessin dans le [masque Android](https://developer.android.com/develop/ui/views/launch/splash-screen).

Les [sources SVG](svg) portent le même nom que les PNG des icônes et du démarrage.
Pour modifier un dessin, conserve son plan de travail et exporte le PNG à la taille
d’origine. Les deux écrans complets de 390 × 844 servent de maquettes.

## iOS

Le fichier [icon.png](assets/box/icon.png) sert aussi pour l’App Store.
La [version sombre](assets/box/ios-dark.png) laisse iOS dessiner le fond.
La [version teintée](assets/box/ios-tinted.png) est en niveaux de gris pour que
le système puisse appliquer la couleur choisie. Chaque PNG mesure 1 024 × 1 024 px.
Voir les [variantes d’icônes Apple](https://developer.apple.com/documentation/xcode/configuring-your-app-icon).

## Android

Le [premier plan](assets/box/android-foreground.png) se pose sur le fond ivoire
`#F7F6F1`. Garde les marges transparentes pour les [masques Android](https://developer.android.com/develop/ui/compose/system/icon_design_adaptive).
Le [calque monochrome](assets/box/android-monochrome.png) est blanc sur fond transparent.
Android le colore quand les icônes thématiques sont activées.

Pour la fiche [Google Play](https://developer.android.com/distribute/google-play/resources/icon-design-specifications),
utilise [google-play.png](store/google-play.png) en 512 × 512 px.
