//! HT-100: the wires, one per way a CLI talks (`wire::Wire`). Claude Code's stream-json first; HT-101: ACP's, for every CLI that
//! speaks the Agent Client Protocol; HT-102: Codex's app server's (docs/research/every-coding-cli.md, 7.2 and 7.3).
pub mod acp;
pub mod claude;
pub mod codex;
