-- HT-22: Settings → Defaults. What the Chief, the Coordinators and the agents start on (the setting `runs_on_defaults`:
-- {"chief": {"cli", "model", "effort"}, "coordinators": {…}, "agents": {…}}), a project's own line, a card's own pick and
-- an agent's choice "Default" (`gizai_core::runs_on`). No column goes (A8).
--
-- A card's run uses, in this order (A10): the card's own pick, the agent's own, the project's, the agents' default. The
-- Chief uses the chief line, a Coordinator the coordinators line, when they are on Default.

-- A project's own line (Settings → Defaults → Per project), as {"cli": …, "model": …, "effort": …}; NULL: Default, the
-- agents' line.
ALTER TABLE projects ADD COLUMN runs_on_json TEXT;

-- A card's own pick, the same shape (HT-23 sets it for a card made from a request on another model); NULL: none.
ALTER TABLE tasks ADD COLUMN runs_on_json TEXT;

-- 1: the agent runs on Default (the chief line for the Chief, the coordinators line for a Coordinator, else its card's
-- project's line, else the agents' line), and its own adapter, model and effort stay, unread for its runs. 0: its own.
-- New agents start on Default. The upgrade's hook (`runs_on::upgrade`) fills the setting from what the agents run on
-- now and puts on Default only those whose own line is the same, so every agent runs on what it ran on before.
ALTER TABLE agent_configs ADD COLUMN runs_on_default INTEGER NOT NULL DEFAULT 0;
