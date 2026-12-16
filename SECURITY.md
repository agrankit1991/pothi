# Security policy

> **Context**
> - **What this is:** how to report a security problem in Pothi, and what counts as one.
> - **Status:** Pothi is early and not released. Only the newest commit on `main` is supported; there are no older versions to patch.
> - **Related files:** `docs/encrypted-vaults.md` (what an encrypted vault protects against and what it can't), `docs/plugins.md` (how a plugin is kept in its sandbox), `.claude/rules/security.md` (the rules the code is held to).
> - **Last updated:** 2026-12-16.

## Reporting a problem

Please do not describe a vulnerability in a public issue.

Report it privately through GitHub: on the repository's **Security** tab, choose **Report a vulnerability**. If that button is not offered, open an issue that says only that you have a security report, with no details, and a private way to send it will be arranged.

A useful report says what you did, what happened, what you expected, and the commit you built. A small note, vault or plugin that shows the problem helps most. Do not send real notes or real passwords.

Pothi is maintained by one person. Reports are answered as soon as possible, with no guaranteed time.

## What counts

Pothi makes these promises, and a way to break one is a security problem:

- **Notes are not lost or corrupted** by Pothi: a save, rename, move, import or replace never destroys a note's text.
- **Paths stay inside the vault.** No note, link or plugin makes Pothi read or write a file outside the vault it has open.
- **An encrypted vault's contents and names reach the disk only encrypted.** Nothing of them is written to the state file, the log or any cache.
- **A plugin stays in its sandbox.** It reaches no file, network, clock or environment, reads notes only when allowed to, changes them only when allowed to, and cannot stall or crash Pothi.
- **Nothing reaches the network without a user's action.** A link opens only after a click and a confirmation, and only `http`, `https` and `mailto` addresses are handed to the desktop.
- **A crafted note does not crash or hang Pothi.**

A vulnerable dependency also counts. `just deny` checks the RustSec advisories, and a scan runs daily on GitHub.

## Known limits

These are stated limits, not vulnerabilities:

- Malware already running as you while an encrypted vault is open can capture the screen, the clipboard and the keys you type.
- Programs running as root can read Pothi's memory.
- An encrypted vault's folder tree stays visible: how many files and folders it holds, how large they are and when they changed.
- A plugin you allow to change notes can change them.
- The post-quantum half of an encrypted vault's key rests on libraries that have not been independently audited, and neither has Pothi's use of them.
