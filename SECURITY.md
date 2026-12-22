# Security Policy

## Supported versions

Security fixes are handled for the latest Lacish release. The initial supported release is **v0.1.0**. Users should upgrade to the latest release when a fix is available.

## Reporting a vulnerability

Please report suspected vulnerabilities privately through [GitHub's private vulnerability reporting for this repository](https://github.com/0xskars/lacish/security/advisories/new). Include the affected version, relevant steps to reproduce, and impact where possible. Do not disclose a vulnerability in a public issue or pull request before a fix is available.

Lacish stores local plaintext metadata and runs scripts from their saved working directories. Treat scripts and interpreters as executable code and run only files you trust; Lacish is not a sandbox. Do not put secrets in entry metadata or notes.
