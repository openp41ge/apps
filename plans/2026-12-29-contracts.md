2026-12-29

# Contracts, and the suite that checks them

Step 7 of `2026-12-19-cards-schemas-topics.md`: the contract card, Schema tabs, and the test runner.
Agreed with the user on 2026-12-29. (Changed the same day by `2026-12-29-extensions.md`: the Schema tab is one a person
defines, and the contract card an extension in the openp41ge storefront, not built into the app.) Marked **(proposed)** where it's mine and the user hasn't seen it
yet. Builds on SmartSpec's contracts (the tree of clauses, runs as a contract version × code, every
run kept), which are in tw050x/smartdesktop.

## What it's for

Not CI, and not a second set of unit tests. A contract is for managers and senior staff to keep their
own checks on the company's software: what they care about, written down as promises, each with tests
that show it's kept. (The user's words: "for managers and high level staff to check their own
interests, not to have a second set of unit tests for a codebase.")

## Where contracts live

- **Only in a Schema tab, as many as wanted**, so a schema can group its contracts however suits it
  (the user's choice, 2026-12-29, in place of the cards plan's one contract per schema). So Schema
  tabs and Convert to › Schema are built with the contract card, not after it.
- A contract is a card of the schema's own: kept in it, listed nowhere else, closed only by putting
  the schema away (as a topic's own cards are). **(proposed)**
- Like every card it's read, not typed in: the AI writes it, a draft at a time, for the user to accept
  or discard, and a long press on it begins a thread. **(proposed, as the other cards)**

## What a contract holds

As SmartSpec's, a tree (the user's choice, 2026-11-23): each node a part of what's promised, with
its Markdown, its shapes (JSON Schema, seen there and below) and its clauses, each clause a promise
with the tests that show it's kept. Ids set once, so links to a clause survive it being moved.
Added for this suite **(proposed)**:

- **Tests are code**, in any of the languages the suite runs (JavaScript or TypeScript, Python, shell
  and Rust, the user's choice, 2026-12-29), plain or using a framework or library (the user's
  choice: "The test can be anything"). A test's files are kept with the contract.
- **What a run needs**, which the manager reads: the containers checked (images, by digest, already
  built: nothing is ever built to run a test), the repositories' source at a branch or commit (pulled
  as files, never compiled), mock services, the network between them, and the secrets they're given.
- **The protocol it speaks**, when a contract is a service's: HTTP first. A mock of that service is
  checked against it (below).

## The suite: openp41ge/contract-suite

A new repository (the user's choice, 2026-12-29), public, MIT like the harness **(proposed)**, of
containers, each in Rust unless its language needs otherwise:

- **The test runner manager** (Rust, the user's choice): given a run, it decides what to pull
  (images, repositories' source), which language runners are needed, makes the network, starts it
  all, hands each runner its tests, and passes results back. What a test can reach is the manager's
  to set up: generally, it can be configured to reach anything (the user's choice).
- **A test runner per language**: JavaScript and TypeScript, Python, shell and Rust (the user's
  choice). Each has its language's usual test tools in its image; Rust's compiles inside its own
  container, never on the Mac.
- **The mock service** (Rust, the user's choice): it speaks protocols directly, HTTP first, and
  answers with canned responses that a test runner registers with the request each answers. A canned
  response must conform to the contract of the service it stands in for (the user's choice), so a
  mock can't drift from what it fakes. **(proposed:** it records what it was sent, for a test to
  check, and refuses a registration its contract doesn't allow, saying why.**)**
- Images built by the repository's own workflow and published to ghcr.io/openp41ge/…; each app
  release pins them by digest, so a Mac only ever runs what that release was tested with.
  **(proposed)**
- Between the app and the manager **(proposed)**: a run handed over as JSON (the contract's version,
  its tests, what it needs, where results go), results streamed back a line at a time (as SmartSpec's
  runner's job protocol: started, each test passed or failed with what it saw, logs, done).

## Where runs happen

- **On this Mac first**, through a local provider; written so that a provider extension can run them
  in the cloud later (the user's choice, 2026-12-29).
- The local provider needs **any Docker-compatible engine** (Docker Desktop, OrbStack, Colima,
  Podman), reached through its socket (the user's choice). With none running, the card says so and
  runs nothing. Nothing is installed on the Mac: everything a run needs is pulled as containers.
- **Never on the harness**: it's nothing to do with this (the user's rule, 2026-12-29). Later,
  contracts may be registered on the harness so its agents can run their tests, which is separate.
- **(proposed)** The manager is given the engine's socket, to start the rest; the tests never are.
  The manager is ours, pinned by digest, and the only container that is.

## Runs and results **(proposed, as SmartSpec's)**

- A run is a contract version (one accepted, an older one, or a draft) against versions of what it
  checks (images by digest, repositories at commits, or a branch as it is), every run kept, with
  exactly which versions it used.
- Results on the card, by clause: kept, broken (and what the test saw), or couldn't run (and why).
- The user runs a contract, or a branch of it; the AI can too, only a contract version the user has
  accepted.
- Secrets: values only ever entered by the user (in the Keychain), named in the contract, given only
  to the containers that need them.

## Order **(proposed)**

1. contract-suite: the run and result protocol, the manager, the shell runner, the local engine's API;
   one contract run end to end against a container, from the command line.
2. The mock service, HTTP, its canned responses checked against a contract.
3. The JavaScript and TypeScript, Python and Rust runners.
4. The app: Schema tabs and Convert to › Schema; the contract card, its drafts and the AI's tools for
   it; the local provider, running the manager and showing results; runs kept.
5. Later: other protocols for mocks, the cloud provider extension, registering contracts on the
   harness.

## Still open

- Which protocols mocks speak after HTTP (Postgres's, SMTP, gRPC…).
- Whether a clause may have no tests (SmartSpec left this open too).
- How the card looks: to be drawn as wireframes for the user before it's built.
