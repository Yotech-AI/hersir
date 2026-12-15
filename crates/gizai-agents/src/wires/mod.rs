//! HT-100: the wires, one per way a CLI talks (`wire::Wire`). Claude Code's stream-json first; HT-101: ACP's, for every CLI that
//! speaks the Agent Client Protocol; Codex's app server's comes with its own card (docs/research/every-coding-cli.md, 7.2 and 7.3).
pub mod acp;
pub mod claude;
