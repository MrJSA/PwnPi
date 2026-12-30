# Security Policy

## Security Design Principles
PwnPi is built with secure-by-default device initialization:
- **No hardcoded passwords:** Unique random credentials for SSH (`root`), the Web Console (`admin`), and the WiFi AP (20-character WPA2-PSK) are generated on first boot.
- **Weak PSK rejection:** `pwnpi-net` refuses known weak/default WiFi passphrases.
- **Authenticated REST API:** All `/api/v1/*` endpoints require a 24-hour sliding bearer token backed by bcrypt-hashed credentials (`0600`).
- **Path traversal protection:** All template, UMS image, and payload endpoints strictly sanitize paths and reject `..`, null bytes, and hidden dotfiles.

## Reporting a Vulnerability
If you discover a security vulnerability in PwnPi, please report it privately via **GitHub Security Advisories** (the *Security → Advisories → Report a vulnerability* tab) rather than opening a public issue.

Please include:
- A clear description of the issue and potential impact.
- Steps to reproduce or a minimal proof of concept.
- Affected version or commit hash.
