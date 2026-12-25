# Use Dreach from Claude or ChatGPT

Ask about your jobs, candidates and calls, and have your assistant make changes for you. It signs in as you and sees only what you can see in Dreach.

## Connect

You need a Dreach login. There is nothing to install or buy.

### Claude

1. [Open Claude connectors](https://claude.ai/settings/connectors)
2. Press **+ Add**, then **Add custom connector**.
3. Name it **Dreach** and paste `https://app.dreach.ai/mcp`
4. Press **Continue**, **Add**, then **Connect**. Sign in with your Dreach login.

On Claude Team or Enterprise, your owner adds it first.

### ChatGPT

1. [Open Dreach in ChatGPT](https://chatgpt.com/plugins/plugin_asdk_app_6b29da95a0448191aa991ffd337fd157)
2. Press **Connect** and sign in with your Dreach login.

On ChatGPT Business or Enterprise, an admin adds it. ChatGPT covers the basics: jobs, people, companies, pipelines, your inbox, drafts, tasks and meetings.

### Claude Code

Paste this in your terminal, then run `/mcp` to sign in.

```bash
claude mcp add --transport http dreach https://app.dreach.ai/mcp
```

### Codex

Paste this in your terminal, then sign in.

```bash
codex mcp add dreach --url https://app.dreach.ai/mcp && codex mcp login dreach
```

### Cursor

1. [Add to Cursor](https://cursor.com/install-mcp?name=dreach&config=eyJ1cmwiOiJodHRwczovL2FwcC5kcmVhY2guYWkvbWNwIn0%3D)
2. Sign in with your Dreach login.

### VS Code

1. [Add to VS Code](vscode:mcp/install?%7B%22name%22%3A%22dreach%22%2C%22url%22%3A%22https%3A%2F%2Fapp.dreach.ai%2Fmcp%22%7D)
2. Sign in with your Dreach login.

### Another assistant

Add `https://app.dreach.ai/mcp` as a remote MCP server and choose OAuth to sign in.

## Things to ask

- List my open jobs and how many candidates are in each stage.
- Find candidates in my workspace who know Java and live near Dallas.
- Show this week's newest replies. Which ones are waiting on me?
- Draft a follow-up email for my Warehouse Supervisor job. Don't send it.
- Add a call note for Jordan Lee and a follow-up task for tomorrow morning.

Our [free staffing skills for Claude](https://dreach.ai/skills) cover sourcing, new clients, intake calls and submittals.

## What it can do

| | |
| --- | --- |
| **Look things up** | Jobs, people, companies, pipelines, messages, calls and reports |
| **Make changes** | Move a candidate, edit a job, save a draft, add a note or task |
| **Only in the Dreach app** | Running payroll, paychecks, bank and tax details, issuing invoices, your Dreach bill, and erasing a person |

Some changes reach people. Adding someone to a job with Autopilot on can start outreach to them. Changes are marked as changes, so your assistant can ask you first. Check that setting in your assistant.

## Access and privacy

- **Same access as you.** Your role, your workspaces and confidential jobs work as they do in Dreach.
- **What it reads goes to your assistant.** Claude, ChatGPT or whichever one you use handles it under its own terms.
- **We keep a log.** It holds each action and the short reason the assistant gives, so we can fix problems.
- **To disconnect,** remove Dreach in your assistant's connector settings. When an admin removes a member from the workspace, that member's assistants lose access at once.

Read our [privacy policy](https://dreach.ai/privacy), [terms](https://dreach.ai/terms) and [security page](https://dreach.ai/security).

## For developers

### Tools

| Tool | What it does |
| --- | --- |
| `search` | Lists your workspaces, finds operations and gives their input schemas |
| `read` | Runs one operation that changes nothing |
| `act` | Runs one operation that changes something |
| `ids` | Makes IDs for new records and retry keys, 1 to 20 at a time |
| `send_feedback` | Reports a broken tool or an unclear error to us |

Start with `search`. Leave out `workspace` to list workspaces, then pass one with a `query` to find operations. Each result's `changes` says whether to run it with `act` or `read`. Pass `names` to get exact input schemas.

`read` and `act` take `workspace`, `name` and `input`. Every tool takes an optional `intent`, up to 200 characters on what the assistant is doing. Keep secrets and personal details out of it.

### Sign-in

| Setting | Value |
| --- | --- |
| **Transport** | Streamable HTTP |
| **Authorization** | OAuth 2.0 authorization code with PKCE (`S256`) |
| **Discovery** | `https://app.dreach.ai/.well-known/oauth-protected-resource/mcp` |
| **Client registration** | Dynamic registration or Client ID Metadata Documents |

A request without a valid token gets `401` and a `WWW-Authenticate` header that points to the discovery address.

### API keys

For a tool that can't sign in, create a key in **Settings → AI agents** and send it as `Authorization: Bearer`. You can limit it to chosen operations. It works in one workspace with its owner's role, and you can revoke it on the same page.

### Limits and retries

- One result holds up to 100 KB. Narrow the request if it is too large.
- One request holds up to 2.5 MB. A larger one gets `413`.
- Send one request at a time. JSON-RPC batches are not supported.
- To retry a change safely, send a `key` from `ids` with the first call, then repeat the same `key` and `input`. This works only when the operation has a `retryField`. If it has none, check the record first.
- When a call is refused, `line` says why and `retryAt` says when to try again.

## Help

Email [founders@drippay.dev](mailto:founders@drippay.dev) with what you asked, the time and the error text. Don't send tokens or API keys.
