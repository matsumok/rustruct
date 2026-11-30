# Triage Labels

The skills speak in terms of five canonical triage roles. This file maps those roles to the actual label strings used in this repo's issue tracker.

| Label in mattpocock/skills | Label in our tracker | Meaning                                  |
| -------------------------- | -------------------- | ---------------------------------------- |
| `needs-triage`             | `needs-triage`       | Maintainer needs to evaluate this issue  |
| `needs-info`               | `needs-info`         | Waiting on reporter for more information |
| `ready-for-agent`          | `ready-for-agent`    | Fully specified, ready for an AFK agent  |
| `ready-for-human`          | `ready-for-human`    | Requires human implementation            |
| `wontfix`                  | `wontfix`            | Will not be actioned                     |

When a skill mentions a role (e.g. "apply the AFK-ready triage label"), use the corresponding label string from this table.

Edit the "Label in our tracker" column to match whatever vocabulary you actually use.

## Ticket labels

Two more labels this repo uses on top of the triage roles. The ticket-kit plugin (`/ticket-kit:ticket`, see `tickets.md`) reads them.

| Label         | On        | Meaning |
| ------------- | --------- | ------- |
| `ui`          | Issue, PR | The work needs a visual check (screenshots at phone and PC widths). Put it on every Issue that touches what a page looks like, even when the Issue also changes the calculation core. A ticket with it gets the area `ui` (screenshots before the PR); a `ready-for-agent` Issue without it gets the area `calc`. The session copies the label onto the PR it opens. Whoever files the Issue (for example `/to-tickets`) applies it, and anyone who finds a `ready-for-agent` Issue missing it adds it before a session picks the Issue up. |
| `owner-merge` | PR        | The PR strays from its Issue: it changes an existing value, expectation or tolerance, or weakens a comparison test, in a way neither the Issue body nor the owner's comments describe. The owner merges it, not the agent (`CODING_STANDARDS.md` is the source of truth). |
