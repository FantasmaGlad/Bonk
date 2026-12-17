# Security

Bonk writes to entire disks: a flaw can destroy data. [Version française](SECURITY.fr.md)

Report a vulnerability privately, never in a public issue: through a [GitHub private report](https://github.com/FantasmaGlad/Bonk/security/advisories/new), or by an encrypted email to security@bonk-os.app. Give the version, the system, the steps and the effect.

Fetch the key and check its fingerprint before encrypting:

```bash
gpg --locate-keys security@bonk-os.app
gpg --fingerprint security@bonk-os.app
```

`A782 AC57 321A 862C 2ED8  F0FB 34F1 5332 E2A0 7A30`

The goals are an acknowledgment within 7 days, a first assessment within 30 days and disclosure with the fix within 90 days. They are goals, not commitments. You are told when the fix is released and credited in the advisory unless you ask not to be.

The policy covers every Bonk repository and service: the latest release of Bonk (window, command line, Android application), the image catalog and its signature at catalog.bonk-os.app, the package repositories and install scripts at packages.bonk-os.app, the websites bonk-os.app, docs.bonk-os.app and security.bonk-os.app, the Homebrew tap, the Gentoo overlay, the GitLab copies at gitlab.com/FantasmaGlad, and the workflows of every repository with their secrets.

Out of scope: older releases, systems Bonk writes (report those to their publishers), denial of service against the hosting providers, social engineering, and findings from automated scanners with no demonstrated effect. Good-faith research is welcome; its rules, and what a report should hold, are in the [full policy](https://docs.bonk-os.app/docs/SECURITY.html).
