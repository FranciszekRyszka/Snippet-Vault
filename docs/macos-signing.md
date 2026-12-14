# Signing the macOS build with a stable certificate

## Why

macOS ties privacy permissions, including **Local Network** access, to an
app's code signature. Without a certificate, the release build is only
*ad-hoc* signed. macOS then identifies each build by its contents, so after an
update the Local Network permission no longer applies to the new build, even
though the toggle in System Settings still looks on. Sync to a server on the
LAN then fails with:

```
No route to host (os error 65)
```

Signing every release with the **same** certificate gives the app a stable
identity, so the permission carries over to later updates.

A free, self-signed certificate is enough for this. It does **not** remove the
Gatekeeper "unidentified developer / damaged" warning on first launch. That
needs a paid Apple Developer ID and notarization.

## One-time setup (on a Mac)

1. Open **Keychain Access → Certificate Assistant → Create a Certificate…**
   - Name: `SnipVault Code Signing` (this name is the signing identity)
   - Identity Type: **Self-Signed Root**
   - Certificate Type: **Code Signing**
   - Tick **Let me override defaults** and set the validity period to 3650 days.
     A new certificate means a new identity, so users would have to grant
     Local Network access once more.
2. In Keychain Access, find the certificate under **My Certificates**,
   right-click it, choose **Export…**, and save it as `snipvault-signing.p12`
   with a strong password.
3. Add three repository secrets. `gh` reads each value from stdin, so it
   doesn't end up in your shell history:

   ```bash
   base64 -i snipvault-signing.p12 | tr -d '\n' | gh secret set APPLE_CERTIFICATE
   gh secret set APPLE_CERTIFICATE_PASSWORD      # paste the export password
   printf 'SnipVault Code Signing' | gh secret set APPLE_SIGNING_IDENTITY
   ```

4. **Back up `snipvault-signing.p12` and its password** (for example in a
   password manager), next to the updater signing key. If they're lost, a new
   certificate means every user has to re-grant Local Network access once.

The next tagged release signs both macOS builds with this certificate. Check
the *Import macOS signing certificate* step in the release run. It must end by
printing the identity. When the secrets are set, a failed import fails the
macOS build, and the *Verify macOS signature* step checks that the built app
carries the certificate, so the release isn't published with ad-hoc builds.
Without the secrets, the build is ad-hoc signed as before.

If the import fails with `MAC verification failed during PKCS12 import (wrong
password?)`, the password secret doesn't match the `.p12`. A trailing newline
is enough; set it with `gh secret set APPLE_CERTIFICATE_PASSWORD --body
"$(cat <password file>)"`, which drops it.

To confirm on a downloaded build:

```bash
codesign -dv --verbose=2 /Applications/SnipVault.app 2>&1 | grep Authority
# Authority=SnipVault Code Signing   (an ad-hoc build shows no Authority line)
```

## For users after the switch

The first signed release is a new identity compared with the old ad-hoc
builds, so Local Network access has to be granted **once more**: System
Settings → Privacy & Security → Local Network → SnipVault. Later updates keep
the grant.
