# Native clients share the Rust core

Box runs on macOS today, with native clients planned for iOS and Android.
Keeping tool behavior in `box-core` lets each app use its platform’s controls
and accessibility features while sharing the same operations with a possible
future CLI. The [Expo configuration](../../resources/brand/mobile/expo-icons.json)
is an optional artwork export.
