#![forbid(unsafe_code)]
//! `amadeus-mcp` stdio JSON-RPC 2.0 Model Context Protocol server binary.
//!
//! Reads newline-delimited JSON-RPC 2.0 messages from `stdin` and writes spec-compliant MCP
//! (`protocolVersion: "2024-11-05"`) responses to `stdout`.

use std::io::{self, BufRead, Write};

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let Ok(raw) = line else {
            break;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = amadeus_mcp::handle_mcp_jsonrpc(trimmed) {
            if writeln!(out, "{reply}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
}
