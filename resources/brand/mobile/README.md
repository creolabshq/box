# Box pour iOS et Android

[Aperçu du démarrage](previews/screens.png) · [Aperçu des icônes](previews/icons.png)

Le [catalogue Xcode](../../../apps/ios/Sources/Assets.xcassets) et les
[ressources Android](../../../apps/android/app/src/main/res) utilisent des
liens symboliques vers les [PNG](assets/box). Pour modifier un dessin,
édite le [SVG](svg) du même nom et réexporte le PNG à sa taille d’origine.
Conserve les marges du dessin.

## Écran de démarrage

| Thème | Fond natif | PNG transparent | Source du symbole | Écran complet |
| --- | --- | --- | --- | --- |
| Clair | `#F7F6F1` | [splash.png](assets/box/splash.png) | [SVG](svg/splash.svg) | [SVG clair](previews/screen-light.svg) |
| Sombre | `#1B1B1B` | [splash-dark.png](assets/box/splash-dark.png) | [SVG](svg/splash-dark.svg) | [SVG sombre](previews/screen-dark.svg) |

Sur iOS, utilise `LaunchMark` sur `LaunchBackground`. Sur Android, utilise
`@drawable/launch_mark` sur `@color/launch_background`. Les deux plateformes
sélectionnent la variante selon le thème. Les écrans de 390 × 844 sont des
maquettes avec un symbole centré dans un carré de 128 pt ou dp.

## iOS

Le catalogue `AppIcon` utilise [icon.png](assets/box/icon.png) pour le thème clair et l’App Store.
La [version sombre](assets/box/ios-dark.png) laisse iOS dessiner le fond.
La [version teintée](assets/box/ios-tinted.png) est en niveaux de gris pour que
le système puisse appliquer la couleur choisie. Chaque PNG mesure 1 024 × 1 024 px.
Voir les [variantes d’icônes Apple](https://developer.apple.com/documentation/xcode/configuring-your-app-icon).

## Android

L’icône adaptative `@mipmap/ic_launcher` pose le [premier plan](assets/box/android-foreground.png) sur le fond ivoire
`#F7F6F1`. Garde les marges transparentes pour les [masques Android](https://developer.android.com/develop/ui/compose/system/icon_design_adaptive).
Le [calque monochrome](assets/box/android-monochrome.png) est blanc sur fond transparent.
Android le colore quand les icônes thématiques sont activées.

Pour la fiche [Google Play](https://developer.android.com/distribute/google-play/resources/icon-design-specifications),
utilise [google-play.png](store/google-play.png) en 512 × 512 px.

## Export facultatif pour Expo

Pour réutiliser les visuels dans un projet Expo, copie [box](assets/box)
dans son dossier `assets/`, installe `expo-splash-screen` et `expo-system-ui`,
puis intègre [expo-icons.json](expo-icons.json) à sa configuration en conservant
ses autres plugins.
