# Changelog

## 0.5.0 - 2026-12-25

- Update to Nushell 0.118.0.
- File previews appear already colored. They used to show plain text first, so every file change and every `--refresh` tick flashed.
- `gui date` uses Nushell's own date type instead of chrono.
- Update all dependencies, including gpui-kit 1.1. GPUI now opens windows asynchronously, so `gui run` waits for each window before it handles the next request.
