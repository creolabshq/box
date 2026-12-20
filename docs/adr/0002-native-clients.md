# Native clients share the Rust core

Box uses a separate native client for each platform so each can use its own
controls, accessibility features and system services. The clients share tool
behavior through `box-core`, which also lets a future CLI run the same operations
without a window. The Expo configuration is an optional artwork export.
