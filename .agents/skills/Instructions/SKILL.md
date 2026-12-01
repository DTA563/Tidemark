---
name: Instructions
description: Comprehensive operational guidelines, Git/GitHub standards, and project instructions explicitly mandated by the project owner across all development phases.
---

# Owner Instructions & Operational Standards

This skill documents every explicit instruction, Git standard, and architectural workflow directive mandated by the project owner (`David Abe`) throughout the entire lifecycle of the Tidemark Windows memory & leak advisor codebase. 

Any AI agent, developer, or automation working on this repository **MUST** adhere strictly to the directives outlined in this document.

---

## 1. Project Planning & Deviation Governance

### 1.1 `planning/implementation.md` Maintenance
* **Mandate:** Whenever tasks are executed, the `implementation.md` file in `planning/` must be maintained and updated with dates.
* **Rule:** When a new implementation phase or iteration begins, update the existing file in `planning/` rather than scattering multiple disconnected planning docs, and date every update explicitly (e.g. `Updated: 2026-09-22`).

### 1.2 `planning/deviations.md` Logging
* **Mandate:** Any deviation from the original specification or architectural plan must be recorded in `planning/deviations.md`.
* **Required Format:**
  * **Deviation ID:** (e.g., `DEV-001`, `DEV-002`)
  * **Date Logged:** ISO date / timestamp
  * **Area:** Subsystem affected (e.g., Database Schema, User Roles, Rate Cap, API Contracts)
  * **Original Plan:** Exact description of what was originally planned
  * **New Implementation:** Exact description of what was implemented instead
  * **Detailed Rationale:** The explicit reasoning, trade-offs, security, or regulatory motivation for the change

### 1.3 `planning/walkthrough_*.md` Documentation
* **Mandate:** At the end of phases or major milestones, comprehensive walkthrough markdown documents must be compiled and saved inside `planning/`.
* **Required Depth:**
  * Exhaustive step-by-step summary of every file created, modified, or deleted.
  * Every command run in terminal (database migrations, seeds, test runners, build commands).
  * Every bug or issue encountered, detailed root cause analysis, and the exact resolution applied.
  * Master synthesis (`planning/walkthrough_master.md`) cross-referencing all phases.

---

## 2. Git & Gitignore Protocol

### 2.1 Strictly Ignored Paths (`.gitignore`)
1. **Planning Directory:** `Planning/` and `planning/` must always remain gitignored.
2. **Environment & Secret Files:** `.env`, `.env.*`, `*.env` (except `.env.example`).
3. **Local Tool Artifacts:** `.aider-desk/`, `.aider*`, `skills-lock.json`, `demos/`.
4. **Dependencies, Build, DB & Test Artifacts:** `node_modules/`, `dist/`, `.turbo/`, `coverage/`, `target/`, `**/*.rs.bk`, `*.db`, `*.db-wal`, `*.db-shm`, `*.log`, `playwright-report/`, `test-results/`.

### 2.2 Explicitly Tracked Paths
* **Agent Customizations:** `.agents/` directory **MUST NOT** be gitignored. Agent skills, prompts, and runbook scripts must be checked into version control.

---

## 3. Git Commit Standard ("The Phase 2 Protocol")

When committing changes to version control, **NEVER** create a single monolithic commit with `git add .`. Every commit must follow the strict protocol established in Phase 2:

### 3.1 Individual & Distinctive Commits per Task
* Every distinct unit of work, bug fix, or feature component in `implementation.md` must have its own isolated, descriptive commit.
* Group only closely related files together (e.g. backend service + controller + module in one commit; frontend page + types in another).

### 3.2 Tailored Semantic Commit Messages
* Use standard semantic prefixes:
  * `feat(...)`: New features, modules, or user-facing capabilities
  * `fix(...)`: Bug fixes, state synchronization, or logic corrections
  * `chore(...)`: Dependency updates, tooling, configuration
  * `build(...)`: Build system, gitignore, bundling
  * `docs(...)`: Documentation and markdown specifications
* Message must summarize **what was done** and **what changed**:
  * Good: `fix(web): synchronize admin navigation tabs and direct dispute adjudication reference`
  * Bad: `update files`

### 3.3 Clean Verification Before Push
1. Verify working directory with `git status`.
2. Inspect commit history with `git log -n <count> --oneline`.
3. Push to `origin main` only once all related commits are cleanly staged and committed.

---

## 4. Summary Checklist for Every Operation

Before delivering any work, ensure:

- [ ] Are any planning or deviation changes documented in `planning/`?
- [ ] Are secret files (`.env`) and video recordings (`demos/`) excluded from Git?
- [ ] Are `.agents/` customizations preserved in Git?
- [ ] Are commits broken down individually per task with tailored semantic messages?
- [ ] Was the work pushed to GitHub following the Phase 2 commit protocol?
