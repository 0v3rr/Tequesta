# Règles d'ingénierie — Tequesta

## Workflow obligatoire (Zéro aveugle)
1. **Audit / RFC d'abord :** pour toute tâche > 100 lignes, ou touchant à la concurrence, au streaming mémoire ou à D3D12, produire d'abord un plan court en lecture seule (goulot mesuré, architecture proposée, invariants, risques, découpage en commits atomiques) et attendre validation avant d'éditer.
2. **Feature Flag A/B :** toute réécriture majeure d'un sous-système doit être protégée par une variable d'environnement `VICTORY_...` (activable/désactivable sans recompiler) jusqu'à validation terrain A/B.
3. **Commits atomiques :** 1 changement logique = 1 commit propre sur une branche dédiée (`perf/...` ou `fix/...`), jamais de push direct sans demande explicite.

## Invariants stricts
- **Ne JAMAIS modifier** `crates/victory-shader/*` ni `TRANSLATOR_VERSION` sans accord explicite (invalidation du cache shaders).
- **CPU non-AVX2 :** tout code SIMD (AVX2/FMA/etc.) doit utiliser un dispatch à l'exécution avec fallback scalaire.
- **Compatibilité :** 100 % Windows 10 & 11, GPU AMD et NVIDIA.
- **Ne jamais commiter** `dist/Tequesta-win64/bindings.ini` ni des fichiers de logs/dumps locaux.

## Vérifications obligatoires avant chaque commit
- `cargo test -p victory-gpu --lib` (0 fail)
- `cargo test -p victory --bin victory` (0 fail)
- `cargo check -p victory -p tequesta-launcher` (0 erreur)
- `git diff --check`