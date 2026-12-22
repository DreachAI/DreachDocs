# Dreach MCP

Connect Claude, ChatGPT or another MCP client to your Dreach workspace.

## Overview

Dreach MCP is a remote [Model Context Protocol](https://modelcontextprotocol.io) server for searching, scheduling and record-keeping in your Dreach workspace: jobs, contacts, companies, conversations, notes, tasks and calls.

| Setting | Value |
| --- | --- |
| **Server URL** | `https://app.dreach.ai/mcp` |
| **Transport** | Streamable HTTP over HTTPS |
| **Sign-in** | OAuth 2.0 with your Dreach account |
| **Access** | The active workspaces you belong to, with your permissions in each |

You need a Dreach account in an active workspace. There is nothing to install or host.

## Connect

### Claude (Directory & Custom Connector)

If Dreach appears in the Claude Directory for your account, select it, press **Connect** and sign in. Otherwise, add it as a custom connector:

1. In Claude, open **Settings → Connectors**.
2. Press **Add**, then **Add custom connector**.
3. Name it `Dreach` and paste `https://app.dreach.ai/mcp`.
4. Finish adding the connector, then press **Connect**.
5. Sign in with your Dreach account.

On Claude Team and Enterprise plans, an organization owner adds the connector first. Each member then connects with their own Dreach account.

### Claude Code

Run this in your terminal:

```bash
claude mcp add --transport http dreach https://app.dreach.ai/mcp
```

Then run `/mcp` in Claude Code, select `dreach` and sign in.

### ChatGPT & Other MCP Clients

In ChatGPT, add a custom MCP server with the URL `https://app.dreach.ai/mcp`, choose **OAuth** and sign in with your Dreach account. On ChatGPT Business and Enterprise plans, an admin adds it.

Any other client that supports remote MCP servers over Streamable HTTP can use the same URL. Clients discover the sign-in settings automatically:

| Setting | Value |
| --- | --- |
| **Authorization** | OAuth 2.0 authorization code flow with PKCE (`S256`) |
| **Discovery** | [RFC 9728](https://www.rfc-editor.org/rfc/rfc9728) Protected Resource Metadata at `https://app.dreach.ai/.well-known/oauth-protected-resource/mcp` |
| **Client registration** | [RFC 7591](https://www.rfc-editor.org/rfc/rfc7591) Dynamic Client Registration or Client ID Metadata Documents |
| **Access token** | Sent in the `Authorization: Bearer` header |

A request without a valid token gets `401` and a `WWW-Authenticate` header that points to the metadata.

### Example Prompts

- "List my open jobs and recent activity in this workspace."
- "Search my contacts in Dallas and summarize their profile notes with no hiring verdict."
- "Show the newest replies in my inbox this week and list which conversations are waiting on a reply."
- "Draft a scheduling follow-up email for my open Warehouse Supervisor role. Don't send anything."
- "Add a factual call note and create a follow-up task for Jordan Lee tomorrow morning."

## Tools

The server has five tools. `search` lists the Dreach operations you can use, `read` runs those that change nothing, and `act` runs those that change something.

| Tool | Access | Annotations | Purpose |
| --- | --- | --- | --- |
| `search` | Read-only | Idempotent | List workspaces, find operations and get their input schemas |
| `read` | Read-only | Idempotent, open world | Run one operation that changes nothing |
| `act` | Write | Destructive, open world | Run one operation that changes something |
| `ids` | Read-only | None | Mint IDs for new records and retry keys |
| `send_feedback` | Write | Non-destructive | Report a problem with a tool, schema or error |

Every tool also accepts an optional `intent`: up to 200 characters on what the assistant is trying to do. Leave secrets and personal details out of it.

### `search`

- **List workspaces:** omit `workspace`. If the answer includes `next`, pass it as `before` to get more.
- **Find operations:** pass `workspace` and keywords in `query`. Each result's `changes` value says whether to run it with `act` (`true`) or `read` (`false`). If the answer includes `next`, repeat the search with it as `cursor`.
- **Get input schemas:** pass `workspace` and up to 50 operation names in `names`. The answer has each operation's exact input schema and its `retryField`, which is `null` if it has none.

### `read`

| Parameter | Required | Description |
| --- | --- | --- |
| `workspace` | Yes | ID of the workspace to work in |
| `name` | Yes | Operation name from `search` |
| `input` | Depends on the operation | Input that matches the operation's schema |
| `intent` | No | What the assistant is trying to do |

Reads run in a read-only transaction. An operation that changes something is refused here.

### `act`

| Parameter | Required | Description |
| --- | --- | --- |
| `workspace` | Yes | ID of the workspace to work in |
| `name` | Yes | Operation name from `search` |
| `input` | Depends on the operation | Input that matches the operation's schema |
| `key` | No | Retry key from `ids`, for operations with a `retryField` |
| `intent` | No | What the assistant is trying to do |

Some changes reach people outside Dreach. For example, adding someone to a job with Autopilot on can start outreach to them.

To make a change safe to retry, send a `key` with the first call. If the answer is lost, repeat the call with the same `key` and `input`. A `key` has no effect on an operation without a `retryField`, so check the record before repeating that change.

### `ids`

Pass `count`, from 1 to 20. Use the returned IDs for new records and retry keys instead of making them up.

### `send_feedback`

Describe the problem in `issue` (up to 1,000 characters). You can add the `tool` or operation, the `workspace` and a `suggestion`. Don't include secrets or personal details.

### Limits

- **Responses:** up to 100 KB (100,000 bytes) per result. Narrow the request if a result is too large. Download larger files in the Dreach web app.
- **Requests:** up to 2.5 MB (2,621,440 bytes). Larger requests get `413`. Split inline files across several calls.
- **Batching:** JSON-RPC batches are not supported. Send one request at a time.

When Dreach refuses a call, `line` gives the reason. If waiting will help, `retryAt` says when to try again.

## Permissions and Security

**Who does the assistant act as?** The Dreach member who signed in. Each person connects their own account; a shared service account is not needed.

**What can it access?** Only what that member can access. Dreach checks every call against:

- **Workspace:** the member must be active in the workspace named in the call. Data from other workspaces is not returned.
- **Role and features:** the member's role, seat and the workspace's enabled features decide which operations are available.
- **Confidential jobs:** only the job's owner and workspace admins can see them.

**Can we require confirmation before changes?** Reads and writes use separate tools, marked with the standard MCP annotations `readOnlyHint`, `destructiveHint` and `idempotentHint`. Many clients can allow `read` and ask before each `act`. The client controls that prompt, so review its tool approval settings before rollout.

**What stays in the Dreach web app?** These are disabled through MCP, even for workspace admins:

- Candidate scoring, ranking, matching, shortlisting, automated screening, scorecards and hire-or-reject decisions (MCP is strictly for searching, scheduling, messaging drafts and neutral record-keeping with no verdict)
- Running payroll, issuing paychecks and downloading bank payment files
- Viewing or changing a person's payroll profile, tax ID or bank details
- Issuing invoices and managing your Dreach subscription and payment method
- Inviting members and changing their seats
- Permanently erasing a person's record

Admins with back-office access can still read invoices through MCP.

**Are there API keys?** OAuth is the recommended sign-in. For tools that cannot use it, a member can create a key in **Settings → AI agents** and limit it to chosen operations. A key works only in its workspace and carries its owner's role. Store it as a secret, and revoke it on the same page.

**How do we end access?**

- **One assistant:** disconnect Dreach in the assistant's connector settings.
- **One person:** an admin removes the member in Dreach workspace settings. Membership is checked on every call, so access to that workspace ends immediately for every assistant and API key they use.

## Data and Privacy

1. Your assistant sends a tool call to Dreach over HTTPS.
2. Dreach checks the member's access and runs the operation.
3. The result goes back to your assistant, whose provider handles it under its own terms and your agreement with it.

Results can include personal data about candidates and contacts. Check your AI provider's retention and training settings before connecting a workspace.

Dreach logs the operations an assistant runs, their outcomes and any `intent` or feedback it sends, to keep the service secure and fix problems. Before `intent` and feedback text is logged, Dreach redacts the access tokens, API keys, email addresses and phone numbers it detects. Automatic redaction can miss things, so keep sensitive details out of both.

- [Privacy policy](https://dreach.ai/privacy)
- [Terms of service](https://dreach.ai/terms)
- [Security](https://dreach.ai/security)

## Support

Email [founders@dreach.ai](mailto:founders@dreach.ai) or use the [contact page](https://dreach.ai/contact). Include the operation name, the time of the call and the refusal text. Don't send access tokens or API keys.

For a broken tool, an unclear schema or a repeated error, you can also ask your assistant to report it with `send_feedback`. It records the report but does not open a support conversation, so email us if you need a reply.
