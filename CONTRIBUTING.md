# Contributing

This is a personal project. I read issues and pull requests when I can, so replies may be slow.

## Issues

Bug reports are welcome. Please include:

- Windows version
- App version
- Steps to reproduce, and what you expected

Requests about the export format (beta) are welcome as issues.

Do not attach exported statistics or logs. They contain conversation titles and project names.

For security problems, see [SECURITY.md](SECURITY.md) instead of opening a public issue.

## Pull requests

Pull requests may be declined or take a while. Small, focused changes are easier to review. If the change is large, open an issue first.

Before sending one, run the tests:

```powershell
cd core; cargo test
cd ../ui; bun test
```
