# Security

Please report vulnerabilities privately with
[Report a vulnerability](https://github.com/debudebuye/flutterlink/security/advisories/new),
not in a public issue. Include the steps to reproduce and the affected version.

Only the latest version on `main` receives fixes.

## How releases are protected

- GitHub builds the release files from the tagged code, not a developer's computer.
- `SHA256SUMS.txt` lists their checksums. The install scripts and `flutterlink update`
  refuse a file that does not match.
- Releases after 0.4.3 have a signed build proof. Check it with
  `gh attestation verify <file> --repo debudebuye/flutterlink`.
- Every library is compared with the [RustSec](https://rustsec.org) list of known security
  holes when it changes, and every week.

The files are not code-signed yet. [What FlutterLink can access](https://debudebuye.github.io/flutterlink/docs.html#access)
lists what it uses on your computer.

## What to report

Especially relevant: running unintended commands, exposing pairing codes, and
contacting devices the user did not choose.
