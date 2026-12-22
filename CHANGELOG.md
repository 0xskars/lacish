# Changelog

Notable user-facing changes are recorded here. This project follows [Semantic Versioning](https://semver.org/).

## [0.1.0]

Lacish is a local script library for the terminal. It saves references to scripts, not copies. There is no account or sync service.

- Search and manage local references to scripts in a two-pane terminal library.
- Save descriptions, tags, projects, notes, arguments, interpreters, and working directories; run the original script in its saved directory.
- Provide CLI commands for adding, searching, showing, annotating, and running entries, including JSON output and dry-run previews.
- Provide a stdio MCP server with read-only search and show tools by default; note writing is opt-in.
- Install or update without administrator privileges on Linux, macOS, and Windows (x86_64 and ARM64). Linux builds use static musl for servers without glibc. Both installers check the binary against `SHA256SUMS`.
