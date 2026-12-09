-- GA-434: agents end a run with HERSIR_RESULT: {…} now, the name Hersir's prompts, seeds and workflows use (it was
-- GIZAI_RESULT). Each agent's saved instructions, the Chief's too, say HERSIR_RESULT where they said GIZAI_RESULT, every
-- time they say it; nothing else in them changes, not even the case of other words. Hersir still reads a GIZAI_RESULT
-- line, so a run that started before this, and the runs before it, keep their outcome.
UPDATE agent_configs SET instructions_md = replace(instructions_md, 'GIZAI_RESULT', 'HERSIR_RESULT')
 WHERE instr(instructions_md, 'GIZAI_RESULT') > 0;
