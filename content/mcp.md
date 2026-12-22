# Dreach MCP

Connect Claude, ChatGPT or another MCP client to Dreach. Then ask it to find records, schedule work, draft messages and log what happened.

## Overview

Dreach MCP is a remote [Model Context Protocol](https://modelcontextprotocol.io) server. It works with the jobs, contacts, companies, conversations, notes, tasks and calls in your Dreach workspace.

MCP is strictly for searching, scheduling, message drafts and factual record-keeping. It gives no hiring verdict. Candidate scoring, ranking and hire-or-reject decisions stay in the Dreach web app. The full list is under Permissions and Security.

| Setting | Value |
| --- | --- |
| **Server URL** | `https://app.dreach.ai/mcp` |
| **Transport** | Streamable HTTP over HTTPS |
| **Sign-in** | OAuth 2.0 with your Dreach account |
| **Access** | Your active workspaces, with your permissions in each |

You need a Dreach account in an active workspace. There is nothing to install.

## Connect

### Claude (Directory & Custom Connector)

If you see Dreach in the Claude Directory, select it, press **Connect** and sign in. If you don't, add it as a custom connector:

1. In Claude, open **Settings → Connectors**.
2. Press **Add**, then **Add custom connector**.
3. Name it `Dreach` and paste `https://app.dreach.ai/mcp`.
4. Save it, then press **Connect**.
5. Sign in with your Dreach account.

On Claude Team and Enterprise plans, an organization owner adds the connector first. Each member then signs in with their own Dreach account.

### Claude Code

Run this in your terminal:

```bash
claude mcp add --transport http dreach https://app.dreach.ai/mcp
```

Then run `/mcp` in Claude Code, select `dreach` and sign in.

### ChatGPT & Other MCP Clients

In ChatGPT, add a custom MCP server with the URL `https://app.dreach.ai/mcp`. Choose **OAuth** and sign in with your Dreach account. On ChatGPT Business and Enterprise plans, an admin adds it.

Other clients can use the same URL if they support remote MCP servers over Streamable HTTP. They find the sign-in settings on their own:

| Setting | Value |
| --- | --- |
| **Authorization** | OAuth 2.0 authorization code flow with PKCE (`S256`) |
| **Discovery** | [RFC 9728](https://www.rfc-editor.org/rfc/rfc9728) Protected Resource Metadata at `https://app.dreach.ai/.well-known/oauth-protected-resource/mcp` |
| **Client registration** | [RFC 7591](https://www.rfc-editor.org/rfc/rfc7591) Dynamic Client Registration or Client ID Metadata Documents |
| **Access token** | Sent in the `Authorization: Bearer` header |

Without a valid token, a request gets `401` and a `WWW-Authenticate` header that points to the metadata.

### Example Prompts

- "List my open jobs and recent activity in this workspace."
- "Search my contacts in Dallas and summarize their profile notes. No hiring verdict."
- "Show this week's newest replies in my inbox. Which conversations are waiting on me?"
- "Draft a scheduling follow-up email for my open Warehouse Supervisor role. Don't send anything."
- "Add a factual call note and create a follow-up task for Jordan Lee tomorrow morning."

## Tools

There are five tools. Start with `search` to see which Dreach operations you can use. Run an operation with `read` if it changes nothing, or with `act` if it changes something.

| Tool | Access | Annotations | Purpose |
| --- | --- | --- | --- |
| `search` | Read-only | Idempotent | List workspaces, find operations and get their input schemas |
| `read` | Read-only | Idempotent, open world | Run one operation that changes nothing |
| `act` | Write | Destructive, open world | Run one operation that changes something |
| `ids` | Read-only | None | Mint IDs for new records and retry keys |
| `send_feedback` | Write | Non-destructive | Report a problem with a tool, schema or error |

Every tool also takes an optional `intent`, up to 200 characters on what the assistant is trying to do. Leave out secrets and personal details.

### `search`

- **List workspaces:** leave out `workspace`. If the answer has `next`, pass it as `before` to get more.
- **Find operations:** pass `workspace` and keywords in `query`. Each result's `changes` value says whether to run it with `act` (`true`) or `read` (`false`). If the answer has `next`, repeat the search with it as `cursor`.
- **Get input schemas:** pass `workspace` and up to 50 operation names in `names`. You get each operation's exact input schema and its `retryField`, which is `null` if it has none.

### `read`

| Parameter | Required | Description |
| --- | --- | --- |
| `workspace` | Yes | ID of the workspace to work in |
| `name` | Yes | Operation name from `search` |
| `input` | Depends on the operation | Input that matches the operation's schema |
| `intent` | No | What the assistant is trying to do |

Reads run in a read-only transaction. Dreach refuses any operation here that would change something.

### `act`

| Parameter | Required | Description |
| --- | --- | --- |
| `workspace` | Yes | ID of the workspace to work in |
| `name` | Yes | Operation name from `search` |
| `input` | Depends on the operation | Input that matches the operation's schema |
| `key` | No | Retry key from `ids`, for operations with a `retryField` |
| `intent` | No | What the assistant is trying to do |

Some changes reach people outside Dreach. Adding someone to a job with Autopilot on can start outreach to them.

To make a change safe to retry, send a `key` with the first call. If the answer is lost, repeat the call with the same `key` and `input`. A `key` does nothing on an operation without a `retryField`, so check the record before you repeat that change.

### `ids`

Pass `count`, from 1 to 20. Use these IDs for new records and retry keys. Don't make up your own.

### `send_feedback`

Describe the problem in `issue`, up to 1,000 characters. You can add the `tool` or operation, the `workspace` and a `suggestion`. Leave out secrets and personal details.

### Limits

- **Responses:** up to 100 KB (100,000 bytes) per result. If a result is too large, narrow the request. Download larger files in the Dreach web app.
- **Requests:** up to 2.5 MB (2,621,440 bytes). Larger requests get `413`. Split inline files across several calls.
- **Batching:** send one request at a time. JSON-RPC batches are not supported.

When Dreach refuses a call, `line` says why. If waiting will help, `retryAt` says when to try again.

## Permissions and Security

**Who does the assistant act as?** The Dreach member who signed in. Each person connects their own account, so you don't need a shared service account.

**What can it access?** Only what that member can access. Dreach checks every call against:

- **Workspace:** the member must be active in the workspace named in the call. Data from other workspaces is not returned.
- **Role and features:** the member's role and seat, and the features the workspace has on, decide which operations they can use.
- **Confidential jobs:** only the job's owner and workspace admins can see them.

**Can we require confirmation before changes?** Yes, if your client supports it. Reads and writes are separate tools, marked with the standard MCP annotations `readOnlyHint`, `destructiveHint` and `idempotentHint`. Many clients can allow `read` and ask before each `act`. The client controls that prompt, so check its tool approval settings before rollout.

**What stays in the Dreach web app?** MCP is strictly for searching, scheduling, message drafts and factual record-keeping, with no hiring verdict. These are disabled over MCP, even for workspace admins:

- Candidate scoring, ranking, matching, shortlisting, automated screening, scorecards and hire-or-reject decisions
- Running payroll, issuing paychecks and downloading bank payment files
- Viewing or changing a person's payroll profile, tax ID or bank details
- Issuing invoices and managing your Dreach subscription and payment method
- Inviting members and changing their seats
- Permanently erasing a person's record

Admins with back-office access can still read invoices over MCP.

**Are there API keys?** Yes, but use OAuth if you can. For tools that can't, a member can create a key in **Settings → AI agents** and limit it to chosen operations. A key works only in its workspace and carries its owner's role. Store it as a secret. You can revoke it on the same page.

**How do we end access?**

- **One assistant:** disconnect Dreach in the assistant's connector settings.
- **One person:** an admin removes the member in Dreach workspace settings. Dreach checks membership on every call, so access to that workspace ends immediately for every assistant and API key they use.

## Data and Privacy

1. Your assistant sends a tool call to Dreach over HTTPS.
2. Dreach checks the member's access and runs the operation.
3. The result goes back to your assistant. Its provider handles it under its own terms and your agreement with it.

Results can include personal data about candidates and contacts. Check your AI provider's retention and training settings before you connect a workspace.

Dreach logs the operations an assistant runs, their outcomes and any `intent` or feedback it sends. We use the logs to keep the service secure and fix problems. Before it logs `intent` or feedback text, Dreach redacts the access tokens, API keys, email addresses and phone numbers it detects. It can miss some, so keep sensitive details out of both.

- [Privacy policy](https://dreach.ai/privacy)
- [Terms of service](https://dreach.ai/terms)
- [Security](https://dreach.ai/security)

## Support

Email [founders@dreach.ai](mailto:founders@dreach.ai) or use the [contact page](https://dreach.ai/contact). Include the operation name, the time of the call and the refusal text. Don't send access tokens or API keys.

Your assistant can also report a broken tool, an unclear schema or a repeated error with `send_feedback`. That logs the report but doesn't open a support conversation. If you need a reply, email us.
