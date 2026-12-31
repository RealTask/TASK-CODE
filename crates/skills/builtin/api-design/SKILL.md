---
name: api-design
description: Design and evolve HTTP, RPC, CLI and library APIs that are consistent, hard to misuse and compatible.
---

# API Design

Use when adding or changing a public interface, endpoint, command, event or library function.

## Workflow

1. **Identify consumers**: who calls this API, from where, and what they need to accomplish. Check existing APIs in the project for naming and shape conventions first.
2. **Model resources and verbs** around the domain, not the database tables. Use consistent nouns, pluralisation and casing across the surface.
3. **Define the contract** before implementation:
   - inputs: types, required vs optional, defaults, validation limits,
   - outputs: shape, nullability, pagination, ordering guarantees,
   - errors: stable codes, machine-readable fields, human message, retryability,
   - side effects: idempotency, concurrency behaviour, rate limits.
4. **Design for evolution**: additive changes by default, versioning strategy when breaking changes are unavoidable, tolerant readers, no leaking internal representations.
5. **Keep it hard to misuse**: required fields explicit, enums instead of magic strings, safe defaults, least privilege, and clear failure when input is invalid.
6. **Document** with a minimal example and error cases. Update OpenAPI/schema/CLI help if the project has one.
7. **Test the contract**: happy path, validation errors, boundary values, authorization failures and backwards compatibility for existing clients.

## Rules

- Consistency beats cleverness: match existing naming, status codes and error shapes.
- Do not expose internal IDs, stack traces or storage details in public responses.
- Validate and normalise input at the boundary; do not trust callers.
- Avoid breaking changes without a migration path and explicit user approval.
- Keep list endpoints bounded with pagination limits.

## Output

Summarise the contract (endpoints/functions, inputs, outputs, errors), compatibility impact and tests added.
