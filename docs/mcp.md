# MCP server

`freecuts mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io)
server on stdio (JSON-RPC 2.0, one message per line), so AI agents can drive
FreeCuts' offline helpers.

## Tools

| Tool | What it does |
|---|---|
| `project_info` | Summarize a `.fctsproj`: name, schema, fps, duration, tracks |
| `caption_import` | Parse SRT/VTT text into caption cues with frame timing |
| `caption_export` | Render caption cues to SRT, VTT or ASS |

## Client setup

Point any MCP client at the binary, e.g. for Claude Desktop:

```json
{
  "mcpServers": {
    "freecuts": {
      "command": "freecuts",
      "args": ["mcp"]
    }
  }
}
```

Build the CLI first: `cargo build --release -p freecuts-cli`.
