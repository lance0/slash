# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.x     | Yes (current development) |

## Reporting a Vulnerability

Report security vulnerabilities through either channel:

- [GitHub private vulnerability reporting](https://github.com/lance0/slash/security/advisories/new)
- Email to [lance@lance0.com](mailto:lance@lance0.com)

**Do not open a public issue for security vulnerabilities.**

### What Qualifies

- Two different keys that compare equal, or equal keys that hash differently
- A key that exists with an invalid length or with host bits set
- A panic in the library from any input

### What Does Not

Colliding keys under a fast unseeded hasher such as Fx are expected and easy to
build. slash adds no collision resistance of its own. Use a randomly seeded hasher
when untrusted input chooses the keys; see [contract section 6](docs/contract.md#6-security).
