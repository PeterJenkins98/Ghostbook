# Android release signing

Every APK release must be signed with the **same** key, otherwise Android treats
each release as a different app and installs cannot upgrade over each other.
Before this setup, CI generated an ephemeral key per build, so no release could
ever update over a previous one.

## Your release key

| Item | Value |
|---|---|
| Keystore file | `/home/user/android-signing/ghostbook-release.jks` (PKCS12, **not** in the git repo — never commit it) |
| Base64 for the secret | `/home/user/android-signing/ghostbook-release.jks.base64` (3,584 chars) |
| Store/key password | `fe91c20e40c51a23a03a82be275e6240` |
| Key alias | `ghostbook` (single key — cargo-apk/apksigner auto-selects it) |
| Certificate SHA-256 | `45:67:FA:4B:89:5A:35:43:F8:03:56:06:88:78:33:A0:16:BC:3F:02:B4:F8:74:B2:15:67:59:14:5F:B8:8E:B6` |
| Key type / validity | RSA 2048, self-signed, 10,000 days (~27 years) |

## Add the two repository secrets

Repo → **Settings → Secrets and variables → Actions → Secrets → New repository secret**:

1. **Name:** `ANDROID_KEYSTORE_BASE64`
   **Value:** the entire contents of `ghostbook-release.jks.base64` (one line)
2. **Name:** `ANDROID_KEYSTORE_PASSWORD`
   **Value:** `fe91c20e40c51a23a03a82be275e6240`

Or with the GitHub CLI (uses your logged-in account):

```bash
gh secret set ANDROID_KEYSTORE_BASE64 --repo PeterJenkins98/Ghostbook \
  --body "$(cat /home/user/android-signing/ghostbook-release.jks.base64)"
gh secret set ANDROID_KEYSTORE_PASSWORD --repo PeterJenkins98/Ghostbook \
  --body "fe91c20e40c51a23a03a82be275e6240"
```

## Why only 2 secrets when Android templates usually use 4?

The common four-secret pattern (`keystore`, `store password`, `key alias`,
`key password`) is for pipelines that call `apksigner` directly with all four
flags. Ghostbook signs through **cargo-apk 0.10 → ndk-build → apksigner**, and
that chain accepts exactly two inputs — verified from the tool sources:

- cargo-apk reads only `CARGO_APK_RELEASE_KEYSTORE` (file path) and
  `CARGO_APK_RELEASE_KEYSTORE_PASSWORD`. There is no alias or key-password
  parameter to set.
- ndk-build runs: `apksigner sign --ks <path> --ks-pass pass:<pw> <apk>` —
  **no `--ks-key-alias`, no `--key-pass`**.

Two invariants make those two inputs sufficient (both hold for this key):

1. **Single key in the keystore** → apksigner auto-selects it without an
   alias. (`keytool -list` confirms: "Your keystore contains 1 entry".)
2. **Key password = store password** → with no `--key-pass`, apksigner unlocks
   the key with the `--ks-pass` value. The keystore is PKCS12, where Java
   enforces exactly this (keytool ignores a differing `-keypass`).

Both were proven end-to-end: the v0.1.7 release built with this exact code
path and `apksigner` exited 0.

If the key material is ever replaced (multiple keys, or a JKS with a distinct
key password), the build would fail at the sign step — that is the signal to
either keep the invariants or rework signing to call apksigner explicitly.

## What the CI does

- Secrets present → decodes the keystore, validates it with `keytool -list`,
  signs with it. The run log shows
  `notice: signing with the repository-secret release keystore`.
- Secrets absent → builds stay green but sign with an **ephemeral** key and log
  a `::warning`. Those APKs cannot be upgraded by later releases.

**Add the secrets before tagging the next release** so v0.1.8+ is signed with
this key.

## Backups (important)

Copy `ghostbook-release.jks` and the password into a password manager / offline
backup **outside this machine**. If they are lost, no future release can be
installed as an update — users would have to uninstall and reinstall.

## Verify a release APK

```bash
apksigner verify --print-certs ghostbook-app.apk | grep SHA-256
# expect: 45:67:FA:4B:89:5A:35:43:F8:03:56:06:88:78:33:A0:16:BC:3F:02:B4:F8:74:B2:15:67:59:14:5F:B8:8E:B6
```
