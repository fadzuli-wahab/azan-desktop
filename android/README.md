# Android test builds

Built by `.github/workflows/android.yml` (Actions > Android test APK > Run workflow).
The Android Studio project is generated fresh on each build (`tauri android init`),
then patched by `android/patch-project.sh`.

`test-signing.jks` signs **test APKs only** (store and key password `azantest`,
alias `azan-test`). It is public on purpose so every test build has the same
signature and installs over the last one. Google Play builds will use a
separate, private upload key.
